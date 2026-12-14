# Italian tax and social law findings

Of 19 original Stone findings, **14 confirmed, 2 corrected, 3 withdrawn**. The corrections concern the scope of the €440 reduction and the municipal surcharge threshold. The withdrawals concern two negative credits and the zero-income child credit. We checked the Italian texts on 14 December 2026.

```sh
stone check \
  std/law/it/tuir/art11.stone std/law/it/tuir/art12.stone std/law/it/tuir/art13.stone \
  std/law/it/tuir/art15.stone std/law/it/tuir/art16ter.stone std/law/it/tuir/art51.stone \
  std/law/it/dlgs446_1997/art49.stone std/law/it/l207_2024/art1.stone \
  std/law/it/l199_2025/art1.stone std/law/it/dlgs360_1998/art1.stone
# 212 queries: 196 proved, 16 failed, 0 unknown; 16 expected, 0 unexpected

stone test --root examples examples/it/tuir/tests.stone examples/it/l207_2024/tests.stone \
  examples/it/dlgs360_1998/tests.stone
# 29 passed, 0 failed
```

The examples use the **2025 and 2026 tax years**. A cliff means a small increase in income can cost more than the increase. It does not show that Parliament made a mistake. Amounts are before return rounding except in the municipal examples. A change in taxable pay is not the tax due.

[Art. 376 c. 1(e)](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:2026-06-19;117:1~art376!vig=2026-12-14) of the annex to D.Lgs. 117/2026 repeals TUIR arts. 1 to 191 from [1 January 2027, art. 377](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:2026-06-19;117:1~art377!vig=2026-12-14). The replacement provisions below are not the rules for the 2026 tax year.

## TUIR art. 15 prints 22%. The applicable rate is 19%.

