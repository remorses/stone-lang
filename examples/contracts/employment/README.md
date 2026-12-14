# A judge in your pocket: can we reuse this severance form?

Example Labs hires a California operations manager at **$104,000 a year**. The [agreement](manager.stone) covers overtime, vacation, client work after departure and arbitration. At separation, the company offers eight extra weeks of pay for a release of existing claims.

The company wants to use its individual release in a group layoff. Check the draft before anyone signs:

```bash
cd examples
stone check contracts/employment --at 2026-01-01
```

```text
expected check-failed in `reuse_individual_form` (contracts/employment/manager.stone:96): An individual form gives only 21 days. A group termination program requires 45 under §626(f)(1)(F)(ii).
  witness: group = True
proved: manager_terms_pass
proved: narrow_bans_are_still_void
proved: final_pay_cannot_wait_for_release
explore contracts.employment.manager.qualifying_salary minimum: explored: $70,304 (witness: salary = $70,304)
explore contracts.employment.manager.qualifying_salary maximum: explored: unbounded
23 queries: 20 proved, 1 failed, 0 unknown, 2 explored; 1 expected, 0 unexpected
```

`@expect` records the deliberate mistake. The corrected `agreement(group)` gives workers **45 days and written disclosures** for a group program. The [tests](tests.stone) show why changing the deadline alone fails. `manager_terms_pass` checks both versions against the encoded requirements.

The reverse works under these assumptions. [§626](../../../library/codex/us/usc/t29/s626.stone) proves that any form meeting the group requirements also meets the individual minimums when the other facts stay fixed.

Change `--at` to `2027-01-01`. The minimum salary for this executive rises to **$72,384**. The [separation schedule](separation.stone) also checks every allowed signature date. A manager discharged on December 21 who signs on December 24 can revoke through December 31. Final wages are still due on December 21.

## Try the release from Oubre

Dolores Oubre had 14 days to decide. Her release did not name the Age Discrimination in Employment Act (ADEA) or give her seven days to revoke. The Supreme Court held that keeping the severance money did not cure those defects.

```bash
stone run contracts/employment/manager.stone codex.us.usc.t29.s626.release_defects --input contracts/employment/oubre.json
```

```json
{
  "eeoc_interference": false,
  "future_claims": false,
  "invalid_revocation": true,
  "missing_disclosures": false,
  "no_adea_reference": true,
  "no_counsel_advice": false,
  "no_extra_value": false,
  "too_little_time": true,
  "unclear_writing": false
}
```

The [input](oubre.json) isolates those three defects. It assumes other terms pass and uses zero for no revocation window. The opinion establishes less than seven days, not an exact number. To test a revision, change `names_adea` and `effective_after_revocation_period` to `true`, `consideration_days` to 21 and `revocation_days` to 7.

## Five decisions as regression tests

Each test changes the disputed terms of the manager agreement. These are clause comparisons, not reconstructions of the lawsuits or damages.

| Decision | What Stone flags | Limit |
| --- | --- | --- |
| [Edwards v. Arthur Andersen (Cal. 2008)](https://scocal.stanford.edu/opinion/edwards-v-arthur-andersen-33130) | The 18-month ban on services to former clients is void even without the 12-month client solicitation ban. | No ruling on staff recruiting or trade secrets. |
| [Armendariz v. Foundation Health (Cal. 2000)](https://scocal.stanford.edu/opinion/armendariz-v-foundation-health-psychcare-services-inc-32092/) | Mandatory arbitration limited relief to back pay and bound only employees. | The court refused to enforce the arbitration agreement. The model flags both defects but leaves severability to the court. |
| [Suastez v. Plastic Dress-Up (Cal. 1982)](https://scocal.stanford.edu/opinion/suastez-v-plastic-dress-co-28304/) | Requiring employment on the anniversary forfeits earned vacation. Half a year on this offer costs the worker 60 hours at $50, or $3,000. | Illustrative amount, not the award. [California vacation guidance](https://www.dir.ca.gov/dlse/faq_vacation.htm). |
| [Helix v. Hewitt (US 2023)](https://www.supremecourt.gov/opinions/22pdf/21-984_j426.pdf) | Even $963 per day without a weekly guarantee fails the federal salary-basis test. | A classification decision. The day rate itself was lawful. No calculation of overtime damages. |
| [Oubre v. Entergy (US 1998)](https://www.govinfo.gov/content/pkg/USREPORTS-522/pdf/USREPORTS-522-422.pdf) | The release cannot bar the ADEA claim for the reasons above. | Other claims and restitution are separate questions. |

## Scope of the library

- [Federal salary tests](../../../library/codex/us/cfr/t29/p541.stone) also serve the `us-labor-benefits` pack. See the [DOL salary rule](https://www.dol.gov/agencies/whd/fact-sheets/17g-overtime-salary), [29 CFR §541.604(b)](https://www.govinfo.gov/content/pkg/CFR-2023-title29-vol3/pdf/CFR-2023-title29-vol3-sec541-604.pdf) and [California's 2026 salary floor](https://www.dir.ca.gov/DIRNews/2025/2025-118.html). Assume the manager performs [executive duties](https://www.dol.gov/agencies/whd/fact-sheets/17b-overtime-executive). A job title alone cannot establish that.
- [Federal releases](../../../library/codex/us/usc/t29/s626.stone) apply [29 USC §626(f)](https://www.eeoc.gov/statutes/age-discrimination-employment-act-1967) to a covered worker aged 40 or older outside settlement of a filed charge or suit.
- [California arbitration and vacation](../../../library/codex/us/ca/cases/armendariz.stone) use the decisions above and [Labor Code §227.3](../../../library/codex/us/ca/lab/s227_3.stone). The client restrictions use the existing [§16600 library](../../../library/codex/us/ca/bpc/s16600.stone).

**Stone checks structured facts.** A reviewer must decide what the prose means and whether facts such as adequate discovery or understandable disclosures hold. Passing these checks does not establish that the whole contract is enforceable.

```bash
stone test contracts/employment/tests.stone
stone check contracts/employment
```
