# A California lease, end to end

An example residential lease and the real California statutes that govern it, written in Stone. `stone run --at <day>` decides each dispute of the tenancy like a judge, with the law as it stood that day. `stone check` reads the statutes and the lease like a careful drafter. It finds a **conflict** in the deposit statute, two **gaps** in the rent cap (one fixed by a 2020 amendment, one still open), three void clauses and three failed properties, each with a witness.

```bash
cd examples
stone run contracts/ca_lease/lease.stone security_due --input contracts/ca_lease/lease.signing.json --at 2024-08-15 --trace
stone check us/ca/civ contracts/ca_lease
```

This is the acceptance example of `docs/plan-v0.2.md`: it uses every v0.1 and v0.2 feature. The map is at the end.

## The story

| Date | What happens |
| --- | --- |
| 2024-08-15 | **Maya Chen** signs a 12-month lease with **Pacific Crest Apartments, Inc.** (a corporation, 240 units) for an unfurnished apartment in Irvine, Orange County, built in 1998. Rent $2,800. The lease asks for a $5,600 deposit (two months), a $350 "non-refundable cleaning fee" and a $300 "non-refundable pet fee" for her cat. First month $500 off. |
| 2024-10-09 | Maya pays the October rent 8 days late. The lease charges $100 + $20 a day after the third day: $200. |
| 2025-09-01 | The landlord raises the rent by 10%, the most the lease allows, to $3,080. |
| 2026-01-15 | The landlord serves a 60-day notice "for any reason", as the lease allows. Later it serves a second notice: a substantial remodel. |
| 2026-03-31 | Maya moves out. The landlord's statement keeps $250 for carpet cleaning, $180 for a hole in the wall, $900 to repaint the unit, $80 to clean the oven and the refrigerator, plus the $200 late fee, and promises the rest within 30 days. |

What does Maya owe, and what does the landlord owe her? Each step below is one `stone run`.

## The date of application

Laws change. `--at` sets the day the law is applied: `today()` in the code, and which version of a function runs. In this example it is **the day of the event**: the day the security is demanded, the increase takes effect, the notice is served, or (for the move-out) any day after the tenant left. The same facts give different answers on different days:

| Statute | Versions in this example |
| --- | --- |
| §1950.5(c) deposit cap | two caps, AB 12 switches them on **2024-07-01** |
| §1947.12 rent cap | in force for increases from **2019-03-15**; the CPI rule changes on **2020-08-31** (AB 3088); damages for an overcharge from **2024-04-01** (SB 567); repealed **2030-01-01** |
| §1946.2 just cause | in force **2020-01-01** to **2030-01-01**; the owner move-in rule tightens on **2024-04-01** (SB 567) |

## Files

```
  us/ca/civ/s1950_5.stone   security deposits: two versions of the cap, deductions, 21 days, bad faith
  us/ca/civ/s1947_12.stone  rent cap: CPI by region and year, two CPI rules in time, exemptions, sunset
  us/ca/civ/s1946_2.stone   just cause: a rule table of causes, relocation of one month's rent
  us/ca/civ/s1671.stone     liquidated damages: the late fee test of Orozco v. Casimiro
  us/ca/civ/tests.stone     the statute cases and the properties of the four sections
          ▲   ▲   ▲   ▲
          │   │   │   └──────────────── imports: records, enums, statute functions
          │   │   │
  contracts/ca_lease/lease.stone        the lease as drafted: terms, clauses "Lease §N", the facts
          ▲                    ▲        of each dispute (LatePayment, MoveOut), MAYA_LEASE
          │ @amends            │ imports
  contracts/ca_lease/california.stone   statute rules added to the clauses, some only while in force,
          ▲                             and the landlord's duties after the tenant leaves
          │ imports
  contracts/ca_lease/tests.stone        every case of this README and the properties `stone check` proves
```

`lease.stone` never mentions the statutes' rules. `california.stone` adds them with `@amends`. `stone run` compiles the requested file, its imports and every amendment of them, so running any clause of `lease.stone` gives the result a court would reach. Inputs are `lease.<case>.json` next to the lease and `<section>.<case>.json` next to the statutes; `stone test contracts/ca_lease/tests.stone` runs every case below.

## Step 1: the deposit at signing

AB 12 replaced the cap of §1950.5(c) on 1 July 2024. The two texts are two versions of one function (excerpt, quotes shortened):

```python
@in_force(until=AB12_OPERATIVE)
def deposit_cap(s: Security, l: Landlord) -> Money:
    rule "§1950.5(c)(1) (to 2024-06-30)" if not s.furnished:
        return 2 * s.monthly_rent
    rule "§1950.5(c)(1) (to 2024-06-30)" if s.furnished:
        return 3 * s.monthly_rent
    ...

@in_force(since=AB12_OPERATIVE)
def deposit_cap(s: Security, l: Landlord) -> Money:
    rule "§1950.5(c)(1)":
        return s.monthly_rent
    rule "§1950.5(c)(5)(A)" if small_landlord(l), beats "§1950.5(c)(1)":
        return 2 * s.monthly_rent
    rule "§1950.5(c)(5)(B)" if small_landlord(l) and s.service_member, beats "§1950.5(c)(5)(A)":
        return s.monthly_rent
    rule "§1950.5(c)(2)" if advance_payment(s), beats "§1950.5(c)(1)":
        return s.advance_rent + s.monthly_rent
```

`Security` has invariants, so no function needs an `assume` for them:

```python
class Security:
    monthly_rent: Money
    total: Money
    advance_rent: Money
    ...
    assume monthly_rent > $0 and term_months >= 0
    assume $0 <= advance_rent <= total
```

The lease clause stays as drafted:

```python
def security_due(l: Lease) -> Money:
    rule "Lease §4":
        "Tenant shall pay a security deposit equal to two months' rent, and the fees stated in §4(b), on signing this Lease."
        return l.deposit + l.cleaning_fee + l.pet_fee + l.advance_rent
```

`california.stone` adds the statute to it. `prior` is what the clause gives without the amendment:

```python
def security(l: Lease) -> Security:
    rule "Civ. Code §1950.5(b)":
        return Security(monthly_rent=l.monthly_rent, total=l.deposit + l.cleaning_fee + l.pet_fee + l.advance_rent, ...)

@amends(security_due)
def security_cap(l: Lease) -> Money:
    rule "Civ. Code §1950.5(c)" if prior > max_security(security(l), l.unit.owner), beats "Lease §4":
        return max_security(security(l), l.unit.owner)
```

`security(l)` reads the lease as the statute's own record: §1950.5(b) counts any "payment, fee, deposit, or charge" at the start of the tenancy, so both "non-refundable" fees are security, "however denominated". Maya signed on 15 August 2024:

```
$ stone run contracts/ca_lease/lease.stone security_due --input contracts/ca_lease/lease.signing.json --at 2024-08-15 --trace
contracts.ca_lease.lease.security_due(l=Lease(tenant="Maya Chen", unit=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific …)) = 2800
  applicable: "Lease §4", "Civ. Code §1950.5(c)"
  by "Civ. Code §1950.5(c)": "a landlord shall not demand or receive security, however denominated, in an amount or value in excess of [the cap]"
  contracts.ca_lease.california.security(l=Lease(tenant="Maya Chen", unit=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific …)) = Security(monthly_rent=2800, total=6250, advance_rent=0, term_months=12, furnished=False, waterbed=False, service_member=False, service_member_exception=False) (2 calls)
    applicable: "Civ. Code §1950.5(b)"
    by "Civ. Code §1950.5(b)": "“security” means any payment, fee, deposit, or charge [...] that is imposed at the beginning of the tenancy to be used to reimburse the landlord for costs associated with processing a new tenant or that is imposed as an advance payment of rent, used or to be used for any purpose"
  us.ca.civ.s1950_5.deposit_cap(s=Security(monthly_rent=2800, total=6250, advance_rent=0, term_months=12, furnished=False, waterbe…), l=Landlord(name="Pacific Crest Apartments, Inc.", kind=OwnerKind.CORPORATION, rental_properties=6,…)) [in force 2024-07-01..] = 2800 (2 calls)
    applicable: "§1950.5(c)(1)"
    by "§1950.5(c)(1)": "Except as provided in paragraph (2), (3), or (5), a landlord shall not demand or receive security, however denominated, in an amount or value in excess of an amount equal to one month’s rent, in addition to any rent for the first month paid on or before initial occupancy."
  us.ca.civ.s1950_5.waterbed_increase(s=Security(monthly_rent=2800, total=6250, advance_rent=0, term_months=12, furnished=False, waterbe…)) = 0 (2 calls)
    applicable: "§1940.5(g)"
    by "§1940.5(g)"
"2800"
```

