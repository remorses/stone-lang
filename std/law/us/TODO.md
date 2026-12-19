# US law coverage

Start with **P1**. Each P1 task extends a different model and can run in parallel.
This backlog follows Stone's existing packs, not every federal or state enactment.

A check marks only the named slice. Paths start at the repository root.
Keep reusable rules in `std/law/us/` and fact patterns in the packs or examples.
Each open box is one assignment: **S** is one formula or deadline, **M** is a rule group with exceptions, **L** joins several rules for one scenario.
Before checking a box, add the path, cite the dated text, run boundary cases and check a property. Use the named opinions as test leads.

## Find the law and audit coverage

1. Pick a **jurisdiction and edition**. Compare its index with the checked slices below, including exceptions and effective dates. Add a box for each missing decision, not one per title.
2. Read the provision and its cross-references. Record the official source and date in the Stone module. A missing file in a mirror does not establish repeal.
3. Use other implementations to find test cases. Derive the expected answer from the law before comparing outputs.
4. Quote the official provisions and give a case that demonstrates the defect. Keep policy effects in ordinary tests, not in the findings count. A failed assertion needs a requirement in the text.

### Text and indexes

- [US Code in Markdown](https://github.com/civic-source/us-code/tree/main/statutes) groups sections by title and chapter. Start with [26 USC §152](https://github.com/civic-source/us-code/blob/main/statutes/title-26/chapter-1/section-152.md). Check `current_through` against the [House release point](https://uscode.house.gov/download.html).
- Check [public laws on GovInfo](https://www.govinfo.gov/help/plaw) for uncodified provisions and amendments. The USC alone misses these.
- Browse the [CFR title index in Lean](https://github.com/lexifina/lean-us-law/tree/main/UsLaw/Cfr), read [Cornell's eCFR text](https://www.law.cornell.edu/cfr/text) and check [official annual editions](https://www.govinfo.gov/help/cfr). Verify later amendments in the Federal Register.
- [State inventories](https://github.com/lexifina/lean-us-law/tree/main/States) cover selected states. The [California tree](https://github.com/lexifina/lean-us-law/tree/main/States/CA) separates codes, administrative rules and the constitution. Confirm statutes with California Legislative Information. Track local ordinances separately.

### Rewrites and test cases

- [Lean US Law](https://github.com/lexifina/lean-us-law) separates provision structure, [quoted norms](https://github.com/lexifina/lean-us-law/tree/main/UsLaw/Rules) and [logic findings](https://github.com/lexifina/lean-us-law/blob/main/results/by-family/logic.csv). A checked reference does not prove a benefit formula. Reproduce each candidate with a Stone witness.
- [Catala's US tax examples](https://github.com/CatalaLang/catala-examples/tree/master/us_tax_code) pair §§121 and 132 with tests. Compare how exceptions override a default.
- [PolicyEngine US in Python](https://github.com/PolicyEngine/policyengine-us/tree/main/policyengine_us/variables/gov/irs/credits) computes credits by tax year. Compare the child tax credit and EITC separately before comparing a household total.

## 26 USC: individual income tax

- [x] 2025 rates and standard deduction, §§1, 63 and Pub. L. 119-21 §70102. `laws/us-tax/usc/t26/s1.stone`, `laws/us-tax/usc/t26/s63.stone`, `laws/us-tax/pl119_21/s70102.stone`
- [x] Child and earned income credits, §§24, 32, with a wage and interest return. `laws/us-tax/usc/t26/s24.stone`, `laws/us-tax/usc/t26/s32.stone`, `laws/us-tax/return2025.stone`
- [x] State and local tax deduction cap, §164(b)(6)-(7). `examples/us/usc/t26/s164.stone`
- [x] §§152(c), 152(e), 24(c), 32(c)(3). One child under 17, two parents, full-year shared home or separate homes. Equal nights, equal AGI and Form 8332 for each credit. `std/law/us/usc/t26/s152.stone`
- [ ] M §§2(b), 7703(b). Derive head-of-household status for separated spouses. One night or half the household costs can change the rate table.
- [ ] M §§63(b), (d), (e), 164(b)(6)-(7). Compare itemizing with the standard deduction for spouses filing separately. Check when one spouse's election removes the other's choice.
- [ ] M §§213(a), (d), 170(b)(1)(A), (G). Compute 2025 medical and cash charity deductions for one public charity. Test both AGI limits before the itemization choice.
- [ ] M §§1(h), 1222(5)-(11), 1211(b). Stack net long-term gains above ordinary income for a single filer. Test the rate boundaries and the loss cap.
- [x] §§21(a)-(d), 129(a), (b), (e)(7). Single employee, one or two children, 2025 and 2026 exclusions and credit steps. `std/law/us/usc/t26/s21.stone`
- [ ] M §121(a)-(c), (d)(6). Compare Catala's home-sale exclusion with a joint sale after a short period of ownership. Check partial relief and depreciation separately.
- [ ] S §132(a)-(c), (j)(1). Test employee discounts on goods versus services. Compare Catala's treatment of highly compensated employees with the nondiscrimination condition.
- [x] §36B(b)-(d), (f) and 26 CFR §§1.36B-2 to -4. Reconcile a single filer's advance credits near 400% of poverty in 2025 and 2026. `std/law/us/usc/t26/s36b.stone`
- [x] Reference audit, §§56, 108, 163, 167, 168, 196, 265, 280C, 291, 312. Includes the 2026 construction change and municipal refunding limit. `std/law/us/usc/t26/tax_references.stone`
- [ ] M §§3101, 3102(f), 3121(a)(1). Compare employee payroll tax and withholding for two employers. Test the wage base and the joint Additional Medicare Tax threshold.
- [ ] M §§83(a)-(b), 421(a), 422(a), (d). Classify one option grant across exercise and sale. Test the annual ISO limit against the vesting schedule.
- [ ] S §§6501(a), (b)(1), 6513(a). Compute the ordinary assessment deadline for early and late returns. Test filing one day before the due date.

## 29 USC and 20/29 CFR: work and leave

- [x] FLSA minimum and youth wages, weekly overtime and regular rate, §§206, 207. `std/law/us/usc/t29/s206.stone`, `std/law/us/usc/t29/s207.stone`
- [x] References to §206(a) from §§206, 213, 214, 216 after the 2007 amendment. Farm size and certified student wage slices. `std/law/us/usc/t29/wage_references.stone`
- [x] White-collar salary tests, 29 CFR §§541.600-602. `std/law/us/cfr/t29/p541.stone`
- [x] FMLA coverage, service breaks and remaining weeks, §§2611-2612 and 29 CFR §825.110(b). `std/law/us/usc/t29/s2611.stone`, `std/law/us/usc/t29/s2612.stone`, `std/law/us/cfr/t29/p825.stone`
- [x] ADEA severance waivers, §626(f), including *Oubre*. `std/law/us/usc/t29/s626.stone`, `examples/contracts/employment/separation.stone`
- [x] WARN §2101(a), one site and one 30-day mass layoff, compared with California. `std/law/us/usc/t29/s2101.stone`, `std/law/us/usc/t29/s2102.stone` (`warn_notice`), `examples/policy/layoffs/tests.stone`
- [x] §2102(d) and 20 CFR §639.5(a). Two subthreshold layoffs at one site of 100 to 150 workers, 30 and 90 days, separate-causes defense. `std/law/us/usc/t29/s2102.stone`
- [ ] M §2101(a)(1)-(2), (6), (8) and 20 CFR §639.3. Add plant closings and the alternative employer hours test. Check which part-time workers count toward each threshold.
- [ ] M §§2102(a)-(b), 2103 and 20 CFR §639.9. Compute notice for a closing. Test which exceptions shorten notice and which remove coverage.
- [ ] M §2104(a)(1)-(2). Calculate one worker's back pay and offsets. Compare calendar days with workdays using *United Steelworkers v. North Star Steel* and *Carpenters v. Dillard*.
- [ ] M §213(a)(1) and 29 CFR §§541.100, 541.104, 541.106. Derive executive duties from staffing and authority. Test two part-time reports versus two full-time equivalents.
- [ ] S 29 CFR §§541.602(a), 541.604(b). Test a day-rate executive with and without a weekly guarantee against *Helix Energy Solutions v. Hewitt*.
- [ ] M §207(e)(3), (h) and 29 CFR §§778.209, 778.211. Allocate one bonus over two weeks. Check when a bonus raises overtime and which premiums offset it.
- [ ] M §207(j) and 29 CFR §778.601. Compare hospital overtime under a valid 14-day agreement with two ordinary workweeks. Check overlapping daily and period premiums.
- [ ] S §207(i) and 29 CFR §§779.415-417. Test a retail worker at exactly half commissions and at 1.5 times minimum wage. Both thresholds affect the exemption.
- [ ] M §§203(m)(2), 203(t), 206(a) and 29 CFR §§531.54, 531.59. Compute a tipped worker's cash shortfall. Test pool eligibility and missing notice.
- [ ] M §§254(a)-(b) and 29 CFR §§785.18-19, 790.8. Classify breaks and pre-shift activities before summing hours. Replay *Integrity Staffing Solutions v. Busk*.
- [ ] M §2612(b) and 29 CFR §§825.200, 825.205. Charge intermittent leave under two leave-year methods. Check a holiday week and a midweek reset.
- [ ] M §2614(a)-(b) and 29 CFR §§825.217-219. Test whether a high-paid employee can lose restoration rights without timely notice.
- [ ] S §§626(f)(2)-(3), 631(a). Distinguish a settlement of a filed claim from an ordinary release. Test the age boundary and which waiver conditions still apply.

## 42 USC: civil rights and benefits

- [x] Title VII employer coverage, refusal to hire and award caps, §§2000e(b), 2000e-2(a), (e), (m), 1981a. `std/law/us/usc/t42/s2000e.stone`, `std/law/us/usc/t42/s2000e_2.stone`, `std/law/us/usc/t42/s1981a.stone`
- [x] Retirement age, primary insurance amount from indexed monthly earnings and claiming adjustments, §§402, 415, 416. `laws/us-labor-benefits/usc/t42/s402.stone`, `laws/us-labor-benefits/usc/t42/s415.stone`, `laws/us-labor-benefits/usc/t42/s416.stone`
- [ ] S §§2000e-2(m), 2000e-5(g)(2)(B). Separate liability from available remedies when the employer proves the same decision. Test *Desert Palace v. Costa*.
- [ ] M §2000e-5(e)(1), (e)(3), (f)(1). Compute charge and suit deadlines. Contrast a discrete act with repeated paychecks and a hostile environment under *National Railroad Passenger Corp. v. Morgan*.
- [ ] M §§12111(5), 12112(a), (b)(5), 12113(a). Compare one accommodation claim with Title VII coverage. Test an established seniority system under *US Airways v. Barnett*.
- [ ] M §403(b), (f). Apply the retirement earnings test before and during the year of full retirement age. Test the months on either side of retirement age.
- [ ] L §§402(b)-(d), (k)(3), 403(a). Combine a spouse, a child and a retired worker. Check dual entitlement and the family maximum without reducing the worker's own benefit.
- [x] §§1382(a)-(b), 1382a(b), 1382b(a). Single aged recipient, wages, cash and principal home in 2026. Separate §411(a) locator audit. `std/law/us/usc/t42/s1382.stone`
- [x] §§18022(b)(4)(F), 18031(c)(5), (d)(2), 26 USC §36B(b)(3)(C), (E). Dental benefits, portal documents and wellness project references. `std/law/us/usc/t42/s18031.stone`
- [ ] M 7 USC §2014(c)-(e) and 7 CFR §§273.9, 273.10(e). Compute SNAP for one state and year. Compare gross and net tests for households with an elderly member.

## California codes and cases

- [x] Labor Code §§201-203, 227.3, 2922, final pay, vacation and at-will employment. `std/law/us/ca/lab/s201.stone`, `std/law/us/ca/lab/s227_3.stone`, `std/law/us/ca/lab/s2922.stone`
- [x] Executive salary floor, §515, and mass layoff threshold, §1400.5. `std/law/us/ca/lab/s515.stone`, `std/law/us/ca/lab/s1400.stone`
- [x] ABC test and lawyer exception, §§2775, 2783(c). `std/law/us/ca/lab/s2775.stone`, `examples/policy/worker_status/tests.stone`
- [x] Business and Professions Code §§16600-16601 and mandatory arbitration under *Armendariz*. `std/law/us/ca/bpc/s16600.stone`, `std/law/us/ca/cases/armendariz.stone`, `examples/contracts/noncompete/clause.stone`
- [x] Offer, vesting and manager scenarios. `laws/contracts-work/us/contracts/offer_letter.stone`, `laws/contracts-work/us/contracts/stock_grant.stone`, `examples/contracts/employment/manager.stone`
- [x] Civil Code §§1671, 1946.2, 1947.12, 1950.5 and waterbed exception. `examples/us/ca/civ/s1671.stone`, `examples/us/ca/civ/s1946_2.stone`, `examples/us/ca/civ/s1947_12.stone`, `examples/us/ca/civ/s1950_5.stone`
- [x] Lease overrides and move-out accounting. `examples/contracts/ca_lease/lease.stone`, `examples/contracts/ca_lease/california.stone`, `examples/contracts/ca_lease/move_out.stone`
- [x] IWC Wage Order 4 §§2(D)-(E), 3(L), 10(C). Refusal above 72 hours and the 2022 single-room limit compared with MW-2022. `std/law/us/ca/iwc/order4.stone`
- [ ] **P1 · L** Labor Code §§510(a), 511 and IWC Wage Order 4 §3. Price one nonexempt workweek. Check daily, weekly and seventh-day overtime without counting an hour twice. Compare federal §207.
- [ ] M Labor Code §§512(a), 226.7 and Wage Order 4 §§11-12. Check meal waivers and rest periods for one shift against *Brinker* and *Donohue*.
- [ ] M Labor Code §§203, 226, 226.7(c). Feed missed-break premiums into final pay. Separate underpayment from willfulness under *Ferra* and *Naranjo*.
- [ ] M Labor Code §§2776(a), 2778(a)-(b). Route a freelance designer to ABC or *Borello*. Check that an exception does not itself establish contractor status.
- [ ] M Labor Code §§1400.5, 1401, 1402. Add relocation and termination notice and damages. Test a short furlough against *International Brotherhood of Boilermakers v. NASSCO Holdings*.
- [ ] S Business and Professions Code §§16600.1, 16600.5, 16602, 16602.5. Test an employee who is also a departing partner or LLC member. Separate notice from enforceability.
- [ ] M Government Code §12945.2(a)-(b), (q). Compare CFRA with FMLA for one small employer and two parents working together. Check when leave rights diverge.
- [ ] M Civil Code §§1941.1, 1942, 1942.4. Check repair deductions and rent demands after notice. Test the second and third repair within twelve months.
- [ ] M Civil Code §§1946.1, 1946.2 and Code of Civil Procedure §1161(2). Distinguish a termination notice from a rent cure notice. Test weekends and one year of occupancy.
- [ ] M Civil Code §§1951.2, 1951.4. Compare damages after abandonment with continuing rent. Check that the landlord cannot collect twice for the same month.

## Other federal titles and statutory fault cases

- [x] Night differential and retired grades, 5 USC §5343(f), 10 USC §§1370, 1370a. `laws/us-lean-faults/usc/t5/s5343.stone`, `examples/us/usc/t10/s1370.stone`, `examples/us/usc/t10/s1370a.stone`
- [x] Vessel definitions, 10 USC §4864, 16 USC §5502, 46 USC §2101. `laws/us-lean-faults/usc/t10/s4864.stone`, `examples/us/usc/t16/s5502.stone`, `laws/us-lean-faults/usc/t46/s2101.stone`
- [x] Repeat filings and tied aid reporting, 11 USC §362(c), 12 USC §635i-3(g). `laws/us-lean-faults/usc/t11/s362.stone`, `laws/us-lean-faults/usc/t12/s635i_3.stone`
- [x] School grant weights and dam classifications, 20 USC §6335, 25 USC §3803. `examples/us/usc/t20/s6335.stone`, `laws/us-lean-faults/usc/t25/s3803.stone`
- [x] HOME allocation, landlord definition cycle and diesel useful life, 42 USC §§12747, 19502, 7541. `laws/us-lean-faults/usc/t42/s12747.stone`, `laws/us-lean-faults/usc/t42/s19502.stone`, `laws/us-lean-faults/usc/t42/s7541.stone`
- [x] Literal §19502(a)(4)-(5) cycle, diagnostic fixture only. `laws/us-lean-faults/.compile-errors/s19502.stone`
- [ ] M 11 USC §362(c)(3)(A)-(B), (4)(A)-(B). Compute stay scope after repeat filings. Compare *In re Smith* (First Circuit) with *Rose v. Select Portfolio Servicing* (Fifth Circuit) on estate property.
- [ ] M 11 USC §547(b), (c)(2), (f). Test a single prepetition payment. Contrast insider lookback, presumed insolvency and ordinary-course protection.
- [ ] S 20 USC §6335(c)(1)(A)-(C). Compare percentage and count weights. Check whether choosing the larger result resolves the existing count boundary gap.
- [ ] M 15 USC §1673(a)-(b) and 29 CFR §870.10. Compare ordinary debt garnishment with support arrears. Test the minimum-wage floor and dependent exceptions.
- [ ] M 15 USC §1635(a), (f) and 12 CFR §1026.23(a), (f). Compute rescission for a home refinance. Test written notice versus filing suit under *Jesinoski v. Countrywide*.
- [ ] M 17 USC §§302(a)-(c), 305. Compute copyright expiry for post-1977 works. Test joint authorship, anonymous works and the year-end rule.
