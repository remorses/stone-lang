---
"stone": minor
---

**US employment laws in `std` state their limits as invariants.** **Breaking:** the helper predicates are gone. Records now carry the limits, and functions on bare dates or years state them as preconditions:

| Removed | Use instead |
| ------- | ----------- |
| `s206.in_scope(on)` | `on >= RATES_FROM` (1 September 1997), also on `w.starts` in the s207 functions that use the federal rate |
| `s515.ca_wage_year_in_scope(y)` | `y in CA_WAGE_YEARS` |
| `p825.realistic(e)`, `p825.realistic_service(s)` | nothing: `EarlierService` requires `left <= returned` |
| `s2612.plausible(r)` | nothing: `Request` requires weeks used ≥ 0 and `starts >= FMLA_ENACTED` |

```stone
from std.law.us.ca.lab.s515 import CA_WAGE_YEARS, minimum_wage

def floor(on: Date) -> Money:
    assume year(on) in CA_WAGE_YEARS
    return minimum_wage(year(on))
```

**WARN notice duties.** `s2102.warn_notice` (29 USC §2102(a)) and `s1400.cal_warn_notice` (Lab. Code §1401(a)) return the 60-day notice duty, or `None`. **Breaking:** `s2102.two_groups` and its `Triggers` record are replaced by `aggregated_mass_layoff(g: TwoGroups) -> Bool`. It holds the rule of §2102(d) ("exceed") and of 20 CFR §639.5(a)(1)(ii) ("reach"), so `stone check` reports their disagreement at exactly 50 losses as a `conflict`.
