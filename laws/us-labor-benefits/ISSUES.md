# Language issues found writing US labor and benefits law

Found on 2026-12-13 while writing this pack (FLSA, FMLA, Social Security). The compiler was not changed. Ranked by pain: the first ones cost the most time or forced the ugliest workarounds. Each repro is a whole file: put it alone in an empty folder and run `stone check <file> --root .` (or `stone run`).

## 1. Every function touching a `Date` field needs a hand-written precondition

The solver tries every date from year -9999 to 9999, so any `add_months` or `d + n` on a record field is a `[date]` error until the function assumes a realistic range. The assumption must then be repeated in every caller and helper, and an `Optional[Date]` field needs a separate helper with a `match` because `assume` is only allowed at the top (issue 7).

```python
class Person:
    birth: Date

def adult(p: Person, on: Date) -> Bool:
    return on >= add_months(p.birth, 216)
```

```
[date] Error: a date can be invalid or out of range (years -9999 to 9999) in `adult`
   │ Note: witness: p = Person(birth=9982-03-01), on = -9999-01-01
```

Expected: no finding for real inputs without boilerplate. In this pack: `plausible(e)` is assumed in 14 functions and checks of `s206.stone`/`s207.stone`, `plausible(r)` in 7 of `s2612.stone`, plus `real_day` and `realistic_service` helpers that only exist to state a date range. Money has the same problem: the solver used a negative weekly bonus as a witness (`exempt_salary_covers_minimum_wage`) until a check assumed `job.weekly_bonus >= $0`.

Proposal: a record invariant that the checker assumes for every input value of the type and the interpreter checks on JSON input:

```python
class Employee:
    birth: Date
    hired: Date
    where date(1900, 1, 1) <= birth <= date(2200, 1, 1) and hired >= birth
```

A project-wide default (`stone check --dates 1900..2200`) would remove most of it too.

**Resolved (2026-12-13):** input dates and `today()` now lie in 1900-01-01 to 2199-12-31 for both `stone run` and `stone check` (docs/spec.md section 3, Dates); computed dates keep years -9999 to 9999. The date-range helpers and assumes of this pack are gone.

## 2. `stone check <file>` analyses every module under the root

Checking one file costs as much as checking the whole pack, because every module is loaded (good: amendments) and also analysed (not needed).

```
$ cd <empty dir with only cfr/t29/p541.stone> && time stone check cfr/t29/p541.stone
14 queries: 14 proved, 0 failed, 0 unknown        real 0.04
$ cd laws/us-labor-benefits && time stone check cfr/t29/p541.stone
14 queries: 14 proved, 0 failed, 0 unknown        real 16.93
```

Expected: about 0.04 s. Proposal: analyse only the functions of the files named on the command line (with amendments merged into them), keep loading everything. This made every edit-check cycle take 17 s.

## 3. Solver timeouts on `year(...)` of a computed date

`year(d)` alone is fine; `year(add_months(d, n) - 1)`, which is how "the year in which the individual attains age 62" is written (20 CFR 404.102: an age is reached the day before the birthday), times out even for simple monotonicity and for dead-rule queries of a rule group over it.

```python
test shifted_year_mono(a: Date, b: Date):
    assume date(1900, 1, 1) <= a <= b <= date(2100, 1, 1)
    assert year(add_months(a, 744) - 1) <= year(add_months(b, 744) - 1)
```

```
[unknown] Warning: could not decide check `shifted_year_mono`
   │ Note: timeout
```

The same check without `add_months(..) - 1` is proved. In this pack, the five rules of 416(l) over `y = year_attaining_62(p)` gave 4 dead-rule unknowns. Workaround: the rule group takes the year as an `Int` (`retirement_age_for(y)`) and a thin wrapper does the date step; `younger_never_retire_earlier` (on dates) stays `unknown`. Proposal: encode `add_months` with the day clamp as a small case split per month length, or offer `years_between`/`age_on(birth, d)` builtins with a direct encoding. Dead-rule queries could also try a concrete witness from the runs first.

## 4. Recursion is unrolled 8 deep even when the precondition bounds it

42 U.S.C. 402(w)(6)(C) defines the delayed-retirement rate for 1987-2004 from the rate of the year before: 18 steps.

```python
def rate(y: Int) -> Percent:
    assume 1986 <= y <= 2004
    if y == 1986:
        return 1% / 4
    else:
        return rate(y - 1) + 1% / 24

test positive(y: Int):
    assume 1986 <= y <= 2004
    assert rate(y) > 0%
```

```
   │ Note: a witness may need recursion deeper than 8 calls
4 queries: 3 proved, 0 failed, 1 unknown
```

Expected: proved. The depth is at most `y - 1986 = 18` from the precondition and the base case. Proposal: derive the bound from the `assume` on the decreasing argument (or a `--depth` option). Workaround: `benefit_at_70_at_least_at_62` only covers cohorts from 2005.

