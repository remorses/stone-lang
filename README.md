# Stone

A small language for **laws, contracts and norms**. You can **run** a law on the facts of a case, like a judge, and **check** it like a careful drafter: the checker finds conflicting rules, gaps, circular definitions and broken properties, and gives a concrete case for each one.

Law written as prose is fragile. Two paragraphs can contradict each other, a case can fall between two rules, and an amendment can break a reference. Usually nobody notices until a court decides, years later. Stone keeps the law **written in stone**: every rule cites and quotes its text, a computer applies it the same way every time, and a solver searches every possible case for logic errors before the law is passed or the contract is signed.

```python
# it/tuir/art77.stone
IRES_RATE = 24%

class Company:
    period: Int
    net_income: Money
    credit_or_financial: Bool

def ires_rate(c: Company) -> Percent:
    rule "77.1":
        "L'imposta è commisurata al reddito complessivo netto con l'aliquota del 24 per cento."
        return IRES_RATE

def ires(c: Company) -> Money:
    return ires_rate(c) * max(c.net_income, €0)
```

```python
# it/l208_2015/art1.stone: another law changes art. 77 without touching it
from it.tuir.art77 import Company, IRES_RATE, ires_rate

@amends(ires_rate)
def comma_65(c: Company) -> Percent:
    rule "L. 208/2015, art. 1, c. 65" if c.credit_or_financial and c.period >= 2017, beats "77.1":
        return IRES_RATE + 3.5%

@check
def rate_is_bounded(c: Company):
    assert ires_rate(c) <= 27.5%
```

For **fixed amounts**, write `assert` at module level. Stone checks the sum at compile time, before it runs a case or starts Z3. Italy's [2026 budget](laws/it-tax/l199_2025/quadro.stone) gives the spending figures in art. 19 and the total in art. 18:

```python
SPESE_2026 = [€791_228_666_115, €131_888_018_466, €330_044_779_108]
assert sum(x for x in SPESE_2026) == €1_253_161_463_689, "Art. 18: competenza 2026"
```

## What it catches

Every problem below was found by `stone check` on the statutes, example contracts and system models in this repository. Conflicts, gaps and cycles need no extra code, a property is one `assert`, and nobody wrote a proof. Each finding comes with a **witness**: concrete facts that show the problem.

| Text | Problem | Witness |
| --- | --- | --- |
| [5 U.S.C. 5343(f)](laws/us-lean-faults/usc/t5/s5343.stone), night pay | **conflict**: (f)(1) pays 7.5% and (f)(2) pays 10%, and no rule says which wins | a 12-hour shift from 17:59 to 05:59 |
| [Art. 84 TUIR](examples/it/tuir/art84.stone), Italian loss carry-forward | **conflict**: comma 2 carries a start-up loss, comma 3 blocks it after a sale, but comma 3 names only comma 1 | a start-up loss of a company sold in the second half of the year |
| [26 U.S.C. 32](laws/us-tax/usc/t26/s32.stone), EITC | **cliff**: one more cent of investment income removes the whole credit | $11,950 of interest plus $0.01 |
| [26 U.S.C. 32(b)(2)(B)](laws/us-tax/usc/t26/s32.stone), EITC | **marriage penalty**: two unmarried workers lose credit when they marry and file jointly | two workers with 3 children each |
| [42 U.S.C. 19502(a)](laws/us-lean-faults/usc/t42/s19502.stone), landlords | **cycle**: "eligible landlord" and "eligible rental property" define each other | an individual with 10 properties: neither answer is consistent |
| [Stock grant](laws/contracts-work/us/contracts/stock_grant.stone) of an offer letter | **conflict** in a contract: the acceleration clause does not lift the one-year cliff | fired without cause in month 10: 0 shares and some shares |
| [Sample separation release](examples/contracts/employment/manager.stone) under 29 U.S.C. 626(f) | **check-failed**: the individual form gives 21 days, a group layoff needs 45 | `group = True` |
| [Notification queue](examples/systems/notifications/buggy.stone) | **invariant-failed**: a crash between SEND and MARK_SENT delivers twice | a 5-event trace |
| [42 U.S.C. 7541(c)(6)](laws/us-lean-faults/usc/t42/s7541.stone) | a reported contradiction that is a **false alarm**: Stone **proves** a 6,000 lb truck gets one answer | none, proved |

