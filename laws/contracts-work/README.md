# Employment contracts in Stone

See the [California manager agreement](../../examples/contracts/employment/README.md) for five court decisions tested against [the standard library](../../std/README.md).

Two employment contracts with statutory overrides:

- an **Italian** shop assistant hired under the **CCNL Terziario, Distribuzione e Servizi** (Confcommercio): pay by level and date, 14 monthly payments, seniority steps, overtime, trial period, notice, holidays, paid leave (ROL), sick pay split with INPS, TFR (art. 2120 c.c.);
- a **California** at-will **offer letter**: salary and exempt status, bonus, PTO with a cap, equity vesting (4 years, 1-year cliff, monthly), severance, and a non-compete that Bus. & Prof. Code §§16600, 16600.5 make void.

```bash
cd laws/contracts-work                    # module root: it/cc/art2120.stone is it.cc.art2120
../../target/debug/stone run it/contratti/assunzione.stone retribuzione --input it/contratti/assunzione.feb2027.json --trace
../../target/debug/stone check us/contracts/offer_letter.stone
```

Language problems found while writing them are in [ISSUES.md](ISSUES.md). Each folder has its `test` blocks in `tests.stone` and an `@expect` on each accepted finding.

## Files

```
it/ccnl_terziario/retribuzione.stone   CCNL pay: levels, minimum tables 2025-2027, scatti, divisors, overtime, 13ª and 14ª
it/ccnl_terziario/rapporto.stone       CCNL trial period, notice (dismissal, resignation), holidays, paid leave
it/ccnl_terziario/malattia.stone       CCNL sick leave: comporto, INPS and employer shares, event counting
it/cc/art2120.stone                    Codice civile art. 2120: TFR quota and revaluation
it/contratti/assunzione.stone          the hiring letter: its clauses only
it/contratti/italia.stone              art. 2077 c.c. amends §3 and §5; the TFR; holiday duties (D.Lgs. 66/2003)
../../std/law/us/ca/lab/               Cal. Labor Code §§201-203, 227.3, 515(a), 1182.12, 2922
../../std/law/us/ca/bpc/s16600.stone   Cal. Bus. & Prof. Code §§16600, 16600.1, 16600.5, 16601
us/contracts/stock_grant.stone         notice of stock option grant: vesting
us/contracts/offer_letter.stone        the offer letter: its clauses only; §6(c) amends the grant
us/contracts/california.stone          §515(a), §227.3, §16600.5 amend §2, §4(c), §8; final pay and §203
```

Arrows point to the imported module.

```
 it.contratti.italia ─────────▶ it.contratti.assunzione ──▶ it.ccnl_terziario.retribuzione
 @amends: art. 2077 c.c.        clauses §3-§7            ──▶ it.ccnl_terziario.rapporto
 TFR, holiday duties ─────────▶ it.cc.art2120                (malattia: used by tests only)

 us.contracts.california ─────▶ us.contracts.offer_letter ──▶ us.contracts.stock_grant
 @amends: §515(a), §227.3,      clauses §1-§8                 clauses Grant §2
 §16600.5(a) ─────────────────▶ std.law.us.ca.lab.*           (§6(c) @amends Grant §2(b))
                                std.law.us.ca.bpc.s16600
```

## How a contract is modeled

Like the [California lease](../../examples/contracts/ca_lease/README.md): the contract module holds the parties' record, the signed terms (`CONTRATTO`, `OFFER`) and one function per clause, each a `rule "Contratto §N"` or `rule "Offer §N"` quoting the clause. A governing-law file next to it adds each statute rule that overrides a clause with `@amends` and `beats`; the contract never mentions it.

| Part | Italian contract | Offer letter |
| --- | --- | --- |
| Signed terms | `Contratto`, `CONTRATTO` | `Offer`, `OFFER`, `Grant` |
| Facts of a case (parameters) | `cessazione`, `Straordinario`, `Recesso`, `Malattia` | `PtoUse`, `Separation`, `Termination` |
| Clauses | §3 pay, 13ª and 14ª, §4 overtime, §5 trial, §7 notice | §1 at will, §2 exempt, §3 bonus, §4 PTO, §6 severance, §8 non-compete; Grant §2 vesting |
| Overrides (`@amends`, `beats`) | art. 2077 c.c. beats §3 and §5 (`italia.stone`) | §515(a) beats §2, §227.3 beats §4(c), §16600.5(a) beats §8 (`california.stone`); Offer §6(c) beats Grant §2(b) |
| What the law adds | `retribuzione_annua`, `tfr`, `doveri_ferie` | `final_pay_duty`, `late_final_pay_penalty` |
| Duties (`list[Norm]`) | `doveri_retribuzione`, `doveri_dimissioni`, `doveri_ferie` | `duties_while_employed`, `noncompete_duties` |

