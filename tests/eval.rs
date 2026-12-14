//! Interpreter tests over hand-built IR (the parser and type checker are developed separately).
//! Helpers at the top build IR tersely: `money("100")`, `bin(Mul, a, b)`, `rule("cite", cond, value)`.

use stone::diag::{FileId, Span};
use stone::eval::{self, EvalError, Evaluator};
use stone::ir::BinOp::*;
use stone::ir::*;
use stone::value::{self, Value};
use num_bigint::BigInt;
use num_rational::BigRational;

// ---------- IR builder ----------

fn sp(start: usize) -> Span {
    Span::new(FileId(0), start, start + 1)
}

fn ex(kind: ExprKind, ty: Type) -> Expr {
    Expr { kind, ty, span: Span::default() }
}

fn at(mut e: Expr, start: usize) -> Expr {
    e.span = sp(start);
    e
}

fn rat(s: &str) -> BigRational {
    value::parse_exact(s).unwrap()
}

fn int(n: i64) -> Expr {
    ex(ExprKind::Lit(Lit::Int(BigInt::from(n))), Type::Int)
}

fn num(s: &str) -> Expr {
    ex(ExprKind::Lit(Lit::Num(rat(s))), Type::Number)
}

fn money(s: &str) -> Expr {
    ex(ExprKind::Lit(Lit::Num(rat(s))), Type::Money)
}

/// `pct("24")` is `24%`.
fn pct(s: &str) -> Expr {
    ex(ExprKind::Lit(Lit::Num(rat(s) / rat("100"))), Type::Percent)
}

fn text(s: &str) -> Expr {
    ex(ExprKind::Lit(Lit::Text(s.into())), Type::Text)
}

fn date(y: i64, m: u32, d: u32) -> Expr {
    ex(ExprKind::Lit(Lit::Date(value::days_from_civil(y, m, d))), Type::Date)
}

fn to_num(e: Expr) -> Expr {
    ex(ExprKind::IntToNum(Box::new(e)), Type::Number)
}

fn local(id: u32, ty: Type) -> Expr {
    ex(ExprKind::Local(LocalId(id)), ty)
}

fn opt(t: Type) -> Type {
    Type::Optional(Box::new(t))
}

fn list_ty(t: Type) -> Type {
    Type::List(Box::new(t))
}

fn dict_ty(k: Type, v: Type) -> Type {
    Type::Dict(Box::new(k), Box::new(v))
}

/// Result type per the unit table in docs/spec.md section 3.
fn bin(op: BinOp, l: Expr, r: Expr) -> Expr {
    use Type::*;
    let ty = match (op, &l.ty, &r.ty) {
        (And | Or | Eq | Ne | Lt | Le | Gt | Ge, _, _) => Bool,
        (Add | Sub, Date, Date) => Int,
        (Add | Sub, Date, Int) => Date,
        (Div, Money, Money) => Number,
        (Mul, Money, _) | (Mul, _, Money) | (Div, Money, _) => Money,
        (Mul, Percent, _) | (Mul, _, Percent) | (Div, Percent, _) => Percent,
        (Div, _, _) => Number,
        (_, Int, Int) => Int,
        (_, Int, t) | (_, t, _) => t.clone(),
    };
    ex(ExprKind::Binary { op, lhs: Box::new(l), rhs: Box::new(r) }, ty)
}

fn neg(e: Expr) -> Expr {
    let ty = e.ty.clone();
    ex(ExprKind::Unary { op: UnOp::Neg, expr: Box::new(e) }, ty)
}

fn builtin(op: Builtin, args: Vec<Expr>, ty: Type) -> Expr {
    ex(ExprKind::Builtin { op, args }, ty)
}

fn call(func: FuncId, args: Vec<Expr>, ty: Type) -> Expr {
    ex(ExprKind::Call { func, args }, ty)
}

fn field(base: Expr, index: u32, ty: Type) -> Expr {
    ex(ExprKind::Field { base: Box::new(base), index }, ty)
}

fn list(items: Vec<Expr>, elem: Type) -> Expr {
    ex(ExprKind::List(items), list_ty(elem))
}

fn ret(e: Expr) -> Stmt {
    Stmt::Return(e)
}

fn rule(cite: &str, cond: Option<Expr>, value: Expr) -> Rule {
    Rule { cite: cite.into(), cond, is_else: false, beats: vec![], quote: None, body: vec![ret(value)], origin: "test".into(), expects: vec![], span: Span::default() }
}

fn group(rules: Vec<Rule>) -> Stmt {
    Stmt::Rules(RuleGroup { rules, span: sp(0) })
}

#[derive(Default)]
struct P(Program);

impl P {
    fn record(&mut self, name: &str, fields: Vec<(&str, Type)>) -> RecordId {
        let fields = fields.into_iter().map(|(n, t)| (n.to_string(), t)).collect();
        self.0.records.push(RecordInfo { name: name.into(), qualified: format!("test.{name}"), fields, invariants: vec![], span: Span::default() });
        RecordId(self.0.records.len() as u32 - 1)
    }

