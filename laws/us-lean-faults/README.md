# US Code logic faults from lean-us-law, checked by Stone

[lexifina/lean-us-law](https://github.com/lexifina/lean-us-law) lists logic faults in the US Code that an LLM found by **reading** (`results/by-family/logic.csv`, `UsLaw/Faults/Usc/<Kind>/F*.lean`). This pack encodes 8 of them, plus one false alarm, from the official text, so the **solver** finds each fault and gives a concrete case.

```bash
cd laws/us-lean-faults
stone check usc/t5                                                                      # the drafter
stone run usc/t5/s5343.stone hourly_pay --input usc/t5/s5343.evening-to-night.json --trace   # the judge
```

This folder is its own module root: `usc/t12/s635i_3.stone` is the module `usc.t12.s635i_3` (12 U.S.C. 635i-3). Every text was read on 2026-12-13 on Cornell LII; each module docstring says what was read and what is not encoded. Each folder's `tests.stone` holds the cases (named for the provision they show) and the properties `stone check` proves or refutes; `@expect` decorators hold the expected findings.

## The faults

| Section | lean-us-law kind: claim | Real? | `stone check` reports |
| --- | --- | --- | --- |
| [42 U.S.C. 12747(b)(3)](https://www.law.cornell.edu/uscode/text/42/12747) `usc/t42/s12747.stone` | **gap**: before July 11, 2026 a participating jurisdiction allocated $500,000 to $749,999 gets nothing, one under $500,000 does | **Yes, narrow.** Pub. L. 119-101 raised the general threshold to $750,000 but kept $500,000 "before July 11, 2026". The amended text binds from that day, so it only bites fiscal year 2026 allocations (for example a recalculation) | `larger_amount_never_loses_allocation` **failed**: same jurisdiction, same day before July 11, 2026, $0 gets an allocation and $500,000 does not. `participating_always_receives_before_amendment` **failed** at $500,000; the same check after the amendment is **proved** |
| [12 U.S.C. 635i-3(g)](https://www.law.cornell.edu/uscode/text/12/635i-3) `usc/t12/s635i_3.stone` | **gap**: the report is annual but covers "the previous 6-month period" | **Yes.** Pub. L. 106-569 (2000) changed "every 6 months" to "an annual report" and left (g)(2)(B) alone | `every_offer_is_reported` **failed**: offer 2001-01-31, report 2001-08-01 (the previous report fell on 2000-08-01). Run: an offer of 2025-03-01 is in no report due 2025-10-15 |
| [5 U.S.C. 5343(f)](https://www.law.cornell.edu/uscode/text/5/5343) `usc/t5/s5343.stone` | **contradiction**: a shift can have a majority of hours both in 3 p.m.-midnight (7.5%) and in 11 p.m.-8 a.m. (10%) | **Yes.** No priority rule; 5 CFR 532.505 does not settle it | **conflict** in `night_differential`, witness `start=359` (17:59), 12 hours. `eight_hour_shifts_have_one_rate` **failed**: 19:59 to 03:59. Run: 19:30 to 03:30 is a conflict |
| [25 U.S.C. 3803(e)(3)](https://www.law.cornell.edu/uscode/text/25/3803) `usc/t25/s3803.stone` | **contradiction**: six lives are both High ("six or more") and Significant ("between one and six") | **Yes, and wider.** Inclusive "between": 6 lives is a conflict. Exclusive: 1 life is in no class. The "or ... property damage" branches also overlap | **conflict** in `risk_hazard` (witness: 1 life, extensive damage); **conflict** and **gap** in `risk_hazard_exclusive` (gap witness: 1 life, limited damage). Runs: 6 lives is a conflict, 1 life is a gap in the exclusive reading |
| [10 U.S.C. 4864(k)(2)](https://www.law.cornell.edu/uscode/text/10/4864) `usc/t10/s4864.stone` | **conflictingDefinition**: (A) has no end date, so after Dec. 23, 2024 "auxiliary ship" both excludes and includes icebreakers | **Yes**, though the intent is clear: (B) is later and more specific. The fix is `beats "(k)(2)(A)"` | **conflict** in `icebreaker_is_auxiliary_ship`, witness: contract of 2028-06-23, no Navy certification |
| [46 U.S.C. 2101(55)](https://www.law.cornell.edu/uscode/text/46/2101) `usc/t46/s2101.stone` | **impossibleRule**: "and" needs a vessel both at least and less than 100 gross tons | **Yes, but not impossible.** Each clause also accepts an alternate tonnage (section 14302), so a vessel with 120 regulatory and 90 convention tons meets both. Every ordinary vessel is left out, including the common 6-passenger charter boat | `one_tonnage_never_qualifies` and `qualifying_vessel_carries_at_most_6` **proved**; `large_charter_with_12_passengers_qualifies` **failed**: 100 tons, 7 passengers, chartered with crew. Runs: the 30-ton "six-pack" boat is `false`, the two-tonnage vessel `true` |
| [11 U.S.C. 362(c)(4)(D)(i)(III)](https://www.law.cornell.edu/uscode/text/11/362) `usc/t11/s362.stone` | **invertedRule**: "will not be concluded" inverts the bad-faith presumption | **Yes.** The parallel clause (c)(3)(C)(i)(III) of the same 2005 Act says "will be concluded" | `c3_and_c4_agree` **failed** (no change, case expected to fail); `promising_case_is_not_presumed_bad_faith_c4` **failed** (no change, case expected to succeed); the same check for (c)(3) is **proved** |
| [42 U.S.C. 19502(a)(4)-(5)](https://www.law.cornell.edu/uscode/text/42/19502) `usc/t42/s19502.stone` | **circular**: "eligible landlord" counts "eligible rental properties", which are leased "by an eligible landlord" | **Yes, and worse than style.** With 10 or more candidate properties there is no consistent answer: eligible gives 10 eligible properties (not eligible), not eligible gives 0 (eligible) | **cycle** `eligible_landlord -> eligible_rental_properties -> eligible_landlord`. `some_reading_is_consistent` **failed**: an individual with 10 single-unit properties. `at_most_one_reading_is_consistent` **proved** |
| [42 U.S.C. 7541(c)(6)](https://www.law.cornell.edu/uscode/text/42/7541) `usc/t42/s7541.stone` | **contradiction**: a 6,000-lb diesel truck is "up to 6,000" (10 years) and "6,000 or more" (11 years) | **No, a false alarm.** (A) is for "the standards under section 7521(g)" (trucks up to 6,000 lbs.), (B) for those under 7521(h) (more than 6,000). Only (A) can apply at 6,000 | No conflict in `useful_life`; `six_thousand_pound_truck_gets_10_years` **proved**. `useful_life_naive`, which drops the standards as lean-us-law read it, has the **conflict** |

## Runs (the judge)

Every case is a `test` block in `tests.stone`. A fault happens at run time in these (the case names are shortened):

| File | Function | Case | Result |
| --- | --- | --- | --- |
| `usc/t42/s12747.stone` | `receives_allocation` | $600,000, 2026-06-01 | `false`; $400,000 is `true`, $600,000 on 2026-10-01 is `true` |
| `usc/t12/s635i_3.stone` | `described_in` | offer 2025-03-01, report 2025-10-15 | `false`, though the offer falls between the two annual reports |
| `usc/t5/s5343.stone` | `hourly_pay` | 19:30, 8 hours, $30 | error **conflict**; 16:00 gives `32.25`, 00:00 gives `33` |
| `usc/t25/s3803.stone` | `risk_hazard` | six lives | error **conflict** |
| `usc/t25/s3803.stone` | `risk_hazard_exclusive` | one life, limited damage | error **gap** |
| `usc/t10/s4864.stone` | `icebreaker_is_auxiliary_ship` | contract of 2025-03-01 | error **conflict**; with the certification `false` |
| `usc/t46/s2101.stone` | `uninspected_passenger_vessel` | 150-ton charter yacht, 30-ton six-pack boat | `false`, `false`; 120/90 tons is `true` |
| `usc/t11/s362.stone` | `presumed_bad_faith_c4` | no change, case expected to be concluded | `true` (and `presumed_bad_faith_c3` is `false`) |
| `usc/t42/s19502.stone` | `eligible_if` | 12 properties, assumed eligible / not eligible | `false`, `true`: neither answer agrees with itself |
| `usc/t42/s7541.stone` | `useful_life_naive` | 6,000 lb diesel truck | error **conflict**; `useful_life` with the 7521(g) standard gives 10 years / 100,000 miles, with 7521(h) error **assume** (the standard does not cover the truck) |

The literal circular definitions are in `.compile-errors/s19502.stone`. `stone run` rejects them with a `cycle` error before evaluation.

## How faithful

- Every rule quotes the statute. `[...]` marks words left out of a quote, never changed words.
- Facts the statute leaves to an official (the report day in 635i-3, which tonnage the Secretary prescribes in 2101) are inputs, so the checker tries every choice.
- Domain limits (no negative counts or tonnage, shifts of at most 12 hours) are `assume` invariants on the fact records. Function preconditions only remove dates outside the period the text governs and standards that do not cover the vehicle.
- Language problems met while writing this pack, with repros: [ISSUES.md](ISSUES.md).
