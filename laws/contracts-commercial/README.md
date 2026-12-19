# Commercial contracts in Stone

Four contracts under Italian law, each with the statutes that override its clauses: an NDA, a
SaaS subscription, a consumer loan and a freelance agreement. A contract file holds only its
clauses, each a rule that cites and quotes the clause. The `italy.stone` next to it adds the
statute rules that beat a clause, with `@amends`.

```bash
cd laws/contracts-commercial
../../target/debug/stone run consumer_loan/loan.stone installment --input consumer_loan/loan.ok-terms.json   # "311.06"
../../target/debug/stone check consumer_loan                                                                # 51 queries, 0 unexpected
../../target/debug/stone test                                                                               # 45 passed
```

This folder is its own module root. Every case is a `test` block in a `tests.stone` (`stone test`),
and every `stone check` finding has an `@expect` with its reason in the code. Language problems met on
the way are in [ISSUES.md](ISSUES.md).

```
late_payments.stone   D.Lgs. 231/2002: late interest, recovery cost, statutory terms
usury.stone           L. 108/1996 art. 2 c. 4: usury thresholds; Cass. SU 19597/2020
tests.stone           cases and properties of the two statutes

nda/             nda.stone (Mutual NDA)            italy.stone (art. 1384 c.c.)                         tests.stone
saas/            saas.stone, sla.stone (CSA, SLA)  italy.stone (art. 1341 c. 2 c.c.)                    tests.stone
consumer_loan/   loan.stone (prestito personale)   italy.stone (art. 1815 c. 2, Cass. SU, art. 1224)    tests.stone
freelance/       freelance.stone (milestones)      italy.stone (D.Lgs. 231/2002 art. 4 c. 3, 6; 7 c. 4-bis)  tests.stone
```

| Contract | Clause | Law that overrides it |
| --- | --- | --- |
| NDA (Common Paper v1.0) | Cover Page, penale | art. 1384 c.c.: the court lowers the penalty |
| SaaS (Common Paper CSA v2.0, SLA v1.0) | CSA, Order Form and Agreement (automatic renewal) | art. 1341 c. 2 c.c.: no renewal without specific written approval |
| Consumer loan | Contract §2 (TAN) | art. 1815 c. 2 c.c.: usurious interest, no interest |
| Consumer loan | Contract §6 (default rate) | Cass. SU 19597/2020 and art. 1224 c. 1 c.c.: the lawful TAN, or the legal rate |
| Freelance agreement | §4 acceptance period | D.Lgs. 231/2002 art. 4 c. 6: 30 days unless expressly agreed |
| Freelance agreement | §5 payment term | art. 4 c. 3 (over 60 days, not expressly agreed) and art. 7 c. 4-bis (SME creditor): 30 days |

## Cases

Each case is a quoted `test` named in the words of the contract or the law. A few, with the
numbers worked by hand:

- **Late payments** (`tests.stone`): 5,000 due 20 June, paid 20 July: 10 days × 10.15% + 20 days ×
  10.40%, /365 = 42.40. A 0% clause is void (art. 7 c. 3): 10 days at 10.15% = 13.90.
- **Freelance** (`freelance/tests.stone`), asked on 2026-09-30: the build fee is overdue (6,000),
  interest 105.72 (33.92 + 71.80), costs 80. The client is in breach, the professional may hold
  the launch (§7). 90 days agreed with an SME creditor and a large client become 30 (art. 7 c. 4-bis).
- **Consumer loan** (`consumer_loan/tests.stone`): 10,000 at 7.5% over 36 months, 311.06 a month.
  A TAEG of 19.5% above the threshold of 19.1% owes no interest: 277.78 a month. A default rate
  of 9 + 14 = 23% above 21.475% falls back to the TAN, 9%.
- **SaaS** (`saas/tests.stone`): January 99.78% up (10%), February 92.56% (50%, claimed late),
  March 98.88% (25%): 700 of credits on a yearly invoice, 100 on a monthly one (SLA §2.3 caps a
  period at 5% of its fees). A notice on 12-10 is late and stops the next renewal.
- **NDA** (`nda/tests.stone`): a leak after termination owes the 50,000 penalty (§5 survival);
  public information is free (§3 (a)); a court order needs notice (§4).

