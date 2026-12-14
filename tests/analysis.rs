//! `stone check` analyses on hand-built IR. Each program carries the `.stone` text its IR stands
//! for, so spans point into real source and diagnostics render like the CLI's.

use stone::analysis::{Options, Status, analyze, render_findings};
use stone::diag::{FileId, SourceMap, Span};
use stone::ir::*;
use num_bigint::BigInt;
use num_rational::BigRational;

#[test]
fn check_fails_on_reachable_callee_errors() {
    let c = stone::compile_sources(&[("law", r#"
def rate(x: Int) -> Int:
    rule "a" if x >= 6: return 1
    rule "b" if x <= 6: return 2

def length(x: Int) -> Int:
    rule "a" if x > 0: return 1
    rule "b" if x < 0: return 2

def lookup(d: dict[Int, Int]) -> Int:
    return d[7]

def positive(x: Int) -> Int:
    assume x > 0
    return x

def indirect(x: Int) -> Int:
    return positive(x)

@check
def conflict(x: Int):
    assume x == 6
    assert rate(x) == 3

@check
def gap(x: Int):
    assume x == 0
    assert length(x) == 3

@check
def missing(d: dict[Int, Int]):
    assert lookup(d) == lookup(d)

@check
def precondition(x: Int):
    assume x == 0
    assert indirect(x) == indirect(x)

@check
def safe(x: Int):
    assume x > 6
    assert rate(x) == 1 and indirect(x) > 0
"#)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let a = analyze(&c.program, &Options::default());
    let checks: Vec<_> = a.findings.into_iter().filter(|f| f.kind == "check").collect();
    insta::assert_snapshot!(render_findings(&checks), @"
    check law.conflict check: failed: x = 6
    check law.gap check: failed: x = 0
    check law.missing check: failed: d = {7: missing}
    check law.precondition check: failed: x = 0
    check law.safe check: proved
    ");
}

#[test]
fn amendment_calls_take_part_in_compile_time_cycles() {
    let c = stone::compile_sources(&[("law", r#"
def a() -> Bool:
    rule "base": return False

def b() -> Bool:
    rule "calls a": return a()

@amends(a)
def amend() -> Bool:
    rule "amendment" if True, beats "base": return b()
"#)]);
    let errors: Vec<_> = c.diagnostics.iter().map(|d| format!("[{}] {}", d.code, d.message)).collect();
    insta::assert_snapshot!(errors.join("\n"), @"[cycle] mutual recursion: `a` -> `b` -> `a`");
}

#[test]
fn dead_norm_rules_and_money_cents() {
    let c = stone::compile_sources(&[("law", r#"
def duty() -> Norm:
    permission = may("party", "pay")
    rule "contract": return permission
    rule "statute" if True, beats "contract": return must("party", "pay")

def fee(x: Money) -> Money:
    rule "fee" if x != €0.01:
        return €1

@check
def is_whole_cent(x: Money):
    assert x <= €0 or x >= €0.01

@check
def directional_rounding(x: Money):
    assume x == -€0.01
    assert floor(x / 3, 2) == -€0.01
    assert ceil(x / 3, 2) == €0
"#)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let a = analyze(&c.program, &Options::default());
    insta::assert_snapshot!(render_findings(&a.findings), @r#"
    conflict law.duty rule group: proved
    gap law.duty rule group: proved
    dead-rule law.duty rule "contract": failed
    dead-rule law.duty rule "statute": proved
    conflict law.fee rule group: proved
    gap law.fee rule group: failed: x = €0.01
    dead-rule law.fee rule "fee": proved
    check law.is_whole_cent check: proved
    check law.directional_rounding check: proved
    "#);
    let d = a.diagnostics.iter().find(|d| d.code == "dead-rule").unwrap();
    insta::assert_snapshot!(&d.labels[0].1, @r#"rule "statute" beats it whenever it applies"#);
}

struct B {
    p: Program,
    src: String,
}

impl B {
    fn new(src: &str) -> B {
        let mut p = Program::default();
        p.modules.push(ModuleInfo { path: "law".into(), doc: None });
        B { p, src: src.to_string() }
    }

    /// Span of `needle`, searched from the first occurrence of `after`.
    fn at(&self, after: &str, needle: &str) -> Span {
        let start = self.src.find(after).unwrap_or_else(|| panic!("{after:?} not in source"));
        let i = start + self.src[start..].find(needle).unwrap_or_else(|| panic!("{needle:?} not in source after {after:?}"));
        Span::new(FileId(0), i, i + needle.len())
    }

    fn enum_(&mut self, name: &str, variants: &[&str]) -> EnumId {
        let span = self.at("", &format!("class {name}"));
        self.p.enums.push(EnumInfo { name: name.into(), qualified: format!("law.{name}"), variants: variants.iter().map(|v| v.to_string()).collect(), span });
        EnumId(self.p.enums.len() as u32 - 1)
    }

    fn record(&mut self, name: &str, fields: &[(&str, Type)]) -> RecordId {
        let span = self.at("", &format!("class {name}"));
        let fields = fields.iter().map(|(n, t)| (n.to_string(), t.clone())).collect();
        self.p.records.push(RecordInfo { name: name.into(), qualified: format!("law.{name}"), fields, invariants: vec![], span });
        RecordId(self.p.records.len() as u32 - 1)
    }

    fn func(&mut self, name: &str, params: &[(&str, Type)], ret: Type) -> FuncId {
        let id = FuncId(self.p.funcs.len() as u32);
        let span = self.at("", &format!("def {name}("));
        let locals = params.iter().map(|(n, t)| Local { name: n.to_string(), ty: t.clone(), span }).collect();
        self.p.funcs.push(Func {
            id,
            name: name.into(),
            qualified: format!("law.{name}"),
            module: 0,
            doc: None,
            params: (0..params.len() as u32).map(LocalId).collect(),
            locals,
            ret,
            body: vec![],
            is_check: false,
            invariant: None,
            is_amendment: false,
            in_force: Window::default(),
            versions: vec![],
            expects: vec![],
            span,
        });
        id
    }

    fn check(&mut self, name: &str, params: &[(&str, Type)]) -> FuncId {
        let id = self.func(name, params, Type::Unit);
        self.p.funcs[id.0 as usize].is_check = true;
        id
    }

    fn local(&mut self, f: FuncId, name: &str, ty: Type) -> LocalId {
        let func = &mut self.p.funcs[f.0 as usize];
        func.locals.push(Local { name: name.into(), ty, span: func.span });
        LocalId(func.locals.len() as u32 - 1)
    }

    fn body(&mut self, f: FuncId, body: Block) {
        self.p.funcs[f.0 as usize].body = body;
    }

    fn rule(&self, func: &str, head: &str, cond: Option<Expr>, beats: &[usize], body: Block) -> Rule {
        let cite = head.split('"').nth(1).unwrap_or_default().to_string();
        let is_else = head.ends_with(" else");
        Rule { cite, cond, is_else, beats: beats.to_vec(), quote: None, body, origin: format!("law.{func}"), expects: vec![], span: self.at(&format!("def {func}("), head) }
    }

    fn group(&self, func: &str, first: &str, last: &str, rules: Vec<Rule>) -> Stmt {
        let span = self.at(&format!("def {func}("), first).to(self.at(&format!("def {func}("), last));
        Stmt::Rules(RuleGroup { rules, span })
    }

    fn run(&self) -> String {
        let analysis = analyze(&self.p, &Options::default());
        let mut sources = SourceMap::default();
        sources.add("law.stone", self.src.clone());
        format!("{}\n{}", render_findings(&analysis.findings), sources.render(&analysis.diagnostics))
    }
}

fn ex(kind: ExprKind, ty: Type) -> Expr {
    Expr { kind, ty, span: Span::default() }
}

fn spanned(mut e: Expr, span: Span) -> Expr {
    e.span = span;
    e
}

fn int(n: i64) -> Expr {
    ex(ExprKind::Lit(Lit::Int(BigInt::from(n))), Type::Int)
}

fn money(n: i64) -> Expr {
    ex(ExprKind::Lit(Lit::Num(BigRational::from_integer(n.into()))), Type::Money)
}

/// `n / d` percent: `pct(275, 10)` is 27.5%.
fn pct(n: i64, d: i64) -> Expr {
    ex(ExprKind::Lit(Lit::Num(BigRational::new(n.into(), (d * 100).into()))), Type::Percent)
}

fn date(y: i64, m: u32, d: u32) -> Expr {
    ex(ExprKind::Lit(Lit::Date(stone::value::days_from_civil(y, m, d))), Type::Date)
}

fn var(i: u32, ty: Type) -> Expr {
    ex(ExprKind::Local(LocalId(i)), ty)
}

fn field(base: Expr, index: u32, ty: Type) -> Expr {
    ex(ExprKind::Field { base: Box::new(base), index }, ty)
}

fn bin(op: BinOp, lhs: Expr, rhs: Expr) -> Expr {
    let ty = match op {
        BinOp::And | BinOp::Or | BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => Type::Bool,
        BinOp::Div => Type::Money,
        _ if lhs.ty == Type::Percent => rhs.ty.clone(),
        _ => lhs.ty.clone(),
    };
    ex(ExprKind::Binary { op, lhs: Box::new(lhs), rhs: Box::new(rhs) }, ty)
}

fn call(f: FuncId, args: Vec<Expr>, ty: Type) -> Expr {
    ex(ExprKind::Call { func: f, args }, ty)
}

fn builtin(op: Builtin, args: Vec<Expr>, ty: Type) -> Expr {
    ex(ExprKind::Builtin { op, args }, ty)
}

fn variant(e: EnumId, i: u32) -> Expr {
    ex(ExprKind::Variant { enum_id: e, index: i }, Type::Enum(e))
}

fn ret(e: Expr) -> Stmt {
    Stmt::Return(e)
}

const COMPANY: &str = "class Company:\n    income: Money\n    financial: Bool\n";

fn company(b: &mut B) -> Type {
    Type::Record(b.record("Company", &[("income", Type::Money), ("financial", Type::Bool)]))
}

#[test]
fn conflict_and_gap_with_witnesses() {
    let src = format!(
        "{COMPANY}
def rate(c: Company) -> Percent:
    rule \"77.1\" if c.income > $100:
        return 24%
    rule \"65\" if c.financial:
        return 27.5%
"
    );
    let mut b = B::new(&src);
    let co = company(&mut b);
    let f = b.func("rate", &[("c", co.clone())], Type::Percent);
    let c = || var(0, co.clone());
    let rules = vec![
        b.rule("rate", "rule \"77.1\" if c.income > $100", Some(bin(BinOp::Gt, field(c(), 0, Type::Money), money(100))), &[], vec![ret(pct(24, 1))]),
        b.rule("rate", "rule \"65\" if c.financial", Some(field(c(), 1, Type::Bool)), &[], vec![ret(pct(275, 10))]),
    ];
    let group = b.group("rate", "rule \"77.1\"", "return 27.5%", rules);
    b.body(f, vec![group]);
    insta::assert_snapshot!(b.run(), @r#"
    conflict law.rate rule group: failed: c = Company(income=$100.01, financial=True)
    gap law.rate rule group: failed: c = Company(income=$0, financial=False)
    dead-rule law.rate rule "77.1": proved
    dead-rule law.rate rule "65": proved

    [conflict] Error: rules of `rate` give different values: "77.1" gives 24%, "65" gives 27.5%
       ╭─[ law.stone:6:5 ]
       │
     6 │     rule "77.1" if c.income > $100:
       │     ───────────────┬───────────────  
       │                    ╰───────────────── these rules
       │                    │                 
       │                    ╰───────────────── "77.1" gives 24%
       │ 
     8 │     rule "65" if c.financial:
       │     ────────────┬───────────  
       │                 ╰───────────── "65" gives 27.5%
       │ 
       │ Note: witness: c = Company(income=$100.01, financial=True)
    ───╯
    [gap] Error: no rule of `rate` applies
       ╭─[ law.stone:6:5 ]
       │
     6 │     rule "77.1" if c.income > $100:
       │     ───────────────┬───────────────  
       │                    ╰───────────────── no rule applies
       │ 
       │ Note 1: rules did not apply:
       │           "77.1": c.income > $100 -> $0 > $100 is False
       │           "65": c.financial = False
       │ 
       │ Note 2: witness: c = Company(income=$0, financial=False)
    ───╯
    "#);
}

#[test]
fn beats_removes_the_conflict_and_a_check_is_proved() {
    let src = format!(
        "{COMPANY}
def rate(c: Company) -> Percent:
    rule \"77.1\":
        return 24%
    rule \"65\" if c.financial, beats \"77.1\":
        return 27.5%

@check
def rate_is_bounded(c: Company):
    assert rate(c) <= 30%
"
    );
    let mut b = B::new(&src);
    let co = company(&mut b);
    let f = b.func("rate", &[("c", co.clone())], Type::Percent);
    let rules = vec![
        b.rule("rate", "rule \"77.1\"", None, &[], vec![ret(pct(24, 1))]),
        b.rule("rate", "rule \"65\" if c.financial, beats \"77.1\"", Some(field(var(0, co.clone()), 1, Type::Bool)), &[0], vec![ret(pct(275, 10))]),
    ];
    let group = b.group("rate", "rule \"77.1\"", "return 27.5%", rules);
    b.body(f, vec![group]);
    let check = b.check("rate_is_bounded", &[("c", co.clone())]);
    let cond = bin(BinOp::Le, call(f, vec![var(0, co.clone())], Type::Percent), pct(30, 1));
    b.body(check, vec![Stmt::Assert { cond, message: None, span: b.at("", "assert rate(c) <= 30%") }]);
    insta::assert_snapshot!(b.run(), @r#"
    conflict law.rate rule group: proved
    gap law.rate rule group: proved
    dead-rule law.rate rule "77.1": proved
    dead-rule law.rate rule "65": proved
    check law.rate_is_bounded check: proved
    "#);
}

#[test]
fn gap_on_a_date_boundary_closed_by_else() {
    let src = "
def deadline(d: Date) -> Int:
    rule \"a\" if d > date(2025, 1, 1):
        return 1
    rule \"b\" if d < date(2025, 1, 1):
        return 2

def deadline_else(d: Date) -> Int:
    rule \"a\" if d > date(2025, 1, 1):
        return 1
    rule \"b\" if d < date(2025, 1, 1):
        return 2
    rule \"c\" else:
        return 3
";
    let mut b = B::new(src);
    for (name, with_else) in [("deadline", false), ("deadline_else", true)] {
        let f = b.func(name, &[("d", Type::Date)], Type::Int);
        let d = || var(0, Type::Date);
        let mut rules = vec![
            b.rule(name, "rule \"a\" if d > date(2025, 1, 1)", Some(bin(BinOp::Gt, d(), date(2025, 1, 1))), &[], vec![ret(int(1))]),
            b.rule(name, "rule \"b\" if d < date(2025, 1, 1)", Some(bin(BinOp::Lt, d(), date(2025, 1, 1))), &[], vec![ret(int(2))]),
        ];
        let last = if with_else {
            rules.push(b.rule(name, "rule \"c\" else", None, &[], vec![ret(int(3))]));
            "return 3"
        } else {
            "return 2"
        };
        let group = b.group(name, "rule \"a\"", last, rules);
        b.body(f, vec![group]);
    }
    insta::assert_snapshot!(b.run(), @r#"
    conflict law.deadline rule group: proved
    gap law.deadline rule group: failed: d = 2025-01-01
    dead-rule law.deadline rule "a": proved
    dead-rule law.deadline rule "b": proved
    conflict law.deadline_else rule group: proved
    gap law.deadline_else rule group: proved
    dead-rule law.deadline_else rule "a": proved
    dead-rule law.deadline_else rule "b": proved
    dead-rule law.deadline_else rule "c": proved

    [gap] Error: no rule of `deadline` applies
       ╭─[ law.stone:3:5 ]
       │
     3 │     rule "a" if d > date(2025, 1, 1):
       │     ────────────────┬────────────────  
       │                     ╰────────────────── no rule applies
       │ 
       │ Note 1: rules did not apply:
       │           "a": d > 2025-01-01 -> 2025-01-01 > 2025-01-01 is False
       │           "b": d < 2025-01-01 -> 2025-01-01 < 2025-01-01 is False
       │ 
       │ Note 2: witness: d = 2025-01-01
    ───╯
    "#);
}

#[test]
fn dead_rules() {
    let src = format!(
        "{COMPANY}
def tax(c: Company) -> Money:
    rule \"a\" if c.income > $100 and c.income < $50:
        return $1
    rule \"b\" if c.financial:
        return $2
    rule \"c\" if c.financial, beats \"b\":
        return $3
    rule \"d\" else:
        return $0
"
    );
    let mut b = B::new(&src);
    let co = company(&mut b);
    let f = b.func("tax", &[("c", co.clone())], Type::Money);
    let c = || var(0, co.clone());
    let income = || field(c(), 0, Type::Money);
    let both = bin(BinOp::And, bin(BinOp::Gt, income(), money(100)), bin(BinOp::Lt, income(), money(50)));
    let rules = vec![
        b.rule("tax", "rule \"a\" if c.income > $100 and c.income < $50", Some(both), &[], vec![ret(money(1))]),
        b.rule("tax", "rule \"b\" if c.financial", Some(field(c(), 1, Type::Bool)), &[], vec![ret(money(2))]),
        b.rule("tax", "rule \"c\" if c.financial, beats \"b\"", Some(field(c(), 1, Type::Bool)), &[1], vec![ret(money(3))]),
        b.rule("tax", "rule \"d\" else", None, &[], vec![ret(money(0))]),
    ];
    let group = b.group("tax", "rule \"a\"", "return $0", rules);
    b.body(f, vec![group]);
    insta::assert_snapshot!(b.run(), @r#"
    conflict law.tax rule group: proved
    gap law.tax rule group: proved
    dead-rule law.tax rule "a": failed
    dead-rule law.tax rule "b": failed
    dead-rule law.tax rule "c": proved
    dead-rule law.tax rule "d": proved

    [dead-rule] Error: rule "a" of `tax` can never win
       ╭─[ law.stone:6:5 ]
       │
     6 │     rule "a" if c.income > $100 and c.income < $50:
       │     ───────────────────────┬──────────────────────  
       │                            ╰──────────────────────── its condition is never true where the group is reached
    ───╯
    [dead-rule] Error: rule "b" of `tax` can never win
        ╭─[ law.stone:8:5 ]
        │
      8 │     rule "b" if c.financial:
        │     ───────────┬───────────  
        │                ╰───────────── rule "c" beats it whenever it applies
        │ 
     10 │     rule "c" if c.financial, beats "b":
        │     ─────────────────┬────────────────  
        │                      ╰────────────────── beats "b"
    ────╯
    "#);
}

#[test]
fn cycles() {
    let src = "
def f(n: Int) -> Int:
    if n > 0:
        return g(n - 1)
    return 0

def g(n: Int) -> Int:
    return f(n)

def h(n: Int) -> Int:
    if n > 0:
        return h(n + 1)
    return 0

def countdown(n: Int) -> Int:
    if n > 0:
        return countdown(n - 1) + 1
    return 0
";
    let mut b = B::new(src);
    let f = b.func("f", &[("n", Type::Int)], Type::Int);
    let g = b.func("g", &[("n", Type::Int)], Type::Int);
    let h = b.func("h", &[("n", Type::Int)], Type::Int);
    let countdown = b.func("countdown", &[("n", Type::Int)], Type::Int);
    let n = || var(0, Type::Int);
    let positive = || bin(BinOp::Gt, n(), int(0));
    let call_g = spanned(call(g, vec![bin(BinOp::Sub, n(), int(1))], Type::Int), b.at("def f(", "g(n - 1)"));
    b.body(f, vec![Stmt::If { cond: positive(), then: vec![ret(call_g)], else_: vec![] }, ret(int(0))]);
    let call_f = spanned(call(f, vec![n()], Type::Int), b.at("def g(", "f(n)"));
    b.body(g, vec![ret(call_f)]);
    let call_h = spanned(call(h, vec![bin(BinOp::Add, n(), int(1))], Type::Int), b.at("def h(", "h(n + 1)"));
    b.body(h, vec![Stmt::If { cond: positive(), then: vec![ret(call_h)], else_: vec![] }, ret(int(0))]);
    let rec = call(countdown, vec![bin(BinOp::Sub, n(), int(1))], Type::Int);
    b.body(countdown, vec![Stmt::If { cond: positive(), then: vec![ret(bin(BinOp::Add, rec, int(1)))], else_: vec![] }, ret(int(0))]);
    insta::assert_snapshot!(b.run(), @"
    cycle law.f call graph: failed: f -> g -> f
    cycle law.h recursion: failed
    cycle law.countdown recursion on `n`: proved

    [cycle] Error: mutual recursion: `f` -> `g` -> `f`
       ╭─[ law.stone:4:16 ]
       │
     4 │         return g(n - 1)
       │                ────┬───  
       │                    ╰───── calls `g`
       │ 
     8 │     return f(n)
       │            ──┬─  
       │              ╰─── calls `f`
       │ 
       │ Note: only a function calling itself on a smaller `Int` (like `year - 1`) is allowed
    ───╯
    [cycle] Error: every recursive call of `h` must pass one `Int` parameter minus a positive constant, like `year - 1`
        ╭─[ law.stone:12:16 ]
        │
     12 │         return h(n + 1)
        │                ────┬───  
        │                    ╰───── recursive call
    ────╯
    ");
}

#[test]
fn reachable_errors_and_preconditions() {
    let src = "
class Person:
    income: dict[Int, Money]
    losses: list[Money]

def income_in(p: Person, year: Int) -> Money:
    return p.income[year]

def share(total: Money, n: Int) -> Money:
    return total / n

def last_loss(p: Person) -> Money:
    assume len(p.losses) > 0
    return p.losses[len(p.losses) - 1]

def worst(p: Person) -> Money:
    return last_loss(p)

def worst_if_any(p: Person) -> Money:
    if len(p.losses) > 0:
        return last_loss(p)
    return $0

@check
def losses_sum_positive(p: Person):
    assume all(x >= $0 for x in p.losses)
    assert sum(x for x in p.losses) >= $0
";
    let mut b = B::new(src);
    let dict = Type::Dict(Box::new(Type::Int), Box::new(Type::Money));
    let list = Type::List(Box::new(Type::Money));
    let person = Type::Record(b.record("Person", &[("income", dict.clone()), ("losses", list.clone())]));
    let p = || var(0, person.clone());
    let losses = || field(p(), 1, list.clone());
    let len = || builtin(Builtin::Len, vec![losses()], Type::Int);

    let income_in = b.func("income_in", &[("p", person.clone()), ("year", Type::Int)], Type::Money);
    let lookup = ex(ExprKind::Index { base: Box::new(field(p(), 0, dict.clone())), index: Box::new(var(1, Type::Int)) }, Type::Money);
    b.body(income_in, vec![ret(spanned(lookup, b.at("", "p.income[year]")))]);

    let share = b.func("share", &[("total", Type::Money), ("n", Type::Int)], Type::Money);
    let div = bin(BinOp::Div, var(0, Type::Money), ex(ExprKind::IntToNum(Box::new(var(1, Type::Int))), Type::Number));
    b.body(share, vec![ret(spanned(div, b.at("", "total / n")))]);

    let last_loss = b.func("last_loss", &[("p", person.clone())], Type::Money);
    let index = ex(ExprKind::Index { base: Box::new(losses()), index: Box::new(bin(BinOp::Sub, len(), int(1))) }, Type::Money);
    let pre = Stmt::Assume { cond: bin(BinOp::Gt, len(), int(0)), message: None, span: b.at("", "assume len(p.losses) > 0") };
    b.body(last_loss, vec![pre, ret(spanned(index, b.at("", "p.losses[len(p.losses) - 1]")))]);

    let worst = b.func("worst", &[("p", person.clone())], Type::Money);
    b.body(worst, vec![ret(spanned(call(last_loss, vec![p()], Type::Money), b.at("def worst(", "last_loss(p)")))]);

    let worst_if_any = b.func("worst_if_any", &[("p", person.clone())], Type::Money);
    let guarded = spanned(call(last_loss, vec![p()], Type::Money), b.at("def worst_if_any(", "last_loss(p)"));
    b.body(worst_if_any, vec![Stmt::If { cond: bin(BinOp::Gt, len(), int(0)), then: vec![ret(guarded)], else_: vec![] }, ret(money(0))]);

    let check = b.check("losses_sum_positive", &[("p", person.clone())]);
    let x = b.local(check, "x", Type::Money);
    let x = || ex(ExprKind::Local(x), Type::Money);
    let LocalId(xi) = match x().kind {
        ExprKind::Local(l) => l,
        _ => unreachable!(),
    };
    let all = ex(
        ExprKind::Aggregate { agg: Agg::All, iter: stone::ir::Iter::Single { var: LocalId(xi), iter: Box::new(losses()) }, cond: None, elem: Box::new(bin(BinOp::Ge, x(), money(0))) },
        Type::Bool,
    );
    let sum = ex(ExprKind::Aggregate { agg: Agg::Sum, iter: stone::ir::Iter::Single { var: LocalId(xi), iter: Box::new(losses()) }, cond: None, elem: Box::new(x()) }, Type::Money);
    b.body(
        check,
        vec![
            Stmt::Assume { cond: all, message: None, span: b.at("", "assume all(") },
            Stmt::Assert { cond: bin(BinOp::Ge, sum, money(0)), message: None, span: b.at("", "assert sum(x for x in p.losses) >= $0") },
        ],
    );
    insta::assert_snapshot!(b.run(), @"
    missing-key law.income_in dict lookup: failed: p = Person(income={0: missing}, losses=[]), year = 0
    division law.share division: failed: total = $0, n = 0
    missing-key law.last_loss list index: proved
    precondition law.worst call: failed: p = Person(income={}, losses=[])
    check law.losses_sum_positive check: unknown: a witness may need lists longer than 3 items

    [missing-key] Error: a dict key can be missing in `income_in`
       ╭─[ law.stone:7:12 ]
       │
     7 │     return p.income[year]
       │            ───────┬──────  
       │                   ╰──────── here
       │ 
       │ Note 1: missing key: p.income[0] (year = 0)
       │ 
       │ Note 2: witness: p = Person(income={0: missing}, losses=[]), year = 0
    ───╯
    [division] Error: division by zero can happen in `share`
        ╭─[ law.stone:10:12 ]
        │
     10 │     return total / n
        │            ────┬────  
        │                ╰────── here
        │ 
        │ Note 1: division: total / n -> $0 / 0 (n = 0)
        │ 
        │ Note 2: witness: total = $0, n = 0
    ────╯
    [precondition] Error: `worst` can call `last_loss` when its precondition does not hold
        ╭─[ law.stone:17:12 ]
        │
     17 │     return last_loss(p)
        │            ──────┬─────  
        │                  ╰─────── this call
        │
        ├─[ law.stone:17:12 ]
        │
     13 │     assume len(p.losses) > 0
        │     ────────────┬───────────  
        │                 ╰───────────── precondition of `last_loss`
        │ 
        │ Note 1: call: last_loss(p=Person(income={}, losses=[]))
        │           failed: len(p.losses) > 0 -> 0 > 0 is False
        │ 
        │ Note 2: witness: p = Person(income={}, losses=[])
    ────╯
    [unknown] Error: could not decide check `losses_sum_positive`
        ╭─[ law.stone:25:1 ]
        │
     25 │ def losses_sum_positive(p: Person):
        │ ────────────┬───────────  
        │             ╰───────────── not verified
        │ 
        │ Note: a witness may need lists longer than 3 items
    ────╯
    ");
}

#[test]
fn dates_and_add_months() {
    let src = "
def renew(d: Date) -> Date:
    return add_months(d, 1)

@check
def end_of_february(d: Date):
    assume d == date(2024, 1, 31)
    assert add_months(d, 1) == date(2024, 2, 29) and year(d) == 2024 and month(d) == 1 and day(d) == 31
";
    let mut b = B::new(src);
    let d = || var(0, Type::Date);
    let renew = b.func("renew", &[("d", Type::Date)], Type::Date);
    b.body(renew, vec![ret(spanned(builtin(Builtin::AddMonths, vec![d(), int(1)], Type::Date), b.at("", "add_months(d, 1)")))]);

    let feb = b.check("end_of_february", &[("d", Type::Date)]);
    let part = |op: Builtin, n: i64| bin(BinOp::Eq, builtin(op, vec![d()], Type::Int), int(n));
    let next = spanned(builtin(Builtin::AddMonths, vec![d(), int(1)], Type::Date), b.at("def end_of_february(", "add_months(d, 1)"));
    let cond = bin(
        BinOp::And,
        bin(BinOp::And, bin(BinOp::Eq, next, date(2024, 2, 29)), part(Builtin::Year, 2024)),
        bin(BinOp::And, part(Builtin::Month, 1), part(Builtin::Day, 31)),
    );
    b.body(
        feb,
        vec![
            Stmt::Assume { cond: bin(BinOp::Eq, d(), date(2024, 1, 31)), message: None, span: b.at("", "assume d == date(2024, 1, 31)") },
            Stmt::Assert { cond, message: None, span: b.at("", "assert add_months(d, 1) == date(2024, 2, 29)") },
        ],
    );

    insta::assert_snapshot!(b.run(), @"
    date law.renew date: proved
    date law.end_of_february date: proved
    check law.end_of_february check: proved
    ");
}

#[test]
fn solver_work_limit_reports_unknown() {
    let c = stone::compile_sources(&[("law", "
@check
def square_is_not_negative(x: Int):
    assert x * x >= 0
")]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let mut options = Options { rlimit: 0, timeout_ms: 0, ..Options::default() };
    let check = |a: stone::analysis::Analysis| a.findings.into_iter().find(|f| f.kind == "check").unwrap().status;
    assert_eq!(check(analyze(&c.program, &options)), Status::Proved);
    options.rlimit = 1;
    let status = check(analyze(&c.program, &options));
    assert!(matches!(&status, Status::Unknown { reason } if reason.contains("resource limit")), "{status:?}");
}

/// docs: law-language-examples.md section 9, 26 U.S.C. 164(b)(6) and (7).
#[test]
fn salt_cap_separate_filers_beat_joint() {
    let src = "
class Filing(Enum):
    JOINT
    SINGLE
    HEAD_OF_HOUSEHOLD
    MARRIED_SEPARATE

class Taxpayer:
    filing: Filing
    magi: Money

def half_if_separate(t: Taxpayer, amount: Money) -> Money:
    if t.filing == MARRIED_SEPARATE:
        return 50% * amount
    else:
        return amount

def limitation_amount(year: Int) -> Money:
    rule \"(7)(A)(i)\"   if year == 2025:         return $40_000
    rule \"(7)(A)(ii)\"  if year == 2026:         return $40_400
    rule \"(7)(A)(iii)\" if 2026 < year < 2030:   return 101% * limitation_amount(year - 1)
    rule \"(7)(A)(iv)\"  if year > 2029:          return $10_000

def threshold_amount(year: Int) -> Money:
    rule \"(7)(B)(ii)(I)\"   if year == 2025:     return $500_000
    rule \"(7)(B)(ii)(II)\"  if year == 2026:     return $505_000
    rule \"(7)(B)(ii)(III)\" if year > 2026:      return 101% * threshold_amount(year - 1)

def reduced_limit(t: Taxpayer, year: Int) -> Money:
    rule \"(7)(B)(i)\" if year < 2030:
        excess = max(t.magi - half_if_separate(t, threshold_amount(year)), $0)
        return max(limitation_amount(year) - 30% * excess, $10_000)
    rule \"(7)(B)(i)\" else:
        return limitation_amount(year)

def salt_cap(t: Taxpayer, year: Int) -> Money:
    rule \"(6)(B)\":
        return half_if_separate(t, reduced_limit(t, year))

@check
def separate_never_beats_joint(a: Taxpayer, b: Taxpayer, year: Int):
    assume year >= 2025
    if a.filing == b.filing == MARRIED_SEPARATE:
        joint = Taxpayer(filing=JOINT, magi=a.magi + b.magi)
        assert salt_cap(a, year) + salt_cap(b, year) <= salt_cap(joint, year)
";
    let mut b = B::new(src);
    let filing = b.enum_("Filing", &["JOINT", "SINGLE", "HEAD_OF_HOUSEHOLD", "MARRIED_SEPARATE"]);
    let tp_id = b.record("Taxpayer", &[("filing", Type::Enum(filing)), ("magi", Type::Money)]);
    let tp = Type::Record(tp_id);
    let year = |i: u32| var(i, Type::Int);
    let separate = |t: Expr| bin(BinOp::Eq, field(t, 0, Type::Enum(filing)), variant(filing, 3));

    let half = b.func("half_if_separate", &[("t", tp.clone()), ("amount", Type::Money)], Type::Money);
    b.body(
        half,
        vec![Stmt::If {
            cond: separate(var(0, tp.clone())),
            then: vec![ret(bin(BinOp::Mul, pct(50, 1), var(1, Type::Money)))],
            else_: vec![ret(var(1, Type::Money))],
        }],
    );

    let limitation = b.func("limitation_amount", &[("year", Type::Int)], Type::Money);
    let threshold = b.func("threshold_amount", &[("year", Type::Int)], Type::Money);
    let recurse = |f: FuncId| bin(BinOp::Mul, pct(101, 1), call(f, vec![bin(BinOp::Sub, year(0), int(1))], Type::Money));
    let between = bin(BinOp::And, bin(BinOp::Lt, int(2026), year(0)), bin(BinOp::Lt, year(0), int(2030)));
    let rules = vec![
        b.rule("limitation_amount", "rule \"(7)(A)(i)\"   if year == 2025", Some(bin(BinOp::Eq, year(0), int(2025))), &[], vec![ret(money(40_000))]),
        b.rule("limitation_amount", "rule \"(7)(A)(ii)\"  if year == 2026", Some(bin(BinOp::Eq, year(0), int(2026))), &[], vec![ret(money(40_400))]),
        b.rule("limitation_amount", "rule \"(7)(A)(iii)\" if 2026 < year < 2030", Some(between), &[], vec![ret(recurse(limitation))]),
        b.rule("limitation_amount", "rule \"(7)(A)(iv)\"  if year > 2029", Some(bin(BinOp::Gt, year(0), int(2029))), &[], vec![ret(money(10_000))]),
    ];
    let group = b.group("limitation_amount", "rule \"(7)(A)(i)\"", "return $10_000", rules);
    b.body(limitation, vec![group]);

    let rules = vec![
        b.rule("threshold_amount", "rule \"(7)(B)(ii)(I)\"   if year == 2025", Some(bin(BinOp::Eq, year(0), int(2025))), &[], vec![ret(money(500_000))]),
        b.rule("threshold_amount", "rule \"(7)(B)(ii)(II)\"  if year == 2026", Some(bin(BinOp::Eq, year(0), int(2026))), &[], vec![ret(money(505_000))]),
        b.rule("threshold_amount", "rule \"(7)(B)(ii)(III)\" if year > 2026", Some(bin(BinOp::Gt, year(0), int(2026))), &[], vec![ret(recurse(threshold))]),
    ];
    let group = b.group("threshold_amount", "rule \"(7)(B)(ii)(I)\"", "threshold_amount(year - 1)", rules);
    b.body(threshold, vec![group]);

    let reduced = b.func("reduced_limit", &[("t", tp.clone()), ("year", Type::Int)], Type::Money);
    let excess = b.local(reduced, "excess", Type::Money);
    let t = || var(0, tp.clone());
    let halved_threshold = call(half, vec![t(), call(threshold, vec![year(1)], Type::Money)], Type::Money);
    let over = bin(BinOp::Sub, field(t(), 1, Type::Money), halved_threshold);
    let max = |a: Expr, b: Expr| builtin(Builtin::Max, vec![a, b], Type::Money);
    let reduced_value = bin(BinOp::Sub, call(limitation, vec![year(1)], Type::Money), bin(BinOp::Mul, pct(30, 1), ex(ExprKind::Local(excess), Type::Money)));
    let rules = vec![
        b.rule(
            "reduced_limit",
            "rule \"(7)(B)(i)\" if year < 2030",
            Some(bin(BinOp::Lt, year(1), int(2030))),
            &[],
            vec![Stmt::Let { local: excess, value: max(over, money(0)) }, ret(max(reduced_value, money(10_000)))],
        ),
        b.rule("reduced_limit", "rule \"(7)(B)(i)\" else", None, &[], vec![ret(call(limitation, vec![year(1)], Type::Money))]),
    ];
    let group = b.group("reduced_limit", "rule \"(7)(B)(i)\" if", "return limitation_amount(year)", rules);
    b.body(reduced, vec![group]);

    let salt = b.func("salt_cap", &[("t", tp.clone()), ("year", Type::Int)], Type::Money);
    let rules = vec![b.rule("salt_cap", "rule \"(6)(B)\"", None, &[], vec![ret(call(half, vec![t(), call(reduced, vec![t(), year(1)], Type::Money)], Type::Money))])];
    let group = b.group("salt_cap", "rule \"(6)(B)\"", "return half_if_separate", rules);
    b.body(salt, vec![group]);

    let check = b.check("separate_never_beats_joint", &[("a", tp.clone()), ("b", tp.clone()), ("year", Type::Int)]);
    let joint = b.local(check, "joint", tp.clone());
    let a = || var(0, tp.clone());
    let bb = || var(1, tp.clone());
    let both_separate = bin(
        BinOp::And,
        bin(BinOp::Eq, field(a(), 0, Type::Enum(filing)), field(bb(), 0, Type::Enum(filing))),
        bin(BinOp::Eq, field(bb(), 0, Type::Enum(filing)), variant(filing, 3)),
    );
    let joint_value = ex(
        ExprKind::Record { record: tp_id, fields: vec![variant(filing, 0), bin(BinOp::Add, field(a(), 1, Type::Money), field(bb(), 1, Type::Money))] },
        tp.clone(),
    );
    let cap = |t: Expr| call(salt, vec![t, year(2)], Type::Money);
    let property = bin(BinOp::Le, bin(BinOp::Add, cap(a()), cap(bb())), cap(ex(ExprKind::Local(joint), tp.clone())));
    let assert_span = b.at("", "assert salt_cap(a, year)");
    b.body(
        check,
        vec![Stmt::Assume { cond: bin(BinOp::Ge, year(2), int(2025)), message: None, span: b.at("", "assume year >= 2025") }, Stmt::If {
            cond: both_separate,
            then: vec![Stmt::Let { local: joint, value: joint_value }, Stmt::Assert { cond: property, message: None, span: assert_span }],
            else_: vec![],
        }],
    );
    insta::assert_snapshot!(b.run(), @r#"
    cycle law.limitation_amount recursion on `year`: proved
    cycle law.threshold_amount recursion on `year`: proved
    conflict law.limitation_amount rule group: proved
    gap law.limitation_amount rule group: failed: year = 0
    dead-rule law.limitation_amount rule "(7)(A)(i)": proved
    dead-rule law.limitation_amount rule "(7)(A)(ii)": proved
    dead-rule law.limitation_amount rule "(7)(A)(iii)": proved
    dead-rule law.limitation_amount rule "(7)(A)(iv)": proved
    conflict law.threshold_amount rule group: proved
    gap law.threshold_amount rule group: failed: year = 0
    dead-rule law.threshold_amount rule "(7)(B)(ii)(I)": proved
    dead-rule law.threshold_amount rule "(7)(B)(ii)(II)": proved
    dead-rule law.threshold_amount rule "(7)(B)(ii)(III)": proved
    conflict law.reduced_limit rule group: proved
    gap law.reduced_limit rule group: proved
    dead-rule law.reduced_limit rule "(7)(B)(i)": proved
    dead-rule law.reduced_limit rule "(7)(B)(i)": proved
    conflict law.salt_cap rule group: proved
    gap law.salt_cap rule group: proved
    dead-rule law.salt_cap rule "(6)(B)": proved
    check law.separate_never_beats_joint check: failed: a = Taxpayer(filing=MARRIED_SEPARATE, magi=$365,564.87), b = Taxpayer(filing=MARRIED_SEPARATE, magi=$260,151.01), year = 2029

    [gap] Error: no rule of `limitation_amount` applies
        ╭─[ law.stone:19:5 ]
        │
     19 │     rule "(7)(A)(i)"   if year == 2025:         return $40_000
        │     ─────────────────────────────┬────────────────────────────  
        │                                  ╰────────────────────────────── no rule applies
        │ 
        │ Note 1: rules did not apply:
        │           "(7)(A)(i)": year == 2025 -> 0 == 2025 is False
        │           "(7)(A)(ii)": year == 2026 -> 0 == 2026 is False
        │           "(7)(A)(iii)": 2026 < year -> 2026 < 0 is False
        │           "(7)(A)(iv)": year > 2029 -> 0 > 2029 is False
        │ 
        │ Note 2: witness: year = 0
    ────╯
    [gap] Error: no rule of `threshold_amount` applies
        ╭─[ law.stone:25:5 ]
        │
     25 │     rule "(7)(B)(ii)(I)"   if year == 2025:     return $500_000
        │     ─────────────────────────────┬─────────────────────────────  
        │                                  ╰─────────────────────────────── no rule applies
        │ 
        │ Note 1: rules did not apply:
        │           "(7)(B)(ii)(I)": year == 2025 -> 0 == 2025 is False
        │           "(7)(B)(ii)(II)": year == 2026 -> 0 == 2026 is False
        │           "(7)(B)(ii)(III)": year > 2026 -> 0 > 2026 is False
        │ 
        │ Note 2: witness: year = 0
    ────╯
    [check-failed] Error: check `separate_never_beats_joint` fails
        ╭─[ law.stone:45:9 ]
        │
     45 │         assert salt_cap(a, year) + salt_cap(b, year) <= salt_cap(joint, year)
        │         ────────────┬───────────  
        │                     ╰───────────── this assert fails
        │ 
        │ Note 1: failed: salt_cap(a, year) + salt_cap(b, year) <= salt_cap(joint, year) -> $25,812.07915 <= $10,000 is False
        │           salt_cap(a, year) = $5,000.000075 (by "(6)(B)")
        │           salt_cap(b, year) = $20,812.079075 (by "(6)(B)")
        │           salt_cap(joint, year) = $10,000 (by "(6)(B)")
        │ 
        │ Note 2: witness: a = Taxpayer(filing=MARRIED_SEPARATE, magi=$365,564.87), b = Taxpayer(filing=MARRIED_SEPARATE, magi=$260,151.01), year = 2029
    ────╯
    "#);
}

/// Probes from review: each once gave a wrong `proved`, a false witness or a panic.
#[test]
fn soundness_regressions() {
    let src = "
BAD = $1 / 0

@check
def uses_bad(x: Money):
    assert BAD == $0

@check
def tail(x: Int):
    assert min(i for i in range(0, 65) if i < 0) < 0

@check
def irrational(x: Number):
    assert x * x != 2

def rounded(x: Percent) -> Percent:
    return round(x, 9223372036854775807)

def down(x: Int) -> Int:
    if x <= 0:
        return 0
    return down(x - 1)

def stuck(x: Int) -> Int:
    rule \"a\":
        return stuck(x - 1)
    rule \"b\" else:
        return 0
";
    let mut b = B::new(src);
    let bad_span = b.at("", "BAD = $1 / 0");
    let div = spanned(bin(BinOp::Div, money(1), money(0)), b.at("", "$1 / 0"));
    b.p.consts.push(ConstInfo { name: "BAD".into(), qualified: "law.BAD".into(), ty: Type::Money, value: div, expects: vec![], span: bad_span });

    let uses_bad = b.check("uses_bad", &[("x", Type::Money)]);
    let cond = bin(BinOp::Eq, ex(ExprKind::Const(ConstId(0)), Type::Money), money(0));
    b.body(uses_bad, vec![Stmt::Assert { cond, message: None, span: b.at("", "assert BAD == $0") }]);

    let tail = b.check("tail", &[("x", Type::Int)]);
    let i = b.local(tail, "i", Type::Int);
    let i = || ex(ExprKind::Local(i), Type::Int);
    let ExprKind::Local(iv) = i().kind else { unreachable!() };
    let range = builtin(Builtin::Range, vec![int(0), int(65)], Type::List(Box::new(Type::Int)));
    let min = ex(
        ExprKind::Aggregate { agg: Agg::Min, iter: stone::ir::Iter::Single { var: iv, iter: Box::new(range) }, cond: Some(Box::new(bin(BinOp::Lt, i(), int(0)))), elem: Box::new(i()) },
        Type::Int,
    );
    let min = spanned(min, b.at("", "min(i for i"));
    b.body(tail, vec![Stmt::Assert { cond: bin(BinOp::Lt, min, int(0)), message: None, span: b.at("", "assert min(") }]);

    let irrational = b.check("irrational", &[("x", Type::Number)]);
    let x = || var(0, Type::Number);
    let two = ex(ExprKind::Lit(Lit::Num(BigRational::from_integer(2.into()))), Type::Number);
    b.body(irrational, vec![Stmt::Assert { cond: bin(BinOp::Ne, bin(BinOp::Mul, x(), x()), two), message: None, span: b.at("", "assert x * x != 2") }]);

    let rounded = b.func("rounded", &[("x", Type::Percent)], Type::Percent);
    let huge = ex(ExprKind::Lit(Lit::Int(BigInt::from(i64::MAX))), Type::Int);
    b.body(rounded, vec![ret(spanned(builtin(Builtin::Round, vec![var(0, Type::Percent), huge], Type::Percent), b.at("", "round(x, 9223372036854775807)")))]);

    let down = b.func("down", &[("x", Type::Int)], Type::Int);
    let rec = call(down, vec![bin(BinOp::Sub, var(0, Type::Int), int(1))], Type::Int);
    b.body(down, vec![Stmt::If { cond: bin(BinOp::Le, var(0, Type::Int), int(0)), then: vec![ret(int(0))], else_: vec![] }, ret(rec)]);

    let stuck = b.func("stuck", &[("x", Type::Int)], Type::Int);
    let rec = spanned(call(stuck, vec![bin(BinOp::Sub, var(0, Type::Int), int(1))], Type::Int), b.at("", "stuck(x - 1)"));
    let rules = vec![b.rule("stuck", "rule \"a\"", None, &[], vec![ret(rec)]), b.rule("stuck", "rule \"b\" else", None, &[], vec![ret(int(0))])];
    let group = b.group("stuck", "rule \"a\"", "return 0", rules);
    b.body(stuck, vec![group]);
    insta::assert_snapshot!(b.run(), @r#"
    cycle law.down recursion on `x`: proved
    cycle law.stuck recursion: failed
    division law.BAD division: failed
    check law.uses_bad check: failed: x = $0
    empty law.tail min/max: unknown: a witness may need lists longer than 3 items
    check law.tail check: unknown: a witness may need lists longer than 3 items
    check law.irrational check: unknown: the solver's model has values that are not rational numbers
    range law.rounded range: failed: x = 0%
    conflict law.stuck rule group: proved
    gap law.stuck rule group: proved
    dead-rule law.stuck rule "a": proved
    dead-rule law.stuck rule "b": failed

    [cycle] Error: the recursive call of `stuck` always runs; put it under an `if` or a rule with a condition so a base case can stop it
        ╭─[ law.stone:26:16 ]
        │
     26 │         return stuck(x - 1)
        │                ──────┬─────  
        │                      ╰─────── recursive call
    ────╯
    [division] Error: division by zero can happen in `BAD`
       ╭─[ law.stone:2:7 ]
       │
     2 │ BAD = $1 / 0
       │       ───┬──  
       │          ╰──── here
       │ 
       │ Note: division: $1 / $0
    ───╯
    [check-failed] Error: check `uses_bad` fails
       ╭─[ law.stone:5:1 ]
       │
     5 │ def uses_bad(x: Money):
       │
       ├─[ law.stone:5:1 ]
       │
     2 │ BAD = $1 / 0
       │ ──────┬─────  
       │       ╰─────── constant fails here
       │ 
       │ Note 1: constant `BAD` failed to evaluate
       │ 
       │ Note 2: witness: x = $0
    ───╯
    [unknown] Error: could not decide empty (min/max) in `tail`
        ╭─[ law.stone:10:12 ]
        │
     10 │     assert min(i for i in range(0, 65) if i < 0) < 0
        │            ─────┬─────  
        │                 ╰─────── not verified
        │ 
        │ Note: a witness may need lists longer than 3 items
    ────╯
    [unknown] Error: could not decide check `tail`
       ╭─[ law.stone:9:1 ]
       │
     9 │ def tail(x: Int):
       │ ────┬────  
       │     ╰────── not verified
       │ 
       │ Note: a witness may need lists longer than 3 items
    ───╯
    [unknown] Error: could not decide check `irrational`
        ╭─[ law.stone:13:1 ]
        │
     13 │ def irrational(x: Number):
        │ ───────┬───────  
        │        ╰───────── not verified
        │ 
        │ Note: the solver's model has values that are not rational numbers
    ────╯
    [range] Error: a value can be out of range in `rounded`
        ╭─[ law.stone:17:12 ]
        │
     17 │     return round(x, 9223372036854775807)
        │            ──────────────┬──────────────  
        │                          ╰──────────────── here
        │ 
        │ Note 1: round digits = 9223372036854775807 is outside -1000..=1000
        │ 
        │ Note 2: witness: x = 0%
    ────╯
    [dead-rule] Error: rule "b" of `stuck` can never win
        ╭─[ law.stone:27:5 ]
        │
     27 │     rule "b" else:
        │     ──────┬──────  
        │           ╰──────── another rule always applies
    ────╯
    "#);
}

/// Division and remainder terms in the script of a function's axioms and error guards.
fn divisions(c: &stone::Compiled, name: &str) -> String {
    let f = c.program.funcs.iter().find(|f| f.name == name).expect("function");
    let cfg = stone::smt::Config { unroll: 8, list_items: 3, today: None };
    let mut sym = stone::smt::compile(&c.program, f.id, &cfg);
    let guards: Vec<_> = sym.sites.iter().map(|s| s.guard).collect();
    let mut asserts = sym.axioms.clone();
    asserts.extend(sym.definitions.iter().map(|d| d.axiom));
    asserts.push(sym.terms.or(guards));
    let script = sym.terms.script(&asserts, &[], 1000);
    format!("div {}, mod {}", script.matches("(div ").count(), script.matches("(mod ").count())
}

#[test]
fn constant_month_and_day_fold() {
    // `date(y, 6, 30)` is valid for every year in range: its month and day stay constants, so
    // `add_months` and `month` need no division of the month, only of the year.
    let c = stone::compile_sources(&[("law", r#"
@check
def next_month(y: Int):
    assume 2000 <= y <= 2100
    assert month(add_months(date(y, 6, 30), 1)) == 7
    assert day(add_months(date(y, 1, 31), 1)) >= 28
"#)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    insta::assert_snapshot!(divisions(&c, "next_month"), @"div 0, mod 0");
    let a = analyze(&c.program, &Options::default());
    insta::assert_snapshot!(render_findings(&a.findings), @"
    date law.next_month date: proved
    date law.next_month date: proved
    date law.next_month date: proved
    date law.next_month date: proved
    check law.next_month check: proved
    ");
}

#[test]
fn timeout_is_reported_as_timeout() {
    // The integer strategy reports a timeout as `canceled`; the note says `timeout` either way.
    let c = stone::compile_sources(&[("law", r#"
@check
def fermat(x: Int, y: Int, z: Int):
    assume x > 0 and y > 0 and z > 0
    assert x ** 3 + y ** 3 != z ** 3
"#)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let a = analyze(&c.program, &Options { timeout_ms: 200, ..Options::default() });
    insta::assert_snapshot!(render_findings(&a.findings), @"check law.fermat check: unknown: timeout");
}