Maya paid $6,250 (`total` of `security`) and the landlord could ask for $2,800: **$3,450** too much. Had she signed the same lease on 20 June 2024, the old version runs:

```
$ stone run contracts/ca_lease/lease.stone security_due --input contracts/ca_lease/lease.signing.json --at 2024-06-20 --trace
contracts.ca_lease.lease.security_due(l=Lease(tenant="Maya Chen", unit=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific …)) = 5600
  applicable: "Lease §4", "Civ. Code §1950.5(c)"
  by "Civ. Code §1950.5(c)": "a landlord shall not demand or receive security, however denominated, in an amount or value in excess of [the cap]"
  contracts.ca_lease.california.security(l=Lease(tenant="Maya Chen", unit=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific …)) = Security(monthly_rent=2800, total=6250, advance_rent=0, term_months=12, furnished=False, waterbed=False, service_member=False, service_member_exception=False) (2 calls)
    applicable: "Civ. Code §1950.5(b)"
    by "Civ. Code §1950.5(b)": "“security” means any payment, fee, deposit, or charge [...] that is imposed at the beginning of the tenancy to be used to reimburse the landlord for costs associated with processing a new tenant or that is imposed as an advance payment of rent, used or to be used for any purpose"
  us.ca.civ.s1950_5.deposit_cap(s=Security(monthly_rent=2800, total=6250, advance_rent=0, term_months=12, furnished=False, waterbe…), l=Landlord(name="Pacific Crest Apartments, Inc.", kind=OwnerKind.CORPORATION, rental_properties=6,…)) [in force ..2024-07-01] = 5600 (2 calls)
    applicable: "§1950.5(c)(1) (to 2024-06-30)"
    by "§1950.5(c)(1) (to 2024-06-30)": "a landlord may not demand or receive security, however denominated, in an amount or value in excess of an amount equal to two months’ rent, in the case of unfurnished residential property"
  us.ca.civ.s1950_5.waterbed_increase(s=Security(monthly_rent=2800, total=6250, advance_rent=0, term_months=12, furnished=False, waterbe…)) = 0 (2 calls)
    applicable: "§1940.5(g)"
    by "§1940.5(g)"
"5600"
```

Even then the two fees put the total $650 over the cap.

**One statute, two clauses.** Lease §4(b) calls both fees non-refundable, in two clause functions. §1950.5(n) voids both with one `@amends` that names two targets:

```python
@amends(cleaning_fee_kept, pet_fee_kept)
def nothing_nonrefundable(l: Lease) -> Money:
    rule "Civ. Code §1950.5(n)" if not nonrefundable_allowed(), beats "Lease §4(b)":
        return $0
```

```
$ stone run contracts/ca_lease/lease.stone cleaning_fee_kept --input contracts/ca_lease/lease.signing.json --trace
contracts.ca_lease.lease.cleaning_fee_kept(l=Lease(tenant="Maya Chen", unit=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific …)) = 0
  applicable: "Lease §4(b)", "Civ. Code §1950.5(n)"
  by "Civ. Code §1950.5(n)": "A lease or rental agreement shall not contain a provision characterizing any security as “nonrefundable.”"
  us.ca.civ.s1950_5.nonrefundable_allowed() = False
    applicable: "§1950.5(n)"
    by "§1950.5(n)": "A lease or rental agreement shall not contain a provision characterizing any security as “nonrefundable.”"
"0"
```

The same lease with other facts, each a case in `tests.stone`:

| Facts | At | `security_due` | Why |
| --- | --- | --- | --- |
| landlord Daniel Ortiz, one condo | 2024-08-15 | `$5,600` | (c)(5)(A): two months for a small landlord |
| small landlord, tenant is a service member | 2024-08-15 | `$2,800` | (c)(5)(B) beats (c)(5)(A) |
| corporate landlord, waterbed | 2024-08-15 | `$4,200` | §1940.5(g): + half a month, "notwithstanding Section 1950.5" |
| small landlord, six months' rent paid in advance (`lease.prepaid.json`) | 2024-08-15 | error **conflict** | see "Checking" below |

```
$ stone run contracts/ca_lease/lease.stone security_due --input contracts/ca_lease/lease.prepaid.json --at 2024-08-15
[conflict] Error: rules of `deposit_cap` give different values: "§1950.5(c)(5)(A)" gives $5,600, "§1950.5(c)(2)" gives $19,600
     ╭─[ us/ca/civ/s1950_5.stone:117:5 ]
     │
 117 │     rule "§1950.5(c)(1)":
     │ 
 120 │     rule "§1950.5(c)(5)(A)" if small_landlord(l), beats "§1950.5(c)(1)":
     │     ──────────────────────────────────┬─────────────────────────────────  
     │                                       ╰─────────────────────────────────── "§1950.5(c)(5)(A)" gives $5,600
     │ 
 126 │     rule "§1950.5(c)(2)" if advance_payment(s), beats "§1950.5(c)(1)":
     │     ─────────────────────────────────┬────────────────────────────────  
     │                                      ╰────────────────────────────────── "§1950.5(c)(2)" gives $19,600
     │ 
     │ Note 1: quotes:
     │           "§1950.5(c)(5)(A)": "Notwithstanding paragraph (1), a landlord shall not demand or receive security, however denominated,…"
     │           "§1950.5(c)(2)": "This subdivision does not prohibit an advance payment of not less than six months’ rent if the term…"
     │ 
     │ Note 2: arguments: s = Security(monthly_rent=$2,800, total=$22,400, advance_rent=$16,800, term_months=1…, l = Landlord(name="Daniel Ortiz", kind=OwnerKind.NATURAL_PERSON, rental_properties=1…
     │ 
     │ Note 3: a known flaw of `deposit_cap`, expected by the law: (c)(5)(A) small landlord cap and (c)(2) advance payment both beat (c)(1) but neither beats the other: the text does not rank them.
     │ 
     │ Note 4: to decide these cases, add a reading to your program: `@amends(deposit_cap)` with a rule that beats the conflicting ones
─────╯
```

A test names the provision that decided a case with `cites()`:

```python
test "Civ. Code §1950.5(c)(5): two months for a small landlord, but not from a service member" at date(2024, 8, 15):
    small = replace(MAYA_LEASE, unit=replace(MAYA_LEASE.unit, owner=SMALL_LANDLORD))
    assert security_due(small) == $5_600
    assert "§1950.5(c)(5)(A)" in cites(security_due(small))
```

## Step 2: the late fee

A late fee in a residential lease is liquidated damages (§1951.5, §1671(c)(2)). Under §1671(d) it is void unless the landlord shows that the damage of a late payment was "impracticable or extremely difficult to fix" and the fee was a reasonable estimate of it. In *Orozco v. Casimiro* (2004) a $50 fee on a $550 rent was void because the landlord "neither pleaded nor proved" it. Both points are findings of the court in the dispute over a late payment, so they are facts of that dispute (`LatePayment.fee_estimate`), not terms of the lease and not a guess from the size of the fee:

```python
class LatePayment:
    due: Date
    paid: Date
    fee_estimate: Estimate          # §1671(d): the court's finding on the late charge of §5
    assume due < paid

@amends(late_fee)
def late_fee_void(l: Lease, p: LatePayment) -> Money:
    rule "Civ. Code §1671(d), §1951.5" if not enforceable(DWELLING_LEASE, p.fee_estimate), beats "Lease §5":
        return $0
```

```
$ stone run contracts/ca_lease/lease.stone late_fee --input contracts/ca_lease/lease.late-void.json --trace
contracts.ca_lease.lease.late_fee(l=Lease(tenant="Maya Chen", unit=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific …), p=LatePayment(due=2024-10-01, paid=2024-10-09, fee_estimate=Estimate(impracticable=False, reasonab…)) = 0
  applicable: "Lease §5", "Civ. Code §1671(d), §1951.5"
  by "Civ. Code §1671(d), §1951.5": "Section 1671, relating to liquidated damages, applies to a lease of real property."
  us.ca.civ.s1671.enforceable(kind=ContractKind.DWELLING_LEASE, e=Estimate(impracticable=False, reasonable_endeavor=False, unreasonable_when_made=False)) = False
    applicable: "§1671(b)", "§1671(c), (d); Orozco v. Casimiro"
    by "§1671(c), (d); Orozco v. Casimiro": "a provision in a contract liquidating damages for the breach of the contract is void except that the parties to such a contract may agree therein upon an amount which shall be presumed to be the amount of damage sustained by a breach thereof, when, from the nature of the case, it would be impracticable or extremely difficult to fix the actual damage"
"0"
```

