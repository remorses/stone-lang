# Stone

A small language for **laws, contracts and norms** that looks like Python. You can **run** a law on the facts of a case, like a judge, and **check** it like a careful drafter: the checker finds conflicting rules, gaps, circular definitions and broken properties, and gives a concrete case for each one.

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

`stone check` turns every rule group, run-time error and `@check` property into a question for the [Z3](https://github.com/Z3Prover/z3) solver. Each answer is `proved`, `failed` with a concrete case, or `unknown`.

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
| A helper called outside its precondition (`assume`) | **precondition** |

A deterministic Z3 work limit (`--rlimit`) decides every answer, so answers are **cached** (`~/.cache/stone`) and a check after a small edit solves only the queries that changed. Large packs can be **split across machines** and merged into the same report:

```bash
stone check it/ --shard 0/4 --json out/shard-0.json       # on each of 4 machines
stone check --merge out/*.json                           # same output and exit code as one run
```

Details and a GitHub Actions example: [CLI reference](https://stonelang.org/docs/reference/cli).

## The language in one table

| Construct | Example |
| --- | --- |
| Closed set | `class Filing(Enum): JOINT; SINGLE` (one per line) |
| Facts | `class Taxpayer:` with typed fields |
| Law | `def salt_cap(t: Taxpayer, year: Int) -> Money:` |
| Legal case | `rule "(7)(A)(iii)" if 2026 < year < 2030, beats "(7)(A)(iv)":` |
| Exhaustive choice | `match c.sale: case None: ... case s: ...` |
| Duty | `return must(c, "notify the authority", by=deadline, else_=fine)` |
| Property | `@check def name(a: Taxpayer): assume ...; assert ...` |
| Accepted finding | `@expect("gap", "the text leaves 2018 to 2024 open")` above a `def` or `rule` |
| Test case | `test "name" at date(2025, 4, 15): assert f(x) == $10` |
| Change by another law | `@amends(ires_rate)` |
| Units | `$40_000`, `€500`, `24%`, `date(2025, 4, 15)`, `add_months(d, 3)` |

Full reference: [docs/spec.md](docs/spec.md). Examples (Italian corporate tax and theft sentencing, US SALT cap and three US Code faults, GDPR breach notification, a lease, an escrow contract): [examples/](examples/).

## Install

Build from the repository with Cargo, CMake 3.26+, Python 3, and a C++20 compiler.
The first build takes several minutes because Cargo compiles Z3 and links it into Stone. No separate Z3 install is needed.

```bash
cargo install --path . --locked
```

## How it works

```
 .stone ─▶ lexer ─▶ parser ─▶ AST ─▶ loader ─▶ typeck ─▶ typed IR ─┬─▶ eval      facts in, value + trace out
                                                                └─▶ smt       IR ─▶ SMT-LIB ─▶ embedded Z3
```

The interpreter and the symbolic compiler implement the same semantics twice, like [Cedar](https://github.com/cedar-policy/cedar)'s evaluator and SymCC. The lexer follows [Ruff](https://github.com/astral-sh/ruff)'s Python lexer. Details: [AGENTS.md](AGENTS.md), [docs/references.md](docs/references.md).