## Problems found by `stone check`

| Module | Finding | Witness | Status |
| --- | --- | --- | --- |
| `freelance` | **check-failed** `never_both_in_breach` with §7 reading "due **before**" | a fee due 1969-12-30 unpaid and a delivery due 1969-12-30 not made, asked on 1970-01-01: neither excuse applies, both parties in breach | fixed: §7 lets the professional hold a delivery while a fee due "on or before" it is late (the fee comes first). Art. 1460 c.c. does not settle a tie either |
| `freelance` | **check-failed** `never_both_in_breach`, first draft | milestone delivered 2150-01-01 but accepted 2149-11-28, asked on 2149-12-31: events after the date were read | fixed with `seen(d, on)` and `delivered <= response`. ISSUES.md #1 |
| `nda` | **check-failed** `court_only_lowers_the_penalty` | penalty 0 euro, court reduction 1 euro | fixed: art. 1384 applies only below the penalty |
| `saas` | **check-failed** `never_both_in_breach` | invoice due 1969-12-02 unpaid, access suspended 1970-01-01 | kept: the CSA lets the provider suspend only after 30 days, so an earlier suspension is a breach while the customer is in breach too. Whether art. 1460 c.c. excuses it is for a court |
| `consumer_loan` | **check-failed** `default_rate_never_above_threshold` without a domain limit | usurious loan whose fallback, the legal rate, is 100% | precondition: legal rate below the threshold |
| `consumer_loan` | **precondition**, **division** in `installment` | TAN 0%: `(1+i)^n - 1 = 0` | zero rate gets its own rule (`principal / months`); with a positive rate the division stays `unknown` (recursion) |
| `late_payments` | **missing-key** in `late_interest` | first draft: paid on the due date still read the ECB rate of its semester | fixed with `until >= first`; the remaining missing-key (a semester with no rate given) is a real fact gap, kept |
| `saas/sla` | (a run, not the checker) | monthly invoices: SLA §2.3 caps credits at 5% of the period's fees, so the 10/25/50% tiers never matter | drafting conflict between Common Paper's SLA and usual tiers |

`stone check .` on all modules (2026-12-19, Z3 5.4.1, rlimit 40M): 276 queries, 261 proved, 2 failed
(both expected), 13 unknown (lists longer than 3, recursion; see ISSUES.md #3, #8).

## Sources

Read on 2026-12-13, and again on 2026-12-19 where noted.

| Source | Where |
| --- | --- |
| D.Lgs. 231/2002 art. 2, 4, 5, 6, 7; L. 108/1996 art. 2 | Normattiva, text in force (D.Lgs. 231/2002 again on 2026-12-19) |
| Codice civile art. 1224, 1341, 1382, 1384, 1815 | Brocardi |
| Codice civile art. 1339, 1460 | it.wikisource.org (Codice civile, Libro IV, Titolo II) |
| TUB art. 120 c. 2 | Normattiva |
| Common Paper Mutual NDA 1.0, Cloud Service Agreement 2.0, SLA 1.0 | commonpaper.com/standards (again on 2026-12-19) |
| ECB rate for 231/2002: 2.15% (H1 2026), 2.40% (H2 2026) | MEF notice, GU n. 163 of 16 July 2026, via several legal sites |
| TEGM Q4 2026 | MEF decree table as reproduced by credit-one.it |
| Cass. SU 19597/2020 | principles of law as reproduced by canestrinilex.com (2026-12-19); judgment not read in full |

Uncertain, marked in the module docstrings: the 365-day divisor; the 1.9 vs 2.1 default surcharge;
the 14 May 2011 switch date of the usury formula; art. 7 c. 4-bis treated as conclusive although
it is a presumption; default interest on the whole installment (art. 120 TUB); the stated TAEG in
place of the Bank of Italy TEG; the 2026 legal rate of 1.6% in the loan cases.

## Limits

- The freelance agreement charges late interest also while §7 lets the client hold a fee;
  re-delivery after a rejection, partial payments and termination are out of scope. A
  milestone still holds what happened to it (delivery, answer, invoice, payment).
- `saas.stone` looks at 20 renewals at most; a subscription never stopped ends after 20 periods.
- Service months and invoice periods are matched by list position from the order date.
