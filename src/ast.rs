//! Untyped syntax tree produced by the parser. Names are not resolved yet.
//! Every node keeps its span for diagnostics.

use crate::diag::{FileId, Span};

#[derive(Clone, Debug, PartialEq)]
pub struct Module {
    pub file: FileId,
    /// Dotted module path, filled by the loader ("usc.t26.s164").
    pub path: String,
    pub doc: Option<String>,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Import(Import),
    Enum(EnumDef),
    Record(RecordDef),
    Const(ConstDef),
    Assert(Box<Stmt>),
    Func(FuncDef),
    Test(TestDef),
    TestLoop(TestLoop),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

/// `from a.b.c import x, y`
#[derive(Clone, Debug, PartialEq)]
pub struct Import {
    pub module: Vec<Ident>,
    pub names: Vec<Ident>,
    pub span: Span,
}

/// `class Name(Enum):` followed by one variant name per line.
#[derive(Clone, Debug, PartialEq)]
pub struct EnumDef {
    pub name: Ident,
    pub doc: Option<String>,
    pub variants: Vec<Ident>,
    pub span: Span,
}

/// `class Name:` followed by `field: Type` lines and `assume cond` invariants.
#[derive(Clone, Debug, PartialEq)]
pub struct RecordDef {
    pub name: Ident,
    pub doc: Option<String>,
    pub fields: Vec<Field>,
    pub invariants: Vec<Invariant>,
    pub span: Span,
}

/// `assume cond[, message]` in a class body: holds for every value of the record.
#[derive(Clone, Debug, PartialEq)]
pub struct Invariant {
    pub cond: Expr,
    pub message: Option<Expr>,
    /// The condition as written, for messages.
    pub text: String,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: Ident,
    pub ty: TypeExpr,
    pub span: Span,
}

/// `NAME = expr` or `NAME: Type = expr` at top level.
#[derive(Clone, Debug, PartialEq)]
pub struct ConstDef {
    /// Only `@expect(kind, reason)` applies to a constant.
    pub decorators: Vec<Decorator>,
    pub name: Ident,
    pub ty: Option<TypeExpr>,
    pub value: Expr,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FuncKind {
    /// `def name(...):`
    Def,
    /// `test name(...):`
    Property,
    /// `explore name(...):`
    Explore,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FuncDef {
    pub kind: FuncKind,
    pub decorators: Vec<Decorator>,
    pub name: Ident,
    pub params: Vec<Param>,
    /// `None` when there is no `-> Type` (`test` properties, `@invariant` or inferred `explore`).
    pub ret: Option<TypeExpr>,
    pub doc: Option<String>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

/// `test "name" [at date_expr]:`
#[derive(Clone, Debug, PartialEq)]
pub struct TestDef {
    pub name: StrLit,
    pub at: Option<Expr>,
    pub doc: Option<String>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

/// Top-level `for x in xs:` or `for a, b in [(...), ...]:` generating concrete `test` blocks.
#[derive(Clone, Debug, PartialEq)]
pub struct TestLoop {
    pub vars: Vec<Ident>,
    pub iter: TestLoopIter,
    pub tests: Vec<TestDef>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TestLoopIter {
    Expr(Expr),
    Tuples { rows: Vec<TupleRow>, span: Span },
}

impl TestLoopIter {
    pub fn span(&self) -> Span {
        match self {
            TestLoopIter::Expr(e) => e.span,
            TestLoopIter::Tuples { span, .. } => *span,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TupleRow {
    pub items: Vec<Expr>,
    pub span: Span,
}

/// `@amends(target)`, `@in_force(...)`, `@repeals(target)`, `@invariant(...)` or `@expect(kind, reason)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Decorator {
    pub name: Ident,
    pub args: Vec<Arg>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub name: Ident,
    pub ty: TypeExpr,
    pub span: Span,
}

/// `Money`, `Optional[Loss]`, `dict[Int, Money]`, `list[Loss]`.
#[derive(Clone, Debug, PartialEq)]
pub struct TypeExpr {
    pub name: Ident,
    pub args: Vec<TypeExpr>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    /// `x = expr`
    Let { name: Ident, value: Expr, span: Span },
    Return { value: Expr, span: Span },
    /// `if`/`elif` branches in order, then the optional `else` block.
    If { branches: Vec<(Expr, Vec<Stmt>)>, else_: Option<Vec<Stmt>>, span: Span },
    Match { scrutinee: Expr, cases: Vec<Case>, span: Span },
    Rule(Rule),
    RuleLoop { var: Ident, iter: Expr, body: Vec<Stmt>, span: Span },
    Assert { cond: Expr, message: Option<Expr>, span: Span },
    Assume { cond: Expr, message: Option<Expr>, span: Span },
    Pass { span: Span },
}

impl Stmt {
    pub fn span(&self) -> Span {
        match self {
            Stmt::Let { span, .. }
            | Stmt::Return { span, .. }
            | Stmt::If { span, .. }
            | Stmt::Match { span, .. }
            | Stmt::RuleLoop { span, .. }
            | Stmt::Assert { span, .. }
            | Stmt::Assume { span, .. }
            | Stmt::Pass { span } => *span,
            Stmt::Rule(r) => r.span,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Case {
    pub patterns: Vec<Pattern>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pattern {
    Int(String, Span),
    /// `_`
    Wildcard(Span),
    /// `None`
    None(Span),
    /// `JOINT` (a variant) or `value` (binds a non-`None` optional). Resolved by the type checker.
    Name(Ident),
    /// `Filing.JOINT`
    Path(Vec<Ident>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct StrLit {
    pub value: String,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RuleCond {
    /// `rule "c":`
    Always,
    /// `rule "c" if expr:`
    If(Expr),
    /// `rule "c" else:`
    Else,
}

/// `rule "cite" if cond, beats "a", "b":` then a block whose first statement may be a quote string.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    /// Only `@expect(kind, reason)` applies to a rule.
    pub decorators: Vec<Decorator>,
    pub cite: Expr,
    pub cond: RuleCond,
    pub beats: Vec<Expr>,
    pub quote: Option<StrLit>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Currency {
    Usd,
    Eur,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    /// Digits with underscores removed: "40000".
    Int(String),
    /// Exact decimal text: "1.75".
    Number(String),
    /// Decimal text of the percentage as written: "24" for `24%`, "3.5" for `3.5%`.
    Percent(String),
    /// Exact decimal text of the amount: "40000", "1.50".
    Money { currency: Currency, amount: String },
    Str(String),
    Bool(bool),
    None,
    Name(Ident),
    Attr { base: Box<Expr>, attr: Ident },
    Call { func: Box<Expr>, args: Vec<Arg> },
    Index { base: Box<Expr>, index: Box<Expr> },
    Unary { op: UnOp, expr: Box<Expr> },
    Binary { op: BinOp, lhs: Box<Expr>, rhs: Box<Expr> },
    /// `a < b <= c`: `first` then `(op, operand)` pairs.
    Compare { first: Box<Expr>, rest: Vec<(CmpOp, Expr)> },
    /// `then if cond else else_`
    IfElse { cond: Box<Expr>, then: Box<Expr>, else_: Box<Expr> },
    List(Vec<Expr>),
    Comprehension(Box<Expr>),
    /// `{key: value, ...}`
    Dict(Vec<(Expr, Expr)>),
    /// `elem for var[, var2...] in iter if cond`; only valid in comprehensions and aggregate/next calls.
    Generator { elem: Box<Expr>, vars: Vec<Ident>, iter: Box<Expr>, cond: Option<Box<Expr>> },
    /// `lambda x[, y...]: expr`; only valid as an argument to builtins (`sorted`, `min`, `max`, `reduce`).
    Lambda { params: Vec<Ident>, body: Box<Expr> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arg {
    /// `Some` for `key=value`.
    pub name: Option<Ident>,
    pub value: Expr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    /// `**`
    Pow,
    And,
    Or,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    In,
    NotIn,
    /// `is None`, sugar for `== None`.
    Is,
    IsNot,
}
