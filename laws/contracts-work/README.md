# Employment contracts in Stone

See the [California manager agreement](../../examples/contracts/employment/README.md) for five court decisions tested against [Codex](../../library/README.md).

Two employment contracts with statutory overrides:

- an **Italian** shop assistant hired under the **CCNL Terziario, Distribuzione e Servizi** (Confcommercio): pay by level and date, 14 monthly payments, seniority steps, overtime, trial period, notice, holidays, paid leave (ROL), sick pay split with INPS, TFR (art. 2120 c.c.);
- a **California** at-will **offer letter**: salary and exempt status, bonus, PTO with a cap, equity vesting (4 years, 1-year cliff, monthly), severance, and a non-compete that Bus. & Prof. Code §§16600, 16600.5 make void.

```bash
cd laws/contracts-work                    # module root: it/cc/art2120.stone is it.cc.art2120
../../target/debug/stone run it/contratti/assunzione.stone retribuzione --input it/contratti/assunzione.feb2027.json --trace
../../target/debug/stone check us/contracts/offer_letter.stone
```

Language problems found while writing them are in [ISSUES.md](ISSUES.md). Each folder has `test` blocks in `tests.stone` and an `@expect` on each accepted finding.

## Files

```
it/ccnl_terziario/retribuzione.stone   CCNL pay: levels, minimum tables 2025-2027, scatti, divisors, overtime, whole months
it/ccnl_terziario/rapporto.stone       CCNL trial period, notice (dismissal, resignation), holidays, paid leave
it/ccnl_terziario/malattia.stone       CCNL sick leave: comporto, INPS and employer shares, event counting
it/cc/art2120.stone                    Codice civile art. 2120: TFR quota and revaluation
it/contratti/assunzione.stone          the individual contract; art. 2077 c.c. replaces worse clauses
../../library/codex/us/ca/lab/  Cal. Labor Code §§201-203, 227.3, 515(a), 1182.12, 2922
../../library/codex/us/ca/bpc/s16600.stone  Cal. Bus. & Prof. Code §§16600, 16600.1, 16600.5, 16601
us/contracts/stock_grant.stone         notice of stock option grant: vesting, acceleration
us/contracts/offer_letter.stone        the offer letter; the statutes beat §4(c) and §8
```

```
   it.cc.art2120 ◀──────────────┐                            codex.us.ca.lab.* ◀────┐
                                │                                                   │
   it.ccnl_terziario.retribuzione ◀── rapporto, malattia     codex.us.ca.bpc.s16600 ◀┤
          ▲          ▲                                                              │
          │          └───────────── it.contratti.assunzione  us.contracts.stock_grant ◀── us.contracts.offer_letter
          └──────────────────────── (clauses + art. 2077 rules)                         (clauses + statute rules)
```

## How a contract is modeled

| Part | Italian contract | Offer letter |
| --- | --- | --- |
| Facts (records) | `Contratto`, `Malattia`, `Straordinario` | `Offer`, `PtoUse`, `Separation`, `Grant` |
| Clauses (`rule "Contratto §N"`, quoted) | §3 pay, §5 trial, §7 notice | §1 at will, §2 exempt, §3 bonus, §4 PTO, §6 severance, §8 non-compete |
| Laws that override clauses (`beats`) | art. 2077 c.c. beats §3 and §5 | Lab. Code §515(a) beats §2, §227.3 beats §4(c), B&P §16600.5(a) beats §8 |
| Outcomes | `retribuzione`, `tredicesima`, `quattordicesima`, `tfr`, `straordinario`, `preavviso`, `ferie`, `permessi`, `malattia` | `settlement`, `pto_payout`, `severance`, `bonus`, `exempt`, `late_final_pay_penalty`, `vested` |
| Current duties (`list[Norm]`) | `doveri(c, on)` | `duties_while_employed`, `duties_on_separation` |
| Properties (`@check`) | pay never below the CCNL minimum, trial never longer than the CCNL | vested ≤ grant, vesting monotone, non-compete never enforceable, PTO ≤ cap |