A **conflict** looks like this. The two paragraphs are rules of one group, and rules are unordered, so an overlap without `beats` is an error:

```python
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

`start` counts minutes after noon, so the witness is the shift from 17:59 to 05:59. The fault is in the statute, so the file accepts it with `@expect` (see below).

A **cliff** is a property that fails. The drafter states that one more dollar of income never costs more than 21.06 cents of credit, and the solver finds the case where it costs everything:

```
$ cd laws/us-tax
$ stone check usc/t26/s32.stone
expected check-failed in `one_more_dollar_of_interest_costs_at_most_21_06_cents` (usc/t26/s32.stone:190): 26 U.S.C. 32(i)(1) is a cliff: at $11,950 of disqualified income one more cent removes the whole credit
  witness: w = Worker(filing=JOINT, children=3, earned_income=$0.01, agi=$53,244, disqualified_income=$11,950, ...), d = $0.01
...
```

A **cycle** is a compile error, before anything runs:

```
[cycle] Error: mutual recursion: `eligible_landlord` -> `eligible_rental_properties` -> `eligible_landlord`
```

## How it works

`stone check` turns each question about the law into a formula and asks the [Z3](https://github.com/Z3Prover/z3) solver if some input makes it true:

```
 "can 84.2 and 84.3 apply to the same loss and give different results?"
        │
        │  Stone compiles the rules to SMT-LIB
        ▼
 is there a company c and a loss l with
     applies("84.2") and applies("84.3") and value("84.2") != value("84.3") ?
        │
        │  Z3
        ├──▶ sat       a model: one company, one loss     ──▶ finding with a witness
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

## Why not prose, or ordinary code

**Prose** (a Word file, the official gazette) is the only source today. Readers, lawyers and courts find its conflicts and gaps case by case. Each tax office, payroll provider and law firm then writes its own program or spreadsheet from its own reading.

**Ordinary code** hides the problems. In most languages, `if evening: ... elif night: ...` picks the first branch, so the conflict between (f)(1) and (f)(2) above disappears into branch order. The code does not quote the text, and tests check only the cases someone thought of.

**Stone** is the readable rule, the program and the specification in one file:

- rules are unordered, so an overlap is a reported conflict until a `beats` says who wins, like "notwithstanding" in a statute;
- each rule cites and quotes its article, so a result or a finding points back to the text;
- the solver tries every input, not only the tested ones;
- `@amends` lets a law change another law from its own file, like real amendments;
- money, percentages and dates are types, so `€500 + 24%` is a compile error.

## Stone, Lean, TLA+ and Solidity

| | Lean 4 | TLA+ | Solidity | Stone |
| --- | --- | --- | --- | --- |
| Built for | math proofs | concurrent and distributed systems | programs that hold and move money on a blockchain | laws and contracts |
| Who reads it | mathematicians | systems engineers | smart contract developers | lawyers, drafters, programmers |
| How it finds errors | you state a theorem, then prove it | the model checker tests the invariants you write on every reachable state of a finite model | tests, audits, the compiler's optional SMTChecker for `assert` and overflow | the solver checks every rule group for conflicts, gaps and dead rules, plus every `@check` |
| Legal exceptions and amendments | by hand with `if` | by hand | by hand | `rule`, `beats`, `@amends`, `@in_force` |
| Money, percent, dates | by hand | by hand | integers, block timestamps | built-in types with units |
| Trust | small proof-checking kernel | the model checker | the deployed code is the contract | Z3 plus an unverified compiler |

