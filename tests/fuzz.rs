//! Fuzz, differential, and regression tests for the Stone compiler.
//!
//! Fast deterministic runs execute under `cargo test` (< 2 s).
//! Deeper stress runs are marked `#[ignore]` and run via:
//! `cargo test --test fuzz -- --ignored --nocapture`

use num_bigint::BigInt;
use num_rational::BigRational;
use stone::analysis::{self, Options, Status};
use stone::eval;
use stone::ir::{FuncId, Type};
use stone::value::{self, Value};

/// Deterministic xorshift64* PRNG so any failure reproduces from its seed.
#[derive(Clone)]
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        let span = (hi - lo + 1) as u64;
        lo + (self.next() % span) as i64
    }

    fn chance(&mut self, num: usize, den: usize) -> bool {
        self.below(den) < num
    }

    fn pick<'a, T>(&mut self, slice: &'a [T]) -> &'a T {
        &slice[self.below(slice.len())]
    }
}

fn check_opts() -> Options {
    Options { timeout_ms: 5_000, rlimit: 2_000_000, cache: None, ..Options::default() }
}

fn find_func(program: &stone::ir::Program, name: &str) -> FuncId {
    program
        .funcs
        .iter()
        .enumerate()
        .find(|(_, f)| f.name == name)
        .map(|(i, _)| FuncId(i as u32))
        .unwrap_or_else(|| panic!("function `{name}` not found"))
}

// ---------------------------------------------------------------------------
// 1. Frontend + diagnostic rendering crash fuzzer (never panics)
// ---------------------------------------------------------------------------

const TOKENS: &[&str] = &[
    "def", "f", "g", "x", "y", "a", "b", "c", "r", "s", "(", ")", "[", "]", "{", "}", ":", ",", ".", "=", "->",
    "\n", "    ", "  ", "\t", "\r\n", "rule", "\"r1\"", "\"r2\"", "'q'", "\"\"\"doc\"\"\"", "if", "elif", "else",
    "beats", "prior", "match", "case", "_", "None", "True", "False", "return", "pass", "assert", "assume",
    "test", "at", "fails", "for", "in", "not", "and", "or", "is", "lambda", "class", "Enum", "from", "import",
    "@check", "@explore", "@amends", "@in_force", "@repeals", "@invariant", "@expect",
    "Int", "Number", "Money", "Percent", "Bool", "Text", "Date", "Norm", "list", "dict", "Optional",
    "0", "1", "-1", "42", "999999999999999999999", "1.5", "0.005", "$10", "€10", "€0.05", "$0", "50%", "100%",
    "+", "-", "*", "/", "**", "==", "!=", "<", "<=", ">", ">=",
    "date", "add_months", "months_between", "end_of_month", "today", "year", "month", "day",
    "min", "max", "abs", "round", "floor", "ceil", "len", "sum", "count", "any", "all",
    "sorted", "next", "zip", "enumerate", "reduce", "range", "replace",
    "must", "may", "must_not", "fulfill", "breach", "excuse",
    "# comment", "\\", "\\\n", "€", "é", "😀", "\"unterminated",
];

fn run_pipeline_no_panic(src: &str, seed: u64, case: usize) {
    let compiled = stone::compile_sources(&[("fuzz", src)]);
    for d in &compiled.diagnostics {
        for (span, _) in &d.labels {
            let (s, e) = (span.start as usize, span.end as usize);
            assert!(
                s <= e && e <= src.len() && src.is_char_boundary(s) && src.is_char_boundary(e),
                "invalid diagnostic span {s}..{e} (seed={seed}, case={case})\nsrc:\n{src:?}"
            );
        }
    }
    let _rendered = compiled.sources.render(&compiled.diagnostics);
    if !compiled.has_errors() {
        for (i, f) in compiled.program.funcs.iter().enumerate() {
            if f.params.is_empty() && !f.is_property() && !f.is_amendment {
                if let Err(err) = eval::call(&compiled.program, FuncId(i as u32), vec![]) {
                    let _ = compiled.sources.render(std::slice::from_ref(err.diagnostic()));
                }
            }
        }
        for t in &compiled.program.tests {
            if let Err(err) = eval::run_test(&compiled.program, t) {
                let _ = compiled.sources.render(std::slice::from_ref(err.diagnostic()));
            }
        }
    }
}

fn fuzz_compile_and_render(seed: u64, token_cases: usize, mutation_cases: usize) {
    let mut rng = Rng(seed);
    for case in 0..token_cases {
        let len = 1 + rng.below(45);
        let mut src = String::new();
        for _ in 0..len {
            src.push_str(*rng.pick(TOKENS));
            if rng.chance(1, 2) {
                src.push(' ');
            }
        }
        run_pipeline_no_panic(&src, seed, case);
    }

    let corpus: &[&str] = &[
        include_str!("../examples/it/tuir/art77.stone"),
        include_str!("../examples/it/tuir/art84.stone"),
        include_str!("../examples/us/usc/t26/s164.stone"),
        include_str!("../examples/systems/notifications/buggy.stone"),
    ];
    for case in 0..mutation_cases {
        let base = *rng.pick(corpus);
        let mut chars: Vec<char> = base.chars().collect();
        let edits = 1 + rng.below(6);
        for _ in 0..edits {
            if chars.is_empty() {
                break;
            }
            match rng.below(4) {
                0 => {
                    let a = rng.below(chars.len());
                    let b = (a + 1 + rng.below(20)).min(chars.len());
                    chars.drain(a..b);
                }
                1 => {
                    let at = rng.below(chars.len());
                    let frag: Vec<char> = rng.pick(TOKENS).chars().collect();
                    chars.splice(at..at, frag);
                }
                2 => {
                    let a = rng.below(chars.len());
                    let b = (a + rng.below(15)).min(chars.len());
                    let at = rng.below(chars.len());
                    let piece = chars[a..b].to_vec();
                    chars.splice(at..at, piece);
                }
                _ => {
                    let at = rng.below(chars.len());
                    chars[at] = *rng.pick(&['€', '$', '\n', '\t', ':', '(', ')', '[', ']', '{', '}', '"', '\'', '😀', ' ']);
                }
            }
        }
        let mutated: String = chars.into_iter().collect();
        run_pipeline_no_panic(&mutated, seed, token_cases + case);
    }
}

#[test]
fn fuzz_compile_and_render_never_panics() {
    fuzz_compile_and_render(0x5704_e101, 400, 150);
}

#[test]
#[ignore = "extended crash fuzzing; run with `cargo test --test fuzz -- --ignored --nocapture`"]
fn fuzz_compile_and_render_stress() {
    fuzz_compile_and_render(0x5704_e999, 5_000, 2_000);
}

// ---------------------------------------------------------------------------
// 2. Value / Date / Decimal / JSON round-trip fuzzer
// ---------------------------------------------------------------------------

