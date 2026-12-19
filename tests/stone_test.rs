//! `test` blocks, `fails(...)`, and the `stone test` CLI. `tests/examples.rs` runs the `test` blocks
//! of `examples/` and `laws/*`.

use std::process::Command;
use stone::analysis::{Options, analyze};
use stone::{compile_sources, eval};

#[test]
fn test_blocks_soft_keyword_and_eval() {
    let src = r#"
class Case:
    test: Int

def test(n: Int) -> Int:
    rule "a" if n > 0: return n * 2
    rule "b" if n > 0: return n * 3

@in_force(since=date(2025, 1, 1))
def bonus() -> Money:
    return $100

test "soft keyword test works as function and field":
    c = Case(test=4)
    assert c.test == 4
    assert fails(test(1), "conflict")
    assert fails(test(0), "gap")
    assert fails(1 / 0, "division")
    assert fails(1 / 0)

test "at sets today() for the test" at date(2025, 6, 1):
    assert today() == date(2025, 6, 1)
    assert bonus() == $100

test "before in_force is repealed" at date(2024, 12, 31):
    assert fails(bonus(), "repealed")
"#;
    let c = compile_sources(&[("law", src)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    assert_eq!(c.program.tests.len(), 3);
    for t in &c.program.tests {
        eval::run_test(&c.program, t).unwrap_or_else(|e| panic!("test {:?} failed: {}", t.name, c.sources.render(std::slice::from_ref(e.diagnostic()))));
    }
    // `stone check` ignores tests symbolically (it still checks `test` and `bonus`).
    let a = analyze(&c.program, &Options::default());
    assert!(!a.findings.iter().any(|f| f.func.contains("soft keyword")));
}

#[test]
fn test_failure_shows_comparison_values_message_and_missing_at() {
    let src = r#"
def cap() -> Money:
    return $3_024

def dated() -> Date:
    return today()

test "wrong cap":
    assert cap() == $3_080, "AB 1482 cap mismatch"

test "missing at fails clearly":
    assert dated() == date(2025, 1, 1)

test "fails mismatch shows what happened":
    assert fails(cap(), "conflict")
"#;
    let c = compile_sources(&[("law", src)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let mut rendered = Vec::new();
    for t in &c.program.tests {
        let err = eval::run_test(&c.program, t).expect_err("expected failure");
        rendered.push(format!("=== {} ===\n{}", t.name, c.sources.render(std::slice::from_ref(err.diagnostic()))));
    }
    insta::assert_snapshot!(rendered.join("\n"), @r#"
    === wrong cap ===
    [assert] Error: assertion failed: AB 1482 cap mismatch
       ╭─[ law.stone:9:5 ]
       │
     9 │     assert cap() == $3_080, "AB 1482 cap mismatch"
       │ 
       │ Note: failed: cap() == $3,080 -> $3,024 == $3,080 is False
    ───╯

    === missing at fails clearly ===
    [no-date] Error: this test reaches `today()` or a dated law; add `at date(YYYY, M, D)` to the test
       ╭─[ law.stone:6:12 ]
       │
     6 │     return today()
    ───╯

    === fails mismatch shows what happened ===
    [assert] Error: assertion failed
        ╭─[ law.stone:15:5 ]
        │
     15 │     assert fails(cap(), "conflict")
        │ 
        │ Note: expected error "conflict", but expression returned $3,024
    ────╯
    "#);
}

#[test]
fn test_type_and_name_errors() {
    let src = r#"
def f() -> Bool:
    return fails(1 / 0)

test "dup":
    assert True

test "dup":
    assert True

test "bad":
    assume True
    assert fails(1 / 0, "nope")
    return 1
"#;
    let c = compile_sources(&[("law", src)]);
    assert!(c.has_errors());
    insta::assert_snapshot!(c.sources.render(&c.diagnostics), @r###"
    [name] Error: test "dup" is defined twice in this module
       ╭─[ law.stone:8:6 ]
       │
     8 │ test "dup":
       │
       ├─[ law.stone:8:6 ]
       │
     5 │ test "dup":
       │      ──┬──  
       │        ╰──── first defined here
    ───╯
    [type] Error: `fails` can only be used inside a `test` block
       ╭─[ law.stone:3:12 ]
       │
     3 │     return fails(1 / 0)
    ───╯
    [syntax] Error: `test` blocks cannot contain `assume`
        ╭─[ law.stone:12:5 ]
        │
     12 │     assume True
    ────╯
    [type] Error: unknown error kind "nope"; expected one of: "conflict", "gap", "missing-key", "assert", "assume", "invariant", "repealed", "division", "recursion", "empty", "date", "range", "cycle"
        ╭─[ law.stone:13:25 ]
        │
     13 │     assert fails(1 / 0, "nope")
    ────╯
    [return] Error: `test` blocks do not return a value
        ╭─[ law.stone:14:5 ]
        │
     14 │     return 1
    ────╯
    "###);
}

/// `cites(expr)` lists the rules that decided `expr`, nested calls included, callers first.
#[test]
fn cites_lists_the_rules_that_decided() {
    let src = r#"
class Lease:
    deposit: Money
    fee: Money

def deposit_due(l: Lease) -> Money:
    rule "Lease §4":
        return l.deposit

@amends(deposit_due)
def deposit_cap(l: Lease) -> Money:
    rule "§1950.5(c)" if l.deposit > $1_000, beats "Lease §4":
        return $1_000

def fee_kept(l: Lease) -> Money:
    rule "Lease §5" if l.fee > $0:
        return l.fee
    rule "no fee" else:
        return $0

def total(l: Lease) -> Money:
    rule "Lease §3":
        return deposit_due(l) + fee_kept(l)

test "the cap decides a large deposit":
    big = Lease(deposit=$3_000, fee=$100)
    assert deposit_due(big) == $1_000
    capped = cites(deposit_due(big))
    assert len(capped) == 1 and capped[0] == "§1950.5(c)"
    decided = cites(total(big))
    assert len(decided) == 3 and decided[0] == "Lease §3" and decided[1] == "§1950.5(c)" and decided[2] == "Lease §5"
    small = cites(total(Lease(deposit=$500, fee=$0)))
    assert "Lease §4" in small and "no fee" in small and "§1950.5(c)" not in small
    assert len(cites(1 + 1)) == 0
"#;
    let c = compile_sources(&[("law", src)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    for t in &c.program.tests {
        eval::run_test(&c.program, t).unwrap_or_else(|e| panic!("test {:?} failed: {}", t.name, c.sources.render(std::slice::from_ref(e.diagnostic()))));
    }
    let bad = r#"
def deciding() -> list[Text]:
    return cites(1)

test "two arguments":
    assert len(cites(1, 2)) == 0
"#;
    let c = compile_sources(&[("law", bad)]);
    insta::assert_snapshot!(c.sources.render(&c.diagnostics), @"
    [type] Error: `cites` can only be used inside a `test` block
       ╭─[ law.stone:3:12 ]
       │
     3 │     return cites(1)
    ───╯
    [type] Error: `cites` takes one expression: `cites(expr)`
       ╭─[ law.stone:6:16 ]
       │
     6 │     assert len(cites(1, 2)) == 0
    ───╯
    ");
}

#[test]
fn cli_stone_test_exit_code_and_filter() {
    let dir = std::env::temp_dir().join(format!("stone-test-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("demo.stone");
    std::fs::write(
        &file,
        r#"
def double(x: Int) -> Int:
    return x * 2

test "passing case":
    assert double(3) == 6

test "failing case":
    assert double(3) == 7, "math failed"
"#,
    )
    .unwrap();
    let bin = env!("CARGO_BIN_EXE_stone");
    // All tests -> fails with exit 1
    let out = Command::new(bin).args(["test", "--root"]).arg(&dir).output().unwrap();
    assert!(!out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("PASS demo \"passing case\""), "{stdout}");
    assert!(stdout.contains("FAIL demo \"failing case\""), "{stdout}");
    assert!(stdout.contains("math failed"), "{stdout}");
    assert!(stdout.contains("failed: double(3) == 7 -> 6 == 7 is False"), "{stdout}");
    assert!(stdout.contains("1 passed, 1 failed"), "{stdout}");

    // Filtered to passing case -> exit 0
    let out = Command::new(bin).args(["test", "--root"]).arg(&dir).args(["--filter", "passing"]).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("PASS demo \"passing case\""), "{stdout}");
    assert!(stdout.contains("1 passed, 0 failed"), "{stdout}");
}

#[test]
fn norms_compare_with_eq_in_tests_only() {
    let src = r#"
def duty(late: Bool) -> Norm:
    if late:
        return breach(must("Tenant", "pay rent", by=date(2026, 1, 5), else_=$50))
    return must("Tenant", "pay rent", by=date(2026, 1, 5), else_=$50)

def same(a: Norm, b: Norm) -> Bool:
    return a == b

test "every field counts":
    assert duty(False) == must("Tenant", "pay rent", by=date(2026, 1, 5), else_=$50)
    assert duty(True) == breach(must("Tenant", "pay rent", by=date(2026, 1, 5), else_=$50))
    assert duty(False) != must("Landlord", "pay rent", by=date(2026, 1, 5), else_=$50)
    assert duty(False) != must("Tenant", "pay rent", by=date(2026, 1, 5), else_=$60)
    assert duty(False) != must("Tenant", "pay rent", by=date(2026, 1, 5))
    assert duty(True) != must("Tenant", "pay rent", by=date(2026, 1, 5), else_=$50)
"#;
    let c = compile_sources(&[("law", src)]);
    insta::assert_snapshot!(c.sources.render(&c.diagnostics), @"
    [type] Error: cannot compare `Norm` values with `==`
       ╭─[ law.stone:8:12 ]
       │
     8 │     return a == b
       │ 
       │ Note: norms compare with `==` only in `test` blocks; in a law read `n.kind`, `n.action` and `n.by`
    ───╯
    ");
    let ok = src.replace("def same(a: Norm, b: Norm) -> Bool:\n    return a == b\n", "");
    let c = compile_sources(&[("law", &ok)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    for t in &c.program.tests {
        eval::run_test(&c.program, t).unwrap_or_else(|e| panic!("{}", c.sources.render(std::slice::from_ref(e.diagnostic()))));
    }
}

#[test]
fn symbolic_test_headers_and_soft_keywords() {
    let src = r#"
def weekly_pay(hours: Number, rate: Money) -> Money:
    assume hours >= 0
    assume rate >= $0
    rule "straight" if hours <= 40:
        return hours * rate
    rule "overtime" if hours > 40:
        return 40 * rate + (hours - 40) * rate * 1.5

test "45 hours at $20":
    assert weekly_pay(45, $20) == $950

test covers_straight_time(hours: Number, rate: Money):
    assume 0 <= hours <= 168
    assume rate >= $7.25
    assert weekly_pay(hours, rate) >= hours * rate

test zero_arg_property():
    assert weekly_pay(40, $20) == $800

test explore(x: Int):
    assume x >= 0
    assert x + 1 > x

@expect("check-failed", "overtime exceeds straight pay")
test straight_only(hours: Number):
    assume 40 <= hours <= 45
    assert weekly_pay(hours, $20) == hours * $20
"#;
    let c = compile_sources(&[("pay", src)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));

    // Parser dump distinguishes def, test name(...), and quoted test "...".
    let mut sm = stone::diag::SourceMap::default();
    let fid = sm.add("pay.stone", src);
    let (module, pdiags) = stone::parser::parse(src, fid);
    assert!(pdiags.is_empty());
    let ast_dump = stone::parser::dump(&module);
    assert!(ast_dump.contains("test \"45 hours at $20\""), "{ast_dump}");
    assert!(ast_dump.contains("test covers_straight_time(hours: Number, rate: Money)"), "{ast_dump}");
    assert!(ast_dump.contains("test zero_arg_property()"), "{ast_dump}");
    assert!(ast_dump.contains("test explore(x: Int)"), "{ast_dump}");

    // IR dump reflects new headers.
    let ir_dump = stone::typeck::dump(&c.program);
    assert!(ir_dump.contains("test pay.covers_straight_time(hours: Number, rate: Money)"), "{ir_dump}");

    // Concrete tests run only quoted cases.
    assert_eq!(c.program.tests.len(), 1);
    eval::run_test(&c.program, &c.program.tests[0]).unwrap();

    // Symbolic checker proves properties and respects @expect.
    let a = analyze(&c.program, &Options::default());
    assert!(a.diagnostics.iter().all(|d| !d.is_error()), "{}", c.sources.render(&a.diagnostics));
    assert!(a.findings.iter().any(|f| f.func == "pay.covers_straight_time" && f.status == stone::analysis::Status::Proved));
    assert!(a.findings.iter().any(|f| f.func == "pay.zero_arg_property" && f.status == stone::analysis::Status::Proved));
    assert!(a.findings.iter().any(|f| f.func == "pay.explore" && f.status == stone::analysis::Status::Proved));

    // Soft keywords remain usable as constants, functions, fields, and parameters.
    let soft = r#"
explore = 10
test = 20

class Item:
    explore: Int
    test: Int

def use_soft(explore: Int, test: Int) -> Int:
    it = Item(explore=explore, test=test)
    return it.explore + it.test

test "soft names":
    assert explore + test == 30
    assert use_soft(1, 2) == 3
"#;
    let c2 = compile_sources(&[("soft", soft)]);
    assert!(!c2.has_errors(), "{}", c2.sources.render(&c2.diagnostics));
    eval::run_test(&c2.program, &c2.program.tests[0]).unwrap();
}

#[test]
fn removed_decorators_and_invalid_header_diagnostics() {
    let old = r#"
@check
def old_prop(x: Int):
    assert x == x

@explore
def old_obj(x: Int) -> Int:
    return x
"#;
    let c = compile_sources(&[("old", old)]);
    assert!(c.has_errors());
    let rendered = c.sources.render(&c.diagnostics);
    assert!(rendered.contains("test old_prop(...):"), "{rendered}");
    assert!(rendered.contains("unknown decorator `@explore`"), "{rendered}");

    let bad_syntax = r#"
test bad_at(x: Int) at date(2025, 1, 1):
    assert x == x

@expect("gap", "no")
test "decorated concrete":
    assert True
"#;
    let c = compile_sources(&[("bad_syn", bad_syntax)]);
    assert!(c.has_errors());
    let rendered = c.sources.render(&c.diagnostics);
    assert!(rendered.contains("`at` is only allowed on quoted concrete"), "{rendered}");
    assert!(rendered.contains("decorators are not allowed on concrete `test` cases"), "{rendered}");

    let bad_typeck = r#"
def init() -> Int:
    return 0

def step(s: Int, e: Int) -> Int:
    return s + e

@invariant(init=init, step=step)
test bad_inv(s: Int):
    assert s >= 0

test bad_ret(x: Int) -> Int:
    assert x == x

test concrete_only_in_prop(x: Int):
    assert fails(1 / 0)

def call_prop(x: Int) -> Int:
    y = bad_ret(x)
    return x

@in_force(until=date(2025, 1, 1))
test ver_prop(x: Int):
    assert x == x

@in_force(since=date(2025, 1, 1))
test ver_prop(x: Int):
    assert x == x
"#;
    let c = compile_sources(&[("bad_ty", bad_typeck)]);
    assert!(c.has_errors());
    let rendered = c.sources.render(&c.diagnostics);
    assert!(rendered.contains("@invariant"), "{rendered}");
    assert!(rendered.contains("do not return a value"), "{rendered}");
    assert!(rendered.contains("fails"), "{rendered}");
    assert!(rendered.contains("cannot be called"), "{rendered}");
    assert!(rendered.contains("cannot have versions"), "{rendered}");
}

#[test]
fn test_loop_single_and_tuple_generation() {
    let src = r#"
class Case:
    hours: Number
    want: Money

CASES = [
    Case(hours=40, want=$800),
    Case(hours=45, want=$950),
]

@in_force(until=date(2025, 1, 1))
def rate() -> Money:
    return $20

@in_force(since=date(2025, 1, 1))
def rate() -> Money:
    return $25

def weekly_pay(hours: Number) -> Money:
    r = rate()
    rule "straight" if hours <= 40:
        return hours * r
    rule "overtime" if hours > 40:
        return 40 * r + (hours - 40) * r * 1.5

def opt_or_zero(x: Optional[Int]) -> Int:
    match x:
        case None:
            return 0
        case v:
            return v

def flaky(n: Int) -> Int:
    rule "a" if n > 0: return 1
    rule "b" if n > 0: return 2

for c in CASES:
    test "const table" at date(2024, 6, 1):
        assert weekly_pay(c.hours) == c.want

for n in [42]:
    test "singleton":
        assert n == 42

for d, hours, want in [
    (date(2024, 12, 31), 40, $800),
    (date(2025, 1, 1), 40.5, $1_018.75),
]:
    test "dated pay" at d:
        assert weekly_pay(hours) == want
    test "positive pay" at d:
        assert weekly_pay(hours) > $0

for x, want in [(None, 0), (5, 5)]:
    test "optional tuple":
        assert opt_or_zero(x) == want

for n, kind in [(0, "gap"), (1, "conflict")]:
    test "fails kind":
        assert fails(flaky(n), kind)
"#;
    let c = compile_sources(&[("gen", src)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let names: Vec<&str> = c.program.tests.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "const table [0]",
            "const table [1]",
            "singleton [0]",
            "dated pay [0]",
            "positive pay [0]",
            "dated pay [1]",
            "positive pay [1]",
            "optional tuple [0]",
            "optional tuple [1]",
            "fails kind [0]",
            "fails kind [1]",
        ]
    );
    for t in &c.program.tests {
        eval::run_test(&c.program, t).unwrap_or_else(|e| panic!("test {:?} failed: {}", t.name, c.sources.render(std::slice::from_ref(e.diagnostic()))));
    }

    // AST dump shows for loop clearly.
    let mut sm = stone::diag::SourceMap::default();
    let fid = sm.add("gen.stone", src);
    let (module, pdiags) = stone::parser::parse(src, fid);
    assert!(pdiags.is_empty());
    let ast_dump = stone::parser::dump(&module);
    assert!(ast_dump.contains("for c in CASES"), "{ast_dump}");
    assert!(ast_dump.contains("for d, hours, want in [("), "{ast_dump}");
}

#[test]
fn test_loop_errors_duplicates_arity_empty_nesting_timeless_and_limit() {
    let empty_and_arity = r#"
EMPTY: list[Int] = []
NUMS = [1, 2]

for x in []:
    test "empty inline":
        assert True

for x in EMPTY:
    test "empty const":
        assert True

for a, b in []:
    test "empty tuples":
        assert True

for a, b in NUMS:
    test "not inline tuples":
        assert a == b

for a, b in [(1, 2), ("oops", 3)]:
    test "wrong column type":
        assert True

for a, b in [(1, 2), (3,)]:
    test "arity mismatch":
        assert a == b
"#;
    let c = compile_sources(&[("err1", empty_and_arity)]);
    assert!(c.has_errors());
    let r = c.sources.render(&c.diagnostics);
    assert!(r.contains("cannot be empty"), "{r}");
    assert!(r.contains("inline list of tuples"), "{r}");
    assert!(r.contains("values for loop variable `a` have different types"), "{r}");
    assert!(r.contains("row 1 has 1 value, but `for` has 2 variables"), "{r}");

    let dup_typeck = r#"
test "clash [0]":
    assert True

for x in [1, 2]:
    test "clash":
        assert x > 0

for x in [1, 2]:
    test "same":
        assert x > 0
    test "same":
        assert x > 0

for x in [1, 2]:
    test "cross":
        assert x > 0

for x in [3, 4]:
    test "cross":
        assert x > 0

for x, x in [(1, 2)]:
    test "dup var":
        assert x == 1

for x in [1]:
    test "rebind":
        x = 2
        assert x == 2
"#;
    let c = compile_sources(&[("err_dup", dup_typeck)]);
    assert!(c.has_errors());
    let r = c.sources.render(&c.diagnostics);
    assert!(r.contains("test \"clash [0]\" is defined twice"), "{r}");
    assert!(r.contains("test \"same\" is defined twice in this loop"), "{r}");
    assert!(r.contains("test \"cross [0]\" is defined twice"), "{r}");
    assert!(r.contains("loop variable `x` is defined twice"), "{r}");
    assert!(r.contains("`x` is already bound"), "{r}");

    let bad_loop_syntax = r#"
for x in [1]:
    for y in [2]:
        test "nested":
            assert x + y == 3

for x in [1]:
    test prop(n: Int):
        assert n == n

for x in ["a", "b"]:
    test x:
        assert True

for a, b in [(1, 2), 3]:
    test "non tuple":
        assert a == b
"#;
    let c = compile_sources(&[("err_syn", bad_loop_syntax)]);
    assert!(c.has_errors());
    let r = c.sources.render(&c.diagnostics);
    assert!(r.contains("nested `for` loops are not supported"), "{r}");
    assert!(r.contains("quoted concrete"), "{r}");
    assert!(r.contains("must be quoted strings"), "{r}");
    assert!(r.contains("must be a tuple"), "{r}");

    let timeless_header = r#"
@in_force(since=date(2025, 1, 1))
def dated() -> Int:
    return 1

class DatedRec:
    x: Int
    assume today() >= date(2025, 1, 1)

for d in [today()]:
    test "today in header":
        assert True

for x in [dated()]:
    test "dated in header":
        assert x == 1

for r in [DatedRec(x=1)]:
    test "dated rec in header":
        assert r.x == 1
"#;
    let c = compile_sources(&[("err_time", timeless_header)]);
    assert!(c.has_errors());
    let r = c.sources.render(&c.diagnostics);
    assert!(r.contains("today()"), "{r}");
    assert!(r.contains("date of application"), "{r}");

    let no_general_tuples = r#"
X = (1, 2)
"#;
    let c = compile_sources(&[("err_tup", no_general_tuples)]);
    assert!(c.has_errors());
    let r = c.sources.render(&c.diagnostics);
    assert!(r.contains("tuples are not supported"), "{r}");

    // Limit: 1024 generated cases per module allowed, 1025 rejected.
    let ok_1024 = r#"
for x in range(0, 1024):
    test "ok":
        assert x >= 0
"#;
    let c = compile_sources(&[("ok1024", ok_1024)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    assert_eq!(c.program.tests.len(), 1024);

    let over_1024 = r#"
for x in range(0, 1025):
    test "too many":
        assert x >= 0
"#;
    let c = compile_sources(&[("over1024", over_1024)]);
    assert!(c.has_errors());
    let r = c.sources.render(&c.diagnostics);
    assert!(r.contains("1024"), "{r}");

    let over_across_two = r#"
for x in range(0, 600):
    test "first":
        assert x >= 0

for x in range(0, 425):
    test "second":
        assert x >= 0
"#;
    let c = compile_sources(&[("over2", over_across_two)]);
    assert!(c.has_errors());
    let r = c.sources.render(&c.diagnostics);
    assert!(r.contains("1024"), "{r}");
}

#[test]
fn generated_bindings_keep_their_scope_and_optional_type() {
    for source in [
        r#"for n in [must(j, "pay") for i, j in enumerate([2])]:
    test "norm":
        saved = 99
        assert n == must(2, "pay")
        assert saved == 99
"#,
        r#"for x in [None, 42]:
    test "optional":
        if x is not None:
            assert x + 1 == 43
"#,
        r#"for x, expected in [(None, 0), (42, 43)]:
    test "reverse":
        if None != x:
            assert x + 1 == expected
"#,
    ] {
        let c = compile_sources(&[("rows", source)]);
        assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
        for test in &c.program.tests {
            eval::run_test(&c.program, test).unwrap();
        }
    }
}

#[test]
fn removed_explore_syntax_rejected_and_identifier_preserved() {
    for (name, src, expected) in [
        ("typed", "explore bounds(x: Int) -> Int:\n    return x\n", "expected `from`, `class`, `def`, `test`, `for`, `assert`, a decorator or `NAME = value`, found `explore`"),
        ("inferred", "explore bounds(x: Int):\n    return x\n", "expected `from`, `class`, `def`, `test`, `for`, `assert`, a decorator or `NAME = value`, found `explore`"),
        ("decorated", "@in_force(since=date(2025, 1, 1))\nexplore bounds(x: Int) -> Int:\n    return x\n", "expected `def`, `test` or a constant after the decorators, found `explore`"),
        ("test_explore", "test explore bounds(x: Int):\n    assert x == x\n", "expected `(`, found `bounds`"),
    ] {
        let c = compile_sources(&[(name, src)]);
        assert!(c.has_errors(), "{name} should fail to parse");
        let r = c.sources.render(&c.diagnostics);
        assert!(r.contains("[syntax]"), "{name}: {r}");
        assert!(r.contains(expected), "{name}: {r}");
        assert!(!r.contains("write standalone `explore"), "{name}: {r}");
    }

    let ident_fn = r#"
def explore(x: Int) -> Int:
    return x + 1

test "call def explore":
    assert explore(2) == 3
"#;
    let c = compile_sources(&[("ident2", ident_fn)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    eval::run_test(&c.program, &c.program.tests[0]).unwrap();
}