The Italian contract is drafted with two clauses the CCNL overrides: §3 pays € 1,850 a month, which the 1 February 2027 tranche overtakes (IV level minimum € 1,858.75), and §5 sets a trial period of 90 working days, above the 60 of art. 121. The offer letter has a PTO forfeiture clause (§4(c)), void under §227.3, and a nationwide 12-month non-compete (§8).

## Runs (the judge)

Money is € for `it/`, $ for `us/`. Amounts a payslip shows are rounded to the cent; everything else is exact. Every row is a `test` block of the folder's `tests.stone`, named below.

### CCNL and the Italian contract (hired 1/9/2025, IV level, € 1,850)

| Test | Expected | Why |
| --- | --- | --- |
| Accordo 22/3/2024: VII level minimum from the February 2027 tranche | `1450.05` | 848.91 + 2 x 24.31 + 27.78 + 5.16 + 517.51 + 2.07 (FILCAMS table: 1,450.05) |
| Accordo 22/3/2024: Quadro minimum after the November 2026 tranche | `3047.05` | 2,243.85 + 540.37 + 260.76 + 2.07 |
| Accordo 22/3/2024: IV level minimum the day before the February 2027 tranche | `1818.75` | |
| the pay tables modeled start on 1/3/2025 | error `assume` | 28/2/2025: before the first table modeled |
| art. 149 c. 2: a Sunday overtime hour gets 30% | `30%` | |
| art. 149: the 38th hour of the week is not overtime | error `assume` | |
| art. 187 c. 2: the October event is the third counted | `{"inps": "828.33", "datore": "552.77"}` | see below |
| art. 187 c. 3: a 15-day prognosis is not counted | `{"inps": "420", "datore": "420"}` | carenza at 100% |
| art. 186: days 181 to 200 of the comporto year are not paid | `{"inps": "8061.67", "datore": "4240.83"}` | 200 days in one event |
| Contratto §3 applies in November 2025 | `1850` | 1,850 ≥ 1,783.75 |
| art. 2077 c.c. beats Contratto §3 from February 2027 | `1858.75` | 1,850 < 1,858.75 |
| art. 205 CCNL: the first seniority step is not yet paid in March 2028 | `1858.75` | hired 1/3/2025: 3 years end 1/3/2028, the step is paid from the next month |
| art. 205 CCNL: the first seniority step is paid from 1/4/2028 | `1879.41` | 1,858.75 + 20.66 |
| art. 220 CCNL: the 13ª of 2026 after 12 whole months | `1850` | |
| art. 221 CCNL: the 14ª of 2026 after 10 whole months | `1541.67` | 1/7/2025-30/6/2026: 1,850 x 10 / 12 |
| art. 220 CCNL: hired after Christmas Eve, no 13ª that year | `0` | hired 27/12/2025 |
| art. 2120 c. 2 c.c.: the pay of 2026 for the TFR | `25591.67` | 12 x 1,850 + 1,850 + 1,541.67 (art. 249 CCNL: no overtime) |
| art. 2120 c.c.: the TFR fund at 31/12/2027 | `4500.08` | see below |
| art. 2120 c. 4 c.c.: no revaluation without the ISTAT rise of 2026 | error `missing-key` | |
| artt. 159, 162 CCNL: 26 days of holiday in 2026 | `26` | working days |
| art. 158 c. 7 CCNL: no ROL hours in the first two years | `32` | hired after 1/3/2011: the 72 ROL hours start only after 2 years; 32 hours for abolished holidays remain |
| art. 149 c. 1 CCNL: the 49th hour | `13.18` | 1,850 / 168 + 20% x 1,818.75 / 168 (surcharge on the normale retribuzione) |
| art. 149 CCNL: a Sunday night overtime hour | error `conflict` | 30% and 50%, "non cumulabili", no rule says which |
| art. 2077 c.c. beats Contratto §5 | `{"amount": 60, "unit": "WORK_DAYS"}` | 90 days > 60 (art. 121) |
| Contratto §5 within art. 121 CCNL: a Quadro trial of 6 months | `{"amount": 6, "unit": "CALENDAR_MONTHS"}` | |
| art. 254 CCNL: resigning on 13/12/2026 | 15 days from 16/12/2026 to 30/12/2026 | art. 254 a), IV level |
| art. 247 b) CCNL: dismissed after 6 years | 30 days from 1/4/2031 to 30/4/2031 | hired 1/3/2025; on 20/3/2031 band b) |
| Contratto §3: on 13/12/2026 the employer owes ... | 3 norms | pay by 10/1/2027, 13ª by 24/12, 14ª by 1/7/2027 |
| Contratto §7: resigning on 13/12/2026 ... | 2 norms | may resign; must work the notice until 30/12/2026 |
| art. 10 D.Lgs. 66/2003: two weeks of holiday in 2026 ... | 2 norms | two weeks by 31/12; no pay instead of the 4 weeks |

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

