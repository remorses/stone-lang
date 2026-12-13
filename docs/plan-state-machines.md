---
title: State machines, bounded traces, and norm deadlines
description: Design for TLA+-style state machine invariants (induction and Apalache-style bounded traces), norm lifecycle builtins, and replay traces in Stone.
---

# State machines, bounded traces, and norm deadlines

Stone already checks pure decision logic (rule conflicts, gaps, dead rules, preconditions, `@check` properties). Real contracts and distributed systems also evolve over time through sequences of events: payments, deliveries, deadlines, worker retries, and crashes.

This plan adds the small, high-payoff subset of TLA+ and Apalache that fits Stone's typed, Python-syntax design:

1. **Inductive state-machine invariants** (`@invariant`): prove that an invariant holds at `init` and is preserved by every `step`, covering every history and every actor interleaving.
2. **Bounded traces** (Apalache-style BMC): check every sequence of up to `k` events from `init` (`depth=k` or `--depth k`) and report the shortest counterexample trace as a numbered list of events and states.
3. **Norm lifecycle and deadline properties**: make `Norm` values (`must`, `may`, `must_not`) track their lifecycle (`pending`, `fulfilled`, `breached`, `excused`), expose readable fields (`n.by`, `n.action`, `n.kind`) and `is_overdue(n, on)` in both `eval` and Z3, so deadline properties work cleanly in both induction and bounded traces.
4. **Replay in `stone run`**: replay a list of events from `init` through `step` and print the numbered state/rule trace.

**Explicitly excluded:** TLA+'s untyped set theory, fairness assumptions, and full temporal logic (`<>`, `~>`, `[]<>`).

---

## 1. Syntax options

We follow Stone's rule (`docs/plan-v0.2.md`): prefer a decorator, a builtin, or an existing keyword over new syntax.

### Option A: Class-based state machine (`@machine class ...`)

```python
@machine
class EscrowMachine:
    def init(e: Escrow) -> EscrowState: ...
    def step(e: Escrow, s: EscrowState, ev: Event) -> EscrowState: ...
    @invariant
    def never_both_paid(e: Escrow, s: EscrowState): ...
```

**Rejected.** Stone deliberately omits methods and `self` (`AGENTS.md`). Adding methods inside classes would require new lexer/parser/AST/typeck machinery and introduce a second way to organize functions.

### Option B: Decorator `@invariant` on ordinary functions (chosen)

State machines are just ordinary pure Stone functions — `init` and `step` — linked by a single decorator `@invariant`:

```python
def init(e: Escrow) -> EscrowState:
    ...

def step(e: Escrow, s: EscrowState, ev: Event) -> EscrowState:
    ...

@invariant(init=init, step=step)
def never_both_paid(e: Escrow, s: EscrowState):
    assert s.paid_to_seller == €0 or s.paid_to_buyer == €0

@invariant(init=init, step=step, depth=5)
def no_duplicate_notifications(s: State):
    assert s.deliveries <= 1
```

**Why Option B wins:**
- **Zero parser or lexer changes.** The parser already supports `@name(...)` with positional and keyword arguments.
- **`init` and `step` remain ordinary functions.** They can use `rule` groups, `beats`, `else`, `@amends` (a statute amending a contract transition), `@in_force`, `test` blocks, and `reduce`.
- **Optional defaults.** `@invariant` with no `init=` / `step=` defaults to `init` and `step` in the current module. Explicit `init=` and `step=` allow multiple machines in one module or imported machines (`@invariant(init=mod.init, step=mod.step)`).
- **Zero magic field names.** Deadline properties inspect norms explicitly via `is_overdue(n, s.now)` or `n.by` rather than requiring a hardcoded clock field name.

---

## 2. State machine semantics

### 2.1 Signatures

A state machine has `m >= 0` constant **context parameters** `C_1, ..., C_m` (for example `e: Escrow` for a contract, or `m = 0` for a standalone protocol), a **state type** `S`, and an **event type** `E` (which may carry an actor/worker field to model concurrent interleavings):

- `init(c_1: C_1, ..., c_m: C_m) -> S`
- `step(c_1: C_1, ..., c_m: C_m, state: S, event: E) -> S`
- `@invariant(init=..., step=..., depth=...)`:
  `def name(c_1: C_1, ..., c_m: C_m, state: S):` (no return type, no `return`, no `rule` statements; cannot be called or amended, like `@check`).

`depth` (optional) is a compile-time `Int` constant in `0..=32`.

### 2.2 Preconditions (`assume`) and record invariants

