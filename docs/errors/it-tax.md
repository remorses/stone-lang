# Italian tax findings

**3 confirmed findings** in the text checked on 14 December 2026: one superseded rate and two lists that name repealed paragraphs.

```sh
stone check std/law/it/tuir/art13.stone std/law/it/tuir/art15.stone
```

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

## Review notes (not counted)

We withdrew the first three claims after checking the text and filing instructions.

- **Art. 15 c. 3-bis.** The ratio in [L. 160/2019 art. 1 c. 629](https://www.gazzettaufficiale.it/atto/serie_generale/caricaArticolo?art.versione=1&art.idGruppo=1&art.flagTipoArticolo=0&art.codiceRedazionale=19G00165&art.idArticolo=1&art.idSottoArticolo=1&art.idSottoArticolo1=10&art.dataPubblicazioneGazzetta=2019-12-30&art.progressivo=7&) becomes negative above €240,000. The 730/2026 instructions, quadro E section I, say “fino ad azzerarsi” at €240,000. The model now stops at zero.
- **Art. 16-ter c. 5-bis.** The object of the reduction is the credit “spettante in relazione ai seguenti oneri”. We read that as limited to the credit available. The law does not impose a new charge on someone with no such expenses. `reduction_never_negative` now passes. This is a reading of the statute, not a claim about a published 2027 filing instruction.
- **Art. 12 c. 4.** The current provision and new art. 12 c. 5 deny the child credit when the ratio equals one. The 730/2026 instructions §19.7.1 set that ratio to zero. At €0 income there is no gross tax to reduce. The test keeps the statutory amounts (€0 at zero and €949.905 at €1 before the gross-tax cap). `child_falls_with_income` now checks the taper at positive incomes and passes.
- **Art. 51 c. 3 against L. 207/2024 c. 390.** No competing €258.23 threshold. [Circolare 4/E, pp. 44-45](https://www.agenziaentrate.gov.it/portale/maggio-2025-circolari) applies the full-inclusion rule only above the replacement limit. In 2026, €500 of goods alone remain exempt.
- **Art. 16-ter: which expenses count toward the ceiling.** The [Agenzia's circular 6/E, §1](https://www.agenziaentrate.gov.it/portale/documents/20143/8410823/CIRCOLARE_RIORDINO_DETRAZIONI+n.+6+del+29+maggio+2025.pdf/41d27442-ed03-83bb-abd9-b2c236043a5b?t=1748529419605) lets the taxpayer choose. In `art16ter the expenses the taxpayer picks change the detraction`, prioritizing the renovation gives €2,880. Proportional allocation gives €2,535.56 rounded to cents.
- **Art. 13 "non cumulabile".** The [730/2026 instructions, Allegato C](https://www.agenziaentrate.gov.it/portale/web/guest/730-2026/specifiche-tecniche), line C5 and §§19.9.3-19.9.6, count overlapping work and pension days only once. Compare their combined credit with the other-income and alimony credits and take the largest. With full-year overlap at €20,000, the model takes €2,642.207 for employment, without adding the €1,214.801 pension credit.
