# US labor and benefits in Stone

Federal minimum wage and overtime (FLSA), FMLA eligibility and leave, and the Social Security retirement benefit, written in Stone. Every rule cites its paragraph and quotes the text.

```bash
cd laws/us-labor-benefits
stone run usc/t29/tests.stone codex.us.usc.t29.s207.wages_due --input usc/t29/s207.cfr-778-110b.json --trace   # the judge
stone check ../../library/codex/us/usc/t29/s2611.stone --root ../../library
```

Title 29 and the Title 42 civil rights modules ship in [Codex](../../library/README.md). Their tests and example facts live here with the Social Security pack.

## Coverage

| File | Law | What is encoded |
| --- | --- | --- |
| [s2000e](../../library/codex/us/usc/t42/s2000e.stone) and [s2000e_2](../../library/codex/us/usc/t42/s2000e_2.stone) | 42 USC §§2000e(b), 2000e-2(a)(1), (e)(1), (m) | employer coverage, refusal to hire on one proven ground, occupational qualification exception |
| [s1981a](../../library/codex/us/usc/t42/s1981a.stone) | 42 USC §1981a(a), (b)(1)-(3) | intentional discrimination, accommodation defense, punitive damages and the combined cap per complaining party for a single workforce band |
| [usc/t29/s206.stone](../../library/codex/us/usc/t29/s206.stone) | 29 U.S.C. 206(a)(1), (g); 216(b) | minimum wage by date ($5.15 from 1997, $5.85, $6.55, $7.25 from 24 July 2009), youth wage $4.25, the pay duty with liquidated damages |
| [usc/t29/s207.stone](../../library/codex/us/usc/t29/s207.stone) | 29 U.S.C. 207(a)(1), (e); 29 CFR 778.107, 778.109, 778.110 | regular rate, half-time premium after 40 hours, minimum wage floor, 213(a)(1) exemption |
| [Codex: 29 CFR 541](../../library/codex/us/cfr/t29/p541.stone) | 29 CFR 541.600, 541.601, 541.602(a)(3) | salary level $684 ($455 territories, $380 American Samoa), HCE $107,432, 10% bonus credit, computer employees $27.63/h, licensed professionals |
| [usc/t29/s2611.stone](../../library/codex/us/usc/t29/s2611.stone) | 29 U.S.C. 2611(2), (4) | eligible employee (12 months, 1,250 hours, 50 within 75 miles, federal title 5 exclusion), covered employer |
| [cfr/t29/p825.stone](../../library/codex/us/cfr/t29/p825.stone) | 29 CFR 825.110(b) | how the 12 months count after a break in service (seven-year rule, USERRA, rehire agreements, employer policy) |
| [usc/t29/s2612.stone](../../library/codex/us/usc/t29/s2612.stone) | 29 U.S.C. 2612(a), (f)(1) | 12 workweeks, 26 for servicemember caregivers, combined 26, birth/placement expiry, COVID leave window of 2020, spouses at the same employer |
| `usc/t42/s415.stone` | 42 U.S.C. 415(a)(1)(A)-(B), (e)(2) | bend points from the wage index, PIA 90/32/15 percent, rounding |
| `usc/t42/s416.stone` | 42 U.S.C. 416(l); 20 CFR 404.102 | retirement age 65 to 67 by year of attaining 62, "day before your birthday" |
| `usc/t42/s402.stone` | 42 U.S.C. 402(a), (q), (w); 415(g) | early retirement reduction (5/9 and 5/12 of 1 percent), delayed retirement credits by cohort, rounding |

Not encoded (each module docstring lists its own limits): state minimum wages, tip credit, the other overtime exemptions, salaried non-exempt employees other than "salary for all hours", FMLA airline crews and (f)(2), cost-of-living increases, spouse and survivor benefits, disability, the earnings test.

## Running (the judge)

`stone run <file> <function> --input <json>`. 57 runs as `test` blocks in the `tests.stone` of each folder, all passing. Money is exact: nothing is rounded unless the law says so.

