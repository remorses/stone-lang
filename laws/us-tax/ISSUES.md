# Language issues found while writing the US individual income tax 2025

Found on 2026-12-13 with `stone` built from this repo (debug). Ranked by pain: how much code or
time each one cost in this pack. Each has a minimal reproduction (put it alone in an empty
folder and run `stone check <file> --root .` or `stone run`), what I expected, and a proposal.
The language was not changed; the workarounds used are listed at the end.

What worked well: the whole pack (158 queries, four statutes joined in one return) checks in
about 2 seconds with **0 unknown**. Rule groups map 1:1 to rate-table rows and statute
paragraphs, `beats` reads like the law, `@amends` from a separate Public Law file works, and
the solver proved a tight bound on the effective marginal rate of a whole return (33.06%).

## 1. No way to copy a record with one field changed

**Resolved:** `replace(w, earned_income=w.earned_income + d)` (spec section 6). The pack uses it in
every check; `earn_more` and `with_more` are gone.

Every "one more dollar" property needs "the same taxpayer, but". Records have 8-14 fields.

```python
class Worker:
    filing: Filing
    earned_income: Money
    agi: Money
    # ... 10 more fields

def earn_more(w: Worker, d: Money) -> Worker:
    return Worker(filing=w.filing, earned_income=w.earned_income + d, agi=w.agi + d, ...)  # all 13 fields
```

The other form is worse: two free records plus one `assume` per field that must not differ
(`usc/t26/s24.stone`, `more_income_never_more_credit`, 4 lines of `assume g.x == f.x and ...`).
Adding a field to `Worker` silently breaks such a check: the new field is left free.

Expected: `w with earned_income=w.earned_income + d` (or `replace(w, ...)`, like
`dataclasses.replace`). In checks: `g = f with magi=f.magi + d`.

Cost here: `earn_more`, `with_more`, and three adapter functions in `return2025.stone`.

## 2. No invariants on facts: the same `assume plausible(x)` in every function

**Resolved:** record invariants (`assume` in a class body, spec section 3). `Worker`, `Family`,
`Filer` and `Household` carry them; the `plausible` helpers are gone.

A count of children is never negative, an age is 0-130, wages are not negative. Stone only
has preconditions per function, so every function that touches the record repeats it
(three `plausible` functions, used 20 times in this pack). Forgetting one gives a gap or conflict on a case
that cannot exist:

```python
class Worker:
    children: Int

def phaseout_amount(w: Worker) -> Money:
    rule "(b)(2)(A)" if w.children == 0:
        return $10_620
    rule "(b)(2)(A)" if w.children >= 1:
        return $23_350
```

```
[gap] Error: no rule of `phaseout_amount` applies
    │ Note: witness: w = Worker(filing=JOINT, children=-1, ...)
```

Expected: declare the domain once, on the type:

```python
class Worker:
    children: Int            where children >= 0
    earned_income: Money     where earned_income >= $0
```

or a `Count` / non-negative `Money` type. The checker would assume it for every value of that
type (inputs, record fields, aggregate variables); `stone run` would reject facts that break it.

## 3. Money witnesses are arbitrary rationals, sometimes printed as fractions

`Money` is an exact rational, so the solver picks amounts no return can hold:

```
witness: a = Worker(..., earned_income=$2708722/255, agi=$1416956/351, ...)
witness: h = Household(..., interest=$11,949.0001, ...), d = $1
```

Expected: witnesses printed as decimals (`$10,622.44…`), and facts of type `Money` in checks
limited to whole cents by default (a return or a contract never has $0.0001). A legal
consequence: without the cents domain, a "first cent above the limit" witness can be a
millionth of a cent.

Workaround that works (repro: `credit` with a limit of $11,950):

```python
def cents(x: Money) -> Bool:
    return floor(x * 100) == x * 100
```

and `assume cents(i) and cents(d)` in the check. Proposal: built in, on by default, with
`Money[0.001]`-style opt-out where the law uses mills.

