# Stone language issues found while encoding the lean-us-law faults

Found on 2026-12-13 with `stone check` and `stone run` (debug build). Ranked: the first ones give wrong answers or crash; the last ones are friction. Each repro is a whole file: put it alone in an empty folder and run the command shown (every `.stone` under the folder is loaded, so a broken file anywhere breaks every command).

## 1. A `test` is proved when the function it calls fails

A rule group that has a conflict or a gap for some input has no value there. A `test` over those inputs is reported **proved**, whatever it asserts:

```python
def rate(x: Int) -> Int:
    rule "a" if x >= 6:
        return 1
    rule "b" if x <= 6:
        return 2


def length(x: Int) -> Int:
    rule "a" if x > 0:
        return 1
    rule "b" if x < 0:
        return 2


test six_gives_three(x: Int):
    assume x == 6
    assert rate(x) == 3            # rate(6) is a conflict at run time


test zero_gives_three(x: Int):
    assume x == 0
    assert length(x) == 3          # length(0) is a gap at run time
```

```
[conflict] Error: rules of `rate` give different values: "a" gives 1, "b" gives 2
[gap] Error: no rule of `length` applies
10 queries: 8 proved, 2 failed, 0 unknown        <- both checks proved
```

**Expected**: both checks fail, with witnesses `x = 6` and `x = 0` and a note that the call fails there ("`rate` has a conflict"). A drafter reads "proved" as "holds for every case", and here no case satisfies the assert. The group findings are still printed, but a reader of a long report sees the check line, and `checks.json` records the check as proved.

**Proposal**: in a `test`, treat a failing call (gap, conflict, precondition, missing key, invalid date) as a failed assert. The SMT side already builds the `failed` guard of every group (`smt.rs`, `gap_guard`/`conflict_guard`); the check query can assert `not failed` as part of the property instead of assuming it. If vacuous-by-design checks are wanted, make that explicit: `assume ok(rate(x))`.

**Met in**: `usc/t25/s3803.stone`. A check "with limited damage, the number of lives alone picks one class" was proved while `risk_hazard` has a conflict at 6 lives. **Workaround**: no `test` calls a function with a known conflict; the six-lives case is shown by a run instead.

## 2. Mutual recursion overflows the interpreter's stack

`stone run` stops runaway recursion at 10,000 calls with a `recursion` error. With two rule groups and a record argument, the Rust stack overflows first and the process aborts:

```python
class L:
    individual: Bool
    n: Int
    t: Int
    a1: Bool
    a2: Bool
    a3: Bool


def a(l: L) -> Bool:
    rule "4":
        return l.individual and b(l) < 10 and l.a1 and l.t <= 25 and l.a2 and l.a3


def b(l: L) -> Int:
    rule "5":
        return l.n if a(l) else 0
```

```
$ echo '{"l": {"individual": true, "n": 4, "t": 8, "a1": true, "a2": true, "a3": true}}' > in.json
$ stone run so.stone a --input in.json
thread '<unknown>' has overflowed its stack
fatal runtime error: stack overflow, aborting          (exit 134)
```

Without the `rule` lines the same file gives `[recursion] Error: recursion deeper than 10000 calls`. **Expected**: always the `recursion` error. **Proposal**: run `eval` on a thread with a large stack (or grow it with `stacker`), or count depth in Rust frames rather than Stone calls. **Met in**: `usc/t42/s19502.stone`, `eligible_landlord`, which is the literal text of 42 U.S.C. 19502(a)(4)-(5). It cannot be listed in `runs.json` because the abort would kill the test process.

## 3. Date arithmetic with two symbolic dates times out

The checker decides `add_months` and `date(y, m, d)` alone, but times out as soon as an offer date is compared with two shifted report dates:

```python
test described_offer_is_within_the_year(offer: Date, report: Date):
    assume date(2001, 1, 1) <= report <= date(2200, 12, 31)
    assume add_months(report, -6) <= offer and offer < report
    assert add_months(report, -12) <= offer            # true: unknown (timeout)


test offer_in_some_annual_report(offer: Date, month: Int, day: Int):
    assume 2001 <= year(offer) <= 2199
    assume 1 <= month <= 12 and 1 <= day <= 28
    assert any(add_months(date(y, month, day), -6) <= offer and offer < date(y, month, day) for y in [year(offer), year(offer) + 1])
                                                       # false: unknown (timeout)
```

