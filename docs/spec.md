---
title: Stone language reference (v0.3)
description: Syntax, types and semantics of Stone, a language for laws, contracts and norms. The contract between the frontend, type checker, interpreter and SMT checker.
---

# Stone v0.3

A law is a set of **pure functions** over **facts** (the inputs a judge or a party supplies). Running a function is what a judge does: facts in, outcome out (a tax, a penalty, a duty), with a trace of which rules applied. Checking a program is what a careful drafter does: the checker looks for conflicting rules, gaps, cycles and failed properties, and shows a concrete case for each.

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

Files use the extension `.stone`. A file is a module; its dotted path is its path from the project root without the extension (`usc/t26/s164.stone` is `usc.t26.s164`).

**The standard library** reserves `std` and its submodules for the law library embedded in the binary. `from std.law.us.usc.t29.s206 import standard_rate` works under any root. Local files cannot replace a built-in module. Stone loads the requested modules and their dependencies, not every law in the library. Unknown standard library paths and names are compile errors with a nearest-match suggestion. `stone std` lists paths. `stone std <path>` prints the bundled source. The snapshot changes when you install a different build, not when you change `--at`.

## 1. Lexical structure

- **Indentation** delimits blocks (spaces only, tabs are an error). Newlines inside `()`, `[]`, `{}` are ignored. Comments start with `#`.
- **Identifiers**: `[A-Za-z_][A-Za-z0-9_]*`.
- **Keywords**: `class def return if elif else assert assume from import and or not True False None pass for in is lambda`. **Soft keywords** `match case rule beats test explore` are keywords only where a statement, item or clause can start with them, so `case` or `test` can still name a parameter or field (`def limit(case: Case)`).
- One simple statement may follow `:` on the same line (`case _: return $0`). Adjacent strings join. Trailing commas are allowed.
- **Literals**:

| Literal | Example | Type |
| --- | --- | --- |
| integer | `2311`, `40_000` | `Int` |
| decimal | `1.75`, `0.5` | `Number` |
| percent | `150%`, `50%` | `Percent` (`150%` is stored as 1.5) |
| money | `$40_000`, `$1.50`, `€500` | `Money` |
| string | `"207(a)(1)"`, `"text"` (single or double quotes, no f-strings) | `Text` |
| triple string | `"""docstring"""` | `Text` |
| bool, none | `True`, `False`, `None` | `Bool`, `Optional[T]` |

`%` directly after a number is a percent literal. There is no modulo operator.

## 2. Items (top level)

```stone
from usc.t26.s164 import salt_cap, Filing      # import names from another module

class Filing(Enum):                             # closed set of options
    JOINT
    SINGLE

class Taxpayer:                                 # record; fields are facts
    filing: Filing
    magi: Money
    spouse: Optional[Taxpayer]                  # records may not contain themselves directly; Optional is fine
    revenue: dict[Int, Money]
    losses: list[Loss]
    assume magi >= $0                           # invariant: holds for every Taxpayer (section 3, Record invariants)

LIMIT = $10_000                                 # constant, evaluated at build time
assert LIMIT > $0, "limit must be positive"     # checked when the module compiles

test below_cap(x: Money):                       # symbolic property (section 11)
    assert min(x, LIMIT) <= LIMIT

explore capped(x: Money):                       # find both bounds (section 9)
    assume x >= $0
    return min(x, LIMIT)

@invariant(init=init, step=step, depth=4)       # state-machine invariant (section 12)
@amends(target)                                 # adds this function's rules to `target` (another law)
@in_force(since=date(2024, 7, 1))               # when the function is law (section 10)
@repeals(module.function)                       # on `def f() -> Date`: ends `function` from that date
@expect("gap", "reason")                        # a finding `stone check` accepts (section 9); also on constants and rules
def name(param: Type, ...) -> Type:
    """optional docstring"""
    ...

test "concrete scenario" at date(2024, 8, 15):  # executable test block (section 11)
    assert f(x) == $100, "optional message"
```

A module may start with a docstring. Item order does not matter. Names are unique per module, except the versions of a function in time (section 10). Parameters and locals may shadow builtins (`year` as a parameter hides `year(d)` in that function).

### Module assertions

`assert condition[, message]` at module level requires a `Bool` and an optional `Text` expression. Stone evaluates the condition once per compilation, after it resolves imports, merges amendments and checks call cycles. The message runs only on failure. A false condition (`assert`) or an evaluation error stops compilation for `run`, `check` and `test`, including when the assertion belongs to an imported module.

Module assertions can use aggregates and call functions with concrete arguments. They cannot depend on `today()` or dated laws. They run in the interpreter, without solver queries or `@expect`. Use `test` for properties over symbolic inputs.

For a failed numeric comparison, Stone shows both values and the signed difference (left minus right). With `all(...)`, the diagnostic identifies the first failing binding, such as `year = 2026`.

## 3. Types

| Type | Values |
| --- | --- |
| `Bool`, `Int`, `Number`, `Text` | truth values, integers, numbers and text; `Number` is an exact rational, never a float |
| `Money` | exact rational amount; inputs have whole cents and each module uses one currency |
| `Percent` | exact rational fraction |
| `Date` | a Gregorian calendar day; facts lie in 1900-01-01 to 2199-12-31 (see Dates) |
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
| `Text + Text`, `list[T] + list[T]` | concatenate left then right, preserving duplicates |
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

Comparisons `== != < <= > >=` need the same type (with `Int`/`Number` promotion); chains work (`2026 < year < 2030` means `2026 < year and year < 2030`). Enums, `Text`, `Bool`, `Optional` support only `==` and `!=`. Any optional compares with `None`: `x == None` or `x is None`, `x != None` or `x is not None` (`is` only compares with `None`).

`x in xs` and `x not in xs` are true when `x` is (not) equal to an item of the list `xs`, or to a key of the dict `xs`; the items must support `==` (`filing in [JOINT, SURVIVING]`). `in` is not chained with other comparisons.

### Optional narrowing

Where a condition proves that an optional path is not `None`, the path reads as its value (`Optional[T]` becomes `T`). A path is a parameter or local, or fields of one (`c.spouse`, `c.spouse.income`): values are immutable, so a path keeps its value.

