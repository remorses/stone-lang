# Language issues found while writing it-civil

Found on 2026-12-13 with `stone run` / `stone check` (debug build). Ranked by pain: how much
each one changed or bloated the law code. Each repro works alone in an empty folder with
`stone check a.stone --root .` unless noted.

## 1. No domains on fields: `assume realistic(x)` in every function

**Resolved (2026-12-19):** record invariants. `Family`, `Estate`, `Received`, `Claim` and `ServiceYear` state their domains in the class body; the `realistic`/`plausible` helpers are gone. The two `unknown`s of `fund_after` and `tfr` (issue 8) went with them.

Counts of people are `Int`, so the solver tries `parents = -3`. Every function of
`cc/art565.stone` starts with `assume realistic(f)` (8 times), every check repeats it, and an
`Optional[Date]` field needs a `match` to bound it (`realistic` in `cc/art1284.stone`, added after
the checker found `judicial_demand = -9999-01-01` making `d - 1` invalid).

```python
class Family:
    parents: Int        # 0, 1 or 2

def each_parent(f: Family) -> Number:
    assume 0 <= f.parents <= 2       # repeated in every caller and every test
    return 1 / 2 if f.parents == 2 else 1
```

Expected: say it once, on the type. Proposal: `parents: Int in 0..2`, `capital: Money >= €0`,
or a record `invariant` block; `run` rejects facts that break it, `check` assumes it for every
value of the type (inputs, list elements, optional payloads).

## 2. Optional values cannot be narrowed in rule conditions

**Resolved:** `is None` / `is not None` narrow in rule conditions, also on a field. `Claim.agreed_rate` is an `Optional[Percent]`.

```python
def rate(agreed: Optional[Percent], legal: Percent) -> Percent:
    rule "1284 c. 3" if agreed != None and agreed > legal:   # type error: `>` on Optional[Percent]
        return agreed                                         # type error: expected Percent
    rule "1284 c. 1" else:
        return legal
```

`match` cannot sit inside a rule group, so "the parties set a rate" became two fields,
`has_agreed_rate: Bool` and `agreed_rate: Percent` (ignored when false): a sentinel that the
types no longer protect. Proposal: flow narrowing after `x != None and ...` in a condition and
its body, or a binding form `rule "c" if agreed is r and r > legal:`.

## 3. A ratio cannot become a Percent, and `Percent * Int` is a Number

Art. 2120 c. 4: "1,5 per cento in misura fissa e [...] 75 per cento dell'aumento dell'indice".

```python
def rate(start: Number, end: Number) -> Percent:
    return 1.5% + 75% * (end / start - 1)      # type error: Percent + Number
```

There is no `Number -> Percent` conversion, and `1.5% * months / 12` is a Number. Workaround in
`cc/art2120.stone`: the rate is a `Number`, and `1.5% * 1` turns the fixed part into a Number.
Proposal: builtins `percent(x: Number) -> Percent` and `fraction(p: Percent) -> Number`; or make
`Percent * Number` a Percent when both sides are rates (the "96% of a length" rule fits Money and
lengths, not rates).

## 4. No law in time: versions, textual amendments, deadlines

- L. 190/2014 replaced the words "11 per cento" with "17 per cento" in D.Lgs. 47/2000 art. 11.
  `@amends` can only add a rule that beats "11 c. 3", so the old quote stays in the base law and
  the start date is a hand-written `year >= 2015` (`l190_2014/art1.stone`).
- Art. 1284 c. 4 applies to proceedings from 11 December 2014: another hand-written condition.
- D.Lgs. 154/2013 changed art. 537-581 for successions opened from 7 February 2014. Encoding the
  old text needs an `opened: Date` fact and a condition on every rule; not done.
- Each of 21 decree rules repeats `beats "1284 c. 1, third sentence"`.

```python
@amends(substitute_tax_rate)
def comma_623(year: Int) -> Percent:
    rule "L. 190/2014, art. 1, c. 623" if year >= 2015, beats "11 c. 3":
        return 17%
```

Proposal: `@amends(f, replaces="11 c. 3", from=date(2015, 1, 1))` that swaps the value and
quote of a cited rule from a date, against one designated "time of the facts" argument, and a
group-level default `beats` for amendments that all override the same rule.

## 5. The trace does not show arguments and repeats subtrees

`stone run cc/art565.stone shares --trace` (a function since replaced by one function per heir)
printed `spouse_inherits = True` 4 times under each `spouse_share`, because each rule condition
calls it; one run printed over 100 lines for 8 numbers. In recursion the year is invisible:

