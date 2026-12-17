# Findings in US and Italian law

**37 findings: 32 confirmed, 5 corrected.** The US and Italian texts contain 32 broken references and five other discrepancies. Historical and resolved entries describe the wording, not current entitlements.

**Confirmed** means the cited texts support the discrepancy. **Corrected** means the example, history or interpretation changed during review. The counts exclude 18 earlier withdrawals (15 code cases and 3 tax cases in Italy). A failed model check alone does not count. We exclude policy effects and assumptions the text does not require.

**Lean** marks nine findings already reported by [lean-us-law](https://github.com/lexifina/lean-us-law/blob/main/results/by-family/reference.csv). An unmarked entry is not a claim of first discovery.

## United States

**24 findings: 20 confirmed, 4 corrected.**

### Broken references

- [26 USC §312(n)(1)(C)](errors/us.md#the-construction-period-reference-points-to-wine) defines a construction period by pointing to **wine** instead of the start and end dates one paragraph later. **Corrected** (amendment history).
- [California Wage Order 4 §3(L)](errors/us.md#california-the-exception-for-hour-73-points-to-a-government-office) lets an employer invoke an emergency after 72 hours but cites the definition of a government office. **Confirmed**.
- [26 USC §36B(b)(3)(C)](errors/us.md#a-wellness-rebate-points-to-genetic-information) points to genetic information rules for a wellness discount, and the Treasury regulation repeats the mistake. **Confirmed**.
- [26 USC §196(c)(4)](errors/us.md#an-unused-research-credit-when-a-corporation-dissolves) sends a dissolving corporation looking for the reduced research credit election to the controlled-group rule. **Corrected** (example).
- [26 USC §280C(c)(3)](errors/us.md#the-second-wrong-turn-in-the-same-chain) then directs controlled groups to a clinical testing credit election instead of §280C(b)(4). **Confirmed · Lean**.
- [42 USC §1382a(a)(1)(B)](errors/us.md#even-the-suggested-correction-points-too-early) points to paragraph 11 for SSI earnings rules that now follow paragraph 16, even beyond the editors' suggested paragraph 15. **Confirmed · Lean**.
- [29 USC §213(e)](errors/us.md#an-overtime-delegation-now-points-to-seamen) twice cites a provision about seamen for a former American Samoa wage-setting procedure. **Confirmed**.
- [42 USC §18031(c)(5)](errors/us.md#a-coverage-summary-points-to-a-discrimination-rule) directs insurance exchanges to a discrimination rule for a coverage summary defined in the preceding section. **Confirmed**.
- [42 USC §18022(b)(4)(F)](errors/us.md#the-dental-plan-offered-on-the-exchange) cites a nonexistent clause on merging exchanges for pediatric dental plans offered separately. **Confirmed · Lean**.
- [26 USC §36B(b)(3)(E)](errors/us.md#the-dental-plan-the-family-actually-bought) adds a nonexistent subclause (I) to the dental plan reference used to calculate the premium credit. **Confirmed**.
- [26 USC §291(d)](errors/us.md#a-dividend-definition-leads-to-undistributed-gains) points to undistributed gains for the definition of a capital gain dividend. **Confirmed**.
- [26 USC §265(b)(3)(C)(ii)(III)](errors/us.md#the-municipal-bond-test-stops-two-paragraphs-early) sends municipal bond issuers to §149(d)(5), but the subsection ends at (3). **Confirmed · Lean**.
- [26 USC §163(m)](errors/us.md#a-disclosure-test-with-no-subparagraph-a) conditions an interest deduction on disclosure under §6664(d)(2)(A), which no longer exists. **Confirmed · Lean**.
- [26 USC §168(b)(5)](errors/us.md#a-depreciation-election-with-only-one-working-route) cites missing paragraph (2)(D) for the depreciation election now in (2)(C). **Confirmed · Lean**.
- [29 USC §213(c)(1)(A)(ii)](errors/us.md#the-small-farm-test) tests a small farm's eligibility for a child-labor exception against the missing §206(a)(5) wage rate. **Corrected · Lean** (scope).
- [29 USC §214(b)(2)](errors/us.md#the-student-certificate-percentage) asks for 85% of a missing agricultural wage rate, but the regulation supplies the base. **Confirmed · Lean**.
- [29 USC §206(b)](errors/us.md#the-agricultural-wage-exclusion) excludes workers under missing paragraph (a)(5), although both routes give the same wage floor. **Confirmed · Lean**.
- [29 USC §216(d)(3)](errors/us.md#a-historical-defense-needs-a-historical-lookup) names a territory through a paragraph that no longer names one, so the defense requires a historical lookup. **Corrected** (witness).
- [Former 26 USC §108(f)(5)(B)](errors/us.md#one-paragraph-defines-both-the-lender-and-the-loan) cited the same definition for the student loan and its lender for 2021–25 discharges. **Confirmed** (historical).
- [26 USC §56(a)(3)](errors/us.md#the-home-construction-exception-was-repaired) cited a missing home construction definition until Congress repaired the reference in 2025. **Confirmed** (historical).
- [26 USC §167(g)(8)(C)(ii)(II)](errors/us.md#an-expired-music-election-points-to-a-receipts-test) points to a receipts test instead of simplified procedures, but the music election had already expired. **Confirmed** (text only).

### Threshold mismatches

- [29 USC §2102(d) and 20 CFR §639.5(a)(1)(ii)](errors/us.md#federal-warn-must-layoffs-reach-50-or-exceed-50) disagree at exactly **50 layoffs** in the 90-day example: the statute says “exceed” and the regulation says “reach.” **Confirmed**.

### Gaps

- [26 USC §152(c)(4)(B)](errors/us.md#federal-child-credits-the-tiebreaker-can-tie) gives no third test when two parents claim the same child, share a home all year and have identical adjusted gross income. **Confirmed**.

### Overlapping table headings

- [California Wage Order 4 §10(C)](errors/us.md#california-26-employees-two-lodging-limits) prints both $70.53 and $65.83 for a room at exactly 26 employees in 2022, but the controlling order allows only $70.53. **Confirmed** (historical table).

## Italy

**13 findings: 12 confirmed, 1 corrected.** Nine stale references and one allocation gap are in the codes. Tax law adds two stale lists and one outdated printed rate.

### Broken references

- [D.Lgs. 47/2026 art. 9](errors/it-codes.md#codice-civile-art-2409-octiesdecies-the-replacement-clause-cites-a-repealed-article) **repeals art. 2386 in letter h and cites it in letter ccc** for replacing a committee member. **Confirmed**.
- [Codice penale arts. 573 and 574](errors/it-codes.md#codice-penale-artt-573574-two-repealed-targets-still-named) still cite art. 544, the marriage provision repealed in 1981. **Confirmed**.
- [Codice penale art. 517-ter c. 3](errors/it-codes.md#codice-penale-art-517-ter-the-closure-provision-it-cites-was-repealed) cites the factory closure and licence provision repealed in May 2026. **Confirmed**.
- [Codice civile art. 2629-bis](errors/it-codes.md#codice-civile-artt-2625-2629-bis-2635-2638-four-references-to-repealed-tuf-art-116) still uses repealed TUF art. 116 to identify issuers covered by the director disclosure offense. **Confirmed**.
- [Codice civile art. 2625 c. 3](errors/it-codes.md#codice-civile-artt-2625-2629-bis-2635-2638-four-references-to-repealed-tuf-art-116) doubles imprisonment for obstructing oversight in certain issuers identified by repealed TUF art. 116. **Confirmed**.
- [Codice civile art. 2635 c. 4](errors/it-codes.md#codice-civile-artt-2625-2629-bis-2635-2638-four-references-to-repealed-tuf-art-116) cites repealed TUF art. 116 to determine when private bribery penalties double. **Confirmed**.
- [Codice civile art. 2638 c. 3](errors/it-codes.md#codice-civile-artt-2625-2629-bis-2635-2638-four-references-to-repealed-tuf-art-116) cites repealed TUF art. 116 to determine when penalties for obstructing supervisors double. **Confirmed**.
- [Codice penale arts. 573 and 574](errors/it-codes.md#codice-penale-artt-573574-two-repealed-targets-still-named) also cite art. 525, the sentence reduction for qualifying return repealed in 1996. **Confirmed**.
- [L. 689/1981 art. 14 c. 5](errors/it-codes.md#l-6891981-art-14-c-5-stale-citation-same-opposition-period) cites repealed art. 22 c. 2 for an overseas deadline, though its replacement preserves 60 days. **Confirmed**.
- [TUIR art. 13 c. 5](errors/it-tax.md#tuir-art-13-cc-5-5-bis-6-references-to-commi-repealed-in-2013-and-2016) lists credits in missing paragraphs 2 and 4 as incompatible with the self-employment credit. **Confirmed**.
- [TUIR art. 13 c. 5-bis](errors/it-tax.md#tuir-art-13-cc-5-5-bis-6-references-to-commi-repealed-in-2013-and-2016) repeats both obsolete references for alimony recipients, and paragraph 6 still names paragraph 4. **Confirmed**.

### Superseded wording

- [TUIR art. 15 c. 1 and D.Lgs. 446/1997 art. 49](errors/it-tax.md#tuir-art-15-prints-22-the-applicable-rate-is-19) print **22% and 19%** for the same qualifying expenses, but 19% has applied since 1998. **Confirmed** (resolved by statute).

### Gaps

- [Codice civile arts. 540 and 544](errors/it-codes.md#codice-civile-art-540-c-2-which-share-bears-the-last-part-of-the-charge) leave €10,000 of habitation rights without a named share to charge in a €200,000 estate with ascendants but no children. **Corrected** (textual ambiguity, not overpayment).