```stone
def late(i: Invoice, on: Date) -> Bool:
    return i.paid_on is not None and i.paid_on > on        # right side of `and`

def household(p: Person) -> Money:
    if p.spouse is None:
        return p.income
    return p.income + p.spouse.income                      # the rest after `if ... is None: return`

def rate(agreed: Optional[Percent], legal: Percent) -> Percent:
    rule "contract rate" if agreed != None and agreed > legal:  # condition and body of the rule
        return agreed
    rule "default rate" else:
        return legal
```

| Where | Known not `None` |
| --- | --- |
| right side of `a and b` / `a or b` | what `a` true / `a` false proves |
| `x if c else y`, `if`/`elif`/`else` branches | what `c` true proves in the first, `c` false in the others (and every earlier condition false) |
| after an `if` statement | what is proved in every branch that does not return (the missing `else` counts as a branch) |
| after `assume c` and `assert c` | what `c` true proves |
| body of `rule "x" if c:` (also in rule loops, where `row.field` is a path) and the element of `sum(e for v in vs if c)` | what `c` true proves |

`x != None` and `x is not None` prove `x`; `x == None` and `x is None` prove it when false; `not`, `and`, `or` combine facts. A `match` with a `case None:` matches a narrowed path as the optional.

### Record invariants

`assume` lines in a class body name fields directly and hold for every value of the record:

```stone
class Lease:
    rent: Money
    deposit: Money
    start: Date
    end: Optional[Date]
    assume rent > $0, "rent must be positive"
    assume $0 <= deposit <= rent * 3
    assume end is None or start < end
```

