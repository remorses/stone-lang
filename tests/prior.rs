//! `prior` in `@amends` functions (eval and smt): relative amendments, `prior` in conditions,
//! two independent relative amendments conflicting, stacked relative amendments via `beats`,
//! multi-target `@amends(f, g)`, dated amendments, gap propagation, and name errors.

use serde_json::json;
use stone::analysis::{Options, analyze, render_findings};
use stone::{compile_sources, eval, value};

fn run(files: &[(&str, &str)], func: &str, input: serde_json::Value, at: Option<&str>) -> String {
    let c = compile_sources(files);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let fid = c.program.find_func(func).unwrap_or_else(|| panic!("no function {func}"));
    let args = value::args_from_json(&c.program, fid, &input).expect("facts");
    let res = match at {
        Some(d) => eval::call_at(&c.program, fid, args, value::parse_date(d).expect("date")),
        None => eval::call(&c.program, fid, args),
    };
    match res {
        Ok((v, _)) => value::to_json(&c.program, &c.program.func(fid).ret, &v).to_string(),
        Err(e) => c.sources.render(std::slice::from_ref(e.diagnostic())),
    }
}

fn check(files: &[(&str, &str)], at: Option<&str>) -> String {
    let c = compile_sources(files);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let today = at.map(|d| value::parse_date(d).expect("date"));
    let a = analyze(&c.program, &Options { today, ..Options::default() });
    format!("{}\n{}", render_findings(&a.findings), c.sources.render(&a.diagnostics))
}

