# Stone

A small language for **laws, contracts and norms**. You can **run** a law on the facts of a case, like a judge, and **check** it like a careful drafter: the checker finds conflicting rules, gaps, circular definitions and broken properties, and gives a concrete case for each one.

A **45-hour week at $20 an hour** pays at least **$950**: $800 for the first 40 hours, plus $150 for five hours at $30.

Under the [Fair Labor Standards Act](https://www.dol.gov/agencies/whd/flsa), the standard federal minimum is **$7.25 an hour** ([29 U.S.C. § 206](https://www.law.cornell.edu/uscode/text/29/206)). For a covered, nonexempt employee, each hour **over 40 in one workweek** pays at least 1.5 times the regular rate ([§ 207(a)(1)](https://www.law.cornell.edu/uscode/text/29/207)).

Assume one adult employee with one hourly rate, no tips or bonuses, and no special rules or higher state or local minimum. The example rejects rates below $7.25. It does not determine coverage or exemptions.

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

Try [pay.stone](website/snippets/quickstart/pay.stone) from the repository root after [installation](#install):

```bash
cd website/snippets/quickstart
stone run pay.stone weekly_pay --input week.json --trace
stone check pay.stone
```

For **fixed amounts**, a module-level assertion checks the total at compile time:

```stone
WEEKLY_PAY = [40 * $20, 5 * $30]
assert sum(amount for amount in WEEKLY_PAY) == $950, "45 hours at $20 with overtime"
```

## What it catches

Stone checks the **model**. A witness shows which inputs trigger a result. Before calling it a drafting error, compare the result with the applicable text, including exceptions and amendments. A failed assertion alone shows only that the model contradicts the assertion. For example, a tax credit can end at an income limit without violating any rule.

| Text | Problem | Witness |
| --- | --- | --- |
| [16 U.S.C. § 5502(6)](https://www.govinfo.gov/content/pkg/USCODE-2024-title16/html/USCODE-2024-title16-chap75-sec5502.htm) | **Gap:** the definition covers vessels built before or after a date, but not on it | Built July 18, 1982 |
| [20 U.S.C. § 6335(c)(1)(C)](https://www.govinfo.gov/content/pkg/USCODE-2024-title20/html/USCODE-2024-title20-chap70-subchapI-partA-subpart2-sec6335.htm) | **Skipped count:** one range ends at 93,810 and the next starts at 93,812 | Child 93,811 |
| [5 U.S.C. 5343(f)](laws/us-lean-faults/usc/t5/s5343.stone), night pay | **conflict**: (f)(1) pays 7.5% and (f)(2) pays 10%, and no rule says which wins | a 12-hour shift from 17:59 to 05:59 |
| [Art. 84 TUIR](examples/it/tuir/art84.stone), Italian loss carry-forward | **conflict**: comma 2 carries a start-up loss, comma 3 blocks it after a sale, but comma 3 names only comma 1 | a start-up loss of a company sold in the second half of the year |
| [42 U.S.C. 19502(a)](laws/us-lean-faults/usc/t42/s19502.stone), landlords | **cycle**: "eligible landlord" and "eligible rental property" define each other | an individual with 10 properties: neither answer is consistent |
| [Stock grant](laws/contracts-work/us/contracts/stock_grant.stone) of an offer letter | **conflict** in a contract: the grant promises both early vesting and zero shares in year one | fired without cause in month 10: 0 shares and some shares |
| [Sample separation release](examples/contracts/employment/manager.stone) under 29 U.S.C. 626(f) | **check-failed**: the individual form gives 21 days, a group layoff needs 45 | `group = True` |
| [Notification queue](examples/systems/notifications/buggy.stone) | **invariant-failed**: a crash between SEND and MARK_SENT delivers twice | a 5-event trace |
| [42 U.S.C. 7541(c)(6)](laws/us-lean-faults/usc/t42/s7541.stone) | a reported contradiction that is a **false alarm**: Stone **proves** a 6,000 lb truck gets one answer | none, proved |

A **conflict** looks like this. The two paragraphs are rules of one group, and rules are unordered, so overlapping rules that disagree need an explicit priority:

```stone
def night_differential(s: Shift) -> Percent:
    rule "(f)(1)" if 2 * evening_minutes(s) > s.minutes:
        "a majority of the hours of which occur between 3 p.m. and midnight"
        return 7.5%
    rule "(f)(2)" if 2 * night_minutes(s) > s.minutes:
        "a majority of the hours of which occur between 11 p.m. and 8 a.m."
        return 10%
    rule "(f), day work" else:
        return 0%
```

```
$ cd laws/us-lean-faults
$ stone check usc/t5/s5343.stone
expected conflict in `night_differential` (usc/t5/s5343.stone:42): 5 U.S.C. 5343(f)(1) and (f)(2) share 11 p.m. to midnight and have no priority rule: a shift can have a majority in both (lean-us-law contradiction)
  witness: s = Shift(start=359, minutes=720)
...
```

`start` counts minutes after noon, so the witness is the shift from 17:59 to 05:59. The model keeps both readings and records the overlap with `@expect` (see below).

[20 U.S.C. § 6335(c)(1)(C)](https://www.govinfo.gov/content/pkg/USCODE-2024-title20/html/USCODE-2024-title20-chap70-subchapI-partA-subpart2-sec6335.htm) counts children for federal education grants. Clause (iv) ends at “93,810, inclusive” and clause (v) counts children “in excess of 93,811” starting at 93,812. **Child 93,811 falls in neither range.**

```bash
cd examples
stone check us/usc/t20/s6335.stone
```

```text
expected check-failed in `brackets_touch` (us/usc/t20/s6335.stone:47): Clause (iv) ends at 93,810 and clause (v) starts at 93,812, so the text leaves child 93,811 in no clause.
expected check-failed in `every_child_counted` (us/usc/t20/s6335.stone:54): The 93,811th child is in no clause, so a county with 93,811 or more children has one child uncounted.
  witness: children = 93811
2 queries: 0 proved, 2 failed, 0 unknown; 2 expected, 0 unexpected
```

The check compares **adjacent ranges**. The omission is in the wording of this formula. It does not establish a loss of funding: subparagraph (A) uses the larger of two calculations.

A **cycle** is a compile error, before anything runs:

```
[cycle] Error: mutual recursion: `eligible_landlord` -> `eligible_rental_properties` -> `eligible_landlord`
```

## How it works

`stone check` turns each question about the law into a formula and asks the [Z3](https://github.com/Z3Prover/z3) solver if some input makes it true:

```
 "Can one shift qualify for both night pay rates?"
        │
        │  Stone compiles the rules to SMT-LIB
        ▼
 is there a shift with
     2 * evening_minutes > minutes and 2 * night_minutes > minutes ?
        │
        │  Z3
        ├──▶ sat       a model: one qualifying shift     ──▶ finding with a witness
        ├──▶ unsat     no such input exists               ──▶ proved for every input
        └──▶ unknown   the work limit was reached         ──▶ reported, never a success
```

A **SAT solver** decides formulas over true and false variables only. An **SMT solver** (satisfiability modulo theories) adds theories such as integer and real arithmetic: it searches the logical structure like a SAT solver and uses a decision procedure for the numbers. So Stone asks about money, percentages and dates directly: amounts are exact rational numbers and dates are whole days, never floats or bits.

**One file, two engines.** The interpreter (`stone run`) and the SMT compiler (`stone check`) implement the same semantics, so the program a judge runs is the program the solver checked.

```
 .stone ─▶ lexer ─▶ parser ─▶ AST ─▶ loader ─▶ typeck ─▶ typed IR ─┬─▶ eval      facts in, value + trace out
                                                                └─▶ smt       IR ─▶ SMT-LIB ─▶ embedded Z3
```

Z3 is compiled into the `stone` binary, so there is nothing else to install. The design follows [Cedar](https://github.com/cedar-policy/cedar) (an evaluator next to a symbolic compiler) and the lexer follows [Ruff](https://github.com/astral-sh/ruff)'s lexer. Details: [AGENTS.md](AGENTS.md), [docs/references.md](docs/references.md).

## How Stone represents a law

**Stone** is the readable rule, the program and the specification in one file:

- rules are unordered, so an overlap is a reported conflict until a `beats` says who wins, like "notwithstanding" in a statute;
- each rule cites and quotes its article, so a result or a finding points back to the text;
- the solver tries every input, not only the tested ones;
- `@amends` lets a law change another law from its own file, like real amendments;
- money, percentages and dates are types, so `$20 + 50%` is a compile error.

## Stone, Lean, TLA+ and Solidity

| | Lean 4 | TLA+ | Solidity | Stone |
| --- | --- | --- | --- | --- |
| Built for | math proofs | concurrent and distributed systems | programs that hold and move money on a blockchain | laws and contracts |
| Who reads it | mathematicians | systems engineers | smart contract developers | lawyers, drafters, programmers |
| How it finds errors | you state a theorem, then prove it | the model checker tests the invariants you write on every reachable state of a finite model | tests, audits, the compiler's optional SMTChecker for `assert` and overflow | the solver checks every rule group for conflicts, gaps and dead rules, plus every named property |
| Legal exceptions and amendments | by hand with `if` | by hand | by hand | `rule`, `beats`, `@amends`, `@in_force` |
| Money, percent, dates | by hand | by hand | integers, block timestamps | built-in types with units |
| Trust | small proof-checking kernel | the model checker | the deployed code is the contract | Z3 plus an unverified compiler |

Stone checked nine reports from [lean-us-law](https://github.com/lexifina/lean-us-law). Eight models produced witnesses. In the ninth, Stone proved that the modeled truck gets one answer. See [Stone vs Lean](docs/stone-vs-lean.md) for the limits of each approach.

**TLA+** checks systems over time, with temporal logic and fairness. Stone copies the useful part for contracts and protocols: `init` and `step` functions and `@invariant`, proved by induction or checked on bounded traces. It has no liveness ("eventually"), fairness or untyped sets. Unlike a TLA+ spec, a Stone file also runs on real facts.

**Solidity** executes a contract on a blockchain: the code moves the money, and deployed code cannot be edited. Its optional SMTChecker tries to prove `assert` lines and can find overflows, but it knows nothing about clauses and the statutes that void them. Stone executes nothing in the world. It computes what the parties owe (`must`, `may`, `must_not`, with deadlines), lets statutes override clauses, and checks the terms before anyone signs. The [escrow example](examples/contracts/escrow.stone) follows Solidity escrow contracts and proves that the money is never both released and refunded.

## Run a law (the judge)

In `website/snippets/quickstart`, run `weekly_pay` with the facts in `week.json`:

```json
{"hours": 45, "rate": "20.00"}
```

```bash
stone run pay.stone weekly_pay --input week.json --trace
```

```text
pay.weekly_pay(hours=45, rate=20) = 950
  applicable: "straight time", "29 USC 207(a)(1)"
  by "29 USC 207(a)(1)": "at a rate not less than one and one-half times the regular rate"
"950"
```

The trace shows both applicable rules. **`beats`** gives overtime priority, so the result is $950. Keep this case in `tests.stone` and run `stone test`:

```stone
from pay import weekly_pay

for hours, expected in [(40, $800), (45, $950)]:
    test "weekly pay":
        assert weekly_pay(hours, $20) == expected
```

Check the same file for **all allowed hours and rates**:

```bash
stone check pay.stone
```

```text
proved: covers_straight_time
7 queries: 7 proved, 0 failed, 0 unknown; 0 expected, 0 unexpected
```

## Check a law (the drafter)

`stone check` turns every rule group, run-time error and `test` property into a question for Z3. Each answer is `proved`, `failed` with a concrete case, or `unknown`.

[16 U.S.C. § 5502(6)](https://www.govinfo.gov/content/pkg/USCODE-2024-title16/html/USCODE-2024-title16-chap75-sec5502.htm) defines how to measure a high seas fishing vessel. Paragraph (A) says “built after July 18, 1982” and (B) says “built before July 18, 1982.” Neither covers a vessel built **on July 18**.

```bash
cd examples
stone check us/usc/t16/s5502.stone
```

```text
expected gap in `length` (us/usc/t16/s5502.stone:19): (6)(A) covers vessels built after July 18, 1982 and (6)(B) those built before it: a vessel built on that day has no length.
  witness: v = Vessel(built=1982-07-18, waterline_length=0, stem_to_rudder=0, registered_length=0)
4 queries: 3 proved, 1 failed, 0 unknown; 1 expected, 0 unexpected
```

The measurements do not affect which rule applies. **`@expect(kind, reason)`** records the known gap without deciding the case. An unexpected finding or an unused expectation makes the check exit with status 1.

```stone
@expect("gap", "(6)(A) covers vessels built after July 18, 1982 and (6)(B) those built before it: a vessel built on that day has no length.")
def length(v: Vessel) -> Number:
    ...
```

What it finds:

| Problem | How |
| --- | --- |
| Two rules give different results for the same facts | rule groups are unordered; overlap without `beats` is a **conflict** |
| A case no rule decides | no rule applies and no `else`: a **gap** |
| A rule that can never apply | **dead rule** |
| A missing fact (`revenue[year - 2]` for a young company) | **missing-key** |
| Circular definitions | **cycle** in the call graph; recursion only on `year - 1` |
| A property the drafter expects (`assert ...` for every input) | **check-failed** with a witness |
| A state a contract or system must never reach | **invariant-failed** with the shortest trace of events |
| A helper called outside its precondition (`assume`) | **precondition** |

A deterministic Z3 work limit (`--rlimit`) decides every answer, so answers are **cached** (`~/.cache/stone`) and a check after a small edit solves only the queries that changed. Large packs can be **split across machines** and merged into the same report:

```bash
stone check us/ --shard 0/4 --json out/shard-0.json       # on each of 4 machines
stone check --merge out/*.json                           # same output and exit code as one run
```

Details and a GitHub Actions example: [CLI reference](https://stonelang.org/docs/reference/cli).

## Where it helps

**Law and contracts:**

- **Drafting a law or an amendment.** Write the change with `@amends` in its own file and check that it does not conflict with the article it changes or leave a gap.
- **Reviewing a contract before signing.** The [California manager agreement](examples/contracts/employment/README.md) checks a severance release against the ADEA and keeps Edwards (non-compete), Armendariz (arbitration) and Oubre (release) as regression tests.
- **Tax and benefit calculations:** check that every bracket starts where the previous one ends, then run the same rules on a return.
- **Compliance with deadlines.** A function returns the duties that apply on a date, with their deadlines and fines ([California leases](examples/contracts/ca_lease/README.md)).
- **Auditing existing law:** Check which cases a definition leaves out, such as a [vessel built on the cutoff date](examples/us/usc/t16/s5502.stone).

**Beyond law**, anywhere rules have exceptions, money and dates:

- **Business policies**: pricing tiers, SLA credits, refund terms, loan terms and rate caps ([commercial contracts](laws/contracts-commercial/README.md)). Overlapping discounts are conflicts, like overlapping paragraphs.
- **Workflows and protocols** as state machines: job queues with retries, payment and escrow flows. `@invariant` proves a property for traces of any length, or prints the shortest trace that breaks it ([notification queue](examples/systems/notifications/README.md)).
- **A reference for other software.** Your production tax or payroll code can be tested against `stone run`: the same JSON facts in, the expected value out.
- **Inequalities over exact numbers.** IMO 2000 problem 2 is proved for every input in 10 lines, where the Compfiles Lean proof uses Schur's inequality ([examples/math](examples/math/README.md)).

**Where it does not fit:**

- General programs. Stone has no I/O, no run-time loops and no string formatting: it computes outcomes, and another program sends the email or moves the money.
- Vague standards ("reasonable", "good faith", "adequate discovery"). They stay facts that a person decides; Stone checks the logic around them, not their meaning.
- Proofs over unbounded structures. Lists are modeled up to 3 items and recursion is unrolled 8 times, so induction over `n` is out of reach (the sum-of-squares lemma is checked only up to `n = 7`). Use Lean.
- Liveness and fairness ("every request is eventually served"). Use TLA+.
- Certified proofs. A Stone `proved` trusts Z3 and the compiler, and some hard date or nonlinear queries end as `unknown`.

## `std.law`, the built-in law library

Stone ships with [the standard library](std/README.md), a selection of laws you can import offline. Run `stone std` to list them or `stone std std.law.us.ca.lab.s515` to read the exact source in your binary.

```stone
# examples/contracts/employment/manager.stone: an employment contract imports the statutes that govern it
from std.law.us.ca.bpc.s16600 import Restraint, void
from std.law.us.ca.cases.armendariz import Arbitration, ArbitrationDefects, arbitration_defects
from std.law.us.usc.t29.s626 import Release, ReleaseDefects, release_defects, passes_screen
```

- A **contract** is its clauses plus the statutes that override them, checked before anyone signs.
- A **new law** is checked against the laws it amends and imports: no new conflicts, gaps, cycles or dead rules.
- **Trust** (planned, not started): a Lean model of Stone's core semantics (rule groups, `beats`, units), like AWS Cedar's, to prove that the solver encoding matches it. Drafters never see Lean.
- **Tooling** (planned): literate `.stone.md` files, a browser playground and editor support.

The packs cover US tax, labor, benefits and US Code faults, work and commercial contracts, and Italian tax, civil, penal and administrative law. Each has `test` blocks and an `@expect` with a reason on every accepted finding.

## The language in one table

| Construct | Example |
| --- | --- |
| Closed set | `class Filing(Enum): JOINT; SINGLE` (one per line) |
| Facts | `class Taxpayer:` with typed fields |
| Law | `def salt_cap(t: Taxpayer, year: Int) -> Money:` |
| Legal case | `rule "(7)(A)(iii)" if 2026 < year < 2030, beats "(7)(A)(iv)":` |
| Exhaustive choice | `match` on enums, `Int` or `Optional`. Group alternatives with `case RACE \| COLOR:` |
| Duty | `return must(c, "notify the authority", by=deadline, else_=fine)` |
| Property | `test name(a: Taxpayer): assume ...; assert ...` |
| State machine | `@invariant(init=init, step=step) def name(s: State): assert ...` |
| Accepted finding | `@expect("gap", "neither rule covers July 18, 1982")` above a `def` or `rule` |
| Test case | `test "name" at date(2025, 4, 15): assert f(x) == $10` |
| Change by another law | `@amends(debt_limit)` |
| Units | `$40_000`, `$7.25`, `150%`, `date(2025, 4, 15)`, `add_months(d, 3)` |

Full reference: [docs/spec.md](docs/spec.md). Examples (US SALT cap and three US Code faults, Italian corporate tax and theft sentencing, GDPR breach notification, a lease, an escrow contract, a notification queue, two math proofs): [examples/](examples/). Docs: https://stonelang.org.

## Install

On **macOS and Linux**:

```bash
curl -fsSL https://stonelang.org/install.sh | sh
```

On **Windows** (PowerShell):

```powershell
irm https://stonelang.org/install.ps1 | iex
```

The installer downloads one binary from the [latest release](https://github.com/remorses/stone-lang/releases) to `~/.local/bin`. Z3 is linked into it, so there is nothing else to install. Binaries exist for macOS 13.3+ (Apple silicon and Intel), Linux x86_64 and arm64 (glibc 2.28 or newer) and Windows x86_64. Set `STONE_VERSION=v0.1.0` for a specific release or `STONE_INSTALL_DIR` for another folder.

To **build from source**, install Cargo, CMake 3.26+, Python 3 and a C++20 compiler. The first build takes several minutes because Cargo compiles Z3.

```bash
cargo install --path . --locked
```