- **Record invariants** (`assume` in `class Escrow:`, `class State:`, `class Event:`) hold for every symbolic value of those records and are checked whenever `init` or `step` constructs a record.
- **Leading `assume` in `init`** restricts the valid contexts `c_1, ..., c_m`. Contexts that fail `init`'s `assume` are excluded from base, induction, and BMC checks.
- **Leading `assume` in `step`** acts as a TLA+ transition guard (admissible events, e.g. `assume s.last_on is None or ev.on >= s.last_on` for chronological timestamps). Events that violate `step`'s own `assume` are ignored in induction and BMC, and fail with `assume` in concrete replay.
- **Any other error** in `init`, `step`, or their callees (rule `conflict`, `gap`, `division`, `missing-key`, `index`, `invariant`, helper `precondition`, `repealed`) fails the invariant check.
- **`assume` in `@invariant`** restricts inputs/states considered by the invariant, defining `Inv(c, s) := assumes(c, s) -> asserts_and_no_errors(c, s)`.

### 2.3 Induction vs. bounded traces

Each `@invariant` is checked independently (keeping files with both failing and passing invariants sound and modular):

1. **Inductive mode (`@invariant(init=..., step=...)`, no `depth=`):**
   - **Base case:** check `Inv(c, init(c))` for all valid contexts `c`. If it fails, report `invariant-failed` at step `0` (`init -> s0`).
   - **Inductive step:** for all valid contexts `c`, states `s`, and admissible events `ev`, assume `Inv(c, s)` and check `Inv(c, step(c, s, ev))`.
     - If both base and step are `unsat`: **Proved** (holds for all reachable states of any trace length).
     - If step is `sat` and `--depth k` is **not** set: report `invariant-failed` showing `state`, `event`, and `next` state, with a note that the state may be unreachable and suggesting strengthening the invariant or running with `--depth k` / `depth=k`.
     - If step is `sat` and `--depth k` **is** set: run bounded traces `d = 1..=k`. If a trace of length `d <= k` breaks the invariant, report `invariant-failed` with that shortest numbered trace. Otherwise report `invariant-failed` (not inductive) with the induction counterexample and a note that no counterexample exists within `k` steps from `init`.

2. **Bounded mode (`@invariant(init=..., step=..., depth=k)`):**
   - Check traces of exact length `d = 0, 1, ..., k` in order, stopping at the first `d` that is `sat`.
   - If any `d <= k` is `sat`: report `invariant-failed` with the shortest numbered trace `0..=d` of events and states.
   - If all `0..=k` are `unsat`: **Proved (bounded to `depth <= k`)**. Clearly labeled as bounded in output so it is never confused with an unbounded inductive proof.
   - If no `d` is `sat` and any `d` is `unknown`: report `unknown` (soundness: never claim proved if a depth timed out or hit an approximation).
   - CLI `--depth m` overrides `depth=k` when specified.

### 2.4 Norm lifecycle and deadline properties

A `Norm` created by `must`, `may`, or `must_not` starts in status `Pending` and can transition through pure builtins:

| Builtin / Field | Type | Meaning |
| --- | --- | --- |
| `fulfill(n)` | `Norm -> Norm` | Copy of `n` marked `fulfilled` |
| `breach(n)` | `Norm -> Norm` | Copy of `n` marked `breached` |
| `excuse(n)` | `Norm -> Norm` | Copy of `n` marked `excused` |
| `is_pending(n)` | `Norm -> Bool` | Status is `pending` |
| `is_fulfilled(n)` | `Norm -> Bool` | Status is `fulfilled` |
| `is_breached(n)` | `Norm -> Bool` | Status is `breached` |
| `is_excused(n)` | `Norm -> Bool` | Status is `excused` |
| `is_overdue(n, on)` | `(Norm, Date) -> Bool` | `n` is `must`, `pending`, has a `by` date, and `on > by` |
| `n.by` | `Optional[Date]` | The `by=` deadline (`None` if omitted); supports `is not None` narrowing |
| `n.action` | `Text` | The action description |
| `n.kind` | `Text` | `"must"`, `"may"`, or `"must_not"` |

JSON output stays backwards compatible: `"status"` is omitted when `pending` and included as `"fulfilled"`, `"breached"`, or `"excused"` after a transition.

Deadline properties in contracts are ordinary `@invariant` checks using `is_overdue` (for both induction and bounded traces):

```python
@invariant(init=init, step=step)
def duties_resolved_by_deadline(e: Escrow, s: EscrowState):
    if s.last_on is not None:
        assert not is_overdue(s.payment, s.last_on)
        assert not is_overdue(s.delivery, s.last_on)
```

### 2.5 Replay in `stone run`

```bash
stone run file.stone [step] --replay [--init init] [--input facts.json] [--trace] [--at YYYY-MM-DD]
```

