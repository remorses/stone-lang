# Commercial contracts in Stone

Four contracts under Italian law, each with the statutes that override its clauses: an NDA, a
SaaS subscription, a consumer loan and a freelance agreement. Clauses and laws are rules that
cite and quote their source; the checker proves the properties a drafter wants.

```bash
cd laws/contracts-commercial
../../target/debug/stone run consumer_loan.stone installment --input consumer_loan.ok-terms.json   # "311.06"
../../target/debug/stone check consumer_loan.stone                                               # 2 checks proved
```

This folder is its own module root. Every run below is a `test` block in `tests.stone` (`stone test`),
and every `stone check` finding has an `@expect` with its reason in the code. Language problems met on the
way are in [ISSUES.md](ISSUES.md).

| Module | Contract or law | Overriding law | Checks |
| --- | --- | --- | --- |
| `nda.stone` | Mutual NDA (Common Paper v1.0) with a penalty clause | art. 1384 c.c. (court reduces the penalty) | public info is free; court only lowers; termination never ends secrecy |
| `saas.stone` | Cloud Service Agreement (Common Paper v2.0): renewal, payment, suspension, termination | art. 1341 c. 2 c.c. (renewal clause needs specific written approval) | suspension only against a breach; never both in breach **fails** |
| `saas_sla.stone` | SLA (Common Paper v1.0) with 10/25/50% credit tiers and a monthly cap | | credit within cap; worse uptime never less credit; invoice period within one month |
| `usury.stone` | L. 108/1996 art. 2 c. 4: threshold = TEGM + 1/4 + 4 points, margin at most 8 points; Cass. SU 19597/2020 for default interest | | margin at most 8 points; default threshold not lower |
| `consumer_loan.stone` | Consumer loan, French amortization, default interest | art. 1815 c. 2 c.c. (usurious: no interest), art. 1224 c. 1 c.c. | rate never above threshold; default rate never above threshold |
| `late_payments.stone` | D.Lgs. 231/2002: payment terms, acceptance period, ECB rate + 8 points per semester, 40 euro | art. 7 (void clauses), art. 1339 c.c. | no term over 60 days without writing; no clause removes late interest |
| `freelance.stone`, `freelance_claims.stone` | Freelance agreement with milestones, deemed acceptance, art. 1460 c.c. suspension | D.Lgs. 231/2002 | every pair of late performances has an excuse |

## Runs

`stone run <file> <function> --input <json>`. Money in euro, exact; contracts round to the cent
where they say so.

### Late payments (D.Lgs. 231/2002)

ECB rate on 1 Jan 2026 2.15%, on 1 Jul 2026 2.40%, so the legal late rate is 10.15% and 10.40%.

| Case | Output | Why |
| --- | --- | --- |
| `late_payments.semester-split` | `42.4` | 5,000 due 20 June, paid 20 July: 10 days × 10.15% + 20 days × 10.40%, /365 |
| `late_payments.zero-rate-clause` | `13.9` | clause "no late interest" (0%) is void (art. 7 c. 3): 10 days × 10.15% |
| `late_payments.on-time` | `0` | paid on the due date |
| `late_payments.agreed-rate` | `49.32` | agreed 12% between businesses (art. 5 c. 1): 30 days |
| `late_payments.missing-rate` | error **missing-key** | no ECB rate given for 1 July 2026 |

### Freelance agreement

`freelance.september`, asked on 2026-09-30, 30-day term, 10-day acceptance:

```
design  4,000  accepted 05-20, invoice 05-21 -> due 06-20, paid 07-20   interest 33.92 (10 d at 10.15%, 20 d at 10.40%)
build   6,000  delivered 07-10, silence -> accepted 07-20 -> due 08-19   unpaid: interest 71.80 (42 d at 10.40%)
launch  2,000  due 09-15, not delivered: the professional may hold it (§7, build fee late since 08-19)
```

| File | Function | Case | Output |
| --- | --- | --- | --- |
| `freelance_claims.stone` | `statement` | `freelance.september` | `{"fees_due": "6000", "interest": "105.72", "recovery_costs": "80"}` |
| `freelance.stone` | `client_in_breach` / `professional_in_breach` | `freelance.september` | `true` / `false` |
| `freelance_claims.stone` | `duties` | `freelance.september-build` | `[null, must(client, "pay the milestone fee", by 2026-08-19, else 111.8)]`: 71.80 + 40 |
| `freelance_claims.stone` | `duties` | `freelance.september-launch` | `[may(professional, "hold the delivery ..."), null]` |
| `freelance_claims.stone` | `statement` | `freelance.tie` | `{"fees_due": "4000", "interest": "5.56", "recovery_costs": "40"}`: fee due 06-20, delivery due 06-20 |
| `freelance.stone` | `client_in_breach` / `professional_in_breach` | `freelance.tie` | `true` / `false`: a fee due on the same day comes first (§7) |
| `freelance_claims.stone` | `statement` | `freelance.ninety-days-sme` | `{"fees_due": "4000", "interest": "12.26", "recovery_costs": "40"}`: 90 days agreed, but SME creditor and large debtor: 30 (art. 7 c. 4-bis) |
| `freelance_claims.stone` | `statement` | `freelance.ninety-days-both-sme` | all `0`: both SMEs, 90 days stand, nothing due on 07-01 |

