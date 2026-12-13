# it-civil: Italian civil law in Stone

Intestate succession, forced heirship, legal interest and TFR from the Codice civile, with the
decrees and tax laws they depend on. Every rule cites its article and quotes the text.

```bash
cd laws/it-civil
../../target/debug/stone run cc/art565.stone shares --input cc/art565.parents-siblings.json --trace
../../target/debug/stone check cc/art536.stone
```

This folder is its own module root: `cc/art565.stone` is the module `cc.art565`.

## Coverage

| File | Law | Encodes |
| --- | --- | --- |
| `cc/art565.stone` | c.c. art. 565-586, successione legittima | shares of spouse (581-583, 585), children (566-567), parents (568), ascendants (569, 571 c. 3), full and half siblings (570-571), other relatives to the 6th degree (572), the State (586); split between the lines (569) |
| `cc/art536.stone` | c.c. art. 536-552, 556, 564, successione necessaria | reserved quotas (537, 538, 540, 542, 544, 548), quota disponibile, the asse of 556, the shortfall after imputation (564 c. 2), the legacy instead of the legittima (551) |
| `cc/art1284.stone` | c.c. art. 1284 | legal rate by year ("rimane invariato"), agreed rates and the written form (c. 3), the late payment rate after the judicial demand (c. 4, from 11 Dec 2014), interest over several years |
| `mef/saggio_legale.stone` | MEF decrees 1998-2025 | each decree `@amends` `legal_rate`; the 15 December deadline of art. 1284 c. 1 for the 2024-2026 decrees |
| `cc/art2120.stone` | c.c. art. 2120, L. 297/1982 art. 3 | yearly quota (pay / 13.5), the 0.50% contribution, revaluation 1.5% + 75% ISTAT (c. 4-5), the fund year by year, advances (c. 6, c. 8) |
| `dlgs47_2000/art11.stone` | D.Lgs. 47/2000 art. 11 c. 3 | substitute tax on the TFR revaluation, 11% |
| `l190_2014/art1.stone` | L. 190/2014 art. 1 c. 623 | `@amends` the tax rate to 17% from 2015 |

Not encoded (listed in each module docstring): rights of habitation (540 c. 2), the assegno of
548 c. 2, the order of reductions (553-559), versions of the succession rules before D.Lgs.
154/2013, TFR suspensions and the income tax on the TFR paid.

## Sources

Read on 2026-12-13.

| Text | Where |
| --- | --- |
| c.c. art. 536-586, 1284, 2120 | Brocardi, "Aggiornato al 31/10/2026" (not compared with Normattiva) |
| MEF decree for 2025 (2%) | Gazzetta Ufficiale, Serie generale n. 294 of 16-12-2024, summary page on gazzettaufficiale.it |
| Other decrees, 2026 rate 1.6% (D.M. 10 dicembre 2025, G.U. n. 289 of 13-12-2025) | Brocardi notes, INPS circolare 1/2025, imposta.net, rivaluta.it (secondary) |
| L. 297/1982 art. 3 | consolidated copy on tuttocamere.it (comma numbers uncertain) |
| D.Lgs. 47/2000 art. 11 c. 3, L. 190/2014 c. 623 | quoted in Agenzia delle Entrate risoluzione 68/2023 |
| FOI index December 2023/2024/2025: 118.9, 120.2, 121.5 | derived from the ISTAT TFR coefficients 2.320017% (2024) and 2.311148% (2025); the June 2026 index 122.1 in `art2120.cessation` is **hypothetical** |
| Late payment rate 10.15% (2nd half 2025) in `art1284.demand` | an input fact (ECB rate 2.15% + 8 points), not checked |

No legal rate for 2027 was found; the model keeps 1.6% ("rimane invariato") until a decree is added.

## Runs

All 36 runs are `test` blocks in the `tests.stone` of each folder; all pass. Fractions are exact (`"1/3"`, `"13112/73"`).

