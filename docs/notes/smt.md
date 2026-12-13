# Notes from the smt agent (src/smt.rs, src/analysis.rs)

Proposals for files I do not own, and facts other phases should know.

## Public API changes

- `analysis::Finding` gained `subject: String` (`rule group`, `rule "77.1"`, `division`, ...) and `span: Span`.
- `analysis::Options` gained `unroll` (8), `list_items` (3) and `dump_smt: Option<PathBuf>` (debug: one `.smt2` file per query).
- `analysis::render_findings(&[Finding]) -> String`: one line per finding, for the CLI and snapshots.
- `Status::Failed { witness }` has an empty witness for dead rules (nothing to show: no input exists).
- Diagnostic codes: `conflict`, `gap`, `dead-rule` (warning), `missing-key` (dict key and list index, like eval),
  `division`, `assert`, `empty`, `date`, `range`, `precondition`, `check-failed`, `cycle`, `unknown` (warning, including solver errors).

## Proposals

1. **diag.rs**: ariadne 0.6 draws no underline for a label with empty text, and a multi-line label
   with empty text shows no source at all. `render` could use a default text (`here`) for the primary
   label. analysis.rs sets label texts itself for now.
2. **ir.rs / typeck**: `RuleGroup::span` should cover the whole group (first `rule` to the end of the
   last body); conflict and gap diagnostics point at it.
3. **ir.rs**: preconditions are leading `Stmt::Assume`s. I treat every `assume` in a non-`@check`
   function as a precondition, wherever it is. A `Func::preconditions: Vec<Expr>` (or a typeck
   error for a non-leading `assume`) would make the rule explicit.
4. **ir.rs**: the currency symbol is not in the IR, so witnesses always print `$`. Add
   `Program::currency: String` (one currency per program, spec section 3).
5. **value.rs**: one shared value formatter. eval prints `350004` and `Filing.JOINT`; witnesses print
   `$350,004` and `JOINT` (as asked). Moving `smt::format_money` and `smt::render_prim`'s rules into
   `value::format_value` would make traces and witnesses agree.
6. **Differential test (Cedar's decoder self-check)**: now that eval is merged, add
   `SymFunc::witness_values(program, model) -> Vec<Value>` and re-run `eval::call` on every failing
   witness: a gap witness must give eval error `gap`, a conflict witness `conflict`, and so on. Today
   the only self-check is re-evaluating the query's terms on the model in Rust (`Model::eval`).
7. **spec**: iteration over a dict (`sum(... for k in d)`) and `len(d)` exist in eval but not in the
   encoding (dict inputs are `has`/`get` functions, so their key set is unknown). They give `unknown`.
   If laws need them, encode dict inputs as bounded key lists instead.

## Encoding facts (approximations)

Every approximation is an over-approximation (a fresh unconstrained value), so `unsat` is always a
proof. When a `sat` model reaches one, analysis asks again with all approximations excluded; if that
is `unsat` the finding is `unknown` ("a witness may need ...").

| Construct | Encoding |
| --- | --- |
| `Int`, `Date`, enums | SMT Int; enums `0 <= v < n`; date inputs and `today()` in 1900-01-01..2199-12-31 (their year in 1900..2199 when read), computed dates in years -9999..9999 |
| `Number`, `Money`, `Percent` | SMT Real, exact |
| `Text` | SMT String (`==`, `<`, `len`) |
| records, optionals | vectors of values, flag + value; inputs are lazy (only read fields become constants) |
| `list[T]` | length (any `>= 0`) + the first `list_items` items; past them: approximation |
| `dict[K, V]` input | functions `d.has(k)`, `d[](k)`; equality of dicts and iteration: approximation |
| recursion | inlined `unroll` times per function, then a fresh value (approximation) |
| `Norm` values | fresh value (approximation) |
| `round(x, d)` with non-constant `d` | fresh value (approximation) |
| items past the encoded ones (lists, `range`, dict iteration) | one stand-in item of any value; its errors may or may not happen (a fresh flag), so they are found but never stop other paths |
| text literals with characters above U+2FFFF (z3's limit) | fresh value (approximation) |
| `year/month/day`, `date(y, m, d)`, `add_months` | exact, Hinnant's civil algorithm with `div`/`mod` by constants |

- Date conversions are exact but can be slow: `month(add_months(d, 1)) != month(d)` for all `d`
  timed out at 10 s (many `div`/`mod` terms). Findings then say `unknown: timeout`.
- Nonlinear arithmetic (an input times an input) is exact; z3 may answer `unknown`.
- Each error site and rule group is checked once, in the function that contains it, with that
  function's parameters free and its own preconditions holding. A gap in `limitation_amount` is
  reported for `limitation_amount`, not again for every caller.
- Sites that fold to `false` before solving (for example a precondition the caller's `if` already
  guarantees) produce no finding at all.
- Constants are compiled as their own units: an error in `BAD = $1 / 0` is reported once for `BAD`;
  in functions that read it, the error stops the path (as at run time).
- A model with values z3 prints but we cannot read (algebraic numbers from nonlinear arithmetic)
  gives `unknown`, never a witness.
- Witnesses: after a failure, one more query asks for whole-number inputs and keeps that model when
  it exists (`$365,565` instead of `$2193415223/6000`).
- `Model::eval` and term construction recurse on term depth; very deep programs could hit the 2 MB
  test-thread stack.

## Interpreter differences seen (norma-work/eval at 14:45)

The verifier follows the contract; these are eval's to fix:

- `round` on a `Percent` rounds the fraction, not percentage points (`round(24.567%, 1)` must be 24.6%).
- `Builtin::Date` and `Builtin::AddMonths` are not implemented yet.