The Italian contract is drafted with two clauses the CCNL overrides: §3 pays € 1,850 a month, which the 1 February 2027 tranche overtakes (IV level minimum € 1,858.75), and §5 sets a trial period of 90 working days, above the 60 of art. 121. The offer letter has a PTO forfeiture clause (§4(c)) and a nationwide 12-month non-compete (§8).

## Runs (the judge)

Money is € for `it/`, $ for `us/`. Amounts a payslip shows are rounded to the cent; everything else is exact.

### CCNL and the Italian contract (hired 1/9/2025, IV level, € 1,850)

| Function | Case | Expected | Why |
| --- | --- | --- | --- |
| `minimo` | `retribuzione.vii-feb2027` | `1450.05` | 848.91 + 2 x 24.31 + 27.78 + 5.16 + 517.51 + 2.07 (FILCAMS table: 1,450.05) |
| `minimo` | `retribuzione.quadro-nov2026` | `3047.05` | 2,243.85 + 540.37 + 260.76 + 2.07 |
| `minimo` | `retribuzione.iv-jan2027` | `1818.75` | the day before the February tranche |
| `minimo` | `retribuzione.before-tables` | error `assume` | 28/2/2025: before the first table modeled |
| `maggiorazione` | `retribuzione.sunday` | `30%` | art. 149 c. 2 |
| `maggiorazione` | `retribuzione.not-overtime` | error `assume` | the 38th hour is not overtime |
| `retribuzione` | `assunzione.nov2025` | `1850` | §3 applies: 1,850 ≥ 1,783.75 |
| `retribuzione` | `assunzione.feb2027` | `1858.75` | art. 2077 c.c. beats §3: 1,850 < 1,858.75 |
| `retribuzione` | `assunzione.scatto-before` | `1858.75` | hired 1/3/2025: 3 years end 1/3/2028, the step is paid from the next month |
| `retribuzione` | `assunzione.scatto-first` | `1879.41` | 1/4/2028: 1,858.75 + 20.66 (art. 205) |
| `tredicesima` | `assunzione.year2026` | `1850` | 12 whole months |
| `quattordicesima` | `assunzione.year2026` | `1541.67` | 1/7/2025-30/6/2026: 10 whole months, 1,850 x 10 / 12 |
| `retribuzione_annua` | `assunzione.year2026` | `25591.67` | 12 x 1,850 + 1,850 + 1,541.67 (art. 249 CCNL: no overtime) |
| `ferie` | `assunzione.year2026` | `26` | working days (art. 159) |
| `permessi` | `assunzione.year2026` | `32` | hired after 1/3/2011: the 72 ROL hours start only after 2 years (art. 158 c. 7); 32 hours for abolished holidays remain |
| `tfr` | `assunzione.tfr2027` | `4500.08` | see below |
| `tfr` | `assunzione.tfr2027-no-istat` | error `missing-key` | no ISTAT rise for 2026 |
| `malattia` | `assunzione.sick-third` | `{"inps": "828.33", "datore": "552.77"}` | see below |
| `malattia` | `assunzione.sick-excluded` | `{"inps": "420", "datore": "420"}` | prognosis 15 days: not counted (art. 187 c. 3), carenza at 100% |
| `malattia` | `assunzione.sick-comporto` | `{"inps": "8061.67", "datore": "4240.83"}` | 200 days: days 181-200 unpaid (art. 186) |
| `straordinario` | `assunzione.overtime-49th` | `13.18` | 1,850 / 168 + 20% x 1,818.75 / 168 (surcharge on the normale retribuzione) |
| `straordinario` | `assunzione.overtime-sunday-night` | error `conflict` | art. 149: 30% and 50%, "non cumulabili", no rule says which |
| `prova` | `assunzione.prova` | `{"amount": 60, "unit": "WORK_DAYS"}` | art. 2077 c.c. beats §5 (90 days) |
| `prova` | `assunzione.prova-quadro` | `{"amount": 6, "unit": "CALENDAR_MONTHS"}` | §5 within art. 121 |
| `preavviso` | `assunzione.dimissioni-dec2026` | 15 days from 16/12/2026 to 30/12/2026 | art. 254 a), IV level |
| `preavviso` | `assunzione.licenziamento-2031` | 30 days from 1/4/2031 to 30/4/2031 | hired 1/3/2025; on 20/3/2031 band b) |
| `doveri` | `assunzione.doveri-dec2026` | 7 norms | pay by 10/1/2027, 13ª by 24/12, 14ª by 1/7/2027, 2 weeks of holiday by 31/12, ... |