| Test | Expected | Why |
| --- | --- | --- |
| Grant §2(a): nothing vests the day before the first anniversary | `0` | 14/1/2027: 11 months |
| Grant §2(b): 25% vests on the first anniversary | `12000` | 15/1/2027: 12 months |
| Grant §2(b): a grant of 29 February 2024 reaches its first anniversary on 28 February 2025 | `12000` | the anniversary falls on the last day of February |
| Grant §2(b): every share is vested after 48 months | `48000` | |
| Offer §6(c) beats Grant §2(b): fired without cause after 20 months | `26000` | see below |
| Grant §2(b): an employee who quits after 36 months | `36000` | |
| Offer §6(c) against Grant §2(a): fired without cause after 8 months | error `conflict` | cliff gives 0, acceleration 14,000 |
| Lab. Code §227.3 beats Offer §4(c) | `10384.62` | see below |
| Offer §4(b): PTO stops accruing at the 180-hour cap | `12980.77` | quit on 31/1/2029: 180 hours |
| Offer §6(a), (b): fired without cause with an effective release | `23076.92` | 8 weeks |
| Offer §6(a): no severance for an employee who quits | `0` | |
| Lab. Code §201(a): wages are due on the day of discharge | due 30/9/2027, else `17307.69` | the sanction is §203's 30 days |
| Lab. Code §202(a): quit with 24 hours' notice | due 3/2/2029 | 72 hours after the last day |
| Lab. Code §203: paid 46 days late | `17307.69` | 30 x 150,000 / 260, willful |
| Offer §2 applies in 2026 | `true` | 150,000 ≥ 70,304 |
| Lab. Code §515(a) beats Offer §2: $65,000 in 2026 | `false` | 65,000 < 2 x 16.90 x 2,080 = 70,304 |
| Lab. Code §515(a) beats Offer §2: $71,000 in 2027 | `false` | 71,000 < 2 x 17.40 x 2,080 = 72,384 |
| B&P Code §16600.5(a) beats Offer §8 | `false`; the company must not enforce, the employee may compete | |
| B&P Code §16601: the employee who sold the Company the business | `true`; the employee must not compete | |
| Offer §3: 120% of the target bonus | `18000` | 150,000 x 10% x 120% |
| Offer §3: no bonus when not employed on the payment date | `0` | |

Fired without cause on 30/9/2027, release signed and not revoked, PTO used: 16 hours in month 3, 40 in month 10:

```
PTO         20 months x 10 h - 56 h used = 144 h (cap 180 never reached) x 150,000 / 2,080 = 10,384.62
severance   8 weeks x 150,000 / 52                                                          = 23,076.92
shares      20 months; Offer §6(c) beats Grant §2(b): 26 months x 48,000 / 48               = 26,000
```

## Checks (the drafter)

`stone check` on each file, 2026-12-19:

| File | Accepted findings | Proved properties |
| --- | --- | --- |
| `it/ccnl_terziario/retribuzione.stone` | **conflict** in `maggiorazione` (art. 149 c. 2 vs c. 3) | |
| `it/ccnl_terziario/malattia.stone` | 4 `unknown`: the 4th and 5th event rules of art. 187 c. 2 and the sums of `indennita` need lists longer than 3 | |
| `it/ccnl_terziario/tests.stone` | none | `minimo_never_falls`, `surcharge_at_most_half`, `resignation_notice_never_longer_than_dismissal_notice`, `notice_grows_with_seniority`, `notice_starts_within_16_days`, `sick_pay_never_above_full_pay`, `employer_pays_the_whole_carenza_of_the_first_event` |
| `it/cc/tests.stone` | none | `tfr_never_shrinks` |
| `it/contratti/italia.stone` | 2 `unknown` in `tfr` (recursion over years, dict lookup: out of memory) | |
| `it/contratti/tests.stone` | none | **`pay_never_below_ccnl_minimum`**, `trial_never_longer_than_ccnl`, `overtime_pays_more_than_an_hour` |
| `us/contracts/stock_grant.stone` | **conflict** in `vested_at_termination` (cliff vs acceleration) | |
| `us/contracts/offer_letter.stone` | **void** `Offer §4(c)` (beaten by §227.3) | |
| `us/contracts/tests.stone` | **check-failed** `noncompete_void_for_every_employee` (§16601) | `vested_never_above_grant`, `vesting_grows_with_months`, `months_grow_with_time`, `vesting_grows_with_time`, `every_share_vested_after_four_years`, **`noncompete_void_for_an_employee_who_sold_nothing`**, `pto_balance_within_cap`, `exempt_only_above_salary_floor` |

