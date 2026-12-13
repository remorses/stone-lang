use stone::{analysis, compile_sources, eval, value::Value};

fn run_and_check(src: &str, name: &str, args: Vec<Value>) -> String {
    let c = compile_sources(&[("law", src)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let p = &c.program;
    let id = p.find_func(name).unwrap();
    let (value, trace) = eval::call(p, id, args).unwrap();
    let report = analysis::analyze(p, &analysis::Options::default());
    assert!(report.diagnostics.is_empty(), "{}", c.sources.render(&report.diagnostics));
    let checks = report.findings.iter().filter(|f| f.kind == "check").count();
    let result = stone::value::format_value(p, &p.func(id).ret, &value);
    format!("{result}\n{}checks: {checks}", eval::render_trace(p, &trace))
}

#[test]
fn compact_and_append() {
    let src = r#"
WEIGHTS = [i * 2 for i in [1, 0, 3] if i > 0]

def weighted(n: Int) -> Int:
    return WEIGHTS[1] + n

@check
def independent(n: Int):
    assert weighted(n) == n + 6

def tags(xs: list[Text], suffix: Text) -> list[Text]:
    return ["start"] + [x + suffix for x in xs if x != ""] + ["end"]

@check
def order(a: Text, b: Text):
    assume a != "" and b != ""
    ys = tags([a, "", b], "!")
    assert len(ys) == 4 and ys[1] == a + "!" and ys[2] == b + "!" and ys[3] == "end"

@check
def packed(xs: list[Text]):
    assume len(xs) <= 3
    ys = tags(xs, "!")
    assert len(ys) == 2 + count(x for x in xs if x != "")
    assert ys[len(ys) - 1] == "end"

@check
def joined(xs: list[Int], ys: list[Int]):
    assume len(xs) <= 3 and len(ys) <= 3
    zs = xs + [0] + ys
    assert zs[len(xs)] == 0
    assert sum(x for x in zs) == sum(x for x in xs) + sum(y for y in ys)
"#;
    let xs = Value::List(["", "a", "b"].map(|s| Value::Text(s.into())).into());
    insta::assert_snapshot!(run_and_check(src, "tags", vec![xs, Value::Text("!".into())]), @r#"
    ["start", "a!", "b!", "end"]
    checks: 4
    "#);
}

#[test]
fn shared_floor() {
    let src = r#"
def pay(p: Int) -> Int:
    rule "contract": return p

def bonus(b: Int) -> Int:
    amount = b + 1
    rule "other" if b == 99: return 100
    rule "contract" if b != 99: return amount

@amends(pay, bonus)
def floor_2077(amount: Int) -> Int:
    rule "2077" if amount < 10, beats "contract":
        minimum = 10
        return minimum

@check
def both(p: Int):
    assert pay(p) >= 10 and bonus(p) >= 10
    assert p < 10 or bonus(p) == p + 1

def total() -> Int:
    return pay(3) + bonus(4)
"#;
    insta::assert_snapshot!(run_and_check(src, "total", vec![]), @r#"
    20
      law.pay(p=3) = 10
        applicable: "contract", "2077"
        by "2077"
      law.bonus(b=4) = 10
        applicable: "contract", "2077"
        by "2077"
    checks: 1
    "#);
}

#[test]
fn brackets_are_unordered_rules() {
    let src = r#"
class Row:
    cite: Text
    upto: Money
    rate: Percent
    replaces: Text

TABLE = [
    Row(cite="a", upto=$28000, rate=23%, replaces="13 b"),
    Row(cite="b", upto=$50000, rate=35%, replaces="top"),
]

def rate(income: Money) -> Percent:
    rule "top": return 43%
    for row in TABLE:
        rule "13 " + row.cite if income <= row.upto, beats row.replaces:
            return row.rate

@check
def edges():
    assert rate($28000) == 23% and rate($50000) == 35% and rate($50001) == 43%

def rates() -> list[Percent]:
    return [rate(i) for i in [$1, $50000, $50001, $1]]
"#;
    insta::assert_snapshot!(run_and_check(src, "rates", vec![]), @r#"
    [23%, 35%, 43%, 23%]
      law.rate(income=1) = 23% (2 calls)
        applicable: "top", "13 a", "13 b"
        by "13 a"
      law.rate(income=50000) = 35%
        applicable: "top", "13 b"
        by "13 b"
      law.rate(income=50001) = 43%
        applicable: "top"
        by "top"
    checks: 1
    "#);
}

#[test]
fn loop_errors() {
    let c = compile_sources(&[("law", r#"
ROWS = ["base", "missing"]
def bad(xs: list[Text]) -> Int:
    for x in xs:
        rule x: return 1

def broken(name: Text) -> Int:
    rule "base": return 2
    for x in ROWS:
        rule "override" if x == name, beats x: return 3

def dynamic(name: Text) -> Int:
    for x in ROWS:
        rule name: return 1
"#)]);
    let errors = c.sources.render(&c.diagnostics);
    insta::assert_snapshot!(errors.lines().map(str::trim_end).collect::<Vec<_>>().join("\n"), @r#"
    [rule] Error: a rule loop needs a module constant of type `list[T]`
       ╭─[ law.stone:4:14 ]
       │
     4 │     for x in xs:
    ───╯
    [rule] Error: a citation must be constant Text, not a local or parameter
        ╭─[ law.stone:14:14 ]
        │
     14 │         rule name: return 1
        │
        ├─[ law.stone:14:14 ]
        │
     13 │     for x in ROWS:
        │     ──────┬──────
        │           ╰──────── row 0
    ────╯
    [rule] Error: no rule "missing" in this rule group
        ╭─[ law.stone:10:45 ]
        │
     10 │         rule "override" if x == name, beats x: return 3
        │
        ├─[ law.stone:10:45 ]
        │
      9 │     for x in ROWS:
        │     ──────┬──────
        │           ╰──────── row 1
        │
        │ Note: rules of `broken`: "base", "override"
    ────╯
    "#);
}

#[test]
fn overlapping_rows_keep_distinct_source_locations() {
    let c = compile_sources(&[("law", r#"
LIMITS = [10, 20]
def amount() -> Int:
    for limit in LIMITS:
        rule "table": return limit
"#)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let p = &c.program;
    let e = eval::call(p, p.find_func("amount").unwrap(), vec![]).unwrap_err();
    let report = analysis::analyze(p, &analysis::Options::default());
    let mut errors = vec![e.diagnostic().clone()];
    errors.extend(report.diagnostics);
    let rendered = c.sources.render(&errors);
    let labels: Vec<_> = rendered.lines().filter_map(|line| line.split_once("row ").map(|(_, text)| text)).collect();
    insta::assert_snapshot!(labels.join("\n"), @r#"
    0: "table" gives 10
    1: "table" gives 20
    0: "table" gives 10
    1: "table" gives 20
    "#);
}