#[test]
fn fuzz_value_date_and_json_roundtrip() {
    let mut rng = Rng(0xda7e_5e3d);

    let edge_years: &[i64] = &[
        -9999, -400, -100, -4, -1, 0, 1, 4, 100, 400, 1600, 1899, 1900, 1904, 1969, 1970, 1999, 2000, 2024, 2025, 2100,
        2199, 2200, 2400, 9999,
    ];
    for _ in 0..500 {
        let y = if rng.chance(1, 2) { *rng.pick(edge_years) } else { rng.range(-9999, 9999) };
        let m = rng.range(1, 12) as u32;
        let max_d = value::days_in_month(y, m);
        let d = if rng.chance(1, 3) { max_d } else { rng.range(1, max_d as i64) as u32 };
        let days = value::days_from_civil(y, m, d);
        assert_eq!(value::civil_from_days(days), (y, m, d), "date round-trip failed for {y}-{m}-{d}");

        if (0..=9999).contains(&y) {
            let formatted = value::format_date(days);
            assert_eq!(value::parse_date(&formatted), Some(days), "format_date/parse_date failed for {y}-{m}-{d}");
            let bad = format!("{y:04}-{m:02}-{:02}", max_d + 1);
            assert!(value::parse_date(&bad).is_none(), "invalid date accepted by parse_date: {bad}");
        }
    }

    for _ in 0..500 {
        let sign = if rng.chance(1, 2) { "-" } else { "" };
        let int_part = rng.range(0, 100_000);
        let s = if rng.chance(1, 2) {
            let frac = rng.range(0, 9999);
            format!("{sign}{int_part}.{frac:04}")
        } else {
            format!("{sign}{int_part}")
        };
        let r1 = value::parse_decimal(&s).unwrap_or_else(|| panic!("parse_decimal failed on {s}"));
        let formatted = value::format_rational(&r1);
        let r2 = value::parse_decimal(&formatted).unwrap_or_else(|| panic!("re-parse failed on {formatted} (from {s})"));
        assert_eq!(r1, r2, "decimal round-trip mismatch for {s} -> {formatted}");
    }

    let compiled = stone::compile_sources(&[(
        "t",
        r#"
class Rec:
    a: Int
    b: Money
    c: Date
    d: Optional[Percent]
    xs: list[Int]
    m: dict[Int, Money]
    assume a >= 0

def id(r: Rec) -> Rec:
    return r
"#,
    )]);
    assert!(!compiled.has_errors(), "{:?}", compiled.diagnostics);
    let rec_ty = compiled.program.funcs[0].ret.clone();
    let json_samples = [
        "null",
        "true",
        "42",
        "\"hello\"",
        "[]",
        "{}",
        "{\"a\": 1, \"b\": \"10.50\", \"c\": \"2025-02-29\", \"d\": null, \"xs\": [], \"m\": {}}",
        "{\"a\": 1, \"b\": \"10.005\", \"c\": \"2025-02-28\", \"d\": \"50%\", \"xs\": [1], \"m\": {\"1\": \"2\"}}",
        "{\"a\": 1, \"b\": 10, \"c\": \"1899-12-31\", \"d\": null, \"xs\": [], \"m\": {}}",
        "{\"a\": 1, \"b\": 10, \"c\": \"2200-01-01\", \"d\": null, \"xs\": [], \"m\": {}}",
        "{\"a\": -1, \"b\": 10, \"c\": \"2025-01-01\", \"d\": null, \"xs\": [], \"m\": {}}",
        "{\"a\": 1, \"b\": \"NaN\", \"c\": \"2025-01-01\", \"d\": null, \"xs\": [], \"m\": {}}",
        "{\"a\": 1, \"b\": \"1e99999\", \"c\": \"2025-01-01\", \"d\": null, \"xs\": [], \"m\": {}}",
    ];
    for raw in json_samples {
        let j: serde_json::Value = serde_json::from_str(raw).unwrap();
        if let Ok(v) = value::from_json(&compiled.program, &rec_ty, &j) {
            let back = value::to_json(&compiled.program, &rec_ty, &v);
            let _ = value::from_json(&compiled.program, &rec_ty, &back);
        }
    }
}

// ---------------------------------------------------------------------------
// 3. Differential eval.rs vs smt.rs fuzzer
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum ExprFamily {
    ArithAndRounding,
    RulesAndBeats,
    ListsAndAggregates,
    DatesAndMonths,
    RecordsAndInvariants,
    DictsAndOptional,
    NormsAndRules,
    DivisionPowAndShortCircuit,
    DictIterationAndEquality,
    ListBuiltinsBeyondBound,
    VersionsAndAmendments,
}

fn gen_int_atom(rng: &mut Rng, vars: &[&str]) -> String {
    match rng.below(5) {
        0..=2 => (*rng.pick(vars)).to_string(),
        3 => rng.range(-5, 10).to_string(),
        _ => format!("({} {} {})", rng.pick(vars), rng.pick(&["+", "-"]), rng.range(-3, 5)),
    }
}

fn gen_int_expr(rng: &mut Rng, vars: &[&str], depth: usize) -> String {
    if depth == 0 {
        return gen_int_atom(rng, vars);
    }
    match rng.below(8) {
        0 => {
            let a = gen_int_expr(rng, vars, depth - 1);
            let b = gen_int_expr(rng, vars, depth - 1);
            let op = *rng.pick(&["+", "-"]);
            format!("({a} {op} {b})")
        }
        1 => {
            let a = gen_int_expr(rng, vars, depth - 1);
            let k = rng.range(-3, 4);
            format!("({a} * {k})")
        }
        2 => {
            let a = gen_int_expr(rng, vars, depth - 1);
            format!("abs({a})")
        }
        3 => {
            let a = gen_int_expr(rng, vars, depth - 1);
            let b = gen_int_expr(rng, vars, depth - 1);
            format!("{}({a}, {b})", rng.pick(&["min", "max"]))
        }
        4 => {
            let a = gen_int_expr(rng, vars, depth - 1);
            let lo = rng.range(-4, 2);
            let hi = lo + rng.range(0, 6);
            format!("min(max({a}, {lo}), {hi})")
        }
        5 => {
            let c = gen_bool_expr(rng, vars, depth - 1);
            let t = gen_int_expr(rng, vars, depth - 1);
            let e = gen_int_expr(rng, vars, depth - 1);
            format!("({t} if {c} else {e})")
        }
        6 => {
            let a = gen_int_expr(rng, vars, depth - 1);
            let d = *rng.pick(&[2, 3, 4, 5, -2, -4]);
            let f = *rng.pick(&["floor", "ceil"]);
            format!("{f}({a} / {d})")
        }
        _ => gen_int_atom(rng, vars),
    }
}

fn gen_bool_expr(rng: &mut Rng, vars: &[&str], depth: usize) -> String {
    if depth == 0 {
        let a = gen_int_atom(rng, vars);
        let b = gen_int_atom(rng, vars);
        let op = *rng.pick(&["==", "!=", "<", "<=", ">", ">="]);
        return format!("({a} {op} {b})");
    }
    match rng.below(5) {
        0 => {
            let a = gen_int_expr(rng, vars, depth - 1);
            let b = gen_int_expr(rng, vars, depth - 1);
            let op = *rng.pick(&["==", "!=", "<", "<=", ">", ">="]);
            format!("({a} {op} {b})")
        }
        1 => {
            let a = gen_bool_expr(rng, vars, depth - 1);
            let b = gen_bool_expr(rng, vars, depth - 1);
            let op = *rng.pick(&["and", "or"]);
            format!("({a} {op} {b})")
        }
        2 => format!("(not {})", gen_bool_expr(rng, vars, depth - 1)),
        3 => {
            let lo = rng.range(-5, 2);
            let hi = lo + rng.range(0, 6);
            let v = *rng.pick(vars);
            let op1 = *rng.pick(&["<", "<="]);
            let op2 = *rng.pick(&["<", "<="]);
            format!("({lo} {op1} {v} {op2} {hi})")
        }
        _ => {
            let a = gen_int_atom(rng, vars);
            let b = gen_int_atom(rng, vars);
            let op = *rng.pick(&["==", "!=", "<", "<=", ">", ">="]);
            format!("({a} {op} {b})")
        }
    }
}

struct GeneratedCase {
    src: String,
    target_fn: &'static str,
    check_fn: &'static str,
    sample_inputs: Vec<Vec<Value>>,
    sample_dates: Vec<i64>,
}

fn mk_int(n: i64) -> Value {
    Value::Int(BigInt::from(n))
}

fn mk_money_cents(cents: i64) -> Value {
    Value::Num(BigRational::new(BigInt::from(cents), BigInt::from(100)))
}