### FLSA

| File | Function | Case | Expected | Why |
| --- | --- | --- | --- | --- |
| `s206` | `minimum_wage` | `youth-day-90` | `4.25` | hired 1 June, 29 August is the 90th day, age 18 |
| `s206` | `minimum_wage` | `youth-day-91` | `7.25` | the 91st day |
| `s206` | `minimum_wage` | `turns-20` | `7.25` | 20th birthday inside the 90 days |
| `s206` | `minimum_wage` | `day-before-2008-raise` | `5.85` | 23 July 2008; $6.55 starts 24 July |
| `s206` | `minimum_wage` | `pre-1997` | error `assume` | before the oldest encoded rate |
| `s206` | `pay_duty` | `adult-2026` | `must`, else `51` | 38 h × 7.25 = 275.50, paid 250, shortfall 25.50, doubled by 216(b) |
| `s207` | `wages_due` | `cfr-778-110b` | `637` | the example of 778.110(b): $12 × 46 h + $46 bonus = 598, rate 13, + 6 × 6.50 |
| `s207` | `wages_due` | `below-minimum` | `344.375` | $5/h × 45 h: floor 7.25 × 45 = 326.25, premium at the minimum (778.107) 5 × 3.625 |
| `s207` | `wages_due` | `manager-683` | `751.3` | $683 a week, $1 under the level: not exempt; 683 + 10 × 6.83 |
| `s207` | `wages_due` | `manager-bonus` | `684` | $620 + $64 bonus (≤ 10% of 684): exempt, no overtime |
| `s207` | `wages_due` | `no-hours` | error `assume` | no hours, no regular rate |
| `p541` | `exempt` | `puerto-rico-455` / `puerto-rico-federal` | `true` / `false` | $455 applies only to non-federal employers |
| `p541` | `salary_level` | same two | `455` / `684` | |
| `p541` | `exempt` | `hce` | `true` | $110,000 a year, $700 a week, one exempt duty |
| `p541` | `exempt` | `computer-27-62` / `computer-27-63` | `false` / `true` | hourly computer employees |
| `p541` | `exempt` | `bonus-over-10-percent` | `false` | 600 + min(84, 68.40) = 668.40 < 684 |
| `p541` | `exempt` | `doctor-no-salary` | `true` | 541.600(e) |

### FMLA

| File | Function | Case | Expected | Why |
| --- | --- | --- | --- | --- |
| `s2611` | `eligible` | `eligible` | `true` | 3 years, 1,300 h, worksite of 20 but 60 within 75 miles |
| `s2611` | `eligible` | `small-worksite` | `false` | 20 at the worksite, 45 within 75 miles |
| `s2611` | `eligible` | `hours-1249-5` | `false` | half an hour short |
| `s2611` | `eligible` | `userra-exactly-7-years` | `false` | see legal problem 1 |
| `s2611` | `eligible` | `userra-7-years-1-day` | `true` | one day longer: (b)(2) applies |
| `s2611` | `eligible` | `small-employer` | `false` | 19 and 12 weeks with 50 employees |
| `p825` | `counted_weeks` | `seven-years-exactly` / `policy-counts` / `short-break` | `20` / `60` / `55` | |
| `p825` | `employed_12_months` | same three | `false` / `true` / `true` | 52 weeks = 12 months |
| `s2612` | `weeks_available` | `birth` | `8` | 12 − 4 used |
| `s2612` | `weeks_available` | `birth-expired` | `0` | starts on the first anniversary of the birth ((a)(2)) |
| `s2612` | `weeks_available` | `caregiver` | `21` | 26 − 5 weeks of (a)(1) leave ((a)(4)) |
| `s2612` | `weeks_available` | `caregiver-period-over` | `0` | the single 12-month period ended |
| `s2612` | `weeks_available` | `spouses-parent` | `2` | 12 − 1 − 9 used by the spouse ((f)(1)(B)) |
| `s2612` | `weeks_available` | `covid-2021` | `0` | (a)(1)(F) ended 31 December 2020 |
| `s2612` | `weeks_available` | `own-health-in-caregiver-period` | `2` | min(12 − 6, 26 − 6 − 18) |

