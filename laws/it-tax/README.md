# it-tax: Italian IRPEF for employees and the regime forfetario, tax years 2025-2026

Stone pack for the Italian personal income tax as it stands for **2025 and 2026**: brackets, the employee detraction, the 2025 "cuneo fiscale", the trattamento integrativo and the flat-rate regime for small businesses. The checks look for **cliffs**: points where €1 more income means less money.

```bash
cd laws/it-tax
../../target/debug/stone run combined/employee.stone outcome --input combined/employee.at-15000.json --trace
../../target/debug/stone check combined/employee.stone
```

## Coverage

| File | Law | What it encodes |
| --- | --- | --- |
| `tuir/art11.stone` | Art. 11 c. 1, 3 TUIR, as replaced by L. 207/2024 c. 2 | brackets 23/35/43%, imposta netta "fino alla concorrenza" |
| `l199_2025/art1.stone` | L. 199/2025, art. 1, c. 3 | `@amends(rate_b)`: 35% becomes 33% from 2026 |
| `tuir/art13.stone` | Art. 13 c. 1, 1.1, 6, 6-bis TUIR | employee detraction, €690/€1,380 minimum, +€65, four-decimal truncation |
| `l207_2024/art1.stone` | L. 207/2024, art. 1, c. 4-6, 9, 12 | exempt sum (7.1/5.3/4.8%), further detraction €1,000 phased out to €40,000; `@amends` the forfettario limit of c. 57 d-ter |
| `dl3_2020/art1.stone` | D.L. 3/2020, art. 1 | trattamento integrativo €1,200, both periods |
| `l190_2014/art1.stone` | L. 190/2014, art. 1, c. 54-71 | access (€85,000, €20,000 staff, d-ter), exit at €100,000 in the same year, 15%/5% |
| `l190_2014/all4.stone` | L. 190/2014, Allegato 4 | coefficienti di redditività by ATECO 2007 class |
| `combined/employee.stone` | all of the above | IRPEF and take-home pay of an employee; cliff checks |
| `combined/exit100k.stone` | c. 64, 71 + art. 11 | forfettario against ordinary IRPEF around €100,000 |

Not encoded: addizionali regionali and comunali, social contributions, art. 12 family detractions (one input `other_detractions`), pensions and self-employment detractions (art. 13 c. 3, 5), VAT side of the regime, art. 16-ter caps. From 2027 the new Testo unico (D.Lgs. 19 giugno 2026, n. 117) replaces these texts; every function assumes `2025 <= year <= 2026`.

## Legal problems found by `stone check`

Each is a real property of the texts, shown with a witness and confirmed by `stone run`.

| Check | Witness | Effect |
| --- | --- | --- |
| `combined/employee.stone` `no_cliff_up_to_12000` | wage €8,500 → €8,501 | L. 207 c. 4 applies **one rate to the whole wage**: 7.1% × 8,500 = €603.50, 5.3% × 8,500.01 = €450.50. Take-home pay drops **€153** |
| `no_cliff_12000_to_25000` | wage €15,000 → €15,001 | four measures switch at once: art. 13 lett. a) → b) (+€1,145), trattamento integrativo ends (−€1,200), exempt sum 5.3% → 4.8% (−€75). Take-home drops **€130** (15,500 → 15,369.89) |
| `no_cliff_25000_to_40000` | wage €35,000 → €35,001 (2026) | the +€65 of art. 13 c. 1.1 stops at €35,000. Take-home drops **€65** |
| `no_cliff_above_40000` | proved | no cliff above €40,000 (except the €0.19 truncation steps, below the €1 tolerance) |
| `tuir/art13.stone` `no_drop_at_15000` | 73-day fixed-term job, income €15,000 → €15,001 | the €1,380 minimum is not reduced for the days worked, lett. b) is: €1,380 → €619.98 |
| `tuir/art13.stone` `detraction_falls_with_income` | €0 vs €27,999 | the detraction is not decreasing in income (lett. a/b jump, +€65 step) |
| `l207_2024/art1.stone` `exempt_sum_grows` | €6,346 vs €8,500.06 | the exempt sum falls when the wage rises past €8,500 |
| `combined/exit100k.stone` `no_jump_at_100k` | revenue €100,000 → €100,001 | c. 71 moves **the whole year** to ordinary IRPEF: €7,050 → €17,140 in the witness, €9,900 → €23,590 in `exit100k.over-100k.json` |

Also found while modelling, not by the solver:

- **Truncation micro-cliffs.** Art. 13 c. 6 truncates the ratio to four decimals, so between €28,000 and €50,000 the detraction drops by €0.191 every €2.20. Take-home pay falls by up to €0.19 for a 1-cent raise, about 10,000 times.
- **Ambiguous years.** L. 207/2024 c. 12 raises the d-ter limit to €35,000 "per gli anni 2025 e 2026", but d-ter tests the income of "l'anno precedente". Read here as the regime year (2024 and 2025 income).
- **Comma 1 or comma 1.1?** D.L. 3/2020 c. 1 counts "le detrazioni di cui agli articoli 12 e 13, comma 1". The +€65 is in comma 1.1, so it is left out of the trattamento integrativo test.
- **Forfettario income counts for employee measures.** L. 190/2014 c. 75 adds it to the reddito complessivo for every income test: €15,000 of wages plus €6,000 forfettario income loses the €720 exempt sum (`l207_2024/art1.forfettario-side.json`).
- **ATECO 2025.** Allegato 4 still names ATECO 2007 codes; ATECO 2025 is in use since 1 April 2025.

`stone check` found no conflict and no gap in any rule group: the thresholds of each article touch without holes.

## Runs

`runs.json` holds 42 runs; all pass with `stone run` (outputs compared as JSON). Highlights:

| File | Function | Input | Expected | Why |
| --- | --- | --- | --- | --- |
| `tuir/art11.stone` | `gross_tax` | `y2025-60k` | `18440` | 6,440 + 35% × 22,000 + 43% × 10,000 |
| `tuir/art11.stone` | `gross_tax` | `y2026-60k` | `18000` | the middle bracket at 33% (L. 199/2025) |
| `tuir/art11.stone` | `gross_tax` | `y2024` | error `assume` | outside 2025-2026 |
| `tuir/art13.stone` | `employee_detraction` | `full-year-20k` | `2642.207` | 1,910 + 1,190 × 0.6153 (truncated); the main home is left out (6-bis) |
| `tuir/art13.stone` | `employee_detraction` | `part-year-minimum` | `1380` | 1,955 × 120/365 = 642.74 < fixed-term minimum |
| `tuir/art13.stone` | `employee_detraction` | `bonus-65` | `1801.19` | 1,910 × 0.9090 + 65 |
| `l207_2024/art1.stone` | `exempt_sum` | `part-year` | `288` | €6,000 in 120 days annualizes to €18,250: 4.8% × 6,000 |
| `l207_2024/art1.stone` | `extra_detraction` | `half-year` | `36400/73` | 1,000 × 182/365: no rounding rule, so an exact fraction |
| `dl3_2020/art1.stone` | `integrative` | `incapiente` | `0` | gross tax 1,840 ≤ 1,955 − 75 |
| `dl3_2020/art1.stone` | `integrative` | `second-period` | `542.207` | (2,642.207 + 2,500) − 4,600 |
| `l190_2014/art1.stone` | `substitute_tax` | `lawyer` | `5820` | 15% × (78% × 60,000 − 8,000) |
| `l190_2014/art1.stone` | `substitute_tax` | `startup` | `450` | 5% × (40% × 30,000 − 3,000), third year of activity |
| `l190_2014/art1.stone` | `substitute_tax` | `employee-32k` | `2010` | €32,000 of wages is under the €35,000 of L. 207 c. 12 |
| `l190_2014/art1.stone` | `substitute_tax` | `annualized` | `null` | €50,000 in 200 days = €91,250 a year > €85,000 |
| `combined/employee.stone` | `outcome` | `at-15000` / `over-15000` | take-home `15500` / `15369.88918` | the €15,000 cliff |
| `combined/exit100k.stone` | `tax` | `at-100k` / `over-100k` | `9900` / `23590.43` | the €100,000 cliff |

## Sources

Read on 2026-12-13. Art. 11, 12, 13 TUIR on Brocardi (updated to 26/09/2026). L. 207/2024, L. 199/2025, L. 190/2014 and D.L. 3/2020 on Normattiva, with `!vig=` dates in 2025 and 2026 (the current versions show the commi abrogated by D.Lgs. 117/2026). Allegato 4 from the Agenzia delle Entrate guide and a second web source: Normattiva did not render the annex. Readings of the Agenzia delle Entrate (minimums not reduced for part-year work, 365 days, truncation, imposta lorda on employment income alone) are marked in each module docstring and were not re-read in the circolari. The start date of D.Lgs. 117/2026 (1 January 2027) comes from a web summary and from Normattiva showing the old commi in force on 2026-12-01.

Language problems met while writing this pack: [ISSUES.md](ISSUES.md).
