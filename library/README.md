# Codex

Codex is Stone's built-in law library. A codex is a collection of laws, like the Roman Codex Justinianus. Every Stone binary includes its own snapshot. No download or project setup is required.

```python
from codex.us.ca.lab.s515 import exempt_salary_floor

test "California executive salary threshold, 2026":
    assert exempt_salary_floor(2026) == $70_304
```

Save this as `pay.stone` and run `stone test pay.stone`. To browse the library:

```bash
stone codex                       # list every path and title
stone codex WARN                  # find both layoff laws
stone codex codex.us.ca.lab.s515  # print the source in your binary
```

## What ships

- [California](codex/us/ca/): final pay, vacation, salary thresholds, worker classification, layoffs, arbitration and restraints on work.
- [US Code, title 29](codex/us/usc/t29/) and [federal regulations](codex/us/cfr/t29/): wages, overtime, FMLA leave, WARN and ADEA releases.
- [US Code, title 42](codex/us/usc/t42/): Title VII employer coverage, refusal to hire and discrimination damages.
- [Italian Civil Code](codex/it/cc/art2125.stone): post-employment restraints.
- [Employment example](../examples/contracts/employment/README.md): one agreement imports both jurisdictions.

Only the modules under `library/codex/` ship in the binary. The [law packs](../laws/) are separate projects. Review the dates and assumptions before applying any rule.

## Adding laws

Use the country code, then the state if applicable, then the official citation. `codex.us.ca.lab.s515` is California Labor Code §515. `codex.us.cfr.t29.p541` is 29 CFR part 541. Use `s227_3` for §227.3 and `cases/` for decisions. A new state can start at `us/ny/`.

Put reusable definitions in `library/codex/`. Import other Codex modules by their full paths. Keep fact patterns, contracts and their tests in `examples/`. Rebuild with `cargo build`, then run `target/debug/stone check library --root library`.
