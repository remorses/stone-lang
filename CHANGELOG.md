# Changelog

## 0.2.0

**Breaking:** Replace `@check` plus `def` with `test`. Change `@check` followed by `def property(x: Int):` to `test property(x: Int):`. Keep the body and place any `@expect` above `test`.

```stone
def double(n: Int) -> Int:
    return 2 * n

test never_negative(n: Int):
    assume n >= 0
    assert double(n) >= 0

for n, expected in [(0, 0), (5, 10)]:
    test "double":
        assert double(n) == expected
```

`stone check` proves the property. `stone test` runs quoted cases, including each row of a top-level `for`. Select one row with `stone test --filter 'double [1]'`. Existing quoted cases and `@invariant` declarations need no edits.

**Breaking:** Remove `@explore`. The interim standalone `explore` syntax never shipped. To calculate one result, use `def` with an explicit return type. To check a proposed bound, use `test` with an assertion. Stone no longer searches for a minimum or maximum.

**Faster checks.** Stone reuses solver processes with a fresh Z3 context per query. It distinguishes timeouts, resource limits and memory exhaustion, reports solver setup errors, and caches answers even when a witness contains the word `timeout`. The cache now uses SHA-256 keys. Regenerate all shards with this version before using `--merge`.

**Laws and examples.** Calculate nonexempt wages with `nonexempt_wages_due` and an explicit wage floor. The [quickstart](https://stonelang.org/docs/quickstart) now uses `pay.stone` and `week.json`. The repository also includes a model of Italy’s draft 2027 budget bill in `laws/it-bilancio-2027`.

## 0.1.0

1. **Install native Stone binaries**, with Z3 included. Releases provide macOS 13.3+ binaries for Apple silicon and Intel, Linux binaries for x86_64 and arm64 with glibc 2.28+, and a Windows x86_64 binary.

   macOS and Linux:

   ```sh
   curl -fsSL https://stonelang.org/install.sh | sh
   ```

   Windows PowerShell:

   ```powershell
   irm https://stonelang.org/install.ps1 | iex
   ```

2. **Run laws on facts and check their logic.** `stone run` evaluates a case with exact arithmetic and a rule trace. `stone check` uses Z3 to find conflicts, gaps, dead rules and failed properties, with concrete witnesses. `stone test` runs the cases written in a law's test blocks.

   ```sh
   stone run parking.stone parking_fee --input parking.weekday.json
   stone check parking.stone
   stone test
   ```

3. **Compose laws and contracts** with cited rules, explicit priorities, records, units, dated versions, amendments and duties. The binary includes a standard library of reusable law modules, available without a separate download.

   ```sh
   stone std
   stone --version
   ```

The checker bounds symbolic lists and recursion. It reports `unknown` when it cannot decide a query; this is not a proof. See the [quickstart](https://stonelang.org/docs/quickstart) for a complete law and input files.
