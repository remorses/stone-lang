---
title: Stone language reference (v0.2)
description: Syntax, types and semantics of Stone, a Python-syntax language for laws, contracts and norms. The contract between the frontend, type checker, interpreter and SMT checker.
---

# Stone v0.2

Stone looks like Python. A law is a set of **pure functions** over **facts** (the inputs a judge or a party supplies). Running a function is what a judge does: facts in, outcome out (a tax, a penalty, a duty), with a trace of which rules applied. Checking a program is what a careful drafter does: the checker looks for conflicting rules, gaps, cycles and failed properties, and shows a concrete case for each.

```python
"""Art. 77 TUIR: Determinazione dell'imposta."""

class Company:
    net_income: Money
    financial_intermediary: Bool

def ires_rate(c: Company) -> Percent:
    rule "77.1":
        "con l'aliquota del 24 per cento"
        return 24%
    rule "L. 208/2015, 1.65" if c.financial_intermediary, beats "77.1":
        return 27.5%

def ires(c: Company) -> Money:
    return ires_rate(c) * c.net_income

@check
def rate_is_bounded(c: Company):
    assert ires_rate(c) <= 30%
```

Files use the extension `.stone`. A file is a module; its dotted path is its path from the project root without the extension (`usc/t26/s164.stone` is `usc.t26.s164`).

## 1. Lexical structure

- **Indentation** delimits blocks exactly like Python (spaces only, tabs are an error). Newlines inside `()`, `[]`, `{}` are ignored. Comments start with `#`.
- **Identifiers**: `[A-Za-z_][A-Za-z0-9_]*`.
- **Keywords**: `class def return if elif else assert assume from import and or not True False None pass for in is`. **Soft keywords** `match case rule beats` are keywords only where a statement or clause can start with them, so `case` can still name a parameter (`def limit(case: Case)`).
- One simple statement may follow `:` on the same line (`case _: return $0`). Adjacent strings join. Trailing commas are allowed.
- **Literals**:

| Literal | Example | Type |
| --- | --- | --- |
| integer | `2311`, `40_000` | `Int` |
| decimal | `1.75`, `0.5` | `Number` |
| percent | `24%`, `3.5%` | `Percent` (stored as the fraction 0.24) |
| money | `$40_000`, `$1.50`, `€500` | `Money` |
| string | `"84.1"`, `"text"` (single or double quotes, no f-strings) | `Text` |
| triple string | `"""docstring"""` | `Text` |
| bool, none | `True`, `False`, `None` | `Bool`, `Optional[T]` |

`%` directly after a number is a percent literal. There is no modulo operator.

## 2. Items (top level)

```python
from usc.t26.s164 import salt_cap, Filing      # import names from another module

class Filing(Enum):                             # closed set of options
    JOINT
    SINGLE

class Taxpayer:                                 # record (like a dataclass); fields are facts
    filing: Filing
    magi: Money
    spouse: Optional[Taxpayer]                  # records may not contain themselves directly; Optional is fine
    revenue: dict[Int, Money]
    losses: list[Loss]
    assume magi >= $0                           # invariant: holds for every Taxpayer (section 3, Record invariants)

LIMIT = $10_000                                 # constant, evaluated at build time

@check                                          # property checked for every input
@amends(target)                                 # adds this function's rules to `target` (another law)
def name(param: Type, ...) -> Type:
    """optional docstring"""
    ...
```

A module may start with a docstring. Item order does not matter. Names are unique per module. Parameters and locals may shadow builtins (`year` as a parameter hides `year(d)` in that function).

## 3. Types

| Type | Values |
| --- | --- |
| `Bool`, `Int`, `Number`, `Text` | as in Python; `Number` is an exact rational, never a float |
| `Money` | exact rational amount; one currency per program (the symbol is kept for display) |
| `Percent` | exact rational fraction |
| `Date` | a calendar day; built with `date(2025, 4, 15)` |
| `Norm` | a duty, permission or prohibition, built with `must`, `may`, `must_not` |
| `Optional[T]` | `None` or a `T` (a `T` value converts to `Optional[T]` implicitly) |
| `list[T]` | finite list |
| `dict[K, V]` | finite map; `d[k]` is a `V` and fails at run time if `k` is missing |
| enum, record names | user types |

`Int` converts to `Number` implicitly. Nothing else converts implicitly.

### Arithmetic with units

| Expression | Result |
| --- | --- |
| `T + T`, `T - T` for `T` in `Int, Number, Money, Percent` | `T` (`Int` with `Number` gives `Number`) |
| `Money * Int/Number/Percent` (either order) | `Money` |
| `Percent * Percent` | `Percent` |
| `Percent * Int/Number` (either order) | `Number` ("96 percent of the length" is a length, not a percent) |
| `Int * Int` | `Int`; `Number * Number` is `Number` |
| `Money / Int/Number` | `Money`; `Money / Money` is `Number` |
| `Int / Int`, `Number / Number` | `Number` (exact) |
| `Percent / Int/Number` | `Percent` |
| `Date + Int`, `Date - Int` | `Date` (days); `Date - Date` is `Int` (days) |
| `x ** n` for `x` in `Int, Number, Percent` | the type of `x`; `n` is an `Int` literal or constant from 0 to 1000 (`50% ** 2` is `25%`, `x ** 0` is 1) |
| `Money * Money`, `Money + Percent`, `Money ** 2`, ... | type error |

