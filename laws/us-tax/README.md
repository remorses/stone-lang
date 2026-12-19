# US federal individual income tax, taxable year 2025

Rate tables (26 U.S.C. 1(j)), standard deduction (63), earned income credit (32) and child tax
credit (24) for 2025, as amended by Pub. L. 119-21 (4 July 2025), plus a return that joins them.

```bash
cd laws/us-tax
stone run return2025.stone balance_due --input return2025.hoh-2-children.json --trace   # the judge
stone check usc/t26/tests.stone                                                       # the drafter
```

This folder is its own module root: `usc/t26/s32.stone` is the module `usc.t26.s32`.

| File | Law | Shows |
| --- | --- | --- |
| `usc/t26/s1.stone` | 1(a)-(d), 1(j); Rev. Proc. 2024-40 Tables 1-4 | one rule per table row, quoting it |
| `usc/t26/s63.stone` | 63(c), (f) before Pub. L. 119-21; Rev. Proc. 2024-40 §3.15 | `else` rule, dependent limit, aged/blind |
| `pl119_21/s70102.stone` | Pub. L. 119-21 §70102 | `@amends` from a Public Law, retroactive |
| `usc/t26/s32.stone` | 32(a)-(d), (i); Rev. Proc. 2024-40 §3.06 | phase-in, plateau, phase-out, the $11,950 investment income limit |
| `usc/t26/s24.stone` | 24(a)-(d), (h) as amended by Pub. L. 119-21 §70104 | $2,200, $50 per $1,000 notch, refundable part |
| `return2025.stone` | all of the above, Form 1040 order | one function per line: AGI, taxable income, tax, balance due |
| `tests.stone`, `usc/t26/tests.stone` | | cases and properties |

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

34 cases as `test` blocks in `tests.stone` and `usc/t26/tests.stone`, all passing. Each is
named for the provision it shows, and many assert with `cites()` the rule that decided it.
Amounts are exact: the credit formulas are not rounded (32(f) tables and Form 1040 rounding
are not modeled).

| Function | Case | Expected | Why |
| --- | --- | --- | --- |
| `s1.tax` | single, $50,000 | `5914` | 5,578.50 + 22% x 1,525 |
| `s1.tax` | joint, $1,000,000 | `294062.5` | 202,154.50 + 37% x 248,400 |
| `s1.tax` | separate, $400,000 | `110031.25` | 101,077.25 + 37% x 24,200 |
| `s1.tax` | head of household, $17,000 | `1700` | 17,000 is the last dollar of row 1 |
| `s1.tax` | surviving spouse, $96,950 | `11157` | joint table, 1(a)(2) |
| `s63.standard_deduction` | single | `15750` | "Pub. L. 119-21, 70102(b)(2)" beats "(c)(7)(A)(ii)" |
| `s63.standard_deduction` | joint, aged and blind | `36300` | 31,500 + 3 x 1,600 |
| `s63.standard_deduction` | head of household, aged and blind | `27625` | 23,625 + 2 x 2,000 (unmarried, (f)(3)) |
| `s63.standard_deduction` | dependent | `3450` | (c)(5): max(1,350, 450 + 3,000) |
| `s63.standard_deduction` | separate, spouse itemizes | `0` | (c)(6)(A) |
| `s63.standard_deduction` | year 2024 | error `assume` | the pack covers 2025 only |
| `s32.eitc` | phase-in, 1 child | `3400` | 34% x 10,000 |
| `s32.eitc` | plateau, 2 children | `7152` | 40% x 17,880 |
| `s32.eitc` | phase-out, 3 children, joint | `6038.982` | 8,046 - 21.06% x (40,000 - 30,470) |
| `s32.eitc` | no child | `649.485` | 7.65% x 8,490 |
| `s32.eitc` | no child, age 24 | `0` | (c)(1)(A)(ii)(II): age 25 |
| `s32.eitc` | $11,950 of interest | `5340.84` | 7,152 - 21.06% x 8,600 |
| `s32.eitc` | $11,951 of interest | `0` | (i)(1): one dollar more loses $5,340.84 |
| `s32.eitc` | separate, living together | `0` | (d)(1) |
| `s32.eitc` | separate, living apart | `4328.2` | (d)(2)(B): not treated as married |
| `s32.eitc` | $50,434, 1 child | `0.1768` | Rev. Proc. says no credit at 50,434 |
| `s32.eitc` | two workers marry | `0`, `6804.51`, `3038.982` | marriage costs $3,765.53 |
| `s24.child_tax_credit` / `refundable_child_tax_credit` | 2 children, low tax | 500 / 3,400 | refund capped at 2 x 1,700 |
| same | joint phase-out | 3,850 / 0 | 10,500 over: 11 steps x $50 |
| same | $200,000 | 2,200 / 0 | at the threshold |
| same | $200,000.01 | 2,150 / 0 | one cent over: $50 |
| same | 3 children, payroll taxes | 0 / 306 | (d)(1)(B)(ii): 306 payroll tax > 15% x 1,500 |
| same | other dependent | 1,000 / 1,700 | 2,200 + 500; surviving spouse uses $200,000 |
| same | section 911 | 0 / 0 | (d)(3) |
| `return2025.balance_due` | head of household, 2 children | `-7961.01` | tax 1,137.50, credits 1,137.50 + 3,262.50 + 4,698.51 |
| `return2025.balance_due` | joint, $11,950 of interest | `-1050.696` | EITC 895.696 |
| `return2025.balance_due` | joint, $11,951 of interest | `-154.9` | $1 of interest costs $895.80 |
| `return2025.balance_due` | single, $120,000 | `17867` | 17,651 + 24% x 900 |
| `return2025.balance_due` | retired couple | `530` | deduction 34,700 (two aged spouses) |

## Checking (the drafter)

`stone check .`: 137 queries, 135 proved, 2 expected `void` rules, 0 unknown.
Pub. L. 119-21 §70102 supersedes the deduction amounts in Rev. Proc. 2024-40 §3.15 for 2025.
The two rules in `s63` show that override, not a drafting error.

Proved (named tests in `usc/t26/tests.stone` and `tests.stone`):

| Check | Says |
| --- | --- |
| `marginal_rate_between_10_and_37_percent` | every extra dollar is taxed at 10%-37%; this also proves every "$X plus" base amount of Rev. Proc. 2024-40 Tables 1-4 consistent |
| `joint_table_is_separate_table_doubled` | 2025 joint table = separate table doubled |
| `tax_never_negative` | for taxable income >= 0 |
| `never_below_dependent_floor`, `joint_is_twice_single` | |
| `eitc_never_above_maximum` | |
| `one_more_dollar_earned_costs_at_most_21_06_cents` | the phase-out never takes more than 21.06% of a raise |
| `child_credit_never_above_the_credit_amount`, `refund_capped_per_child`, `more_income_never_more_child_credit`, `low_earners_get_no_refund` | |
| `raise_taxed_at_most_33_06_percent_below_200k` | below $200,000 of AGI, a raise costs at most 33.06% (EITC phase-out 21.06% + 12% bracket). Tight: 33.05% fails |

The domain limits (no negative children, ages 0-130, no negative wages) are `assume` invariants
on the fact records `Worker`, `Family`, `Filer` and `Household`.

## Not modeled

Itemized deductions, capital gains rates, kiddie tax, AMT, the senior deduction of 151(d)(5)(C),
the 32(f) and Form 1040 tax tables, identification and disallowance rules (24(e), (g); 32(c)(1)(E),
(k)), 152 qualifying-child tests (the number of children is an input), payroll taxes (an input).
Language issues met while writing this pack: [ISSUES.md](ISSUES.md).
