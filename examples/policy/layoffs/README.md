# Would federal WARN notice cover every California mass layoff?

**No.** Stone finds `losses = 50` at a site with 200 employees. Cal-WARN (Lab. Code §1401(a)) requires 60 days' notice for 50 layoffs. Federal WARN (29 USC §2102(a)) requires notice only for at least 33% of this workforce, or 66 people. At 500 losses the federal percentage test no longer applies.

The [tests](tests.stone) call the notice duties of the standard library directly: `warn_notice` from [`s2102`](../../../std/law/us/usc/t29/s2102.stone) and `cal_warn_notice` from [`s1400`](../../../std/law/us/ca/lab/s1400.stone). Run from `examples/`:

```sh
../target/debug/stone check policy/layoffs
../target/debug/stone test policy/layoffs/tests.stone
```

```text
expected check-failed in `federal_notice_whenever_cal_warn_requires_it` (policy/layoffs/tests.stone:36): At a 200-person site, Cal-WARN counts 50 layoffs but federal WARN needs 66 (33%).
  witness: losses = 50
proved: cal_warn_notice_whenever_federal_warn_requires_it
6 queries: 5 proved, 1 failed, 0 unknown; 1 expected, 0 unexpected
```

Stone proves the reverse **for this scenario**: one California site, stable full-time staff with a year of service, one round of permanent layoffs, no closure or exceptions. The tests compare who must give notice, not the timing, contents or recipients of the notice.

Sources: [29 USC §2101](https://www.govinfo.gov/content/pkg/USCODE-2023-title29/html/USCODE-2023-title29-chap23-sec2101.htm), [29 USC §2102](https://www.govinfo.gov/content/pkg/USCODE-2024-title29/html/USCODE-2024-title29-chap23-sec2102.htm), [Lab. Code §1401](https://leginfo.legislature.ca.gov/faces/codes_displaySection.xhtml?lawCode=LAB&sectionNum=1401) and [California EDD’s comparison of WARN laws](https://edd.ca.gov/en/jobs_and_training/layoff_services_warn/).