### Social Security

| File | Function | Case | Expected | Why |
| --- | --- | --- | --- | --- |
| `s415` | `pia` | `first-bend-2025` | `1103.4` | 90% × 1,226 |
| `s415` | `pia` | `above-second-2025` | `3317.5` | 1,103.40 + 32% × 6,165 + 15% × 1,609 = 3,317.55, down to a dime |
| `s415` | `pia` | `cents-2026` | `2665.8` | AIME 6,000.99 → 6,000; 2026 bend points 1,286 and 7,749 |
| `s415` | `bend_points` | `bends-2025` / `bends-2022` | `1226`, `7391` / error `assume` | 180 × 66,621.80 / 9,779.44 = 1,226.24 |
| `s416` | `retirement_age` | `born-1960-01-01` / `born-1960-01-02` / `born-1943-01-01` | `802` / `804` / `790` | months; born 1 January counts with the year before |
| `s402` | `monthly_benefit` | `fra-2025` | `2631` | PIA 2,631.00, claimed at 67 |
| `s402` | `monthly_benefit` | `early-2025` | `1852` | 59 months early: 36 × 5/9 + 23 × 5/12 = 29.58%; reduction 778.3375 → 778.40 (up to a dime, (q)(8)); 1,852.60 → 1,852 |
| `s402` | `monthly_benefit` | `at-70-2025` | `3262` | 36 months × 2/3% = 24%; 2,631 × 1.24 = 3,262.44 |
| `s402` | `monthly_benefit` | `high-earner-69` | `3848` | 3,317.50 × 1.16 = 3,848.30 |
| `s402` | `monthly_benefit` | `born-jan-1` / `born-jan-2` | `2600` / `2631` | one day of birth moves the worker to the 2024 bend points |
| `s402` | `monthly_benefit` | `no-bend-points` | error `assume` | attains 62 in 2022: no wage index encoded for 2020 |
| `s402` | `drc_rate` | `drc-2004` / `drc-1988` / `drc-2025` | `0.625%` / `7/24%` / `2/3%` | (w)(6)(C) by recursion; 7.5% a year for 2004 matches SSA |

## Checking (the drafter)

`stone check $(find . -name '*.stone')`: 217 queries, 212 proved, 2 failed, 3 unknown. Each failed and unknown finding has an `@expect` with its reason.

| File | Proved | Failed | Unknown |
| --- | --- | --- | --- |
| `s206` | `youth_wage_never_above_standard`, `rate_never_falls`, `adult_gets_standard_rate` | | dead rule of `pay_duty` (Norm) |
| `s207` | `overtime_never_below_regular_pay`, `overtime_rate_at_least_time_and_a_half`, `overtime_at_least_one_and_a_half_minimum_wage` | `exempt_salary_covers_minimum_wage` | `one_more_hour_never_pays_less` (timeout) |
| `p541` | `low_salary_never_exempt_by_salary`, `no_duties_no_exemption` | | |
| `p825` | `short_break_always_counts` | `military_service_always_counts` | |
| `s2611` | `worksite_count_is_redundant`, `public_agency_is_always_covered`; no gap and no conflict in `eligible` (written without `else`) | | |
| `s2612` | `never_more_than_26_weeks`, `ordinary_leave_never_more_than_12`, `fresh_caregiver_gets_26` | | |
| `s415` | `bend_points_match_ssa`, `pia_monotone_in_aime`, `pia_never_above_aime` | | |
| `s416` | `retirement_age_between_65_and_67`, `later_cohort_never_retires_earlier` | | `younger_never_retire_earlier` (timeout on dates) |
| `s402` | `benefit_at_70_at_least_at_62`, `waiting_never_lowers_the_benefit`, `waiting_past_retirement_age_never_lowers_the_benefit`, `reduction_at_most_30_percent` | | |

