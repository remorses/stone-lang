# Language issues met while writing the it-tax pack

Found on 2026-12-13 while encoding IRPEF 2025-2026 and the regime forfetario. Ranked by pain. Each issue has a minimal reproduction: put the file(s) alone in an empty folder and run `stone check <file> --root .` or `stone run`. The checker and the language were not changed.

## 1. Time: every function needs a `year` parameter, and the law has no versions

Italian tax law changes every year by laws that **replace words** in other laws ("le parole «35 per cento» sono sostituite dalle seguenti: «33 per cento»"), **suspend** them for one year (D.Lgs. 216/2023 for 2024), **repeal** them from a date (D.Lgs. 117/2026 abrogates L. 190/2014 c. 54-89 and L. 207/2024 c. 6 from 2027) and **move** them (c. 6 becomes art. 13 c. 10 of the new Testo unico). Stone has one way to express this: a rule with `if year >= 2026` in an `@amends` function. So every function an amendment might touch must take the year, even when its own text never mentions time:

```python
# tuir/art11.stone
def rate_a(year: Int) -> Percent:     # `year` is unused: only so that a future amendment can see it
    rule "11.1.a":
        return 23%

def rate_b(year: Int) -> Percent:
    rule "11.1.b":
        "oltre 28.000 euro e fino a 50.000 euro, 35 per cento"   # the 2025 wording; 2026 says 33
        return 35%

# l199_2025/art1.stone
@amends(rate_b)
def comma_3(year: Int) -> Percent:
    rule "L. 199/2025, art. 1, c. 3" if year >= 2026, beats "11.1.b":
        return 33%
```

Problems: the `year` must be threaded through every caller (`gross_tax(year, ...)`, `Worker.year`, `Business.year`); repeal has no construct, so every function starts with `assume 2025 <= year <= 2026`, and a run for 2027 fails with `assumption violated` instead of "repealed by D.Lgs. 117/2026"; the quote of a rule can show one wording only; there is no way to run "the law as it stood in 2025" (all amendments under the root always apply).

Expected: a rule (or a whole module) has a period of validity, and the program is evaluated **at** a tax period. Proposal:

```python
@amends(rate_b, from_=2026)                         # in force from tax period 2026
def comma_3() -> Percent: ...

@repeals("57.d-ter", from_=2027, by="D.Lgs. 117/2026")
```