| Facts | `late_fee` |
| --- | --- |
| 8 days late, nothing proven (`lease.late-void.json`) | `$0` |
| 8 days late, both points proven | `$200`: 100 + 20 x (8 - 3) |
| 20 days late, proven | `$300`: 100 + 20 x 17 = 440, cap 300 |
| 3 days late, proven | `$0`: grace period |

## Step 3: the rent increase

§1947.12(a)(1) caps a yearly increase at "5 percent plus the percentage change in the cost of living, or 10 percent, whichever is lower", of the **lowest** gross rent of the last 12 months. Concessions do not count, so Maya's $500 first-month discount does not lower the base. A list comprehension picks the periods of the last 12 months:

```python
def lowest_rent(inc: Increase) -> Money:
    rule "§1947.12(a)(1)":
        return min(x for x in [p.gross for p in inc.history if in_window(p)] + [inc.current_rent])
```

The CPI is a fact: a `dict` of published values per region and year (BLS CPI-U, all items). San Diego and Riverside publish only odd months, so there is no April value. Since AB 3088 the text falls back to March; Optional narrowing reads the value right after the `is not None` test:

```python
def april_or_march(p: Published) -> Number:
    rule "§1947.12(g)(3)(B)(i)(I), (ii)(I)" if p.april is not None:
        return p.april
    rule "§1947.12(g)(3)(B)(i)(II), (ii)(II)" if p.april is None and p.march is not None:
        return p.march
```

```
CPI-U, Los Angeles-Long Beach-Anaheim (Orange County):  April 2024 332.572   April 2025 342.565
increase on 2025-09-01, on or after 1 August  -> April 2025 / April 2024 = 1.030047 -> 3.0% (g)(3)(B)(iii)
cap        min(5% x 2,800 + 3.0% x 2,800, 10% x 2,800) = min(224, 280) = 224
max rent   2,800 + 224 = 3,024          the lease's 10% would give 3,080
```

The rent cap amendment is itself dated: it joins Lease §6 only while §1947.12 is in force. `limit` takes the lower of the statute's cap (`None`: no cap) and `prior`, the rent Lease §6 allows on its own:

```python
@in_force(since=AB1482_FROM, until=SUNSET)
@amends(max_new_rent)
def rent_cap(l: Lease, inc: Increase, cpi: CpiTable) -> Money:
    rule "Civ. Code §1947.12(a), (l)", beats "Lease §6":
        return limit(max_rent(l.unit, inc, cpi), prior)
```

An amendment takes the same parameters as its clause, so `max_new_rent` takes `cpi` although Lease §6 does not read it.

```
$ stone run contracts/ca_lease/lease.stone max_new_rent --input contracts/ca_lease/lease.increase-2025.json --at 2025-09-01 --trace
contracts.ca_lease.lease.max_new_rent(l=Lease(tenant="Maya Chen", unit=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific …), inc=Increase(current_rent=2800, new_rent=3080, history=[RentPeriod(start=2024-09-01, end=2024-10-01,…), cpi=CpiTable(los_angeles={2018: Published(april=265.095, march=264.158), 2019: Published(april=273.9…)) = 3024
  applicable: "Lease §6", "Civ. Code §1947.12(a), (l)"
  by "Civ. Code §1947.12(a), (l)": "Any waiver of the rights under this section shall be void as contrary to public policy."
  us.ca.civ.s1947_12.max_rent(p=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific Crest Apartments, Inc.", kind=O…), inc=Increase(current_rent=2800, new_rent=3080, history=[RentPeriod(start=2024-09-01, end=2024-10-01,…), cpi=CpiTable(los_angeles={2018: Published(april=265.095, march=264.158), 2019: Published(april=273.9…)) [in force 2019-03-15..2030-01-01] = 3024
    applicable: "§1947.12(a)(1)"
    by "§1947.12(a)(1)": "an owner of residential real property shall not, over the course of any 12-month period, increase the gross rental rate for a dwelling or a unit more than 5 percent plus the percentage change in the cost of living, or 10 percent, whichever is lower"
    us.ca.civ.s1947_12.lowest_rent(inc=Increase(current_rent=2800, new_rent=3080, history=[RentPeriod(start=2024-09-01, end=2024-10-01,…)) = 2800
      applicable: "§1947.12(a)(1)"
      by "§1947.12(a)(1)": "of the lowest gross rental rate charged for that dwelling or unit at any time during the 12 months prior to the effective date of the increase. In determining the lowest gross rental amount pursuant to this section, any rent discounts, incentives, concessions, or credits offered by the owner [...] shall be excluded."
    us.ca.civ.s1947_12.cost_of_living_change(t=CpiTable(los_angeles={2018: Published(april=265.095, march=264.158), 2019: Published(april=273.9…), r=Region.LOS_ANGELES) [in force 2020-08-31..2030-01-01] = 0.03
      applicable: "§1947.12(g)(3)(B)(ii), (iii)"
      by "§1947.12(g)(3)(B)(ii), (iii)": "For rent increases that take effect on or after August 1 of any calendar year [...] the percentage change in the amount published for April of that calendar year and April of the immediately preceding calendar year."
      us.ca.civ.s1947_12.april_or_march(p=Published(april=342.565, march=340.648)) = 342.565
        applicable: "§1947.12(g)(3)(B)(i)(I), (ii)(I)"
        by "§1947.12(g)(3)(B)(i)(I), (ii)(I)": "The percentage change shall be the percentage change in the amount published for April"
      us.ca.civ.s1947_12.april_or_march(p=Published(april=332.572, march=330.671)) = 332.572
        applicable: "§1947.12(g)(3)(B)(i)(I), (ii)(I)"
        by "§1947.12(g)(3)(B)(i)(I), (ii)(I)": "The percentage change shall be the percentage change in the amount published for April"
    us.ca.civ.s1947_12.increase_cap(lowest=2800, change=0.03) = 224
      applicable: "§1947.12(a)(1)"
      by "§1947.12(a)(1)": "more than 5 percent plus the percentage change in the cost of living, or 10 percent, whichever is lower"
"3024"

$ stone run contracts/ca_lease/california.stone rent_overcharge --input contracts/ca_lease/lease.increase-2025.json --at 2025-09-01
"56"
```

`max_rent` runs once: the amendment reads the clause through `prior` instead of calling it again. The landlord overcharges $56 a month; §1947.12(k)(1)(B), added by SB 567 from 1 April 2024, gives Maya that amount as damages.

**The cap is charged in cents.** The statute does not say how to round, but rent is paid in cents, so `max_rent` floors the cap to a cent (`floor(x, 2)`): the 2026 increase gives `"3287.08"`, not 3,287.088.

**The CPI rule changed in 2020.** AB 1482's (g)(2) measured "from April 1 of the prior year to April 1 of the current year", not rounded. AB 3088 (31 August 2020) replaced it. Two versions of `cost_of_living_change`, run on either side of the change:

```
$ stone run us/ca/civ/s1947_12.stone cost_of_living_change --input us/ca/civ/s1947_12.la.json --at 2020-06-01 --trace
us.ca.civ.s1947_12.cost_of_living_change(t=CpiTable(los_angeles={2018: Published(april=265.095, march=264.158), 2019: Published(april=273.9…), r=Region.LOS_ANGELES) [in force 2019-03-15..2020-08-31] = 636/91315
  applicable: "§1947.12(g)(2) (AB 1482)"
  by "§1947.12(g)(2) (AB 1482)": "“Percentage change in the cost of living” means the percentage change from April 1 of the prior year to April 1 of the current year in the regional Consumer Price Index for the region where the residential real property is located"
"636/91315"

$ stone run us/ca/civ/s1947_12.stone cost_of_living_change --input us/ca/civ/s1947_12.la.json --at 2020-09-01 --trace
us.ca.civ.s1947_12.cost_of_living_change(t=CpiTable(los_angeles={2018: Published(april=265.095, march=264.158), 2019: Published(april=273.9…), r=Region.LOS_ANGELES) [in force 2020-08-31..2030-01-01] = 0.007
  applicable: "§1947.12(g)(3)(B)(ii), (iii)"
  by "§1947.12(g)(3)(B)(ii), (iii)": "For rent increases that take effect on or after August 1 of any calendar year [...] the percentage change in the amount published for April of that calendar year and April of the immediately preceding calendar year."
  us.ca.civ.s1947_12.april_or_march(p=Published(april=275.853, march=276.589)) = 275.853
    applicable: "§1947.12(g)(3)(B)(i)(I), (ii)(I)"
    by "§1947.12(g)(3)(B)(i)(I), (ii)(I)": "The percentage change shall be the percentage change in the amount published for April"
  us.ca.civ.s1947_12.april_or_march(p=Published(april=273.945, march=271.311)) = 273.945
    applicable: "§1947.12(g)(3)(B)(i)(I), (ii)(I)"
    by "§1947.12(g)(3)(B)(i)(I), (ii)(I)": "The percentage change shall be the percentage change in the amount published for April"
"0.007"
```

