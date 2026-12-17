---
'stone': minor
---

**Breaking:** Replace `@check` plus `def` with `test`, and `@explore` plus `def` with `explore`. Keep the original name, parameters, body and any `@expect` above the new header.

```stone
def double(n: Int) -> Int:
    return 2 * n

test never_negative(n: Int):
    assume n >= 0
    assert double(n) >= 0

explore doubled_range(n: Int):
    assume 0 <= n <= 10
    return double(n)

for n, expected in [(0, 0), (5, 10)]:
    test "double":
        assert double(n) == expected
```

`stone check` proves the property and finds the minimum and maximum. `stone test` runs quoted cases, including each row of a top-level `for`. Select one row with `stone test --filter 'double [1]'`. Existing quoted cases and `@invariant` declarations need no edits.