fn gen_case(rng: &mut Rng, family: ExprFamily) -> GeneratedCase {
    let default_dates = vec![value::days_from_civil(2025, 6, 15)];
    match family {
        ExprFamily::ArithAndRounding => {
            let e1 = gen_int_expr(rng, &["x", "y"], 2);
            let e2 = gen_int_expr(rng, &["x", "y"], 2);
            let cond = gen_bool_expr(rng, &["x", "y"], 1);
            let digits = rng.range(0, 2);
            let denom = *rng.pick(&[2, 3, 4, 5, 8, 10]);
            let bound = rng.range(-10, 15);
            let check_op = *rng.pick(&[">=", "<=", "!=", ">"]);
            let src = format!(
                r#"def target(x: Int, y: Int) -> Number:
    a = {e1}
    b = {e2}
    if {cond}:
        return round((a + b) / {denom}, {digits})
    return floor(a / {denom}) + ceil(b / {denom})

@check
def prop(x: Int, y: Int):
    assume -10 <= x <= 10
    assume -10 <= y <= 10
    assert target(x, y) {check_op} {bound}
"#
            );
            let mut inputs = vec![vec![mk_int(0), mk_int(0)], vec![mk_int(-1), mk_int(1)], vec![mk_int(10), mk_int(-10)]];
            for _ in 0..12 {
                inputs.push(vec![mk_int(rng.range(-10, 10)), mk_int(rng.range(-10, 10))]);
            }
            GeneratedCase { src, target_fn: "target", check_fn: "prop", sample_inputs: inputs, sample_dates: default_dates }
        }

        ExprFamily::RulesAndBeats => {
            let c1 = gen_bool_expr(rng, &["x", "y"], 1);
            let c2 = gen_bool_expr(rng, &["x", "y"], 1);
            let c3 = gen_bool_expr(rng, &["x", "y"], 1);
            let v1 = gen_int_expr(rng, &["x", "y"], 1);
            let v2 = gen_int_expr(rng, &["x", "y"], 1);
            let v3 = gen_int_expr(rng, &["x", "y"], 1);
            let v_else = rng.range(-5, 5);
            let b2 = if rng.chance(1, 2) { ", beats \"r1\"" } else { "" };
            let b3 = match rng.below(3) {
                0 => ", beats \"r1\", \"r2\"",
                1 => ", beats \"r2\"",
                _ => "",
            };
            let has_else = rng.chance(3, 4);
            let else_rule = if has_else {
                format!("    rule \"default\" else:\n        return {v_else}\n")
            } else {
                String::new()
            };
            let bound = rng.range(-8, 8);
            let src = format!(
                r#"def target(x: Int, y: Int) -> Int:
    rule "r1" if {c1}:
        "first clause"
        return {v1}
    rule "r2" if {c2}{b2}:
        "second clause"
        return {v2}
    rule "r3" if {c3}{b3}:
        "third clause"
        return {v3}
{else_rule}
@check
def prop(x: Int, y: Int):
    assume -6 <= x <= 6
    assume -6 <= y <= 6
    assert target(x, y) >= {bound}
"#
            );
            let mut inputs = vec![vec![mk_int(0), mk_int(0)], vec![mk_int(-6), mk_int(6)]];
            for _ in 0..12 {
                inputs.push(vec![mk_int(rng.range(-6, 6)), mk_int(rng.range(-6, 6))]);
            }
            GeneratedCase { src, target_fn: "target", check_fn: "prop", sample_inputs: inputs, sample_dates: default_dates }
        }

        ExprFamily::ListsAndAggregates => {
            let threshold = rng.range(-3, 5);
            let mode = rng.below(5);
            let body = match mode {
                0 => format!("return sum(v for v in xs if v > {threshold})"),
                1 => format!("return count(v for v in xs if v >= {threshold})"),
                2 => "ys = sorted(xs)\n    if len(ys) == 0:\n        return 0\n    return ys[0] + ys[len(ys) - 1]".to_string(),
                3 => format!(
                    "if any(v > {threshold} for v in xs):\n        return min(v for v in xs if v > {threshold})\n    return {threshold}"
                ),
                _ => format!(
                    "m = next((v for v in xs if v > {threshold}), None)\n    match m:\n        case None:\n            return 0\n        case v:\n            return v"
                ),
            };
            let bound = rng.range(-5, 10);
            let src = format!(
                r#"def target(xs: list[Int]) -> Int:
    {body}

@check
def prop(xs: list[Int]):
    assume len(xs) <= 3
    assert target(xs) >= {bound}
"#
            );
            let mut inputs = vec![
                vec![Value::List(vec![])],
                vec![Value::List(vec![mk_int(0)])],
                vec![Value::List(vec![mk_int(-5), mk_int(5)])],
                vec![Value::List(vec![mk_int(3), mk_int(-2), mk_int(1)])],
            ];
            for _ in 0..8 {
                let len = rng.below(4);
                let list: Vec<Value> = (0..len).map(|_| mk_int(rng.range(-6, 8))).collect();
                inputs.push(vec![Value::List(list)]);
            }
            GeneratedCase { src, target_fn: "target", check_fn: "prop", sample_inputs: inputs, sample_dates: default_dates }
        }

        ExprFamily::DatesAndMonths => {
            let months = rng.range(-14, 14);
            let days_off = rng.range(-40, 40);
            let mode = rng.below(4);
            let body = match mode {
                0 => format!("return months_between(d, add_months(d, {months}))"),
                1 => "e = end_of_month(d)\n    return day(e) - day(d)".to_string(),
                2 => format!("d2 = d + {days_off}\n    return d2 - d"),
                _ => format!("d2 = add_months(d, {months})\n    return year(d2) - year(d)"),
            };
            let bound = rng.range(-2, 15);
            let op = *rng.pick(&[">=", "<=", "=="]);
            let src = format!(
                r#"def target(d: Date) -> Int:
    {body}

@check
def prop(d: Date):
    assume date(2020, 1, 1) <= d <= date(2028, 12, 31)
    assert target(d) {op} {bound}
"#
            );
            let sample_dates = [
                (2020, 1, 31),
                (2020, 2, 29),
                (2021, 2, 28),
                (2024, 2, 29),
                (2025, 3, 31),
                (2026, 12, 31),
                (2028, 1, 1),
            ];
            let inputs = sample_dates
                .iter()
                .map(|&(y, m, d)| vec![Value::Date(value::days_from_civil(y, m, d))])
                .collect();
            GeneratedCase { src, target_fn: "target", check_fn: "prop", sample_inputs: inputs, sample_dates: default_dates }
        }

        ExprFamily::RecordsAndInvariants => {
            let k = rng.range(1, 5);
            let delta = rng.range(-3, 5);
            let bound = rng.range(0, 10);
            let src = format!(
                r#"class Box:
    a: Int
    b: Money
    assume a >= 0
    assume b >= $0

def target(x: Int, m: Money) -> Box:
    assume x >= 0
    assume m >= $0
    base = Box(a=x, b=m)
    return replace(base, a=base.a + {delta}, b=base.b + ${k})

@check
def prop(x: Int, m: Money):
    assume 0 <= x <= 10
    assume $0 <= m <= $20
    r = target(x, m)
    assert r.a >= {bound}
"#
            );
            let mut inputs = vec![
                vec![mk_int(0), mk_money_cents(0)],
                vec![mk_int(5), mk_money_cents(100)],
                vec![mk_int(10), mk_money_cents(2000)],
            ];
            for _ in 0..8 {
                inputs.push(vec![mk_int(rng.range(0, 10)), mk_money_cents(rng.range(0, 2000))]);
            }
            GeneratedCase { src, target_fn: "target", check_fn: "prop", sample_inputs: inputs, sample_dates: default_dates }
        }

        ExprFamily::DictsAndOptional => {
            let k1 = rng.range(0, 3);
            let k2 = k1 + rng.range(1, 3);
            let v1 = rng.range(-5, 10);
            let v2 = rng.range(-5, 10);
            let bound = rng.range(-3, 8);
            let mode = rng.below(3);
            let body = match mode {
                0 => format!("d = {{{k1}: {v1}, {k2}: {v2}}}\n    if x in d:\n        return d[x]\n    return 0"),
                1 => "if x in d:\n        return d[x]\n    return 0".to_string(),
                _ => format!("o = x if x > 0 else None\n    if o is None:\n        return 0\n    return o + {v1}"),
            };
            let (params, args, sample_inputs) = if mode == 1 {
                let mut ins = vec![
                    vec![mk_int(k1), Value::Dict(vec![])],
                    vec![mk_int(k1), Value::Dict(vec![(mk_int(k1), mk_int(v1))])],
                    vec![mk_int(k2), Value::Dict(vec![(mk_int(k1), mk_int(v1)), (mk_int(k2), mk_int(v2))])],
                ];
                for _ in 0..6 {
                    ins.push(vec![
                        mk_int(rng.range(-2, 5)),
                        Value::Dict(vec![(mk_int(k1), mk_int(rng.range(-5, 10)))]),
                    ]);
                }
                ("x: Int, d: dict[Int, Int]", "x, d", ins)
            } else {
                let mut ins = vec![vec![mk_int(0)], vec![mk_int(k1)], vec![mk_int(k2)], vec![mk_int(-2)]];
                for _ in 0..8 {
                    ins.push(vec![mk_int(rng.range(-5, 8))]);
                }
                ("x: Int", "x", ins)
            };
            let src = format!(
                r#"def target({params}) -> Int:
    {body}

@check
def prop({params}):
    assert target({args}) >= {bound}
"#
            );
            GeneratedCase { src, target_fn: "target", check_fn: "prop", sample_inputs, sample_dates: default_dates }
        }

        ExprFamily::NormsAndRules => {
            let who2 = if rng.chance(1, 2) { "landlord" } else { "tenant" };
            let else2 = if rng.chance(1, 2) { "$500" } else { "$100" };
            let act2 = if rng.chance(1, 2) { "pay" } else { "notify" };
            let c1 = gen_bool_expr(rng, &["x"], 0);
            let c2 = gen_bool_expr(rng, &["x"], 0);
            let src = format!(
                r#"def target(x: Int) -> Norm:
    rule "a" if {c1}:
        return must("tenant", "pay", else_=$100)
    rule "b" if {c2}:
        return must("{who2}", "{act2}", else_={else2})
    rule "c" else:
        return may("tenant", "wait")

@check
def prop(x: Int):
    n = target(x)
    assert n.action == "pay" or n.action == "wait" or n.action == "notify"
"#
            );
            let mut inputs = vec![vec![mk_int(0)], vec![mk_int(-1)], vec![mk_int(1)]];
            for _ in 0..8 {
                inputs.push(vec![mk_int(rng.range(-6, 8))]);
            }
            GeneratedCase { src, target_fn: "target", check_fn: "prop", sample_inputs: inputs, sample_dates: default_dates }
        }

        ExprFamily::DivisionPowAndShortCircuit => {
            let exp = rng.range(0, 3);
            let digits = rng.range(-1, 2);
            let k = rng.range(-3, 3);
            let bound = rng.range(-10, 10);
            let mode = rng.below(4);
            let body = match mode {
                0 => format!("if x != 0:\n        return round((y / x) + (x ** {exp}), {digits})\n    return {k}"),
                1 => "if x != 0:\n        return year(date(2025, 1, 1) + floor(10 / x))\n    return 2025".to_string(),
                2 => format!("ok = (x != 0 and (y / x) > {k}) or (x == 0 and y >= {k})\n    return 1 if ok else 0"),
                _ => format!("return round((x + {k}) / 2, {digits}) + (y ** {exp})"),
            };
            let src = format!(
                r#"def target(x: Int, y: Int) -> Number:
    {body}

@check
def prop(x: Int, y: Int):
    assume -8 <= x <= 8
    assume -8 <= y <= 8
    assert target(x, y) >= {bound}
"#
            );
            let mut inputs = vec![
                vec![mk_int(0), mk_int(0)],
                vec![mk_int(0), mk_int(5)],
                vec![mk_int(-1), mk_int(1)],
                vec![mk_int(2), mk_int(-3)],
            ];
            for _ in 0..10 {
                inputs.push(vec![mk_int(rng.range(-8, 8)), mk_int(rng.range(-8, 8))]);
            }
            GeneratedCase { src, target_fn: "target", check_fn: "prop", sample_inputs: inputs, sample_dates: default_dates }
        }

        ExprFamily::DictIterationAndEquality => {
            let k1 = rng.range(0, 3);
            let k2 = k1 + rng.range(1, 3);
            let mode = rng.below(4);
            let (params, args, body, sample_inputs) = match mode {
                0 => (
                    "x: Int",
                    "x",
                    "d = {x: 1}\n    return min(k for k in d)".to_string(),
                    vec![vec![mk_int(-2)], vec![mk_int(0)], vec![mk_int(3)]],
                ),
                1 => (
                    "d: dict[Int, Int]",
                    "d",
                    "return len(sorted(d))".to_string(),
                    vec![
                        vec![Value::Dict(vec![])],
                        vec![Value::Dict(vec![(mk_int(1), mk_int(10))])],
                        vec![Value::Dict(vec![(mk_int(2), mk_int(20)), (mk_int(1), mk_int(10))])],
                    ],
                ),
                2 => (
                    "d: dict[Int, Int]",
                    "d",
                    format!("assume {k1} in d\n    return 1 if any(k == {k1} for k in d) else 0"),
                    vec![
                        vec![Value::Dict(vec![(mk_int(k1), mk_int(5))])],
                        vec![Value::Dict(vec![(mk_int(k2), mk_int(1)), (mk_int(k1), mk_int(2))])],
                    ],
                ),
                _ => (
                    "x: Int",
                    "x",
                    format!("d = {{{k1}: x, {k2}: x + 1}}\n    return sum(d[k] for k in d)"),
                    vec![vec![mk_int(-3)], vec![mk_int(0)], vec![mk_int(4)]],
                ),
            };
            let bound = rng.range(-2, 4);
            let src = format!(
                r#"def target({params}) -> Int:
    {body}

@check
def prop({params}):
    assert target({args}) >= {bound}
"#
            );
            GeneratedCase { src, target_fn: "target", check_fn: "prop", sample_inputs, sample_dates: default_dates }
        }

        ExprFamily::ListBuiltinsBeyondBound => {
            let mode = rng.below(5);
            let bound = rng.range(-2, 6);
            let body = match mode {
                0 => "return reduce(lambda acc, v: acc + v, xs, 0)".to_string(),
                1 => "return sum(i + v for i, v in enumerate(xs))".to_string(),
                2 => "ys = xs + [1]\n    return len(ys)".to_string(),
                3 => "if len(xs) == 0:\n        return 0\n    return max(xs, key=lambda v: -v)".to_string(),
                _ => "return sum(a + b for a, b in zip(xs, xs))".to_string(),
            };
            let src = format!(
                r#"def target(xs: list[Int]) -> Int:
    {body}

@check
def prop(xs: list[Int]):
    assert target(xs) >= {bound}
"#
            );
            // Include length 4 and 5 lists (> list_items = 3) to catch any unsound `Proved`.
            let mut inputs = vec![
                vec![Value::List(vec![])],
                vec![Value::List(vec![mk_int(-5)])],
                vec![Value::List(vec![mk_int(1), mk_int(2), mk_int(3), mk_int(-10)])],
                vec![Value::List(vec![mk_int(0), mk_int(0), mk_int(0), mk_int(0), mk_int(-1)])],
            ];
            for _ in 0..8 {
                let len = rng.below(6);
                let list: Vec<Value> = (0..len).map(|_| mk_int(rng.range(-5, 5))).collect();
                inputs.push(vec![Value::List(list)]);
            }
            GeneratedCase { src, target_fn: "target", check_fn: "prop", sample_inputs: inputs, sample_dates: default_dates }
        }

        ExprFamily::VersionsAndAmendments => {
            let split_year = rng.range(2020, 2027);
            let bonus = rng.range(1, 10);
            let threshold = rng.range(-2, 8);
            let bound = rng.range(-2, 10);
            let src = format!(
                r#"@in_force(until=date({split_year}, 1, 1))
def base(x: Int) -> Int:
    rule "old" if x >= 0:
        return x
    rule "neg" else:
        return 0

@in_force(since=date({split_year}, 1, 1))
def base(x: Int) -> Int:
    rule "new" if x >= {threshold}:
        return x + {bonus}
    rule "low" else:
        return 0

@amends(base)
@in_force(since=date({split_year}, 1, 1))
def patch(x: Int) -> Int:
    rule "extra" if x >= {threshold} + 2, beats "new":
        return prior + 1

def target(x: Int) -> Int:
    return base(x)

@check
def prop(x: Int):
    assume -5 <= x <= 12
    assert target(x) >= {bound}
"#
            );
            let mut inputs = vec![vec![mk_int(-2)], vec![mk_int(0)], vec![mk_int(threshold)], vec![mk_int(threshold + 3)]];
            for _ in 0..6 {
                inputs.push(vec![mk_int(rng.range(-5, 12))]);
            }
            let sample_dates = vec![
                value::days_from_civil(split_year - 1, 12, 31),
                value::days_from_civil(split_year, 1, 1),
                value::days_from_civil(split_year + 1, 6, 15),
            ];
            GeneratedCase { src, target_fn: "target", check_fn: "prop", sample_inputs: inputs, sample_dates }
        }
    }
}

