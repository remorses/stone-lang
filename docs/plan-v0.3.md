---
title: Stone v0.3 plan
description: Ergonomics, testing, relative amendments, and list operations inspired by Catala and real contract packs, plus the roadmap beyond v0.3.
---

# Stone v0.3 plan

Guided by comparing Stone v0.2 with Catala (`clerk test`, error messages on assertions, variable states, list combinators) and the open items from `laws/*/ISSUES.md`.

## Done in v0.3

1. **Done: `test` blocks and `stone test`.** Top-level `test "name" [at date_expr]:` blocks (soft keyword `test`), test-only `fails(expr[, "kind"])` builtin with compile-time validation of error codes, deterministic date handling (requiring `at` only when `today()` or a dated law is reached), and `stone test [files...] [--root dir] [--filter text]` with comparison failure details (`left: ..., right: ...`). California lease scenarios added in `examples/contracts/ca_lease/tests.stone` and run automatically by `cargo test`.
2. **Done: Messages on `assert`, `assume`, and class invariants.** Python syntax `assert cond, msg` and `assume cond, msg` (constant or computed `Text`), surfaced in run-time errors, `stone check` findings (`check-failed`, `precondition`, `invariant`, `assert`) next to the witness, and `stone test` failures.
3. **Done: `prior` in `@amends` functions.** Relative amendments read `prior` in rule conditions and bodies to evaluate the target's rule group without the amending function's rules (and without other independent relative amendments unless strictly ordered by `beats`), identically in `eval` and `smt`. Simplifies `rent_cap` in `examples/contracts/ca_lease/california.stone` so `max_rent` runs once.
4. **Done: Pythonic list builtins and restricted `lambda`.** `sorted(xs[, key=lambda x: e][, reverse=bool])`, `min`/`max` on lists and with `key=lambda x: e` (arg-min/arg-max), `next((gen)[, default])`, `zip` and `enumerate` in generator/comprehension `for` clauses, and `reduce(lambda acc, x: e, xs, initial)` in both `eval` and `smt`. Lambdas are restricted to builtin arguments (not first-class values).
5. **Done: `@expect(kind, reason)`.** Expected findings live in the code next to the function, constant or rule they belong to, with the analysis that accepts them; `stone check` exits 1 on any other finding, on an `unknown` without `@expect("unknown", ...)` and on an unused `@expect`. Every `runs.json` case became a `test` block and `checks.json` was deleted.

6. **Done: Module assertions.** Check fixed totals and coverage at compile time with `assert condition, message`. The Italian budget pack compares the State accounts with the spending totals and financing ceilings for 2026 to 2028.

## Next (v0.3+ / v0.4)

**Done: `match` alternatives and integer literals.** Group enum variants in Title VII and CCNL tables. Match child counts in the EITC table. Check every alternative for overlap and require a fallback for `Int`.

**Done: [the standard library](../std/README.md).** Ship reusable law modules in the binary, with offline imports, source inspection and suggestions for misspelled paths.

6. **Duration and Period types with ambiguous-date findings.** First-class `Duration` / `Period` units (calendar days, months, work days) and calendar-ambiguity findings when month-end clamping (`add_months(jan_31, 1)`) affects a legal deadline.
7. **Literate `.stone.md` files.** Interleave statutory text and Stone code blocks in Markdown so the law and its executable formalization live in one document.
8. **WASM playground.** Run `stone run` and `stone test` directly in the browser on `kimaki.dev` / Stone docs without a local install.
9. **LSP server.** Diagnostics, hover types, go-to-definition, and inline `stone check` / `stone test` status in editors.
10. **Per-call overrides (Catala context variables).** Override a rule group or parameter for a single hypothetical call (`with rate = 20%: ...`) without duplicating functions or passing extra flags through every helper.
