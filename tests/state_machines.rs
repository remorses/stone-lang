//! Tests for state machines (`@invariant`), induction, bounded traces (BMC),
//! norm lifecycle & deadline properties, and `stone run --replay`.

use insta::assert_snapshot;
use std::process::Command;
use stone::{analysis, eval, value};

fn check(src: &str, depth: Option<u32>) -> (String, String) {
    let compiled = stone::compile_sources(&[("m", src)]);
    assert!(
        !compiled.has_errors(),
        "unexpected compile errors:\n{}",
        compiled.sources.render(&compiled.diagnostics)
    );
    let opts = analysis::Options { depth, ..analysis::Options::default() };
    let res = analysis::analyze(&compiled.program, &opts);
    let rendered = compiled.sources.render(&res.diagnostics);
    let findings = analysis::render_findings(&res.findings);
    (findings, rendered)
}

#[test]
fn induction_proved_and_strengthening_hint() {
    let src = r#"
class S:
    armed: Bool
    fired: Int
    assume fired >= 0

class E(Enum):
    ARM
    FIRE

def init() -> S:
    return S(armed=False, fired=0)

def step(s: S, ev: E) -> S:
    rule "arm" if ev == ARM and not s.armed and s.fired == 0:
        return replace(s, armed=True)
    rule "fire" if ev == FIRE and s.armed:
        return S(armed=False, fired=s.fired + 1)
    rule "noop" else:
        return s

@invariant
def weak_once(s: S):
    assert s.fired <= 1, "fired at most once"

@invariant(init=init, step=step)
def strong_once(s: S):
    assert s.fired <= 1, "fired at most once"
    assert not (s.armed and s.fired > 0)
"#;
    let (findings, diags) = check(src, None);
    let inv_findings: String = findings.lines().filter(|l| l.starts_with("state-invariant")).collect::<Vec<_>>().join("\n");
    assert_snapshot!(inv_findings, @"
    state-invariant m.weak_once induction: failed: s = S(armed=True, fired=1), ev = FIRE, next = S(armed=False, fired=2)
    state-invariant m.strong_once induction: proved
    ");
    assert_snapshot!(diags, @r#"
    [invariant-failed] Error: invariant `weak_once` is not preserved by a step
        ╭─[ m.stone:24:5 ]
        │
     24 │     assert s.fired <= 1, "fired at most once"
        │     ────────────────────┬────────────────────  
        │                         ╰────────────────────── this assert fails
        │ 
        │ Note 1: message: fired at most once
        │ 
        │ Note 2: witness: s = S(armed=True, fired=1), ev = FIRE, next = S(armed=False, fired=2)
        │ 
        │ Note 3: the invariant is not inductive; this state may be unreachable — strengthen the invariant or check bounded traces with `--depth k` or `depth=k`
    ────╯
    "#);
}

#[test]
fn induction_fails_at_init() {
    let src = r#"
class S:
    x: Int

class E(Enum):
    INC

def init() -> S:
    return S(x=-1)

def step(s: S, ev: E) -> S:
    return S(x=s.x + 1)

@invariant
def non_negative(s: S):
    assert s.x >= 0, "x must stay non-negative"
"#;
    let (findings, diags) = check(src, None);
    let inv_findings: String = findings.lines().filter(|l| l.starts_with("state-invariant")).collect::<Vec<_>>().join("\n");
    assert_snapshot!(inv_findings, @"state-invariant m.non_negative induction: failed:   0. init -> S(x=-1)");
    assert_snapshot!(diags, @r#"
    [invariant-failed] Error: invariant `non_negative` fails at init
        ╭─[ m.stone:16:5 ]
        │
     16 │     assert s.x >= 0, "x must stay non-negative"
        │     ─────────────────────┬─────────────────────  
        │                          ╰─────────────────────── this assert fails
        │ 
        │ Note 1: message: x must stay non-negative
        │ 
        │ Note 2: trace:
        │           0. init -> S(x=-1)
    ────╯
    "#);
}

#[test]
fn bounded_trace_finds_shortest_and_cli_depth_distinguishes_bug_from_weak_invariant() {
    let src = r#"
class S:
    count: Int
    armed: Bool

class E(Enum):
    STEP
    BOOM

def init() -> S:
    return S(count=0, armed=False)

def step(s: S, ev: E) -> S:
    rule "inc" if ev == STEP:
        return replace(s, count=s.count + 1)
    rule "boom" if ev == BOOM and s.count >= 2:
        return replace(s, armed=True)
    rule "noop" else:
        return s

@invariant(init=init, step=step, depth=5)
def never_armed(s: S):
    assert not s.armed, "boom triggered"

@invariant(init=init, step=step, depth=2)
def never_armed_within_2(s: S):
    assert not s.armed

@invariant
def never_armed_inductive(s: S):
    assert not s.armed, "boom triggered"
"#;
    // Without `--depth`, `never_armed` finds shortest trace (3 steps, not 5),
    // `never_armed_within_2` is proved for depth <= 2, and `never_armed_inductive` fails induction.
    let (findings, diags) = check(src, None);
    let inv_findings: String = findings.lines().filter(|l| l.starts_with("state-invariant")).collect::<Vec<_>>().join("\n");
    assert_snapshot!(inv_findings, @"
    state-invariant m.never_armed bounded (depth 5): failed:   0. init -> S(count=0, armed=False)
    state-invariant m.never_armed_within_2 bounded (depth 2): proved
    state-invariant m.never_armed_inductive induction: failed: s = S(count=2, armed=False), ev = BOOM, next = S(count=2, armed=True)
    ");
    assert_snapshot!(diags, @r#"
    [invariant-failed] Error: invariant `never_armed` fails after 3 steps
        ╭─[ m.stone:23:5 ]
        │
     23 │     assert not s.armed, "boom triggered"
        │     ──────────────────┬─────────────────  
        │                       ╰─────────────────── this assert fails
        │ 
        │ Note 1: message: boom triggered
        │ 
        │ Note 2: trace:
        │           0. init -> S(count=0, armed=False)
        │           1. ev = STEP -> S(count=1, armed=False)
        │           2. ev = STEP -> S(count=2, armed=False)
        │           3. ev = BOOM -> S(count=2, armed=True)
    ────╯
    [invariant-failed] Error: invariant `never_armed_inductive` is not preserved by a step
        ╭─[ m.stone:31:5 ]
        │
     31 │     assert not s.armed, "boom triggered"
        │     ──────────────────┬─────────────────  
        │                       ╰─────────────────── this assert fails
        │ 
        │ Note 1: message: boom triggered
        │ 
        │ Note 2: witness: s = S(count=2, armed=False), ev = BOOM, next = S(count=2, armed=True)
        │ 
        │ Note 3: the invariant is not inductive; this state may be unreachable — strengthen the invariant or check bounded traces with `--depth k` or `depth=k`
    ────╯
    "#);

    // With `--depth 4`, `never_armed_inductive` also finds the 3-step trace instead of a weak-invariant hint.
    let (_, diags_d4) = check(src, Some(4));
    assert!(diags_d4.contains("invariant `never_armed_inductive` fails after 3 steps"), "{diags_d4}");
}

#[test]
fn induction_with_depth_reports_no_bounded_counterexample_when_invariant_is_weak() {
    let src = r#"
class S:
    locked: Bool
    count: Int
    assume count >= 0

class E(Enum):
    INC

def init() -> S:
    return S(locked=True, count=0)

def step(s: S, ev: E) -> S:
    if not s.locked:
        return replace(s, count=s.count + 1)
    return s

@invariant
def count_is_zero(s: S):
    assert s.count == 0
"#;
    let (_, diags) = check(src, Some(3));
    assert_snapshot!(diags, @"
    [invariant-failed] Error: invariant `count_is_zero` is not preserved by a step
        ╭─[ m.stone:20:5 ]
        │
     20 │     assert s.count == 0
        │     ─────────┬─────────  
        │              ╰─────────── this assert fails
        │ 
        │ Note 1: witness: s = S(locked=False, count=0), ev = INC, next = S(locked=False, count=1)
        │ 
        │ Note 2: the invariant is not inductive (no counterexample trace within 3 steps from init); this state may be unreachable — strengthen the invariant
    ────╯
    ");
}

#[test]
fn norm_lifecycle_and_deadline_properties_eval_and_smt() {
    let src = r#"
class EventKind(Enum):
    PAY
    TICK

class Event:
    kind: EventKind
    on: Date

class Contract:
    due: Date
    assume date(2000, 1, 1) <= due <= date(2100, 1, 1)

class State:
    now: Date
    duty: Norm

def init(c: Contract) -> State:
    return State(now=c.due - 10, duty=must("Tenant", "pay rent", by=c.due, else_=$100))

def step_buggy(c: Contract, s: State, ev: Event) -> State:
    assume ev.on >= s.now
    rule "pay" if ev.kind == PAY and is_pending(s.duty) and ev.on <= c.due:
        return replace(s, now=ev.on, duty=fulfill(s.duty))
    rule "tick" else:
        # Bug: forgets to breach `s.duty` when `ev.on > c.due`.
        return replace(s, now=ev.on)

def step_fixed(c: Contract, s: State, ev: Event) -> State:
    assume ev.on >= s.now
    rule "pay" if ev.kind == PAY and is_pending(s.duty) and ev.on <= c.due:
        return replace(s, now=ev.on, duty=fulfill(s.duty))
    rule "late" if is_pending(s.duty) and ev.on > c.due:
        return replace(s, now=ev.on, duty=breach(s.duty))
    rule "other" else:
        return replace(s, now=ev.on)

def inspect_norm(c: Contract, paid: Bool, excused: Bool) -> Bool:
    n = must("Tenant", "pay rent", by=c.due, else_=$100)
    n2 = fulfill(n) if paid else (excuse(n) if excused else n)
    has_by = n2.by is not None and n2.by == c.due
    return has_by and n2.action == "pay rent" and n2.kind == "must" and (is_fulfilled(n2) if paid else (is_excused(n2) if excused else is_pending(n2)))

@invariant(init=init, step=step_buggy, depth=2)
def buggy_deadlines(c: Contract, s: State):
    assert not is_overdue(s.duty, s.now), "duty left pending past its deadline"

@invariant(init=init, step=step_fixed)
def fixed_deadlines(c: Contract, s: State):
    assert s.duty.by is not None and s.duty.by == c.due
    assert not is_overdue(s.duty, s.now), "duty left pending past its deadline"

@check
def inspect_norm_always_true(c: Contract, paid: Bool, excused: Bool):
    assert inspect_norm(c, paid, excused)
"#;
    let compiled = stone::compile_sources(&[("m", src)]);
    assert!(!compiled.has_errors(), "{}", compiled.sources.render(&compiled.diagnostics));

    // Concrete eval matches symbolic semantics.
    let p = &compiled.program;
    let due = value::days_from_civil(2026, 5, 10);
    let contract = value::Value::Record(stone::ir::RecordId(1), vec![value::Value::Date(due)]);
    let inspect = p.find_func("m.inspect_norm").unwrap();
    for (paid, excused) in [(false, false), (true, false), (false, true)] {
        let (v, _) = eval::call(p, inspect, vec![contract.clone(), value::Value::Bool(paid), value::Value::Bool(excused)]).unwrap();
        assert_eq!(v, value::Value::Bool(true));
    }

    // Concrete replay on `step_fixed` shows norm status transitions in JSON.
    let init_id = p.find_func("m.init").unwrap();
    let fixed_id = p.find_func("m.step_fixed").unwrap();
    let late_ev = value::Value::Record(
        stone::ir::RecordId(0),
        vec![value::Value::Enum(stone::ir::EnumId(0), 1), value::Value::Date(value::days_from_civil(2026, 5, 12))],
    );
    let (final_s, steps) = eval::replay(p, init_id, fixed_id, vec![contract], vec![late_ev]).unwrap();
    assert_snapshot!(
        serde_json::to_string_pretty(&value::to_json(p, &p.func(init_id).ret, &final_s)).unwrap(),
        @r#"
    {
      "duty": {
        "action": "pay rent",
        "by": "2026-05-10",
        "else": "100",
        "kind": "must",
        "status": "breached",
        "who": "Tenant"
      },
      "now": "2026-05-12"
    }
    "#
    );
    assert_snapshot!(eval::render_replay_trace(p, init_id, fixed_id, &steps), @r#"
    0. init -> State(now=2026-04-30, duty=must("Tenant", "pay rent", by=2026-05-10, else_=$100))
    1. ev = Event(kind=EventKind.TICK, on=2026-05-12) -> State(now=2026-05-12, duty=must("Tenant", "pay rent", by=2026-05-10, else_=$100) [breached])
      m.step_fixed(c=Contract(due=2026-05-10), s=State(now=2026-04-30, duty=must("Tenant", "pay rent", by=2026-05-10, else_=100)), ev=Event(kind=EventKind.TICK, on=2026-05-12)) = State(now=2026-05-12, duty=must("Tenant", "pay rent", by=2026-05-10, else_=100) [breached])
        applicable: "late"
        by "late"
    "#);

    // Symbolic check: `buggy_deadlines` finds a 1-step trace, `fixed_deadlines` & `inspect_norm_always_true` are proved.
    let (findings, _) = check(src, None);
    let summary: String = findings
        .lines()
        .filter(|l| l.starts_with("state-invariant") || l.starts_with("check "))
        .collect::<Vec<_>>()
        .join("\n");
    assert_snapshot!(summary, @"
    check m.inspect_norm_always_true check: proved
    state-invariant m.buggy_deadlines bounded (depth 2): failed: c = Contract(due=2000-01-01)
    state-invariant m.fixed_deadlines induction: proved
    ");
}

#[test]
fn context_assumes_guard_init_and_step() {
    let src = r#"
class Config:
    divisor: Int

class S:
    value: Number

class E(Enum):
    DIV

def init(cfg: Config) -> S:
    assume cfg.divisor > 0
    return S(value=100 / cfg.divisor)

def step(cfg: Config, s: S, ev: E) -> S:
    assume s.value >= 0
    return S(value=s.value + 10 / cfg.divisor)

@invariant(init=init, step=step)
def stays_non_negative(cfg: Config, s: S):
    assume cfg.divisor > 0
    assert s.value >= 0
"#;
    let (findings, _) = check(src, None);
    let inv: String = findings.lines().filter(|l| l.starts_with("state-invariant")).collect::<Vec<_>>().join("\n");
    assert_snapshot!(inv, @"state-invariant m.stays_non_negative induction: proved");
}

#[test]
fn invariant_type_errors() {
    let src = r#"
class S:
    x: Int

class E(Enum):
    A

def init(n: Int) -> S:
    return S(x=n)

def bad_step(s: S, ev: E) -> S:
    return s

def good_step(n: Int, s: S, ev: E) -> S:
    return s

@invariant(init=init, step=bad_step)
def mismatched_step(n: Int, s: S):
    assert s.x >= 0

@invariant(init=init, step=good_step)
def mismatched_inv(s: S):
    assert s.x >= 0

@invariant(init=init, step=good_step, depth=99)
def too_deep(n: Int, s: S):
    assert s.x >= 0

@invariant(init=init, step=good_step)
def returns_value(n: Int, s: S) -> Bool:
    return True

@check
@invariant(init=init, step=good_step)
def both_decorators(n: Int, s: S):
    assert True

@invariant(init=init, step=good_step)
def good_inv(n: Int, s: S):
    assert s.x >= 0

def caller(n: Int, s: S) -> Bool:
    x = good_inv(n, s)
    return True
"#;
    let compiled = stone::compile_sources(&[("m", src)]);
    let errs: Vec<_> = compiled.diagnostics.iter().filter(|d| d.is_error()).map(|d| format!("[{}] {}", d.code, d.message)).collect();
    assert_snapshot!(errs.join("\n"), @"
    [type] a function cannot be both `@check` and `@invariant`
    [type] `@invariant` functions do not return a value; remove `-> ...`
    [invariant] `step` function `bad_step` must have signature `(Int, S, Event) -> S` to match `init` function `init`
    [invariant] invariant `mismatched_inv` must take parameters `(Int, S)` to match `init` function `init`
    [invariant] `depth=99` exceeds the maximum bounded trace depth of 32
    [return] `@check` functions do not return a value
    [type] `good_inv` is a `@invariant` function and cannot be called
    ");
}

#[test]
fn cli_replay_and_depth_flag() {
    let bin = env!("CARGO_BIN_EXE_stone");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");

    // 1. `stone run --replay --trace` on `examples/systems/notifications/fixed.stone`
    let out = Command::new(bin)
        .args([
            "run",
            "examples/systems/notifications/fixed.stone",
            "step",
            "--replay",
            "--input",
            "examples/systems/notifications/crash_retry.json",
            "--root",
            root.to_str().unwrap(),
            "--trace",
        ])
        .output()
        .expect("run stone --replay");
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stdout.contains("\"deliveries\": 1"), "{stdout}");
    assert!(stderr.contains("0. init ->"), "{stderr}");
    assert!(stderr.contains("5. ev = Event(worker=Worker.W2, action=Action.SEND)"), "{stderr}");

    // 2. `stone check --depth 5` on `buggy.stone` finds the 5-step trace and exits 1.
    let out = Command::new(bin)
        .args([
            "check",
            "examples/systems/notifications/buggy.stone",
            "--root",
            root.to_str().unwrap(),
            "--depth",
            "5",
        ])
        .output()
        .expect("run stone check --depth");
    assert!(!out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("fails after 5 steps"), "{stdout}");
    assert!(stdout.contains("deliveries=2"), "{stdout}");
}
