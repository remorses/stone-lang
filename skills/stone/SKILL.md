---
name: stone
repo: remorses/stone-lang
description: >
  Write, run, and verify custom laws, contracts, and norms in Stone (.stone files)
  with stone run, stone check, and stone test.
---

# Stone

Language for formalizing custom laws, contracts, and norms, evaluating facts (`stone run`), and checking rules and properties with Z3 (`stone check`).

## Docs

Start from the published docs (append `.md` to any `stonelang.org` page for raw markdown):

- Docs index: https://stonelang.org/llms.txt
- Quickstart: https://stonelang.org/docs/quickstart.md
- Writing a law: https://stonelang.org/docs/guides/writing-a-law.md
- Contracts: https://stonelang.org/docs/guides/contracts.md
- Properties and Z3 checks: https://stonelang.org/docs/guides/checks.md
- Reading `stone check` and `@expect`: https://stonelang.org/docs/guides/checking.md
- CLI reference: https://stonelang.org/docs/reference/cli.md

Note on release syntax: newer Stone builds use `test name(...):` for symbolic Z3 properties (and remove `explore`), while older releases and published docs may still show `@check def name(...):`. Match what your installed `stone` accepts (`stone --help` prints flags and exits 2).

## Workflow

1. Create `.stone` files in your project directory for your facts (`class`), rules (`def` with `rule` / `beats`), concrete cases (`test "label":`), and symbolic properties.
2. Verify with `stone test`, `stone check <file.stone>`, and `stone run <file.stone> <fn> --input facts.json --trace`.
3. Optional: if your law or contract depends on an existing statute, check `stone std <keyword>` to import a bundled `std.law.*` module offline instead of re-encoding it from scratch.
4. Optional: to contribute another nation's or state's laws to the repository standard library (`std/law/<country>/...`), follow https://raw.githubusercontent.com/remorses/stone-lang/main/std/README.md.