```
cc.art1284.legal_rate = 1.6%
  by "1284 c. 1, third sentence": "... rimane invariato per l'anno successivo."
  cc.art1284.legal_rate = 1.6%          <- for which year?
    by "D.M. 10 dicembre 2025 (G.U. n. 289, 13.12.2025)"
```

Proposal: print `legal_rate(year=2026) = 1.6%`, evaluate pure calls once per argument tuple
and print them once (later uses as `= 1.6% (see above)`).

## 6. Checking one small file analyzes the whole root (25-30 s)

`stone check l190_2014/art1.stone` (17 lines, 1 query) takes about 29 s in this pack, the same
as checking everything (223 queries). Every per-file check during development cost half a
minute. Proposal: analyze only the requested files plus the functions they reach (amendments
included), and cache proved queries by a hash of their SMT text.

## 7. Nonlinear interest formulas time out unless the year is fixed

```python
test one_year(c: Claim, y: Int):
    assume ... and year(c.start) <= y <= year(c.end) and 2025 <= y <= 2026
    assert interest_in_year(c, y) <= legal_rate(y) * c.capital   # unknown: timeout
```

`capital * rate(y) * days / days_in_year` multiplies symbolic values. With `y == 2026` it is
proved. The note says only "timeout". Proposal: when a factor is an `if`-chain over a small
finite domain (the rate by year), split the query per branch; say "nonlinear arithmetic" in
the note.

## 8. `all(P(x) for x in xs)` does not give `P(xs[i])`

```python
def f(x: Int) -> Int:
    assume x >= 0
    return x

def g(xs: list[Int], n: Int) -> Int:
    assume 0 < n <= len(xs)
    assume all(x >= 0 for x in xs)
    return f(xs[n - 1])          # unknown: "a witness may need lists longer than 3 items"
```

Same family as `examples/ISSUES.md` #1 (range). Here: `fund_after` and `tfr` in
`cc/art2120.stone` (3 unknowns), and `interest` in `cc/art1284.stone` (`range`, 2 unknowns, with
note "timeout"). Proposal: encode `all` as a quantifier over indexes and instantiate it at the
index terms of the query. It also pushed the succession model to counts instead of a list of
heirs (degree, line, representation), because lists are checked only up to 3 items.

## 9. Ground checks with deep recursion are unknown

```python
def g(n: Int) -> Int:
    if n <= 0:
        return 0
    else:
        return g(n - 1)

test far():
    assert g(30) == 0       # unknown: "recursion deeper than 8 calls"
```

`legal_rate(2050) == 1.6%` is the same. A check without inputs can be decided by running it.
Proposal: evaluate ground terms with the interpreter before unrolling.

## 10. Missing builtins for dates and tables

- ~~`max(a, b)` and `min` reject `Date`~~: they take dates now; `later` and `earlier` are gone.
- No modulo and no weekday: `is_sunday` in `mef/saggio_legale.stone` uses
  `n - 7 * floor(n / 7) == 0`. Deadlines in Italian law move past Sundays and holidays
  (art. 2963 c. 3 c.c., art. 155 c.p.c.); a `weekday(d)` and a holiday list are needed.
- ~~No dict literal~~: dict literals exist now (not needed by this pack any more).
- No `days_in_year`: written as `date(y, 12, 31) - date(y - 1, 12, 31)`.

## 11. Output of exact fractions is not documented

`stone run` prints `"13112/73"` for 179.616...; `docs/spec.md` section 8 only shows decimal
strings, and input `"1/3"` is accepted but not documented. A judge needs euro and cents.
Proposal: document the fraction form; add `--decimals 2` for display only; keep JSON exact.

## 12. Smaller points

- Run error code for a broken precondition is `assume`; the checker kind is `precondition`;
  spec section 8 lists no codes.
- Witnesses print `$` in euro modules (`examples/ISSUES.md` #3), in every witness here.
- Bindings before a rule group are evaluated even when only one rule uses them, so
  `by_head = rest * units / (units + sibling_units(f))` in `ascendants_part` must be safe for
  every family (`units` is never 0 there by construction).

## Workarounds used

| Problem | Workaround | Where |
| --- | --- | --- |
| Percent from ratio (#3) | rates as `Number`; `1.5% * 1` | `cc/art2120.stone` |
| textual amendment (#4) | rule that beats the old one, explicit `year >= 2015` | `l190_2014/art1.stone` |
| nonlinear timeout (#7) | check one year only (`y == 2026`) | `cc/art1284.stone` |
| list checks (#8) | heirs as counts by stock, not a list of persons | `cc/art565.stone` |
| weekday (#10) | `floor` for modulo | `mef/saggio_legale.stone` |
