# Language issues found while writing it-penal-admin

Found on 2026-12-13 with `stone` built from this repo. Ranked by pain. Each issue has a minimal repro: put the file(s) alone in an empty folder and run the command there.

| # | Issue | Pain |
| --- | --- | --- |
| 1 | No in-force dates, repeals or versions | blocks the DVNS cases, the 2024/2025 reforms, art. 2 c.p. |
| 2 | Money has no legal rounding; thirds print as fractions | every night fine, every fraud fine |
| 3 | One module that does not compile stops the whole root | forced a hidden folder |
| 4 | References name functions, not provisions | renumbering (649-bis), missing commi, relative amendments |
| 5 | Recursion unrolled 8 deep, no `pow` | art. 63 c. 2 cascade |
| 6 | ~~`Optional[Record] != None` is a type error~~ (resolved: `is not None`) | contradicts spec section 3 |
| 7 | Rules only at the top level of a function | extra helper functions |
| 8 | No `Duration`, no time of day, no legal period computation | suspensions, "dopo le ore 22", "entro tre anni" |
| 9 | Preconditions from `all(...)` not used inside aggregates | 4 unknowns |
| 10 | Quotes: adjacent strings join without a space; one quote per rule | rules citing three laws |
| 11 | `stone check <file>` analyses the whole root | 8.7 s for a 3-query file |
| 12 | Error kinds and messages: `assume` vs `precondition`, no "did you mean" | runs.json, debugging |
| 13 | Witnesses: odd values, `$` in euro modules | reading reports |
| 14 | `else` and "no violation" rules need a cite | `"99" else`, `"142 c. 1"` |
| 15 | `stone check` does not print the names of proved checks | writing checks.json |

## 1. No in-force dates, repeals or versions

**Resolved (2026-12-19):** `@in_force`, `@repeals`, `today()` and `--at` exist. The DVNS modules now use `@in_force(until=...)` for repeals and suppressions, and the checker reports E00908 as `repealed-reference` and E00038 as `spent-amendment`; E00026 gives no finding. The `on: Date` facts are gone. Still open: `at(d, expr)` (art. 2 c. 4 c.p.), versions of art. 640 and 142 (their older texts were not read), and decree-updated amounts. `Speeding.on` stays a fact: the text applied is the one in force on the day of the violation, a class invariant.

Italian law is read "vigente al" a date. Normattiva shows every article in versions with a start and an end ("in vigore dal 24-12-1998 al 31-12-2026"), and a repeal is just the next version ("ARTICOLO ABROGATO DAL ..."). Stone has one timeless text per function. Workaround used everywhere in this pack: the window as a precondition.

```python
REPEALED_FROM = date(2027, 1, 1)

def compensation_limit(year: Int, on: Date) -> Money:
    assume 1998 <= year <= 2000         # "fino all'anno 2000"
    assume on < REPEALED_FROM           # D.Lgs. 33/2025 as amended by D.L. 200/2025
    rule "25 c. 2":
        return round(€500_000_000 / 1936.27, 2)
```

This catches a call outside the window as a `precondition` finding (E00908). It cannot express:

| Real case | Needed |
| --- | --- |
| E00908: repeal of art. 25 set by D.Lgs. 33/2025, date moved to 2027 by D.L. 200/2025 | a repeal written in the repealing law, with a date another law can amend |
| E00026: D.L. 97/2004 art. 5 "per l'anno 2004", extended four times to 2008 | an end date amended by later laws (proroghe); a citing law whose window ended is dead letter, not broken |
| E00038: D.Lgs. 99/2004 art. 6 c. 12 amends an annex of an article suppressed in 2005 | an amendment that is spent when its target is repealed |
| art. 142 CdS: c. 8 second sentence and c. 6-ter only since 14-12-2024 | two versions of one function, chosen by the date of the facts |
| art. 640 c.p.: 61 n. 5 moved from c. 2 n. 2-bis (1-5 years) to a new c. 3 (2-6 years) on 12-4-2025 | art. 2 c. 4 c.p.: the version most favourable to the accused between the fact and the judgment |
| art. 51 c. 4 L. 449/1997: repealing act dated 29-3-2012, effective 18-5-2012 | the act date and the effective date are different things (DVNS uses the first) |
| art. 69 c. 4 c.p.: 15 partial annulments by the Corte costituzionale ("nella parte in cui") | an amendment with effect from the start (ex tunc) |
| art. 195 c. 3 CdS: amounts updated every two years by decree, updates suspended 2023-2026 | values that change by date without a new text |

