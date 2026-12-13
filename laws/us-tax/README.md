# US federal individual income tax, taxable year 2025

Rate tables (26 U.S.C. 1(j)), standard deduction (63), earned income credit (32) and child tax
credit (24) for 2025, as amended by Pub. L. 119-21 (4 July 2025), plus a return that joins them.

```bash
cd laws/us-tax
stone run return2025.stone file --input return2025.hoh-2-children.json --trace   # the judge
stone check usc/t26/s32.stone                                                   # the drafter
```

This folder is its own module root: `usc/t26/s32.stone` is the module `usc.t26.s32`.

| File | Law | Shows |
| --- | --- | --- |
| `usc/t26/s1.stone` | 1(a)-(d), 1(j); Rev. Proc. 2024-40 Tables 1-4 | one rule per table row, quoting it |
| `usc/t26/s63.stone` | 63(c), (f) before Pub. L. 119-21; Rev. Proc. 2024-40 §3.15 | `else` rule, dependent limit, aged/blind |
| `pl119_21/s70102.stone` | Pub. L. 119-21 §70102 | `@amends` from a Public Law, retroactive |
| `usc/t26/s32.stone` | 32(a)-(d), (i); Rev. Proc. 2024-40 §3.06 | phase-in, plateau, phase-out, the $11,950 cliff |
| `usc/t26/s24.stone` | 24(a)-(d), (h) as amended by Pub. L. 119-21 §70104 | $2,200, $50 per $1,000 notch, refundable part |
| `return2025.stone` | all of the above, Form 1040 order | effective marginal rate of a whole return |

## Sources

Read on 2026-12-13.

