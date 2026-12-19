//! Typed core IR. Produced by `typeck`, consumed by `eval` (concrete run) and `smt`
//! (symbolic run). Names are resolved to ids, every expression carries its type,
//! sugar is gone: `elif` chains are nested `If`, comparison chains are `And`s of
//! binary comparisons, keyword arguments are positional, amendments are merged into
//! their target's rule group.

use crate::diag::Span;
use num_bigint::BigInt;
use num_rational::BigRational;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EnumId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RecordId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FuncId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConstId(pub u32);
/// Index into `Func::locals`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocalId(pub u32);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Type {
    Bool,
    Int,
    Number,
    Money,
    Percent,
    Text,
    Date,
    Norm,
    Enum(EnumId),
    Record(RecordId),
    Optional(Box<Type>),
    List(Box<Type>),
    Dict(Box<Type>, Box<Type>),
    /// The result type of `test` properties and `@invariant` functions.
    Unit,
    /// Placeholder after a type error; never reaches `eval` or `smt`.
    Error,
}

#[derive(Debug, Default)]
pub struct Program {
    pub currencies: std::collections::HashMap<crate::diag::FileId, char>,
    pub modules: Vec<ModuleInfo>,
    pub enums: Vec<EnumInfo>,
    pub records: Vec<RecordInfo>,
    pub consts: Vec<ConstInfo>,
    pub assertions: Vec<ModuleAssert>,
    pub funcs: Vec<Func>,
    pub tests: Vec<Test>,
}

impl Program {
    pub fn currency(&self, file: crate::diag::FileId) -> char {
        self.currencies.get(&file).copied().unwrap_or('$')
    }
    pub fn func(&self, id: FuncId) -> &Func {
        &self.funcs[id.0 as usize]
    }
    pub fn record(&self, id: RecordId) -> &RecordInfo {
        &self.records[id.0 as usize]
    }
    pub fn enum_(&self, id: EnumId) -> &EnumInfo {
        &self.enums[id.0 as usize]
    }
    pub fn const_(&self, id: ConstId) -> &ConstInfo {
        &self.consts[id.0 as usize]
    }
    /// Find a function by plain name or by `module.name`.
    pub fn find_func(&self, name: &str) -> Option<FuncId> {
        self.funcs
            .iter()
            .position(|f| f.qualified == name || (f.name == name && !f.is_amendment))
            .map(|i| FuncId(i as u32))
    }
    /// Symbolic `test name(...)` properties.
    pub fn checks(&self) -> impl Iterator<Item = &Func> {
        self.funcs.iter().filter(|f| f.is_check)
    }
}

#[derive(Debug)]
pub struct ModuleInfo {
    pub path: String,
    pub doc: Option<String>,
}

#[derive(Debug)]
pub struct EnumInfo {
    pub name: String,
    pub qualified: String,
    pub variants: Vec<String>,
    pub span: Span,
}

#[derive(Debug)]
pub struct RecordInfo {
    pub name: String,
    pub qualified: String,
    pub fields: Vec<(String, Type)>,
    /// `assume` lines of the class body: hold for every value of the record.
    pub invariants: Vec<Invariant>,
    pub span: Span,
}

/// A record invariant. Its first `fields.len()` locals are the fields, in order.
#[derive(Debug)]
pub struct Invariant {
    pub cond: Expr,
    pub message: Option<Expr>,
    /// The condition as written, for messages.
    pub text: String,
    pub locals: Vec<Local>,
    pub span: Span,
}

impl RecordInfo {
    pub fn field_index(&self, name: &str) -> Option<usize> {
        self.fields.iter().position(|(n, _)| n == name)
    }
}

#[derive(Debug)]
pub struct ConstInfo {
    pub name: String,
    pub qualified: String,
    pub ty: Type,
    /// Constants may refer to earlier constants but not to functions with parameters.
    pub value: Expr,
    pub expects: Vec<Expect>,
    pub span: Span,
}

/// Finding kinds `@expect` accepts: the codes `stone check` reports (docs/spec.md section 9).
pub const EXPECT_KINDS: &[&str] = &[
    "conflict", "gap", "dead-rule", "void", "missing-key", "division", "assert", "empty", "date", "range", "precondition",
    "invariant", "repealed-reference", "constant", "call", "check-failed", "invariant-failed", "version-gap", "unknown",
];

/// `@expect(kind, reason)`: a finding of `stone check` the author accepts, and why.
#[derive(Debug, Clone, PartialEq)]
pub struct Expect {
    /// One of `EXPECT_KINDS`.
    pub kind: &'static str,
    pub reason: String,
    /// The decorator: identifies the expectation across rule-table rows and amendment targets.
    pub span: Span,
}

