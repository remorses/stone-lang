---
title: Stone v0.2 plan
description: Improvements collected from 9 packs of real law (laws/*/ISSUES.md, examples/ISSUES.md), ranked by how often they hurt, plus the end-to-end example to build next.
---

# Stone v0.2 plan

Sources: `examples/ISSUES.md` and `laws/*/ISSUES.md` (9 packs, ~400 runs, ~1,900 solver queries).
Rule: keep the language small and Pythonic. Prefer a decorator, a builtin or an existing keyword over new syntax.

## Soundness and bugs (fix first)

1. **Done:** A `@check` fails when a reachable call fails, including when a callee precondition fails (us-lean-faults issue 1).
2. **Done:** Reject mutual recursion at compile time, including through rules and amendments. Limit interpreter call depth (us-lean-faults issue 2).
3. **Done:** Compile the entry files, their imports, and their amendments. Ignore errors in other modules (it-penal-admin).

## Performance

4. **Done:** Analyze the named files only. Encode callees as needed.
5. **Done:** Use calendar constraints for symbolic date arithmetic and exact bounds and order facts for rounding in Z3.

## Language (ranked)

6. **Done** (docs/spec.md section 10: `@in_force` on functions, versions, `today()`, `--at`, `@repeals`, dated `@amends`, repealed-reference, version-gap, spent-amendment; not done: `@in_force` on classes, `at(d, expr)`, cite-level repeals). **Versions in time and repeals** (it-tax, it-civil, it-penal-admin, us-tax, contracts): `@in_force(since=..., until=...)` on functions and classes; `today()` = date of application (`stone run --at`); calling a function not in force on that date is `repealed-reference`; version gaps and overlaps are findings. Replaces `year` parameters threaded through every function. Grounded in dvns-law cases (laws/it-penal-admin/ISSUES.md has the full design).
7. **Record invariants**: `assume` lines inside a `class` body hold for every input of that type (removes 20-27 repeated `assume realistic(x)` per pack). Optionally a project-wide default date range. **Done**: spec section 3, Record invariants and Dates (input dates and `today()` in 1900-01-01 to 2199-12-31; computed dates keep years -9999 to 9999).
8. **`replace(record, field=value)`** like `dataclasses.replace` (us-tax: 13-field records rebuilt by hand). **Done.**
9. **Done: Money in cents.** Money inputs and witnesses use whole cents. `round`, `floor`, and `ceil` take digits. Non-terminating Money output shows cents and the exact fraction.
10. **Optional narrowing**: `x != None and x > y` and `if x is not None:` narrow the type (contracts-commercial, it-civil: 12 helper functions). **Done**, with `is None` / `is not None`: spec section 3, Optional narrowing.
11. **`in`** for enums and lists: `filing in [JOINT, SURVIVING]`. **Done** (`in`, `not in`, any list of an equality type, dict keys).
12. **Done: comptime rule loops**. `for row in TABLE: rule row.cite if ...: return ...` expands at build time.
13. **Done: `@explore`.** Report the minimum and maximum of a returned value with witnesses (Z3 Optimize).
14. **Done: shared amendments** (contracts-work). `@amends(pay, bonus)` applies one statute to named clauses with matching signatures. Each target resolves its own `beats` cites.
15. **Lists**: done for comprehensions `[e for x in xs if c]` and `+` on lists and text. Open: `fold` for running balances over dated events (contracts-work, contracts-commercial).
16. **Partially done** (`docs/plan-state-machines.md`, `docs/spec.md` section 12): Norm lifecycle (`pending`, `fulfilled`, `breached`, `excused` via `fulfill`/`breach`/`excuse`, `is_pending`/`is_fulfilled`/`is_breached`/`is_excused`/`is_overdue`, readable `n.by`/`n.action`/`n.kind` in `eval` and Z3) and state-machine invariants (`@invariant` induction + bounded traces). Still open: first-class daily penalties.
17. Smaller: `**` power (**done**, constant exponent), `min`/`max` on dates (**done**), `by=` on `may` (**done**), modulo, durations (`months_between`, `end_of_month` **done**; days are `b - a`), dict literals (**done**, and iterating a dict's keys). Done: trace shows call arguments and groups repeated calls.

## Checker output

18. **Done:** Use the same Money formatter for results, traces, and witnesses. Witnesses use the module currency.
19. **Done:** List proved checks and name the rules that beat a dead rule.
20. **Done:** Decide deadness from rule conditions and `beats`, including for groups that return `Norm`.

## Next: end-to-end example

A complete real law or contract in `examples/`, using every feature (rules, beats, else, units, records, enums, Optional, lists, dicts, match, imports, `@amends`, `assume`, `@check`, norms, and the v0.2 features as they land), with runs, checks and a README walkthrough. It is the acceptance test for v0.2.
