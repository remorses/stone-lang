//! Messages on `assert`, `assume` and class invariants: run-time errors, `stone check` findings
//! (check-failed, precondition, invariant, assert), computed `Text` messages and type errors.

use serde_json::json;
use stone::analysis::{Options, analyze, render_findings};
use stone::{eval, value};

fn run(src: &str, func: &str, input: serde_json::Value) -> String {
    let c = stone::compile_sources(&[("law", src)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let fid = c.program.find_func(func).unwrap_or_else(|| panic!("no function {func}"));
    let args = value::args_from_json(&c.program, fid, &input).expect("facts");
    match eval::call(&c.program, fid, args) {
        Ok((v, _)) => value::to_json(&c.program, &c.program.func(fid).ret, &v).to_string(),
        Err(e) => c.sources.render(std::slice::from_ref(e.diagnostic())),
    }
}

fn check(src: &str) -> String {
    let c = stone::compile_sources(&[("law", src)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let a = analyze(&c.program, &Options::default());
    format!("{}\n{}", render_findings(&a.findings), c.sources.render(&a.diagnostics))
}

fn errors(src: &str) -> String {
    let c = stone::compile_sources(&[("law", src)]);
    assert!(c.has_errors(), "expected errors");
    c.sources.render(&c.diagnostics)
}

#[test]
fn module_assertions_run_during_compilation() {
    let budget = r#"
assert all(sum(x for x in FUNDS) >= cost(year) for year in range(2025, 2028)), "annual " + "coverage"
assert cost(2027) == €0, "missing year"

def cost(year: Int) -> Money:
    if year == 2026:
        return €10
    return €0
"#;
    let compile = |funds: &str| stone::compile_sources(&[("budget", &format!("{budget}\nFUNDS = {funds}\n"))]);
    let ok = compile("[€6, €4]");
    assert!(!ok.has_errors(), "{}", ok.sources.render(&ok.diagnostics));
    let short = compile("[€6, €3.99]");
    assert!(short.has_errors());
    assert_eq!(short.diagnostics.len(), 1);
    assert_eq!(short.diagnostics[0].code, "assert");
    let report = short.sources.render(&short.diagnostics);
    assert!(report.contains("annual coverage") && report.contains("year = 2026"), "{report}");
    assert!(report.contains("€9.99 >= €10") && report.contains("difference (left - right): -€0.01"), "{report}");
    assert!(errors("assert now() == date(2026, 1, 1)\ndef now() -> Date:\n    return today()\n").contains("date of application"));
}

#[test]
fn runtime_assert_assume_and_invariant_messages() {
    let src = r#"
class Lease:
    tenant: Text
    rent: Money
    assume rent > $0, "rent must be positive for " + tenant

def double_rent(l: Lease) -> Money:
    assume l.rent <= $10_000, "rent exceeds cap for " + l.tenant
    return l.rent * 2

def bad_assert(name: Text, x: Int) -> Int:
    assert x > 0, "expected positive x for " + name
    return x

def build_bad(name: Text) -> Lease:
    return Lease(tenant=name, rent=$0)
"#;
    // Precondition failure
    insta::assert_snapshot!(
        run(src, "double_rent", json!({ "l": { "tenant": "Maya", "rent": 20000 } })),
        @r#"
    [assume] Error: assumption violated: rent exceeds cap for Maya
       ╭─[ law.stone:8:5 ]
       │
     8 │     assume l.rent <= $10_000, "rent exceeds cap for " + l.tenant
       │ 
       │ Note: failed: l.rent <= $10,000 -> $20,000 <= $10,000 is False
    ───╯
    "#
    );
    // Assert failure
    insta::assert_snapshot!(
        run(src, "bad_assert", json!({ "name": "Luca", "x": 0 })),
        @r#"
    [assert] Error: assertion failed: expected positive x for Luca
        ╭─[ law.stone:12:5 ]
        │
     12 │     assert x > 0, "expected positive x for " + name
        │ 
        │ Note: failed: x > 0 -> 0 > 0 is False
    ────╯
    "#
    );
    // Input invariant failure
    insta::assert_snapshot!(
        run(src, "double_rent", json!({ "l": { "tenant": "Maya", "rent": 0 } })),
        @r#"
    [invariant] Error: the input `l` breaks an invariant of `Lease`: rent must be positive for Maya (`rent > $0`)
       ╭─[ law.stone:5:5 ]
       │
     5 │     assume rent > $0, "rent must be positive for " + tenant
       │     ───────────────────────────┬───────────────────────────  
       │                                ╰───────────────────────────── invariant of `Lease`
       │ 
       │ Note: record: Lease(tenant="Maya", rent=$0)
       │         failed: rent > $0 -> $0 > $0 is False
    ───╯
    "#
    );
    // Record construction invariant failure
    insta::assert_snapshot!(
        run(src, "build_bad", json!({ "name": "Maya" })),
        @r#"
    [invariant] Error: this `Lease` breaks its invariant `rent > $0`: rent must be positive for Maya
        ╭─[ law.stone:16:12 ]
        │
     16 │     return Lease(tenant=name, rent=$0)
        │
        ├─[ law.stone:16:12 ]
        │
      5 │     assume rent > $0, "rent must be positive for " + tenant
        │     ───────────────────────────┬───────────────────────────  
        │                                ╰───────────────────────────── invariant of `Lease`
        │ 
        │ Note: record: Lease(tenant="Maya", rent=$0)
        │         failed: rent > $0 -> $0 > $0 is False
    ────╯
    "#
    );
}

#[test]
fn check_findings_show_messages() {
    let src = r#"
class Lease:
    rent: Money
    assume rent > $0, "rent must be positive"

def fee(x: Money) -> Money:
    assume x > $0, "fee base must be positive"
    return x * 10%

def caller(x: Money) -> Money:
    return fee(x)

def make_lease(r: Money) -> Lease:
    return Lease(rent=r)

@check
def bounded(x: Int):
    assert x < 10, "x must stay under ten"
"#;
    let out = check(src);
    assert!(out.contains("message: fee base must be positive"), "{out}");
    assert!(out.contains("message: rent must be positive"), "{out}");
    assert!(out.contains("message: x must stay under ten"), "{out}");
    insta::assert_snapshot!(out, @r#"
    precondition law.caller call: failed: x = $0
    invariant law.make_lease record: failed: r = $0
    check law.bounded check: failed: x = 10

    [precondition] Error: `caller` can call `fee` when its precondition does not hold
        ╭─[ law.stone:11:12 ]
        │
     11 │     return fee(x)
        │            ───┬──  
        │               ╰──── this call
        │
        ├─[ law.stone:11:12 ]
        │
      7 │     assume x > $0, "fee base must be positive"
        │     ─────────────────────┬────────────────────  
        │                          ╰────────────────────── precondition of `fee`
        │ 
        │ Note 1: message: fee base must be positive
        │ 
        │ Note 2: call: fee(x=$0)
        │           failed: x > $0 -> $0 > $0 is False
        │ 
        │ Note 3: witness: x = $0
    ────╯
    [invariant] Error: `make_lease` can build a `Lease` that breaks its invariant
        ╭─[ law.stone:14:12 ]
        │
     14 │     return Lease(rent=r)
        │            ──────┬──────  
        │                  ╰──────── this record
        │
        ├─[ law.stone:14:12 ]
        │
      4 │     assume rent > $0, "rent must be positive"
        │     ────────────────────┬────────────────────  
        │                         ╰────────────────────── invariant of `Lease`
        │ 
        │ Note 1: message: rent must be positive
        │ 
        │ Note 2: record: Lease(rent=$0)
        │           failed: rent > $0 -> $0 > $0 is False
        │ 
        │ Note 3: witness: r = $0
    ────╯
    [check-failed] Error: check `bounded` fails
        ╭─[ law.stone:18:5 ]
        │
     18 │     assert x < 10, "x must stay under ten"
        │     ───────────────────┬──────────────────  
        │                        ╰──────────────────── this assert fails
        │ 
        │ Note 1: message: x must stay under ten
        │ 
        │ Note 2: failed: x < 10 -> 10 < 10 is False
        │ 
        │ Note 3: witness: x = 10
    ────╯
    "#);
}

#[test]
fn check_computed_message() {
    let src = r#"
@check
def check_prefix(tag: Text):
    assume tag == "AB12"
    assert False, "failed rule: " + tag
"#;
    let out = check(src);
    assert!(out.contains("message: failed rule: AB12"), "{out}");
}

#[test]
fn non_text_message_is_type_error() {
    let src = r#"
class Box:
    n: Int
    assume n > 0, 123

def f(x: Int) -> Int:
    assume x > 0, 42
    assert x < 10, True
    return x
"#;
    insta::assert_snapshot!(errors(src), @"
    [type] Error: expected `Text`, found `Int`
       ╭─[ law.stone:4:19 ]
       │
     4 │     assume n > 0, 123
    ───╯
    [type] Error: expected `Text`, found `Int`
       ╭─[ law.stone:7:19 ]
       │
     7 │     assume x > 0, 42
    ───╯
    [type] Error: expected `Text`, found `Bool`
       ╭─[ law.stone:8:20 ]
       │
     8 │     assert x < 10, True
    ───╯
    ");
}

#[test]
fn embedded_law_imports() {
    let src = "from std.law.us.ca.lab.s227_3 import vacation_shortfall\n\ndef payout() -> Money:\n    return vacation_shortfall(True, 120, 0.5, $50)\n";
    assert_eq!(run(src, "payout", json!({})), r#""3000""#);
    let typo = errors("from std.law.us.ca.cases.armendarz import Arbitration");
    assert!(typo.contains("did you mean `std.law.us.ca.cases.armendariz`"), "{typo}");
    let typo = errors("from std.law.us.ca.lab.s515 import minmum_wage");
    assert!(typo.contains("did you mean `minimum_wage`"), "{typo}");
    let shadow = stone::compile_sources(&[("std.law.us.ca.lab.s515", "RATE = $1")]);
    assert!(shadow.sources.render(&shadow.diagnostics).contains("differs from the standard library"));
}

#[test]
fn check_and_test_explain_budget_and_compound_asserts() {
    let src = r#"
def oneri() -> Money:
    return €150

def coperture() -> Money:
    return €140

def saldo() -> Money:
    o = oneri()
    c = coperture()
    return c - o

def saldo_direct() -> Money:
    return coperture() - oneri()

def rate(x: Int) -> Money:
    rule "art. 1" if x >= 10:
        "for ten or more, the higher tier applies"
        return €200
    rule "art. 2" else:
        "for fewer than ten, the base tier applies"
        return €50

@check
def covered():
    assert saldo() >= €0, "art. 81 c. 3 Cost.: every new cost needs coverage"

@check
def covered_direct():
    assert saldo_direct() >= €0

@check
def tier_cap(x: Int):
    assert rate(x) <= €100

@check
def all_positive():
    xs = [10, 20, -5, 30]
    assert all(x > 0 for x in xs)

@check
def compound_logic(a: Bool, b: Bool, n: Int):
    assume a and not b and n == 15
    assert not a or b

@check
def chained_bounds(n: Int):
    assume n == 15
    assert 0 <= n <= 10

test "budget covered":
    assert saldo() >= €0, "art. 81 c. 3 Cost."

test "chained and all and or":
    assert 0 <= 15 <= 10
"#;
    let c = stone::compile_sources(&[("law", src)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let a = analyze(&c.program, &Options::default());
    let diags = c.sources.render(&a.diagnostics);
    // Verify values match concrete evaluation on the same functions.
    let saldo_id = c.program.find_func("saldo").unwrap();
    let (saldo_val, _) = eval::call(&c.program, saldo_id, vec![]).unwrap();
    assert_eq!(value::format_value_with_currency(&c.program, &stone::ir::Type::Money, &saldo_val, Some('€')), "-€10");
    assert!(diags.contains("saldo() = -€10 (o = €150, c = €140)"), "{diags}");
    assert!(diags.contains("saldo_direct() = -€10 (coperture() = €140, oneri() = €150)"), "{diags}");
    assert!(diags.contains("rate(x) = €200 (by \"art. 1\": \"for ten or more, the higher tier applies\")"), "{diags}");
    assert!(diags.contains("failed for x = -5: x > 0 -> -5 > 0 is False"), "{diags}");
    assert!(diags.contains("a = True"), "{diags}");
    assert!(diags.contains("b = False"), "{diags}");
    assert!(diags.contains("failed: n <= 10 -> 15 <= 10 is False"), "{diags}");

    // Test blocks produce the same structured explanations.
    let mut test_out = Vec::new();
    for t in &c.program.tests {
        let err = eval::run_test(&c.program, t).expect_err("expected failure");
        test_out.push(c.sources.render(std::slice::from_ref(err.diagnostic())));
    }
    let test_out = test_out.join("\n");
    assert!(test_out.contains("saldo() = -€10 (o = €150, c = €140)"), "{test_out}");
    assert!(test_out.contains("failed: 15 <= 10 is False"), "{test_out}");
}

#[test]
fn check_explains_all_error_and_rule_kinds() {
    let src = r#"
def conflict_quotes(x: Int) -> Money:
    rule "84.2" if x >= 0:
        "start-up losses are carried forward"
        return $100
    rule "84.3" if x >= 0:
        "losses are blocked on transfer"
        return $0

def beats_cycle(x: Int) -> Int:
    rule "a", beats "b":
        return 1
    rule "b", beats "a":
        return 2

def filtered_min(xs: list[Int]) -> Int:
    return min(x for x in xs if x > 0)

def bad_date(d: Int) -> Date:
    return date(2025, 2, d)

def bad_range(n: Int) -> list[Int]:
    return range(0, n)

def dict_literal_miss(k: Int) -> Int:
    d = {1: 10, 2: 20}
    return d[k]

@check
def callee_conflict_in_check(x: Int):
    assume x == 5
    assert conflict_quotes(x) == $100
"#;
    let c = stone::compile_sources(&[("law", src)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let a = analyze(&c.program, &Options::default());
    let diags = c.sources.render(&a.diagnostics);
    assert!(diags.contains("\"84.2\": \"start-up losses are carried forward\""), "{diags}");
    assert!(diags.contains("\"84.3\": \"losses are blocked on transfer\""), "{diags}");
    assert!(diags.contains("beating cycle: \"a\" beats \"b\", \"b\" beats \"a\""), "{diags}");
    assert!(diags.contains("min(...) received an empty sequence"), "{diags}");
    assert!(diags.contains("invalid date: date(2025, 2,"), "{diags}");
    assert!(diags.contains("range(0, 1000001) has 1000001 elements (maximum is 1000000)"), "{diags}");
    assert!(diags.contains("available keys: 1, 2"), "{diags}");
    assert!(diags.contains("in conflict_quotes(x=5): conflicting rules:"), "{diags}");
}
