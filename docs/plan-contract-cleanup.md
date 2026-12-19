---
title: Contract and law cleanup
description: Remove audit checklists from contracts, std/law and law packs. Shared brief for the parallel worker threads.
---

# Contract and law cleanup

**Goal.** A contract reads like the contract: parties, terms, clauses, and the statutes that override them. A law returns what the law gives: a value, a duty or a legal effect. Checks live only in `tests.stone`, named in the words of the law or contract.

The rules are in `AGENTS.md`: section **Contracts** and section **Standard library (`std/law`)**. The model contract is `examples/contracts/ca_lease/` (`lease.stone` clauses, `california.stone` overrides).

## Language you can use

- **`void`** finding. A clause that `@amends` rules beat whenever it applies. Accept it on the rule: `@expect("void", reason)`. A rule beaten by rules of its own function stays `dead-rule`.
- **`cites(expr)`**, only in quoted tests. The cites of the rules that decided `expr`, callers first: `assert "Civ. Code §1950.5(c)" in cites(security_due(lease))`.
- Do not add other language features. If the law needs one, propose it in your final report with the provision and what it would simplify.

## Problems to remove

| Code | Problem | Fix |
| ---- | ------- | --- |
| P1 | Checklist or report records (`*Defects`, `Review`, `Comparison`, `Settlement`, `Result`, Bool-only records) | Return the value, duty or effect, one rule per subparagraph. Assert in tests, with `cites()` |
| P2 | `realistic` / `plausible` / `sane` / `in_scope` / `measured` helpers | Class `assume` invariants, or the statute's own scope rule |
| P3 | Statute rules inside contract functions, clauses inside statute modules | Governing-law file with `@amends` + `beats` |
| P4 | Court findings stored as contract fields | Separate fact record (`Separation`, `MoveOut`) passed as a parameter |
| P5 | Contract functions with no clause or quote | `rule "Lease §N":` plus the quoted clause |
| P6 | `test` blocks inside law or contract modules, bad test names, duplicated fixtures | Move to `tests.stone`, name in legal words, share fixtures |
| P7 | Workarounds for features that exist (`@in_force`, `replace`, `**`, comprehensions, dict literals, `Optional` narrowing) | Use the feature |
| P8 | Invented `else` quotes | Quote real text, or use `else` with no quote and say why in the docstring |
| P9 | Unused hook parameters for A.C. 3174-bis | Remove; the draft bill uses `@amends` |

Audit reports with file and line numbers (read-only, from 2026-12-19):
`$TMPDIR/opencode/stone-audit/{examples,contracts-work,contracts-commercial,law-packs,it-bilancio-2027,std,language-and-docs}.md`
where `$TMPDIR` is `/private/var/folders/8w/wvmrpgms5hngywvs8s99xnmm0000gn/T`. Line numbers are from `main` at 149754d.

## Workers and file ownership

Each worker edits only the files it owns. If a std change you need is in a file you do not own, keep your code working with the current API and list the change in your final report. When you rename or remove a std API you own, update every caller in the repo with the smallest edit.

| Worker | Branch | Owns |
| ------ | ------ | ---- |
| employment | `cleanup-employment` | `examples/contracts/employment/`; std `us/usc/t29/s626`, `us/ca/cases/armendariz`, `us/usc/t42/{s1981a,s2000e,s2000e_2}`; `laws/us-labor-benefits/usc/t42/tests.stone` and `ISSUES.md` lines about `passes_screen`; `website/src/index.mdx`, website employment and standard-library pages, `README.md`, `std/README.md` |
| us-employment | `cleanup-us-employment` | `examples/contracts/{noncompete,hourly_employment}/`, `examples/policy/`; std `us/ca/bpc/`, `us/ca/iwc/`, `us/ca/lab/`, `us/cfr/`, `us/usc/t29/` except `s626`; std `it/cc/art2125` |
| lease | `cleanup-lease` | `examples/contracts/ca_lease/`, `examples/contracts/{lease.stone,escrow.stone,tests.stone,*.json}`; website ca-lease page |
| contracts-work | `cleanup-contracts-work` | `laws/contracts-work/` |
| contracts-commercial | `cleanup-contracts-commercial` | `laws/contracts-commercial/` |
| laws-it | `cleanup-laws-it` | `laws/{it-tax,it-civil,it-penal-admin}/`, `examples/{it,eu}/` |
| laws-us | `cleanup-laws-us` | `laws/{us-tax,us-labor-benefits,us-lean-faults}/` (not the employment lines), `examples/{us,math,systems}/`; std `us/usc/t26/`, `us/usc/t42/{s1382,s18031}` |
| bilancio | `cleanup-bilancio` | `laws/it-bilancio-2027/`, `std/law/it/` except `cc/art2125` |

## How to work

1. Read `AGENTS.md`, this file and your audit report. Read the official text before you change a rule. Do not change the legal meaning; when the current model is wrong, fix it and say so.
2. Build once: `CARGO_TARGET_DIR=/Users/morse/Documents/GitHub/stone-lang/target cargo build`, then use `/Users/morse/Documents/GitHub/stone-lang/target/debug/stone`. If you must change `src/` (a compiler defect against `docs/spec.md`), use your own `CARGO_TARGET_DIR=<worktree>/target`, add a failing regression test first, and keep the diff small.
3. While you work: `stone check <files> --root <root>` and `stone test <files> --root <root>`. Other workers run Z3 at the same time, so a `timeout` can be load: rerun it alone before you debug it.
4. At the end: `cargo test --test examples --test docs_snippets`. **Never** run `cargo test --test checks`; the coordinator runs it once after the merge.
5. Keep every `@expect` reason true. Copy every documented output from a real run.
6. Commit on your branch, split by goal. End each message with your thread's Discord link and `Session: ses_xxx`. Do not push or merge.
7. Final report: what changed, one critique URL per commit, open questions, proposed language features.