**Confirmed textual mismatch.** [Art. 15 c. 1](https://www.normattiva.it/uri-res/N2Ls?urn:nir:presidente.repubblica:decreto:1986-12-22;917!vig=2026-12-14~art15) opens with “Dall'imposta lorda si detrae un importo pari al 22 per cento”. The [1998 art. 13-bis](https://www.normattiva.it/uri-res/N2Ls?urn:nir:presidente.repubblica:decreto:1986-12-22;917!vig=1998-01-01~art13bis) and [2004 art. 15](https://www.normattiva.it/uri-res/N2Ls?urn:nir:presidente.repubblica:decreto:1986-12-22;917!vig=2004-01-01~art15) say the same.

[D.Lgs. 446/1997 art. 49 cc. 1 and 2](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:1997-12-15;446!vig=2026-12-14~art49) sets **19%** separately, starting with the tax period that included 1 January 1998. It does not replace the words in the TUIR. The `dead-rule` result follows from encoding that priority explicitly. Taxpayers cannot choose 22%.

```text
expected dead-rule in `rate` (std/law/it/tuir/art15.stone:34): Art. 15 c. 1 prints 22%. D.Lgs. 446/1997 art. 49 sets 19% separately for qualifying expenses from 1998. The 2027 text prints 19% (art. 14 c. 1).
  why: rule "D.Lgs. 446/1997, art. 49, c. 1" beats it whenever it applies

$ stone run std/law/it/tuir/art15.stone rate --trace
"19%"
std.law.it.tuir.art15.rate() = 19%
  applicable: "15.1", "D.Lgs. 446/1997, art. 49, c. 1"
  by "D.Lgs. 446/1997, art. 49, c. 1": "Ai fini delle imposte sui redditi, la percentuale degli oneri sostenuti ammessa in detrazione dall'imposta lorda, è fissata al 19 per cento, a condizione che gli oneri stessi non siano deducibili nella determinazione dei singoli redditi che concorrono a formare il reddito complessivo."
```

For medical expenses under c. 1(c), the [Agenzia's 730/2026 instructions, E1](https://www.agenziaentrate.gov.it/portale/730-2026/modello-e-istruzioni) apply 19% above €129.11. The statute still says “lire 250 mila”. [New art. 14 c. 1 and letter d](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:2026-06-19;117:1~art14!vig=2026-12-14) prints both 19% and €129.11.

## TUIR art. 16-ter: €1 more income can cost €1,224 in renovation credits

**Confirmed cliffs.** [L. 207/2024 art. 1 c. 10](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:2024-12-30;207!vig=2026-12-14~art1) introduced [art. 16-ter cc. 1 to 5](https://www.normattiva.it/uri-res/N2Ls?urn:nir:presidente.repubblica:decreto:1986-12-22;917!vig=2026-12-14~art16ter). Above €75,000 the annual expense cap is €14,000 times a household coefficient. Above €100,000 the base falls to €8,000. Reference income excludes the main home and its appurtenances. [New art. 18](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:2026-06-19;117:1~art18!vig=2026-12-14) keeps both steps.

Take €90,000 of eligible work paid in 2025 on one home and no other capped expenses. [Art. 16-bis c. 7](https://www.normattiva.it/uri-res/N2Ls?urn:nir:presidente.repubblica:decreto:1986-12-22;917!vig=2026-12-14~art16bis) spreads it over ten years. [D.L. 63/2013 art. 16 c. 1](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legge:2013-06-04;63!vig=2026-12-14~art16) sets the rates. The tests in `examples/it/tuir/tests.stone` give:

- Owner's main home, no children, 50%: at €75,000 the credit is €4,500. At €75,001 only €7,000 counts, so the credit is **€3,500**.
- Other home, one dependent child without a disability, 36%: at €100,000 all €9,000 fits under €9,800. At €100,001 only €5,600 counts. The credit falls from €3,240 to **€2,016**.

The solver found these separate examples:

```text
expected check-failed in `no_cliff_at_75000` (std/law/it/tuir/art16ter.stone:179): C. 1 starts the limit at €75,000 with no phase-in: the full base of €14,000 x coefficient applies from €75,000.01. A household with renovation instalments above the limit loses the excess at once.
  witness: a = Taxpayer(year=2025, income=€74,999.01, dependent_children=3, disabled_child=False, medical=€129.12, old_interest=€0, interest=€4,000, ordinary=€3,999.98, renovation=€6,005.32, renovation_rate=FIFTY), b = Taxpayer(year=2025, income=€75,000.01, dependent_children=3, disabled_child=False, medical=€129.12, old_interest=€0, interest=€4,000, ordinary=€3,999.98, renovation=€6,005.32, renovation_rate=FIFTY)
expected check-failed in `no_cliff_at_100000` (std/law/it/tuir/art16ter.stone:186): Above €100,000 the base drops from €14,000 to €8,000. With one dependent child and a €9,000 annual instalment at 36%, the credit falls by €1,224.
  witness: a = Taxpayer(year=2025, income=€99,999.01, dependent_children=0, disabled_child=False, medical=€0, old_interest=€0, interest=€0.02, ordinary=€0.01, renovation=€7,000.02, renovation_rate=FIFTY), b = Taxpayer(year=2025, income=€100,000.01, dependent_children=0, disabled_child=False, medical=€0, old_interest=€0, interest=€0.02, ordinary=€0.01, renovation=€7,000.02, renovation_rate=FIFTY)
```

## TUIR art. 16-ter c. 5-bis: up to €440 less credit at €200,001

**Confirmed cliff.** [L. 199/2025 art. 1 c. 4](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:2025-12-30;199!vig=2026-12-14~art1) reduces the combined credit for 19% expenses other than medical expenses, political donations and specified catastrophe insurance. This applies above €200,000 from 2026. New art. 18 c. 6 retains it.

The test uses €4,000 qualifying interest on a 2025 main-home purchase mortgage. It fits under the €4,000 cap for a household without children. Art. 15 c. 3-quater exempts this interest from the income taper. At €200,000 the credit is €760. At €200,001 it is **€320**. The model assumes no donations or catastrophe premiums, whose costs could compete for the same cap.

```text
expected check-failed in `no_cliff_at_200000` (std/law/it/tuir/art16ter.stone:193): C. 5-bis takes €440 at once from €200,000.01, with no phase-in. One more euro of income costs up to €440 of detraction.
  witness: a = Taxpayer(year=2026, income=€200,000, dependent_children=0, disabled_child=False, medical=€129.10, old_interest=€0, interest=€2,315.78, ordinary=€0.01, renovation=€1,684.22, renovation_rate=THIRTY_SIX), b = Taxpayer(year=2026, income=€200,001, dependent_children=0, disabled_child=False, medical=€129.10, old_interest=€0, interest=€2,315.78, ordinary=€0.01, renovation=€1,684.22, renovation_rate=THIRTY_SIX)
```

## The €440 reduction does not offset every taxpayer's rate cut

**Corrected: a policy comparison, not a contradiction.** [TUIR art. 11](https://www.normattiva.it/uri-res/N2Ls?urn:nir:presidente.repubblica:decreto:1986-12-22;917!vig=2026-12-14~art11) changed under L. 207/2024 art. 1 c. 2(a) and L. 199/2025 art. 1 c. 3. Cutting 35% to 33% on the €28,000 to €50,000 band saves €440 in gross tax at taxable income of €50,000 or more. Stone proves `saving_is_440_above_50000`.

The €200,000 test uses reference income, which can differ from taxable income. Take both as €250,000 and assume no listed expenses. The taxpayer retains all €440 because there is no credit to reduce. C. 4 does not require full recovery.

```text
expected check-failed in `rate_cut_taken_back` (std/law/it/tuir/art16ter.stone:209): L. 199/2025 art. 1 c. 3 cuts gross tax by €440 above €50,000 taxable income. C. 4 reduces only listed credits above €200,000 of reference income. With none, the taxpayer retains the cut.
  witness: t = Taxpayer(year=2026, income=€239,999.99, dependent_children=2, disabled_child=True, medical=€0, old_interest=€2,315.78, interest=€0, ordinary=€8,000.01, renovation=€1.99, renovation_rate=FIFTY)
```

## Withdrawn: two negative credits

- **Art. 15 c. 3-bis.** The ratio in [L. 160/2019 art. 1 c. 629](https://www.gazzettaufficiale.it/atto/serie_generale/caricaArticolo?art.versione=1&art.idGruppo=1&art.flagTipoArticolo=0&art.codiceRedazionale=19G00165&art.idArticolo=1&art.idSottoArticolo=1&art.idSottoArticolo1=10&art.dataPubblicazioneGazzetta=2019-12-30&art.progressivo=7&) becomes negative above €240,000. The 730/2026 instructions, quadro E section I, say “fino ad azzerarsi” at €240,000. The model now stops at zero.
- **Art. 16-ter c. 5-bis.** The object of the reduction is the credit “spettante in relazione ai seguenti oneri”. We read that as limited to the credit available. The law does not impose a new charge on someone with no such expenses. `reduction_never_negative` now passes. This is a reading of the statute, not a claim about a published 2027 filing instruction.

## L. 207/2024 c. 390: crossing the fringe benefit limit makes the whole amount taxable

**Taxable-income cliff (`check-failed`).** [Art. 51 c. 3 TUIR](https://www.normattiva.it/uri-res/N2Ls?urn:nir:presidente.repubblica:decreto:1986-12-22;917!vig=2026-12-14~art51) and [L. 207/2024 art. 1 cc. 390-391](https://www.gazzettaufficiale.it/atto/serie_generale/caricaArticolo?art.versione=1&art.idGruppo=1&art.flagTipoArticolo=0&art.codiceRedazionale=24G00229&art.idArticolo=1&art.idSottoArticolo=1&art.idSottoArticolo1=10&art.dataPubblicazioneGazzetta=2024-12-31&art.progressivo=4), `std/law/it/l207_2024/art1.stone`:

```text
expected check-failed in `one_euro_more_never_taxes_more_than_one_euro` (std/law/it/l207_2024/art1.stone:54): Above €1,000 or €2,000, the entire annual benefit enters taxable pay, not just the excess (art. 51 c. 3, c. 390 and circolare 4/E 2025, pp. 44-45). This measures taxable income, not tax due.
  witness: a = Fringe(year=2025, goods=€0, money=€2,000, children=True), b = Fringe(year=2025, goods=€0.01, money=€2,000, children=True)
```

The employee has €2,000 in qualifying reimbursements. One cent of goods makes **€2,000.01 taxable pay**. The annual total includes goods, services, household water, electricity and gas, and rent or mortgage interest on the main home. The separate relocation relief in cc. 386-389 works differently.

[Agenzia delle Entrate, circolare 4/E of 16 May 2025, pp. 43-46](https://www.agenziaentrate.gov.it/portale/documents/20143/8410823/Circolare+lavoro+dipendente+LB2025+DD+IRPEF+n.+4+del+16+maggio+2025.pdf/36979eaa-9fc5-a4ec-a7aa-136497c53f91?t=1747405979604) confirms the full inclusion and the separate child-income cliff below. Each eligible parent can claim the €2,000 limit by declaring the dependent child and tax ID to the employer. The ordinary child credit is not required. [New art. 53 c. 4](https://www.gazzettaufficiale.it/atto/serie_generale/caricaArticolo?art.versione=1&art.idGruppo=4&art.flagTipoArticolo=1&art.codiceRedazionale=26G00131&art.idArticolo=53&art.idSottoArticolo=1&art.idSottoArticolo1=10&art.dataPubblicazioneGazzetta=2026-07-03&art.progressivo=0) carries the €1,000 and €2,000 limits through 2027.

## TUIR art. 12 c. 2: a child's €1 raise can cost the parent €449.92

**Cliff (`check-failed`).** [Art. 12 c. 2](https://www.normattiva.it/uri-res/N2Ls?urn:nir:presidente.repubblica:decreto:1986-12-22;917!vig=2026-12-14~art12), `std/law/it/tuir/art12.stone`, `child_income_never_costs_parent_more_than_it_earns`, and `std/law/it/l207_2024/art1.stone`, `child_income_never_taxes_the_parent`:

```text
expected check-failed in `child_income_never_costs_parent_more_than_it_earns` (std/law/it/tuir/art12.stone:158): Above €4,000 through age 24 or €2,840.51 thereafter, c. 2 removes the entire annual credit. At €50,000 a parent entitled to the full share loses €449.92 before return rounding.
  witness: income = €50,000, age = 21, x = €3,999.01, y = €4,000.01
expected check-failed in `child_income_never_taxes_the_parent` (std/law/it/l207_2024/art1.stone:65): When the only declared dependent child exceeds €2,840.51 of annual income (€4,000 through age 24), the parent's limit falls to €1,000. Benefits above €1,000 through €2,000 become taxable in full, irrespective of the child tax credit (circolare 4/E 2025, pp. 43-45).
  witness: goods = €2,000, age = 25, x = €2,839.52, y = €2,840.52
```

[L. 296/2006 art. 1 c. 6(c)](https://www.gazzettaufficiale.it/atto/serie_generale/caricaArticolo?art.versione=1&art.idGruppo=0&art.flagTipoArticolo=0&art.codiceRedazionale=006G0318&art.idArticolo=1&art.idSottoArticolo=1&art.idSottoArticolo1=10&art.dataPubblicazioneGazzetta=2006-12-27&art.progressivo=1&) set the €2,840.51 limit. [L. 205/2017 art. 1 cc. 252-253](https://www.gazzettaufficiale.it/atto/serie_generale/caricaArticolo?art.versione=1&art.idGruppo=1&art.flagTipoArticolo=0&art.codiceRedazionale=17G00222&art.idArticolo=1&art.idSottoArticolo=1&art.idSottoArticolo1=10&art.dataPubblicazioneGazzetta=2017-12-29&art.progressivo=3&) raised it to €4,000 through age 24 from 2019. [L. 207/2024 art. 1 c. 11](https://www.gazzettaufficiale.it/atto/serie_generale/caricaArticolo?art.versione=1&art.idGruppo=1&art.flagTipoArticolo=0&art.codiceRedazionale=24G00229&art.idArticolo=1&art.idSottoArticolo=1&art.idSottoArticolo1=10&art.dataPubblicazioneGazzetta=2024-12-31&art.progressivo=1&) limits the ordinary credit to ages 21 through 29, with an exception for disability from age 30. [New art. 12 cc. 1-2](https://www.gazzettaufficiale.it/atto/serie_generale/caricaArticolo?art.versione=2&art.idGruppo=1&art.flagTipoArticolo=1&art.codiceRedazionale=26G00131&art.idArticolo=12&art.idSottoArticolo=1&art.idSottoArticolo1=10&art.dataPubblicazioneGazzetta=2026-07-03&art.progressivo=0&) keeps these limits.

For one 24-year-old earning €4,000, a parent with €50,000 of reference income and the full share gets €950 × 0.4736 = €449.92. At €4,001 the parent gets nothing. The same dependency test affects the art. 16-ter coefficient above €75,000, so that ceiling does not apply to this example. In the separate fringe benefit test, without the dependent child, €1,500 of benefits become €1,500 of taxable pay (`c. 390-391 €2,000 with children`).

## TUIR art. 12 c. 1 lett. b): a spouse bonus that goes up and down

**Cliffs (`check-failed`).** `std/law/it/tuir/art12.stone`, `spouse_never_falls_more_than_income`:

```text
expected check-failed in `spouse_never_falls_more_than_income` (std/law/it/tuir/art12.stone:142): Lett. b) adds €10, €20, €30, then €20 and €10 again between €29,000 and €35,200. Above €35,000, €35,100 and €35,200 one more euro of income costs €10 of detraction. The new Testo unico (art. 12 c. 1 lett. b)) keeps the same bands.
  witness: x = €35,200, y = €35,201
```

[L. 296/2006 art. 1 c. 6(c)](https://www.gazzettaufficiale.it/atto/serie_generale/caricaArticolo?art.versione=1&art.idGruppo=0&art.flagTipoArticolo=0&art.codiceRedazionale=006G0318&art.idArticolo=1&art.idSottoArticolo=1&art.idSottoArticolo1=10&art.dataPubblicazioneGazzetta=2006-12-27&art.progressivo=1&) introduced these bands. The [730/2026 liquidation instructions, Allegato C](https://www.agenziaentrate.gov.it/portale/web/guest/730-2026/specifiche-tecniche), §19.6, p. 330, use the same table as [new art. 12 c. 1(b)](https://www.gazzettaufficiale.it/atto/serie_generale/caricaArticolo?art.versione=2&art.idGruppo=1&art.flagTipoArticolo=1&art.codiceRedazionale=26G00131&art.idArticolo=12&art.idSottoArticolo=1&art.idSottoArticolo1=10&art.dataPubblicazioneGazzetta=2026-07-03&art.progressivo=0&). For a full year the credit falls from €720 at €35,000 to €710 at €35,001, then to €700 at €35,101 and €690 at €35,201.

## TUIR art. 13 cc. 1.1, 3-bis, 5-ter: fixed bonuses that stop at once

**Cliffs (`check-failed`).** [Art. 13](https://www.normattiva.it/uri-res/N2Ls?urn:nir:presidente.repubblica:decreto:1986-12-22;917!vig=2026-12-14~art13), `std/law/it/tuir/art13.stone`:

```text
expected check-failed in `pension_never_falls_more_than_income` (std/law/it/tuir/art13.stone:177): C. 3-bis adds €50 above €25,000 through €29,000. The full bonus expires above €29,000.
  witness: x = €28,999.01, y = €29,000.01
expected check-failed in `self_employed_never_falls_more_than_income` (std/law/it/tuir/art13.stone:184): C. 5-ter adds €50 above €11,000 through €17,000. The full bonus expires above €17,000.
  witness: x = €16,999.75, y = €17,000.75
expected check-failed in `employee_never_falls_more_than_income` (std/law/it/tuir/art13.stone:191): C. 1.1 adds €65 above €25,000 through €35,000. The full bonus expires above €35,000, in addition to the base taper.
  witness: x = €34,999.50, y = €35,000.50
```

[L. 234/2021 art. 1 c. 2(b)](https://www.gazzettaufficiale.it/atto/serie_generale/caricaArticolo?art.versione=1&art.idGruppo=1&art.flagTipoArticolo=0&art.codiceRedazionale=21G00256&art.idArticolo=1&art.idSottoArticolo=1&art.idSottoArticolo1=10&art.dataPubblicazioneGazzetta=2021-12-31&art.progressivo=1&) introduced all three bonuses. The 730/2026 instructions §§19.9.1, 19.9.2 and 19.9.4 apply the upper limits inclusively. [New art. 13 cc. 2, 4 and 7](https://www.gazzettaufficiale.it/atto/serie_generale/caricaArticolo?art.versione=1&art.idGruppo=1&art.flagTipoArticolo=1&art.codiceRedazionale=26G00131&art.idArticolo=13&art.idSottoArticolo=1&art.idSottoArticolo1=10&art.dataPubblicazioneGazzetta=2026-07-03&art.progressivo=0&) keeps them.

For a €1 raise at each limit, the full-year pension credit falls from €718.15 to €668.15 and the self-employment credit from €923.932 to €873.932. The employee credit falls from €1,367.238 to €1,302.047. The extra €0.191 loss comes from truncating the base ratio to four decimal places.

## TUIR art. 13 cc. 5, 5-bis, 6: references to commi repealed in 2013 and 2016

**Broken cross-references (`repealed-reference`).** `std/law/it/tuir/art13.stone`, `comma_5_references` and `comma_5_bis_references`:

```text
expected repealed-reference in `comma_5_references` (std/law/it/tuir/art13.stone:163): C. 5 still names cc. 2 and 4, absent since 2014 and 2017. New art. 13 c. 5 lists only 1 and 3.
  witness: today() = 2026-01-01
expected repealed-reference in `comma_5_bis_references` (std/law/it/tuir/art13.stone:170): C. 5-bis still names cc. 2 and 4. New art. 13 c. 6 lists only 1, 3 and 5.
  witness: today() = 2026-01-01
```

[L. 147/2013 art. 1 c. 127(c)](https://www.gazzettaufficiale.it/atto/serie_generale/caricaArticolo?art.versione=1&art.idGruppo=0&art.flagTipoArticolo=0&art.codiceRedazionale=13G00191&art.idArticolo=1&art.idSottoArticolo=1&art.idSottoArticolo1=10&art.dataPubblicazioneGazzetta=2013-12-27&art.progressivo=2&) repealed c. 2 on [1 January 2014](https://www.gazzettaufficiale.it/atto/serie_generale/caricaArticolo?art.versione=1&art.idGruppo=0&art.flagTipoArticolo=0&art.codiceRedazionale=13G00191&art.idArticolo=1&art.idSottoArticolo=1&art.idSottoArticolo1=10&art.dataPubblicazioneGazzetta=2013-12-27&art.progressivo=8&). [L. 232/2016 art. 1 c. 210](https://www.gazzettaufficiale.it/atto/serie_generale/caricaArticolo?art.versione=1&art.idGruppo=1&art.flagTipoArticolo=0&art.codiceRedazionale=16G00242&art.idArticolo=1&art.idSottoArticolo=1&art.idSottoArticolo1=10&art.dataPubblicazioneGazzetta=2016-12-21&art.progressivo=3&) replaced cc. 3 and 4 with a single c. 3 on [1 January 2017](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:2016-12-11;232~art19).

Neither amendment updated the lists in c. 5 or [c. 5-bis](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:2007-12-24;244~art1) (L. 244/2007 art. 1 c. 11). Both still name 2 and 4. Stone checks each list once. C. 6 also names 4, a manual observation. [New art. 13 cc. 5, 6 and 8](https://www.gazzettaufficiale.it/atto/serie_generale/caricaArticolo?art.versione=1&art.idGruppo=1&art.flagTipoArticolo=1&art.codiceRedazionale=26G00131&art.idArticolo=13&art.idSottoArticolo=1&art.idSottoArticolo1=10&art.dataPubblicazioneGazzetta=2026-07-03&art.progressivo=0&) drops the obsolete references. None changes the calculation in the 730 instructions.

## D.Lgs. 360/1998 art. 1: the municipal surcharge taxes every euro once it starts

**Two cliffs (`check-failed`), one corrected witness.** [D.Lgs. 360/1998 art. 1 cc. 3-bis, 4](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:1998-09-28;360!vig=2026-12-14~art1), `std/law/it/dlgs360_1998/art1.stone`:

```text
expected check-failed in `milan_threshold_has_no_cliff` (std/law/it/dlgs360_1998/art1.stone:68): D.L. 138/2011 art. 1 c. 11 requires the full base above the exemption. In Milan in 2025, crossing €23,000 activates 0.8% on all taxable income if net IRPEF is due.
  witness: euros = 23000
expected check-failed in `net_irpef_threshold_has_no_cliff` (std/law/it/dlgs360_1998/art1.stone:80): 730/2026 §19.24.1 requires more than €10 after credits, not merely positive IRPEF. In Reggio Calabria a full-year employee crosses from €10 to €11 at €8,546 and owes €68 on the whole base.
  witness: euros = 8545
```

**Local exemption.** [D.L. 138/2011 art. 1 c. 11](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legge:2011-08-13;138!vig=2026-12-14~art1) explicitly requires the full base above the limit. The [730/2026 liquidation instructions, Annex C §§19.24.1 and 19.24.6](https://www.agenziaentrate.gov.it/portale/730-2026/specifiche-tecniche) apply the rate to all of line 71. For 2025, [Milan](https://www1.finanze.gov.it/finanze2/dipartimentopolitichefiscali/fiscalitalocale/nuova_addcomirpef/risultato.htm?lista=1&r=2&pagina=sceltaregione.htm&pr=&cc=F205&anno=9999) charges €0 at €23,000 and **€184** at €23,001 (0.8%). [Rome](https://www1.finanze.gov.it/finanze2/dipartimentopolitichefiscali/fiscalitalocale/nuova_addcomirpef/risultato.htm?lista=1&r=2&pagina=sceltaregione.htm&pr=&cc=H501&anno=9999) charges €0 at €14,000 and **€126** at €14,001 (0.9%).

**Net IRPEF.** The original €8,500.01 witness was wrong for this return. Section 19.24.1 requires **more than €10** after the specified credits, before withholding. In [Reggio Calabria](https://www1.finanze.gov.it/finanze2/dipartimentopolitichefiscali/fiscalitalocale/nuova_addcomirpef/risultato.htm?lista=1&r=2&pagina=sceltaregione.htm&pr=&cc=H224&anno=9999) (0.8%, no exemption), a full-year employee with only wages goes from €8,545 to €8,546. At 23%, gross IRPEF rounds to €1,965 and €1,966. Subtract the €1,955 employee credit: €10 becomes €11, so the surcharge jumps from €0 to **€68**. These are whole-euro return amounts, not payroll withholding.

## Zero income is not a tax cliff

Art. 12 c. 4 and new art. 12 c. 5 deny the child credit when the ratio equals one. The 730/2026 instructions §19.7.1 set that ratio to zero. At €0 income there is no gross tax to reduce. The test keeps the statutory amounts (€0 at zero and €949.905 at €1 before the gross-tax cap). `child_falls_with_income` now checks the taper at positive incomes and passes.

## Checked and not defects

The first version of the models reported three more findings. Each came from a reading the official practice rejects; the modules now encode the practice and the checker reports nothing.

- **Art. 51 c. 3 against L. 207/2024 c. 390.** No competing €258.23 threshold. [Circolare 4/E, pp. 44-45](https://www.agenziaentrate.gov.it/portale/maggio-2025-circolari) applies the full-inclusion rule only above the replacement limit. In 2026, €500 of goods alone remain exempt.
- **Art. 16-ter: which expenses count toward the ceiling.** The [Agenzia's circular 6/E, §1](https://www.agenziaentrate.gov.it/portale/documents/20143/8410823/CIRCOLARE_RIORDINO_DETRAZIONI+n.+6+del+29+maggio+2025.pdf/41d27442-ed03-83bb-abd9-b2c236043a5b?t=1748529419605) lets the taxpayer choose. In `art16ter the expenses the taxpayer picks change the detraction`, prioritizing the renovation gives €2,880. Proportional allocation gives €2,535.56 rounded to cents.
- **Art. 13 "non cumulabile".** The [730/2026 instructions, Allegato C](https://www.agenziaentrate.gov.it/portale/web/guest/730-2026/specifiche-tecniche), line C5 and §§19.9.3-19.9.6, count overlapping work and pension days only once. Compare their combined credit with the other-income and alimony credits and take the largest. With full-year overlap at €20,000, the model takes €2,642.207 for employment, without adding the €1,214.801 pension credit.
