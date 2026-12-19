# Stone examples

Start with the [California employment agreement](contracts/employment/README.md). It imports [the standard library](../std/README.md), checks a severance form and tests five court decisions.

- [Mass layoffs](policy/layoffs/README.md): would a federal WARN check miss a California notice requirement?
- [Worker classification](policy/worker_status/README.md): why does an independent cake decorator count as a bakery employee?
- [One noncompete, two laws](contracts/noncompete/README.md): compare the same paid restriction in California and Italy.

For math examples, see [two Lean translations](math/README.md): a proved inequality and a bounded check of an induction lemma.

```bash
cd examples
stone run us/usc/t26/s164.stone salt_deduction --input us/usc/t26/s164.single-2026.json
stone check us/usc/t26/s164.stone
```

Run these commands from `examples/`, the module root. The path `us/usc/t26/s164.stone` maps to `us.usc.t26.s164`. Stone loads the named file, its imports and applicable amendments. The input files sit next to the `.stone` file (spec section 8).

The tables below are tested. Each run is a `test` block in the `tests.stone` of its folder, named in the words of the law (`stone test`); the Case column is a short label for it, and the name of the JSON input when the docs show one. The properties `stone check` proves live in the same `tests.stone` files, and each finding has an `@expect(kind, reason)` in the code (`stone check .` exits 0). `tests/examples_parse.rs` parses every `.stone` file here.

| File | Law | Shows |
| --- | --- | --- |
| `us/usc/t26/s164.stone` | 26 U.S.C. 164(b)(6)-(7), SALT cap | enum, recursion on `year - 1`, failing `test` |
| `us/usc/t16/s5502.stone` | 16 U.S.C. 5502(6), vessel length | gap on one day |
| `us/usc/t20/s6335.stone` | 20 U.S.C. 6335(c)(1)(C), weighted child count | constant table, `test` with no inputs |
| `us/usc/t10/s1370.stone` | 10 U.S.C. 1370(f), reopening of retired grades | shared rules reused by a "deemed reference" |
| `us/usc/t10/s1370a.stone` | 10 U.S.C. 1370a(g) | contradiction between (g)(1) and (g)(2) |
| `it/tuir/art77.stone` | Art. 77 TUIR, IRES 24% | constants, one rule |
| `it/l208_2015/art1.stone` | L. 208/2015 art. 1 c. 65, +3.5 points for banks | `@amends` from another law |
| `it/tuir/art84.stone` | Art. 84 TUIR, loss carry-forward | `beats`, `Optional`, `dict`, aggregates, conflict, missing key |
| `contracts/lease.stone` + `contracts/italy.stone` | Italian 4+4 residential lease; L. 392/1978 arts. 2, 5, 11 and L. 431/1998 art. 3 c. 6 override its clauses | `@amends` with `prior`, `must`, `may`, `must_not`, month arithmetic (art. 2963 c.c.) |
| `contracts/escrow.stone` | Escrow sale, after Solidity escrow contracts | state machine, fold with `reduce`, norm lifecycle, `@invariant` |
| `it/cp/art624.stone` | Codice penale art. 624-625, theft | sentence range, failing `test` |
| `eu/gdpr/art33.stone` | GDPR art. 33 and 83(4) | `Optional[Norm]`, deadlines, fines |
| `us/ca/civ/s1950_5.stone` | Cal. Civ. Code 1950.5, deposit cap (AB 12 from 2024-07-01), deductions, 21 days | two versions with `@in_force`, `today()`, runs and checks `--at` a date |
| `contracts/ca_lease/` + `us/ca/civ/` | California lease with §§1950.5, 1947.12, 1946.2, 1671 | the v0.2 acceptance example: every feature, walkthrough in `contracts/ca_lease/README.md` |

## Running (the judge)

`stone run <file> <function> --input <json>`. Money is in euro for the Italian and EU files and in dollars for the US files. Values are exact: nothing is rounded unless the law says so.

### US Code