### Legal problems found

1. **Seven years "or more" against "more than" seven years** (29 CFR 825.110(b)). (b)(1) drops service before a break "of seven years or more"; the USERRA and rehire-agreement exceptions of (b)(2), and the employer option of (b)(4), apply only to a break "of more than seven years". A reservist away for exactly seven years loses the earlier service. Witness: `left=1993-03-02, returned=2000-03-02, cause=USERRA`. The runs `userra-exactly-7-years` (`false`) and `userra-7-years-1-day` (`true`) show the cliff. USERRA itself (38 U.S.C. 4316, not encoded) probably protects the employee, so the regulation text, not the outcome, is the fault.
2. **Exempt salary below the minimum wage per hour** (29 U.S.C. 213(a)(1), 29 CFR 541.600). The exemption covers section 206 too, and the salary level does not depend on hours. $684 a week is $7.25 an hour only up to 94.3 hours; $455 in the territories only up to 62.7 hours. Witness: $684, 95 hours. Intended by the text, but a check a drafter would expect fails.
3. **Modelling mistake caught by a check** (fixed). The first version computed the overtime premium on the paid rate even below the minimum wage. `overtime_at_least_one_and_a_half_minimum_wage` failed with: $0 an hour plus a $41 bonus, 41 hours, week of 23 July 2009. 29 CFR 778.107 ("may in no event be less than the statutory minimum") is now the rule `"778.107"` in `regular_rate`.

Observations (proved, not faults):

- **2611(2)(B)(ii)** tests the worksite count and the 75-mile count; 29 CFR 825.110(a)(3) uses only the 75-mile count. They agree because a worksite is within 75 miles of itself (`worksite_count_is_redundant`, with that assumption).
- **The bend-point formula** of 415(a)(1)(B) with SSA's wage index gives exactly the published bend points for 2023 to 2026 (`bend_points_match_ssa`).

### Preconditions

| File | Precondition | Why |
| --- | --- | --- |
| `s206`, `s207` | `in_scope(on)`: 1997-09-01 or later | oldest rate encoded |
| `s207` | `w.hours > 0`, rates and bonus ≥ 0 | 778.109 divides by hours worked |
| `p825` | `realistic(e)`: left ≤ returned | a return before leaving is not a break |
| `s2612` | `plausible(r)`: weeks used ≥ 0, request from 1993 | the Act is from 5 February 1993 |
| `s415` | `2023 ≤ year ≤ 2026`, `aime ≥ 0` | wage index encoded for 2021-2024 only |
| `s416`, `s402` | birth up to 2100; `y ≥ 2005` or `y ≥ 2022` in some checks | recursion bound and solver time, see `ISSUES.md` |

## Sources

Read on 2026-12-13. US Code from Cornell LII (29 U.S.C. 206, 207, 213, 216, 2611, 2612; 42 U.S.C. 402, 415, 416). Regulations from the eCFR, version of 2026-12-01 (29 CFR 541.600-541.602, 778.5, 778.107, 778.109, 778.110, 825.110; 20 CFR 404.102).

- **Salary level**: the eCFR shows $684 and $107,432 with the citation 91 FR 27835 (15 May 2026). The 2024 rule was vacated in Texas v. U.S. Department of Labor, No. 4:24-cv-499 (E.D. Tex. 15 Nov. 2024).
- **Wage index and bend points**: ssa.gov refused automated access (HTTP 403). The values come from SSA's publications as summarized by a web search and from memory; the formula reproduces SSA's published bend points, which is a strong cross-check. Marked uncertain in `s415.stone`.
- **Uncertain readings**, marked in the docstrings: whether the hire day is day 1 of the 90 days of 206(g); the start date of (a)(1)(F) leave (1 April 2020); the Social Security Fairness Act citation.