## 5. A dictionary constant cannot be written

The national average wage index is a published table by year. There is no dict literal.

```python
AWI = {1977: $9_779.44, 2023: $66_621.80}
```

```
[syntax] Error: unexpected character `{`
```

Workaround: an `if`/`elif` chain in `wage_index(year)` with a precondition listing the years. Proposal: allow `{k: v, ...}` constants of type `dict[K, V]`; the checker already reports missing keys.

**Resolved:** dict literals exist (spec section 6). `s415.stone` uses the constant `WAGE_INDEX`.

## 6. Nonlinear queries time out where each part alone is proved

`one_more_hour_never_pays_less` in `usc/t29/s207.stone` (more hours, same rate and bonus, never less pay) stays `unknown` even with `--timeout 60000`. The same formula with a fixed minimum wage is proved in 0.01 s, and with a date-dependent minimum wage in 1.3 s; only the full combination (regular rate = pay / hours, 778.107 rule group, five-rule `exempt`, two calls of `wages_due`) times out. Proposal: say "nonlinear arithmetic" in the note when the query has a product of two symbolic values, and share common subterms between the two calls instead of encoding `wages_due` twice. I also had to split `waiting_never_lowers_the_benefit` at retirement age: as one query it took 4-5 s, which is fragile under the 10 s default when tests run in parallel.

## 7. `assume` inside a `match` case, and no narrowing of `Optional` in expressions

```python
class Service:
    earlier: Optional[Date]

def counts(s: Service) -> Bool:
    match s.earlier:
        case None:
            return True
        case d:
            assume d >= date(1900, 1, 1)
            return d + 30 > date(2000, 1, 1)
```

```
[syntax] Error: a precondition `assume` must come at the start of the function
```

And `arrived != None and on >= arrived + 365` is a type error (`cannot add Optional[Date] and Int`). Both force a helper function per optional field (`realistic_service`, `real_day`, `child_entitlement_expired`). Proposal: narrow `x` to `T` on the right of `x != None and ...` (as Python type checkers do), and allow `assume` at the start of a `case` block.

**Resolved for narrowing:** `x is not None and ...` narrows `x` (spec section 3, Optional narrowing), and record invariants replace the helpers that stated a domain.

## 8. No membership test for enums

"Leave under subparagraph (A) or (B) of subsection (a)(1) [...] or to care for a sick parent" is three variants.

```python
rule "(f)(1)" if r.reason in [BIRTH, PLACEMENT, CARE_PARENT]:
```

```
[syntax] Error: expected `:`, found `in`
```

Workaround: `(r.reason == BIRTH or r.reason == PLACEMENT or r.reason == CARE_PARENT)`. Proposal: `x in [A, B]` for list literals of enum variants (or of any equality type).

**Resolved:** `x in [A, B]` exists (spec section 3).

## 9. No remainder operator

402(w)(6)(C): "if the calendar year [...] is not evenly divisible by 2". `%` is the percent suffix, so there is no modulo.

```python
def odd(y: Int) -> Bool:
    return floor(y / 2) * 2 != y
```

Works, but reads poorly in a statute. Proposal: a `mod(a, b)` builtin or `divisible(a, b)`.

## 10. Output of non-terminating decimals is a fraction

Spec section 8 says Number, Money and Percent are exact decimal strings. 7/24 of 1 percent prints as a fraction:

```
$ stone run usc/t42/s402.stone drc_rate --input usc/t42/s402.drc-1988.json
"7/24%"
```

`runs.json` expects `"7/24%"`, which is fine, but the spec should say so (or allow a repeating decimal form). Same for `5% / 9 * 59`, which prints `"59/180"`.

## 11. `Percent * Int` is a `Number`

"5/9 of 1 percent [...] multiplied by the number of months" is a percentage of the benefit. Stone types `5% / 9 * 59` as `Number` (`"59/180"`), following "96 percent of the length is a length". Here months are a count, not a quantity, so the result should stay a `Percent` (`32.78%`). Proposal: `Percent * Int` stays `Percent` (counts), `Percent * Number` is `Number` (quantities); or a `percent(x)` conversion.

## 12. No units for hours, workweeks, months of age

Hours worked and workweeks of leave are both `Number`; ages and retirement ages are `Int` months (`804` for 67 years). Nothing stops adding hours to workweeks or comparing an age in months with an age in years. Proposal: user-declared units (`unit Hours`, `unit Workweeks`) with the same rules as `Money`, and duration literals such as `67y`, `10mo` for ages.

## 13. No construct for versions in time or for a vacated rule

The pre-2007 minimum wage ($5.15) is no longer in 206(a)(1); it is written as one more rule with a date condition, citing the amendment note. The 2024 overtime rule (89 FR 32842) was vacated in 2024 and its text removed in 2026: Stone cannot say "this amendment was in force from 1 July 2024 until it was vacated on 15 November 2024", so it is only a comment. Proposal: `@amends(target, from=date(...), until=date(...))` where the target has a designated date parameter (`on: Date`), with the dates added to each rule's condition; the checker could then also find gaps between versions.

## 14. `stone run` rejects extra input keys; the test harness accepts them

```
$ stone run usc/t29/s206.stone minimum_wage --input usc/t29/s206.adult-2026.json
error: the input has `employer`, but `minimum_wage` has no such parameter (parameters: e, on)
```

`tests/examples.rs` reads only the parameters it needs. So one case needs one file per function signature (`s206.adult-2026.json` serves `pay_duty` only). Proposal: ignore unknown keys with a warning, or add `--allow-extra`.

## 15. The trace repeats groups and does not mark beaten rules

```
$ stone run usc/t29/s2611.stone eligible --input usc/t29/s2611.userra-exactly-7-years.json --trace
usc.t29.s2611.eligible = False
  applicable: "(2)(A)(i)"
  by "(2)(A)(i)"
  cfr.t29.p825.employed_12_months = False
    ...
  cfr.t29.p825.employed_12_months = False      <- the same group again (a second rule condition)
    ...
```

In `regular_rate` the trace says `applicable: "207(e), 778.109", "778.107"` without saying "778.109" was beaten. An `else` rule shows as "applicable" (`exempt = False, applicable: "213(a)(1)"`). Proposal: print each evaluated group once per call, mark beaten rules (`beaten by "778.107"`), and print the trace of a condition under the rule it belongs to.

## 16. Dead-rule check is `unknown` for a single unconditional `Norm` rule

Confirms `examples/ISSUES.md` issue 2 on the simplest case: one rule, no condition.

```python
def duty(x: Int) -> Norm:
    rule "a":
        return must("employer", "pay")
```

```
[unknown] Warning: could not decide dead-rule (rule "a") in `duty`
   │ Note: a witness may need Norm values are not encoded
```

A rule with no condition and no competitor is never dead; no solver call is needed.

## 17. Title VII and damages: recurring patterns

Counts below use `rg` on `*.stone` in `laws/` and `std/` on 2026-12-14. They measure code shapes, not compiler errors.

- **Optional results:** 15 matches on calls (`rg '^\s*match .*\('`). In `freelance.stone`, `match accepted_on(a, m, on):` nests `match seen(m.invoice_received, on):`. A repeated call does not inherit narrowing. In `s1981a.stone`, `limit = cap(w)` lets `if limit is None: return None` narrow the local. Guards would not remove either missing-value decision.
- **Repeated outcomes:** three functions needed grouped enum rows. `bfoq_available` in `s2000e_2.stone` needed five cases for two answers. It now says `case RACE | COLOR: return False`. The other two are `prova_massima` and `per_gruppo` in `rapporto.stone`. Listing all grounds keeps the missing-variant check.
- **Integer rows:** one uncited `if` ladder in `s32.stone`, `completed_phaseout_amount`, now matches `w.children` with `case 0:`, `case 1:`, `case 2:` and `case _:`. Keep separate `rule` citations for statutory rows such as §1981a(b)(3)(A)-(D).
- **Early returns before rules:** one new function, `passes_screen`, needs `if not damages_allowed(c) or (a.punitive > $0 and not punitive_allowed(c)): return False`. Stone rejects an `if` before a rule group. The check sits inside the (b)(3) rule, after (b)(2) rejects excluded relief.

The [Lean employer summary](https://github.com/lexifina/lean-us-law/blob/main/UsLaw/Rules/Usc/T42/N9.lean) lists 15 employees. Its [damages rows](https://github.com/lexifina/lean-us-law/blob/main/UsLaw/Rules/Usc/T42/N8.lean) list the four bands. Both omit the 20-week test in the extracted conditions. The House text requires one qualifying year. `weeks_current=19, weeks_previous=1` fails both screens. Only §2000e(b) specifies every working day.

## Workarounds used

| Workaround | Where | Issue |
| --- | --- | --- |
| `plausible`, `in_scope`, `realistic`, `real_day` preconditions | every module with dates | 1, 7 |
| rule group on the year, date step in a wrapper | `s416.retirement_age_for` | 3 |
| check restricted to cohorts from 2005 or 2022 | `s402` checks | 4, 6 |
| `floor(y / 2) * 2 != y` | `s402.drc_rate` | 9 |
| `or` chains of enum comparisons | `s2612.spouse_left`, `weeks_available` | 8 |
| ages in months as `Int` constants (`EARLY_AGE = 744`) | `s416`, `s402` | 12 |
| old rate as a dated rule citing the amendment note; vacated rule as a comment | `s206.standard_rate`, `p541` docstring | 13 |
| one JSON file per function signature | all cases | 14 |
