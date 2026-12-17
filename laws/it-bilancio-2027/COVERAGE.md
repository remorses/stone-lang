# A.C. 3174-bis Provision-by-Provision Coverage Matrix

Official source pinned: **Atto Camera n. 3174-bis** (XIX Legislatura), *Bilancio di previsione dello Stato per l'anno finanziario 2027 e bilancio pluriennale per il triennio 2027-2029* — *Testo risultante dallo stralcio comunicato all'Assemblea il 4 novembre 2026* (`19PDL0221760`, 424 pp. PDF) + *Errata corrige* (`19PDL0223480`), verified current as of **16 dicembre 2026**.

Every article (157/157, including explicit stralcio models for Arts. 69 c. 8, 105, and 115) and every annex, special fund table, and general budget summary table is backed by executable Stone functions, rule groups, module-level assertions, Z3 properties, and hand-verified `test` blocks — never comments or inventories alone.

## Summary Totals

- **Articles**: 157 / 157 (155 operative in A.C. 3174-bis + 2 full-article stralci Arts. 105 & 115 + 1 partial-comma stralcio Art. 69 c. 8 explicitly modeled)
- **Annexes & Budget Tables**: 11 / 11 (Allegati 1–7, Tabella A, Tabella B, Quadro A Competenza 2027–2029, Quadro B Cassa 2027–2029)
- **Draft Pack Modules**: 66 `.stone` files (34 draft law modules + 22 generated `vigente/` enacted-overlay modules + 10 test suites; 125 `@amends` applied locally inside `laws/it-bilancio-2027/`)
- **Enacted Prior-Law Stdlib Modules Added**: 22 new modules in `std/law/it/` (reusing existing `std/law/it/` modules; strictly enacted law as of 16 Dec 2026, zero draft rules)

## Annexes, Tables, and Budget Summaries

