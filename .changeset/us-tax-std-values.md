---
"stone": minor
---

**US tax and health laws in `std` return the values the law gives.** **Breaking:** records that bundled several results are gone. Each value is one function with its own rules, so `cites()` names the provision that decided it:

| Removed | Use instead |
| ------- | ----------- |
| `s36b.reconcile(year, income, advance)` and its `Settlement` record | `premium_tax_credit(year, income)` (§36B(b)(2), (c)(1)(A)), `excess_advance_payments(year, income, advance)` (§36B(f)(2)), `net_premium_tax_credit(year, income, advance)` (§36B(f)(1)) |
| `s152.claims(days, a_nights, b_nights, a_agi, b_agi, signed, attached)` and its `Claims` record | a `Custody` record (its limits are invariants), `child_tax_credit_parent(c)`, `earned_income_credit_parent(c)`, `resident_parent(c)` |
| `tax_references.small_issuer(...) -> Bool` | `small_issuer_obligations(...) -> Money`, compared with the $10,000,000 limit |
| `tax_references.construction_exception` | `residential_construction_contract` |
| `s18031.dental_exception` | `treated_as_qualified_health_plan` |

```stone
from std.law.us.usc.t26.s36b import excess_advance_payments

test "2025: repayment limited to $1,625 below 400% of poverty":
    assert excess_advance_payments(2025, 60239, $7200) == $1625
```
