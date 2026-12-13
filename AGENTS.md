# Stone

A small, Python-syntax language for **laws, contracts and norms**. Run a law on facts like a judge (`stone run`), and check it like a careful drafter (`stone check`): the checker finds conflicting rules, gaps, cycles and failed properties with the Z3 solver, and shows a concrete case for each.

Language reference: `docs/spec.md` (the contract between all phases). Copied designs: `docs/references.md` (Cedar, Ruff).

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
 out                       failed @check properties, with witnesses
     │                        │
     └──────────┬─────────────┘
                ▼
            main.rs (CLI: `stone run`, `stone check`)
```

- `diag.rs`: `Span`, `Diagnostic`, `SourceMap::render` (ariadne, no colors). Every phase reports `Diagnostic`s; none panics on bad input.
- `ast.rs`: untyped syntax tree. `ir.rs`: typed core IR; the only input of `eval` and `smt`.
- `eval.rs` and `smt.rs` implement the same semantics twice (concrete and symbolic), like Cedar's evaluator and SymCC. Keep them in sync: a rule group must mean the same in both (docs/spec.md section 5).
- The compiler validates call cycles after merging amendments. The checker analyzes definitions in the named files and encodes imported calls as needed.
- `stone check` starts one `stone __solve` child worker per active SMT-LIB query (one worker per core, with a 2 GB per-worker memory cap) so Z3 contexts do not share process-wide state. `smt.rs` evaluates each script with statically linked vendored Z3 (`z3-sys`) and decodes the answer. The first build compiles Z3 from source (needs CMake 3.26+, Python 3, and a C++20 compiler) and takes several minutes. Check manifest verdicts before changing solver versions or limits.
- `value.rs`: runtime values, exact rationals (never floats), dates as days since 1970, JSON in and out.

## Rules for contributors

- Exact arithmetic only (`num-rational`). No `f64` anywhere in semantics.
- No `unwrap()` on user input; report a `Diagnostic` with a span.
- Tests: `cargo test`. Prefer one test per feature that runs a whole `.stone` snippet through `compile_sources` and snapshots the output with `insta::assert_snapshot!` (inline snapshots). Review snapshot diffs before accepting.
- Examples live in `examples/`; each `.stone` has a `.json` input next to it, and `tests/examples.rs` runs them all.
- Keep files few and cohesive: one file per phase.