| File | Function | Case | Expected output |
| --- | --- | --- | --- |
| `us/usc/t26/s164.stone` | `salt_deduction` | `s164.single-2026` | `26900`: threshold 505,000; excess 45,000; 40,400 − 30% × 45,000 = 26,900 < 45,000 paid |
| `us/usc/t26/s164.stone` | `salt_deduction` | `s164.separate-2028` | `14242.3075`, see below |
| `us/usc/t26/s164.stone` | `salt_deduction` | `s164.separate-2025` | `12500`: excess 300,000 − 250,000 = 50,000; 40,000 − 15,000 = 25,000; halved |
| `us/usc/t26/s164.stone` | `salt_deduction` | `s164.joint-2025` | `10000`: excess 100,000; 40,000 − 30,000 = 10,000 (the floor) |
| `us/usc/t16/s5502.stone` | `length` | `s5502.modern` | `28.8`: max(96% × 30, 28.5) |
| `us/usc/t16/s5502.stone` | `length` | `s5502.gap-day` | error **gap**: built 1982-07-18, neither (6)(A) nor (6)(B) applies |
| `us/usc/t20/s6335.stone` | `weighted_count` | `s6335.county` | `236021.5`, see below |
| `us/usc/t20/s6335.stone` | `weighted_count` | `s6335.child-93810` | `217454.5` |
| `us/usc/t20/s6335.stone` | `weighted_count` | `s6335.child-93811` | `217454.5`: the same; the 93,811th child weighs nothing |
| `us/usc/t10/s1370.stone` | `may_reopen` | `s1370.fraud` | `true`: "(f)(2)" beats "(f)(1)" |
| `us/usc/t10/s1370a.stone` | `may_reopen` | `s1370a.fraud` | error **conflict**: "(g)(1)" gives `False`, "(g)(2)" gives `True` |
| `us/usc/t10/s1370a.stone` | `may_reopen` | `s1370a.final` | `false`: only "(g)(1)" applies |

`s164.separate-2028` (married filing separately, MAGI 300,000, paid 30,000):

```
threshold   2026: 505,000   2027: 101% = 510,050   2028: 101% = 515,150.50   halved: 257,575.25
excess      300,000 - 257,575.25 = 42,424.75          30% of it = 12,727.425
limitation  2026: 40,400    2027: 40,804            2028: 41,212.04
phased      41,212.04 - 12,727.425 = 28,484.615   (above the 10,000 floor)
cap         half: 14,242.3075                      deduction: min(30,000, 14,242.3075)
```

`s6335.county` (100,000 children):

```
(i)    2,311 children                 x 1.0 =   2,311
(ii)   7,913 - 2,312 + 1  =  5,602    x 1.5 =   8,403
(iii)  23,917 - 7,914 + 1 = 16,004    x 2.0 =  32,008
(iv)   93,810 - 23,918 + 1 = 69,893   x 2.5 = 174,732.5
(v)    100,000 - 93,812 + 1 = 6,189   x 3.0 =  18,567
                         99,999 children     236,021.5     (one child is in no clause)
```

### Italian corporate tax

| File | Function | Case | Expected output |
| --- | --- | --- | --- |
| `it/tuir/art77.stone` | `ires` | `art77.bank` | `275000`: (24% + 3.5%) × 1,000,000; trace shows "L. 208/2015, art. 1, c. 65" (from `art1.stone`, always loaded) beat "77.1" |
| `it/tuir/art77.stone` | `ires_rate` | `art77.bank` | `27.5%` |
| `it/tuir/art77.stone` | `ires` | `art77.ordinary` | `240000`: 24% × 1,000,000 |
| `it/tuir/art84.stone` | `deduction` | `art84.ordinary` | `{"startup": 0, "ordinary": 80000}`: min(90,000 left, 80% × 100,000) |
| `it/tuir/art84.stone` | `deduction` | `art84.startup` | `{"startup": 30000, "ordinary": 70000}`: start-up loss 2023 uses 30,000 at 100%; ordinary = min(90,000, 80,000, 100,000 − 30,000) |
| `it/tuir/art84.stone` | `deduction` | `art84.sale-alive` | `{"startup": 0, "ordinary": 50000}`, see below |
| `it/tuir/art84.stone` | `deduction` | `art84.sale-dead` | `{"startup": 0, "ordinary": 10000}`: the 2022 loss is lost (84.3); only the 2024 loss remains |
| `it/tuir/art84.stone` | `deduction` | `art84.conflict` | error **conflict** in `carried`: "84.2" gives `True`, "84.3" gives `False` |
| `it/tuir/art84.stone` | `deduction` | `art84.young` | error **missing key** `2021` in `c.revenue` (founded 2022, sale in 2023, reference year 2022) |