Every function today must carry an `on: Date` fact and repeat the window as `assume`. An `@amends` rule cannot carry a precondition, so the E00038 amendment runs under the target's window and nothing marks it as spent.

### Proposal

A time of application, implicit in every evaluation, and windows on functions, rules and amendments.

```python
# it/dlgs241_1997/art25.stone
@in_force(from_=date(1998, 12, 24))         # no `until`: a repeal elsewhere ends it
def compensation_limit(year: Int) -> Money:
    rule "25 c. 2" if year <= 2000:         # the sunset is part of the text, not a repeal
        return round(€500_000_000 / 1936.27, 2)
```

```python
# it/dlgs33_2025/abrogazioni.stone: a repeal is a rule group returning the date
@repeals(it.dlgs241_1997.art25)             # a module, a function, or one cite: art25.compensation_limit["25 c. 2"]
def from_date() -> Date:
    rule "D.Lgs. 33/2025":
        return date(2026, 1, 1)

# it/dl200_2025/art1.stone: moving the date is an ordinary amendment
@amends(it.dlgs33_2025.abrogazioni.from_date)
def postponed() -> Date:
    rule "D.L. 200/2025", beats "D.Lgs. 33/2025":
        return date(2027, 1, 1)
```

```python
# versions: the same function twice in one module, with windows that must tile time
@in_force(until=date(2025, 4, 12))
def special_frame(f: Fraud) -> Penalty: ...         # 640 c. 2 n. 2-bis: 1-5 years

@in_force(from_=date(2025, 4, 12))                  # D.L. 48/2025
def special_frame(f: Fraud) -> Penalty: ...         # 640 c. 3: 2-6 years
```

Semantics:

- `today()` is the date of application. `stone run --at 2026-12-08` sets it (default: an `at` key of the input). Each call evaluates the version in force at `today()` (tempus regit actum).
- `at(d, expr)` evaluates `expr` as of `d`. Art. 2 c. 4 c.p. becomes ordinary code: `lighter(at(f.committed, frame(f)), frame(f))`.
- A call to a function, or an amendment of a function, not in force at `today()` is a run-time error `repealed`, like a failed precondition today.

Checker, with `today()` symbolic (between the earliest `from_` and 2200, or fixed by `--at`):

| Finding | Condition | Case |
| --- | --- | --- |
| **repealed-reference** (error) | a function in force at `t` calls one not in force at `t`; witness `t` | E00908 at 2027-01-01 |
| **spent-amendment** (warning) | an `@amends` in force at `t` whose target is repealed at `t` | E00038 from 2005-06-30 |
| **version-gap** / **version-overlap** | the windows of one function leave a day uncovered, or overlap | the 2024 and 2025 reforms |
| no finding | the citing function's own window ends before the repeal | E00026: dead letter, not an error |
| **unknown-provision** (error) | `art22["22 c. 3-ter"]` names a cite no version ever had; lists the versions | E00564 |
| **shifted-reference** (warning) | a cite resolves to different provisions at the citing law's enactment and at `t` | 649-bis: "640 c. 3" was the querela clause until 2025-04-11 |

The last two need issue 4: rules with stable identities and cites that can be renumbered. Act identity belongs here too: a module header such as `act("decreto-legge", date(2005, 5, 31), 90)` checked against its path, so a citation `act("decreto-legge", date(2005, 6, 31), 90)` is an invalid date (D004), and an existing date with the wrong number gives "no such act; did you mean ...".

## 2. Money has no legal rounding; thirds print as fractions

```python
def night(fine: Money) -> Money:
    rule "195 c. 2-bis":
        return fine * 4 / 3
```

```
$ stone run a.stone night --input '{"fine": 173}'      # via a file
"692/3"
```

Expected: spec section 8 says Money is an exact decimal string. A third is not a decimal, so the output is a fraction no one can pay. Italian law rounds in four different ways, all met in this pack:

| Rule | Where |
| --- | --- |
| drop the decimals (floor to the euro) | lire sanctions, D.Lgs. 213/1998 art. 51 c. 3 |
| round to the euro, 50 cents up | CdS art. 195 c. 3-bis (biennial update) |
| round to the cent | other lire amounts (Reg. (CE) 1103/97) |
| not said | night +1/3, 30% reduction, art. 63 increases (practice: cents) |

Proposal: print a non-terminating Money as a rounded decimal plus the exact value (`"230.67 (692/3)"`), add `round_cents(x)` and `round(x, 0, mode=HALF_UP | DOWN)` for Money, and a checker lint when a function returning Money can produce a non-terminating value with no rounding on the path. Workaround: none; the fractions are in runs.json.

## 3. One module that does not compile stops the whole root

```python
# a.stone
def f(x: Money) -> Money:
    return x
```

```python
# b.stone
from a import g
```

```
$ stone run a.stone f --input in.json
[name] Error: module `a` has no `g`
```

Expected: `a.stone` runs; `b.stone` is not imported by it. A pack of laws always has a draft or a law under repair; an invalid date in one decree blocks every other law. Also, a test cannot say "this file must fail with `name`". Proposal: load the unrelated modules lazily for `run` (only imports and their `@amends` closures), report errors of other modules as warnings, and accept `"expect": [{"kind": "name"}]` in checks. Workaround: the two compile-error cases sit in `.compile-errors/`, which the loader skips because the name starts with a dot.

## 4. References name functions, not provisions

A law cites a comma; Stone imports a name. Three consequences met here:

- **Missing comma.** E00564 cites "articolo 22, comma 3-ter". The only way to say it is an invented name (`from it.dlgs82_2005.art22 import decree_comma_3_ter`); the error is a name error, not "comma 3-ter does not exist in any version of art. 22".
- **Renumbering.** Art. 649-bis cites "640, terzo comma". After D.L. 48/2025 inserted a paragraph, the label points to another provision. Stone has no stable identity behind a cite, so the shift is invisible; the workaround encodes today's meaning by hand and lets the checker find the dead rule.
- **Relative amendments.** "Il numero dei produttori è ridotto del cinquanta per cento" (E00038) and "aumentata di un terzo" amend a value. An `@amends` rule cannot read the target's result (that would be a cycle), so the annex number is repeated:

```python
@amends(minimum_members)
def comma_12(o: Organisation) -> Number:
    rule "99/2004, 6 c. 12", beats "27 c. 1":
        return o.annex_minimum * 50%        # wanted: previous() * 50%
```

Proposal: cites as first-class references (`art22["22 c. 5"]` evaluates that rule; unknown cites are errors), `previous()` inside an amending rule meaning "the value the group gives without this rule", and versioned cites from issue 1 to detect shifts.

## 5. Recursion unrolled 8 deep, no `pow`

Art. 63 c. 2 applies each increase on the result of the one before: (4/3)^n.

```python
def power(f: Number, n: Int) -> Number:
    assume 0 <= n <= 20
    if n == 0:
        return 1
    return power(f, n - 1) * f

test grows(n: Int):
    assume 0 <= n <= 9
    assert power(2, n) >= 1
```

```
[unknown] Warning: could not decide check `grows`
   │ Note: a witness may need recursion deeper than 8 calls
```

Expected: proved; the precondition bounds the depth to 10. Proposal: unroll up to the bound a precondition proves, and a builtin `pow(x, n)` for `Int` exponents. Workaround: `plausible` in `art640.stone` limits each kind of circumstance to 6.

## 6. `Optional[Record] != None` is a type error

**Resolved:** `accessory(s) is not None` works; `has_accessory` is gone.

```python
class A:
    x: Int

def f(a: Optional[A]) -> Bool:
    return a != None
```

```
[type] Error: cannot compare `Optional[A]` values with `!=`
```

Spec section 3: "`x == None` is allowed for optionals." Workaround: a `match` in a helper (`has_accessory` in `art126bis.stone`).

## 7. Rules only at the top level of a function

```python
def f(x: Optional[Int]) -> Int:
    match x:
        case None:
            return 0
        case v:
            rule "a" if v > 0:
                return v
            rule "a" else:
                return 0
```

```
[rule] Error: a rule group must be at the top level of a function body
[return] Error: `f` does not return a value on every path
```