- `stone run`: a fact (at any depth: a field, a list item, a dict value, an optional) that breaks an invariant is an error `invariant` naming the input path, the class, the optional message and the condition. A record built in code (`Lease(...)`, `replace(...)`) that breaks one is a run-time error `invariant`.
- `stone check`: every symbolic value of the record (parameters, nested fields, list items, dict values) satisfies the invariants, so functions need no `assume realistic(x)`. Invariants hold only for values that exist, so an absent optional, an empty list or a missing dict key stays possible even when no record can satisfy them (`d > today()` on 2199-12-31). A record built in code that can break an invariant is a finding `invariant` with a witness (and the invariant's message if given), like a broken precondition.

An invariant may call functions; one that builds its own record again fails with `recursion`.

### Dates

Every **fact** date lies in **1900-01-01 to 2199-12-31**: input dates at any depth (fields, list items, dict keys and values, optionals) and the date of application `today()`. The range covers people alive today, laws still in force and 99-year leases signed now. It holds both Gregorian century rules (1900 and 2100 are not leap years, 2000 is).

- `stone run`: an input date outside the range is an error naming its path (`error: lease: start: 1850-06-01 is outside the date range 1900-01-01 to 2199-12-31`), and so is `--at` outside it. A `test` block's `at` date must be in the range (type error).
- `stone check`: every symbolic input date and `today()` is in the range, so a check needs no `assume date(1900, 1, 1) <= d`. Witnesses show real-looking dates.
- **Computed dates** (`d + n`, `add_months`, `date(y, m, d)`, literals) may leave the fact range: a lease from 2190 ends in 2220. They must stay in years -9999 to 9999, else the run-time error `date` (and a `date` finding in `stone check`).

The range is the domain of the inputs, like a parameter type. A function's own analysis covers its `Date` parameters in the range only. An error a callee has only for a computed date outside it (`band(hire + 36_500)`) is not a finding of the callee; a `test` that reaches the call fails, because it inlines the callee. Narrower bounds use invariants or `assume` (`assume date(2018, 5, 25) <= b.aware_on`).

## 4. Statements

| Statement | Meaning |
| --- | --- |
| `x = expr` | bind a local; each name is bound once per function |
| `return expr` | result of the function |
| `if c:` / `elif c:` / `else:` | ordered choice: the first true branch wins |
| `match e:` / `case P:` | exhaustive choice over an enum, `Int` or `Optional[T]` |
| `rule "cite" if c:` | a legal case (see 5) |
| `rule "cite" if c, beats "c1", "c2":` | a case that wins over the rules cited `c1`, `c2` |
| `rule "cite":` | a case that always applies |
| `rule "cite" else:` | applies only when no other rule of the group applies |
| `assert c[, msg]` | must hold; in properties it is the property to prove. Optional `msg` (`Text`) appears in run-time errors, `stone check` findings next to the witness, and `stone test` failures |
| `assume c[, msg]` | in a property: restricts the inputs considered. At the start of any other function: a **precondition**. The checker assumes it when analyzing the function and reports a call that can break it (with `msg`, if given, next to the witness); running a call that breaks it is an error. In a class body: an **invariant** (section 3). Optional `msg` is any `Text` expression, evaluated only when `c` fails |
| `pass` | nothing |

Every path of a function with a return type must end in `return` (or in a rule group). A string literal as the first statement of a function is its docstring; as the first statement of a `rule` block it is the **quote** of the law's words.

### Match patterns

`match` evaluates its subject once. Each `case` has one body. Use `|` between variants of the same enum (`case SINGLE | Filing.SEPARATE:`) or between integer literals (`case -1 | 0:`). For an optional, `case None:` handles absence and `case x:` binds the inner value. Optional patterns and `_` must stand alone.

The compiler rejects repeated alternatives within or across cases, even if only part of a group overlaps. A final `case _:` covers all remaining values. It is required for `Int`, even with an `assume` bound, and unreachable if earlier cases already cover every value.

## 5. Rules: the legal core

A function body may end with a **rule group**: one or more consecutive `rule` statements (optionally after `x = ...` bindings). Rules are **not ordered**. To evaluate the group:

1. Find the **applicable** rules: those whose condition is true (`rule "c":` is always applicable).
2. Remove every applicable rule that is **beaten** by another applicable rule (`beats "c"` beats every rule of the group whose cite is `"c"`).
3. If no non-`else` rule is applicable, the `else` rule (at most one) is the only candidate.
4. Evaluate the bodies of the remaining rules. If no rule was applicable: error **gap** ("no rule applies"). If rules were applicable but all of them are beaten: error **conflict**. If the remaining rules return different values: error **conflict**. Otherwise that value is the result.

Every rule condition is evaluated, so a run-time error in any condition fails the group. A rule never beats itself.

Rules with the same cite are allowed (one paragraph with several cases). Every `beats` cite must name a rule of the same group (after amendments are merged).

### Rule tables

At build time, `for` in a rule group copies its rules once per row. The table must name a nonempty module constant of type `list[T]`. A loop can appear before, between or after ordinary rules.

Use the first three [IRS brackets for a single filer in 2025](https://www.irs.gov/filing/federal-income-tax-rates-and-brackets). The input is **taxable income**, up to $103,350. The result is the rate on the last dollar, not the tax on the entire income. The row labels are local names.

```stone
class Bracket:
    cite: Text
    low: Money
    high: Money
    rate: Percent

BRACKETS = [
    Bracket(cite="Single 1", low=$0, high=$11_925, rate=10%),
    Bracket(cite="Single 2", low=$11_925, high=$48_475, rate=12%),
    Bracket(cite="Single 3", low=$48_475, high=$103_350, rate=22%),
]

def marginal_rate(income: Money) -> Percent:
    assume $0 < income <= $103_350
    for b in BRACKETS:
        rule b.cite if b.low < income <= b.high:
            return b.rate
```

Rows have **no priority**. Overlapping ranges can conflict. `rule` and `beats` citations must evaluate to constant `Text`, such as `b.cite` or `"bracket " + b.cite`. Tables and citations can use builtins but cannot call user functions. Diagnostics number rows from zero.

### Amendments

```stone
@amends(usc.t11.s1182.debt_limit)     # or an imported name: @amends(debt_limit)
def cares_limit(case: Case) -> Money:
    rule "Pub. L. 116-136 §1113" if date(2020, 3, 27) <= case.filed <= date(2022, 3, 27), beats "(1)(A)":
        return $7_500_000
```

`@amends(day_rate, night_rate)` adds the same rules to both targets. The amendment must contain only a rule group. Its parameter types and return type must match every target. Stone binds parameters by position and resolves `beats` in each target separately. For example, `beats "contract"` requires a `"contract"` rule in both groups. The amendment itself cannot be called.

#### `prior` in amendments

Inside an `@amends` function's rule conditions and bodies, the name `prior` evaluates to the value the target's rule group would return **without this amendment's rules** (the target plus all other non-relative amendments):

```stone
@amends(night_fine)
def night_surcharge(f: Fine) -> Money:
    rule "sample night surcharge" if f.at_night, beats "base fine":
        return prior * 4 / 3
```

Precisely: when a rule written by amending function `A` reads `prior`, Stone evaluates the target's merged rule group excluding all rules of `A` and excluding all rules of any other amending function `B` that also uses `prior`, **unless** `A` strictly outranks `B` through `beats` (there is a `beats` path from `A` to `B` and none from `B` back to `A`). Consequently:

- Two independent relative amendments do not see each other's rules; if both apply and return different values, the merged group reports a `conflict` as usual.
- One relative amendment that explicitly `beats` another stacks on top of it cleanly without cycles.
- Non-relative amendments (which do not read `prior`) are included in `prior`.
- In multi-target `@amends(f, g)`, `prior` refers to the target currently being evaluated.
- In dated amendments (`@in_force` on `@amends`), `prior` evaluates the rest of the group at the same `today()`.
- If the remaining rules have a gap or conflict, `prior` propagates that `gap` or `conflict` (in both `stone run` and `stone check`).
- Reading `prior` outside an `@amends` function is a `name` error (`unknown name 'prior'`).

## 6. Expressions

Precedence, lowest to highest: `x if c else y` < `or` < `and` < `not` < comparisons (`== != < <= > >= in not in is is not`) < `+ -` < `* /` < unary `-` < `**` (right associative: `-x ** 2` is `-(x ** 2)`) < call, `.field`, `[index]`.

- `f(a, b)`, `f(a, key=b)`: calls with positional and keyword arguments.
- `Record(field=value, ...)`: builds a record (all fields required).
- `replace(r, field=value, ...)`: a copy of the record `r` with the named fields changed; the values are type checked and the invariants checked again.
- `Filing.JOINT` or `JOINT`: an enum variant (bare names work when unambiguous).
- `xs[i]` (list, `Int` index from 0), `d[k]` (dict).
- `[a, b, c]`: list. `{k: v, ...}`: dict; keys must support `==`, a literal key may appear once, and a later equal computed key replaces the earlier value. An empty `{}` needs a known type (`D: dict[Int, Money] = {}`).
- `[e for x in xs if c]`: a list in input order. For each item, evaluate `c` first. Evaluate `e` only if `c` holds. The filter is optional. For example, `["pay " + p.name for p in people if p.eligible]` produces a `list[Text]`.
- Aggregates over a generator: `sum(e for x in xs if c)`, `any(...)`, `all(...)`, `min(...)`, `max(...)`, `count(x for x in xs if c)`, and `next((e for x in xs if c)[, default])`. Each generator or comprehension has one `for` clause. Iterating a dict gives its keys.
- Multi-list and indexed iteration inside a generator or comprehension `for` clause: `for x, y in zip(xs, ys)` (accepts two or more lists/dicts, truncating to the shortest) and `for i, x in enumerate(xs[, start])` (default `start=0`, `i` is `Int`). `zip` and `enumerate` are only valid as the iterable of a `for` clause, not as standalone values.
- Restricted `lambda`: `lambda x: expr` (or `lambda acc, x: expr`) is allowed **only** as an argument to `sorted`, `min`, `max` (`key=lambda x: ...`), and `reduce` (first argument). Lambdas are not first-class values.

### Builtins

| Builtin | Meaning |
| --- | --- |
| `min(a, b, ...)`, `max(a, b, ...)` | same numeric type, or dates (also `min(d for ...)` and `min(xs)` on a list/dict) |
| `min(xs, key=lambda x: e)`, `max(xs, key=lambda x: e)` | arg-min / arg-max: returns the element of `xs` whose key (numeric or `Date`) is smallest/largest; first element wins ties; error `empty` if `xs` is empty |
| `sorted(xs[, key=lambda x: e][, reverse=False])` | returns a stably sorted `list` of `xs` (keys of a dict); key or elements must be numeric or `Date`. Preserves input order on equal keys even with `reverse=True`. In `stone check`, constant lists of any length sort concretely, symbolic lists up to 4 items use an exact stable sorting network, and longer symbolic lists report `unknown` |
| `next((e for ... if c)[, default])` | returns the first matching item (short-circuiting), or `default` when none matches (`next(e for ...)` without a default fails with `empty`). When `default` is `None`, the result has type `Optional[T]` |
| `reduce(lambda acc, x: e, xs, initial)` | left fold over `xs` starting from `initial` (accumulator type matches `initial` and body) |
| `abs(x)` | absolute value in the input's type |
| `floor(x, digits)`, `ceil(x, digits)` | round down or up with `digits` decimal places. Without `digits`, `Int` and `Number` inputs give `Int`. With `digits`, they give `Number`. `Money` and `Percent` retain their types |
| `round(x, digits)` | round half away from zero |
| `len(xs)` | `Int` |
| `range(a, b)` | `list[Int]` from `a` to `b - 1` |
| `add_months(d, n)` | same day `n` months later, up to 120,000 months in either direction. Clamps to the last day of a shorter month. Fails if the result is out of the date range |
| `months_between(a, b)` | whole months from `a` to `b`, see below |
| `end_of_month(d)` | the last day of `d`'s month |
| `today()` | the date of application (section 10); a constant may not use it, nor call a function that does or that has a window |
| `date(y, m, d)`, `year(d)`, `month(d)`, `day(d)` | dates; arguments may be any `Int` expressions, an invalid date is a run-time error |
| `must(who, action, by=date, else_=value)` | a duty (starts `pending`); `by` and `else_` are optional |
| `may(who, action, by=date)`, `must_not(who, action, else_=value)` | permission (lapses after `by`, optional), prohibition |
| `fulfill(n)`, `breach(n)`, `excuse(n)` | return a copy of `n: Norm` with lifecycle status `fulfilled`, `breached`, or `excused` |
| `is_pending(n)`, `is_fulfilled(n)`, `is_breached(n)`, `is_excused(n)` | `Bool`: test the lifecycle status of `n: Norm` |
| `is_overdue(n, on)` | `Bool`: true iff `n` is `must`, `pending`, has a `by` date, and `on > by` |
| `n.by`, `n.action`, `n.kind` | read fields of `n: Norm`: `Optional[Date]` (supports `is not None` narrowing), `Text`, `Text` (`"must"`, `"may"`, `"must_not"`) |
| `replace(r, field=value, ...)` | copy of a record with fields changed |

Rounding defaults to zero decimal places. The magnitude of `digits` must be at most 1000. Negative digits round to the left of the decimal point. For `Percent`, digits count percentage points. For example, `floor(24.567%, 1)` gives `24.5%`.

`months_between(a, b)` counts months like `add_months` (years × 12 + months), truncated toward zero and anchored at `a`:

- `a <= b`: the largest `n` with `add_months(a, n) <= b`.
- `b < a`: the smallest `n` (negative) with `add_months(a, n) >= b`.

| `a` | `b` | `months_between(a, b)` |
| --- | --- | --- |
| 2025-01-31 | 2025-02-28 | `1` (31 Jan + 1 month is 28 Feb) |
| 2025-01-31 | 2025-02-27 | `0` |
| 2020-02-29 | 2021-02-28 | `12` |
| 2025-02-28 | 2025-01-31 | `0` |
| 2025-03-31 | 2025-02-28 | `-1` |

Days between two dates need no builtin: `b - a` is an `Int`.

## 7. Recursion

Direct recursion is allowed only when one `Int` argument of every recursive call is the parameter minus a positive constant (`year - 1`) and the call is inside a branch or rule that a base case can stop. Mutual recursion is a compile-time **cycle** error, including calls inside merged amendments. At run time, call nesting deeper than 1024 calls fails with a **recursion** error.

## 8. Running (the judge)

`stone run file.stone function --input facts.json [--at 2026-12-08]` evaluates a function. `--at` sets the date of application (`today()`, section 10); the default is the current date (UTC).

To replay a state machine over a list of events: `stone run file.stone [step] --replay [--init init] --input scenario.json [--trace] [--at YYYY-MM-DD]`. `step` defaults to `step` and `--init` defaults to `init`. The JSON object holds the context parameters of `init` plus `"events"` (or a bare JSON array when `init` takes no parameters). `--trace` prints each numbered step (`0. init -> ...`, `1. ev = ... -> ...`) together with the rule groups that fired on that step, and stdout prints the final state as JSON.

The JSON object maps parameter names to values:

| Type | JSON |
| --- | --- |
| `Bool`, `Text` | `true`, `"text"` |
| `Int` | `2025` |
| `Number`, `Money`, `Percent` | a number or a string with an exact decimal: `40000`, `"1.75"`. `Money` inputs must be in whole cents. `Percent` accepts a fraction (`0.24`) or `"24%"` |
| `Date` | `"2025-04-15"`, from 1900-01-01 to 2199-12-31 |
| enum | `"JOINT"` |
| record | object with every field; must satisfy the record's invariants (error `invariant`) |
| `Optional[T]` | `null` or the `T` |
| `list[T]`, `dict[K, V]` | array; dict as an array of `[key, value]` pairs or, for `Text`/`Int` keys, an object |

Output: the value as JSON. With `--trace`, Stone also prints each rule group, its arguments, the applicable rules, the winning cites, quotes and result. Identical calls appear once with a count, for example `law.rate(income=1) = 23% (2 calls)`, at the place of the first call. Indentation shows which rule group called which: a function without rules adds no level. Stone compares full values before shortening long arguments for display.

Money results stay exact. A terminating amount prints as an exact decimal. A non-terminating amount prints as a decimal rounded to cents followed by the exact fraction, for example `"230.67 (692/3)"`. Money witnesses use the currency symbol of the module that defines the function.

Both `stone run` and `stone check` compile the requested files, their imports, and amendments targeting any included module. The imports of each amendment are included too. Errors outside this set do not stop the command.

## 9. Checking (the drafter)

`stone check file.stone` checks definitions in the named files. The solver includes callee bodies when a check needs them. It runs these steps:

1. Parse, resolve names, type check (errors stop here).
2. **Cycles** in the call graph (section 7).
3. For every rule group, with the solver, over all inputs that satisfy the parameter types (with input dates in the fact range) and the record invariants:
   - **conflict**: two rules can both remain after `beats` and return different values. The report shows a witness input.
   - **gap**: no rule applies and there is no `else`.
   - **dead rule**: a rule can never win. If it is always beaten, the finding names its beaters. Rule return values do not determine deadness.
4. Every **missing dict key** and **list index out of range** the solver can reach (a gap in the facts), and every record built in code that can break an **invariant**.
5. Every property: the solver searches for inputs that pass the `assume`s and break an `assert` or cause a run-time error that no `@expect` accepts (see "Flaws in the law you call" below). A run-time error while evaluating an assumption also fails the check. The command lists each proved check by name.
6. Every `@invariant` function (section 12): proves state-machine safety by induction (base case + inductive step) or checks bounded traces up to `depth` events (`depth=k` on the decorator or `--depth k` on the CLI).
7. Every `explore` function: the solver searches for the minimum and maximum result and shows inputs that attain each limit. It reports an unbounded direction as `unbounded` and an unattained bound as `unknown`.
8. Time (section 10): **repealed-reference**, a call that can reach a function not in force at `today()`; **version-gap**, days between the first and last version of a function on which no version is in force. A witness shows `today() = ...` when the law depends on the date.

Results are `proved`, `failed` (with a witness and failure details) or `unknown` (the solver gave up, or the encoding does not cover a construct, such as unbounded lists).

Failure diagnostics evaluate the offending expression on the witness model so you can see both *what* failed and *why* (matching what `stone run` computes on that witness):

- **`assert`, `check-failed`, `invariant-failed`**: the failing comparison or boolean clause (`failed: balance() >= $0 -> -$10 >= $0 is False`), non-literal sub-values and one level of callee locals/sub-values or winning rule cites and quotes (`balance() = -$10 (o = $150, c = $140)`), the failing element for `all(...)`, or callee conflict/gap details.
- **`conflict`**: surviving rules and their values, the statutory quotes when present, or the beating cycle when every applicable rule is beaten.
- **`gap`**: the rules that did not apply and why each rule's condition evaluated to `False`.
- **`dead-rule`**: labels pointing to the beating rules in source when a rule is always beaten.
- **`precondition` and `invariant`**: the callee arguments or constructed record fields and why the `assume` condition failed.
- **`missing-key`, `division`, `empty`, `date`, `range`, `repealed-reference`, `version-gap`**: the missing key (plus available keys for literal dicts) or out-of-range index and list length, dividend and zero divisor, empty-sequence filter count, invalid date or shift, offending range/digits/months value, exact repeal date or in-force window, and both surrounding versions on a version gap.

### Expected findings (`@expect`)

A model can preserve a gap in the text so that later edits do not silently decide the missing case. `@expect(kind, reason)` accepts one kind of finding on one item and says why:

```stone
# examples/us/usc/t16/s5502.stone
@expect("gap", "(6)(A) covers vessels built after July 18, 1982 and (6)(B) those built before it: a vessel built on that day has no length.")
def length(v: Vessel) -> Number:
    ...

# examples/contracts/ca_lease/lease.stone: the statute's rule, added by @amends, beats the clause
def cleaning_fee_kept(l: Lease) -> Money:
    @expect("dead-rule", "Civ. Code §1950.5(n) bars nonrefundable security and beats this clause in every case, so the clause is void.")
    rule "Lease §4(b)":
        return l.cleaning_fee
```

`stone check` tests the model: it exits with 1 unless every finding is expected.

- **Where:** a finding belongs to the narrowest item. A `dead-rule` finding belongs to its rule: write `@expect("dead-rule", reason)` on the line above the `rule` (also inside a rule table loop or an `@amends` function). Every other finding belongs to its function, named property, `@invariant` or constant. A rule accepts only `"dead-rule"` and `"unknown"`; a function or constant accepts every kind except `"dead-rule"`. An `@amends` function takes no function-level `@expect`: its conflicts and gaps belong to the target.
- **Kinds:** the code `stone check` prints in brackets: `conflict`, `gap`, `dead-rule`, `missing-key`, `division`, `assert`, `empty`, `date`, `range`, `precondition`, `invariant`, `repealed-reference`, `constant`, `call`, `check-failed` (a `test`), `invariant-failed` (an `@invariant`), `version-gap`, `unknown`. Another text is a compile error.
- **Reason:** required, a non-empty string literal. For a law it is the analysis of the text: why the finding is real and accepted. Adjacent strings join, so a long reason can span lines inside the parentheses.
- **Matching:** one `@expect` accepts every finding of its kind on its item. An item can have several `@expect`s. An accepted finding prints one line with its reason instead of its diagnostic, then its witness indented below (`  witness: year = 2018`; `  trace:` for an `@invariant`, `  unknown: <solver note>` for an unknown, `  why: <beating rule>` for a dead rule). Findings of one item with the same kind share a line (`, 2 findings`) and show the first witness:

  ```
  expected gap in `length` (us/usc/t16/s5502.stone:19): (6)(A) covers vessels built after July 18, 1982 and (6)(B) those built before it: a vessel built on that day has no length.
    witness: v = Vessel(built=1982-07-18, waterline_length=0, stem_to_rudder=0, registered_length=0)
  ```

- **Errors:** a failed or unknown finding without a matching `@expect` is an error, also kinds that used to be warnings (`dead-rule`, `version-gap`, `unknown`). An `@expect` that matches no finding is the error `unused-expect`, like an unused `@ts-expect-error`: remove it when the finding is gone.
- **One day (`--at`):** a check of one day sees fewer cases than a check of every day, so an `@expect` whose finding exists only on other days is not reported as unused. Findings of that day still need their `@expect`.
- **Unknown:** an unknown result is never success. It is an error unless its item has `@expect("unknown", reason)`; the reason says why the checker cannot decide (lists longer than 3 items, recursion deeper than 8 calls, nonlinear arithmetic). An unknown from the wall-clock `--timeout` depends on machine load; one from `--rlimit` does not. An unknown never matches the kind of its question: a gap the solver cannot decide needs `"unknown"`, not `"gap"`.
- **Summary:** the last line counts them: `4 queries: 3 proved, 1 failed, 0 unknown; 1 expected, 0 unexpected`, plus `, N unused @expect` when there are any.
- **Shards:** each shard judges the `@expect`s of the functions it solved (shard 0 also those of version gaps); `--merge` prints the same report as one unsharded run. `--json` adds `"expected": reason` to each accepted finding.

#### Flaws in the law you call

A program that calls a flawed law still checks cleanly. A property or `@invariant` fails when it can reach a run-time error, in its own body or in a callee, unless an `@expect` accepts that error:

1. **The law's own `@expect`.** An error accepted by an `@expect` of the function that holds it (the caller, for a broken precondition) stays accepted in every property that reaches it, like a Lean theorem that uses a lemma proved with `sorry`.
2. **The property's `@expect`.** `@expect(kind, reason)` on a property or `@invariant` accepts every error of that kind it reaches, also in callees: use it for a flaw the law does not accept. It wins over the law's `@expect`, so the program's reason is printed.

The property is then checked on every input where no accepted error happens: an error stops the run, so the asserts after it are never reached. A `call` (an approximation of the checker) is never accepted.

Save the following files as `law/shift.stone` and `user.stone` under one root.

For [5 U.S.C. § 5343(f)](https://www.law.cornell.edu/uscode/text/5/5343), take the two shift majorities as facts. This example covers regularly scheduled, nonovertime work for a covered federal prevailing-rate employee. The windows overlap from 11 p.m. to midnight. The **$20 base rate** comes from a fictional contract, not the statute.

```stone
class Shift:
    mostly_evening: Bool
    mostly_night: Bool

@expect("conflict", "the evening and night windows overlap from 11 p.m. to midnight")
def premium(s: Shift) -> Percent:
    rule "(f)(1)" if s.mostly_evening:
        "a majority of the hours of which occur between 3 p.m. and midnight"
        return 7.5%
    rule "(f)(2)" if s.mostly_night:
        "a majority of the hours of which occur between 11 p.m. and 8 a.m."
        return 10%
    rule "day" else:
        return 0%

def base_rate(year: Int) -> Money:
    rule "sample contract" if year >= 2025:
        return $20
```

```stone
from law.shift import Shift, premium, base_rate

test night_gets_ten(s: Shift):
    assume s.mostly_night
    assert premium(s) == 10%

@expect("gap", "the sample contract starts in 2025")
test rate_is_positive(year: Int):
    assert base_rate(year) > $0
```

Run **`stone check user.stone`**. The first property inherits the conflict from `premium`. The second accepts the gap in `base_rate` itself. Each assertion holds where the call returns a value.

```text
expected conflict in `law.shift.premium`, reached from `night_gets_ten` (law/shift.stone:7): the evening and night windows overlap from 11 p.m. to midnight
  witness: s = Shift(mostly_evening=True, mostly_night=True)
expected gap in `law.shift.base_rate`, reached from `rate_is_positive` (law/shift.stone:17): the sample contract starts in 2025
  witness: year = 0
proved: night_gets_ten
proved: rate_is_positive
4 queries: 2 proved, 2 failed, 0 unknown; 2 expected, 0 unexpected
```

Each accepted error a property can reach is a finding of the callee: one query per function and kind, with the property in `via` (`--json`). The report above lists each property that reaches the error.

- A property's `@expect` that no reached error uses is `unused-expect`, as above. The law's `@expect`s are judged only when the law's own file is checked.
- When the solver cannot decide whether a property reaches an accepted error, the same `@expect` accepts it, with the solver's note (`unknown:`) below the line.
- **On facts nothing changes:** `stone run` still fails with the `conflict` or `gap`, because the law gives no answer. The error notes the law's reason.

**A reading decides the case.** Save `{"s": {"mostly_evening": true, "mostly_night": true}}` as `overlap.json`. The command `stone run law/shift.stone premium --input overlap.json` still fails with **`[conflict]`**. Accepting a finding does not decide the case.

In a separate project root, copy `law/shift.stone` and the JSON file. Replace `user.stone` with this **sample interpretation**. Giving the higher rate priority is a modeling choice. Using the same citation means rules that beat `"(f)(2)"` also beat this reading.

```stone
from law.shift import Shift, premium

@amends(premium)
def prefer_night(s: Shift) -> Percent:
    rule "(f)(2)" if s.mostly_night, beats "(f)(1)":
        "Sample reading: use the higher premium when both apply."
        return 10%

test night_gets_ten(s: Shift):
    assume s.mostly_night
    assert premium(s) == 10%
```

The same run now prints `"10%"`. The command `stone check user.stone` proves `night_gets_ten` without an expected conflict. Keep readings in separate roots because an amendment affects all callers under its root.

`stone check` runs each SMT-LIB query in a child process of the Stone binary (one worker per core, with a 2 GB per-worker memory limit). Z3 is statically linked, so no separate Z3 install is required. `--rlimit n` limits solver work independently of machine speed (default: 40 million Z3 work units). `--timeout ms` sets a wall-clock safety limit (default: 30,000 ms). Both limits apply per query, and `0` disables either limit. If a limit stops a query, the result is `unknown`.

Use `--dump-smt dir` to save the generated `.smt2` files. The files include the timeout. The embedded solver applies the work limit separately.

`--profile` (on `run`, `check` and `test`) records the phases as spans and sends them to the local Strada project `local-stone` (`strada dev`); workers join the same trace through `TRACEPARENT`. It never changes an answer. See `docs/profiling.md`.

### Cache, shards and merge

The work limit decides answers, so the same query gives the same answer on every machine. `stone check` uses this in two ways.

**Cache.** Each answer is stored under a key: a hash of the Z3 version, the solver settings (`--rlimit`) and the SMT-LIB script (without its timeout line). The next run reads the answer instead of solving the query again, so a check after a small edit solves only the queries that changed. The default directory is `$XDG_CACHE_HOME/stone`, else `~/.cache/stone`, shared by every checkout. `--cache dir` picks another directory, `--no-cache` always runs Z3. Answers stopped by `--timeout` or a crashed worker are never cached; answers stopped by `--rlimit` are. Delete the directory to clear it.

**Shards.** A unit is one function or constant with all its questions. Its queries depend on each other (a dead-rule query waits for another one, a witness is polished, `explore` asks twice), so units are never split. A unit's ID is its qualified name, like `us.usc.t26.s164.salt_cap` (`#2`, `#3` for later units with the same name).

```bash
stone check us/ --shard 0/4 --json out/shard-0.json    # one machine per shard, 0/4 to 3/4
stone check --merge out/*.json                          # the unsharded report and exit code
```

- Every shard compiles and plans everything, then solves its units: a hash of the unit ID modulo `n`.
- `--timings file` takes the `--json` result of an earlier run. Units with a known cost go longest first to the least loaded shard. The cost is the Z3 work units the unit used, which does not depend on the machine. Units without a known cost use the hash. If the file does not exist, all units use the hash.
- `--json file` writes the result: format version, Stone and Z3 versions, root and files as typed, the options that decide answers (`rlimit`, `timeout_ms`, `at`, `unroll`, `list_items`), the shard, the units solved with their cost, the findings (kind, function, subject, file, line, column, status, witness or reason), and the records (key, Z3 output or error, work units, `timed_out`).
- Shard 0 also reports the findings that need no solver (cycles, version gaps), so each finding appears in exactly one shard.
- `--merge` reads the root, files and options from the results and runs from the same directory as the shards. It compiles and plans the sources again, then runs the normal check with the recorded answers instead of Z3. The report and the exit code are the same as one unsharded run. With `--json`, the merged result can be the `--timings` file of the next run.
- A recorded answer is used only for a query with the same key, and `--merge` fails when a query has no recorded answer. So a merge cannot report a function that no shard solved, or sources that changed after the shards ran. For clearer errors it first checks that all results come from this Stone and Z3 version, one set of options and the same shard count, and that each shard appears exactly once.

A directory on the command line stands for every `.stone` file in it.

The checker models up to three items per symbolic list input by default. Longer inputs can make a comprehension, concatenation or aggregate `unknown`. A check can use `assume len(xs) <= 3` when that bound fits the law. Constant rule tables expand in full.

### Explore a result

```stone
explore worst_increase(l: Lease):
    assume l.rent <= $10_000
    return max_increase(l)
```

`explore` accepts `Int`, `Number`, `Money`, `Percent`, and `Date` results. You can omit the return type when the function ends in `return expr`. Recursive functions need an explicit type. An `assume` restricts the inputs. The bounds cover inputs for which the function returns a value.

## 10. Law in time

A law is read as in force on a date: the **date of application**. `today()` returns it. `stone run --at 2026-12-08` sets it (default: the current date); in `stone check` it is any day from 1900-01-01 to 2199-12-31 (section 3, Dates), or the date given with `stone check --at`.

```stone
@in_force(until=date(2024, 7, 1))                # until is exclusive; both arguments optional
def deposit_cap(l: Lease) -> Money:
    rule "1950.5(c) (2020)" if l.furnished:
        return l.rent * 3
    rule "1950.5(c) (2020)" else:
        return l.rent * 2

@in_force(since=date(2024, 7, 1))                # AB 12: a second version of the same function
def deposit_cap(l: Lease) -> Money:
    rule "1950.5(c)(1)":
        return l.rent
```

- **`@in_force(since=d1, until=d2)`**: the function is in force from `d1` (inclusive) to `d2` (exclusive). The dates are fixed: `date(y, m, d)` or a constant holding one. `since` must be before `until`.
- **Versions**: a name defined several times in one module. Every definition needs `@in_force`, the same parameter types and the same return type, and no two windows may share a day (error **version-overlap**). A call runs the version in force at `today()`. `--trace` shows the window of the version that ran: `deposit_cap [in force 2024-07-01..] = 2000`.
- A call to a function not in force at `today()` is the run-time error **repealed**. A function without `@in_force` is always in force.
- A rule in force only part of the time needs no decorator: `rule "x" if today() >= date(2024, 7, 1):`.
- **`@in_force` on an `@amends` function**: its rules join the versions of the target in force during its window, and apply only while it is in force (`since <= today() < until` is added to each condition). Such an amendment cannot have an `else` rule. If it is in force on days its target is not, the type checker warns **spent-amendment**.
- **Repeal written in another law**: `@repeals(module.function)` on a function with no parameters returning a `Date`. The repealed function (every version) is not in force from the date it returns. The date is an ordinary rule group, so a later law can postpone the repeal with `@amends`:

For a fictional tax credit:

```stone
# statute/repeal.stone
from statute.old import old_credit

@repeals(old_credit)
def repeal_date() -> Date:
    rule "Sunset § 2":
        return date(2026, 1, 1)

# statute/postpone.stone
from statute.repeal import repeal_date

@amends(repeal_date)
def postponed() -> Date:
    rule "Extension § 3", beats "Sunset § 2":
        return date(2027, 1, 1)
```

A call evaluates every repeal date of the callee first (their errors are errors of the call), then picks the version whose window contains `today()`. Repeals cannot end each other (`a` repeals `b` and `b` repeals `a` is a type error), and a function has at most one `@repeals`.

The checker analyzes each function, and each version, only on the days it is in force (like an `assume` at its start). So a function whose own window ends before a repeal does not cite a repealed law (dead letter, no finding), and a `test` that calls a dated function either covers every day with versions or restricts the date: `assume today() >= date(2024, 7, 1)`.

| Finding | Severity | Condition |
| --- | --- | --- |
| **repealed-reference** | error | a function in force at `t` can call one not in force at `t`; the witness shows `today() = t` |
| **version-gap** | warning | no version of a function is in force on a day between its first `since` and its last `until` |
| **version-overlap** | error (type check) | two versions of a function are in force on the same day |
| **spent-amendment** | warning (type check) | a dated amendment is in force on a day its target is not (literal windows only) |

## 11. Concrete cases and symbolic properties

The header determines which command runs the declaration:

- **`test "label":`** runs once under `stone test`. A quoted label is separate from the module's function names.
- **`test name(x: Type):`** declares a property for `stone check`. Parentheses are required even for zero inputs. A property can restrict symbolic inputs with `assume` and check them with `assert`. It has no return type, returns or rules. Stone code cannot call or amend it. Use `@expect` for accepted findings (section 9) and `--at` to fix the symbolic date.
- **`explore name(x: Type):`** declares a callable objective. Calling it computes one result. `stone check` also finds both bounds (section 9). Use an explicit result type for versions, recursion or amendment targets.

Named properties and objectives follow function naming rules. Only quoted cases support `at`, `fails` and direct norm equality. All three are type-checked on every compile of their module.

### Quoted cases

```stone
test "Maya pays a deposit of one month after AB 12" at date(2024, 8, 15):
    lease = Lease(rent=$2_800, deposit=$5_600, furnished=False)
    assert deposit_cap(lease) == $2_800, "AB 12 caps the deposit at one month"

test "two rules apply with no priority":
    assert fails(deduction(c), "conflict")
```

- **Name**: a string literal, unique within its module. A test cannot be called or imported.
- **Date (`at <constant Date expr>`)**: optional; sets `today()` for the entire test. When omitted, the test runs without a clock: timeless code runs deterministically, and reaching `today()` or a dated `@in_force`/`@repeals` law fails with a `no-date` error telling you to add `at date(...)`.
- **Body**: bindings (`x = ...`), `assert`, `if`, `match`, `pass`, and calls. No parameters, no `return`, no `assume`, no rules.
- **Norms compare with `==`** inside quoted cases only: two norms are equal when kind, `who`, action, `by`, `else_` and status are equal (`assert duty(l) == must("Tenant", "pay rent", by=date(2026, 1, 5), else_=$50)`). Laws read `n.kind`, `n.action` and `n.by`, so the checker never compares norms.
- **`fails(expr)` and `fails(expr, "kind")`**: builtin available only inside quoted cases. Evaluates `expr` and returns `True` when it fails with a run-time error (or specifically with error code `"kind"` when given). Valid error codes match `stone run`: `conflict`, `gap`, `missing-key`, `assert`, `assume`, `invariant`, `repealed`, `division`, `recursion`, `empty`, `date`, `range`, `cycle`. An unknown kind is a type error. Missing `at` (`no-date`) is never swallowed by `fails`.
- **`stone test [files...] [--root dir] [--filter text]`**: compiles the requested files (default: every `.stone` file under `--root`), runs matching tests, prints one `PASS` / `FAIL` line per test with diagnostics on failure (including the assert span, message, and the failing comparison, sub-values, callee breakdown, or `all(...)` failing element — the same format `stone run` and `stone check` print), prints `N passed, M failed`, and exits with code 1 if any test fails.
- `stone run` and `stone check` type-check quoted cases so tests never rot, but `stone check` does not analyze them symbolically.

### Generate cases with a table

A top-level `for` expands each quoted case once per row at compile time. For the pay rule above:

```stone
for hours, expected in [(40, $800), (45, $950)]:
    test "weekly pay":
        assert weekly_pay(hours, $20) == expected
```

The generated labels are `weekly pay [0]` and `weekly pay [1]`. Indices start at zero even for a single row. Labels must remain unique in the module. `stone test --filter 'weekly pay [1]'` runs only the second case. Filtering matches a case-sensitive substring of the full label.

Use one name for a nonempty compile-time list, such as `for year in YEARS:`. For multiple names, supply inline rows of matching width as above. These rows do not introduce a general tuple type. Bindings are local to the row and can appear in the case's `at` date. The loop may contain only quoted cases. Loops cannot nest. A module may generate up to 1,024 cases.

## 12. State machines and `@invariant`

A contract or protocol over time is a pair of ordinary functions:

- `init(c_1: C_1, ..., c_m: C_m) -> S`: returns the initial state `S` for `m >= 0` constant context parameters `c_1..c_m` (such as contract terms, or zero parameters for a standalone system).
- `step(c_1: C_1, ..., c_m: C_m, state: S, event: E) -> S`: returns the next state after one event `E` (events may carry an actor or worker to cover concurrent interleavings). Leading `assume` preconditions in `init` restrict valid contexts, and leading `assume` preconditions in `step` restrict admissible events (like enabled actions in TLA+).

An `@invariant` function states a safety or deadline property over `(c_1: C_1, ..., c_m: C_m, state: S)`:

```stone
@invariant(init=init, step=step)                # induction over all reachable states
def never_both_paid(e: Escrow, s: EscrowState):
    assert s.paid_to_seller == $0 or s.paid_to_buyer == $0
    assert s.status == COMPLETE or s.paid_to_seller == $0
    assert s.status == REFUNDED or s.paid_to_buyer == $0

@invariant(init=init, step=step, depth=5)       # bounded trace check up to 5 events
def no_duplicate_notifications(s: State):
    assert s.deliveries <= 1, "duplicate notification delivered"
```

- **Defaults**: `@invariant` without `init=` or `step=` looks up functions named `init` and `step` in the current module. Explicit `init=` and `step=` may name any function in scope or a qualified `module.function`.
- **Restrictions**: like a named property, an `@invariant` has no return type, no `return`, no rules, cannot be called or amended, and cannot be combined with `test`, `explore`, `@amends`, `@repeals`, or versions.
- **Induction (no `depth=`)**: `stone check` verifies the base case (`init`) and the inductive step (`Inv(c, s) => Inv(c, step(c, s, ev))`). If both are `unsat`, the invariant is **proved** for traces of any length. If `init` breaks it, `stone check` reports `[invariant-failed]` at step `0`. If the inductive step fails, `stone check` shows the counterexample `state`, `event`, and `next` state and notes that the state may be unreachable so the invariant may need strengthening. When `--depth k` is passed on the CLI, `stone check` also searches traces of length `1..=k` from `init` to distinguish a real reachable bug (reporting the shortest trace) from an un-strengthened invariant.
- **Bounded traces (`depth=k`, `0 <= k <= 32`)**: `stone check` checks traces of exact length `0, 1, ..., k` in order and stops at the **shortest** length that violates the invariant, printing a numbered list of events and states (`0. init -> ...`, `1. ev = ... -> ...`). If all depths `0..=k` are `unsat`, the finding is proved for `bounded (depth k)`. `--depth m` on the CLI overrides `k`.
- **Norm lifecycle and deadlines**: `Norm` values start `pending` and transition via `fulfill(n)`, `breach(n)`, and `excuse(n)`. In JSON output, `"status"` is omitted when `pending` and emitted as `"fulfilled"`, `"breached"`, or `"excused"` otherwise. Both `eval` and `smt` encode `n.by`, `n.action`, `n.kind`, `is_pending`, `is_fulfilled`, `is_breached`, `is_excused`, and `is_overdue(n, on)`, so contract deadline invariants (`assert not is_overdue(s.payment, s.last_on)`) work in both induction and bounded traces.
- **Limits**: symbolic `list[T]` fields in `State` remain subject to Stone's 3-item symbolic list bound; prefer scalar, enum, record, or `Norm` fields for unbounded inductive proofs. Fairness and general temporal logic (`<>`, `~>`, `[]<>`) are not part of Stone.
