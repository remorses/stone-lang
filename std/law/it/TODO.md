# Italian law coverage

Start with **P1**. The three tasks use separate models: employee tax, estates and consumer loans.
This backlog follows Stone's packs and their gaps, not every Italian enactment.

A check marks only the named slice. Paths start at the repository root.
Keep reusable rules in `std/law/it/` and fact patterns in the packs or examples.
Each open box is one assignment: **S** is one formula or deadline, **M** is a rule group with exceptions, **L** joins several rules for one scenario.
Before checking a box, add the path, cite the dated text, run boundary cases and check a property. Use the named judgments as test leads.

## Find the law and the gaps in coverage

1. Pick an **act and date**. Compare its article and comma index with the checked slices below. Add a box for each missing decision, including transitional rules and exceptions.
2. Read the version in force on that date and the amending act. Record both sources in the Stone module. A missing article in a mirror does not establish repeal.
3. Use the rewrites to find disputed references and test cases. Check the original words before accepting a reported defect.
4. Quote the official provisions and give a case that demonstrates the defect. Keep policy effects in ordinary tests, not in the findings count. A failed assertion needs a requirement in the text.

### Text and indexes

- [Lean Italian Law's code inventory](https://github.com/ls-lorenzo97/lean-italian-law/blob/main/Gen/Corpus.lean) lists the Normattiva code collection. Its [reproduction guide](https://github.com/ls-lorenzo97/lean-italian-law/blob/main/REPRODUCE.md) builds separate national and regional indexes down to the provision level. The raw downloads are not in Git.
- [Leggi italiane](https://github.com/Andrea-Bruno/leggi-italiane/tree/master/data) has the [civil](https://github.com/Andrea-Bruno/leggi-italiane/blob/master/data/civile/indice.md) and [penal](https://github.com/Andrea-Bruno/leggi-italiane/blob/master/data/penale/indice.md) indexes, article text and amendment notes. Start with [art. 540 c.c.](https://github.com/Andrea-Bruno/leggi-italiane/blob/master/data/civile/codice/540.md).
- [Corpus leggi](https://github.com/Francesco-Fera/corpus-leggi/tree/main/leggi) has Markdown by act type and year. It is a partial collection. For other acts, [normattiva_2_md](https://github.com/ondata/normattiva_2_md) converts Normattiva text to Markdown.
- Check national versions in [Normattiva](https://www.normattiva.it/) and publication in the [Gazzetta Ufficiale](https://www.gazzettaufficiale.it/). Check regional amendments in the issuing region's bulletin. A national index does not cover municipal resolutions or CCNL terms.

### Rewrites and test cases

- [Lean Italian Law](https://github.com/ls-lorenzo97/lean-italian-law) checks cross-references and repeals. Compare its results with [DVNS Law's findings](https://github.com/dg996/dvns-law/tree/main/risultati). Look for a successor provision before modeling a gap.
- [Lupo in Lean](https://github.com/VKappaKV/Lupo) covers constitutional, civil and tax provisions. Use its tax citations to trace references across the new consolidated acts. These structural checks do not calculate tax due.
- [RAL lordo-netto in JavaScript](https://github.com/tongatron/RAL-lordo-netto/blob/main/js/calcolo.js) computes 2025 employee pay. Compare contributions, IRPEF and local surcharges separately. Do not apply its constants to 2026.

## TUIR (D.P.R. 917/1986) and budget laws

- [x] IRPEF brackets and employee credits, arts. 11 and 13. `laws/it-tax/tuir/art11.stone`, `laws/it-tax/tuir/art13.stone`
- [x] Employee supplement and tax wedge, D.L. 3/2020 art. 1 and L. 207/2024 art. 1 cc. 4-6, 9, 12. Combined 2025-26 pay after IRPEF. `laws/it-tax/dl3_2020/art1.stone`, `laws/it-tax/l207_2024/art1.stone`, `laws/it-tax/combined/employee.stone`
- [x] 2026 rate amendment, L. 199/2025 art. 1 c. 3. `laws/it-tax/l199_2025/art1.stone`
- [x] L. 199/2025 arts. 1, 18-19, selected funding checks, annex totals and budget balances. `laws/it-tax/l199_2025/coverage.stone`, `laws/it-tax/l199_2025/annexes.stone`, `laws/it-tax/l199_2025/quadro.stone`
- [x] Draft 2027 budget bill (A.C. 3174-bis, 4 Nov 2026 stralcio + Errata Corrige `19PDL0223480`), all 157 articles, Allegati 1-7, Tabelle A & B, Quadri A & B, plus 22 modules in `std/law/it/` for the enacted law it amends (D.Lgs. 117/2026 TUIR 2027, D.Lgs. 33/2025, D.Lgs. 174/2024, D.Lgs. 446/1997 art. 16, D.Lgs. 504/1995, TULPS/giochi, L. 160/2019, D.P.R. 131/1986, D.Lgs. 148/2015, L. 232/2016 APE sociale, L. 448/1998/TFS, D.Lgs. 151/2001, L. 207/2024/D.L. 62/2026, D.Lgs. 165/2001, SSN/sanita, energia/ZES/Art Bonus, D.Lgs. 66/2010 COM, enti/finanza pubblica). `laws/it-bilancio-2027/`
- [x] IRES rate, bank surcharge and loss carryforward, arts. 77, 84 and L. 208/2015 art. 1 c. 65. `examples/it/tuir/art77.stone`, `examples/it/tuir/art84.stone`, `examples/it/l208_2015/art1.stone`
- [x] L. 199/2025 art. 1 cc. 3-4 and TUIR art. 16-ter c. 5-bis. The €440 reduction above €200,000 and the credits it covers. No party donations or catastrophe premiums. `std/law/it/tuir/art16ter.stone`, `std/law/it/l199_2025/art1.stone`, `std/law/it/tuir/art11.stone`
- [x] TUIR art. 16-ter cc. 1-5, 6. Ceiling from income and children, thresholds at €75,000 and €100,000, pre-2025 loans outside the ceiling, the order of the cut. `std/law/it/tuir/art16ter.stone`
- [x] Art. 15 cc. 1 lett. c), 3-bis to 3-quater and D.Lgs. 446/1997 art. 49 (the 19% rate the text still prints as 22%). `std/law/it/tuir/art15.stone`, `std/law/it/dlgs446_1997/art49.stone`
- [x] Art. 12 cc. 1-2, 4: spouse, children, ascendants, dependency limit. `std/law/it/tuir/art12.stone`
- [ ] M D.Lgs. 230/2021 art. 2 against art. 12 c. 1 lett. c). Compare the child credit with eligibility for assegno unico. Check age 21 and disability.
- [x] Art. 13 cc. 1, 1.1, 3, 3-bis, 5, 5-bis, 5-ter, 6. Pension and self-employment credits, €50 steps, references to repealed commi. `std/law/it/tuir/art13.stone`
- [x] Art. 51 c. 3 and L. 207/2024 art. 1 cc. 390-391. Fringe benefits with and without children, taxation of the full amount above the limit. `std/law/it/tuir/art51.stone`, `std/law/it/l207_2024/art1.stone`
- [ ] M D.Lgs. 209/2023 art. 5 and L. 207/2024 art. 1 c. 9. Calculate the impatriate exemption and add-back. Check which benefits use taxable income and which use income before relief.
- [x] D.Lgs. 360/1998 art. 1 cc. 3, 3-bis, 4. Municipal surcharge, Milan and Rome 2025 thresholds. `std/law/it/dlgs360_1998/art1.stone`
- [ ] M D.Lgs. 446/1997 art. 50. Add the regional surcharge for one region and year. Test a change of domicile.
- [ ] M TUIR arts. 17 c. 1 lett. a), 19 cc. 1-2-bis. Tax one post-2000 TFR payout. Check that the revaluation already taxed separately is not taxed twice.
- [ ] M Arts. 84 cc. 1-3 and 172 c. 7. Test a single merger with pre-existing losses. Isolate which losses survive both the merger limit and the annual deduction limit.
- [ ] S L. 199/2025 art. 1 c. 361 and allegato III. Allocate a proposed regional draw against the existing appropriations. Check whether a national surplus can hide a regional overrun.

## Regime forfetario, VAT and contributions

- [x] L. 190/2014 art. 1 cc. 54-75, income tax slice, allegato 4 and €100,000 exit comparison. `laws/it-tax/l190_2014/art1.stone`, `laws/it-tax/l190_2014/all4.stone`, `laws/it-tax/combined/exit100k.stone`
- [ ] M L. 190/2014 art. 1 cc. 58-63, 71 and D.P.R. 633/1972 art. 6. Identify the first taxable service when receipts exceed €100,000. Contrast the VAT date with the whole-year IRPEF switch.
- [ ] S L. 190/2014 art. 1 c. 57 lett. d-bis). Replace the former-employer exclusion flag with receipts by client and employment dates. Test exactly half the receipts and the prior two tax periods.
- [ ] M L. 190/2014 art. 1 cc. 65, 68, 72. Follow a single professional through entry and exit. Check the startup rate, carried losses and whether an invoice counts twice.
- [ ] M L. 190/2014 art. 1 cc. 76-84 and L. 233/1990 art. 1. Compare ordinary and reduced artisan contributions for one year. Check credited months below the minimum contribution.
- [ ] M D.P.R. 633/1972 arts. 19, 19-bis, 19-bis.1. Compute deductible VAT for mixed taxable and exempt sales. Check rounding and expenses excluded before proration.
- [ ] M D.P.R. 633/1972 arts. 21 c. 4, 26 cc. 2-3, 3-bis. Test invoice and credit-note dates for one unpaid sale. Contrast an agreed price cut with insolvency.

## Codice civile: successioni

- [x] Reserved shares and calculation base, selected arts. 536-552, 556. Intestate shares by family branch, arts. 565-586. `laws/it-civil/cc/art536.stone`, `laws/it-civil/cc/art565.stone`
- [x] **P1 · M** Arts. 540 c. 2, 553, 581-582. Value the spouse's home and furniture rights as inputs. Compare reserved and intestate shares against Cass. SU 4847/2013. Check that allocated value never exceeds the estate. `std/law/it/cc/art540.stone`
- [ ] M Arts. 553-559. Reduce two testamentary gifts and two lifetime gifts after a reserved-share shortfall. Test proportional reduction against reverse chronological order.
- [ ] S Arts. 556, 747-750. Value one donated property with improvements and debts. Compare the existing negative-estate witness with a zero floor on the net estate before adding gifts.
- [ ] M Arts. 467-469, 521-522. Divide one renouncing child's branch among grandchildren. Check when representation takes priority over accrual.
- [ ] S Arts. 569, 571, 582. Split the ascendants' share between maternal and paternal lines. Check unequal degrees and the minimum share when siblings compete.
- [ ] M Arts. 480, 485, 487. Compute acceptance and inventory deadlines for one heir. Test how possession changes the consequence of missing a date.
- [ ] M D.Lgs. 346/1990 arts. 7, 8, 16, 33. Tax a 2025 inheritance with two beneficiaries and one company interest. Check each heir's allowance separately.

## Employment, CCNL and benefits

- [x] Codice civile art. 2120, TFR accrual, revaluation and advance ceiling. `laws/it-civil/cc/art2120.stone`, `laws/contracts-work/it/cc/art2120.stone`
- [x] Revaluation tax, D.Lgs. 47/2000 art. 11 cc. 3-4 and L. 190/2014 art. 1 c. 623. `laws/it-civil/dlgs47_2000/art11.stone`, `laws/it-civil/l190_2014/art1.stone`
- [x] Codice civile art. 2125, employee noncompete and comparison with California. `std/law/it/cc/art2125.stone`, `examples/contracts/noncompete/clause.stone`
- [x] CCNL Terziario H011 pay, probation, notice, leave and illness, with a hiring letter. `laws/contracts-work/it/ccnl_terziario/retribuzione.stone`, `laws/contracts-work/it/ccnl_terziario/rapporto.stone`, `laws/contracts-work/it/ccnl_terziario/malattia.stone`, `laws/contracts-work/it/contratti/assunzione.stone`
- [ ] S Codice civile art. 2120 cc. 6-11. Add qualifying reasons, previous advances and both annual workforce limits. Test a small firm where the percentage yields less than one request.
- [ ] M Codice civile arts. 2118-2121 and CCNL H011 art. 247. Calculate indemnity in lieu of notice. Compare resignation with dismissal on either side of a seniority boundary.
- [ ] M D.Lgs. 23/2015 arts. 1, 3 c. 1, 9 and L. 300/1970 art. 18 cc. 8-9. Derive compensation ranges across employer sizes. Replay Corte cost. 194/2018 and 118/2025 without assuming a fixed award.
- [ ] S L. 604/1966 art. 6. Compute dismissal challenge and filing deadlines. Test an unsuccessful conciliation request near expiry.
- [ ] M D.Lgs. 81/2015 arts. 19, 21, 22. Track one fixed-term renewal and continued work. Check when a short gap or excess days converts the relationship.
- [ ] M D.Lgs. 66/2003 arts. 4, 7-9, 17. Check one shift roster for daily and weekly rest. Contrast the average hours limit with a single long week.
- [ ] M D.Lgs. 22/2015 arts. 3-6. Calculate NASpI for a worker with a prior voluntary resignation. Test the contribution test, filing date and age-dependent reduction.
- [ ] M D.Lgs. 151/2001 arts. 32, 34. Allocate parental leave for two employees in one birth cohort. Check individual limits against the shared paid months.

## Contracts, credit, housing and consumers

- [x] Codice civile art. 1284 and dated MEF legal interest rates. `laws/it-civil/cc/art1284.stone`, `laws/it-civil/mef/saggio_legale.stone`
- [x] D.Lgs. 231/2002 arts. 2, 4-7, commercial late payments and freelance claims. `laws/contracts-commercial/late_payments.stone`, `laws/contracts-commercial/freelance/freelance.stone`, `laws/contracts-commercial/freelance/italy.stone`
- [x] L. 108/1996 art. 2 c. 4, default interest under Cass. SU 19597/2020 and loan overrides under arts. 1815, 1224 c.c. and art. 120 TUB. `laws/contracts-commercial/usury.stone`, `laws/contracts-commercial/consumer_loan/loan.stone`, `laws/contracts-commercial/consumer_loan/italy.stone`
- [x] NDA penalty under arts. 1382, 1384 c.c. and SaaS renewal under art. 1341 c. 2 c.c. `laws/contracts-commercial/nda/nda.stone`, `laws/contracts-commercial/nda/italy.stone`, `laws/contracts-commercial/saas/saas.stone`, `laws/contracts-commercial/saas/sla.stone`, `laws/contracts-commercial/saas/italy.stone`
- [x] Residential 4+4 lease, withdrawal, unpaid rent and deposit cap under L. 431/1998 arts. 2-3 and L. 392/1978 arts. 5, 11. `examples/contracts/lease.stone`, `examples/contracts/italy.stone`
- [ ] **P1 · L** D.Lgs. 385/1993 (TUB) art. 125-sexies and D.L. 73/2021 art. 11-octies c. 2. Compute one early payoff across the 2021 transition. Test upfront fees against CJEU C-383/18 *Lexitor* and Corte cost. 263/2022.
- [ ] M TUB art. 125-bis cc. 6-9. Distinguish an omitted charge from a missing essential term. Compare replacement interest with nullity of the whole loan.
- [ ] M Art. 644 cc. 3-4 c.p., art. 1815 c. 2 c.c. and D.L. 394/2000 art. 1. Replace the loan's TAEG proxy with a fee-inclusive usury test for one loan class. Replay Cass. SU 24675/2017 on later rate changes.
- [ ] S Arts. 1383-1384 c.c. Distinguish a delay penalty from a nonperformance penalty. Test judicial reduction without a party request under Cass. SU 18128/2005.
- [ ] M Arts. 1453-1457 c.c. Compare a cure notice, express termination clause and essential deadline on one missed delivery. Check the first effective termination date.
- [ ] M D.Lgs. 206/2005 arts. 33-36. Apply unfair-term review to the SaaS renewal. Check when separate written approval still leaves the term void.
- [ ] M D.Lgs. 206/2005 arts. 52-53, 56-57, 59. Calculate withdrawal and refund dates for online services. Contrast missing information with express consent to performance.
- [ ] M L. 431/1998 arts. 2 c. 1, 3 cc. 1-5. Override the lease at first renewal. Check notice, permitted grounds and failure to use the property as declared.
- [ ] M L. 392/1978 arts. 5, 55. Compare unpaid rent with unpaid charges and judicial cure. Check when a late payment still prevents termination.
- [ ] S L. 392/1978 art. 11 and art. 1284 c.c. Calculate annual interest on the existing deposit through a rate change. Compare yearly payment with the lease's end-of-term return.
- [ ] M D.Lgs. 30/2005 arts. 98-99. Derive trade-secret protection independently of the NDA term. Test lawful independent discovery after confidentiality expires.

## Codice penale and procedure

- [x] Theft and aggravation, arts. 624-625. `examples/it/cp/art624.stone`
- [x] Fraud, circumstances, recidivism and prosecution for fraud, arts. 61-67, 69, 99, 640, 649-bis. `laws/it-penal-admin/it/cp/art640.stone`, `laws/it-penal-admin/it/cp/pene.stone`, `laws/it-penal-admin/it/cp/art649bis.stone`
- [x] M Arts. 646, 649, 649-bis. Extend prosecution rules to misappropriation. Test family exceptions and compare the cross-reference with the existing fraud case. `std/law/it/cp/art646.stone`, `std/law/it/cp/art649.stone`
- [ ] S Arts. 56, 63, 640. Calculate attempted fraud ranges before and after aggravation. Check rounding at the statutory minimum.
- [x] M Arts. 81, 78, 99 c. 4. Combine two offenses under continuazione. Compare the recidivist floor with the cumulative ceiling. `std/law/it/cp/art81.stone`
- [x] M Arts. 131-bis, 640. Test the exclusion of punishment for particular tenuity before and after D.Lgs. 150/2022 art. 1. Keep the court's findings as separate fields and compare the minimum and maximum penalty tests. `std/law/it/cp/art131bis.stone`
- [x] Broken cross-references in the Civil and Penal Codes: artt. 2625, 2629-bis, 2635, 2638 c.c. -> TUF art. 116; art. 2409-octiesdecies c.c. -> art. 2386 c.c.; artt. 573-574 c.p. -> artt. 525, 544 c.p.; art. 517-ter c.p. -> art. 517-bis c.p. `std/law/it/cc/art2625.stone`, `std/law/it/cc/art2409_octiesdecies.stone`, `std/law/it/cp/art573.stone`, `std/law/it/cp/art517ter.stone`
- [ ] M Arts. 157-161-bis and art. 344-bis c.p.p. For one dated fraud case, distinguish prescription from the appeal deadline. Test a first-instance judgment near expiry.
- [ ] S Arts. 120, 124 c.p. and art. 85 D.Lgs. 150/2022. Compute the complaint deadline when prosecution rules change. Contrast prior knowledge with later discovery.

## Codice della strada and administrative law

- [x] Speeding, night surcharge, points and reduced payment, arts. 142, 195, 126-bis, 202-203. `laws/it-penal-admin/it/cds/art142.stone`, `laws/it-penal-admin/it/cds/art126bis.stone`, `laws/it-penal-admin/it/cds/art202.stone`
- [x] University staffing and producer organization references to repealed provisions. `laws/it-penal-admin/it/dl97_2004/art5.stone`, `laws/it-penal-admin/it/l449_1997/art51.stone`, `laws/it-penal-admin/it/dlgs99_2004/art6.stone`, `laws/it-penal-admin/it/dlgs228_2001/art27.stone`
- [x] Tax refund limits and stale references. `laws/it-penal-admin/it/l449_1997/art24.stone`, `laws/it-penal-admin/it/dlgs241_1997/art25.stone`, `laws/it-penal-admin/it/l388_2000/art34.stone`
- [x] Digital copies, D.Lgs. 82/2005 art. 22. `laws/it-penal-admin/it/dlgs82_2005/art22.stone`
- [x] Missing paragraph and impossible date, diagnostic fixtures only. `laws/it-penal-admin/.compile-errors/dlgs235_2010_art57.stone`, `laws/it-penal-admin/.compile-errors/dpcm231_2011_art1.stone`
- [x] M CdS arts. 200-201, 203, 204-bis and D.Lgs. 150/2011 art. 7. Compare service, payment and appeal deadlines for domestic and foreign residents. Test incompatible remedies. `std/law/it/cds/art203.stone`
- [ ] M CdS art. 126-bis cc. 2, 4-6. Update points after two violations and a clean period. Check driver identification and whether recovery precedes revision.
- [x] M CdS arts. 186 cc. 2, 2-bis, 2-sexies and 186-bis. Compare sanctions by driver category and blood alcohol band. Check equality at each cutoff and accident enhancements. `std/law/it/cds/art186.stone`
- [x] S L. 689/1981 arts. 14, 16, 28. Compare ordinary administrative fines with the traffic discount. Test which reduced amount wins and when collection expires. `std/law/it/l689_1981/art14.stone`, `std/law/it/l689_1981/art22.stone`, `std/law/it/dlgs150_2011/art34.stone`
- [x] M L. 241/1990 arts. 2, 10-bis, 20. Compute the decision date for one permit. Check when silence grants approval and when the exception prevents it. `std/law/it/l241_1990/art20.stone`
- [ ] M D.Lgs. 82/2005 arts. 20, 22, 23, 23-bis. Compare an original, scan and printed copy. Check which certifications survive a challenge to conformity.