### Consumer loan and usury

Q4 2026 MEF decree: credito personale TEGM 12.08%, revolving 16.50%; default surcharge 1.9.

| File | Function | Case | Output | Why |
| --- | --- | --- | --- | --- |
| `consumer_loan.stone` | `installment` | `consumer_loan.ok-terms` | `311.06` | 10,000 at 7.5% over 36 months |
| `consumer_loan.stone` | `row` | `consumer_loan.ok-last-row` | `{"due": "2029-10-10", "amount": "311.11", "interest": "1.93", "principal": "309.18", "balance": "0"}` | last row absorbs the rounding |
| `consumer_loan.stone` | `amount_owed` | `consumer_loan.ok` | `626.25` | 2 late installments of 311.06 + default interest 3.32 (41 days) + 0.81 (10 days) at 9.5% |
| `consumer_loan.stone` | `rate` | `consumer_loan.ok-terms` | `7.5%` | TAEG 8.9% ≤ 19.1% |
| `consumer_loan.stone` | `rate` / `installment` / `default_rate` | `consumer_loan.usurious` | `0%` / `277.78` / `9.5%` | TAEG 19.5% > 19.1%: no interest (art. 1815); the default clause, 9.5% ≤ 21.475%, stands |
| `consumer_loan.stone` | `rate` / `default_rate` | `consumer_loan.revolving-cap` | `0%` / `24%` | threshold capped at 16.5 + 8 = 24.5%, not 24.625%: TAEG 24.6% is usurious |
| `consumer_loan.stone` | `installment` / `default_rate` | `consumer_loan.default-usurious` | `318` / `9%` | default 9 + 14 = 23% > 21.475%: void, TAN applies (art. 1224 c. 1) |
| `consumer_loan.stone` | `installment` | `consumer_loan.tan-above-taeg` | error **assume** | TAN 9.5% above the stated TAEG 8.9% is not a real contract |
| `usury.stone` | `threshold` | `usury.personal-q4-2026` / `usury.revolving-q4-2026` / `usury.before-2011` | `19.1%` / `24.5%` / `18.12%` | old text: TEGM × 1.5 |
| `usury.stone` | `default_threshold` | `usury.personal-default-q4-2026` | `21.475%` | (12.08 + 1.9) × 1.25 + 4 |

### SaaS subscription

Monthly fee 2,000, cap 30% a month. January 99.78% up (10%), February 92.56% (50%, capped to
600, but claimed on 03-10, after the 7-day window), March 98.88% (25%).

| Function | Case | Output | Why |
| --- | --- | --- | --- |
| `credits` | `saas.annual-credits` | `700` | 200 + 0 + 500; yearly invoice: cap one month (2,000) |
| `credits` | `saas.monthly-credits` | `100` | monthly invoices: SLA §2.3 caps a period at 5% of its fees |
| `may_terminate_for_sla` | `saas.sla-exit` | `true` | January and March missed and claimed (2 of 3) |
| `end_date` | `saas.notice-in-time` | `2026-12-31` | notice 11-15, before the 12-02 Non-Renewal Notice Date |
| `end_date` | `saas.notice-late` | `2027-12-31` | notice 12-10 is late: it stops the next renewal |
| `end_date` | `saas.renewal-not-approved` | `2026-12-31` | renewal clause not approved in writing (art. 1341 c. 2) |
| `non_renewal_deadline` | `saas.deadline` | `2027-12-02` | |
| `customer_in_breach` / `provider_in_breach` | `saas.early-suspension` | `true` / `true` | invoice 15 days late, access suspended on day 10 |
| `provider_in_breach` | `saas.lawful-suspension` | `false` | 36 days late: suspension allowed |
| `duties` | `saas.early-suspension` | must pay by 04-30; must_not suspend; null | |

### NDA

Effective 2026-01-15, MNDA term 12 months, terminated 2026-06-30, confidentiality 36 months,
penalty 50,000 plus further damages.