#[test]
fn relative_amendment_body_and_condition() {
    let base = r#"
class Fine:
    amount: Money
    at_night: Bool
    assume amount > $0

def night_fine(f: Fine) -> Money:
    rule "195 c. 1":
        return f.amount
"#;
    let amend = r#"
from base import Fine, night_fine

@amends(night_fine)
def night_surcharge(f: Fine) -> Money:
    rule "195 c. 2-bis" if f.at_night, beats "195 c. 1":
        return prior * 4 / 3

@check
def night_is_one_third_more(f: Fine):
    if f.at_night:
        assert night_fine(f) == f.amount * 4 / 3
    else:
        assert night_fine(f) == f.amount
"#;
    assert_eq!(run(&[("base", base), ("amend", amend)], "base.night_fine", json!({ "f": { "amount": 300, "at_night": true } }), None), "\"400\"");
    assert_eq!(run(&[("base", base), ("amend", amend)], "base.night_fine", json!({ "f": { "amount": 300, "at_night": false } }), None), "\"300\"");
    insta::assert_snapshot!(check(&[("base", base), ("amend", amend)], None), @r#"
    conflict base.night_fine rule group: proved
    gap base.night_fine rule group: proved
    dead-rule base.night_fine rule "195 c. 1": proved
    dead-rule base.night_fine rule "195 c. 2-bis": proved
    check amend.night_is_one_third_more check: proved
    "#);
}

#[test]
fn prior_in_condition_and_non_relative_amendment() {
    let src = r#"
def tax(income: Money, vip: Bool) -> Money:
    assume income >= $0
    rule "base":
        return income * 20%

@amends(tax)
def vip_rate(income: Money, vip: Bool) -> Money:
    rule "vip" if vip, beats "base":
        return income * 10%

@amends(tax)
def cap_amend(income: Money, vip: Bool) -> Money:
    rule "cap" if prior > $1_000, beats "base", "vip":
        return $1_000

@check
def capped(income: Money, vip: Bool):
    assume income >= $0
    assert tax(income, vip) <= $1_000
    if vip and income == $8_000:
        assert tax(income, vip) == $800
"#;
    // Regular: 20% of 8000 = 1600 -> capped at 1000
    assert_eq!(run(&[("law", src)], "tax", json!({ "income": 8000, "vip": false }), None), "\"1000\"");
    // VIP: non-relative amendment gives 10% of 8000 = 800, seen by cap_amend's `prior` (<= 1000)
    assert_eq!(run(&[("law", src)], "tax", json!({ "income": 8000, "vip": true }), None), "\"800\"");
    // VIP with high income: 10% of 15000 = 1500 > 1000 -> capped at 1000
    assert_eq!(run(&[("law", src)], "tax", json!({ "income": 15000, "vip": true }), None), "\"1000\"");
    let out = check(&[("law", src)], None);
    assert!(out.contains("check law.capped check: proved"), "{out}");
    assert!(out.contains("conflict law.tax rule group: proved"), "{out}");
}

#[test]
fn two_independent_relative_amendments_conflict() {
    let src = r#"
def fee(x: Money, night: Bool, holiday: Bool) -> Money:
    assume x > $0
    rule "base":
        return x

@amends(fee)
def night_add(x: Money, night: Bool, holiday: Bool) -> Money:
    rule "night" if night, beats "base":
        return prior + $10

@amends(fee)
def holiday_add(x: Money, night: Bool, holiday: Bool) -> Money:
    rule "holiday" if holiday, beats "base":
        return prior + $20
"#;
    // Neither sees the other's rules: night gives x + 10, holiday gives x + 20 -> conflict.
    let err = run(&[("law", src)], "fee", json!({ "x": 100, "night": true, "holiday": true }), None);
    assert!(err.contains("[conflict]"), "{err}");
    assert!(err.contains("\"night\" gives $110"), "{err}");
    assert!(err.contains("\"holiday\" gives $120"), "{err}");

    let out = check(&[("law", src)], None);
    assert!(out.contains("conflict law.fee rule group: failed:"), "{out}");
}

#[test]
fn stacked_relative_amendments_via_beats() {
    let src = r#"
def fee(x: Money, night: Bool, holiday: Bool) -> Money:
    assume x > $0
    rule "base":
        return x

@amends(fee)
def night_add(x: Money, night: Bool, holiday: Bool) -> Money:
    rule "night" if night, beats "base":
        return prior + $10

@amends(fee)
def holiday_double(x: Money, night: Bool, holiday: Bool) -> Money:
    rule "holiday" if holiday, beats "base", "night":
        return prior * 2

@check
def both_apply(x: Money):
    assume x > $0
    assert fee(x, True, True) == (x + $10) * 2
    assert fee(x, False, True) == x * 2
"#;
    assert_eq!(run(&[("law", src)], "fee", json!({ "x": 100, "night": true, "holiday": true }), None), "\"220\"");
    assert_eq!(run(&[("law", src)], "fee", json!({ "x": 100, "night": false, "holiday": true }), None), "\"200\"");
    let out = check(&[("law", src)], None);
    assert!(out.contains("check law.both_apply check: proved"), "{out}");
    assert!(out.contains("conflict law.fee rule group: proved"), "{out}");
}

#[test]
fn multi_target_and_dated_amendment_with_prior() {
    let src = r#"
def pay(x: Money) -> Money:
    rule "contract": return x

def bonus(x: Money) -> Money:
    rule "contract": return x * 2

@in_force(since=date(2025, 1, 1))
@amends(pay, bonus)
def ten_percent_raise(x: Money) -> Money:
    rule "2025 raise", beats "contract":
        return prior * 110%

@check
def raises(x: Money):
    if today() >= date(2025, 1, 1):
        assert pay(x) == x * 110% and bonus(x) == x * 2 * 110%
    else:
        assert pay(x) == x and bonus(x) == x * 2
"#;
    assert_eq!(run(&[("law", src)], "pay", json!({ "x": 100 }), Some("2024-12-31")), "\"100\"");
    assert_eq!(run(&[("law", src)], "pay", json!({ "x": 100 }), Some("2025-01-01")), "\"110\"");
    assert_eq!(run(&[("law", src)], "bonus", json!({ "x": 100 }), Some("2025-01-01")), "\"220\"");
    let out = check(&[("law", src)], None);
    assert!(out.contains("check law.raises check: proved"), "{out}");
}

#[test]
fn prior_propagates_gap_in_eval_and_smt() {
    let src = r#"
def rate(x: Int) -> Int:
    rule "pos" if x > 0: return x

@amends(rate)
def zero_bonus(x: Int) -> Int:
    rule "zero" if x <= 0: return prior + 1
"#;
    let err = run(&[("law", src)], "rate", json!({ "x": 0 }), None);
    assert!(err.contains("[gap]"), "{err}");
    let out = check(&[("law", src)], None);
    assert!(out.contains("gap law.rate rule group: failed:"), "{out}");
}

#[test]
fn prior_outside_amendment_is_name_error() {
    let src = r#"
def f(x: Int) -> Int:
    rule "a": return prior + 1
"#;
    let c = compile_sources(&[("law", src)]);
    assert!(c.has_errors());
    insta::assert_snapshot!(c.sources.render(&c.diagnostics), @"
    [name] Error: unknown name `prior`
       ╭─[ law.stone:3:22 ]
       │
     3 │     rule \"a\": return prior + 1
    ───╯
    ");
}