fn value_to_stone(program: &stone::ir::Program, ty: &Type, v: &Value) -> Option<String> {
    match (ty, v) {
        (Type::Int, Value::Int(n)) => Some(n.to_string()),
        (Type::Bool, Value::Bool(b)) => Some(if *b { "True" } else { "False" }.into()),
        (Type::Text, Value::Text(s)) => Some(format!("{s:?}")),
        (Type::Money, Value::Num(r)) => {
            let neg = r.numer().sign() == num_bigint::Sign::Minus;
            let abs = if neg { -r } else { r.clone() };
            let s = value::format_rational(&abs);
            if s.contains('/') {
                None
            } else if neg {
                Some(format!("-${s}"))
            } else {
                Some(format!("${s}"))
            }
        }
        (Type::Number, Value::Num(r)) => Some(value::format_rational(r)),
        (Type::Percent, Value::Num(r)) => {
            let pct = r * BigInt::from(100);
            let s = value::format_rational(&pct);
            if s.contains('/') { None } else { Some(format!("{s}%")) }
        }
        (Type::Date, Value::Date(days)) => {
            let (y, m, d) = value::civil_from_days(*days);
            Some(format!("date({y}, {m}, {d})"))
        }
        (Type::List(inner), Value::List(items)) => {
            let parts: Option<Vec<_>> = items.iter().map(|it| value_to_stone(program, inner, it)).collect();
            Some(format!("[{}]", parts?.join(", ")))
        }
        (Type::Dict(kty, vty), Value::Dict(entries)) => {
            let parts: Option<Vec<_>> = entries
                .iter()
                .map(|(k, v)| Some(format!("{}: {}", value_to_stone(program, kty, k)?, value_to_stone(program, vty, v)?)))
                .collect();
            Some(format!("{{{}}}", parts?.join(", ")))
        }
        (Type::Optional(inner), Value::Opt(opt)) => match opt {
            None => Some("None".into()),
            Some(inner_v) => value_to_stone(program, inner, inner_v),
        },
        (Type::Record(id), Value::Record(rid, fields)) if id == rid => {
            let info = program.record(*id);
            let parts: Option<Vec<_>> = info
                .fields
                .iter()
                .zip(fields)
                .map(|((n, fty), fv)| Some(format!("{n}={}", value_to_stone(program, fty, fv)?)))
                .collect();
            Some(format!("{}({})", info.name, parts?.join(", ")))
        }
        (Type::Enum(id), Value::Enum(eid, idx)) if id == eid => {
            let info = program.enum_(*id);
            Some(format!("{}.{}", info.name, info.variants[*idx as usize]))
        }
        _ => None,
    }
}

