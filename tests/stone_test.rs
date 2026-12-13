//! `test` blocks, `fails(...)`, and the `stone test` CLI. Also runs every `test` block
//! under `examples/` and `laws/*`.

use std::path::{Path, PathBuf};
use std::process::Command;
use stone::analysis::{Options, analyze};
use stone::{compile_files, compile_sources, eval, law_files};

fn roots() -> Vec<PathBuf> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut roots = vec![base.join("examples")];
    if let Ok(entries) = std::fs::read_dir(base.join("laws")) {
        let mut packs: Vec<_> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        packs.sort();
        roots.extend(packs);
    }
    roots
}

/// Runs every `test` block in `examples/` and every pack under `laws/`.
#[test]
fn example_stone_tests() {
    let mut failures = Vec::new();
    let mut total = 0usize;
    for root in roots() {
        let files = law_files(&root);
        let compiled = compile_files(&root, &files);
        if compiled.has_errors() {
            failures.push(format!("{}:\n{}", root.display(), compiled.sources.render(&compiled.diagnostics)));
            continue;
        }
        for t in &compiled.program.tests {
            total += 1;
            if let Err(e) = eval::run_test(&compiled.program, t) {
                failures.push(format!("FAIL {} {:?}:\n{}", t.module, t.name, compiled.sources.render(std::slice::from_ref(e.diagnostic()))));
            }
        }
    }
    assert!(total > 0, "expected at least one Stone test in examples/ or laws/");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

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
    insta::assert_snapshot!(rendered.join("\n"), @r###"
    === wrong cap ===
    [assert] Error: assertion failed: AB 1482 cap mismatch
       ╭─[ law.stone:9:5 ]
       │
     9 │     assert cap() == $3_080, "AB 1482 cap mismatch"
       │ 
       │ Note: left: $3,024, right: $3,080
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
    "###);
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
    assert!(stdout.contains("left: 6, right: 7"), "{stdout}");
    assert!(stdout.contains("1 passed, 1 failed"), "{stdout}");

    // Filtered to passing case -> exit 0
    let out = Command::new(bin).args(["test", "--root"]).arg(&dir).args(["--filter", "passing"]).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("PASS demo \"passing case\""), "{stdout}");
    assert!(stdout.contains("1 passed, 0 failed"), "{stdout}");
}
