# Stone

Stone is a small language for writing laws, contracts, and business rules. You write a set of rules once in a `.stone` file, then use the same file in two ways:

- `stone run` evaluates the rules on one case (JSON facts in, result and rule trace out).
- `stone check` translates rules and assertions into queries for the built-in [Z3](https://github.com/Z3Prover/z3) solver to look for conflicting rules, missing cases, unreachable rules, circular definitions, and failed properties.

Statutes and contracts are full of overlapping exceptions, cutoff dates, and dollar thresholds. Stone keeps rules unordered until you declare which rule wins, checks money and date types at compile time, and uses Z3 to search beyond hand-written test cases.

## Example: federal overtime pay

How much does a 45-hour week at $20 an hour pay under US federal overtime law?

Under [29 U.S.C. § 206](https://www.law.cornell.edu/uscode/text/29/206) and [§ 207(a)(1)](https://www.law.cornell.edu/uscode/text/29/207), straight time pays the regular hourly rate with a $7.25 federal minimum, and each hour past 40 in one week pays 1.5 times that rate. This example assumes one hourly rate with no tips, bonuses, or exemptions ([website/snippets/quickstart/pay.stone](website/snippets/quickstart/pay.stone)):

```stone
def weekly_pay(hours: Number, rate: Money) -> Money:
    assume 0 <= hours <= 168
    assume rate >= $7.25
    rule "straight time":
        return hours * rate
    rule "29 USC 207(a)(1)" if hours > 40, beats "straight time":
        "at a rate not less than one and one-half times the regular rate"
        return 40 * rate + (hours - 40) * 150% * rate

test covers_straight_time(hours: Number, rate: Money):
    assume 0 <= hours <= 168
    assume rate >= $7.25
    assert weekly_pay(hours, rate) >= hours * rate
```

Each part of `pay.stone` has a specific role:

- `assume` bounds the valid inputs: 0 to 168 hours in a week, and at least $7.25 an hour.
- `rule` declares a rule with a label and an optional quote from the text. Because rules have no implicit order, `beats "straight time"` tells Stone that overtime overrides straight time whenever `hours > 40`. Without `beats`, Stone would report a conflict for any week over 40 hours.
- `test covers_straight_time` states a property for `stone check` to test across valid pairs of `hours` and `rate`.

### Run it on one case

Put the 45-hour week in [week.json](website/snippets/quickstart/week.json):

```json
{"hours": 45, "rate": "20.00"}
```

After [installing Stone](#install), run `weekly_pay` with `--trace`:

```bash
cd website/snippets/quickstart
stone run pay.stone weekly_pay --input week.json --trace
```

```text
pay.weekly_pay(hours=45, rate=20) = 950
  applicable: "straight time", "29 USC 207(a)(1)"
  by "29 USC 207(a)(1)": "at a rate not less than one and one-half times the regular rate"
"950"
```

Because `hours` is 45, both `"straight time"` and `"29 USC 207(a)(1)"` match. The `beats "straight time"` clause selects `"29 USC 207(a)(1)"`, which evaluates `40 * $20 + (45 - 40) * 150% * $20` to `$950` ($800 for the first 40 hours, plus $150 for five overtime hours at $30). The trace prints both matching rules and the winning rule's statutory quote.

### Check the rules

Run the checker on the same file:

```bash
stone check pay.stone
```

```text
proved: covers_straight_time
7 queries: 7 proved, 0 failed, 0 unknown; 0 expected, 0 unexpected
```

Here Z3 proved all 7 queries: `weekly_pay` has no rule conflicts, no unhandled inputs, no dead rules, and always pays at least `hours * rate` within the assumed bounds.

You can also store fixed regression cases in `test "label"` blocks and run them with `stone test tests.stone` (see [tests.stone](website/snippets/quickstart/tests.stone)).

## What stone check catches

When you run `stone check`, Stone checks the call graph for cycles and translates each rule group, runtime check, and `test` property into Z3 queries. Each solver query ends as `proved`, `failed`, or `unknown` (when the solver hits its work limit or an encoding bound). When a failed query depends on inputs or events, Stone prints a concrete witness or event trace.

Stone checks for these problems automatically:

- `conflict`: after `beats` is applied, surviving rules return different values, or every applicable rule is beaten by another.
- `gap`: no rule applies and there is no `else` branch.
- `dead-rule`: a rule can never win, either because its condition is always false or because another rule always beats it.
- `void`: an `@amends` rule beats a clause whenever it applies, so the law overrides the clause in every case.
- `cycle`: circular definitions between functions, caught at compile time. Direct recursion is allowed only on an `Int` parameter minus a positive constant, such as `year - 1`.
- `missing-key` and `precondition`: dictionary lookups that can miss a key, list indexes out of range, or calls that violate a callee's `assume`.
- `repealed-reference` and `version-gap`: calls that reach a function not in force on `today()`, or dates between versions when no version is in force.
- `check-failed` and `invariant-failed`: a `test` property fails on some input, or a state-machine `@invariant` fails on an induction step or bounded trace.

For example, [16 U.S.C. § 5502(6)](https://www.govinfo.gov/content/pkg/USCODE-2024-title16/html/USCODE-2024-title16-chap75-sec5502.htm) defines how to measure the length of a high seas fishing vessel. Paragraph (6)(A) covers vessels built after July 18, 1982, and paragraph (6)(B) covers vessels built before July 18, 1982. Neither rule covers a vessel built on July 18, 1982 ([examples/us/usc/t16/s5502.stone](examples/us/usc/t16/s5502.stone)):

```bash
cd examples
stone check us/usc/t16/s5502.stone
```

```text
expected gap in `length` (us/usc/t16/s5502.stone:19): (6)(A) covers vessels built after July 18, 1982 and (6)(B) those built before it: a vessel built on that day has no length.
  witness: v = Vessel(built=1982-07-18, waterline_length=0, stem_to_rudder=0, registered_length=0)
4 queries: 3 proved, 1 failed, 0 unknown; 1 expected, 0 unexpected
```

The output says `expected gap` because the function has an `@expect("gap", "...")` annotation that records the statute's omission so the model stays faithful to the text. Any unexpected finding, or an `@expect` that no longer triggers, makes `stone check` exit with status 1.

Other findings checked in this repository:

- [5 U.S.C. § 5343(f)](laws/us-lean-faults/usc/t5/s5343.stone) (`conflict`): night pay windows from 3 p.m. to midnight (7.5%) and 11 p.m. to 8 a.m. (10%) overlap from 11 p.m. to midnight with no priority rule, with a witness shift from 17:59 to 05:59.
- [20 U.S.C. § 6335(c)(1)(C)](examples/us/usc/t20/s6335.stone) (`check-failed`): clause (iv) ends at 93,810 children and clause (v) starts at 93,812, leaving child 93,811 in no clause.
- [42 U.S.C. § 19502(a)](laws/us-lean-faults/.compile-errors/s19502.stone) (`cycle`): "eligible landlord" and "eligible rental property" define each other.
- [California manager agreement](examples/contracts/employment/README.md) (`check-failed`, `void`): its 21-day individual release cannot waive ADEA claims in a group layoff under 29 U.S.C. § 626(f)(1)(F)(ii) and (H), and California law voids its client and vacation clauses.
- [Notification queue](examples/systems/notifications/buggy.stone) (`invariant-failed`): a crash between `SEND` and `MARK_SENT` delivers a notification twice, shown as a 5-event trace.

Stone checks the model you wrote. Before calling a finding a drafting error in real law, compare the witness against the full text, including exceptions and amendments.

## How Stone works

Both commands run on the same typed intermediate representation, so `stone run` and `stone check` share the same rule semantics:

```text
 .stone -> lexer -> parser -> AST -> loader -> typeck -> typed IR -+-> eval   facts in, value + trace out
                                                                   +-> smt    IR -> SMT-LIB -> embedded Z3
```

Z3 is statically linked into the `stone` binary, so you do not need to install a separate solver. Amounts use exact rational numbers (never floats) and dates are whole days. A deterministic work limit (`--rlimit`) lets Stone cache solver answers in `~/.cache/stone` and split large checks across machines with `--shard` and `--merge` (see the [CLI reference](https://stonelang.org/docs/reference/cli)).

Main language features:

- Unordered rules with explicit overrides (`rule "cite" if cond, beats "other":`) and optional `else` fallbacks.
- Built-in units (`Money` like `$7.25`, `Percent` like `150%`, `Date` like `date(2025, 4, 15)`), so mixing incompatible types such as `$20 + 50%` fails at compile time.
- Separate amendment files using `@amends(target)` and `prior`, plus `@in_force` and `--at` to evaluate rules on a chosen date.
- Obligations (`must`, `may`, `must_not`) with deadlines and penalties, and state-machine checks with `@invariant(init=..., step=...)`.
- A bundled offline law library (`std.law`) that contracts can import directly, such as `from std.law.us.usc.t29.s626 import Release`. Run `stone std` to list included statutes or `stone std <module>` to print the source.

## When to use Stone

Stone fits problems with explicit rules, exceptions, money, and dates:

- Drafting statutes, regulations, or amendments and checking them for conflicts or gaps.
- Reviewing contracts against the statutes that override them (see the [California manager agreement](examples/contracts/employment/README.md) and [California lease](examples/contracts/ca_lease/README.md)).
- Building reference calculators for taxes, payroll, benefits, pricing tiers, or refund terms.
- Checking small workflow state machines such as payment, escrow ([escrow.stone](examples/contracts/escrow.stone)), or retry queues.

Stone does not fit:

- General-purpose programs. Stone has no network access, file I/O, or runtime loops. It computes outcomes, and another program sends emails or moves money.
- Interpreting vague legal standards such as "reasonable" or "good faith". Those remain facts decided by a person, while Stone checks the logic around them.
- Proofs over unbounded structures. Lists are modeled up to 3 items and recursion unrolls 8 times, so induction over arbitrary `n` is out of reach. Use Lean for general math proofs (see [Stone vs Lean](docs/stone-vs-lean.md) for a side-by-side comparison on US Code faults).
- Liveness and fairness ("every request is eventually served"). Use TLA+.
- On-chain execution. Unlike Solidity, Stone does not move funds on a blockchain. It checks contract terms and statutory overrides before anyone signs.

## Install

On macOS and Linux:

```bash
curl -fsSL https://stonelang.org/install.sh | sh
```

On Windows (PowerShell):

```powershell
irm https://stonelang.org/install.ps1 | iex
```

The installer downloads a single binary from the [latest release](https://github.com/remorses/stone-lang/releases) into `~/.local/bin`, with Z3 compiled in. Prebuilt binaries cover macOS 13.3+ (Apple silicon and Intel), Linux x86_64 and arm64 (glibc 2.28 or newer), and Windows x86_64. Set `STONE_VERSION=v0.2.0` to pin a release or `STONE_INSTALL_DIR` to pick another directory.

To build from source, install Cargo, CMake 3.26+, Python 3, and a C++20 compiler. The first build takes several minutes because Cargo compiles Z3:

```bash
cargo install --path . --locked
```

## Documentation

- Documentation site: [stonelang.org](https://stonelang.org)
- Language specification: [docs/spec.md](docs/spec.md)
- Standard law library: [std/README.md](std/README.md)
- Worked examples: [examples/](examples/)
- Design references: [docs/references.md](docs/references.md)
