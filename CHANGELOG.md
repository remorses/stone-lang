# Changelog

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
