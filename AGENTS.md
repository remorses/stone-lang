# Stone

A small, Python-syntax language for **laws, contracts and norms**. Run a law on facts like a judge (`stone run`), and check it like a careful drafter (`stone check`): the checker finds conflicting rules, gaps, cycles and failed properties with the Z3 solver, and shows a concrete case for each.

Language reference: `docs/spec.md` (the contract between all phases). Copied designs: `docs/references.md` (Cedar, Ruff).

## Goal and vision

Stone exists to **formalize real law** and identify textual or logical defects that the official text demonstrates, such as contradictory duties or broken cross-references. The output is better laws and better contracts. The name means "written in stone", like Roman law cut in stone, not brittle text on paper.

- **Two jobs, one program.** `stone run` works like a judge: facts in (JSON), outcome out (a tax, a penalty, a sentence, a duty), with a trace of the rules and quotes that decided it. `stone check` works like a careful drafter: Z3 searches every input and returns a concrete witness for each problem.
- **Users:** lawyers, drafters, policy people and Python programmers. Not type theorists. The code must be easier to read than the law text it encodes.
- **Why not Lean.** Research on [lexifina/lean-us-law](https://github.com/lexifina/lean-us-law) showed that its logic faults came from an LLM reading the text; Lean only checked structure. Lean proves claims you already suspect. An SMT solver finds errors you did not suspect. Stone reproduced all 8 lean-us-law logic faults with witnesses and proved a ninth one is a false alarm (`laws/us-lean-faults/`, `docs/stone-vs-lean.md`).
- **Long term:**
  - Real law packs (Italian and US law, from official texts and from [dg996/dvns-law](https://github.com/dg996/dvns-law)) and common contracts (lease, employment, NDA, SaaS, loan).
  - Executable contracts, like Solidity contracts but for legal text: a contract is rules plus the statutes that override its clauses.
  - Trust: a **Lean model of Stone's core semantics** (rule groups, `beats`, units), like AWS Cedar and cedar-spec. Prove the encoding matches it and test the Rust interpreter against it. Drafters never see Lean. cvc5 proofs are a candidate for checking solver answers.
  - Tooling from `docs/plan-v0.3.md`: literate `.stone.md` files, WASM playground, LSP.

## Design principles and decisions

Tommy made or approved each of these. Do not change one without asking.

- **Python syntax, few constructs.** `def`, `class`, `if`, `match`, decorators, `assert`. Soft keywords: `match case rule beats test`. Prefer a decorator, a builtin or an existing keyword over new syntax (`docs/plan-v0.2.md` rule).
- **Not added on purpose:** methods, inheritance, run-time loops, `while`, exceptions, f-strings, Lean dependent types, tactics, hand-written proofs, Lean-style syntax macros.
- **Copy designs from reference repos, do not invent.** Cedar (evaluator next to SymCC, Lean spec), Ruff (lexer with INDENT/DEDENT, recursive descent plus Pratt). See `docs/references.md`. Catala inspired default logic and `test` blocks; Zig inspired comptime.
- **Zig comptime, limited.** Module constants, generated cases and rule tables (`for row in TABLE: rule row.cite ...`) expand at build time. The checker and the trace always see the expanded rules, each with its own cite. Generators stay pure and always finish.
- **Rules are unordered.** Overlap without `beats` is a **conflict**. No applicable rule is a **gap**. `else` applies only when nothing else does. Conflicts and gaps are findings, never silent picks. This mirrors "notwithstanding" and "except as provided in".
- **Every rule cites and quotes** the law (`rule "84.3" if ...:` then the quoted words), so findings and traces point back to the text.
- **Exact arithmetic.** Rationals only, never floats. Money inputs are whole cents. One currency per module. Units are types (`Money`, `Percent`, `Date`); `Percent * Number` is a `Number`.
- **Strict on purpose:** one binding per name, no `None` without `Optional`, recursion only on a parameter minus a constant (`year - 1`), mutual recursion is a compile error.
- **Laws change other laws.** `@amends(target)` lives in the amending law's file. `prior` reads the target's value without the amendment. Law in time: `@in_force` versions, `today()`, `--at`, `@repeals`.
- **Module path = file path** under the root. **Every pack is its own module root.** `run` and `check` compile the named files, their imports and every amendment of them; errors elsewhere do not stop them.
- **Checker soundness.** An approximation may only add behaviors, so `proved` stays sound. `unknown` is never success. A property fails on unaccepted callee errors.
- **Solver.** Stone sends SMT-LIB text, so a solver switch is cheap. Z3 was chosen because one tool covers linear and nonlinear arithmetic, with an MIT license. Z3 5.4.1 is statically linked in the binary (`z3-sys` `vendored`) and runs in isolated `stone __solve` child processes, with a deterministic `--rlimit` (default 40M) deciding results and `--timeout` (default 30 s) as a safety net.

## What exists

- **Compiler** (Rust, one file per phase, see Architecture). CLI: `stone run`, `stone check`, `stone test`.
- **v0.1:** rules, `beats`, `else`, units, records, enums, `Optional`, lists, dicts, `match`, imports, `@amends`, `assume`, `test`, norms (`must`, `may`, `must_not`).
- **v0.2:** `@in_force` versions, `today()`, `--at`, `@repeals`, record invariants, `replace()`, `is None` narrowing, `in`, `**`, dict literals, rule tables, list comprehensions, `+` on lists and text, multi-target `@amends`, Money in cents, `months_between`, `end_of_month`, trace with arguments. Soundness fixes and analysis of named files only (one file: 273 s to 0.02 s).
- **v0.3:** `test` blocks with `stone test` and `fails()`, messages on `assert`/`assume`/invariants, `prior` in amendments, `sorted`, `min`/`max` with `key=`, `next`, `zip`, `enumerate`, `reduce`, restricted `lambda`, `@expect(kind, reason)` (`stone check` fails on any unexpected finding). Fact date range: input dates and `today()` in 1900-01-01 to 2199-12-31, computed dates free (spec section 3, Dates).
- **Void clauses and `cites()`:** a rule that `@amends` rules beat whenever it applies is the finding `void` (not `dead-rule`), accepted with `@expect("void", reason)` on the rule. `cites(expr)` in quoted tests lists the cites of the rules that decided `expr`, so a test names the provision that decided a case.
- **Flaws in called law** (docs/spec.md section 9): a property or `@invariant` does not fail on an error that an `@expect` of the function holding it accepts, or that the property's own `@expect(kind, reason)` accepts; it prints `expected <kind> in `<callee>`, reached from `<property>``. `stone run` still fails on such facts and quotes the law's reason; a program decides the case with a reading (`@amends` in its own root).
- **Examples** (`examples/`): Italian IRES, US SALT cap, US Code faults, GDPR, theft sentencing, lease, escrow. Acceptance example: `examples/contracts/ca_lease/` (California lease, 59 runs, every feature but `@repeals`, walkthrough in its README). Math: `examples/math/` (IMO 2000 P2 proved for every input; sum of squares only up to n = 7, because induction is out of reach).
- **Law packs** (`laws/`, 8 packs plus `examples/` and the repository root for `std/` = 10 module roots): `it-tax`, `it-civil`, `it-penal-admin`, `us-tax`, `us-labor-benefits`, `us-lean-faults`, `contracts-work`, `contracts-commercial`. Each has `README.md`, `ISSUES.md`, `test` blocks in a `tests.stone` per folder, and an `@expect(kind, reason)` on every accepted finding. Examples to investigate against the text include the art. 84 TUIR §2 vs §3 conflict and the art. 649-bis c.p. shifted reference.
- **Docs site:** https://stonelang.org (domain on Cloudflare Registrar). Holocron site in `website/`, Cloudflare Worker `stone-docs`. Deploy: `cd website && pnpm run deploy`. Snippets are real files in `website/snippets/`, run by `tests/docs_snippets.rs`. The `.stone` grammar is `website/grammars/stone.tmLanguage.json`. Logo and favicon (a glossy pebble plus the cursive "stone" wordmark from Holocron's AI logo, light and dark files) are in `website/public/`. `pnpm dev` fails with the linked Holocron (workerd cannot load `spiceflow` outside the app), so check the site with `pnpm build && pnpm preview`. The custom grammar support in Holocron is not committed yet (`website/package.json` links `../../holocron/vite`), so deploys work only from Tommy's Mac until it is published.
- **Tests:** `cargo test` runs everything. `tests/examples.rs` runs every `test` block of every root and every `stone run` command the docs show; `tests/docs_snippets.rs` the website snippets. `tests/checks.rs` runs `stone check` on every root and requires exit 0: about 70 s with an empty answer cache, about 40 s warm (3 queries in `contracts-commercial` hit the 30 s wall clock and are never cached); all other test files are fast.
- **Answer cache and shards** (`docs/spec.md` section 9): every z3 answer is cached in `~/.cache/stone` by a hash of Z3 version, solver settings (`smt::solver_id`) and script. `stone check --shard i/n --json` splits a check by function across machines, `--merge` prints the unsharded report from the shard results.

## Open work

- **In flight (branches not merged on 2026-12-13):**
  - `embed-z3` (worktree `stone-lang-embed`): Z3 5.4.1 compiled and linked statically (`z3-sys` `vendored`), child-process workers (`stone __solve`) with 2 GB memory cap and hard kill safety net, `--rlimit` (40M default) + `--timeout` (30 s safety net). Merged with `encoder-perf` (`main`), zero proofs lost vs 4.14.
- **Checker speed:** persistent `stone __solve` workers (fresh `Z3_context` per query, split `check-sat`/`get-value`, recycled every 512 queries or on OOM/timeout) remove per-query process-spawn overhead while keeping `nlsat` and zeroed `:rlimit` counters intact (note: `(push 1)` disables `qfnra-nlsat` on `imo2000-p2`, and `(reset)` accumulates `:rlimit` in Z3 5.4.1; global `smt.arith.solver=2` and `rewriter.pull_cheap_ite=true` regressed `examples`/`std` when benchmarked). Remaining levers: better date and `floor` encodings, a `--solver` option, and a z3/cvc5 portfolio.
- **Language, from `docs/plan-v0.2.md` and `laws/*/ISSUES.md`:**
  - `@in_force` on classes, `at(d, expr)` (most favourable version, art. 2 c. 4 c.p.), repeal of one cite or a whole module, findings `unknown-provision` and `shifted-reference`.
  - Norm lifecycle: fulfilled, breached, excused; conditional duties; daily penalties.
  - State over dated events (running balances), durations and `Period` types (`docs/plan-v0.3.md` item 6), modulo, Number to Percent conversion.
  - A statute that overrides a clause in every contract, without `@amends` on each clause (`laws/contracts-work/ISSUES.md` issue 1).
  - Narrowing on `xs[i].f` and on call results; a quote per rule-table row.
- **Known checker limits:** symbolic lists are modeled up to 3 items, recursion is unrolled 8 times, so induction is out of reach. Some date and nonlinear queries time out.
- **Trust:** the Lean model of the core semantics. Not started.
- **Docs:** publish the Holocron grammar support, then remove the local `link:` dependency.

## Publish Stone

**Stay on 0.x.** Use a patch for fixes and a minor for features. Preserve compatibility.
Any approved exception needs migration steps in the changeset and release notes.

1. Follow `.changeset/readme.md`. Combine pending notes under `## X.Y.Z` in `CHANGELOG.md`,
   remove consumed files, update `Cargo.toml`, then run `cargo check` to refresh `Cargo.lock`.
2. Run `cargo test --locked`, `actionlint`, and `(cd website && pnpm build)`. Commit on `main`.
3. **Tag the tested commit** from a clean checkout. Use the Cargo version:

```sh
tag=v$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
git tag -a "$tag" -m "Stone $tag" && git push --atomic origin main "$tag"
gh run list --workflow release.yml --event push --branch "$tag"
```

Wait for `gh run watch RUN_ID --exit-status`. The tag builds and tests macOS and Linux
(arm64 and x86_64) and Windows x86_64. CI prepares a **draft** with five archives,
five SHA-256 files and the matching changelog section. Inspect `gh release view "$tag"`.
If a build fails, fix it before publishing. Never move a pushed tag.

**Publish manually** with an authorized local GitHub CLI login:

```sh
gh release edit "$tag" --draft=false --latest
gh run list --workflow release.yml --event release
```

Watch the new run until both installers pass on all five targets. Deploy from `website/`
with `pnpm run deploy:preview`, check the preview, then `pnpm run deploy`. Verify the live
`/install.sh`, `/install.ps1` and `/docs/quickstart` against `website/snippets/quickstart/`.

## Workflow for agents

- **Release notes:** use the changesets skill and `.changeset/readme.md` for user-facing changes. The crate name is `stone`. Keep `CHANGELOG.md` for published versions.

- **Parallel work in git worktrees.** One sibling worktree and branch per task (`../stone-lang-<topic>`). The core files (`typeck.rs`, `smt.rs`, `eval.rs`) are shared, so keep diffs small and focused, with no sweeping renames. The branch owner resolves heavy merge conflicts.
- **Keep `eval.rs` and `smt.rs` identical in meaning.** Each feature works in both `run` and `check`, or `check` reports `unknown` with a reason. Add a test that runs both.
- **Run `cargo test --test checks` once, at the end.** Only one full run goes at a time on this machine: the test holds `~/.cache/stone/checks.lock` and waits with a message while another worktree runs it. While you iterate, run `stone check` on the files you touched; the answer cache makes a rerun take seconds. Only answers stopped by the 30 s wall clock depend on machine load: before you debug a `timeout`, run that check again alone.
- **Expectations live in the code.** A run is a `test` block (facts built as records, `at date(...)`, `fails(expr, "kind")` for errors, `cites(expr)` for the provision that decided it) in the `tests.stone` of its folder. Every `test` block, quoted or named, lives in `tests.stone`; law and contract modules hold only rules, clauses and `@expect`. `stone check` tests the model: every named property must be proved or its failure accepted and every finding needs an `@expect(kind, reason)` on its function, constant or rule (dead and void rules), with the reason being the analysis of the text; an unused `@expect` is an error (docs/spec.md section 9). Keep JSON inputs only for `stone run --input` commands the docs show; `tests/examples.rs` runs those commands. Update tests and expects in the same change as the code.
- **Law work.** Read the official text first. Compute every expected value by hand, then compare with `stone run`. Mark each legal reading or uncertain source in the module docstring.
- **Legal errors.** Cite and quote the applicable provisions. Show a concrete case and explain why the defect follows from the text. Check for missing exceptions, amendments and modeling mistakes first.
- **Policy choices.** Do not seek, count or report expected policy cliffs or merely undesirable outcomes as legal errors. A failed `test` that a modeler invented, such as “earning more must never reduce take-home pay,” says nothing about whether the law is wrong unless the text requires that property.
- **Never invent outputs or sources.** Copy every documented output from a real CLI run. A docs draft once had invented Lean proofs.
- **Docs.** When the language changes, update `docs/spec.md`, the plan, the README and the `website/` guides and reference in the same change. Deploy the site only when asked.
- **Leftover AI allowance.** Kimaki routine 61 runs `routines/law-allowance.md` about a day before each weekly subscription reset (Claude, OpenAI, Antigravity). It starts `Law:` and `Review:` threads for the TODO boxes, sized by the allowance left, and records the cost per task in the file's ledger.
- **Commits.** End the message with `Discord: https://discord.com/channels/1422625037164351591/1579971185213444170`. Push only when asked.
- **Tommy's preferences:** short replies in lists, not tables. Use the `opus` agent for worker threads (code, law and docs) unless Tommy names another.

### Standard library (`std/law`)

- **Contracts pick the law; `std/law` provides building blocks.** Do not add mandatory `applies`/`required`/`complies` APIs, shared cross-statute mega-types, generic `Violation` structs or jurisdiction-wide review modules. Let each contract decide which statutes govern it and import the specific thresholds, dates, calculations and rules it needs.
- **Return statutory values, duties and legal effects, never checklists.** Export what the law gives: a value (`exempt_salary_floor`, `final_wages_due`, `consideration_period`), a duty (`Norm`), or the legal effect on a clause or act (`waiver_barred`), written as a rule group with one rule per subparagraph so the trace and `cites()` name the provision that decided. Never export defect records (`*Defects`), audit or report records, or pass/fail summaries (`passes_screen`, `*_meets_minimums`).
- **Facts are facts, findings are separate.** A statute's fact record holds what a party did or wrote. Facts a court finds (good faith, "understandable", cause of a discharge) are their own fields or records, named for the finding, never merged into a contract's terms. Do not write `realistic`/`plausible`/`sane` helpers: put domain limits in class `assume` invariants.
- **Preserve statutory conditions and exceptions with minimal inputs.** Keep real statutory scope and exceptions inside `std/law` (§16601 business sale, §202(a) 72-hour notice, §541.601 HCE, §626(f) group disclosures), while factoring out reusable core calculations (such as FLSA regular rate and overtime against an explicit wage floor) so callers do not fabricate unrelated records to reuse one formula.
- **Use domain-specific names for flat imports.** Stone imports into one flat namespace (`from ... import ...`, no `as`). Name exported functions, types and constants for their legal concept (`ca_wage_year_in_scope`, `waiver_barred`, `consideration_period`, `REVOCATION_DAYS`) rather than generic verbs (`applies`, `complies`, `valid`, `in_scope`).
- **Pair every new `std/law` module with an example contract in the same change.** Whenever you implement a new law in `std/law`, find and codify a realistic example contract under `examples/` (or a realistic policy/scenario when the statute does not govern contracts) that imports and uses it, with runnable `test` blocks and `stone check` coverage, so the API is proved against real caller usage before merging.

### Contracts

A contract reads like the contract, not like a review of it:

- **Contract module:** a `Party` enum, one terms record, one constant with the signed terms, and one function per clause (`rule "Lease §4":` plus the quoted clause). No helpers, findings, settlements or report records.
- **Governing law:** one file per jurisdiction next to the contract (`california.stone`, `federal.stone`). Each `@amends` rule cites and quotes the statute and `beats` the clause it overrides (`examples/contracts/ca_lease/california.stone`). A clause the law beats in every case is `void`: accept it with `@expect("void", reason)` on the clause.
- **Facts of a dispute** (a separation, a move-out, a late payment) are their own records, passed as parameters, not fields of the contract.
- **Tests** live in `tests.stone`, named in the words of the contract and the law (`"Oubre v. Entergy (1998): 14 days and no ADEA reference"`, `deposit_never_above_the_cap`). Court decisions are quoted cases that change the disputed terms with `replace()` and assert the clause's effect, with `cites()` for the provision that decided it.

### Workers formalizing laws

Stone is still evolving. Record language problems in the pack's `ISSUES.md`.

- **Fix compiler defects.** If Stone violates `docs/spec.md`, reproduce the defect in a failing regression test and fix the compiler. Never work around it in the law. For example, if `run` applies an amendment on its effective date but `check` applies it a day later, fix the date comparison.
- **Propose new features.** If the law needs a capability Stone lacks, recommend it to the user at the end of your report. Show the provision and explain what the feature would simplify. For example, evaluating the same penalty at two dates would let you compare sentences without copying both versions of the rule. Wait for approval before adding the feature.

## Architecture

```
 .stone files
     │
     ▼
 lexer.rs ──▶ parser.rs ──▶ ast.rs            frontend: tokens with INDENT/DEDENT (Ruff),
     │                                         recursive descent + Pratt, always returns a tree + errors
     ▼
 loader.rs                                    selects entry files, imports, and amendments
     │
     ▼
 typeck.rs ──────────────▶ ir.rs              resolve names, check types and units, merge @amends,
     │                                         desugar (elif, comparison chains, kwargs) into typed IR
     ├────────────────────────┐
     ▼                        ▼
 eval.rs + value.rs        analysis.rs + smt.rs
 the judge: facts (JSON)   the drafter: compile IR to SMT-LIB terms (Cedar SymCC style),
 in, value + rule trace    embedded Z3 finds conflicts, gaps, dead rules, missing keys, and
 out                       failed properties, with witnesses
     │                        │
     └──────────┬─────────────┘
                ▼
            main.rs (CLI: `stone run`, `stone check`, `stone test`)
```

- `build.rs` indexes `std/**/*.stone` into the binary. `loader.rs` resolves `std.*` under any project root. Import paths match repository paths: `std.law.us.ca.lab.s515` is `std/law/us/ca/lab/s515.stone`. Keep reusable laws in `std/law/` and contract scenarios in `examples/`. `stone std [module]` lists paths or prints source.
- `diag.rs`: `Span`, `Diagnostic`, `SourceMap::render` (ariadne, no colors). Every phase reports `Diagnostic`s; none panics on bad input.
- `test "label"` and top-level `for` rows compile to concrete `Program.tests` for `stone test`. A named `test` uses function IR for `stone check`. Stone code cannot call it. Keep `@invariant` on `def`.
- `ast.rs`: untyped syntax tree. `ir.rs`: typed core IR; the only input of `eval` and `smt`.
- `eval.rs` and `smt.rs` implement the same semantics twice (concrete and symbolic), like Cedar's evaluator and SymCC. Keep them in sync: a rule group must mean the same in both (docs/spec.md section 5).
- The compiler validates call cycles after merging amendments. The checker analyzes definitions in the named files and encodes imported calls as needed.
- Module-level `assert` runs in `eval` after call-cycle validation, once per compilation across all loaded modules. It has no clock or symbolic inputs. Use it for fixed totals, and `test` for properties over facts.
- `analysis.rs` sends every script through one `Solver`: recorded answers (`--merge`), else the answer cache, else a z3 worker. Each answer is a `Record` (key, z3 output, work units); cache files and `--json` shard results share it. The key is the only thing that makes a cached or merged answer valid: a z3 setting that can change an answer goes in `smt::settings`, so it is part of the key. Units (one function with all its questions) are the shard granularity.
- `stone check` keeps a pool of persistent `stone __solve` child workers (up to one per core, 2 GB per-worker memory cap, recycled after 512 queries or on OOM/timeout) so Z3 contexts do not share process-wide state across threads while avoiding per-query process spawn. Each query runs in a fresh `Z3_context` via statically linked vendored Z3 (`z3-sys`), with a persistent per-worker watchdog (`Z3_interrupt` then `_exit(124)`). The first build compiles Z3 from source (needs CMake 3.26+, Python 3, and a C++20 compiler) and takes several minutes. Check manifest verdicts before changing solver versions or limits.
- `value.rs`: runtime values, exact rationals (never floats), dates as days since 1970, JSON in and out.
- `--profile`: `tracing` spans around each phase (`compile`, `load`, `parse`, `typecheck`, `analyze`, `encode.unit`, `solve`, `query`, `solver.answer`, `solver.worker`), exported by the vendored `otlp_json.rs` (from Strada's `example-rust`) to the local Strada project `local-stone`. Without the flag no subscriber is installed and spans cost nothing. Worker threads enter the caller's span; `stone __solve` workers get `TRACEPARENT`. How to read a profile: `docs/profiling.md`.

## Rules for contributors

- Exact arithmetic only (`num-rational`). No `f64` anywhere in semantics.
- No `unwrap()` on user input; report a `Diagnostic` with a span.
- Tests: `cargo test`. Prefer one test per feature that runs a whole `.stone` snippet through `compile_sources` and snapshots the output with `insta::assert_snapshot!` (inline snapshots). Review snapshot diffs before accepting.
- Examples live in `examples/`; their runs are `test` blocks in `tests.stone` files, which `tests/examples.rs` runs with every `test` block in `laws/*`.
- Keep files few and cohesive: one file per phase.
