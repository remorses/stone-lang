# it-tax: Italian income tax and the 2026 budget

Stone pack for the Italian personal income tax as it stands for **2025 and 2026**: brackets, the employee detraction, the 2025 "cuneo fiscale", the trattamento integrativo and the flat-rate regime for small businesses. The checks look for **cliffs**: points where €1 more income means less money.

```bash
cd laws/it-tax
../../target/debug/stone run combined/employee.stone outcome --input combined/employee.at-15000.json --trace
../../target/debug/stone check combined/employee.stone
```

## Enacted budget, L. 199/2025

```bash
cd laws/it-tax
../../target/debug/stone check l199_2025
```

[`quadro.stone`](l199_2025/quadro.stone) checks arts. 18-19 against the State accounts and art. 1 c. 1, annex I. [`coverage.stone`](l199_2025/coverage.stone) checks selected art. 1 charges and their named funding sources. [`annexes.stone`](l199_2025/annexes.stone) adds the rows independently. Module assertions pin the figures, including the exact differences below.

### Four findings to review

- **C. 361, annex III:** the 21 regional caps total €101,884,999 for doctors and €41,614,999 for other staff. Each column falls €1 short of its printed total. The two national figures do add to €143,500,000.
- **Cc. 616-618, annex VI:** the six earthquake caps sum to €1,620,670,000. The annual maxima total €251,710,000 in 2027 plus nine times €152,110,000 through 2036. That leaves **€30,000** that cannot be allocated under the event caps. These are ceilings, not promises to spend.
- **C. 640, annex VII:** the 26 annual payments from 2026 through 2051 sum to €31,392,827,004.57. The printed total is **one cent less**.
- **Cc. 925-926, false alarm:** the €60m design credit ceiling is for 2026. C. 925 allows a single instalment but keeps the start date in [L. 160/2019 art. 1 c. 204](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:2019-12-27;160!vig=2026-01-01). A calendar-year taxpayer can first use the credit in 2027. The €60m cut falls in that year.

### What balances

- **State accounts:** all 15 ministries sum to the art. 18 totals in each year from 2026 to 2028, for both commitments and cash. Receipts plus borrowing equal spending including debt repayments. All 12 financing limits in annex I hold. The narrowest margin is €162,739,102 on 2028 borrowing in the commitment budget.
- **Health:** c. 363 funds €450m of permanent hires each year: €207m + €243m, €328m + €122m, then €340m + €110m. Nine express draws on [L. 207/2024 art. 1 c. 275](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:2024-12-30;207@originale) leave €50,414,778, €50,107,000 and €100,407,000 against its original increases for 2026, 2027 and 2028 onward. These are comparisons, not available balances.
- **Other sources:** c. 288 covers €1,207,211 in 2026 and €1,184,711 annually thereafter, even when the savings expire. C. 461 covers €133.289m in **2025**. C. 478 covers €1m then €2m. C. 805 covers €35m each year in 2026-28, not €35m over three years. The model also checks employment and caregiver funds, university funding, reconstruction and sport allocations. It keeps cash and net borrowing compensation separate from nominal cost.
- **Regions and ministries:** annex VIII totals €160m annually and IX totals €100m, €100m and €50m. C. 716 defers €5,422,291,000: every ministry cut in XII reappears three years later in XIII, including its statutory subset. At the printed precision of €1,000, ministry sums minus published totals are +1, −3, −2 in XI and +1, −1, 0 in both XII and XIII. The code checks the subsets separately. These small differences may reflect rounding.
- **C. 756:** all six special fund columns in tables A and B balance. Both HTML editions truncate the Interior Ministry's 2027 and 2028 entries to `27.247.00`. The official PDF, p. 255, gives **€27,247,005** for both.

Sources: [Normattiva, original text](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:2025-12-30;199@originale) and [Gazzetta Ufficiale 301, SO 42/L](https://www.gazzettaufficiale.it/eli/gu/2025/12/30/301/so/42/sg/pdf), printed pp. 189, 199-202, 205-250, 255-256, 261, 264-265, 281 and 284-285. No later amendments, actual disbursements, or audit of every claim on external funds. Do not sum overlapping caps, transfers and offsets as new spending.

## Income tax coverage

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
| `combined/exit100k.stone` `no_jump_at_100k` | revenue €100,000 → €100,001 | c. 71 moves **the whole year** to ordinary IRPEF: €7,050 → €17,140 in the witness, €9,900 → €23,590 in `exit100k.over-100k` |

Also found while modelling, not by the solver:

- **Truncation micro-cliffs.** Art. 13 c. 6 truncates the ratio to four decimals, so between €28,000 and €50,000 the detraction drops by €0.191 every €2.20. Take-home pay falls by up to €0.19 for a 1-cent raise, about 10,000 times.
- **Ambiguous years.** L. 207/2024 c. 12 raises the d-ter limit to €35,000 "per gli anni 2025 e 2026", but d-ter tests the income of "l'anno precedente". Read here as the regime year (2024 and 2025 income).
- **Comma 1 or comma 1.1?** D.L. 3/2020 c. 1 counts "le detrazioni di cui agli articoli 12 e 13, comma 1". The +€65 is in comma 1.1, so it is left out of the trattamento integrativo test.
- **Forfettario income counts for employee measures.** L. 190/2014 c. 75 adds it to the reddito complessivo for every income test: €15,000 of wages plus €6,000 forfettario income loses the €720 exempt sum (`art1.forfettario-side`).
- **ATECO 2025.** Allegato 4 still names ATECO 2007 codes; ATECO 2025 is in use since 1 April 2025.

`stone check` found no conflict and no gap in any rule group: the thresholds of each article touch without holes.

## Runs

The 42 runs are `test` blocks in the `tests.stone` of each folder; all pass with `stone test`. Highlights:

| File | Function | Case | Expected | Why |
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
