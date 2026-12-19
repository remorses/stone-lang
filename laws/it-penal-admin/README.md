# it-penal-admin: speeding fines, fraud sentences, broken references

Italian laws in Stone: speeding sanctions of the Codice della strada, the penalty frame for fraud (truffa) with the balancing of circumstances, and five errors certified by [DVNS Law](https://github.com/dg996/dvns-law) encoded so that `stone check` finds them.

```bash
cd laws/it-penal-admin                       # the module root
stone run it/cp/art640.stone frame --input it/cp/art640.elderly-state.json --trace
stone check it/cp/art649bis.stone
```

Every `.stone` under this folder is loaded on each run. `.compile-errors/` is hidden on purpose (the loader skips dot folders): its files do not compile, and one broken module stops the whole root (ISSUES.md, issue 3).

## Sources

All texts read on **2026-12-13** from Normattiva (`!vig=2026-12-08`, plus older versions where noted). Each module docstring names the version used. Brocardi was not needed. Uncertain points are marked in the docstrings:

- art. 63 c. 4 c.p. "il giudice può aumentarla": read as up to one third (art. 64).
- art. 66 and 67 c.p.: the base of "il triplo del massimo" and of "un quarto".
- art. 126-bis Tabella: the three years for new drivers end on the anniversary, included.
- art. 142 c. 6-ter: "più favorevoli" compared on the minimum.
- conversion of non-sanction lire amounts: Reg. (CE) 1103/97 rounding to the cent, from memory.

## Coverage

| Module | Law | Shows |
| --- | --- | --- |
| `it/cp/pene.stone` | c.p. art. 63-67, 69; lire to euro (L. 603/1961, L. 689/1981, D.Lgs. 213/1998) | cascade of increases by recursion, caps, art. 69 balancing |
| `it/cp/art640.stone` | c.p. art. 640 with 61, 62, 62-bis, 63 c. 3-4, 99 | special frames, most serious circumstance, recidiva, prevalence ban |
| `it/cp/art649bis.stone` | c.p. art. 649-bis | a reference shifted by a renumbering: **dead rule** |
| `it/cds/art142.stone` | CdS art. 142 c. 6-ter to 12, art. 195 c. 2-bis, reg. art. 345 | excess bands, night +1/3, heavy vehicles x2, suspensions, c. 6-ter |
| `it/cds/art202.stone` | CdS art. 202 c. 1, 203 c. 3 | -30% within 5 days, half the maximum after 60 days |
| `it/cds/art126bis.stone` | CdS art. 126-bis and Tabella | points, new drivers x2, cap of 15 |
| `it/dlgs241_1997/art25.stone`, `it/l449_1997/art24.stone`, `it/l388_2000/art34.stone` | DVNS E00908 | the sunset as a precondition, the repeal as `@in_force`: **precondition** and **repealed-reference** findings |
| `it/l449_1997/art51.stone`, `it/dl97_2004/art5.stone` | DVNS E00026 | a citing law whose effects end in 2008: no finding (DVNS false positive in time) |
| `it/dlgs228_2001/art27.stone`, `it/dlgs99_2004/art6.stone` | DVNS E00038 | amendment of a suppressed article: **spent-amendment** warning |
| `it/dlgs82_2005/art22.stone`, `.compile-errors/dlgs235_2010_art57.stone` | DVNS E00564 | reference to a comma that never existed: **name** error |
| `.compile-errors/dpcm231_2011_art1.stone` | DVNS D004 | "decreto-legge 31 giugno 2005": **invalid date** error |

## Runs (the judge)

The 60 runs are quoted `test` blocks in the `tests.stone` of each folder, all passing; the named properties sit in the same files. Money in euro, months of reclusione. Values are exact: thirds print as fractions (`6196/3` is EUR 2.065,33...; ISSUES.md, issue 2).

### Fraud (art. 640)

| Case `art640.*` | `frame` | Why |
| --- | --- | --- |
| `simple` | 6-36 months, EUR 51-1.032 | 640 c. 1; lire 500 x 40 x 5 / 1936,27 = 51,6 -> 51 |
| `online-equivalent` | 6-36, 51-1.032 | 2-ter + art. 61 + 62-bis, judged equivalent: 69 c. 3 |
| `online-aggravating` | 12-80, 309-6196/3 | same facts, aggravating prevail: c. 2 frame, then 61 up to 1/3 |
| `repaid` | 1.5-36, 12.75-1.032 | 3 art. 62 + 62-bis = 4 attenuants: (2/3)^4 < 1/4, art. 67 floor 6/4 |
| `elderly-state` | 24-96, 700-4.000 | c. 2 n. 1 and c. 3: two special circumstances, 63 c. 4: c. 3 frame + 1/3 |
| `recidivist` | 9-54, 76.5-1.548 | recidiva reiterata 99 c. 4: +1/2 |
| `recidivist-online` | 12-80, 309-6196/3 | simple recidiva next to 2-ter counts under 63 c. 4 (Corte cost. 2025) |
| `recidivist-banned` | error `invariant` | 69 c. 4: no prevalence of attenuants for recidiva reiterata (a `Fraud` cannot hold that judgment) |

`ex_officio`: `online-equivalent` false (2-ter stays on complaint), `elderly-state` true, `incapable-victim` false (see art. 649-bis below).

### Speeding (art. 142, 202, 126-bis)

```
measured 160, limit 130        reduction max(5% x 160, 5) = 8      excess 22    -> c. 8
fine                           EUR 173-694; at 23:30 x 4/3 = 692/3-2776/3
paid in 5 days                 173 x 70% = 121.10        (night: 692/3 x 70% = 2422/15 = 161.47 in practice)
paid in 30 days                173                       after 60 days: 694 / 2 = 347
```

| Case | Result |
| --- | --- |
| `edge-10`: 65 in a 50 zone | excess 10: c. 7 ("non oltre 10") |
| `edge-10-1`: 65.1 | excess 10.1: c. 8 |
| `within-tolerance`: 55 | no violation; `fine` is an `assume` error |
| `urban-repeat` | EUR 220-880, suspension 15-30 days, no 30% reduction |
| `heavy-c9`: truck, 135 in an 80 zone | excess 48.25: c. 9 doubled: EUR 1.086-4.340, 2-6 months |
| `c9bis-repeat` | revocation; pays 845 (no reduction, see below) |
| `two-in-an-hour`: c. 8 + c. 9 | sum 716 < 543 x 4/3 = 724: separate fines |
| `three-in-an-hour`: c. 8 + c. 8 + c. 9 | 889 > 724: c. 6-ter, EUR 724-8680/3 |
| `before-2024-reform` | `invariant` error: `Speeding` holds only violations under the text in force since 14-12-2024 |
| points: c. 8 / c. 7 / new driver 9-bis / anniversary / day after | 3 / 0 / 20 / 20 / 10 |
| `together`: 6+6+8 / 6+12 with suspension | 15 (c. 1-bis) / 18 |

### DVNS cases

| Run | Result |
| --- | --- |
| `art24.refund_allowed` at 2001-03-01, credits of 2000, EUR 200.000 / 300.000 | true / false (limit lire 500 milioni = EUR 258.228,45) |
| `art24.refund_allowed` at 2016-05-10, credits of 2015 | `assume` error: art. 25 c. 2 ends "fino all'anno 2000" |
| `art24.refund_allowed` at 2027-02-01, credits of 2000 | `repealed` error: art. 25 is repealed from 1-1-2027 |
| `art34.limit` at 2016-05-10 / 2027-02-01 | EUR 700.000 for 2015 / `repealed` error (art. 34 repealed 1-1-2027 too) |
| `art5.within_limit_2004` (D.L. 97/2004) at the end of the year | 95M - 3M - 12M + 2/3 x 12M = 88M <= 90% x 100M: true; 2008 case false; accounts of 2012 an `invariant` error; in 2009 a `repealed` error |
| `art51.within_limit` at the end of 2011 / 2012 | true / `repealed` error (c. 4 repealed from 18-5-2012) |
| `art27.recognisable` in 2004 (annex 200 halved to 100, 120 members) | true; 90 members false; 50% of regional volume true (c. 2); in 2003 and 2026 `repealed` errors |

## Checks (the drafter)

Every finding has an `@expect` with its reason in the code; `stone check` fails on any other. `stone check .`: 208 queries, 199 proved, 5 failed, 4 unknown (4 aggregate preconditions in `art142.combined`), 9 expected, 0 unexpected, and the `spent-amendment` warning of E00038.

### References and interpretation

**1. Art. 649-bis c.p. points to the wrong paragraph since 12-4-2025.** It covers "fatti perseguibili a querela preveduti dagli articoli 640, terzo comma". In 2022 that paragraph was the querela clause. D.L. 48/2025 inserted a new c. 3 (art. 61 n. 5) and every c. 3 fact is prosecuted ex officio (c. 4). `stone check it/cp/art640.stone it/cp/art649bis.stone it/cp/tests.stone` (both findings are accepted with `@expect`):

```
expected dead-rule in `ex_officio` (it/cp/art649bis.stone:30): Art. 649-bis cites "640, terzo comma"; since D.L. 48/2025 that is not the querela clause, which is now c. 4 and makes every c. 3 fact ex officio.
  why: its condition is never true where the group is reached
expected check-failed in `incapable_victim_ex_officio` (it/cp/tests.stone:238): Since D.L. 48/2025 the cited c. 3 is no longer the querela clause, so by the letter a fraud against an incapable victim stays on complaint.
  witness: f = Fraud(state_victim=False, imaginary_danger=False, remote=False, minorata_difesa=False, common_aggravating=0, mitigating=0, generic=False, recidivism=NONE, judgment=AGGRAVATING_PREVAIL, victim_incapable=True)
48 queries: 46 proved, 2 failed, 0 unknown; 2 expected, 0 unexpected
```

A plain fraud against a person incapable by age or illness is now, by the letter, prosecuted only on complaint. Not in DVNS (a renumbering, not a repeal). Before 2025 the same article also made the 2-ter remote fraud ex officio (a special circumstance), against the exception for 2-ter written into art. 640 in 2024.

**2. Art. 202 CdS: revocation is not suspension.** The 30% reduction is excluded for violations "per cui è prevista [...] la sospensione della patente". For a repeat 9-bis offender art. 142 c. 12 gives the revocation instead. The amount can depend on whether the exclusion concerns the sanction applied or the violation. `amount_due` uses the reading on the violation (9-bis provides a suspension); on the sanction applied, the repeat offender would pay 30% less.

**3. DVNS E00908 is broken since 2001, not 2027.** Art. 24 c. 24 L. 449/1997 refers to the limit of art. 25 c. 2 D.Lgs. 241/1997, which holds "fino all'anno 2000". Witness `year=2001`. From 1-1-2027 the cited article is repealed as well (`repealed-reference`, the DVNS finding, witness `today() = 2028-02-29`). The successor (art. 34 L. 388/2000) never amended the reference, and is itself repealed on 1-1-2027.

**4. DVNS E00026 is harmless in time.** D.L. 97/2004 art. 5 applied to 2004-2008 only (four extensions); the limit it cites was repealed in 2012. With both windows encoded as `@in_force`, the checker analyzes art. 5 only before 2009 and finds no `repealed-reference`. A text scan cannot tell this from a live broken reference.

**5. DVNS E00038: a spent amendment.** D.Lgs. 99/2004 art. 6 c. 12 halves the annex of art. 27 D.Lgs. 228/2001 and is still in force; art. 27 was suppressed from 30-6-2005. The type checker warns:

```
[spent-amendment] Warning: amendment `comma_12` is in force from 2005-06-30, when `minimum_members` is not
```

**6. Amendment in force from day one: the original rule is void.** `art27.minimum_members`: D.Lgs. 99/2004 rewrote art. 27 c. 1 (c. 13) and halved the annex (c. 12) on the same day, so in the encoded version "27 c. 1" alone never applies. Correct for this version; it also shows that `@amends` encodes a consolidated text as overrides.

Minor: D.L. 35/2013 art. 9 c. 2 calls the limit of art. 34 L. 388/2000 "516.000 euro"; it is lire 1 miliardo = EUR 516.456,90.

### Proved properties

The properties live in the `tests.stone` of each folder.

| Law | Proved |
| --- | --- |
| `pene.stone` | art. 66 binds from the 4th aggravating, art. 67 from the 4th attenuant |
| `art640.stone` | frame ordered; recidiva reiterata never under 6 months (69 c. 4); aggravating prevalence never lighter than equivalence; never under 1.5 months |
| `art142.stone` | a faster violation never costs less; half the maximum is at least the minimum |
| `art202.stone` | paying earlier never costs more |
| `art126bis.stone` | one violation never takes more than 20 points; no points for c. 7 |
| `art34.stone` | the limit never fell below the 2001 amount while in force |

### Domains and preconditions

Record domains are class invariants: `stone run` rejects facts that break them, `stone check` assumes them for every value.

| Where | Domain | Why |
| --- | --- | --- |
| `Speeding` | on 14-12-2024 or later, limit 5-150 km/h, speed 0-500, a minute of the day | text version encoded; c. 1: 150 km/h maximum |
| `Fraud` | at most 6 common circumstances of each kind; a lawful art. 69 judgment | the checker unrolls recursion 8 deep (issue 5); art. 69 c. 4 |
| `Deduction` | points ≥ 0 | the Tabella only deducts |
| `Refund`, `University` | credits and accounts from 1998 | art. 25 c. 1 D.Lgs. 241/1997; L. 449/1997 |
| `Accounts` | years 2004-2008 | D.L. 97/2004 art. 5 and its four extensions |
| `compensation_limit` (precondition) | years 1998-2000 | "fino all'anno 2000": part of the text, not a repeal |
| repeals and suppressions | `@in_force(until=...)` | Normattiva versions |

## Compile-error cases

```
$ stone check .compile-errors/dlgs235_2010_art57.stone
[name] Error: module `it.dlgs82_2005.art22` has no `decree_comma_3_ter`
$ stone check .compile-errors/dpcm231_2011_art1.stone
[type] Error: invalid date 2005-06-31
```