- US Code: Cornell LII, current text with amendment notes ([§1](https://www.law.cornell.edu/uscode/text/26/1), [§24](https://www.law.cornell.edu/uscode/text/26/24), [§32](https://www.law.cornell.edu/uscode/text/26/32), [§63](https://www.law.cornell.edu/uscode/text/26/63)).
- 2025 inflation-adjusted amounts: [Rev. Proc. 2024-40](https://www.irs.gov/pub/irs-drop/rp-24-40.pdf), sections 3.01, 3.05, 3.06, 3.15.
- Pub. L. 119-21, as quoted in the LII amendment and effective-date notes:

| Section | Change | Applies to | 2025 effect |
| --- | --- | --- | --- |
| 70101 (§1) | (j) permanent, new indexing | years after 2025 | none: Rev. Proc. 2024-40 tables stand |
| 70102 (§63) | $15,750 / $23,625 / joint 200% | years after 2024 | replaces $15,000 / $22,500 / $30,000 |
| 70104 (§24) | $2,200; refundable cap rewritten | years after 2024 | $2,200; cap still $1,700 |
| none (§32) | not amended | | Rev. Proc. 2024-40 amounts |

Marked as interpretation in the module docstrings: the 24(d)(1)(A) cap read the way Form 8812
does (it includes the $500 for other dependents), and taxable income floored at zero (Form
1040 line 15, not the Code).

## Running (the judge)

36 runs as `test` blocks in `tests.stone`, all passing. Amounts are exact: the credit formulas are not rounded
(32(f) tables and Form 1040 rounding are not modeled).

| Function | Case | Expected | Why |
| --- | --- | --- | --- |
| `s1.tax` | `single-50k` | `5914` | 5,578.50 + 22% x 1,525 |
| `s1.tax` | `joint-1m` | `294062.5` | 202,154.50 + 37% x 248,400 |
| `s1.tax` | `separate-400k` | `110031.25` | 101,077.25 + 37% x 24,200 |
| `s1.tax` | `hoh-edge` | `1700` | 17,000 is the last dollar of row 1 |
| `s1.tax` | `surviving-spouse` | `11157` | joint table, 1(a)(2) |
| `s63.standard_deduction` | `single` | `15750` | trace: "Pub. L. 119-21, 70102(b)(2)" beats "(c)(7)(A)(ii)" |
| `s63.standard_deduction` | `joint-aged-blind` | `36300` | 31,500 + 3 x 1,600 |
| `s63.standard_deduction` | `hoh-aged-blind` | `27625` | 23,625 + 2 x 2,000 (unmarried, (f)(3)) |
| `s63.standard_deduction` | `dependent` | `3450` | (c)(5): max(1,350, 450 + 3,000) |
| `s63.standard_deduction` | `separate-spouse-itemizes` | `0` | (c)(6)(A) |
| `s63.standard_deduction` | `year-2024` | error `assume` | the pack covers 2025 only |
| `s32.eitc` | `phase-in-1-child` | `3400` | 34% x 10,000 |
| `s32.eitc` | `plateau-2-children` | `7152` | 40% x 17,880 |
| `s32.eitc` | `phaseout-3-children-joint` | `6038.982` | 8,046 - 21.06% x (40,000 - 30,470) |
| `s32.eitc` | `childless-max` | `649.485` | 7.65% x 8,490 |
| `s32.eitc` | `childless-age-24` | `0` | (c)(1)(A)(ii)(II): age 25 |
| `s32.eitc` | `interest-11950` | `5340.84` | 7,152 - 21.06% x 8,600 |
| `s32.eitc` | `interest-11951` | `0` | (i)(1): one dollar more loses $5,340.84 |
| `s32.eitc` | `separate-together` | `0` | (d)(1) |
| `s32.eitc` | `separate-apart` | `4328.2` | (d)(2)(B): not treated as married |
| `s32.eitc` | `completed-phaseout` | `0.1768` | Rev. Proc. says no credit at 50,434 |
| `s32.eitc` | `marriage-a`, `-b`, `-joint` | `0`, `6804.51`, `3038.982` | marriage costs $3,765.53 |
| `s24.child_tax_credit` | `two-children-low-tax` | 500 / 3,400 | refund capped at 2 x 1,700 |
| `s24.child_tax_credit` | `joint-phaseout` | 3,850 / 0 | 10,500 over: 11 steps x $50 |
| `s24.child_tax_credit` | `notch-200000` | 2,200 / 0 | at the threshold |
| `s24.child_tax_credit` | `notch-200000.01` | 2,150 / 0 | one cent over: $50 |
| `s24.child_tax_credit` | `three-children-payroll` | 0 / 306 | (d)(1)(B)(ii): 306 payroll tax > 15% x 1,500 |
| `s24.child_tax_credit` | `other-dependents` | 1,000 / 1,700 | 2,200 + 500; surviving spouse uses $200,000 |
| `s24.child_tax_credit` | `foreign-911` | 0 / 0 | (d)(3) |
| `return2025.file` | `hoh-2-children` | balance `-7961.01` | tax 1,137.50, credits 1,137.50 + 3,262.50 + 4,698.51 |
| `return2025.file` | `joint-interest-11950` | balance `-1050.696` | EITC 895.696 |
| `return2025.file` | `joint-interest-11951` | balance `-154.9` | $1 of interest costs $895.80 |
| `return2025.file` | `single-120k` | balance `17867` | 17,651 + 24% x 900 |
| `return2025.file` | `retired-couple` | balance `530` | deduction 34,700 (two aged spouses) |

## Checking (the drafter)

`stone check` on the whole folder: 158 queries, 149 proved, 9 failed (all expected), 0 unknown,
about 2 seconds. Each has an `@expect` with its reason.

Proved:

| Check | Says |
| --- | --- |
| `s1.marginal_rate_between_10_and_37_percent` | every extra dollar is taxed at 10%-37%; this also proves every "$X plus" base amount of Rev. Proc. 2024-40 Tables 1-4 consistent |
| `s1.joint_is_separate_doubled` | 2025 joint table = separate table doubled |
| `s1.tax_never_negative` | for taxable income >= 0 |
| `s63.never_below_dependent_floor`, `joint_is_twice_single` | |
| `s32.never_above_maximum` | |
| `s32.one_more_dollar_earned_costs_at_most_21_06_cents` | the phase-out never takes more than 21.06% of a raise |
| `s24.never_above_the_credit`, `refund_capped_per_child`, `more_income_never_more_credit`, `low_earners_get_no_refund` | |
| `return2025.raise_taxed_at_most_33_06_percent_below_200k` | below $200,000 of AGI, a raise costs at most 33.06% (EITC phase-out 21.06% + 12% bracket). Tight: 33.05% fails |

### Legal problems found

| Finding | Witness | Kind |
| --- | --- | --- |
| **EITC investment income cliff**, 32(i)(1) | joint, no children, wages $8,490, AGI $17,731, interest $11,950: credit $649.41; $1 more interest: $0 | `check-failed` in `s32` and `return2025` |
| **Rev. Proc. 2024-40 "completed phaseout amounts" disagree with 32(a)** by cents | single, no children, wages $8,490, AGI $19,104 (the Rev. Proc. amount "at or above which no credit is allowed"): formula gives $0.459. Cause: the Rev. Proc. rounds the maximum credit (34% x 12,730 = 4,328.20 printed as $4,328). 32(f)(1) makes the Secretary's tables control, so filers get $0 | `check-failed` `zero_at_completed_phaseout` |
| **EITC marriage penalty** | two childless singles with wages $8,489.50 and $9,241 get $649.45 + $649.49; married, joint, $649.45. Case runs: $0 + $6,804.51 single vs $3,038.98 joint | `check-failed` `marriage_never_costs_credit` |
| **Child tax credit notch**, 24(b)(1) "or fraction thereof" | separate return, 1 child, MAGI $207,000 to $207,001 costs $50 | `check-failed` in `s24`; in `return2025` $73 more wages cost $75.55 |
| **Marriage penalty in the 37% bracket**, 1(j) | two singles with $626,351 each pay $188,770.12 each; joint on $1,252,702 pays $387,562.24, $10,022 more. The 2025 joint 37% bracket starts at $751,600, not 2 x $626,350 | `check-failed` `marriage_never_costs_more` |
| **Rev. Proc. 2024-40 §3.15 superseded** for 2025 by Pub. L. 119-21 §70102, retroactively | its $15,000 / $22,500 rules can never apply | `dead-rule` in `s63` (`amount_c`, `amount_b`) |

The cliff and the notch are what the statute says; the Rev. Proc. difference is a published
figure that does not follow from the formula it summarizes; the marriage penalties are policy
choices the checker makes visible.

## Not modeled

Itemized deductions, capital gains rates, kiddie tax, AMT, the senior deduction of 151(d)(5)(C),
the 32(f) and Form 1040 tax tables, identification and disallowance rules (24(e), (g); 32(c)(1)(E),
(k)), 152 qualifying-child tests (the number of children is an input), payroll taxes (an input).
Language issues met while writing this pack: [ISSUES.md](ISSUES.md).