with an implicit `period` (like Catala's scopes or a context parameter) that the checker treats as one more symbolic input, a `repealed` error kind, and `stone run --at 2025`.

**Status (2026-12-19):** `@in_force`, `@repeals`, `today()` and `--at` exist now, but they pick the law by the date of application. IRPEF is due per tax year (a fact of the return), so the pack keeps `year` as a parameter of `gross_tax` and `rate_b` only; `rate_a` and `rate_c` no longer take it. The year range is a class invariant of `Worker` and `Business` and one precondition of `gross_tax`. Still open: a tax period that selects versions like `today()` does.

## 2. `floor` on a scaled value makes simple monotonicity checks time out

Art. 13 c. 6 TUIR truncates every ratio to four decimals. The natural encoding is `floor(r * 10_000) / 10_000`. A monotone property of it never finishes:

```python
def four(r: Number) -> Number:
    return floor(r * 10_000) / 10_000

def amt(rc: Money) -> Money:
    assume rc >= €0
    if rc <= €28_000:
        return €1_910
    return €1_910 * four((€50_000 - rc) / €22_000)

test mono(x: Money, y: Money):
    assume €28_000 < x <= y <= €50_000
    assert amt(x) >= amt(y)
```

```
[unknown] Warning: could not decide check `mono`
   │ Note: timeout
```

The same with `four(r)` returning `r` is proved in 0.01 s, and `floor(x * 10_000) <= floor(y * 10_000)` alone is proved. Only the product of a constant and the floored value times out (also with `--timeout 60000`). In the pack: `falls_above_15000` in `tuir/art13.stone` stays `unknown`.

**Status (2026-12-19):** `falls_above_15000` is proved now.

Expected: proved. Proposal: encode `floor(e)` as a fresh Int `k` with `k <= e < k + 1` and add the monotonicity lemma `e1 <= e2 => floor(e1) <= floor(e2)` for every pair of `floor` terms over the same expression shape; or offer a `trunc(x, digits)` builtin (issue 4) the encoder knows is monotone.

## 3. `stone check <file>` pays for the queries of every other file

Checking `tuir/art11.stone` (20 queries) takes 0.04 s in an empty pack, and 10.2 s once `tuir/art13.stone` (with the `unknown` of issue 2) is under the same root. With `--timeout 1000` it takes 1.2 s. The report lists only the file's own findings, so the time is spent on queries nobody sees.

Expected: `stone check a.stone` solves only the queries whose span is in `a.stone` (amendments from other files still load). Proposal: filter queries by file before solving; print the time per query with `--verbose`.

## 4. No truncation to N digits, and Money results print as fractions

The law says how to round: art. 13 c. 6 truncates ratios to four decimals; amounts reduced "al periodo di lavoro" (`× days / 365`) have no rounding rule at all. Stone has `round(x, digits)` (half away from zero only) and `floor(x)` (to an integer only):

```python
def f(r: Number) -> Number:
    return floor(r, 4)
```
```
[type] Error: `floor` takes 1 argument, got 2
```

Workaround: `floor(ratio * 10_000) / 10_000` (Int / Int gives Number). And with no rounding, a pro-rated amount prints as a fraction, which is not the "exact decimal string" of spec section 8:

```python
def extra(days: Int) -> Money:
    return €1_000 * days / 365
```
```
$ stone run t.stone extra --input days-182.json
"36400/73"
```

Expected: `floor(x, digits)`, `ceil(x, digits)`, `trunc(x, digits)` for `Number`, `Money` and `Percent`; JSON output of non-terminating values documented (or a fixed number of digits with a marker). In the pack: `runs.json` expects `"36400/73"` for `l207_2024/art1.half-year.json`.

## 5. Lists make every precondition `unknown` until you add a fake length bound

A business has one, two, at most a few activities (`list[Activity]`). Any `all(...)` over the list in a precondition makes each call `unknown`:

```python
class Activity:
    revenue: Money

class Business:
    activities: list[Activity]

def ok(b: Business) -> Bool:
    return all(a.revenue >= €0 for a in b.activities)

def total(b: Business) -> Money:
    assume ok(b)
    return sum(a.revenue for a in b.activities)

def tax(b: Business) -> Money:
    assume ok(b)
    return 15% * total(b)
```
```
[unknown] Warning: could not decide precondition (call) in `tax`
   │ Note: a witness may need lists longer than 3 items
```

Workaround in `l190_2014/art1.stone`: `and len(b.activities) <= 3` in `realistic(b)`. That limit is not in the law. **Status (2026-12-19):** with record invariants no call carries the precondition, so the bound left the law; only the two properties over a whole `Business` (`never_above_revenue`, `over_100k_is_out` in `l190_2014/tests.stone`) still need `assume len(b.activities) <= 3`. Expected: a precondition that holds for every element is preserved when the same list is passed on: the checker could prove `ok(b) => ok(b)` without unrolling. Proposal: treat `all(...)` over a list as an uninterpreted predicate when the caller and callee use the same list, and only unroll when the property needs the elements.

## 6. The same precondition is repeated in every function

**Resolved:** record invariants (`assume` in a class body). `Worker`, `Business`, `Activity` and `Professional` state their domains once.

`assume realistic(...)` appears 27 times in this pack (functions and checks), `assume in_scope(year)` 7 times. Forgetting one produces a flood of witnesses with negative days or year −9600 (as `ISSUES.md` of the examples also notes).

Expected: say once that a fact is realistic. Proposal: a record invariant, checked when JSON is read and assumed by the checker for every value of the type:

```python
class Worker:
    days: Int
    employee_income: Money
    invariant 0 < days <= 365 and employee_income >= €0
```

## 7. An amendment cannot see the bindings of the function it amends

Rules often follow `x = ...` bindings (spec section 5). The amending function only gets the parameters:

```python
# law.stone
def rate(income: Money) -> Percent:
    x = income * 2
    rule "a" if x <= €100:
        return 10%
    rule "a" else:
        return 20%

# amend.stone
from law import rate

@amends(rate)
def later(income: Money) -> Percent:
    rule "b" if x > €1_000, beats "a":
        return 30%
```
```
[name] Error: unknown name `x`
```

Real laws do this: an amendment speaks of "il reddito di lavoro dipendente rapportato all'intero anno" (`annualized` in `l207_2024/art1.stone`) defined by the text it changes. Workaround: move every binding a future amendment might need into its own function. Proposal: the target's bindings are in scope in the amending rules (they are pure values of the same parameters).

## 8. `else` needs a cite, and the trace cannot tell it from a normal rule

When a law simply grants nothing outside its cases ("detrazione ... pari a: a) b) c)", nothing above €50,000), the only way to avoid a `gap` is an `else` rule with some cite:

```python
def rate(x: Int) -> Int:
    rule "a" if x <= 10:
        return 1
    rule "a" else:
        return 0
```
```
$ stone run t.stone rate --input x-20.json --trace
t.rate = 0
  applicable: "a"
  by "a"
```

The trace says `"a"` applied, but the condition of rule "a" is false. Expected: the trace marks the fallback (`by "a" (else)`), and an `else` without a cite is allowed (`else: return €0`) for "the law says nothing, so nothing". In the pack: 7 such rules (`"13.1" else`, `"L. 207/2024, art. 1, c. 4" else`, ...).

## 9. Witnesses are hard to read

Three separate problems, all from this pack:

```
witness: x = $0, y = $27,999
witness: ... employee_income=$2983522/351 ...
witness: a = Professional(..., started=1900, ateco=9000, prior_revenue=$0, ...)
```

- `$` for a euro module (examples `ISSUES.md` #3).
- `$2983522/351` is €8,500.06: rationals should print as decimals (rounded with a marker if needed).
- A witness need not be the smallest change. Proposal: `test(minimize=y - x)` (z3 `minimize`), or report several witnesses in different regions.

## 10. The trace nests calls under the wrong rule group

A function without rules does not appear in the trace, so the rule groups it calls are printed under the previous rule group:

```python
def rate(x: Int) -> Int:
    rule "r":
        return 2

def coef(x: Int) -> Int:
    rule "c":
        return 3

def base(x: Int) -> Int:
    return coef(x) * x

def tax(x: Int) -> Int:
    return rate(x) * base(x)
```
```
  t.rate = 2
    applicable: "r"
    by "r"
    t.coef = 3          <- called by `base`, not by `rate`
```

In the pack: `l190_2014.all4.coefficient` shows up inside `rate` (c. 64/65) in every `substitute_tax` trace. Expected: indent by call depth, or show `base` as a plain call.

## 11. No way to mark an interpretation

About half the outcomes of this pack depend on readings of the Agenzia delle Entrate, not on the text: the €690 minimum is not pro-rated, 365 days in a leap year, "prime quattro cifre decimali" means truncation, the imposta lorda of D.L. 3/2020 is computed on employment income alone, which years "2025 e 2026" in L. 207 c. 12 refers to. Today they are comments. A judge reading a trace cannot see that the result rests on a circolare, and a drafter cannot ask "what changes under the other reading".

Proposal: a `reading` clause on rules, shown in the trace and switchable in `run` and `check`:

```python
rule "13.1.a" if rc <= €15_000, reading "circ. 15/E 2007: minimum not pro-rated":
    return €690
```

## 12. Classification codes: no ranges or prefixes on `Text`

Allegato 4 groups ATECO codes by prefix ("46.1", "da 46.2 a 46.9", "47.81"). `Text` supports only `==` (spec section 3), so the pack encodes codes as 4-digit `Int` (`6201` for 62.01) and writes prefixes as numeric ranges (`4610 <= code <= 4619`). It works, but the input is no longer the code a person reads on their certificate ("62.01.00"), and a real ATECO validity table is long. Proposal: `startswith(t, prefix)` for `Text`, or a `Code` type with dotted levels and `code in "46.1"`.

## 13. Small things

- `stone run` rejects input keys the function does not take (`the input has \`income\`, but \`rate_b\` has no such parameter`); `tests/examples.rs` ignores them. One input file per function is needed for the CLI. Allow extra keys, or warn.
- `stone check` prints failed and unknown findings but never the names of the proved checks; `checks.json` had to be filled by elimination. Proposal: `--verbose` listing every query with its status and time.
- `[assume] Error: assumption violated` shows the `assume` line but not the call chain or the values that broke it (`year = 2024`).

## 14. Budget tables: aggregates in assertions but not constants

`l199_2025/annexes.stone` needs the same column sum in a module assertion and an expected failed check. `DOCTORS = sum(r.doctors for r in III)` reports “constants cannot use aggregates”. A zero-argument function works in both places. The tables are fixed, so this needs no symbolic input.

## 15. Standard library modules clash on names, and records cannot be compared

Found on 2026-12-14 while writing `std/law/it/tuir/`. Two problems:

- No `import module` and no `as`. `art13.detraction(i)` and `art16ter.detraction(t, order)` cannot both be imported into `examples/it/tuir/tests.stone`; one was renamed `detraction_by`. `from std.law.it.tuir import art16ter` fails with "module `std.law.it.tuir` not found". Proposal: `from std.law.it.tuir import art16ter` binds the module, and `from m import f as g`.
- `b == replace(a, income=b.income)` is a type error, so "same taxpayer, other income" lists all ten fields. Proposal: `==` on records, field by field.

## 16. Record how a formula is interpreted

Art. 15 c. 3-bis lett. b) gives a ratio. The 730 instructions say the credit reaches zero at €240,000. Art. 16-ter c. 5-bis reduces listed credits by €440. The model limits the reduction to the available credit. Both readings are documented in [the tax audit](../../docs/errors/it-tax.md). A trace could distinguish administrative guidance from a model assumption (issue 11).

## 17. A repealed comma that is still cited needs a dummy function

Art. 13 c. 5 cites commi 2 and 4, absent since 2014 and 2017. To get a `repealed-reference` finding, the module defines `comma_2` and `comma_4` with `@in_force(until=...)` and a body that returns the paragraph number. Proposal: `@repealed(since=date(2014, 1, 1), by="L. 147/2013")` on a function without a body, so a reference can point at a provision whose text is gone.

## 18. A symbolic `Percent` times a symbolic `Money` can make checks `unknown`

`renovation_rate: Percent` (any of 30%, 36%, 50%) times the admitted amount turned an expense comparison into `unknown` (resource limit), even with `assume rate == 30% or rate == 36% or rate == 50%`. An enum with a `match` that returns the constant rate decides it in seconds. Proposal: the encoder could split a variable restricted to a finite set into cases.

## Workarounds used in this pack

| Workaround | Where | Why |
| --- | --- | --- |
| `year: Int` as a fact, not `today()` | `Worker`, `Business`, `gross_tax`, `rate_b` | issue 1 (tax period) |
| `floor(ratio * 10_000) / 10_000` | `tuir/art13.stone` `four_decimals` | issue 4 |
| `len(b.activities) <= 3` | two properties in `l190_2014/tests.stone` | issue 5 |
| cite on fallback `else` rules | 7 functions | issue 8 |
| `comma_1` split from `employee_detraction` | `tuir/art13.stone` | D.L. 3/2020 names comma 1 only; also lets other laws reference a single comma |
| ATECO as 4-digit `Int` | `l190_2014/all4.stone` | issue 12 |