`636/91315` is 1.908 / 273.945 = 0.69649...%, exact and not rounded, as the 2019 text says. The same April figures give 0.7% after AB 3088.

**After the sunset** (2030-01-01) the cap and its damages are gone. The dated amendment drops out and Lease §6 applies as written; calling the damages function is a `repealed` error:

```
$ stone run contracts/ca_lease/lease.stone max_new_rent --input contracts/ca_lease/lease.increase-2030.json --at 2030-03-01 --trace
contracts.ca_lease.lease.max_new_rent(l=Lease(tenant="Maya Chen", unit=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific …), inc=Increase(current_rent=3300, new_rent=3630, history=[RentPeriod(start=2029-03-01, end=2030-03-01,…), cpi=CpiTable(los_angeles={2018: Published(april=265.095, march=264.158), 2019: Published(april=273.9…)) = 3630
  applicable: "Lease §6"
  by "Lease §6": "After the first twelve months, Landlord may increase the rent once in any twelve months, by up to 10% of the rent then in effect, on written notice."
"3630"

$ stone run contracts/ca_lease/california.stone rent_overcharge --input contracts/ca_lease/lease.increase-2030.json --at 2030-03-01
[repealed] Error: `rent_overcharge` is not in force on 2030-03-01
    ╭─[ contracts/ca_lease/california.stone:93:1 ]
    │
 93 │ @in_force(since=SB567_OPERATIVE, until=SUNSET)
    │ 
    │ Note 1: in force 2024-04-01..2030-01-01
    │ 
    │ Note 2: set the date of application with `--at YYYY-MM-DD`
────╯
```

A CPI of 0 cannot be published; the invariant of `Published` rejects it at the input:

```
$ stone run contracts/ca_lease/lease.stone max_new_rent --input contracts/ca_lease/lease.increase-bad-index.json --at 2025-09-01
[invariant] Error: the input `cpi.los_angeles[2024]` breaks an invariant of `Published`: `april is None or april > 0`
    ╭─[ us/ca/civ/s1947_12.stone:43:5 ]
    │
 43 │     assume april is None or april > 0
    │     ────────────────┬────────────────  
    │                     ╰────────────────── invariant of `Published`
    │ 
    │ Note: record: Published(april=0, march=330.671)
    │         failed:
    │           april == None -> 0 == None is False
    │           april > 0 -> 0 > 0 is False
────╯
```

Other increases:

| Facts | At | `max_new_rent` | Why |
| --- | --- | --- | --- |
| the 2025 increase, served early | 2025-07-01 | `$2,800` | statute: 3.9% + 5%, cap 3,049.20; but Lease §6 allows no increase in the first 12 months (`months_between(start, today()) < 12`), and the lower limit wins |
| the 2026 increase, to 3,326.40 | 2026-09-01 | `$3,287.08` | 3.7% + 5% = 8.7% of 3,024, floored to a cent; overcharge `$39.32` |
| a unit in San Diego | 2025-09-01 | `$3,046.40` | March 2025 / March 2024 = 3.8%, (g)(3)(B)(ii)(II) |
| a building certified in 2016 | 2025-09-01 | `$3,080` | (d)(4): less than 15 years old, no cap, the lease's 10% applies |
| a third increase in 12 months, to 2,900 | 2025-09-01 | `$2,800` | (a)(2): at most two increments in 12 months; overcharge `$100` |
| a unit in Fresno | 2025-09-01 | error **missing-key** `2025` | the facts lack the DIR California CPI of (g)(1)(B) |
| no April or March 2024 index | 2025-09-01 | error **gap** | see "Checking" below |

## Step 4: the notice to leave

After 12 months of occupancy (`months_between(t.tenant_since, today()) >= 12`), §1946.2(a) requires a just cause stated in the notice, and (g) makes a notice that fails it void. The causes are a rule table: one rule per row of `CAUSES`, each with its own cite, expanded at build time:

```python
CAUSES = [
    CauseRow(cite="§1946.2(b)(1)(A)", cause=NONPAYMENT, kind=AT_FAULT),
    ...
    CauseRow(cite="§1946.2(b)(2)(D)", cause=SUBSTANTIAL_REMODEL, kind=NO_FAULT),
]

def cause_kind(c: Cause) -> CauseKind:
    for row in CAUSES:
        rule row.cite if c == row.cause:
            return row.kind
    rule "§1946.2(b)" else:
        return NOT_JUST_CAUSE
```

Lease §8 lets the landlord end the tenancy after the term, with 60 days' notice, "for any reason". The notice is served on the date of application:

```python
def notice_valid(l: Lease, t: Termination) -> Bool:
    rule "Lease §8" if t.tenancy_ends >= add_months(l.start, l.term_months) and t.tenancy_ends >= today() + LANDLORD_NOTICE_DAYS:
        "After the term, this Lease continues from month to month. Either party may end it by written notice: Tenant with 30 days' notice, Landlord with 60 days' notice, for any reason."
        return True
    rule "Lease §8" else:
        return False
```

§1946.2 beats the clause while it is in force:

```
$ stone run contracts/ca_lease/lease.stone notice_valid --input contracts/ca_lease/lease.notice-no-cause.json --at 2026-01-15 --trace
contracts.ca_lease.lease.notice_valid(l=Lease(tenant="Maya Chen", unit=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific …), t=Termination(landlord="Pacific Crest Apartments, Inc.", cause=Cause.NO_CAUSE, tenant_since=2024-0…)) = False
  applicable: "Lease §8", "Civ. Code §1946.2(a), (g), (j)"
  by "Civ. Code §1946.2(a), (g), (j)": "Any waiver of the rights under this section shall be void as contrary to public policy."
  us.ca.civ.s1946_2.termination_notice_valid(p=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific Crest Apartments, Inc.", kind=O…), t=Termination(landlord="Pacific Crest Apartments, Inc.", cause=Cause.NO_CAUSE, tenant_since=2024-0…)) [in force 2020-01-01..2030-01-01] = False
    applicable: "§1946.2(a), (g)"
    by "§1946.2(a), (g)": "An owner’s failure to comply with any provision of this section shall render the written termination notice void."
    us.ca.civ.s1946_2.just_cause_required(p=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific Crest Apartments, Inc.", kind=O…), t=Termination(landlord="Pacific Crest Apartments, Inc.", cause=Cause.NO_CAUSE, tenant_since=2024-0…)) [in force 2020-01-01..2030-01-01] = True (2 calls)
      applicable: "§1946.2(a)"
      by "§1946.2(a)": "after a tenant has continuously and lawfully occupied a residential real property for 12 months, the owner of the residential real property shall not terminate a tenancy without just cause, which shall be stated in the written notice to terminate tenancy"
    us.ca.civ.s1946_2.cause_kind(c=Cause.NO_CAUSE) = CauseKind.NOT_JUST_CAUSE
      applicable: "§1946.2(b)"
      by "§1946.2(b)": "For purposes of this section, “just cause” means either of the following"
false
```

The same kind of notice served on 2030-02-01, after the repeal, for 2 April 2030, is valid (`true`): the dated amendment no longer applies and Lease §8 decides alone (`cites()` gives only `"Lease §8"`).

An **owner move-in** needs a natural person as owner from 1 April 2024 (SB 567). That rule has a date in its condition, `today() >= SB567_OPERATIVE`, instead of a second version of the function:

```
$ stone run contracts/ca_lease/lease.stone notice_valid --input contracts/ca_lease/lease.notice-owner-move-in.json --at 2026-01-15 --trace
contracts.ca_lease.lease.notice_valid(l=Lease(tenant="Maya Chen", unit=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific …), t=Termination(landlord="Pacific Crest Apartments, Inc.", cause=Cause.OWNER_MOVE_IN, tenant_since=2…)) = False
  applicable: "Lease §8", "Civ. Code §1946.2(a), (g), (j)"
  by "Civ. Code §1946.2(a), (g), (j)": "Any waiver of the rights under this section shall be void as contrary to public policy."
  us.ca.civ.s1946_2.termination_notice_valid(p=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific Crest Apartments, Inc.", kind=O…), t=Termination(landlord="Pacific Crest Apartments, Inc.", cause=Cause.OWNER_MOVE_IN, tenant_since=2…)) [in force 2020-01-01..2030-01-01] = False
    applicable: "§1946.2(b)(2)(A)(viii), (g)"
    by "§1946.2(b)(2)(A)(viii), (g)": "“Owner” means any of the following: (ia) An owner who is a natural person that has at least a 25-percent recorded ownership interest in the property."
    us.ca.civ.s1946_2.just_cause_required(p=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific Crest Apartments, Inc.", kind=O…), t=Termination(landlord="Pacific Crest Apartments, Inc.", cause=Cause.OWNER_MOVE_IN, tenant_since=2…)) [in force 2020-01-01..2030-01-01] = True (2 calls)
      applicable: "§1946.2(a)"
      by "§1946.2(a)": "after a tenant has continuously and lawfully occupied a residential real property for 12 months, the owner of the residential real property shall not terminate a tenancy without just cause, which shall be stated in the written notice to terminate tenancy"
    us.ca.civ.s1946_2.cause_kind(c=Cause.OWNER_MOVE_IN) = CauseKind.NO_FAULT
      applicable: "§1946.2(b)(2)(A)"
      by "§1946.2(b)(2)(A)"
false
```

A notice for a substantial remodel is valid (`true`), and the landlord now owes one month's rent within 15 days. `relocation` returns an `Optional[Norm]`:

```
$ stone run us/ca/civ/s1946_2.stone relocation --input us/ca/civ/s1946_2.remodel.json --at 2026-01-15
{
  "action": "pay relocation assistance of one month's rent",
  "by": "2026-01-30",
  "else": "the notice of termination is void (§1946.2(d)(4))",
  "kind": "must",
  "who": "Pacific Crest Apartments, Inc."
}

$ stone run us/ca/civ/s1946_2.stone relocation --input us/ca/civ/s1946_2.remodel-waiver.json --at 2026-01-15
{
  "action": "waive in writing the rent of the final month, before it is due",
  "by": "2026-03-01",
  "else": "the notice of termination is void (§1946.2(d)(4))",
  "kind": "must",
  "who": "Pacific Crest Apartments, Inc."
}
```

The waiver must come "prior to the rent becoming due": the tenancy ends on 2026-03-16 and rent is due on the first, so the last rent falls due on `end_of_month(add_months(ends, -1)) + 1` = 2026-03-01.

| Facts | At | Result |
| --- | --- | --- |
| `s1946_2.new-building` | 2026-01-15 | `relocation` `null`, `just_cause_required` `false`: (e)(7), less than 15 years old |
| `s1946_2.remodel` | 2030-02-01 | `just_cause_required`: error **repealed** |
| no cause, served after 11 months, tenancy ends 2025-10-14 | 2025-08-15 | `notice_valid` `true`: no just cause needed before 12 months |
| no cause, tenancy ends 2025-07-31, inside the term | 2025-06-01 | `notice_valid` `false`: Lease §8 ends only the month-to-month tenancy |
| remodel, tenancy ends 2026-02-14, 30 days later | 2026-01-15 | `notice_valid` `false`: Lease §8 asks the landlord for 60 days |

## Step 5: moving out

The move-out is a dispute with its own facts, `MoveOut`, passed to the clauses next to the lease. The date of application is any day after Maya left: the invariant `assume vacated <= today()` makes a move-out dated 2026-03-15 an `invariant` error.

```python
class MoveOut:
    vacated: Date
    security_paid: Money            # what the tenant really paid at signing, lawful or not
    deductions: list[Deduction]     # what the landlord's statement claims
    late_payments: list[LatePayment]
    bad_faith: Bool                 # the court finds the landlord failed §1950.5(h) in bad faith
    assume vacated <= today(), "the tenant has vacated"
```

Lease §9(a) gives the refund and the deadline. Each deduction goes through the amended `deduction` (§1950.5(e)), each late payment through the amended `late_fee`, the deadline through the amended `return_deadline`:

| Item | Claimed | Kept | Rule |
| --- | --- | --- | --- |
| professional carpet cleaning, not necessary | 250 | 0 | (e)(2)(C) beats Lease §9(b) |
| hole in the bedroom wall, reasonable cost 150 | 180 | 150 | (e)(1): "reasonably necessary" |
| repaint the whole unit after 19 months | 900 | 0 | (e)(2)(A): ordinary wear and tear |
| clean the oven and the refrigerator | 80 | 80 | Lease §9(c), within (e)(1) |
| late fee, October 2024 | 200 | 0 | §1671(d) |

```
$ stone run contracts/ca_lease/lease.stone refund --input contracts/ca_lease/lease.move-out.json --at 2026-04-01 --trace
contracts.ca_lease.lease.refund(l=Lease(tenant="Maya Chen", unit=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific …), m=MoveOut(vacated=2026-03-31, security_paid=6250, deductions=[Deduction(kind=DeductionKind.PROFESS…)) = 6020
  applicable: "Lease §9(a)"
  by "Lease §9(a)": "Within 30 days after Tenant vacates, Landlord shall return the security deposit, less the deductions allowed by this Lease, with a list of the deductions."
  contracts.ca_lease.lease.deduction(l=Lease(tenant="Maya Chen", unit=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific …), d=Deduction(kind=DeductionKind.PROFESSIONAL_CLEANING, what="professional carpet cleaning", amount=…)) = 0
    applicable: "Lease §9(c)", "Lease §9(b)", "Civ. Code §1950.5(e)"
    by "Civ. Code §1950.5(e)": "the landlord may claim of the security only those amounts as are reasonably necessary for the purposes specified in subdivision (b)"
    us.ca.civ.s1950_5.allowed_deduction(d=Deduction(kind=DeductionKind.PROFESSIONAL_CLEANING, what="professional carpet cleaning", amount=…), lease_allows_property=False) = 0 (2 calls)
      applicable: "§1950.5(e)(1)", "§1950.5(e)(2)(C)"
      by "§1950.5(e)(2)(C)": "The landlord shall not require a tenant to pay for, or assert a claim against the tenant or the security for, professional carpet cleaning or other professional cleaning services, unless reasonably necessary to return the premises to the condition it was in at the inception of tenancy"
  contracts.ca_lease.lease.deduction(l=Lease(tenant="Maya Chen", unit=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific …), d=Deduction(kind=DeductionKind.DAMAGE, what="patch and paint a hole in the bedroom wall", amount=1…)) = 150
    applicable: "Lease §9(c)", "Civ. Code §1950.5(e)"
    by "Civ. Code §1950.5(e)": "the landlord may claim of the security only those amounts as are reasonably necessary for the purposes specified in subdivision (b)"
    us.ca.civ.s1950_5.allowed_deduction(d=Deduction(kind=DeductionKind.DAMAGE, what="patch and paint a hole in the bedroom wall", amount=1…), lease_allows_property=False) = 150 (2 calls)
      applicable: "§1950.5(e)(1)"
      by "§1950.5(e)(1)": "the landlord may claim of the security only those amounts as are reasonably necessary for the purposes specified in subdivision (b)"
  contracts.ca_lease.lease.deduction(l=Lease(tenant="Maya Chen", unit=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific …), d=Deduction(kind=DeductionKind.WEAR_AND_TEAR, what="repaint the whole unit after 19 months", amoun…)) = 0
    applicable: "Lease §9(c)", "Civ. Code §1950.5(e)"
    by "Civ. Code §1950.5(e)": "the landlord may claim of the security only those amounts as are reasonably necessary for the purposes specified in subdivision (b)"
    us.ca.civ.s1950_5.allowed_deduction(d=Deduction(kind=DeductionKind.WEAR_AND_TEAR, what="repaint the whole unit after 19 months", amoun…), lease_allows_property=False) = 0 (2 calls)
      applicable: "§1950.5(e)(1)", "§1950.5(e)(2)(A)"
      by "§1950.5(e)(2)(A)": "The landlord shall not assert a claim against the tenant or the security for damages to the premises or any defective conditions that preexisted the tenancy, for ordinary wear and tear or the effects thereof"
  contracts.ca_lease.lease.deduction(l=Lease(tenant="Maya Chen", unit=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific …), d=Deduction(kind=DeductionKind.CLEANING, what="clean the oven and the refrigerator", amount=80, re…)) = 80
    applicable: "Lease §9(c)"
    by "Lease §9(c)": "Tenant shall pay the cost of returning the Premises to their condition at the start of the tenancy."
    us.ca.civ.s1950_5.allowed_deduction(d=Deduction(kind=DeductionKind.CLEANING, what="clean the oven and the refrigerator", amount=80, re…), lease_allows_property=False) = 80
      applicable: "§1950.5(e)(1)"
      by "§1950.5(e)(1)": "the landlord may claim of the security only those amounts as are reasonably necessary for the purposes specified in subdivision (b)"
  contracts.ca_lease.lease.late_fee(l=Lease(tenant="Maya Chen", unit=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific …), p=LatePayment(due=2024-10-01, paid=2024-10-09, fee_estimate=Estimate(impracticable=False, reasonab…)) = 0
    applicable: "Lease §5", "Civ. Code §1671(d), §1951.5"
    by "Civ. Code §1671(d), §1951.5": "Section 1671, relating to liquidated damages, applies to a lease of real property."
    us.ca.civ.s1671.enforceable(kind=ContractKind.DWELLING_LEASE, e=Estimate(impracticable=False, reasonable_endeavor=False, unreasonable_when_made=False)) = False
      applicable: "§1671(b)", "§1671(c), (d); Orozco v. Casimiro"
      by "§1671(c), (d); Orozco v. Casimiro": "a provision in a contract liquidating damages for the breach of the contract is void except that the parties to such a contract may agree therein upon an amount which shall be presumed to be the amount of damage sustained by a breach thereof, when, from the nature of the case, it would be impracticable or extremely difficult to fix the actual damage"
"6020"

$ stone run contracts/ca_lease/lease.stone return_deadline --input contracts/ca_lease/lease.move-out.json --at 2026-04-01
"2026-04-21"
```