| Case | `remedy` output | Why |
| --- | --- | --- |
| `nda.leak` | `{"penalty": "50000", "further_damages": true}` | disclosed 2027-03-01, after termination: §5 survival |
| `nda.reduced` | `{"penalty": "20000", ...}` | court reduction, art. 1384 |
| `nda.public` | `{"penalty": "0", "further_damages": false}` | public since 2026-12-01, §3 (a) |
| `nda.expired` | `0` | 2029-02-01, after 36 months |
| `nda.trade-secret` | `50000` | still a trade secret: no end date |
| `nda.court-order-no-notice` / `nda.court-order` | `50000` / `0` | §4 needs notice to the discloser |

`duties` on `nda.in-force` gives 3 norms (keep secret, return on request, may terminate);
on `nda.terminated` 2.

## Problems found by `stone check`

| Module | Finding | Witness | Status |
| --- | --- | --- | --- |
| `freelance.stone` | **check-failed** `never_both_in_breach` with §7 reading "due **before**" | a fee due 1969-12-30 unpaid and a delivery due 1969-12-30 not made, asked on 1970-01-01: neither excuse applies, both parties in breach | fixed: §7 says "on or before" (the fee comes first). Art. 1460 c.c. does not settle a tie either |
| `freelance.stone` | **check-failed** `never_both_in_breach`, first draft | milestone delivered 2150-01-01 but accepted 2149-11-28, asked on 2149-12-31: events after the date were read | fixed with `seen(d, on)` and `delivered <= response`. ISSUES.md #1 |
| `nda.stone` | **check-failed** `court_only_lowers_the_penalty` | penalty 0 euro, `reduced_to` 1 euro | fixed: art. 1384 applies only below the penalty |
| `saas.stone` | **check-failed** `never_both_in_breach` | invoice due 1969-12-31 unpaid, access suspended 1970-01-01 | kept: the CSA lets the provider suspend only after 30 days, so an earlier suspension is a breach while the customer is in breach too. Whether art. 1460 c.c. excuses it is for a court |
| `consumer_loan.stone` | **check-failed** `default_rate_never_above_threshold` without a domain limit | usurious loan whose fallback, the legal rate, is 100% | precondition: legal rate below the threshold |
| `consumer_loan.stone` | **precondition**, **division** in `installment` | TAN 0%: `(1+i)^n - 1 = 0` | zero rate gets its own rule (`principal / months`); with a positive rate the division stays `unknown` (recursion) |
| `late_payments.stone` | **missing-key** in `late_interest` | first draft: paid on the due date still read the ECB rate of its semester | fixed with `until >= first`; the remaining missing-key (a semester with no rate given) is a real fact gap, kept |
| `saas_sla.stone` + `saas.stone` | (a run, not the checker) | monthly invoices: SLA §2.3 caps credits at 5% of the period's fees, so the 10/25/50% tiers never matter | drafting conflict between Common Paper's SLA and usual tiers |

`stone check` on all modules (2026-12-13, Z3 5.4.1, rlimit 40M): 295 queries, 275 proved, 2 failed
(both expected), 18 unknown (lists longer than 3, recursion; see ISSUES.md #2, #3, #8).

## Sources

Read on 2026-12-13.

| Source | Where |
| --- | --- |
| D.Lgs. 231/2002 art. 2, 4, 5, 6, 7; L. 108/1996 art. 2 | Normattiva, text in force |
| Codice civile art. 1224, 1341, 1382, 1384, 1815 | Brocardi |
| Codice civile art. 1339, 1460 | it.wikisource.org (Codice civile, Libro IV, Titolo II) |
| TUB art. 120 c. 2 | Normattiva |
| Common Paper Mutual NDA 1.0, Cloud Service Agreement 2.0, SLA 1.0 | commonpaper.com/standards |
| ECB rate for 231/2002: 2.15% (H1 2026), 2.40% (H2 2026) | MEF notice, GU n. 163 of 16 July 2026, via several legal sites |
| TEGM Q4 2026 | MEF decree table as reproduced by credit-one.it |
| Cass. SU 19597/2020 | summaries (eius.it, altalex.com); not read in full |

Uncertain, marked in the module docstrings: the 365-day divisor; the 1.9 vs 2.1 default surcharge;
the 14 May 2011 switch date of the usury formula; art. 7 c. 4-bis treated as conclusive although
it is a presumption; default interest on the whole installment (art. 120 TUB); the stated TAEG in
place of the Bank of Italy TEG; the 2026 legal rate of 1.6% in the loan cases.

## Limits

- The freelance agreement charges late interest also while §7 lets the client hold a fee;
  re-delivery after a rejection, partial payments and termination are out of scope.
- `saas.stone` looks at 20 renewals at most; a subscription never stopped ends after 20 periods.
- Service months and invoice periods are matched by list position from the order date.
