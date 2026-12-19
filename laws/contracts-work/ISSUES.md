# Stone issues found while writing two employment contracts

Found on 2026-12-13 while writing the CCNL Terziario employment contract and the California offer letter of this pack. Ranked by how much they hurt contract work. Every repro was run alone in an empty folder with `stone check <file> --root .` (or `stone run`) and gave the output shown.

| # | Issue | Area |
| --- | --- | --- |
| 1 | A law cannot override clauses once for every contract | law vs contract |
| 2 | No primitive for state over time: balances, events, folds | time, events |
| 3 | Obligations have no lifecycle: conditions, per-day penalties, discharge | norms |
| 4 | No durations, calendars or month arithmetic beyond `add_months` | dates |
| 5 | The checker times out on date decoding and needs date-range boilerplate | checker |
| 6 | Money prints as fractions (`"100/3"`) | money |
| 7 | Lists cannot be concatenated, filtered or hold optional items | lists |
| 8 | No dict construction, no function arguments: a law cannot fold over a contract | data |
| 9 | Lists longer than 3 items: `unknown`, even for a precondition copied verbatim | checker |
| 10 | Tables: no or-patterns, no literal patterns, no dict literals | tables |
| 11 | Small gaps: quote reuse, `import as`, `min`/`max` of dates, `beats` many cites, range limit | misc |
| 12 | Sharing federal law across packs and checking case-specific witnesses | modules, checks |

## 1. A law cannot override clauses once for every contract

Art. 2077 c.c. replaces *every* clause of *every* individual contract that is worse than the CCNL. In Stone, `beats` only names rules of the same rule group. Writing the law's rule in its own function fails:

```python
def pay(p: Money, minimum: Money) -> Money:
    rule "Contract §3":
        return p

def floor_2077(p: Money, minimum: Money) -> Money:
    rule "art. 2077 c.c." if p < minimum, beats "Contract §3":
        return minimum
```

```
[rule] Error: no rule "Contract §3" in this rule group
```

**What the pack does now (2026-12-19):** one governing-law file per jurisdiction next to the contract, as in `examples/contracts/ca_lease/california.stone`. `it/contratti/italia.stone` amends `retribuzione` and `prova` with art. 2077 c.c.; `us/contracts/california.stone` amends `exempt`, `pto_payout`, `noncompete_enforceable` and `noncompete_duties`. The contract modules hold only clauses and never mention the statutes, and a clause the law beats in every case is the finding `void` (Offer §4(c)). The trace and `cites()` name the statute that decided.

```python
@amends(retribuzione)
def minimi_ccnl(c: Contratto, d: Date) -> Money:
    rule "art. 2077 c. 2 c.c." if c.retribuzione_pattuita < minimo(c.livello, d), beats "Contratto §3":
        return normale_retribuzione(c.livello, c.assunzione, d)
```

**Still open:** the statute is written once per clause of each contract. `@amends(f, g)` shares one amendment only between clauses with the same signature, so `retribuzione` (`Money`) and `prova` (`Durata`) need two copies of art. 2077, and the next contract under the CCNL needs its own.

**Expected**: write the hierarchy of sources once. **Proposal**: a rank per module or per cite prefix, used only to break conflicts:

```python
# laws/contracts-work/stone.toml or a module header
rank = ["it.cc", "it.ccnl_terziario", "it.contratti"]     # statute > CCNL > individual contract
```

A conflict between rules of different rank is decided for the higher rank, and the trace says so (`by "art. 2077 c.c." (statute over contract)`). Art. 2077 also has a *direction* (the contract survives when more favorable), so a rank alone is not enough for it: allow `beats` to name a cite pattern in another module (`beats "Contratto §*" in it.contratti.*`).

**Workaround** used: one `@amends` per clause in the governing-law file, citing and quoting the statute.

## 2. No primitive for state over time

A PTO balance with a cap depends on the order of accruals and uses. The only iteration is aggregates and recursion on `n - 1`, so the balance is a fold written by hand, with an O(n) filter of the uses at each step (O(n²)) and a trace nested 20 levels deep for 20 months:

```python
def pto_balance(o: Offer, uses: list[PtoUse], n: Int) -> Number:
    assume 0 <= n <= 600
    if n == 0:
        return 0
    else:
        return pto_step(o, pto_balance(o, uses, n - 1), sum(u.hours for u in uses if u.month == n))
```

The same shape appears for the TFR fund (yearly revaluation), the escrow example, and would appear for any running total (unpaid wages, vested shares with leaves of absence).

