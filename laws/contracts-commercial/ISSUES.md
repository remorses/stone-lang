# Language issues found while writing commercial contracts

Found on 2026-12-13 while writing the NDA, SaaS, consumer loan and freelance contracts of this
pack (`stone` built from the working tree that day). The language and checker were not changed.
Ranked by how much they hurt contract work. Each issue has a minimal repro: put it alone in an
empty folder as `a.stone` and run `stone check a.stone` (or `stone run`).

| # | Issue | Hurts |
| --- | --- | --- |
| 1 | No notion of "as of a date": future events leak into the past | correctness, silently |
| 2 | Norms are inert values: no fulfilment, breach or excuse | every contract |
| 3 | The checker gives up on lists longer than 3 | most contract checks are `unknown` |
| 4 | No way to build lists or texts | duties per item, readable norms |
| 5 | No `Optional` narrowing | a helper per optional field |
| 6 | Number, Percent and Int do not convert | uptime, usury formula |
| 7 | Dates: no `min`/`max`, range boilerplate everywhere | every function with a date |
| 8 | Interest over periods: no power, no day counts, no period split | loans, late interest |
| 9 | `may` has no `by` | notice windows, acceptance windows |
| 10 | No record update | survival checks |
| 11 | Trace explodes on recursion | the judge's view |
| 12 | Small CLI gaps | daily friction |

## 1. No notion of "as of a date": future events leak into the past

A contract case is an event log: delivered on, accepted on, invoice received on, paid on. A
question is asked on a day `on`. Nothing in the language ties a dated fact to `on`, so a function
that forgets to compare a date with `on` reads the future. The checker cannot see it.

```python
class Invoice:
    due: Date
    paid_on: Optional[Date]

def late(i: Invoice, on: Date) -> Bool:
    match i.paid_on:
        case None: return i.due < on
        case d: return False            # a payment made in June cures a breach in March
```

```
$ stone run a.stone late --input '{"i": {"due": "2026-01-31", "paid_on": "2026-06-30"}, "on": "2026-03-01"}'
false
```

The first draft of `freelance.stone` had this bug, plus an acceptance dated before the delivery.
The checker found it only indirectly, through `never_both_in_breach` (witness: a milestone
delivered on 2150-01-01, accepted on 2149-11-28, asked on 2149-12-31).

**Expected**: a way to say "this fact is an event" and get the view of the facts on a date.
**Proposal**: an `Event[T]` (or `Dated`) wrapper whose value is readable only through
`seen(e, on)`, returning `Optional[T]`; or a lint: a function with a `Date` parameter named `on`
that compares a dated fact without bounding it by `on`. Also a fold builtin for event lists
(escrow.stone writes it as recursion on `n - 1`).

**Workaround**: `seen(d, on)` in `freelance.stone`, used for every event date.

## 2. Norms are inert values: no fulfilment, breach or excuse

`must(who, action, by=, else_=)` builds a value and stops there. A contract needs the life of a
duty: pending, fulfilled, late, excused (art. 1460 c.c.), cured, terminated. Each contract here
rebuilds that by hand (`client_late`, `professional_excused`, `customer_in_breach`,
`provider_in_breach`) and the norms in `duties` are not connected to them. A property like
"no state where both parties are in breach" cannot be stated over norms.

```python
def duty(due: Date) -> Norm:
    return must("client", "pay", by=due)

@check
def at_most_one_breach(due: Date, paid: Bool, on: Date):
    assert not breached(duty(due), paid, on)      # there is no `breached`
```