The refund is 6,250 - 230 = **$6,020**, due by **21 April 2026** (21 days, not the lease's 30). If the court finds bad faith, (h)(7) beats Lease §9(a) and the landlord keeps nothing:

```python
@amends(refund)
def bad_faith_forfeits(l: Lease, m: MoveOut) -> Money:
    rule "Civ. Code §1950.5(h)(7)" if m.bad_faith, beats "Lease §9(a)":
        "The landlord shall not be entitled to claim any amount of the security if the landlord, in bad faith, fails to comply with this subdivision."
        return m.security_paid
```

**Duties.** §1950.5 gives the landlord duties once the tenant has vacated. Each is a function in `california.stone` that returns a `Norm`, one rule per subdivision:

| Function | Returns | Provision |
| --- | --- | --- |
| `security_return_duty` | `must` furnish the statement and return the rest, by the deadline, else up to twice the security | (h)(1), (m) |
| `documents_duty` | `must` attach receipts and invoices, with photographs from 1 April 2025; `None` for $125 or less | (h)(2), (h)(2)(D), (h)(4)(A) |
| `wear_and_tear_ban` | `must_not` charge ordinary wear and tear | (e)(2)(A), (m) |
| `small_claims_action` | `may` sue in small claims court | (o) |

```
$ stone run contracts/ca_lease/california.stone security_return_duty --input contracts/ca_lease/lease.move-out.json --at 2026-04-01
{
  "action": "furnish an itemized statement and return the remaining security",
  "by": "2026-04-21",
  "else": "12500",
  "kind": "must",
  "who": "Pacific Crest Apartments, Inc."
}

$ stone run contracts/ca_lease/california.stone documents_duty --input contracts/ca_lease/lease.move-out.json --at 2026-04-01 --trace
us.ca.civ.s1950_5.documents_required(ds=[Deduction(kind=DeductionKind.PROFESSIONAL_CLEANING, what="professional carpet cleaning", amount…], lease_allows_property=False) = True
  applicable: "§1950.5(h)(2)"
  by "§1950.5(h)(2)": "The landlord shall also include, along with and at the same time the itemized statement is sent, copies of documents showing charges incurred and deducted by the landlord to repair or clean the premises"
  us.ca.civ.s1950_5.allowed_deduction(d=Deduction(kind=DeductionKind.PROFESSIONAL_CLEANING, what="professional carpet cleaning", amount=…), lease_allows_property=False) = 0
    applicable: "§1950.5(e)(1)", "§1950.5(e)(2)(C)"
    by "§1950.5(e)(2)(C)": "The landlord shall not require a tenant to pay for, or assert a claim against the tenant or the security for, professional carpet cleaning or other professional cleaning services, unless reasonably necessary to return the premises to the condition it was in at the inception of tenancy"
  us.ca.civ.s1950_5.allowed_deduction(d=Deduction(kind=DeductionKind.DAMAGE, what="patch and paint a hole in the bedroom wall", amount=1…), lease_allows_property=False) = 150
    applicable: "§1950.5(e)(1)"
    by "§1950.5(e)(1)": "the landlord may claim of the security only those amounts as are reasonably necessary for the purposes specified in subdivision (b)"
  us.ca.civ.s1950_5.allowed_deduction(d=Deduction(kind=DeductionKind.WEAR_AND_TEAR, what="repaint the whole unit after 19 months", amoun…), lease_allows_property=False) = 0
    applicable: "§1950.5(e)(1)", "§1950.5(e)(2)(A)"
    by "§1950.5(e)(2)(A)": "The landlord shall not assert a claim against the tenant or the security for damages to the premises or any defective conditions that preexisted the tenancy, for ordinary wear and tear or the effects thereof"
  us.ca.civ.s1950_5.allowed_deduction(d=Deduction(kind=DeductionKind.CLEANING, what="clean the oven and the refrigerator", amount=80, re…), lease_allows_property=False) = 80
    applicable: "§1950.5(e)(1)"
    by "§1950.5(e)(1)": "the landlord may claim of the security only those amounts as are reasonably necessary for the purposes specified in subdivision (b)"
contracts.ca_lease.california.documents_duty(l=Lease(tenant="Maya Chen", unit=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific …), m=MoveOut(vacated=2026-03-31, security_paid=6250, deductions=[Deduction(kind=DeductionKind.PROFESS…)) = must("Pacific Crest Apartments, Inc.", "attach receipts, invoices and photographs of each repair and cleaning", by=2026-04-21)
  applicable: "Civ. Code §1950.5(h)(2)", "Civ. Code §1950.5(h)(2)(D)"
  by "Civ. Code §1950.5(h)(2)(D)": "If a deduction is made for repairs or cleanings allowed by this section, the landlord shall provide photographs taken pursuant to subdivision (g)"
  us.ca.civ.s1950_5.photos_at_move_out(returned=2026-03-31) = True
    applicable: "§1950.5(g)(2)"
    by "§1950.5(g)(2)": "Beginning April 1, 2025, the landlord shall take photographs of the unit within a reasonable time after the possession of the unit is returned to the landlord, but prior to any repairs or cleanings"
  contracts.ca_lease.lease.return_deadline(l=Lease(tenant="Maya Chen", unit=Property(region=Region.LOS_ANGELES, owner=Landlord(name="Pacific …), m=MoveOut(vacated=2026-03-31, security_paid=6250, deductions=[Deduction(kind=DeductionKind.PROFESS…)) = 2026-04-21
    applicable: "Lease §9(a)", "Civ. Code §1950.5(h)(1)"
    by "Civ. Code §1950.5(h)(1)": "No later than 21 calendar days after the tenant has vacated the premises"
    us.ca.civ.s1950_5.deposit_deadline(vacated=2026-03-31) = 2026-04-21 (2 calls)
      applicable: "§1950.5(h)(1)"
      by "§1950.5(h)(1)": "No later than 21 calendar days after the tenant has vacated the premises [...] the landlord shall furnish the tenant [...] a copy of an itemized statement [...] and shall return any remaining portion of the security to the tenant"
{
  "action": "attach receipts, invoices and photographs of each repair and cleaning",
  "by": "2026-04-21",
  "else": null,
  "kind": "must",
  "who": "Pacific Crest Apartments, Inc."
}
```

Repairs and cleaning exceed $125, so receipts are due with the statement, and photographs too because the unit was returned after 1 April 2025 (§1950.5(g)(2)). A bad faith retention can cost the landlord up to twice the security (§1950.5(m)): $12,500.

| Facts | `refund` |
| --- | --- |
| the court finds bad faith | `$6,250`: (h)(7) |
| the late fee was proven reasonable | `$5,820`: 200 kept for the fee |
| only the oven cleaning and the repaint | `$6,170`; `documents_duty` is `None` (80 ≤ 125, (h)(4)(A)) |

## Checking (the drafter)

```bash
stone check us/ca/civ contracts/ca_lease
```

The two folders hold 8 files: the four statutes and their `tests.stone`, the lease, `california.stone` and the lease's `tests.stone`. Without `--at`, every date of application from 1900 to 2199 is checked, and a witness shows the day it needs as `today() = ...`. Every finding below is a real problem of the text, so each has an `@expect(kind, reason)` in the code: `stone check` prints it as one `expected` line with its reason and witness, and exits with 0.

```
245 queries: 226 proved, 18 failed, 1 unknown; 19 expected, 0 unexpected
```

### Conflict: two exceptions of §1950.5(c) are not ranked

```
expected conflict in `deposit_cap` (us/ca/civ/s1950_5.stone:117): (c)(5)(A) small landlord cap and (c)(2) advance payment both beat (c)(1) but neither beats the other: the text does not rank them.
  witness: s = Security(monthly_rent=$0.01, total=$0.06, advance_rent=$0.06, term_months=6, furnished=False, waterbed=False, service_member=False, service_member_exception=False), l = Landlord(name="", kind=LLC_OF_NATURAL_PERSONS, rental_properties=0, units_offered=0), today() = 2024-07-01
```

A small landlord rents for 6 months and the tenant pays 6 months in advance. (c)(5)(A) says "Notwithstanding paragraph (1)", the landlord "shall not demand or receive security [...] in excess of [...] two months’ rent". (c)(2) says "This subdivision does not prohibit an advance payment of not less than six months’ rent". Both are exceptions to (c)(1); neither says which wins over the other. The likely reading is that (2) wins, because it speaks of the whole subdivision, but the text never says so.

**The same conflict is in the old text**, found in the other version of `deposit_cap` (witness `today() = 1900-01-01`): the service member rule (c)(2) against the advance payment rule (c)(3). AB 12 kept the drafting pattern. `lease.prepaid.json` reproduces it in a run.

### Gaps in the CPI rule: one fixed in 2020, one still open

```
expected gap in `cost_of_living_change` (us/ca/civ/s1947_12.stone:109): AB 1482 (g)(2) measures April to April and gives no fallback: Riverside and San Diego publish no April index, so the original text leaves them open.
  witness: t = CpiTable(los_angeles={2020: missing, 2019: missing}, riverside={2020: missing, 2019: missing}, san_diego={2020: missing, 2019: missing}, san_francisco={2020: missing, 2019: missing}, california={2020: Published(april=None, march=None), 2019: Published(april=None, march=None)}), r = ELSEWHERE, today() = 2020-02-29
```

The 2019 text of AB 1482 measured the CPI from April to April. Riverside publishes only odd months, so it has no April index: for a rent increase in Riverside in 2020, the original text gives no rule. AB 3088 fixed it in August 2020 with the March fallback.

```
expected gap in `april_or_march` (us/ca/civ/s1947_12.stone:117): (g)(3)(B) gives no rule when neither April nor March is published for the area: the text leaves that case open.
  witness: p = Published(april=None, march=None)
```

The current text uses April, else March, and says nothing else. If BLS publishes neither month for an area (bimonthly areas skip months, and BLS can miss a release), no rule says how to compute the cap. (g)(1)(B), the California CPI, covers only an area with no CPI-U at all.

`missing-key` in `cost_of_living_change` (6 places, one per dict read, in both versions): the table has no value for a year it needs, a gap in the facts. A witness: `today() = 2020-02-29` with no 2019 or 2020 values. A unit in Fresno shows it in a run.

### Void clauses of the lease

```
expected void in `cleaning_fee_kept` (contracts/ca_lease/lease.stone:114): Civ. Code §1950.5(n) bars nonrefundable security and beats this clause in every case, so the clause is void.
  why: rule "Civ. Code §1950.5(n)" beats it whenever it applies
expected void in `pet_fee_kept` (contracts/ca_lease/lease.stone:121): Civ. Code §1950.5(n) bars nonrefundable security and beats this clause in every case, so the clause is void.
  why: rule "Civ. Code §1950.5(n)" beats it whenever it applies
expected void in `return_deadline` (contracts/ca_lease/lease.stone:156): Civ. Code §1950.5(h)(1) sets 21 days to return the deposit and beats the lease's 30 days in every case, so the clause is void.
  why: rule "Civ. Code §1950.5(h)(1)" beats it whenever it applies
```

The non-refundable fees and the 30-day return are void for every possible tenancy, and the finding names the statute that voids them. Lease §4, §5, §6, §8 and §9(b) are not void: each still applies in some cases (a deposit under the cap, a proven late fee, an exempt building or a day after 2029, the first year or a day after 2029, a necessary cleaning).

### Failed properties

| Check | Witness | Meaning |
| --- | --- | --- |
| `clause_6_within_rent_cap` (contracts/ca_lease/tests.stone) | `lowest = $0.01, change = 0` | Lease §6 (10%) is lawful only when the CPI rose 5% or more |
| `every_long_tenancy_needs_cause` (us/ca/civ/tests.stone, §1946.2) | certificate of occupancy 2008-02-01, notice `today() = 2020-01-01` | 12 months are not enough: a building less than 15 years old is exempt, (e)(7) |
| `one_month_for_large_landlords` (us/ca/civ/tests.stone, §1950.5) | a furnished unit, `today() = 1900-01-01` | before AB 12 the cap was higher; `one_month_for_large_landlords_after_ab12` proves it from 2024-07-01 |

### Proved

| Statute or file | Checks |
| --- | --- |
| §1950.5 (us/ca/civ/tests.stone) | `never_above_three_months`, `ab12_never_above_two_months` (both without advance payments), `one_month_for_large_landlords_after_ab12`, `wear_and_tear_never_kept`, `never_keeps_more_than_claimed` |
| §1947.12 (us/ca/civ/tests.stone) | `cap_at_most_ten_percent`, `cap_at_least_five_percent_when_prices_rise` |
| §1946.2 (us/ca/civ/tests.stone) | `no_cause_notice_needs_exemption` |
| §1671 (us/ca/civ/tests.stone) | `dwelling_fee_needs_impracticability`, `commercial_fee_valid_unless_unreasonable` |
| `contracts/ca_lease/tests.stone` | `law_never_raises_security`, `nothing_kept_as_nonrefundable`, `late_fee_within_cap`, `late_fee_void_without_proof`, `deduction_never_above_claim` |

`law_never_raises_security` holds for every lease, the advance payment conflict included: the conflict is an expected flaw of `deposit_cap` (its `@expect`), so the check prints it as `expected` instead of failing (docs/spec.md section 9).

### Unknown

One question stays `unknown`, accepted with `@expect("unknown", ...)`: whether the `min` in `lowest_rent` can see an empty list (the list is the window periods plus the current rent, never empty, but the solver models at most 3 history items).

## What changed from v0.1

| | v0.1 | v0.2 |
| --- | --- | --- |
| time | 43-50 s (the whole examples root) | about 20 s (the named files) |
| dead-rule questions of §1946.2, `relocation`, Lease §6 and §8 | unknown (date arithmetic, `Norm` values) | decided; only the rent cap rule of `max_new_rent` is still unknown |
| precondition questions (`rent_known`, `realistic`) | unknown (lists longer than 3 items) | gone: invariants and today() replace them |
| `division` in `cost_of_living_change` | false finding (a CPI of 0) | gone: invariant of `Published` |
| `law_never_raises_security` | proved, unsoundly | proved; the advance payment conflict it reaches is an expected flaw of `deposit_cap` |
| new findings | | the AB 1482 CPI gap (Riverside, 2020); `one_month_for_large_landlords` across AB 12 |

## Stone features used

| Feature | Where |
| --- | --- |
| `rule`, `beats`, `else` | every statute; `rule "§1940.5(g)" else`, `rule "§1946.2(d)" else`, `rule "§1946.2(b)" else` |
| Money, percent, date units, exact arithmetic | `increase_cap` (Money x Percent, Money x Number), `vacated + 21`, `add_months(today(), -12)`, `636/91315` kept exact |
| records, enums | `Lease`, `Property`, `Security`, `Deduction`, `Termination`; `OwnerKind`, `Region`, `Cause`, `DeductionKind` |
| `Optional` | `Published.april`, `max_rent -> Optional[Money]` (None: no cap), `relocation`, `documents_duty -> Optional[Norm]` |
| lists, dicts | `inc.history`, `m.deductions`; `CpiTable.los_angeles: dict[Int, Published]` |
| `match` | `series` (region) |
| imports across modules | `us.ca.civ.*` statutes, `contracts.ca_lease.*` lease |
| `@amends` | 8 amendments in `california.stone` |
| `prior` in amendments | `security_cap`, `rent_cap`: the clause's own value |
| `assume` preconditions | `deposit_deadline`: the date of application is after the move-out; `final_rent_due`, `relocation` |
| `test` | 32 cases in `tests.stone` (`stone test`); 15 properties proved, 3 failed with witnesses (`stone check`) |
| `cites()` | cases that name the provision that decided them, e.g. `"§1950.5(c)(5)(A)" in cites(security_due(small))` |
| norms | `must` with `by` and `else_` (`security_return_duty`, `relocation`), `must_not` (`wear_and_tear_ban`), `may` (`small_claims_action`) |
| aggregates | `sum` (deductions, late fees), `count` (increments), `min` (lowest rent) |
| conflict, gap, dead rule, missing key | see "Checking" |
| `@in_force` versions + `today()` + `--at` | `deposit_cap` (2 versions), `cost_of_living_change` (2 versions), `max_rent`, `overcharge_damages`, `just_cause_required`, `termination_notice_valid`, `relocation` |
| dated `@amends` | `rent_cap`, `just_cause` in `california.stone` |
| a rule dated in its condition | `termination_notice_valid`: `today() >= SB567_OPERATIVE` |
| record invariants | `Security`, `Landlord`, `Deduction`, `Published`, `RentPeriod`, `Increase`, `Termination`, `Lease`, `LatePayment`; `MoveOut` with `today()`: the date of application is after the move-out |
| Optional narrowing | `april_or_march`, the AB 1482 `cost_of_living_change`, `limit` |
| `in`, `not in` | `small_landlord`, `exempt_owner`, `natural_owner`, `allowed_deduction` |
| rule table (comptime loop) | `cause_kind` over `CAUSES` |
| list comprehension, `+` on lists | `lowest_rent`; `sum(... for d in m.deductions)` in `refund` |
| `replace` | the cases of `tests.stone`: `replace(MAYA_LEASE, waterbed=True)` |
| Money in cents | `floor(..., 2)` in `max_rent`; inputs in whole cents |
| `months_between`, `end_of_month` | `max_new_rent`, `twelve_months`, `new_building`, `count` in `max_rent`; `final_rent_due` |
| multi-target `@amends` | `nothing_nonrefundable` on `cleaning_fee_kept` and `pet_fee_kept` |
| `repealed` run error | `rent_overcharge` and `just_cause_required` after 2030 |

Not used: `@repeals`. The 2030 sunset is written in §§1946.2(n) and 1947.12(o) themselves, so `until=` on the functions says it; `@repeals` is for a repeal written in another law.

## Simplifications and legal uncertainties

Each one is also a comment in the code.

- **(c)(2) advance payment**: modeled as allowed on top of the one-month cap. The text only says the subdivision "does not prohibit" it.
- **Old service member rule**: (c)(2)(A)-(B) of the pre-2024 text is one fact, `service_member_exception`. The lease records no credit history or group rental, so `security(l)` sets it to `False`. (c)(4) (higher security for a service member, from 2025) is not modeled.
- **Improvements**: (b) lists purposes "including, but not limited to"; a deduction for an improvement is read as outside them, after AB 2801 sec. 1.
- **Bad faith damages**: (m) says "up to twice"; Stone gives the maximum. Bad faith itself is a fact the court finds.
- **Late fee**: §1671(d) and *Orozco* turn on facts the court finds; no statute sets a percentage. Unpaid late charges are deducted from the security at move-out, as Lease §9(a) "deductions allowed by this Lease".
- **Lease §8**: read as ending only the month-to-month tenancy after the term, with 60 days' notice from the landlord (§1946.1 is not modeled). The tenant's 30-day notice is not modeled.
- **Small claims**: (o) depends on the jurisdictional amount of Code Civ. Proc. §116.220; `small_claims_action` does not model it.
- **Rent cap**: mobilehomes, subleases (c), the notice of §827 (e), new BLS areas (g)(1)(C), and the 2019 rollback (h)(2)-(3) are not modeled. Flooring the cap to a cent is a reading, not in the text. AB 1482's (g)(2) "from April 1 [...] to April 1" is read as the April index of the prior year and of the current year.
- **Just cause**: adult tenants added before 24 months ((a)(1)-(2)), exemptions (e)(1), (2), (4), (5), the cure notice (c), and the required content of the notices are not modeled. For an owner move-in, an LLC of natural persons counts as a natural owner ((viii)(II)(ic)).
- **Local law**: Irvine is assumed to have no local rent control or just cause ordinance (`stricter_local_control = false`). Many California cities do.
- **AB 1482 start**: §1946.2 as added by AB 1482 had no operative date; it took effect on 1 January 2020 (Cal. Const. art. IV, §8(c)(1)).
- **CPI data**: the 2026 values are those BLS returned on 2026-12-13. The California CPI of the DIR is not in the facts (`california: {}`), so a unit outside the four areas is a missing key.

## Sources

Read on 2026-12-13. leginfo.legislature.ca.gov blocks plain HTTP clients (403); the pages were read in a normal browser session, so these are the official texts.

| Source | What |
| --- | --- |
| [Civ. Code §1950.5](https://leginfo.legislature.ca.gov/faces/codes_displaySection.xhtml?lawCode=CIV&sectionNum=1950.5) | as amended by AB 414 (Stats. 2025, ch. 340) |
| [AB 12 (Stats. 2023, ch. 733)](https://leginfo.legislature.ca.gov/faces/billTextClient.xhtml?bill_id=202320240AB12) | sec. 1: text until 1 July 2024; sec. 2: text from 1 July 2024 |
| [AB 2801 (Stats. 2024, ch. 280)](https://leginfo.legislature.ca.gov/faces/billTextClient.xhtml?bill_id=202320240AB2801) | photographs (g), cleaning limits (e)(2) |
| [Civ. Code §1940.5](https://leginfo.legislature.ca.gov/faces/codes_displaySection.xhtml?lawCode=CIV&sectionNum=1940.5) | (g) waterbeds |
| [Civ. Code §1947.12](https://leginfo.legislature.ca.gov/faces/codes_displaySection.xhtml?lawCode=CIV&sectionNum=1947.12) | SB 567 version, operative 1 April 2024 |
| [Civ. Code §1946.2](https://leginfo.legislature.ca.gov/faces/codes_displaySection.xhtml?lawCode=CIV&sectionNum=1946.2) | as amended by AB 1529 (Stats. 2025, ch. 203) |
| [AB 1482 (Stats. 2019, ch. 597)](https://leginfo.legislature.ca.gov/faces/billTextClient.xhtml?bill_id=201920200AB1482) | original §§1946.2, 1947.12; (g)(2) April to April |
| [AB 3088 (Stats. 2020, ch. 37)](https://leginfo.legislature.ca.gov/faces/billTextClient.xhtml?bill_id=201920200AB3088) | urgency statute of 31 August 2020: the CPI rule (g)(3) |
| [SB 567 (Stats. 2023, ch. 290)](https://leginfo.legislature.ca.gov/faces/billTextClient.xhtml?bill_id=202320240SB567) | versions from 1 April 2024: damages (k), owner move-in (b)(2)(A)(viii) |
| [Civ. Code §1671](https://leginfo.legislature.ca.gov/faces/codes_displaySection.xhtml?lawCode=CIV&sectionNum=1671), [§1951.5](https://leginfo.legislature.ca.gov/faces/codes_displaySection.xhtml?lawCode=CIV&sectionNum=1951.5) | liquidated damages |
| [Orozco v. Casimiro (2004) 121 Cal.App.4th Supp. 7](https://www.courtlistener.com/opinion/7428089/orozco-v-casimiro/) | CourtListener (also blocks plain HTTP clients; read in a browser) |
| BLS API: [CUURS49ASA0](https://api.bls.gov/publicAPI/v1/timeseries/data/CUURS49ASA0), [CUURS49BSA0](https://api.bls.gov/publicAPI/v1/timeseries/data/CUURS49BSA0), [CUURS49CSA0](https://api.bls.gov/publicAPI/v1/timeseries/data/CUURS49CSA0), [CUURS49ESA0](https://api.bls.gov/publicAPI/v1/timeseries/data/CUURS49ESA0) | CPI-U, all items, not seasonally adjusted: Los Angeles, San Francisco, Riverside, San Diego, 2018-2026 |

## Manifests

The runs are `test` blocks in `contracts/ca_lease/tests.stone` (32 cases, named for the clause or provision that decides them) and `us/ca/civ/tests.stone`. Each lease case starts from `MAYA_LEASE`, the signed lease in `lease.stone`, and changes one fact with `replace`. The expected findings are `@expect` decorators in the code; `one_month_for_large_landlords_after_ab12` proves the AB 12 cap for every day from 2024-07-01. Every expected value was computed by hand first, then confirmed with `stone run`.