fn parse_witness_bindings(witness: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut in_str = false;
    let mut esc = false;
    let mut start = 0usize;
    for (i, ch) in witness.char_indices() {
        if in_str {
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                let part = witness[start..i].trim();
                if let Some((k, v)) = part.split_once(" = ") {
                    out.push((k.trim().to_string(), v.trim().to_string()));
                }
                start = i + 1;
            }
            _ => {}
        }
    }
    let tail = witness[start..].trim();
    if let Some((k, v)) = tail.split_once(" = ") {
        out.push((k.trim().to_string(), v.trim().to_string()));
    }
    out
}

fn witness_val_to_stone(val: &str) -> String {
    if val.len() == 10
        && val.as_bytes()[4] == b'-'
        && val.as_bytes()[7] == b'-'
        && let (Ok(y), Ok(m), Ok(d)) = (val[0..4].parse::<i64>(), val[5..7].parse::<u32>(), val[8..10].parse::<u32>())
    {
        return format!("date({y}, {m}, {d})");
    }
    if val.starts_with('$') || val.starts_with("-$") || val.starts_with('€') || val.starts_with("-€") {
        return val.replace(',', "");
    }
    val.to_string()
}

fn replay_witness_in_eval(src: &str, fn_name: &str, params: &[(String, Type)], witness: &str) -> Option<Result<(), eval::EvalError>> {
    if witness.is_empty()
        || witness.contains("missing")
        || witness.contains("must(")
        || witness.contains("may(")
        || witness.contains("must_not(")
        || witness.contains('?')
    {
        return None;
    }
    let bindings = parse_witness_bindings(witness);
    let mut at_clause = String::new();
    let mut args = Vec::new();
    for (p, _) in params {
        let (_, val) = bindings.iter().find(|(k, _)| k == p)?;
        args.push(witness_val_to_stone(val));
    }
    if let Some((_, d)) = bindings.iter().find(|(k, _)| k == "today()") {
        at_clause = format!(" at {}", witness_val_to_stone(d));
    }
    let replay_src = format!("{src}\n\ntest \"__replay__\"{at_clause}:\n    __r = {fn_name}({})\n", args.join(", "));
    let compiled = stone::compile_sources(&[("replay", &replay_src)]);
    if compiled.has_errors() {
        return None;
    }
    let test = compiled.program.tests.last()?;
    Some(eval::run_test(&compiled.program, test))
}

