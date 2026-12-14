# Stone standard library

`std.law` contains the laws bundled with your Stone binary. No download or project setup is required.

```python
from std.law.us.ca.lab.s515 import exempt_salary_floor

test "California executive salary threshold, 2026":
    assert exempt_salary_floor(2026) == $70_304
```

Save this as `pay.stone` and run `stone test pay.stone`. To browse the library:

```bash
stone std                         # list every path and title
stone std WARN                    # find both layoff laws
stone std std.law.us.ca.lab.s515  # print the source in your binary
```

## What ships

- [California](law/us/ca/): final pay, vacation, salary thresholds, worker classification, layoffs, arbitration and restraints on work.
- [US Code, title 29](law/us/usc/t29/) and [federal regulations](law/us/cfr/t29/): wages, overtime, FMLA leave, WARN and ADEA releases.
- [US Code, title 42](law/us/usc/t42/): Title VII employer coverage, refusal to hire and discrimination damages.
- [Italian Civil Code](law/it/cc/art2125.stone): post-employment restraints.
- [Italian income tax](law/it/tuir/), 2025-2026: IRPEF brackets, family, work and expense detractions, the ceiling above €75,000, fringe benefits and the municipal surcharge.
- [Employment example](../examples/contracts/employment/README.md): one agreement imports both jurisdictions.

Only the modules under `std/` ship in the binary. The [law packs](../laws/) are separate projects. Review the dates and assumptions before applying any rule.

## Adding laws

Replace each dot in the import path with `/` and append `.stone`. For example, `std.law.us.ca.lab.s515` maps to [std/law/us/ca/lab/s515.stone](law/us/ca/lab/s515.stone) from the repository root.

Use the country code, then the state if applicable, then the official citation. `std.law.us.ca.lab.s515` is California Labor Code §515. `std.law.us.cfr.t29.p541` is 29 CFR part 541. Use `s227_3` for §227.3 and `cases/` for decisions. A new state can start at `std/law/us/ny/`.

Put reusable definitions in `std/law/`. Import other laws by their full paths. Keep fact patterns, contracts and their tests in `examples/`. Rebuild with `cargo build`, then run `target/debug/stone check std`.
