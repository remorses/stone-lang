//! Law in time (docs/spec.md section 10): `@in_force` versions, `today()`, `@repeals`, dated
//! amendments, and the date helpers, run (`eval`) and checked (`analysis`) end to end.

use stone::analysis::{Options, analyze, render_findings};
use stone::{Compiled, compile_sources, eval, value};

fn compile(files: &[(&str, &str)]) -> Compiled {
    let c = compile_sources(files);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    c
}

/// Rendered diagnostics of a program that must have errors.
fn errors(files: &[(&str, &str)]) -> String {
    let c = compile_sources(files);
    assert!(c.has_errors(), "expected errors");
    c.sources.render(&c.diagnostics)
}

/// Run `module.function` on JSON facts at the date `at`: the value and trace, or the error.
fn run(c: &Compiled, function: &str, facts: serde_json::Value, at: &str) -> String {
    let p = &c.program;
    let f = p.find_func(function).expect("function");
    let args = value::args_from_json(p, f, &facts).expect("facts");
    let today = value::parse_date(at).expect("date");
    match eval::call_at(p, f, args, today) {
        Ok((v, trace)) => format!("{}\n{}", value::to_json(p, &p.func(f).ret, &v), eval::render_trace(p, &trace)).trim_end().to_string(),
        Err(e) => c.sources.render(std::slice::from_ref(e.diagnostic())),
    }
}

/// Findings and diagnostics of `stone check`, with `today()` fixed when `at` is given.
fn check(c: &Compiled, at: Option<&str>) -> String {
    let today = at.map(|d| value::parse_date(d).expect("date"));
    let analysis = analyze(&c.program, &Options { today, ..Options::default() });
    let mut diags = c.diagnostics.clone();
    diags.extend(analysis.diagnostics);
    format!("{}\n{}", render_findings(&analysis.findings), c.sources.render(&diags))
}

const DEPOSIT: &str = r#"
class Lease:
    rent: Money
    furnished: Bool

@in_force(until=date(2024, 7, 1))
def deposit_cap(l: Lease) -> Money:
    rule "1950.5(c) (2020)" if l.furnished:
        return l.rent * 3
    rule "1950.5(c) (2020)" else:
        return l.rent * 2

@in_force(since=date(2024, 7, 1))
def deposit_cap(l: Lease) -> Money:
    rule "1950.5(c)(1)":
        return l.rent

def refund(l: Lease, paid: Money) -> Money:
    return paid - deposit_cap(l)
"#;

