# Typeck notes (for eval and smt)

Facts about the IR that `typeck` guarantees, plus small proposals. No change to `ir.rs` was needed.

## Guarantees

- **No mixed Int and rational arithmetic.** When a `Binary` result is `Number`, `Money` or `Percent`, every `Int` operand is wrapped in `IntToNum` (or folded into a `Lit::Num`). `Int / Int` gives two `Number` operands. Only `Date ± Int` and `Date - Date` mix types.
- `Floor`, `Ceil`: the argument is `Number` (Int is promoted) or `Money`. `Round`: the argument is `Number`, `Money` or `Percent`; `digits` is always present (`0` when omitted).
- `Min`, `Max` builtins: all args have the result type (Int promoted when mixed with Number).
- Comparisons: both operands have the same type. `Optional[T]` vs `T` wraps the `T` side in `Some`; `x == None` uses `NoneLit`. Ordering operators only on Int, Number, Money, Percent, Date. `==`/`!=` never on records, lists, dicts or Norm.
- Comparison chains `a < b < c` become `(a < b) and (b < c)`; the middle IR expression is cloned (pure).
- `Must` and `MustNot` always have 4 args; `by` is `Optional[Date]`, `else_` is `Optional[T]`, or `NoneLit` typed `Optional[Unit]` when absent. `May` has 2.
- `date(y, m, d)` with literal ints is a validated `Lit::Date`; otherwise `Builtin::Date` with three Int args.
- **Constants are in dependency order**: a `ConstInfo::value` only uses constants with a smaller `ConstId`. Constants never contain aggregates or calls to functions with parameters (zero-parameter calls are allowed).
- `Rule::beats` never contains the rule's own index (two rules with the same cite do not beat themselves).
- `else` rules have `cond: None`, `is_else: true`, and no `beats`. At most one per group (after amendments).
- Amendments: their rules are appended to the target's group, with locals renamed (parameters by position, other locals appended to the target's `locals`). The amendment `Func` keeps `is_amendment: true` and an **empty body**; skip it in analysis.
- `Stmt::Assume` appears anywhere in `@check` functions, and only before any other statement in other functions (preconditions).
- `Type::Error` and the placeholder expression `Lit::Bool(false)` typed `Error` only exist when diagnostics have errors.

## Proposals

- `Func::amends: Option<FuncId>` would let traces and reports say which law an amendment changed. Today only `Rule::origin` carries it.
- A non-exhaustive `match` reports an error; after that error the checker treats the match as not returning, so a second `return` error can follow. Acceptable, but worth knowing.