**Lean** proves claims you already suspect. Stone finds errors you did not suspect. [lean-us-law](https://github.com/lexifina/lean-us-law) lists about 1,500 logic faults in US law. An LLM found them by reading the text; Lean only checked the structure. Stone encoded 9 of them from the official text: the solver found 8 with a witness and proved that the ninth is a false alarm ([laws/us-lean-faults](laws/us-lean-faults/README.md)). Lean is still better at trust and at induction. Full comparison: [docs/stone-vs-lean.md](docs/stone-vs-lean.md).

**TLA+** checks systems over time, with temporal logic and fairness. Stone copies the useful part for contracts and protocols: `init` and `step` functions and `@invariant`, proved by induction or checked on bounded traces. It has no liveness ("eventually"), fairness or untyped sets. Unlike a TLA+ spec, a Stone file also runs on real facts.

**Solidity** executes a contract on a blockchain: the code moves the money, and deployed code cannot be edited. Its optional SMTChecker tries to prove `assert` lines and can find overflows, but it knows nothing about clauses and the statutes that void them. Stone executes nothing in the world. It computes what the parties owe (`must`, `may`, `must_not`, with deadlines), lets statutes override clauses, and checks the terms before anyone signs. The [escrow example](examples/contracts/escrow.stone) follows Solidity escrow contracts and proves that the money is never both released and refunded.

## Run a law (the judge)

Facts go in as JSON, the outcome and the rules that decided it come out:

```
$ cd examples
$ stone run it/tuir/art77.stone ires --input it/tuir/art77.bank.json --trace
it.tuir.art77.ires_rate(c=Company(name="Banca Esempio S.p.A.", period=2025, net_income=1000000, credit_or_financial=True)) = 27.5%
  applicable: "77.1", "L. 208/2015, art. 1, c. 65"
  by "L. 208/2015, art. 1, c. 65": "per gli enti creditizi e finanziari [...] e per la Banca d'Italia, l'aliquota dell'imposta sul reddito delle società è applicata con una maggiorazione di 3,5 punti percentuali"
"275000"
```

`stone run` loads every `.stone` file under the root, so amendments written in other laws always apply.

Cases computed by hand stay as **`test` blocks**, run by `stone test`:

```python
test "art77.bank ires":
    c = Company(name="Banca Esempio S.p.A.", period=2025, net_income=€1_000_000, credit_or_financial=True)
    assert ires(c) == €275_000
```

## Check a law (the drafter)

`stone check` turns every rule group, run-time error and `@check` property into a question for Z3. Each answer is `proved`, `failed` with a concrete case, or `unknown`.

```
$ stone check us/usc/t26/s164.stone
expected gap in `limitation_amount` (us/usc/t26/s164.stone:36): (7)(A) gives amounts only from 2025, but (6) applies from 2018: the text leaves tax years 2018 to 2024 open.
  witness: year = 2018
expected gap in `threshold_amount` (us/usc/t26/s164.stone:54): (7)(B)(ii) gives threshold amounts only from 2025, but (6) applies from 2018: the text leaves tax years 2018 to 2024 open.
  witness: year = 2018
expected check-failed in `separate_never_beats_joint` (us/usc/t26/s164.stone:96): The 10,000 floor of (7)(B)(iii) and the halved threshold apply per return, so two separate returns can give a larger total cap than one joint return.
  witness: a = Taxpayer(filing=MARRIED_SEPARATE, magi=$365,564.87, salt_paid=$0), b = Taxpayer(filing=MARRIED_SEPARATE, magi=$260,151, salt_paid=$0), year = 2029
proved: cap_floor
29 queries: 26 proved, 3 failed, 0 unknown; 3 expected, 0 unexpected
```

A law can be wrong on purpose: Stone encodes the text as written. **`@expect(kind, reason)`** accepts a finding and says why, so `stone check` works as a test: it exits with 1 on any other finding, and on an `@expect` that finds nothing.

```python
@expect("gap", "(7)(A) gives amounts only from 2025, but (6) applies from 2018: the text leaves tax years 2018 to 2024 open.")
def limitation_amount(year: Int) -> Money:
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
stone check it/ --shard 0/4 --json out/shard-0.json       # on each of 4 machines
stone check --merge out/*.json                           # same output and exit code as one run
```

Details and a GitHub Actions example: [CLI reference](https://stonelang.org/docs/reference/cli).

## Where it helps

**Law and contracts:**

- **Drafting a law or an amendment.** Write the change with `@amends` in its own file and check that it does not conflict with the article it changes or leave a gap.
- **Reviewing a contract before signing.** The [California manager agreement](examples/contracts/employment/README.md) checks a severance release against the ADEA and keeps Edwards (non-compete), Armendariz (arbitration) and Oubre (release) as regression tests.
- **Tax and benefit rules as code.** A calculator runs the same file the checker proved. `@check` and `@explore` find cliffs and marriage penalties, like the EITC findings above.
- **Compliance with deadlines.** A function returns the duties that apply on a date, with their deadlines and fines ([GDPR art. 33](examples/eu/gdpr/art33.stone)).
- **Auditing existing law.** Encode the text as written and let the solver list its faults ([US Code](laws/us-lean-faults/README.md), [Italian tax](laws/it-tax/README.md)).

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

```python
# examples/contracts/employment/manager.stone: an employment contract imports the statutes that govern it
from std.law.us.ca.bpc.s16600 import Restraint, void
from std.law.us.ca.cases.armendariz import Arbitration, ArbitrationDefects, arbitration_defects
from std.law.us.usc.t29.s626 import Release, ReleaseDefects, release_defects, passes_screen
```

- A **contract** is its clauses plus the statutes that override them, checked before anyone signs.
- A **new law** is checked against the laws it amends and imports: no new conflicts, gaps, cycles or dead rules.
- **Trust** (planned, not started): a Lean model of Stone's core semantics (rule groups, `beats`, units), like AWS Cedar's, to prove that the solver encoding matches it. Drafters never see Lean.
- **Tooling** (planned): literate `.stone.md` files, a browser playground and editor support.

Today there are 8 packs: Italian tax, civil, and penal and administrative law; US tax, labor and benefits, and the US Code faults; work and commercial contracts. Each has `test` blocks and an `@expect` with a reason on every accepted finding.

## The language in one table

| Construct | Example |
| --- | --- |
| Closed set | `class Filing(Enum): JOINT; SINGLE` (one per line) |
| Facts | `class Taxpayer:` with typed fields |
| Law | `def salt_cap(t: Taxpayer, year: Int) -> Money:` |
| Legal case | `rule "(7)(A)(iii)" if 2026 < year < 2030, beats "(7)(A)(iv)":` |
| Exhaustive choice | `match` on enums, `Int` or `Optional`. Group alternatives with `case RACE \| COLOR:` |
| Duty | `return must(c, "notify the authority", by=deadline, else_=fine)` |
| Property | `@check def name(a: Taxpayer): assume ...; assert ...` |
| State machine | `@invariant(init=init, step=step) def name(s: State): assert ...` |
| Accepted finding | `@expect("gap", "the text leaves 2018 to 2024 open")` above a `def` or `rule` |
| Test case | `test "name" at date(2025, 4, 15): assert f(x) == $10` |
| Change by another law | `@amends(ires_rate)` |
| Units | `$40_000`, `€500`, `24%`, `date(2025, 4, 15)`, `add_months(d, 3)` |

Full reference: [docs/spec.md](docs/spec.md). Examples (Italian corporate tax and theft sentencing, US SALT cap and three US Code faults, GDPR breach notification, a lease, an escrow contract, a notification queue, two math proofs): [examples/](examples/). Docs: https://stonelang.org.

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