    fn enum_(&mut self, name: &str, variants: &[&str]) -> EnumId {
        let variants = variants.iter().map(|v| v.to_string()).collect();
        self.0.enums.push(EnumInfo { name: name.into(), qualified: format!("test.{name}"), variants, span: Span::default() });
        EnumId(self.0.enums.len() as u32 - 1)
    }

    fn constant(&mut self, name: &str, value: Expr) -> ConstId {
        let ty = value.ty.clone();
        self.0.consts.push(ConstInfo { name: name.into(), qualified: format!("test.{name}"), ty, value, expects: vec![], span: Span::default() });
        ConstId(self.0.consts.len() as u32 - 1)
    }

    /// Id the next `func` call will get, for recursive bodies.
    fn next_func(&self) -> FuncId {
        FuncId(self.0.funcs.len() as u32)
    }

    /// The first `params` of `locals` are the parameters.
    fn func(&mut self, name: &str, locals: Vec<(&str, Type)>, params: usize, ret: Type, body: Block) -> FuncId {
        let id = self.next_func();
        let locals: Vec<Local> = locals.into_iter().map(|(n, t)| Local { name: n.into(), ty: t, span: Span::default() }).collect();
        let is_check = ret == Type::Unit;
        self.0.funcs.push(Func {
            id,
            name: name.into(),
            qualified: format!("test.{name}"),
            module: 0,
            doc: None,
            params: (0..params as u32).map(LocalId).collect(),
            locals,
            ret,
            body,
            is_check,
            invariant: None,
            is_amendment: false,
            in_force: Window::default(),
            versions: vec![],
            expects: vec![],
            span: sp(900),
        });
        id
    }

    /// Run `f` on JSON facts: the value as JSON and the readable trace, or the rendered error.
    fn run(&self, f: FuncId, facts: serde_json::Value) -> String {
        let args = match value::args_from_json(&self.0, f, &facts) {
            Ok(args) => args,
            Err(e) => return format!("input error: {e}"),
        };
        match eval::call(&self.0, f, args) {
            Ok((v, trace)) => {
                let out = value::to_json(&self.0, &self.0.func(f).ret, &v);
                format!("{out}\n{}", eval::render_trace(&self.0, &trace)).trim_end().to_string()
            }
            Err(e) => show_err(&e),
        }
    }
}

fn show_err(e: &EvalError) -> String {
    let d = e.diagnostic();
    let mut out = format!("{d}");
    for (span, label) in &d.labels {
        if !label.is_empty() {
            out.push_str(&format!("\n  at {}: {label}", span.start));
        }
    }
    for note in &d.notes {
        out.push_str(&format!("\n  = {note}"));
    }
    out
}

/// Evaluate each expression in its own zero-parameter function and print `label = value`.
fn table(cases: Vec<(&str, Expr)>) -> String {
    let mut p = P::default();
    let funcs: Vec<(String, FuncId, Type)> = cases
        .into_iter()
        .map(|(label, e)| {
            let ty = e.ty.clone();
            (label.to_string(), p.func("f", vec![], 0, ty.clone(), vec![ret(e)]), ty)
        })
        .collect();
    let lines: Vec<String> = funcs
        .iter()
        .map(|(label, f, ty)| match eval::call(&p.0, *f, vec![]) {
            Ok((v, _)) => format!("{label} = {}", value::format_value(&p.0, ty, &v)),
            Err(e) => format!("{label} -> {}", show_err(&e)),
        })
        .collect();
    format!("\n{}", lines.join("\n"))
}

// ---------- tests ----------