Comparisons `== != < <= > >=` need the same type (with `Int`/`Number` promotion); chains work like Python (`2026 < year < 2030`). Enums, `Text`, `Bool`, `Optional` support only `==` and `!=`. Any optional compares with `None`: `x == None` or `x is None`, `x != None` or `x is not None` (`is` only compares with `None`).

`x in xs` and `x not in xs` are true when `x` is (not) equal to an item of the list `xs`, or to a key of the dict `xs`; the items must support `==` (`filing in [JOINT, SURVIVING]`). `in` is not chained with other comparisons.

### Optional narrowing

Where a condition proves that an optional path is not `None`, the path reads as its value (`Optional[T]` becomes `T`), like Python type checkers do. A path is a parameter or local, or fields of one (`c.spouse`, `c.spouse.income`): values are immutable, so a path keeps its value.

```python
def late(i: Invoice, on: Date) -> Bool:
    return i.paid_on is not None and i.paid_on > on        # right side of `and`

def household(p: Person) -> Money:
    if p.spouse is None:
        return p.income
    return p.income + p.spouse.income                      # the rest after `if ... is None: return`

def rate(agreed: Optional[Percent], legal: Percent) -> Percent:
    rule "1284 c. 3" if agreed != None and agreed > legal:  # condition and body of the rule
        return agreed
    rule "1284 c. 1" else:
        return legal
```

| Where | Known not `None` |
| --- | --- |
| right side of `a and b` / `a or b` | what `a` true / `a` false proves |
| `x if c else y`, `if`/`elif`/`else` branches | what `c` true proves in the first, `c` false in the others (and every earlier condition false) |
| after an `if` statement | what is proved in every branch that does not return (the missing `else` counts as a branch) |
| after `assume c` and `assert c` | what `c` true proves |
| body of `rule "x" if c:` and the element of `sum(e for v in vs if c)` | what `c` true proves |

`x != None` and `x is not None` prove `x`; `x == None` and `x is None` prove it when false; `not`, `and`, `or` combine facts. A `match` with a `case None:` matches a narrowed path as the optional.

### Record invariants

`assume` lines in a class body name fields directly and hold for every value of the record:

```python
class Lease:
    rent: Money
    deposit: Money
    start: Date
    end: Optional[Date]
    assume rent > $0
    assume $0 <= deposit <= rent * 3
    assume end is None or start < end
```

- `stone run`: a fact (at any depth: a field, a list item, a dict value, an optional) that breaks an invariant is an error `invariant` naming the input path, the class and the condition. A record built in code (`Lease(...)`, `replace(...)`) that breaks one is a run-time error `invariant`.
- `stone check`: every symbolic value of the record (parameters, nested fields, list items, dict values) satisfies the invariants, so functions need no `assume realistic(x)`. A record built in code that can break an invariant is a finding `invariant` with a witness, like a broken precondition.

An invariant may call functions; one that builds its own record again fails with `recursion`.

## 4. Statements

| Statement | Meaning |
| --- | --- |
| `x = expr` | bind a local; each name is bound once per function |
| `return expr` | result of the function |
| `if c:` / `elif c:` / `else:` | ordered choice, as in Python |
| `match e:` / `case P:` | exhaustive choice; patterns: an enum variant (`JOINT` or `Filing.JOINT`), `None`, a name (binds the value of a non-`None` optional), `_` |
| `rule "cite" if c:` | a legal case (see 5) |
| `rule "cite" if c, beats "c1", "c2":` | a case that wins over the rules cited `c1`, `c2` |
| `rule "cite":` | a case that always applies |
| `rule "cite" else:` | applies only when no other rule of the group applies |
| `assert c` | must hold; in `@check` functions it is the property to prove |
| `assume c` | in a `@check` function: restricts the inputs considered. At the start of any other function: a **precondition**. The checker assumes it when analyzing the function and reports a call that can break it; running a call that breaks it is an error. In a class body: an **invariant** (section 3) |
| `pass` | nothing |

Every path of a function with a return type must end in `return` (or in a rule group). A string literal as the first statement of a function is its docstring; as the first statement of a `rule` block it is the **quote** of the law's words.

## 5. Rules: the legal core

A function body may end with a **rule group**: one or more consecutive `rule` statements (optionally after `x = ...` bindings). Rules are **not ordered**. To evaluate the group:

1. Find the **applicable** rules: those whose condition is true (`rule "c":` is always applicable).
2. Remove every applicable rule that is **beaten** by another applicable rule (`beats "c"` beats every rule of the group whose cite is `"c"`).
3. If no non-`else` rule is applicable, the `else` rule (at most one) is the only candidate.
4. Evaluate the bodies of the remaining rules. If no rule was applicable: error **gap** ("no rule applies"). If rules were applicable but all of them are beaten: error **conflict**. If the remaining rules return different values: error **conflict**. Otherwise that value is the result.

