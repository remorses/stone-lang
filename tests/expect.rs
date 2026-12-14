//! `@expect(kind, reason)`: `stone check` accepts the findings an author expects, and fails on
//! every other finding and on every `@expect` that finds nothing.

use std::process::Command;

/// `stone check` on one file with more arguments: stdout and the exit code.
fn check_cli(name: &str, src: &str, args: &[&str]) -> String {
    let dir = std::env::temp_dir().join(format!("stone-expect-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("law.stone"), src).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_stone")).args(["check", "law.stone", "--no-cache"]).args(args).current_dir(&dir).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    format!("{}exit: {}", String::from_utf8_lossy(&out.stdout), out.status.code().unwrap_or(-1))
}

const LAW: &str = r#"
@expect("gap", "the law says nothing about a zero income")
def rate(income: Money) -> Money:
    rule "1" if income > $0:
        return $1
    rule "2" if income > $10, beats "1":
        return $2

def fee(days: Int) -> Money:
    assume days > 0
    rule "a":
        return $5
    rule "b" if days > 10, beats "a", "c":
        return $10
    @expect("dead-rule", "paragraph b already covers every case of paragraph c")
    rule "c" if days > 20, beats "a":
        return $10

@expect("unknown", "the count needs lists longer than 3 items")
def ratio(xs: list[Int]) -> Number:
    return 10 / (count(x for x in xs + [1] if x > 0) - 5)

@expect("check-failed", "a fee of $10 is above the cap of the draft")
@check
def capped(days: Int):
    assume days > 0
    assert fee(days) <= $5

@expect("check-failed", "the fee was once above $10")
@check
def bounded(days: Int):
    assume days > 0
    assert fee(days) <= $10

def split(total: Money, parts: Int) -> Money:
    return total / parts

def share(xs: list[Int]) -> Number:
    return 1 / (count(x for x in xs + [1] if x > 0) - 5)
"#;

#[test]
fn expected_unexpected_and_unused() {
    insta::assert_snapshot!(check_cli("law", LAW, &[]), @r#"
    [division] Error: division by zero can happen in `split`
        ╭─[ law.stone:36:12 ]
        │
     36 │     return total / parts
        │            ──────┬──────  
        │                  ╰──────── here
        │ 
        │ Note 1: division: total / parts -> $0 / 0 (parts = 0)
        │ 
        │ Note 2: witness: total = $0, parts = 0
    ────╯
    [unknown] Error: could not decide division in `share`
        ╭─[ law.stone:39:12 ]
        │
     39 │     return 1 / (count(x for x in xs + [1] if x > 0) - 5)
        │            ──────────────────────┬──────────────────────  
        │                                  ╰──────────────────────── not verified
        │ 
        │ Note: a witness may need lists longer than 3 items
    ────╯
    [unused-expect] Error: expected a "check-failed" finding here, but `stone check` found none
        ╭─[ law.stone:29:1 ]
        │
     29 │ @expect("check-failed", "the fee was once above $10")
        │ ──────────────────────────┬──────────────────────────  
        │                           ╰──────────────────────────── no such finding
        │ 
        │ Note 1: reason given: the fee was once above $10
        │ 
        │ Note 2: remove this `@expect` if the finding is gone for good
    ────╯
    expected gap in `rate` (law.stone:4): the law says nothing about a zero income
      witness: income = $0
    expected dead-rule in `fee` (law.stone:16): paragraph b already covers every case of paragraph c
      why: rule "b" beats it whenever it applies
    expected unknown in `ratio` (law.stone:21): the count needs lists longer than 3 items
      unknown: a witness may need lists longer than 3 items
    expected check-failed in `capped` (law.stone:27): a fee of $10 is above the cap of the draft
      witness: days = 21
    proved: bounded
    14 queries: 8 proved, 4 failed, 2 unknown; 4 expected, 2 unexpected, 1 unused @expect
    exit: 1
    "#);
}

/// `--at` checks one day, so the `@expect` of a finding that exists only on other days is not
/// reported as unused; without a date it must still match.
#[test]
fn at_a_date_an_expect_can_be_unused() {
    let src = r#"
@expect("gap", "the 2019 text says nothing about a zero income")
@in_force(until=date(2020, 1, 1))
def rate(income: Money) -> Money:
    rule "1" if income > $0:
        return $1

@in_force(since=date(2020, 1, 1))
def rate(income: Money) -> Money:
    rule "1":
        return $2
"#;
    insta::assert_snapshot!(check_cli("every-day", src, &[]), @"
    expected gap in `rate` (law.stone:5): the 2019 text says nothing about a zero income
      witness: income = $0, today() = 1970-01-01
    7 queries: 6 proved, 1 failed, 0 unknown; 1 expected, 0 unexpected
    exit: 0
    ");
    insta::assert_snapshot!(check_cli("one-day", src, &["--at", "2021-06-01"]), @"
    4 queries: 4 proved, 0 failed, 0 unknown; 0 expected, 0 unexpected
    exit: 0
    ");
}

#[test]
fn expect_needs_a_kind_and_a_reason() {
    let src = r#"
@expect("gap")
def a(x: Int) -> Int:
    return x

@expect("gap", "")
def b(x: Int) -> Int:
    return x

@expect("hole", "no such kind")
def c(x: Int) -> Int:
    return x

@expect("dead-rule", "the dead rule is below")
def d(x: Int) -> Int:
    @expect("gap", "a rule cannot have a gap")
    rule "1" if x > 0:
        return 1
    rule "2" else:
        return 2

@check
LIMIT = $10
"#;
    let c = stone::compile_sources(&[("law", src)]);
    insta::assert_snapshot!(c.sources.render(&c.diagnostics), @r#"
    [syntax] Error: `@expect` takes a finding kind and a reason, both strings: `@expect("gap", "why the law leaves this case open")`
       ╭─[ law.stone:2:1 ]
       │
     2 │ @expect("gap")
    ───╯
    [syntax] Error: the reason of `@expect` cannot be empty: say why the finding is accepted
       ╭─[ law.stone:6:16 ]
       │
     6 │ @expect("gap", "")
    ───╯
    [syntax] Error: unknown finding kind "hole"; expected one of: "conflict", "gap", "dead-rule", "missing-key", "division", "assert", "empty", "date", "range", "precondition", "invariant", "repealed-reference", "constant", "call", "check-failed", "invariant-failed", "version-gap", "unknown"
        ╭─[ law.stone:10:9 ]
        │
     10 │ @expect("hole", "no such kind")
    ────╯
    [syntax] Error: a dead rule belongs to its rule: put `@expect("dead-rule", ...)` on the line above the `rule`
        ╭─[ law.stone:14:9 ]
        │
     14 │ @expect("dead-rule", "the dead rule is below")
    ────╯
    [name] Error: `@check` does not apply to a constant; only `@expect(kind, reason)` does
        ╭─[ law.stone:22:2 ]
        │
     22 │ @check
    ────╯
    [syntax] Error: a rule can only expect "dead-rule" or "unknown"; put `@expect("gap", ...)` on the function
        ╭─[ law.stone:16:13 ]
        │
     16 │     @expect("gap", "a rule cannot have a gap")
    ────╯
    "#);
}
