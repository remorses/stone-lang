---
"stone": minor
---

**`void` finding.** A rule that `@amends` rules beat whenever it applies, such as a lease clause a statute overrides for every tenancy, is now reported as `[void]` instead of `[dead-rule]`. **Breaking:** an `@expect("dead-rule", ...)` on such a rule becomes an unused expectation. Rename it:

```stone
@expect("void", "Civ. Code §1950.5(n) bars nonrefundable security in every case")
rule "Lease §4(b)":
    return l.cleaning_fee
```

**`cites(expr)` in tests.** Quoted `test` cases can name the provision that decided a case. `cites(expr)` returns the cites of the rules that decided `expr`, nested calls included:

```stone
assert "Civ. Code §1950.5(c)" in cites(security_due(lease))
```