#[test]
fn versions_are_chosen_by_the_date_of_application() {
    let c = compile(&[("civ", DEPOSIT)]);
    let facts = serde_json::json!({ "l": { "rent": 2000, "furnished": true }, "paid": 6000 });
    insta::assert_snapshot!(run(&c, "civ.refund", facts.clone(), "2024-06-30"), @r#"
    "0"
    civ.deposit_cap(l=Lease(rent=2000, furnished=True)) [in force ..2024-07-01] = 6000
      applicable: "1950.5(c) (2020)"
      by "1950.5(c) (2020)"
    "#);
    insta::assert_snapshot!(run(&c, "civ.refund", facts, "2024-07-01"), @r#"
    "4000"
    civ.deposit_cap(l=Lease(rent=2000, furnished=True)) [in force 2024-07-01..] = 2000
      applicable: "1950.5(c)(1)"
      by "1950.5(c)(1)"
    "#);
}

#[test]
fn a_function_not_in_force_is_a_repealed_error() {
    let src = r#"
@in_force(since=date(2024, 7, 1), until=date(2026, 1, 1))
def bonus() -> Money:
    return $100

def pay() -> Money:
    return bonus()
"#;
    let c = compile(&[("law", src)]);
    insta::assert_snapshot!(run(&c, "law.pay", serde_json::json!({}), "2026-01-01"), @"
    [repealed] Error: `bonus` is not in force on 2026-01-01
       ╭─[ law.stone:7:12 ]
       │
     7 │     return bonus()
       │ 
       │ Note 1: in force 2024-07-01..2026-01-01
       │ 
       │ Note 2: set the date of application with `--at YYYY-MM-DD`
    ───╯
    ");
}

#[test]
fn repeals_written_in_another_law_and_postponed_by_a_third() {
    let art25 = r#"
@in_force(since=date(1998, 12, 24))
def compensation_limit(year: Int) -> Money:
    rule "25 c. 2" if year <= 2000:
        return $258_228.45
    rule "25 c. 2" else:
        return $0
"#;
    let dlgs33 = r#"
@repeals(art25.compensation_limit)
def from_date() -> Date:
    rule "D.Lgs. 33/2025":
        return date(2026, 1, 1)
"#;
    let dl200 = r#"
from abrogazioni import from_date

@amends(from_date)
def postponed() -> Date:
    rule "D.L. 200/2025", beats "D.Lgs. 33/2025":
        return date(2027, 1, 1)
"#;
    let citing = r#"
from art25 import compensation_limit

def limit_1999() -> Money:
    return compensation_limit(1999)
"#;
    let files = [("art25", art25), ("abrogazioni", dlgs33), ("dl200", dl200), ("citing", citing)];
    let c = compile(&files);
    insta::assert_snapshot!(run(&c, "citing.limit_1999", serde_json::json!({}), "2026-06-30"), @r#"
    "258228.45"
    abrogazioni.from_date() = 2027-01-01
      applicable: "D.Lgs. 33/2025", "D.L. 200/2025"
      by "D.L. 200/2025"
    art25.compensation_limit(year=1999) [in force 1998-12-24..] = 258228.45
      applicable: "25 c. 2"
      by "25 c. 2"
    "#);
    insta::assert_snapshot!(run(&c, "citing.limit_1999", serde_json::json!({}), "2027-01-01"), @"
    [repealed] Error: `compensation_limit` is not in force on 2027-01-01
       ╭─[ citing.stone:5:12 ]
       │
     5 │     return compensation_limit(1999)
       │ 
       │ Note 1: repealed from 2027-01-01 by `abrogazioni.from_date`
       │ 
       │ Note 2: set the date of application with `--at YYYY-MM-DD`
    ───╯
    ");
    // Without the postponement the repeal applies from 2026.
    let c = compile(&files[..2].iter().chain(&files[3..]).copied().collect::<Vec<_>>());
    insta::assert_snapshot!(run(&c, "citing.limit_1999", serde_json::json!({}), "2026-06-30"), @"
    [repealed] Error: `compensation_limit` is not in force on 2026-06-30
       ╭─[ citing.stone:5:12 ]
       │
     5 │     return compensation_limit(1999)
       │ 
       │ Note 1: repealed from 2026-01-01 by `abrogazioni.from_date`
       │ 
       │ Note 2: set the date of application with `--at YYYY-MM-DD`
    ───╯
    ");
}

#[test]
fn checker_finds_repealed_references_with_the_date() {
    let art25 = r#"
@in_force(since=date(1998, 12, 24))
def compensation_limit(year: Int) -> Money:
    rule "25 c. 2" if year <= 2000:
        return $258_228.45
    rule "25 c. 2" else:
        return $0

@repeals(compensation_limit)
def from_date() -> Date:
    rule "D.L. 200/2025":
        return date(2027, 1, 1)

@in_force(since=date(2005, 1, 1))
def cites_it(year: Int) -> Money:
    return compensation_limit(year)

@in_force(since=date(2005, 1, 1), until=date(2008, 1, 1))
def dead_letter(year: Int) -> Money:
    return compensation_limit(year)
"#;
    let c = compile(&[("art25", art25)]);
    insta::assert_snapshot!(check(&c, None), @r#"
    conflict art25.compensation_limit rule group: proved
    gap art25.compensation_limit rule group: proved
    dead-rule art25.compensation_limit rule "25 c. 2": proved
    dead-rule art25.compensation_limit rule "25 c. 2": proved
    conflict art25.from_date rule group: proved
    gap art25.from_date rule group: proved
    dead-rule art25.from_date rule "D.L. 200/2025": proved
    repealed-reference art25.cites_it call: failed: year = 0, today() = 2027-01-01
    repealed-reference art25.dead_letter call: proved

    [repealed-reference] Error: `cites_it` can call `compensation_limit` when it is not in force
        ╭─[ art25.stone:16:12 ]
        │
     16 │     return compensation_limit(year)
        │            ────────────┬───────────  
        │                        ╰───────────── this call
        │
        ├─[ art25.stone:16:12 ]
        │
      2 │ @in_force(since=date(1998, 12, 24))
        │ ─────────────────┬─────────────────  
        │                  ╰─────────────────── in force 1998-12-24..; repealed by `art25.from_date`
        │ 
        │ Note 1: on 2027-01-01, `compensation_limit` is repealed from 2027-01-01 by `art25.from_date`
        │ 
        │ Note 2: witness: year = 0, today() = 2027-01-01
    ────╯
    "#);
    insta::assert_snapshot!(check(&c, Some("2026-12-31")), @r#"
    conflict art25.compensation_limit rule group: proved
    gap art25.compensation_limit rule group: proved
    dead-rule art25.compensation_limit rule "25 c. 2": proved
    dead-rule art25.compensation_limit rule "25 c. 2": proved
    conflict art25.from_date rule group: proved
    gap art25.from_date rule group: proved
    dead-rule art25.from_date rule "D.L. 200/2025": proved
    "#);
}

#[test]
fn checker_finds_version_gaps() {
    let src = r#"
@in_force(until=date(2024, 1, 1))
def rate() -> Percent:
    return 22%

@in_force(since=date(2025, 1, 1))
def rate() -> Percent:
    return 24%

@in_force(until=date(2024, 1, 1))
def fee() -> Money:
    return $10

@in_force(since=date(2024, 1, 1))
def fee() -> Money:
    rule "new" if today() >= date(2023, 1, 1):
        return $12
"#;
    let c = compile(&[("law", src)]);
    insta::assert_snapshot!(check(&c, None), @r#"
    version-gap law.rate versions: failed: today() = 2024-01-01
    version-gap law.fee versions: proved
    conflict law.fee rule group: proved
    gap law.fee rule group: proved
    dead-rule law.fee rule "new": proved

    [version-gap] Error: no version of `rate` is in force from 2024-01-01 to 2024-12-31
       ╭─[ law.stone:6:1 ]
       │
     6 │ @in_force(since=date(2025, 1, 1))
       │ ────────────────┬────────────────  
       │                 ╰────────────────── the next version starts here
       │
       ├─[ law.stone:6:1 ]
       │
     2 │ @in_force(until=date(2024, 1, 1))
       │ ────────────────┬────────────────  
       │                 ╰────────────────── previous version ends before 2024-01-01
       │ 
       │ Note: a call on those days is a `repealed` error; if the law was suspended on purpose, accept it with `@expect("version-gap", reason)`
    ───╯
    "#);
}

#[test]
fn dated_amendments_apply_only_in_their_window() {
    let law = r#"
@in_force(since=date(2020, 1, 1))
def penalty(days_late: Int) -> Money:
    rule "base":
        return $50
"#;
    let reform = r#"
from law import penalty

@amends(penalty)
@in_force(since=date(2023, 1, 1), until=date(2024, 1, 1))
def covid_relief(days_late: Int) -> Money:
    rule "relief" if days_late < 30, beats "base":
        return $0

@amends(penalty)
@in_force(since=date(2019, 1, 1))
def early(days_late: Int) -> Money:
    rule "early" if days_late > 365, beats "base":
        return $500
"#;
    let c = compile_sources(&[("law", law), ("reform", reform)]);
    insta::assert_snapshot!(c.sources.render(&c.diagnostics), @"
    [spent-amendment] Warning: amendment `early` is in force from 2019-01-01 to 2019-12-31, when `penalty` is not
        ╭─[ reform.stone:11:1 ]
        │
     11 │ @in_force(since=date(2019, 1, 1))
        │ ────────────────┬────────────────  
        │                 ╰────────────────── in force 2019-01-01..
        │
        ├─[ law.stone:3:5 ]
        │
      3 │ def penalty(days_late: Int) -> Money:
        │     ───┬───  
        │        ╰───── target
        │ 
        │ Note: its rules apply only while both are in force
    ────╯
    ");
    let late = serde_json::json!({ "days_late": 10 });
    insta::assert_snapshot!(run(&c, "law.penalty", late.clone(), "2023-06-01"), @r#"
    "0"
    law.penalty(days_late=10) [in force 2020-01-01..] = 0
      applicable: "base", "relief"
      by "relief"
    "#);
    insta::assert_snapshot!(run(&c, "law.penalty", late, "2024-01-01"), @r#"
    "50"
    law.penalty(days_late=10) [in force 2020-01-01..] = 50
      applicable: "base"
      by "base"
    "#);
}

#[test]
fn version_and_window_errors() {
    let src = r#"
LAUNCH = date(2024, 7, 1)

@in_force(since=date(2020, 1, 1), until=date(2025, 1, 1))
def cap(rent: Money) -> Money:
    return rent

@in_force(since=LAUNCH)
def cap(rent: Money) -> Money:
    return rent * 2

@in_force(until=LAUNCH)
def other(rent: Money) -> Money:
    return rent

@in_force(since=LAUNCH)
def other(rent: Int) -> Money:
    return $1

@in_force(since=date(2025, 1, 1), until=date(2024, 1, 1))
def backwards() -> Money:
    return $1

def twice() -> Money:
    return $1

@in_force(since=date(2025, 1, 1))
def twice() -> Money:
    return $2

@in_force(since=today())
def moving() -> Money:
    return $1

@repeals(cap)
def bad_repeal(x: Int) -> Date:
    return date(2030, 1, 1)
"#;
    insta::assert_snapshot!(errors(&[("law", src)]), @"
    [in-force] Error: `@in_force` ends before it starts: since=2025-01-01 is not before until=2024-01-01
        ╭─[ law.stone:20:1 ]
        │
     20 │ @in_force(since=date(2025, 1, 1), until=date(2024, 1, 1))
    ────╯
    [type] Error: a constant cannot use `today()`; constants do not change in time
        ╭─[ law.stone:31:17 ]
        │
     31 │ @in_force(since=today())
    ────╯
    [version-overlap] Error: two versions of `cap` are both in force from 2024-07-01
       ╭─[ law.stone:8:1 ]
       │
     8 │ @in_force(since=LAUNCH)
       │
       ├─[ law.stone:8:1 ]
       │
     4 │ @in_force(since=date(2020, 1, 1), until=date(2025, 1, 1))
       │ ────────────────────────────┬────────────────────────────  
       │                             ╰────────────────────────────── in force 2020-01-01..2025-01-01
       │ 
       │ Note: a day has one version in force; end the earlier one with `until=` where the next starts
    ───╯
    [version] Error: every version of `other` must have the same parameter types and return type
        ╭─[ law.stone:17:5 ]
        │
     17 │ def other(rent: Int) -> Money:
        │
        ├─[ law.stone:17:5 ]
        │
     13 │ def other(rent: Money) -> Money:
        │     ──┬──  
        │       ╰──── first version: (Money) -> Money
    ────╯
    [name] Error: `twice` is defined twice in this module
        ╭─[ law.stone:28:5 ]
        │
     28 │ def twice() -> Money:
        │
        ├─[ law.stone:28:5 ]
        │
     24 │ def twice() -> Money:
        │     ──┬──  
        │       ╰──── first defined here
        │ 
        │ Note: versions of a function need `@in_force(since=..., until=...)` on every `def twice`
    ────╯
    [repeal] Error: a `@repeals` function takes no parameters and returns the date of the repeal: `def bad_repeal() -> Date`
        ╭─[ law.stone:36:5 ]
        │
     36 │ def bad_repeal(x: Int) -> Date:
    ────╯
    ");
}

#[test]
fn date_helpers_agree_in_run_and_check() {
    let src = r#"
def months(a: Date, b: Date) -> Int:
    return months_between(a, b)

def last_day(d: Date) -> Date:
    return end_of_month(d)

def earliest(a: Date, b: Date) -> Date:
    return min(a, b)

@check
def month_ends():
    assert months_between(date(2025, 1, 31), date(2025, 2, 28)) == 1
    assert months_between(date(2025, 1, 31), date(2025, 2, 27)) == 0
    assert months_between(date(2024, 1, 31), date(2024, 2, 29)) == 1
    assert months_between(date(2025, 2, 28), date(2025, 1, 31)) == 0
    assert months_between(date(2025, 3, 31), date(2025, 2, 28)) == -1
    assert months_between(date(2020, 2, 29), date(2021, 2, 28)) == 12
    assert end_of_month(date(2024, 2, 10)) == date(2024, 2, 29)
    assert max(date(2024, 2, 10), date(2023, 1, 1)) == date(2024, 2, 10)

@check
def end_in_month(d: Date):
    assume date(2024, 1, 1) <= d <= date(2024, 12, 31)
    assert d <= end_of_month(d) < d + 31

@check
def months_in_year(b: Date):
    assume date(2025, 1, 1) <= b <= date(2025, 12, 31)
    assert 0 <= months_between(date(2025, 1, 31), b) <= 11
"#;
    let c = compile(&[("law", src)]);
    let cases = [("2025-01-31", "2025-02-28"), ("2025-01-31", "2025-02-27"), ("2025-01-31", "2025-03-01"), ("2025-02-28", "2025-01-31"), ("2025-03-31", "2025-02-28"), ("2020-02-29", "2021-02-28")];
    let months: Vec<String> = cases.iter().map(|(a, b)| format!("{a} -> {b}: {}", run(&c, "law.months", serde_json::json!({ "a": a, "b": b }), "2026-01-01"))).collect();
    insta::assert_snapshot!(months.join("\n"), @"
    2025-01-31 -> 2025-02-28: 1
    2025-01-31 -> 2025-02-27: 0
    2025-01-31 -> 2025-03-01: 1
    2025-02-28 -> 2025-01-31: 0
    2025-03-31 -> 2025-02-28: -1
    2020-02-29 -> 2021-02-28: 12
    ");
    insta::assert_snapshot!(run(&c, "law.last_day", serde_json::json!({ "d": "2023-02-10" }), "2026-01-01"), @r#""2023-02-28""#);
    insta::assert_snapshot!(run(&c, "law.earliest", serde_json::json!({ "a": "2023-02-10", "b": "2021-12-31" }), "2026-01-01"), @r#""2021-12-31""#);
    insta::assert_snapshot!(check(&c, None), @"
    check law.month_ends check: proved
    date law.end_in_month date: proved
    check law.end_in_month check: proved
    check law.months_in_year check: proved
    ");
}

#[test]
fn repeal_and_constant_errors() {
    let src = r#"
@repeals(b)
def a() -> Date:
    return date(2026, 1, 1)

@repeals(a)
def b() -> Date:
    return date(2027, 1, 1)

@repeals(a)
@repeals(b)
def both() -> Date:
    return date(2020, 1, 1)

def now() -> Date:
    return today()

def helper() -> Date:
    return now() + 1

FROZEN = helper()

@in_force(until=date(2020, 1, 1))
def v(x: Int) -> Int:
    rule "one":
        return x

@in_force(since=date(2020, 1, 1))
def v() -> Oops:
    rule "two":
        return 2

@amends(v)
def extra(x: Int) -> Int:
    rule "three":
        return x
"#;
    insta::assert_snapshot!(errors(&[("law", src)]), @"
    [syntax] Error: `@repeals` is given twice; write one repeal function per repealed function
        ╭─[ law.stone:11:1 ]
        │
     11 │ @repeals(b)
    ────╯
    [name] Error: unknown type `Oops`
        ╭─[ law.stone:29:12 ]
        │
     29 │ def v() -> Oops:
    ────╯
    [repeal] Error: the repeal of `a` depends on its own repeal: repeals cannot end each other
       ╭─[ law.stone:3:5 ]
       │
     3 │ def a() -> Date:
    ───╯
    [repeal] Error: the repeal of `b` depends on its own repeal: repeals cannot end each other
       ╭─[ law.stone:7:5 ]
       │
     7 │ def b() -> Date:
    ───╯
    [type] Error: a constant cannot depend on the date of application; this call uses `today()` or a law in force only part of the time
        ╭─[ law.stone:21:10 ]
        │
     21 │ FROZEN = helper()
    ────╯
    ");
}

#[test]
fn dated_amendment_of_several_targets() {
    let src = r#"
@in_force(since=date(2020, 1, 1))
def pay(hours: Int) -> Money:
    rule "base":
        return $100

def bonus(hours: Int) -> Money:
    rule "base":
        return $10

@amends(pay, bonus)
@in_force(since=date(2025, 1, 1))
def statute(hours: Int) -> Money:
    rule "statute" if hours > 40, beats "base":
        return $0
"#;
    let c = compile(&[("law", src)]);
    let facts = serde_json::json!({ "hours": 50 });
    let both = |at| format!("{} {}", run(&c, "law.pay", facts.clone(), at).lines().next().unwrap_or(""), run(&c, "law.bonus", facts.clone(), at).lines().next().unwrap_or(""));
    insta::assert_snapshot!(format!("{}\n{}", both("2024-12-31"), both("2025-01-01")), @r#"
    "100" "10"
    "0" "0"
    "#);
}

#[test]
fn a_repeal_in_another_file_is_loaded_with_its_target() {
    let root = std::env::temp_dir().join(format!("stone-repeal-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp dir");
    let write = |name: &str, text: &str| std::fs::write(root.join(name), text).expect("write");
    write("art25.stone", "@in_force(since=date(1998, 12, 24))\ndef limit() -> Money:\n    return $100\n");
    write("abrogazioni.stone", "@repeals(art25.limit)\ndef from_date() -> Date:\n    rule \"D.Lgs. 33/2025\":\n        return date(2026, 1, 1)\n");
    write("dl200.stone", "from abrogazioni import from_date\n\n@amends(from_date)\ndef later() -> Date:\n    rule \"D.L. 200/2025\", beats \"D.Lgs. 33/2025\":\n        return date(2027, 1, 1)\n");
    write("citing.stone", "from art25 import limit\n\ndef cited() -> Money:\n    return limit()\n");
    let c = stone::compile_files(&root, &[root.join("citing.stone")]);
    let out = run(&c, "citing.cited", serde_json::json!({}), "2026-06-30");
    std::fs::remove_dir_all(&root).ok();
    insta::assert_snapshot!(out, @r#"
    "100"
    abrogazioni.from_date() = 2027-01-01
      applicable: "D.Lgs. 33/2025", "D.L. 200/2025"
      by "D.L. 200/2025"
    "#);
}