Pay never below the CCNL minimum is **proved**; the non-compete is **proved** void for an employee who did not sell a business to the company (and fails, correctly, for one who did); vested shares are **proved** never above the grant and monotone in months and in dates.

## Problems found

| Problem | Where | Witness |
| --- | --- | --- |
| **CCNL**: overtime at night on a Sunday gets 30% (art. 149 c. 2) and 50% (c. 3); the text says the surcharges are "non cumulabili" but not which wins | `maggiorazione` | `ora_settimanale=41, festivo=True, notturno=True` |
| **Offer letter**: the acceleration of §6(c) was drafted to replace only the monthly vesting of §2(b), not the cliff of §2(a); a termination without cause in months 6-11 gets both 0 and some shares | `vested_at_termination` | start 1/2/2001, fired 31/1/2002 (11 months): 0 vs 17 of 48 shares |
| **Offer letter**: the forfeiture clause §4(c) never applies: §227.3 always beats it | `pto_payout` | void clause |
| **California**: a non-compete binds when the employee sold the business to the company (§16601); "void" holds only for other employees | `noncompete_void_for_every_employee` | `noncompete_months=1, sold_business_to_company=True, ...within_area=True` |
| **Model bug caught**: the 13ª of an employee hired after 24 December read the pay before the hiring date | `tredicesima` | hired 25/12/2199; fixed |
| **Model bug caught**: unbounded sick events (negative days, 1,000,001 days) broke the day loop | `indennita` | fixed with an invariant on `Malattia` |
| **CCNL ambiguity**: "fino a cinque anni di servizio compiuti" / "oltre i cinque anni": read as time served (used here) or as whole years | `fascia` | 5 years and 3 months: band b) here, band a) the other way |
| **CCNL surprise**: staff hired after 1/3/2011 get none of the 56/72 ROL hours in the first 2 years, half in years 3-4 | `quota_rol` | 2026 run: 32 hours |

## Sources (read 2026-12-13)

| Source | Used for | Where read |
| --- | --- | --- |
| CCNL Terziario, testo unico vigente 31/10/2024 (print 19/02/2025) | arts. 121, 149, 158, 159, 162, 186, 187, 190, 205-211, 220, 221, 247, 249, 254, 259 | PDF published by ATM S.p.A., `atm.it/.../CCNL Commercio Terziario Distribuzione e Servizi.pdf` |
| Accordo di rinnovo 22/3/2024, pay tables 1/11/2025, 1/11/2026, 1/2/2027 | `paga_base`, tranches | FILCAMS-CGIL page "Confcommercio" (tables); matches Confcommercio Ascom Bologna and Confcooperative Veneto for 1/11/2025 |
| Codice civile art. 2120 | TFR | Brocardi, "Aggiornato al 31/10/2026" |
| Codice civile art. 2077 | clause replacement | Gazzetta Ufficiale (1942 text) and Brocardi |
| D.Lgs. 66/2003 art. 10 | holiday duties | Gazzetta Ufficiale and Normattiva; Brocardi (2026-12-19) |
| Cal. Bus. & Prof. Code §§16600, 16600.1, 16600.5, 16601 | non-compete | leginfo chapter display (via search excerpts; direct fetch blocked) |
| Cal. Labor Code §227.3 | PTO payout | leginfo |
| Cal. Labor Code §§201, 202, 203 | final pay | leginfo, DLSE booklet "Laws relating to the time, manner and payment of wages" |
| Cal. Labor Code §§515(a), 2922 | exempt salary, at will | quoted in court opinions and firm summaries |
| Minimum wage $16.50 (2025), $16.90 (2026), $17.40 (2027) | exempt floor | DIR order MW-2026, DIR minimum wage FAQ |
| PTO caps are lawful, forfeiture is not | §4(b), §4(c) | DLSE vacation FAQ (Suastez, Boothby) |

## Uncertain points and simplifications

- **Notice start**: "a decorrere dal primo o dal sedicesimo giorno di ciascun mese" is read as the next 1st or 16th, or the same day; the last day is start + days - 1.
- **Sick pay base**: one daily base (the `base` parameter of `indennita`) for INPS and the employer. The CCNL integrates up to a share of the *net* daily pay and INPS computes on its own base; real payslips differ.
- **Partial months** are not paid pro rata (only whole months count) and the TFR ignores the 15-day rule of art. 2120 c. 1, the 0.50% L. 297/1982 contribution and the 17% tax on the revaluation.
- **§203 daily rate**: salary / 260 working days is an assumption; the statute says "at the same rate". The final hourly rate of §227.3 is salary / 2,080.
- **§16601**: the company is assumed to carry on the business it bought (`restraint` in `california.stone`).
- **Offer letter and grant wording** are written for this example after common templates, not copied from one.
- **Tables after 31/3/2027**: the last tranche is used, by art. 259 (the CCNL stays in force until replaced).
