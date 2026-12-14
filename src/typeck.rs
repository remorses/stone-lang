//! Name resolution, type checking and lowering from `ast` to typed `ir`.
//!
//! Phases, in order: declare items, resolve imports, record fields, signatures,
//! constants (in dependency order), time (`@in_force` windows, versions, `@repeals`),
//! function bodies, then merge `@amends` rules into their targets and resolve `beats`
//! cites to indices. Errors are collected; a failed
//! expression gets `Type::Error`, which every later check accepts silently, so one
//! mistake gives one message (Cedar validator style).

use crate::ast::{self, ExprKind as A};
use crate::diag::{Diagnostic, Span};
use crate::ir::{self, Agg, BinOp, Builtin, ConstId, EnumId, ExprKind as K, FuncId, Lit, LocalId, RecordId, Type};
use crate::value;
use num_bigint::BigInt;
use num_rational::BigRational;
use std::collections::HashMap;
use std::fmt::Write;

/// Lower parsed modules (in dependency order) to one typed program.
/// On errors the program may be partial; callers must not run it.
pub fn lower(modules: &[ast::Module]) -> (ir::Program, Vec<Diagnostic>) {
    let mut c = Checker::new(modules);
    c.declare();
    c.resolve_imports();
    c.resolve_records();
    c.resolve_signatures();
    c.lower_invariants();
    for i in 0..c.consts.len() {
        c.lower_const(i, None);
    }
    c.resolve_time();
    c.resolve_state_invariants();
    for fi in 0..c.funcs.len() {
        c.lower_func(fi);
    }
    c.apply_amendments();
    c.resolve_beats();
    c.lower_tests();
    c.lower_assertions();
    c.check_timeless_items();
    c.p.currencies = c.currency.into_iter().map(|(file, (currency, _))| {
        (file, match currency { ast::Currency::Usd => '$', ast::Currency::Eur => '€' })
    }).collect();
    (c.p, c.diags)
}

const BUILTINS: &[&str] = &[
    "min", "max", "abs", "floor", "ceil", "round", "len", "range", "date", "year", "month", "day", "must", "may",
    "must_not", "fulfill", "breach", "excuse", "is_pending", "is_fulfilled", "is_breached", "is_excused", "is_overdue",
    "add_months", "sum", "any", "all", "count", "today", "months_between", "end_of_month", "replace",
    "fails", "sorted", "next", "reduce", "zip", "enumerate",
];

/// Maximum bounded trace depth accepted by `@invariant(..., depth=k)` and `--depth k`.
pub const MAX_BMC_DEPTH: u32 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Def {
    Enum(EnumId),
    Record(RecordId),
    /// Index into `Checker::consts` (declaration order, not the final `ConstId`).
    Const(usize),
    Func(FuncId),
}

enum Target {
    Def(Def),
    Variant(EnumId, u32),
}

enum Resolved {
    Local(LocalId),
    Def(Def),
    Variant(EnumId, u32),
    Ambiguous(Vec<(EnumId, u32)>),
    Unknown,
}

enum ConstState {
    Todo,
    Busy,
    Done(ConstId, Type),
}

struct ConstSlot<'a> {
    def: &'a ast::ConstDef,
    module: usize,
    state: ConstState,
}

struct FuncSlot<'a> {
    def: &'a ast::FuncDef,
    module: usize,
    amends: Vec<&'a ast::Expr>,
    targets: Vec<FuncId>,
    state: FuncState,
    in_force: Option<&'a ast::Decorator>,
    repeals: Option<&'a ast::Expr>,
    invariant: Option<&'a ast::Decorator>,
}

/// What the decorators of one `def` say.
struct Decorations<'a> {
    is_check: bool,
    amends: Vec<&'a ast::Expr>,
    in_force: Option<&'a ast::Decorator>,
    repeals: Option<&'a ast::Expr>,
    invariant: Option<&'a ast::Decorator>,
    expects: Vec<ir::Expect>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FuncState {
    Todo,
    Busy,
    Done,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ctx {
    Const,
    Func,
    Check,
    Test,
}

/// Lowering state of one function body or constant.
struct Body {
    module: usize,
    ctx: Ctx,
    ret: Type,
    locals: Vec<ir::Local>,
    scopes: Vec<HashMap<String, LocalId>>,
    /// Substitute the current rule-loop binding before emitting IR.
    row: Option<(LocalId, ir::Expr)>,
    /// No statement other than `assume` or `pass` was lowered yet (preconditions go here).
    at_start: bool,
    /// Optional paths known to be non-`None` here (narrowing); read as their `T`.
    narrow: Vec<Path>,
    /// True inside an `@amends` function's rule conditions and bodies (enables `prior`).
    in_amendment: bool,
}

/// A local and the record fields under it: `c.spouse` is `(c, [index of spouse])`.
type Path = (LocalId, Vec<u32>);

impl Body {
    fn span(&self, span: Span) -> Span {
        Span { row: self.row.as_ref().and_then(|(_, item)| item.span.row), ..span }
    }

    fn lookup(&self, name: &str) -> Option<LocalId> {
        self.scopes.iter().rev().find_map(|s| s.get(name).copied())
    }

    fn bind(&mut self, name: &str, ty: Type, span: Span) -> LocalId {
        let id = LocalId(self.locals.len() as u32);
        self.locals.push(ir::Local { name: name.to_string(), ty, span });
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), id);
        }
        id
    }
}

/// What a pattern covers, for exhaustiveness.
enum Cover {
    All,
    Slot(usize),
    Int(BigInt),
    /// The pattern had an error; skip coverage checks to avoid cascades.
    Error,
}

enum MatchKind {
    Int,
    Enum(EnumId),
    Opt(Type),
    Error,
}

#[derive(Clone)]
struct Citations {
    span: Span,
    beats: Vec<ast::StrLit>,
}

