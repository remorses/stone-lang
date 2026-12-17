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
- **Draft bill (`laws/it-bilancio-2027/`)**: isolated in its own module root. Imports enacted types, constants, and unamended functions directly from `std.law.it.*`, and routes all **125 `@amends(...)` declarations** through local draft-overlay modules in `laws/it-bilancio-2027/vigente/` (generated from `std/law/it/`). This keeps `stone check std --root .` 100% free of draft leakage while preserving enacted-vs-draft side-by-side comparability.

## Running Tests and Z3 Checks

```bash
./target/debug/stone test laws/it-bilancio-2027/*/*.stone --root laws/it-bilancio-2027
./target/debug/stone check laws/it-bilancio-2027 --root laws/it-bilancio-2027
```

## Coverage

Full provision-by-provision mapping of all **157 articles** (including explicit stralcio models for Arts. 69 c. 8, 105, and 115) and all **11 annexes & budget tables** (Allegati 1–7, Tabella A, Tabella B, Quadro A Competenza, Quadro B Cassa): see [COVERAGE.md](COVERAGE.md).

## Key Verified Drafting Defects, Asymmetries & Z3-Witnessed Findings

Every item below was verified directly against the raw official A.C. 3174-bis text, Tomo I PDF, and Normattiva prior-law XMLs (including an independent audit that disproved a false alarm on Art. 72 c. 1):

- **Allegato 3 (Art. 69 c. 4, PDF p. 255)**: 21 regional ceilings for `dirigenti medici` sum to €213,000,000 exact, while `personale sanitario comparto` sums to **€86,999,999** — **€1 short** of the printed TOTALE and Art. 69 c. 4 cap of €87,000,000 (combined €299,999,999 vs €300,000,000).
- **Allegato 5 vs Allegato 6 (Art. 135 c. 1, PDF pp. 257–286)**: All 18 columns across Allegati 5–7 sum to their printed grand totals with €0 error, and 12 of 14 civil ministries match euro-for-euro between Allegato 5 (2027–2029 capital cuts: €4,698,668,023) and Allegato 6 (2030–2032 restorations: €4,517,333,578). Two ministries diverge (net **-€181,334,445**):
  - **MEF Missione 19.4** (*Coordinamento del sistema della giustizia tributaria*): Allegato 5 cuts €401,729 in 2027 (PDF p. 258), while Allegato 6 restores **€610,248** in 2030 (PDF p. 273) — an unexplained **+€208,519 over-restoration**.
  - **MIMIT Missione 1.3** (*Incentivazione del sistema produttivo*): cuts €181,542,964 (`di cui predeterminate per legge`, €67.18M / €57.18M / €57.18M) in Allegato 5 (PDF p. 259) and sets Allegato 6 to €0 (PDF p. 274) — permanent cut, not deferred.
- **Quadro B & Allegato 1 (Art. 1 c. 1, Art. 155)**:
  - Quadro B (PDF pp. 349–351) prints the stale header `"BILANCIO DI CASSA 2026 - 2028"` over 2027–2029 data rows; Allegato B/2 (PDF pp. 381–383) prints `"2027 - 2028"` and lowercase `"Sezione ll"`.
  - Allegato 1 rounds `saldo` and `ricorso` ceilings independently to millions: in Cassa 2028, `ricorso` binds **€1,143,082** before `saldo` at fixed debt redemptions.
- **Art. 50 cc. 1–2 (TFS)**:
  - **c. 1**: 2028–2029 delay cuts (6m/3m) cover both `limiti di età o di servizio`, but the 2030 0-month sentence covers only `limiti di età` — snapping `limiti di servizio` retirees back from 3 months (2029) to 9 months (2030).
  - **c. 2**: raises the €50k first-tranche threshold to €60k–€90k (2031–2034) only for `lettere a) e b)` of D.L. 78/2010 art. 12 c. 7, omitting `lettera c)` (`>= €100,000`), creating a **-€40,000** year-1 liquidity cliff in 2034 at €99,999 vs €100,000.
- **Art. 38 cc. 5 & 7 (Personalized license plates)**:
  - **c. 5 Z3 `conflict`**: assigns €10k/€5k to `"persone giuridiche, società e imprese"` and €1k/€500 to `"persone fisiche"` with no tie-breaker for sole proprietors (*imprese individuali*).
  - **c. 5 vs c. 7 calendar mismatch**: 60 days from 1 Jan 2027 (non-leap) is **2 March 2027** — one day *after* applications open on **1 March 2027**.