#[derive(Debug)]
pub struct ModuleAssert {
    pub file: crate::diag::FileId,
    pub locals: Vec<Local>,
    pub body: Block,
}

#[derive(Debug)]
pub struct Test {
    pub name: String,
    pub module: String,
    pub file: crate::diag::FileId,
    /// Optional fixed date of application (`at <Date>`), in days since 1970.
    pub at: Option<i64>,
    pub locals: Vec<Local>,
    pub body: Block,
    pub span: Span,
}

/// State-machine specification for an `@invariant` function.
#[derive(Debug, Clone)]
pub struct InvariantSpec {
    pub init: FuncId,
    pub step: FuncId,
    /// `Some(k)` for bounded trace checking up to `k` events; `None` for induction.
    pub depth: Option<u32>,
    pub span: Span,
}

#[derive(Debug)]
pub struct Func {
    pub id: FuncId,
    pub name: String,
    /// `module.path.name`
    pub qualified: String,
    pub module: u32,
    pub doc: Option<String>,
    /// The first `params.len()` locals are the parameters, in order.
    pub params: Vec<LocalId>,
    pub locals: Vec<Local>,
    pub ret: Type,
    pub body: Block,
    pub is_check: bool,
    /// `@invariant(init=..., step=..., depth=...)` state-machine invariant.
    pub invariant: Option<InvariantSpec>,
    /// `@amends` functions: their rules were copied into the target; not callable.
    pub is_amendment: bool,
    /// When this function (this version) is in force: `@in_force` and `@repeals` of other laws.
    pub in_force: Window,
    /// Every version of the function (same name in one module), in declaration order, this one
    /// included; empty when there is one definition. A call picks the version in force at `today()`.
    pub versions: Vec<FuncId>,
    pub expects: Vec<Expect>,
    pub span: Span,
}

impl Func {
    pub fn local(&self, id: LocalId) -> &Local {
        &self.locals[id.0 as usize]
    }
    /// True for `test name(...)` properties and `@invariant` functions.
    pub fn is_property(&self) -> bool {
        self.is_check || self.invariant.is_some()
    }
}

/// `@in_force(since=..., until=...)` plus the repeals written in other laws (docs/spec.md section 10).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Window {
    /// First day in force (days since 1970); `None`: always was.
    pub since: Option<i64>,
    /// First day no longer in force; `None`: no end date in the text.
    pub until: Option<i64>,
    /// `@repeals` functions (no parameters, return a `Date`): not in force from the date each returns.
    pub repealed_by: Vec<FuncId>,
    /// The `@in_force` decorator; default span when there is none.
    pub span: Span,
}

impl Window {
    /// In force on every day: no `@in_force` and no repeal.
    pub fn always(&self) -> bool {
        self.since.is_none() && self.until.is_none() && self.repealed_by.is_empty()
    }

    /// Has `@in_force` dates.
    pub fn dated(&self) -> bool {
        self.since.is_some() || self.until.is_some()
    }

    /// The literal window contains `day` (repeals not considered).
    pub fn contains(&self, day: i64) -> bool {
        self.since.is_none_or(|s| s <= day) && self.until.is_none_or(|u| day < u)
    }

    /// The literal windows share a day; the first such day (`None`: unbounded in the past).
    pub fn overlap(&self, other: &Window) -> Option<Option<i64>> {
        let start = self.since.max(other.since);
        let ends_after = |u: Option<i64>| u.is_none_or(|u| start.is_none_or(|s| s < u));
        (ends_after(self.until) && ends_after(other.until)).then_some(start)
    }

    /// `2020-01-01..2024-07-01`, `..2024-07-01`, `2024-07-01..` (until is exclusive).
    pub fn describe(&self) -> String {
        let show = |d: Option<i64>| d.map(crate::value::format_date).unwrap_or_default();
        format!("{}..{}", show(self.since), show(self.until))
    }
}

/// Days of `[since, until)` covered by none of `cover` (literal windows, `None` is unbounded):
/// the uncovered ranges in order. Used for version gaps and spent amendments.
pub fn uncovered(since: Option<i64>, until: Option<i64>, cover: &[&Window]) -> Vec<(Option<i64>, Option<i64>)> {
    // Unbounded ends as sentinels; real dates are far from them.
    let (lo, hi) = (|d: Option<i64>| d.unwrap_or(i64::MIN), |d: Option<i64>| d.unwrap_or(i64::MAX));
    let mut spans: Vec<(i64, i64)> = cover.iter().map(|w| (lo(w.since), hi(w.until))).collect();
    spans.sort();
    let end = hi(until);
    let mut at = lo(since);
    let mut out = Vec::new();
    for (s, u) in spans {
        if at >= end {
            break;
        }
        if s > at {
            out.push((at, s.min(end)));
        }
        at = at.max(u);
    }
    if at < end {
        out.push((at, end));
    }
    out.into_iter().map(|(a, b)| ((a != i64::MIN).then_some(a), (b != i64::MAX).then_some(b))).collect()
}