**Expected**: a contract is a state machine over dated events. **Proposal**: a `fold` aggregate over a list sorted by date, with the checker proving invariants by induction on the step function (the pattern `pto_never_above_cap` proves by hand):

```python
balance = fold(pto_step(o, acc, e) for e in events, start=0)
```

**Workaround**: recursion on a month index, plus a separate `test` on the step (`pto_never_above_cap`, proved).

**Resolved for the PTO balance (2026-12-19):** `reduce(lambda acc, x: e, xs, initial)` folds the months: `pto_balance` is `reduce(lambda before, m: pto_step(...), range(1, n + 1), 0)`, and `pto_balance_within_cap` still proves the step. The TFR fund still recurses on the year, and a fold over dated events (not month numbers) is still open.

## 3. Obligations have no lifecycle

`must(who, action, by=, else_=)` is a snapshot. Contracts need:

| Need | Example in this pack | What Stone has |
| --- | --- | --- |
| A sanction that grows per day | Lab. Code §203: the daily wage per day late, up to 30 days | a fixed `else_` value (we put the 30-day maximum) |
| A condition precedent | severance only after a signed, unrevoked release (Offer §6(b)) | an `if` before building the norm |
| Discharge | the duty to pay ends when paid; notice ends on the last day | nothing; callers recompute on a date |
| A duty that depends on another breach | the employer withholds notice pay if the worker does not work it (art. 254 CCNL) | text in `action` |

```python
def wages(late_days: Int) -> Norm:
    return must("Example Labs", "pay final wages", by=date(2027, 9, 30), else_=$576.92 * min(late_days, 30))
```

The penalty has to be computed by the caller for a given payment date; the norm cannot say "per day".

**Proposal**: `else_` may be a rate (`else_=per_day($576.92, max=30)`), norms get `when=` (condition) and a builtin `status(norm, events, on)` returning `PENDING`, `FULFILLED`, `BREACHED`, with the sanction due on `on`.

## 4. No durations, calendars or month arithmetic beyond `add_months`

The CCNL trial period is "6 mesi" of calendar for Quadri and I, "60 giorni di lavoro effettivo" for the other levels; the contract wrote "90 giorni di lavoro effettivo". The two units cannot be compared, so the pack models a `Durata` record and a precondition that the units agree (`prova` in `it/contratti/assunzione.stone`). Holidays are "giorni lavorativi" on a 6-day week; notice is "giorni di calendario" from the next 1st or 16th; vesting is "monthly, on the same day or the last day of a shorter month". Missing:

| Missing | Workaround used |
| --- | --- |
| a duration type with units (calendar days, months, work days) | `Durata { amount, unit }` record, units compared by hand |
| `months_between(a, b)` consistent with `add_months` | `months_elapsed` written with `day(on + 1) == 1` to detect month ends |
| `end_of_month(d)`, `days_in_month(d)` | `day(on + 1) == 1` |
| a work-day calendar (`add_workdays(d, n, calendar)`) | not modeled: the end of the trial period is not computed |

```python
def months_elapsed(start: Date, on: Date) -> Int:
    m = 12 * (year(on) - year(start)) + month(on) - month(start)
    if on < start:
        return 0
    elif day(on) >= day(start) or day(on + 1) == 1:     # last day of a shorter month counts
        return m
    else:
        return m - 1
```

**Proposal**: `Duration` literals (`6 months`, `60 workdays`), `months_between`, `end_of_month`, and a `Calendar` fact type for work days and holidays.

**Resolved in part (2026-12-19):** `months_between` and `end_of_month` exist; `months_elapsed` is now `max(months_between(start, on), 0)`. Durations with units and work-day calendars are still open.

## 5. The checker times out on dates and needs date-range boilerplate

Decoding a day number into year, month and day is hard for the solver. This one-liner is `unknown` at the default timeout:

```python
def first_of_next_month(d: Date) -> Date:
    return add_months(date(year(d), month(d), 1), 1)
```

```
[unknown] Warning: could not decide date (date) in `first_of_next_month`
   │ Note: timeout
```

Without a bound on `d` the solver also looks at years near ±9999 (the result may leave the range). So every date helper in the pack starts with `assume in_range(d)` (1900-2200), and a helper called on `hire + 30 years` needs a wider bound than its callers. With bounds, the CCNL modules prove, but these stay `unknown` at 10 s:

| Check or query | File | Note |
| --- | --- | --- |
| `months_monotone_in_time`, `vested_monotone_in_time`, `all_vested_after_four_years` | `us/contracts/stock_grant.stone` | `months_elapsed >= 0` alone proves with `--timeout 120000` (53 s) |
| `notice_starts_within_16_days` | `it/ccnl_terziario/rapporto.stone` | `day()` of a date |
| preconditions of `vested`, `vested_at_termination` | `us/contracts/stock_grant.stone` | the call needs `months_elapsed >= 0` |

So the property the task asked for, "vested shares monotone in time", is proved in months (`monotone_in_months`) but not end to end in dates.

**Resolved for the grant (2026-12-19):** `months_elapsed` is now `max(months_between(start, on), 0)`; `months_grow_with_time`, `vesting_grows_with_time` and `every_share_vested_after_four_years` are proved.

The timeout is wall-clock, so results depend on load: with the 9 modules checked in parallel, `pay_never_below_ccnl_minimum` in `assunzione.stone` came out `unknown`; alone it is proved. A `checks.json` built on one machine can fail on a slower one. A resource limit (z3 `rlimit`) instead of a time limit would make results reproducible.

**Proposal**: a project-wide date domain (`--dates 1900..2200`) instead of per-function `assume`; encode a `Date` as a `(year, month, day)` triple with validity constraints next to the day number, so `year`, `month`, `day` and `add_months` are linear.

**Resolved (2026-12-13):** input dates and `today()` now lie in 1900-01-01 to 2199-12-31 for both `stone run` and `stone check` (docs/spec.md section 3, Dates); computed dates keep years -9999 to 9999. The date-range helpers and assumes of this pack (`in_range`) are gone; the solver also knows the year of an input date is in 1900..2199. The triple encoding is not done.

## 6. Money prints as fractions

```python
def third(x: Money) -> Money:
    return x / 3
```

```
$ stone run f.stone third --input f.in.json      # {"x": "100"}
"100/3"
```

Spec section 8 says outputs are exact decimal strings; a third of a euro has none. Sick pay from day 21 is "due terzi" of the daily pay (art. 187 CCNL), the TFR quota is the pay "divisa per 13,5", the hourly rate is salary / 2080: all non-terminating. Traces show `135000/13`.

**Expected**: amounts a person reads in cents. **Proposal**: money carries its minor unit (cents for € and $); output and traces print exact decimals when they terminate and `100/3 (≈ 33.33)` otherwise; a `Money` literal or function result can declare `-> Money[cents]` to round half-up at the boundary.

**Workaround**: `round(x, 2)` wherever a payslip would show an amount, which mixes payroll practice into the contract text.

## 7. Lists cannot be concatenated, filtered or hold optional items

```python
def duties(late: Bool) -> list[Norm]:
    return [must("tenant", "pay")] + [may("tenant", "withdraw")]
```

```
[type] Error: cannot add `list[Norm]` and `list[Norm]`
```

`[x for x in xs if c]` is a syntax error, and `[] if c else [...]` fails with "the type of an empty list is unknown here". A list of current duties where some duties are optional (`employer_duty` returns `Optional[Norm]`) needs one branch per combination: `duties_on_separation` in `offer_letter.stone` has 4 return statements for 2 optional duties.

**Proposal**: list `+`, list comprehensions with a filter, typed empty lists (`list[Norm]()` or inference from the return type), and dropping `None` in a literal (`[a, *opt]`).

**Resolved (2026-12-19):** list `+`, `[e for x in xs if c]` and `return []` with a declared `list[...]` type work. `duties_on_separation` is gone: each duty comes from its clause or statute, and `free_to_compete` in `california.stone` keeps one `match` on the `Optional[Norm]` of `employer_duty`. Dropping `None` in a literal is still open.

## 8. No dict construction, no function arguments

Art. 2120 c.c. folds a yearly quota over the years of service. The law module cannot receive "the pay of year y" from the contract: there are no function parameters and no way to build a `dict` from computed values. So the recursion lives in the contract (`tfr` in `assunzione.stone`) and the law module offers only the one-year step.

```python
def table() -> dict[Int, Money]:
    return {2025: $1, 2026: $2}
```