## 4. No way to ask for the worst case: maximum, minimum, smallest witness

The most useful question for a tax drafter is "what is the highest effective marginal rate,
and where?". A `test` only answers yes/no for a bound I guess. I found 33.06% by proving
`<= 33.06% * d` and then editing the file to `33.05%` to see it fail
(`return2025.stone`, `raise_taxed_at_most_33_06_percent_below_200k`).

Expected:

```python
@bound
def worst_marginal_rate(h: Household, d: Money) -> Number:
    assume plausible(h) and d > $0 and h.wages + d <= $200_000
    maximize (balance(with_more(h, d, $0)) - balance(h)) / d
```

returning the maximum (or supremum) with a witness. Z3 has `Optimize` (`maximize`), which
covers linear objectives exactly. A `minimize d` clause on a failing check would give the
smallest witness.

## 5. Versions in time: an amendment that wins for the whole domain is reported as a dead rule

**Partly resolved:** a rule that an `@amends` rule beats whenever it applies is now the finding
`void`, and its note names the beating rule (`why: rule "Pub. L. 119-21, 70102(b)(2)" beats it`).
The `year` parameter stays: the taxable year is a fact of the return, not the date of
application that `@in_force` uses.

Pub. L. 119-21 (enacted 4 July 2025) replaced the 2025 standard deduction retroactively
("shall apply to taxable years beginning after December 31, 2024"). Modelled as the examples
do (`it/l208_2015/art1.stone`), with the old law and the amending law in separate files:

```python
# usc/t26/s63.stone
def amount_c(year: Int) -> Money:
    assume year == 2025
    rule "(c)(7)(A)(ii)" if year == 2025:
        return $15_000            # Rev. Proc. 2024-40

# pl119_21/s70102.stone
from usc.t26.s63 import amount_c

@amends(amount_c)
def s70102(year: Int) -> Money:
    rule "Pub. L. 119-21, 70102(b)(2)" if year > 2024, beats "(c)(7)(A)(ii)":
        return $15_750
```

```
[dead-rule] Warning: rule "(c)(7)(A)(ii)" of `amount_c` never applies
    │ another applicable rule always beats it
```

Three problems:

- The note does not say **which** rule beats it, nor that it comes from another file. With
  amendments from several laws the reader has to search the whole root.
- A rule superseded by an amendment is the intended effect of the amendment, not a drafting
  error. It shows up next to real dead rules with the same severity.
- To state the amendment's effective date at all, the pack threads a `year` parameter through
  six functions, each with `assume year == 2025` (the pack covers one year). There is no
  notion of "the law as in force for taxable year Y" or "as known on date D": before 4 July
  2025 the correct 2025 answer was $15,000 (withholding was computed with it).

Proposals: name the beating rules and their module in the note; report "superseded by
`pl119_21.s70102`" as info, not a warning; an implicit period context
(`@in_force(years > 2024)` on a rule, `stone run --year 2025 --as-of 2025-03-01`), so laws
do not need a `year` parameter only to say when they apply.

## 6. A quote containing double quotes gives a misleading syntax error

Amending text always quotes amounts: `by substituting "$2,200" for "$1,000"`.

```python
def f(x: Money) -> Money:
    rule "a":
        "by substituting "$2,200" for "$1,000""
        return x
```

```
[syntax] Error: a string line is only allowed first in a `def` (docstring) or a `rule` block (quote)
```

The string *is* first in the rule block; the lexer ended it at the inner quote and saw several
adjacent strings. Expected: an error pointing at the inner `"` with "use single quotes for a
quote that contains double quotes", or accept `'''...'''` / raw quotes. Workaround: single
quotes outside (`'by substituting "$2,200" for "$1,000"'`), used 6 times here.

## 7. No membership test for enums

**Resolved:** `filing in [JOINT, SURVIVING_SPOUSE]` (spec section 3), used in `s1` and `s63`.