#[derive(Debug, Clone)]
pub struct Local {
    pub name: String,
    pub ty: Type,
    pub span: Span,
}

pub type Block = Vec<Stmt>;

#[derive(Debug, Clone)]
pub enum Stmt {
    Let { local: LocalId, value: Expr },
    Return(Expr),
    If { cond: Expr, then: Block, else_: Block },
    Match { scrutinee: Expr, arms: Vec<Arm>, span: Span },
    /// Always the last statement of its block.
    Rules(RuleGroup),
    Assert { cond: Expr, message: Option<Expr>, span: Span },
    Assume { cond: Expr, message: Option<Expr>, span: Span },
}

#[derive(Debug, Clone)]
pub struct Arm {
    pub patterns: Vec<Pat>,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pat {
    Int(BigInt),
    Variant(EnumId, u32),
    None,
    /// Matches a non-`None` optional and binds its inner value.
    Some(LocalId),
    Wildcard,
}

#[derive(Debug, Clone)]
pub struct RuleGroup {
    pub rules: Vec<Rule>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Rule {
    pub cite: String,
    /// `None` for `rule "c":` and for the `else` rule.
    pub cond: Option<Expr>,
    pub is_else: bool,
    /// Indices into `RuleGroup::rules` of the rules this one beats.
    pub beats: Vec<usize>,
    pub quote: Option<String>,
    pub body: Block,
    /// Qualified name of the function that wrote this rule (differs from the group's function for amendments).
    pub origin: String,
    /// `@expect("dead-rule" | "void" | "unknown", reason)` above the rule.
    pub expects: Vec<Expect>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Expr {
    pub kind: ExprKind,
    pub ty: Type,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum Lit {
    Bool(bool),
    Int(BigInt),
    /// Exact value of a `Number`, `Money` or `Percent` (24% is 6/25). The expression type says which.
    Num(BigRational),
    Text(String),
    /// Days since 1970-01-01.
    Date(i64),
}

#[derive(Debug, Clone)]
pub enum ExprKind {
    Lit(Lit),
    /// `None` of type `Optional[T]` (`T` in `Expr::ty`).
    NoneLit,
    /// Wrap a `T` into `Optional[T]` (implicit conversion made explicit).
    Some(Box<Expr>),
    /// `Int` to `Number` promotion made explicit.
    IntToNum(Box<Expr>),
    Local(LocalId),
    Const(ConstId),
    Field { base: Box<Expr>, index: u32 },
    Call { func: FuncId, args: Vec<Expr> },
    Builtin { op: Builtin, args: Vec<Expr> },
    Unary { op: UnOp, expr: Box<Expr> },
    Binary { op: BinOp, lhs: Box<Expr>, rhs: Box<Expr> },
    If { cond: Box<Expr>, then: Box<Expr>, else_: Box<Expr> },
    Variant { enum_id: EnumId, index: u32 },
    Record { record: RecordId, fields: Vec<Expr> },
    /// `replace(base, field=value, ...)`: a copy of the record `base` with fields changed (by index, in source order).
    Replace { base: Box<Expr>, fields: Vec<(u32, Expr)> },
    /// The `T` of an `Optional[T]` known to be non-`None` (narrowed by a condition).
    Unwrap(Box<Expr>),
    List(Vec<Expr>),
    /// `{key: value, ...}`; a later duplicate key replaces the value of an earlier one.
    Dict(Vec<(Expr, Expr)>),
    /// List index (`Int`, from 0) or dict lookup. Fails at run time when out of range or missing.
    Index { base: Box<Expr>, index: Box<Expr> },
    /// `agg(elem for ... in iter if cond)`
    Aggregate { agg: Agg, iter: Iter, cond: Option<Box<Expr>>, elem: Box<Expr> },
    /// `next((elem for ... in iter if cond)[, default])`
    Next { iter: Iter, cond: Option<Box<Expr>>, elem: Box<Expr>, default: Option<Box<Expr>> },
    /// `min(xs[, key=lambda x: e])` / `max(xs[, key=lambda x: e])`: returns the winning element.
    ArgExtreme { is_max: bool, var: LocalId, iter: Box<Expr>, key: Box<Expr> },
    /// `sorted(xs[, key=lambda x: e][, reverse=rev])`: stably sorted list.
    Sorted { var: LocalId, iter: Box<Expr>, key: Box<Expr>, reverse: Box<Expr> },
    /// `reduce(lambda acc, x: body, xs, init)`: left fold.
    Reduce { acc: LocalId, var: LocalId, iter: Box<Expr>, init: Box<Expr>, body: Box<Expr> },
    /// `fails(expr)` or `fails(expr, "kind")`: only inside `test` blocks.
    Fails { expr: Box<Expr>, kind: Option<String> },
    /// `cites(expr)`: the cites of the rules that decided `expr` (`list[Text]`), only inside `test` blocks.
    Cites(Box<Expr>),
    /// Inside an `@amends` function's rule condition or body: the value the target's rule group
    /// would return without this amendment's rules.
    Prior,
}

/// What a generator or comprehension iterates over.
#[derive(Debug, Clone)]
pub enum Iter {
    /// `for var in iter`
    Single { var: LocalId, iter: Box<Expr> },
    /// `for v0, v1, ... in zip(i0, i1, ...)`: truncates to the shortest sequence.
    Zip { vars: Vec<LocalId>, iters: Vec<Expr> },
    /// `for index, var in enumerate(iter[, start])`: `index` starts at `start` (default 0).
    Enumerate { index: LocalId, var: LocalId, iter: Box<Expr>, start: Box<Expr> },
}

/// True if `rule`'s condition or body reads `prior`.
pub fn rule_uses_prior(rule: &Rule) -> bool {
    rule.cond.as_ref().is_some_and(expr_uses_prior) || block_uses_prior(&rule.body)
}

fn block_uses_prior(block: &[Stmt]) -> bool {
    block.iter().any(|s| match s {
        Stmt::Let { value, .. } | Stmt::Return(value) => expr_uses_prior(value),
        Stmt::If { cond, then, else_ } => expr_uses_prior(cond) || block_uses_prior(then) || block_uses_prior(else_),
        Stmt::Match { scrutinee, arms, .. } => expr_uses_prior(scrutinee) || arms.iter().any(|a| block_uses_prior(&a.body)),
        Stmt::Rules(g) => g.rules.iter().any(rule_uses_prior),
        Stmt::Assert { cond, message, .. } | Stmt::Assume { cond, message, .. } => {
            expr_uses_prior(cond) || message.as_ref().is_some_and(expr_uses_prior)
        }
    })
}

fn expr_uses_prior(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Prior => true,
        ExprKind::Lit(_) | ExprKind::NoneLit | ExprKind::Local(_) | ExprKind::Const(_) | ExprKind::Variant { .. } => false,
        ExprKind::Some(x)
        | ExprKind::IntToNum(x)
        | ExprKind::Unary { expr: x, .. }
        | ExprKind::Field { base: x, .. }
        | ExprKind::Unwrap(x)
        | ExprKind::Fails { expr: x, .. }
        | ExprKind::Cites(x) => expr_uses_prior(x),
        ExprKind::Call { args, .. } | ExprKind::Builtin { args, .. } | ExprKind::List(args) | ExprKind::Record { fields: args, .. } => {
            args.iter().any(expr_uses_prior)
        }
        ExprKind::Replace { base, fields } => expr_uses_prior(base) || fields.iter().any(|(_, v)| expr_uses_prior(v)),
        ExprKind::Dict(pairs) => pairs.iter().any(|(k, v)| expr_uses_prior(k) || expr_uses_prior(v)),
        ExprKind::Binary { lhs, rhs, .. } | ExprKind::Index { base: lhs, index: rhs } => expr_uses_prior(lhs) || expr_uses_prior(rhs),
        ExprKind::If { cond, then, else_ } => expr_uses_prior(cond) || expr_uses_prior(then) || expr_uses_prior(else_),
        ExprKind::Aggregate { iter, cond, elem, .. } => {
            iter_uses_prior(iter) || cond.as_ref().is_some_and(|c| expr_uses_prior(c)) || expr_uses_prior(elem)
        }
        ExprKind::Next { iter, cond, elem, default } => {
            iter_uses_prior(iter)
                || cond.as_ref().is_some_and(|c| expr_uses_prior(c))
                || expr_uses_prior(elem)
                || default.as_ref().is_some_and(|d| expr_uses_prior(d))
        }
        ExprKind::ArgExtreme { iter, key, .. } => expr_uses_prior(iter) || expr_uses_prior(key),
        ExprKind::Sorted { iter, key, reverse, .. } => expr_uses_prior(iter) || expr_uses_prior(key) || expr_uses_prior(reverse),
        ExprKind::Reduce { iter, init, body, .. } => expr_uses_prior(iter) || expr_uses_prior(init) || expr_uses_prior(body),
    }
}

fn iter_uses_prior(iter: &Iter) -> bool {
    match iter {
        Iter::Single { iter, .. } => expr_uses_prior(iter),
        Iter::Zip { iters, .. } => iters.iter().any(expr_uses_prior),
        Iter::Enumerate { iter, start, .. } => expr_uses_prior(iter) || expr_uses_prior(start),
    }
}

/// True if `e` references `local`.
pub fn expr_uses_local(e: &Expr, local: LocalId) -> bool {
    match &e.kind {
        ExprKind::Local(l) => *l == local,
        ExprKind::Lit(_) | ExprKind::NoneLit | ExprKind::Const(_) | ExprKind::Variant { .. } | ExprKind::Prior => false,
        ExprKind::Some(x)
        | ExprKind::IntToNum(x)
        | ExprKind::Unary { expr: x, .. }
        | ExprKind::Field { base: x, .. }
        | ExprKind::Unwrap(x)
        | ExprKind::Fails { expr: x, .. }
        | ExprKind::Cites(x) => expr_uses_local(x, local),
        ExprKind::Call { args, .. } | ExprKind::Builtin { args, .. } | ExprKind::List(args) | ExprKind::Record { fields: args, .. } => {
            args.iter().any(|a| expr_uses_local(a, local))
        }
        ExprKind::Replace { base, fields } => expr_uses_local(base, local) || fields.iter().any(|(_, v)| expr_uses_local(v, local)),
        ExprKind::Dict(pairs) => pairs.iter().any(|(k, v)| expr_uses_local(k, local) || expr_uses_local(v, local)),
        ExprKind::Binary { lhs, rhs, .. } | ExprKind::Index { base: lhs, index: rhs } => {
            expr_uses_local(lhs, local) || expr_uses_local(rhs, local)
        }
        ExprKind::If { cond, then, else_ } => {
            expr_uses_local(cond, local) || expr_uses_local(then, local) || expr_uses_local(else_, local)
        }
        ExprKind::Aggregate { iter, cond, elem, .. } => {
            iter_uses_local(iter, local) || cond.as_ref().is_some_and(|c| expr_uses_local(c, local)) || expr_uses_local(elem, local)
        }
        ExprKind::Next { iter, cond, elem, default } => {
            iter_uses_local(iter, local)
                || cond.as_ref().is_some_and(|c| expr_uses_local(c, local))
                || expr_uses_local(elem, local)
                || default.as_ref().is_some_and(|d| expr_uses_local(d, local))
        }
        ExprKind::ArgExtreme { iter, key, .. } => expr_uses_local(iter, local) || expr_uses_local(key, local),
        ExprKind::Sorted { iter, key, reverse, .. } => {
            expr_uses_local(iter, local) || expr_uses_local(key, local) || expr_uses_local(reverse, local)
        }
        ExprKind::Reduce { iter, init, body, .. } => {
            expr_uses_local(iter, local) || expr_uses_local(init, local) || expr_uses_local(body, local)
        }
    }
}

fn iter_uses_local(iter: &Iter, local: LocalId) -> bool {
    match iter {
        Iter::Single { iter, .. } => expr_uses_local(iter, local),
        Iter::Zip { iters, .. } => iters.iter().any(|i| expr_uses_local(i, local)),
        Iter::Enumerate { iter, start, .. } => expr_uses_local(iter, local) || expr_uses_local(start, local),
    }
}

/// Indices of the rules of `group` evaluated by `prior` when read from a rule with `origin`:
/// the merged group minus `origin`'s own rules, and minus any other relative amendment (an origin
/// that also uses `prior`) unless `origin` strictly outranks it via `beats` without a cycle.
/// Shared by `eval` and `smt` so concrete and symbolic semantics stay identical.
pub fn prior_rule_indices(group: &RuleGroup, origin: &str) -> Vec<usize> {
    use std::collections::{HashMap, HashSet};
    let mut relative_origins: HashSet<&str> = HashSet::new();
    for r in &group.rules {
        if rule_uses_prior(r) {
            relative_origins.insert(r.origin.as_str());
        }
    }
    let mut beats_origin: HashMap<&str, HashSet<&str>> = HashMap::new();
    for r in &group.rules {
        for &b in &r.beats {
            if let Some(target) = group.rules.get(b)
                && target.origin != r.origin
            {
                beats_origin.entry(r.origin.as_str()).or_default().insert(target.origin.as_str());
            }
        }
    }
    let can_reach = |start: &str, goal: &str| -> bool {
        let mut seen = HashSet::new();
        let mut stack = vec![start];
        while let Some(cur) = stack.pop() {
            if let Some(nexts) = beats_origin.get(cur) {
                for &n in nexts {
                    if n == goal {
                        return true;
                    }
                    if seen.insert(n) {
                        stack.push(n);
                    }
                }
            }
        }
        false
    };
    group
        .rules
        .iter()
        .enumerate()
        .filter(|(_, r)| {
            let o = r.origin.as_str();
            if o == origin {
                return false;
            }
            if relative_origins.contains(o) && (!can_reach(origin, o) || can_reach(o, origin)) {
                return false;
            }
            true
        })
        .map(|(i, _)| i)
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agg {
    Collect,
    Sum,
    Any,
    All,
    Min,
    Max,
    Count,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Builtin {
    Min,
    Max,
    Abs,
    Floor,
    Ceil,
    /// args: value, digits (`Int`)
    Round,
    Len,
    Range,
    /// `date(y, m, d)` with non-literal arguments (literal dates become `Lit::Date`). Invalid dates are a run-time error.
    Date,
    /// `add_months(d, n)`: same day `n` months later (negative goes back); clamps to the last day of a shorter month.
    AddMonths,
    /// `months_between(a, b)`: whole months from `a` to `b`, truncated toward zero and consistent
    /// with `add_months` (dateutil `relativedelta(b, a)` in months).
    MonthsBetween,
    /// `end_of_month(d)`: the last day of `d`'s month.
    EndOfMonth,
    /// `today()`: the date of application (`stone run --at`).
    Today,
    Year,
    Month,
    Day,
    /// args: who, action (`Text`), by (`Optional[Date]`), else_ (`Optional[T]`). `MustNot` has the same 4 args; `May` has the first 3.
    Must,
    May,
    MustNot,
    /// Norm lifecycle transitions (`Norm -> Norm`) and queries.
    Fulfill,
    Breach,
    Excuse,
    IsPending,
    IsFulfilled,
    IsBreached,
    IsExcused,
    /// `is_overdue(norm, on)`: true iff `norm` is `must`, `pending`, has a `by` date, and `on > by`.
    IsOverdue,
    /// Norm field projections: `n.by` (`Optional[Date]`), `n.action` (`Text`), `n.kind` (`Text`).
    NormBy,
    NormAction,
    NormKind,
    /// `x in xs` (args: x, xs): `xs` is a list, or a dict whose keys are searched.
    In,
    /// `x ** n` (args: x, n): `n` is a non-negative `Int` literal.
    Pow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
}

/// Arithmetic operators are typed by their operands (see the unit table in docs/spec.md):
/// `Mul` of `Money` and `Percent` multiplies the exact values. `Date + Int` adds days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    And,
    Or,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl BinOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::And => "and",
            BinOp::Or => "or",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
        }
    }

    pub fn is_cmp(self) -> bool {
        matches!(self, BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge)
    }

    fn prec(self) -> u8 {
        match self {
            BinOp::Or => 1,
            BinOp::And => 2,
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => 4,
            BinOp::Add | BinOp::Sub => 5,
            BinOp::Mul | BinOp::Div => 6,
        }
    }
}

/// True for a plain literal value (not a variable, call, or compound expression).
pub fn is_literal_expr(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Lit(_) | ExprKind::NoneLit | ExprKind::Variant { .. } => true,
        ExprKind::Some(x) | ExprKind::IntToNum(x) | ExprKind::Unwrap(x) => is_literal_expr(x),
        ExprKind::Unary { op: UnOp::Neg, expr } => is_literal_expr(expr),
        _ => false,
    }
}

/// Truncate a quote or long value to `max_chars` characters, appending `…`.
pub fn truncate_text(s: &str, max_chars: usize) -> String {
    match s.char_indices().nth(max_chars) {
        Some((end, _)) => format!("{}…", s[..end].trim_end()),
        None => s.to_string(),
    }
}

/// Render an IR expression back into readable Stone syntax for failure diagnostics.
pub fn format_expr(program: &Program, locals: &[Local], currency: char, expr: &Expr) -> String {
    fmt_expr(program, locals, currency, expr, 0)
}

/// Render a binary expression (`lhs op rhs`) with proper parentheses around operands.
pub fn format_binary(program: &Program, locals: &[Local], currency: char, op: BinOp, lhs: &Expr, rhs: &Expr) -> String {
    let p = op.prec();
    let l = fmt_expr(program, locals, currency, lhs, p);
    let r = fmt_expr(program, locals, currency, rhs, p + 1);
    format!("{l} {} {r}", op.symbol())
}

fn fmt_expr(program: &Program, locals: &[Local], cur: char, e: &Expr, parent_prec: u8) -> String {
    let wrap = |s: String, prec: u8| if prec < parent_prec { format!("({s})") } else { s };
    let local_name = |id: LocalId| locals.get(id.0 as usize).map_or("?", |l| l.name.as_str());
    match &e.kind {
        ExprKind::Lit(lit) => match lit {
            Lit::Bool(b) => if *b { "True" } else { "False" }.into(),
            Lit::Int(n) => n.to_string(),
            Lit::Num(r) => match e.ty {
                Type::Money => crate::value::format_money(r, Some(cur)),
                Type::Percent => crate::value::format_percent(r),
                _ => crate::value::format_rational(r),
            },
            Lit::Text(s) => format!("{s:?}"),
            Lit::Date(d) => crate::value::format_date(*d),
        },
        ExprKind::NoneLit => "None".into(),
        ExprKind::Some(x) | ExprKind::IntToNum(x) | ExprKind::Unwrap(x) => fmt_expr(program, locals, cur, x, parent_prec),
        ExprKind::Local(id) => local_name(*id).into(),
        ExprKind::Const(id) => program.const_(*id).name.clone(),
        ExprKind::Field { base, index } => {
            let b = fmt_expr(program, locals, cur, base, 9);
            let field = match &base.ty {
                Type::Record(rid) => program.record(*rid).fields.get(*index as usize).map_or("?", |(n, _)| n.as_str()),
                _ => "?",
            };
            format!("{b}.{field}")
        }
        ExprKind::Call { func, args } => {
            let name = &program.func(*func).name;
            let args: Vec<_> = args.iter().map(|a| fmt_expr(program, locals, cur, a, 0)).collect();
            format!("{name}({})", args.join(", "))
        }
        ExprKind::Builtin { op, args } => match op {
            Builtin::In if args.len() == 2 => {
                let a = fmt_expr(program, locals, cur, &args[0], 4);
                let b = fmt_expr(program, locals, cur, &args[1], 4);
                wrap(format!("{a} in {b}"), 4)
            }
            Builtin::Pow if args.len() == 2 => {
                let a = fmt_expr(program, locals, cur, &args[0], 8);
                let b = fmt_expr(program, locals, cur, &args[1], 8);
                wrap(format!("{a} ** {b}"), 8)
            }
            Builtin::NormBy if args.len() == 1 => format!("{}.by", fmt_expr(program, locals, cur, &args[0], 9)),
            Builtin::NormAction if args.len() == 1 => format!("{}.action", fmt_expr(program, locals, cur, &args[0], 9)),
            Builtin::NormKind if args.len() == 1 => format!("{}.kind", fmt_expr(program, locals, cur, &args[0], 9)),
            _ => {
                let name = match op {
                    Builtin::Min => "min",
                    Builtin::Max => "max",
                    Builtin::Abs => "abs",
                    Builtin::Floor => "floor",
                    Builtin::Ceil => "ceil",
                    Builtin::Round => "round",
                    Builtin::Len => "len",
                    Builtin::Range => "range",
                    Builtin::Date => "date",
                    Builtin::AddMonths => "add_months",
                    Builtin::MonthsBetween => "months_between",
                    Builtin::EndOfMonth => "end_of_month",
                    Builtin::Today => "today",
                    Builtin::Year => "year",
                    Builtin::Month => "month",
                    Builtin::Day => "day",
                    Builtin::Must => "must",
                    Builtin::May => "may",
                    Builtin::MustNot => "must_not",
                    Builtin::Fulfill => "fulfill",
                    Builtin::Breach => "breach",
                    Builtin::Excuse => "excuse",
                    Builtin::IsPending => "is_pending",
                    Builtin::IsFulfilled => "is_fulfilled",
                    Builtin::IsBreached => "is_breached",
                    Builtin::IsExcused => "is_excused",
                    Builtin::IsOverdue => "is_overdue",
                    Builtin::NormBy | Builtin::NormAction | Builtin::NormKind | Builtin::In | Builtin::Pow => unreachable!(),
                };
                let args: Vec<_> = args.iter().map(|a| fmt_expr(program, locals, cur, a, 0)).collect();
                format!("{name}({})", args.join(", "))
            }
        },
        ExprKind::Unary { op: UnOp::Neg, expr } => wrap(format!("-{}", fmt_expr(program, locals, cur, expr, 7)), 7),
        ExprKind::Unary { op: UnOp::Not, expr } => wrap(format!("not {}", fmt_expr(program, locals, cur, expr, 3)), 3),
        ExprKind::Binary { op, lhs, rhs } => {
            let p = op.prec();
            let l = fmt_expr(program, locals, cur, lhs, p);
            let r = fmt_expr(program, locals, cur, rhs, p + 1);
            wrap(format!("{l} {} {r}", op.symbol()), p)
        }
        ExprKind::If { cond, then, else_ } => {
            let t = fmt_expr(program, locals, cur, then, 1);
            let c = fmt_expr(program, locals, cur, cond, 1);
            let el = fmt_expr(program, locals, cur, else_, 0);
            wrap(format!("{t} if {c} else {el}"), 0)
        }
        ExprKind::Variant { enum_id, index } => {
            let info = program.enum_(*enum_id);
            info.variants.get(*index as usize).cloned().unwrap_or_else(|| "?".into())
        }
        ExprKind::Record { record, fields } => {
            let info = program.record(*record);
            let parts: Vec<_> = info
                .fields
                .iter()
                .zip(fields)
                .map(|((n, _), v)| format!("{n}={}", fmt_expr(program, locals, cur, v, 0)))
                .collect();
            format!("{}({})", info.name, parts.join(", "))
        }
        ExprKind::Replace { base, fields } => {
            let b = fmt_expr(program, locals, cur, base, 0);
            let mut parts = vec![b];
            if let Type::Record(rid) = base.ty {
                let info = program.record(rid);
                for (i, v) in fields {
                    let n = info.fields.get(*i as usize).map_or("?", |(n, _)| n.as_str());
                    parts.push(format!("{n}={}", fmt_expr(program, locals, cur, v, 0)));
                }
            }
            format!("replace({})", parts.join(", "))
        }
        ExprKind::List(items) => {
            let parts: Vec<_> = items.iter().map(|x| fmt_expr(program, locals, cur, x, 0)).collect();
            format!("[{}]", parts.join(", "))
        }
        ExprKind::Dict(pairs) => {
            let parts: Vec<_> = pairs
                .iter()
                .map(|(k, v)| format!("{}: {}", fmt_expr(program, locals, cur, k, 0), fmt_expr(program, locals, cur, v, 0)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
        ExprKind::Index { base, index } => {
            format!("{}[{}]", fmt_expr(program, locals, cur, base, 9), fmt_expr(program, locals, cur, index, 0))
        }
        ExprKind::Aggregate { agg, iter, cond, elem } => {
            let it = fmt_iter(program, locals, cur, iter);
            let filter = cond.as_ref().map(|c| format!(" if {}", fmt_expr(program, locals, cur, c, 0))).unwrap_or_default();
            let el = fmt_expr(program, locals, cur, elem, 0);
            match agg {
                Agg::Collect => format!("[{el} for {it}{filter}]"),
                Agg::Sum => format!("sum({el} for {it}{filter})"),
                Agg::Any => format!("any({el} for {it}{filter})"),
                Agg::All => format!("all({el} for {it}{filter})"),
                Agg::Min => format!("min({el} for {it}{filter})"),
                Agg::Max => format!("max({el} for {it}{filter})"),
                Agg::Count => format!("count({el} for {it}{filter})"),
            }
        }
        ExprKind::Next { iter, cond, elem, default } => {
            let it = fmt_iter(program, locals, cur, iter);
            let filter = cond.as_ref().map(|c| format!(" if {}", fmt_expr(program, locals, cur, c, 0))).unwrap_or_default();
            let el = fmt_expr(program, locals, cur, elem, 0);
            match default {
                Some(d) => format!("next(({el} for {it}{filter}), {})", fmt_expr(program, locals, cur, d, 0)),
                None => format!("next({el} for {it}{filter})"),
            }
        }
        ExprKind::ArgExtreme { is_max, iter, .. } => {
            let op = if *is_max { "max" } else { "min" };
            format!("{op}({}, ...)", fmt_expr(program, locals, cur, iter, 0))
        }
        ExprKind::Sorted { iter, .. } => format!("sorted({}, ...)", fmt_expr(program, locals, cur, iter, 0)),
        ExprKind::Reduce { iter, .. } => format!("reduce(..., {})", fmt_expr(program, locals, cur, iter, 0)),
        ExprKind::Cites(expr) => format!("cites({})", fmt_expr(program, locals, cur, expr, 0)),
        ExprKind::Fails { expr, kind } => match kind {
            Some(k) => format!("fails({}, {k:?})", fmt_expr(program, locals, cur, expr, 0)),
            None => format!("fails({})", fmt_expr(program, locals, cur, expr, 0)),
        },
        ExprKind::Prior => "prior".into(),
    }
}

fn fmt_iter(program: &Program, locals: &[Local], cur: char, iter: &Iter) -> String {
    let local_name = |id: LocalId| locals.get(id.0 as usize).map_or("?", |l| l.name.as_str());
    match iter {
        Iter::Single { var, iter } => format!("{} in {}", local_name(*var), fmt_expr(program, locals, cur, iter, 0)),
        Iter::Zip { vars, iters } => {
            let vs: Vec<_> = vars.iter().map(|v| local_name(*v)).collect();
            let is: Vec<_> = iters.iter().map(|i| fmt_expr(program, locals, cur, i, 0)).collect();
            format!("{} in zip({})", vs.join(", "), is.join(", "))
        }
        Iter::Enumerate { index, var, iter, .. } => {
            format!("{}, {} in enumerate({})", local_name(*index), local_name(*var), fmt_expr(program, locals, cur, iter, 0))
        }
    }
}