`art84.sale-alive.json`, step by step:

```
sale 2024, first half          -> reference year 2023 (losses up to 2023 are hit)
activity changed 2025          -> |2025 - 2024| = 1 <= 2, so §3 applies to the 2022 loss
§3-bis revenue  2023: 500,000  >  40% x (600,000 + 700,000) / 2 = 260,000   ok
§3-bis staff    2023: 200,000  >  40% x (210,000 + 190,000) / 2 =  80,000   ok   -> alive, "84.3-bis" beats "84.3"
§3-ter cap      appraisal 60,000 - 2 x contributions 10,000 = 40,000
hit losses      min(90,000, 40,000) = 40,000      free losses (2024): 10,000
ordinary used   min(50,000, 80% x 100,000, 100,000) = 50,000
```

### Contracts, crimes, data protection

| File | Function | Case | Expected output |
| --- | --- | --- | --- |
| `contracts/lease.stone` | `amount_owed` | `lease.march20` | `1060`: March rent 900 unpaid + February fee (7 − 3 grace) × 10 = 40 + March fee (15 − 3) × 10 = 120 |
| `contracts/lease.stone` | `amount_owed` | `lease.march30` | `1090`: 900 + 40 + min((25 − 3) × 10, 150) = 150 |
| `contracts/lease.stone` | `duties` | `lease.march30` | 3 norms, see below |
| `contracts/lease.stone` | `early_termination` | `lease.march30` | `may("Maria Rossi", "ask the court to terminate the lease for non-payment")`: March unpaid for 25 > 20 days, "art. 5 L. 392/1978, art. 1453 c.c." (`italy.stone`) beats "Contract §2" |
| `contracts/italy.stone` | `withdrawal_date` | `lease.withdraw` | `"2027-02-28"`: 31 August + 6 months; February has no 31st (art. 2963 c.c.) |
| `contracts/lease.stone` | `deposit_due` | `lease.deposit` | `2700`: Contract §5, within 3 × 900 |
| `contracts/lease.stone` | `deposit_due` | `lease.deposit-four-months` | `2700`: 3,600 agreed, "art. 11 L. 392/1978" (`italy.stone`) beats "Contract §5" |
| `contracts/escrow.stone` | `final_state` | `escrow.happy` | `"COMPLETE"`: §1 then §2 |
| `contracts/escrow.stone` | `final_state` | `escrow.refund` | `"REFUNDED"`: refund asked on 06-02, after the 05-31 deadline (§3) |
| `contracts/escrow.stone` | `final_state` | `escrow.early-refund` | `"AWAITING_DELIVERY"`: refund asked before the deadline has no effect (§4) |
| `contracts/escrow.stone` | `final_state` | `escrow.wrong-amount` | `"EXPIRED"`: 1,000 paid, price 1,200, so no deposit (§1); the next event, on 05-20, is after the 05-10 payment deadline (§6) |
| `contracts/escrow.stone` | `replay` | `escrow.missed-payment` | status `EXPIRED`, payment breached, delivery excused: a `TICK` on 05-11 (§6) |
| `it/cp/art624.stone` | `sentence` | `art624.simple` | `{"min_months": 6, "max_months": 36, "min_fine": 154, "max_fine": 516}` (624 c. 1) |
| `it/cp/art624.stone` | `sentence` | `art624.one` | `{"min_months": 24, "max_months": 72, "min_fine": 927, "max_fine": 1500}` (625 c. 1, destrezza) |
| `it/cp/art624.stone` | `sentence` | `art624.two` | `{"min_months": 36, "max_months": 120, "min_fine": 206, "max_fine": 1549}` (625 c. 2, destrezza + public transport) |
| `it/cp/art624.stone` | `ex_officio` | `art624.two` | `false`: needs the victim's complaint |
| `eu/gdpr/art33.stone` | `notify_authority` | `art33.late` | `must("Esempio S.p.A.", "notify ...", by 2026-03-05, else 40000000)`: max(10M, 2% × 2,000M) |
| `eu/gdpr/art33.stone` | `infringes_33_1` | `art33.late` | `true`: notified 03-06, after the 03-05 deadline, delay not justified |
| `eu/gdpr/art33.stone` | `notify_controller` | `art33.late` | `must("Cloud S.r.l.", "notify the controller ...", no date, else 10000000)`: 2% × 50M = 1M < 10M |
| `eu/gdpr/art33.stone` | `notify_authority` | `art33.unlikely` | `null`: "33(1), unless" beats "33(1)" |
| `eu/gdpr/art33.stone` | `infringes_33_1` | `art33.unlikely` | `false` |