Both are `unknown` after the default 10 s, and still after `--timeout 120000`. `add_months(report, -12) <= add_months(report, -6)` alone is proved in a few seconds. **Expected**: proved and failed. **Proposal**: `add_months` is built from `days_from_civil` with divisions by constants (`smt.rs`); keep a date's `(year, month, day)` as symbolic integers next to its day number, so month shifts and `year()` are linear on the triple, and add the facts the solver keeps rediscovering (`add_months` is monotone in both arguments; `add_months(d, -n) < d` for `n > 0`). **Met in**: `usc/t12/s635i_3.stone`. **Workaround**: the check takes a report date and the previous report as `add_months(report, -12)`, with no `date(...)` or `year()`; it fails with a witness in about 5 s. A second check (the 6-month window lies inside the year) was dropped as `unknown`.

## 4. No way to ask whether a circular definition has a consistent reading

Statutes often define two terms through each other (lean-us-law lists 25 such faults). Stone rejects the literal encoding as a `cycle`, which is right, but then the interesting question is out of reach: does the pair of definitions have exactly one consistent reading for these facts? For 42 U.S.C. 19502 it has none when a landlord owns 10 or more candidate properties.

**Workaround** (`usc/t42/s19502.stone`): a hand-written `eligible_if(l, assumed: Bool)` that evaluates (4) with the landlord's own status taken as `assumed`, and two checks:

```python
test some_reading_is_consistent(l: Landlord):
    assert eligible_if(l, True) or not eligible_if(l, False)        # failed: 10 properties

test at_most_one_reading_is_consistent(l: Landlord):
    assert not (eligible_if(l, True) and not eligible_if(l, False))  # proved
```

This only works because the unknown is one `Bool`, and the code must restate (4) by hand, so it can drift from the literal version. **Proposal**: a decorator for definitions meant as fixed points, for example `@fixpoint` on a group of mutually recursive `Bool`/enum functions. `stone check` would report `no-fixpoint` (witness facts with no consistent assignment) and `many-fixpoints` (facts with two), and `stone run` would return the unique fixed point or fail with one of those codes. Over finite types, the SMT encoding is one fresh variable per call with the constraint `v == body[v]`.

## 5. Preconditions must be copied into every caller; records cannot carry invariants

**Resolved:** record invariants (`assume` in a class body, spec section 3). `Shift`, `Landlord`,
`Jurisdiction`, `Vessel`, `Vehicle` and `Dam` carry them; no check repeats them.

A precondition holds only for the function that states it. Every caller and every `test` must repeat it, or the checker reports a `precondition` finding:

```python
class Shift:
    start: Int
    minutes: Int


def night_differential(s: Shift) -> Int:
    assume 0 <= s.start < 1440 and 0 < s.minutes <= 720
    return s.minutes


def hourly_pay(s: Shift) -> Int:
    return night_differential(s)        # [precondition] witness: start=-1, minutes=721
```

In this pack the same `assume` is written 5 times in `usc/t42/s19502.stone` and 3 times in `usc/t5/s5343.stone`. The facts are about the record (a shift starts within the day; each property has at least one unit), not about one function. **Proposal**: allow `assume` lines in a `class` body as invariants. The checker assumes them for every value of the type, `stone run` validates them when it reads the JSON input (error `invariant`), and record construction in code is checked like a call.

## 6. No modulo and no time of day

`%` after a number is a percent, so there is no modulo:

```python
def end_of_shift(start: Int, minutes: Int) -> Int:
    return (start + minutes) % 1440
```

```
[syntax] Error: `%` must follow a number, like `24%`; there is no modulo operator
```

Laws about shifts, opening hours and quiet hours use windows that wrap around midnight ("between 11 p.m. and 8 a.m."). **Workaround** (`usc/t5/s5343.stone`): minutes counted from noon of the first day, shifts limited to 12 hours, and each window written twice (first and second day). **Proposal**: a `mod(a, b)` builtin for `Int` (linear for constant `b`, as `days_from_civil` already does), or better a `Time` type with `time(23, 0)` and a builtin `minutes_between(start, length, from_, to)` that handles the wrap.

## 7. One witness per finding, and no way to aim it

A rule-group conflict is reported once, with whichever witness the solver finds first. For 25 U.S.C. 3803 it reports "1 life, extensive property damage" (the overlap of the two "or" branches), not the "six lives" case that the reader needs to see. Asking for the second case is impossible: a `test` over the conflicting function is vacuous (issue 1), and the group cannot be restricted from outside.

**Proposal**: report one witness per pair of conflicting rules, and allow a check to assert that a call succeeds: `assert ok(risk_hazard(d))` with `assume d.damage == LIMITED` would fail with witness `lives_at_risk = 6`. **Workaround**: a run case (`usc/t25/s3803.six-lives.json`).

## 8. A proposed fix cannot sit next to the law

