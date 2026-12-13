---
title: Stone vs Lean for writing and checking laws
description: What Stone gives a law drafter compared with plain Lean 4, shown on the same real provisions, with evidence from real law packs, where Lean is still stronger, and the next improvements that keep Stone small.
---

# Stone vs Lean for writing and checking laws

**Short answer:** for laws and contracts, Stone **finds** errors; Lean **proves** claims you already suspect. Stone found every logic fault we tried (in the US Code, Italian tax law, contracts) with a concrete case and no proof written by hand. In plain Lean the same faults needed a human or an LLM to suspect them, state them as theorems and supply the witness. Lean is still stronger at trust and at math over unbounded structures.

| | Plain Lean 4 | Stone |
| --- | --- | --- |
| Who reads it | mathematicians, type theorists | lawyers, drafters, Python programmers |
| Syntax | dependent types, `fun`, `⟨⟩`, tactics | Python: `def`, `class`, `if`, `match`, one new keyword `rule` |
| Legal exceptions | hand-written `if`/`else`: order silently decides conflicts | `rule ... beats "84.1"`: unordered cases, priorities explicit |
| Finding a conflict between two paragraphs | you must suspect it and write a theorem | automatic for every rule group, with a witness |
| Finding a gap (no paragraph applies) | you model `Option` by hand, suspect it, prove it | automatic, with a witness |
| Dead rules, missing facts, division by zero | not checked unless you write theorems | automatic |
| Properties ("separate never beats joint") | theorem + proof (tactics, `omega`, `decide`) | `@check` + `assert`; the solver proves it or prints a counterexample |
| Money, percent, dates | `Rat`/`Int` by hand, no units, dates by hand | `$40_000`, `24%`, `date(2025, 4, 15)`, `add_months`; unit errors are type errors |
| Amendments by another law | edit the function or wire it by hand | `@amends(ires_rate)` in the amending law's file |
| Running a case | `#eval`, no explanation | `stone run`: the outcome plus the rules that decided it, with quotes |
| Trust | small verified kernel; proofs are certificates | Z3 plus an unverified compiler (see below) |
| Unbounded math, induction | excellent | limited (lists modeled up to 3 items, recursion unrolled 8 times) |

## 1. The same provision in both

16 U.S.C. 5502(6): "length" is defined for vessels built **after** July 18, 1982 and **before** it. A vessel built on that day has no length.

**Stone** (`examples/us/usc/t16/s5502.stone`):

```python
def length(v: Vessel) -> Number:
    rule "(6)(A)" if v.built > date(1982, 7, 18):
        "for any high seas fishing vessel built after July 18, 1982 [...]"
        return max(96% * v.waterline_length, v.stem_to_rudder)
    rule "(6)(B)" if v.built < date(1982, 7, 18):
        "for any high seas fishing vessel built before July 18, 1982, registered length"
        return v.registered_length
```

```
$ stone check us/usc/t16/s5502.stone
expected gap in `length` (us/usc/t16/s5502.stone:19): (6)(A) covers vessels built after July 18, 1982 and (6)(B) those built before it: a vessel built on that day has no length.
  witness: v = Vessel(built=1982-07-18, waterline_length=0, stem_to_rudder=0, registered_length=0)
4 queries: 3 proved, 1 failed, 0 unknown; 1 expected, 0 unexpected
```

Nobody told Stone to look for a gap. Every rule group is checked for gaps, conflicts and dead rules. The gap is in the statute, so the file accepts it with `@expect("gap", reason)`; without that line `stone check` reports `[gap] Error` with the same witness and exits with 1.

**Plain Lean 4** (compiles with Lean 4.36.0, core only):

```lean
structure Vessel where
  built : Int                -- days since 1970-01-01: no date type in core
  waterlineLength : Nat      -- centimetres: no exact decimals without Mathlib
  stemToRudder : Nat
  registeredLength : Nat

def july18_1982 : Int := 4581

/-- `none` means no paragraph applies: the gap must be modelled by hand. -/
def length (v : Vessel) : Option Nat :=
  if v.built > july18_1982 then some (max (96 * v.waterlineLength / 100) v.stemToRudder)
  else if v.built < july18_1982 then some v.registeredLength
  else none

/-- You must suspect the gap, state it, and supply the witness yourself. -/
theorem length_has_a_gap : ∃ v : Vessel, length v = none :=
  ⟨⟨july18_1982, 0, 0, 0⟩, by simp [length]⟩
```

The theorem is easy **once you know the answer**. That is the problem: lean-us-law (all US federal law in Lean) found this fault by an LLM reading the text, and stored it as `evidence := .reading`, which Lean does not check.

## 2. Exceptions: why `if`/`else` hides conflicts

5 U.S.C. 5343(f) pays 7.5% for work mostly between 3 p.m. and midnight, and 10% for work mostly between 11 p.m. and 8 a.m. The windows overlap.

In Lean (and Python, and most code) you write `if evening then 7.5 else if night then 10 else 0`. The first branch wins, and the overlap disappears from view. Stone rule groups are unordered:

```python
def night_differential(s: Shift) -> Percent:
    rule "(f)(1)" if 2 * evening_minutes(s) > s.minutes:
        return 7.5%
    rule "(f)(2)" if 2 * night_minutes(s) > s.minutes:
        return 10%
    rule "(f), day work" else:
        return 0%
```

```
[conflict] rules of `night_differential` give different values: "(f)(1)" gives 7.5%, "(f)(2)" gives 10%
    witness: s = Shift(start=301, minutes=720)          (a 17:01 to 05:01 shift)
```

The fix is one explicit, reviewable word: `beats "(f)(1)"`. Statutes work this way ("notwithstanding", "except as provided in"), so the language does too. This is Catala's default logic in Python clothes.

## 3. Evidence from the law packs written so far

| Pack | What the checker found without being asked |
| --- | --- |
| US Code faults from lean-us-law (8 + 1) | all 8 logic faults reproduced with a witness; **one lean-us-law fault (42 USC 7541) proved to be a false alarm** |
| Italian IRES (art. 77, 84 TUIR) | §2 vs §3 conflict on start-up losses; missing revenue years for young companies |
| Italian IRPEF and cuneo fiscale 2025 | take-home pay drops €153 at €8,501, €130 at €15,001, €65 at €35,001; forfettario jump from €9,900 to €23,590 tax at €100,001 |
| US 2025 income tax | EITC investment income cliff ($895.80 for $1 of interest), EITC and 37% bracket marriage penalties, the CTC $50 notch, Rev. Proc. 2024-40 vs §32 cents mismatch |
| US SALT cap | separate filers get $25,000, joint filers $10,000; gaps for 2018-2024 |
| Lease and escrow contracts | late-fee cap, "money never both released and refunded", "COMPLETE stays COMPLETE" proved |

In plain Lean each line of that table is a theorem someone had to think of first.

## 4. Where Lean is still better (honestly)

- **Trust.** A Lean proof is checked by a small kernel. A Stone "proved" trusts Z3 and our compiler, which is not verified. Bugs are possible: one pack found that a `@check` was reported proved when the function it calls had a conflict (being fixed).
- **Unbounded reasoning.** Stone models lists up to 3 items and unrolls recursion 8 times; beyond that it says `unknown`. Lean proves facts for every list length and every year by induction.
- **Hard arithmetic.** Z3 times out on some `floor` and date formulas (a handful of ~560 queries in our packs). Lean with `omega`, `decide` and Mathlib can push through with a human.
- **Libraries and ecosystem.** Mathlib, 10 years of tooling, a large community.

## 5. Best of both: the plan

Like AWS Cedar (a Rust policy language with a Lean model): keep Stone for writing and finding, and later write Stone's **core semantics in Lean** (rule groups, `beats`, units), prove the checker's encoding matches it, and test the Rust interpreter against the Lean model with random programs. Drafters never see Lean; the tool earns Lean's trust.

## 6. Next improvements (still few constructs, still Python)

Ranked by how often the packs hit them. Each reuses Python syntax or an existing keyword.

| # | Problem in the packs | Improvement | New syntax |
| --- | --- | --- | --- |
| 1 | Every function needs a `year` parameter; no repeal or sunset; dvns-law's 3,000 references to repealed articles cannot be expressed | **Versions in time**: `@in_force(since=date(...), until=date(...))` on a function or class; a call from a law in force on a date to one that is not is a `repealed-reference` error; `stone run --as-of 2020-01-01` | one decorator |
| 2 | `assume realistic(x)` repeated 20 to 27 times per pack | **Record invariants**: `assume` lines inside a `class` body hold for every value of that type | none (reuses `assume`) |
| 3 | 13-field records rebuilt by hand to change one field | `replace(t, magi=$1)`, like Python's `dataclasses.replace` | one builtin |
| 4 | Bracket tables written as one rule per row | **comptime rule loops**: `for b in BRACKETS: rule b.cite if b.low <= x < b.high: return b.rate` at the top of a rule group; unrolled at build time into ordinary rules, each with its own cite | none (a `for` over a constant) |
| 5 | Witnesses like `$2708722/255`, amounts with fractions of a cent | Money inputs are whole cents; `floor(x, 2)` and `round(x, 2)` truncate to cents | none |
| 6 | "What is the worst marginal rate?" found by editing a bound by hand | **`@explore`**: a function that returns a number; `stone check` reports its minimum and maximum with witnesses (Z3 Optimize) | one decorator |
| 7 | A `@check` proved while a called function fails | soundness fix: errors of callees under the check's assumptions fail the check | none |
| 8 | Missing `in` for enums and lists | `filing in [JOINT, SURVIVING]` | Python operator |
| 9 | Witness shows `$` in euro laws, eval prints `26900` | one value formatter with the module's currency everywhere | none |
| 10 | `stone check file` solves every file under the root | analyze only the named files and what they call | none |

Not added on purpose: classes with methods, loops at run time, inheritance, exceptions, strings with formatting. Each would make laws harder to read and harder to check.