| File | Function | Case | Expected |
| --- | --- | --- | --- |
| `cc/art565.stone` | `shares` | `spouse-two-children` | spouse 1/3, each child 1/3; parents and sibling excluded (581) |
| | | `parents-siblings` | 2 parents, 1 full, 1 half sibling: by head 2+2+2+1 units, parents 4/7 ≥ 1/2 (571): parent 2/7, full 2/7, half 1/7 |
| | | `parent-floor` | 1 parent, 3 full siblings: by head 1/4 < 1/2, so parent 1/2, each sibling 1/6 (571 c. 1) |
| | | `spouse-quarter` | spouse, 1 parent, 2 siblings: spouse 2/3; parent by head 1/9 < 1/4, so 1/4 (582); siblings 1/24 each |
| | | `cousins` | spouse separated at fault (585 c. 2), 2 cousins of 4th degree: 1/2 each |
| | | `state` | relatives of the 7th degree only: State 1 (572 c. 2, 586) |
| | `line_split` | `lines-equal`, `lines-nearer` | 1/2 + 1/2; maternal grandparent (2nd) beats paternal great-grandparent (3rd): all maternal |
| `cc/art536.stone` | `reserved` | `spouse-two-children` | asse 400,000 − 40,000 + 60,000 = 420,000; 1/4 each to spouse, each child, disponibile = 105,000 |
| | | `spouse-parents` | 300,000: spouse 1/2 = 150,000, ascendants 1/4 = 75,000 (544), disponibile 75,000 |
| | | `separated-at-fault` | asse 120,000, one child 1/2 = 60,000; the spouse has no reserve (548 c. 2) |
| | | `insolvent` | asse 10,000 − 50,000 + 20,000 = −20,000: child −10,000 (the 556 problem below) |
| | `shortfall` | `imputed`, `dispensed` | 105,000 − (50,000 + 10,000 + 20,000) = 25,000; with dispensa only the share counts: 55,000 |
| | `substitute_legacy` | `legacy-kept`, `-supplement`, `-renounced` | 40,000 (no supplement, 551 c. 2); 60,000 (supplement allowed); 60,000 (renounced) |
| `cc/art1284.stone` | `legal_rate` | `y2025`, `y2013`, `y2027`, `y1996` | 2%; 2.5% (2012 rate kept); 1.6% (2026 kept); error `assume` (before 1997) |
| | `interest` | `across-years` | 10,000 from 1 Jul 2025 to 30 Jun 2026: 200 × 183/365 + 160 × 181/365 = 13112/73 ≈ 179.62 |
| | | `demand` | 50,000 in 2025, demand 1 Jul: 1,000 × 180/365 + 5,075 × 184/365 = 222760/73 ≈ 3,051.51 |
| | | `oral-rate`, `written-rate` | 6% agreed orally: legal 1.6% → 160; in writing: 600 |
| | | `demand-2014` | demand on 1 Jun 2014, before c. 4 existed: legal 1% → 10 |
| `mef/saggio_legale.stone` | `published_in_time` | `dm-2024`, `dm-2025`, `late-weekday` | true (Sunday 15 Dec, 2963 c. 3 by analogy); true; false (16 Dec 2025 is a Tuesday) |
| `cc/art2120.stone` | `tfr` | `two-years` | 2024: 30,000/13.5 − 150; 2025: revaluation × 83% at 1389/60100 (= 2.311148%) + 31,000/13.5 − 155 = 13803559153/3245400 ≈ 4,253.27 |
| | | `cessation` | + 6 months of 2026 (fixed 0.75%, hypothetical index), − 1,000 advance ≈ 4,398.01 |
| | | `deflation` | index 101 → 98: rate −0.73%, the fund falls, no tax ≈ 5,505.82 |
| | `max_advance` | `advance-8y`, `advance-short` | 70% × 30,000 = 21,000; 95 months: 0 |
| `dlgs47_2000/art11.stone` | `substitute_tax_rate` | `y2014`, `y2026` | 11%; 17% (L. 190/2014 beats "11 c. 3") |

The TFR results were also computed independently with Python `fractions` and match.

## Checking

Each failed and unknown finding has an `@expect` with its reason. One analysis of the whole folder: 223 queries,
216 proved, 2 failed, 5 unknown, about 30 seconds.

| File | Proved | Failed |
| --- | --- | --- |
| `cc/art565.stone` | `shares_sum_to_estate` (every intestate estate is divided exactly, the State included), `no_negative_share` | |
| `cc/art536.stone` | `reserve_within_estate` (reserves ≤ 1, disponibile ≥ 1/4), `reserve_never_exceeds_solvent_estate`, `intestate_share_covers_reserve` (across modules: without a will nobody needs the azione di riduzione) | `reserve_never_exceeds_estate` |
| `cc/art1284.stone` | `legal_rate_in_force_is_bounded` (0% to 5%, 1997-2030), `one_year_of_legal_interest` (2026 only) | |
| `cc/art2120.stone` | `quota_is_positive`, `fund_grows_when_prices_do_not_fall` | `revaluation_never_negative` |

Unknowns: the precondition of `interest_in_year` called inside `range` (timeout), and of
`step`/`fund_after` inside `all(...)` over the list (lists longer than 3). See `ISSUES.md`.

### Legal problems found

1. **Art. 556, negative asse.** Witness: relictum €0, debts €1, no donations, two children. The
   text nets debts from the relictum and then adds the donations; when debts exceed both, the
   asse is negative and each "reserved" amount is negative. The doctrine floors the net relictum
   at zero (creditors cannot reach donated goods); the text does not. Encoded literally.
2. **Art. 2120 c. 4, negative revaluation.** Witness: index 1 → 0.97 (a 3% fall), 5 months.
   The fund "è incrementato" at 1.5% + 75% of the index increase; with prices falling more than
   2% the rate is negative. The text does not say if it is floored at 0.
3. **Art. 1284 c. 1 deadline and the 2025 rate.** Without the analogy rule, `stone check`
   reports `dead-rule` for "D.M. 10 dicembre 2024": the decree was published on 16 December
   2024, after the "non oltre il 15 dicembre" deadline, so by the letter the 2025 rate would
   stay 2.5%. 15 December 2024 was a Sunday; the module extends the deadline by analogy with
   art. 2963 c. 3 c.c. (our reading, marked in the code), which gives the 2% everyone applies.

### Preconditions

| File | Precondition | Why |
| --- | --- | --- |
| `cc/art565.stone`, `cc/art536.stone` | `realistic(f)`: counts ≥ 0, at most 2 parents | people, not negative numbers |
| `cc/art1284.stone` | `year >= 1997`; `realistic(c)`: dates from 1997, demand too, capital ≥ 0 | c. 1 in its current text (L. 662/1996) |
| `mef/saggio_legale.stone` | `1997 <= year <= 2200` | `date(year - 1, 12, 15)` must be a valid date |
| `cc/art2120.stone` | `plausible(y)`: 2001-2200, 1-12 months, 0 ≤ contribution base ≤ pay, indexes > 0 | the substitute tax exists from 2001 |
| `dlgs47_2000/art11.stone` | `year >= 2001` | revaluations taxed from 2001 |
