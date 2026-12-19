# A California manager agreement and the laws that override it

Example Labs hires a California operations manager at **$104,000 a year**. The [agreement](manager.stone) reads like the contract: one function per clause, each with the clause text as its quote. Two files add the law to the clauses with `@amends`, the way a court reads a void clause out of a contract:

| Clause | Law that overrides it |
| --- | --- |
| §2 exempt from overtime | 29 USC §§207(a)(1), 213(a)(1) in [federal.stone](federal.stone); Lab. Code §515(a) in [california.stone](california.stone) |
| §3(b) vacation earned only on the anniversary | Lab. Code §227.3 and Suastez: void |
| §4 no work for clients after leaving | Bus. & Prof. Code §16600(a) and Edwards: void |
| §5 separation release | 29 USC §626(f)(1), for ADEA claims |
| §6 arbitration | Armendariz |

The signed offer (`OFFER`) pays a fixed salary, has no restricted period and no anniversary condition, and both parties arbitrate with every remedy. Its release is the **individual form**: 21 days to consider and no group information.

## Check the offer before anyone signs

The company wants to reuse the individual release in a group layoff.

```bash
cd examples
stone check contracts/employment --at 2026-01-01
```

```text
expected void in `vacation_pay_at_exit` (contracts/employment/manager.stone:85): Lab. Code §227.3 bars forfeiting vested vacation, and vacation vests as the work is done (Suastez), so the law beats this clause whenever it applies.
  why: rule "Lab. Code §227.3" beats it whenever it applies
expected void in `client_service_ban` (contracts/employment/manager.stone:93): Bus. & Prof. Code §16600(a) voids every restraint on an employee's lawful profession, however narrow (Edwards), and no sale of a business is involved, so the law beats this clause whenever it applies.
  why: rule "Bus. & Prof. Code §16600(a)" beats it whenever it applies
expected void in `client_solicitation_ban` (contracts/employment/manager.stone:103): Bus. & Prof. Code §16600(a) voids every restraint on an employee's lawful profession, however narrow (Edwards), and no sale of a business is involved, so the law beats this clause whenever it applies.
  why: rule "Bus. & Prof. Code §16600(a)" beats it whenever it applies
expected check-failed in `offer_releases_adea_claims` (contracts/employment/tests.stone:93): The signed form gives 21 days and no written group information. In a group termination program §626(f)(1)(F)(ii) asks for 45 days and (H) for that information, so the release cannot waive ADEA claims.
  witness: req = Request(group_program=True, understandable=True, knowing_and_voluntary=True)
proved: manager_is_exempt
proved: group_offer_releases_adea_claims
proved: group_minimums_cover_individual
45 queries: 41 proved, 4 failed, 0 unknown; 4 expected, 0 unexpected
```

- **Void clauses.** §3(b) and §4 are beaten by the law whenever they apply. `@expect("void", reason)` on each clause records why.
- **The layoff.** The witness is a group termination program. `GROUP_OFFER` in the [tests](tests.stone) gives 45 days and the written group information. Its release holds whenever it is written to be understood and the waiver is knowing and voluntary.
- **The salary.** $104,000 passes the federal salary test and the California floor of 2026.

Without `--at`, the check also reports the years outside 2025-2027, where std has no California minimum wage. `overtime_exempt` accepts that finding with `@expect("precondition", reason)`.

## Run the release from Oubre

Dolores Oubre had 14 days to decide. Her release did not name the Age Discrimination in Employment Act (ADEA) or give her seven days to revoke. The Supreme Court held that keeping the severance money did not cure those defects.

```bash
stone run contracts/employment/manager.stone adea_claim_released --input contracts/employment/oubre.json --trace
```

