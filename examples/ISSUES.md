# Checker issues found while checking the examples

Found with `stone check` on 2026-12-13. The checker was not changed. Each issue has a minimal reproduction: put the file alone in an empty folder and run `stone check <file> --root .`.

## 1. Precondition of a call inside `range` aggregate is `unknown`

The aggregate variable `k` of `range(0, n)` is always in `[0, n)`, so the precondition `0 <= k <= n` holds. The checker gives up because the list may have more than 3 items.

```python
def f(n: Int, k: Int) -> Int:
    assume 0 <= k <= n
    return k


def g(n: Int) -> Int:
    assume 0 <= n <= 10
    return sum(f(n, k) for k in range(0, n))
```

```
[unknown] Warning: could not decide precondition (call) in `g`
   │ Note: a witness may need lists longer than 3 items
```

Expected: proved. A bound fact `a <= k < b` for the variable of `range(a, b)` would be enough. In the examples this gives the 4 `precondition` unknowns in `contracts/lease.stone` (`installments_due`, `amount_owed`, `in_default`, `duties`).

## 2. Dead-rule check is `unknown` when the rules return `Norm`

A rule is dead when its condition is never true or it is always beaten. That depends only on the conditions and on `beats`, not on the values the rules return. The checker still gives up because `Norm` values are not encoded.

```python
def duty(late: Bool) -> Norm:
    rule "a":
        return must("x", "pay")
    rule "b" if late, beats "a":
        return may("x", "pay later")
```

```
[unknown] Warning: could not decide dead-rule (rule "a") in `duty`
   │ Note: a witness may need Norm values are not encoded
[unknown] Warning: could not decide dead-rule (rule "b") in `duty`
```

Expected: both proved (not dead). In the examples: `notify_authority` and `document` in `eu/gdpr/art33.stone`, `landlord_position` in `contracts/lease.stone`. The note also reads oddly ("a witness may need Norm values are not encoded").

## 3. Witnesses show `$` for money of a euro module

```python
def fee(x: Money) -> Money:
    rule "a" if x > €10:
        return €1
```

```
[gap] Error: no rule of `fee` applies
   │ Note: witness: x = $0
```

Expected: `x = €0`. Each module has one currency (`typeck.rs`), so the witness can use the currency of the module that owns the finding. In the examples every witness of `it/tuir/art84.stone` shows `$`.
