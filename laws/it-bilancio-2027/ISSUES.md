# Language & Modeling Issues Encountered (`it-bilancio-2027`)

No compiler changes were made from this law-pack task. Notes recorded for future compiler or modeling work:

1. **`stone check std --root .` scans `laws/` and merges `@amends(std.*)` globally.**
   - Because `tests/checks.rs` runs `stone check std --root .` with the repository root as `--root`, `loader::load` walks all `.stone` files under `.` and merges any `@amends(std.*)` inside `laws/` into `std/`.
   - Workaround used here: `laws/it-bilancio-2027/vigente/` holds local draft-overlay copies of the amendable functions (reusing all types, enums, constants, and unamended functions directly from `std.law.it.*`), so draft `@amends` never leak into `std/`.

2. **Module-level `assert`s in `std/law/it/` run after downstream `@amends` merge.**
   - When an enacted baseline module in `std/law/it/` places a module-level `assert` calling an amendable function (e.g., checking an enacted multi-year sum), any separate pack root that `@amends` that function fails at compile time with `[assert] Error` inside the stdlib module.
   - Workaround used here: move enacted-value assertions on amendable functions inside `test "..."` blocks in `std/law/it/` (keeping module-level `assert`s strictly for fixed constants or non-amendable tables).

2. **`@amends` body restrictions.**
   - `@amends` functions may contain only `rule` blocks (no local `let` bindings before rules), which requires duplicating small intermediate expressions across rule guards or delegating to a helper function.

3. **Constants cannot use aggregate comprehensions over function calls.**
   - Writing `TOTAL = sum(f(y) for y in range(...))` at top level triggers `[type] Error: constants cannot use aggregates`. Totals over function-evaluated schedules are checked via module-level `assert` statements or helper functions instead.

4. **Embedded table images in parliamentary PDFs (Allegati 5, 6, 7).**
   - In A.C. 3174-bis Tomo I (`19PDL0221760`), Allegati 5–7 (PDF pp. 257–302) are embedded raster images rather than selectable PDF text; values were extracted by OCR and visually cross-checked against rendered PDF pages until all 18 columns reconciled to €0 error against printed totals.

5. **Non-formalizable sub-delegations & parliamentary stralci.**
   - Provisions that delegate criteria, allocation tables, or technical procedures to future ministerial decrees (DPCM / DM MEF / MIMIT / MASE / ADM / MUR / MIC) are modeled down to every statutory cap, deadline, eligibility condition, funding authorization, and governance gate; the delegated decree content itself cannot be formalized before enactment.
   - Provisions removed by the 4 November 2026 stralcio (Art. 69 c. 8 -> C. 3174-ter; Art. 105 -> C. 3174-quater; Art. 115 -> C. 3174-quinquies) are explicitly modeled as `stralciato` rather than operative in A.C. 3174-bis.
   - Tomo II (`19PDL0221780`, 854 pp., chapter-by-chapter line items of Tabelle 1–16) is reconciled at the statutory level of Arts. 138–155 and Quadri A & B (all 15 ministries, Sez. I/II, competenza & cassa, current/capital/debt-repayment totals); individual sub-chapter budget lines inside Tomo II's 854 pages are not transcribed line-by-line.