The second error is noise caused by the first. Rules inside a `case` are natural for "if there is an accessory sanction, double it (142 c. 11)". Workaround: a helper function per branch (`heavy` in `art142.stone`).

## 8. No `Duration`, no time of day, no legal period computation

- A licence suspension is "da quindici a trenta giorni" or "da uno a tre mesi"; a month is not 30 days. Workaround: a record `Duration(months, days)`; the revocation case needs a fake `Duration(0, 0)`.
- Night is "dopo le ore 22 e prima delle ore 7". Workaround: `minute: Int`.
- "Entro i primi tre anni dal rilascio": the anniversary is included or not depending on the counting rule (dies a quo non computatur). `add_months` gives the day, the comparison is left to the author. Proposal: a `Duration` type with `date + duration`, a `Time` type, and a builtin `term_ends(start, months=36)` documenting the rule of art. 2963 c.c. / art. 155 c.p.c.

## 9. Preconditions from `all(...)` not used inside aggregates

```python
def g(x: Int) -> Int:
    assume x > 0
    return x

def f(xs: list[Int]) -> Int:
    assume all(x > 0 for x in xs)
    return sum(g(x) for x in xs)
```

```
[unknown] Warning: could not decide precondition (call) in `f`
   │ Note: a witness may need lists longer than 3 items
```

Expected: proved for any length: the element satisfies the `all`. Same family as examples/ISSUES.md issue 1. Four unknowns in `art142.combined`.

## 10. Quotes: adjacent strings join without a space

```python
def q(x: Int) -> Text:
    rule "x":
        "first" "second"
        return "ok"
```

The trace shows `"firstsecond"`. Python semantics, but a rule that cites three laws (lire conversion: L. 603/1961, L. 689/1981, D.Lgs. 213/1998) needs three quotes. Proposal: a list of quotes, each optionally with its cite (`"..." @ "L. 689/1981, art. 113"`). Workaround: one string with `[...]`.

## 11. `stone check <file>` analyses the whole root

`stone check it/dlgs241_1997/art25.stone` reports 3 queries and takes 8.7 s, about the time of checking all 14 files (7.6 s). The whole program is analysed and the findings filtered by file. Also, the findings of an amendment are reported only with the file that holds it: `stone check it/cp/art640.stone` does not show that the 649-bis rule merged into `ex_officio` is dead. Proposal: analyse only the given modules plus the rules merged into their groups, and report those.

## 12. Error kinds and messages

- A broken precondition is `[assume]` at run time and `[precondition]` in check. runs.json must use `"error": "assume"`.
- At run time the message is "assumption violated" with the location of the `assume`, not the call that broke it nor the values.
- `module ... has no decree_comma_3_ter` could list the names it has (`decree_comma_5`).

## 13. Witnesses

- Odd values: `Refund(year=2001, on=6647-06-06)`, `on=1970-01-01`, a 5 km/h limit, `date(y, 6, 31)` reported with `y = 0` (every year fails). Preferring values near the other constants of the program (or near today) would read better.
- `amount=$0` in euro modules: examples/ISSUES.md issue 3.

## 14. `else` and "no violation" rules need an invented cite

**Status (2026-12-19):** `"no recidiva"` became `rule "99" else` (art. 99 adds nothing without recidiva). `"142 c. 1"` stays: speed within the c. 1 limit is no violation.

A rule for "no recidiva" or "the limit is respected" has no article; `rule "..." else:` still needs a cite. Proposal: allow `otherwise:` without a cite, shown in the trace as "no provision applies".

## 15. `stone check` does not print the names of proved checks

Only counts (`55 queries: 55 proved`). To write `checks.json` I had to assume that every unlisted check was proved. Proposal: `--verbose` listing every query with its result.

## Workarounds used

| Workaround | Where | For issue |
| --- | --- | --- |
| fractions left in runs.json | `art640`, `art142`, `art202` | 2 |
| `.compile-errors/` hidden folder | E00564, D004 | 3 |
| `Fraud` invariant: at most 6 circumstances per kind | `art640.stone` | 5 |
| helper function per branch | `art142.heavy` | 7 |
| `Duration` record, minutes after midnight | `art142.stone` | 8 |
| one quote with `[...]` | `pene.lire_code_fine` | 10 |