TFR at 31/12/2027 (ISTAT rise 2% in 2026, 1.5% in 2027), rounded to the cent each year:

```
2025  pay 4 x 1,850 + 13ª 4/12 (616.67) = 8,016.67          quota / 13.5 =   593.83
2026  593.83 x (1 + 1.5% + 75% x 2%) = 611.64 + 25,591.67 / 13.5 (1,895.68)  = 2,507.32
2027  pay 1,850 + 11 x 1,858.75 + 13ª 1,858.75 + 14ª 1,858.75 = 26,013.75
      2,507.32 x (1 + 1.5% + 75% x 1.5%) = 2,573.14 + 1,926.94              = 4,500.08
```

Sick pay of the 4th event of 2026 (25 days from 5/10, daily base € 70). Events of 2026: 2 days in February, 4 in March, 15 in May with a 15-day prognosis (not counted), 25 in October: the October event is the **third counted** one, so the carenza integration is 66%:

```
days 1-3     employer 66% x 70 x 3                     = 138.60
days 4-20    INPS 50% x 70 x 17 = 595.00               employer 25% x 70 x 17 = 297.50
days 21-25   INPS 2/3 x 70 x 5 = 233.33                employer 1/3 x 70 x 5  = 116.67
total        INPS 828.33                               employer 552.77
```

### California offer letter (start 15/1/2026, $ 150,000, 48,000 shares)

| Function | Case | Expected | Why |
| --- | --- | --- | --- |
| `vested` | `stock_grant.day-before-cliff` | `0` | 14/1/2027: 11 months |
| `vested` | `stock_grant.cliff` | `12000` | 15/1/2027: 12 months, 25% |
| `vested` | `stock_grant.leap-cliff` | `12000` | start 29/2/2024, on 28/2/2025: the anniversary falls on the last day of February |
| `vested` | `stock_grant.fully-vested` | `48000` | after 48 months |
| `settlement` | `offer_letter.fired-month20` | `{"wages_due_by": "2027-09-30", "pto_payout": "10384.62", "severance": "23076.92", "shares_kept": 26000, "noncompete_binding": false}` | see below |
| `settlement` | `offer_letter.quit-at-cap` | `{"wages_due_by": "2029-02-03", "pto_payout": "12980.77", "severance": "0", "shares_kept": 36000, "noncompete_binding": false}` | quit with 24 hours' notice: wages due 72 hours later (§202(a)); PTO stopped at the 180-hour cap |
| `settlement` | `offer_letter.fired-month8` | error `conflict` | fired without cause after 8 months: cliff gives 0, acceleration 14,000 |
| `pto_payout` | `offer_letter.fired-month20` | `10384.62` | §227.3 beats §4(c) (forfeiture) |
| `late_final_pay_penalty` | `offer_letter.late-pay` | `17307.69` | paid 46 days late: 30 x 150,000 / 260 (§203) |
| `exempt` | `offer_letter.exempt-2026` | `true` | 150,000 ≥ 70,304 |
| `exempt` | `offer_letter.exempt-low-2026` | `false` | §515(a) beats §2: 65,000 < 2 x 16.90 x 2,080 = 70,304 |
| `exempt` | `offer_letter.exempt-71k-2027` | `false` | 71,000 < 2 x 17.40 x 2,080 = 72,384 |
| `noncompete_enforceable` | `offer_letter.employee` | `false` | §16600.5(a) beats §8 |
| `noncompete_enforceable` | `offer_letter.seller` | `true` | the employee sold the business: §16601 |
| `bonus` | `offer_letter.bonus-paid` | `18000` | 150,000 x 10% x 120% |
| `bonus` | `offer_letter.bonus-left` | `0` | not employed on the payment date (§3) |
| `duties_on_separation` | `offer_letter.fired-month20` | 4 norms | pay wages by 30/9/2027, severance by 29/11/2027, the company must not enforce the non-compete, the employee may compete |