Every `.stone` under the root is loaded, so an `@amends` always applies. A drafter who wants to check that one word fixes 10 U.S.C. 4864(k)(2) (`beats "(k)(2)(A)"`) has to enact the fix for the whole pack:

```python
# fix.stone
def a(x: Int) -> Bool:
    rule "A" if x > 0:
        return False
    rule "B" if x > 10:
        return True

# whatif.stone
from fix import a

@amends(a)
def proposed(x: Int) -> Bool:
    rule "B, fixed" if x > 10, beats "A":
        return True
```

`stone check fix.stone` no longer reports the conflict of `fix.stone` (only its gap at `x = 0`): the proposal in another file silently changed the law under test. **Proposal**: scenario amendments, for example `@amends(a, scenario="fix")`, ignored unless `stone check --scenario fix`; or `stone check --exclude whatif.stone`. **Met in**: `usc/t10/s4864.stone`, `usc/t11/s362.stone`; the fixes are only described in docstrings.

## 9. Faults about who must act cannot be checked

Many lean-us-law contradictions are about the holder of a duty (10 U.S.C. 4173(c)(1)(C) and (d)(1) give the same plan to two officials; 2 U.S.C. 1382(c)(6) gives removal to the Chair in (A) and to the Speaker in (B)). In Stone that is two rules returning different `Norm` values, and the solver does not encode `Norm`:

```python
def plan_duty(year: Int) -> Norm:
    rule "(c)(1)(C)":
        return must("Director", "complete the quadrennial strategic plan")
    rule "(d)(1)":
        return must("Under Secretary", "complete the quadrennial strategic plan")
```

```
[unknown] Warning: could not decide conflict (rule group) in `plan_duty`
   │ Note: a witness may need Norm values are not encoded
```

`stone run` does report the conflict. There is a second problem: a rule group returns one value, but duties add up. "The Director must" and "the Under Secretary must" are not a conflict unless the law says only one of them may. **Proposal**: encode `Norm` as a datatype (kind, who, action, by, else) so equality is decidable; and a rule-group mode that collects (`-> list[Norm]` with every applicable rule contributing), plus a check for "two holders of an exclusive duty". This is why no "who acts" fault is in this pack.

Faults that are about words, not logic, are also out of reach: 42 U.S.C. 3154g(a)(2)(A) ("The term 'eligible recipient' means an eligible recipient") and 43 U.S.C. 2902(9) ("Secretary means the Secretary") define a word by itself. In Stone that is an opaque `Bool` fact or `def f(x) -> Bool: return f(x)`, which only restates the cycle; there is nothing for the solver to find.

## 10. Optional values need a `match` for every comparison

`t != None and t >= 100` is a type error (`>=` ... not `Optional[Number]`): there is no narrowing after a `None` test. 46 U.S.C. 2101(55) compares an optional alternate tonnage twice, so it needs two helper functions with a `match` each (`at_least_100_tons`, `less_than_100_tons`). **Proposal**: narrow `x` to `T` on the right of `x != None and ...` and in the `if` branch of `if x != None:`, like Python type checkers do.

## 11. Small inconsistencies

- A broken precondition is error code `assume` at run time and `precondition` in `stone check`; the spec names neither code for runs. One code (`precondition`) for both would let `runs.json` and `checks.json` use the same word.
- Enum values print as `Hazard.HIGH` in a run-time conflict and as `HIGH` in a checker witness and in run output.
- Witnesses tend to be degenerate: `formula_amount=$0`, an offer exactly 12 months before the report, a shift of exactly 12 hours. They are correct, but a typical case reads better (the solver could be asked to minimize distance from a typical value, or to prefer interior points).

## Workarounds used in this pack

| Workaround | Where | Issue |
| --- | --- | --- |
| No `test` over a function with a known conflict; runs show the conflict cases | `usc/t25/s3803.stone` | 1, 7 |
| Literal circular functions kept for the `cycle` finding but not run | `.compile-errors/s19502.stone` | 2 |
| Report date and `add_months(report, -12)` instead of `date(y, m, d)` and `year()` | `usc/t12/s635i_3.stone` | 3 |
| `eligible_if(l, assumed)` restates (4) to test both readings | `usc/t42/s19502.stone` | 4 |
| `between_reports` states the annual period of (g)(1) for the check | `usc/t12/tests.stone` | 3 |
| Minutes from noon, windows written twice, shifts of at most 12 hours | `usc/t5/s5343.stone` | 6 |
| Facts as counts (`candidate_properties: Int`), not lists, so the checker stays exact | `usc/t42/s19502.stone` | lists over 3 items are `unknown` (examples/ISSUES.md) |
| Two copies of the rule group for two readings of "between one and six" | `usc/t25/s3803.stone` | none: a `Bool` parameter would also work |