```text
contracts.employment.manager.adea_claim_released(t=Terms(annual_salary=104000, daily_rate=None, vacation_hours=120, vacation_on_anniversary=False, …), req=Request(group_program=False, understandable=True, knowing_and_voluntary=True)) = False
  applicable: "Manager §5", "29 USC §626(f)(1)"
  by "29 USC §626(f)(1)": "An individual may not waive any right or claim under this chapter unless the waiver is knowing and voluntary."
  std.law.us.usc.t29.s626.waiver_barred(r=Release(names_adea=False, covers_future_claims=False, additional_value=True, written_advice_to_c…), req=Request(group_program=False, understandable=True, knowing_and_voluntary=True)) = True
    applicable: "29 USC §626(f)(1)(B)", "29 USC §626(f)(1)(F)(i)", "29 USC §626(f)(1)(G)"
    by "29 USC §626(f)(1)(B)": "a waiver may not be considered knowing and voluntary unless at a minimum [...] the waiver specifically refers to rights or claims arising under this chapter"
    by "29 USC §626(f)(1)(F)(i)": "a waiver may not be considered knowing and voluntary unless at a minimum [...] the individual is given a period of at least 21 days within which to consider the agreement"
    by "29 USC §626(f)(1)(G)": "a waiver may not be considered knowing and voluntary unless at a minimum [...] the agreement provides that for a period of at least 7 days following the execution of such agreement, the individual may revoke the agreement, and the agreement shall not become effective or enforceable until the revocation period has expired"
false
```

The [input](oubre.json) is the signed offer with Oubre's release terms. The opinion establishes less than seven days to revoke, not an exact number; the input uses zero. Whether the release was written to be understood and the waiver was knowing and voluntary are findings (`Request`), not terms of the release. Meeting the minimums of §626(f)(1) is not enough on its own.

## Court decisions as tests

Each test in [tests.stone](tests.stone) changes the disputed terms of the offer with `replace()` and checks the effect on the clause, with `cites()` for the provision that decided it. These are clause comparisons, not reconstructions of the lawsuits or damages.

| Decision | Effect on the clause | Limit |
| --- | --- | --- |
| [Helix v. Hewitt (US 2023)](https://www.supremecourt.gov/opinions/22pdf/21-984_j426.pdf) | $963 a day with no weekly guarantee is not a salary, so §2 cannot make the manager exempt. | A classification decision. The day rate itself was lawful. No overtime damages. |
| [Suastez v. Plastic Dress-Up (Cal. 1982)](https://scocal.stanford.edu/opinion/suastez-v-plastic-dress-co-28304/) | A manager who leaves halfway through the year keeps 60 hours: $3,000 at $50 an hour. | Illustrative amount. [California vacation guidance](https://www.dir.ca.gov/dlse/faq_vacation.htm). |
| [Edwards v. Arthur Andersen (Cal. 2008)](https://scocal.stanford.edu/opinion/edwards-v-arthur-andersen-33130) | An 18-month ban on serving former clients is void, also without the solicitation ban. | No ruling on staff recruiting or trade secrets. |
| [Oubre v. Entergy (US 1998)](https://www.govinfo.gov/content/pkg/USREPORTS-522/pdf/USREPORTS-522-422.pdf) | The release does not waive the ADEA claim: §626(f)(1)(B), (F)(i) and (G). | Other claims and restitution are separate questions. |
| [Armendariz v. Foundation Health (Cal. 2000)](https://scocal.stanford.edu/opinion/armendariz-v-foundation-health-psychcare-services-inc-32092/) | Arbitration that binds only the employee is void as a whole. A limit to back pay is void. | When both parties are bound, the model strikes the remedy limit and keeps arbitration (at 124); the court may also refuse an agreement with several unlawful terms. |

## The separation

[separation.stone](separation.stone) holds the facts of the separation and the duties that follow. A manager discharged on December 21 who signs on December 24 can revoke through December 31; the release takes effect on January 1. Final wages are still due on December 21.

## Scope of the library

- [Federal salary tests](../../../std/law/us/cfr/t29/p541.stone): see the [DOL salary rule](https://www.dol.gov/agencies/whd/fact-sheets/17g-overtime-salary) and [California's 2026 salary floor](https://www.dir.ca.gov/DIRNews/2025/2025-118.html). The manager performs [executive duties](https://www.dol.gov/agencies/whd/fact-sheets/17b-overtime-executive) as a fact. A job title alone cannot establish that.
- [Federal releases](../../../std/law/us/usc/t29/s626.stone) apply [29 USC §626(f)(1)](https://www.law.cornell.edu/uscode/text/29/626) to a covered worker aged 40 or older outside settlement of a filed charge or suit. Meeting the minimums does not make a waiver knowing and voluntary.
- [California arbitration](../../../std/law/us/ca/cases/armendariz.stone), [vacation](../../../std/law/us/ca/lab/s227_3.stone) and [restraints](../../../std/law/us/ca/bpc/s16600.stone).

**Stone checks structured facts.** A person decides what the prose means and whether findings such as an understandable release hold.

```bash
stone test contracts/employment/tests.stone
stone check contracts/employment
```
