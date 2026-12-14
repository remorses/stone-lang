//! v0.2 records and values: record invariants, `replace`, Optional narrowing, `in`, `**`, dict
//! literals and `may(..., by=)`. Each feature runs a `.stone` snippet with `stone run` semantics
//! and with `stone check`, so `eval.rs` and `smt.rs` are tested on the same program.

use serde_json::json;
use stone::analysis::{Options, analyze, render_findings};
use stone::{eval, typeck, value};

/// The typed IR, or the rendered type errors.
fn ir(src: &str) -> String {
    let c = stone::compile_sources(&[("law", src)]);
    if c.has_errors() { c.sources.render(&c.diagnostics) } else { typeck::dump(&c.program) }
}

/// The result of `func` on `input` as JSON, or the rendered run-time error.
fn run(src: &str, func: &str, input: serde_json::Value) -> String {
    let c = stone::compile_sources(&[("law", src)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let fid = c.program.find_func(func).unwrap_or_else(|| panic!("no function {func}"));
    let args = match value::args_from_json(&c.program, fid, &input) {
        Ok(args) => args,
        Err(e) => return format!("input error: {e}"),
    };
    match eval::call(&c.program, fid, args) {
        Ok((v, _)) => value::to_json(&c.program, &c.program.func(fid).ret, &v).to_string(),
        Err(e) => c.sources.render(std::slice::from_ref(e.diagnostic())),
    }
}

/// Findings of `stone check`, one per line, then the diagnostics of the failed and unknown ones.
fn check(src: &str) -> String {
    let c = stone::compile_sources(&[("law", src)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let a = analyze(&c.program, &Options::default());
    format!("{}\n{}", render_findings(&a.findings), c.sources.render(&a.diagnostics))
}

#[test]
fn match_alternatives_and_integer_tables() {
    let src = r#"
class Filing(Enum):
    SINGLE
    SEPARATE
    JOINT

def rate(f: Filing, children: Int) -> Int:
    match f:
        case SINGLE | Filing.SEPARATE:
            match children:
                case -1 | 0: return 10
                case _: return 20
        case JOINT: return 30

@check
def table(f: Filing, n: Int):
    assert rate(f, n) == (30 if f == JOINT else (10 if -1 <= n <= 0 else 20))
"#;
    assert_eq!(run(src, "rate", json!({"f":"SEPARATE","children":0})), "10");
    insta::assert_snapshot!(check(src), @"check law.table check: proved");
    for (before, after, error) in [
        ("case JOINT:", "case SEPARATE | JOINT:", "unreachable case"),
        (" | Filing.SEPARATE", "", "does not cover `Filing.SEPARATE`"),
        ("-1 | 0", "0 | -0", "unreachable case"),
        ("case _: return 20", "case 1: return 20", "case _:"),
        ("SINGLE | Filing.SEPARATE", "SINGLE | _", "wildcard"),
        ("-1 | 0", "SINGLE", "integer"),
    ] {
        let report = ir(&src.replace(before, after));
        assert!(report.contains(error), "{report}");
    }
}

// ------------------------------------------------------------------------------ syntax

#[test]
fn syntax() {
    let src = r#"
class Lease:
    rent: Money
    assume rent > $0

def f(a: Int, b: Optional[Int]) -> Bool:
    return -a ** 2 ** 3 * 2 > 1 and a not in [1, 2] and b is not None and b is None and a in {
        1: 2,
        3: 4,
    }
"#;
    let (module, diags) = stone::parser::parse(src, stone::diag::FileId(0));
    assert!(diags.is_empty(), "{diags:?}");
    insta::assert_snapshot!(stone::parser::dump(&module), @"
    record Lease
      rent: Money
      assume (cmp rent > $0)
    def f(a: Int, b: Optional[Int]) -> Bool
      return (and (and (and (and (cmp (* (neg (** a (** 2 3))) 2) > 1) (cmp a not in (list 1 2))) (cmp b is not None)) (cmp b is None)) (cmp a in (dict 1: 2 3: 4)))
    ");
}

// ------------------------------------------------------------------------------ invariants

const LEASE: &str = r#"
class Lease:
    rent: Money
    deposit: Money
    start: Date
    end: Optional[Date]
    assume rent > $0
    assume $0 <= deposit <= rent * 3
    assume date(1900, 1, 1) <= start <= date(2200, 1, 1)
    assume end is None or start < end <= start + 36_500

class Tenant:
    leases: list[Lease]
    main: Optional[Lease]

def deposit_months(l: Lease) -> Number:
    return l.deposit / l.rent

def main_rent(t: Tenant) -> Money:
    match t.main:
        case None:
            return $0
        case l:
            return l.rent

def make(rent: Money) -> Lease:
    return Lease(rent=rent, deposit=$0, start=date(2025, 1, 1), end=None)

def last_day(l: Lease) -> Date:
    return l.end - 1 if l.end is not None else l.start + 365

def raise_rent(l: Lease, by: Money) -> Lease:
    return replace(l, rent=l.rent + by)

@check
def deposit_bounded(t: Tenant):
    assume len(t.leases) > 0
    assert t.leases[0].deposit <= t.leases[0].rent * 3

@check
def ends_after_start(l: Lease):
    assert last_day(l) >= l.start
"#;

#[test]
fn invariants_lowered() {
    insta::assert_snapshot!(ir(LEASE), @"
    record law.Lease(rent: Money, deposit: Money, start: Date, end: Optional[Date])
      assume (rent > $0)
      assume (($0 <= deposit) and (deposit <= (rent * 3)))
      assume ((1900-01-01 <= start) and (start <= 2200-01-01))
      assume ((end == None:Optional[Date]) or ((start < end!) and (end! <= (start + 36500))))
    record law.Tenant(leases: list[Lease], main: Optional[Lease])
    def law.deposit_months(l: Lease) -> Number
      return (l.deposit / l.rent)
    def law.main_rent(t: Tenant) -> Money
      match t.main:
        case None:
          return $0
        case some(l):
          return l.rent
    def law.make(rent: Money) -> Lease
      return Lease(rent=rent, deposit=$0, start=2025-01-01, end=None:Optional[Date])
    def law.last_day(l: Lease) -> Date
      return ((l.end! - 1) if (l.end != None:Optional[Date]) else (l.start + 365))
    def law.raise_rent(l: Lease, by: Money) -> Lease
      return replace(l, rent=(l.rent + by))
    def law.deposit_bounded(t: Tenant) -> Unit @check
      assume (len(t.leases) > 0)
      assert (t.leases[0].deposit <= (t.leases[0].rent * 3))
    def law.ends_after_start(l: Lease) -> Unit @check
      assert (last_day(l) >= l.start)
    ");
}

#[test]
fn invariants_run() {
    let lease_ok = json!({"rent": 10, "deposit": 0, "start": "2025-01-01", "end": "2026-01-01"});
    let ok = json!({"l": {"rent": 1000, "deposit": 2000, "start": "2025-01-01", "end": null}});
    insta::assert_snapshot!(run(LEASE, "deposit_months", ok), @r#""2""#);
    let bad = json!({"l": {"rent": 0, "deposit": 0, "start": "2025-01-01", "end": null}});
    insta::assert_snapshot!(run(LEASE, "deposit_months", bad), @"
    [invariant] Error: the input `l` breaks an invariant of `Lease`: `rent > $0`
       ╭─[ law.stone:7:5 ]
       │
     7 │     assume rent > $0
       │     ────────┬───────  
       │             ╰───────── invariant of `Lease`
       │ 
       │ Note: record: Lease(rent=$0, deposit=$0, start=2025-01-01, end=None)
       │         failed: rent > $0 -> $0 > $0 is False
    ───╯
    ");
    let nested = json!({"t": {"leases": [lease_ok, {"rent": 10, "deposit": 50, "start": "2025-01-01", "end": null}], "main": null}});
    insta::assert_snapshot!(run(LEASE, "main_rent", nested), @"
    [invariant] Error: the input `t.leases[1]` breaks an invariant of `Lease`: `$0 <= deposit <= rent * 3`
       ╭─[ law.stone:8:5 ]
       │
     8 │     assume $0 <= deposit <= rent * 3
       │     ────────────────┬───────────────  
       │                     ╰───────────────── invariant of `Lease`
       │ 
       │ Note: record: Lease(rent=$10, deposit=$50, start=2025-01-01, end=None)
       │         failed: deposit <= rent * 3 -> $50 <= $30 is False
    ───╯
    ");
    let optional = json!({"t": {"leases": [], "main": {"rent": 10, "deposit": 0, "start": "2025-01-01", "end": "2024-01-01"}}});
    insta::assert_snapshot!(run(LEASE, "main_rent", optional), @"
    [invariant] Error: the input `t.main` breaks an invariant of `Lease`: `end is None or start < end <= start + 36_500`
        ╭─[ law.stone:10:5 ]
        │
     10 │     assume end is None or start < end <= start + 36_500
        │     ─────────────────────────┬─────────────────────────  
        │                              ╰─────────────────────────── invariant of `Lease`
        │ 
        │ Note: record: Lease(rent=$10, deposit=$0, start=2025-01-01, end=2024-01-01)
        │         failed:
        │           end == None -> 2024-01-01 == None is False
        │           start < end -> 2025-01-01 < 2024-01-01 is False
    ────╯
    ");
    insta::assert_snapshot!(run(LEASE, "make", json!({"rent": 0})), @"
    [invariant] Error: this `Lease` breaks its invariant `rent > $0`
        ╭─[ law.stone:27:12 ]
        │
     27 │     return Lease(rent=rent, deposit=$0, start=date(2025, 1, 1), end=None)
        │
        ├─[ law.stone:27:12 ]
        │
      7 │     assume rent > $0
        │     ────────┬───────  
        │             ╰───────── invariant of `Lease`
        │ 
        │ Note: record: Lease(rent=$0, deposit=$0, start=2025-01-01, end=None)
        │         failed: rent > $0 -> $0 > $0 is False
    ────╯
    ");
    insta::assert_snapshot!(run(LEASE, "raise_rent", json!({"l": {"rent": 100, "deposit": 300, "start": "2025-01-01", "end": null}, "by": -50})), @"
    [invariant] Error: this `Lease` breaks its invariant `$0 <= deposit <= rent * 3`
        ╭─[ law.stone:33:12 ]
        │
     33 │     return replace(l, rent=l.rent + by)
        │
        ├─[ law.stone:33:12 ]
        │
      8 │     assume $0 <= deposit <= rent * 3
        │     ────────────────┬───────────────  
        │                     ╰───────────────── invariant of `Lease`
        │ 
        │ Note: record: Lease(rent=$50, deposit=$300, start=2025-01-01, end=None)
        │         failed: deposit <= rent * 3 -> $300 <= $150 is False
    ────╯
    ");
    insta::assert_snapshot!(run(LEASE, "raise_rent", json!({"l": {"rent": 100, "deposit": 300, "start": "2025-01-01", "end": null}, "by": 50})), @r#"{"deposit":"300","end":null,"rent":"150","start":"2025-01-01"}"#);
}

#[test]
fn invariants_check() {
    insta::assert_snapshot!(check(LEASE), @"
    division law.deposit_months division: proved
    invariant law.make record: failed: rent = $0
    invariant law.make record: proved
    date law.last_day date: proved
    date law.last_day date: proved
    invariant law.raise_rent record: failed: l = Lease(rent=$0.01, deposit=$0, start=1900-01-01, end=None), by = -$0.01
    invariant law.raise_rent record: failed: l = Lease(rent=$0.04, deposit=$0.04, start=1900-01-01, end=None), by = -$0.03
    invariant law.raise_rent record: proved
    date law.raise_rent date: proved
    invariant law.raise_rent record: proved
    check law.deposit_bounded check: proved
    check law.ends_after_start check: proved

    [invariant] Error: `make` can build a `Lease` that breaks its invariant
        ╭─[ law.stone:27:12 ]
        │
     27 │     return Lease(rent=rent, deposit=$0, start=date(2025, 1, 1), end=None)
        │            ───────────────────────────────┬──────────────────────────────  
        │                                           ╰──────────────────────────────── this record
        │
        ├─[ law.stone:27:12 ]
        │
      7 │     assume rent > $0
        │     ────────┬───────  
        │             ╰───────── invariant of `Lease`
        │ 
        │ Note 1: record: Lease(rent=$0, deposit=$0, start=2025-01-01, end=None)
        │           failed: rent > $0 -> $0 > $0 is False
        │ 
        │ Note 2: witness: rent = $0
    ────╯
    [invariant] Error: `raise_rent` can build a `Lease` that breaks its invariant
        ╭─[ law.stone:33:12 ]
        │
     33 │     return replace(l, rent=l.rent + by)
        │            ──────────────┬─────────────  
        │                          ╰─────────────── this record
        │
        ├─[ law.stone:33:12 ]
        │
      7 │     assume rent > $0
        │     ────────┬───────  
        │             ╰───────── invariant of `Lease`
        │ 
        │ Note 1: record: Lease(rent=$0, deposit=$0, start=1900-01-01, end=None)
        │           failed: rent > $0 -> $0 > $0 is False
        │ 
        │ Note 2: witness: l = Lease(rent=$0.01, deposit=$0, start=1900-01-01, end=None), by = -$0.01
    ────╯
    [invariant] Error: `raise_rent` can build a `Lease` that breaks its invariant
        ╭─[ law.stone:33:12 ]
        │
     33 │     return replace(l, rent=l.rent + by)
        │            ──────────────┬─────────────  
        │                          ╰─────────────── this record
        │
        ├─[ law.stone:33:12 ]
        │
      8 │     assume $0 <= deposit <= rent * 3
        │     ────────────────┬───────────────  
        │                     ╰───────────────── invariant of `Lease`
        │ 
        │ Note 1: record: Lease(rent=$0.01, deposit=$0.04, start=1900-01-01, end=None)
        │           failed: deposit <= rent * 3 -> $0.04 <= $0.03 is False
        │             rent = $0.01
        │ 
        │ Note 2: witness: l = Lease(rent=$0.04, deposit=$0.04, start=1900-01-01, end=None), by = -$0.03
    ────╯
    ");
}

#[test]
fn invariant_errors() {
    let src = r#"
class A:
    n: Int
    assume n + 1
    assume m > 0
"#;
    insta::assert_snapshot!(ir(src), @"
    [type] Error: expected `Bool`, found `Int`
       ╭─[ law.stone:4:12 ]
       │
     4 │     assume n + 1
    ───╯
    [name] Error: unknown name `m`
       ╭─[ law.stone:5:12 ]
       │
     5 │     assume m > 0
    ───╯
    ");
    insta::assert_snapshot!(ir("class Size(Enum):\n    SMALL\n    assume SMALL\n"), @"
    [syntax] Error: an enum cannot have invariants
       ╭─[ law.stone:3:5 ]
       │
     3 │     assume SMALL
    ───╯
    ");
}

// ------------------------------------------------------------------------------ replace

#[test]
fn replace_errors() {
    let src = r#"
class W:
    income: Money
    kids: Int

def f(w: W, n: Int) -> W:
    a = replace(w, income=$1, income=$2)
    b = replace(w, wage=$1)
    c = replace(w, $1)
    d = replace(n, kids=1)
    return replace(w, kids=$1)
"#;
    insta::assert_snapshot!(ir(src), @"
    [type] Error: field `income` is given twice
       ╭─[ law.stone:7:31 ]
       │
     7 │     a = replace(w, income=$1, income=$2)
    ───╯
    [name] Error: `W` has no field `wage`
       ╭─[ law.stone:8:20 ]
       │
     8 │     b = replace(w, wage=$1)
       │ 
       │ Note: fields: income, kids
    ───╯
    [type] Error: the fields to change must be named: `replace(x, field=value)`
       ╭─[ law.stone:9:20 ]
       │
     9 │     c = replace(w, $1)
    ───╯
    [type] Error: `replace` copies a record, not `Int`
        ╭─[ law.stone:10:17 ]
        │
     10 │     d = replace(n, kids=1)
    ────╯
    [type] Error: expected `Int`, found `Money`
        ╭─[ law.stone:11:28 ]
        │
     11 │     return replace(w, kids=$1)
    ────╯
    ");
}

// ------------------------------------------------------------------------------ narrowing

const NARROW: &str = r#"
class Invoice:
    due: Date
    paid_on: Optional[Date]
    agreed: Optional[Percent]

class Person:
    income: Money
    spouse: Optional[Person]

def late(i: Invoice, on: Date) -> Bool:
    return i.due < on and i.paid_on is not None and i.paid_on > on

def rate(i: Invoice, legal: Percent) -> Percent:
    rule "1284 c. 3" if i.agreed is not None and i.agreed > legal:
        return i.agreed
    rule "1284 c. 1" else:
        return legal

def household(p: Person) -> Money:
    if p.spouse is None:
        return p.income
    return p.income + p.spouse.income

def days_late(i: Invoice) -> Int:
    return i.paid_on - i.due if i.paid_on != None else 0

def larger(a: Optional[Int], b: Optional[Int]) -> Int:
    if a is None or b is None:
        return 0
    elif a > b:
        return a
    else:
        return b

def unpaid_or_late(i: Invoice) -> Bool:
    return i.paid_on is None or i.paid_on > i.due

def first_paid(xs: list[Invoice]) -> Int:
    return count(x for x in xs if x.paid_on is not None and x.paid_on <= x.due)

@check
def household_at_least_own_income(p: Person):
    assume p.spouse is None or p.spouse.income >= $0
    assert household(p) >= p.income

@check
def agreed_rate_wins(i: Invoice, legal: Percent):
    assert rate(i, legal) >= legal
    assert i.agreed is None or rate(i, legal) == max(i.agreed, legal)
"#;

#[test]
fn narrowing_lowered() {
    insta::assert_snapshot!(ir(NARROW), @r#"
    record law.Invoice(due: Date, paid_on: Optional[Date], agreed: Optional[Percent])
    record law.Person(income: Money, spouse: Optional[Person])
    def law.late(i: Invoice, on: Date) -> Bool
      return (((i.due < on) and (i.paid_on != None:Optional[Date])) and (i.paid_on! > on))
    def law.rate(i: Invoice, legal: Percent) -> Percent
      rules:
        rule "1284 c. 3" if ((i.agreed != None:Optional[Percent]) and (i.agreed! > legal)):
          return i.agreed!
        rule "1284 c. 1" else:
          return legal
    def law.household(p: Person) -> Money
      if (p.spouse == None:Optional[Person]):
        return p.income
      return (p.income + p.spouse!.income)
    def law.days_late(i: Invoice) -> Int
      return ((i.paid_on! - i.due) if (i.paid_on != None:Optional[Date]) else 0)
    def law.larger(a: Optional[Int], b: Optional[Int]) -> Int
      if ((a == None:Optional[Int]) or (b == None:Optional[Int])):
        return 0
      else:
        if (a! > b!):
          return a!
        else:
          return b!
    def law.unpaid_or_late(i: Invoice) -> Bool
      return ((i.paid_on == None:Optional[Date]) or (i.paid_on! > i.due))
    def law.first_paid(xs: list[Invoice]) -> Int
      return count(x for x in xs if ((x.paid_on != None:Optional[Date]) and (x.paid_on! <= x.due)))
    def law.household_at_least_own_income(p: Person) -> Unit @check
      assume ((p.spouse == None:Optional[Person]) or (p.spouse!.income >= $0))
      assert (household(p) >= p.income)
    def law.agreed_rate_wins(i: Invoice, legal: Percent) -> Unit @check
      assert (rate(i, legal) >= legal)
      assert ((i.agreed == None:Optional[Percent]) or (rate(i, legal) == max(i.agreed!, legal)))
    "#);
}

#[test]
fn narrowing_run() {
    let inv = json!({"i": {"due": "2025-01-31", "paid_on": "2025-02-10", "agreed": null}, "on": "2025-02-01"});
    insta::assert_snapshot!(run(NARROW, "late", inv), @"true");
    let unpaid = json!({"i": {"due": "2025-01-31", "paid_on": null, "agreed": "8%"}, "legal": "2.5%"});
    insta::assert_snapshot!(run(NARROW, "rate", unpaid), @r#""8%""#);
    let couple = json!({"p": {"income": 100, "spouse": {"income": 50, "spouse": null}}});
    insta::assert_snapshot!(run(NARROW, "household", couple), @r#""150""#);
    insta::assert_snapshot!(run(NARROW, "larger", json!({"a": 3, "b": 7})), @"7");
}

#[test]
fn narrowing_check() {
    insta::assert_snapshot!(check(NARROW), @r#"
    conflict law.rate rule group: proved
    gap law.rate rule group: proved
    dead-rule law.rate rule "1284 c. 3": proved
    dead-rule law.rate rule "1284 c. 1": proved
    check law.household_at_least_own_income check: proved
    check law.agreed_rate_wins check: proved
    "#);
}

#[test]
fn narrowing_errors() {
    let src = r#"
class A:
    x: Int

def f(a: Optional[A], n: Optional[Int]) -> Int:
    b = a != None
    if n is None:
        pass
    c = n > 1
    d = n is 3
    if a is not None:
        e = a.x
    return a.x
"#;
    insta::assert_snapshot!(ir(src), @"
    [type] Error: `>` compares numbers, money, percents and dates, not `Optional[Int]`
       ╭─[ law.stone:9:9 ]
       │
     9 │     c = n > 1
       │ 
       │ Note: test `x is not None` first: `x is not None and x > y` reads `x` as its value
    ───╯
    [type] Error: `is` only compares with `None`, like `x is None`; use `==` for values
        ╭─[ law.stone:10:9 ]
        │
     10 │     d = n is 3
    ────╯
    [type] Error: this value is `Optional[A]` and may be None; test `is not None` first or use `match`
        ╭─[ law.stone:13:12 ]
        │
     13 │     return a.x
    ────╯
    ");
}

// ------------------------------------------------------------------------------ in, **, dicts, may

const VALUES: &str = r#"
class Filing(Enum):
    SINGLE
    JOINT
    SURVIVING
    SEPARATE

RATES: dict[Int, Percent] = {2024: 2.5%, 2025: 2%}
PAY = {Filing.SINGLE: $100, JOINT: $200, SURVIVING: $200, SEPARATE: $100}

def joint_like(f: Filing) -> Bool:
    return f in [JOINT, SURVIVING]

def absent(x: Int, xs: list[Int]) -> Bool:
    return x not in xs

def rate(year: Int) -> Percent:
    if year in RATES:
        return RATES[year]
    return 0%

def pay(f: Filing) -> Money:
    return PAY[f]

def total_pay() -> Money:
    return sum(PAY[f] for f in PAY)

def compound(i: Number) -> Number:
    assume i > 0
    return (1 + i) ** 2

def powers() -> list[Number]:
    return [2 ** 10, 1.5 ** 2, -2 ** 2, 3 ** 0]

def share() -> Percent:
    return 50% ** 2

def notice(deadline: Date) -> Norm:
    return may("customer", "give notice of non-renewal", by=deadline)

@check
def compound_grows(i: Number):
    assume i > 0
    assert compound(i) > 1 + 2 * i

@check
def pay_positive(f: Filing):
    assert pay(f) >= $100 and total_pay() == $600
"#;

#[test]
fn values_lowered() {
    insta::assert_snapshot!(ir(VALUES), @r#"
    enum law.Filing: SINGLE, JOINT, SURVIVING, SEPARATE
    const law.RATES: dict[Int, Percent] = {2024: 2.5%, 2025: 2%}
    const law.PAY: dict[Filing, Money] = {Filing.SINGLE: $100, Filing.JOINT: $200, Filing.SURVIVING: $200, Filing.SEPARATE: $100}
    def law.joint_like(f: Filing) -> Bool
      return in(f, [Filing.JOINT, Filing.SURVIVING])
    def law.absent(x: Int, xs: list[Int]) -> Bool
      return not in(x, xs)
    def law.rate(year: Int) -> Percent
      if in(year, RATES):
        return RATES[year]
      return 0%
    def law.pay(f: Filing) -> Money
      return PAY[f]
    def law.total_pay() -> Money
      return sum(PAY[f] for f in PAY)
    def law.compound(i: Number) -> Number
      assume (i > 0)
      return pow((1 + i), 2)
    def law.powers() -> list[Number]
      return [num(pow(2, 10)), pow(1.5, 2), num(-pow(2, 2)), num(pow(3, 0))]
    def law.share() -> Percent
      return pow(50%, 2)
    def law.notice(deadline: Date) -> Norm
      return may("customer", "give notice of non-renewal", some(deadline))
    def law.compound_grows(i: Number) -> Unit @check
      assume (i > 0)
      assert (compound(i) > (1 + (2 * i)))
    def law.pay_positive(f: Filing) -> Unit @check
      assert ((pay(f) >= $100) and (total_pay() == $600))
    "#);
}

#[test]
fn values_run() {
    insta::assert_snapshot!(run(VALUES, "joint_like", json!({"f": "SURVIVING"})), @"true");
    insta::assert_snapshot!(run(VALUES, "joint_like", json!({"f": "SINGLE"})), @"false");
    insta::assert_snapshot!(run(VALUES, "absent", json!({"x": 2, "xs": [1, 2, 3]})), @"false");
    insta::assert_snapshot!(run(VALUES, "rate", json!({"year": 2025})), @r#""2%""#);
    insta::assert_snapshot!(run(VALUES, "rate", json!({"year": 2030})), @r#""0%""#);
    insta::assert_snapshot!(run(VALUES, "total_pay", json!({})), @r#""600""#);
    insta::assert_snapshot!(run(VALUES, "powers", json!({})), @r#"["1024","2.25","-4","1"]"#);
    insta::assert_snapshot!(run(VALUES, "share", json!({})), @r#""25%""#);
    insta::assert_snapshot!(run(VALUES, "notice", json!({"deadline": "2026-01-31"})), @r#"{"action":"give notice of non-renewal","by":"2026-01-31","else":null,"kind":"may","who":"customer"}"#);
}

#[test]
fn values_check() {
    insta::assert_snapshot!(check(VALUES), @"
    missing-key law.pay dict lookup: proved
    check law.compound_grows check: proved
    check law.pay_positive check: proved
    ");
}

#[test]
fn values_errors() {
    let src = r#"
class A:
    x: Int

D = {1: $1, 1: $2}
E = {}

def f(n: Int, a: A, xs: list[A], m: Money) -> Bool:
    p = m ** 2
    q = 2 ** n
    r = 2 ** -1
    s = a in xs
    t = n in m
    return 1 < n in [1]
"#;
    insta::assert_snapshot!(ir(src), @"
    [type] Error: this key is already in the dict
       ╭─[ law.stone:5:13 ]
       │
     5 │ D = {1: $1, 1: $2}
    ───╯
    [type] Error: the type of an empty dict is unknown here
       ╭─[ law.stone:6:5 ]
       │
     6 │ E = {}
    ───╯
    [type] Error: cannot raise `Money` to a power; only `Int`, `Number` and `Percent`
       ╭─[ law.stone:9:9 ]
       │
     9 │     p = m ** 2
    ───╯
    [type] Error: the exponent of `**` must be an `Int` literal or constant, like `x ** 12`
        ╭─[ law.stone:10:14 ]
        │
     10 │     q = 2 ** n
    ────╯
    [type] Error: the exponent of `**` must be between 0 and 1000
        ╭─[ law.stone:11:14 ]
        │
     11 │     r = 2 ** -1
    ────╯
    [type] Error: `in` compares with `==`, and `A` values cannot be compared
        ╭─[ law.stone:12:9 ]
        │
     12 │     s = a in xs
    ────╯
    [type] Error: `in` looks in a list or in the keys of a dict, not in `Money`
        ╭─[ law.stone:13:14 ]
        │
     13 │     t = n in m
    ────╯
    [syntax] Error: `in` cannot be chained with other comparisons; use `and`
        ╭─[ law.stone:14:12 ]
        │
     14 │     return 1 < n in [1]
    ────╯
    ");
}

// ------------------------------------------------------------------------------ with v0.2 checker, lists and time

const MERGED: &str = r#"
class Kind(Enum):
    A
    B
    C

class Row:
    cite: Text
    cap: Optional[Money]
    kinds: list[Kind]

TABLE = [Row(cite="a", cap=$100, kinds=[A]), Row(cite="b", cap=None, kinds=[B, C]), Row(cite="c", cap=$50, kinds=[C])]

def limit(k: Kind, x: Money) -> Money:
    rule "base":
        return x
    for row in TABLE:
        rule row.cite if k in row.kinds and row.cap is not None and x > row.cap, beats "base":
            return row.cap

@in_force(until=date(2025, 1, 1))
def fee(x: Optional[Money]) -> Money:
    if x is None:
        return $0
    return x * 2

@in_force(since=date(2025, 1, 1))
def fee(x: Optional[Money]) -> Money:
    return x * 3 if x is not None else $1

class Lease:
    rent: Money
    assume rent > $0

def make(r: Money) -> Lease:
    return Lease(rent=r)

@check
def made(r: Money):
    assert make(r).rent > $0

@explore
def rent_floor(l: Lease) -> Money:
    assume l.rent <= $1000
    return l.rent
"#;

#[test]
fn merged_features() {
    let c = stone::compile_sources(&[("law", MERGED)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let p = &c.program;
    let at = |func: &str, input: serde_json::Value, day: &str| {
        let fid = p.find_func(func).expect("function");
        let args = value::args_from_json(p, fid, &input).expect("facts");
        let today = value::parse_date(day).expect("date");
        match eval::call_at(p, fid, args, today) {
            Ok((v, _)) => value::to_json(p, &p.func(fid).ret, &v).to_string(),
            Err(e) => c.sources.render(std::slice::from_ref(e.diagnostic())),
        }
    };
    let runs = [
        at("limit", json!({"k": "C", "x": 70}), "2025-06-01"),
        at("limit", json!({"k": "B", "x": 70}), "2025-06-01"),
        at("fee", json!({"x": 10}), "2024-06-01"),
        at("fee", json!({"x": null}), "2025-06-01"),
    ];
    insta::assert_snapshot!(runs.join("\n"), @r#"
    "50"
    "70"
    "20"
    "1"
    "#);
    let a = analyze(p, &Options { today: value::parse_date("2025-06-01"), ..Options::default() });
    insta::assert_snapshot!(format!("{}\n{}", render_findings(&a.findings), c.sources.render(&a.diagnostics)), @r#"
    version-gap law.fee versions: proved
    conflict law.limit rule group: proved
    gap law.limit rule group: proved
    dead-rule law.limit rule "base": proved
    dead-rule law.limit rule "a": proved
    dead-rule law.limit rule "b": failed
    dead-rule law.limit rule "c": proved
    invariant law.make record: failed: r = $0
    check law.made check: failed: r = $0
    explore law.rent_floor minimum: explored: $0.01 (witness: l = Lease(rent=$0.01))
    explore law.rent_floor maximum: explored: $1,000 (witness: l = Lease(rent=$1,000))

    [dead-rule] Error: rule "b" of `limit` can never win
        ╭─[ law.stone:17:5 ]
        │
     17 │     for row in TABLE:
        │     ────────┬───────  
        │             ╰───────── row 1: its condition is never true where the group is reached
    ────╯
    [invariant] Error: `make` can build a `Lease` that breaks its invariant
        ╭─[ law.stone:36:12 ]
        │
     36 │     return Lease(rent=r)
        │            ──────┬──────  
        │                  ╰──────── this record
        │
        ├─[ law.stone:36:12 ]
        │
     33 │     assume rent > $0
        │     ────────┬───────  
        │             ╰───────── invariant of `Lease`
        │ 
        │ Note 1: record: Lease(rent=$0)
        │           failed: rent > $0 -> $0 > $0 is False
        │ 
        │ Note 2: witness: r = $0
    ────╯
    [check-failed] Error: check `made` fails
        ╭─[ law.stone:38:1 ]
        │
     38 │ @check
        │
        ├─[ law.stone:38:1 ]
        │
     33 │     assume rent > $0
        │     ────────┬───────  
        │             ╰───────── invariant fails here
        │ 
        │ Note 1: record: Lease(rent=$0)
        │           failed: rent > $0 -> $0 > $0 is False
        │ 
        │ Note 2: witness: r = $0
    ────╯
    "#);
}
