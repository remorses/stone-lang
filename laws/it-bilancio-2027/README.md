# it-bilancio-2027: Italian 2027 Draft Budget Bill (A.C. 3174-bis)

Executable Stone formalization of the **2027 Italian Budget Bill** (*Bilancio di previsione dello Stato per l'anno finanziario 2027 e bilancio pluriennale per il triennio 2027-2029*) and its operative enacted prior-law dependencies.

## Pinned Official Parliamentary Source

- **Bill**: **Atto Camera n. 3174-bis** (XIX Legislatura), initiative of the Government (MEF Giancarlo Giorgetti), originally presented as A.C. 3174 on **30 October 2026**.
- **Version & Date**: *Testo risultante dallo stralcio*, ordered by the President of the Chamber of Deputies under Art. 120 c. 2 Regolamento della Camera and communicated to the Assembly on **4 November 2026** (extracting Arts. 69 c. 8, 105, and 115 into C. 3174-ter, C. 3174-quater, and C. 3174-quinquies), plus **Errata corrige** (`leg.19.pdl.camera.3174-bis.19PDL0223480`), verified as the latest official parliamentary text as of **16 December 2026** (Camera Open Data page updated `16/12/2026 05:40:36`; *Fase Iter: In corso di esame in Commissione V Bilancio*, Assemblea scheduled from 18 December 2026).
- **Official URLs**:
  - Scheda PDL: [camera.it/leg19/126?leg=19&idDocumento=3174-bis](https://www.camera.it/leg19/126?leg=19&idDocumento=3174-bis)
  - Tomo I PDF (fide facente, 424 pp., Arts. 1–157, Allegati 1–7, Tabelle A & B, Quadri Generali Riassuntivi): `https://documenti.camera.it/apps/commonServices/getDocumento.ashx?sezione=lavori&tipoDoc=testo_pdl_pdf&idlegislatura=19&codice=leg.19.pdl.camera.3174-bis.19PDL0221760`
  - Tomo I Errata corrige: `https://documenti.camera.it/apps/commonServices/getDocumento.ashx?sezione=lavori&tipoDoc=testo_pdl_pdf&idlegislatura=19&codice=leg.19.pdl.camera.3174-bis.19PDL0223480`
  - Tomo II PDF (854 pp., Stati di previsione Tabelle 1–16): `https://documenti.camera.it/apps/commonServices/getDocumento.ashx?sezione=lavori&tipoDoc=testo_pdl_pdf&idlegislatura=19&codice=leg.19.pdl.camera.3174-bis.19PDL0221780`

## Architecture: Draft Isolation & Prior-Law Reuse

- **Enacted current/prior Italian law (`std/law/it/`)**: strictly enacted law in force prior to A.C. 3174-bis (verified against Normattiva Akoma Ntoso XML as of 16 December 2026 / 1 January 2027). Contains **zero** draft rules. Reuses existing `std/law/it/` modules and adds 22 enacted baseline modules covering D.Lgs. 117/2026 (Testo unico imposte sui redditi, in force 1 Jan 2027), D.Lgs. 33/2025, D.Lgs. 174/2024, D.Lgs. 446/1997 art. 16, D.Lgs. 504/1995, TULPS / gaming laws, L. 160/2019 plastic/sugar tax, D.P.R. 131/1986 & D.Lgs. 123/2025 prima casa/auto, D.Lgs. 148/2015, L. 232/2016 APE sociale, L. 448/1998 & TFS, D.Lgs. 151/2001 parental leave, L. 207/2024 & D.L. 62/2026 labor/family, D.Lgs. 165/2001 public employment, SSN/health laws, energy/ZES/Art Bonus/Buono scuola, D.Lgs. 66/2010 COM, and L. 196/2009 / D.Lgs. 68/2011 / D.L. 189/2016 local & public finance.
- **Draft bill (`laws/it-bilancio-2027/`)**: isolated in its own module root. Imports enacted types, constants, and unamended functions directly from `std.law.it.*`, and routes all **125 `@amends(...)` declarations** through local copies in `laws/it-bilancio-2027/vigente/` (one file per std module). This keeps `stone check std --root .` free of draft amendments.
- **`vigente/` stays in sync with std.** Each copy has the same rules, cites and quotes as the std function. It differs only in:
  - parameters that a bill `@amends` rule reads (a Stone amendment cannot add parameters; the function docstring names the bill article);
  - functions with no enacted provision that the bill amends (an `else` rule with no quote);
  - `@expect` lines for rules the bill overrides.
- **Tests** live in the `tests.stone` of each folder. Module-level `assert`s hold fixed totals only.

## Running Tests and Z3 Checks

```bash
./target/debug/stone test laws/it-bilancio-2027/*/*.stone --root laws/it-bilancio-2027
./target/debug/stone check laws/it-bilancio-2027 --root laws/it-bilancio-2027
```

## Coverage

Full provision-by-provision mapping of all **157 articles** (including explicit stralcio models for Arts. 69 c. 8, 105, and 115) and all **11 annexes & budget tables** (Allegati 1–7, Tabella A, Tabella B, Quadro A Competenza, Quadro B Cassa): see [COVERAGE.md](COVERAGE.md).

## Drafting defects found in the text

Each item was checked against the Tomo I PDF and the prior law on Normattiva. Each one has a `test` block in the `tests.stone` of its folder, or a checker finding accepted with `@expect`. Policy outcomes (income cliffs, liquidity, who is better off) are not listed: the text does not promise them.

- **Allegato 3 (Art. 69 c. 4, PDF p. 255)**: the 21 regional ceilings for `dirigenti medici` sum to €213,000,000, but `personale sanitario comparto` sums to **€86,999,999**, €1 short of the printed TOTALE and of the Art. 69 c. 4 cap of €87,000,000.
- **Allegato 5 vs Allegato 6 (Art. 135 c. 1, PDF pp. 257–286)**: all 18 columns of Allegati 5–7 sum to their printed totals, and 12 of 14 ministries match euro for euro between the 2027–2029 cuts and the 2030–2032 restorations. Two do not:
  - **MEF Missione 19.4**: Allegato 5 cuts €401,729 in 2027 (PDF p. 258), Allegato 6 restores **€610,248** in 2030 (PDF p. 273).
  - **MIMIT Missione 1.3**: Allegato 5 cuts €181,542,964 (PDF p. 259), Allegato 6 restores €0 (PDF p. 274).
- **Quadro B and Allegato 1 (Art. 1 c. 1, Art. 155)**:
  - Quadro B (PDF pp. 349–351) prints the header `"BILANCIO DI CASSA 2026 - 2028"` over 2027–2029 rows; Allegato B/2 (PDF pp. 381–383) prints `"2027 - 2028"`.
  - Allegato 1 rounds the `saldo` and `ricorso` ceilings to millions separately: in Cassa 2028 the `ricorso` ceiling binds **€1,143,082** before the `saldo` ceiling at fixed debt redemptions.
- **Art. 50 cc. 1–2 (TFS)**:
  - **c. 1**: the 2028 and 2029 sentences cover `"limiti di età o di servizio"`, the 2030 sentence only `"limiti di età"`.
  - **c. 2**: the higher first-tranche thresholds (2031–2034) apply only to `"lettere a) e b)"` of D.L. 78/2010 art. 12 c. 7, and omit lettera c).
- **Art. 38 cc. 5 and 7 (personalized plates)**:
  - **c. 5 `conflict`**: €10k/€5k for `"persone giuridiche, società e imprese"` and €1k/€500 for `"persone fisiche"`, with no rule for a sole proprietor (*impresa individuale*), who is both.
  - **c. 5 vs c. 7**: requests open on 1 March 2027; the c. 7 rules are due 60 days from 1 January 2027, on 2 March 2027.
- **Art. 19 c. 3 vs Art. 21 and Allegato 2 (ATECO `19.2`)**: Art. 19 c. 3 cites D.L. 21/2026 Tabella 1, which lists 7 codes including `19.2` (oil refining); Allegato 2 lists 6 and omits `19.2`.
- **Art. 83 cc. 1 and 3**: c. 3 funds **€1,000M in 2027**, but c. 1 defines the consumption cap only for `"gli anni 2028, 2029 e 2030"`.
- **Art. 107 cc. 1 and 3**: c. 3 repeals `L. 232/2016 art. 1 commi da 314 a 337` from 1 January 2028, the date from which c. 1 redirects `comma 314` resources to the FFO.
- **Art. 73 cc. 2–3 vs c. 6 lett. a)**: 2019 is in the 2019–2023 allocation of the €350M State contribution, but c. 6 lett. a) makes suppliers pay 2019 without netting it (lett. b–e net it for 2020–2023).
- **Art. 44 c. 1 (art. 360-octies c. 2)**: the prior-income formula divides by the prior days worked, with no rule for a first job (0 days).
- **Art. 43 c. 1 (art. 104 c. 14-bis) `conflict`**: a working mother under 36 gets 80% and 40% extra hiring deduction, with no precedence clause.
- **Arts. 7 and 8 (tourism workers)**: excluded from Art. 7, and Art. 8 covers night work only until September. The gap may be deliberate.
- **Art. 93 (Carabinieri ausiliari, COM arts. 952-ter to 952-septies)**: the injury disposition has a `gap` (inherited from the VFP arts. 955/959); the convalescence pay steps (6 months full pay, 3 months half pay) do not line up with the 4-month ferma and 8-month rafferma.
- **Inherited gaps**: Art. 113 c. 11 keeps the one-year lag between the IRPEF/IRES (2026) and IMU (2027) crater exemptions; Art. 27 c. 1 closes the L. 147/2013 bingo fee gap at exactly 15 days for 2027–2029.
- **False alarm (Art. 72 c. 1)**: the Innovative Drugs Fund is €1,160M after L. 199/2025 c. 388 (€265M + €100M + €795M). Art. 72 c. 1's proportional cut leaves `€247.5M + €100M + €742.5M + €70M = €1,160M` exact (proved).

Language/modeling limits encountered: [ISSUES.md](ISSUES.md).