```
[syntax] Error: unexpected character `{`
```

**Proposal**: dict literals and comprehensions (`{y: annual_pay(c, y) for y in range(a, b)}`); later, pure function parameters.

**Status (2026-12-19):** dict literals exist (the TFR test passes `{2026: 2%, 2027: 1.5%}`); dict comprehensions and function parameters do not, so the TFR recursion lives in `it/contratti/italia.stone`.

## 9. Lists longer than 3 items: `unknown`

Art. 187 CCNL stops the carenza integration "a partire dal quinto evento". A rule that needs 5 events can never be checked with lists of at most 3 items:

```python
class E:
    counted: Bool

def carenza(es: list[E]) -> Percent:
    n = count(e for e in es if e.counted)
    rule "a":
        return 100%
    rule "b" if n >= 5, beats "a":
        return 0%
```

```
[unknown] Warning: could not decide dead-rule (rule "b") in `carenza`
   │ Note: a witness may need lists longer than 3 items
```

Worse, a precondition copied verbatim from the caller is `unknown` too, though it holds by the caller's own assumption:

```python
def ok(xs: list[Int]) -> Bool:
    return all(x > 0 for x in xs)

def f(xs: list[Int]) -> Int:
    assume ok(xs)
    return 1

def g(xs: list[Int]) -> Int:
    assume ok(xs)
    return f(xs)
```

```
[unknown] Warning: could not decide precondition (call) in `g`
   │ Note: a witness may need lists longer than 3 items
```

This gave 10 of the unknowns of `it/ccnl_terziario/malattia.stone`. **Proposal**: prove a precondition first without unfolding when the caller assumes the same predicate on the same arguments; take the list bound from constants in conditions (`n >= 5` needs 5 items).

**Workaround (2026-12-19):** the list predicate is now an invariant on `Malattia` (`assume 1 <= giorni <= 366`), so no function repeats it and its preconditions are proved. 4 unknowns remain: the 4th and 5th event rules and the sums of `indennita`.

## 10. Tables: grouped levels and literal patterns

**Fixed:** `per_gruppo` in `rapporto.stone` now has four rows instead of eight, e.g. `case QUADRO | I: return q_i`. `prova_massima` lists every level in three rows. Stone also accepts integer patterns and dict literals.

**Open:** `Text` patterns and a completeness check for enum-keyed table constants.

## 11. Small gaps

| Gap | Repro | Workaround |
| --- | --- | --- |
| A quote must be a string literal; the same statute quoted in 2 rules is copied | `rule "a":` then `ART_2077` on the next line: "an expression is not a statement" | copy the text |
| No `import ... as`; an imported name clashes with a local one | `from a import realistic` plus a local `def realistic`: "`realistic` is already defined in this module" | domain names per module (`tredicesima_mensilita` in the CCNL, `tredicesima` in the contract) |
| ~~`min`/`max` reject dates~~ **Resolved:** `max(a, b)` with dates type checks (2026-12-19) | | |
| A rule that beats every other rule lists each cite | art. 186 (comporto) beats the 3 pay rules of art. 187 | `beats "art. 187 b) 1)", "art. 187 a), b) 2)", "art. 187 a), b) 3)"` |
| `range` has an undocumented limit of 1,000,000 items; the checker reports it as "a value can be out of range" | `range(1, e.giorni + 1)` with unbounded `giorni` | `assume 1 <= giorni <= 366` |
| ~~A void clause shows as `dead-rule`~~ **Resolved:** a clause that `@amends` rules beat in every case is the finding `void` | `Offer §4(c)` (PTO forfeiture) is always beaten by §227.3 in `california.stone` | `@expect("void", reason)` on the clause |
| `Norm` dead-rule checks are `unknown` (known, examples/ISSUES.md #2) | `at_will`, `employer_duty`, `duties_while_employed` | none |
| `stone check <file>` pays for the whole root: every module of this pack takes about 270 s, even the 33-line `it/cc/art2120.stone` (7 queries), which takes 0.02 s alone in an empty folder | `time stone check it/cc/art2120.stone` here vs. alone | copy the module to a scratch root; proposal: analyze only the named files and their imports |

## 12. Sharing statutes and checking witnesses (2026-12-14)

Each pack has its own import root. The first example needed a symlink between packs.
**Resolved:** `std.law.us.cfr.t29.p541` now ships in the Stone binary.

`@expect("check-failed", reason)` matches a finding, **not its cause**. The offer letter
expected a counterexample for a business sale. The checker instead found a worker with
zero months of restraint and no sale. The old contract returned `True` whenever the law
did not void a clause, even if the contract imposed no restriction. The check still passed.

The offer now requires a restraint. The stronger no-sale property covers zero months,
and the concrete employee and seller tests pin both outcomes. For the manager contract,
the layoff test checks missing disclosures separately from the short deadline.