struct Checker<'a> {
    modules: &'a [ast::Module],
    module_index: HashMap<String, usize>,
    /// Items defined in each module, with the span of their name.
    own: Vec<HashMap<String, (Def, Span)>>,
    /// Names visible in each module: own items and imports.
    scope: Vec<HashMap<String, Def>>,
    consts: Vec<ConstSlot<'a>>,
    funcs: Vec<FuncSlot<'a>>,
    record_defs: Vec<(&'a ast::RecordDef, usize)>,
    test_defs: Vec<(&'a ast::TestDef, usize)>,
    /// `beats` cites of each function's rule group, parallel to its rules; resolved after amendments.
    beats: Vec<Vec<Citations>>,
    /// Functions defined under one name in one module (candidate versions), in declaration order.
    version_groups: Vec<Vec<usize>>,
    /// Currency of each module, keyed by file.
    currency: std::collections::HashMap<crate::diag::FileId, (ast::Currency, Span)>,
    p: ir::Program,
    diags: Vec<Diagnostic>,
}

impl<'a> Checker<'a> {
    fn new(modules: &'a [ast::Module]) -> Checker<'a> {
        Checker {
            modules,
            module_index: HashMap::new(),
            own: vec![],
            scope: vec![],
            consts: vec![],
            funcs: vec![],
            record_defs: vec![],
            test_defs: vec![],
            beats: vec![],
            version_groups: vec![],
            currency: Default::default(),
            p: ir::Program::default(),
            diags: vec![],
        }
    }

    fn err(&mut self, code: &'static str, message: impl Into<String>, span: Span) {
        self.diags.push(Diagnostic::error(code, message, span));
    }

    fn ty_name(&self, t: &Type) -> String {
        type_name(&self.p, t)
    }

    // ---------------------------------------------------------------- items

    fn declare(&mut self) {
        let modules = self.modules;
        for (mi, m) in modules.iter().enumerate() {
            self.module_index.insert(m.path.clone(), mi);
            self.p.modules.push(ir::ModuleInfo { path: m.path.clone(), doc: m.doc.clone() });
            self.own.push(HashMap::new());
            for item in &m.items {
                match item {
                    ast::Item::Import(_) | ast::Item::Assert(_) => {}
                    ast::Item::Enum(e) => {
                        let mut variants: Vec<String> = vec![];
                        for v in &e.variants {
                            if variants.contains(&v.name) {
                                self.err("name", format!("variant `{}` is defined twice", v.name), v.span);
                                continue;
                            }
                            variants.push(v.name.clone());
                        }
                        if variants.is_empty() {
                            self.err("type", format!("enum `{}` has no variants", e.name.name), e.name.span);
                        }
                        let id = EnumId(self.p.enums.len() as u32);
                        let qualified = qualify(&m.path, &e.name.name);
                        self.p.enums.push(ir::EnumInfo { name: e.name.name.clone(), qualified, variants, span: e.span });
                        self.define(mi, &e.name, Def::Enum(id));
                    }
                    ast::Item::Record(r) => {
                        let id = RecordId(self.p.records.len() as u32);
                        let qualified = qualify(&m.path, &r.name.name);
                        self.p.records.push(ir::RecordInfo { name: r.name.name.clone(), qualified, fields: vec![], invariants: vec![], span: r.span });
                        self.record_defs.push((r, mi));
                        self.define(mi, &r.name, Def::Record(id));
                    }
                    ast::Item::Const(c) => {
                        self.consts.push(ConstSlot { def: c, module: mi, state: ConstState::Todo });
                        self.define(mi, &c.name, Def::Const(self.consts.len() - 1));
                    }
                    ast::Item::Func(f) => {
                        let id = FuncId(self.p.funcs.len() as u32);
                        let Decorations { is_check, amends, in_force, repeals, invariant, expects } = self.decorators(f, id);
                        self.p.funcs.push(ir::Func {
                            id,
                            name: f.name.name.clone(),
                            qualified: qualify(&m.path, &f.name.name),
                            module: mi as u32,
                            doc: f.doc.clone(),
                            params: vec![],
                            locals: vec![],
                            ret: Type::Error,
                            body: vec![],
                            is_check,
                            invariant: None,
                            is_amendment: !amends.is_empty(),
                            in_force: ir::Window::default(),
                            versions: vec![],
                            expects,
                            span: f.span,
                        });
                        self.funcs.push(FuncSlot { def: f, module: mi, amends, targets: vec![], state: FuncState::Todo, in_force, repeals, invariant });
                        self.beats.push(vec![]);
                        // A second `def` of a name is a version; `resolve_time` checks it.
                        match self.own[mi].get(&f.name.name) {
                            Some(&(Def::Func(prev), _)) => {
                                let prev = prev.0 as usize;
                                match self.version_groups.iter_mut().find(|g| g.contains(&prev)) {
                                    Some(g) => g.push(id.0 as usize),
                                    None => self.version_groups.push(vec![prev, id.0 as usize]),
                                }
                            }
                            _ => self.define(mi, &f.name, Def::Func(id)),
                        }
                    }
                    ast::Item::Test(t) => {
                        if let Some((prev, _)) = self.test_defs.iter().find(|(prev, pmi)| *pmi == mi && prev.name.value == t.name.value) {
                            let d = Diagnostic::error("name", format!("test {:?} is defined twice in this module", t.name.value), t.name.span)
                                .with_label(prev.name.span, "first defined here");
                            self.diags.push(d);
                        } else {
                            self.test_defs.push((t, mi));
                        }
                    }
                }
            }
        }
    }

    fn define(&mut self, mi: usize, name: &ast::Ident, def: Def) {
        if let Some((_, prev)) = self.own[mi].get(&name.name) {
            let d = Diagnostic::error("name", format!("`{}` is defined twice in this module", name.name), name.span)
                .with_label(*prev, "first defined here");
            self.diags.push(d);
            return;
        }
        self.own[mi].insert(name.name.clone(), (def, name.span));
    }

    fn decorators(&mut self, f: &'a ast::FuncDef, id: FuncId) -> Decorations<'a> {
        let mut is_check = false;
        let mut explore = None;
        let mut amends = vec![];
        let mut in_force = None;
        let mut repeals = None;
        let mut invariant = None;
        for d in &f.decorators {
            match d.name.name.as_str() {
                "check" => {
                    if !d.args.is_empty() {
                        self.err("syntax", "`@check` takes no arguments", d.span);
                    }
                    is_check = true;
                }
                "explore" => {
                    if !d.args.is_empty() {
                        self.err("syntax", "`@explore` takes no arguments", d.span);
                    }
                    explore = Some(d.span);
                }
                "invariant" if invariant.is_some() => self.err("syntax", "`@invariant` is given twice", d.span),
                "invariant" => invariant = Some(d),
                "amends" => {
                    if d.args.is_empty() || d.args.iter().any(|a| a.name.is_some()) {
                        self.err("syntax", "`@amends` takes one or more function names: `@amends(f, g)`", d.span);
                    }
                    amends.extend(d.args.iter().map(|a| &a.value));
                }
                "in_force" if in_force.is_some() => self.err("syntax", "`@in_force` is given twice", d.span),
                "in_force" => in_force = Some(d),
                "repeals" if repeals.is_some() => self.err("syntax", "`@repeals` is given twice; write one repeal function per repealed function", d.span),
                "repeals" => match d.args.as_slice() {
                    [arg] if arg.name.is_none() => repeals = Some(&arg.value),
                    _ => self.err("syntax", "`@repeals` takes one function name: `@repeals(module.function)`", d.span),
                },
                "expect" => {}
                other => self.err(
                    "name",
                    format!("unknown decorator `@{other}`; use `@check`, `@invariant`, `@explore`, `@amends(target)`, `@in_force(since=..., until=...)`, `@repeals(target)` or `@expect(kind, reason)`"),
                    d.name.span,
                ),
            }
        }
        let mut expects = self.expects(&f.decorators, false);
        if !amends.is_empty() && !expects.is_empty() {
            self.err("amend", "an `@amends` function is not checked on its own: put `@expect` on the target function, or above a `rule` of the amendment", expects[0].span);
            expects.clear();
        }
        let is_prop = is_check || invariant.is_some();
        if is_check && invariant.is_some() {
            self.err("type", "a function cannot be both `@check` and `@invariant`", f.name.span);
            invariant = None;
        }
        if let Some(span) = explore {
            if is_prop || !amends.is_empty() || repeals.is_some() {
                self.err("type", "`@explore` cannot be combined with `@check`, `@invariant`, `@amends` or `@repeals`", span);
            } else {
                self.p.explores.insert(id);
            }
        }
        if is_prop && !amends.is_empty() {
            let what = if is_check { "`@check`" } else { "`@invariant`" };
            self.err("amend", format!("a function cannot be both {what} and `@amends`"), f.name.span);
            amends.clear();
        }
        if repeals.is_some() && (is_prop || !amends.is_empty()) {
            self.err("repeal", "a `@repeals` function cannot be `@check`, `@invariant` or `@amends`", f.name.span);
            repeals = None;
        }
        Decorations { is_check, amends, in_force, repeals, invariant, expects }
    }

    /// `@expect(kind, reason)` decorators of a function, a constant or a rule (docs/spec.md section 9).
    /// Other decorators are reported here only for constants and rules, which accept nothing else.
    fn expects(&mut self, decorators: &[ast::Decorator], on_rule: bool) -> Vec<ir::Expect> {
        let mut out = Vec::new();
        for d in decorators {
            if d.name.name != "expect" {
                continue;
            }
            let texts: Vec<Option<&str>> = d.args.iter().map(|a| match (&a.name, &a.value.kind) {
                (None, A::Str(s)) => Some(s.as_str()),
                _ => None,
            }).collect();
            let [Some(kind), Some(reason)] = texts.as_slice() else {
                self.err("syntax", "`@expect` takes a finding kind and a reason, both strings: `@expect(\"gap\", \"why the law leaves this case open\")`", d.span);
                continue;
            };
            let Some(kind) = ir::EXPECT_KINDS.iter().find(|k| *k == kind) else {
                let kinds: Vec<String> = ir::EXPECT_KINDS.iter().map(|k| format!("{k:?}")).collect();
                self.err("syntax", format!("unknown finding kind {kind:?}; expected one of: {}", kinds.join(", ")), d.args[0].value.span);
                continue;
            };
            if reason.trim().is_empty() {
                self.err("syntax", "the reason of `@expect` cannot be empty: say why the finding is accepted", d.args[1].value.span);
                continue;
            }
            if on_rule && !matches!(*kind, "dead-rule" | "unknown") {
                self.err("syntax", format!("a rule can only expect \"dead-rule\" or \"unknown\"; put `@expect({kind:?}, ...)` on the function"), d.args[0].value.span);
                continue;
            }
            if !on_rule && *kind == "dead-rule" {
                self.err("syntax", "a dead rule belongs to its rule: put `@expect(\"dead-rule\", ...)` on the line above the `rule`", d.args[0].value.span);
                continue;
            }
            out.push(ir::Expect { kind, reason: reason.to_string(), span: d.span });
        }
        out
    }

    /// Constants and rules accept only `@expect`.
    fn only_expects(&mut self, decorators: &[ast::Decorator], what: &str, on_rule: bool) -> Vec<ir::Expect> {
        for d in decorators.iter().filter(|d| d.name.name != "expect") {
            self.err("name", format!("`@{}` does not apply to {what}; only `@expect(kind, reason)` does", d.name.name), d.name.span);
        }
        self.expects(decorators, on_rule)
    }

    fn resolve_imports(&mut self) {
        let modules = self.modules;
        for (mi, m) in modules.iter().enumerate() {
            let mut scope: HashMap<String, Def> = self.own[mi].iter().map(|(k, (d, _))| (k.clone(), *d)).collect();
            for item in &m.items {
                let ast::Item::Import(imp) = item else { continue };
                let path = join_idents(&imp.module);
                let Some(&ti) = self.module_index.get(&path) else {
                    self.err("name", format!("unknown module `{path}`"), idents_span(&imp.module, imp.span));
                    continue;
                };
                for n in &imp.names {
                    let Some(&(def, _)) = self.own[ti].get(&n.name) else {
                        let mut d = Diagnostic::error("name", format!("module `{path}` has no `{}`", n.name), n.span);
                        if path.starts_with("std.")
                            && let Some(name) = self.own[ti].keys().min_by_key(|name| (strsim::levenshtein(&n.name, name), *name))
                        {
                            d = d.with_note(format!("did you mean `{name}`?"));
                        }
                        self.diags.push(d);
                        continue;
                    };
                    match scope.get(&n.name) {
                        Some(d) if *d == def => {}
                        Some(_) => self.err("name", format!("`{}` is already defined in this module", n.name), n.span),
                        None => {
                            scope.insert(n.name.clone(), def);
                        }
                    }
                }
            }
            self.scope.push(scope);
        }
    }

    fn resolve_type(&mut self, mi: usize, t: &ast::TypeExpr) -> Type {
        let name = t.name.name.as_str();
        let want_args = match name {
            "Optional" | "list" => 1,
            "dict" => 2,
            _ => 0,
        };
        if t.args.len() != want_args {
            let msg = match want_args {
                0 => format!("`{name}` takes no type arguments"),
                1 => format!("`{name}` takes one type argument: `{name}[T]`"),
                _ => format!("`{name}` takes two type arguments: `{name}[K, V]`"),
            };
            self.err("type", msg, t.span);
            return Type::Error;
        }
        match name {
            "Bool" => Type::Bool,
            "Int" => Type::Int,
            "Number" => Type::Number,
            "Money" => Type::Money,
            "Percent" => Type::Percent,
            "Text" => Type::Text,
            "Date" => Type::Date,
            "Norm" => Type::Norm,
            "Optional" => {
                let inner = self.resolve_type(mi, &t.args[0]);
                if matches!(inner, Type::Optional(_)) {
                    self.err("type", "`Optional[Optional[...]]` is not allowed", t.span);
                    return Type::Error;
                }
                Type::Optional(Box::new(inner))
            }
            "list" => Type::List(Box::new(self.resolve_type(mi, &t.args[0]))),
            "dict" => {
                let k = self.resolve_type(mi, &t.args[0]);
                let v = self.resolve_type(mi, &t.args[1]);
                if !has_error(&k) && !is_dict_key(&k) {
                    let msg = format!("`{}` cannot be a dict key; use Int, Number, Money, Percent, Bool, Text, Date or an Enum", self.ty_name(&k));
                    self.err("type", msg, t.args[0].span);
                    return Type::Error;
                }
                Type::Dict(Box::new(k), Box::new(v))
            }
            _ => {
                let def = if name.contains('.') {
                    let parts: Vec<&str> = name.split('.').collect();
                    match self.resolve_qualified(&parts) {
                        Some(Target::Def(d)) => Some(d),
                        _ => None,
                    }
                } else {
                    self.scope[mi].get(name).copied()
                };
                match def {
                    Some(Def::Enum(e)) => Type::Enum(e),
                    Some(Def::Record(r)) => Type::Record(r),
                    Some(_) => {
                        self.err("type", format!("`{name}` is not a type"), t.name.span);
                        Type::Error
                    }
                    None => {
                        self.err("name", format!("unknown type `{name}`"), t.name.span);
                        Type::Error
                    }
                }
            }
        }
    }

    /// `a.b.c.name` or `a.b.c.Enum.VARIANT`, looking up the longest module prefix.
    fn resolve_qualified(&self, parts: &[&str]) -> Option<Target> {
        for k in (1..parts.len()).rev() {
            let Some(&mi) = self.module_index.get(&parts[..k].join(".")) else { continue };
            let rest = &parts[k..];
            let Some(&(def, _)) = self.own[mi].get(rest[0]) else { continue };
            match (rest.len(), def) {
                (1, _) => return Some(Target::Def(def)),
                (2, Def::Enum(e)) => {
                    let i = self.p.enum_(e).variants.iter().position(|v| v == rest[1])?;
                    return Some(Target::Variant(e, i as u32));
                }
                _ => return None,
            }
        }
        None
    }

    fn resolve_records(&mut self) {
        for ri in 0..self.record_defs.len() {
            let (rdef, mi) = self.record_defs[ri];
            let mut fields: Vec<(String, Type)> = vec![];
            for f in &rdef.fields {
                if fields.iter().any(|(n, _)| *n == f.name.name) {
                    self.err("name", format!("field `{}` is defined twice", f.name.name), f.name.span);
                    continue;
                }
                let ty = self.resolve_type(mi, &f.ty);
                fields.push((f.name.name.clone(), ty));
            }
            self.p.records[ri].fields = fields;
        }
        for ri in 0..self.p.records.len() {
            let start = RecordId(ri as u32);
            let mut seen = vec![start];
            if self.contains_record(start, start, &mut seen) {
                let name = self.p.records[ri].name.clone();
                let span = self.record_defs[ri].0.name.span;
                let d = Diagnostic::error("type", format!("record `{name}` contains itself"), span)
                    .with_note(format!("use `Optional[{name}]`, `list[{name}]` or `dict[..., {name}]` for the field"));
                self.diags.push(d);
            }
        }
    }

    /// Does `cur` contain `start` through fields of record type (not through Optional, list, dict)?
    fn contains_record(&self, start: RecordId, cur: RecordId, seen: &mut Vec<RecordId>) -> bool {
        for (_, ty) in &self.p.record(cur).fields {
            let Type::Record(x) = ty else { continue };
            if *x == start {
                return true;
            }
            if seen.contains(x) {
                continue;
            }
            seen.push(*x);
            if self.contains_record(start, *x, seen) {
                return true;
            }
        }
        false
    }

    /// `assume` lines of class bodies: conditions over the fields, which are the first locals.
    fn lower_invariants(&mut self) {
        for ri in 0..self.record_defs.len() {
            let (rdef, mi) = self.record_defs[ri];
            if rdef.invariants.is_empty() {
                continue;
            }
            let locals: Vec<ir::Local> = self.p.records[ri]
                .fields
                .iter()
                .map(|(name, ty)| {
                    let span = rdef.fields.iter().find(|f| f.name.name == *name).map_or(rdef.span, |f| f.name.span);
                    ir::Local { name: name.clone(), ty: ty.clone(), span }
                })
                .collect();
            let scope: HashMap<String, LocalId> = locals.iter().enumerate().map(|(i, l)| (l.name.clone(), LocalId(i as u32))).collect();
            let mut invariants = vec![];
            for inv in &rdef.invariants {
                let mut b = Body { module: mi, ctx: Ctx::Func, ret: Type::Unit, locals: locals.clone(), scopes: vec![scope.clone()], row: None, at_start: false, narrow: vec![], in_amendment: false };
                let cond = self.check(&mut b, &inv.cond, &Type::Bool);
                let (_, when_false) = facts(&cond, None);
                let message = inv.message.as_ref().map(|m| self.narrowed(&mut b, when_false, |c, b| c.check(b, m, &Type::Text)));
                invariants.push(ir::Invariant { cond, message, text: inv.text.clone(), locals: b.locals, span: inv.span });
            }
            self.p.records[ri].invariants = invariants;
        }
    }

    fn resolve_signatures(&mut self) {
        for fi in 0..self.funcs.len() {
            let (def, mi) = (self.funcs[fi].def, self.funcs[fi].module);
            let mut locals: Vec<ir::Local> = vec![];
            for p in &def.params {
                if locals.iter().any(|l| l.name == p.name.name) {
                    self.err("name", format!("parameter `{}` is defined twice", p.name.name), p.name.span);
                }
                let ty = self.resolve_type(mi, &p.ty);
                locals.push(ir::Local { name: p.name.name.clone(), ty, span: p.name.span });
            }
            let is_prop = self.p.funcs[fi].is_check || self.funcs[fi].invariant.is_some();
            let ret = if is_prop {
                if let Some(t) = &def.ret {
                    let what = if self.p.funcs[fi].is_check { "`@check`" } else { "`@invariant`" };
                    self.err("type", format!("{what} functions do not return a value; remove `-> ...`"), t.span);
                }
                Type::Unit
            } else {
                match &def.ret {
                    Some(t) => self.resolve_type(mi, t),
                    None if self.p.explores.contains(&self.p.funcs[fi].id) => Type::Error,
                    None => {
                        self.err("type", format!("`{}` needs a return type: `-> Type`", def.name.name), def.name.span);
                        Type::Error
                    }
                }
            };
            let f = &mut self.p.funcs[fi];
            f.params = (0..locals.len()).map(|i| LocalId(i as u32)).collect();
            f.locals = locals;
            f.ret = ret;
        }
        for fi in 0..self.funcs.len() {
            for e in std::mem::take(&mut self.funcs[fi].amends) {
                let Some(t) = self.resolve_amends(fi, e) else { continue };
                if self.funcs[fi].targets.contains(&t) {
                    self.err("amend", "duplicate amendment target", e.span);
                    continue;
                }
                self.check_amendment(fi, t);
            }
        }
    }

    fn is_inferred_explore(&self, fi: usize) -> bool {
        self.p.explores.contains(&self.p.funcs[fi].id) && self.funcs[fi].def.ret.is_none()
    }

    fn check_amendment(&mut self, fi: usize, t: FuncId) {
        if self.is_inferred_explore(t.0 as usize) {
            self.err("amend", format!("`{}` is `@explore` without a return type; add `-> Type` to amend it", self.p.funcs[t.0 as usize].name), self.funcs[fi].def.name.span);
            return;
        }
        let (a, tf) = (&self.p.funcs[fi], &self.p.funcs[t.0 as usize]);
        let sig = |f: &ir::Func| -> (Vec<Type>, Type) { (f.locals[..f.params.len()].iter().map(|l| l.ty.clone()).collect(), f.ret.clone()) };
        let (a_sig, t_sig) = (sig(a), sig(tf));
        let broken = a_sig.0.iter().chain(t_sig.0.iter()).chain([&a_sig.1, &t_sig.1]).any(has_error);
        if broken {
            return;
        }
        if a_sig != t_sig {
            let shown = format!(
                "({}) -> {}",
                t_sig.0.iter().map(|t| self.ty_name(t)).collect::<Vec<_>>().join(", "),
                self.ty_name(&t_sig.1)
            );
            let d = Diagnostic::error(
                "amend",
                format!("`{}` must have the same parameter types and return type as `{}`", a.name, tf.name),
                self.funcs[fi].def.name.span,
            )
            .with_label(self.funcs[t.0 as usize].def.name.span, format!("target: {shown}"));
            self.diags.push(d);
            return;
        }
        self.funcs[fi].targets.push(t);
    }

    fn resolve_amends(&mut self, fi: usize, e: &'a ast::Expr) -> Option<FuncId> {
        let (t, shown) = self.resolve_func_ref(fi, e, "amend", "@amends")?;
        let tf = &self.p.funcs[t.0 as usize];
        if t.0 as usize == fi {
            self.err("amend", "a function cannot amend itself", e.span);
        } else if tf.is_amendment {
            self.err("amend", format!("`{shown}` is an amendment; amend the function it amends"), e.span);
        } else if tf.is_check || self.funcs[t.0 as usize].invariant.is_some() {
            let what = if tf.is_check { "`@check`" } else { "`@invariant`" };
            self.err("amend", format!("`{shown}` is a {what} function and cannot be amended"), e.span);
        } else {
            return Some(t);
        }
        None
    }

    /// The function a decorator argument names (`target` or `module.target`), with its text.
    fn resolve_func_ref(&mut self, fi: usize, e: &'a ast::Expr, code: &'static str, decorator: &str) -> Option<(FuncId, String)> {
        let Some(parts) = flatten(e) else {
            self.err(code, format!("`{decorator}` needs a function name"), e.span);
            return None;
        };
        let names: Vec<&str> = parts.iter().map(|p| p.name.as_str()).collect();
        let target = if names.len() == 1 {
            self.scope[self.funcs[fi].module].get(names[0]).map(|d| Target::Def(*d))
        } else {
            self.resolve_qualified(&names)
        };
        let shown = names.join(".");
        match target {
            Some(Target::Def(Def::Func(t))) => Some((t, shown)),
            Some(_) => {
                self.err(code, format!("`{shown}` is not a function"), e.span);
                None
            }
            None => {
                self.err("name", format!("unknown function `{shown}`"), e.span);
                None
            }
        }
    }

    // ----------------------------------------------------------------- time

    /// `@in_force` windows, versions (one name defined several times) and `@repeals`.
    /// Runs after constants, so window dates may name `Date` constants.
    fn resolve_time(&mut self) {
        for fi in 0..self.funcs.len() {
            if let Some(d) = self.funcs[fi].in_force {
                self.resolve_window(fi, d);
            }
        }
        for g in std::mem::take(&mut self.version_groups) {
            self.resolve_versions(&g);
        }
        for fi in 0..self.funcs.len() {
            if let Some(e) = self.funcs[fi].repeals {
                self.resolve_repeal(fi, e);
            }
        }
        self.check_repeal_cycles();
    }

    /// Deciding whether `f` is in force evaluates its repeal dates first, so repeals that end
    /// each other (`a` repeals `b`, `b` repeals `a`) never finish.
    fn check_repeal_cycles(&mut self) {
        for start in 0..self.p.funcs.len() {
            let mut stack: Vec<FuncId> = self.p.funcs[start].in_force.repealed_by.clone();
            let mut seen: Vec<FuncId> = Vec::new();
            while let Some(r) = stack.pop() {
                if r.0 as usize == start {
                    let name = &self.p.funcs[start].name;
                    let msg = format!("the repeal of `{name}` depends on its own repeal: repeals cannot end each other");
                    self.err("repeal", msg, self.funcs[start].def.name.span);
                    break;
                }
                if !seen.contains(&r) {
                    seen.push(r);
                    stack.extend(self.p.funcs[r.0 as usize].in_force.repealed_by.iter().copied());
                }
            }
        }
    }

    fn resolve_window(&mut self, fi: usize, d: &'a ast::Decorator) {
        let names = ["since", "until"];
        let errors = self.diags.len();
        let bound = self.bind_args(&d.args, &names, "@in_force", false);
        if bound.iter().all(Option::is_none) {
            if self.diags.len() == errors {
                self.err("in-force", "`@in_force` needs `since=` or `until=`: `@in_force(since=date(2024, 7, 1))`", d.span);
            }
            return;
        }
        let mut b = Body { module: self.funcs[fi].module, ctx: Ctx::Const, ret: Type::Unit, locals: vec![], scopes: vec![HashMap::new()], row: None, at_start: false, narrow: vec![], in_amendment: false };
        let mut days = [None, None];
        for (i, arg) in bound.iter().enumerate() {
            let Some(e) = arg else { continue };
            let x = self.check(&mut b, e, &Type::Date);
            let lit = |x: &ir::Expr| match &x.kind {
                K::Lit(Lit::Date(d)) => Some(*d),
                _ => None,
            };
            days[i] = match &x.kind {
                _ if has_error(&x.ty) => return,
                K::Const(id) => lit(&self.p.const_(*id).value),
                _ => lit(&x),
            };
            if days[i].is_none() {
                self.err("in-force", format!("`{}=` needs a fixed date, like `date(2024, 7, 1)` or a constant holding one", names[i]), e.span);
                return;
            }
        }
        if let [Some(since), Some(until)] = days
            && since >= until
        {
            let msg = format!("`@in_force` ends before it starts: since={} is not before until={}", value::format_date(since), value::format_date(until));
            self.err("in-force", msg, d.span);
            return;
        }
        self.p.funcs[fi].in_force = ir::Window { since: days[0], until: days[1], repealed_by: vec![], span: d.span };
    }

    /// One name defined several times in a module: every definition is a version with
    /// `@in_force`, the same parameter and return types, and windows that do not overlap.
    fn resolve_versions(&mut self, group: &[usize]) {
        let first = group[0];
        let name = self.funcs[first].def.name.name.clone();
        let mut ok = true;
        for &fi in group {
            let (slot, f) = (&self.funcs[fi], &self.p.funcs[fi]);
            let not_plain = f.is_check || slot.invariant.is_some() || f.is_amendment || slot.repeals.is_some();
            if slot.in_force.is_none() || not_plain {
                let note = if not_plain {
                    "`@check`, `@invariant`, `@amends` and `@repeals` functions cannot have versions".to_string()
                } else {
                    format!("versions of a function need `@in_force(since=..., until=...)` on every `def {name}`")
                };
                let first_span = self.funcs[first].def.name.span;
                let span = if fi == first { self.funcs[group[1]].def.name.span } else { slot.def.name.span };
                let d = Diagnostic::error("name", format!("`{name}` is defined twice in this module"), span)
                    .with_label(first_span, "first defined here")
                    .with_note(note);
                self.diags.push(d);
                return;
            }
        }
        for &fi in group {
            if self.is_inferred_explore(fi) {
                self.err("version", format!("versioned `@explore` function `{name}` needs an explicit return type: `-> Type`"), self.funcs[fi].def.name.span);
                ok = false;
            }
        }
        let sig = |f: &ir::Func| -> (Vec<Type>, Type) { (f.locals[..f.params.len()].iter().map(|l| l.ty.clone()).collect(), f.ret.clone()) };
        let first_sig = sig(&self.p.funcs[first]);
        for &fi in &group[1..] {
            let this = sig(&self.p.funcs[fi]);
            let broken = this.0.iter().chain(first_sig.0.iter()).chain([&this.1, &first_sig.1]).any(has_error);
            if this == first_sig {
                continue;
            }
            // A type error already reported; the versions stay unlinked either way.
            ok = false;
            if !broken {
                let shown = format!("({}) -> {}", first_sig.0.iter().map(|t| self.ty_name(t)).collect::<Vec<_>>().join(", "), self.ty_name(&first_sig.1));
                let d = Diagnostic::error("version", format!("every version of `{name}` must have the same parameter types and return type"), self.funcs[fi].def.name.span)
                    .with_label(self.funcs[first].def.name.span, format!("first version: {shown}"));
                self.diags.push(d);
            }
        }
        for (i, &a) in group.iter().enumerate() {
            for &b in &group[i + 1..] {
                let (wa, wb) = (&self.p.funcs[a].in_force, &self.p.funcs[b].in_force);
                if wa.span == Span::default() || wb.span == Span::default() {
                    continue;
                }
                if let Some(start) = wa.overlap(wb) {
                    let from = start.map_or("the start".to_string(), value::format_date);
                    let d = Diagnostic::error("version-overlap", format!("two versions of `{name}` are both in force from {from}"), wb.span)
                        .with_label(wa.span, format!("in force {}", wa.describe()))
                        .with_note("a day has one version in force; end the earlier one with `until=` where the next starts");
                    self.diags.push(d);
                    ok = false;
                }
            }
        }
        if ok {
            let ids: Vec<FuncId> = group.iter().map(|&fi| FuncId(fi as u32)).collect();
            for &fi in group {
                self.p.funcs[fi].versions = ids.clone();
            }
        }
    }

    /// `@repeals(target)` on `def name() -> Date`: `target` (every version) is not in force
    /// from the date this function returns.
    fn resolve_repeal(&mut self, fi: usize, e: &'a ast::Expr) {
        let Some((t, shown)) = self.resolve_func_ref(fi, e, "repeal", "@repeals") else { return };
        let (f, tf) = (&self.p.funcs[fi], &self.p.funcs[t.0 as usize]);
        if !f.params.is_empty() || !matches!(f.ret, Type::Date | Type::Error) {
            let msg = format!("a `@repeals` function takes no parameters and returns the date of the repeal: `def {}() -> Date`", f.name);
            self.err("repeal", msg, self.funcs[fi].def.name.span);
            return;
        }
        if t.0 as usize == fi || tf.is_amendment || tf.is_check || self.funcs[t.0 as usize].invariant.is_some() {
            self.err("repeal", format!("`{shown}` cannot be repealed; repeal a function that laws call"), e.span);
            return;
        }
        let targets = if tf.versions.is_empty() { vec![t] } else { tf.versions.clone() };
        for v in targets {
            self.p.funcs[v.0 as usize].in_force.repealed_by.push(FuncId(fi as u32));
        }
    }

    /// Resolve `@invariant(init=..., step=..., depth=...)` decorators and verify matching signatures:
    ///   `init(c_1: C_1, ..., c_m: C_m) -> S`
    ///   `step(c_1: C_1, ..., c_m: C_m, state: S, event: E) -> S`
    ///   `@invariant def inv(c_1: C_1, ..., c_m: C_m, state: S):`
    fn resolve_state_invariants(&mut self) {
        for fi in 0..self.funcs.len() {
            let Some(d) = self.funcs[fi].invariant else { continue };
            let names = ["init", "step", "depth"];
            let bound = self.bind_args(&d.args, &names, "@invariant", true);
            let init_id = match bound[0] {
                Some(e) => self.resolve_machine_func(fi, e, "init"),
                None => self.resolve_default_machine_func(fi, "init", d.span),
            };
            let step_id = match bound[1] {
                Some(e) => self.resolve_machine_func(fi, e, "step"),
                None => self.resolve_default_machine_func(fi, "step", d.span),
            };
            let mut depth = None;
            if let Some(e) = bound[2] {
                let mut b = Body { module: self.funcs[fi].module, ctx: Ctx::Const, ret: Type::Unit, locals: vec![], scopes: vec![HashMap::new()], row: None, at_start: false, narrow: vec![], in_amendment: false };
                let x = self.check(&mut b, e, &Type::Int);
                if !has_error(&x.ty) {
                    let val = match &x.kind {
                        K::Lit(Lit::Int(n)) => Some(n.clone()),
                        _ => match self.comptime(&x) {
                            Some(value::Value::Int(n)) => Some(n),
                            _ => None,
                        },
                    };
                    match val.and_then(|n| u32::try_from(&n).ok()) {
                        Some(n) if n <= MAX_BMC_DEPTH => depth = Some(n),
                        Some(n) => self.err("invariant", format!("`depth={n}` exceeds the maximum bounded trace depth of {MAX_BMC_DEPTH}"), e.span),
                        None => self.err("invariant", format!("`depth=` needs a non-negative integer constant from 0 to {MAX_BMC_DEPTH}"), e.span),
                    }
                }
            }
            let (Some(init), Some(step)) = (init_id, step_id) else { continue };
            if init.0 as usize == fi || step.0 as usize == fi {
                self.err("invariant", "an `@invariant` function cannot be its own `init` or `step`", d.span);
                continue;
            }
            if self.is_inferred_explore(init.0 as usize) {
                self.err("invariant", format!("`init` function `{}` needs an explicit return type: `-> Type`", self.p.func(init).name), d.span);
                continue;
            }
            if self.is_inferred_explore(step.0 as usize) {
                self.err("invariant", format!("`step` function `{}` needs an explicit return type: `-> Type`", self.p.func(step).name), d.span);
                continue;
            }
            let sig = |f: &ir::Func| -> (Vec<Type>, Type) {
                (f.locals[..f.params.len()].iter().map(|l| l.ty.clone()).collect(), f.ret.clone())
            };
            let (init_params, state_ty) = sig(&self.p.funcs[init.0 as usize]);
            let (step_params, step_ret) = sig(&self.p.funcs[step.0 as usize]);
            let (inv_params, _) = sig(&self.p.funcs[fi]);
            let broken = init_params.iter().chain(&step_params).chain(&inv_params).chain([&state_ty, &step_ret]).any(has_error);
            if broken {
                continue;
            }
            if state_ty == Type::Unit {
                self.err("invariant", format!("`init` function `{}` must return a state value", self.p.func(init).name), d.span);
                continue;
            }
            let m = init_params.len();
            let step_ok = step_params.len() == m + 2
                && step_params[..m] == init_params[..]
                && step_params[m] == state_ty
                && step_ret == state_ty;
            if !step_ok {
                let mut expected: Vec<String> = init_params.iter().map(|t| self.ty_name(t)).collect();
                expected.push(self.ty_name(&state_ty));
                expected.push("Event".into());
                let msg = format!(
                    "`step` function `{}` must have signature `({}) -> {}` to match `init` function `{}`",
                    self.p.func(step).name,
                    expected.join(", "),
                    self.ty_name(&state_ty),
                    self.p.func(init).name,
                );
                let diag = Diagnostic::error("invariant", msg, d.span)
                    .with_label(self.funcs[step.0 as usize].def.name.span, "step defined here");
                self.diags.push(diag);
                continue;
            }
            let inv_ok = inv_params.len() == m + 1
                && inv_params[..m] == init_params[..]
                && inv_params[m] == state_ty;
            if !inv_ok {
                let mut expected: Vec<String> = init_params.iter().map(|t| self.ty_name(t)).collect();
                expected.push(self.ty_name(&state_ty));
                let msg = format!(
                    "invariant `{}` must take parameters `({})` to match `init` function `{}`",
                    self.p.funcs[fi].name,
                    expected.join(", "),
                    self.p.func(init).name,
                );
                self.err("invariant", msg, self.funcs[fi].def.name.span);
                continue;
            }
            self.p.funcs[fi].invariant = Some(ir::InvariantSpec { init, step, depth, span: d.span });
        }
    }

    fn resolve_machine_func(&mut self, fi: usize, e: &'a ast::Expr, role: &str) -> Option<FuncId> {
        let (t, shown) = self.resolve_func_ref(fi, e, "invariant", "@invariant")?;
        let tf = &self.p.funcs[t.0 as usize];
        if tf.is_amendment || tf.is_check || self.funcs[t.0 as usize].invariant.is_some() || self.funcs[t.0 as usize].repeals.is_some() {
            self.err("invariant", format!("`{shown}` cannot be used as `{role}=` of `@invariant`"), e.span);
            return None;
        }
        Some(t)
    }

    fn resolve_default_machine_func(&mut self, fi: usize, role: &str, span: Span) -> Option<FuncId> {
        let mi = self.funcs[fi].module;
        match self.scope[mi].get(role).copied() {
            Some(Def::Func(t)) => {
                let tf = &self.p.funcs[t.0 as usize];
                if tf.is_amendment || tf.is_check || self.funcs[t.0 as usize].invariant.is_some() || self.funcs[t.0 as usize].repeals.is_some() {
                    self.err("invariant", format!("`{role}` cannot be used as `{role}=` of `@invariant`"), span);
                    None
                } else {
                    Some(t)
                }
            }
            _ => {
                self.err("invariant", format!("`@invariant` needs `{role}=...` (or a function named `{role}` in this module)"), span);
                None
            }
        }
    }

    // ------------------------------------------------------------ constants

    /// Lower constant `i` (and, first, the constants it uses). `ConstId`s are given in
    /// completion order, so a constant only refers to constants before it.
    fn lower_const(&mut self, i: usize, used_at: Option<Span>) -> Option<(ConstId, Type)> {
        match &self.consts[i].state {
            ConstState::Done(id, ty) => return Some((*id, ty.clone())),
            ConstState::Busy => {
                if let Some(span) = used_at {
                    self.err("cycle", format!("constant `{}` depends on itself", self.consts[i].def.name.name), span);
                }
                return None;
            }
            ConstState::Todo => {}
        }
        self.consts[i].state = ConstState::Busy;
        let (def, mi) = (self.consts[i].def, self.consts[i].module);
        let mut b = Body { module: mi, ctx: Ctx::Const, ret: Type::Unit, locals: vec![], scopes: vec![HashMap::new()], row: None, at_start: false, narrow: vec![], in_amendment: false };
        let value = match &def.ty {
            Some(t) => {
                let ty = self.resolve_type(mi, t);
                self.check(&mut b, &def.value, &ty)
            }
            None => self.infer(&mut b, &def.value),
        };
        let ty = value.ty.clone();
        let id = ConstId(self.p.consts.len() as u32);
        let expects = self.only_expects(&def.decorators, "a constant", false);
        self.p.consts.push(ir::ConstInfo {
            name: def.name.name.clone(),
            qualified: qualify(&self.modules[mi].path, &def.name.name),
            ty: ty.clone(),
            value,
            expects,
            span: def.span,
        });
        self.consts[i].state = ConstState::Done(id, ty.clone());
        Some((id, ty))
    }

    // ------------------------------------------------------------ functions

    fn lower_func(&mut self, fi: usize) {
        if self.funcs[fi].state != FuncState::Todo {
            return;
        }
        self.funcs[fi].state = FuncState::Busy;
        let (def, mi) = (self.funcs[fi].def, self.funcs[fi].module);
        let f = &self.p.funcs[fi];
        let explore = self.p.explores.contains(&f.id);
        let ctx = if f.is_property() || self.funcs[fi].invariant.is_some() { Ctx::Check } else { Ctx::Func };
        let params: HashMap<String, LocalId> = f.params.iter().map(|l| (f.locals[l.0 as usize].name.clone(), *l)).collect();
        let mut b = Body { module: mi, ctx, ret: f.ret.clone(), locals: f.locals.clone(), scopes: vec![params], row: None, at_start: true, narrow: vec![], in_amendment: false };
        let mut body = if f.is_amendment {
            self.lower_amendment_body(&mut b, fi, def)
        } else {
            let (block, done) = self.lower_body(&mut b, fi, &def.body);
            if !done && ctx == Ctx::Func && b.ret != Type::Error {
                self.err("return", format!("`{}` does not return a value on every path", def.name.name), def.name.span);
            }
            block
        };
        if explore {
            if def.ret.is_none() {
                if matches!(def.body.last(), Some(ast::Stmt::Return { .. }))
                    && let Some(ir::Stmt::Return(value)) = body.last()
                {
                    b.ret = value.ty.clone();
                    self.convert_returns(&mut body, &b.ret);
                } else {
                    self.err("return", "`@explore` needs a final `return` or an explicit return type", def.name.span);
                }
            }
            if !has_error(&b.ret) && !is_numeric(&b.ret) && b.ret != Type::Date {
                self.err("type", "`@explore` must return Int, Number, Money, Percent or Date", def.name.span);
            }
        }
        let f = &mut self.p.funcs[fi];
        f.ret = b.ret;
        f.body = body;
        f.locals = b.locals;
        self.funcs[fi].state = FuncState::Done;
    }

    fn convert_returns(&mut self, block: &mut ir::Block, ty: &Type) {
        for stmt in block {
            match stmt {
                ir::Stmt::Return(value) if !can_convert(value, ty) => {
                    let msg = format!("expected `{}`, found `{}`", self.ty_name(ty), self.ty_name(&value.ty));
                    self.err("type", msg, value.span);
                }
                ir::Stmt::Return(value) if value.ty != *ty => *value = convert(value.clone(), ty),
                ir::Stmt::If { then, else_, .. } => {
                    self.convert_returns(then, ty);
                    self.convert_returns(else_, ty);
                }
                ir::Stmt::Match { arms, .. } => {
                    for arm in arms {
                        self.convert_returns(&mut arm.body, ty);
                    }
                }
                _ => {}
            }
        }
    }

    /// A function body: statements, or bindings followed by a rule group.
    fn lower_body(&mut self, b: &mut Body, fi: usize, stmts: &'a [ast::Stmt]) -> (ir::Block, bool) {
        b.scopes.push(HashMap::new());
        let result = match stmts.iter().position(is_rule) {
            None => self.lower_stmts(b, stmts),
            Some(k) => {
                for s in &stmts[..k] {
                    if !matches!(s, ast::Stmt::Let { .. } | ast::Stmt::Assert { .. } | ast::Stmt::Assume { .. } | ast::Stmt::Pass { .. }) {
                        self.err("rule", "only bindings (`x = ...`), `assert` and `pass` may come before the rules", head(s));
                    }
                }
                let (mut block, _) = self.lower_stmts(b, &stmts[..k]);
                if b.ctx == Ctx::Check {
                    self.err("rule", "`@check` functions cannot contain rules", head(&stmts[k]));
                } else if b.ctx == Ctx::Test {
                    self.err("rule", "`test` blocks cannot contain rules", head(&stmts[k]));
                } else {
                    let group = self.lower_rule_group(b, fi, &stmts[k..]);
                    block.push(ir::Stmt::Rules(group));
                }
                (block, true)
            }
        };
        b.scopes.pop();
        result
    }

    fn lower_amendment_body(&mut self, b: &mut Body, fi: usize, def: &'a ast::FuncDef) -> ir::Block {
        let mut ok = true;
        for s in &def.body {
            if !is_rule(s) {
                self.err("amend", "an amendment may contain only rules", head(s));
                ok = false;
            }
        }
        if !def.body.iter().any(is_rule) {
            if ok {
                self.err("amend", format!("amendment `{}` has no rules", def.name.name), def.name.span);
            }
            return vec![];
        }
        if !ok {
            // Still lower everything so the bad statements do not cause follow-up errors.
            self.lower_body(b, fi, &def.body);
            return vec![];
        }
        self.lower_body(b, fi, &def.body).0
    }

    fn lower_rule_group(&mut self, b: &mut Body, fi: usize, stmts: &'a [ast::Stmt]) -> ir::RuleGroup {
        let mut rules = vec![];
        for s in stmts {
            match s {
                ast::Stmt::Rule(r) => rules.push(self.lower_rule(b, fi, r)),
                ast::Stmt::RuleLoop { var, iter, body, .. } => {
                    if let Some(other) = body.iter().find(|stmt| !matches!(stmt, ast::Stmt::Rule(_))) {
                        self.err("rule", "a rule loop may contain only rules", head(other));
                        continue;
                    }
                    let table = self.infer(b, iter);
                    let (K::Const(_), Type::List(elem)) = (&table.kind, &table.ty) else {
                        self.err("rule", "a rule loop needs a module constant of type `list[T]`", iter.span);
                        continue;
                    };
                    let Some(value::Value::List(rows)) = self.comptime(&table) else { continue };
                    let header = head(s);
                    if rows.is_empty() {
                        self.err("rule", "a rule table cannot be empty", header);
                        continue;
                    }
                    b.scopes.push(HashMap::new());
                    self.check_unbound(b, var);
                    let id = b.bind(&var.name, *elem.clone(), var.span);
                    for (i, row) in rows.into_iter().enumerate() {
                        let site = Span { row: Some(i as u32), ..header };
                        let item = row_literal(&self.p, row, elem, site).unwrap_or_else(|| {
                            let index = mk(K::Lit(Lit::Int(i.into())), Type::Int, site);
                            mk(K::Index { base: Box::new(table.clone()), index: Box::new(index) }, *elem.clone(), site)
                        });
                        b.row = Some((id, item));
                        let start = self.diags.len();
                        for stmt in body {
                            if let ast::Stmt::Rule(r) = stmt {
                                rules.push(self.lower_rule(b, fi, r));
                            }
                        }
                        if self.diags.len() > start {
                            for d in &mut self.diags[start..] {
                                if !d.labels.iter().any(|(s, _)| s.row.is_some()) {
                                    d.labels.push((site, String::new()));
                                }
                            }
                            break;
                        }
                    }
                    b.row = None;
                    b.scopes.pop();
                }
                other => self.err("rule", "rules must be the last statements of a function; nothing may follow them", head(other)),
            }
        }
        let span = stmts[0].span().to(stmts[stmts.len() - 1].span());
        ir::RuleGroup { rules, span }
    }

    fn comptime(&mut self, expr: &ir::Expr) -> Option<value::Value> {
        match crate::eval::comptime(&self.p, expr) {
            Ok(value) => Some(value),
            Err(e) => {
                self.diags.push(e.diagnostic().clone());
                None
            }
        }
    }

    fn citation(&mut self, b: &mut Body, e: &'a ast::Expr) -> Option<String> {
        if let A::Str(s) = &e.kind {
            return Some(s.clone());
        }
        let expr = self.check(b, e, &Type::Text);
        if has_error(&expr.ty) {
            return None;
        }
        let value::Value::Text(s) = self.comptime(&expr)? else { return None };
        Some(s)
    }

    fn lower_rule(&mut self, b: &mut Body, fi: usize, r: &'a ast::Rule) -> ir::Rule {
        b.at_start = false;
        let row = b.row.as_ref().map(|(_, item)| item.span);
        let cite = self.citation(b, &r.cite).unwrap_or_default();
        let beats = r.beats.iter().filter_map(|e| self.citation(b, e).map(|value| ast::StrLit { value, span: e.span })).collect();
        self.beats[fi].push(Citations { span: row.unwrap_or(r.cite.span), beats });
        let saved_amend = b.in_amendment;
        b.in_amendment = self.p.funcs[fi].is_amendment;
        let (cond, is_else) = match &r.cond {
            ast::RuleCond::Always => (None, false),
            ast::RuleCond::If(e) => (Some(self.check(b, e, &Type::Bool)), false),
            ast::RuleCond::Else => (None, true),
        };
        if is_else && !r.beats.is_empty() {
            self.err("rule", "an `else` rule cannot beat other rules", r.beats[0].span);
        }
        let mark = b.narrow.len();
        if let Some(c) = &cond {
            b.narrow.extend(facts(c, b.row.as_ref()).0);
        }
        b.scopes.push(HashMap::new());
        let (body, done) = self.lower_stmts(b, &r.body);
        b.scopes.pop();
        b.narrow.truncate(mark);
        b.in_amendment = saved_amend;
        if !done {
            self.err("return", format!("rule \"{cite}\" does not return a value on every path"), r.cite.span);
        }
        ir::Rule {
            cite,
            cond,
            is_else,
            beats: vec![],
            quote: r.quote.as_ref().map(|q| q.value.clone()),
            body,
            origin: self.p.funcs[fi].qualified.clone(),
            expects: self.only_expects(&r.decorators, "a rule", true),
            span: row.unwrap_or(r.span),
        }
    }

    fn lower_block(&mut self, b: &mut Body, stmts: &'a [ast::Stmt]) -> (ir::Block, bool) {
        let mark = b.narrow.len();
        b.scopes.push(HashMap::new());
        let result = self.lower_stmts(b, stmts);
        b.scopes.pop();
        b.narrow.truncate(mark);
        result
    }

    /// Lower statements in the current scope. The bool is true when every path returns.
    fn lower_stmts(&mut self, b: &mut Body, stmts: &'a [ast::Stmt]) -> (ir::Block, bool) {
        let mut out = vec![];
        let mut done = false;
        let mut warned = false;
        for s in stmts {
            if done && !warned && !matches!(s, ast::Stmt::Pass { .. }) {
                self.err("return", "unreachable statement after `return`", head(s));
                warned = true;
            }
            done |= self.lower_stmt(b, s, &mut out);
        }
        (out, done)
    }

    fn lower_stmt(&mut self, b: &mut Body, s: &'a ast::Stmt, out: &mut ir::Block) -> bool {
        if !matches!(s, ast::Stmt::Assume { .. } | ast::Stmt::Pass { .. }) {
            b.at_start = false;
        }
        match s {
            ast::Stmt::Let { name, value, .. } => {
                let value = self.infer(b, value);
                self.check_unbound(b, name);
                let local = b.bind(&name.name, value.ty.clone(), name.span);
                out.push(ir::Stmt::Let { local, value });
                false
            }
            ast::Stmt::Return { value, span } => {
                if b.ctx == Ctx::Check {
                    self.err("return", "`@check` functions do not return a value", *span);
                    self.infer(b, value);
                    return true;
                }
                if b.ctx == Ctx::Test {
                    self.err("return", "`test` blocks do not return a value", *span);
                    self.infer(b, value);
                    return true;
                }
                let ret = b.ret.clone();
                let value = self.check(b, value, &ret);
                out.push(ir::Stmt::Return(value));
                true
            }
            ast::Stmt::If { branches, else_, .. } => {
                // Narrowing: each branch sees the earlier conditions false and its own true. After
                // the `if`, a path is narrowed when it is in every branch that can fall through.
                let mark = b.narrow.len();
                let mut lowered = vec![];
                let mut done = true;
                let mut negated: Vec<Path> = vec![];
                let mut falls: Vec<Vec<Path>> = vec![];
                for (cond, body) in branches {
                    b.narrow.truncate(mark);
                    b.narrow.extend(negated.iter().cloned());
                    let cond = self.check(b, cond, &Type::Bool);
                    let (when_true, when_false) = facts(&cond, b.row.as_ref());
                    let entry: Vec<Path> = negated.iter().cloned().chain(when_true).collect();
                    b.narrow.truncate(mark);
                    b.narrow.extend(entry.iter().cloned());
                    let (block, d) = self.lower_block(b, body);
                    if !d {
                        falls.push(entry);
                    }
                    done &= d;
                    negated.extend(when_false);
                    lowered.push((cond, block));
                }
                b.narrow.truncate(mark);
                b.narrow.extend(negated.iter().cloned());
                let mut acc = match else_ {
                    Some(body) => {
                        let (block, d) = self.lower_block(b, body);
                        if !d {
                            falls.push(negated);
                        }
                        done &= d;
                        block
                    }
                    None => {
                        falls.push(negated);
                        done = false;
                        vec![]
                    }
                };
                b.narrow.truncate(mark);
                if let Some((first, rest)) = falls.split_first() {
                    let after: Vec<Path> = first.iter().filter(|p| rest.iter().all(|r| r.contains(p))).cloned().collect();
                    b.narrow.extend(after);
                }
                for (cond, then) in lowered.into_iter().rev() {
                    acc = vec![ir::Stmt::If { cond, then, else_: acc }];
                }
                out.extend(acc);
                done
            }
            ast::Stmt::Match { scrutinee, cases, span } => self.lower_match(b, scrutinee, cases, *span, out),
            ast::Stmt::Rule(_) | ast::Stmt::RuleLoop { .. } => {
                self.err("rule", "a rule group must be at the top level of a function body", s.span());
                false
            }
            ast::Stmt::Assert { cond, message, span } => {
                let cond = self.check(b, cond, &Type::Bool);
                let (when_true, when_false) = facts(&cond, b.row.as_ref());
                let message = message.as_ref().map(|m| self.narrowed(b, when_false, |c, b| c.check(b, m, &Type::Text)));
                b.narrow.extend(when_true);
                out.push(ir::Stmt::Assert { cond, message, span: b.span(*span) });
                false
            }
            ast::Stmt::Assume { cond, message, span } => {
                if b.ctx == Ctx::Test {
                    self.err("syntax", "`test` blocks cannot contain `assume`", *span);
                } else if b.ctx != Ctx::Check && !b.at_start {
                    self.err("syntax", "a precondition `assume` must come at the start of the function", *span);
                }
                let cond = self.check(b, cond, &Type::Bool);
                let (when_true, when_false) = facts(&cond, b.row.as_ref());
                let message = message.as_ref().map(|m| self.narrowed(b, when_false, |c, b| c.check(b, m, &Type::Text)));
                b.narrow.extend(when_true);
                out.push(ir::Stmt::Assume { cond, message, span: *span });
                false
            }
            ast::Stmt::Pass { .. } => false,
        }
    }

    /// Names are bound once per function: a visible local cannot be bound again.
    fn check_unbound(&mut self, b: &Body, name: &ast::Ident) {
        if let Some(prev) = b.lookup(&name.name) {
            let d = Diagnostic::error("name", format!("`{}` is already bound; a name is bound once per function", name.name), name.span)
                .with_label(b.locals[prev.0 as usize].span, "first bound here");
            self.diags.push(d);
        }
    }

    fn lower_match(&mut self, b: &mut Body, scrutinee: &'a ast::Expr, cases: &'a [ast::Case], span: Span, out: &mut ir::Block) -> bool {
        let mut scr = self.infer(b, scrutinee);
        // A narrowed optional matched with `case None:` is matched as the optional.
        if let K::Unwrap(inner) = &scr.kind
            && cases.iter().flat_map(|c| &c.patterns).any(|p| matches!(p, ast::Pattern::None(_)))
        {
            scr = (**inner).clone();
        }
        let kind = match &scr.ty {
            Type::Int => MatchKind::Int,
            Type::Enum(e) => MatchKind::Enum(*e),
            Type::Optional(t) => MatchKind::Opt((**t).clone()),
            Type::Error => MatchKind::Error,
            other => {
                let msg = format!("cannot `match` on `{}`; expected an enum, Int or Optional", self.ty_name(other));
                self.err("match", msg, scrutinee.span);
                MatchKind::Error
            }
        };
        let slots: Vec<String> = match &kind {
            MatchKind::Int => vec!["all other integers".into()],
            MatchKind::Enum(e) => {
                let info = self.p.enum_(*e);
                info.variants.iter().map(|v| format!("`{}.{v}`", info.name)).collect()
            }
            MatchKind::Opt(_) => vec!["`None`".into(), "a value (`case x:`)".into()],
            MatchKind::Error => vec![],
        };
        let mut covered = vec![false; slots.len()];
        let mut integers = std::collections::HashSet::new();
        let mut wildcard = false;
        let mut broken = matches!(kind, MatchKind::Error);
        let mut done = !cases.is_empty();
        let mut arms = vec![];
        for c in cases {
            let mark = b.narrow.len();
            b.scopes.push(HashMap::new());
            let mut patterns = Vec::new();
            for p in &c.patterns {
                if c.patterns.len() > 1 && (matches!(kind, MatchKind::Opt(_)) || matches!(p, ast::Pattern::Wildcard(_))) {
                    self.err("match", "use `|` only between enum variants or integers; a wildcard or optional pattern must stand alone", pattern_span(p));
                    broken = true;
                    break;
                }
                let (pat, cover) = self.lower_pattern(b, &kind, p);
                let unreachable = wildcard || match cover {
                    Cover::All => {
                        wildcard = true;
                        covered.iter().all(|c| *c)
                    }
                    Cover::Slot(i) => std::mem::replace(&mut covered[i], true),
                    Cover::Int(n) => !integers.insert(n),
                    Cover::Error => {
                        broken = true;
                        false
                    }
                };
                if unreachable && !broken {
                    self.err("match", "unreachable case: earlier cases already cover it", pattern_span(p));
                }
                patterns.push(pat);
            }
            let (body, d) = self.lower_stmts(b, &c.body);
            b.scopes.pop();
            b.narrow.truncate(mark);
            done &= d;
            arms.push(ir::Arm { patterns, body, span: c.span });
        }
        let exhaustive = wildcard || broken || covered.iter().all(|c| *c);
        done &= exhaustive;
        if !exhaustive {
            let missing: Vec<&str> = slots.iter().zip(&covered).filter(|(_, c)| !**c).map(|(s, _)| s.as_str()).collect();
            if !missing.is_empty() {
                let d = Diagnostic::error("match", format!("`match` does not cover {}", missing.join(", ")), scrutinee.span)
                    .with_note("add the missing cases or `case _:`");
                self.diags.push(d);
            }
        }
        out.push(ir::Stmt::Match { scrutinee: scr, arms, span });
        done
    }

    fn lower_pattern(&mut self, b: &mut Body, kind: &MatchKind, pat: &'a ast::Pattern) -> (ir::Pat, Cover) {
        match (kind, pat) {
            (_, ast::Pattern::Wildcard(_)) => (ir::Pat::Wildcard, Cover::All),
            (MatchKind::Error, ast::Pattern::Name(id)) => {
                let l = b.bind(&id.name, Type::Error, id.span);
                (ir::Pat::Some(l), Cover::Error)
            }
            (MatchKind::Error, _) => (ir::Pat::Wildcard, Cover::Error),
            (MatchKind::Int, ast::Pattern::Int(s, span)) => match s.parse::<BigInt>() {
                Ok(n) => (ir::Pat::Int(n.clone()), Cover::Int(n)),
                Err(_) => {
                    self.err("match", "invalid integer pattern", *span);
                    (ir::Pat::Wildcard, Cover::Error)
                }
            },
            (MatchKind::Int, _) => {
                self.err("match", "match an Int with integer literals and `case _:`", pattern_span(pat));
                (ir::Pat::Wildcard, Cover::Error)
            }
            (_, ast::Pattern::Int(_, span)) => {
                self.err("match", "an integer pattern requires an Int", *span);
                (ir::Pat::Wildcard, Cover::Error)
            }
            (MatchKind::Enum(e), ast::Pattern::Name(id)) => match self.variant_index(*e, &id.name) {
                Some(i) => (ir::Pat::Variant(*e, i), Cover::Slot(i as usize)),
                None => {
                    let msg = format!("`{}` has no variant `{}`", self.p.enum_(*e).name, id.name);
                    self.err("name", msg, id.span);
                    (ir::Pat::Wildcard, Cover::Error)
                }
            },
            (MatchKind::Enum(e), ast::Pattern::Path(parts)) => {
                let span = idents_span(parts, Span::default());
                let Some((last, prefix)) = parts.split_last() else { return (ir::Pat::Wildcard, Cover::Error) };
                let names: Vec<&str> = prefix.iter().map(|p| p.name.as_str()).collect();
                let def = match names.as_slice() {
                    [] => None,
                    [one] => self.scope[b.module].get(*one).copied(),
                    _ => match self.resolve_qualified(&names) {
                        Some(Target::Def(d)) => Some(d),
                        _ => None,
                    },
                };
                match def {
                    Some(Def::Enum(pe)) if pe == *e => match self.variant_index(*e, &last.name) {
                        Some(i) => (ir::Pat::Variant(*e, i), Cover::Slot(i as usize)),
                        None => {
                            let msg = format!("`{}` has no variant `{}`", self.p.enum_(*e).name, last.name);
                            self.err("name", msg, last.span);
                            (ir::Pat::Wildcard, Cover::Error)
                        }
                    },
                    Some(Def::Enum(pe)) => {
                        let msg = format!("this pattern is a `{}`, but the value is a `{}`", self.p.enum_(pe).name, self.p.enum_(*e).name);
                        self.err("type", msg, span);
                        (ir::Pat::Wildcard, Cover::Error)
                    }
                    _ => {
                        self.err("name", format!("unknown enum `{}`", names.join(".")), span);
                        (ir::Pat::Wildcard, Cover::Error)
                    }
                }
            }
            (MatchKind::Enum(e), ast::Pattern::None(span)) => {
                let msg = format!("`None` never matches a `{}`; it is not optional", self.p.enum_(*e).name);
                self.err("type", msg, *span);
                (ir::Pat::Wildcard, Cover::Error)
            }
            (MatchKind::Opt(_), ast::Pattern::None(_)) => (ir::Pat::None, Cover::Slot(0)),
            (MatchKind::Opt(t), ast::Pattern::Name(id)) => {
                self.check_unbound(b, id);
                let l = b.bind(&id.name, t.clone(), id.span);
                (ir::Pat::Some(l), Cover::Slot(1))
            }
            (MatchKind::Opt(_), ast::Pattern::Path(parts)) => {
                self.err("match", "match an optional with `case None:` and `case x:`", idents_span(parts, Span::default()));
                (ir::Pat::Wildcard, Cover::Error)
            }
        }
    }

    // ---------------------------------------------------------- amendments

    fn apply_amendments(&mut self) {
        for fi in 0..self.funcs.len() {
            if self.funcs[fi].targets.is_empty() {
                continue;
            }
            let body = std::mem::take(&mut self.p.funcs[fi].body);
            let Some(ir::Stmt::Rules(group)) = body.into_iter().last() else { continue };
            let pending = std::mem::take(&mut self.beats[fi]);
            let window = self.p.funcs[fi].in_force.clone();
            if window.dated()
                && let Some(r) = group.rules.iter().find(|r| r.is_else)
            {
                self.err("amend", "an amendment with `@in_force` cannot have an `else` rule; give the rule a condition", r.span);
                continue;
            }
            // Each target's versions in force during the amendment's window get its rules, which
            // apply only then: `today()` in the window is added to each condition.
            let mut versions_hit = Vec::new();
            for t in std::mem::take(&mut self.funcs[fi].targets) {
                let tf = &self.p.funcs[t.0 as usize];
                let versions = if tf.versions.is_empty() { vec![t] } else { tf.versions.clone() };
                if window.dated() {
                    self.check_spent(fi, t, &window, &versions);
                }
                versions_hit.extend(versions.iter().map(|v| v.0 as usize).filter(|&v| self.p.funcs[v].in_force.overlap(&window).is_some()));
            }
            for ti in versions_hit {
                if !matches!(self.p.funcs[ti].body.last(), Some(ir::Stmt::Rules(_))) {
                    let d = Diagnostic::error("amend", format!("`{}` has no rule group to amend", self.p.funcs[ti].name), self.funcs[fi].def.name.span)
                        .with_label(self.funcs[ti].def.name.span, "target defined here");
                    self.diags.push(d);
                    continue;
                }
                // Parameters become the target's parameters; other locals are appended.
                let a = &self.p.funcs[fi];
                let target = &self.p.funcs[ti];
                let mut map = vec![];
                let mut extra = vec![];
                for (i, l) in a.locals.iter().enumerate() {
                    if i < a.params.len() {
                        map.push(target.params[i]);
                    } else {
                        map.push(LocalId((target.locals.len() + extra.len()) as u32));
                        extra.push(l.clone());
                    }
                }
                let mut rules = group.rules.clone();
                for r in &mut rules {
                    if let Some(c) = &mut r.cond {
                        remap_expr(c, &map);
                    }
                    remap_block(&mut r.body, &map);
                    if !r.is_else {
                        r.cond = in_window(&window, r.cond.take(), r.span);
                    }
                }
                let target = &mut self.p.funcs[ti];
                target.locals.extend(extra);
                if let Some(ir::Stmt::Rules(g)) = target.body.last_mut() {
                    g.rules.extend(rules);
                }
                self.beats[ti].extend_from_slice(&pending);
            }
        }
    }

    fn lower_tests(&mut self) {
        for ti in 0..self.test_defs.len() {
            let (def, mi) = self.test_defs[ti];
            let at = def.at.as_ref().and_then(|e| {
                let mut ab = Body {
                    module: mi,
                    ctx: Ctx::Const,
                    ret: Type::Unit,
                    locals: vec![],
                    scopes: vec![HashMap::new()],
                    row: None,
                    at_start: false,
                    narrow: vec![],
                    in_amendment: false,
                };
                let x = self.check(&mut ab, e, &Type::Date);
                if has_error(&x.ty) {
                    return None;
                }
                let day = match &x.kind {
                    K::Lit(Lit::Date(d)) => Some(*d),
                    _ => match self.comptime(&x) {
                        Some(value::Value::Date(d)) => Some(d),
                        _ => None,
                    },
                };
                // `today()` is a fact, like `--at`.
                if let Some(d) = day.filter(|d| !value::is_fact_date(*d)) {
                    let message = format!("the date of a test, {}, is outside the date range {}", value::format_date(d), value::FACT_DATE_RANGE);
                    self.err("type", message, e.span);
                    return None;
                }
                day
            });
            let mut b = Body {
                module: mi,
                ctx: Ctx::Test,
                ret: Type::Unit,
                locals: vec![],
                scopes: vec![HashMap::new()],
                row: None,
                at_start: false,
                narrow: vec![],
                in_amendment: false,
            };
            let (body, _) = self.lower_body(&mut b, 0, &def.body);
            self.p.tests.push(ir::Test {
                name: def.name.value.clone(),
                module: self.modules[mi].path.clone(),
                file: self.modules[mi].file,
                at,
                locals: b.locals,
                body,
                span: def.span,
            });
        }
    }

    fn lower_assertions(&mut self) {
        for (module, m) in self.modules.iter().enumerate() {
            for item in &m.items {
                let ast::Item::Assert(stmt) = item else { continue };
                let mut b = Body { module, ctx: Ctx::Func, ret: Type::Unit, locals: vec![], scopes: vec![HashMap::new()], row: None, at_start: false, narrow: vec![], in_amendment: false };
                let (body, _) = self.lower_stmts(&mut b, std::slice::from_ref(stmt.as_ref()));
                self.p.assertions.push(ir::ModuleAssert { file: m.file, locals: b.locals, body });
            }
        }
    }

    /// Constants and module assertions cannot reach `today()` or a function with a window,
    /// versions or repeals, also through helper functions or record invariants. Runs after amendments are merged.
    fn check_timeless_items(&mut self) {
        let funcs = &self.p.funcs;
        let records = &self.p.records;
        let mut timed: Vec<bool> = funcs.iter().map(|f| !f.in_force.always() || !f.versions.is_empty()).collect();
        let mut calls: Vec<Vec<usize>> = vec![vec![]; funcs.len()];
        let mut func_recs: Vec<Vec<usize>> = vec![vec![]; funcs.len()];
        for (i, f) in funcs.iter().enumerate() {
            each_expr(&f.body, &mut |e| match &e.kind {
                K::Builtin { op: Builtin::Today, .. } => timed[i] = true,
                K::Call { func, .. } => calls[i].push(func.0 as usize),
                K::Record { record, .. } => func_recs[i].push(record.0 as usize),
                K::Replace { .. } => {
                    if let Type::Record(record) = e.ty {
                        func_recs[i].push(record.0 as usize);
                    }
                }
                _ => {}
            });
        }
        let mut rec_timed: Vec<bool> = vec![false; records.len()];
        let mut rec_calls: Vec<Vec<usize>> = vec![vec![]; records.len()];
        let mut rec_recs: Vec<Vec<usize>> = vec![vec![]; records.len()];
        for (ri, r) in records.iter().enumerate() {
            for inv in &r.invariants {
                let mut scan = |e: &ir::Expr| match &e.kind {
                    K::Builtin { op: Builtin::Today, .. } => rec_timed[ri] = true,
                    K::Call { func, .. } => rec_calls[ri].push(func.0 as usize),
                    K::Record { record, .. } => rec_recs[ri].push(record.0 as usize),
                    K::Replace { .. } => {
                        if let Type::Record(record) = e.ty {
                            rec_recs[ri].push(record.0 as usize);
                        }
                    }
                    _ => {}
                };
                each_sub(&inv.cond, &mut scan);
                if let Some(m) = &inv.message {
                    each_sub(m, &mut scan);
                }
            }
        }
        let mut changed = true;
        while changed {
            changed = false;
            for i in 0..funcs.len() {
                if !timed[i] && (calls[i].iter().any(|&c| timed[c]) || func_recs[i].iter().any(|&r| rec_timed[r])) {
                    timed[i] = true;
                    changed = true;
                }
            }
            for ri in 0..records.len() {
                if !rec_timed[ri] && (rec_calls[ri].iter().any(|&c| timed[c]) || rec_recs[ri].iter().any(|&r| rec_timed[r])) {
                    rec_timed[ri] = true;
                    changed = true;
                }
            }
        }
        let mut bad: Vec<(Span, &'static str)> = Vec::new();
        for c in &self.p.consts {
            each_sub(&c.value, &mut |e| match &e.kind {
                K::Call { func, .. } if timed[func.0 as usize] => bad.push((e.span, "this call")),
                K::Record { record, .. } if rec_timed[record.0 as usize] => bad.push((e.span, "this record invariant")),
                K::Replace { .. } => {
                    if let Type::Record(record) = e.ty
                        && rec_timed[record.0 as usize]
                    {
                        bad.push((e.span, "this record invariant"));
                    }
                }
                _ => {}
            });
        }
        for (span, what) in bad {
            self.err("type", format!("a constant cannot depend on the date of application; {what} uses `today()` or a law in force only part of the time"), span);
        }
        for assertion in &self.p.assertions {
            each_expr(&assertion.body, &mut |e| {
                let is_timed = match &e.kind {
                    K::Builtin { op: Builtin::Today, .. } => true,
                    K::Call { func, .. } => timed[func.0 as usize],
                    K::Record { record, .. } => rec_timed[record.0 as usize],
                    K::Replace { .. } => matches!(e.ty, Type::Record(record) if rec_timed[record.0 as usize]),
                    _ => false,
                };
                if is_timed {
                    self.diags.push(Diagnostic::error("type", "a module assertion cannot depend on the date of application", e.span));
                }
            });
        }
    }

    /// Warn when a dated amendment is in force on days its target is not (a spent amendment).
    fn check_spent(&mut self, fi: usize, target: FuncId, window: &ir::Window, versions: &[FuncId]) {
        let cover: Vec<&ir::Window> = versions.iter().map(|v| &self.p.funcs[v.0 as usize].in_force).collect();
        let Some(&(from, to)) = ir::uncovered(window.since, window.until, &cover).first() else { return };
        let days = match (from, to) {
            (None, Some(b)) => format!("before {}", value::format_date(b)),
            (Some(a), None) => format!("from {}", value::format_date(a)),
            (Some(a), Some(b)) => format!("from {} to {}", value::format_date(a), value::format_date(b - 1)),
            (None, None) => "always".into(),
        };
        let (name, target_name) = (&self.p.funcs[fi].name, &self.p.funcs[target.0 as usize].name);
        let mut d = Diagnostic::warning("spent-amendment", format!("amendment `{name}` is in force {days}, when `{target_name}` is not"), window.span)
            .with_label(self.funcs[target.0 as usize].def.name.span, "target");
        d.labels[0].1 = format!("in force {}", window.describe());
        self.diags.push(d.with_note("its rules apply only while both are in force"));
    }

    fn resolve_beats(&mut self) {
        for fi in 0..self.funcs.len() {
            let pending = std::mem::take(&mut self.beats[fi]);
            let f = &mut self.p.funcs[fi];
            if f.is_amendment {
                continue;
            }
            let Some(ir::Stmt::Rules(g)) = f.body.last_mut() else { continue };
            let cites: Vec<String> = g.rules.iter().map(|r| r.cite.clone()).collect();
            for (i, cites_to_resolve) in pending.iter().enumerate().take(g.rules.len()) {
                let mut beats = vec![];
                for c in &cites_to_resolve.beats {
                    let found: Vec<usize> = cites.iter().enumerate().filter(|(j, x)| *j != i && **x == c.value).map(|(j, _)| j).collect();
                    if found.is_empty() {
                        let mut known: Vec<String> = cites.iter().map(|c| format!("\"{c}\"")).collect();
                        known.dedup();
                        let mut d = Diagnostic::error("rule", format!("no rule \"{}\" in this rule group", c.value), c.span)
                            .with_note(format!("rules of `{}`: {}", f.name, known.join(", ")));
                        if cites_to_resolve.span.row.is_some() {
                            d.labels.push((cites_to_resolve.span, String::new()));
                        }
                        self.diags.push(d);
                    }
                    beats.extend(found);
                }
                beats.sort_unstable();
                beats.dedup();
                g.rules[i].beats = beats;
            }
            let elses: Vec<_> = g.rules.iter().zip(&pending).filter(|(r, _)| r.is_else).map(|(_, c)| c).collect();
            if elses.len() > 1 {
                let d = Diagnostic::error("rule", "a rule group has at most one `else` rule", elses[1].span).with_label(elses[0].span, "first `else` rule");
                self.diags.push(d);
            }
        }
    }

    // --------------------------------------------------------- expressions

    /// Lower `e` so that its type is `want`, making implicit conversions explicit.
    fn check(&mut self, b: &mut Body, e: &'a ast::Expr, want: &Type) -> ir::Expr {
        if *want == Type::Error {
            return self.infer(b, e);
        }
        let span = e.span;
        match (&e.kind, want) {
            (A::None, Type::Optional(_)) => mk(K::NoneLit, want.clone(), span),
            (A::None, _) => {
                let msg = format!("`None` is not a `{}`; only `Optional[...]` values can be None", self.ty_name(want));
                self.err("type", msg, span);
                error_expr(span)
            }
            (A::IfElse { cond, then, else_ }, _) => {
                let cond = self.check(b, cond, &Type::Bool);
                let (when_true, when_false) = facts(&cond, b.row.as_ref());
                let then = self.narrowed(b, when_true, |c, b| c.check(b, then, want));
                let else_ = self.narrowed(b, when_false, |c, b| c.check(b, else_, want));
                mk(K::If { cond: Box::new(cond), then: Box::new(then), else_: Box::new(else_) }, want.clone(), span)
            }
            (A::Binary { op: ast::BinOp::Add, lhs, rhs }, Type::List(_)) => {
                let lhs = Box::new(self.check(b, lhs, want));
                let rhs = Box::new(self.check(b, rhs, want));
                mk(K::Binary { op: BinOp::Add, lhs, rhs }, want.clone(), span)
            }
            (A::Dict(pairs), Type::Dict(k, v)) => {
                let pairs = pairs.iter().map(|(key, value)| (self.check(b, key, k), self.check(b, value, v))).collect();
                self.dict(pairs, want.clone(), span)
            }
            (A::Dict(_), Type::Optional(inner)) => {
                let x = self.check(b, e, inner);
                some(x, want)
            }
            (A::List(items), Type::List(t)) => {
                let items = items.iter().map(|i| self.check(b, i, t)).collect();
                mk(K::List(items), want.clone(), span)
            }
            (A::List(_), Type::Optional(inner)) => {
                let x = self.check(b, e, inner);
                some(x, want)
            }
            (A::Name(_), Type::Optional(inner)) if self.is_contextual(b, e) => {
                let x = self.check(b, e, inner);
                some(x, want)
            }
            (A::Name(id), Type::Enum(eid)) if self.is_contextual(b, e) => match self.variant_index(*eid, &id.name) {
                Some(i) => mk(K::Variant { enum_id: *eid, index: i }, want.clone(), span),
                None => self.infer(b, e),
            },
            (A::Call { func, args }, _) => {
                if let A::Name(id) = &func.kind
                    && b.lookup(&id.name).is_none()
                    && !self.scope[b.module].contains_key(&id.name)
                {
                    match id.name.as_str() {
                        "reduce" => return self.reduce(b, args, Some(want), span),
                        "next" => return self.next_expr(b, args, Some(want), span),
                        _ => {}
                    }
                }
                let x = self.infer(b, e);
                self.coerce(x, want)
            }
            _ => {
                let x = self.infer(b, e);
                self.coerce(x, want)
            }
        }
    }

    fn coerce(&mut self, x: ir::Expr, want: &Type) -> ir::Expr {
        if can_convert(&x, want) {
            return convert(x, want);
        }
        let mut d = Diagnostic::error("type", format!("expected `{}`, found `{}`", self.ty_name(want), self.ty_name(&x.ty)), x.span);
        if matches!(x.kind, K::Lit(_)) && matches!(x.ty, Type::Int | Type::Number) {
            match want {
                Type::Money => d = d.with_note("write money with a currency sign, like `$100`"),
                Type::Percent => d = d.with_note("write a percentage with `%`, like `5%`"),
                _ => {}
            }
        }
        self.diags.push(d);
        error_expr(x.span)
    }

    /// A bare name or `None` whose type comes from the other side (`x == JOINT`, `x == None`).
    fn is_contextual(&self, b: &Body, e: &ast::Expr) -> bool {
        match &e.kind {
            A::None => true,
            A::Name(id) => {
                !(b.in_amendment && id.name == "prior")
                    && b.lookup(&id.name).is_none()
                    && !self.scope[b.module].contains_key(&id.name)
                    && self.bare_variants(b.module, &id.name).len() != 1
            }
            _ => false,
        }
    }

    fn infer(&mut self, b: &mut Body, e: &'a ast::Expr) -> ir::Expr {
        let span = b.span(e.span);
        match &e.kind {
            A::Int(s) => match s.parse::<BigInt>() {
                Ok(n) => mk(K::Lit(Lit::Int(n)), Type::Int, span),
                Err(_) => {
                    self.err("syntax", format!("invalid integer `{s}`"), span);
                    error_expr(span)
                }
            },
            A::Number(s) => self.decimal(s, BigRational::from_integer(1.into()), Type::Number, span),
            A::Percent(s) => self.decimal(s, BigRational::from_integer(100.into()), Type::Percent, span),
            A::Money { currency, amount } => {
                // TODO: make the currency part of the Money type so laws in different currencies can meet
                // through explicit conversions. For now each module uses one currency.
                match self.currency.get(&span.file) {
                    None => {
                        self.currency.insert(span.file, (*currency, span));
                    }
                    Some(&(first, first_span)) if first != *currency => {
                        let d = Diagnostic::error("type", "a module uses one currency", span).with_label(first_span, "first currency used here");
                        self.diags.push(d);
                    }
                    Some(_) => {}
                }
                self.decimal(amount, BigRational::from_integer(1.into()), Type::Money, span)
            }
            A::Str(s) => mk(K::Lit(Lit::Text(s.clone())), Type::Text, span),
            A::Bool(v) => mk(K::Lit(Lit::Bool(*v)), Type::Bool, span),
            A::None => {
                self.err("type", "the type of `None` is unknown here; it needs a known `Optional[...]` type", span);
                error_expr(span)
            }
            A::Name(id) => self.name_expr(b, id),
            A::Attr { base, attr } => self.attr_expr(b, e, base, attr),
            A::Call { func, args } => self.call(b, func, args, span),
            A::Index { base, index } => {
                let base = self.infer(b, base);
                match base.ty.clone() {
                    Type::List(t) => {
                        let index = self.check(b, index, &Type::Int);
                        mk(K::Index { base: Box::new(base), index: Box::new(index) }, *t, span)
                    }
                    Type::Dict(k, v) => {
                        let index = self.check(b, index, &k);
                        mk(K::Index { base: Box::new(base), index: Box::new(index) }, *v, span)
                    }
                    Type::Error => {
                        self.infer(b, index);
                        error_expr(span)
                    }
                    other => {
                        let msg = format!("cannot index `{}`; only lists and dicts", self.ty_name(&other));
                        self.err("type", msg, base.span);
                        error_expr(span)
                    }
                }
            }
            A::Unary { op: ast::UnOp::Not, expr } => {
                let x = self.check(b, expr, &Type::Bool);
                mk(K::Unary { op: ir::UnOp::Not, expr: Box::new(x) }, Type::Bool, span)
            }
            A::Unary { op: ast::UnOp::Neg, expr } => {
                let x = self.infer(b, expr);
                match (&x.kind, &x.ty) {
                    (_, Type::Error) => error_expr(span),
                    (K::Lit(Lit::Int(n)), _) => mk(K::Lit(Lit::Int(-n)), x.ty.clone(), span),
                    (K::Lit(Lit::Num(n)), _) => mk(K::Lit(Lit::Num(-n)), x.ty.clone(), span),
                    (_, t) if is_numeric(t) => {
                        let ty = t.clone();
                        mk(K::Unary { op: ir::UnOp::Neg, expr: Box::new(x) }, ty, span)
                    }
                    (_, t) => {
                        let msg = format!("cannot negate `{}`", self.ty_name(t));
                        self.err("type", msg, span);
                        error_expr(span)
                    }
                }
            }
            A::Binary { op, lhs, rhs } => {
                let op = match op {
                    ast::BinOp::And | ast::BinOp::Or => {
                        let l = self.check(b, lhs, &Type::Bool);
                        // The right side runs only when the left is true (`and`) or false (`or`).
                        let (when_true, when_false) = facts(&l, b.row.as_ref());
                        let known = if *op == ast::BinOp::And { when_true } else { when_false };
                        let r = self.narrowed(b, known, |c, b| c.check(b, rhs, &Type::Bool));
                        let op = if *op == ast::BinOp::And { BinOp::And } else { BinOp::Or };
                        return mk(K::Binary { op, lhs: Box::new(l), rhs: Box::new(r) }, Type::Bool, span);
                    }
                    ast::BinOp::Pow => return self.power(b, lhs, rhs, span),
                    ast::BinOp::Add => BinOp::Add,
                    ast::BinOp::Sub => BinOp::Sub,
                    ast::BinOp::Mul => BinOp::Mul,
                    ast::BinOp::Div => BinOp::Div,
                };
                let (l, r) = if op == BinOp::Add && matches!(&lhs.kind, A::List(xs) if xs.is_empty()) {
                    let r = self.infer(b, rhs);
                    (self.check(b, lhs, &r.ty), r)
                } else {
                    let l = self.infer(b, lhs);
                    let r = if op == BinOp::Add && matches!(l.ty, Type::List(_)) {
                        self.check(b, rhs, &l.ty)
                    } else {
                        self.infer(b, rhs)
                    };
                    (l, r)
                };
                self.arith(op, l, r, span)
            }
            A::Compare { first, rest } => self.compare_chain(b, first, rest, span),
            A::IfElse { cond, then, else_ } => {
                let cond = self.check(b, cond, &Type::Bool);
                let (when_true, when_false) = facts(&cond, b.row.as_ref());
                let t = if matches!(then.kind, A::None) { None } else { Some(self.narrowed(b, when_true, |c, b| c.infer(b, then))) };
                let f = if matches!(else_.kind, A::None) { None } else { Some(self.narrowed(b, when_false, |c, b| c.infer(b, else_))) };
                let ty = match (&t, &f) {
                    (None, None) => {
                        self.err("type", "both branches are `None`; the type is unknown", span);
                        return error_expr(span);
                    }
                    (Some(x), None) | (None, Some(x)) => optional_of(&x.ty),
                    (Some(x), Some(y)) => match join(&x.ty, &y.ty) {
                        Some(t) => t,
                        None => {
                            let d = Diagnostic::error("type", "the branches of `if ... else ...` have different types", span)
                                .with_label(x.span, format!("`{}`", self.ty_name(&x.ty)))
                                .with_label(y.span, format!("`{}`", self.ty_name(&y.ty)));
                            self.diags.push(d);
                            return error_expr(span);
                        }
                    },
                };
                let then = t.map(|x| self.coerce(x, &ty)).unwrap_or_else(|| mk(K::NoneLit, ty.clone(), then.span));
                let else_e = f.map(|x| self.coerce(x, &ty)).unwrap_or_else(|| mk(K::NoneLit, ty.clone(), else_.span));
                mk(K::If { cond: Box::new(cond), then: Box::new(then), else_: Box::new(else_e) }, ty, span)
            }
            A::List(items) => {
                if items.is_empty() {
                    self.err("type", "the type of an empty list is unknown here", span);
                    return error_expr(span);
                }
                let lowered: Vec<Option<ir::Expr>> =
                    items.iter().map(|i| if matches!(i.kind, A::None) { None } else { Some(self.infer(b, i)) }).collect();
                let mut ty: Option<Type> = None;
                for x in lowered.iter().flatten() {
                    ty = match ty {
                        None => Some(x.ty.clone()),
                        Some(t) => match join(&t, &x.ty) {
                            Some(j) => Some(j),
                            None => {
                                let msg = format!("list items have different types `{}` and `{}`", self.ty_name(&t), self.ty_name(&x.ty));
                                self.err("type", msg, x.span);
                                Some(Type::Error)
                            }
                        },
                    };
                }
                let Some(mut ty) = ty else {
                    self.err("type", "the type of a list of `None` is unknown here", span);
                    return error_expr(span);
                };
                if lowered.iter().any(|x| x.is_none()) {
                    ty = optional_of(&ty);
                }
                let items = lowered
                    .into_iter()
                    .zip(items)
                    .map(|(x, a)| match x {
                        Some(x) => self.coerce(x, &ty),
                        None => mk(K::NoneLit, ty.clone(), a.span),
                    })
                    .collect();
                mk(K::List(items), Type::List(Box::new(ty)), span)
            }
            A::Comprehension(g) => self.aggregate(b, Agg::Collect, g, span),
            A::Generator { .. } => {
                self.err("syntax", "a generator is only allowed as the argument of `sum`, `any`, `all`, `min`, `max`, `count` or `next`", span);
                error_expr(span)
            }
            A::Lambda { .. } => {
                self.err("type", "a `lambda` can only be passed to `sorted`, `min`, `max` or `reduce`", span);
                error_expr(span)
            }
            A::Dict(pairs) => {
                if pairs.is_empty() {
                    self.err("type", "the type of an empty dict is unknown here", span);
                    return error_expr(span);
                }
                let keys: Vec<&'a ast::Expr> = pairs.iter().map(|(k, _)| k).collect();
                let values: Vec<&'a ast::Expr> = pairs.iter().map(|(_, v)| v).collect();
                let (Some((keys, kty)), Some((values, vty))) = (self.infer_items(b, &keys, "keys"), self.infer_items(b, &values, "values")) else {
                    return error_expr(span);
                };
                self.dict(keys.into_iter().zip(values).collect(), Type::Dict(Box::new(kty), Box::new(vty)), span)
            }
        }
    }

    /// Items of one type (the join of theirs); `None` items make it optional. `None` when the type is unknown.
    fn infer_items(&mut self, b: &mut Body, items: &[&'a ast::Expr], what: &str) -> Option<(Vec<ir::Expr>, Type)> {
        let lowered: Vec<Option<ir::Expr>> = items.iter().map(|i| if matches!(i.kind, A::None) { None } else { Some(self.infer(b, i)) }).collect();
        let mut ty: Option<Type> = None;
        for x in lowered.iter().flatten() {
            ty = Some(match ty {
                None => x.ty.clone(),
                Some(t) => join(&t, &x.ty).unwrap_or_else(|| {
                    let msg = format!("dict {what} have different types `{}` and `{}`", self.ty_name(&t), self.ty_name(&x.ty));
                    self.err("type", msg, x.span);
                    Type::Error
                }),
            });
        }
        let Some(mut ty) = ty else {
            let span = items.first().map_or(Span::default(), |i| i.span);
            self.err("type", format!("the type of dict {what} that are all `None` is unknown here"), span);
            return None;
        };
        if lowered.iter().any(|x| x.is_none()) {
            ty = optional_of(&ty);
        }
        let out = lowered
            .into_iter()
            .zip(items)
            .map(|(x, a)| match x {
                Some(x) => self.coerce(x, &ty),
                None => mk(K::NoneLit, ty.clone(), a.span),
            })
            .collect();
        Some((out, ty))
    }

    /// A dict literal of type `ty`: keys must be primitive equatable types, and a literal key must not repeat.
    fn dict(&mut self, pairs: Vec<(ir::Expr, ir::Expr)>, ty: Type, span: Span) -> ir::Expr {
        if let Type::Dict(k, _) = &ty
            && !has_error(k)
            && !is_dict_key(k)
        {
            let msg = format!("`{}` cannot be a dict key; use Int, Number, Money, Percent, Bool, Text, Date or an Enum", self.ty_name(k));
            self.err("type", msg, span);
            return error_expr(span);
        }
        for (i, (k, _)) in pairs.iter().enumerate() {
            let Some(key) = literal_key(k) else { continue };
            if pairs[..i].iter().any(|(other, _)| literal_key(other).as_ref() == Some(&key)) {
                self.err("type", "this key is already in the dict", k.span);
            }
        }
        mk(K::Dict(pairs), ty, span)
    }

    /// `x ** n`: `n` is a non-negative `Int` literal or constant; `x` an `Int`, `Number` or `Percent`.
    fn power(&mut self, b: &mut Body, lhs: &'a ast::Expr, rhs: &'a ast::Expr, span: Span) -> ir::Expr {
        let x = self.infer(b, lhs);
        let n = self.check(b, rhs, &Type::Int);
        if has_error(&x.ty) || has_error(&n.ty) {
            return error_expr(span);
        }
        let Some(k) = self.const_int(&n) else {
            self.err("type", "the exponent of `**` must be an `Int` literal or constant, like `x ** 12`", n.span);
            return error_expr(span);
        };
        if k < BigInt::from(0) || k > BigInt::from(MAX_POW) {
            self.err("type", format!("the exponent of `**` must be between 0 and {MAX_POW}"), n.span);
            return error_expr(span);
        }
        if !matches!(x.ty, Type::Int | Type::Number | Type::Percent) {
            let msg = format!("cannot raise `{}` to a power; only `Int`, `Number` and `Percent`", self.ty_name(&x.ty));
            self.err("type", msg, x.span);
            return error_expr(span);
        }
        let ty = x.ty.clone();
        let n = mk(K::Lit(Lit::Int(k)), Type::Int, n.span);
        mk(K::Builtin { op: Builtin::Pow, args: vec![x, n] }, ty, span)
    }

    /// Value of an `Int` literal, or of a constant whose value is one.
    fn const_int(&self, e: &ir::Expr) -> Option<BigInt> {
        match &e.kind {
            K::Lit(Lit::Int(n)) => Some(n.clone()),
            K::Const(id) => self.const_int(&self.p.const_(*id).value),
            _ => None,
        }
    }

    /// Lower with `paths` narrowed (known non-`None`).
    fn narrowed<T>(&mut self, b: &mut Body, paths: Vec<Path>, lower: impl FnOnce(&mut Self, &mut Body) -> T) -> T {
        let mark = b.narrow.len();
        b.narrow.extend(paths);
        let out = lower(self, b);
        b.narrow.truncate(mark);
        out
    }

    /// An optional path narrowed here reads as its `T`.
    fn unwrap_narrowed(&self, b: &Body, e: ir::Expr) -> ir::Expr {
        let Type::Optional(inner) = &e.ty else { return e };
        match path_of(&e, b.row.as_ref()) {
            Some(p) if b.narrow.contains(&p) => {
                let (ty, span) = ((**inner).clone(), e.span);
                mk(K::Unwrap(Box::new(e)), ty, span)
            }
            _ => e,
        }
    }

    fn decimal(&mut self, text: &str, divisor: BigRational, ty: Type, span: Span) -> ir::Expr {
        match value::parse_decimal(text) {
            Some(r) => mk(K::Lit(Lit::Num(r / divisor)), ty, span),
            None => {
                self.err("syntax", format!("invalid number `{text}`"), span);
                error_expr(span)
            }
        }
    }

    fn resolve_name(&self, b: &Body, name: &str) -> Resolved {
        if let Some(l) = b.lookup(name) {
            return Resolved::Local(l);
        }
        if let Some(d) = self.scope[b.module].get(name) {
            return Resolved::Def(*d);
        }
        let vs = self.bare_variants(b.module, name);
        match vs.len() {
            0 => Resolved::Unknown,
            1 => Resolved::Variant(vs[0].0, vs[0].1),
            _ => Resolved::Ambiguous(vs),
        }
    }

    /// Variants named `name` of the enums visible in module `mi`.
    fn bare_variants(&self, mi: usize, name: &str) -> Vec<(EnumId, u32)> {
        let mut out: Vec<(EnumId, u32)> = self.scope[mi]
            .values()
            .filter_map(|d| match d {
                Def::Enum(e) => self.variant_index(*e, name).map(|i| (*e, i)),
                _ => None,
            })
            .collect();
        out.sort();
        out.dedup();
        out
    }

    fn variant_index(&self, e: EnumId, name: &str) -> Option<u32> {
        self.p.enum_(e).variants.iter().position(|v| v == name).map(|i| i as u32)
    }

    fn name_expr(&mut self, b: &mut Body, id: &ast::Ident) -> ir::Expr {
        let span = id.span;
        if let Some((local, row)) = &b.row && b.lookup(&id.name) == Some(*local) {
            return row.clone();
        }
        if b.in_amendment && id.name == "prior" && b.lookup("prior").is_none() {
            return mk(K::Prior, b.ret.clone(), span);
        }
        match self.resolve_name(b, &id.name) {
            Resolved::Local(l) => self.unwrap_narrowed(b, mk(K::Local(l), b.locals[l.0 as usize].ty.clone(), span)),
            Resolved::Def(d) => self.def_expr(d, &id.name, span),
            Resolved::Variant(e, i) => mk(K::Variant { enum_id: e, index: i }, Type::Enum(e), span),
            Resolved::Ambiguous(vs) => {
                let options: Vec<String> = vs.iter().map(|(e, _)| format!("`{}.{}`", self.p.enum_(*e).name, id.name)).collect();
                let d = Diagnostic::error("name", format!("`{}` is a variant of several enums", id.name), span)
                    .with_note(format!("write one of {}", options.join(", ")));
                self.diags.push(d);
                error_expr(span)
            }
            Resolved::Unknown => {
                self.err("name", format!("unknown name `{}`", id.name), span);
                error_expr(span)
            }
        }
    }

    fn def_expr(&mut self, d: Def, shown: &str, span: Span) -> ir::Expr {
        match d {
            Def::Const(i) => match self.lower_const(i, Some(span)) {
                Some((id, ty)) => mk(K::Const(id), ty, span),
                None => error_expr(span),
            },
            Def::Func(_) => {
                self.err("type", format!("`{shown}` is a function; call it: `{shown}(...)`"), span);
                error_expr(span)
            }
            Def::Enum(_) | Def::Record(_) => {
                self.err("type", format!("`{shown}` is a type, not a value"), span);
                error_expr(span)
            }
        }
    }

    fn attr_expr(&mut self, b: &mut Body, e: &'a ast::Expr, base: &'a ast::Expr, attr: &ast::Ident) -> ir::Expr {
        if let Some(parts) = flatten(e) {
            let first = parts[0].name.as_str();
            if b.lookup(first).is_none() {
                match self.scope[b.module].get(first).copied() {
                    Some(Def::Enum(eid)) if parts.len() == 2 => {
                        return match self.variant_index(eid, &attr.name) {
                            Some(i) => mk(K::Variant { enum_id: eid, index: i }, Type::Enum(eid), e.span),
                            None => {
                                let info = self.p.enum_(eid);
                                let d = Diagnostic::error("name", format!("`{}` has no variant `{}`", info.name, attr.name), attr.span)
                                    .with_note(format!("variants: {}", info.variants.join(", ")));
                                self.diags.push(d);
                                error_expr(e.span)
                            }
                        };
                    }
                    Some(_) => {}
                    None => {
                        let names: Vec<&str> = parts.iter().map(|p| p.name.as_str()).collect();
                        let shown = names.join(".");
                        match self.resolve_qualified(&names) {
                            Some(Target::Def(d)) => return self.def_expr(d, &shown, e.span),
                            Some(Target::Variant(eid, i)) => return mk(K::Variant { enum_id: eid, index: i }, Type::Enum(eid), e.span),
                            None => {
                                if matches!(self.resolve_name(b, first), Resolved::Unknown) {
                                    self.err("name", format!("unknown name `{shown}`"), e.span);
                                    return error_expr(e.span);
                                }
                            }
                        }
                    }
                }
            }
        }
        let base = self.infer(b, base);
        let x = self.field(base, attr, e.span);
        self.unwrap_narrowed(b, x)
    }

    fn field(&mut self, base: ir::Expr, attr: &ast::Ident, span: Span) -> ir::Expr {
        match &base.ty {
            Type::Record(r) => {
                let info = self.p.record(*r);
                match info.field_index(&attr.name) {
                    Some(i) => {
                        let ty = info.fields[i].1.clone();
                        mk(K::Field { base: Box::new(base), index: i as u32 }, ty, span)
                    }
                    None => {
                        let fields: Vec<&str> = info.fields.iter().map(|(n, _)| n.as_str()).collect();
                        let d = Diagnostic::error("name", format!("`{}` has no field `{}`", info.name, attr.name), attr.span)
                            .with_note(format!("fields: {}", fields.join(", ")));
                        self.diags.push(d);
                        error_expr(span)
                    }
                }
            }
            Type::Norm => match attr.name.as_str() {
                "by" => mk(K::Builtin { op: Builtin::NormBy, args: vec![base] }, Type::Optional(Box::new(Type::Date)), span),
                "action" => mk(K::Builtin { op: Builtin::NormAction, args: vec![base] }, Type::Text, span),
                "kind" => mk(K::Builtin { op: Builtin::NormKind, args: vec![base] }, Type::Text, span),
                _ => {
                    let d = Diagnostic::error("name", format!("`Norm` has no field `{}`", attr.name), attr.span)
                        .with_note("fields: by, action, kind");
                    self.diags.push(d);
                    error_expr(span)
                }
            },
            Type::Optional(inner) if matches!(**inner, Type::Record(_) | Type::Norm) => {
                let msg = format!("this value is `{}` and may be None; test `is not None` first or use `match`", self.ty_name(&base.ty));
                self.err("type", msg, base.span);
                error_expr(span)
            }
            Type::Error => error_expr(span),
            other => {
                let msg = format!("`{}` has no field `{}`", self.ty_name(other), attr.name);
                self.err("type", msg, attr.span);
                error_expr(span)
            }
        }
    }

    fn arith(&mut self, op: BinOp, l: ir::Expr, r: ir::Expr, span: Span) -> ir::Expr {
        use Type::*;
        if has_error(&l.ty) || has_error(&r.ty) {
            return error_expr(span);
        }
        let num = |t: &Type| matches!(t, Int | Number);
        let scale = |t: &Type| num(t) || *t == Percent;
        let ty = match op {
            BinOp::Add | BinOp::Sub => match (&l.ty, &r.ty) {
                (Text, Text) | (List(_), List(_)) if op == BinOp::Add && l.ty == r.ty => Some(l.ty.clone()),
                (Int, Int) => Some(Int),
                (a, b) if num(a) && num(b) => Some(Number),
                (Money, Money) => Some(Money),
                (Percent, Percent) => Some(Percent),
                (Date, Int) => Some(Date),
                (Date, Date) if op == BinOp::Sub => Some(Int),
                _ => None,
            },
            BinOp::Mul => match (&l.ty, &r.ty) {
                (Int, Int) => Some(Int),
                (a, b) if num(a) && num(b) => Some(Number),
                (Money, b) if scale(b) => Some(Money),
                (a, Money) if scale(a) => Some(Money),
                (Percent, Percent) => Some(Percent),
                (Percent, b) | (b, Percent) if num(b) => Some(Number),
                _ => None,
            },
            _ => match (&l.ty, &r.ty) {
                (a, b) if num(a) && num(b) => Some(Number),
                (Money, b) if num(b) => Some(Money),
                (Money, Money) => Some(Number),
                (Percent, b) if num(b) => Some(Percent),
                _ => None,
            },
        };
        let Some(ty) = ty else {
            let verb = match op {
                BinOp::Add => "add",
                BinOp::Sub => "subtract",
                BinOp::Mul => "multiply",
                _ => "divide",
            };
            let d = Diagnostic::error("type", format!("cannot {verb} `{}` and `{}`", self.ty_name(&l.ty), self.ty_name(&r.ty)), span)
                .with_label(l.span, format!("`{}`", self.ty_name(&l.ty)))
                .with_label(r.span, format!("`{}`", self.ty_name(&r.ty)))
                .with_note("see the unit table in docs/spec.md, section 3");
            self.diags.push(d);
            return error_expr(span);
        };
        // Exact-rational results: `Int` operands become `Number`, so eval never mixes Int and rationals.
        let (l, r) = if matches!(ty, Number | Money | Percent) { (promote(l), promote(r)) } else { (l, r) };
        mk(K::Binary { op, lhs: Box::new(l), rhs: Box::new(r) }, ty, span)
    }

    fn compare_chain(&mut self, b: &mut Body, first: &'a ast::Expr, rest: &'a [(ast::CmpOp, ast::Expr)], span: Span) -> ir::Expr {
        if let [(op @ (ast::CmpOp::In | ast::CmpOp::NotIn), rhs)] = rest {
            return self.membership(b, first, rhs, *op == ast::CmpOp::NotIn, span);
        }
        let operands: Vec<&'a ast::Expr> = std::iter::once(first).chain(rest.iter().map(|(_, e)| e)).collect();
        for (i, (op, _)) in rest.iter().enumerate() {
            match op {
                ast::CmpOp::In | ast::CmpOp::NotIn => {
                    self.err("syntax", "`in` cannot be chained with other comparisons; use `and`", span);
                    return error_expr(span);
                }
                ast::CmpOp::Is | ast::CmpOp::IsNot if !matches!(operands[i].kind, A::None) && !matches!(operands[i + 1].kind, A::None) => {
                    self.err("type", "`is` only compares with `None`, like `x is None`; use `==` for values", operands[i].span.to(operands[i + 1].span));
                    return error_expr(span);
                }
                _ => {}
            }
        }
        let mut lowered: Vec<Option<ir::Expr>> =
            operands.iter().map(|o| if self.is_contextual(b, o) { None } else { Some(self.infer(b, o)) }).collect();
        // `x != None` on an `x` narrowed already: compare the optional itself.
        for (i, operand) in operands.iter().enumerate() {
            if !matches!(operand.kind, A::None) {
                continue;
            }
            for j in [i.checked_sub(1), Some(i + 1)].into_iter().flatten() {
                if let Some(Some(x)) = lowered.get_mut(j)
                    && let K::Unwrap(inner) = &x.kind
                {
                    *x = (**inner).clone();
                }
            }
        }
        for i in 0..operands.len() {
            if lowered[i].is_some() {
                continue;
            }
            let neighbor = [i.checked_sub(1), Some(i + 1)]
                .into_iter()
                .flatten()
                .filter_map(|j| lowered.get(j).and_then(|x| x.as_ref()))
                .map(|x| x.ty.clone())
                .find(|t| !has_error(t));
            lowered[i] = Some(match neighbor {
                Some(Type::Optional(t)) if matches!(operands[i].kind, A::None) => mk(K::NoneLit, Type::Optional(t), operands[i].span),
                Some(t) if matches!(operands[i].kind, A::None) => {
                    let msg = format!("a `{}` is never None; only `Optional[...]` values can be compared with `None`", self.ty_name(&t));
                    self.err("type", msg, operands[i].span);
                    error_expr(operands[i].span)
                }
                Some(t) => self.check(b, operands[i], &t),
                None => self.infer(b, operands[i]),
            });
        }
        let lowered: Vec<ir::Expr> = lowered.into_iter().flatten().collect();
        let mut acc: Option<ir::Expr> = None;
        for (i, (op, _)) in rest.iter().enumerate() {
            let c = self.compare(*op, lowered[i].clone(), lowered[i + 1].clone(), b.ctx == Ctx::Test);
            acc = Some(match acc {
                None => c,
                Some(prev) => mk(K::Binary { op: BinOp::And, lhs: Box::new(prev), rhs: Box::new(c) }, Type::Bool, span),
            });
        }
        acc.unwrap_or_else(|| error_expr(span))
    }

    /// `in_test`: a `test` block may also compare norms with `==` (only `eval` runs tests).
    fn compare(&mut self, op: ast::CmpOp, a: ir::Expr, b: ir::Expr, in_test: bool) -> ir::Expr {
        let span = a.span.to(b.span);
        let (op, ordering, sym) = match op {
            ast::CmpOp::Eq | ast::CmpOp::Is => (BinOp::Eq, false, "=="),
            ast::CmpOp::Ne | ast::CmpOp::IsNot => (BinOp::Ne, false, "!="),
            ast::CmpOp::Lt => (BinOp::Lt, true, "<"),
            ast::CmpOp::Le => (BinOp::Le, true, "<="),
            ast::CmpOp::Gt => (BinOp::Gt, true, ">"),
            ast::CmpOp::Ge => (BinOp::Ge, true, ">="),
            // Lowered by `membership`; a chain with `in` is rejected before.
            ast::CmpOp::In | ast::CmpOp::NotIn => return error_expr(span),
        };
        let result = |a: ir::Expr, b: ir::Expr| mk(K::Binary { op, lhs: Box::new(a), rhs: Box::new(b) }, Type::Bool, span);
        if has_error(&a.ty) || has_error(&b.ty) {
            return result(a, b);
        }
        let (a, b) = if a.ty == b.ty {
            (a, b)
        } else if can_convert(&a, &b.ty) {
            (convert(a, &b.ty), b)
        } else if can_convert(&b, &a.ty) {
            let t = a.ty.clone();
            (a, convert(b, &t))
        } else {
            let d = Diagnostic::error("type", format!("cannot compare `{}` with `{}`", self.ty_name(&a.ty), self.ty_name(&b.ty)), span)
                .with_label(a.span, format!("`{}`", self.ty_name(&a.ty)))
                .with_label(b.span, format!("`{}`", self.ty_name(&b.ty)));
            self.diags.push(d);
            return result(error_expr(a.span), error_expr(b.span));
        };
        let ok = if ordering {
            matches!(a.ty, Type::Int | Type::Number | Type::Money | Type::Percent | Type::Date)
        } else {
            // Any optional compares with `None`.
            equatable(&a.ty) || matches!(a.kind, K::NoneLit) || matches!(b.kind, K::NoneLit) || (in_test && is_norm(&a.ty))
        };
        if !ok {
            let msg = if ordering {
                format!("`{sym}` compares numbers, money, percents and dates, not `{}`", self.ty_name(&a.ty))
            } else {
                format!("cannot compare `{}` values with `{sym}`", self.ty_name(&a.ty))
            };
            let mut d = Diagnostic::error("type", msg, span);
            if !ordering && is_norm(&a.ty) {
                d = d.with_note("norms compare with `==` only in `test` blocks; in a law read `n.kind`, `n.action` and `n.by`");
            }
            if ordering && matches!(a.ty, Type::Optional(_)) {
                d = d.with_note("test `x is not None` first: `x is not None and x > y` reads `x` as its value");
            }
            self.diags.push(d);
        }
        result(a, b)
    }

    /// `x in xs` / `x not in xs`: `xs` is a list (or a dict, whose keys are searched) of a type compared with `==`.
    fn membership(&mut self, b: &mut Body, lhs: &'a ast::Expr, rhs: &'a ast::Expr, negate: bool, span: Span) -> ir::Expr {
        let x = if self.is_contextual(b, lhs) { None } else { Some(self.infer(b, lhs)) };
        let mut xs = match (&x, &rhs.kind) {
            // A list literal takes the type of `x`, so bare variants resolve (`filing in [JOINT, SINGLE]`).
            (Some(x), A::List(items)) if !items.is_empty() && !has_error(&x.ty) && x.ty != Type::Int => self.check(b, rhs, &Type::List(Box::new(x.ty.clone()))),
            _ => self.infer(b, rhs),
        };
        let elem = match &xs.ty {
            Type::List(t) => (**t).clone(),
            Type::Dict(k, _) => (**k).clone(),
            Type::Error => return error_expr(span),
            other => {
                let msg = format!("`in` looks in a list or in the keys of a dict, not in `{}`", self.ty_name(other));
                self.err("type", msg, xs.span);
                return error_expr(span);
            }
        };
        let x = match x {
            None => self.check(b, lhs, &elem),
            Some(x) if can_convert(&x, &elem) => convert(x, &elem),
            Some(x) => {
                let want = Type::List(Box::new(x.ty.clone()));
                if matches!(xs.ty, Type::List(_)) && can_convert(&xs, &want) {
                    xs = convert(xs, &want);
                    x
                } else {
                    let msg = format!("cannot look for a `{}` in `{}`", self.ty_name(&x.ty), self.ty_name(&xs.ty));
                    self.err("type", msg, span);
                    return error_expr(span);
                }
            }
        };
        if !has_error(&x.ty) && !equatable(&x.ty) {
            let msg = format!("`in` compares with `==`, and `{}` values cannot be compared", self.ty_name(&x.ty));
            self.err("type", msg, span);
            return error_expr(span);
        }
        let found = mk(K::Builtin { op: Builtin::In, args: vec![x, xs] }, Type::Bool, span);
        if negate { mk(K::Unary { op: ir::UnOp::Not, expr: Box::new(found) }, Type::Bool, span) } else { found }
    }

    // --------------------------------------------------------------- calls

    fn call(&mut self, b: &mut Body, func: &'a ast::Expr, args: &'a [ast::Arg], span: Span) -> ir::Expr {
        enum Callee {
            Func(FuncId),
            Record(RecordId),
            Builtin(&'static str),
        }
        let callee = match &func.kind {
            A::Name(id) => match self.resolve_name(b, &id.name) {
                Resolved::Def(Def::Func(f)) => Some(Callee::Func(f)),
                Resolved::Def(Def::Record(r)) => Some(Callee::Record(r)),
                Resolved::Unknown => match BUILTINS.iter().find(|n| **n == id.name) {
                    Some(n) => Some(Callee::Builtin(n)),
                    None => {
                        self.err("name", format!("unknown function `{}`", id.name), id.span);
                        None
                    }
                },
                Resolved::Def(Def::Enum(_)) => {
                    self.err("type", format!("`{0}` is an enum; write a variant like `{0}.X`", id.name), id.span);
                    None
                }
                _ => {
                    self.err("type", format!("`{}` is not a function", id.name), id.span);
                    None
                }
            },
            A::Attr { .. } => {
                let parts = flatten(func);
                let qualified = parts.as_ref().and_then(|parts| {
                    let first = parts[0].name.as_str();
                    if b.lookup(first).is_some() || self.scope[b.module].contains_key(first) {
                        return None;
                    }
                    let names: Vec<&str> = parts.iter().map(|p| p.name.as_str()).collect();
                    Some((self.resolve_qualified(&names), names.join(".")))
                });
                match qualified {
                    Some((Some(Target::Def(Def::Func(f))), _)) => Some(Callee::Func(f)),
                    Some((Some(Target::Def(Def::Record(r))), _)) => Some(Callee::Record(r)),
                    Some((None, shown)) => {
                        self.err("name", format!("unknown function `{shown}`"), func.span);
                        None
                    }
                    _ => {
                        self.err("type", "this is not a function; Stone has no methods", func.span);
                        None
                    }
                }
            }
            _ => {
                self.err("type", "this expression is not a function", func.span);
                None
            }
        };
        match callee {
            None => error_expr(span),
            Some(Callee::Func(f)) => self.call_func(b, f, args, span),
            Some(Callee::Record(r)) => self.construct(b, r, args, span),
            Some(Callee::Builtin(name)) => self.builtin(b, name, args, span),
        }
    }

    /// Map positional and keyword arguments to parameter slots.
    fn bind_args(&mut self, args: &'a [ast::Arg], names: &[&str], what: &str, positional: bool) -> Vec<Option<&'a ast::Expr>> {
        let mut out: Vec<Option<&'a ast::Expr>> = vec![None; names.len()];
        let mut next = 0;
        let mut seen_keyword = false;
        let mut too_many = false;
        for a in args {
            match &a.name {
                None if !positional => {
                    self.err("type", format!("arguments of `{what}` must be named: `{what}({}=...)`", names.first().unwrap_or(&"x")), a.value.span);
                }
                None if seen_keyword => self.err("syntax", "positional argument after a keyword argument", a.value.span),
                None => {
                    if next >= names.len() {
                        if !too_many {
                            let msg = format!("`{what}` takes {} argument{}, got {}", names.len(), plural(names.len()), args.len());
                            self.err("type", msg, a.value.span);
                            too_many = true;
                        }
                    } else {
                        out[next] = Some(&a.value);
                    }
                    next += 1;
                }
                Some(k) => {
                    seen_keyword = true;
                    match names.iter().position(|n| *n == k.name) {
                        None => self.err("name", format!("`{what}` has no parameter `{}`", k.name), k.span),
                        Some(j) if out[j].is_some() => self.err("type", format!("argument `{}` is given twice", k.name), k.span),
                        Some(j) => out[j] = Some(&a.value),
                    }
                }
            }
        }
        out
    }

    fn missing_args(&mut self, bound: &[Option<&ast::Expr>], names: &[&str], required: usize, what: &str, span: Span) {
        let missing: Vec<String> = (0..required).filter(|&i| bound[i].is_none()).map(|i| format!("`{}`", names[i])).collect();
        if !missing.is_empty() {
            self.err("type", format!("`{what}` is missing {}", missing.join(", ")), span);
        }
    }

    fn call_func(&mut self, b: &mut Body, f: FuncId, args: &'a [ast::Arg], span: Span) -> ir::Expr {
        let func = self.p.func(f);
        let name = func.name.clone();
        if func.is_amendment {
            self.err("amend", format!("`{name}` is an amendment and cannot be called; call the function it amends"), span);
            return error_expr(span);
        }
        if func.is_property() || self.funcs[f.0 as usize].invariant.is_some() {
            let what = if func.is_check { "`@check`" } else { "`@invariant`" };
            self.err("type", format!("`{name}` is a {what} function and cannot be called"), span);
            return error_expr(span);
        }
        if b.ctx == Ctx::Const && !func.params.is_empty() {
            self.err("type", format!("a constant cannot call `{name}`, which has parameters"), span);
            return error_expr(span);
        }
        let fi = f.0 as usize;
        if self.p.explores.contains(&f) && self.funcs[fi].def.ret.is_none() {
            if self.funcs[fi].state == FuncState::Busy {
                self.err("type", format!("recursive calls to `{name}` need an explicit return type"), span);
                return error_expr(span);
            }
            self.lower_func(fi);
        }
        let func = self.p.func(f);
        let params: Vec<(String, Type)> = func.params.iter().map(|l| func.local(*l)).map(|l| (l.name.clone(), l.ty.clone())).collect();
        let ret = func.ret.clone();
        let names: Vec<&str> = params.iter().map(|(n, _)| n.as_str()).collect();
        let bound = self.bind_args(args, &names, &name, true);
        self.missing_args(&bound, &names, names.len(), &name, span);
        let args = bound.iter().zip(&params).map(|(a, (_, t))| self.arg_check(b, *a, t, span)).collect();
        mk(K::Call { func: f, args }, ret, span)
    }

    fn construct(&mut self, b: &mut Body, r: RecordId, args: &'a [ast::Arg], span: Span) -> ir::Expr {
        let info = self.p.record(r);
        let name = info.name.clone();
        let fields = info.fields.clone();
        let names: Vec<&str> = fields.iter().map(|(n, _)| n.as_str()).collect();
        let bound = self.bind_args(args, &names, &name, false);
        self.missing_args(&bound, &names, names.len(), &name, span);
        let values = bound.iter().zip(&fields).map(|(a, (_, t))| self.arg_check(b, *a, t, span)).collect();
        mk(K::Record { record: r, fields: values }, Type::Record(r), span)
    }

    fn arg_check(&mut self, b: &mut Body, arg: Option<&'a ast::Expr>, want: &Type, span: Span) -> ir::Expr {
        match arg {
            Some(e) => self.check(b, e, want),
            None => error_expr(span),
        }
    }

    fn arg_infer(&mut self, b: &mut Body, arg: Option<&'a ast::Expr>, span: Span) -> ir::Expr {
        match arg {
            Some(e) => self.infer(b, e),
            None => error_expr(span),
        }
    }

    fn builtin(&mut self, b: &mut Body, name: &'static str, args: &'a [ast::Arg], span: Span) -> ir::Expr {
        let generator = match args {
            [a] if a.name.is_none() && matches!(a.value.kind, A::Generator { .. }) => Some(&a.value),
            _ => None,
        };
        let agg = match name {
            "sum" => Some(Agg::Sum),
            "any" => Some(Agg::Any),
            "all" => Some(Agg::All),
            "count" => Some(Agg::Count),
            "min" if generator.is_some() => Some(Agg::Min),
            "max" if generator.is_some() => Some(Agg::Max),
            _ => None,
        };
        if let Some(agg) = agg {
            let Some(g) = generator else {
                self.err("type", format!("`{name}` takes a generator, like `{name}(x.amount for x in xs)`"), span);
                return error_expr(span);
            };
            return self.aggregate(b, agg, g, span);
        }
        let builtin = |op: Builtin, args: Vec<ir::Expr>, ty: Type| mk(K::Builtin { op, args }, ty, span);
        match name {
            "min" | "max" => {
                let has_key = args.iter().any(|a| a.name.as_ref().is_some_and(|n| n.name == "key"));
                if has_key || (args.len() == 1 && args[0].name.is_none()) {
                    return self.arg_extreme(b, name == "max", args, span);
                }
                if args.len() < 2 || args.iter().any(|a| a.name.is_some()) {
                    self.err("type", format!("`{name}` takes two or more values, a list/dict, or a generator: `{name}(x.amount for x in xs)`"), span);
                    return error_expr(span);
                }
                let xs: Vec<ir::Expr> = args.iter().map(|a| self.infer(b, &a.value)).collect();
                let mut ty = xs[0].ty.clone();
                for x in &xs[1..] {
                    match join(&ty, &x.ty) {
                        Some(t) => ty = t,
                        None => ty = Type::Text,
                    }
                }
                if has_error(&ty) {
                    return error_expr(span);
                }
                if !is_numeric(&ty) && ty != Type::Date {
                    let found: Vec<String> = xs.iter().map(|x| format!("`{}`", self.ty_name(&x.ty))).collect();
                    self.err("type", format!("`{name}` needs values of one numeric type or dates, found {}", found.join(", ")), span);
                    return error_expr(span);
                }
                let xs = xs.into_iter().map(|x| convert(x, &ty)).collect();
                let op = if name == "min" { Builtin::Min } else { Builtin::Max };
                builtin(op, xs, ty)
            }
            "abs" | "len" | "year" | "month" | "day" => {
                let bound = self.bind_args(args, &["x"], name, true);
                self.missing_args(&bound, &["x"], 1, name, span);
                let x = self.arg_infer(b, bound[0], span);
                if has_error(&x.ty) {
                    return error_expr(span);
                }
                let (op, ty) = match (name, &x.ty) {
                    ("abs", t) if is_numeric(t) => (Builtin::Abs, Some(t.clone())),
                    ("len", Type::List(_) | Type::Dict(..)) => (Builtin::Len, Some(Type::Int)),
                    ("year", Type::Date) => (Builtin::Year, Some(Type::Int)),
                    ("month", Type::Date) => (Builtin::Month, Some(Type::Int)),
                    ("day", Type::Date) => (Builtin::Day, Some(Type::Int)),
                    _ => (Builtin::Abs, None),
                };
                let Some(ty) = ty else {
                    let msg = format!("`{name}` does not take `{}`", self.ty_name(&x.ty));
                    self.err("type", msg, x.span);
                    return error_expr(span);
                };
                builtin(op, vec![x], ty)
            }
            "round" | "floor" | "ceil" => {
                let names = ["x", "digits"];
                let bound = self.bind_args(args, &names, name, true);
                self.missing_args(&bound, &names, 1, name, span);
                let x = self.arg_infer(b, bound[0], span);
                let digits = bound[1].map(|d| self.check(b, d, &Type::Int));
                let x = match &x.ty {
                    Type::Error => return error_expr(span),
                    Type::Int => promote(x),
                    Type::Number | Type::Money | Type::Percent => x,
                    other => {
                        let msg = format!("`{name}` does not take `{}`", self.ty_name(other));
                        self.err("type", msg, x.span);
                        return error_expr(span);
                    }
                };
                let op = if name == "round" { Builtin::Round } else { round_op(name) };
                let ty = if op != Builtin::Round && digits.is_none() && x.ty == Type::Number { Type::Int } else { x.ty.clone() };
                let args = if op == Builtin::Round {
                    vec![x, digits.unwrap_or_else(|| mk(K::Lit(Lit::Int(0.into())), Type::Int, span))]
                } else {
                    std::iter::once(x).chain(digits).collect()
                };
                builtin(op, args, ty)
            }
            "range" => {
                let names = ["start", "stop"];
                let bound = self.bind_args(args, &names, name, true);
                self.missing_args(&bound, &names, 2, name, span);
                let xs = bound.iter().map(|a| self.arg_check(b, *a, &Type::Int, span)).collect();
                builtin(Builtin::Range, xs, Type::List(Box::new(Type::Int)))
            }
            "add_months" => {
                let names = ["d", "n"];
                let bound = self.bind_args(args, &names, name, true);
                self.missing_args(&bound, &names, 2, name, span);
                let d = self.arg_check(b, bound[0], &Type::Date, span);
                let n = self.arg_check(b, bound[1], &Type::Int, span);
                builtin(Builtin::AddMonths, vec![d, n], Type::Date)
            }
            "months_between" => {
                let names = ["a", "b"];
                let bound = self.bind_args(args, &names, name, true);
                self.missing_args(&bound, &names, 2, name, span);
                let xs = bound.iter().map(|a| self.arg_check(b, *a, &Type::Date, span)).collect();
                builtin(Builtin::MonthsBetween, xs, Type::Int)
            }
            "end_of_month" => {
                let bound = self.bind_args(args, &["d"], name, true);
                self.missing_args(&bound, &["d"], 1, name, span);
                let d = self.arg_check(b, bound[0], &Type::Date, span);
                builtin(Builtin::EndOfMonth, vec![d], Type::Date)
            }
            "today" => {
                self.bind_args(args, &[], name, true);
                if b.ctx == Ctx::Const {
                    self.err("type", "a constant cannot use `today()`; constants do not change in time", span);
                    return error_expr(span);
                }
                builtin(Builtin::Today, vec![], Type::Date)
            }
            "date" => {
                let names = ["year", "month", "day"];
                let bound = self.bind_args(args, &names, name, true);
                self.missing_args(&bound, &names, 3, name, span);
                let xs: Vec<ir::Expr> = bound.iter().map(|a| self.arg_check(b, *a, &Type::Int, span)).collect();
                if xs.iter().any(|x| has_error(&x.ty)) {
                    return error_expr(span);
                }
                let lits: Vec<i64> = xs
                    .iter()
                    .filter_map(|x| match &x.kind {
                        K::Lit(Lit::Int(n)) => i64::try_from(n).ok(),
                        _ => None,
                    })
                    .collect();
                let [y, m, d] = lits.as_slice() else {
                    return builtin(Builtin::Date, xs, Type::Date);
                };
                let valid = (-value::MAX_YEAR..=value::MAX_YEAR).contains(y)
                    && (1..=12).contains(m)
                    && (1..=31).contains(d)
                    && value::civil_from_days(value::days_from_civil(*y, *m as u32, *d as u32)) == (*y, *m as u32, *d as u32);
                if !valid {
                    self.err("type", format!("invalid date {y:04}-{m:02}-{d:02}"), span);
                    return error_expr(span);
                }
                mk(K::Lit(Lit::Date(value::days_from_civil(*y, *m as u32, *d as u32))), Type::Date, span)
            }
            "must" | "may" | "must_not" => {
                let names: &[&str] = match name {
                    "must" => &["who", "action", "by", "else_"],
                    "may" => &["who", "action", "by"],
                    _ => &["who", "action", "else_"],
                };
                let bound = self.bind_args(args, names, name, true);
                self.missing_args(&bound, names, 2, name, span);
                let who = self.arg_infer(b, bound[0], span);
                let action = self.arg_check(b, bound[1], &Type::Text, span);
                let opt_date = Type::Optional(Box::new(Type::Date));
                let (op, xs) = match name {
                    "must" | "may" => {
                        let by = match bound[2] {
                            Some(e) => self.check(b, e, &opt_date),
                            None => mk(K::NoneLit, opt_date, span),
                        };
                        if name == "may" {
                            return builtin(Builtin::May, vec![who, action, by], Type::Norm);
                        }
                        let else_ = self.else_arg(b, bound[3], span);
                        (Builtin::Must, vec![who, action, by, else_])
                    }
                    _ => {
                        let else_ = self.else_arg(b, bound[2], span);
                        (Builtin::MustNot, vec![who, action, mk(K::NoneLit, opt_date, span), else_])
                    }
                };
                builtin(op, xs, Type::Norm)
            }
            "fulfill" | "breach" | "excuse" => {
                let names = ["norm"];
                let bound = self.bind_args(args, &names, name, true);
                self.missing_args(&bound, &names, 1, name, span);
                let n = self.arg_check(b, bound[0], &Type::Norm, span);
                let op = match name {
                    "fulfill" => Builtin::Fulfill,
                    "breach" => Builtin::Breach,
                    _ => Builtin::Excuse,
                };
                builtin(op, vec![n], Type::Norm)
            }
            "is_pending" | "is_fulfilled" | "is_breached" | "is_excused" => {
                let names = ["norm"];
                let bound = self.bind_args(args, &names, name, true);
                self.missing_args(&bound, &names, 1, name, span);
                let n = self.arg_check(b, bound[0], &Type::Norm, span);
                let op = match name {
                    "is_pending" => Builtin::IsPending,
                    "is_fulfilled" => Builtin::IsFulfilled,
                    "is_breached" => Builtin::IsBreached,
                    _ => Builtin::IsExcused,
                };
                builtin(op, vec![n], Type::Bool)
            }
            "is_overdue" => {
                let names = ["norm", "on"];
                let bound = self.bind_args(args, &names, name, true);
                self.missing_args(&bound, &names, 2, name, span);
                let n = self.arg_check(b, bound[0], &Type::Norm, span);
                let on = self.arg_check(b, bound[1], &Type::Date, span);
                builtin(Builtin::IsOverdue, vec![n, on], Type::Bool)
            }
            "replace" => self.replace(b, args, span),
            "fails" => self.fails(b, args, span),
            "sorted" => self.sorted(b, args, span),
            "next" => self.next_expr(b, args, None, span),
            "reduce" => self.reduce(b, args, None, span),
            "zip" => {
                self.err("type", "`zip` can only be used in a `for` generator or comprehension: `for x, y in zip(xs, ys)`", span);
                for a in args {
                    self.infer(b, &a.value);
                }
                error_expr(span)
            }
            "enumerate" => {
                self.err("type", "`enumerate` can only be used in a `for` generator or comprehension: `for i, x in enumerate(xs)`", span);
                for a in args {
                    self.infer(b, &a.value);
                }
                error_expr(span)
            }
            _ => {
                self.err("name", format!("unknown function `{name}`"), span);
                error_expr(span)
            }
        }
    }

    /// `fails(expr)` or `fails(expr, "kind")`: only valid inside a `test` block.
    fn fails(&mut self, b: &mut Body, args: &'a [ast::Arg], span: Span) -> ir::Expr {
        if b.ctx != Ctx::Test {
            self.err("type", "`fails` can only be used inside a `test` block", span);
            for a in args {
                self.infer(b, &a.value);
            }
            return error_expr(span);
        }
        if args.is_empty() || args.len() > 2 || args.iter().any(|a| a.name.is_some()) {
            self.err("type", "`fails` takes an expression and an optional error kind: `fails(expr)` or `fails(expr, \"conflict\")`", span);
            for a in args {
                self.infer(b, &a.value);
            }
            return error_expr(span);
        }
        let expr = self.infer(b, &args[0].value);
        let kind = if let Some(k) = args.get(1) {
            let ke = self.check(b, &k.value, &Type::Text);
            if has_error(&ke.ty) {
                None
            } else if let Some(value::Value::Text(code)) = self.comptime(&ke) {
                if !crate::eval::ERROR_CODES.contains(&code.as_str()) {
                    let valid = crate::eval::ERROR_CODES.iter().map(|c| format!("{c:?}")).collect::<Vec<_>>().join(", ");
                    self.err("type", format!("unknown error kind {code:?}; expected one of: {valid}"), k.value.span);
                    return error_expr(span);
                }
                Some(code)
            } else {
                None
            }
        } else {
            None
        };
        mk(K::Fails { expr: Box::new(expr), kind }, Type::Bool, span)
    }

    /// `replace(x, field=value, ...)`: a copy of the record `x` with some fields changed.
    fn replace(&mut self, b: &mut Body, args: &'a [ast::Arg], span: Span) -> ir::Expr {
        let Some((first, rest)) = args.split_first().filter(|(first, _)| first.name.is_none()) else {
            self.err("type", "`replace` takes a record first: `replace(x, field=value)`", span);
            return error_expr(span);
        };
        let base = self.infer(b, &first.value);
        let r = match &base.ty {
            Type::Record(r) => *r,
            other => {
                if *other != Type::Error {
                    let msg = format!("`replace` copies a record, not `{}`", self.ty_name(other));
                    self.err("type", msg, base.span);
                }
                for a in rest {
                    self.infer(b, &a.value);
                }
                return error_expr(span);
            }
        };
        let info_fields = self.p.record(r).fields.clone();
        let rec_name = self.p.record(r).name.clone();
        let mut fields: Vec<(u32, ir::Expr)> = vec![];
        for a in rest {
            let Some(key) = &a.name else {
                self.err("type", "the fields to change must be named: `replace(x, field=value)`", a.value.span);
                self.infer(b, &a.value);
                continue;
            };
            let Some(i) = info_fields.iter().position(|(n, _)| *n == key.name) else {
                let names: Vec<&str> = info_fields.iter().map(|(n, _)| n.as_str()).collect();
                let d = Diagnostic::error("name", format!("`{rec_name}` has no field `{}`", key.name), key.span).with_note(format!("fields: {}", names.join(", ")));
                self.diags.push(d);
                self.infer(b, &a.value);
                continue;
            };
            if fields.iter().any(|(j, _)| *j as usize == i) {
                self.err("type", format!("field `{}` is given twice", key.name), key.span);
            }
            let value = self.check(b, &a.value, &info_fields[i].1);
            fields.push((i as u32, value));
        }
        mk(K::Replace { base: Box::new(base), fields }, Type::Record(r), span)
    }

    /// `else_=` of `must`/`must_not`: always an optional in the IR.
    fn else_arg(&mut self, b: &mut Body, arg: Option<&'a ast::Expr>, span: Span) -> ir::Expr {
        let Some(e) = arg else {
            return mk(K::NoneLit, Type::Optional(Box::new(Type::Unit)), span);
        };
        let x = self.infer(b, e);
        match &x.ty {
            Type::Optional(_) | Type::Error => x,
            t => {
                let want = Type::Optional(Box::new(t.clone()));
                some(x, &want)
            }
        }
    }

    fn iter_elem_ty(&mut self, iter: &ir::Expr, what: &str) -> Type {
        match &iter.ty {
            Type::List(t) => (**t).clone(),
            // Like Python, a dict iterates over its keys.
            Type::Dict(k, _) => (**k).clone(),
            Type::Error => Type::Error,
            other => {
                let msg = format!("{what} needs a list or a dict, found `{}`", self.ty_name(other));
                self.err("type", msg, iter.span);
                Type::Error
            }
        }
    }

    fn is_unshadowed_builtin(&self, b: &Body, name: &str) -> bool {
        b.lookup(name).is_none() && !self.scope[b.module].contains_key(name)
    }

    /// Lower the `vars in iter` clause of a generator/comprehension inside an already-pushed scope.
    fn lower_iter(&mut self, b: &mut Body, vars: &'a [ast::Ident], iter: &'a ast::Expr) -> ir::Iter {
        if let A::Call { func, args } = &iter.kind
            && let A::Name(id) = &func.kind
            && self.is_unshadowed_builtin(b, &id.name)
        {
            if id.name == "zip" {
                if args.len() < 2 || args.iter().any(|a| a.name.is_some()) {
                    self.err("type", "`zip` takes two or more lists or dicts", iter.span);
                }
                let mut iters = Vec::with_capacity(args.len());
                let mut elem_tys = Vec::with_capacity(args.len());
                for a in args {
                    let it = self.infer(b, &a.value);
                    let ty = self.iter_elem_ty(&it, "`zip`");
                    iters.push(it);
                    elem_tys.push(ty);
                }
                if vars.len() != args.len() {
                    self.err("type", format!("`zip` produces {} values, but `for` has {} variable{}", args.len(), vars.len(), plural(vars.len())), iter.span);
                }
                let mut bound_vars = Vec::with_capacity(vars.len());
                for (i, var) in vars.iter().enumerate() {
                    let ty = elem_tys.get(i).cloned().unwrap_or(Type::Error);
                    self.check_unbound(b, var);
                    bound_vars.push(b.bind(&var.name, ty, var.span));
                }
                // Pad if vars < iters so IR invariants hold on errors.
                while bound_vars.len() < iters.len() {
                    bound_vars.push(b.bind("_", Type::Error, iter.span));
                }
                while iters.len() < bound_vars.len() {
                    iters.push(error_expr(iter.span));
                }
                return ir::Iter::Zip { vars: bound_vars, iters };
            }
            if id.name == "enumerate" {
                let bound = self.bind_args(args, &["iterable", "start"], "enumerate", true);
                self.missing_args(&bound, &["iterable", "start"], 1, "enumerate", iter.span);
                let it = self.arg_infer(b, bound[0], iter.span);
                let elem_ty = self.iter_elem_ty(&it, "`enumerate`");
                let start = match bound[1] {
                    Some(e) => self.check(b, e, &Type::Int),
                    None => mk(K::Lit(Lit::Int(0.into())), Type::Int, iter.span),
                };
                if vars.len() != 2 {
                    self.err("type", "`enumerate` produces `(index, item)`; write `for i, x in enumerate(...)`", iter.span);
                }
                let index = if let Some(v0) = vars.first() {
                    self.check_unbound(b, v0);
                    b.bind(&v0.name, Type::Int, v0.span)
                } else {
                    b.bind("_", Type::Int, iter.span)
                };
                let var = if let Some(v1) = vars.get(1) {
                    self.check_unbound(b, v1);
                    b.bind(&v1.name, elem_ty, v1.span)
                } else {
                    b.bind("_", elem_ty, iter.span)
                };
                return ir::Iter::Enumerate { index, var, iter: Box::new(it), start: Box::new(start) };
            }
        }
        let it = self.infer(b, iter);
        let elem_ty = self.iter_elem_ty(&it, "`for`");
        if vars.len() != 1 {
            self.err("type", "multiple loop variables require `zip(...)` or `enumerate(...)`", vars[1].span);
        }
        self.check_unbound(b, &vars[0]);
        let v = b.bind(&vars[0].name, elem_ty, vars[0].span);
        ir::Iter::Single { var: v, iter: Box::new(it) }
    }

    /// Lower a 1-parameter `lambda x: key_expr` for `sorted`, `min`, `max`.
    fn lower_key_lambda(&mut self, b: &mut Body, key_arg: &'a ast::Expr, elem_ty: &Type, what: &str) -> (LocalId, ir::Expr) {
        let A::Lambda { params, body } = &key_arg.kind else {
            self.err("type", format!("`key=` of `{what}` must be a lambda, like `key=lambda x: x.date`"), key_arg.span);
            self.infer(b, key_arg);
            let v = b.bind("_", elem_ty.clone(), key_arg.span);
            return (v, error_expr(key_arg.span));
        };
        if params.len() != 1 {
            self.err("type", format!("`key=` of `{what}` takes one parameter, like `lambda x: x.date`"), key_arg.span);
            let v = b.bind("_", elem_ty.clone(), key_arg.span);
            return (v, error_expr(key_arg.span));
        }
        b.scopes.push(HashMap::new());
        self.check_unbound(b, &params[0]);
        let v = b.bind(&params[0].name, elem_ty.clone(), params[0].span);
        let k = self.infer(b, body);
        b.scopes.pop();
        if !has_error(&k.ty) && !is_orderable(&k.ty) {
            let msg = format!("`{what}` key must be numeric or `Date`, found `{}`", self.ty_name(&k.ty));
            self.err("type", msg, k.span);
            return (v, error_expr(k.span));
        }
        (v, k)
    }

    /// `min(xs[, key=lambda x: e])` / `max(xs[, key=lambda x: e])`.
    fn arg_extreme(&mut self, b: &mut Body, is_max: bool, args: &'a [ast::Arg], span: Span) -> ir::Expr {
        let name = if is_max { "max" } else { "min" };
        let mut iter_arg: Option<&'a ast::Expr> = None;
        let mut key_arg: Option<&'a ast::Expr> = None;
        for a in args {
            match &a.name {
                None => {
                    if iter_arg.is_none() {
                        iter_arg = Some(&a.value);
                    } else {
                        self.err("type", format!("`{name}(xs, key=...)` takes one list/dict before `key=`"), a.value.span);
                    }
                }
                Some(n) if n.name == "key" => {
                    if key_arg.is_some() {
                        self.err("type", "`key` is given twice", n.span);
                    }
                    key_arg = Some(&a.value);
                }
                Some(n) => self.err("type", format!("`{name}` has no keyword argument `{}`", n.name), n.span),
            }
        }
        let Some(iter_ast) = iter_arg else {
            self.err("type", format!("`{name}` needs a list or dict before `key=`"), span);
            return error_expr(span);
        };
        let iter = self.infer(b, iter_ast);
        if has_error(&iter.ty) {
            return error_expr(span);
        }
        if key_arg.is_none() && !matches!(iter.ty, Type::List(_) | Type::Dict(..)) {
            self.err("type", format!("`{name}` takes two or more values, a list/dict, or a generator: `{name}(x.amount for x in xs)`"), span);
            return error_expr(span);
        }
        let elem_ty = self.iter_elem_ty(&iter, &format!("`{name}`"));
        if has_error(&elem_ty) {
            return error_expr(span);
        }
        let (var, key) = match key_arg {
            Some(ka) => self.lower_key_lambda(b, ka, &elem_ty, name),
            None => {
                if !is_orderable(&elem_ty) {
                    let msg = format!("`{name}` needs numeric or `Date` items (or pass `key=lambda x: ...`), found `{}`", self.ty_name(&elem_ty));
                    self.err("type", msg, iter.span);
                    return error_expr(span);
                }
                let v = b.bind("_", elem_ty.clone(), iter.span);
                let k = mk(K::Local(v), elem_ty.clone(), iter.span);
                (v, k)
            }
        };
        mk(K::ArgExtreme { is_max, var, iter: Box::new(iter), key: Box::new(key) }, elem_ty, span)
    }

    /// `sorted(xs[, key=lambda x: e][, reverse=bool])`.
    fn sorted(&mut self, b: &mut Body, args: &'a [ast::Arg], span: Span) -> ir::Expr {
        let mut iter_arg: Option<&'a ast::Expr> = None;
        let mut key_arg: Option<&'a ast::Expr> = None;
        let mut rev_arg: Option<&'a ast::Expr> = None;
        for a in args {
            match &a.name {
                None => {
                    if iter_arg.is_none() {
                        iter_arg = Some(&a.value);
                    } else {
                        self.err("type", "`sorted` takes one positional argument; pass `key=` or `reverse=` by name", a.value.span);
                    }
                }
                Some(n) if n.name == "key" => {
                    if key_arg.is_some() {
                        self.err("type", "`key` is given twice", n.span);
                    }
                    key_arg = Some(&a.value);
                }
                Some(n) if n.name == "reverse" => {
                    if rev_arg.is_some() {
                        self.err("type", "`reverse` is given twice", n.span);
                    }
                    rev_arg = Some(&a.value);
                }
                Some(n) => self.err("type", format!("`sorted` has no keyword argument `{}`", n.name), n.span),
            }
        }
        let Some(iter_ast) = iter_arg else {
            self.err("type", "`sorted` needs a list or dict", span);
            return error_expr(span);
        };
        let iter = self.infer(b, iter_ast);
        let elem_ty = self.iter_elem_ty(&iter, "`sorted`");
        let reverse = match rev_arg {
            Some(r) => self.check(b, r, &Type::Bool),
            None => mk(K::Lit(Lit::Bool(false)), Type::Bool, span),
        };
        if has_error(&elem_ty) {
            return error_expr(span);
        }
        let (var, key) = match key_arg {
            Some(ka) => self.lower_key_lambda(b, ka, &elem_ty, "sorted"),
            None => {
                if !is_orderable(&elem_ty) {
                    let msg = format!("`sorted` needs numeric or `Date` items (or pass `key=lambda x: ...`), found `{}`", self.ty_name(&elem_ty));
                    self.err("type", msg, iter.span);
                    return error_expr(span);
                }
                let v = b.bind("_", elem_ty.clone(), iter.span);
                let k = mk(K::Local(v), elem_ty.clone(), iter.span);
                (v, k)
            }
        };
        mk(
            K::Sorted { var, iter: Box::new(iter), key: Box::new(key), reverse: Box::new(reverse) },
            Type::List(Box::new(elem_ty)),
            span,
        )
    }

    /// `next((elem for ... if cond)[, default])`.
    fn next_expr(&mut self, b: &mut Body, args: &'a [ast::Arg], want: Option<&Type>, span: Span) -> ir::Expr {
        if args.is_empty() || args.len() > 2 || args.iter().any(|a| a.name.is_some()) {
            self.err("type", "`next` takes a generator and an optional default: `next((x for x in xs if c), default)`", span);
            return error_expr(span);
        }
        let A::Generator { elem, vars, iter, cond } = &args[0].value.kind else {
            self.err("type", "the first argument of `next` must be a generator: `next((x for x in xs if c), default)`", args[0].value.span);
            return error_expr(span);
        };
        b.scopes.push(HashMap::new());
        let iter = self.lower_iter(b, vars, iter);
        let cond = cond.as_ref().map(|c| Box::new(self.check(b, c, &Type::Bool)));
        let mark = b.narrow.len();
        if let Some(c) = &cond {
            b.narrow.extend(facts(c, b.row.as_ref()).0);
        }
        let elem = match want {
            Some(w) if !matches!(w, Type::Error) && args.len() == 1 => self.check(b, elem, w),
            _ => self.infer(b, elem),
        };
        b.narrow.truncate(mark);
        b.scopes.pop();
        let (elem, default, ty) = match args.get(1) {
            None => {
                let ty = elem.ty.clone();
                (elem, None, ty)
            }
            Some(def_arg) => {
                if matches!(def_arg.value.kind, A::None) {
                    let ty = optional_of(&elem.ty);
                    let elem = self.coerce(elem, &ty);
                    let def = mk(K::NoneLit, ty.clone(), def_arg.value.span);
                    (elem, Some(Box::new(def)), ty)
                } else if self.is_contextual(b, &def_arg.value)
                    || matches!(&def_arg.value.kind, A::List(xs) if xs.is_empty())
                    || matches!(&def_arg.value.kind, A::Dict(ps) if ps.is_empty())
                {
                    let target = want.filter(|w| !has_error(w)).unwrap_or(&elem.ty);
                    let def = self.check(b, &def_arg.value, target);
                    let elem = self.coerce(elem, &def.ty);
                    let ty = def.ty.clone();
                    (elem, Some(Box::new(def)), ty)
                } else {
                    let def = self.infer(b, &def_arg.value);
                    match join(&elem.ty, &def.ty) {
                        Some(ty) => {
                            let elem = self.coerce(elem, &ty);
                            let def = self.coerce(def, &ty);
                            (elem, Some(Box::new(def)), ty)
                        }
                        None => {
                            let d = Diagnostic::error("type", "the generator and default of `next` have different types", span)
                                .with_label(elem.span, format!("`{}`", self.ty_name(&elem.ty)))
                                .with_label(def.span, format!("`{}`", self.ty_name(&def.ty)));
                            self.diags.push(d);
                            return error_expr(span);
                        }
                    }
                }
            }
        };
        let res = mk(K::Next { iter, cond, elem: Box::new(elem), default }, ty, span);
        match want {
            Some(w) => self.coerce(res, w),
            None => res,
        }
    }

    /// `reduce(lambda acc, x: body, xs, initial)`.
    fn reduce(&mut self, b: &mut Body, args: &'a [ast::Arg], want: Option<&Type>, span: Span) -> ir::Expr {
        if args.len() != 3 || args.iter().any(|a| a.name.is_some()) {
            self.err("type", "`reduce` takes three arguments: `reduce(lambda acc, x: expr, xs, initial)`", span);
            return error_expr(span);
        }
        let A::Lambda { params, body } = &args[0].value.kind else {
            self.err("type", "the first argument of `reduce` must be a two-parameter lambda: `lambda acc, x: expr`", args[0].value.span);
            self.infer(b, &args[0].value);
            self.infer(b, &args[1].value);
            self.infer(b, &args[2].value);
            return error_expr(span);
        };
        if params.len() != 2 {
            self.err("type", "`reduce` lambda must take two parameters: `lambda acc, x: expr`", args[0].value.span);
            return error_expr(span);
        }
        let iter = self.infer(b, &args[1].value);
        let elem_ty = self.iter_elem_ty(&iter, "`reduce`");
        let init = match want {
            Some(w) if !has_error(w) => self.check(b, &args[2].value, w),
            _ => self.infer(b, &args[2].value),
        };
        let acc_ty = init.ty.clone();
        b.scopes.push(HashMap::new());
        self.check_unbound(b, &params[0]);
        let acc = b.bind(&params[0].name, acc_ty.clone(), params[0].span);
        if params[1].name == params[0].name {
            self.err("name", format!("parameter `{}` is defined twice", params[1].name), params[1].span);
        } else {
            self.check_unbound(b, &params[1]);
        }
        let var = b.bind(&params[1].name, elem_ty, params[1].span);
        let body = self.check(b, body, &acc_ty);
        b.scopes.pop();
        mk(K::Reduce { acc, var, iter: Box::new(iter), init: Box::new(init), body: Box::new(body) }, acc_ty, span)
    }

    fn aggregate(&mut self, b: &mut Body, agg: Agg, g: &'a ast::Expr, span: Span) -> ir::Expr {
        let A::Generator { elem, vars, iter, cond } = &g.kind else {
            return error_expr(span);
        };
        if b.ctx == Ctx::Const && agg != Agg::Collect {
            self.err("type", "constants cannot use aggregates", span);
            return error_expr(span);
        }
        b.scopes.push(HashMap::new());
        let iter = self.lower_iter(b, vars, iter);
        let cond = cond.as_ref().map(|c| Box::new(self.check(b, c, &Type::Bool)));
        let mark = b.narrow.len();
        if let Some(c) = &cond {
            b.narrow.extend(facts(c, b.row.as_ref()).0);
        }
        let (elem, ty) = match agg {
            Agg::Collect => {
                let x = self.infer(b, elem);
                let ty = Type::List(Box::new(x.ty.clone()));
                (x, ty)
            }
            Agg::Any | Agg::All => (self.check(b, elem, &Type::Bool), Type::Bool),
            Agg::Count => (self.infer(b, elem), Type::Int),
            Agg::Sum | Agg::Min | Agg::Max => {
                let x = self.infer(b, elem);
                let date_extreme = x.ty == Type::Date && agg != Agg::Sum;
                let ty = if is_numeric(&x.ty) || has_error(&x.ty) || date_extreme {
                    x.ty.clone()
                } else {
                    let msg = format!("this aggregate needs numbers, money or percents, found `{}`", self.ty_name(&x.ty));
                    self.err("type", msg, x.span);
                    Type::Error
                };
                (x, ty)
            }
        };
        b.narrow.truncate(mark);
        b.scopes.pop();
        mk(K::Aggregate { agg, iter, cond, elem: Box::new(elem) }, ty, span)
    }
}

// ------------------------------------------------------------------ helpers

/// Largest exponent of `**`.
const MAX_POW: u32 = 1000;

/// The path of a local or a field of one (through narrowed optionals), if `e` is one. The row
/// of a rule loop is substituted by its literal (or a table index) spanned at the row: it is a root.
fn path_of(e: &ir::Expr, row: Option<&(LocalId, ir::Expr)>) -> Option<Path> {
    if let Some((l, item)) = row
        && e.span == item.span
        && e.ty == item.ty
        && matches!(e.kind, K::Record { .. } | K::Index { .. })
    {
        return Some((*l, vec![]));
    }
    match &e.kind {
        K::Local(l) => Some((*l, vec![])),
        K::Field { base, index } => {
            let (l, mut fields) = path_of(base, row)?;
            fields.push(*index);
            Some((l, fields))
        }
        K::Builtin { op: Builtin::NormBy, args } if args.len() == 1 => {
            let (l, mut fields) = path_of(&args[0], row)?;
            fields.push(u32::MAX);
            Some((l, fields))
        }
        K::Unwrap(x) => path_of(x, row),
        _ => None,
    }
}

/// Optional paths known to be non-`None` when `cond` is true, and when it is false.
fn facts(cond: &ir::Expr, row: Option<&(LocalId, ir::Expr)>) -> (Vec<Path>, Vec<Path>) {
    let both = |a: Vec<Path>, b: Vec<Path>| a.into_iter().filter(|p| b.contains(p)).collect::<Vec<_>>();
    let either = |mut a: Vec<Path>, b: Vec<Path>| {
        a.extend(b);
        a
    };
    match &cond.kind {
        K::Binary { op: op @ (BinOp::Eq | BinOp::Ne), lhs, rhs } => {
            let path = match (&lhs.kind, &rhs.kind) {
                (_, K::NoneLit) => path_of(lhs, row),
                (K::NoneLit, _) => path_of(rhs, row),
                _ => None,
            };
            match (path, op) {
                (Some(p), BinOp::Ne) => (vec![p], vec![]),
                (Some(p), _) => (vec![], vec![p]),
                (None, _) => (vec![], vec![]),
            }
        }
        K::Binary { op: BinOp::And, lhs, rhs } => {
            let ((lt, lf), (rt, rf)) = (facts(lhs, row), facts(rhs, row));
            (either(lt, rt), both(lf, rf))
        }
        K::Binary { op: BinOp::Or, lhs, rhs } => {
            let ((lt, lf), (rt, rf)) = (facts(lhs, row), facts(rhs, row));
            (both(lt, rt), either(lf, rf))
        }
        K::Unary { op: ir::UnOp::Not, expr } => {
            let (t, f) = facts(expr, row);
            (f, t)
        }
        _ => (vec![], vec![]),
    }
}

/// A key that is a literal or an enum variant, comparable at build time.
fn literal_key(e: &ir::Expr) -> Option<String> {
    match &e.kind {
        K::Lit(l) => Some(format!("{l:?}")),
        K::Variant { enum_id, index } => Some(format!("{enum_id:?}.{index}")),
        K::Some(x) | K::IntToNum(x) => literal_key(x),
        _ => None,
    }
}

fn qualify(path: &str, name: &str) -> String {
    if path.is_empty() { name.to_string() } else { format!("{path}.{name}") }
}

fn join_idents(ids: &[ast::Ident]) -> String {
    ids.iter().map(|i| i.name.as_str()).collect::<Vec<_>>().join(".")
}

fn idents_span(ids: &[ast::Ident], fallback: Span) -> Span {
    match (ids.first(), ids.last()) {
        (Some(a), Some(b)) => a.span.to(b.span),
        _ => fallback,
    }
}

fn is_rule(s: &ast::Stmt) -> bool {
    matches!(s, ast::Stmt::Rule(_) | ast::Stmt::RuleLoop { .. })
}

/// Bake table data into rules so each field read need not copy the whole table.
/// For values without literal syntax (e.g. Norm), retain the constant index instead.
fn row_literal(p: &ir::Program, row: value::Value, ty: &Type, span: Span) -> Option<ir::Expr> {
    use value::Value::*;
    let kind = match (row, ty) {
        (Bool(x), _) => K::Lit(Lit::Bool(x)),
        (Int(x), _) => K::Lit(Lit::Int(x)),
        (Num(x), _) => K::Lit(Lit::Num(x)),
        (Text(x), _) => K::Lit(Lit::Text(x)),
        (Date(x), _) => K::Lit(Lit::Date(x)),
        (Enum(enum_id, index), _) => K::Variant { enum_id, index },
        (Record(record, xs), _) => {
            let fields = xs.into_iter().zip(&p.record(record).fields).map(|(x, (_, t))| row_literal(p, x, t, span)).collect::<Option<_>>()?;
            K::Record { record, fields }
        }
        (List(xs), Type::List(t)) => K::List(xs.into_iter().map(|x| row_literal(p, x, t, span)).collect::<Option<_>>()?),
        (Opt(None), _) => K::NoneLit,
        (Opt(Some(x)), Type::Optional(t)) => K::Some(Box::new(row_literal(p, *x, t, span)?)),
        _ => return None,
    };
    Some(mk(kind, ty.clone(), span))
}

/// First line of a statement, for diagnostics (multi-line spans render poorly).
fn head(s: &ast::Stmt) -> Span {
    match s {
        ast::Stmt::If { branches, span, .. } => branches.first().map_or(*span, |(c, _)| c.span),
        ast::Stmt::Match { scrutinee, .. } => scrutinee.span,
        ast::Stmt::Rule(r) => r.cite.span,
        ast::Stmt::RuleLoop { iter, span, .. } => Span { end: iter.span.end, ..*span },
        other => other.span(),
    }
}

fn pattern_span(p: &ast::Pattern) -> Span {
    match p {
        ast::Pattern::Int(_, span) => *span,
        ast::Pattern::Wildcard(span) | ast::Pattern::None(span) => *span,
        ast::Pattern::Name(id) => id.span,
        ast::Pattern::Path(ids) => idents_span(ids, Span::default()),
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// `a.b.c` as its names, when the expression is only names and attributes.
fn flatten(e: &ast::Expr) -> Option<Vec<&ast::Ident>> {
    match &e.kind {
        A::Name(id) => Some(vec![id]),
        A::Attr { base, attr } => {
            let mut parts = flatten(base)?;
            parts.push(attr);
            Some(parts)
        }
        _ => None,
    }
}

fn mk(kind: K, ty: Type, span: Span) -> ir::Expr {
    ir::Expr { kind, ty, span }
}

/// Placeholder after an error. Its `Type::Error` silences follow-up errors.
fn error_expr(span: Span) -> ir::Expr {
    mk(K::Lit(Lit::Bool(false)), Type::Error, span)
}

fn some(x: ir::Expr, want: &Type) -> ir::Expr {
    if has_error(&x.ty) {
        return x;
    }
    let span = x.span;
    match x.kind {
        // A narrowed optional is already the optional.
        K::Unwrap(inner) if inner.ty == *want => *inner,
        kind => mk(K::Some(Box::new(ir::Expr { kind, ty: x.ty, span })), want.clone(), span),
    }
}

/// `since <= today() < until and cond`: a rule of a dated amendment applies only in its window.
fn in_window(w: &ir::Window, cond: Option<ir::Expr>, span: Span) -> Option<ir::Expr> {
    let today = || mk(K::Builtin { op: Builtin::Today, args: vec![] }, Type::Date, span);
    let date = |d: i64| mk(K::Lit(Lit::Date(d)), Type::Date, span);
    let and = |l: ir::Expr, r: ir::Expr| mk(K::Binary { op: BinOp::And, lhs: Box::new(l), rhs: Box::new(r) }, Type::Bool, span);
    let mut parts = Vec::new();
    if let Some(s) = w.since {
        parts.push(mk(K::Binary { op: BinOp::Ge, lhs: Box::new(today()), rhs: Box::new(date(s)) }, Type::Bool, span));
    }
    if let Some(u) = w.until {
        parts.push(mk(K::Binary { op: BinOp::Lt, lhs: Box::new(today()), rhs: Box::new(date(u)) }, Type::Bool, span));
    }
    parts.extend(cond);
    parts.into_iter().reduce(and)
}

fn round_op(name: &str) -> Builtin {
    if name == "floor" { Builtin::Floor } else { Builtin::Ceil }
}

fn has_error(t: &Type) -> bool {
    match t {
        Type::Error => true,
        Type::Optional(x) | Type::List(x) => has_error(x),
        Type::Dict(k, v) => has_error(k) || has_error(v),
        _ => false,
    }
}

fn is_numeric(t: &Type) -> bool {
    matches!(t, Type::Int | Type::Number | Type::Money | Type::Percent)
}

fn is_orderable(t: &Type) -> bool {
    is_numeric(t) || *t == Type::Date
}

/// `Norm` or `Optional[Norm]`.
fn is_norm(t: &Type) -> bool {
    matches!(t, Type::Norm) || matches!(t, Type::Optional(x) if **x == Type::Norm)
}

fn is_dict_key(t: &Type) -> bool {
    matches!(t, Type::Int | Type::Number | Type::Money | Type::Percent | Type::Bool | Type::Text | Type::Date | Type::Enum(_))
}

fn equatable(t: &Type) -> bool {
    match t {
        Type::Record(_) | Type::List(_) | Type::Dict(..) | Type::Norm | Type::Unit => false,
        Type::Optional(x) => equatable(x),
        _ => true,
    }
}

fn optional_of(t: &Type) -> Type {
    match t {
        Type::Optional(_) | Type::Error => t.clone(),
        _ => Type::Optional(Box::new(t.clone())),
    }
}

/// The type both `a` and `b` convert to, if any.
fn join(a: &Type, b: &Type) -> Option<Type> {
    if a == b {
        return Some(a.clone());
    }
    if has_error(a) || has_error(b) {
        return Some(Type::Error);
    }
    match (a, b) {
        (Type::Int, Type::Number) | (Type::Number, Type::Int) => Some(Type::Number),
        (Type::Optional(x), y) | (y, Type::Optional(x)) if !matches!(y, Type::Optional(_)) => {
            // Only join when `y` can convert into `x`, since `Optional[Int]` does not convert to `Optional[Number]`.
            if **x == *y || (**x == Type::Number && *y == Type::Int) {
                Some(Type::Optional(x.clone()))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Implicit conversions: `Int` to `Number`, `T` to `Optional[T]`, and element-wise for list literals.
fn can_convert(e: &ir::Expr, to: &Type) -> bool {
    if e.ty == *to || has_error(&e.ty) || has_error(to) {
        return true;
    }
    match (&e.ty, to) {
        (Type::Int, Type::Number) => true,
        (t, Type::Optional(inner)) if !matches!(t, Type::Optional(_)) => can_convert(e, inner),
        (Type::List(_), Type::List(inner)) => match &e.kind {
            K::List(items) => items.iter().all(|i| can_convert(i, inner)),
            _ => false,
        },
        _ => false,
    }
}

/// Apply a conversion `can_convert` allowed.
fn convert(e: ir::Expr, to: &Type) -> ir::Expr {
    if e.ty == *to || has_error(&e.ty) || has_error(to) {
        return e;
    }
    match (&e.ty, to) {
        (Type::Int, Type::Number) => promote(e),
        (_, Type::Optional(inner)) => {
            let x = convert(e, inner);
            some(x, to)
        }
        (Type::List(_), Type::List(inner)) => match e.kind {
            K::List(items) => mk(K::List(items.into_iter().map(|i| convert(i, inner)).collect()), to.clone(), e.span),
            kind => ir::Expr { kind, ..e },
        },
        _ => e,
    }
}

/// `Int` to `Number`; literals are converted in place.
fn promote(e: ir::Expr) -> ir::Expr {
    if e.ty != Type::Int {
        return e;
    }
    let span = e.span;
    match e.kind {
        K::Lit(Lit::Int(n)) => mk(K::Lit(Lit::Num(BigRational::from_integer(n))), Type::Number, span),
        kind => mk(K::IntToNum(Box::new(ir::Expr { kind, ty: Type::Int, span })), Type::Number, span),
    }
}

/// Visit every expression of `block` and their subexpressions.
fn each_expr(block: &ir::Block, f: &mut impl FnMut(&ir::Expr)) {
    for s in block {
        match s {
            ir::Stmt::Let { value: e, .. } | ir::Stmt::Return(e) => each_sub(e, f),
            ir::Stmt::Assert { cond, message, .. } | ir::Stmt::Assume { cond, message, .. } => {
                each_sub(cond, f);
                if let Some(m) = message {
                    each_sub(m, f);
                }
            }
            ir::Stmt::If { cond, then, else_ } => {
                each_sub(cond, f);
                each_expr(then, f);
                each_expr(else_, f);
            }
            ir::Stmt::Match { scrutinee, arms, .. } => {
                each_sub(scrutinee, f);
                arms.iter().for_each(|a| each_expr(&a.body, f));
            }
            ir::Stmt::Rules(g) => {
                for r in &g.rules {
                    if let Some(c) = &r.cond {
                        each_sub(c, f);
                    }
                    each_expr(&r.body, f);
                }
            }
        }
    }
}

/// Visit `e` and its subexpressions.
fn each_sub(e: &ir::Expr, f: &mut impl FnMut(&ir::Expr)) {
    f(e);
    match &e.kind {
        K::Local(_) | K::Lit(_) | K::NoneLit | K::Const(_) | K::Variant { .. } | K::Prior => {}
        K::Some(x) | K::IntToNum(x) | K::Unary { expr: x, .. } | K::Field { base: x, .. } | K::Unwrap(x) | K::Fails { expr: x, .. } => each_sub(x, f),
        K::Call { args, .. } | K::Builtin { args, .. } | K::List(args) | K::Record { fields: args, .. } => args.iter().for_each(|a| each_sub(a, f)),
        K::Replace { base, fields } => {
            each_sub(base, f);
            fields.iter().for_each(|(_, v)| each_sub(v, f));
        }
        K::Dict(pairs) => pairs.iter().for_each(|(k, v)| {
            each_sub(k, f);
            each_sub(v, f);
        }),
        K::Binary { lhs, rhs, .. } | K::Index { base: lhs, index: rhs } => {
            each_sub(lhs, f);
            each_sub(rhs, f);
        }
        K::If { cond, then, else_ } => {
            each_sub(cond, f);
            each_sub(then, f);
            each_sub(else_, f);
        }
        K::Aggregate { iter, cond, elem, .. } => {
            each_iter(iter, f);
            if let Some(c) = cond {
                each_sub(c, f);
            }
            each_sub(elem, f);
        }
        K::Next { iter, cond, elem, default } => {
            each_iter(iter, f);
            if let Some(c) = cond {
                each_sub(c, f);
            }
            each_sub(elem, f);
            if let Some(d) = default {
                each_sub(d, f);
            }
        }
        K::ArgExtreme { iter, key, .. } => {
            each_sub(iter, f);
            each_sub(key, f);
        }
        K::Sorted { iter, key, reverse, .. } => {
            each_sub(iter, f);
            each_sub(key, f);
            each_sub(reverse, f);
        }
        K::Reduce { iter, init, body, .. } => {
            each_sub(iter, f);
            each_sub(init, f);
            each_sub(body, f);
        }
    }
}

fn each_iter(iter: &ir::Iter, f: &mut impl FnMut(&ir::Expr)) {
    match iter {
        ir::Iter::Single { iter, .. } => each_sub(iter, f),
        ir::Iter::Zip { iters, .. } => iters.iter().for_each(|x| each_sub(x, f)),
        ir::Iter::Enumerate { iter, start, .. } => {
            each_sub(iter, f);
            each_sub(start, f);
        }
    }
}

fn remap_block(block: &mut ir::Block, map: &[LocalId]) {
    for s in block {
        match s {
            ir::Stmt::Let { local, value } => {
                *local = map[local.0 as usize];
                remap_expr(value, map);
            }
            ir::Stmt::Return(e) => remap_expr(e, map),
            ir::Stmt::If { cond, then, else_ } => {
                remap_expr(cond, map);
                remap_block(then, map);
                remap_block(else_, map);
            }
            ir::Stmt::Match { scrutinee, arms, .. } => {
                remap_expr(scrutinee, map);
                for arm in arms {
                    if let [ir::Pat::Some(l)] = arm.patterns.as_mut_slice() {
                        *l = map[l.0 as usize];
                    }
                    remap_block(&mut arm.body, map);
                }
            }
            ir::Stmt::Rules(g) => {
                for r in &mut g.rules {
                    if let Some(c) = &mut r.cond {
                        remap_expr(c, map);
                    }
                    remap_block(&mut r.body, map);
                }
            }
            ir::Stmt::Assert { cond, message, .. } | ir::Stmt::Assume { cond, message, .. } => {
                remap_expr(cond, map);
                if let Some(m) = message {
                    remap_expr(m, map);
                }
            }
        }
    }
}

fn remap_expr(e: &mut ir::Expr, map: &[LocalId]) {
    match &mut e.kind {
        K::Local(l) => *l = map[l.0 as usize],
        K::Lit(_) | K::NoneLit | K::Const(_) | K::Variant { .. } | K::Prior => {}
        K::Some(x) | K::IntToNum(x) | K::Unary { expr: x, .. } | K::Field { base: x, .. } | K::Unwrap(x) | K::Fails { expr: x, .. } => remap_expr(x, map),
        K::Replace { base, fields } => {
            remap_expr(base, map);
            fields.iter_mut().for_each(|(_, v)| remap_expr(v, map));
        }
        K::Dict(pairs) => pairs.iter_mut().for_each(|(k, v)| {
            remap_expr(k, map);
            remap_expr(v, map);
        }),
        K::Call { args, .. } | K::Builtin { args, .. } | K::List(args) | K::Record { fields: args, .. } => {
            args.iter_mut().for_each(|a| remap_expr(a, map))
        }
        K::Binary { lhs, rhs, .. } | K::Index { base: lhs, index: rhs } => {
            remap_expr(lhs, map);
            remap_expr(rhs, map);
        }
        K::If { cond, then, else_ } => {
            remap_expr(cond, map);
            remap_expr(then, map);
            remap_expr(else_, map);
        }
        K::Aggregate { iter, cond, elem, .. } => {
            remap_iter(iter, map);
            if let Some(c) = cond {
                remap_expr(c, map);
            }
            remap_expr(elem, map);
        }
        K::Next { iter, cond, elem, default } => {
            remap_iter(iter, map);
            if let Some(c) = cond {
                remap_expr(c, map);
            }
            remap_expr(elem, map);
            if let Some(d) = default {
                remap_expr(d, map);
            }
        }
        K::ArgExtreme { var, iter, key, .. } => {
            *var = map[var.0 as usize];
            remap_expr(iter, map);
            remap_expr(key, map);
        }
        K::Sorted { var, iter, key, reverse } => {
            *var = map[var.0 as usize];
            remap_expr(iter, map);
            remap_expr(key, map);
            remap_expr(reverse, map);
        }
        K::Reduce { acc, var, iter, init, body } => {
            *acc = map[acc.0 as usize];
            *var = map[var.0 as usize];
            remap_expr(iter, map);
            remap_expr(init, map);
            remap_expr(body, map);
        }
    }
}

fn remap_iter(iter: &mut ir::Iter, map: &[LocalId]) {
    match iter {
        ir::Iter::Single { var, iter } => {
            *var = map[var.0 as usize];
            remap_expr(iter, map);
        }
        ir::Iter::Zip { vars, iters } => {
            for v in vars {
                *v = map[v.0 as usize];
            }
            for it in iters {
                remap_expr(it, map);
            }
        }
        ir::Iter::Enumerate { index, var, iter, start } => {
            *index = map[index.0 as usize];
            *var = map[var.0 as usize];
            remap_expr(iter, map);
            remap_expr(start, map);
        }
    }
}

// ---------------------------------------------------------------------- dump

pub fn type_name(p: &ir::Program, t: &Type) -> String {
    match t {
        Type::Bool => "Bool".into(),
        Type::Int => "Int".into(),
        Type::Number => "Number".into(),
        Type::Money => "Money".into(),
        Type::Percent => "Percent".into(),
        Type::Text => "Text".into(),
        Type::Date => "Date".into(),
        Type::Norm => "Norm".into(),
        Type::Unit => "Unit".into(),
        Type::Error => "?".into(),
        Type::Enum(e) => p.enum_(*e).name.clone(),
        Type::Record(r) => p.record(*r).name.clone(),
        Type::Optional(x) => format!("Optional[{}]", type_name(p, x)),
        Type::List(x) => format!("list[{}]", type_name(p, x)),
        Type::Dict(k, v) => format!("dict[{}, {}]", type_name(p, k), type_name(p, v)),
    }
}

/// Readable dump of the typed IR, without spans. Used by snapshot tests.
pub fn dump(p: &ir::Program) -> String {
    let mut out = String::new();
    for e in &p.enums {
        writeln!(out, "enum {}: {}", e.qualified, e.variants.join(", ")).ok();
    }
    for r in &p.records {
        let fields: Vec<String> = r.fields.iter().map(|(n, t)| format!("{n}: {}", type_name(p, t))).collect();
        writeln!(out, "record {}({})", r.qualified, fields.join(", ")).ok();
        for inv in &r.invariants {
            let d = Dump { p, f: None, locals: &inv.locals };
            match &inv.message {
                Some(m) => writeln!(out, "  assume {}, {}", d.expr(&inv.cond), d.expr(m)).ok(),
                None => writeln!(out, "  assume {}", d.expr(&inv.cond)).ok(),
            };
        }
    }
    for c in &p.consts {
        writeln!(out, "const {}: {} = {}", c.qualified, type_name(p, &c.ty), Dump { p, f: None, locals: &[] }.expr(&c.value)).ok();
    }
    for f in &p.funcs {
        let params: Vec<String> = f.params.iter().map(|l| f.local(*l)).map(|l| format!("{}: {}", l.name, type_name(p, &l.ty))).collect();
        let mut flags = if f.is_check {
            " @check".to_string()
        } else if let Some(inv) = &f.invariant {
            match inv.depth {
                Some(d) => format!(" @invariant(init={}, step={}, depth={d})", p.func(inv.init).qualified, p.func(inv.step).qualified),
                None => format!(" @invariant(init={}, step={})", p.func(inv.init).qualified, p.func(inv.step).qualified),
            }
        } else if f.is_amendment {
            " @amends (rules merged into the target)".to_string()
        } else if p.explores.contains(&f.id) {
            " @explore".to_string()
        } else {
            String::new()
        };
        if f.in_force.dated() {
            write!(flags, " @in_force({})", f.in_force.describe()).ok();
        }
        for r in &f.in_force.repealed_by {
            write!(flags, " repealed by {}", p.func(*r).qualified).ok();
        }
        writeln!(out, "def {}({}) -> {}{flags}", f.qualified, params.join(", "), type_name(p, &f.ret)).ok();
        Dump { p, f: Some(f), locals: &f.locals }.block(&mut out, &f.body, 1);
    }
    for t in &p.tests {
        let at = t.at.map_or(String::new(), |d| format!(" at {}", value::format_date(d)));
        writeln!(out, "test {}.{}{at}", t.module, format_args!("{:?}", t.name)).ok();
        Dump { p, f: None, locals: &t.locals }.block(&mut out, &t.body, 1);
    }
    out
}

/// `AddMonths` -> `add_months`
fn snake_case(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_uppercase() && i > 0 {
            out.push('_');
        }
        out.extend(c.to_lowercase());
    }
    out
}

struct Dump<'p> {
    p: &'p ir::Program,
    f: Option<&'p ir::Func>,
    locals: &'p [ir::Local],
}

impl Dump<'_> {
    fn block(&self, out: &mut String, block: &ir::Block, depth: usize) {
        let pad = "  ".repeat(depth);
        for s in block {
            match s {
                ir::Stmt::Let { local, value } => {
                    let l = self.local(*local);
                    writeln!(out, "{pad}{}: {} = {}", l.0, type_name(self.p, &l.1), self.expr(value)).ok();
                }
                ir::Stmt::Return(e) => {
                    writeln!(out, "{pad}return {}", self.expr(e)).ok();
                }
                ir::Stmt::If { cond, then, else_ } => {
                    writeln!(out, "{pad}if {}:", self.expr(cond)).ok();
                    self.block(out, then, depth + 1);
                    if !else_.is_empty() {
                        writeln!(out, "{pad}else:").ok();
                        self.block(out, else_, depth + 1);
                    }
                }
                ir::Stmt::Match { scrutinee, arms, .. } => {
                    writeln!(out, "{pad}match {}:", self.expr(scrutinee)).ok();
                    for arm in arms {
                        let pat = arm.patterns.iter().map(|p| match p {
                            ir::Pat::Int(n) => n.to_string(),
                            ir::Pat::Variant(e, i) => {
                                let info = self.p.enum_(*e);
                                format!("{}.{}", info.name, info.variants[*i as usize])
                            }
                            ir::Pat::None => "None".into(),
                            ir::Pat::Some(l) => format!("some({})", self.local(*l).0),
                            ir::Pat::Wildcard => "_".into(),
                        }).collect::<Vec<_>>().join(" | ");
                        writeln!(out, "{pad}  case {pat}:").ok();
                        self.block(out, &arm.body, depth + 2);
                    }
                }
                ir::Stmt::Rules(g) => {
                    writeln!(out, "{pad}rules:").ok();
                    for r in &g.rules {
                        let mut head = format!("{pad}  rule {:?}", r.cite);
                        if let Some(c) = &r.cond {
                            write!(head, " if {}", self.expr(c)).ok();
                        }
                        if r.is_else {
                            head.push_str(" else");
                        }
                        if !r.beats.is_empty() {
                            write!(head, " beats {:?}", r.beats).ok();
                        }
                        if self.f.is_some_and(|f| f.qualified != r.origin) {
                            write!(head, " from {}", r.origin).ok();
                        }
                        writeln!(out, "{head}:").ok();
                        if let Some(q) = &r.quote {
                            writeln!(out, "{pad}    {q:?}").ok();
                        }
                        self.block(out, &r.body, depth + 2);
                    }
                }
                ir::Stmt::Assert { cond, message: Some(m), .. } => {
                    writeln!(out, "{pad}assert {}, {}", self.expr(cond), self.expr(m)).ok();
                }
                ir::Stmt::Assert { cond, message: None, .. } => {
                    writeln!(out, "{pad}assert {}", self.expr(cond)).ok();
                }
                ir::Stmt::Assume { cond, message: Some(m), .. } => {
                    writeln!(out, "{pad}assume {}, {}", self.expr(cond), self.expr(m)).ok();
                }
                ir::Stmt::Assume { cond, message: None, .. } => {
                    writeln!(out, "{pad}assume {}", self.expr(cond)).ok();
                }
            }
        }
    }

    fn local(&self, l: LocalId) -> (String, Type) {
        match self.locals.get(l.0 as usize) {
            Some(local) => (local.name.clone(), local.ty.clone()),
            None => (format!("local{}", l.0), Type::Error),
        }
    }

    fn list(&self, xs: &[ir::Expr]) -> String {
        xs.iter().map(|x| self.expr(x)).collect::<Vec<_>>().join(", ")
    }

    fn expr(&self, e: &ir::Expr) -> String {
        match &e.kind {
            K::Lit(Lit::Bool(v)) => if *v { "True" } else { "False" }.into(),
            K::Lit(Lit::Int(n)) => n.to_string(),
            K::Lit(Lit::Num(r)) => match e.ty {
                Type::Money if r < &BigRational::from_integer(0.into()) => format!("-${}", value::format_rational(&-r)),
                Type::Money => format!("${}", value::format_rational(r)),
                Type::Percent => format!("{}%", value::format_rational(&(r * BigRational::from_integer(100.into())))),
                _ => value::format_rational(r),
            },
            K::Lit(Lit::Text(s)) => format!("{s:?}"),
            K::Lit(Lit::Date(d)) => value::format_date(*d),
            K::NoneLit => format!("None:{}", type_name(self.p, &e.ty)),
            K::Some(x) => format!("some({})", self.expr(x)),
            K::IntToNum(x) => format!("num({})", self.expr(x)),
            K::Local(l) => self.local(*l).0,
            K::Const(c) => self.p.const_(*c).name.clone(),
            K::Field { base, index } => {
                let name = match &base.ty {
                    Type::Record(r) => self.p.record(*r).fields[*index as usize].0.clone(),
                    _ => format!("#{index}"),
                };
                format!("{}.{name}", self.expr(base))
            }
            K::Call { func, args } => format!("{}({})", self.p.func(*func).name, self.list(args)),
            K::Builtin { op, args } => format!("{}({})", snake_case(&format!("{op:?}")), self.list(args)),
            K::Unary { op: ir::UnOp::Neg, expr } => format!("-{}", self.expr(expr)),
            K::Unary { op: ir::UnOp::Not, expr } => format!("not {}", self.expr(expr)),
            K::Binary { op, lhs, rhs } => {
                let sym = match op {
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
                };
                format!("({} {sym} {})", self.expr(lhs), self.expr(rhs))
            }
            K::If { cond, then, else_ } => format!("({} if {} else {})", self.expr(then), self.expr(cond), self.expr(else_)),
            K::Variant { enum_id, index } => {
                let info = self.p.enum_(*enum_id);
                format!("{}.{}", info.name, info.variants[*index as usize])
            }
            K::Record { record, fields } => {
                let info = self.p.record(*record);
                let fields: Vec<String> = info.fields.iter().zip(fields).map(|((n, _), v)| format!("{n}={}", self.expr(v))).collect();
                format!("{}({})", info.name, fields.join(", "))
            }
            K::Replace { base, fields } => {
                let names = match &base.ty {
                    Type::Record(r) => self.p.record(*r).fields.iter().map(|(n, _)| n.clone()).collect(),
                    _ => vec![],
                };
                let changed: Vec<String> = fields
                    .iter()
                    .map(|(i, v)| format!("{}={}", names.get(*i as usize).cloned().unwrap_or_else(|| format!("#{i}")), self.expr(v)))
                    .collect();
                format!("replace({}{})", self.expr(base), changed.iter().map(|c| format!(", {c}")).collect::<String>())
            }
            K::Unwrap(x) => format!("{}!", self.expr(x)),
            K::List(items) => format!("[{}]", self.list(items)),
            K::Dict(pairs) => {
                let pairs: Vec<String> = pairs.iter().map(|(k, v)| format!("{}: {}", self.expr(k), self.expr(v))).collect();
                format!("{{{}}}", pairs.join(", "))
            }
            K::Index { base, index } => format!("{}[{}]", self.expr(base), self.expr(index)),
            K::Fails { expr, kind: Some(k) } => format!("fails({}, {k:?})", self.expr(expr)),
            K::Fails { expr, kind: None } => format!("fails({})", self.expr(expr)),
            K::Prior => "prior".into(),
            K::Aggregate { agg, iter, cond, elem } => {
                let cond = cond.as_ref().map(|c| format!(" if {}", self.expr(c))).unwrap_or_default();
                let agg = format!("{agg:?}").to_lowercase();
                format!("{agg}({} for {}{cond})", self.expr(elem), self.iter(iter))
            }
            K::Next { iter, cond, elem, default } => {
                let cond = cond.as_ref().map(|c| format!(" if {}", self.expr(c))).unwrap_or_default();
                match default {
                    Some(d) => format!("next(({} for {}{cond}), {})", self.expr(elem), self.iter(iter), self.expr(d)),
                    None => format!("next({} for {}{cond})", self.expr(elem), self.iter(iter)),
                }
            }
            K::ArgExtreme { is_max, var, iter, key } => {
                let name = if *is_max { "max" } else { "min" };
                format!("{name}({}, key=lambda {}: {})", self.expr(iter), self.local(*var).0, self.expr(key))
            }
            K::Sorted { var, iter, key, reverse } => {
                format!("sorted({}, key=lambda {}: {}, reverse={})", self.expr(iter), self.local(*var).0, self.expr(key), self.expr(reverse))
            }
            K::Reduce { acc, var, iter, init, body } => {
                format!("reduce(lambda {}, {}: {}, {}, {})", self.local(*acc).0, self.local(*var).0, self.expr(body), self.expr(iter), self.expr(init))
            }
        }
    }

    fn iter(&self, iter: &ir::Iter) -> String {
        match iter {
            ir::Iter::Single { var, iter } => format!("{} in {}", self.local(*var).0, self.expr(iter)),
            ir::Iter::Zip { vars, iters } => {
                let vs: Vec<String> = vars.iter().map(|v| self.local(*v).0).collect();
                format!("{} in zip({})", vs.join(", "), self.list(iters))
            }
            ir::Iter::Enumerate { index, var, iter, start } => {
                format!("{}, {} in enumerate({}, {})", self.local(*index).0, self.local(*var).0, self.expr(iter), self.expr(start))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::dump;
    use crate::compile_sources;

    /// Compile and dump the IR; panics with the rendered diagnostics on errors.
    fn ir(files: &[(&str, &str)]) -> String {
        let c = compile_sources(files);
        assert!(c.diagnostics.is_empty(), "{}", c.sources.render(&c.diagnostics));
        dump(&c.program)
    }

    /// Rendered diagnostics of a program that must have errors.
    fn errors(files: &[(&str, &str)]) -> String {
        let c = compile_sources(files);
        assert!(c.has_errors(), "expected errors, got:\n{}", dump(&c.program));
        c.sources.render(&c.diagnostics)
    }

    #[test]
    fn spec_example_art77() {
        let src = r#""""Art. 77 TUIR: Determinazione dell'imposta."""

class Company:
    net_income: Money
    financial_intermediary: Bool

def ires_rate(c: Company) -> Percent:
    rule "77.1":
        "con l'aliquota del 24 per cento"
        return 24%
    rule "L. 208/2015, 1.65" if c.financial_intermediary, beats "77.1":
        return 27.5%

def ires(c: Company) -> Money:
    return ires_rate(c) * c.net_income

@check
def rate_is_bounded(c: Company):
    assert ires_rate(c) <= 30%
"#;
        insta::assert_snapshot!(ir(&[("tuir.art77", src)]), @r#"
        record tuir.art77.Company(net_income: Money, financial_intermediary: Bool)
        def tuir.art77.ires_rate(c: Company) -> Percent
          rules:
            rule "77.1":
              "con l'aliquota del 24 per cento"
              return 24%
            rule "L. 208/2015, 1.65" if c.financial_intermediary beats [0]:
              return 27.5%
        def tuir.art77.ires(c: Company) -> Money
          return (ires_rate(c) * c.net_income)
        def tuir.art77.rate_is_bounded(c: Company) -> Unit @check
          assert (ires_rate(c) <= 30%)
        "#);
    }

    #[test]
    fn conversions_units_and_chains() {
        let src = r#"
class Filing(Enum):
    JOINT
    SINGLE

class Person:
    filing: Filing
    income: Money
    kids: Int
    spouse: Optional[Text]
    born: Date

LIMIT = $10_000
RATE: Number = 2

def f(p: Person, y: Int) -> Number:
    a = p.income * 3
    b = p.income / $2
    c = 2026 < y <= 2030
    d = p.filing == JOINT
    e = p.spouse == None
    g = p.spouse == "Ann"
    h = p.born + 30
    i = date(2025, 4, 15) - p.born
    j = date(y, 1, 1)
    k = p.income * 3.5%
    m = 1 / 3
    q = p.income * p.kids
    share = 96% * 2.5
    later = add_months(p.born, 1)
    return y + RATE * 1.5 if c else m

def shadow(year: Int, d: Date) -> Int:
    assume year > 1900
    return year + 1

@check
def adults_pay(p: Person):
    assume p.kids >= 0 and not (p.filing == SINGLE)
    assert f(p, 2027) >= 0
"#;
        insta::assert_snapshot!(ir(&[("law", src)]), @r#"
        enum law.Filing: JOINT, SINGLE
        record law.Person(filing: Filing, income: Money, kids: Int, spouse: Optional[Text], born: Date)
        const law.LIMIT: Money = $10000
        const law.RATE: Number = 2
        def law.f(p: Person, y: Int) -> Number
          a: Money = (p.income * 3)
          b: Number = (p.income / $2)
          c: Bool = ((2026 < y) and (y <= 2030))
          d: Bool = (p.filing == Filing.JOINT)
          e: Bool = (p.spouse == None:Optional[Text])
          g: Bool = (p.spouse == some("Ann"))
          h: Date = (p.born + 30)
          i: Int = (2025-04-15 - p.born)
          j: Date = date(y, 1, 1)
          k: Money = (p.income * 3.5%)
          m: Number = (1 / 3)
          q: Money = (p.income * num(p.kids))
          share: Number = (96% * 2.5)
          later: Date = add_months(p.born, 1)
          return ((num(y) + (RATE * 1.5)) if c else m)
        def law.shadow(year: Int, d: Date) -> Int
          assume (year > 1900)
          return (year + 1)
        def law.adults_pay(p: Person) -> Unit @check
          assume ((p.kids >= 0) and not (p.filing == Filing.SINGLE))
          assert (f(p, 2027) >= 0)
        "#);
    }

    #[test]
    fn match_optional_enum_and_if() {
        let src = r#"
class Filing(Enum):
    JOINT
    SINGLE

class Loss:
    amount: Money

def g(f: Filing, l: Optional[Loss], n: Int) -> Money:
    match l:
        case None:
            return $0
        case loss:
            pass
    match f:
        case Filing.JOINT:
            x = $1
        case SINGLE:
            x = $2
    if n > 1:
        return $1
    elif n > 0:
        return $2
    else:
        return min($1, $3)

def opt(n: Int) -> Optional[Number]:
    if n > 0:
        return n
    return None if n < 0 else 1.5
"#;
        insta::assert_snapshot!(ir(&[("law", src)]), @"
        enum law.Filing: JOINT, SINGLE
        record law.Loss(amount: Money)
        def law.g(f: Filing, l: Optional[Loss], n: Int) -> Money
          match l:
            case None:
              return $0
            case some(loss):
          match f:
            case Filing.JOINT:
              x: Money = $1
            case Filing.SINGLE:
              x: Money = $2
          if (n > 1):
            return $1
          else:
            if (n > 0):
              return $2
            else:
              return min($1, $3)
        def law.opt(n: Int) -> Optional[Number]
          if (n > 0):
            return some(num(n))
          return (None:Optional[Number] if (n < 0) else some(1.5))
        ");
    }

    #[test]
    fn builtins_aggregates_norms_records() {
        let src = r#"
class Loss:
    amount: Money
    year: Int

class Party:
    name: Text

def total(ls: list[Loss], rev: dict[Int, Money], p: Party) -> Money:
    s = sum(l.amount for l in ls if l.year > 2020)
    n = count(l for l in ls)
    big = any(l.amount > $5 for l in ls)
    lo = min(l.amount for l in ls)
    r = round(s * 10%, 2)
    fl = floor(1.5)
    xs = [1, 2.5]
    first = ls[0]
    k = rev[2024]
    rg = range(0, len(ls))
    duty = must(p, "pay", by=date(2025, 6, 30), else_=$100)
    perm = may(p, "appeal")
    ban = must_not(who=p, action="sell")
    made = Loss(year=2024, amount=$3)
    return max(s, k, abs(-$1))
"#;
        insta::assert_snapshot!(ir(&[("law", src)]), @r#"
        record law.Loss(amount: Money, year: Int)
        record law.Party(name: Text)
        def law.total(ls: list[Loss], rev: dict[Int, Money], p: Party) -> Money
          s: Money = sum(l.amount for l in ls if (l.year > 2020))
          n: Int = count(l for l in ls)
          big: Bool = any((l.amount > $5) for l in ls)
          lo: Money = min(l.amount for l in ls)
          r: Money = round((s * 10%), 2)
          fl: Int = floor(1.5)
          xs: list[Number] = [1, 2.5]
          first: Loss = ls[0]
          k: Money = rev[2024]
          rg: list[Int] = range(0, len(ls))
          duty: Norm = must(p, "pay", some(2025-06-30), some($100))
          perm: Norm = may(p, "appeal", None:Optional[Date])
          ban: Norm = must_not(p, "sell", None:Optional[Date], None:Optional[Unit])
          made: Loss = Loss(amount=$3, year=2024)
          return max(s, k, abs(-$1))
        "#);
    }

    #[test]
    fn imports_and_amendments() {
        let base = r#"
class Case:
    filed: Date
    debt: Money

def debt_limit(case: Case) -> Money:
    limit = $2_725_625
    rule "(1)(A)":
        return limit
    rule "(1)(B)" if case.debt > limit:
        return $0
"#;
        let cares = r#"
from usc.s1182 import Case, debt_limit

@amends(debt_limit)
def cares_limit(c: Case) -> Money:
    rule "Pub. L. 116-136" if c.filed >= date(2020, 3, 27), beats "(1)(A)":
        extra = $7_500_000
        return extra

@amends(usc.s1182.debt_limit)
def later(c: Case) -> Money:
    rule "later" else:
        return c.debt

def use(c: Case) -> Money:
    return debt_limit(c)
"#;
        insta::assert_snapshot!(ir(&[("cares", cares), ("usc.s1182", base)]), @r#"
        record usc.s1182.Case(filed: Date, debt: Money)
        def usc.s1182.debt_limit(case: Case) -> Money
          limit: Money = $2725625
          rules:
            rule "(1)(A)":
              return limit
            rule "(1)(B)" if (case.debt > limit):
              return $0
            rule "Pub. L. 116-136" if (case.filed >= 2020-03-27) beats [0] from cares.cares_limit:
              extra: Money = $7500000
              return extra
            rule "later" else from cares.later:
              return case.debt
        def cares.cares_limit(c: Case) -> Money @amends (rules merged into the target)
        def cares.later(c: Case) -> Money @amends (rules merged into the target)
        def cares.use(c: Case) -> Money
          return debt_limit(c)
        "#);
    }

    #[test]
    fn unit_errors() {
        let src = r#"
def f(a: Money, b: Percent, t: Text) -> Money:
    x = a * a
    y = a + b
    z = t < "b"
    w = x + 1
    return 5
"#;
        insta::assert_snapshot!(errors(&[("law", src)]), @r#"
        [type] Error: cannot multiply `Money` and `Money`
           ╭─[ law.stone:3:9 ]
           │
         3 │     x = a * a
           │         ┬───┬  
           │         ╰────── `Money`
           │             │  
           │             ╰── `Money`
           │ 
           │ Note: see the unit table in docs/spec.md, section 3
        ───╯
        [type] Error: cannot add `Money` and `Percent`
           ╭─[ law.stone:4:9 ]
           │
         4 │     y = a + b
           │         ┬───┬  
           │         ╰────── `Money`
           │             │  
           │             ╰── `Percent`
           │ 
           │ Note: see the unit table in docs/spec.md, section 3
        ───╯
        [type] Error: `<` compares numbers, money, percents and dates, not `Text`
           ╭─[ law.stone:5:9 ]
           │
         5 │     z = t < "b"
        ───╯
        [type] Error: expected `Money`, found `Int`
           ╭─[ law.stone:7:12 ]
           │
         7 │     return 5
           │ 
           │ Note: write money with a currency sign, like `$100`
        ───╯
        "#);
    }

    #[test]
    fn name_errors() {
        let src = r#"
from other import Missing

class Filing(Enum):
    JOINT
    SINGLE

class Status(Enum):
    JOINT
    OTHER

class Filing:
    a: Int

def f(n: Int) -> Int:
    n = 2
    y = JOINT
    z = Filing.TRIPLE
    return unknown + n
"#;
        insta::assert_snapshot!(errors(&[("law", src), ("other", "X = 1\n")]), @"
        [name] Error: `Filing` is defined twice in this module
            ╭─[ law.stone:12:7 ]
            │
         12 │ class Filing:
            │
            ├─[ law.stone:12:7 ]
            │
          4 │ class Filing(Enum):
            │       ───┬──  
            │          ╰──── first defined here
        ────╯
        [name] Error: module `other` has no `Missing`
           ╭─[ law.stone:2:19 ]
           │
         2 │ from other import Missing
        ───╯
        [name] Error: `n` is already bound; a name is bound once per function
            ╭─[ law.stone:16:5 ]
            │
         16 │     n = 2
            │
            ├─[ law.stone:16:5 ]
            │
         15 │ def f(n: Int) -> Int:
            │       ┬  
            │       ╰── first bound here
        ────╯
        [name] Error: `JOINT` is a variant of several enums
            ╭─[ law.stone:17:9 ]
            │
         17 │     y = JOINT
            │ 
            │ Note: write one of `Filing.JOINT`, `Status.JOINT`
        ────╯
        [name] Error: `Filing` has no variant `TRIPLE`
            ╭─[ law.stone:18:16 ]
            │
         18 │     z = Filing.TRIPLE
            │ 
            │ Note: variants: JOINT, SINGLE
        ────╯
        [name] Error: unknown name `unknown`
            ╭─[ law.stone:19:12 ]
            │
         19 │     return unknown + n
        ────╯
        ");
    }

    #[test]
    fn match_and_return_errors() {
        let src = r#"
class Filing(Enum):
    JOINT
    SINGLE
    WIDOW

def f(x: Filing, o: Optional[Int]) -> Int:
    match x:
        case JOINT:
            return 1
        case JOINT:
            return 2
    match o:
        case None:
            return 0
    if True:
        return 1

def g(n: Int) -> Int:
    assume n > 0
    x = n
    assume x > 1
    return year(n)

@check
def c(n: Int):
    return n
"#;
        insta::assert_snapshot!(errors(&[("law", src)]), @"
        [match] Error: unreachable case: earlier cases already cover it
            ╭─[ law.stone:11:14 ]
            │
         11 │         case JOINT:
        ────╯
        [match] Error: `match` does not cover `Filing.SINGLE`, `Filing.WIDOW`
           ╭─[ law.stone:8:11 ]
           │
         8 │     match x:
           │ 
           │ Note: add the missing cases or `case _:`
        ───╯
        [match] Error: `match` does not cover a value (`case x:`)
            ╭─[ law.stone:13:11 ]
            │
         13 │     match o:
            │ 
            │ Note: add the missing cases or `case _:`
        ────╯
        [return] Error: `f` does not return a value on every path
           ╭─[ law.stone:7:5 ]
           │
         7 │ def f(x: Filing, o: Optional[Int]) -> Int:
        ───╯
        [syntax] Error: a precondition `assume` must come at the start of the function
            ╭─[ law.stone:22:5 ]
            │
         22 │     assume x > 1
        ────╯
        [type] Error: `year` does not take `Int`
            ╭─[ law.stone:23:17 ]
            │
         23 │     return year(n)
        ────╯
        [return] Error: `@check` functions do not return a value
            ╭─[ law.stone:27:5 ]
            │
         27 │     return n
        ────╯
        ");
    }

    #[test]
    fn rule_errors() {
        let src = r#"
def f(n: Int) -> Int:
    rule "a" if n > 0, beats "zz":
        return 1
    rule "b" else:
        return 2
    rule "c" else:
        if n > 5:
            return 3
    return 4

def g(n: Int) -> Int:
    if n > 1:
        return 1
    rule "x":
        return 2
"#;
        insta::assert_snapshot!(errors(&[("law", src)]), @r#"
        [return] Error: rule "c" does not return a value on every path
           ╭─[ law.stone:7:10 ]
           │
         7 │     rule "c" else:
        ───╯
        [rule] Error: rules must be the last statements of a function; nothing may follow them
            ╭─[ law.stone:10:5 ]
            │
         10 │     return 4
        ────╯
        [rule] Error: only bindings (`x = ...`), `assert` and `pass` may come before the rules
            ╭─[ law.stone:13:8 ]
            │
         13 │     if n > 1:
        ────╯
        [rule] Error: no rule "zz" in this rule group
           ╭─[ law.stone:3:30 ]
           │
         3 │     rule "a" if n > 0, beats "zz":
           │ 
           │ Note: rules of `f`: "a", "b", "c"
        ───╯
        [rule] Error: a rule group has at most one `else` rule
           ╭─[ law.stone:7:10 ]
           │
         7 │     rule "c" else:
           │
           ├─[ law.stone:7:10 ]
           │
         5 │     rule "b" else:
           │          ─┬─  
           │           ╰─── first `else` rule
        ───╯
        "#);
    }

    #[test]
    fn amendment_errors() {
        let src = r#"
def base(n: Int) -> Int:
    rule "a":
        return 1

def plain(n: Int) -> Int:
    return n

@amends(base)
def wrong(n: Money) -> Int:
    rule "b":
        return 2

@amends(plain)
def no_group(n: Int) -> Int:
    rule "c":
        return 2

@amends(base)
def extra(n: Int) -> Int:
    x = 1
    rule "d":
        return x

def call_it(n: Int) -> Int:
    return extra(n)
"#;
        insta::assert_snapshot!(errors(&[("law", src)]), @"
        [amend] Error: `wrong` must have the same parameter types and return type as `base`
            ╭─[ law.stone:10:5 ]
            │
         10 │ def wrong(n: Money) -> Int:
            │
            ├─[ law.stone:10:5 ]
            │
          2 │ def base(n: Int) -> Int:
            │     ──┬─  
            │       ╰─── target: (Int) -> Int
        ────╯
        [amend] Error: an amendment may contain only rules
            ╭─[ law.stone:21:5 ]
            │
         21 │     x = 1
        ────╯
        [amend] Error: `extra` is an amendment and cannot be called; call the function it amends
            ╭─[ law.stone:26:12 ]
            │
         26 │     return extra(n)
        ────╯
        [amend] Error: `plain` has no rule group to amend
            ╭─[ law.stone:15:5 ]
            │
         15 │ def no_group(n: Int) -> Int:
            │
            ├─[ law.stone:15:5 ]
            │
          6 │ def plain(n: Int) -> Int:
            │     ──┬──  
            │       ╰──── target defined here
        ────╯
        ");
    }

    #[test]
    fn record_and_call_errors() {
        let src = r#"
class Node:
    next: Node
    value: Int

class Ok:
    next: Optional[Ok]
    kids: list[Ok]

A = B + 1
B = A + 1
C = helper(1)

def helper(n: Int) -> Int:
    return n

def f(o: Ok) -> Int:
    a = helper(1, 2)
    b = helper(m=1)
    c = Ok(next=None)
    d = o.next.kids
    e = date(2025, 2, 30)
    g = sum([1, 2])
    return a
"#;
        insta::assert_snapshot!(errors(&[("law", src)]), @"
        [type] Error: record `Node` contains itself
           ╭─[ law.stone:2:7 ]
           │
         2 │ class Node:
           │ 
           │ Note: use `Optional[Node]`, `list[Node]` or `dict[..., Node]` for the field
        ───╯
        [cycle] Error: constant `A` depends on itself
            ╭─[ law.stone:11:5 ]
            │
         11 │ B = A + 1
        ────╯
        [type] Error: a constant cannot call `helper`, which has parameters
            ╭─[ law.stone:12:5 ]
            │
         12 │ C = helper(1)
        ────╯
        [type] Error: `helper` takes 1 argument, got 2
            ╭─[ law.stone:18:19 ]
            │
         18 │     a = helper(1, 2)
        ────╯
        [name] Error: `helper` has no parameter `m`
            ╭─[ law.stone:19:16 ]
            │
         19 │     b = helper(m=1)
        ────╯
        [type] Error: `helper` is missing `n`
            ╭─[ law.stone:19:9 ]
            │
         19 │     b = helper(m=1)
        ────╯
        [type] Error: `Ok` is missing `kids`
            ╭─[ law.stone:20:9 ]
            │
         20 │     c = Ok(next=None)
        ────╯
        [type] Error: this value is `Optional[Ok]` and may be None; test `is not None` first or use `match`
            ╭─[ law.stone:21:9 ]
            │
         21 │     d = o.next.kids
        ────╯
        [type] Error: invalid date 2025-02-30
            ╭─[ law.stone:22:9 ]
            │
         22 │     e = date(2025, 2, 30)
        ────╯
        [type] Error: `sum` takes a generator, like `sum(x.amount for x in xs)`
            ╭─[ law.stone:23:9 ]
            │
         23 │     g = sum([1, 2])
        ────╯
        ");
    }

    #[test]
    fn loader_cycle_and_missing() {
        let a = "from b import x\nX = 1\n";
        let b = "from a import X\nfrom c.d import y\nx = 2\n";
        insta::assert_snapshot!(errors(&[("a", a), ("b", b)]), @"
        [import-cycle] Error: import cycle: a -> b -> a
           ╭─[ b.stone:1:6 ]
           │
         1 │ from a import X
        ───╯
        [name] Error: module `c.d` not found
           ╭─[ b.stone:2:6 ]
           │
         2 │ from c.d import y
           │ 
           │ Note: looked for `c/d.stone`
        ───╯
        ");
    }

    #[test]
    fn loader_dependency_order() {
        let mut sources = crate::diag::SourceMap::default();
        let files = [("top", "from mid import M\n"), ("mid", "from low import L\nM = L\n"), ("low", "L = 1\n")];
        let (modules, diags) = crate::loader::load_sources(&files, &mut sources);
        assert!(diags.is_empty());
        let order: Vec<&str> = modules.iter().map(|m| m.path.as_str()).collect();
        assert_eq!(order, ["low", "mid", "top"]);
    }

    #[test]
    fn loader_follows_imports_and_amendments_but_ignores_other_errors() {
        let root = std::env::temp_dir().join(format!("stone-loader-{}", std::process::id()));
        std::fs::create_dir_all(root.join("usc/t26")).unwrap();
        std::fs::write(root.join("usc/t26/s164.stone"), "CAP = $10_000\n").unwrap();
        std::fs::write(root.join("main.stone"), "from usc.t26.s164 import CAP\n\ndef cap() -> Money:\n    rule \"base\": return CAP\n").unwrap();
        std::fs::write(root.join("extra.stone"), "from main import cap\nfrom helper import greater\n\n@amends(cap)\ndef bump() -> Money:\n    rule \"amend\" if True, beats \"base\": return greater()\n").unwrap();
        std::fs::write(root.join("helper.stone"), "def greater() -> Money:\n    rule \"initial\": return $20_000\n").unwrap();
        std::fs::write(root.join("second.stone"), "@amends(helper.greater)\ndef raise_again() -> Money:\n    rule \"later\" if True, beats \"initial\": return $30_000\n").unwrap();
        std::fs::write(root.join("not_in_scope.stone"), "def unfinished(:\n").unwrap();
        std::fs::write(root.join("also_not_in_scope.stone"), "from main import no_such_function\n").unwrap();
        let c = crate::compile_files(&root, &[root.join("main.stone")]);
        let out = match c.program.find_func("main.cap").filter(|_| !c.has_errors()) {
            Some(id) => {
                let (v, trace) = crate::eval::call(&c.program, id, vec![]).unwrap();
                format!("{}\n{}", crate::value::to_json(&c.program, &crate::ir::Type::Money, &v), crate::eval::render_trace(&c.program, &trace))
            }
            None => c.sources.render(&c.diagnostics),
        };
        std::fs::remove_dir_all(&root).ok();
        insta::assert_snapshot!(out, @r#"
        "30000"
        main.cap() = 30000
          applicable: "base", "amend"
          by "amend"
          helper.greater() = 30000
            applicable: "initial", "later"
            by "later"
        "#);
    }
}
