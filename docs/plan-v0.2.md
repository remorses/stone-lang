---
title: Stone v0.2 plan
description: Improvements collected from 9 packs of real law (laws/*/ISSUES.md, examples/ISSUES.md), ranked by how often they hurt, plus the end-to-end example to build next.
---

# Stone v0.2 plan

Sources: `examples/ISSUES.md` and `laws/*/ISSUES.md` (9 packs, ~400 runs, ~1,900 solver queries).
Rule: keep the language small and Pythonic. Prefer a decorator, a builtin or an existing keyword over new syntax.

## Soundness and bugs (fix first)

1. A `@check` is reported proved when a function it calls fails (conflict, gap, missing key). Errors of callees reachable under the check's assumptions must fail the check (us-lean-faults issue 1).
2. Mutual recursion through rule groups overflows the interpreter stack instead of a `recursion` error (us-lean-faults issue 2).
3. One module that does not compile stops `run` and `check` for every file under the root (it-penal-admin).

## Performance

4. `stone check file` analyzes every module under the root: 0.04 s alone vs 17-270 s in a pack. Analyze only the named files and the functions they reach. `tests/checks.rs` takes ~400 s.
5. Date arithmetic (`add_months`, `date(y,m,d)` from variables, `year(...)`) and `floor` time out in Z3. Consider encoding dates as (year, month, day) triples with bounded years, or precomputing month tables.

## Language (ranked)

6. **Versions in time and repeals** (it-tax, it-civil, it-penal-admin, us-tax, contracts): `@in_force(since=..., until=...)` on functions and classes; `today()` = date of application (`stone run --at`); calling a function not in force on that date is `repealed-reference`; version gaps and overlaps are findings. Replaces `year` parameters threaded through every function. Grounded in dvns-law cases (laws/it-penal-admin/ISSUES.md has the full design).
7. **Record invariants**: `assume` lines inside a `class` body hold for every input of that type (removes 20-27 repeated `assume realistic(x)` per pack). Optionally a project-wide default date range. **Done** (invariants; no project-wide date range): spec section 3, Record invariants.
8. **`replace(record, field=value)`** like `dataclasses.replace` (us-tax: 13-field records rebuilt by hand). **Done.**
9. **Money in cents**: Money inputs and witnesses are whole cents; `round(x, 2)`/`floor(x, 2)` with digits; outputs never print fractions like `"100/3"` (it-civil, contracts, us-tax).
10. **Optional narrowing**: `x != None and x > y` and `if x is not None:` narrow the type (contracts-commercial, it-civil: 12 helper functions). **Done**, with `is None` / `is not None`: spec section 3, Optional narrowing.
11. **`in`** for enums and lists: `filing in [JOINT, SURVIVING]`. **Done** (`in`, `not in`, any list of an equality type, dict keys).
12. **comptime rule loops**: `for row in TABLE: rule row.cite if ...: return ...` at the top of a rule group, unrolled at build time.
13. **`@explore`**: report min/max of a returned value with witnesses (Z3 Optimize) instead of tuning bounds by hand (us-tax).
14. **Source ranking across functions** (contracts-work): a statute overrides contract clauses everywhere (art. 2077 c.c.) without copying the rule into each function. Possible design: `@amends` already merges rules; allow `@amends` on several targets or a module-level `overrides` list.
15. **Lists**: list comprehensions `[e for x in xs if c]`, `+` on lists and text, `fold`/running balances over dated events (contracts-work, contracts-commercial).
16. Norm lifecycle (fulfilled / breached / excused), conditional duties, daily penalties (contracts). Bigger design; after the above.
17. Smaller: `**` power, `min`/`max` on dates, `by=` on `may`, modulo, durations (`days`, `months_between`, `end_of_month`), dict literals, trace shows call arguments and dedups. **Done**: `**` (constant exponent), `by=` on `may`, dict literals (and iterating a dict's keys).

## Checker output

18. One value formatter everywhere (module currency, `$350,004` vs `350004`).
19. `stone check` lists proved checks, not only failures; dead-rule names the rule that beats it.
20. Dead-rule check on groups returning `Norm` is unknown; it should not depend on values.

## Next: end-to-end example

A complete real law or contract in `examples/`, using every feature (rules, beats, else, units, records, enums, Optional, lists, dicts, match, imports, `@amends`, `assume`, `@check`, norms, and the v0.2 features as they land), with runs, checks and a README walkthrough. It is the acceptance test for v0.2.
