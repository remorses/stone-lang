//! Pythonic list builtins (eval and smt): `sorted` (with `key=` and `reverse=`),
//! `min`/`max` with `key=`, `next` with and without default, `zip`, `enumerate`, `reduce`,
//! and restricted `lambda` arguments.

use serde_json::json;
use stone::analysis::{Options, analyze, render_findings};
use stone::{compile_sources, eval, value};

fn run(src: &str, func: &str, input: serde_json::Value) -> String {
    let c = compile_sources(&[("law", src)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let fid = c.program.find_func(func).unwrap_or_else(|| panic!("no function {func}"));
    let args = value::args_from_json(&c.program, fid, &input).expect("facts");
    match eval::call(&c.program, fid, args) {
        Ok((v, _)) => value::to_json(&c.program, &c.program.func(fid).ret, &v).to_string(),
        Err(e) => c.sources.render(std::slice::from_ref(e.diagnostic())),
    }
}

fn check(src: &str) -> String {
    let c = compile_sources(&[("law", src)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let a = analyze(&c.program, &Options::default());
    format!("{}\n{}", render_findings(&a.findings), c.sources.render(&a.diagnostics))
}

fn errors(src: &str) -> String {
    let c = compile_sources(&[("law", src)]);
    assert!(c.has_errors(), "expected errors");
    c.sources.render(&c.diagnostics)
}

#[test]
fn sorted_eval_and_smt() {
    let src = r#"
class Event:
    label: Text
    day: Date
    amount: Money

FIXED = [5, 1, 4, 2, 3]

def sort_ints(xs: list[Int]) -> list[Int]:
    return sorted(xs)

def sort_events(es: list[Event], desc: Bool) -> list[Text]:
    return [e.label for e in sorted(es, key=lambda e: e.day, reverse=desc)]

@check
def concrete_five():
    ys = sorted(FIXED)
    assert len(ys) == 5 and ys[0] == 1 and ys[4] == 5
    zs = sorted(FIXED, reverse=True)
    assert zs[0] == 5 and zs[4] == 1

@check
def symbolic_sorted_is_ordered(xs: list[Int]):
    assume len(xs) <= 3
    ys = sorted(xs)
    assert len(ys) == len(xs)
    if len(ys) >= 2:
        assert ys[0] <= ys[1]
    if len(ys) == 3:
        assert ys[1] <= ys[2]
    assert sum(y for y in ys) == sum(x for x in xs)

@check
def stable_ties(a: Text, b: Text):
    es = [Event(label=a, day=date(2025, 1, 1), amount=$10), Event(label=b, day=date(2025, 1, 1), amount=$20)]
    asc = sorted(es, key=lambda e: e.day)
    desc = sorted(es, key=lambda e: e.day, reverse=True)
    assert asc[0].label == a and asc[1].label == b
    assert desc[0].label == a and desc[1].label == b
"#;
    assert_eq!(run(src, "sort_ints", json!({ "xs": [3, 1, 2] })), "[1,2,3]");
    let evs = json!({
        "es": [
            { "label": "late", "day": "2025-03-01", "amount": 10 },
            { "label": "first", "day": "2025-01-01", "amount": 20 },
            { "label": "tie", "day": "2025-01-01", "amount": 30 },
        ],
        "desc": false
    });
    assert_eq!(run(src, "sort_events", evs.clone()), r#"["first","tie","late"]"#);
    let mut evs_desc = evs;
    evs_desc["desc"] = json!(true);
    // Python stability on reverse=True keeps "first" before "tie"!
    assert_eq!(run(src, "sort_events", evs_desc), r#"["late","first","tie"]"#);

    let out = check(src);
    assert!(out.contains("check law.concrete_five check: proved"), "{out}");
    assert!(out.contains("check law.symbolic_sorted_is_ordered check: proved"), "{out}");
    assert!(out.contains("check law.stable_ties check: proved"), "{out}");
}

#[test]
fn sorted_large_symbolic_list_reports_unknown() {
    let src = r#"
@check
def big_symbolic(a: Int, b: Int, c: Int, d: Int, e: Int):
    ys = sorted([a, b, c, d, e])
    assert ys[0] <= ys[4]
"#;
    let out = check(src);
    assert!(out.contains("check law.big_symbolic check: unknown: a witness may need sorting a symbolic list longer than 4 items"), "{out}");
}

#[test]
fn arg_min_and_arg_max_eval_and_smt() {
    let src = r#"
class Bid:
    vendor: Text
    price: Money

def cheapest(bids: list[Bid]) -> Bid:
    return min(bids, key=lambda b: b.price)

def highest(bids: list[Bid]) -> Bid:
    return max(bids, key=lambda b: b.price)

def smallest_int(xs: list[Int]) -> Int:
    return min(xs)

@check
def cheapest_is_lowest(bids: list[Bid]):
    assume 1 <= len(bids) <= 3
    winner = cheapest(bids)
    assert all(winner.price <= b.price for b in bids)

@check
def tie_picks_first(a: Text, b: Text):
    bids = [Bid(vendor=a, price=$100), Bid(vendor=b, price=$100)]
    assert cheapest(bids).vendor == a
    assert highest(bids).vendor == a
"#;
    let bids = json!({
        "bids": [
            { "vendor": "A", "price": 200 },
            { "vendor": "B", "price": 100 },
            { "vendor": "C", "price": 100 },
        ]
    });
    assert_eq!(run(src, "cheapest", bids.clone()), r#"{"price":"100","vendor":"B"}"#);
    assert_eq!(run(src, "highest", bids), r#"{"price":"200","vendor":"A"}"#);
    assert_eq!(run(src, "smallest_int", json!({ "xs": [9, 3, 7] })), "3");
    let empty_err = run(src, "cheapest", json!({ "bids": [] }));
    assert!(empty_err.contains("[empty]"), "{empty_err}");

    let out = check(src);
    assert!(out.contains("empty law.cheapest min/max: failed:"), "{out}");
    assert!(out.contains("check law.cheapest_is_lowest check: proved"), "{out}");
    assert!(out.contains("check law.tie_picks_first check: proved"), "{out}");
}

#[test]
fn next_zip_and_enumerate_eval_and_smt() {
    let src = r#"
def first_positive(xs: list[Int]) -> Optional[Int]:
    return next((x for x in xs if x > 0), None)

def first_positive_strict(xs: list[Int]) -> Int:
    return next(x for x in xs if x > 0)

def dot(xs: list[Int], ys: list[Int]) -> Int:
    return sum(x * y for x, y in zip(xs, ys))

def indexed_sum(xs: list[Int]) -> Int:
    return sum(i * x for i, x in enumerate(xs, 1))

def first_mismatch_index(xs: list[Int], ys: list[Int]) -> Int:
    return next((i for i, d in enumerate([a - b for a, b in zip(xs, ys)]) if d != 0), -1)

@check
def zip_truncates(a: Int, b: Int, c: Int):
    assert dot([a, b, c], [2, 3]) == a * 2 + b * 3

@check
def enumerate_and_next_short_circuit(xs: list[Int]):
    assume len(xs) == 2 and xs[0] == 5 and xs[1] == 0
    # Short-circuiting means `1 / x` is never evaluated on `xs[1] == 0`.
    assert next((10 / x for x in xs if x >= 0), 0.0) == 2
    assert indexed_sum([10, 20, 30]) == 140
    assert first_positive(xs) == 5
"#;
    assert_eq!(run(src, "first_positive", json!({ "xs": [-2, 0, 7, 9] })), "7");
    assert_eq!(run(src, "first_positive", json!({ "xs": [-2, 0] })), "null");
    let err = run(src, "first_positive_strict", json!({ "xs": [-1] }));
    assert!(err.contains("[empty]"), "{err}");
    assert_eq!(run(src, "dot", json!({ "xs": [1, 2, 3], "ys": [10, 20] })), "50");
    assert_eq!(run(src, "indexed_sum", json!({ "xs": [10, 20, 30] })), "140");
    assert_eq!(run(src, "first_mismatch_index", json!({ "xs": [1, 2, 3], "ys": [1, 9, 3] })), "1");
    assert_eq!(run(src, "first_mismatch_index", json!({ "xs": [1, 2], "ys": [1, 2, 9] })), "-1");

    let out = check(src);
    assert!(out.contains("empty law.first_positive_strict min/max: failed:"), "{out}");
    assert!(out.contains("check law.zip_truncates check: proved"), "{out}");
    assert!(out.contains("check law.enumerate_and_next_short_circuit check: proved"), "{out}");
}

#[test]
fn reduce_running_balance_over_sorted_events() {
    let src = r#"
class PtoEvent:
    day: Date
    delta: Number

CAP = 160.0

def step(bal: Number, e: PtoEvent) -> Number:
    return min(max(bal + e.delta, 0), CAP)

def pto_balance(events: list[PtoEvent], start: Number) -> Number:
    ordered = sorted(events, key=lambda e: e.day)
    return reduce(lambda acc, e: step(acc, e), ordered, start)

@check
def balance_stays_within_cap(events: list[PtoEvent], start: Number):
    assume 0 <= start <= CAP and len(events) <= 3
    b = pto_balance(events, start)
    assert 0 <= b <= CAP
"#;
    let events = json!({
        "events": [
            { "day": "2025-03-01", "delta": -40 },
            { "day": "2025-01-01", "delta": 100 },
            { "day": "2025-02-01", "delta": 100 },
        ],
        "start": 0
    });
    // Sorted order: +100 -> 100, +100 -> capped at 160, -40 -> 120.
    assert_eq!(run(src, "pto_balance", events), "\"120\"");

    let out = check(src);
    assert!(out.contains("check law.balance_stays_within_cap check: proved"), "{out}");
}

#[test]
fn list_builtin_type_errors() {
    let src = r#"
def bad(xs: list[Int], ys: list[Text]) -> Int:
    f = lambda x: x + 1
    z = zip(xs, ys)
    e = enumerate(xs)
    a = sorted(ys)
    b = min(xs, key=lambda x, y: x)
    c = reduce(lambda acc: acc, xs, 0)
    d = [x for x, y in xs]
    g = [x for x in zip(xs, ys)]
    h = next((x for x in xs), "bad")
    return 0
"#;
    insta::assert_snapshot!(errors(src), @r###"
    [type] Error: a `lambda` can only be passed to `sorted`, `min`, `max` or `reduce`
       ╭─[ law.stone:3:9 ]
       │
     3 │     f = lambda x: x + 1
    ───╯
    [type] Error: `zip` can only be used in a `for` generator or comprehension: `for x, y in zip(xs, ys)`
       ╭─[ law.stone:4:9 ]
       │
     4 │     z = zip(xs, ys)
    ───╯
    [type] Error: `enumerate` can only be used in a `for` generator or comprehension: `for i, x in enumerate(xs)`
       ╭─[ law.stone:5:9 ]
       │
     5 │     e = enumerate(xs)
    ───╯
    [type] Error: `sorted` needs numeric or `Date` items (or pass `key=lambda x: ...`), found `Text`
       ╭─[ law.stone:6:16 ]
       │
     6 │     a = sorted(ys)
    ───╯
    [type] Error: `key=` of `min` takes one parameter, like `lambda x: x.date`
       ╭─[ law.stone:7:21 ]
       │
     7 │     b = min(xs, key=lambda x, y: x)
    ───╯
    [type] Error: `reduce` lambda must take two parameters: `lambda acc, x: expr`
       ╭─[ law.stone:8:16 ]
       │
     8 │     c = reduce(lambda acc: acc, xs, 0)
    ───╯
    [type] Error: multiple loop variables require `zip(...)` or `enumerate(...)`
       ╭─[ law.stone:9:19 ]
       │
     9 │     d = [x for x, y in xs]
    ───╯
    [type] Error: `zip` produces 2 values, but `for` has 1 variable
        ╭─[ law.stone:10:21 ]
        │
     10 │     g = [x for x in zip(xs, ys)]
    ────╯
    [type] Error: the generator and default of `next` have different types
        ╭─[ law.stone:11:9 ]
        │
     11 │     h = next((x for x in xs), "bad")
        │         ──────┬─────────────────┬───  
        │               ╰─────────────────────── `Int`
        │                                 │     
        │                                 ╰───── `Text`
    ────╯
    "###);
}
