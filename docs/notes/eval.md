# Notes from the eval agent

Proposals for `ir.rs`, `diag.rs`, the spec and other phases. Nothing here is implemented outside `eval.rs` and `value.rs`.

## IR proposals

1. **`Builtin::Date`.** `date(y, m, d)` has no IR builtin, so only literal dates can be lowered (`Lit::Date`). `date(year, 4, 15)` with a parameter cannot be expressed. Proposal: add `Builtin::Date` (args `Int, Int, Int`); eval fails with code `date` on an impossible day.
2. **Norm argument types.** `NormValue.who` and `consequence` lose their static type. Eval guesses it (`value::infer_type`): a `Percent` or `Money` consequence prints as a plain number (`0.24`, not `24%`). Proposal: keep `who_ty` and `consequence_ty: Type` in `NormValue` (eval knows them from the IR args), or restrict `who` to `Text`.
3. **Norm argument positions.** `ir.rs` says Must/May/MustNot take `who, action, by, else_`; the spec shows `must_not(who, action, else_=...)` without `by`. Eval reads arg 2 as `by` (`Optional[Date]`) and arg 3 as `else_` for every kind, so typeck must pass a `NoneLit` for `by` in `must_not`. Please state this in the `Builtin` doc.
4. **`ConstInfo` has no locals.** An aggregate in a constant (`TOTAL = sum(x for x in [1, 2])`) binds a `LocalId` with no local table. Eval grows the frame on demand, but `ConstInfo { locals: Vec<Local> }` would make it explicit (smt needs the types too).
5. **Currency symbol.** The IR keeps no currency, so outputs show `240000`, not `$240000`. Proposal: `Program::currency: Option<String>`.

## Spec decisions to confirm (smt must match)

- **Rule conditions are all evaluated.** An error in any condition (missing key, division) fails the group, even if another rule would beat that rule.
- **All applicable rules beaten** (a `beats` cycle): error `conflict` "every applicable rule is beaten by another". Typeck could reject `beats` cycles instead.
- A rule never beats itself; `beats "c"` on a rule whose own cite is `"c"` beats only the other `"c"` rules.
- **`round`/`floor`/`ceil` of `Percent`** work on the fraction: `round(24.567%, 1)` is `0.2` = `20%`. Laws mean percentage points (`24.6%`). Proposal: digits count percentage points for `Percent`.
- **Index out of range** uses the code `missing-key`, like a missing dict key.
- Computed dates are limited to years -9999 to 9999 (code `date`); input dates and `--at` to 1900-01-01..2199-12-31 (input error). `range` builds at most 1,000,000 elements (code `range`). `round` accepts at most 1000 digits.
- Eval orders `Text` with `<` (the spec allows only `==`/`!=`; harmless if typeck rejects it).

## Error codes used by eval

`gap`, `conflict`, `missing-key`, `assert`, `division`, `recursion`, plus `assume` (false `assume` in a plain call), `empty` (min/max of nothing), `date`, `range`, `cycle` (a constant that depends on itself) and `internal` (a state typeck should rule out: wrong value shape, no matching case, missing return).

## Other notes

- **JSON numbers.** Without serde_json's `arbitrary_precision` feature, JSON numbers pass through `f64`; more than about 15 significant digits lose exactness. Strings (`"123456789012345678901.25"`) are always exact. Proposal: enable `serde_json = { version = "1", features = ["arbitrary_precision"] }`; `value.rs` already reads the number text, so it works unchanged.
- **Stack.** Each `Evaluator::call` runs on a thread with a 1 GiB stack (virtual; pages are touched only when used) so `MAX_DEPTH` = 10,000 nested calls fit in debug builds.
- **Trace.** Groups are listed in the order they start (caller before callees). `depth` is 0 for the called function, so groups of functions it calls start at 1. `GroupTrace` gained `func_id` (to type the value).
- **CLI wiring** (`main.rs`): `value::args_from_json(program, func, &facts)` → `eval::call` → `value::to_json(program, &func.ret, &v)` plus `eval::render_trace` or `eval::trace_to_json`. Use `eval::Evaluator` to reuse memoized constants across calls.
- Values are cloned on every local read and field access. Fine for now; `Rc` in `Value::List`/`Record` would help large fact sets.
