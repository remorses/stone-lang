# Would a federal WARN screen miss a California mass layoff?

**Yes.** Stone finds `losses = 50` at a site with 200 employees. California counts 50 layoffs. Federal WARN requires at least 33% of this workforce, or 66 people. At 500 losses the federal percentage test no longer applies.

Run from `examples/`:

```sh
../target/debug/stone check policy/layoffs
../target/debug/stone test policy/layoffs/tests.stone
```

Stone proves the reverse implication **for this scenario**: one California site, stable full-time staff with a year of service, one round of permanent layoffs, no closure or exceptions. The example compares thresholds, not notice compliance.

Sources: [29 USC §2101](https://www.govinfo.gov/content/pkg/USCODE-2023-title29/html/USCODE-2023-title29-chap23-sec2101.htm) and [California EDD’s comparison of WARN laws](https://edd.ca.gov/en/jobs_and_training/layoff_services_warn/).