```python
def joint_like(f: Filing) -> Bool:
    return f in [JOINT, SURVIVING_SPOUSE]
```

```
[syntax] Error: expected end of line, found `in`
```

Filing-status tests are everywhere in tax law ("a joint return or a surviving spouse", "not
married and not a surviving spouse"). Expected: `x in (A, B)` / `x not in (A, B)` for enums and
other `==` types. Workaround: `f.filing == JOINT or f.filing == SURVIVING_SPOUSE`.

## 8. Run-time precondition error shows neither the value nor the caller

```python
def amount(year: Int) -> Money:
    assume year == 2025
    return $1

def caller(year: Int) -> Money:
    return amount(year)
```

`stone run p.stone caller` with `{"year": 2024}`:

```
[assume] Error: assumption violated
   ╭─[ p.stone:2:5 ]
 2 │     assume year == 2025
```

Expected: the call chain (`caller` → `amount`) and the values (`year = 2024`), like the
checker's `precondition` finding does. The codes also differ: `assume` at run time,
`precondition` in `stone check`, for the same thing.

## 9. `stone check` does not list what it proved

The output lists failures and a count (`158 queries: 149 proved, 9 failed, 0 unknown`). To
write `checks.json` I had to infer which properties were proved from the counts.
Expected: `--verbose` (one line per query with status) or `--json`.

## 10. Witnesses print every field of large records

```
witness: a = Worker(filing=SINGLE, children=0, earned_income=$8,489.50, agi=$8,489.50,
  disqualified_income=$0, age=25, spouse_age=None, us_abode_half_year=True,
  dependent_of_another=False, qualifying_child_of_another=False, claims_911=False,
  nonresident_alien=False, lived_apart_from_spouse=False), b = Worker(... 13 more ...)
```

Most fields do not matter to the failure. Expected: fields the failing formula does not depend
on printed as `...`, or two records of the same type shown as a diff.

## 11. Small output and trace issues

- Records come out with fields in alphabetical order, not declaration order
  (`{"additional_child_credit": ..., "agi": ..., "balance": ...}` for `Outcome`, declared as
  agi, standard_deduction, taxable_income, ...). The declaration order follows the return form.
- `--trace` shows the cite of an amending rule but not its module:
  `applicable: "(c)(7)(A)(ii)", "Pub. L. 119-21, 70102(b)(2)"`.
- `--trace` shows calls whose value is unused: `additional_amount = 2000` for a filer with
  zero additional items.
- No `int(Bool)`. `count(x for x in [a, b] if x)` works as a workaround (used in `s63.stone`).

## 12. Rate tables are 28 near-identical rules

A table "Over $X but not over $Y: $B plus R% of the excess over $X" is the most common shape in
tax law. As rules, `s1.stone` has 4 tables x 7 rows, each repeating both bounds and the
base. The base amounts are redundant (each is the tax at the row's start), and a typo in one
is only caught by a property (`marginal_rate_between_10_and_37_percent` proves all of them).

Proposal: a table literal with checked continuity:

```python
SINGLE_2025 = brackets(
    "Rev. Proc. 2024-40, Table 3",
    ($0, 10%), ($11_925, 12%), ($48_475, 22%), ($103_350, 24%),
    ($197_300, 32%), ($250_525, 35%), ($626_350, 37%),
)
```

with the trace still naming the row that applied. Low priority: rules work and read like the
source.

## Workarounds used in this pack

| Issue | Workaround | Where |
| --- | --- | --- |
| 3 | none in the pack (witnesses kept as found); `cents()` tested | ISSUES only |
| 4 | prove the bound, then edit to a slightly lower one and see it fail | `tests.stone` |
| 5 | `year` parameter with `assume year == 2025` | `s63.stone`, `pl119_21/s70102.stone` |
| 6 | single-quoted quotes | `s63.stone`, `s24.stone`, `s70102.stone` |
