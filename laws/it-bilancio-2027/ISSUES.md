# Language & Modeling Issues Encountered (`it-bilancio-2027`)

No compiler changes were made from this law-pack task. Notes for future compiler or modeling work:

1. **`stone check std --root .` scans `laws/` and merges `@amends(std.*)` globally.**
   - `tests/checks.rs` runs `stone check std --root .` with the repository root as `--root`, so `loader::load` would merge any `@amends(std.*)` inside `laws/` into `std/`.
   - Workaround used here: `laws/it-bilancio-2027/vigente/` holds local copies of the amended std functions; types, enums, constants and unamended functions come from `std.law.it.*`.

2. **An amendment cannot add parameters.**
   - Some articles add a condition the enacted law does not read: tenant age (art. 5), the financial and energy sectors (art. 19 c. 3), electric or hybrid vehicles (art. 22), employee age (art. 45), the slot payout (art. 23), the order of the child (art. 59), and the year for values the enacted law keeps constant (arts. 23, 24, 27, 36, 37). `std/` keeps the enacted signature; the `vigente/` copy carries the extra parameter and names the bill article that reads it.

3. **No import aliases.**
   - Stone imports into one flat namespace with no `as`, so a module cannot import a std function and its `vigente/` copy with the same name. `vigente/dlgs117_2026_forfetario.stone` repeats the enacted caps as `*_income_tax` functions, and a test cannot compare an amended value with the enacted one directly.

4. **Module-level `assert`s in `std/law/it/` run after downstream `@amends` merge.**
   - A module-level `assert` in std that calls an amendable function fails at compile time in a pack that amends it. Assertions on amendable functions live in `test` blocks.

5. **`@amends` bodies allow only `rule` blocks.**
   - No local bindings before the rules, so small intermediate expressions are repeated in rule guards or moved to a helper function.

6. **Constants cannot use aggregate comprehensions over function calls.**
   - `TOTAL = sum(f(y) for y in range(...))` at top level is `[type] Error: constants cannot use aggregates`. Totals over function schedules are checked with module-level `assert`s or in tests.

7. **`cites()` lists cannot be compared with `==`.**
   - `cites(x) == ["..."]` is a type error, so tests use `"..." in cites(x)`, which does not catch an extra cite.

8. **Embedded table images in parliamentary PDFs (Allegati 4, 5, 6, 7).**
   - In A.C. 3174-bis Tomo I (`19PDL0221760`), Allegati 5–7 (PDF pp. 257–302) are raster images; values were extracted by OCR and cross-checked against the rendered pages until all 18 columns reconciled to €0 against the printed totals.

9. **Sub-delegations and stralci.**
   - Provisions that delegate criteria or procedures to future decrees (DPCM, DM MEF / MIMIT / MASE / ADM / MUR / MIC) are modeled down to every statutory cap, deadline, condition and funding authorization; the decree content itself cannot be formalized before it exists. Where the model uses the bill's criteria in place of the missing decree (art. 34 c. 2), the docstring says so.
   - Provisions removed by the 4 November 2026 stralcio (Art. 69 c. 8 -> C. 3174-ter; Art. 105 -> C. 3174-quater; Art. 115 -> C. 3174-quinquies) are modeled as `stralciato`.
   - Tomo II (`19PDL0221780`, 854 pp., Tabelle 1–16) is reconciled at the level of Arts. 138–155 and Quadri A and B; its chapter lines are not transcribed one by one.