Every rule condition is evaluated, so a run-time error in any condition fails the group. A rule never beats itself.

Rules with the same cite are allowed (one paragraph with several cases). Every `beats` cite must name a rule of the same group (after amendments are merged).

### Amendments

```python
@amends(usc.t11.s1182.debt_limit)     # or an imported name: @amends(debt_limit)
def cares_limit(case: Case) -> Money:
    rule "Pub. L. 116-136 §1113" if case.filed >= date(2020, 3, 27), beats "(1)(A)":
        return $7_500_000
```

The function must have the same parameter types and return type as the target and contain only a rule group. Its rules are added to the target's rule group (parameters renamed by position). The function itself cannot be called.

## 6. Expressions

Python precedence: `x if c else y` < `or` < `and` < `not` < comparisons (`== != < <= > >= in not in is is not`) < `+ -` < `* /` < unary `-` < `**` (right associative: `-x ** 2` is `-(x ** 2)`) < call, `.field`, `[index]`.

- `f(a, b)`, `f(a, key=b)`: calls with positional and keyword arguments.
- `Record(field=value, ...)`: builds a record (all fields required).
- `replace(r, field=value, ...)`: a copy of the record `r` with the named fields changed, like `dataclasses.replace`; the values are type checked and the invariants checked again.
- `Filing.JOINT` or `JOINT`: an enum variant (bare names work when unambiguous).
- `xs[i]` (list, `Int` index from 0), `d[k]` (dict).
- `[a, b, c]`: list. `{k: v, ...}`: dict; keys must support `==`, a literal key may appear once, and a later equal computed key replaces the earlier value. An empty `{}` needs a known type (`D: dict[Int, Money] = {}`).
- Aggregates over a generator, the only form of iteration: `sum(e for x in xs if c)`, `any(...)`, `all(...)`, `min(...)`, `max(...)`, `count(x for x in xs if c)`. Iterating a dict gives its keys.

### Builtins

| Builtin | Meaning |
| --- | --- |
| `min(a, b, ...)`, `max(a, b, ...)` | same numeric type |
| `abs(x)`, `floor(x)`, `ceil(x)` | `floor`/`ceil` of `Number` give `Int`; of `Money` give `Money` (whole units) |
| `round(x, digits)` | half away from zero; for `Percent`, digits count percentage points (`round(24.567%, 1)` is `24.6%`) |
| `len(xs)` | `Int` |
| `range(a, b)` | `list[Int]` from `a` to `b - 1` |
| `add_months(d, n)` | same day `n` months later; clamped to the last day of a shorter month (31 Jan + 1 month is 28 or 29 Feb) |
| `date(y, m, d)`, `year(d)`, `month(d)`, `day(d)` | dates; arguments may be any `Int` expressions, an invalid date is a run-time error |
| `must(who, action, by=date, else_=value)` | a duty; `by` and `else_` are optional |
| `may(who, action, by=date)`, `must_not(who, action, else_=value)` | permission (lapses after `by`, optional), prohibition |
| `replace(r, field=value, ...)` | copy of a record with fields changed |

## 7. Recursion

Direct recursion is allowed only when one `Int` argument of every recursive call is the parameter minus a positive constant (`year - 1`) and the call is inside a branch or rule that a base case can stop. Mutual recursion is an error (**cycle**).

## 8. Running (the judge)

`stone run file.stone function --input facts.json` evaluates a function. The JSON object maps parameter names to values:

| Type | JSON |
| --- | --- |
| `Bool`, `Text` | `true`, `"text"` |
| `Int` | `2025` |
| `Number`, `Money`, `Percent` | a number or a string with an exact decimal: `40000`, `"1.75"`; `Percent` as a fraction (`0.24`) or `"24%"` |
| `Date` | `"2025-04-15"` |
| enum | `"JOINT"` |
| record | object with every field; must satisfy the record's invariants (error `invariant`) |
| `Optional[T]` | `null` or the `T` |
| `list[T]`, `dict[K, V]` | array; dict as an array of `[key, value]` pairs or, for `Text`/`Int` keys, an object |

Output: the value as JSON plus a **trace**: every rule group evaluated, with the applicable rules, the winning cite, its quote and its value.

## 9. Checking (the drafter)

`stone check file.stone` runs, in order:

1. Parse, resolve names, type check (errors stop here).
2. **Cycles** in the call graph (section 7).
3. For every rule group, with the solver, over all inputs that satisfy the parameter types and the record invariants:
   - **conflict**: two rules can both remain after `beats` and return different values. The report shows a witness input.
   - **gap**: no rule applies and there is no `else`.
   - **dead rule**: a rule's condition can never be true, or it is always beaten.
4. Every **missing dict key** and **list index out of range** the solver can reach (a gap in the facts), and every record built in code that can break an **invariant**.
5. Every `@check` function: the solver searches inputs that satisfy all `assume`s and break an `assert`. `unsat` means proved for all inputs within the encoding.

Results are `proved`, `failed` (with a witness) or `unknown` (the solver gave up, or the encoding does not cover a construct, such as unbounded lists).