Fired without cause on 30/9/2027, release signed, PTO used: 16 hours in month 3, 40 in month 10:

```
PTO         20 months x 10 h - 56 h used = 144 h (cap 180 never reached) x 150,000 / 2,080 = 10,384.62
severance   8 weeks x 150,000 / 52                                                          = 23,076.92
shares      20 months; Offer §6(c) beats Grant §2(b): 26 months x 48,000 / 48               = 26,000
```

## Checks (the drafter)

Results of `stone check <file>` run one file at a time with the default 10 s timeout on 2026-12-13. Results marked `unknown` depend on the machine's load (see ISSUES.md #5).

| File | Findings | Proved checks | Unknown |
| --- | --- | --- | --- |
| `it/ccnl_terziario/retribuzione.stone` | **conflict** in `maggiorazione` (art. 149 c. 2 vs c. 3) | `minimo_never_falls`, `surcharge_at_most_half` | none |
| `it/ccnl_terziario/rapporto.stone` | none | `dimissioni_never_longer`, `notice_grows_with_seniority` | `notice_starts_within_16_days` (dates) |
| `it/ccnl_terziario/malattia.stone` | none | `never_more_than_full_pay`, `employer_pays_whole_carenza_of_first_event` | 11: rules for the 3rd-5th event and preconditions need lists longer than 3 |
| `it/cc/art2120.stone` | none | `tfr_never_shrinks` | none |
| `it/contratti/assunzione.stone` | none | **`pay_never_below_ccnl_minimum`**, `trial_never_longer_than_ccnl` | 6, among them `overtime_pays_more_than_an_hour` and the `tfr` dict lookup |
| `../../library/codex/us/ca/lab/` | none | `penalty_at_most_30_days`, `exempt_floor_rises` | `at_will` dead rule (Norm) |
| `../../library/codex/us/ca/bpc/s16600.stone` | none | `employee_noncompete_always_void` | `employer_duty` dead rule (Norm) |
| `us/contracts/stock_grant.stone` | **conflict** in `kept` (cliff vs acceleration) | **`never_above_grant`**, **`monotone_in_months`** | `months_monotone_in_time`, `vested_monotone_in_time`, `all_vested_after_four_years`, 2 preconditions (dates) |
| `us/contracts/offer_letter.stone` | **dead rule** `Offer §4(c)`; **check-failed** `noncompete_never_enforceable_any_facts` (§16601) | **`noncompete_never_enforceable`**, `pto_never_above_cap`, `exempt_only_above_floor` | 2 dead-rule queries |