- **Art. 19 c. 3 vs Art. 21 + Allegato 2 (Energy sector ATECO `19.2`)**: Art. 19 c. 3 cites D.L. 21/2026 Tabella 1 (7 codes including `19.2`, oil refining), whereas Allegato 2 lists only 6 codes and omits `19.2` — subjecting refiners to the 3-year advertising deferral while leaving them outside Art. 21's +5 pp/+3 pp IRAP hike.
- **Art. 83 cc. 1 & 3 (Non-energy-intensive SME electricity aid)**: Appropriates **€1,000M in 2027**, yet c. 1 defines the 50% annual consumption cap exclusively over `"gli anni 2028, 2029 e 2030"`, omitting 2027.
- **Art. 107 cc. 1 & 3 (University strategic projects)**: c. 3 repeals `L. 232/2016 art. 1 commi da 314 a 337` on 1 Jan 2028 — extinguishing `comma 314` (€271M/yr) on the exact date c. 1 redirects `comma 314` resources to FFO.
- **Art. 73 cc. 2–3 vs c. 6(a) (Medical-device payback)**: Includes 2019 in the 2019–2023 regional allocation of the €350M/yr State contribution, yet c. 6(a) requires suppliers to pay 2019 gross without netting the State contribution (unlike lett. b–e for 2020–2023).
- **Art. 44 c. 1 (art. 360-octies c. 2 — 1% youth substitute tax)**: Normalized prior-income formula literally divides by `prior_days` with no fallback for first-time workers (`prior_days == 0`), plus an all-or-nothing €28,000 cliff (>55,000% marginal rate).
- **Art. 43 c. 1 (art. 104 c. 14-bis)**: Unresolved Z3 `conflict` for working mothers under 36 (80% vs 40% extra hiring deduction with no precedence clause).
- **Art. 17 (art. 307-bis exit tax)**: Sums only *positive* asset differences (c. 3), so unrealized losses cannot offset unrealized gains (a net-zero-gain portfolio >= €800k pays positive exit tax), alongside sharp €800k and 6-of-10-year residency cliffs.
- **Art. 37 c. 1 (Superbonus 2023)**: Re-splitting the ordinary 4-year schedule's 2027 tranche (25%) into 10 installments yields 2.5% in 2027 — 4x less liquidity than the 10% under the D.L. 176/2022 10-year option.
- **Arts. 7 & 8 (Hospitality/tourism workers)**: Excluded from Art. 7 all year and uncovered by Art. 8 in Oct–Dec and on daytime shift allowances year-round.
- **Art. 3 c. 11 (Bollo auto large-family penalty)**: Claiming c. 10's €385.71 cap forfeits cc. 1–4 exemptions on all other household vehicles, leaving two-car families (two >= 75 kW cars) strictly worse off.
- **Art. 93 (Carabinieri ausiliari COM arts.)**: Convalescence sick-pay schedule (6m 100% / 3m 50%) mismatched against 4m ferma / 8m rafferma caps; 15-day resignation vs 16-day unmotivated proscioglimento competition-bar asymmetry; `952-ter`/`952-septies` injury-disposition gap (inherited from VFP COM arts. 955/959); and statutory percentage-rate step 74% (cadet, on VSP gross+IIS) vs 65% (ferma, on Carabiniere stipendio + fixed allowances, different reference bases).
- **Inherited/accelerated defects confirmed**: Art. 33 advances by 6 months (to 1 Jul 2027) the L. 199/2025 c. 119 cigarette rate crossover (> €600/1,000 = €12/pack pays *less* excise); Art. 113 c. 11 rolls forward the existing 1-year IRPEF/IRES (2026) vs IMU (2027) crater exemption lag; Art. 27 c. 1 closes the enacted L. 147/2013 15-day bingo fee gap for 2027–2029.
- **False alarm disproved (Art. 72 c. 1)**: L. 234/2021 c. 259 raised the Innovative Drugs Fund to €1,300M (three disjoint slices €300M + €100M + €900M under L. 207/2024 cc. 288–290), and L. 199/2025 c. 388 cut €140M proportionally on cc. 288 & 290 to €1,160M (€265M + €100M + €795M). Art. 72 c. 1's proportional cut (-€17.5M / -€52.5M) leaves `€247.5M + €100M + €742.5M + €70M = €1,160M` exact (proved by Z3).

Language/modeling limits encountered: [ISSUES.md](ISSUES.md).