fn check_differential_case(case: &GeneratedCase, seed: u64, idx: usize) {
    let compiled = stone::compile_sources(&[("diff", &case.src)]);
    assert!(
        !compiled.has_errors(),
        "generated differential case failed to compile (seed={seed}, idx={idx}):\n{}\ndiags: {:?}",
        case.src,
        compiled.diagnostics
    );

    let outcome = analysis::analyze(&compiled.program, &check_opts());
    let target_id = find_func(&compiled.program, case.target_fn);
    let check_id = find_func(&compiled.program, case.check_fn);
    let target_q = compiled.program.funcs[target_id.0 as usize].qualified.clone();
    let check_q = compiled.program.funcs[check_id.0 as usize].qualified.clone();

    // 1. Soundness of Proved on `@check`: NO valid concrete input at ANY date may fail in `eval`.
    let prop_findings: Vec<_> = outcome.findings.iter().filter(|f| f.func == check_q).collect();
    let prop_proved = !prop_findings.is_empty() && prop_findings.iter().all(|f| f.status == Status::Proved);
    if prop_proved {
        for &day in &case.sample_dates {
            for input in &case.sample_inputs {
                match eval::call_at(&compiled.program, check_id, input.clone(), day) {
                    Ok(_) => {}
                    Err(e) if e.diagnostic().code == "assume" => {}
                    Err(e) => {
                        let d = e.diagnostic();
                        panic!(
                            "UNSOUND PROVED (seed={seed}, idx={idx}): `stone check` proved `{}` \
                             but `eval::call_at` failed with [{}] {} on {:?} at {}\nProgram:\n{}",
                            case.check_fn,
                            d.code,
                            d.message,
                            input,
                            value::format_date(day),
                            case.src
                        );
                    }
                }
            }
        }
    }

    // 2. Soundness of target function findings: if ALL findings on `target` are Proved,
    //    `eval::call_at(target, input, day)` must never fail (except `assume`/`invariant`).
    let target_findings: Vec<_> = outcome.findings.iter().filter(|f| f.func == target_q).collect();
    let target_all_proved = target_findings.iter().all(|f| f.status == Status::Proved);
    if target_all_proved {
        for &day in &case.sample_dates {
            for input in &case.sample_inputs {
                match eval::call_at(&compiled.program, target_id, input.clone(), day) {
                    Ok(_) => {}
                    Err(e) if matches!(e.diagnostic().code, "assume" | "invariant") => {}
                    Err(e) => {
                        let d = e.diagnostic();
                        panic!(
                            "UNSOUND PROVED ON TARGET (seed={seed}, idx={idx}): `stone check` had 0 failures on `{}` \
                             but `eval::call_at` failed with [{}] {} on {:?} at {}\nProgram:\n{}",
                            case.target_fn,
                            d.code,
                            d.message,
                            input,
                            value::format_date(day),
                            case.src
                        );
                    }
                }
            }
        }
    }

    // 3. Soundness of Failed witnesses: every replayable witness must fail in `eval` with matching code.
    for f in &outcome.findings {
        let Status::Failed { witness } = &f.status else { continue };
        if f.kind == "dead-rule" || f.kind == "version-gap" {
            continue;
        }
        let Some(func) = compiled.program.funcs.iter().find(|fn_| fn_.qualified == f.func) else { continue };
        let params: Vec<(String, Type)> = func
            .params
            .iter()
            .map(|&lid| {
                let l = func.local(lid);
                (l.name.clone(), l.ty.clone())
            })
            .collect();
        if let Some(replay_res) = replay_witness_in_eval(&case.src, &func.name, &params, witness) {
            match replay_res {
                Ok(()) => {
                    panic!(
                        "SPURIOUS FAILED WITNESS (seed={seed}, idx={idx}): `stone check` reported [{}] on `{}` \
                         with witness `{witness}`, but `stone run` SUCCEEDED on that witness!\nProgram:\n{}",
                        f.kind, func.name, case.src
                    );
                }
                Err(e) => {
                    let d = e.diagnostic();
                    let expected_ok = match f.kind {
                        "check" => true,
                        "precondition" => d.code == "assume",
                        "repealed-reference" => d.code == "repealed",
                        other => d.code == other,
                    };
                    assert!(
                        expected_ok,
                        "WITNESS ERROR KIND MISMATCH (seed={seed}, idx={idx}): `stone check` reported [{}] on `{}` \
                         with witness `{witness}`, but `stone run` failed with [{}] {}\nProgram:\n{}",
                        f.kind, func.name, d.code, d.message, case.src
                    );
                }
            }
        }
    }

    // 4. Concrete-fact agreement: `smt` must agree with `eval` on a concrete input (never Failed).
    let target_fn = &compiled.program.funcs[target_id.0 as usize];
    if !matches!(target_fn.ret, Type::Norm) && case.sample_dates.len() == 1 {
        let day = case.sample_dates[0];
        if let Some(input) = case.sample_inputs.first() {
            if let Ok((val, _)) = eval::call_at(&compiled.program, target_id, input.clone(), day) {
                let arg_lits: Option<Vec<_>> = target_fn
                    .params
                    .iter()
                    .zip(input)
                    .map(|(&lid, v)| value_to_stone(&compiled.program, &target_fn.local(lid).ty, v))
                    .collect();
                if let (Some(args), Some(val_lit)) = (arg_lits, value_to_stone(&compiled.program, &target_fn.ret, &val)) {
                    let eq_src = format!(
                        "{}\n\n@check\ndef __concrete_eq__():\n    assert {}({}) == {val_lit}\n",
                        case.src,
                        case.target_fn,
                        args.join(", ")
                    );
                    let c2 = stone::compile_sources(&[("eq", &eq_src)]);
                    if !c2.has_errors() {
                        let mut opts = check_opts();
                        opts.today = Some(day);
                        let out2 = analysis::analyze(&c2.program, &opts);
                        let eq_id = find_func(&c2.program, "__concrete_eq__");
                        let eq_q = &c2.program.funcs[eq_id.0 as usize].qualified;
                        for f in out2.findings.iter().filter(|f| &f.func == eq_q) {
                            assert!(
                                !matches!(f.status, Status::Failed { .. }),
                                "EVAL VS SMT VALUE DISAGREEMENT (seed={seed}, idx={idx}): \
                                 `eval` gave `{val_lit}` for `{}({})`, but `smt` failed `== {val_lit}`: {:?}\nProgram:\n{}",
                                case.target_fn,
                                args.join(", "),
                                f.status,
                                case.src
                            );
                        }
                    }
                }
            }
        }
    }
}

fn run_differential_suite(seed: u64, cases_per_family: usize) {
    let mut rng = Rng(seed);
    let families = [
        ExprFamily::ArithAndRounding,
        ExprFamily::RulesAndBeats,
        ExprFamily::ListsAndAggregates,
        ExprFamily::DatesAndMonths,
        ExprFamily::RecordsAndInvariants,
        ExprFamily::DictsAndOptional,
        ExprFamily::NormsAndRules,
        ExprFamily::DivisionPowAndShortCircuit,
        ExprFamily::DictIterationAndEquality,
        ExprFamily::ListBuiltinsBeyondBound,
        ExprFamily::VersionsAndAmendments,
    ];
    let mut idx = 0;
    for family in families {
        for _ in 0..cases_per_family {
            let case = gen_case(&mut rng, family);
            check_differential_case(&case, seed, idx);
            idx += 1;
        }
    }
}

#[test]
fn fuzz_eval_matches_smt_programs() {
    run_differential_suite(0x5704_d1ff, 2);
}

#[test]
#[ignore = "extended eval-vs-smt differential fuzzing; run with `cargo test --test fuzz -- --ignored --nocapture`"]
fn fuzz_eval_matches_smt_stress() {
    run_differential_suite(0x5704_cafe, 35);
}

// ---------------------------------------------------------------------------
// 4. Differential @invariant state-machine fuzzer
// ---------------------------------------------------------------------------