- Looks up `step` (default `"step"`) and `init` (default `"init"`), validating their matching state-machine signatures.
- Reads context parameters and `events` (`list[E]`) from `--input` JSON (for 0-context machines, a bare JSON array `[ev1, ...]` is also accepted).
- Evaluates `s_0 = init(ctx...)` and `s_{i+1} = step(ctx..., s_i, events[i])`, checking record invariants and preconditions at every step.
- Prints the final state as JSON on stdout. With `--trace`, prints each numbered step (`0. init -> ...`, `1. ev = ... -> ...`) and the rule groups that fired on each step to stderr.

---

## 3. SMT encoding and reuse of `smt.rs`

All state-machine verification reuses `smt::Ctx`, `Terms`, `SymFunc`, and `analysis::solve` (including cone slicing, approximation refinement, witness polishing, and parallel child-process Z3 workers):

1. **Symbolic `Norm` (`Val::Norm`):**
   Represented as five SMT terms:
   - `kind: Int` (`0 = must`, `1 = may`, `2 = must_not`, constrained to `0 <= kind < 3` on inputs)
   - `action: Str`
   - `by_some: Bool`, `by_val: Int` (date in valid range when `by_some`)
   - `status: Int` (`0 = pending`, `1 = fulfilled`, `2 = breached`, `3 = excused`, constrained to `0 <= status < 4` on inputs)

   `Val::Norm` supports `Ite` merging, record fields, `Optional[Norm]`, `list[Norm]`, and symbolic inputs (for induction states containing `Norm` fields).

2. **`Frame::assume_as_guard` and `Ctx::silent`:**
   - Setting `assume_as_guard: true` when directly invoking `init`, `step`, or `inv` makes their own leading `assume`s act as guards (unreported execution stop) while keeping `assume`s inside *called helper functions* checked as `Precondition` obligations.
   - Setting `silent: true` during the induction hypothesis pass (`Inv(c, s)`) suppresses `Site` recording while collecting `assert_or_err` (assertion failures and runtime errors not preceded by an `assume` stop). Adding `assert_or_err` to `self.err` restricts the pre-state `s` to states where `Inv(c, s)` holds.

3. **Three compilation entry points in `smt.rs`:**
   - `compile_invariant_base(program, inv_id, cfg) -> SymFunc`:
     Inputs `c_1..c_m`. Calls `s0 = init(c)`, runs `inv(c, s0)` in the root frame. Stores trace `[(None, s0)]`.
   - `compile_invariant_step(program, inv_id, cfg) -> SymFunc`:
     Inputs `c_1..c_m, s, ev`. Applies `init`'s leading `assume`s on `c`, silently evaluates `inv(c, s)` and excludes states where `Inv(c, s)` fails, calls `s_next = step(c, s, ev)`, runs `inv(c, s_next)` in the root frame. Stores trace `[(None, s), (Some(ev), s_next)]`.
   - `compile_invariant_bmc(program, inv_id, depth, cfg) -> SymFunc`:
     Inputs `c_1..c_m, ev_1..ev_d`. Calls `s_0 = init(c)`, loops `i = 1..=d` calling `s_i = step(c, s_{i-1}, ev_i)`, runs `inv(c, s_d)` in the root frame. Stores trace `[(None, s_0), (Some(ev_1), s_1), ..., (Some(ev_d), s_d)]`. Because each `step` call pops its frame before the next, call nesting stays at 1 even for large `depth`.

4. **Soundness with approximations:**
   Every approximation introduces a fresh unconstrained SMT variable at the outermost existential level of the SAT query (`∃x, u. Φ(x, u)`). Even when an approximation occurs inside the induction hypothesis `Inv(c, s)`, the existential `u` can only *relax* the hypothesis (making counterexamples easier to find, never hiding real ones). Therefore `unsat` remains sound. On `sat`, the existing `Refine` pass excludes reached approximations and reports `unknown` if no exact witness exists.

---

## 4. Known limits

- **Symbolic list bound (3 items):** as elsewhere in Stone, symbolic `list[T]` inputs (including lists inside `State` during induction) are modeled up to `list_items` (default 3) elements. Longer lists trigger over-approximation and can turn a check `unknown`. Prefer scalar/enum/record fields in `State` (e.g. counters or per-worker flags) for unbounded inductive proofs.
- **Recursion unroll bound (8 calls):** recursive helpers called by `init` or `step` still unroll up to 8 levels.
- **Bounded depth cap:** `depth` is capped at 32 (both in `@invariant(depth=k)` and `--depth k`) to prevent runaway SMT formulas; deeper systems should use induction.
- **No fairness or unbounded liveness:** only safety invariants (inductive or bounded) and deadline invariants (`is_overdue` once a date passes `by`) are checked. Eventual progress under fairness assumptions is out of scope.
- **`Norm` fields `who` and `else_`:** `who` and `else_` are polymorphic and remain preserved in `eval.rs` / JSON output, but are not projected as typed fields in Stone expressions or encoded in Z3. `Norm` values still do not support `==`.