The checker does not encode `Norm` either, so dead-rule checks of norm-returning rules are
`unknown` (`deliver`, `payment_duty`, `suspension`; same as examples/ISSUES.md #2).

**Proposal**: give a norm an identity and a status: `status(n, fulfilled_on: Optional[Date],
on) -> NormStatus` with `PENDING, FULFILLED, VIOLATED`, and `excused_by` for exceptions; encode
`Norm` in SMT as a record (kind enum, who, action, by, else).

**Workaround**: one Bool function per party (`*_in_breach`) and one per excuse.

## 3. The checker gives up on lists longer than 3

Real cases have more than 3 milestones, invoices or months. Any finding that touches a list
generator is `unknown`, even a tautology:

```python
class P:
    a: Bool

@check
def bounded(xs: list[P]):
    assume len(xs) <= 5
    assert not any(x.a and not x.a for x in xs)
```

```
[unknown] Warning: could not decide check `bounded`
   │ Note: a witness may need lists longer than 3 items
```

With `assume len(xs) <= 3` it is proved. A precondition stated for every element does not reach
the calls inside a generator either:

```python
def ok(d: Date) -> Bool:
    return d <= date(2100, 1, 1)

def days(d: Date) -> Int:
    assume ok(d)
    return d - date(1900, 1, 1)

def total(ds: list[Date]) -> Int:
    assume all(ok(d) for d in ds)
    return sum(days(d) for d in ds)       # [unknown] precondition (call) in `total`
```

In this pack: 51 `unknown` results, most of them this. `never_both_in_breach` of the freelance
agreement is `unknown` after the fix; before the fix the checker did find the 3-milestone
witness, so the bound finds bugs but never proves.

**Proposal**: (a) report "no witness up to 3 items" as its own status, `bounded`, instead of
`unknown`; (b) when `all(p(x) for x in xs)` is assumed, assume `p(x)` for the variable of every
generator over `xs` (a quantifier instance, no list length needed); (c) the `range` bound fact
of examples/ISSUES.md #1.

**Workaround**: state the core property on single items (`every_pair_has_an_excuse` in
`freelance.stone`, proved), or add `assume len(xs) <= 3` and call it a bounded proof
(`suspension_only_against_a_breach` in `saas.stone`).

## 4. No way to build lists or texts

Generators exist only inside `sum/any/all/min/max/count`. There is no list comprehension, no
nested generator, no text concatenation or formatting.

```python
class Milestone:
    name: Text
    deliver_by: Date

def duties(ms: list[Milestone]) -> list[Norm]:
    return [must("Giulia", "deliver " + m.name, by=m.deliver_by) for m in ms]
```

```
[syntax] Error: expected `,` or `]`, found `for`
[type] Error: cannot add `Text` and `Text`          (for "deliver " + m.name alone)
[syntax] Error: a generator must be the only argument of a call, found `for`   (nested generators)
```

So `duties` takes a milestone index (`freelance_claims.duties(a, i, on)`) and every norm says
"the milestone" without naming it. A credit per invoice period needs a helper per level.

**Proposal**: `[e for x in xs if c]` with the same rules as aggregates; `+` on `Text` and a
`text(x)` builtin (or f-strings) for norm actions.

## 5. No `Optional` narrowing

```python
def late(i: Invoice, on: Date) -> Bool:
    return i.due < on and i.paid_on != None and i.paid_on > on
```

```
[type] Error: `>` compares numbers, money, percents and dates, not `Optional[Date]`
```

Every optional field needs a helper with `match` (`seen`, `maybe_in_range`, `response_by`,
`unpaid`, `cured_by`, `lower`, `months_ok`, `not_negative`, `public_by`, `before`, `fee_due_by`,
`fee_due_after`: 12 helpers in this pack). Inside a rule whose condition already says `x != None`, the body still has to
`match` and write an unreachable `case None` (`late_rate`, `acceptance`, `remedy`).

**Proposal**: narrow `x` to `T` after `x != None` in `and`, `if` and rule conditions; add
`value_or(x, default)`.

## 6. Number, Percent and Int do not convert

Contracts compute percentages from counts (uptime = minutes up / minutes) and apply legal
multipliers to rates ("aumentato di un quarto").

```python
def uptime(up: Int, total: Int) -> Percent:
    assume total > 0
    return up / total * 100%               # [type] expected `Percent`, found `Number`
```

`Percent * Number` is a `Number`, so `tegm * 1.25` is not a rate: `usury.stone` writes
`tegm + tegm / 4`. `1 + i` for a monthly rate `i` is an error: `consumer_loan.stone` writes
`1 + monthly(l) * 1`. Comparisons work only by moving the percent to the other side
(`up < 99.9% * minutes` in `saas_sla.stone`).

**Proposal**: explicit `percent(n: Number) -> Percent` and `number(p: Percent) -> Number`.

## 7. Dates: no `min`/`max`, range boilerplate everywhere

```python
def earlier(a: Date, b: Date) -> Date:
    return min(a, b)                       # [type] `min` needs values of one numeric type, found `Date`, `Date`
```

The aggregate form fails too ("this aggregate needs numbers, money or percents, found `Date`"),
so the oldest unpaid invoice is `EPOCH + min(i.due - EPOCH for i in ...)` in `saas.stone`.

