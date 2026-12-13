use stone::{analysis, compile_sources, eval, value::Value};

fn run_and_check(src: &str, name: &str, args: Vec<Value>) -> String {
    let c = compile_sources(&[("law", src)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let p = &c.program;
    let (value, trace) = eval::call(p, p.find_func(name).unwrap(), args).unwrap();
    let report = analysis::analyze(p, &analysis::Options::default());
    assert!(report.diagnostics.is_empty(), "{}", c.sources.render(&report.diagnostics));
    let checks = report.findings.iter().filter(|f| f.kind == "check").count();
    format!("{value:?}\n{}checks: {checks}", eval::render_trace(p, &trace))
}

#[test]
fn compact_and_append() {
    let src = r#"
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
    List([Text("start"), Text("a!"), Text("b!"), Text("end")])
    checks: 3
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
    Int(20)
      law.pay = 10
        applicable: "contract", "2077"
        by "2077"
      law.bonus = 10
        applicable: "contract", "2077"
        by "2077"
    checks: 1
    "#);
}