The three properties asked for: pay never below the CCNL minimum is **proved**; the non-compete is **proved** never enforceable for an employee who did not sell a business to the company (and fails, correctly, for one who did); vested shares are **proved** never above the grant and monotone in months of service, but monotonicity in *dates* is `unknown` (the date-to-months step times out, ISSUES.md #5).

## Problems found

| Problem | Where | Witness |
| --- | --- | --- |
| **CCNL**: overtime at night on a Sunday gets 30% (art. 149 c. 2) and 50% (c. 3); the text says the surcharges are "non cumulabili" but not which wins | `maggiorazione` | `ora_settimanale=41, festivo=True, notturno=True` |
| **Offer letter**: the acceleration of §6(c) was drafted to replace only the monthly vesting of §2(b), not the cliff of §2(a); a termination without cause in months 6-11 gets both 0 and some shares | `kept` | `shares=5, m=7, without_cause=True`: 0 vs 1 |
| **Offer letter**: the forfeiture clause §4(c) never applies: §227.3 always beats it (a void clause) | `pto_payout` | dead rule |
| **California**: a non-compete binds when the employee sold the business to the company (§16601); "never enforceable" holds only for other employees | `noncompete_never_enforceable_any_facts` | `noncompete_months=1, sold_business_to_company=True, ...within_area=True` |
| **Model bug caught**: the 13ª of an employee hired after 24 December read the pay before the hiring date | `tredicesima` | hired 25/12/2199; fixed |
| **Model bug caught**: unbounded sick events (negative days, 1,000,001 days) broke the day loop | `indennita` | fixed with `certificati_validi` |
| **CCNL ambiguity**: "fino a cinque anni di servizio compiuti" / "oltre i cinque anni": read as time served (used here) or as whole years | `fascia` | 5 years and 3 months: band b) here, band a) the other way |
| **CCNL surprise**: staff hired after 1/3/2011 get none of the 56/72 ROL hours in the first 2 years, half in years 3-4 | `quota_rol` | 2026 run: 32 hours |

## Sources (read 2026-12-13)

| Source | Used for | Where read |
| --- | --- | --- |
| CCNL Terziario, testo unico vigente 31/10/2024 (print 19/02/2025) | arts. 121, 149, 158, 159, 162, 186, 187, 190, 205-211, 220, 221, 247, 249, 254, 259 | PDF published by ATM S.p.A., `atm.it/.../CCNL Commercio Terziario Distribuzione e Servizi.pdf` |
| Accordo di rinnovo 22/3/2024, pay tables 1/11/2025, 1/11/2026, 1/2/2027 | `paga_base`, tranches | FILCAMS-CGIL page "Confcommercio" (tables); matches Confcommercio Ascom Bologna and Confcooperative Veneto for 1/11/2025 |
| Codice civile art. 2120 | TFR | Brocardi, "Aggiornato al 31/10/2026" |
| Codice civile art. 2077 | clause replacement | Gazzetta Ufficiale (1942 text) and Brocardi |
| D.Lgs. 66/2003 art. 10 | holiday duties | Gazzetta Ufficiale and Normattiva |
| Cal. Bus. & Prof. Code §§16600, 16600.1, 16600.5, 16601 | non-compete | leginfo chapter display (via search excerpts; direct fetch blocked) |
| Cal. Labor Code §227.3 | PTO payout | leginfo |
| Cal. Labor Code §§201, 202, 203 | final pay | leginfo, DLSE booklet "Laws relating to the time, manner and payment of wages" |
| Cal. Labor Code §§515(a), 2922 | exempt salary, at will | quoted in court opinions and firm summaries |
| Minimum wage $16.50 (2025), $16.90 (2026), $17.40 (2027) | exempt floor | DIR order MW-2026, DIR minimum wage FAQ |
| PTO caps are lawful, forfeiture is not | §4(b), §4(c) | DLSE vacation FAQ (Suastez, Boothby) |

## Uncertain points and simplifications

- **Notice start**: "a decorrere dal primo o dal sedicesimo giorno di ciascun mese" is read as the next 1st or 16th, or the same day; the last day is start + days - 1.
- **Sick pay base**: one daily base (`base_malattia`, a fact) for INPS and the employer. The CCNL integrates up to a share of the *net* daily pay and INPS computes on its own base; real payslips differ.
- **Partial months** are not paid pro rata (only whole months count) and the TFR ignores the 15-day rule of art. 2120 c. 1, the 0.50% L. 297/1982 contribution and the 17% tax on the revaluation.
- **§203 daily rate**: salary / 260 working days is an assumption; the statute says "at the same rate".
- **Offer letter and grant wording** are written for this example after common templates, not copied from one.
- **Tables after 31/3/2027**: the last tranche is used, by art. 259 (the CCNL stays in force until replaced).