/// The Art. 77 TUIR example from docs/spec.md.
#[test]
fn ires_rate_with_beats_and_quotes() {
    let mut p = P::default();
    let company = p.record("Company", vec![("net_income", Type::Money), ("financial_intermediary", Type::Bool)]);
    let c = || local(0, Type::Record(company));
    let rate = p.func(
        "ires_rate",
        vec![("c", Type::Record(company))],
        1,
        Type::Percent,
        vec![group(vec![
            Rule { quote: Some("con l'aliquota del 24 per cento".into()), ..rule("77.1", None, pct("24")) },
            Rule { beats: vec![0], ..rule("L. 208/2015, 1.65", Some(field(c(), 1, Type::Bool)), pct("27.5")) },
        ])],
    );
    let ires = p.func(
        "ires",
        vec![("c", Type::Record(company))],
        1,
        Type::Money,
        vec![ret(bin(Mul, call(rate, vec![c()], Type::Percent), field(c(), 0, Type::Money)))],
    );
    let plain = serde_json::json!({ "c": { "net_income": "1000000", "financial_intermediary": false } });
    let bank = serde_json::json!({ "c": { "net_income": 1000000.5, "financial_intermediary": true } });
    insta::assert_snapshot!(p.run(ires, plain), @r#"
    "240000"
    test.ires_rate(c=Company(net_income=1000000, financial_intermediary=False)) = 24%
      applicable: "77.1"
      by "77.1": "con l'aliquota del 24 per cento"
    "#);
    insta::assert_snapshot!(p.run(ires, bank.clone()), @r#"
    "275000.1375"
    test.ires_rate(c=Company(net_income=1000000.5, financial_intermediary=True)) = 27.5%
      applicable: "77.1", "L. 208/2015, 1.65"
      by "L. 208/2015, 1.65"
    "#);
    let args = value::args_from_json(&p.0, rate, &bank).unwrap();
    let (_, trace) = eval::call(&p.0, rate, args).unwrap();
    insta::assert_snapshot!(serde_json::to_string_pretty(&eval::trace_to_json(&p.0, &trace)).unwrap(), @r#"
    [
      {
        "applicable": [
          "77.1",
          "L. 208/2015, 1.65"
        ],
        "args": {
          "c": {
            "financial_intermediary": true,
            "net_income": "1000000.5"
          }
        },
        "count": 1,
        "depth": 0,
        "func": "test.ires_rate",
        "value": "27.5%",
        "winners": [
          {
            "cite": "L. 208/2015, 1.65",
            "quote": null
          }
        ]
      }
    ]
    "#);
}

/// beats, same-value overlap, gap and conflict in one group.
#[test]
fn rule_group_outcomes() {
    let mut p = P::default();
    let x = || local(0, Type::Int);
    let between = |lo: i64, hi: i64| bin(And, bin(Ge, x(), int(lo)), bin(Lt, x(), int(hi)));
    let classify = p.func(
        "classify",
        vec![("x", Type::Int)],
        1,
        Type::Int,
        vec![group(vec![
            Rule { span: sp(10), ..rule("low", Some(between(0, 10)), int(1)) },
            Rule { span: sp(20), ..rule("overlap", Some(between(5, 10)), int(1)) },
            Rule { span: sp(30), ..rule("mid", Some(between(10, 100)), int(2)) },
            Rule { span: sp(40), beats: vec![2], ..rule("high", Some(bin(Ge, x(), int(50))), int(3)) },
            Rule { span: sp(50), ..rule("huge", Some(bin(Ge, x(), int(1000))), int(4)) },
        ])],
    );
    let out: Vec<String> = [-1, 3, 7, 20, 60, 2000].iter().map(|n| format!("x = {n}: {}", p.run(classify, serde_json::json!({ "x": n })))).collect();
    insta::assert_snapshot!(out.join("\n"), @r#"
    x = -1: error[gap]: no rule of `classify` applies
      = rules did not apply:
      "low": x >= 0 -> -1 >= 0 is False
      "overlap": x >= 5 -> -1 >= 5 is False
      "mid": x >= 10 -> -1 >= 10 is False
      "high": x >= 50 -> -1 >= 50 is False
      "huge": x >= 1000 -> -1 >= 1000 is False
      = arguments: x = -1
    x = 3: 1
    test.classify(x=3) = 1
      applicable: "low"
      by "low"
    x = 7: 1
    test.classify(x=7) = 1
      applicable: "low", "overlap"
      by "low"
      by "overlap"
    x = 20: 2
    test.classify(x=20) = 2
      applicable: "mid"
      by "mid"
    x = 60: 3
    test.classify(x=60) = 3
      applicable: "mid", "high"
      by "high"
    x = 2000: error[conflict]: rules of `classify` give different values: "high" gives 3, "huge" gives 4
      at 40: "high" gives 3
      at 50: "huge" gives 4
      = arguments: x = 2000
    "#);
}

#[test]
fn else_rule_and_beats_cycle() {
    let mut p = P::default();
    let x = || local(0, Type::Int);
    let rate = p.func(
        "rate",
        vec![("x", Type::Int)],
        1,
        Type::Percent,
        vec![group(vec![
            rule("special", Some(bin(Eq, x(), int(1))), pct("10")),
            Rule { is_else: true, ..rule("default", None, pct("5")) },
        ])],
    );
    let cycle = p.func(
        "cycle",
        vec![("x", Type::Int)],
        1,
        Type::Int,
        vec![group(vec![Rule { beats: vec![1], ..rule("a", None, int(1)) }, Rule { beats: vec![0], ..rule("b", None, int(2)) }])],
    );
    let out = [p.run(rate, serde_json::json!({ "x": 1 })), p.run(rate, serde_json::json!({ "x": 2 })), p.run(cycle, serde_json::json!({ "x": 0 }))];
    insta::assert_snapshot!(out.join("\n"), @r#"
    "10%"
    test.rate(x=1) = 10%
      applicable: "special"
      by "special"
    "5%"
    test.rate(x=2) = 5%
      applicable: "default"
      by "default"
    error[conflict]: every applicable rule of `cycle` is beaten by another
      at 0: "a" applies and is beaten
      at 0: "b" applies and is beaten
      = beating cycle: "a" beats "b", "b" beats "a"
      = arguments: x = 0
    "#);
}

#[test]
fn units_dates_and_builtins() {
    use Builtin::*;
    let out = table(vec![
        ("$1000 * 24%", bin(Mul, money("1000"), pct("24"))),
        ("24% * $1000.50", bin(Mul, pct("24"), money("1000.50"))),
        ("12% * 2", bin(Mul, pct("12"), int(2))),
        ("12% / 3", bin(Div, pct("12"), int(3))),
        ("7 / 2", bin(Div, int(7), int(2))),
        ("1 / 3", bin(Div, int(1), int(3))),
        ("$10 / $4", bin(Div, money("10"), money("4"))),
        ("$10 / 4", bin(Div, money("10"), int(4))),
        ("1.5 + 2", bin(Add, num("1.5"), to_num(int(2)))),
        ("2 * 3 - 10", bin(Sub, bin(Mul, int(2), int(3)), int(10))),
        ("-$5", neg(money("5"))),
        ("date(2024, 2, 28) + 2", bin(Add, date(2024, 2, 28), int(2))),
        ("date(2025, 3, 1) - 1", bin(Sub, date(2025, 3, 1), int(1))),
        ("date(2025, 1, 1) - date(2024, 1, 1)", bin(Sub, date(2025, 1, 1), date(2024, 1, 1))),
        ("date(2025, 4, 15) > date(2025, 1, 1)", bin(Gt, date(2025, 4, 15), date(2025, 1, 1))),
        ("year/month/day(date(2024, 2, 29))", list(vec![
            builtin(Year, vec![date(2024, 2, 29)], Type::Int),
            builtin(Month, vec![date(2024, 2, 29)], Type::Int),
            builtin(Day, vec![date(2024, 2, 29)], Type::Int),
        ], Type::Int)),
        ("floor(7 / 2)", builtin(Floor, vec![bin(Div, int(7), int(2))], Type::Int)),
        ("ceil(-7 / 2)", builtin(Ceil, vec![bin(Div, neg(int(7)), int(2))], Type::Int)),
        ("floor($10.75)", builtin(Floor, vec![money("10.75")], Type::Money)),
        ("ceil($10.25)", builtin(Ceil, vec![money("10.25")], Type::Money)),
        ("round(2.5, 0)", builtin(Round, vec![num("2.5"), int(0)], Type::Number)),
        ("round(-2.5, 0)", builtin(Round, vec![num("-2.5"), int(0)], Type::Number)),
        ("round(1.005, 2)", builtin(Round, vec![num("1.005"), int(2)], Type::Number)),
        ("round($1234.5, -2)", builtin(Round, vec![money("1234.5"), int(-2)], Type::Money)),
        ("round(1250, -2)", builtin(Round, vec![int(1250), int(-2)], Type::Int)),
        ("abs(-$5)", builtin(Abs, vec![neg(money("5"))], Type::Money)),
        ("min(3, 1, 2)", builtin(Min, vec![int(3), int(1), int(2)], Type::Int)),
        ("max($1, $2.5)", builtin(Max, vec![money("1"), money("2.5")], Type::Money)),
        ("len([1, 2, 3])", builtin(Len, vec![list(vec![int(1), int(2), int(3)], Type::Int)], Type::Int)),
        ("range(2, 5)", builtin(Range, vec![int(2), int(5)], list_ty(Type::Int))),
        ("range(5, 2)", builtin(Range, vec![int(5), int(2)], list_ty(Type::Int))),
        ("1 < 2 and 2 <= 2", bin(And, bin(Lt, int(1), int(2)), bin(Le, int(2), int(2)))),
        ("must(...)", builtin(Must, vec![text("seller"), text("deliver the goods"), ex(ExprKind::Some(Box::new(date(2025, 6, 30))), opt(Type::Date)), ex(ExprKind::Some(Box::new(money("500"))), opt(Type::Money))], Type::Norm)),
        ("may(...)", builtin(May, vec![text("buyer"), text("inspect")], Type::Norm)),
        ("1 / 0", at(bin(Div, int(1), int(0)), 7)),
        ("$1 / 0.0", bin(Div, money("1"), num("0"))),
        ("date(9999, 12, 31) + 1", bin(Add, date(9999, 12, 31), int(1))),
        ("range(0, 10**7)", builtin(Range, vec![int(0), int(10_000_000)], list_ty(Type::Int))),
    ]);
    insta::assert_snapshot!(out, @r#"

    $1000 * 24% = 240
    24% * $1000.50 = 240.12
    12% * 2 = 24%
    12% / 3 = 4%
    7 / 2 = 3.5
    1 / 3 = 1/3
    $10 / $4 = 2.5
    $10 / 4 = 2.5
    1.5 + 2 = 3.5
    2 * 3 - 10 = -4
    -$5 = -5
    date(2024, 2, 28) + 2 = 2024-03-01
    date(2025, 3, 1) - 1 = 2025-02-28
    date(2025, 1, 1) - date(2024, 1, 1) = 366
    date(2025, 4, 15) > date(2025, 1, 1) = True
    year/month/day(date(2024, 2, 29)) = [2024, 2, 29]
    floor(7 / 2) = 3
    ceil(-7 / 2) = -3
    floor($10.75) = 10
    ceil($10.25) = 11
    round(2.5, 0) = 3
    round(-2.5, 0) = -3
    round(1.005, 2) = 1.01
    round($1234.5, -2) = 1200
    round(1250, -2) = 1300
    abs(-$5) = 5
    min(3, 1, 2) = 1
    max($1, $2.5) = 2.5
    len([1, 2, 3]) = 3
    range(2, 5) = [2, 3, 4]
    range(5, 2) = []
    1 < 2 and 2 <= 2 = True
    must(...) = must("seller", "deliver the goods", by=2025-06-30, else_=500)
    may(...) = may("buyer", "inspect")
    1 / 0 -> error[division]: division by zero
      = division: 1 / 0
    $1 / 0.0 -> error[division]: division by zero
      = division: $1 / 0
    date(9999, 12, 31) + 1 -> error[date]: date out of range (years -9999 to 9999)
      = date out of range: 9999-12-31 + 1 days leaves years -9999..=9999
    range(0, 10**7) -> error[range]: range(0, 10000000) has more than 1000000 elements
    "#);
}

#[test]
fn match_optional_and_enum() {
    let mut p = P::default();
    let filing = p.enum_("Filing", &["JOINT", "SINGLE", "SEPARATE"]);
    // def f(x: Optional[Int], k: Filing) -> Int
    let body = vec![Stmt::Match {
        scrutinee: local(0, opt(Type::Int)),
        span: Span::default(),
        arms: vec![
            Arm { patterns: vec![Pat::None], body: vec![ret(int(0))], span: Span::default() },
            Arm {
                patterns: vec![Pat::Some(LocalId(2))],
                span: Span::default(),
                body: vec![Stmt::Match {
                    scrutinee: local(1, Type::Enum(filing)),
                    span: Span::default(),
                    arms: vec![
                        Arm { patterns: vec![Pat::Variant(filing, 0)], body: vec![ret(bin(Mul, local(2, Type::Int), int(2)))], span: Span::default() },
                        Arm { patterns: vec![Pat::Wildcard], body: vec![ret(local(2, Type::Int))], span: Span::default() },
                    ],
                }],
            },
        ],
    }];
    let f = p.func("f", vec![("x", opt(Type::Int)), ("k", Type::Enum(filing)), ("y", Type::Int)], 2, Type::Int, body);
    let out = [
        p.run(f, serde_json::json!({ "x": null, "k": "JOINT" })),
        p.run(f, serde_json::json!({ "x": 21, "k": "JOINT" })),
        p.run(f, serde_json::json!({ "x": 21, "k": "Filing.SEPARATE" })),
    ];
    insta::assert_snapshot!(out.join("\n"), @"
    0
    42
    21
    ");
}

#[test]
fn aggregates() {
    let mut p = P::default();
    let loss = p.record("Loss", vec![("amount", Type::Money), ("deductible", Type::Bool)]);
    let losses_ty = list_ty(Type::Record(loss));
    let item = || local(1, Type::Record(loss));
    let deductible = || Some(Box::new(field(item(), 1, Type::Bool)));
    let agg = |agg: Agg, cond: Option<Box<Expr>>, elem: Expr, ty: Type| {
        ex(ExprKind::Aggregate { agg, iter: stone::ir::Iter::Single { var: LocalId(1), iter: Box::new(local(0, losses_ty.clone())) }, cond, elem: Box::new(elem) }, ty)
    };
    let amount = || field(item(), 0, Type::Money);
    let cases: Vec<(&str, Expr)> = vec![
        ("sum deductible", agg(Agg::Sum, deductible(), amount(), Type::Money)),
        ("sum all", agg(Agg::Sum, None, amount(), Type::Money)),
        ("count deductible", agg(Agg::Count, deductible(), item(), Type::Int)),
        ("any over $100", agg(Agg::Any, None, bin(Gt, amount(), money("100")), Type::Bool)),
        ("all deductible", agg(Agg::All, None, field(item(), 1, Type::Bool), Type::Bool)),
        ("min", agg(Agg::Min, None, amount(), Type::Money)),
        ("max deductible", agg(Agg::Max, deductible(), amount(), Type::Money)),
    ];
    let funcs: Vec<(&str, FuncId)> = cases
        .into_iter()
        .map(|(label, e)| {
            let ty = e.ty.clone();
            (label, p.func("agg", vec![("losses", losses_ty.clone()), ("l", Type::Record(loss))], 1, ty, vec![ret(e)]))
        })
        .collect();
    let some = serde_json::json!({ "losses": [
        { "amount": "120.50", "deductible": true },
        { "amount": 80, "deductible": false },
        { "amount": "30", "deductible": true },
    ] });
    let none = serde_json::json!({ "losses": [] });
    let mut out = vec![];
    for (facts_label, facts) in [("3 losses", &some), ("no losses", &none)] {
        for (label, f) in &funcs {
            out.push(format!("{facts_label}, {label}: {}", p.run(*f, facts.clone())));
        }
    }
    insta::assert_snapshot!(out.join("\n"), @r#"
    3 losses, sum deductible: "150.5"
    3 losses, sum all: "230.5"
    3 losses, count deductible: 2
    3 losses, any over $100: true
    3 losses, all deductible: false
    3 losses, min: "30"
    3 losses, max deductible: "120.5"
    no losses, sum deductible: "0"
    no losses, sum all: "0"
    no losses, count deductible: 0
    no losses, any over $100: false
    no losses, all deductible: true
    no losses, min: error[empty]: min of an empty sequence
    no losses, max deductible: error[empty]: max of an empty sequence
    "#);
}

#[test]
fn index_assert_and_assume_errors() {
    let mut p = P::default();
    // def f(xs: list[Int], d: dict[Int, Money]) -> Money: return d[xs[1]]
    let xs = local(0, list_ty(Type::Int));
    let d = local(1, dict_ty(Type::Int, Type::Money));
    let xs1 = at(ex(ExprKind::Index { base: Box::new(xs), index: Box::new(int(1)) }, Type::Int), 11);
    let lookup = at(ex(ExprKind::Index { base: Box::new(d), index: Box::new(xs1) }, Type::Money), 22);
    let f = p.func("f", vec![("xs", list_ty(Type::Int)), ("d", dict_ty(Type::Int, Type::Money))], 2, Type::Money, vec![ret(lookup)]);
    // @check def c(x: Int): assume x > 0; assert x < 10
    let x = || local(0, Type::Int);
    let check = p.func(
        "c",
        vec![("x", Type::Int)],
        1,
        Type::Unit,
        vec![Stmt::Assume { cond: bin(Gt, x(), int(0)), message: None, span: sp(33) }, Stmt::Assert { cond: bin(Lt, x(), int(10)), message: None, span: sp(44) }],
    );
    let show = |s: String| s.replace('\n', " | ");
    let out = [
        p.run(f, serde_json::json!({ "xs": [7, 2024], "d": { "2024": "99.90" } })),
        p.run(f, serde_json::json!({ "xs": [7, 2024], "d": [[2024, "5"]] })),
        p.run(f, serde_json::json!({ "xs": [7], "d": {} })),
        p.run(f, serde_json::json!({ "xs": [7, 2023], "d": { "2024": 1 } })),
        p.run(check, serde_json::json!({ "x": 5 })),
        p.run(check, serde_json::json!({ "x": 20 })),
        p.run(check, serde_json::json!({ "x": -1 })),
    ]
    .map(show);
    insta::assert_snapshot!(out.join("\n"), @r#"
    "99.9"
    "5"
    error[missing-key]: index 1 is out of range for a list of length 1
    error[missing-key]: key 2023 is missing |   = available keys: 2024
    null
    error[assert]: assertion failed |   = failed: x < 10 -> 20 < 10 is False
    error[assume]: assumption violated |   = failed: x > 0 -> -1 > 0 is False
    "#);
    let err = eval::call(&p.0, check, vec![Value::Int(20.into())]).unwrap_err();
    assert_eq!(err.diagnostic().labels[0].0, sp(44));
    let err = eval::call(&p.0, f, vec![Value::List(vec![Value::Int(1.into())]), Value::Dict(vec![])]).unwrap_err();
    assert_eq!(err.diagnostic().labels[0].0, sp(11));
}

/// `amount(year)` is 101% of the previous year's amount, $1000 up to 2020.
#[test]
fn recursion_on_previous_year() {
    let mut p = P::default();
    let me = p.next_func();
    let year = || local(0, Type::Int);
    let amount = p.func(
        "amount",
        vec![("year", Type::Int)],
        1,
        Type::Money,
        vec![group(vec![
            rule("base", Some(bin(Le, year(), int(2020))), money("1000")),
            rule("growth", Some(bin(Gt, year(), int(2020))), bin(Mul, call(me, vec![bin(Sub, year(), int(1))], Type::Money), pct("101"))),
        ])],
    );
    insta::assert_snapshot!(p.run(amount, serde_json::json!({ "year": 2023 })), @r#"
    "1030.301"
    test.amount(year=2023) = 1030.301
      applicable: "growth"
      by "growth"
      test.amount(year=2022) = 1020.1
        applicable: "growth"
        by "growth"
        test.amount(year=2021) = 1010
          applicable: "growth"
          by "growth"
          test.amount(year=2020) = 1000
            applicable: "base"
            by "base"
    "#);
}

#[test]
fn recursion_limit() {
    let c = stone::compile_sources(&[("law", r#"
def depth(n: Int) -> Int:
    rule "recurse" if n > 0:
        return depth(n - 1) + 1
    rule "base" else:
        return 0
"#)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let f = c.program.find_func("depth").unwrap();
    let deepest = eval::MAX_DEPTH - 1;
    let (v, _) = eval::call(&c.program, f, vec![Value::Int(deepest.into())]).unwrap();
    assert_eq!(v, Value::Int(deepest.into()));
    let err = eval::call(&c.program, f, vec![Value::Int(eval::MAX_DEPTH.into())]).unwrap_err();
    insta::assert_snapshot!(format!("[{}] {}", err.diagnostic().code, err.diagnostic().message), @"[recursion] recursion deeper than 1024 calls (in `law.depth`)");
}

#[test]
fn money_input_and_display() {
    let c = stone::compile_sources(&[("law", r#"
class Result:
    unrounded: Money
    down: Money
    up: Money
    numeric: Number

def split(x: Money) -> Result:
    rule "portion":
        return Result(unrounded=x / 3, down=floor(x / 3, 2), up=ceil(x / 3, 2), numeric=floor(-1.245, 2))
"#)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let f = c.program.find_func("split").unwrap();
    let subcent: serde_json::Value = serde_json::from_str(r#"{"x":0.0100000000000000001}"#).unwrap();
    let bad = value::args_from_json(&c.program, f, &subcent).unwrap_err();
    let args = value::args_from_json(&c.program, f, &serde_json::json!({"x": "692.00"})).unwrap();
    let (v, trace) = eval::call(&c.program, f, args).unwrap();
    let json = value::to_json(&c.program, &c.program.func(f).ret, &v);
    insta::assert_snapshot!(format!("{bad}\n{json}\n{}", eval::render_trace(&c.program, &trace)), @r#"
    x: Money inputs must be in whole cents
    {"down":"230.66","numeric":"-1.25","unrounded":"230.67 (692/3)","up":"230.67"}
    law.split(x=692) = Result(unrounded=230.67 (692/3), down=230.66, up=230.67, numeric=-1.25)
      applicable: "portion"
      by "portion"
    "#);
}

/// Trace indentation counts rule groups, not calls: a group reached through a function without
/// rules (`fees`) is a child of the nearest group above it. A repeated call keeps the depth of
/// the line where it is shown (its first call), so it never moves under an unrelated line.
#[test]
fn trace_depth_skips_functions_without_rules() {
    let c = stone::compile_sources(&[("law", r#"
def item(x: Int) -> Int:
    rule "item":
        return x

def fee(x: Int) -> Int:
    rule "fee":
        return x * 10

def fees(n: Int) -> Int:
    return fee(n)

def kept(n: Int) -> Int:
    rule "kept":
        return item(1) + item(2) + fees(n)

def settle(n: Int) -> Int:
    return kept(n) + item(2)
"#)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let f = c.program.find_func("settle").unwrap();
    let (_, trace) = eval::call(&c.program, f, vec![Value::Int(BigInt::from(3))]).unwrap();
    insta::assert_snapshot!(eval::render_trace(&c.program, &trace), @r#"
    law.kept(n=3) = 33
      applicable: "kept"
      by "kept"
      law.item(x=1) = 1
        applicable: "item"
        by "item"
      law.item(x=2) = 2 (2 calls)
        applicable: "item"
        by "item"
      law.fee(x=3) = 30
        applicable: "fee"
        by "fee"
    "#);
}

/// Constants are computed once; a rule group behind a constant shows up once in the trace.
#[test]
fn constants_are_memoized() {
    let mut p = P::default();
    let base = p.func("base", vec![], 0, Type::Money, vec![group(vec![rule("base", None, money("100"))])]);
    let rate = p.constant("RATE", pct("24"));
    let double = p.constant("DOUBLE", bin(Mul, ex(ExprKind::Const(rate), Type::Percent), int(2)));
    let base_c = p.constant("BASE", call(base, vec![], Type::Money));
    let c = |id: ConstId, ty: Type| ex(ExprKind::Const(id), ty);
    let f = p.func(
        "f",
        vec![],
        0,
        Type::Money,
        vec![ret(bin(Mul, bin(Add, c(base_c, Type::Money), c(base_c, Type::Money)), c(double, Type::Percent)))],
    );
    let mut ev = Evaluator::new(&p.0);
    let (v, trace) = ev.call(f, vec![]).unwrap();
    insta::assert_snapshot!(format!("{}\n{}", value::format_value(&p.0, &Type::Money, &v), eval::render_trace(&p.0, &trace)), @r#"
    96
    test.base() = 100
      applicable: "base"
      by "base"
    "#);
    let (_, again) = ev.call(f, vec![]).unwrap();
    assert!(again.groups.is_empty(), "BASE is memoized across calls");
    assert_eq!(eval::constant(&p.0, double).unwrap(), Value::Num(rat("0.48")));
}

#[test]
fn json_round_trip() {
    let mut p = P::default();
    let filing = p.enum_("Filing", &["JOINT", "SINGLE"]);
    let person = p.record("Person", vec![("name", Type::Text), ("born", Type::Date)]);
    let taxpayer = p.record(
        "Taxpayer",
        vec![
            ("filing", Type::Enum(filing)),
            ("married", Type::Bool),
            ("kids", Type::Int),
            ("magi", Type::Money),
            ("rate", Type::Percent),
            ("factor", Type::Number),
            ("spouse", opt(Type::Record(person))),
            ("guardian", opt(Type::Record(person))),
            ("revenue", dict_ty(Type::Int, Type::Money)),
            ("by_date", dict_ty(Type::Date, Type::Int)),
            ("losses", list_ty(Type::Money)),
        ],
    );
    let ty = Type::Record(taxpayer);
    let id = p.func("id", vec![("t", ty.clone())], 1, ty.clone(), vec![ret(local(0, ty.clone()))]);
    let facts = serde_json::json!({ "t": {
        "filing": "JOINT",
        "married": true,
        "kids": 2,
        "magi": "123456789012345678901234.56",
        "rate": "24%",
        "factor": 1.5e2,
        "spouse": { "name": "Ada", "born": "1990-02-28" },
        "guardian": null,
        "revenue": { "2024": 10, "2025": "0.33" },
        "by_date": [["2025-04-15", 1]],
        "losses": [0.1, "2.50"],
    } });
    let args = value::args_from_json(&p.0, id, &facts).unwrap();
    let (v, _) = eval::call(&p.0, id, args.clone()).unwrap();
    let out = value::to_json(&p.0, &ty, &v);
    insta::assert_snapshot!(serde_json::to_string_pretty(&out).unwrap(), @r#"
    {
      "by_date": [
        [
          "2025-04-15",
          1
        ]
      ],
      "factor": "150",
      "filing": "JOINT",
      "guardian": null,
      "kids": 2,
      "losses": [
        "0.1",
        "2.5"
      ],
      "magi": "123456789012345678901234.56",
      "married": true,
      "rate": "24%",
      "revenue": {
        "2024": "10",
        "2025": "0.33"
      },
      "spouse": {
        "born": "1990-02-28",
        "name": "Ada"
      }
    }
    "#);
    assert_eq!(value::from_json(&p.0, &ty, &out).unwrap(), args[0], "to_json output reads back to the same value");

    let norm = p.func(
        "duty",
        vec![],
        0,
        Type::Norm,
        vec![ret(builtin(Builtin::MustNot, vec![text("tenant"), text("sublet"), ex(ExprKind::NoneLit, opt(Type::Date)), ex(ExprKind::Some(Box::new(money("200"))), opt(Type::Money))], Type::Norm))],
    );
    insta::assert_snapshot!(p.run(norm, serde_json::json!({})), @r#"{"action":"sublet","by":null,"else":"200","kind":"must_not","who":"tenant"}"#);
}

#[test]
fn json_errors_name_the_field() {
    let mut p = P::default();
    let filing = p.enum_("Filing", &["JOINT", "SINGLE"]);
    let taxpayer = p.record(
        "Taxpayer",
        vec![
            ("filing", Type::Enum(filing)),
            ("magi", Type::Money),
            ("kids", Type::Int),
            ("born", Type::Date),
            ("rate", Type::Percent),
            ("revenue", dict_ty(Type::Int, Type::Money)),
            ("losses", list_ty(Type::Money)),
        ],
    );
    let f = p.func("f", vec![("taxpayer", Type::Record(taxpayer))], 1, Type::Bool, vec![ret(ex(ExprKind::Lit(Lit::Bool(true)), Type::Bool))]);
    let good = serde_json::json!({ "filing": "JOINT", "magi": 1, "kids": 0, "born": "2000-01-01", "rate": 0.2, "revenue": {}, "losses": [] });
    let with = |key: &str, v: serde_json::Value| {
        let mut t = good.clone();
        t[key] = v;
        serde_json::json!({ "taxpayer": t })
    };
    let mut missing = good.clone();
    missing.as_object_mut().unwrap().remove("kids");
    let cases = [
        serde_json::json!([1]),
        serde_json::json!({}),
        serde_json::json!({ "taxpayer": good, "extra": 1 }),
        serde_json::json!({ "taxpayer": missing }),
        with("magi", serde_json::json!("lots")),
        with("magi", serde_json::json!(true)),
        with("kids", serde_json::json!(1.5)),
        with("filing", serde_json::json!("MARRIED")),
        with("born", serde_json::json!("2025-02-30")),
        with("rate", serde_json::json!("24 percent")),
        with("revenue", serde_json::json!({ "2024": 1, "next": 2 })),
        with("revenue", serde_json::json!([[2024, 1], [2024, 2]])),
        with("revenue", serde_json::json!([[2024]])),
        with("losses", serde_json::json!([1, "x"])),
        with("nickname", serde_json::json!("Al")),
    ];
    let out: Vec<String> = cases.iter().map(|c| p.run(f, c.clone())).collect();
    insta::assert_snapshot!(out.join("\n"), @r#"
    input error: expected an object that maps parameter names to values
    input error: taxpayer: missing
    input error: extra: unknown parameter (`f` takes: taxpayer)
    input error: taxpayer.kids: missing
    input error: taxpayer.magi: expected a number or a string with an exact decimal
    input error: taxpayer.magi: expected a number or a string with an exact decimal
    input error: taxpayer.kids: expected an integer
    input error: taxpayer.filing: expected one of JOINT, SINGLE
    input error: taxpayer.born: expected a date like "2025-04-15"
    input error: taxpayer.rate: expected a fraction like 0.24 or a string like "24%"
    input error: taxpayer.revenue[next]: expected an integer
    input error: taxpayer.revenue: duplicate key 2024
    input error: taxpayer.revenue[0]: expected a [key, value] pair
    input error: taxpayer.losses[1]: expected a number or a string with an exact decimal
    input error: taxpayer.nickname: unknown field (Taxpayer has: filing, magi, kids, born, rate, revenue, losses)
    "#);
}