| Annex / Table | Official PDF Pages | Law Module | Test Suite | Status |
| --- | --- | --- | --- | --- |
| Allegato 1 (Art. 1 c. 1 — Risultati differenziali) | PDF p. 253 (printed p. 249) | `bilancio/quadro.stone` | `bilancio/tests.stone` | Executable + Z3 `test` |
| Allegato 2 (Art. 21 c. 1 — ATECO energia IRAP) | PDF p. 254 (printed p. 250) | `titolo2_imprese/finanza_banche_energia.stone` | `titolo2_imprese/tests.stone` | Executable + Z3 `test` |
| Allegato 3 (Art. 69 c. 4 — Prestazioni aggiuntive SSN, 21 regioni) | PDF p. 255 (printed p. 251) | `titolo4_5_pa_sanita/allegato3.stone` | `titolo4_5_pa_sanita/tests.stone` | Executable + Z3 `test` (-€1 comparto shortfall pinned) |
| Allegato 4 (Art. 86 c. 4 — Capitoli MIMIT / FCS, 2027–2031) | PDF p. 256 (printed p. 252) | `titolo6_energia_investimenti/allegato4.stone` | `titolo6_energia_investimenti/tests.stone` | Executable + Z3 `test` |
| Allegato 5 (Art. 135 c. 1 — Riduzioni c/capitale 2027–2029, 14 ministeri) | PDF pp. 257–271 (printed pp. 253–267) | `titolo11_12_enti_spesa/allegati_5_6_7.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable + exact euro reconciliation |
| Allegato 6 (Art. 135 c. 1 — Rifinanziamenti c/capitale 2030–2032, 14 ministeri) | PDF pp. 272–286 (printed pp. 268–282) | `titolo11_12_enti_spesa/allegati_5_6_7.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable + MEF/MIMIT asymmetry pinned |
| Allegato 7 (Art. 135 c. 2 — Riduzioni parte corrente 2027–2029, 14 ministeri) | PDF pp. 287–302 (printed pp. 283–298) | `titolo11_12_enti_spesa/allegati_5_6_7.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable + exact euro reconciliation |
| Tabella A (Art. 137 c. 3 — Fondo speciale parte corrente, 15 ministeri) | PDF p. 305 (printed p. 301) | `bilancio/tabelle_ab.stone` | `bilancio/tests.stone` | Executable + exact euro reconciliation |
| Tabella B (Art. 137 c. 3 — Fondo speciale c/capitale, 15 ministeri) | PDF p. 306 (printed p. 302) | `bilancio/tabelle_ab.stone` | `bilancio/tests.stone` | Executable + exact euro reconciliation |
| Quadro A (Art. 155 — Competenza 2027–2029, Sez. I/II + 15 ministeri) | PDF pp. 309–319 (printed pp. 305–315) | `bilancio/quadro.stone` | `bilancio/tests.stone` | Executable + exact euro reconciliation |
| Quadro B (Art. 155 — Cassa 2027–2029, Sez. I/II + 15 ministeri) | PDF pp. 349–359 (printed pp. 345–355) | `bilancio/quadro.stone` | `bilancio/tests.stone` | Executable + stale `2026-2028` header noted |

## Articles 1–157

| Art. | Rubrica | Law Module(s) | Test Suite | Status |
| --- | --- | --- | --- | --- |
| 1 | Risultati differenziali del bilancio dello Stato | `bilancio/quadro.stone`, `bilancio/stati_previsione.stone` | `bilancio/tests.stone` | Executable |
| 2 | Fondo di garanzia per i mutui per la prima casa | `titolo2_famiglie/casa_auto.stone` | `titolo2_famiglie/tests.stone` | Executable |
| 3 | Esenzione dalla tassa automobilistica e dalla tassa di circolazione per spe... | `titolo2_famiglie/casa_auto.stone` | `titolo2_famiglie/tests.stone` | Executable |
| 4 | Detrazioni per interventi di recupero del patrimonio edilizio e di efficien... | `titolo2_famiglie/detrazioni_edilizie.stone` | `titolo2_famiglie/tests.stone` | Executable |
| 5 | Modifiche al regime della «cedolare secca» | `titolo2_famiglie/lavoro_cedolare.stone` | `titolo2_famiglie/tests.stone` | Executable |
| 6 | Disposizioni in materia di imposta sostitutiva sugli incrementi retributivi... | `titolo2_famiglie/lavoro_cedolare.stone` | `titolo2_famiglie/tests.stone` | Executable |
| 7 | Disposizioni in materia di imposta sostitutiva sul trattamento accessorio d... | `titolo2_famiglie/lavoro_cedolare.stone` | `titolo2_famiglie/tests.stone` | Executable |
| 8 | Misure in favore dei lavoratori del settore turistico, ricettivo e termale | `titolo2_famiglie/lavoro_cedolare.stone` | `titolo2_famiglie/tests.stone` | Executable |
| 9 | Misure in materia di aliquote dell'imposta sul reddito delle persone fisich... | `titolo2_famiglie/irpef_forfetario.stone` | `titolo2_famiglie/tests.stone` | Executable |
| 10 | Regime fiscale dei dividendi corrisposti a lavoratori | `titolo2_famiglie/lavoro_cedolare.stone` | `titolo2_famiglie/tests.stone` | Executable |
| 11 | Misure in favore delle imprese del settore agricolo | `titolo2_imprese/agricoltura_cloud_beni.stone` | `titolo2_imprese/tests.stone` | Executable |
| 12 | Contributo, sotto forma di credito d'imposta, per canoni di abbonamento a s... | `titolo2_imprese/agricoltura_cloud_beni.stone` | `titolo2_imprese/tests.stone` | Executable |
| 13 | Riapertura dei termini per l'assegnazione agevolata, la trasformazione e l'... | `titolo2_imprese/agricoltura_cloud_beni.stone` | `titolo2_imprese/tests.stone` | Executable |
| 14 | Rivalutazione dei beni immobili d'impresa | `titolo2_imprese/agricoltura_cloud_beni.stone` | `titolo2_imprese/tests.stone` | Executable |
| 15 | Modifica delle aliquote dell'imposta sulle transazioni finanziarie | `titolo2_imprese/finanza_banche_energia.stone` | `titolo2_imprese/tests.stone` | Executable |
| 16 | Disciplina fiscale degli utili percepiti da enti non commerciali | `titolo2_imprese/finanza_banche_energia.stone` | `titolo2_imprese/tests.stone` | Executable |
| 17 | Imposizione in uscita dei soggetti che non esercitano imprese commerciali | `titolo2_imprese/finanza_banche_energia.stone` | `titolo2_imprese/tests.stone` | Executable |
| 18 | Incremento dell'addizionale IRES per il settore finanziario e modifiche all... | `titolo2_imprese/finanza_banche_energia.stone` | `titolo2_imprese/tests.stone` | Executable |
| 19 | Modifiche al regime delle deduzioni delle spese amministrative, di pubblici... | `titolo2_imprese/finanza_banche_energia.stone` | `titolo2_imprese/tests.stone` | Executable |
| 20 | Modifiche al regime della deduzione dei componenti negativi connessi alle a... | `titolo2_imprese/finanza_banche_energia.stone` | `titolo2_imprese/tests.stone` | Executable |
| 21 | Disposizioni in materia di aliquota IRAP per le imprese del comparto energe... | `titolo2_imprese/finanza_banche_energia.stone` | `titolo2_imprese/tests.stone` | Executable |
| 22 | Revisione del regime di deduzione dei costi per gli autoveicoli utilizzati ... | `titolo2_imprese/agricoltura_cloud_beni.stone` | `titolo2_imprese/tests.stone` | Executable |
| 23 | Disposizioni in materia di apparecchi da intrattenimento con vincita in den... | `titolo2_giochi_tabacchi/giochi.stone` | `titolo2_giochi_tabacchi/tests.stone` | Executable |
| 24 | Disposizioni in materia di apparecchi e congegni da intrattenimento senza v... | `titolo2_giochi_tabacchi/giochi.stone` | `titolo2_giochi_tabacchi/tests.stone` | Executable |
| 25 | Giochi senza vincita in denaro erogati come contenuto digitale su piattafor... | `titolo2_giochi_tabacchi/giochi.stone` | `titolo2_giochi_tabacchi/tests.stone` | Executable |
| 26 | Proroga delle concessioni di gioco pubblico | `titolo2_giochi_tabacchi/giochi.stone` | `titolo2_giochi_tabacchi/tests.stone` | Executable |
| 27 | Corrispettivo per la proroga delle concessioni per la raccolta del gioco de... | `titolo2_giochi_tabacchi/giochi.stone` | `titolo2_giochi_tabacchi/tests.stone` | Executable |
| 28 | Proroga della concessione delle lotterie a estrazione istantanea anche con ... | `titolo2_giochi_tabacchi/giochi.stone` | `titolo2_giochi_tabacchi/tests.stone` | Executable |
| 29 | Introduzione di una estrazione aggiuntiva del gioco del Lotto e del SuperEn... | `titolo2_giochi_tabacchi/giochi.stone` | `titolo2_giochi_tabacchi/tests.stone` | Executable |
| 30 | Abolizione del contributo di cui all'articolo 1, comma 126, della legge 30 ... | `titolo2_giochi_tabacchi/giochi.stone` | `titolo2_giochi_tabacchi/tests.stone` | Executable |
| 31 | Lotteria dei corrispettivi | `titolo2_giochi_tabacchi/giochi.stone` | `titolo2_giochi_tabacchi/tests.stone` | Executable |
| 32 | Definizione delle pendenze del versamento una tantum ai sensi dell'articolo... | `titolo2_giochi_tabacchi/giochi.stone` | `titolo2_giochi_tabacchi/tests.stone` | Executable |
| 33 | Disposizioni in materia di accisa sui tabacchi lavorati e di imposta di con... | `titolo2_giochi_tabacchi/tabacchi.stone` | `titolo2_giochi_tabacchi/tests.stone` | Executable |
| 34 | Riordino delle disposizioni concernenti le modalità di commercializzazione ... | `titolo2_giochi_tabacchi/tabacchi.stone` | `titolo2_giochi_tabacchi/tests.stone` | Executable |
| 35 | Ritenuta d'acconto nelle transazioni business to business | `titolo2_imprese/versamenti_accise.stone` | `titolo2_imprese/tests.stone` | Executable |
| 36 | Misure di contrasto delle indebite compensazioni | `titolo2_imprese/versamenti_accise.stone` | `titolo2_imprese/tests.stone` | Executable |
| 37 | Modifiche all'utilizzo in compensazione dei crediti d'imposta | `titolo2_imprese/versamenti_accise.stone` | `titolo2_imprese/tests.stone` | Executable |
| 38 | Misure per l'emersione dei veicoli privi dell'assicurazione obbligatoria e ... | `titolo2_giochi_tabacchi/veicoli_rca.stone` | `titolo2_giochi_tabacchi/tests.stone` | Executable |
| 39 | Riduzione dell'aliquota di detrazione per le erogazioni liberali in denaro ... | `titolo2_famiglie/irpef_forfetario.stone` | `titolo2_famiglie/tests.stone` | Executable |
| 40 | Differimento dell'efficacia dell'imposta sul consumo dei manufatti con sing... | `titolo2_imprese/versamenti_accise.stone` | `titolo2_imprese/tests.stone` | Executable |
| 41 | Armonizzazione dei termini per le agevolazioni fiscali relative all'acquist... | `titolo2_famiglie/casa_auto.stone` | `titolo2_famiglie/tests.stone` | Executable |
| 42 | Misure in materia di assunzioni a tempo indeterminato | `titolo3_lavoro/assunzioni_giovani.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 43 | Maggiorazione del costo ammesso in deduzione in presenza di nuove assunzion... | `titolo3_lavoro/assunzioni_giovani.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 44 | Imposta sostitutiva sugli incrementi reddituali dei giovani lavoratori | `titolo3_lavoro/assunzioni_giovani.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 45 | Modifiche alla disciplina dei fringe benefit per i giovani lavoratori | `titolo3_lavoro/assunzioni_giovani.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 46 | Rafforzamento della funzionalità dell'Osservatorio sull'adozione di sistemi... | `titolo3_lavoro/assunzioni_giovani.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 47 | Disposizioni in materia di ammortizzatori sociali | `titolo3_lavoro/ammortizzatori_lavoro.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 48 | Misure in materia di lavoro nel settore dell'artigianato | `titolo3_lavoro/ammortizzatori_lavoro.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 49 | Trattamento sostitutivo della retribuzione nel settore della pesca | `titolo3_lavoro/ammortizzatori_lavoro.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 50 | Modifiche alla disciplina in materia di riconoscimento del trattamento di f... | `titolo3_lavoro/pensioni_tfs.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 51 | APE sociale | `titolo3_lavoro/pensioni_tfs.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 52 | Fondo per il supporto in uscita dal mercato del lavoro | `titolo3_lavoro/pensioni_tfs.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 53 | Misure in favore degli anziani | `titolo3_lavoro/assunzioni_giovani.stone`, `titolo3_lavoro/pensioni_tfs.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 54 | Disposizioni in materia di trattamenti pensionistici | `titolo3_lavoro/famiglia_sociale.stone`, `titolo3_lavoro/pensioni_tfs.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 55 | Modifiche alla disciplina in materia di rivalutazione automatica dei tratta... | `titolo3_lavoro/pensioni_tfs.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 56 | Modifiche alla disciplina in materia di rivalutazione dei trattamenti pensi... | `titolo3_lavoro/pensioni_tfs.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 57 | Bonus lavoratrici madri | `titolo3_lavoro/famiglia_sociale.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 58 | Fondo «Valore nuovi nati» | `titolo3_lavoro/famiglia_sociale.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 59 | Disposizioni in materia di congedo parentale | `titolo3_lavoro/famiglia_sociale.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 60 | Voucher per i servizi dell'infanzia in favore delle lavoratrici e dei lavor... | `titolo3_lavoro/famiglia_sociale.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 61 | Misure in favore delle donne vittime di violenza | `titolo3_lavoro/famiglia_sociale.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 62 | Fondo per il finanziamento di iniziative e attività di interesse generale d... | `titolo3_lavoro/famiglia_sociale.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 63 | Contributo per l'acquisto di autoveicoli nuovi destinati in via permanente ... | `titolo3_lavoro/famiglia_sociale.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 64 | Misure per la promozione dell'attività sportiva delle persone con disabilit... | `titolo3_lavoro/famiglia_sociale.stone` | `titolo3_lavoro/tests.stone` | Executable |
| 65 | Imposta sostitutiva sul trattamento economico accessorio | `titolo4_5_pa_sanita/pubblico_impiego.stone` | `titolo4_5_pa_sanita/tests.stone` | Executable |
| 66 | Disposizioni in materia di assunzioni e di trattamento del pubblico impiego | `titolo4_5_pa_sanita/pubblico_impiego.stone` | `titolo4_5_pa_sanita/tests.stone` | Executable |
| 67 | Disposizioni in materia di revisione dei meccanismi di adeguamento retribut... | `titolo4_5_pa_sanita/pubblico_impiego.stone` | `titolo4_5_pa_sanita/tests.stone` | Executable |
| 68 | Interpretazione autentica in materia di imputazione degli oneri previdenzia... | `titolo4_5_pa_sanita/pubblico_impiego.stone` | `titolo4_5_pa_sanita/tests.stone` | Executable |
| 69 | Rifinanziamento del Servizio sanitario nazionale e ulteriori disposizioni i... | `titolo4_5_pa_sanita/allegato3.stone`, `titolo4_5_pa_sanita/sanita.stone` | `titolo4_5_pa_sanita/tests.stone` | Executable (c. 8 stralciato -> C. 3174-ter) |
| 70 | Modifiche alla disciplina della compartecipazione dei lavoratori frontalier... | `titolo4_5_pa_sanita/sanita.stone` | `titolo4_5_pa_sanita/tests.stone` | Executable |
| 71 | Modifica del tetto di spesa e premialità per investimenti delle aziende far... | `titolo4_5_pa_sanita/sanita.stone` | `titolo4_5_pa_sanita/tests.stone` | Executable |
| 72 | Accesso precoce ai farmaci innovativi | `titolo4_5_pa_sanita/sanita.stone` | `titolo4_5_pa_sanita/tests.stone` | Executable |
| 73 | Ripiano degli oneri per l'acquisto di dispositivi medici per gli anni dal 2... | `titolo4_5_pa_sanita/sanita.stone` | `titolo4_5_pa_sanita/tests.stone` | Executable |
| 74 | Disposizioni sui limiti di spesa per l'acquisto di prestazioni sanitarie da... | `titolo4_5_pa_sanita/sanita.stone` | `titolo4_5_pa_sanita/tests.stone` | Executable |
| 75 | Disposizioni in favore della lotta alla droga | `titolo4_5_pa_sanita/sanita.stone` | `titolo4_5_pa_sanita/tests.stone` | Executable |
| 76 | Interventi normativi in materia di energia | `titolo6_energia_investimenti/energia_clima.stone`, `titolo6_energia_investimenti/infrastrutture_imprese.stone` | `titolo6_energia_investimenti/tests.stone` | Executable |
| 77 | Interventi in materia di infrastrutture ferroviarie e per il miglioramento ... | `titolo6_energia_investimenti/infrastrutture_imprese.stone` | `titolo6_energia_investimenti/tests.stone` | Executable |
| 78 | Misure per la funzionalità degli impianti idroelettrici | `titolo6_energia_investimenti/energia_clima.stone` | `titolo6_energia_investimenti/tests.stone` | Executable |
| 79 | Contributi per la realizzazione di impianti fotovoltaici di potenza fino a ... | `titolo6_energia_investimenti/energia_clima.stone` | `titolo6_energia_investimenti/tests.stone` | Executable |
| 80 | Misure a sostegno della produzione di energia termica da fonti rinnovabili ... | `titolo6_energia_investimenti/energia_clima.stone` | `titolo6_energia_investimenti/tests.stone` | Executable |
| 81 | Misure per lo sviluppo della produzione sostenibile del biometano | `titolo6_energia_investimenti/energia_clima.stone` | `titolo6_energia_investimenti/tests.stone` | Executable |
| 82 | Sostegno temporaneo al costo dell'energia elettrica e agli investimenti ver... | `titolo6_energia_investimenti/energia_clima.stone` | `titolo6_energia_investimenti/tests.stone` | Executable |
| 83 | Sostegno temporaneo al costo dell'energia elettrica e agli investimenti ver... | `titolo6_energia_investimenti/energia_clima.stone` | `titolo6_energia_investimenti/tests.stone` | Executable |
| 84 | Piano sociale per il clima | `titolo6_energia_investimenti/energia_clima.stone` | `titolo6_energia_investimenti/tests.stone` | Executable |
| 85 | Rifinanziamento del credito d'imposta per investimenti nella ZES unica | `titolo6_energia_investimenti/infrastrutture_imprese.stone` | `titolo6_energia_investimenti/tests.stone` | Executable |
| 86 | Modifiche all'articolo 23 del decreto-legge 22 giugno 2012, n. 83, converti... | `titolo6_energia_investimenti/infrastrutture_imprese.stone` | `titolo6_energia_investimenti/tests.stone` | Executable |
| 87 | Misure in materia di trasformazione digitale | `titolo6_energia_investimenti/infrastrutture_imprese.stone` | `titolo6_energia_investimenti/tests.stone` | Executable |
| 88 | Misure in materia di investimenti nei settori dell'agricoltura, della pesca... | `titolo6_energia_investimenti/infrastrutture_imprese.stone` | `titolo6_energia_investimenti/tests.stone` | Executable |
| 89 | Rifinanziamento dei contratti di sviluppo del Ministero del turismo | `titolo6_energia_investimenti/infrastrutture_imprese.stone` | `titolo6_energia_investimenti/tests.stone` | Executable |
| 90 | Disposizioni in materia di trasferimenti al Corpo nazionale del soccorso al... | `titolo6_energia_investimenti/infrastrutture_imprese.stone` | `titolo6_energia_investimenti/tests.stone` | Executable |
| 91 | Attivazione della clausola di salvaguardia nazionale in materia di difesa | `titolo7_difesa/difesa_fondi.stone` | `titolo7_difesa/tests.stone` | Executable |
| 92 | Fondo per il finanziamento di interventi normativi in materia di difesa | `titolo7_difesa/difesa_fondi.stone` | `titolo7_difesa/tests.stone` | Executable |
| 93 | Assunzioni di giovani per la leva e ausiliari | `titolo7_difesa/carabinieri_riserva.stone`, `titolo7_difesa/difesa_fondi.stone`, `titolo7_difesa/sicurezza_polizia.stone` | `titolo7_difesa/tests.stone` | Executable |
| 94 | Fondo per l'ammodernamento del parco infrastrutturale delle Forze armate | `titolo7_difesa/difesa_fondi.stone` | `titolo7_difesa/tests.stone` | Executable |
| 95 | Rifinanziamento del fondo per le missioni internazionali e programma GCAP | `titolo7_difesa/difesa_fondi.stone` | `titolo7_difesa/tests.stone` | Executable |
| 96 | Fondo per l'istituzione della figura dell'ausiliario della riserva volontar... | `titolo7_difesa/sicurezza_polizia.stone` | `titolo7_difesa/tests.stone` | Executable |
| 97 | Corsi di formazione per viceispettore e viceispettore tecnico | `titolo7_difesa/sicurezza_polizia.stone` | `titolo7_difesa/tests.stone` | Executable |
| 98 | Valorizzazione del personale delle Forze di polizia | `titolo7_difesa/sicurezza_polizia.stone` | `titolo7_difesa/tests.stone` | Executable |
| 99 | Straordinari | `titolo7_difesa/sicurezza_polizia.stone` | `titolo7_difesa/tests.stone` | Executable |
| 100 | Proroga del concorso delle Forze armate nel controllo del territorio | `titolo7_difesa/difesa_fondi.stone` | `titolo7_difesa/tests.stone` | Executable |
| 101 | Assunzioni straordinarie di personale delle Forze di polizia per il contras... | `titolo7_difesa/sicurezza_polizia.stone` | `titolo7_difesa/tests.stone` | Executable |
| 102 | Assunzioni di personale per la polizia locale | `titolo7_difesa/sicurezza_polizia.stone` | `titolo7_difesa/tests.stone` | Executable |
| 103 | Anticipazione delle risorse per i servizi elettorali | `titolo7_difesa/sicurezza_polizia.stone` | `titolo7_difesa/tests.stone` | Executable |
| 104 | Buono scuola | `titolo8_9_10_cultura_calamita/istruzione_universita.stone` | `titolo8_9_10_cultura_calamita/tests.stone` | Executable |
| 105 | Versione digitale stampabile dei libri di testo scolastici e universitari | `titolo8_9_10_cultura_calamita/istruzione_universita.stone` | `titolo8_9_10_cultura_calamita/tests.stone` | Stralciato (C. 3174-quater) |
| 106 | Rifinanziamento del Fondo per il contrasto della povertà educativa minorile | `titolo8_9_10_cultura_calamita/istruzione_universita.stone` | `titolo8_9_10_cultura_calamita/tests.stone` | Executable |
| 107 | Potenziamento dell'attività didattica e di ricerca delle università statali... | `titolo8_9_10_cultura_calamita/istruzione_universita.stone` | `titolo8_9_10_cultura_calamita/tests.stone` | Executable |
| 108 | Misure in materia di sostenibilità delle istituzioni universitarie e di alt... | `titolo8_9_10_cultura_calamita/istruzione_universita.stone` | `titolo8_9_10_cultura_calamita/tests.stone` | Executable |
| 109 | Ampliamento dell'ambito di applicazione del credito di imposta per favorire... | `titolo8_9_10_cultura_calamita/cultura.stone` | `titolo8_9_10_cultura_calamita/tests.stone` | Executable |
| 110 | Misure in favore dell'editoria | `titolo8_9_10_cultura_calamita/cultura.stone` | `titolo8_9_10_cultura_calamita/tests.stone` | Executable |
| 111 | Misure in materia di programmazione di interventi conservativi volontari de... | `titolo8_9_10_cultura_calamita/cultura.stone` | `titolo8_9_10_cultura_calamita/tests.stone` | Executable |
| 112 | Applicazione in misura fissa delle imposte di registro, ipotecaria e catast... | `titolo8_9_10_cultura_calamita/cultura.stone` | `titolo8_9_10_cultura_calamita/tests.stone` | Executable |
| 113 | Strutture commissariali sisma e alluvioni | `titolo8_9_10_cultura_calamita/calamita_emergenze.stone` | `titolo8_9_10_cultura_calamita/tests.stone` | Executable |
| 114 | Piattaforma di gestione e monitoraggio delle ricostruzioni post-calamità | `titolo8_9_10_cultura_calamita/calamita_emergenze.stone` | `titolo8_9_10_cultura_calamita/tests.stone` | Executable |
| 115 | Modifiche alla legge 18 marzo 2025, n. 40 | `titolo8_9_10_cultura_calamita/calamita_emergenze.stone` | `titolo8_9_10_cultura_calamita/tests.stone` | Stralciato (C. 3174-quinquies) |
| 116 | Fondo per il finanziamento di un programma di mitigazione strutturale della... | `titolo8_9_10_cultura_calamita/calamita_emergenze.stone` | `titolo8_9_10_cultura_calamita/tests.stone` | Executable |
| 117 | Struttura per la prevenzione antimafia di cui all'articolo 30 del decreto-l... | `titolo8_9_10_cultura_calamita/calamita_emergenze.stone` | `titolo8_9_10_cultura_calamita/tests.stone` | Executable |
| 118 | Fondo per le emergenze nazionali | `titolo8_9_10_cultura_calamita/calamita_emergenze.stone` | `titolo8_9_10_cultura_calamita/tests.stone` | Executable |
| 119 | Disposizioni varie in favore delle regioni | `titolo11_12_enti_spesa/enti_territoriali.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable |
| 120 | Rifinanziamento del fondo per l'assistenza ai minori | `titolo11_12_enti_spesa/enti_territoriali.stone`, `titolo11_12_enti_spesa/lep.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable |
| 121 | Asili nido | `titolo11_12_enti_spesa/enti_territoriali.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable |
| 122 | Integrazione dei compiti del tavolo tecnico di cui all'articolo 1, comma 79... | `titolo11_12_enti_spesa/enti_territoriali.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable |
| 123 | Contributo agli enti locali in difficoltà finanziaria | `titolo11_12_enti_spesa/enti_territoriali.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable |
| 124 | Interventi a favore degli enti con difficoltà finanziarie che hanno contrat... | `titolo11_12_enti_spesa/enti_territoriali.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable |
| 125 | Utilizzo delle risorse eccedenti il ripiano annuale del disavanzo | `titolo11_12_enti_spesa/enti_territoriali.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable |
| 126 | Avanzo libero degli enti territoriali | `titolo11_12_enti_spesa/enti_territoriali.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable |
| 127 | Verifica del rispetto degli obiettivi di finanza pubblica | `titolo11_12_enti_spesa/enti_territoriali.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable |
| 128 | Alleggerimento delle modalità di applicazione del contributo alla finanza p... | `titolo11_12_enti_spesa/enti_territoriali.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable |
| 129 | Misure volte alla tutela del conseguimento degli obiettivi di finanza pubblica | `titolo11_12_enti_spesa/enti_territoriali.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable |
| 130 | Aggiornamento dei limiti di cassa del Fondo per lo sviluppo e la coesione | `titolo11_12_enti_spesa/enti_territoriali.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable |
| 131 | Interventi in materia di livelli essenziali delle prestazioni | `titolo11_12_enti_spesa/lep.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable |
| 132 | Ipotesi tecniche di supporto alla determinazione dei livelli essenziali del... | `titolo11_12_enti_spesa/lep.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable |
| 133 | Disposizioni in materia di monitoraggio dei livelli essenziali delle presta... | `titolo11_12_enti_spesa/lep.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable |
| 134 | Misure correttive e poteri sostitutivi | `titolo11_12_enti_spesa/lep.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable |
| 135 | Norme di revisione e di razionalizzazione della spesa | `titolo11_12_enti_spesa/allegati_5_6_7.stone`, `titolo11_12_enti_spesa/revisione_spesa.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable |
| 136 | Disposizioni in materia di piani di analisi e valutazione della spesa | `titolo11_12_enti_spesa/revisione_spesa.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable |
| 137 | Rifinanziamento di fondi | `titolo11_12_enti_spesa/revisione_spesa.stone` | `titolo11_12_enti_spesa/tests.stone` | Executable |
| 138 | Stato di previsione dell'entrata | `bilancio/stati_previsione.stone` | `bilancio/tests.stone` | Executable |
| 139 | Stato di previsione del Ministero dell'economia e delle finanze e disposizi... | `bilancio/stati_previsione.stone` | `bilancio/tests.stone` | Executable |
| 140 | Stato di previsione del Ministero delle imprese e del made in Italy e dispo... | `bilancio/stati_previsione.stone` | `bilancio/tests.stone` | Executable |
| 141 | Stato di previsione del Ministero del lavoro e delle politiche sociali | `bilancio/stati_previsione.stone` | `bilancio/tests.stone` | Executable |
| 142 | Stato di previsione del Ministero della giustizia e disposizioni relative | `bilancio/stati_previsione.stone` | `bilancio/tests.stone` | Executable |
| 143 | Stato di previsione del Ministero degli affari esteri e della cooperazione ... | `bilancio/stati_previsione.stone` | `bilancio/tests.stone` | Executable |
| 144 | Stato di previsione del Ministero dell'istruzione e del merito e disposizio... | `bilancio/stati_previsione.stone` | `bilancio/tests.stone` | Executable |
| 145 | Stato di previsione del Ministero dell'interno e disposizioni relative | `bilancio/stati_previsione.stone` | `bilancio/tests.stone` | Executable |
| 146 | Stato di previsione del Ministero dell'ambiente e della sicurezza energetica | `bilancio/stati_previsione.stone` | `bilancio/tests.stone` | Executable |
| 147 | Stato di previsione del Ministero delle infrastrutture e dei trasporti e di... | `bilancio/stati_previsione.stone` | `bilancio/tests.stone` | Executable |
| 148 | Stato di previsione del Ministero dell'università e della ricerca | `bilancio/stati_previsione.stone` | `bilancio/tests.stone` | Executable |
| 149 | Stato di previsione del Ministero della difesa e disposizioni relative | `bilancio/stati_previsione.stone` | `bilancio/tests.stone` | Executable |
| 150 | Stato di previsione del Ministero dell'agricoltura, della sovranità aliment... | `bilancio/stati_previsione.stone` | `bilancio/tests.stone` | Executable |
| 151 | Stato di previsione del Ministero della cultura e disposizioni relative | `bilancio/stati_previsione.stone` | `bilancio/tests.stone` | Executable |
| 152 | Stato di previsione del Ministero della salute e disposizioni relative | `bilancio/stati_previsione.stone` | `bilancio/tests.stone` | Executable |
| 153 | Stato di previsione del Ministero del turismo | `bilancio/stati_previsione.stone` | `bilancio/tests.stone` | Executable |
| 154 | Totali generali della spesa | `bilancio/quadro.stone` | `bilancio/tests.stone` | Executable |
| 155 | Quadro generale riassuntivo | `bilancio/quadro.stone` | `bilancio/tests.stone` | Executable |
| 156 | Disposizioni diverse | `bilancio/disposizioni_finali.stone` | `bilancio/tests.stone` | Executable |
| 157 | Entrata in vigore | `bilancio/disposizioni_finali.stone` | `bilancio/tests.stone` | Executable |
