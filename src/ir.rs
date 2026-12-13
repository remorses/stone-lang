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
    /// The result type of `@check` functions.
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
    pub funcs: Vec<Func>,
    pub tests: Vec<Test>,
    pub explores: std::collections::HashSet<FuncId>,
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
    /// Functions marked `@check`.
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
    pub span: Span,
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
    /// `@amends` functions: their rules were copied into the target; not callable.
    pub is_amendment: bool,
    /// When this function (this version) is in force: `@in_force` and `@repeals` of other laws.
    pub in_force: Window,
    /// Every version of the function (same name in one module), in declaration order, this one
    /// included; empty when there is one definition. A call picks the version in force at `today()`.
    pub versions: Vec<FuncId>,
    pub span: Span,
}

impl Func {
    pub fn local(&self, id: LocalId) -> &Local {
        &self.locals[id.0 as usize]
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
    pub pat: Pat,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pat {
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
    /// `agg(elem for var in iter if cond)`
    Aggregate { agg: Agg, var: LocalId, iter: Box<Expr>, cond: Option<Box<Expr>>, elem: Box<Expr> },
    /// `fails(expr)` or `fails(expr, "kind")`: only inside `test` blocks.
    Fails { expr: Box<Expr>, kind: Option<String> },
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