### Law in time

`--at YYYY-MM-DD` sets the date of application (`at` on a `test` block). A run picks the version of `deposit_cap` in force on that date; `--trace` shows its window.

| File | Function | Case | At | Expected output |
| --- | --- | --- | --- | --- |
| `us/ca/civ/s1950_5.stone` | `deposit_cap` | `s1950_5.furnished` | 2024-06-30 | `6000`: three months' rent for a furnished unit, before AB 12 |
| `us/ca/civ/s1950_5.stone` | `deposit_cap` | `s1950_5.furnished` | 2024-07-01 | `2000`: one month's rent, "1950.5(c)(1)" |
| `us/ca/civ/s1950_5.stone` | `deposit_cap` | `s1950_5.small` | 2025-01-01 | `4000`: small landlord, "§1950.5(c)(5)(A)" beats "(c)(1)" |
| `us/ca/civ/s1950_5.stone` | `deposit_cap` | `s1950_5.service-member` | 2025-01-01 | `2000`: "(c)(5)(B)": (A) does not apply to a service member |
| `us/ca/civ/s1950_5.stone` | `lawful` | `s1950_5.deposit` | 2024-06-01 | `true`: 5,000 ≤ 6,000 |
| `us/ca/civ/s1950_5.stone` | `lawful` | `s1950_5.deposit` | 2024-08-01 | `false`: 5,000 > 2,000 |

The California lease adds 53 more runs with `"at"`; they are explained step by step in `contracts/ca_lease/README.md`.

Lease `duties` on 2026-03-30 (rent due on the 5th, March unpaid for 25 days):

| Kind | Who | Action | By | Else |
| --- | --- | --- | --- | --- |
| must | Luca Bianchi | pay the next monthly rent (Contract §3) | 2026-04-05 | 150 |
| may | Maria Rossi | ask the court to terminate the lease for non-payment (25 > 20 days: art. 5 L. 392/1978 beats Contract §2) | | |
| must | Maria Rossi | return the deposit with legal interest (Contract §6) | 2030-01-31 (end 2030-01-01 + 30 days) | |

The statutes that give norms with no clause behind them are functions of `italy.stone`: `sublet_ban` (art. 2 L. 392/1978, a `must_not` for the tenant) and `withdrawal_date` (art. 3 c. 6 L. 431/1998).

## Checking (the drafter)

`stone check <file>...`. Name the law module and the `tests.stone` next to it: the module holds the rules, `tests.stone` the properties. Expected findings:

| Files | Expected report |
| --- | --- |
| `us/usc/t26/s164.stone` | The model omits the pre-2025 version. The filing-status comparison tests an assumption, not a statutory requirement. |
| | `cap_floor` proved |
| `us/usc/t16/s5502.stone` | **gap** in `length`: witness `v.built = 1982-07-18` |
| `us/usc/t20/s6335.stone` | `brackets_touch` **failed**: `i = 3`, "(iv)" ends at 93,810 and "(v)" starts at 93,812 |
| | `every_child_counted` **failed**: witness `children = 93811` (any value ≥ 93,811): counted 93,810 |
| `us/usc/t10/s1370.stone` | nothing to report: "(f)(2)" beats "(f)(1)"; "(d)" and "(f)(2)" agree |
| `us/usc/t10/s1370a.stone` | **conflict** in `may_reopen`: "(g)(1)" `False`, "(g)(2)" `True`. Witness: not conditional, any 1370(f)(2) ground (for example fraud) |
| `it/tuir/art77.stone` | nothing to report |
| `it/l208_2015/art1.stone`, `it/l208_2015/tests.stone` | `rate_is_bounded` proved, `banks_pay_more` proved |
| `it/tuir/art84.stone`, `it/tuir/tests.stone` | **conflict** in `carried`: "84.2" (`True`) and "84.3" (`False`), because "84.3" beats only "84.1". Witness: a loss of a new activity in the first 3 periods, control sold and main activity changed within 2 periods, loss year ≤ reference year, revenue or staff costs not above 40% of the 2-year average |
| | **missing key** in `alive`: `c.revenue[r - 2]` (and `r - 1`, and the same for `c.staff_costs`). Witness: a company whose revenue has no entry for the reference year minus 2, such as one founded in the year before the reference year |
| | `losses_never_exceed_income` proved |
| `contracts/lease.stone`, `contracts/italy.stone`, `contracts/tests.stone` | `late_fee_within_cap` proved, `on_time_costs_nothing` proved |
| `contracts/escrow.stone`, `contracts/tests.stone` | `never_both_released_and_refunded`, `duties_resolved_by_deadline`, `no_refund_before_deadline` (`@invariant`), `complete_stays_complete`, `refunded_stays_refunded` proved |
| `it/cp/art624.stone`, `it/cp/tests.stone` | `more_circumstances_never_lower_prison` proved |
| | `more_circumstances_never_lower_fine` **failed**. Witness: `a` with one circumstance (min fine €927, 625 c. 1), `b` with two (min fine €206, 625 c. 2). L. 103/2017 raised the fines of 625 c. 1 only |
| `eu/gdpr/art33.stone`, `eu/gdpr/tests.stone` | `on_time_never_infringes`, `fine_cap_at_least_ten_million`, `fine_cap_at_least_two_percent` proved |
| `us/ca/civ/s1950_5.stone`, `us/ca/civ/tests.stone` | `never_above_three_months`, `ab12_never_above_two_months` proved (without advance payments); `one_month_for_large_landlords` **failed**: witness `today() = 1900-01-01`, any day before AB 12 |
| | **conflict** in `deposit_cap`, both versions: an advance payment of 6 months' rent (c)(2) against the small landlord cap (c)(5)(A), or the old service member cap |
| | with `--at 2025-01-01`: all three proved, the conflict stays |
| `us/ca/civ/`, `contracts/ca_lease/` | see `contracts/ca_lease/README.md` |

Each failed finding has an `@expect` with its reason, and `tests/checks.rs` runs `stone check` on the whole folder. Unknown results need `@expect("unknown", reason)` too: `lease.stone`, `italy.stone` and `s1947_12.stone` have a few (lists longer than 3 items).

### Preconditions

A record states the domain of a real case as class invariants (`assume` in the class body), and a function adds its own with `assume`. Input dates need none: every input date and `today()` lies in 1900-01-01 to 2199-12-31 (docs/spec.md section 3, Dates). Each assume cites why the limit is real:

| File | Precondition | Why |
| --- | --- | --- |
| `it/tuir/art84.stone` | `Company`: periods 1900-2200, founded ≤ sale ≤ period assessed; `carried`: a loss is from an earlier period of the company | a sale after the period assessed cannot change a return already due |
| `us/usc/t26/s164.stone` | `year >= 2018` | (6): "a taxable year beginning after December 31, 2017" |
| `contracts/lease.stone` | `Lease`: term 1-360 months; `due_date`: `0 <= k <= l.term_months` | art. 1573 c.c. cuts a lease to 30 years; installments exist only during the term |
| `eu/gdpr/art33.stone` | `Breach`: aware on or after 2018-05-25 | art. 99(2): the GDPR applies from 25 May 2018 |

Preconditions never hide a finding of the law itself: the art. 84 conflict and missing key, the s164 gap and failed check stay. Known checker issues are in `ISSUES.md`.

## Sources

Read on 2026-12-13. Italian texts from Brocardi (Normattiva is the official source; not compared line by line). US Code from Cornell LII. GDPR from the Official Journal text. Uncertain points are marked in the module docstrings: the SGR exclusion in L. 208/2015 c. 65, the art. 625 c. 2 fine amounts.
