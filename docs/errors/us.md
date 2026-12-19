# US federal and California findings

**24 findings: 20 confirmed, 4 corrected.** The corrections concern amendment history, examples and scope.

These are examples from `stone check`, not reports of disputes. We checked the federal references against the linked GovInfo editions and the [House US Code through Public Law 119-154, December 2, 2026](https://uscode.house.gov/download.html). We also screened [Public Laws 119-155 through 119-162](https://www.archives.gov/federal-register/laws/current.html) for changes to these provisions. Historical examples use the law for the year shown.

**What Stone checks.** We transcribed the printed addresses and relevant target paragraphs. Stone finds a case that needs the reference and checks whether the address supplies the named rule. It does not interpret English or decide what a court would substitute. A broken citation does not prove a wrong payment.

**Prior reports.** Several defects already appear in the Code editors' notes. [Lean US Law's reference list](https://github.com/lexifina/lean-us-law/blob/main/results/by-family/reference.csv) also flags 26 USC §§163(m), 168(b)(5), 265(b)(3)(C)(ii)(III) and 280C(c)(3), the three missing agricultural wage references, and 42 USC §§1382a(a)(1)(B) and 18022(b)(4)(F). These are reproductions, not claims of first discovery.

```sh
stone check std/law/us
```

## Tax references after amendments

`std/law/us/usc/t26/tax_references.stone` transcribes 10 references in the [2024 Internal Revenue Code](https://www.govinfo.gov/content/pkg/USCODE-2024-title26/html/USCODE-2024-title26.htm), and `std/law/us/usc/t26/tests.stone` checks them against the [House Code through Pub. L. 119-154](https://uscode.house.gov/download.html). **Seven current citation defects**, two historical defects and one expired election. Unless otherwise noted, the amending sections below refer to [Pub. L. 115-97](https://www.govinfo.gov/content/pkg/PLAW-115publ97/html/PLAW-115publ97.htm).

### The construction-period reference points to wine

**Corrected amendment history. Wrong target.** [§312(n)(1)(C)](https://uscode.house.gov/us/usc/t26/s312/), `construction_period`: `witness: carrying_charges = $0.01`.

For corporate earnings and profits, §312 defines the construction period by reference to the production period in [§263A(f)(4)(B)](https://uscode.house.gov/us/usc/t26/s263A/). Section 13801(a)(1) moved the dates to **(5)(B)**. The old address first held a sunset clause. [Pub. L. 116-260, div. EE §106(a)](https://www.govinfo.gov/content/pkg/PLAW-116publ260/html/PLAW-116publ260.htm) then put **“wine (as described in section 5041(a))”** there for interest costs paid or accrued after 2020.

### An unused research credit when a corporation dissolves

**Corrected example. Wrong target.** [§196(c)(4)](https://uscode.house.gov/us/usc/t26/s196/), `unused_research_credit`: `witness: unused = $0.01, elected_reduction = True`.

Section 196(b) lets a corporation that ceases to exist claim a deduction for qualifying unused credits before the usual [20-year carryforward](https://uscode.house.gov/us/usc/t26/s39/) ends. Which credits qualify? Section 196(c)(4) excludes credits determined under [§280C(c)(3)](https://uscode.house.gov/us/usc/t26/s280C/). For amounts paid or incurred in tax years beginning after 2021, §13206(d)(2)(C) and (e) moved the reduced-credit election to **(c)(2)** and controlled groups to **(c)(3)**.

### The second wrong turn in the same chain

**Wrong target. Current defect.** [§280C(c)(3)](https://uscode.house.gov/us/usc/t26/s280C/), `controlled_group_link`: `witness: members = 2`.

Under “Controlled groups” the entire instruction reads: “Paragraph (3) of subsection (b) shall apply for purposes of this subsection.” Section 13401(b) moved controlled groups to **(b)(4)** and put the election to reduce the §45C clinical testing credit in **(b)(3)**. [Pub. L. 119-21 §70302(b)(2)(B)](https://www.govinfo.gov/content/pkg/PLAW-119publ21/html/PLAW-119publ21.htm) rewrote (c)(1), leaving both references unchanged.

### One paragraph defines both the lender and the loan

**Wrong target. Historical defect, 2021–25 discharges.** [Former §108(f)(5)(B)](https://www.govinfo.gov/content/pkg/USCODE-2024-title26/html/USCODE-2024-title26-subtitleA-chap1-subchapB-partIII-sec108.htm), `private_loan_discharge`: `witness: year = 2021, for_services = False`.

[Pub. L. 117-2 §9675](https://www.govinfo.gov/content/pkg/PLAW-117publ2/html/PLAW-117publ2.htm) cited TILA §140(a)(7) for both the **loan** and, in the services exception, the **lender**. But [Pub. L. 115-174 §601(a)(1)(A)](https://www.govinfo.gov/content/pkg/PLAW-115publ174/html/PLAW-115publ174.htm) had already moved the lender to (7) and the loan to (8) in [15 USC §1650(a)](https://uscode.house.gov/us/usc/t15/s1650/). For discharges after 2025, [Pub. L. 119-21 §70119](https://www.govinfo.gov/content/pkg/PLAW-119publ21/html/PLAW-119publ21.htm) replaced the exclusion with a death or disability provision. [§108(f)(5)(B)(ii)](https://uscode.house.gov/us/usc/t26/s108/) now cites all of §140(a).

### A disclosure test with no subparagraph A

**Missing target. Current defect.** [§163(m)](https://uscode.house.gov/us/usc/t26/s163/), `interest_disclosure_test`: `witness: interest = $0.01, disclosed = False`.

Section 163(m) denies a deduction for interest attributable to a reportable transaction understatement if the requirement of [§6664(d)(2)(A)](https://uscode.house.gov/us/usc/t26/s6664/) is not met. [Pub. L. 111-152 §1409(c)(2)](https://www.govinfo.gov/content/pkg/PLAW-111publ152/html/PLAW-111publ152.htm) put an undivided economic-substance exception at (2). The disclosure requirement is **(3)(A)**.

### A depreciation election with only one working route

**Missing target. Current defect.** [§168(b)(5)](https://uscode.house.gov/us/usc/t26/s168/), `depreciation_election`: `witness: straight_line = False`.

The straight-line election still points to (3)(D). For 150% declining balance, the same sentence points to **(2)(D)**, but §13203(b) moved the election to **(2)(C)**. The latter still directs taxpayers back to (5).

### The municipal bond test stops two paragraphs early

**Missing target. Current defect.** [§265(b)(3)(C)(ii)(III)](https://uscode.house.gov/us/usc/t26/s265/), `refunding_definition`: `witness: days_before = 0`.

An issuer forecasts $10 million plus $1 million to replace $1 million redeemed the same day. To exclude that refunding from the small-issuer count it must check [§149(d)(5)](https://uscode.house.gov/us/usc/t26/s149/). The subsection ends at **(3)**. Section 13532(b)(1) moved the test to **(2)**: more than 90 days in advance. The model also checks day 90 and a refund exceeding outstanding principal by $1.

### A dividend definition leads to undistributed gains

**Wrong target. Current defect.** [§291(d)](https://uscode.house.gov/us/usc/t26/s291/), `reit_reduction`: `witness: difference = $0.01, paid_out_of_difference = $0.01`.

A real estate investment trust pays the entire §291(a)(1) difference as a capital gain dividend. The cited definition, [§857(b)(3)(C)](https://uscode.house.gov/us/usc/t26/s857/), now deals with **undistributed** gains. Section 13001(b)(2)(K)(i) moved the dividend definition to **(B)**.

### The home construction exception was repaired

**Missing target. Historical defect.** [§56(a)(3)](https://uscode.house.gov/us/usc/t26/s56/), `amt_contract_reference`: `witness: year = 2024, units = 1`.

A single-unit project with 80% qualifying costs meets the home construction definition. Section 13102(d)(2) moved it from §460(e)(6) to **(5)**. The alternative minimum tax text still cited (6). [Pub. L. 119-21 §70430](https://www.govinfo.gov/content/pkg/PLAW-119publ21/html/PLAW-119publ21.htm) corrected the citation to [§460(e)(4)](https://uscode.house.gov/us/usc/t26/s460/) and broadened the exception to residential construction, dropping the four-unit limit. This applies to contracts entered into in tax years beginning after July 4, 2025 (from 2026 for calendar-year taxpayers).

### An expired music election points to a receipts test

**Wrong target. False alarm for new elections.** [§167(g)(8)(C)(ii)(II)](https://uscode.house.gov/us/usc/t26/s167/), `music_exception`: `witness: simplified = True, creative_expenses = False, section_197 = False`.

Section 13102(b)(1) moved the simplified procedures from [§263A(i)(2)](https://uscode.house.gov/us/usc/t26/s263A/) to **(j)(2)**. The old address now contains a gross receipts rule. But §167(g)(8)(E) already barred elections for tax years beginning after 2010. The isolated clause fails, not a current election.

## Five references affected by one wage amendment

Compare [§206(a) in 2006](https://www.govinfo.gov/content/pkg/USCODE-2006-title29/html/USCODE-2006-title29-chap8-sec206.htm) and [in 2024](https://www.govinfo.gov/content/pkg/USCODE-2024-title29/html/USCODE-2024-title29-chap8-sec206.htm). [Pub. L. 110-28 §8103(c)(1)–(2)](https://www.govinfo.gov/content/pkg/PLAW-110publ28/html/PLAW-110publ28.htm) struck FLSA §§5 and 8, deleted American Samoa's paragraph (3) and moved seamen and agriculture up one place on July 24, 2007. `std/law/us/usc/t29/wage_references.stone` and its tests in `std/law/us/usc/t29/tests.stone` check five provisions, not five individual citations: §213(e) cites the same paragraph twice.

All five remain in the House Code through **Pub. L. 119-154 (December 2, 2026)**: [§206](https://uscode.house.gov/us/usc/t29/s206/), [§213](https://uscode.house.gov/us/usc/t29/s213/index.html), [§214](https://uscode.house.gov/us/usc/t29/s214/) and [§216](https://uscode.house.gov/us/usc/t29/s216/). The editors flag all five under *References in Text*.

### The agricultural wage exclusion

**Missing target. Same wage floor.** §206(b), `extended_coverage_exclusion`: `witness: on = 2007-07-24`.

The extended-coverage rule still says “other than an employee to whom subsection (a)(5) applies.” Both §206(b) and the agricultural provision now at (a)(4) have used (a)(1) since 1978. The citation does not change the [ordinary federal minimum](https://www.dol.gov/agencies/whd/minimum-wage/faq).

### The small-farm test

**Corrected scope. Missing target.** [§213(c)(1)(A)(ii)](https://www.govinfo.gov/content/pkg/USCODE-2024-title29/html/USCODE-2024-title29-chap8-sec213.htm), `small_farm_wage_reference`: `witness: age = 10, peak_quarter_days = 500`.

For nonhazardous work outside school hours with parental consent, the under-12 exception asks whether **none** of the farm's employees must receive the §206(a)(5) rate because of §213(a)(6)(A). The rate moved to (4). In this single-employer example, exactly 500 agricultural man-days in the busiest quarter of the preceding calendar year passes the [employer size test](https://www.govinfo.gov/content/pkg/CFR-2025-title29-vol3/xml/CFR-2025-title29-vol3-sec780-305.xml). [DOL Fact Sheet 40](https://www.dol.gov/agencies/whd/fact-sheets/40-child-labor-farms) asks whether any employee is subject to the minimum wage. This is not a general permission to employ a child.

### The student certificate percentage

**Missing target. Regulation supplies the base.** [§214(b)(2)](https://www.govinfo.gov/content/pkg/USCODE-2024-title29/html/USCODE-2024-title29-chap8-sec214.htm), `certificate_base_exists`: `witness: on = 2008-07-24`.

For a full-time agricultural student under a special certificate, compare $1.30 with 85% of the rate in **§206(a)(5)**. [29 CFR §519.6(b)](https://www.govinfo.gov/content/pkg/CFR-2025-title29-vol3/xml/CFR-2025-title29-vol3-sec519-6.xml) uses the applicable FLSA §6 minimum. On the witness date, 85% of $6.55 is $5.5675 before rounding, not $1.30.

### An overtime delegation now points to seamen

**Wrong target. Former mechanism abolished.** [§213(e)](https://www.govinfo.gov/content/pkg/USCODE-2024-title29/html/USCODE-2024-title29-chap8-sec213.htm), `overtime_delegation`: `witness: on = 2007-07-24`.

The overtime rule refers twice to §206(a)(3), for the Secretary's rate-setting authority and “the factors set forth” there. Even in 2006, (3) referred to the committee process rather than listing economic factors. Today it covers seamen. [DOL](https://www.dol.gov/agencies/whd/state/minimum-wage/american-samoa) describes statutory industry rates for American Samoa under §8103(b), as amended, and ordinary overtime for covered workers subject to exceptions. The mismatch does not give seamen a new exemption. They have a separate one in §213(b)(6).

### A historical defense needs a historical lookup

**Corrected witness. No new defense shown.** [§216(d)(3)](https://www.govinfo.gov/content/pkg/USCODE-2024-title29/html/USCODE-2024-title29-chap8-sec216.htm), `historical_possession`: `witness: lookup = 2007-07-24`.

This savings clause concerns work in a “possession named in section 206(a)(3)” **before** the Secretary established a rate applicable to that work. The 2006 text names American Samoa. Its replacement names no possession. The witness dates the change in the lookup only. Indeed, §8103(b)(2)(A) already used the industry rates in 29 CFR part 697 on May 25, 2007.

## Health insurance: four different reference errors

`std/law/us/usc/t42/s18031.stone` and its tests in `std/law/us/usc/t42/tests.stone` check four citations already in [Pub. L. 111-148 §§1302, 1311 and 1401](https://www.govinfo.gov/content/pkg/PLAW-111publ148/html/PLAW-111publ148.htm). Compare the 2024 [§36B](https://www.govinfo.gov/content/pkg/USCODE-2024-title26/html/USCODE-2024-title26-subtitleA-chap1-subchapA-partIV-subpartC-sec36B.htm) and [§18031](https://www.govinfo.gov/content/pkg/USCODE-2024-title42/html/USCODE-2024-title42-chap157-subchapIII-partB-sec18031.htm). Neither [reconciliation in 2010](https://www.govinfo.gov/content/pkg/PLAW-111publ152/html/PLAW-111publ152.htm) nor [Pub. L. 119-21 §§71301–71305](https://www.govinfo.gov/content/pkg/PLAW-119publ21/html/PLAW-119publ21.htm) fixed the two tax references.

All four remain in the House Code through **Pub. L. 119-154 (December 2, 2026)**: [§36B](https://uscode.house.gov/us/usc/t26/s36B/), [§18022](https://uscode.house.gov/us/usc/t42/s18022/) and [§18031](https://uscode.house.gov/us/usc/t42/s18031/). The editors suggest all four corrections.

### The dental plan offered on the exchange

**Missing target. Separate offering recognized.** [§18022(b)(4)(F)](https://www.govinfo.gov/content/pkg/USCODE-2024-title42/html/USCODE-2024-title42-chap157-subchapIII-partA-sec18022.htm), `offered_plan_resolves`: `witness: offered = True, only_missing_benefit = True`.

A medical plan lacks only the required pediatric dental benefits offered separately on the same exchange. The protection points to §18031**(b)**(2)(B)(ii). Paragraph (b)(2) concerns merging exchanges and has no (B). The dental provision is at **(d)**(2)(B)(ii). [45 CFR §155.1065](https://www.govinfo.gov/content/pkg/CFR-2025-title45-vol2/xml/CFR-2025-title45-vol2-sec155-1065.xml) requires exchanges to allow qualifying dental offers. The family need not buy one for this protection to apply.

### The dental plan the family actually bought

**Missing target. Treasury applies the benefit.** §36B(b)(3)(E), `purchased_plan_resolves`: `witness: enrolled = True, pediatric_share = $0.01`.

Here enrollment matters. The statute finds ACA §1311(d)(2)(B)(ii), then asks for **(I)**. That clause has no subclauses. [26 CFR §1.36B-3(k)](https://www.govinfo.gov/content/pkg/CFR-2025-title26-vol1/xml/CFR-2025-title26-vol1-sec1-36B-3.xml) drops (I), though its parenthetical prints 42 USC **13031** instead of **18031**. Its example adds $20 of pediatric dental coverage to $600 of medical premiums. The resulting $620 is a premium, not the $605 credit.

### A wellness rebate points to genetic information

**Wrong target. Regulation repeats it.** §36B(b)(3)(C), `wellness_discount_reference`: `witness: participating_state = True, rebate = $0.01`.

The adjusted benchmark premium must disregard a demonstration discount. ACA §1201(3)–(4) put genetic information restrictions in PHSA §2705(d) and the demonstration in **(l)**, now [42 USC §300gg-4](https://uscode.house.gov/us/usc/t42/s300gg-4/). [26 CFR §1.36B-3(e)](https://www.govinfo.gov/content/pkg/CFR-2025-title26-vol1/xml/CFR-2025-title26-vol1-sec1-36B-3.xml) repeats both the instruction and the wrong (d). The rebate is hypothetical, not evidence that a state paid one.

### A coverage summary points to a discrimination rule

**Wrong target. Exchange rule uses the correct section.** §18031(c)(5), `portal_has_document_source`: `witness: qualified_plans = 1`.

The portal template must provide access to the uniform coverage outline. [PHSA §2716](https://uscode.house.gov/us/usc/t42/s300gg-16/) concerned salary discrimination even before ACA §10101(d) rewrote it to address highly compensated individuals. The same exchange statute, §18031(d)(4)(E), and [45 CFR §155.205(b)(1)(ii)](https://www.govinfo.gov/content/pkg/CFR-2025-title45-vol2/xml/CFR-2025-title45-vol2-sec155-205.xml) both name [§2715](https://uscode.house.gov/us/usc/t42/s300gg-15/) for the coverage document.

## Supplemental Security Income

### Even the suggested correction points too early

**Confirmed. Stale locator.** [§1382a(a)(1)(B)](https://www.govinfo.gov/content/pkg/USCODE-2024-title42/html/USCODE-2024-title42-chap7-subchapXVI-partA-sec1382a.htm), `optional_method_locator`: `witness: year = 2007`.

The [current text](https://uscode.house.gov/us/usc/t42/s1382a/) excludes “the second and third sentences following subsection (a)(11)”. An editorial note suggests **(15)**, the last numbered paragraph in [2006](https://www.govinfo.gov/content/pkg/USCODE-2006-title42/html/USCODE-2006-title42-chap7-subchapII-sec411.htm). [§8215(b)(2), (c)](https://www.govinfo.gov/content/pkg/PLAW-110publ28/html/PLAW-110publ28.htm) inserted joint ventures at **(16)** for 2007 onward. The unnumbered block now follows [that paragraph](https://uscode.house.gov/us/usc/t42/s411/). [SSA SI 00820.210](https://secure.ssa.gov/poms.nsf/lnx/0500820210) expressly bars the optional methods and uses actual net earnings. The locator is stale, not evidence of a wrong payment.

## California: the exception for hour 73 points to a government office

**Confirmed. Broken reference.** [8 CCR §11040](https://www.dir.ca.gov/t8/11040.html), Wage Order 4 §3(L), `refusal_exception_resolves`:

```text
witness: requested_hours = 73
```

An employer may not discipline a covered worker for refusing more than 72 hours in a workweek, except in an “emergency as defined in Section 2(D).” Section 2(D) defines **Division**, the Division of Labor Standards Enforcement. Both the July 2025 online text and the [DIR poster for January 2027](https://www.dir.ca.gov/IWC/IWCArticle04.pdf) print that reference.

Section **2(E)** defines the emergency. The model tests that reading separately. The wrong letter does not establish that the exception is unenforceable.

## California: 26 employees, two lodging limits

**Confirmed. Overlapping bands in the historical table.** [Wage Order 4 §10(C)](https://www.dir.ca.gov/t8/11040.html), `printed_room_cap_2022`:

```text
witness: employees = 26
```

The January 2022 columns say “26 or More Employees” and “26 or Fewer Employees.” For a room occupied alone, the first permits a weekly credit against minimum wage of **$70.53**, the second **$65.83**. The same headings appear in [Order 5](https://www.dir.ca.gov/t8/11050.html), [Order 7](https://www.dir.ca.gov/t8/11070.html) and [Order 10](https://www.dir.ca.gov/t8/11100.html).

The [2022 minimum wage order, §3](https://www.dir.ca.gov/iwc/MW-2022.pdf), sets the lodging limits. It says **25 or fewer**, so only $70.53 applies at 26 employees, with a voluntary written agreement. The wage bands in Order 4 §4(A)(2) and [California SB 3 §3, Labor Code §1182.12(b)](https://www.leginfo.ca.gov/pub/15-16/bill/sen/sb_0001-0050/sb_3_bill_20160404_chaptered.html) agree. The overlap is in DIR's reproduction of the 2022 table, not a choice between two legal rates.

## Federal WARN: must layoffs reach 50 or exceed 50?

**Confirmed. Threshold mismatch.** [29 USC §2102(d)](https://www.govinfo.gov/content/pkg/USCODE-2024-title29/html/USCODE-2024-title29-chap23-sec2102.htm) and [20 CFR §639.5(a)(1)(ii)](https://www.govinfo.gov/content/pkg/CFR-2025-title20-vol3/xml/CFR-2025-title20-vol3-sec639-5.xml), `same_trigger`:

```text
witness: first = 1, second = 49, days_apart = 30
```

One site has 100 full-time employees. One loses work on day 1 and 49 on day 31 in the same reduction. No 30-day window includes both groups. A 90-day window does. The [ordinary minimum](https://www.govinfo.gov/content/pkg/USCODE-2024-title29/html/USCODE-2024-title29-chap23-sec2101.htm) is 50 here because 50 also clears 33%.

Congress says the groups together must **exceed** that minimum. The regulation says employers should look for groups that **reach** it. Exactly 50 passes only the second reading. The [Labor Department's employer guide](https://www.dol.gov/sites/dolgov/files/ETA/Layoff/pdfs/_EmployerWARN2003.pdf) tells employers to give notice when smaller groups add up to the ordinary threshold. The wording difference does not establish a safe harbor for skipping notice.

## Federal child credits: the tiebreaker can tie

**Confirmed. No unique winner under the printed tests.** [26 USC §152(c)(4)(B)](https://www.govinfo.gov/content/pkg/USCODE-2024-title26/html/USCODE-2024-title26-subtitleA-chap1-subchapB-partV-sec152.htm), `competing_claims_have_one_winner`:

```text
witness: a_agi = 20000, b_agi = 20000
```

Two unmarried parents and their child share one home all 366 days of 2024. Both parents claim the child. Both meet the residence test. Neither has more time with the child or a higher adjusted gross income. The statute says “highest.” [IRS Publication 501 for 2024](https://www.irs.gov/pub/irs-prior/p501--2024.pdf) and [26 CFR §1.152-4(a)](https://www.govinfo.gov/content/pkg/CFR-2025-title26-vol3/xml/CFR-2025-title26-vol3-sec1-152-4.xml) say “higher.” None gives a third criterion. The model reports a tie, not two credits.

**Why not 183 nights each?** In separate homes that is not *more than half* the year for either parent. The tests also replay the 210/155 nights and Form 8332 from [26 CFR §1.152-4(g), example 1](https://www.govinfo.gov/content/pkg/CFR-2025-title26-vol3/xml/CFR-2025-title26-vol3-sec1-152-4.xml). A valid release can transfer child status for the [child tax credit](https://www.govinfo.gov/content/pkg/USCODE-2024-title26/html/USCODE-2024-title26-subtitleA-chap1-subchapA-partIV-subpartA-sec24.htm), but [§32(c)(3)(A)](https://www.govinfo.gov/content/pkg/USCODE-2024-title26/html/USCODE-2024-title26-subtitleA-chap1-subchapA-partIV-subpartC-sec32.htm) ignores that release for the earned income credit.