fn run_state_machine_fuzz(seed: u64, count: usize) {
    let mut rng = Rng(seed);
    for idx in 0..count {
        let init_count = rng.range(0, 2);
        let inc = rng.range(1, 3);
        let dec = rng.range(1, 3);
        let cap = rng.range(2, 6);
        let with_bug = rng.chance(1, 2);
        let use_dict = rng.chance(1, 3);
        let src = if use_dict {
            let bad_ok = if with_bug { "False" } else { "True" };
            format!(
                r#"class State:
    d: dict[Int, Int]
    ok: Bool

def init() -> State:
    return State(d={{1: {init_count}}}, ok=True)

def step(s: State, ev: Int) -> State:
    if ev == 0:
        return State(d={{1: {inc}}}, ok={bad_ok})
    return s

@invariant(init=init, step=step)
def inv(s: State):
    assert min(k for k in s.d) >= 0
    assert s.ok
"#
            )
        } else {
            let step_body = if with_bug {
                format!("if ev > 0:\n        return State(count=s.count + {inc}, cap=s.cap)\n    return State(count=s.count - {dec}, cap=s.cap)")
            } else {
                format!("if ev > 0 and s.count + {inc} <= s.cap:\n        return State(count=s.count + {inc}, cap=s.cap)\n    if ev <= 0 and s.count >= {dec}:\n        return State(count=s.count - {dec}, cap=s.cap)\n    return s")
            };
            format!(
                r#"class State:
    count: Int
    cap: Int

def init() -> State:
    return State(count={init_count}, cap={cap})

def step(s: State, ev: Int) -> State:
    {step_body}

@invariant(init=init, step=step)
def inv(s: State):
    assert 0 <= s.count <= s.cap
"#
            )
        };
        let compiled = stone::compile_sources(&[("sm", &src)]);
        assert!(!compiled.has_errors(), "state machine failed to compile (seed={seed}, idx={idx}):\n{src}\n{:?}", compiled.diagnostics);
        let outcome = analysis::analyze(&compiled.program, &check_opts());
        let inv_id = find_func(&compiled.program, "inv");
        let init_id = find_func(&compiled.program, "init");
        let step_id = find_func(&compiled.program, "step");
        let inv_q = &compiled.program.funcs[inv_id.0 as usize].qualified;
        let inv_findings: Vec<_> = outcome.findings.iter().filter(|f| &f.func == inv_q).collect();
        let proved = !inv_findings.is_empty() && inv_findings.iter().all(|f| f.status == Status::Proved);
        if proved {
            // Replay random traces of length 5 in concrete eval: invariant must hold at EVERY step.
            for _ in 0..8 {
                let events: Vec<Value> = (0..5).map(|_| mk_int(rng.range(-2, 2))).collect();
                let (_, trace) = eval::replay(&compiled.program, init_id, step_id, vec![], events).unwrap_or_else(|e| {
                    panic!("UNSOUND PROVED INVARIANT (seed={seed}, idx={idx}): replay failed {:?}\n{src}", e.diagnostic())
                });
                for (step_i, st) in trace.iter().enumerate() {
                    if let Err(e) = eval::call(&compiled.program, inv_id, vec![st.state.clone()]) {
                        panic!(
                            "UNSOUND PROVED INVARIANT (seed={seed}, idx={idx}): `stone check` proved `inv`, \
                             but concrete replay violated `inv` at step {step_i}: {:?}\n{src}",
                            e.diagnostic()
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn fuzz_state_machine_invariants_match_replay() {
    run_state_machine_fuzz(0x5704_57a7, 10);
}

#[test]
#[ignore = "extended state-machine invariant fuzzing; run with `cargo test --test fuzz -- --ignored --nocapture`"]
fn fuzz_state_machine_invariants_stress() {
    run_state_machine_fuzz(0x5704_57ff, 80);
}

// ---------------------------------------------------------------------------
// 5. Targeted regression tests for every bug found and fixed
// ---------------------------------------------------------------------------

#[test]
fn regression_diag_utf8_euro_never_panics() {
    for src in [
        "x =\n€10\n",
        "def f() -> Int:\n    if True:\n€10\n",
        "def f() -> Int:\n    x = 1\n      €10\n",
        "\t€10\n",
    ] {
        let c = stone::compile_sources(&[("euro", src)]);
        assert!(c.has_errors());
        let rendered = c.sources.render(&c.diagnostics);
        assert!(!rendered.is_empty());
    }
}

#[test]
fn regression_long_chains_do_not_stack_overflow() {
    let long_add = format!("X = 1{}", " + 1".repeat(1000));
    let long_attr = format!("@amends(a{})\ndef p() -> Int:\n    rule \"r\": return 1\n", ".a".repeat(1000));
    let mut long_elif = String::from("def f(x: Int) -> Int:\n    if x == 0:\n        return 0\n");
    for i in 1..400 {
        long_elif.push_str(&format!("    elif x == {i}:\n        return {i}\n"));
    }
    long_elif.push_str("    else:\n        return -1\n");

    for src in [long_add, long_attr, long_elif] {
        let c = stone::compile_sources(&[("chain", &src)]);
        assert!(c.diagnostics.iter().any(|d| d.message == "too deeply nested"), "{:?}", c.diagnostics);
        let _ = c.sources.render(&c.diagnostics);
    }
}

#[test]
fn regression_norm_conflict_not_falsely_proved() {
    let src = r#"
def duty(x: Int) -> Norm:
    rule "r1" if x > 0:
        return must("tenant", "pay", else_=$100)
    rule "r2" if x > 0:
        return must("landlord", "pay", else_=$500)
    rule "r3" else:
        return may("tenant", "wait")
"#;
    let c = stone::compile_sources(&[("norm", src)]);
    assert!(!c.has_errors(), "{:?}", c.diagnostics);
    let out = analysis::analyze(&c.program, &check_opts());
    let conflict = out.findings.iter().find(|f| f.kind == "conflict").expect("conflict finding");
    assert!(matches!(conflict.status, Status::Failed { .. }), "expected Failed conflict, got {:?}", conflict.status);
}

#[test]
fn regression_invariant_induction_dict_not_falsely_proved() {
    let src = r#"
class State:
    d: dict[Int, Int]
    ok: Bool

def init() -> State:
    return State(d={1: 1}, ok=True)

def step(s: State, ev: Int) -> State:
    return State(d={1: 1}, ok=False)

@invariant(init=init, step=step)
def inv(s: State):
    assert min(k for k in s.d) >= 0
    assert s.ok
"#;
    let c = stone::compile_sources(&[("inv_dict", src)]);
    assert!(!c.has_errors(), "{:?}", c.diagnostics);
    let out = analysis::analyze(&c.program, &check_opts());
    let inv = out.findings.iter().find(|f| f.kind == "state-invariant").expect("state-invariant finding");
    assert!(!matches!(inv.status, Status::Proved), "must not falsely prove broken invariant: {:?}", inv.status);
}

#[test]
fn regression_fresh_standin_record_does_not_leak_global_axiom() {
    let src = r#"
class OnlyAfter2025:
    x: Int
    assume today() >= date(2025, 1, 1)

@check
def bug(xs: list[OnlyAfter2025]):
    n = sum(r.x for r in xs)
    assert today() >= date(2025, 1, 1)
"#;
    let c = stone::compile_sources(&[("fresh_ax", src)]);
    assert!(!c.has_errors(), "{:?}", c.diagnostics);
    let out = analysis::analyze(&c.program, &check_opts());
    let chk = out.findings.iter().find(|f| f.kind == "check").expect("check finding");
    assert!(matches!(chk.status, Status::Failed { .. }), "expected Failed on xs=[], got {:?}", chk.status);
}

#[test]
fn regression_record_invariant_error_not_swallowed_and_optional_input_not_leaked() {
    let src_swallow = r#"
class Ratio:
    a: Int
    b: Int
    assume a / b > 0

def make(a: Int, b: Int) -> Ratio:
    assume a > 0
    assume b >= 0
    r = Ratio(a=a, b=b)
    assert b > 0
    return r
"#;
    let c1 = stone::compile_sources(&[("swallow", src_swallow)]);
    assert!(!c1.has_errors(), "{:?}", c1.diagnostics);
    let out1 = analysis::analyze(&c1.program, &check_opts());
    assert!(
        out1.findings.iter().any(|f| f.kind == "division" && matches!(f.status, Status::Failed { .. })),
        "expected Failed division inside Ratio invariant, got {:?}",
        out1.findings
    );

    let src_opt = r#"
class Ratio:
    a: Int
    b: Int
    assume a / b > 0

@check
def prop(opt: Optional[Ratio]):
    match opt:
        case None:
            assert True
        case r:
            assert r.b != 0
"#;
    let c2 = stone::compile_sources(&[("opt_inv", src_opt)]);
    assert!(!c2.has_errors(), "{:?}", c2.diagnostics);
    let out2 = analysis::analyze(&c2.program, &check_opts());
    let chk = out2.findings.iter().find(|f| f.kind == "check").expect("check finding");
    assert_eq!(chk.status, Status::Proved, "Optional[Ratio] input invariant leaked error site on None: {:?}", out2.findings);
}

#[test]
fn regression_symbolic_dict_iteration_and_money_keys() {
    let src = r#"
@check
def sorted_len_nonneg(d: dict[Int, Int]):
    assert len(sorted(d)) >= 0

def first_key(x: Int) -> Int:
    d = {x: 1}
    return min(k for k in d)

@check
def key_present(d: dict[Int, Int]):
    assume 1 in d
    assert any(k == 1 for k in d)

@check
def whole_cent_keys(d: dict[Money, Int]):
    assert not ($0.005 in d)
"#;
    let c = stone::compile_sources(&[("dicts", src)]);
    assert!(!c.has_errors(), "{:?}", c.diagnostics);
    let out = analysis::analyze(&c.program, &check_opts());
    for f in &out.findings {
        assert!(
            !matches!(f.status, Status::Failed { .. }),
            "spurious Failed finding on valid dict code: {:?}",
            f
        );
    }
    let whole_cent = out.findings.iter().find(|f| f.func.ends_with("whole_cent_keys")).unwrap();
    assert_eq!(whole_cent.status, Status::Proved);
}

#[test]
fn regression_civil_from_days_dead_branch_division_witness_valid() {
    let src = r#"
def f(x: Int) -> Int:
    if x != 0:
        return year(date(2025, 1, 1) + floor(1 / x))
    return 0

@check
def prop(x: Int):
    assert f(x) > 0
"#;
    let c = stone::compile_sources(&[("civil_div", src)]);
    assert!(!c.has_errors(), "{:?}", c.diagnostics);
    let out = analysis::analyze(&c.program, &check_opts());
    let chk = out.findings.iter().find(|f| f.kind == "check").expect("check finding");
    assert!(matches!(chk.status, Status::Failed { .. }), "expected Failed with x = 0, got {:?}", chk.status);
}

#[test]
fn regression_constant_tentative_cache_and_dict_order_eq() {
    let src_const = r#"
C = 1 / 0

def f(d: dict[Int, Int]) -> Number:
    a = sum(C for k in d)
    b = C
    assert False
    return b
"#;
    let c1 = stone::compile_sources(&[("const_tent", src_const)]);
    assert!(!c1.has_errors(), "{:?}", c1.diagnostics);
    let out1 = analysis::analyze(&c1.program, &check_opts());
    assert!(
        !out1.findings.iter().any(|f| f.kind == "assert" && f.func.ends_with(".f") && f.status != Status::Proved),
        "unreachable assert after C=1/0 must not fail: {:?}",
        out1.findings
    );

    let src_dict_eq = r#"
def table(x: Int) -> dict[Int, Int]:
    rule "a" if x > 0:
        return {1: 10, 2: 20}
    rule "b" if x > 0:
        return {2: 20, 1: 10}
    rule "c" else:
        return {1: 0}
"#;
    let c2 = stone::compile_sources(&[("dict_eq", src_dict_eq)]);
    assert!(!c2.has_errors(), "{:?}", c2.diagnostics);
    let (v, _) = eval::call(&c2.program, find_func(&c2.program, "table"), vec![mk_int(1)]).expect("identical dicts in different key orders must not conflict");
    assert_eq!(v, Value::Dict(vec![(mk_int(1), mk_int(10)), (mk_int(2), mk_int(20))]));
}

#[test]
fn regression_eval_check_input_validates_inner_record_before_outer() {
    let src = r#"
class Pos:
    x: Int
    assume x > 0

class Ratio:
    p: Pos
    n: Int
    assume n / p.x > 0

def use_ratio(r: Ratio) -> Int:
    return r.n
"#;
    let c = stone::compile_sources(&[("nested_inv", src)]);
    assert!(!c.has_errors(), "{:?}", c.diagnostics);
    let arg_ty = c.program.funcs[0].local(c.program.funcs[0].params[0]).ty.clone();
    let bad = value::from_json(&c.program, &arg_ty, &serde_json::json!({"p": {"x": 0}, "n": 1})).unwrap();
    let err = eval::call(&c.program, find_func(&c.program, "use_ratio"), vec![bad]).unwrap_err();
    assert_eq!(err.diagnostic().code, "invariant", "expected invariant error on Pos, got {:?}", err.diagnostic());
}

#[test]
fn regression_typeck_explore_dict_keys_timeless_and_optional_join() {
    // 1. @explore without -> Type cannot silently bypass @in_force / @repeals / @invariant / @amends.
    let bad_explore_versions = r#"
@explore
@in_force(until=date(2025, 1, 1))
def f(x: Int):
    return x

@explore
@in_force(since=date(2025, 1, 1))
def f(x: Int):
    return $10
"#;
    assert!(stone::compile_sources(&[("ex_ver", bad_explore_versions)]).has_errors());

    let bad_explore_repeals = r#"
def law() -> Int:
    return 1

@explore
@repeals(law)
def end_law():
    return $1
"#;
    assert!(stone::compile_sources(&[("ex_rep", bad_explore_repeals)]).has_errors());

    // 2. Non-primitive / Optional dict keys are rejected at type-check time.
    let bad_dict_keys = r#"
class Pos:
    x: Int
    assume x > 0

def f(d: dict[Pos, Int]) -> Int:
    return 0

def g(d: dict[Optional[Int], Int]) -> Int:
    return 0
"#;
    let cd = stone::compile_sources(&[("bad_dict", bad_dict_keys)]);
    assert!(cd.diagnostics.iter().filter(|d| d.is_error()).count() >= 2, "{:?}", cd.diagnostics);

    // 3. Record invariant using today() cannot be constructed in a constant.
    let bad_const_rec = r#"
class Dated:
    d: Date
    assume d <= today()

D = Dated(d=date(2025, 1, 1))
"#;
    assert!(stone::compile_sources(&[("timed_rec", bad_const_rec)]).has_errors());

    // 4. join(Optional[Int], Number) gives a clear mismatch instead of `expected Optional[Number], found Optional[Int]`.
    let opt_join = r#"
def f(x: Optional[Int], c: Bool) -> Optional[Number]:
    return x if c else 1.5
"#;
    let cj = stone::compile_sources(&[("opt_join", opt_join)]);
    assert!(cj.has_errors());
    assert!(!cj.diagnostics.iter().any(|d| d.message.contains("expected Optional[Number], found Optional[Int]")), "{:?}", cj.diagnostics);
}

#[test]
fn regression_loader_module_path_normalizes_dot_segments() {
    use std::path::Path;
    let root = Path::new("/tmp/project");
    assert_eq!(stone::loader::module_path(root, Path::new("./main.stone")), "main");
    assert_eq!(stone::loader::module_path(root, Path::new("sub/../main.stone")), "main");
    assert_eq!(stone::loader::module_path(root, Path::new("a/./b/../c.stone")), "a.c");
}