Every function that adds days to a date needs a precondition on the date range, or the checker
reports dates in year 9999 (`[date] Error: a date can be invalid or out of range`). This pack has
a `realistic`/`sane`/`dated`/`billed` predicate in most modules and 83 `assume` lines, most of
them only there to bound dates.

**Proposal**: `min`/`max` on `Date` (plain and aggregate); a project-wide date domain
(`stone.toml` or a module constant the checker reads) instead of per-function assumes.

**Resolved (2026-12-13):** input dates and `today()` now lie in 1900-01-01 to 2199-12-31 for both `stone run` and `stone check` (docs/spec.md section 3, Dates); computed dates keep years -9999 to 9999. The date bounds of this pack are gone (`in_range`, `maybe_in_range`, `dated`, `billed`, `<= date(2150, 1, 1)`), and 24 `unknown` preconditions with them.

## 8. Interest over periods: no power, no day counts, no period split

- **Power.** A French installment is `P * i * (1+i)^n / ((1+i)^n - 1)`. There is no `**`, so
  `growth(l, n)` recurses on `n`; the checker then cannot prove `(1+i)^n - 1 != 0`:
  `[unknown] division in installment, a witness may need recursion deeper than 8 calls`.
- **Periods.** D.Lgs. 231/2002 art. 5 c. 2 changes the rate every semester. `late_payments.stone`
  numbers semesters (`year * 2 + floor((month - 1) / 6)`), rebuilds their start dates and
  computes the days of overlap by hand (`days_in`).
- **Day count.** "su base giornaliera" with no divisor: 365 is a constant. There is no act/365,
  act/act or 30/360 helper, and no `days_in_year`.
- **Rates.** No TAEG/IRR solver; the contract states its TAEG as a fact.

**Proposal**: `x ** n` for `Int` `n >= 0` (exact), encoded by unrolling for small constant bounds;
`overlap_days(a1, a2, b1, b2)`; `periods(start, end, months=6) -> list[Date]`; documented day
count conventions as builtins.

## 9. `may` has no `by`

```python
def notice(deadline: Date) -> Norm:
    return may("customer", "give notice of non-renewal", by=deadline)
```

```
[name] Error: `may` has no parameter `by`
```

Contracts are full of permissions with a deadline: non-renewal notice, rejection of a
delivery, a service credit claim within 7 days. `saas.stone` returns the deadline from a separate
function (`non_renewal_deadline`). **Proposal**: `by=` on `may` (the permission lapses after it).

## 10. No record update

The survival property ("terminating the NDA changes no duty") needs the same NDA with one
field changed. `nda.stone` copies all 8 fields by name. **Proposal**: `replace(n,
terminated_on=t)` or `n with terminated_on=t`.

## 11. Trace explodes on recursion

`stone run consumer_loan.stone row --input consumer_loan.ok-last-row.json --trace` prints 8,559
lines (1.4 MB) for one schedule row: every recursive step re-evaluates `rate` and `threshold`,
each printed with its full quote and a deeper indent. **Proposal**: print an identical call
(same function, same arguments) once and refer back to it; `--trace-depth N`.

## 12. Small CLI gaps

- `stone run` rejects input keys the function does not take (`error: the input has i, but
  statement has no such parameter`): the same facts need one file per function signature
  (`freelance.september.json`, `-build.json`, `-launch.json`). An option to ignore extra keys would help.
- `stone check` prints counts but not the names of proved checks; `checks.json` was written by
  elimination.
- A failed precondition at run time says `[assume] Error: assumption violated` with the line
  of `assume realistic(l)`, not which conjunct failed (here `tan <= taeg`).
- Witnesses print rationals as `167/3%` and euro amounts as `$1` (examples/ISSUES.md #3).

## Workarounds used in this pack

| Need | Workaround | Where |
| --- | --- | --- |
| state on a date | `seen(d, on)` on every event date | `freelance.stone` |
| min of dates | `EPOCH + min(d - EPOCH ...)`, `x if x < y else y` | `saas.stone`, `late_payments.stone` |
| power | recursion on `n - 1` | `consumer_loan.growth` |
| percent from count | compare `up < 99.9% * minutes` | `saas_sla.credit_rate` |
| optional compare | `match` helper | every module |
| per-item duties | function taking an index | `freelance_claims.duties` |
| list properties | pairwise lemma; `assume len(xs) <= 3` | `freelance.stone`, `saas.stone` |
| mutual recursion between excuses (art. 1460) | excuse depends on the other party's raw lateness, not its breach | `freelance.stone` |
