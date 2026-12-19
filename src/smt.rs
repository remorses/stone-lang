//! Symbolic compiler from `ir` to SMT-LIB terms and a `z3` process runner, after Cedar SymCC
//! (docs/references.md 1.6). Same semantics as `eval.rs`, run over all inputs at once.
//!
//! ```text
//!  ir::Func ──compile()──▶ SymFunc { terms: hash-consed DAG, error sites, rule groups, approximations }
//!                              │  analysis.rs picks the guards to ask about
//!                              ▼
//!  Terms::script() ──SMT-LIB text──▶ run_script() (embedded) ──parse_answer()──▶ Answer::Sat(leaf values) | Unsat | Unknown
//!                              │
//!  Model::eval() evaluates any term on the leaf values: witnesses and a self-check of the model
//! ```
//!
//! Encoding: `Bool`; `Int`, `Date` (days) and enums (`0..n`) as SMT Int; `Number`, `Money`,
//! `Percent` as Real; `Text` as String. A record is a vector of values, an optional a flag plus a
//! value, a list a length plus its first `list_items` items, a dict input two uninterpreted
//! functions (`d.has`, `d[]`). Inputs are lazy: only what the law reads becomes SMT constants.
//!
//! Errors are not values (unlike Cedar's `Option`): `err` is the disjunction of every error guard
//! so far, and code only runs where `path ∧ ¬err ∧ ¬returned` holds. Each error site records its
//! guard, so analysis can ask "can this error happen?".
//!
//! Every approximation is an over-approximation (a fresh unconstrained value), so `unsat` is a
//! proof. Each one records the condition under which it was used (`Approx::reached`): a model in
//! which no approximation was reached is a real witness; otherwise analysis asks again with every
//! approximation excluded.

use crate::diag::Span;
use crate::ir::{Agg, BinOp, Builtin, ConstId, Expr, ExprKind, FuncId, Invariant, Iter, Lit, LocalId, Pat, Program, RecordId, RuleGroup, Stmt, Type, UnOp};
use crate::value;
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

// ---------------------------------------------------------------------------------------------
// Terms: a hash-consed DAG with smart constructors that fold constants (Cedar `factory.rs`)
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TermId(u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sort {
    Bool,
    Int,
    Real,
    Str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Op {
    Not,
    And,
    Or,
    Eq,
    Ite,
    Add,
    Sub,
    Neg,
    Mul,
    Div,
    IntDiv,
    Mod,
    Lt,
    Le,
    StrLt,
    StrLe,
    StrLen,
    StrConcat,
    ToReal,
    ToInt,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Node {
    Bool(bool),
    Int(BigInt),
    Real(BigRational),
    Str(String),
    Var(u32),
    Uf(u32, Vec<TermId>),
    App(Op, Vec<TermId>),
}

/// Most constant leaves of an `ite` a product is distributed over.
const MAX_DISTRIBUTED: usize = 16;

#[derive(Default)]
pub struct Terms {
    nodes: Vec<Node>,
    sorts: Vec<Sort>,
    index: HashMap<Node, TermId>,
    vars: Vec<(String, Sort)>,
    var_ids: HashMap<String, TermId>,
    funs: Vec<(String, Vec<Sort>, Sort)>,
    fun_ids: HashMap<String, u32>,
    /// Applications of each uninterpreted function, by function index.
    apps: Vec<Vec<TermId>>,
}

impl Terms {
    fn intern(&mut self, node: Node, sort: Sort) -> TermId {
        if let Some(&t) = self.index.get(&node) {
            return t;
        }
        let t = TermId(self.nodes.len() as u32);
        if let Node::Uf(f, _) = &node {
            self.apps[*f as usize].push(t);
        }
        self.nodes.push(node.clone());
        self.sorts.push(sort);
        self.index.insert(node, t);
        t
    }

    fn node(&self, t: TermId) -> &Node {
        &self.nodes[t.0 as usize]
    }

    pub fn sort(&self, t: TermId) -> Sort {
        self.sorts[t.0 as usize]
    }

    pub fn bool(&mut self, b: bool) -> TermId {
        self.intern(Node::Bool(b), Sort::Bool)
    }

    pub fn int(&mut self, n: impl Into<BigInt>) -> TermId {
        self.intern(Node::Int(n.into()), Sort::Int)
    }

    pub fn real(&mut self, r: BigRational) -> TermId {
        self.intern(Node::Real(r), Sort::Real)
    }

    pub(crate) fn num(&mut self, sort: Sort, r: BigRational) -> TermId {
        if sort == Sort::Int && r.is_integer() { self.int(r.to_integer()) } else { self.real(r) }
    }

    fn zero(&mut self, sort: Sort) -> TermId {
        match sort {
            Sort::Bool => self.bool(false),
            Sort::Int => self.int(0),
            Sort::Real => self.real(BigRational::zero()),
            Sort::Str => self.str(""),
        }
    }

    pub fn str(&mut self, s: &str) -> TermId {
        self.intern(Node::Str(s.to_string()), Sort::Str)
    }

    /// Get or create the constant `name`; the flag is true when it is new.
    pub fn var(&mut self, name: &str, sort: Sort) -> (TermId, bool) {
        if let Some(&t) = self.var_ids.get(name) {
            return (t, false);
        }
        let i = self.vars.len() as u32;
        self.vars.push((name.to_string(), sort));
        let t = self.intern(Node::Var(i), sort);
        self.var_ids.insert(name.to_string(), t);
        (t, true)
    }

    pub fn find_var(&self, name: &str) -> Option<TermId> {
        self.var_ids.get(name).copied()
    }

    /// Application of the uninterpreted function `name`; the flag is true when it is new.
    pub fn uf(&mut self, name: &str, args: Vec<TermId>, ret: Sort) -> (TermId, bool) {
        let f = match self.fun_ids.get(name) {
            Some(&f) => f,
            None => {
                let f = self.funs.len() as u32;
                let sorts = args.iter().map(|a| self.sort(*a)).collect();
                self.funs.push((name.to_string(), sorts, ret));
                self.apps.push(vec![]);
                self.fun_ids.insert(name.to_string(), f);
                f
            }
        };
        let node = Node::Uf(f, args);
        let new = !self.index.contains_key(&node);
        (self.intern(node, ret), new)
    }

    /// Applications of the function `name` with their arguments.
    fn apps_of(&self, name: &str) -> Vec<(TermId, Vec<TermId>)> {
        let Some(&f) = self.fun_ids.get(name) else { return vec![] };
        self.apps[f as usize]
            .iter()
            .filter_map(|&t| match self.node(t) {
                Node::Uf(_, args) => Some((t, args.clone())),
                _ => None,
            })
            .collect()
    }

    /// Every constant and function application: the values a model has to give.
    pub fn leaves(&self) -> Vec<TermId> {
        (0..self.nodes.len() as u32).map(TermId).filter(|&t| matches!(self.node(t), Node::Var(_) | Node::Uf(..))).collect()
    }

    /// Name of a constant, or of the function of an application.
    pub fn leaf_name(&self, t: TermId) -> Option<&str> {
        match self.node(t) {
            Node::Var(i) => Some(&self.vars[*i as usize].0),
            Node::Uf(f, _) => Some(&self.funs[*f as usize].0),
            _ => None,
        }
    }

    pub fn as_bool(&self, t: TermId) -> Option<bool> {
        match self.node(t) {
            Node::Bool(b) => Some(*b),
            _ => None,
        }
    }

    fn as_num(&self, t: TermId) -> Option<BigRational> {
        match self.node(t) {
            Node::Int(n) => Some(BigRational::from_integer(n.clone())),
            Node::Real(r) => Some(r.clone()),
            _ => None,
        }
    }

    fn app(&mut self, op: Op, args: Vec<TermId>, sort: Sort) -> TermId {
        self.intern(Node::App(op, args), sort)
    }

    pub fn not(&mut self, a: TermId) -> TermId {
        match self.node(a) {
            Node::Bool(b) => {
                let b = !*b;
                self.bool(b)
            }
            Node::App(Op::Not, xs) => xs[0],
            _ => self.app(Op::Not, vec![a], Sort::Bool),
        }
    }

    pub fn and(&mut self, xs: impl IntoIterator<Item = TermId>) -> TermId {
        self.junction(Op::And, xs)
    }

    pub fn or(&mut self, xs: impl IntoIterator<Item = TermId>) -> TermId {
        self.junction(Op::Or, xs)
    }

    /// Flatten small junctions. Keep long prefixes shared across successive guards.
    fn junction(&mut self, op: Op, xs: impl IntoIterator<Item = TermId>) -> TermId {
        let unit = op == Op::And;
        const FLATTEN_LIMIT: usize = 8;
        let mut out: Vec<TermId> = Vec::new();
        let mut seen = HashSet::new();
        for x in xs {
            let flat = match self.node(x) {
                Node::App(o, ys) if *o == op && ys.len() <= FLATTEN_LIMIT => ys.as_slice(),
                _ => std::slice::from_ref(&x),
            };
            for &y in flat {
                match self.as_bool(y) {
                    Some(b) if b == unit => continue,
                    Some(_) => return self.bool(!unit),
                    None => {}
                }
                if seen.insert(y) {
                    out.push(y);
                }
            }
        }
        for &y in &out {
            if let Node::App(Op::Not, z) = self.node(y)
                && seen.contains(&z[0])
            {
                return self.bool(!unit);
            }
        }
        out.sort();
        match out.len() {
            0 => self.bool(unit),
            1 => out[0],
            _ => self.app(op, out, Sort::Bool),
        }
    }

    fn promote(&mut self, a: TermId, b: TermId) -> (TermId, TermId) {
        match (self.sort(a), self.sort(b)) {
            (Sort::Int, Sort::Real) => (self.to_real(a), b),
            (Sort::Real, Sort::Int) => (a, self.to_real(b)),
            _ => (a, b),
        }
    }

    pub fn eq(&mut self, a: TermId, b: TermId) -> TermId {
        let (a, b) = self.promote(a, b);
        if a == b {
            return self.bool(true);
        }
        let literal = |n: &Node| matches!(n, Node::Bool(_) | Node::Int(_) | Node::Real(_) | Node::Str(_));
        if literal(self.node(a)) && literal(self.node(b)) {
            let same = match (self.as_num(a), self.as_num(b)) {
                (Some(x), Some(y)) => x == y,
                _ => false,
            };
            return self.bool(same);
        }
        if self.sort(a) == Sort::Bool {
            for (x, y) in [(a, b), (b, a)] {
                match self.as_bool(x) {
                    Some(true) => return y,
                    Some(false) => return self.not(y),
                    None => {}
                }
            }
        }
        // A literal against an `ite` of literals: compare each branch.
        for (x, y) in [(a, b), (b, a)] {
            if literal(self.node(x))
                && let Node::App(Op::Ite, xs) = self.node(y)
                && literal(self.node(xs[1]))
                && literal(self.node(xs[2]))
            {
                let (c, p, q) = (xs[0], xs[1], xs[2]);
                let l = self.eq(x, p);
                let r = self.eq(x, q);
                return self.ite(c, l, r);
            }
        }
        let (a, b) = if a < b { (a, b) } else { (b, a) };
        self.app(Op::Eq, vec![a, b], Sort::Bool)
    }

    pub fn ite(&mut self, c: TermId, a: TermId, b: TermId) -> TermId {
        let (mut a, mut b) = self.promote(a, b);
        match self.as_bool(c) {
            Some(true) => return a,
            Some(false) => return b,
            None => {}
        }
        if a == b {
            return a;
        }
        if let Node::App(Op::Not, x) = self.node(c) {
            let x = x[0];
            return self.ite(x, b, a);
        }
        if self.sort(a) == Sort::Bool {
            match (self.as_bool(a), self.as_bool(b)) {
                (Some(true), Some(false)) => return c,
                (Some(false), Some(true)) => return self.not(c),
                (Some(true), _) => return self.or([c, b]),
                (Some(false), _) => {
                    let nc = self.not(c);
                    return self.and([nc, b]);
                }
                (_, Some(true)) => {
                    let nc = self.not(c);
                    return self.or([nc, a]);
                }
                (_, Some(false)) => return self.and([c, a]),
                _ => {}
            }
        }
        if let Node::App(Op::Ite, xs) = self.node(a)
            && xs[0] == c
        {
            a = xs[1];
        }
        if let Node::App(Op::Ite, xs) = self.node(b)
            && xs[0] == c
        {
            b = xs[2];
        }
        let sort = self.sort(a);
        self.app(Op::Ite, vec![c, a, b], sort)
    }

    pub fn add(&mut self, a: TermId, b: TermId) -> TermId {
        let (a, b) = self.promote(a, b);
        let sort = self.sort(a);
        match (self.as_num(a), self.as_num(b)) {
            (Some(x), Some(y)) => self.num(sort, x + y),
            (Some(x), _) if x.is_zero() => b,
            (_, Some(y)) if y.is_zero() => a,
            _ => self.app(Op::Add, vec![a, b], sort),
        }
    }

    pub fn sub(&mut self, a: TermId, b: TermId) -> TermId {
        let (a, b) = self.promote(a, b);
        let sort = self.sort(a);
        if a == b {
            return self.zero(sort);
        }
        match (self.as_num(a), self.as_num(b)) {
            (Some(x), Some(y)) => self.num(sort, x - y),
            (_, Some(y)) if y.is_zero() => a,
            _ => self.app(Op::Sub, vec![a, b], sort),
        }
    }

    pub fn neg(&mut self, a: TermId) -> TermId {
        let sort = self.sort(a);
        if let Some(x) = self.as_num(a) {
            return self.num(sort, -x);
        }
        match self.node(a) {
            Node::App(Op::Neg, xs) => xs[0],
            _ => self.app(Op::Neg, vec![a], sort),
        }
    }

    pub fn mul(&mut self, a: TermId, b: TermId) -> TermId {
        let (a, b) = self.promote(a, b);
        let sort = self.sort(a);
        match (self.as_num(a), self.as_num(b)) {
            (Some(x), Some(y)) => self.num(sort, x * y),
            (Some(x), _) | (_, Some(x)) if x.is_zero() => self.zero(sort),
            (Some(x), _) if x.is_one() => b,
            (_, Some(y)) if y.is_one() => a,
            _ => {
                // A factor picked from constants (a rate from a table) keeps the product linear
                // in each branch: `ite(c, 15%, 20%) * x` is `ite(c, 15% * x, 20% * x)`.
                for (k, x) in [(a, b), (b, a)] {
                    if self.constant_leaves(k, MAX_DISTRIBUTED) {
                        return self.map_leaves(k, &mut |t, leaf| t.mul(leaf, x));
                    }
                }
                self.app(Op::Mul, vec![a, b], sort)
            }
        }
    }

    /// `t` is a tree of `ite` with at most `limit` leaves, all of them constants.
    fn constant_leaves(&self, t: TermId, limit: usize) -> bool {
        fn count(terms: &Terms, t: TermId, left: &mut usize) -> bool {
            match terms.node(t) {
                Node::Int(_) | Node::Real(_) if *left > 0 => {
                    *left -= 1;
                    true
                }
                Node::App(Op::Ite, xs) => count(terms, xs[1], left) && count(terms, xs[2], left),
                _ => false,
            }
        }
        let mut left = limit;
        matches!(self.node(t), Node::App(Op::Ite, _)) && count(self, t, &mut left)
    }

    /// The `ite` tree `t` with `f` applied to each leaf.
    fn map_leaves(&mut self, t: TermId, f: &mut impl FnMut(&mut Terms, TermId) -> TermId) -> TermId {
        match self.node(t).clone() {
            Node::App(Op::Ite, xs) => {
                let a = self.map_leaves(xs[1], f);
                let b = self.map_leaves(xs[2], f);
                self.ite(xs[0], a, b)
            }
            _ => f(self, t),
        }
    }

    /// Real division. Division by a constant (or constant-leaf `ite`) becomes a multiplication (stays linear).
    pub fn div(&mut self, a: TermId, b: TermId) -> TermId {
        let a = self.to_real(a);
        let b = self.to_real(b);
        match self.as_num(b) {
            Some(y) if !y.is_zero() => {
                let inv = self.real(y.recip());
                self.mul(a, inv)
            }
            // A divisor picked from constants: a division by a constant in each branch.
            None if self.constant_leaves(b, MAX_DISTRIBUTED) => self.map_leaves(b, &mut |t, leaf| t.div(a, leaf)),
            _ => self.app(Op::Div, vec![a, b], Sort::Real),
        }
    }

    /// Floor division of an Int by a positive constant.
    fn idiv(&mut self, a: TermId, d: i64) -> TermId {
        if let Some(x) = self.as_num(a) {
            return self.int((x / BigRational::from_integer(d.into())).floor().to_integer());
        }
        if d == 1 {
            return a;
        }
        let d = self.int(d);
        self.app(Op::IntDiv, vec![a, d], Sort::Int)
    }

    /// Remainder of floor division by a positive constant (`0 <= r < d`).
    fn imod(&mut self, a: TermId, d: i64) -> TermId {
        if let Some(x) = self.as_num(a) {
            let d = BigRational::from_integer(d.into());
            let r = &x - (&x / &d).floor() * d;
            return self.int(r.to_integer());
        }
        let d = self.int(d);
        self.app(Op::Mod, vec![a, d], Sort::Int)
    }

    pub fn lt(&mut self, a: TermId, b: TermId) -> TermId {
        self.compare(a, b, true)
    }

    pub fn le(&mut self, a: TermId, b: TermId) -> TermId {
        self.compare(a, b, false)
    }

    fn compare(&mut self, a: TermId, b: TermId, strict: bool) -> TermId {
        let (a, b) = self.promote(a, b);
        if a == b {
            return self.bool(!strict);
        }
        if self.sort(a) == Sort::Str {
            if let (Node::Str(x), Node::Str(y)) = (self.node(a), self.node(b)) {
                let r = if strict { x < y } else { x <= y };
                return self.bool(r);
            }
            return self.app(if strict { Op::StrLt } else { Op::StrLe }, vec![a, b], Sort::Bool);
        }
        if let (Some(x), Some(y)) = (self.as_num(a), self.as_num(b)) {
            return self.bool(if strict { x < y } else { x <= y });
        }
        // A constant against an `ite` of constants: compare each branch (`1 <= ite(leap, 29, 28)`).
        for (x, y, flip) in [(a, b, false), (b, a, true)] {
            if self.as_num(x).is_some()
                && let Node::App(Op::Ite, xs) = self.node(y)
                && self.as_num(xs[1]).is_some()
                && self.as_num(xs[2]).is_some()
            {
                let (c, p, q) = (xs[0], xs[1], xs[2]);
                let (l, r) = if flip { (self.compare(p, x, strict), self.compare(q, x, strict)) } else { (self.compare(x, p, strict), self.compare(x, q, strict)) };
                return self.ite(c, l, r);
            }
        }
        self.app(if strict { Op::Lt } else { Op::Le }, vec![a, b], Sort::Bool)
    }

    fn str_len(&mut self, a: TermId) -> TermId {
        if let Node::Str(s) = self.node(a) {
            let n = s.chars().count();
            return self.int(n);
        }
        self.app(Op::StrLen, vec![a], Sort::Int)
    }

    pub fn to_real(&mut self, a: TermId) -> TermId {
        if self.sort(a) != Sort::Int {
            return a;
        }
        if let Some(x) = self.as_num(a) {
            return self.real(x);
        }
        if self.constant_leaves(a, MAX_DISTRIBUTED) {
            return self.map_leaves(a, &mut |t, leaf| t.to_real(leaf));
        }
        self.app(Op::ToReal, vec![a], Sort::Real)
    }

    /// `a` is a whole number.
    pub fn is_whole(&mut self, a: TermId) -> TermId {
        let f = self.to_int(a);
        let back = self.to_real(f);
        self.eq(a, back)
    }

    /// Floor of a Real.
    pub fn to_int(&mut self, a: TermId) -> TermId {
        if self.sort(a) != Sort::Real {
            return a;
        }
        if let Some(x) = self.as_num(a) {
            return self.int(x.floor().to_integer());
        }
        match self.node(a) {
            Node::App(Op::ToReal, xs) => xs[0],
            _ => self.app(Op::ToInt, vec![a], Sort::Int),
        }
    }

    // ---- SMT-LIB encoding (Cedar `encoder.rs`: one define-fun per compound term) ----

    /// A complete script: declarations, one `define-fun` per reachable compound term, the
    /// asserts, `check-sat` and `get-value` of `values`.
    pub fn script(&self, asserts: &[TermId], values: &[TermId], timeout_ms: u32) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "(set-option :timeout {timeout_ms})");
        let order = self.post_order(asserts.iter().chain(values).copied());
        let mut declared = HashSet::new();
        for &t in &order {
            match self.node(t) {
                Node::Var(i) => {
                    let (name, sort) = &self.vars[*i as usize];
                    let _ = writeln!(out, "(declare-const {} {})", quote(name), sort_name(*sort));
                }
                Node::Uf(f, _) if declared.insert(*f) => {
                    let (name, args, ret) = &self.funs[*f as usize];
                    let args: Vec<&str> = args.iter().map(|s| sort_name(*s)).collect();
                    let _ = writeln!(out, "(declare-fun {} ({}) {})", quote(name), args.join(" "), sort_name(*ret));
                }
                _ => {}
            }
        }
        let mut floors = Vec::new();
        for &t in &order {
            match self.node(t) {
                Node::App(Op::ToInt, xs) => {
                    let (v, x) = (self.atom(t), self.atom(xs[0]));
                    let _ = writeln!(out, "(declare-const {v} Int)\n(assert (and (<= (to_real {v}) {x}) (< {x} (+ (to_real {v}) 1.0))))");
                    floors.push((v, x));
                }
                Node::Uf(..) | Node::App(..) => {
                    let _ = writeln!(out, "(define-fun t{} () {} {})", t.0, sort_name(self.sort(t)), self.compound(t));
                }
                _ => {}
            }
        }
        for &a in asserts {
            let _ = writeln!(out, "(assert {})", self.atom(a));
        }
        // State floor monotonicity directly so Z3 need not rediscover it by integer search.
        // Cap the pairs when recursion or aggregates produce many floors.
        const MAX_ORDERED_FLOORS: usize = 16;
        if floors.len() <= MAX_ORDERED_FLOORS {
            for (i, (a, x)) in floors.iter().enumerate() {
                for (b, y) in &floors[i + 1..] {
                    let _ = writeln!(out, "(assert (and (=> (<= {x} {y}) (<= {a} {b})) (=> (<= {y} {x}) (<= {b} {a}))))");
                }
            }
        }
        // z3's default strategy picks nlsat for real arithmetic, its strength, but for integers
        // (dates, enums, cents) mixed with nonlinear terms it runs slow preprocessing
        // (ctx-simplify) and often times out where the plain SMT core answers at once.
        let integers = order.iter().any(|&t| self.sort(t) == Sort::Int);
        if integers {
            out.push_str("(check-sat-using (then simplify solve-eqs smt))\n");
        } else {
            out.push_str("(check-sat)\n");
        }
        out.push_str("(get-info :reason-unknown)\n");
        if !values.is_empty() {
            let atoms: Vec<String> = values.iter().map(|&t| self.atom(t)).collect();
            let _ = writeln!(out, "(get-value ({}))", atoms.join(" "));
        }
        out
    }

    /// Whether every term reachable from `roots` is linear arithmetic.
    #[cfg(test)]
    pub(crate) fn is_linear(&self, roots: impl Iterator<Item = TermId>) -> bool {
        self.post_order(roots).into_iter().all(|t| match self.node(t) {
            Node::App(Op::Mul, args) => args.iter().filter(|a| self.as_num(**a).is_none()).count() <= 1,
            Node::App(Op::Div | Op::IntDiv | Op::Mod, args) => self.as_num(args[1]).is_some_and(|n| !n.is_zero()),
            Node::Uf(..) => false,
            _ => self.sort(t) != Sort::Str,
        })
    }

    fn children(&self, t: TermId) -> &[TermId] {
        match self.node(t) {
            Node::Uf(_, xs) | Node::App(_, xs) => xs,
            _ => &[],
        }
    }

    /// Mark every term reachable from `roots`.
    fn mark(&self, roots: &[TermId], seen: &mut [bool]) {
        let mut stack: Vec<TermId> = roots.iter().copied().filter(|t| !seen[t.0 as usize]).collect();
        while let Some(t) = stack.pop() {
            if std::mem::replace(&mut seen[t.0 as usize], true) {
                continue;
            }
            stack.extend(self.children(t).iter().copied().filter(|c| !seen[c.0 as usize]));
        }
    }

    /// Reachable terms, children before parents. Iterative: terms can be deep.
    fn post_order(&self, roots: impl Iterator<Item = TermId>) -> Vec<TermId> {
        let mut seen = vec![false; self.nodes.len()];
        let mut out = Vec::new();
        let mut stack: Vec<(TermId, bool)> = roots.map(|t| (t, false)).collect();
        stack.reverse();
        while let Some((t, done)) = stack.pop() {
            if done {
                out.push(t);
                continue;
            }
            if std::mem::replace(&mut seen[t.0 as usize], true) {
                continue;
            }
            stack.push((t, true));
            for &c in self.children(t).iter().rev() {
                if !seen[c.0 as usize] {
                    stack.push((c, false));
                }
            }
        }
        out
    }

    fn atom(&self, t: TermId) -> String {
        match self.node(t) {
            Node::Bool(b) => b.to_string(),
            Node::Int(n) if n.is_negative() => format!("(- {})", -n),
            Node::Int(n) => n.to_string(),
            Node::Real(r) => {
                let (n, d) = (r.numer().abs(), r.denom());
                let body = if d.is_one() { format!("{n}.0") } else { format!("(/ {n}.0 {d}.0)") };
                if r.is_negative() { format!("(- {body})") } else { body }
            }
            Node::Str(s) => encode_string(s),
            Node::Var(i) => quote(&self.vars[*i as usize].0),
            _ => format!("t{}", t.0),
        }
    }

    fn compound(&self, t: TermId) -> String {
        let (head, args) = match self.node(t) {
            Node::Uf(f, args) => (quote(&self.funs[*f as usize].0), args),
            Node::App(op, args) => (op_name(*op).to_string(), args),
            _ => return self.atom(t),
        };
        let args: Vec<String> = args.iter().map(|&a| self.atom(a)).collect();
        format!("({head} {})", args.join(" "))
    }
}

fn sort_name(s: Sort) -> &'static str {
    match s {
        Sort::Bool => "Bool",
        Sort::Int => "Int",
        Sort::Real => "Real",
        Sort::Str => "String",
    }
}

fn op_name(op: Op) -> &'static str {
    match op {
        Op::Not => "not",
        Op::And => "and",
        Op::Or => "or",
        Op::Eq => "=",
        Op::Ite => "ite",
        Op::Add => "+",
        Op::Sub | Op::Neg => "-",
        Op::Mul => "*",
        Op::Div => "/",
        Op::IntDiv => "div",
        Op::Mod => "mod",
        Op::Lt => "<",
        Op::Le => "<=",
        Op::StrLt => "str.<",
        Op::StrLe => "str.<=",
        Op::StrLen => "str.len",
        Op::StrConcat => "str.++",
        Op::ToReal => "to_real",
        Op::ToInt => "to_int",
    }
}

/// `|name|`; the two characters a quoted symbol cannot hold are replaced.
fn quote(name: &str) -> String {
    format!("|{}|", name.replace(['|', '\\'], "_"))
}

/// SMT-LIB 2.6 string literal: `""` for a quote, `\u{..}` outside printable ASCII and for `\`.
fn encode_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\"\""),
            ' '..='~' if c != '\\' => out.push(c),
            _ => {
                let _ = write!(out, "\\u{{{:x}}}", c as u32);
            }
        }
    }
    out.push('"');
    out
}

// ---------------------------------------------------------------------------------------------
// Solver process and models
// ---------------------------------------------------------------------------------------------

/// A value in a model.
#[derive(Clone, Debug, PartialEq)]
pub enum MVal {
    Bool(bool),
    /// Int and Real values.
    Num(BigRational),
    Str(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// The values of the requested terms, in order (`None` for values we cannot read, like algebraic numbers).
    Sat(Vec<Option<MVal>>),
    Unsat,
    Unknown(String),
}

/// Recycle persistent worker processes periodically so Z3 allocator arenas stay bounded.
const MAX_QUERIES_PER_WORKER: usize = 512;

/// A persistent `stone __solve` child process that evaluates each script in a fresh `Z3_context`.
/// Keeps process-level isolation (memory cap, hard kill, separate native state) without paying
/// OS process spawn overhead on every query.
pub(crate) struct Worker {
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    stdout: std::io::BufReader<std::process::ChildStdout>,
    queries: usize,
}

impl Worker {
    pub(crate) fn spawn(exe: &Path, rlimit: u32) -> Result<Worker, String> {
        use std::process::{Command, Stdio};

        let mut command = Command::new(exe);
        command.arg("__solve").arg(rlimit.to_string()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // `--profile`: the worker's spans join this trace under the current span.
        if let Some(traceparent) = crate::otlp_json::current_traceparent() {
            command.env(crate::profile::CHILD_ENV, "1").env("TRACEPARENT", traceparent);
        }
        let mut child = command.spawn().map_err(|e| format!("could not start Stone solver: {e}"))?;
        let stdin = child.stdin.take().ok_or_else(|| "Stone solver has no stdin".to_string())?;
        let stdout = child.stdout.take().ok_or_else(|| "Stone solver has no stdout".to_string())?;
        Ok(Worker { child, stdin: Some(stdin), stdout: std::io::BufReader::new(stdout), queries: 0 })
    }

    /// Evaluate one script on this worker. Returns `(result, reusable)`: callers must drop the
    /// worker when `reusable` is false (OOM, hard timeout, crash, or query cap reached).
    pub(crate) fn eval(&mut self, script: &str) -> (Result<String, String>, bool) {
        use std::io::{Read, Write};

        let len = match u32::try_from(script.len()) {
            Ok(n) => n,
            Err(_) => return (Err("SMT-LIB script exceeds 4 GiB".into()), true),
        };
        let Some(stdin) = self.stdin.as_mut() else {
            return (Err("Stone solver stdin is closed".into()), false);
        };
        if let Err(e) = stdin.write_all(&len.to_le_bytes()).and_then(|()| stdin.write_all(script.as_bytes())).and_then(|()| stdin.flush()) {
            return (Err(self.exit_error(Some(format!("could not send script to Stone solver: {e}")))), false);
        }
        let mut header = [0u8; 5];
        if let Err(e) = self.stdout.read_exact(&mut header) {
            return (Err(self.exit_error(Some(format!("could not read solver response: {e}")))), false);
        }
        let tag = header[0];
        let resp_len = u32::from_le_bytes([header[1], header[2], header[3], header[4]]) as usize;
        let mut payload = vec![0u8; resp_len];
        if let Err(e) = self.stdout.read_exact(&mut payload) {
            return (Err(self.exit_error(Some(format!("could not read solver payload: {e}")))), false);
        }
        let text = String::from_utf8_lossy(&payload).into_owned();
        self.queries += 1;
        match tag {
            0 => (Ok(text), self.queries < MAX_QUERIES_PER_WORKER),
            // Tag 1 = recoverable error (still fresh context), tag 2 = fatal/OOM (worker exits).
            1 => (Err(text), self.queries < MAX_QUERIES_PER_WORKER),
            _ => (Err(text), false),
        }
    }

    /// Close stdin so the worker starts exiting on EOF before `Drop` waits for it.
    pub(crate) fn close_stdin(&mut self) {
        self.stdin.take();
    }

    fn exit_error(&mut self, fallback: Option<String>) -> String {
        use std::io::Read;

        self.stdin.take();
        let mut stderr = String::new();
        if let Some(mut err) = self.child.stderr.take() {
            let _ = err.read_to_string(&mut stderr);
        }
        match self.child.wait() {
            Ok(status) if !status.success() => {
                if status.code() == Some(101) && stderr.is_empty() {
                    return "out of memory".into();
                }
                if status.code() == Some(124) && stderr.is_empty() {
                    return "timeout".into();
                }
                format!("Stone solver exited with {status}: {}", stderr.trim())
            }
            Ok(_) if !stderr.trim().is_empty() => format!("Stone solver failed: {}", stderr.trim()),
            Ok(_) => fallback.unwrap_or_else(|| "Stone solver closed unexpectedly".into()),
            Err(e) => fallback.unwrap_or_else(|| format!("could not wait for Stone solver: {e}")),
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Close stdin first so an idle worker exits cleanly on EOF; kill only if stuck.
        self.stdin.take();
        if matches!(self.child.try_wait(), Ok(Some(_))) {
            return;
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(200);
        while std::time::Instant::now() < deadline {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Z3's output for one script, run in a fresh context: in a worker `exe`, else in this process.
/// The output ends with `(:rlimit n)`, the work it used.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn run_script(script: &str, rlimit: u32, exe: Option<&Path>) -> Result<String, String> {
    let Some(exe) = exe else { return z3::eval(script, rlimit) };
    let mut worker = Worker::spawn(exe, rlimit)?;
    worker.eval(script).0
}

#[doc(hidden)]
pub fn solver_stdio(rlimit: u32) -> Result<(), String> {
    use std::io::{BufReader, Read, Write};

    // Cap per-worker memory so DAG blowups stop deterministically instead of thrashing.
    z3::set_memory_limit_mb(2048);
    let watchdog = z3::Watchdog::start();
    let mut stdin = BufReader::new(std::io::stdin().lock());
    let mut stdout = std::io::stdout().lock();
    loop {
        let mut len_buf = [0u8; 4];
        match stdin.read_exact(&mut len_buf) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(e) => return Err(format!("could not read SMT-LIB length: {e}")),
        }
        let len = u32::from_le_bytes(len_buf) as usize;
        let mut bytes = vec![0u8; len];
        stdin.read_exact(&mut bytes).map_err(|e| format!("could not read SMT-LIB: {e}"))?;
        let script = String::from_utf8(bytes).map_err(|e| format!("invalid UTF-8 in SMT-LIB: {e}"))?;
        let solved = tracing::info_span!("solver.worker", rlimit).in_scope(|| z3::eval_guarded(&script, rlimit, Some(&watchdog)));
        let (tag, payload, exit_after) = match solved {
            Ok(out) => (0u8, out, false),
            Err(err) => {
                let oom = err == "out of memory";
                (if oom { 2u8 } else { 1u8 }, err, oom)
            }
        };
        let resp_len = u32::try_from(payload.len()).map_err(|_| "solver response exceeds 4 GiB".to_string())?;
        let mut header = [0u8; 5];
        header[0] = tag;
        header[1..5].copy_from_slice(&resp_len.to_le_bytes());
        stdout.write_all(&header).and_then(|()| stdout.write_all(payload.as_bytes())).and_then(|()| stdout.flush()).map_err(|e| format!("could not write solver output: {e}"))?;
        if exit_after {
            return Ok(());
        }
    }
}

/// Z3 work units a script used: the `(:rlimit n)` line `z3::eval` appends.
pub(crate) fn rlimit_used(stdout: &str) -> Option<u64> {
    stdout.lines().rev().find_map(|l| l.strip_prefix("(:rlimit ")?.strip_suffix(')')?.parse().ok())
}

/// `5.4.1.0`.
pub fn z3_version() -> String {
    // SAFETY: Z3 returns a static NUL-terminated string.
    unsafe {
        let s = z3_sys::Z3_get_full_version();
        if s.is_null() { String::new() } else { std::ffi::CStr::from_ptr(s).to_string_lossy().into_owned() }
    }
}

/// The settings z3 gets before every script. A setting that can change an answer goes here.
fn settings(rlimit: u32) -> String {
    format!("(set-option :reproducible-resource-limit {rlimit})\n(set-option :smt.random_seed 0)\n(set-option :sat.random_seed 0)")
}

/// With a script's body, everything that decides z3's answer: the solver build and its settings.
/// An answer is cached under a hash of both, so it is never read back for another solver setup.
pub(crate) fn solver_id(rlimit: u32) -> String {
    format!("{}\n{}", z3_version(), settings(rlimit))
}

/// A script's timeout line and its body. The timeout is a safety net, not part of the question.
pub(crate) fn split_timeout(script: &str) -> Option<(&str, &str)> {
    script.split_once('\n').filter(|(line, _)| line.starts_with("(set-option :timeout "))
}

fn script_timeout_ms(script: &str) -> Option<u32> {
    split_timeout(script)?.0.strip_prefix("(set-option :timeout ")?.strip_suffix(')')?.parse().ok()
}

mod z3 {
    use std::ffi::{CStr, CString};
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::Duration;
    use z3_sys::*;

    static SETTINGS: Mutex<()> = Mutex::new(());

    // Z3 puts SMT-LIB errors in the output, including get-value after unsat.
    extern "C" fn on_error(_: Z3_context, _: Z3_error_code) {}

    /// Raw context pointer passed to a watchdog thread so it can call `Z3_interrupt` safely
    /// while guarded by a mutex cleared before `Z3_del_context`.
    struct InterruptHandle(Z3_context);
    // SAFETY: Z3 explicitly permits calling `Z3_interrupt` on a context from another thread,
    // and we clear the `Option<InterruptHandle>` under the mutex before `Z3_del_context`.
    unsafe impl Send for InterruptHandle {}

    /// Terminate immediately without running C++ `atexit` destructors while Z3's main thread
    /// is still mutating global state.
    fn hard_exit(code: i32) -> ! {
        #[cfg(unix)]
        {
            unsafe extern "C" {
                fn _exit(status: std::ffi::c_int) -> !;
            }
            // SAFETY: Async-signal-safe process termination with no C++ destructor races.
            unsafe { _exit(code) }
        }
        #[cfg(not(unix))]
        {
            let _ = code;
            std::process::abort()
        }
    }

    struct WatchState {
        /// Active context, generation token, and deadlines (`soft`: `Z3_interrupt`, `hard`: `_exit(124)`).
        active: Option<(u64, InterruptHandle, std::time::Instant, std::time::Instant)>,
        epoch: u64,
        shutdown: bool,
    }

    /// One persistent watchdog thread per worker process: arms/disarms per query without spawning
    /// a thread per script.
    pub(super) struct Watchdog {
        state: Arc<(Mutex<WatchState>, Condvar)>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl Watchdog {
        pub(super) fn start() -> Watchdog {
            let state = Arc::new((Mutex::new(WatchState { active: None, epoch: 0, shutdown: false }), Condvar::new()));
            let bg = Arc::clone(&state);
            let handle = std::thread::spawn(move || {
                let (lock, cv) = &*bg;
                let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                let mut interrupted_epoch = 0u64;
                loop {
                    if guard.shutdown {
                        return;
                    }
                    let Some((epoch, ctx, soft, hard)) = guard.active.as_ref().map(|(e, c, s, h)| (*e, c.0, *s, *h)) else {
                        guard = cv.wait(guard).unwrap_or_else(|e| e.into_inner());
                        continue;
                    };
                    let now = std::time::Instant::now();
                    if interrupted_epoch != epoch {
                        if now < soft {
                            let (g, _) = cv.wait_timeout(guard, soft - now).unwrap_or_else(|e| e.into_inner());
                            guard = g;
                            continue;
                        }
                        // SAFETY: `ctx` stays valid while `guard.active` is `Some` under the mutex.
                        unsafe { Z3_interrupt(ctx) };
                        interrupted_epoch = epoch;
                    }
                    let now = std::time::Instant::now();
                    if now < hard {
                        let (g, _) = cv.wait_timeout(guard, hard - now).unwrap_or_else(|e| e.into_inner());
                        guard = g;
                        continue;
                    }
                    hard_exit(124);
                }
            });
            Watchdog { state, handle: Some(handle) }
        }

        fn arm(&self, context: Z3_context, timeout_ms: u32) {
            let now = std::time::Instant::now();
            let soft = now + Duration::from_millis(u64::from(timeout_ms) + 1_000);
            let hard = now + Duration::from_millis(u64::from(timeout_ms) + 5_000);
            let (lock, cv) = &*self.state;
            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            guard.epoch += 1;
            let epoch = guard.epoch;
            guard.active = Some((epoch, InterruptHandle(context), soft, hard));
            cv.notify_one();
        }

        fn disarm(&self) {
            let (lock, cv) = &*self.state;
            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            guard.active = None;
            cv.notify_one();
        }
    }

    impl Drop for Watchdog {
        fn drop(&mut self) {
            let (lock, cv) = &*self.state;
            {
                let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                guard.active = None;
                guard.shutdown = true;
            }
            cv.notify_one();
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    pub(super) fn set_memory_limit_mb(mb: u32) {
        let value = CString::new(mb.to_string()).expect("decimal digits have no NUL");
        // SAFETY: Called once in a single-threaded child process before creating any Z3 context.
        unsafe {
            Z3_global_param_set(c"memory_max_size".as_ptr(), value.as_ptr());
        }
    }

    pub(super) fn eval(script: &str, rlimit: u32) -> Result<String, String> {
        eval_guarded(script, rlimit, None)
    }

    /// Evaluate `script` in a fresh Z3 context. When `watchdog` is passed (inside a worker child
    /// process), arm it to send `Z3_interrupt` past `:timeout` and `_exit(124)` for inner loops
    /// like `nla::patcher` that ignore soft limits.
    pub(super) fn eval_guarded(script: &str, rlimit: u32, watchdog: Option<&Watchdog>) -> Result<String, String> {
        let (timeout, body) = super::split_timeout(script).ok_or("z3 script is missing its timeout option")?;
        let timeout_ms = super::script_timeout_ms(script).unwrap_or(0);
        let setup = CString::new(format!("{timeout}\n{}", super::settings(rlimit))).map_err(|_| "z3 settings contain a NUL byte")?;
        // Split standard scripts before `(get-info :reason-unknown)` so `unsat` skips parsing
        // `(get-value ...)` (which can be 10+ KB on large functions) and `sat` skips `:reason-unknown`.
        let split = body.split_once("\n(get-info :reason-unknown)\n");
        let first_cmd = match split {
            Some((head, _)) => CString::new(head).map_err(|_| "z3 script contains a NUL byte")?,
            None => CString::new(format!("{body}\n(get-info :rlimit)")).map_err(|_| "z3 script contains a NUL byte")?,
        };
        // SAFETY: The context stays on this thread. Copy its output before deleting it.
        unsafe {
            let config = Z3_mk_config().ok_or("could not create z3 configuration")?;
            // The RC constructor makes Z3 throw on internal failures instead of exiting.
            let context = Z3_mk_context_rc(config);
            Z3_del_config(config);
            let context = context.ok_or("could not create z3 context")?;
            Z3_set_error_handler(context, Some(on_error));
            let armed = watchdog.filter(|_| timeout_ms > 0);
            if let Some(w) = armed {
                w.arm(context, timeout_ms);
            }
            // `:timeout` uses a global parameter before copying it into this context.
            let setup_output = {
                let _guard = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
                Z3_eval_smtlib2_string(context, setup.as_ptr())
            };
            let setup_err = Z3_get_error_code(context);
            let setup_text = if setup_output.is_null() { None } else { Some(CStr::from_ptr(setup_output).to_string_lossy().into_owned()) };
            // Surface any SMT-LIB option error from `setup` instead of silently running `body`.
            let result = if setup_err == Z3_error_code::MemoutFail {
                Err("out of memory".into())
            } else if setup_err != Z3_error_code::Ok || setup_text.as_deref().is_some_and(|s| !s.trim().is_empty()) {
                match setup_text {
                    Some(text) => Ok(text),
                    None => Err("z3 failed while applying solver settings".into()),
                }
            } else {
                let eval_part = |cmd: &CStr| -> Result<String, String> {
                    let output = Z3_eval_smtlib2_string(context, cmd.as_ptr());
                    if Z3_get_error_code(context) == Z3_error_code::MemoutFail {
                        Err("out of memory".into())
                    } else if output.is_null() {
                        Err("z3 did not return script output".into())
                    } else {
                        Ok(CStr::from_ptr(output).to_string_lossy().into_owned())
                    }
                };
                match eval_part(&first_cmd) {
                    Ok(mut out) => match split {
                        None => Ok(out),
                        Some((_, tail)) => {
                            let followup = match out.trim() {
                                "unsat" => "(get-info :rlimit)\n".to_string(),
                                "sat" => format!("{tail}(get-info :rlimit)\n"),
                                _ => "(get-info :reason-unknown)\n(get-info :rlimit)\n".to_string(),
                            };
                            let followup = CString::new(followup).map_err(|_| "z3 followup contains a NUL byte".to_string());
                            match followup.and_then(|c| eval_part(&c)) {
                                Ok(more) => {
                                    out.push_str(&more);
                                    Ok(out)
                                }
                                Err(err) => Err(err),
                            }
                        }
                    },
                    Err(err) => Err(err),
                }
            };
            if let Some(w) = armed {
                w.disarm();
            }
            Z3_del_context(context);
            result
        }
    }
}

/// Why Z3 stopped on a script: separates deterministic results (cacheable) from non-deterministic
/// wall-clock timeouts and memory exhaustion (never cached).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Stop {
    /// `sat` or `unsat`.
    Decided,
    /// `unknown` due to Z3's deterministic work limit (`rlimit`).
    Rlimit,
    /// `unknown` due to the wall-clock `:timeout` safety net.
    Timeout,
    /// `unknown` due to Z3 running out of memory (`memout`).
    Memout,
    /// `unknown` for another deterministic reason (e.g. `incomplete`) or an SMT error.
    Other,
}

/// Classify a solver output using its parsed S-expressions and `(:rlimit n)` counter rather than
/// raw substring matching on stdout.
pub(crate) fn classify_stop(stdout: &str, rlimit_limit: u32, timeout_ms: u32, wall_timed_out: bool) -> Stop {
    let sexps = parse_sexps(stdout);
    let header = parse_header(&sexps);
    if let Some(err) = header.error {
        if is_rlimit_reason(&err) {
            return Stop::Rlimit;
        }
        if is_memout_reason(&err) {
            return Stop::Memout;
        }
        return Stop::Other;
    }
    match header.status {
        Some("sat" | "unsat") => Stop::Decided,
        Some(_) => {
            if is_memout_reason(&header.reason) {
                Stop::Memout
            } else if is_rlimit_reason(&header.reason) {
                Stop::Rlimit
            } else if header.reason == "timeout" {
                Stop::Timeout
            } else if header.reason == "canceled" {
                // A tactic strategy (`check-sat-using`) reports both timeout and rlimit exhaustion
                // as `canceled`. Z3's `(:rlimit n)` counter reaches `rlimit_limit` on rlimit stops.
                if rlimit_limit > 0 && header.rlimit.is_some_and(|used| used >= u64::from(rlimit_limit)) {
                    Stop::Rlimit
                } else if timeout_ms > 0 && (rlimit_limit == 0 || wall_timed_out || header.rlimit.is_some_and(|used| used < u64::from(rlimit_limit))) {
                    Stop::Timeout
                } else {
                    Stop::Rlimit
                }
            } else {
                Stop::Other
            }
        }
        None => Stop::Other,
    }
}

fn is_rlimit_reason(reason: &str) -> bool {
    reason.contains("max. resource limit") || reason.contains("resource limits reached")
}

fn is_memout_reason(reason: &str) -> bool {
    reason == "memout" || reason.contains("out of memory")
}

fn is_benign_error(status: Option<&str>, msg: &str) -> bool {
    let model_unavailable = msg.ends_with("model is not available") || msg.contains("Cannot get model") || msg.contains("context is unsatisfiable");
    (matches!(status, Some("unsat" | "unknown")) && model_unavailable)
        || (matches!(status, Some("sat" | "unsat")) && msg.contains("last result wasn't unknown"))
}

struct OutputHeader {
    status: Option<&'static str>,
    reason: String,
    rlimit: Option<u64>,
    error: Option<String>,
}

fn parse_header(output: &[Sexp]) -> OutputHeader {
    let mut status: Option<&'static str> = None;
    let mut reason = String::new();
    let mut rlimit = None;
    let mut error = None;
    for s in output {
        match s {
            Sexp::Atom(a) if status.is_none() && matches!(a.as_str(), "sat" | "unsat" | "unknown" | "timeout") => {
                status = Some(match a.as_str() {
                    "sat" => "sat",
                    "unsat" => "unsat",
                    _ => "unknown",
                });
                if a == "timeout" {
                    reason = "timeout".into();
                }
            }
            Sexp::List(items) => match items.first() {
                Some(Sexp::Atom(head)) if head == "error" => {
                    let msg = match items.get(1) {
                        Some(Sexp::Str(m)) => m.as_str(),
                        _ => "",
                    };
                    if !is_benign_error(status, msg) && error.is_none() {
                        error = Some(msg.to_string());
                    }
                }
                Some(Sexp::Atom(head)) if head == ":reason-unknown" => {
                    if let Some(Sexp::Str(r) | Sexp::Atom(r)) = items.get(1) {
                        reason = r.clone();
                    }
                }
                Some(Sexp::Atom(head)) if head == ":rlimit" => {
                    if let Some(Sexp::Atom(n)) = items.get(1) {
                        rlimit = n.parse().ok();
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    OutputHeader { status, reason, rlimit, error }
}

pub(crate) fn parse_answer(stdout: &str, values: usize) -> Answer {
    decode_answer(&parse_sexps(stdout), values, stdout)
}

fn decode_answer(output: &[Sexp], values: usize, stdout: &str) -> Answer {
    let mut status: Option<&str> = None;
    let mut reason = String::new();
    let mut model: Option<Vec<Option<MVal>>> = None;
    for s in output {
        match s {
            Sexp::Atom(a) if status.is_none() && matches!(a.as_str(), "sat" | "unsat" | "unknown" | "timeout") => {
                status = Some(match a.as_str() {
                    "sat" => "sat",
                    "unsat" => "unsat",
                    _ => "unknown",
                });
                if a == "timeout" {
                    reason = "timeout".into();
                }
            }
            Sexp::List(items) => match items.first() {
                Some(Sexp::Atom(head)) if head == "error" => {
                    let msg = match items.get(1) {
                        Some(Sexp::Str(m)) => m.as_str(),
                        _ => "",
                    };
                    if !is_benign_error(status, msg) {
                        if is_rlimit_reason(msg) {
                            return Answer::Unknown("max. resource limit exceeded".into());
                        }
                        if is_memout_reason(msg) {
                            return Answer::Unknown("memout".into());
                        }
                        return Answer::Unknown(format!("z3 error: {msg}"));
                    }
                }
                Some(Sexp::Atom(head)) if head == ":reason-unknown" => {
                    if let Some(Sexp::Str(r) | Sexp::Atom(r)) = items.get(1) {
                        reason = r.clone();
                    }
                }
                Some(Sexp::Atom(head)) if head == ":rlimit" => {}
                _ if status == Some("sat") && model.is_none() => {
                    let pairs: Option<Vec<Option<MVal>>> = items
                        .iter()
                        .map(|p| match p {
                            Sexp::List(kv) if kv.len() == 2 => Some(mval(&kv[1])),
                            _ => None,
                        })
                        .collect();
                    model = pairs;
                }
                _ => {}
            },
            _ => {}
        }
    }
    match status {
        Some("sat") => match model {
            Some(m) if m.len() == values => Answer::Sat(m),
            None if values == 0 => Answer::Sat(vec![]),
            _ => Answer::Unknown("could not read the model".into()),
        },
        Some("unsat") => Answer::Unsat,
        Some(_) => Answer::Unknown(if reason.is_empty() { "the solver gave up".into() } else { reason }),
        None if stdout.trim().is_empty() => Answer::Unknown("no answer from z3".into()),
        None => Answer::Unknown(format!("unexpected z3 output: {}", stdout.chars().take(200).collect::<String>())),
    }
}

#[derive(Debug)]
enum Sexp {
    Atom(String),
    Str(String),
    List(Vec<Sexp>),
}

fn parse_sexps(text: &str) -> Vec<Sexp> {
    let chars: Vec<char> = text.chars().collect();
    let mut pos = 0;
    let mut out = Vec::new();
    while let Some(s) = parse_sexp(&chars, &mut pos) {
        out.push(s);
    }
    out
}

fn skip_space(c: &[char], pos: &mut usize) {
    while *pos < c.len() {
        if c[*pos].is_whitespace() {
            *pos += 1;
        } else if c[*pos] == ';' {
            while *pos < c.len() && c[*pos] != '\n' {
                *pos += 1;
            }
        } else {
            break;
        }
    }
}

fn parse_sexp(c: &[char], pos: &mut usize) -> Option<Sexp> {
    skip_space(c, pos);
    let first = *c.get(*pos)?;
    *pos += 1;
    match first {
        '(' => {
            let mut items = Vec::new();
            loop {
                skip_space(c, pos);
                match c.get(*pos) {
                    None => break,
                    Some(')') => {
                        *pos += 1;
                        break;
                    }
                    Some(_) => match parse_sexp(c, pos) {
                        Some(s) => items.push(s),
                        None => break,
                    },
                }
            }
            Some(Sexp::List(items))
        }
        ')' => Some(Sexp::Atom(")".into())),
        '"' => {
            let mut s = String::new();
            while let Some(&ch) = c.get(*pos) {
                *pos += 1;
                if ch == '"' {
                    if c.get(*pos) == Some(&'"') {
                        s.push('"');
                        *pos += 1;
                    } else {
                        break;
                    }
                } else {
                    s.push(ch);
                }
            }
            Some(Sexp::Str(s))
        }
        '|' => {
            let mut s = String::new();
            while let Some(&ch) = c.get(*pos) {
                *pos += 1;
                if ch == '|' {
                    break;
                }
                s.push(ch);
            }
            Some(Sexp::Atom(s))
        }
        _ => {
            let mut s = first.to_string();
            while let Some(&ch) = c.get(*pos) {
                if ch.is_whitespace() || ch == '(' || ch == ')' {
                    break;
                }
                s.push(ch);
                *pos += 1;
            }
            Some(Sexp::Atom(s))
        }
    }
}

fn mval(s: &Sexp) -> Option<MVal> {
    match s {
        Sexp::Atom(a) if a == "true" => Some(MVal::Bool(true)),
        Sexp::Atom(a) if a == "false" => Some(MVal::Bool(false)),
        Sexp::Atom(a) => value::parse_decimal(a).map(MVal::Num),
        Sexp::Str(s) => Some(MVal::Str(unescape_string(s))),
        Sexp::List(items) => match items.as_slice() {
            [Sexp::Atom(op), x] if op == "-" => match mval(x)? {
                MVal::Num(r) => Some(MVal::Num(-r)),
                _ => None,
            },
            [Sexp::Atom(op), x, y] if op == "/" => match (mval(x)?, mval(y)?) {
                (MVal::Num(a), MVal::Num(b)) if !b.is_zero() => Some(MVal::Num(a / b)),
                _ => None,
            },
            _ => None,
        },
    }
}

/// Undo z3's `\u{..}` escapes.
fn unescape_string(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("\\u{") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 3..];
        match after.find('}').and_then(|j| u32::from_str_radix(&after[..j], 16).ok().and_then(char::from_u32).map(|c| (j, c))) {
            Some((j, ch)) => {
                out.push(ch);
                rest = &after[j + 1..];
            }
            None => {
                out.push_str("\\u{");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Leaf values from the solver, and evaluation of any term on them.
#[derive(Clone)]
pub struct Model {
    leaves: HashMap<TermId, MVal>,
    memo: HashMap<TermId, Option<MVal>>,
}

impl Model {
    pub fn new(leaves: &[TermId], values: Vec<Option<MVal>>) -> Model {
        let leaves = leaves.iter().zip(values).filter_map(|(t, v)| Some((*t, v?))).collect();
        Model { leaves, memo: HashMap::new() }
    }

    pub fn bool(&mut self, terms: &Terms, t: TermId) -> Option<bool> {
        match self.eval(terms, t)? {
            MVal::Bool(b) => Some(b),
            _ => None,
        }
    }

    pub fn eval(&mut self, terms: &Terms, t: TermId) -> Option<MVal> {
        if let Some(v) = self.memo.get(&t) {
            return v.clone();
        }
        let v = match terms.node(t) {
            Node::Bool(b) => Some(MVal::Bool(*b)),
            Node::Int(n) => Some(MVal::Num(BigRational::from_integer(n.clone()))),
            Node::Real(r) => Some(MVal::Num(r.clone())),
            Node::Str(s) => Some(MVal::Str(s.clone())),
            Node::Var(_) | Node::Uf(..) => self.leaves.get(&t).cloned(),
            Node::App(op, args) => {
                let vals: Vec<Option<MVal>> = args.clone().into_iter().map(|a| self.eval(terms, a)).collect();
                apply(*op, &vals)
            }
        };
        self.memo.insert(t, v.clone());
        v
    }

    /// Evaluate `t` for display, defaulting leaves that the solver never needed to the same
    /// default values `SymFunc::witness` prints (0 / False / ""). Still returns `None` on
    /// undefined arithmetic such as division by zero.
    pub fn eval_default(&self, terms: &Terms, t: TermId) -> Option<MVal> {
        let mut memo = HashMap::new();
        self.eval_default_memo(terms, t, &mut memo)
    }

    pub fn bool_default(&self, terms: &Terms, t: TermId) -> Option<bool> {
        match self.eval_default(terms, t)? {
            MVal::Bool(b) => Some(b),
            _ => None,
        }
    }

    fn eval_default_memo(&self, terms: &Terms, t: TermId, memo: &mut HashMap<TermId, Option<MVal>>) -> Option<MVal> {
        if let Some(v) = memo.get(&t) {
            return v.clone();
        }
        let v = match terms.node(t) {
            Node::Bool(b) => Some(MVal::Bool(*b)),
            Node::Int(n) => Some(MVal::Num(BigRational::from_integer(n.clone()))),
            Node::Real(r) => Some(MVal::Num(r.clone())),
            Node::Str(s) => Some(MVal::Str(s.clone())),
            Node::Var(_) | Node::Uf(..) => self.leaves.get(&t).cloned().or_else(|| {
                Some(match terms.sort(t) {
                    Sort::Bool => MVal::Bool(false),
                    Sort::Int | Sort::Real => MVal::Num(BigRational::zero()),
                    Sort::Str => MVal::Str(String::new()),
                })
            }),
            Node::App(op, args) => {
                let vals: Vec<Option<MVal>> = args.iter().map(|a| self.eval_default_memo(terms, *a, memo)).collect();
                apply(*op, &vals)
            }
        };
        memo.insert(t, v.clone());
        v
    }
}

fn apply(op: Op, vals: &[Option<MVal>]) -> Option<MVal> {
    let num = |i: usize| match vals.get(i) {
        Some(Some(MVal::Num(r))) => Some(r.clone()),
        _ => None,
    };
    let boolean = |i: usize| match vals.get(i) {
        Some(Some(MVal::Bool(b))) => Some(*b),
        _ => None,
    };
    let string = |i: usize| match vals.get(i) {
        Some(Some(MVal::Str(s))) => Some(s.clone()),
        _ => None,
    };
    let junction = |unit: bool| {
        let bs: Vec<Option<bool>> = (0..vals.len()).map(boolean).collect();
        if bs.contains(&Some(!unit)) {
            Some(MVal::Bool(!unit))
        } else if bs.iter().all(|b| b.is_some()) {
            Some(MVal::Bool(unit))
        } else {
            None
        }
    };
    Some(match op {
        Op::Not => MVal::Bool(!boolean(0)?),
        Op::And => return junction(true),
        Op::Or => return junction(false),
        Op::Eq => MVal::Bool(vals.first()?.as_ref()? == vals.get(1)?.as_ref()?),
        Op::Ite => return if boolean(0)? { vals.get(1)?.clone() } else { vals.get(2)?.clone() },
        Op::Add => MVal::Num(num(0)? + num(1)?),
        Op::Sub => MVal::Num(num(0)? - num(1)?),
        Op::Neg => MVal::Num(-num(0)?),
        Op::Mul => MVal::Num(num(0)? * num(1)?),
        Op::Div => {
            let d = num(1)?;
            if d.is_zero() {
                return None;
            }
            MVal::Num(num(0)? / d)
        }
        Op::IntDiv => {
            let d = num(1)?;
            if d.is_zero() {
                return None;
            }
            MVal::Num((num(0)? / d).floor())
        }
        Op::Mod => {
            let (a, d) = (num(0)?, num(1)?);
            if d.is_zero() {
                return None;
            }
            MVal::Num(&a - (&a / &d).floor() * d)
        }
        Op::Lt => MVal::Bool(num(0)? < num(1)?),
        Op::Le => MVal::Bool(num(0)? <= num(1)?),
        Op::StrLt => MVal::Bool(string(0)? < string(1)?),
        Op::StrLe => MVal::Bool(string(0)? <= string(1)?),
        Op::StrLen => MVal::Num(BigRational::from_integer(string(0)?.chars().count().into())),
        Op::StrConcat => MVal::Str(string(0)? + &string(1)?),
        Op::ToReal => MVal::Num(num(0)?),
        Op::ToInt => MVal::Num(num(0)?.floor()),
    })
}

// ---------------------------------------------------------------------------------------------
// Symbolic values
// ---------------------------------------------------------------------------------------------

/// Symbolic representation of `NormValue.who` or `NormValue.consequence`, which may hold any Stone type.
#[derive(Clone, Debug)]
pub enum SymNormField {
    Absent,
    Known(Type, Val),
    Unknown,
}

#[derive(Clone, Debug)]
pub struct SymNorm {
    /// 0 = must, 1 = may, 2 = must_not
    pub kind: TermId,
    pub who: SymNormField,
    pub action: TermId,
    pub by_some: TermId,
    pub by_val: TermId,
    pub consequence: SymNormField,
    /// 0 = pending, 1 = fulfilled, 2 = breached, 3 = excused
    pub status: TermId,
}

#[derive(Clone, Debug)]
pub enum Val {
    Norm(Arc<SymNorm>),
    Prim(TermId),
    Record(Arc<Vec<Val>>),
    /// `inner` is `None` only when the value is surely `None`.
    Opt { some: TermId, inner: Option<Arc<Val>> },
    /// Items past `items.len()` are unknown, unless `exact` (then `len <= items.len()`).
    List { len: TermId, items: Arc<Vec<Val>>, exact: bool },
    Dict(Arc<Dict>),
    /// An input (or a fresh unknown value) not read yet: becomes SMT constants when forced.
    Input(Arc<Input>),
    /// Lazy `ite` of two values of one type, pushed down one level when forced.
    Ite(TermId, Arc<Val>, Arc<Val>),
    Unit,
}

/// A lazy input. `name` is its readable path (`c.magi`); `args` are dict keys it sits under.
#[derive(Debug)]
pub struct Input {
    pub name: String,
    pub args: Vec<TermId>,
    pub ty: Type,
    /// The input exists: false for the value of an absent optional, the items of an empty list
    /// or a missing dict key. Its record invariants hold only where it exists.
    pub present: TermId,
}

#[derive(Debug)]
pub enum Dict {
    Empty,
    /// A dict literal: key terms and values; a later equal key wins.
    Entries(Vec<(TermId, Val)>),
    /// `name.has(args, key)` and the value `name[](args, key)`.
    Input { name: String, args: Vec<TermId>, key: Type, val: Type, present: TermId },
    Ite(TermId, Arc<Dict>, Arc<Dict>),
}

/// Run-time errors the checker looks for (codes match `eval.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    Division,
    MissingKey,
    Index,
    Assert,
    Empty,
    Date,
    Range,
    /// A call that can break the callee's `assume` (a precondition).
    Precondition,
    Gap,
    Conflict,
    Constant,
    UnencodedCall,
    /// A call to a function not in force at `today()` (eval's `repealed`).
    Repealed,
    /// A record built in code that can break an invariant of its class.
    Invariant,
}

impl ErrorKind {
    pub fn code(self) -> &'static str {
        match self {
            ErrorKind::Division => "division",
            ErrorKind::MissingKey | ErrorKind::Index => "missing-key",
            ErrorKind::Assert => "assert",
            ErrorKind::Empty => "empty",
            ErrorKind::Date => "date",
            ErrorKind::Range => "range",
            ErrorKind::Precondition => "precondition",
            ErrorKind::Gap => "gap",
            ErrorKind::Conflict => "conflict",
            ErrorKind::Constant => "constant",
            ErrorKind::UnencodedCall => "call",
            ErrorKind::Repealed => "repealed-reference",
            ErrorKind::Invariant => "invariant",
        }
    }
}

/// Structured explanation data attached to an error site, rendered against Z3's witness model.
#[derive(Clone, Debug)]
pub enum SiteDetail {
    Condition(CondExplain),
    Precondition {
        callee: FuncId,
        args: Vec<(String, Val, Type)>,
        cond: CondExplain,
    },
    Invariant {
        record: RecordId,
        fields: Vec<(String, Val, Type)>,
        cond: CondExplain,
    },
    Division {
        expr_text: String,
        lhs: Val,
        lhs_ty: Type,
        rhs_text: String,
        rhs: Val,
        rhs_ty: Type,
    },
    MissingKey {
        dict_text: String,
        key_text: String,
        key: Val,
        key_ty: Type,
        known_keys: Option<Vec<(TermId, Type)>>,
    },
    Index {
        list_text: String,
        index_text: String,
        index: TermId,
        len: TermId,
    },
    Empty {
        op: &'static str,
        filtered: bool,
        source_len: Option<TermId>,
    },
    DateInvalid {
        y: TermId,
        m: TermId,
        d: TermId,
    },
    DateShift {
        op: &'static str,
        base: TermId,
        delta: TermId,
    },
    Range {
        op: &'static str,
        values: Vec<(String, TermId)>,
    },
    Repealed {
        callee: FuncId,
        repeals: Vec<(FuncId, TermId)>,
    },
    RuleGroup {
        func: FuncId,
        is_conflict: bool,
        args: Vec<(String, Val, Type)>,
        rules: Vec<RuleSite>,
        ret: Type,
    },
    Constant {
        id: ConstId,
    },
}

/// Tree capturing the structure and symbolic values of a boolean condition (`assert`, `assume`,
/// class `invariant`, or rule condition) so a failure shows which comparison failed and why.
#[derive(Clone, Debug)]
pub enum CondExplain {
    And { lhs: Box<CondExplain>, rhs: Box<CondExplain>, lhs_val: TermId },
    Or { lhs: Box<CondExplain>, rhs: Box<CondExplain> },
    Not { text: String, inner: Box<CondExplain>, inner_val: TermId },
    Cmp {
        op: BinOp,
        lhs_text: String,
        lhs: Val,
        lhs_ty: Type,
        lhs_subs: Vec<SubExplain>,
        rhs_text: String,
        rhs: Val,
        rhs_ty: Type,
        rhs_subs: Vec<SubExplain>,
    },
    In {
        x_text: String,
        x: Val,
        x_ty: Type,
        xs_text: String,
        xs: Val,
        xs_ty: Type,
    },
    All {
        text: String,
        items: Vec<AllItem>,
    },
    Atom {
        text: String,
        val: TermId,
        callee: Option<Box<CallExplain>>,
    },
}

#[derive(Clone, Debug)]
pub struct AllItem {
    pub bindings: Vec<(String, Val, Type)>,
    pub active: TermId,
    pub elem_val: TermId,
    pub elem: CondExplain,
}

#[derive(Clone, Debug)]
pub struct SubExplain {
    pub text: String,
    pub val: Val,
    pub ty: Type,
    pub callee: Option<CallExplain>,
}

#[derive(Clone, Debug, Default)]
pub struct CallExplain {
    pub rules: Vec<RuleSummary>,
    pub subs: Vec<(TermId, String, Val, Type)>,
    pub conds: Vec<(TermId, CondExplain)>,
}

#[derive(Clone, Debug)]
pub struct RuleSummary {
    pub cite: String,
    pub quote: Option<String>,
    pub remaining: TermId,
}

/// A reachable error, with its guard.
pub struct Site {
    pub kind: ErrorKind,
    pub span: Span,
    /// For `Precondition`: the callee and its `assume`. For `Repealed`: the callee and its `@in_force`.
    pub precondition: Option<(FuncId, Span)>,
    /// For `Invariant`: the record and its `assume`.
    pub invariant: Option<(RecordId, Span)>,
    /// Optional `Text` message attached to `assert`/`assume`/invariant.
    pub message: Option<TermId>,
    pub guard: TermId,
    /// The function whose body holds the site (the caller, for a precondition): its `@expect`s
    /// accept the site when a property reaches it (docs/spec.md section 9).
    pub owner: Option<FuncId>,
    /// Also report this site as a standalone finding outside a property.
    pub report: bool,
    /// Structured values for explaining why this site failed on a witness.
    pub detail: Option<SiteDetail>,
}

/// The `@expect` that accepts an error a property can reach (docs/spec.md section 9, "Flaws in
/// the law you call"): the property's own, else one of the function whose body holds the error.
/// The solver's own approximations (`call`) and the property's asserts are never accepted.
pub fn accepting<'p>(program: &'p Program, property: FuncId, site: &Site) -> Option<&'p crate::ir::Expect> {
    if site.kind == ErrorKind::UnencodedCall || (site.report && site.kind == ErrorKind::Assert) {
        return None;
    }
    let code = site.kind.code();
    let find = |f: FuncId| program.func(f).expects.iter().find(|e| e.kind == code);
    find(property).or_else(|| site.owner.and_then(find))
}

/// A rule group in the analyzed function's own body.
pub struct GroupSite {
    pub span: Span,
    pub ret: Type,
    pub rules: Vec<RuleSite>,
    /// Reached and no rule applies (no `else`).
    pub gap: TermId,
    /// Reached and every applicable rule is beaten, or two remaining rules give different values.
    pub conflict: TermId,
    /// Only approximations before the bodies can affect applicability.
    pub condition_approximations: usize,
}

#[derive(Clone, Debug)]
pub struct RuleSite {
    pub cite: String,
    pub quote: Option<String>,
    pub span: Span,
    pub is_else: bool,
    /// Indices into `GroupSite::rules` of the rules this rule beats.
    pub beats: Vec<usize>,
    /// Group reached and the condition holds (for the `else` rule: no other rule applies).
    pub applicable: TermId,
    /// Group reached and the rule survives `beats`.
    pub remaining: TermId,
    pub value: Option<Val>,
    pub beaters: Vec<String>,
    /// Every rule that can beat this one was added by another function (`@amends`): if it never
    /// wins, it is `void`, not `dead-rule`.
    pub beaten_by_amendments: bool,
    pub cond_text: Option<String>,
    pub cond_explain: Option<CondExplain>,
}

/// A place where the encoding used a fresh value instead of the exact one.
pub struct Approx {
    pub reached: TermId,
    pub reason: String,
}

/// A dict lookup, kept to show dicts in witnesses.
pub struct Lookup {
    pub dict: String,
    pub args: Vec<TermId>,
    pub key: TermId,
    pub has: TermId,
}

pub struct Config {
    /// Calls of one function on the inline stack before its result becomes unknown.
    pub unroll: u32,
    /// Symbolic items per list.
    pub list_items: u32,
    /// `today()` fixed (`stone check --at`), else a symbolic fact date.
    pub today: Option<i64>,
}

/// Name of the symbolic `today()`; parentheses keep it apart from parameter names.
pub const TODAY: &str = "today()";

/// Recorded states along a state-machine check (base case, induction step, or bounded trace).
#[derive(Clone, Debug)]
pub struct SymTrace {
    pub init_name: String,
    pub state_name: String,
    pub event_name: String,
    pub ctx_count: usize,
    pub state_ty: Type,
    pub event_ty: Type,
    /// Step `0..=d`: `(event_val_for_step_gt_0, state_val)`.
    pub steps: Vec<(Option<Val>, Val)>,
    /// True for an induction step (`steps = [(None, pre_state), (Some(ev), post_state)]`).
    pub is_induction: bool,
}

/// One function compiled with its parameters as symbolic inputs.
pub struct SymFunc {
    currency: char,
    pub terms: Terms,
    pub params: Vec<(String, Type)>,
    pub sites: Vec<Site>,
    pub groups: Vec<GroupSite>,
    pub approx: Vec<Approx>,
    pub lookups: Vec<Lookup>,
    /// Domain constraints of the inputs (enum ranges, date range, list lengths).
    pub axioms: Vec<TermId>,
    /// Axioms that hold for any input: a query needs one only when it reads what it is about.
    pub definitions: Vec<Definition>,
    pub list_items: u32,
    pub trace: Option<SymTrace>,
}

/// An axiom that only defines fresh values (the year, month and day of a date) or states a fact
/// that follows from such definitions. Any value of the inputs satisfies it, so a query that
/// never reads `about` can leave it out without changing its answer.
pub struct Definition {
    pub about: Vec<TermId>,
    pub axiom: TermId,
}

/// Deepest inline nesting of any calls.
const MAX_INLINE: usize = 64;
/// Deepest nesting `==` compares before it gives up.
const MAX_EQ_DEPTH: u32 = 8;
/// Deepest nesting of inputs whose invariants are assumed (a record type can hold itself through `Optional`).
const MAX_INVARIANT_DEPTH: u32 = 4;
/// Longest `range` with constant bounds built item by item.
const EXACT_RANGE: usize = 64;
/// Same limits as `eval.rs`.
const MAX_RANGE: usize = 1_000_000;
/// z3 strings hold code points up to U+2FFFF.
const MAX_Z3_CHAR: u32 = 0x2FFFF;

fn min_date() -> i64 {
    value::days_from_civil(-value::MAX_YEAR, 1, 1)
}

fn max_date() -> i64 {
    value::days_from_civil(value::MAX_YEAR, 12, 31)
}

pub fn sort_of(ty: &Type) -> Sort {
    match ty {
        Type::Bool => Sort::Bool,
        Type::Number | Type::Money | Type::Percent => Sort::Real,
        Type::Text => Sort::Str,
        _ => Sort::Int,
    }
}

/// Compile `func` with its parameters as unconstrained inputs.
pub fn compile(program: &Program, func: FuncId, cfg: &Config) -> SymFunc {
    let f = program.func(func);
    let mut cx = Ctx::new(program, cfg);
    let mut env = vec![None; f.locals.len()];
    let mut params = Vec::new();
    for &p in &f.params {
        let local = f.local(p);
        let present = cx.tt();
        env[p.0 as usize] = Some(Val::Input(Arc::new(Input { name: local.name.clone(), args: vec![], ty: local.ty.clone(), present })));
        params.push((local.name.clone(), local.ty.clone()));
    }
    cx.frames.push(Frame::new(Some(func), &f.locals, f.span, env, true));
    // A function (one version) is analyzed while it is in force, like an `assume` at its start.
    if !f.in_force.always() {
        let ok = cx.repeals_ok(func, f.span);
        let window = cx.window_holds(&f.in_force);
        let in_force = cx.t.and([ok, window]);
        let out = cx.t.not(in_force);
        cx.add_err(out);
    }
    let tt = cx.t.bool(true);
    cx.scoped(tt, &f.ret, |cx| cx.block(&f.body));
    cx.finish(params, None)
}

/// Compile a constant's expression, to find its errors (spec section 2: evaluated at build time).
pub fn compile_const(program: &Program, id: ConstId, cfg: &Config) -> SymFunc {
    let info = program.const_(id);
    let mut cx = Ctx::new(program, cfg);
    cx.frames.push(Frame::new(None, &[], info.span, vec![], true));
    let tt = cx.t.bool(true);
    cx.scoped(tt, &info.ty, |cx| {
        let v = cx.expr(&info.value);
        cx.ret(v);
    });
    cx.finish(vec![], None)
}

/// Compile a bounded trace of exact length `depth` (0 = base case `init`) for `@invariant` function `inv_id`.
pub fn compile_invariant_bmc(program: &Program, inv_id: FuncId, depth: u32, cfg: &Config) -> SymFunc {
    let inv = program.func(inv_id);
    let spec = inv.invariant.as_ref().expect("compile_invariant_bmc called on non-invariant");
    let init_fn = program.func(spec.init);
    let step_fn = program.func(spec.step);
    let m = init_fn.params.len();
    let state_ty = init_fn.ret.clone();
    let ev_param = step_fn.local(*step_fn.params.last().expect("step has event param"));
    let ev_name = ev_param.name.clone();
    let ev_ty = ev_param.ty.clone();

    let mut cx = Ctx::new(program, cfg);
    // Top-level inputs always exist.
    let top = cx.tt();
    let mut params = Vec::new();
    let mut ctx_vals = Vec::with_capacity(m);
    for &p in &inv.params[..m] {
        let local = inv.local(p);
        ctx_vals.push(Val::Input(Arc::new(Input { name: local.name.clone(), args: vec![], ty: local.ty.clone(), present: top })));
        params.push((local.name.clone(), local.ty.clone()));
    }
    let mut ev_vals = Vec::with_capacity(depth as usize);
    for i in 1..=depth {
        // Reserved `$`-prefixed name cannot collide with any Stone identifier, while staying
        // non-`!`-prefixed so external event Money inputs still use whole-cent encoding.
        let name = format!("$ev.{i}");
        ev_vals.push(Val::Input(Arc::new(Input { name: name.clone(), args: vec![], ty: ev_ty.clone(), present: top })));
        params.push((name, ev_ty.clone()));
    }

    let mut env = vec![None; inv.locals.len()];
    for (i, v) in ctx_vals.iter().enumerate() {
        env[inv.params[i].0 as usize] = Some(v.clone());
    }
    cx.frames.push(Frame::new(Some(inv_id), &inv.locals, inv.span, env, true));
    if !inv.in_force.always() {
        let ok = cx.repeals_ok(inv_id, inv.span);
        let window = cx.window_holds(&inv.in_force);
        let in_force = cx.t.and([ok, window]);
        let out = cx.t.not(in_force);
        cx.add_err(out);
    }

    let tt = cx.t.bool(true);
    let mut steps = Vec::with_capacity(depth as usize + 1);
    cx.scoped(tt, &Type::Unit, |cx| {
        for v in &ctx_vals {
            cx.assume_input_invariants(v);
        }
        for ev in &ev_vals {
            cx.assume_input_invariants(ev);
        }
        // Apply leading context-only `assume`s of `inv` before running `init`/`step`.
        cx.apply_context_assumes(inv_id);
        let s0 = cx.call_vals(spec.init, ctx_vals.clone(), &state_ty, spec.span, true);
        steps.push((None, s0.clone()));
        let mut cur = s0;
        for ev in ev_vals {
            let mut args = ctx_vals.clone();
            args.push(cur);
            args.push(ev.clone());
            let next = cx.call_vals(spec.step, args, &state_ty, spec.span, true);
            steps.push((Some(ev), next.clone()));
            cur = next;
        }
        let state_local = inv.params[m];
        cx.bind(state_local, cur);
        cx.block(&inv.body);
    });
    let trace = SymTrace {
        init_name: init_fn.name.clone(),
        state_name: inv.local(inv.params[m]).name.clone(),
        event_name: ev_name,
        ctx_count: m,
        state_ty,
        event_ty: ev_ty,
        steps,
        is_induction: false,
    };
    cx.finish(params, Some(trace))
}

/// Compile the inductive step `Inv(c, s) => Inv(c, step(c, s, ev))` for `@invariant` function `inv_id`.
pub fn compile_invariant_step(program: &Program, inv_id: FuncId, cfg: &Config) -> SymFunc {
    let inv = program.func(inv_id);
    let spec = inv.invariant.as_ref().expect("compile_invariant_step called on non-invariant");
    let init_fn = program.func(spec.init);
    let step_fn = program.func(spec.step);
    let m = init_fn.params.len();
    let state_ty = init_fn.ret.clone();
    let state_param = inv.local(inv.params[m]);
    let ev_param = step_fn.local(*step_fn.params.last().expect("step has event param"));
    let ev_display_name = ev_param.name.clone();
    let ev_ty = ev_param.ty.clone();

    let mut cx = Ctx::new(program, cfg);
    // Top-level inputs always exist.
    let top = cx.tt();
    let mut params = Vec::new();
    let mut ctx_vals = Vec::with_capacity(m);
    for &p in &inv.params[..m] {
        let local = inv.local(p);
        ctx_vals.push(Val::Input(Arc::new(Input { name: local.name.clone(), args: vec![], ty: local.ty.clone(), present: top })));
        params.push((local.name.clone(), local.ty.clone()));
    }
    // Pre-state uses `!`-prefixed internal name so computed Money fields (which can be fractional
    // cents) use exact rational encoding instead of external whole-cent input encoding.
    let s_val = Val::Input(Arc::new(Input { name: "!state".into(), args: vec![], ty: state_ty.clone(), present: top }));
    params.push(("!state".into(), state_ty.clone()));
    // External event uses reserved `$`-prefixed name: cannot collide with context params, keeps
    // whole-cent Money encoding for external events.
    let ev_val = Val::Input(Arc::new(Input { name: "$ev".into(), args: vec![], ty: ev_ty.clone(), present: top }));
    params.push(("$ev".into(), ev_ty.clone()));

    let mut env = vec![None; inv.locals.len()];
    for (i, v) in ctx_vals.iter().enumerate() {
        env[inv.params[i].0 as usize] = Some(v.clone());
    }
    env[inv.params[m].0 as usize] = Some(s_val.clone());
    cx.frames.push(Frame::new(Some(inv_id), &inv.locals, inv.span, env, true));
    if !inv.in_force.always() {
        let ok = cx.repeals_ok(inv_id, inv.span);
        let window = cx.window_holds(&inv.in_force);
        let in_force = cx.t.and([ok, window]);
        let out = cx.t.not(in_force);
        cx.add_err(out);
    }

    let tt = cx.t.bool(true);
    let mut s_next_out = cx.default(&state_ty);
    cx.scoped(tt, &Type::Unit, |cx| {
        for v in &ctx_vals {
            cx.assume_input_invariants(v);
        }
        cx.assume_input_invariants(&s_val);
        cx.assume_input_invariants(&ev_val);

        // 1. Apply leading context-only `assume`s of `inv`, then evaluate `init(c)` via normal
        //    version dispatch (discarding its returned state and sites; base case reports any
        //    init errors) so the active version's preconditions and `@in_force` window restrict `c`.
        cx.apply_context_assumes(inv_id);
        let init_sites = cx.sites.len();
        let init_groups = cx.groups.len();
        let _ = cx.call_vals(spec.init, ctx_vals.clone(), &state_ty, spec.span, true);
        cx.sites.truncate(init_sites);
        cx.groups.truncate(init_groups);

        // 2. Hypothesis pass: assume `Inv(c, s)` holds in the pre-state `s`.
        let saved_err = cx.err;
        let saved_path = cx.path;
        let sites_len = cx.sites.len();
        let groups_len = cx.groups.len();
        cx.err = cx.ff();
        let no_saved_err = cx.t.not(saved_err);
        let hyp_path = cx.t.and([saved_path, no_saved_err]);
        cx.scoped(hyp_path, &Type::Unit, |cx| cx.block(&inv.body));
        // Keep pre-states with accepted flaws. Start from `err` so tentative errors stay weakened.
        let accepted = cx.t.or(cx.sites[sites_len..].iter().filter(|s| accepting(program, inv_id, s).is_some()).map(|s| s.guard));
        let not_accepted = cx.t.not(accepted);
        let hyp_failed = cx.t.and([cx.err, not_accepted]);
        cx.sites.truncate(sites_len);
        cx.groups.truncate(groups_len);
        cx.path = saved_path;
        cx.err = cx.t.or([saved_err, hyp_failed]);

        // 3. Take one step `s_next = step(c, s, ev)` (admissible events satisfy `step`'s own `assume`s).
        let mut step_args = ctx_vals.clone();
        step_args.push(s_val.clone());
        step_args.push(ev_val.clone());
        let s_next = cx.call_vals(spec.step, step_args, &state_ty, spec.span, true);
        s_next_out = s_next.clone();

        // 4. Reset root locals to `(c, s_next)` and check `Inv(c, s_next)`.
        let mut next_env = vec![None; inv.locals.len()];
        for (i, v) in ctx_vals.iter().enumerate() {
            next_env[inv.params[i].0 as usize] = Some(v.clone());
        }
        next_env[inv.params[m].0 as usize] = Some(s_next);
        cx.frame().env = next_env;
        cx.block(&inv.body);
    });
    let trace = SymTrace {
        init_name: init_fn.name.clone(),
        state_name: state_param.name.clone(),
        event_name: ev_display_name,
        ctx_count: m,
        state_ty,
        event_ty: ev_ty,
        steps: vec![(None, s_val), (Some(ev_val), s_next_out)],
        is_induction: true,
    };
    cx.finish(params, Some(trace))
}

impl Ctx<'_> {
    fn finish(self, params: Vec<(String, Type)>, trace: Option<SymTrace>) -> SymFunc {
        let mut cx = self;
        cx.calendar_order();
        SymFunc {
            currency: cx.frames.first().map_or('$', |f| cx.program.currency(f.call.file)),
            terms: cx.t,
            params,
            sites: cx.sites,
            groups: cx.groups,
            approx: cx.approx,
            lookups: cx.lookups,
            axioms: cx.axioms,
            definitions: cx.definitions,
            list_items: cx.cfg.list_items,
            trace,
        }
    }
}

struct SymIter {
    len: TermId,
    slots: Vec<Vec<(LocalId, Val)>>,
    stand_in: Vec<(LocalId, Type)>,
    exact: bool,
    past_reason: String,
}

struct Scope {
    /// Disjunction of the guards of the returns so far.
    ret: TermId,
    returns: Vec<(TermId, Val)>,
}

struct Frame<'p> {
    /// `None` for a constant's expression or a record invariant.
    func: Option<FuncId>,
    locals: &'p [crate::ir::Local],
    /// The call expression that inlined this frame (the function's own span for the root).
    call: Span,
    env: Vec<Option<Val>>,
    /// Index of the rule currently being evaluated in `func`'s rule group (for `prior`).
    rule_index: Option<usize>,
    /// When true, `assume` statements in this frame act as guards (unreported execution stop)
    /// rather than caller precondition obligations.
    assume_as_guard: bool,
    /// When set, records 1-level callee sub-values, rule summaries, or returned bool condition.
    capture: Option<CallExplain>,
    /// For root frames: direct sub-values of bound locals (`s = c - o`), so `assert s >= 0`
    /// can show `c` and `o`.
    local_subs: HashMap<LocalId, CallExplain>,
}

impl<'p> Frame<'p> {
    fn new(func: Option<FuncId>, locals: &'p [crate::ir::Local], call: Span, env: Vec<Option<Val>>, assume_as_guard: bool) -> Frame<'p> {
        Frame { func, locals, call, env, rule_index: None, assume_as_guard, capture: None, local_subs: HashMap::new() }
    }
}

struct Ctx<'p> {
    program: &'p Program,
    cfg: &'p Config,
    t: Terms,
    /// Branch conditions of the current point (scopes start from the `live` condition).
    path: TermId,
    /// Disjunction of every error guard so far.
    err: TermId,
    scopes: Vec<Scope>,
    frames: Vec<Frame<'p>>,
    sites: Vec<Site>,
    groups: Vec<GroupSite>,
    approx: Vec<Approx>,
    lookups: Vec<Lookup>,
    axioms: Vec<TermId>,
    definitions: Vec<Definition>,
    calendar: HashMap<TermId, (TermId, TermId, TermId)>,
    /// Input dates and `today()`: their year is known to be a fact year.
    fact_dates: HashSet<TermId>,
    consts: HashMap<ConstId, (Val, TermId)>,
    consts_running: HashSet<ConstId>,
    in_const: u32,
    /// Inside the stand-in for list items past the encoded ones: errors may or may not happen.
    tentative: u32,
    fresh: u32,
    /// Inputs (name and dict keys) whose record invariants are already axioms.
    invariants_assumed: HashSet<(String, Vec<TermId>)>,
    invariant_depth: u32,
    /// When true, the next `inline` captures 1-level sub-values / rule summaries into `last_capture`.
    capture_next: bool,
    last_capture: Option<CallExplain>,
}

impl<'p> Ctx<'p> {
    fn new(program: &'p Program, cfg: &'p Config) -> Ctx<'p> {
        let mut t = Terms::default();
        let tt = t.bool(true);
        let ff = t.bool(false);
        Ctx {
            program,
            cfg,
            t,
            path: tt,
            err: ff,
            scopes: vec![],
            frames: vec![],
            sites: vec![],
            groups: vec![],
            approx: vec![],
            lookups: vec![],
            axioms: vec![],
            definitions: vec![],
            calendar: HashMap::new(),
            fact_dates: HashSet::new(),
            consts: HashMap::new(),
            consts_running: HashSet::new(),
            in_const: 0,
            tentative: 0,
            fresh: 0,
            invariants_assumed: HashSet::new(),
            invariant_depth: 0,
            capture_next: false,
            last_capture: None,
        }
    }

    fn fmt(&self, e: &Expr) -> String {
        let locals = self.frames.last().map_or(&[][..], |f| f.locals);
        let cur = self.frames.last().map_or('$', |f| self.program.currency(f.call.file));
        crate::ir::format_expr(self.program, locals, cur, e)
    }

    fn fmt_bin(&self, op: BinOp, lhs: &Expr, rhs: &Expr) -> String {
        let locals = self.frames.last().map_or(&[][..], |f| f.locals);
        let cur = self.frames.last().map_or('$', |f| self.program.currency(f.call.file));
        crate::ir::format_binary(self.program, locals, cur, op, lhs, rhs)
    }

    fn tt(&mut self) -> TermId {
        self.t.bool(true)
    }

    fn ff(&mut self) -> TermId {
        self.t.bool(false)
    }

    /// Number of inlined callee function frames above the root frame (record invariant frames do not add a call level).
    fn call_depth(&self) -> usize {
        self.frames.iter().skip(1).filter(|f| f.func.is_some()).count()
    }

    /// The function of the frame `skip` frames below the innermost function frame.
    fn owner(&self, skip: usize) -> Option<FuncId> {
        self.frames.iter().rev().filter_map(|f| f.func).nth(skip)
    }

    /// Sites and groups are recorded only for the analyzed function's own body (and record invariants checked directly inside it).
    fn root(&self) -> bool {
        self.call_depth() == 0 && self.in_const == 0
    }

    fn checking(&self) -> bool {
        self.frames.first().and_then(|f| f.func).is_some_and(|id| self.program.func(id).is_property())
    }

    /// The current point runs: branch path, no error so far, no return yet.
    fn live(&mut self) -> TermId {
        let ret = match self.scopes.last() {
            Some(s) => s.ret,
            None => self.ff(),
        };
        let ne = self.t.not(self.err);
        let nr = self.t.not(ret);
        self.t.and([self.path, ne, nr])
    }

    fn fail_detail(&mut self, kind: ErrorKind, span: Span, cond: TermId, detail: SiteDetail) {
        self.fail_at(kind, span, cond, None, None, Some(detail));
    }

    fn fail_at(&mut self, kind: ErrorKind, span: Span, cond: TermId, invariant: Option<(RecordId, Span)>, message: Option<TermId>, detail: Option<SiteDetail>) {
        let live = self.live();
        let guard = self.t.and([live, cond]);
        if self.t.as_bool(guard) == Some(false) {
            return;
        }
        if self.root() || (self.checking() && self.in_const == 0) {
            let owner = self.owner(0);
            self.sites.push(Site { kind, span, precondition: None, invariant, message, guard, owner, report: self.root(), detail });
        }
        self.add_err(guard);
    }

    /// Stop execution where `guard` holds. In tentative code an error may or may not happen, so
    /// paths go on either way (keeping both is the over-approximation).
    fn add_err(&mut self, guard: TermId) {
        let guard = if self.tentative > 0 {
            let maybe = self.fresh_prim(&Type::Bool);
            self.t.and([guard, maybe])
        } else {
            guard
        };
        self.err = self.t.or([self.err, guard]);
    }

    fn approx(&mut self, cond: TermId, reason: &str) {
        let live = self.live();
        let reached = self.t.and([live, cond]);
        if self.t.as_bool(reached) != Some(false) {
            self.approx.push(Approx { reached, reason: reason.to_string() });
        }
    }

    fn fresh(&mut self, ty: &Type) -> Val {
        let present = self.live();
        self.fresh_under(present, ty)
    }

    fn fresh_under(&mut self, present: TermId, ty: &Type) -> Val {
        self.fresh += 1;
        Val::Input(Arc::new(Input { name: format!("!{}", self.fresh), args: vec![], ty: ty.clone(), present }))
    }

    /// A fresh value standing for one the encoding does not compute exactly.
    fn unknown(&mut self, ty: &Type, reason: &str) -> Val {
        let tt = self.tt();
        self.approx(tt, reason);
        self.fresh(ty)
    }

    fn fresh_prim(&mut self, ty: &Type) -> TermId {
        self.fresh += 1;
        let name = format!("!{}", self.fresh);
        self.leaf(&name, &[], ty)
    }

    fn frame(&mut self) -> &mut Frame<'p> {
        self.frames.last_mut().expect("compile pushes the root frame")
    }

    fn bind(&mut self, local: LocalId, v: Val) {
        let env = &mut self.frame().env;
        let i = local.0 as usize;
        if i >= env.len() {
            env.resize(i + 1, None);
        }
        env[i] = Some(v);
    }

    fn local_type(&mut self, local: LocalId) -> Type {
        let Some(func) = self.frame().func else { return Type::Unit };
        self.program.func(func).locals.get(local.0 as usize).map_or(Type::Unit, |l| l.ty.clone())
    }

    /// Run `body` in a new return scope entered when `cond` holds; its value merges the returns.
    fn scoped(&mut self, cond: TermId, ty: &Type, body: impl FnOnce(&mut Self)) -> (Val, TermId) {
        let saved = self.path;
        let live = self.live();
        self.path = self.t.and([live, cond]);
        let ff = self.ff();
        self.scopes.push(Scope { ret: ff, returns: vec![] });
        body(self);
        let scope = self.scopes.pop().expect("pushed above");
        self.path = saved;
        let mut returns = scope.returns.into_iter().rev();
        let Some((_, mut v)) = returns.next() else { return (self.default(ty), scope.ret) };
        for (g, r) in returns {
            v = self.merge(g, r, v);
        }
        (v, scope.ret)
    }

    fn ret(&mut self, v: Val) {
        let g = self.live();
        if self.t.as_bool(g) == Some(false) {
            return;
        }
        let scope_ret = self.scopes.last().map(|s| s.ret);
        if let Some(r) = scope_ret {
            let r = self.t.or([r, g]);
            if let Some(scope) = self.scopes.last_mut() {
                scope.ret = r;
                scope.returns.push((g, v));
            }
        }
    }

    // ---- statements ----

    fn block(&mut self, stmts: &[Stmt]) {
        for s in stmts {
            let live = self.live();
            if self.t.as_bool(live) == Some(false) {
                break;
            }
            self.stmt(s);
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Let { local, value } => {
                let (v, sub_cap) = if self.root() && self.checking() {
                    let (v, subs) = self.eval_val_explain(value, 0);
                    let live = self.live();
                    let cap = if !subs.is_empty() {
                        let mut c = CallExplain::default();
                        for sub in subs {
                            if let Some(inner) = sub.callee {
                                c.rules.extend(inner.rules);
                                c.subs.extend(inner.subs);
                                c.conds.extend(inner.conds);
                            } else {
                                c.subs.push((live, sub.text, sub.val, sub.ty));
                            }
                        }
                        Some(c)
                    } else {
                        None
                    };
                    (v, cap)
                } else {
                    (self.expr(value), None)
                };
                self.bind(*local, v.clone());
                if let Some(cap) = sub_cap {
                    self.frame().local_subs.insert(*local, cap);
                }
                if self.frame().capture.is_some() {
                    let live = self.live();
                    let name = self.frame().locals.get(local.0 as usize).map(|l| l.name.clone());
                    if let Some(name) = name
                        && let Some(cap) = self.frame().capture.as_mut()
                    {
                        cap.subs.push((live, name, v, value.ty.clone()));
                    }
                }
            }
            Stmt::Return(e) => {
                let live = self.live();
                if self.frame().capture.is_some() {
                    if e.ty == Type::Bool {
                        let (t, ex) = self.eval_cond_explain(e, 1);
                        if let Some(cap) = self.frame().capture.as_mut() {
                            cap.conds.push((live, ex));
                        }
                        self.ret(Val::Prim(t));
                    } else {
                        let has_locals = self.frame().capture.as_ref().is_some_and(|c| !c.subs.is_empty());
                        if !has_locals {
                            let (v, subs) = self.eval_val_explain(e, 1);
                            if let Some(cap) = self.frame().capture.as_mut() {
                                for sub in subs {
                                    cap.subs.push((live, sub.text, sub.val, sub.ty));
                                }
                            }
                            self.ret(v);
                        } else {
                            let v = self.expr(e);
                            self.ret(v);
                        }
                    }
                } else {
                    let v = self.expr(e);
                    self.ret(v);
                }
            }
            Stmt::If { cond, then, else_ } => {
                let c = self.prim(cond);
                let p = self.path;
                let env0 = self.frame().env.clone();
                self.path = self.t.and([p, c]);
                self.block(then);
                let env_t = std::mem::replace(&mut self.frame().env, env0);
                let nc = self.t.not(c);
                self.path = self.t.and([p, nc]);
                self.block(else_);
                let env_e = std::mem::take(&mut self.frame().env);
                self.path = p;
                let env = self.merge_env(c, env_t, env_e);
                self.frame().env = env;
            }
            Stmt::Match { scrutinee, arms, .. } => {
                let v = self.expr(scrutinee);
                let v = self.force(&v);
                let p = self.path;
                let env0 = self.frame().env.clone();
                let mut taken = self.ff();
                let mut branches = Vec::new();
                for arm in arms {
                    self.frame().env = env0.clone();
                    let hits: Vec<_> = arm.patterns.iter().map(|pat| self.pattern(pat, &v)).collect();
                    let hit = self.t.or(hits);
                    let not_taken = self.t.not(taken);
                    let g = self.t.and([not_taken, hit]);
                    self.path = self.t.and([p, g]);
                    self.block(&arm.body);
                    branches.push((g, std::mem::take(&mut self.frame().env)));
                    taken = self.t.or([taken, hit]);
                }
                self.path = p;
                let mut env = env0;
                for (g, e) in branches.into_iter().rev() {
                    env = self.merge_env(g, e, env);
                }
                self.frame().env = env;
            }
            Stmt::Rules(group) => self.rules(group),
            Stmt::Assert { cond, message, span } => {
                let (c, detail) = if self.root() || (self.checking() && self.in_const == 0) {
                    let (c, ex) = self.eval_cond_explain(cond, 0);
                    (c, Some(SiteDetail::Condition(ex)))
                } else {
                    (self.prim(cond), None)
                };
                let nc = self.t.not(c);
                let msg = message.as_ref().and_then(|m| {
                    let live = self.live();
                    let fail_path = self.t.and([live, nc]);
                    if self.t.as_bool(fail_path) == Some(false) {
                        return None;
                    }
                    let p = self.path;
                    self.path = fail_path;
                    let t = self.prim(m);
                    self.path = p;
                    Some(t)
                });
                self.fail_at(ErrorKind::Assert, *span, nc, None, msg, detail);
            }
            Stmt::Assume { cond, message, span } => {
                let before = self.err;
                let is_guard = self.frames.last().is_some_and(|f| f.assume_as_guard);
                let depth = self.call_depth();
                let record_pre = !is_guard
                    && (depth == 1 || (depth > 1 && self.checking()))
                    && self.in_const == 0
                    && self.frames.last().and_then(|f| f.func).is_some();
                let (c, cond_ex) = if record_pre {
                    let (c, ex) = self.eval_cond_explain(cond, 0);
                    (c, Some(ex))
                } else {
                    (self.prim(cond), None)
                };
                let live = self.live();
                let nc = self.t.not(c);
                let guard = self.t.and([live, nc]);
                // In the analyzed function (or direct `init`/`step`/`inv` guard frames) an `assume`
                // restricts the inputs (execution stops, unreported). In a callee it is a call obligation.
                if record_pre
                    && let Some(frame) = self.frames.last()
                    && let Some(callee) = frame.func
                {
                    let call = frame.call;
                    let callee_fn = self.program.func(callee);
                    let args: Vec<(String, Val, Type)> = callee_fn
                        .params
                        .iter()
                        .filter_map(|p| {
                            let local = callee_fn.local(*p);
                            let v = frame.env.get(p.0 as usize).and_then(|x| x.clone())?;
                            Some((local.name.clone(), v, local.ty.clone()))
                        })
                        .collect();
                    let msg = message.as_ref().and_then(|m| {
                        if self.t.as_bool(guard) == Some(false) {
                            return None;
                        }
                        let p = self.path;
                        self.path = guard;
                        let t = self.prim(m);
                        self.path = p;
                        Some(t)
                    });
                    // In a property, errors inside the condition have their own sites, which an
                    // `@expect` can accept; elsewhere they count as a broken precondition.
                    let failed = if self.checking() {
                        guard
                    } else {
                        let no_previous_error = self.t.not(before);
                        let evaluation_error = self.t.and([no_previous_error, self.err]);
                        self.t.or([guard, evaluation_error])
                    };
                    if self.t.as_bool(failed) != Some(false) {
                        let detail = cond_ex.map(|cond| SiteDetail::Precondition { callee, args, cond });
                        let owner = self.owner(1);
                        self.sites.push(Site {
                            kind: ErrorKind::Precondition,
                            span: call,
                            precondition: Some((callee, *span)),
                            invariant: None,
                            message: msg,
                            guard: failed,
                            owner,
                            report: depth == 1,
                            detail,
                        });
                    }
                }
                if self.t.as_bool(guard) != Some(false) {
                    self.add_err(guard);
                }
            }
        }
    }

    /// Condition of a match arm; binds `Some(x)`.
    fn pattern(&mut self, pat: &Pat, v: &Val) -> TermId {
        match (pat, v) {
            (Pat::Wildcard, _) => self.tt(),
            (Pat::Int(n), Val::Prim(t)) => {
                let i = self.t.int(n.clone());
                self.t.eq(*t, i)
            }
            (Pat::Variant(_, i), Val::Prim(t)) => {
                let i = self.t.int(*i);
                self.t.eq(*t, i)
            }
            (Pat::None, Val::Opt { some, .. }) => self.t.not(*some),
            (Pat::Some(local), Val::Opt { some, inner }) => {
                let inner = match inner {
                    Some(x) => (**x).clone(),
                    None => {
                        let ty = self.local_type(*local);
                        self.default(&ty)
                    }
                };
                self.bind(*local, inner);
                *some
            }
            _ => self.ff(),
        }
    }

    /// docs/spec.md section 5, as `eval_group`: every condition is evaluated; applicable rules
    /// minus beaten ones remain; the `else` rules are the candidates when none applies; no
    /// candidate is a gap (none applicable) or a conflict (all beaten); remaining bodies must agree.
    fn rules(&mut self, group: &RuleGroup) {
        let all: Vec<usize> = (0..group.rules.len()).collect();
        let value = self.eval_rule_subset(group, &all, None);
        self.ret(value);
    }

    /// Evaluate a subset of `group`'s rules (`prior_span == None`: full group; `Some(span)`: `prior`
    /// evaluated inside an amendment rule).
    fn eval_rule_subset(&mut self, group: &RuleGroup, subset: &[usize], prior_span: Option<Span>) -> Val {
        let ret = match self.frame().func {
            Some(func) => self.program.func(func).ret.clone(),
            None => Type::Unit,
        };
        let rules = &group.rules;
        let m = subset.len();
        let prev_rule = self.frame().rule_index;
        let explain_conds = prior_span.is_none() && self.root();
        let mut app = Vec::with_capacity(m);
        let mut cond_texts: Vec<Option<String>> = Vec::with_capacity(m);
        let mut cond_explains: Vec<Option<CondExplain>> = Vec::with_capacity(m);
        for &idx in subset {
            let r = &rules[idx];
            self.frame().rule_index = Some(idx);
            let (a, ctext, cex) = match (&r.cond, r.is_else) {
                (_, true) => (self.ff(), None, None),
                (Some(c), false) if explain_conds => {
                    let ct = self.fmt(c);
                    let (t, ex) = self.eval_cond_explain(c, 1);
                    (t, Some(ct), Some(ex))
                }
                (Some(c), false) => (self.prim(c), None, None),
                (None, false) => (self.tt(), None, None),
            };
            self.frame().rule_index = prev_rule;
            app.push(a);
            cond_texts.push(ctext);
            cond_explains.push(cex);
        }
        let p1 = self.live();
        let any = self.t.or((0..m).filter(|&k| !rules[subset[k]].is_else).map(|k| app[k]));
        let none_applies = self.t.not(any);
        let mut rem = Vec::with_capacity(m);
        for (k, &idx) in subset.iter().enumerate() {
            let r = &rules[idx];
            if r.is_else {
                rem.push(none_applies);
                continue;
            }
            let beaten = self.t.or(
                (0..m)
                    .filter(|&j| j != k && !rules[subset[j]].is_else && rules[subset[j]].beats.contains(&idx))
                    .map(|j| app[j]),
            );
            let nb = self.t.not(beaten);
            let r = self.t.and([app[k], nb]);
            rem.push(r);
        }
        let condition_approximations = self.approx.len();
        let mut vals: Vec<Option<Val>> = vec![None; m];
        for (k, &idx) in subset.iter().enumerate() {
            let r = &rules[idx];
            if self.t.as_bool(rem[k]) != Some(false) {
                self.frame().rule_index = Some(idx);
                vals[k] = Some(self.scoped(rem[k], &ret, |cx| cx.block(&r.body)).0);
                self.frame().rule_index = prev_rule;
            }
        }
        let has_else = subset.iter().any(|&idx| rules[idx].is_else);
        let gap = if has_else { self.ff() } else { none_applies };
        let any_remains = self.t.or((0..m).filter(|&k| !rules[subset[k]].is_else).map(|k| rem[k]));
        let none_remains = self.t.not(any_remains);
        let all_beaten = self.t.and([any, none_remains]);
        let mut conflicts = vec![all_beaten];
        let saved = self.path;
        for i in 0..m {
            for j in i + 1..m {
                if let (Some(a), Some(b)) = (vals[i].clone(), vals[j].clone()) {
                    let both = self.t.and([rem[i], rem[j]]);
                    self.path = self.t.and([saved, both]);
                    let same = self.val_eq(&a, &b, 0);
                    let differ = self.t.not(same);
                    conflicts.push(self.t.and([both, differ]));
                }
            }
        }
        self.path = saved;
        let conflict = self.t.or(conflicts);
        let p2 = self.live();
        let gap_guard = self.t.and([p2, gap]);
        let conflict_guard = self.t.and([p2, conflict]);
        if prior_span.is_none() && self.frame().capture.is_some() {
            let summaries: Vec<RuleSummary> = subset
                .iter()
                .enumerate()
                .map(|(k, &idx)| {
                    let r = &rules[idx];
                    let remaining = self.t.and([p1, rem[k]]);
                    RuleSummary { cite: r.cite.clone(), quote: r.quote.clone(), remaining }
                })
                .collect();
            if let Some(cap) = self.frame().capture.as_mut() {
                cap.rules.extend(summaries);
            }
        }
        let make_rule_sites = |cx: &mut Self, cond_texts: &mut [Option<String>], cond_explains: &mut [Option<CondExplain>]| -> Vec<RuleSite> {
            let mut sites = Vec::with_capacity(m);
            for (k, &idx) in subset.iter().enumerate() {
                let r = &rules[idx];
                let applicable = cx.t.and([p1, if r.is_else { none_applies } else { app[k] }]);
                let remaining = cx.t.and([p1, rem[k]]);
                let beater_ids: Vec<usize> = subset
                    .iter()
                    .enumerate()
                    .filter(|&(j, &jdx)| j != k && !rules[jdx].is_else && rules[jdx].beats.contains(&idx) && cx.t.as_bool(app[j]) != Some(false))
                    .map(|(_, &jdx)| jdx)
                    .collect();
                let beaten_by_amendments = !beater_ids.is_empty() && beater_ids.iter().all(|&j| rules[j].origin != r.origin);
                let beaters = beater_ids.iter().map(|&j| rules[j].cite.clone()).collect();
                let beats: Vec<usize> = r.beats.iter().filter_map(|&b| subset.iter().position(|&s| s == b)).collect();
                sites.push(RuleSite {
                    cite: r.cite.clone(),
                    quote: r.quote.clone(),
                    span: r.span,
                    is_else: r.is_else,
                    beats,
                    applicable,
                    remaining,
                    value: vals[k].clone(),
                    beaters,
                    beaten_by_amendments,
                    cond_text: cond_texts[k].take(),
                    cond_explain: cond_explains[k].take(),
                });
            }
            sites
        };
        let frame_args = |cx: &Self| -> Option<(FuncId, Vec<(String, Val, Type)>)> {
            let frame = cx.frames.last()?;
            let fid = frame.func?;
            let func = cx.program.func(fid);
            let args = func
                .params
                .iter()
                .filter_map(|p| {
                    let local = func.local(*p);
                    let v = frame.env.get(p.0 as usize).and_then(|x| x.clone())?;
                    Some((local.name.clone(), v, local.ty.clone()))
                })
                .collect();
            Some((fid, args))
        };
        if let Some(span) = prior_span {
            if self.root() || (self.checking() && self.in_const == 0) {
                let gap_ok = self.t.as_bool(gap_guard) != Some(false);
                let conf_ok = self.t.as_bool(conflict_guard) != Some(false);
                if gap_ok || conf_ok {
                    let sites = make_rule_sites(self, &mut cond_texts, &mut cond_explains);
                    let fa = frame_args(self);
                    for (kind, is_conflict, guard) in [(ErrorKind::Gap, false, gap_guard), (ErrorKind::Conflict, true, conflict_guard)] {
                        if self.t.as_bool(guard) != Some(false) {
                            let detail = fa.as_ref().map(|(func, args)| SiteDetail::RuleGroup {
                                func: *func,
                                is_conflict,
                                args: args.clone(),
                                rules: sites.clone(),
                                ret: ret.clone(),
                            });
                            let owner = self.owner(0);
                            self.sites.push(Site { kind, span, precondition: None, invariant: None, message: None, guard, owner, report: self.root(), detail });
                        }
                    }
                }
            }
        } else {
            let mut built_sites = None;
            if self.root() {
                let sites = make_rule_sites(self, &mut cond_texts, &mut cond_explains);
                built_sites = Some(sites.clone());
                self.groups.push(GroupSite { span: group.span, ret: ret.clone(), rules: sites, gap: gap_guard, conflict: conflict_guard, condition_approximations });
            }
            if self.checking() && self.in_const == 0 {
                let gap_ok = self.t.as_bool(gap_guard) != Some(false);
                let conf_ok = self.t.as_bool(conflict_guard) != Some(false);
                if gap_ok || conf_ok {
                    let sites = built_sites.unwrap_or_else(|| make_rule_sites(self, &mut cond_texts, &mut cond_explains));
                    let fa = frame_args(self);
                    for (kind, is_conflict, guard) in [(ErrorKind::Gap, false, gap_guard), (ErrorKind::Conflict, true, conflict_guard)] {
                        if self.t.as_bool(guard) != Some(false) {
                            let detail = fa.as_ref().map(|(func, args)| SiteDetail::RuleGroup {
                                func: *func,
                                is_conflict,
                                args: args.clone(),
                                rules: sites.clone(),
                                ret: ret.clone(),
                            });
                            let owner = self.owner(0);
                            self.sites.push(Site { kind, span: group.span, precondition: None, invariant: None, message: None, guard, owner, report: false, detail });
                        }
                    }
                }
            }
        }
        let failed = self.t.or([gap_guard, conflict_guard]);
        self.add_err(failed);
        let mut value = self.default(&ret);
        for k in (0..m).rev() {
            if let Some(v) = vals[k].take() {
                value = self.merge(rem[k], v, value);
            }
        }
        value
    }

    // ---- expressions ----

    /// Evaluate a boolean condition identically to `self.prim(e)`, also building a `CondExplain`
    /// tree so diagnostics can show which comparison or branch failed and with what values.
    fn eval_cond_explain(&mut self, e: &Expr, depth: u8) -> (TermId, CondExplain) {
        match &e.kind {
            ExprKind::Binary { op: BinOp::And, lhs, rhs } => {
                let p = self.path;
                let (l, le) = self.eval_cond_explain(lhs, depth);
                self.path = self.t.and([p, l]);
                let (r, re) = self.eval_cond_explain(rhs, depth);
                self.path = p;
                let t = self.t.and([l, r]);
                (t, CondExplain::And { lhs: Box::new(le), rhs: Box::new(re), lhs_val: l })
            }
            ExprKind::Binary { op: BinOp::Or, lhs, rhs } => {
                let p = self.path;
                let (l, le) = self.eval_cond_explain(lhs, depth);
                let nl = self.t.not(l);
                self.path = self.t.and([p, nl]);
                let (r, re) = self.eval_cond_explain(rhs, depth);
                self.path = p;
                let t = self.t.or([l, r]);
                (t, CondExplain::Or { lhs: Box::new(le), rhs: Box::new(re) })
            }
            ExprKind::Unary { op: UnOp::Not, expr } => {
                let (x, xe) = self.eval_cond_explain(expr, depth);
                let t = self.t.not(x);
                (t, CondExplain::Not { text: self.fmt(expr), inner: Box::new(xe), inner_val: x })
            }
            ExprKind::Binary { op, lhs, rhs } if op.is_cmp() => {
                let lhs_text = self.fmt(lhs);
                let rhs_text = self.fmt(rhs);
                let (a, lhs_subs) = self.eval_val_explain(lhs, depth);
                let (b, rhs_subs) = self.eval_val_explain(rhs, depth);
                let t = match op {
                    BinOp::Eq => self.val_eq(&a, &b, 0),
                    BinOp::Ne => {
                        let eq = self.val_eq(&a, &b, 0);
                        self.t.not(eq)
                    }
                    _ => {
                        let ap = self.prim_of(&a, &lhs.ty);
                        let bp = self.prim_of(&b, &rhs.ty);
                        match op {
                            BinOp::Lt => self.t.lt(ap, bp),
                            BinOp::Le => self.t.le(ap, bp),
                            BinOp::Gt => self.t.lt(bp, ap),
                            BinOp::Ge => self.t.le(bp, ap),
                            _ => unreachable!(),
                        }
                    }
                };
                (
                    t,
                    CondExplain::Cmp {
                        op: *op,
                        lhs_text,
                        lhs: a,
                        lhs_ty: lhs.ty.clone(),
                        lhs_subs,
                        rhs_text,
                        rhs: b,
                        rhs_ty: rhs.ty.clone(),
                        rhs_subs,
                    },
                )
            }
            ExprKind::Builtin { op: Builtin::In, args } if args.len() == 2 => {
                let x_text = self.fmt(&args[0]);
                let xs_text = self.fmt(&args[1]);
                let x = self.expr(&args[0]);
                let xs = self.expr(&args[1]);
                let v = self.membership_vals(x.clone(), xs.clone(), &args[0].ty, &args[1].ty);
                let t = self.prim_of(&v, &Type::Bool);
                (t, CondExplain::In { x_text, x, x_ty: args[0].ty.clone(), xs_text, xs, xs_ty: args[1].ty.clone() })
            }
            ExprKind::Aggregate { agg: Agg::All, iter, cond, elem } if depth == 0 => {
                let text = self.fmt(e);
                let mut items = Vec::new();
                let v = self.aggregate_with_explain(Agg::All, iter, cond.as_deref(), elem, &e.ty, e.span, Some(&mut items));
                let t = self.prim_of(&v, &Type::Bool);
                (t, CondExplain::All { text, items })
            }
            ExprKind::Call { func, args } if depth == 0 => {
                let text = self.fmt(e);
                let (v, cap) = self.call_captured(*func, args, &e.ty, e.span);
                let t = self.prim_of(&v, &Type::Bool);
                (t, CondExplain::Atom { text, val: t, callee: cap.map(Box::new) })
            }
            ExprKind::Local(id) => {
                let text = self.fmt(e);
                let callee = self.frame().local_subs.get(id).cloned().map(Box::new);
                let t = self.prim(e);
                (t, CondExplain::Atom { text, val: t, callee })
            }
            _ => {
                let text = self.fmt(e);
                let t = self.prim(e);
                (t, CondExplain::Atom { text, val: t, callee: None })
            }
        }
    }

    /// Evaluate an expression identically to `self.expr(e)`, collecting non-literal sub-values
    /// and 1-level callee explanations (`saldo() = -$10 (c = $140, o = $150)`).
    fn eval_val_explain(&mut self, e: &Expr, depth: u8) -> (Val, Vec<SubExplain>) {
        match &e.kind {
            ExprKind::Some(x) => {
                let (v, subs) = self.eval_val_explain(x, depth);
                (Val::Opt { some: self.tt(), inner: Some(Arc::new(v)) }, subs)
            }
            ExprKind::IntToNum(x) => {
                let (v, subs) = self.eval_val_explain(x, depth);
                let t = self.prim_of(&v, &x.ty);
                (Val::Prim(self.t.to_real(t)), subs)
            }
            ExprKind::Unwrap(x) => {
                let (v, subs) = self.eval_val_explain(x, depth);
                let out = match self.force(&v) {
                    Val::Opt { inner: Some(inner), .. } => (*inner).clone(),
                    _ => self.default(&e.ty),
                };
                (out, subs)
            }
            ExprKind::Call { func, args } if depth == 0 && self.frame().capture.is_none() => {
                let text = self.fmt(e);
                let (v, cap) = self.call_captured(*func, args, &e.ty, e.span);
                (v.clone(), vec![SubExplain { text, val: v, ty: e.ty.clone(), callee: cap }])
            }
            ExprKind::Field { base, index } if depth == 0 && self.frame().capture.is_none() && expr_has_call(base) => {
                let text = self.fmt(e);
                let (bv, bsubs) = self.eval_val_explain(base, depth);
                let fv = match self.force(&bv) {
                    Val::Record(fields) if (*index as usize) < fields.len() => fields[*index as usize].clone(),
                    _ => self.unknown(&e.ty, "internal: field of a non-record"),
                };
                let callee = bsubs.into_iter().find_map(|s| s.callee);
                (fv.clone(), vec![SubExplain { text, val: fv, ty: e.ty.clone(), callee }])
            }
            ExprKind::Binary { op: op @ (BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div), lhs, rhs } if depth <= 1 => {
                let child_depth = if depth == 0 && matches!(op, BinOp::Add | BinOp::Sub) { 0 } else { depth + 1 };
                let (av, asubs) = self.eval_val_explain(lhs, child_depth);
                let (bv, bsubs) = self.eval_val_explain(rhs, child_depth);
                let out = match op {
                    BinOp::Add if matches!(e.ty, Type::List(_)) => self.concat(av.clone(), bv.clone(), &e.ty),
                    BinOp::Add if e.ty == Type::Text => {
                        let a = self.prim_of(&av, &lhs.ty);
                        let b = self.prim_of(&bv, &rhs.ty);
                        Val::Prim(self.t.app(Op::StrConcat, vec![a, b], Sort::Str))
                    }
                    _ => {
                        let a = self.prim_of(&av, &lhs.ty);
                        let b = self.prim_of(&bv, &rhs.ty);
                        Val::Prim(self.binary_prim(*op, a, b, lhs, rhs, &e.ty, e.span))
                    }
                };
                let mut subs = Vec::new();
                if depth == 0 {
                    // Collect meaningful operands (flatten + / - chains, capture calls).
                    self.push_operand_subs(lhs, &av, asubs, &mut subs);
                    self.push_operand_subs(rhs, &bv, bsubs, &mut subs);
                } else {
                    // At depth 1 (inside a captured `return coperture() - oneri()`), collect direct operands.
                    if !crate::ir::is_literal_expr(lhs) {
                        subs.push(SubExplain { text: self.fmt(lhs), val: av, ty: lhs.ty.clone(), callee: None });
                    }
                    if !crate::ir::is_literal_expr(rhs) {
                        subs.push(SubExplain { text: self.fmt(rhs), val: bv, ty: rhs.ty.clone(), callee: None });
                    }
                }
                (out, subs)
            }
            ExprKind::Local(id) if depth == 0 => {
                let text = self.fmt(e);
                let callee = self.frame().local_subs.get(id).cloned();
                let v = self.expr(e);
                let subs = if callee.is_some() {
                    vec![SubExplain { text, val: v.clone(), ty: e.ty.clone(), callee }]
                } else {
                    vec![]
                };
                (v, subs)
            }
            _ => {
                let v = self.expr(e);
                let subs = if depth == 0 && !crate::ir::is_literal_expr(e) && !matches!(e.kind, ExprKind::Local(_)) {
                    vec![SubExplain { text: self.fmt(e), val: v.clone(), ty: e.ty.clone(), callee: None }]
                } else {
                    vec![]
                };
                (v, subs)
            }
        }
    }

    fn push_operand_subs(&self, e: &Expr, v: &Val, child_subs: Vec<SubExplain>, out: &mut Vec<SubExplain>) {
        if crate::ir::is_literal_expr(e) {
            return;
        }
        if matches!(e.kind, ExprKind::Binary { op: BinOp::Add | BinOp::Sub, .. }) && !child_subs.is_empty() {
            out.extend(child_subs);
        } else if !child_subs.is_empty() && child_subs.len() == 1 && child_subs[0].text == self.fmt(e) {
            out.extend(child_subs);
        } else {
            let callee = child_subs.into_iter().find_map(|s| s.callee);
            out.push(SubExplain { text: self.fmt(e), val: v.clone(), ty: e.ty.clone(), callee });
        }
    }

    fn prim(&mut self, e: &Expr) -> TermId {
        let v = self.expr(e);
        self.prim_of(&v, &e.ty)
    }

    fn prim_of(&mut self, v: &Val, ty: &Type) -> TermId {
        match self.force(v) {
            Val::Prim(t) => t,
            _ => {
                let tt = self.tt();
                self.approx(tt, "internal: expected a primitive value");
                self.fresh_prim(ty)
            }
        }
    }

    fn lit(&mut self, lit: &Lit, ty: &Type) -> TermId {
        match lit {
            Lit::Bool(b) => self.t.bool(*b),
            Lit::Int(n) if sort_of(ty) == Sort::Real => self.t.real(BigRational::from_integer(n.clone())),
            Lit::Int(n) => self.t.int(n.clone()),
            Lit::Num(r) => {
                let sort = sort_of(ty);
                self.t.num(sort, r.clone())
            }
            Lit::Text(s) if s.chars().any(|c| c as u32 > MAX_Z3_CHAR) => {
                let tt = self.tt();
                self.approx(tt, "text with characters z3 cannot represent");
                self.fresh_prim(&Type::Text)
            }
            Lit::Text(s) => self.t.str(s),
            Lit::Date(d) => self.t.int(*d),
        }
    }

    fn expr(&mut self, e: &Expr) -> Val {
        match &e.kind {
            ExprKind::Lit(l) => Val::Prim(self.lit(l, &e.ty)),
            ExprKind::NoneLit => Val::Opt { some: self.ff(), inner: None },
            ExprKind::Some(x) => {
                let v = self.expr(x);
                Val::Opt { some: self.tt(), inner: Some(Arc::new(v)) }
            }
            ExprKind::IntToNum(x) => {
                let t = self.prim(x);
                Val::Prim(self.t.to_real(t))
            }
            ExprKind::Local(id) => {
                let found = self.frame().env.get(id.0 as usize).cloned().flatten();
                match found {
                    Some(v) => v,
                    None => self.default(&e.ty),
                }
            }
            ExprKind::Const(id) => self.constant(*id, &e.ty),
            ExprKind::Field { base, index } => {
                let b = self.expr(base);
                match self.force(&b) {
                    Val::Record(fields) if (*index as usize) < fields.len() => fields[*index as usize].clone(),
                    _ => self.unknown(&e.ty, "internal: field of a non-record"),
                }
            }
            ExprKind::Call { func, args } => self.call(*func, args, &e.ty, e.span),
            ExprKind::Builtin { op, args } => self.builtin(*op, args, &e.ty, e.span),
            ExprKind::Unary { op, expr } => {
                let t = self.prim(expr);
                Val::Prim(match op {
                    UnOp::Neg => self.t.neg(t),
                    UnOp::Not => self.t.not(t),
                })
            }
            ExprKind::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs, &e.ty, e.span),
            ExprKind::If { cond, then, else_ } => {
                let c = self.prim(cond);
                let p = self.path;
                self.path = self.t.and([p, c]);
                let a = self.expr(then);
                let nc = self.t.not(c);
                self.path = self.t.and([p, nc]);
                let b = self.expr(else_);
                self.path = p;
                self.merge(c, a, b)
            }
            ExprKind::Variant { index, .. } => Val::Prim(self.t.int(*index)),
            ExprKind::Record { record, fields } => {
                let values: Arc<Vec<Val>> = Arc::new(fields.iter().map(|f| self.expr(f)).collect());
                self.check_invariants(*record, &values, e.span);
                Val::Record(values)
            }
            ExprKind::Replace { base, fields } => {
                let b = self.expr(base);
                let (Val::Record(values), Type::Record(record)) = (self.force(&b), &e.ty) else {
                    return self.unknown(&e.ty, "internal: replace of a non-record");
                };
                let mut values = (*values).clone();
                for (i, f) in fields {
                    let v = self.expr(f);
                    if let Some(slot) = values.get_mut(*i as usize) {
                        *slot = v;
                    }
                }
                let values = Arc::new(values);
                self.check_invariants(*record, &values, e.span);
                Val::Record(values)
            }
            ExprKind::Unwrap(x) => {
                let v = self.expr(x);
                match self.force(&v) {
                    Val::Opt { inner: Some(inner), .. } => (*inner).clone(),
                    _ => self.default(&e.ty),
                }
            }
            ExprKind::List(items) => {
                let items: Vec<Val> = items.iter().map(|i| self.expr(i)).collect();
                Val::List { len: self.t.int(items.len()), items: Arc::new(items), exact: true }
            }
            ExprKind::Dict(pairs) => {
                let entries = pairs.iter().map(|(k, v)| (self.prim(k), self.expr(v))).collect();
                Val::Dict(Arc::new(Dict::Entries(entries)))
            }
            ExprKind::Index { base, index } => self.index(base, index, &e.ty, e.span),
            ExprKind::Aggregate { agg, iter, cond, elem } => self.aggregate(*agg, iter, cond.as_deref(), elem, &e.ty, e.span),
            ExprKind::Next { iter, cond, elem, default } => self.next_expr(iter, cond.as_deref(), elem, default.as_deref(), &e.ty, e.span),
            ExprKind::ArgExtreme { is_max, var, iter, key } => self.arg_extreme(*is_max, *var, iter, key, &e.ty, e.span),
            ExprKind::Sorted { var, iter, key, reverse } => self.sorted(*var, iter, key, reverse, &e.ty),
            ExprKind::Reduce { acc, var, iter, init, body } => self.reduce(*acc, *var, iter, init, body, &e.ty),
            ExprKind::Fails { .. } => self.unknown(&e.ty, "internal: `fails` outside a test"),
            ExprKind::Cites(_) => self.unknown(&e.ty, "internal: `cites` outside a test"),
            ExprKind::Prior => {
                let (Some(func_id), Some(rule_index)) = (self.frame().func, self.frame().rule_index) else {
                    return self.unknown(&e.ty, "internal: `prior` outside an amendment rule");
                };
                let Some(Stmt::Rules(group)) = self.program.func(func_id).body.last() else {
                    return self.unknown(&e.ty, "internal: `prior` without a rule group");
                };
                let origin = &group.rules[rule_index].origin;
                let subset = crate::ir::prior_rule_indices(group, origin);
                self.eval_rule_subset(group, &subset, Some(e.span))
            }
        }
    }

    /// Constants are compiled once, apart; their errors stop every path that reads them.
    fn constant(&mut self, id: ConstId, ty: &Type) -> Val {
        if let Some((v, e)) = self.consts.get(&id).cloned() {
            self.constant_error(id, e);
            return v;
        }
        if !self.consts_running.insert(id) {
            return self.unknown(ty, "a constant that depends on itself");
        }
        let (path, err, tentative) = (self.path, self.err, self.tentative);
        self.path = self.tt();
        self.err = self.ff();
        self.tentative = 0;
        // Constant comprehensions number locals from zero, independently of the caller.
        let env = std::mem::take(&mut self.frame().env);
        self.in_const += 1;
        let ff = self.ff();
        self.scopes.push(Scope { ret: ff, returns: vec![] });
        let v = self.expr(&self.program.const_(id).value);
        self.scopes.pop();
        let e = self.err;
        self.in_const -= 1;
        self.frame().env = env;
        (self.path, self.err, self.tentative) = (path, err, tentative);
        self.consts_running.remove(&id);
        self.consts.insert(id, (v.clone(), e));
        self.constant_error(id, e);
        v
    }

    /// The condition of a record invariant over `fields`, evaluated in a frame of its own.
    fn invariant_holds(&mut self, inv: &'p Invariant, fields: &[Val], eval_msg: bool) -> (TermId, Option<TermId>, Option<CondExplain>) {
        let mut env = vec![None; inv.locals.len()];
        for (slot, v) in env.iter_mut().zip(fields) {
            *slot = Some(v.clone());
        }
        self.frames.push(Frame::new(None, &inv.locals, inv.span, env, false));
        let (holds, cond_ex) = if eval_msg {
            let (h, ex) = self.eval_cond_explain(&inv.cond, 0);
            (h, Some(ex))
        } else {
            (self.prim(&inv.cond), None)
        };
        let msg = if eval_msg {
            inv.message.as_ref().and_then(|m| {
                let broken = self.t.not(holds);
                let live = self.live();
                let fail_path = self.t.and([live, broken]);
                if self.t.as_bool(fail_path) == Some(false) {
                    return None;
                }
                let p = self.path;
                self.path = fail_path;
                let t = self.prim(m);
                self.path = p;
                Some(t)
            })
        } else {
            None
        };
        self.frames.pop();
        (holds, msg, cond_ex)
    }

    /// A record built in code: breaking an invariant is an error at `span`.
    fn check_invariants(&mut self, record: RecordId, fields: &[Val], span: Span) {
        let program = self.program;
        let rec_info = program.record(record);
        for inv in &rec_info.invariants {
            let (holds, msg, cond_ex) = if self.frames.len() >= MAX_INLINE {
                let tt = self.tt();
                self.approx(tt, &format!("invariants checked in calls nested deeper than {MAX_INLINE}"));
                (self.fresh_prim(&Type::Bool), None, None)
            } else {
                self.invariant_holds(inv, fields, true)
            };
            let broken = self.t.not(holds);
            let detail = cond_ex.map(|cond| SiteDetail::Invariant {
                record,
                fields: rec_info.fields.iter().zip(fields).map(|((n, ty), v)| (n.clone(), v.clone(), ty.clone())).collect(),
                cond,
            });
            self.fail_at(ErrorKind::Invariant, span, broken, Some((record, inv.span)), msg, detail);
        }
    }

    /// An input record satisfies its invariants (`stone run` rejects facts that do not): an axiom,
    /// evaluated apart from the current path so it holds wherever the input is read.
    fn assume_invariants(&mut self, input: &Input, record: RecordId, fields: &[Val]) {
        let program = self.program;
        let invariants = &program.record(record).invariants;
        if invariants.is_empty() || !self.invariants_assumed.insert((input.name.clone(), input.args.clone())) {
            return;
        }
        if self.invariant_depth >= MAX_INVARIANT_DEPTH || self.frames.len() >= MAX_INLINE {
            // Fewer axioms only add inputs: proofs stay sound, a witness may break an invariant.
            let tt = self.tt();
            self.approx(tt, "invariants of records nested in themselves");
            return;
        }
        let saved = (self.path, self.err, self.tentative);
        let sites_len = self.sites.len();
        let groups_len = self.groups.len();
        self.path = self.tt();
        self.err = self.ff();
        self.tentative = 0;
        self.invariant_depth += 1;
        let ff = self.ff();
        self.scopes.push(Scope { ret: ff, returns: vec![] });
        let mut holds: Vec<TermId> = invariants.iter().map(|inv| self.invariant_holds(inv, fields, false).0).collect();
        holds.push(self.t.not(self.err));
        self.scopes.pop();
        self.invariant_depth -= 1;
        self.sites.truncate(sites_len);
        self.groups.truncate(groups_len);
        (self.path, self.err, self.tentative) = saved;
        // Only where the input exists: no record may satisfy the invariant (`d > today()` on the
        // last day of the range), yet an absent optional or an empty list is still a valid fact.
        let holds = self.t.and(holds);
        let absent = self.t.not(input.present);
        let axiom = self.t.or([absent, holds]);
        self.axioms.push(axiom);
    }

    fn constant_error(&mut self, id: ConstId, e: TermId) {
        let live = self.live();
        let guard = self.t.and([live, e]);
        if self.checking() && self.in_const == 0 && self.t.as_bool(guard) != Some(false) {
            self.sites.push(Site {
                kind: ErrorKind::Constant,
                span: self.program.const_(id).span,
                precondition: None,
                invariant: None,
                message: None,
                guard,
                owner: self.owner(0),
                report: false,
                detail: Some(SiteDetail::Constant { id }),
            });
        }
        self.add_err(guard);
    }

    fn unencoded_call(&mut self, ty: &Type, span: Span, reason: &str) -> Val {
        if self.checking() {
            let guard = self.live();
            if self.t.as_bool(guard) != Some(false) {
                let owner = self.owner(0);
                self.sites.push(Site { kind: ErrorKind::UnencodedCall, span, precondition: None, invariant: None, message: None, guard, owner, report: false, detail: None });
            }
        }
        self.unknown(ty, reason)
    }

    /// A call runs the version in force at `today()` (the first one, as `eval.rs` picks);
    /// none in force is a `Repealed` error of the caller.
    fn call(&mut self, id: FuncId, args: &[Expr], ty: &Type, span: Span) -> Val {
        let vals: Vec<Val> = args.iter().map(|a| self.expr(a)).collect();
        self.call_vals(id, vals, ty, span, false)
    }

    fn call_captured(&mut self, id: FuncId, args: &[Expr], ty: &Type, span: Span) -> (Val, Option<CallExplain>) {
        let vals: Vec<Val> = args.iter().map(|a| self.expr(a)).collect();
        let prev = self.capture_next;
        let prev_last = self.last_capture.take();
        self.capture_next = true;
        let v = self.call_vals(id, vals, ty, span, false);
        self.capture_next = prev;
        let cap = self.last_capture.take();
        self.last_capture = prev_last;
        (v, cap)
    }

    fn call_vals(&mut self, id: FuncId, vals: Vec<Val>, ty: &Type, span: Span, assume_as_guard: bool) -> Val {
        let program = self.program;
        let f = program.func(id);
        if f.versions.is_empty() && f.in_force.always() {
            let tt = self.tt();
            return self.inline(id, vals, tt, ty, span, assume_as_guard);
        }
        let (ok, repeals) = self.repeals_ok_with_dates(id, span);
        let versions = if f.versions.is_empty() { vec![id] } else { f.versions.clone() };
        let mut taken = self.ff();
        let mut picks = Vec::with_capacity(versions.len());
        for v in versions {
            let window = self.window_holds(&program.func(v).in_force);
            let first = self.t.not(taken);
            let c = self.t.and([ok, window, first]);
            taken = self.t.or([taken, c]);
            picks.push((v, c));
        }
        let none = self.t.not(taken);
        let live = self.live();
        let guard = self.t.and([live, none]);
        if self.t.as_bool(guard) != Some(false) {
            if self.root() || (self.checking() && self.in_const == 0) {
                self.sites.push(Site {
                    kind: ErrorKind::Repealed,
                    span,
                    precondition: Some((id, f.in_force.span)),
                    invariant: None,
                    message: None,
                    guard,
                    owner: self.owner(0),
                    report: self.root(),
                    detail: Some(SiteDetail::Repealed { callee: id, repeals }),
                });
            }
            self.add_err(guard);
        }
        let want_capture = self.capture_next;
        self.capture_next = false;
        let mut combined = want_capture.then(CallExplain::default);
        let mut out = self.default(ty);
        for (v, c) in picks.into_iter().rev() {
            if self.t.as_bool(c) != Some(false) {
                self.capture_next = want_capture;
                let x = self.inline(v, vals.clone(), c, ty, span, assume_as_guard);
                if let (Some(acc), Some(cap)) = (combined.as_mut(), self.last_capture.take()) {
                    acc.rules.extend(cap.rules);
                    acc.subs.extend(cap.subs);
                    acc.conds.extend(cap.conds);
                }
                out = self.merge(c, x, out);
            }
        }
        if let Some(acc) = combined {
            self.last_capture = Some(acc);
        }
        out
    }

    /// Execute leading `assume` statements of `inv_id` that come before any state-dependent
    /// statement, so context-level assumptions guard `init` and `step` without reordering.
    fn apply_context_assumes(&mut self, inv_id: FuncId) {
        let inv = self.program.func(inv_id);
        let Some(&state_local) = inv.params.last() else { return };
        for stmt in &inv.body {
            match stmt {
                Stmt::Assume { cond, .. } => {
                    if crate::ir::expr_uses_local(cond, state_local) {
                        break;
                    }
                    let c = self.prim(cond);
                    let live = self.live();
                    let nc = self.t.not(c);
                    let guard = self.t.and([live, nc]);
                    if self.t.as_bool(guard) != Some(false) {
                        self.add_err(guard);
                    }
                }
                _ => break,
            }
        }
    }

    /// True if `ty` is a record type that has invariants (directly or through nested record fields).
    fn type_has_record_invariants(&self, ty: &Type, seen: &mut HashSet<RecordId>) -> bool {
        let Type::Record(id) = ty else { return false };
        if !seen.insert(*id) {
            return false;
        }
        let rec = self.program.record(*id);
        !rec.invariants.is_empty() || rec.fields.iter().any(|(_, fty)| self.type_has_record_invariants(fty, seen))
    }

    /// Materialize record inputs that carry invariants even when `step` ignores them, so witnesses
    /// rendered for state-machine traces always satisfy record invariants.
    fn assume_input_invariants(&mut self, v: &Val) {
        let Val::Input(input) = v else { return };
        if !self.type_has_record_invariants(&input.ty, &mut HashSet::new()) {
            return;
        }
        if let Val::Record(fields) = self.force(v) {
            for fv in fields.iter() {
                self.assume_input_invariants(fv);
            }
        }
    }

    /// `today()`: fixed by `Config::today`, else any fact date.
    fn today(&mut self) -> TermId {
        if let Some(d) = self.cfg.today {
            return self.t.int(d);
        }
        let (t, new) = self.t.var(TODAY, Sort::Int);
        if new {
            let axiom = self.fact_date(t);
            self.axioms.push(axiom);
        }
        t
    }

    /// `today()` is inside the literal window.
    fn window_holds(&mut self, w: &crate::ir::Window) -> TermId {
        let mut conds = Vec::new();
        if let Some(s) = w.since {
            let today = self.today();
            let s = self.t.int(s);
            conds.push(self.t.le(s, today));
        }
        if let Some(u) = w.until {
            let today = self.today();
            let u = self.t.int(u);
            conds.push(self.t.lt(today, u));
        }
        self.t.and(conds)
    }

    /// `today()` is before every repeal date of `f`; each date is a call, whose errors stop the path.
    fn repeals_ok(&mut self, f: FuncId, span: Span) -> TermId {
        self.repeals_ok_with_dates(f, span).0
    }

    fn repeals_ok_with_dates(&mut self, f: FuncId, span: Span) -> (TermId, Vec<(FuncId, TermId)>) {
        let mut conds = Vec::new();
        let mut dates = Vec::new();
        for r in self.program.func(f).in_force.repealed_by.clone() {
            let v = self.call(r, &[], &Type::Date, span);
            let date = self.prim_of(&v, &Type::Date);
            dates.push((r, date));
            let today = self.today();
            conds.push(self.t.lt(today, date));
        }
        (self.t.and(conds), dates)
    }

    /// Inline the body of `id` with `vals` as its parameters, entered where `cond` holds.
    fn inline(&mut self, id: FuncId, vals: Vec<Val>, cond: TermId, ty: &Type, span: Span, assume_as_guard: bool) -> Val {
        let capture = std::mem::take(&mut self.capture_next);
        let program = self.program;
        let f = program.func(id);
        let depth = self.frames.iter().filter(|fr| fr.func == Some(id)).count();
        if depth >= self.cfg.unroll as usize {
            let reason = format!("recursion deeper than {} calls", self.cfg.unroll);
            return self.unencoded_call(ty, span, &reason);
        }
        if self.frames.len() >= MAX_INLINE {
            return self.unencoded_call(ty, span, &format!("calls nested deeper than {MAX_INLINE}"));
        }
        let mut env = vec![None; f.locals.len()];
        for (p, v) in f.params.iter().zip(vals) {
            if let Some(slot) = env.get_mut(p.0 as usize) {
                *slot = Some(v);
            }
        }
        let mut frame = Frame::new(Some(id), &f.locals, span, env, assume_as_guard);
        if capture {
            frame.capture = Some(CallExplain::default());
        }
        self.frames.push(frame);
        let (v, _) = self.scoped(cond, &f.ret, |cx| cx.block(&f.body));
        let popped = self.frames.pop();
        if capture {
            self.last_capture = popped.and_then(|fr| fr.capture);
        }
        v
    }

    fn binary(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr, ty: &Type, span: Span) -> Val {
        let p = self.path;
        let t = match op {
            BinOp::Add if matches!(ty, Type::List(_)) => {
                let a = self.expr(lhs);
                let b = self.expr(rhs);
                return self.concat(a, b, ty);
            }
            BinOp::Add if *ty == Type::Text => {
                let a = self.prim(lhs);
                let b = self.prim(rhs);
                self.t.app(Op::StrConcat, vec![a, b], Sort::Str)
            }
            BinOp::And | BinOp::Or => {
                let l = self.prim(lhs);
                let guard = if op == BinOp::And { l } else { self.t.not(l) };
                self.path = self.t.and([p, guard]);
                let r = self.prim(rhs);
                self.path = p;
                if op == BinOp::And { self.t.and([l, r]) } else { self.t.or([l, r]) }
            }
            BinOp::Eq | BinOp::Ne => {
                let a = self.expr(lhs);
                let b = self.expr(rhs);
                let eq = self.val_eq(&a, &b, 0);
                if op == BinOp::Eq { eq } else { self.t.not(eq) }
            }
            _ => {
                let a = self.prim(lhs);
                let b = self.prim(rhs);
                self.binary_prim(op, a, b, lhs, rhs, ty, span)
            }
        };
        Val::Prim(t)
    }

    fn binary_prim(&mut self, op: BinOp, a: TermId, b: TermId, lhs: &Expr, rhs: &Expr, ty: &Type, span: Span) -> TermId {
        match op {
            BinOp::Lt => self.t.lt(a, b),
            BinOp::Le => self.t.le(a, b),
            BinOp::Gt => self.t.lt(b, a),
            BinOp::Ge => self.t.le(b, a),
            BinOp::Div => {
                let zero = self.t.real(BigRational::zero());
                let is_zero = self.t.eq(b, zero);
                let expr_text = self.fmt_bin(BinOp::Div, lhs, rhs);
                let rhs_text = self.fmt(rhs);
                self.fail_detail(
                    ErrorKind::Division,
                    span,
                    is_zero,
                    SiteDetail::Division {
                        expr_text,
                        lhs: Val::Prim(a),
                        lhs_ty: lhs.ty.clone(),
                        rhs_text,
                        rhs: Val::Prim(b),
                        rhs_ty: rhs.ty.clone(),
                    },
                );
                let q = self.t.div(a, b);
                self.t.ite(is_zero, zero, q)
            }
            _ => {
                let r = match op {
                    BinOp::Add => self.t.add(a, b),
                    BinOp::Sub => self.t.sub(a, b),
                    _ => self.t.mul(a, b),
                };
                if *ty == Type::Date {
                    let ok = self.date_in_range(r);
                    let bad = self.t.not(ok);
                    let (base, delta) = if lhs.ty == Type::Date { (a, b) } else { (b, a) };
                    let op_s = if op == BinOp::Add { "+" } else { "-" };
                    self.fail_detail(ErrorKind::Date, span, bad, SiteDetail::DateShift { op: op_s, base, delta });
                }
                r
            }
        }
    }

    fn concat(&mut self, a: Val, b: Val, ty: &Type) -> Val {
        let Val::List { len: left, items: xs, exact: ex } = self.force(&a) else {
            return self.unknown(ty, "internal: expected a list");
        };
        let Val::List { len: right, items: ys, exact: ey } = self.force(&b) else {
            return self.unknown(ty, "internal: expected a list");
        };
        let len = self.t.add(left, right);
        // The right items start at the actual length, not the capacity, of the left list.
        let mut items = xs.as_ref().clone();
        items.extend(ys.iter().cloned());
        for offset in 0..xs.len() {
            let i = self.t.int(offset);
            let at = self.t.eq(left, i);
            if self.t.as_bool(at) == Some(false) {
                continue;
            }
            for (slot, y) in items[offset..].iter_mut().zip(ys.iter()) {
                *slot = self.merge(at, y.clone(), slot.clone());
            }
        }
        for (n, cap, exact) in [(left, xs.len(), ex), (right, ys.len(), ey)] {
            if !exact {
                let k = self.t.int(cap);
                let beyond = self.t.lt(k, n);
                self.approx(beyond, &format!("lists longer than {cap} items"));
                if let Type::List(elem) = ty {
                    let live = self.live();
                    let present = self.t.and([live, beyond]);
                    for slot in &mut items[cap..] {
                        let u = self.fresh_under(present, elem);
                        *slot = self.merge(beyond, u, slot.clone());
                    }
                }
            }
        }
        Val::List { len, items: Arc::new(items), exact: ex && ey }
    }

    fn date_in_range(&mut self, d: TermId) -> TermId {
        self.days_between(d, min_date(), max_date())
    }

    /// Input dates and `today()` are facts, in a narrower range than computed dates.
    fn fact_date(&mut self, d: TermId) -> TermId {
        self.fact_dates.insert(d);
        self.days_between(d, value::FACT_MIN_DATE, value::FACT_MAX_DATE)
    }

    fn days_between(&mut self, d: TermId, lo: i64, hi: i64) -> TermId {
        let lo = self.t.int(lo);
        let hi = self.t.int(hi);
        let a = self.t.le(lo, d);
        let b = self.t.le(d, hi);
        self.t.and([a, b])
    }

    fn index(&mut self, base: &Expr, index: &Expr, ty: &Type, span: Span) -> Val {
        let b = self.expr(base);
        let k = self.expr(index);
        match self.force(&b) {
            Val::List { len, items, exact } => {
                let i = self.prim_of(&k, &index.ty);
                let zero = self.t.int(0);
                let lo = self.t.le(zero, i);
                let hi = self.t.lt(i, len);
                let in_range = self.t.and([lo, hi]);
                let out = self.t.not(in_range);
                let detail = SiteDetail::Index {
                    list_text: self.fmt(base),
                    index_text: self.fmt(index),
                    index: i,
                    len,
                };
                self.fail_detail(ErrorKind::Index, span, out, detail);
                let mut v = self.default(ty);
                for j in (0..items.len()).rev() {
                    let jt = self.t.int(j);
                    let c = self.t.eq(i, jt);
                    v = self.merge(c, items[j].clone(), v);
                }
                if !exact {
                    let k = self.t.int(items.len());
                    let beyond = self.t.le(k, i);
                    let reason = format!("lists longer than {} items", self.cfg.list_items);
                    self.approx(beyond, &reason);
                    let live = self.live();
                    let present = self.t.and([live, beyond]);
                    let u = self.fresh_under(present, ty);
                    v = self.merge(beyond, u, v);
                }
                v
            }
            Val::Dict(d) => {
                let key = self.prim_of(&k, &index.ty);
                let (has, v) = self.lookup(&d, key, ty);
                let missing = self.t.not(has);
                let known_keys = self.literal_keys(&d).map(|ks| ks.into_iter().map(|kt| (kt, index.ty.clone())).collect());
                let detail = SiteDetail::MissingKey {
                    dict_text: self.fmt(base),
                    key_text: self.fmt(index),
                    key: Val::Prim(key),
                    key_ty: index.ty.clone(),
                    known_keys,
                };
                self.fail_detail(ErrorKind::MissingKey, span, missing, detail);
                v
            }
            _ => self.unknown(ty, "internal: indexing a value that is not a list or dict"),
        }
    }

    fn lookup(&mut self, d: &Dict, key: TermId, ty: &Type) -> (TermId, Val) {
        match d {
            Dict::Empty => (self.ff(), self.default(ty)),
            Dict::Entries(entries) => {
                let mut has = self.ff();
                let mut v = self.default(ty);
                for (k, x) in entries {
                    let c = self.t.eq(key, *k);
                    has = self.t.or([has, c]);
                    v = self.merge(c, x.clone(), v);
                }
                (has, v)
            }
            Dict::Input { name, args, key: kty, val, present } => {
                let mut a = args.clone();
                a.push(key);
                let mut has = self.leaf(&format!("{name}.has"), &a, &Type::Bool);
                if *kty == Type::Date && !name.starts_with('!') {
                    // An input dict has only fact dates as keys; `key` itself may be computed.
                    let fact = self.days_between(key, value::FACT_MIN_DATE, value::FACT_MAX_DATE);
                    has = self.t.and([has, fact]);
                } else if *kty == Type::Money && !name.starts_with('!') {
                    // An input dict has only whole-cent Money keys; `key` itself may be computed.
                    let hundred = self.t.real(BigRational::from_integer(value::CENTS.into()));
                    let scaled = self.t.mul(key, hundred);
                    let whole_cent = self.t.is_whole(scaled);
                    has = self.t.and([has, whole_cent]);
                }
                self.lookups.push(Lookup { dict: name.clone(), args: args.clone(), key, has });
                let present = self.t.and([*present, has]);
                (has, Val::Input(Arc::new(Input { name: format!("{name}[]"), args: a, ty: val.clone(), present })))
            }
            Dict::Ite(c, x, y) => {
                let (h1, v1) = self.lookup(x, key, ty);
                let (h2, v2) = self.lookup(y, key, ty);
                let has = self.t.ite(*c, h1, h2);
                (has, self.merge(*c, v1, v2))
            }
        }
    }

    fn eval_seq_sym(&mut self, iter: &Expr) -> (TermId, Arc<Vec<Val>>, bool, Type, String) {
        let it = self.expr(iter);
        let (elem_ty, past_reason) = match &iter.ty {
            Type::List(t) => ((**t).clone(), format!("lists longer than {} items", self.cfg.list_items)),
            Type::Dict(k, _) => ((**k).clone(), "iterating over a dict".to_string()),
            _ => (Type::Unit, "internal: iterating over a value that is not a list".to_string()),
        };
        let forced = self.force(&it);
        let keys = match &forced {
            Val::Dict(d) => self.literal_keys(d),
            _ => None,
        };
        let (len, items, exact) = match (forced, keys) {
            (Val::List { len, items, exact }, _) => (len, items, exact),
            (_, Some(keys)) => {
                let len = self.t.int(keys.len());
                (len, Arc::new(keys.into_iter().map(Val::Prim).collect()), true)
            }
            (Val::Dict(d), None) if matches!(&*d, Dict::Entries(es) if es.len() == 1) => {
                let Dict::Entries(es) = &*d else { unreachable!() };
                (self.t.int(1), Arc::new(vec![Val::Prim(es[0].0)]), true)
            }
            (Val::Dict(d), None) => {
                let len = self.fresh_prim(&Type::Int);
                if let Dict::Entries(es) = &*d
                    && !es.is_empty()
                {
                    let one = self.t.int(1);
                    let hi = self.t.int(es.len());
                    let lo_ax = self.t.le(one, len);
                    let hi_ax = self.t.le(len, hi);
                    let ax = self.t.and([lo_ax, hi_ax]);
                    self.axioms.push(ax);
                } else {
                    let zero = self.t.int(0);
                    let nonneg = self.t.le(zero, len);
                    self.axioms.push(nonneg);
                }
                let tt = self.tt();
                self.approx(tt, &past_reason);
                (len, Arc::new(vec![]), false)
            }
            _ => {
                let len = self.fresh_prim(&Type::Int);
                let zero = self.t.int(0);
                let nonneg = self.t.le(zero, len);
                self.axioms.push(nonneg);
                let tt = self.tt();
                self.approx(tt, &past_reason);
                (len, Arc::new(vec![]), false)
            }
        };
        (len, items, exact, elem_ty, past_reason)
    }

    fn eval_iter(&mut self, iter: &Iter) -> SymIter {
        match iter {
            Iter::Single { var, iter } => {
                let (len, items, exact, elem_ty, past_reason) = self.eval_seq_sym(iter);
                let slots = items.iter().map(|v| vec![(*var, v.clone())]).collect();
                SymIter { len, slots, stand_in: vec![(*var, elem_ty)], exact, past_reason }
            }
            Iter::Zip { vars, iters } => {
                let mut seqs = Vec::with_capacity(iters.len());
                for it in iters {
                    seqs.push(self.eval_seq_sym(it));
                }
                let slot_count = seqs.iter().map(|(_, items, _, _, _)| items.len()).min().unwrap_or(0);
                let mut len = seqs[0].0;
                for (l, _, _, _, _) in &seqs[1..] {
                    let lt = self.t.lt(*l, len);
                    len = self.t.ite(lt, *l, len);
                }
                let capped_by_exact = seqs.iter().any(|(l, _, ex, _, _)| {
                    *ex && self.t.as_num(*l).and_then(|r| r.to_integer().to_usize()).is_some_and(|n| n <= slot_count)
                });
                let exact = capped_by_exact || seqs.iter().all(|(_, _, ex, _, _)| *ex);
                let past_reason = seqs
                    .iter()
                    .find(|(_, _, ex, _, _)| !*ex)
                    .map(|(_, _, _, _, r)| r.clone())
                    .unwrap_or_else(|| format!("lists longer than {} items", self.cfg.list_items));
                let mut slots = Vec::with_capacity(slot_count);
                for j in 0..slot_count {
                    let row = vars.iter().enumerate().map(|(k, &v)| (v, seqs[k].1[j].clone())).collect();
                    slots.push(row);
                }
                let stand_in = vars.iter().enumerate().map(|(k, &v)| (v, seqs[k].3.clone())).collect();
                SymIter { len, slots, stand_in, exact, past_reason }
            }
            Iter::Enumerate { index, var, iter, start } => {
                let (len, items, exact, elem_ty, past_reason) = self.eval_seq_sym(iter);
                let start_t = self.prim(start);
                let slots = items
                    .iter()
                    .enumerate()
                    .map(|(j, v)| {
                        let jt = self.t.int(j);
                        let idx = self.t.add(start_t, jt);
                        vec![(*index, Val::Prim(idx)), (*var, v.clone())]
                    })
                    .collect();
                SymIter { len, slots, stand_in: vec![(*index, Type::Int), (*var, elem_ty)], exact, past_reason }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn aggregate(&mut self, agg: Agg, iter: &Iter, cond: Option<&Expr>, elem: &Expr, ty: &Type, span: Span) -> Val {
        self.aggregate_with_explain(agg, iter, cond, elem, ty, span, None)
    }

    #[allow(clippy::too_many_arguments)]
    fn aggregate_with_explain(
        &mut self,
        agg: Agg,
        iter: &Iter,
        cond: Option<&Expr>,
        elem: &Expr,
        ty: &Type,
        span: Span,
        mut all_items: Option<&mut Vec<AllItem>>,
    ) -> Val {
        let SymIter { len, slots, stand_in, exact, past_reason } = self.eval_iter(iter);
        let p = self.path;
        let sort = sort_of(ty);
        let mut acc = match agg {
            Agg::Any => self.ff(),
            Agg::All => self.tt(),
            _ => self.t.zero(sort),
        };
        // Min/max: an item was selected. Any/all: the answer is decided (eval returns early).
        let mut found = self.ff();
        let mut collected: Vec<Val> = vec![];
        let one = self.t.int(1);
        let zero_int = self.t.int(0);
        for (j, bindings) in slots.iter().enumerate() {
            let jt = self.t.int(j);
            let in_j = self.t.lt(jt, len);
            let go = match agg {
                Agg::Any | Agg::All => {
                    let undecided = self.t.not(found);
                    self.t.and([in_j, undecided])
                }
                _ => in_j,
            };
            self.path = self.t.and([p, go]);
            for (var, val) in bindings {
                self.bind(*var, val.clone());
            }
            let c = match cond {
                Some(c) => self.prim(c),
                None => self.tt(),
            };
            let sel = self.t.and([go, c]);
            if agg == Agg::Collect {
                self.path = self.t.and([p, sel]);
                let v = self.expr(elem);
                self.path = p;
                // Append at the number of earlier matches. Unused slots are hidden by len.
                if cond.is_some() {
                    for (i, slot) in collected.iter_mut().enumerate() {
                        let index = self.t.int(i);
                        let next = self.t.eq(acc, index);
                        let take = self.t.and([sel, next]);
                        *slot = self.merge(take, v.clone(), slot.clone());
                    }
                }
                collected.push(v);
                let inc = self.t.ite(sel, one, zero_int);
                acc = self.t.add(acc, inc);
                continue;
            }
            if agg == Agg::Count {
                let inc = self.t.ite(sel, one, zero_int);
                acc = self.t.add(acc, inc);
                self.path = p;
                continue;
            }
            self.path = self.t.and([p, sel]);
            let e = if agg == Agg::All
                && let Some(items_out) = all_items.as_deref_mut()
            {
                let (e, ex) = self.eval_cond_explain(elem, 0);
                let bound: Vec<(String, Val, Type)> = bindings
                    .iter()
                    .map(|(var, val)| {
                        let (name, vty) = self
                            .frames
                            .last()
                            .and_then(|fr| fr.locals.get(var.0 as usize))
                            .map_or(("?".into(), Type::Unit), |l| (l.name.clone(), l.ty.clone()));
                        (name, val.clone(), vty)
                    })
                    .collect();
                items_out.push(AllItem { bindings: bound, active: sel, elem_val: e, elem: ex });
                e
            } else {
                self.prim(elem)
            };
            self.path = p;
            match agg {
                Agg::Sum => {
                    let zero = self.t.zero(self.t.sort(e));
                    let inc = self.t.ite(sel, e, zero);
                    acc = self.t.add(acc, inc);
                }
                Agg::Any => {
                    let hit = self.t.and([sel, e]);
                    found = self.t.or([found, hit]);
                    acc = found;
                }
                Agg::All => {
                    let ne = self.t.not(e);
                    let miss = self.t.and([sel, ne]);
                    found = self.t.or([found, miss]);
                    acc = self.t.not(found);
                }
                _ => {
                    let better = if agg == Agg::Min { self.t.lt(e, acc) } else { self.t.lt(acc, e) };
                    let first = self.t.not(found);
                    let take = self.t.or([first, better]);
                    let take = self.t.and([sel, take]);
                    acc = self.t.ite(take, e, acc);
                    found = self.t.or([found, sel]);
                }
            }
        }
        self.path = p;
        let mut beyond = self.ff();
        if !exact {
            let k = self.t.int(slots.len());
            beyond = self.t.lt(k, len);
            let reached = match agg {
                Agg::Any | Agg::All => {
                    let undecided = self.t.not(found);
                    self.t.and([beyond, undecided])
                }
                _ => beyond,
            };
            self.approx(reached, &past_reason);
            // One stand-in item for all items past the encoded ones: their errors may happen.
            self.path = self.t.and([p, reached]);
            self.tentative += 1;
            for (var, ety) in &stand_in {
                let v = self.fresh(ety);
                self.bind(*var, v);
            }
            let c = match cond {
                Some(c) => self.prim(c),
                None => self.tt(),
            };
            if agg != Agg::Count {
                self.path = self.t.and([p, reached, c]);
                self.expr(elem);
            }
            if matches!(agg, Agg::Min | Agg::Max) {
                self.path = p;
                let nf = self.t.not(found);
                let maybe_empty = self.t.and([nf, beyond]);
                let op = if agg == Agg::Min { "min" } else { "max" };
                self.fail_detail(ErrorKind::Empty, span, maybe_empty, SiteDetail::Empty { op, filtered: cond.is_some(), source_len: Some(len) });
            }
            self.tentative -= 1;
            self.path = p;
            if agg == Agg::Collect {
                let u = self.fresh_prim(&Type::Int);
                acc = self.t.ite(reached, u, acc);
                let live = self.live();
                let present = self.t.and([live, reached]);
                for slot in &mut collected {
                    let u = self.fresh_under(present, &elem.ty);
                    *slot = self.merge(reached, u, slot.clone());
                }
            } else {
                let u = self.fresh_prim(ty);
                acc = self.t.ite(reached, u, acc);
            }
        }
        if matches!(agg, Agg::Min | Agg::Max) {
            let nf = self.t.not(found);
            let nb = self.t.not(beyond);
            let empty = self.t.and([nf, nb]);
            let op = if agg == Agg::Min { "min" } else { "max" };
            self.fail_detail(ErrorKind::Empty, span, empty, SiteDetail::Empty { op, filtered: cond.is_some(), source_len: Some(len) });
        }
        if agg == Agg::Collect {
            return Val::List { len: acc, items: Arc::new(collected), exact };
        }
        Val::Prim(acc)
    }

    fn next_expr(&mut self, iter: &Iter, cond: Option<&Expr>, elem: &Expr, default: Option<&Expr>, ty: &Type, span: Span) -> Val {
        let SymIter { len, slots, stand_in, exact, past_reason } = self.eval_iter(iter);
        let def_val = default.map(|d| self.expr(d));
        let p = self.path;
        let mut found = self.ff();
        let mut result = def_val.unwrap_or_else(|| self.default(ty));
        for (j, bindings) in slots.iter().enumerate() {
            let jt = self.t.int(j);
            let in_j = self.t.lt(jt, len);
            let undecided = self.t.not(found);
            let go = self.t.and([in_j, undecided]);
            self.path = self.t.and([p, go]);
            for (var, val) in bindings {
                self.bind(*var, val.clone());
            }
            let c = match cond {
                Some(c) => self.prim(c),
                None => self.tt(),
            };
            let sel = self.t.and([go, c]);
            self.path = self.t.and([p, sel]);
            let v = self.expr(elem);
            self.path = p;
            result = self.merge(sel, v, result);
            found = self.t.or([found, sel]);
        }
        self.path = p;
        let mut beyond = self.ff();
        if !exact {
            let k = self.t.int(slots.len());
            beyond = self.t.lt(k, len);
            let undecided = self.t.not(found);
            let reached = self.t.and([beyond, undecided]);
            self.approx(reached, &past_reason);
            self.path = self.t.and([p, reached]);
            self.tentative += 1;
            for (var, ety) in &stand_in {
                let v = self.fresh(ety);
                self.bind(*var, v);
            }
            let c = match cond {
                Some(c) => self.prim(c),
                None => self.tt(),
            };
            self.path = self.t.and([p, reached, c]);
            self.expr(elem);
            if default.is_none() {
                self.path = p;
                self.fail_detail(ErrorKind::Empty, span, reached, SiteDetail::Empty { op: "next", filtered: cond.is_some(), source_len: Some(len) });
            }
            self.tentative -= 1;
            self.path = p;
            let live = self.live();
            let present = self.t.and([live, reached]);
            let u = self.fresh_under(present, ty);
            result = self.merge(reached, u, result);
        }
        if default.is_none() {
            let nf = self.t.not(found);
            let nb = self.t.not(beyond);
            let empty = self.t.and([nf, nb]);
            self.fail_detail(ErrorKind::Empty, span, empty, SiteDetail::Empty { op: "next", filtered: cond.is_some(), source_len: Some(len) });
        }
        result
    }

    fn arg_extreme(&mut self, is_max: bool, var: LocalId, iter: &Expr, key: &Expr, ty: &Type, span: Span) -> Val {
        let (len, items, exact, elem_ty, past_reason) = self.eval_seq_sym(iter);
        let p = self.path;
        let mut found = self.ff();
        let mut best_key = self.t.zero(sort_of(&key.ty));
        let mut best_val = self.default(ty);
        for (j, item) in items.iter().enumerate() {
            let jt = self.t.int(j);
            let in_j = self.t.lt(jt, len);
            self.path = self.t.and([p, in_j]);
            self.bind(var, item.clone());
            let k = self.prim(key);
            self.path = p;
            let better = if is_max { self.t.lt(best_key, k) } else { self.t.lt(k, best_key) };
            let first = self.t.not(found);
            let take = self.t.or([first, better]);
            let take = self.t.and([in_j, take]);
            best_key = self.t.ite(take, k, best_key);
            best_val = self.merge(take, item.clone(), best_val);
            found = self.t.or([found, in_j]);
        }
        self.path = p;
        let mut beyond = self.ff();
        if !exact {
            let k = self.t.int(items.len());
            beyond = self.t.lt(k, len);
            self.approx(beyond, &past_reason);
            self.path = self.t.and([p, beyond]);
            self.tentative += 1;
            let stand_in = self.fresh(&elem_ty);
            self.bind(var, stand_in);
            self.expr(key);
            self.path = p;
            let nf = self.t.not(found);
            let maybe_empty = self.t.and([nf, beyond]);
            let op = if is_max { "max" } else { "min" };
            self.fail_detail(ErrorKind::Empty, span, maybe_empty, SiteDetail::Empty { op, filtered: false, source_len: Some(len) });
            self.tentative -= 1;
            let live = self.live();
            let present = self.t.and([live, beyond]);
            let u = self.fresh_under(present, ty);
            best_val = self.merge(beyond, u, best_val);
        }
        let nf = self.t.not(found);
        let nb = self.t.not(beyond);
        let empty = self.t.and([nf, nb]);
        let op = if is_max { "max" } else { "min" };
        self.fail_detail(ErrorKind::Empty, span, empty, SiteDetail::Empty { op, filtered: false, source_len: Some(len) });
        best_val
    }

    fn sorted(&mut self, var: LocalId, iter: &Expr, key: &Expr, reverse: &Expr, ty: &Type) -> Val {
        const MAX_SYMBOLIC_SORT: usize = 4;
        let (len, items, exact, elem_ty, past_reason) = self.eval_seq_sym(iter);
        let rev = self.prim(reverse);
        let p = self.path;
        let mut keys = Vec::with_capacity(items.len());
        let mut valids = Vec::with_capacity(items.len());
        for (j, item) in items.iter().enumerate() {
            let jt = self.t.int(j);
            let in_j = self.t.lt(jt, len);
            self.path = self.t.and([p, in_j]);
            self.bind(var, item.clone());
            keys.push(self.prim(key));
            valids.push(in_j);
        }
        self.path = p;
        let mut beyond = self.ff();
        if !exact {
            let k = self.t.int(items.len());
            beyond = self.t.lt(k, len);
            self.approx(beyond, &past_reason);
            self.path = self.t.and([p, beyond]);
            self.tentative += 1;
            let stand_in = self.fresh(&elem_ty);
            self.bind(var, stand_in);
            self.expr(key);
            self.tentative -= 1;
            self.path = p;
        }
        // Fast path: concrete constant length, direction, and keys -> sort concretely in Rust.
        if exact
            && let Some(n) = self.t.as_num(len).and_then(|r| r.to_integer().to_usize())
            && n == items.len()
            && let Some(rev_bool) = self.t.as_bool(rev)
            && let Some(concrete_keys) = keys.iter().map(|&k| self.t.as_num(k)).collect::<Option<Vec<_>>>()
        {
            let mut pairs: Vec<(BigRational, Val)> = concrete_keys.into_iter().zip(items.iter().cloned()).collect();
            pairs.sort_by(|(ka, _), (kb, _)| if rev_bool { kb.cmp(ka) } else { ka.cmp(kb) });
            let sorted_items: Vec<Val> = pairs.into_iter().map(|(_, v)| v).collect();
            return Val::List { len, items: Arc::new(sorted_items), exact: true };
        }
        if items.len() > MAX_SYMBOLIC_SORT {
            return self.unknown(ty, &format!("sorting a symbolic list longer than {MAX_SYMBOLIC_SORT} items"));
        }
        // Stable bubble sort over the bounded symbolic slots: adjacent swaps with strict `<`
        // preserve original order of equal keys and move invalid slots (`j >= len`) to the end.
        let mut slots: Vec<(TermId, TermId, Val)> = valids.into_iter().zip(keys).zip(items.iter().cloned()).map(|((v, k), x)| (v, k, x)).collect();
        let n = slots.len();
        for pass in 0..n {
            for i in 0..n.saturating_sub(1 + pass) {
                let (va, ka, xa) = slots[i].clone();
                let (vb, kb, xb) = slots[i + 1].clone();
                let lt_asc = self.t.lt(kb, ka);
                let lt_desc = self.t.lt(ka, kb);
                let key_swap = self.t.ite(rev, lt_desc, lt_asc);
                let not_va = self.t.not(va);
                let should = self.t.or([not_va, key_swap]);
                let swap = self.t.and([vb, should]);
                if self.t.as_bool(swap) != Some(false) {
                    slots[i] = (self.t.ite(swap, vb, va), self.t.ite(swap, kb, ka), self.merge(swap, xb.clone(), xa.clone()));
                    slots[i + 1] = (self.t.ite(swap, va, vb), self.t.ite(swap, ka, kb), self.merge(swap, xa, xb));
                }
            }
        }
        let mut out_items: Vec<Val> = slots.into_iter().map(|(_, _, x)| x).collect();
        if !exact {
            let live = self.live();
            let present = self.t.and([live, beyond]);
            for slot in &mut out_items {
                let u = self.fresh_under(present, &elem_ty);
                *slot = self.merge(beyond, u, slot.clone());
            }
        }
        Val::List { len, items: Arc::new(out_items), exact }
    }

    fn reduce(&mut self, acc: LocalId, var: LocalId, iter: &Expr, init: &Expr, body: &Expr, ty: &Type) -> Val {
        let (len, items, exact, elem_ty, past_reason) = self.eval_seq_sym(iter);
        let mut val = self.expr(init);
        let p = self.path;
        for (j, item) in items.iter().enumerate() {
            let jt = self.t.int(j);
            let in_j = self.t.lt(jt, len);
            self.path = self.t.and([p, in_j]);
            self.bind(acc, val.clone());
            self.bind(var, item.clone());
            let next = self.expr(body);
            self.path = p;
            val = self.merge(in_j, next, val);
        }
        if !exact {
            let k = self.t.int(items.len());
            let beyond = self.t.lt(k, len);
            self.approx(beyond, &past_reason);
            self.path = self.t.and([p, beyond]);
            self.tentative += 1;
            let stand_acc = self.fresh(ty);
            let stand_item = self.fresh(&elem_ty);
            self.bind(acc, stand_acc);
            self.bind(var, stand_item);
            self.expr(body);
            self.tentative -= 1;
            self.path = p;
            let live = self.live();
            let present = self.t.and([live, beyond]);
            let u = self.fresh_under(present, ty);
            val = self.merge(beyond, u, val);
        }
        val
    }

    fn builtin(&mut self, op: Builtin, args: &[Expr], ty: &Type, span: Span) -> Val {
        let t = match op {
            Builtin::Min | Builtin::Max => {
                let xs: Vec<TermId> = args.iter().map(|a| self.prim(a)).collect();
                let Some((&first, rest)) = xs.split_first() else { return self.unknown(ty, "internal: min/max of nothing") };
                let mut m = first;
                for &x in rest {
                    let better = if op == Builtin::Min { self.t.lt(x, m) } else { self.t.lt(m, x) };
                    m = self.t.ite(better, x, m);
                }
                m
            }
            Builtin::Abs => {
                let x = self.arg(args, 0, ty);
                let zero = self.t.zero(self.t.sort(x));
                let negative = self.t.lt(x, zero);
                let nx = self.t.neg(x);
                self.t.ite(negative, nx, x)
            }
            Builtin::Floor | Builtin::Ceil | Builtin::Round => return self.round(op, args, ty, span),
            Builtin::Len => {
                let v = match args.first() {
                    Some(a) => self.expr(a),
                    None => return self.unknown(ty, "internal: len of nothing"),
                };
                match self.force(&v) {
                    Val::List { len, .. } => len,
                    Val::Prim(s) => self.t.str_len(s),
                    Val::Dict(d) => match self.literal_keys(&d) {
                        Some(keys) => self.t.int(keys.len()),
                        None => return self.unknown(ty, "the length of a dict"),
                    },
                    _ => return self.unknown(ty, "internal: len of a value that is not a list, text or dict"),
                }
            }
            Builtin::Range => return self.range(args, span),
            Builtin::Date => {
                let y = self.arg(args, 0, &Type::Int);
                let m = self.arg(args, 1, &Type::Int);
                let d = self.arg(args, 2, &Type::Int);
                let valid = self.valid_date(y, m, d);
                let bad = self.t.not(valid);
                self.fail_detail(ErrorKind::Date, span, bad, SiteDetail::DateInvalid { y, m, d });
                // Cache only true calendar triples, including on branches where the
                // constructor failed. Its value there is unobservable, so use the epoch.
                // Any year has a true triple: only the month and day decide (constant ones fold).
                let month_day = self.valid_month_day(y, m, d);
                let days = self.t.days_from_civil(y, m, d);
                let zero = self.t.int(0);
                let epoch = self.t.int(1970);
                let one = self.t.int(1);
                let date = self.t.ite(month_day, days, zero);
                let parts = (self.t.ite(month_day, y, epoch), self.t.ite(month_day, m, one), self.t.ite(month_day, d, one));
                self.calendar.insert(date, parts);
                date
            }
            Builtin::AddMonths => {
                let date = self.arg(args, 0, &Type::Date);
                let n = self.arg(args, 1, &Type::Int);
                let min = self.t.int(-value::MAX_MONTH_SHIFT);
                let max = self.t.int(value::MAX_MONTH_SHIFT);
                let low = self.t.lt(n, min);
                let high = self.t.lt(max, n);
                let bad = self.t.or([low, high]);
                self.fail_detail(ErrorKind::Range, span, bad, SiteDetail::Range { op: "add_months", values: vec![("months".into(), n)] });
                self.add_months(date, n, span)
            }
            Builtin::MonthsBetween => {
                let a = self.arg(args, 0, &Type::Date);
                let b = self.arg(args, 1, &Type::Date);
                self.months_between(a, b)
            }
            Builtin::EndOfMonth => {
                let d = self.arg(args, 0, &Type::Date);
                let (y, m, dd) = self.civil_from_days(d);
                let dim = self.t.days_in_month(y, m);
                let rest = self.t.sub(dim, dd);
                let end = self.t.add(d, rest);
                self.calendar.insert(end, (y, m, dim));
                end
            }
            Builtin::Today => self.today(),
            Builtin::Year | Builtin::Month | Builtin::Day => {
                let d = self.arg(args, 0, &Type::Date);
                // Month-end tests use day(d + 1). Reuse d's fields instead of asking
                // the solver to relate two independent Gregorian decompositions.
                if op == Builtin::Day
                    && let Node::App(Op::Add, args) = self.t.node(d)
                    && matches!(self.t.node(args[1]), Node::Int(n) if n.is_one())
                {
                    let (y, m, day) = self.civil_from_days(args[0]);
                    let last = self.t.days_in_month(y, m);
                    let rollover = self.t.eq(day, last);
                    let first = self.t.int(1);
                    let next = self.t.add_int(day, 1);
                    return Val::Prim(self.t.ite(rollover, first, next));
                }
                let (y, m, dd) = self.civil_from_days(d);
                match op {
                    Builtin::Year => y,
                    Builtin::Month => m,
                    _ => dd,
                }
            }
            Builtin::Must | Builtin::May | Builtin::MustNot => {
                let who = match args.first() {
                    Some(w) => SymNormField::Known(w.ty.clone(), self.expr(w)),
                    None => SymNormField::Absent,
                };
                let action = match args.get(1) {
                    Some(a) => self.prim(a),
                    None => self.t.str(""),
                };
                let (by_some, by_val) = match args.get(2) {
                    Some(by_expr) => {
                        let v = self.expr(by_expr);
                        match self.force(&v) {
                            Val::Opt { some, inner } => {
                                let d = match inner {
                                    Some(x) => self.prim_of(&x, &Type::Date),
                                    None => self.t.int(0),
                                };
                                (some, d)
                            }
                            Val::Prim(d) => (self.tt(), d),
                            _ => (self.ff(), self.t.int(0)),
                        }
                    }
                    None => (self.ff(), self.t.int(0)),
                };
                let consequence = match args.get(3) {
                    Some(e) => SymNormField::Known(e.ty.clone(), self.expr(e)),
                    None => SymNormField::Absent,
                };
                let kind = self.t.int(match op {
                    Builtin::Must => 0,
                    Builtin::May => 1,
                    _ => 2,
                });
                let status = self.t.int(0);
                return Val::Norm(Arc::new(SymNorm { kind, who, action, by_some, by_val, consequence, status }));
            }
            Builtin::Fulfill | Builtin::Breach | Builtin::Excuse => {
                let n = self.norm_of(args.first());
                let status = self.t.int(match op {
                    Builtin::Fulfill => 1,
                    Builtin::Breach => 2,
                    _ => 3,
                });
                return Val::Norm(Arc::new(SymNorm { status, ..n }));
            }
            Builtin::IsPending | Builtin::IsFulfilled | Builtin::IsBreached | Builtin::IsExcused => {
                let n = self.norm_of(args.first());
                let want = self.t.int(match op {
                    Builtin::IsPending => 0,
                    Builtin::IsFulfilled => 1,
                    Builtin::IsBreached => 2,
                    _ => 3,
                });
                self.t.eq(n.status, want)
            }
            Builtin::IsOverdue => {
                let n = self.norm_of(args.first());
                let on = match args.get(1) {
                    Some(a) => self.prim(a),
                    None => self.t.int(0),
                };
                let zero = self.t.int(0);
                let is_must = self.t.eq(n.kind, zero);
                let is_pending = self.t.eq(n.status, zero);
                let past = self.t.lt(n.by_val, on);
                self.t.and([is_must, is_pending, n.by_some, past])
            }
            Builtin::NormBy => {
                let n = self.norm_of(args.first());
                return Val::Opt { some: n.by_some, inner: Some(Arc::new(Val::Prim(n.by_val))) };
            }
            Builtin::NormAction => {
                let n = self.norm_of(args.first());
                n.action
            }
            Builtin::NormKind => {
                let n = self.norm_of(args.first());
                let z = self.t.int(0);
                let o = self.t.int(1);
                let is_must = self.t.eq(n.kind, z);
                let is_may = self.t.eq(n.kind, o);
                let s_must = self.t.str("must");
                let s_may = self.t.str("may");
                let s_must_not = self.t.str("must_not");
                let rest = self.t.ite(is_may, s_may, s_must_not);
                self.t.ite(is_must, s_must, rest)
            }
            Builtin::In => return self.membership(args),
            Builtin::Pow => {
                let x = self.arg(args, 0, ty);
                let n = args.get(1).and_then(|a| match &a.kind {
                    ExprKind::Lit(Lit::Int(n)) => n.to_u32(),
                    _ => None,
                });
                let Some(mut n) = n else { return self.unknown(ty, "internal: a power with an exponent that is not a constant") };
                // Square and multiply.
                let mut result = self.t.num(sort_of(ty), BigRational::one());
                let mut base = x;
                while n > 0 {
                    if n & 1 == 1 {
                        result = self.t.mul(result, base);
                    }
                    n >>= 1;
                    if n > 0 {
                        base = self.t.mul(base, base);
                    }
                }
                result
            }
        };
        Val::Prim(t)
    }

    /// `x in xs`: equal to an item of the list, or a key of the dict.
    fn membership(&mut self, args: &[Expr]) -> Val {
        let (Some(xe), Some(xse)) = (args.first(), args.get(1)) else { return self.unknown(&Type::Bool, "internal: `in` without operands") };
        let x = self.expr(xe);
        let xs = self.expr(xse);
        self.membership_vals(x, xs, &xe.ty, &xse.ty)
    }

    fn membership_vals(&mut self, x: Val, xs: Val, x_ty: &Type, xs_ty: &Type) -> Val {
        let found = match (self.force(&xs), xs_ty) {
            (Val::List { len, items, exact }, _) => {
                let mut found = self.ff();
                for (j, item) in items.iter().enumerate() {
                    let jt = self.t.int(j);
                    let in_j = self.t.lt(jt, len);
                    let same = self.val_eq(item, &x, 0);
                    let hit = self.t.and([in_j, same]);
                    found = self.t.or([found, hit]);
                }
                if !exact {
                    let k = self.t.int(items.len());
                    let beyond = self.t.lt(k, len);
                    let nf = self.t.not(found);
                    let reached = self.t.and([beyond, nf]);
                    let reason = format!("lists longer than {} items", self.cfg.list_items);
                    self.approx(reached, &reason);
                    let maybe = self.fresh_prim(&Type::Bool);
                    let hit = self.t.and([beyond, maybe]);
                    found = self.t.or([found, hit]);
                }
                found
            }
            (Val::Dict(d), Type::Dict(_, vty)) => {
                let key = self.prim_of(&x, x_ty);
                self.lookup(&d, key, vty).0
            }
            _ => return self.unknown(&Type::Bool, "internal: `in` of a value that is not a list or dict"),
        };
        Val::Prim(found)
    }

    /// The keys of a dict literal when they are distinct literals (iteration and `len`).
    fn literal_keys(&self, d: &Dict) -> Option<Vec<TermId>> {
        let Dict::Entries(entries) = d else { return None };
        let mut keys: Vec<TermId> = vec![];
        for (k, _) in entries {
            if !matches!(self.t.node(*k), Node::Bool(_) | Node::Int(_) | Node::Real(_) | Node::Str(_)) {
                return None;
            }
            if !keys.contains(k) {
                keys.push(*k);
            }
        }
        Some(keys)
    }

    fn arg(&mut self, args: &[Expr], i: usize, ty: &Type) -> TermId {
        match args.get(i) {
            Some(a) => self.prim(a),
            None => {
                let tt = self.tt();
                self.approx(tt, "internal: missing builtin argument");
                self.fresh_prim(ty)
            }
        }
    }

    fn round(&mut self, op: Builtin, args: &[Expr], ty: &Type, span: Span) -> Val {
        let x = self.arg(args, 0, ty);
        let x = self.t.to_real(x);
        let digits = match args.get(1) { Some(e) => self.prim(e), None => self.t.int(0) };
        let max = value::MAX_ROUND_DIGITS as i64;
        let lo = self.t.int(-max);
        let hi = self.t.int(max);
        let below = self.t.lt(digits, lo);
        let above = self.t.lt(hi, digits);
        let bad = self.t.or([below, above]);
        let op_name = match op {
            Builtin::Floor => "floor",
            Builtin::Ceil => "ceil",
            _ => "round",
        };
        self.fail_detail(ErrorKind::Range, span, bad, SiteDetail::Range { op: op_name, values: vec![("digits".into(), digits)] });
        let Some(d) = self.t.as_num(digits).map(|d| d.to_integer()) else {
            return self.unknown(ty, "rounding with digits that are not a constant");
        };
        // Out of range: the error above always happens; the value is never used.
        let Some(d) = d.to_i64().filter(|d| d.unsigned_abs() <= max as u64) else { return self.default(ty) };
        let scale = value::decimal_scale(d, *ty == Type::Percent);
        let f = self.t.real(scale.clone());
        let y = self.t.mul(x, f);
        let r = match op {
            Builtin::Floor => self.t.to_int(y),
            Builtin::Ceil => {
                let ny = self.t.neg(y);
                let f = self.t.to_int(ny);
                self.t.neg(f)
            }
            _ => {
                let half = self.t.real(BigRational::new(1.into(), 2.into()));
                let zero = self.t.real(BigRational::zero());
                let nonneg = self.t.le(zero, y);
                let up = self.t.add(y, half);
                let up = self.t.to_int(up);
                let ny = self.t.neg(y);
                let down = self.t.add(ny, half);
                let down = self.t.to_int(down);
                let down = self.t.neg(down);
                self.t.ite(nonneg, up, down)
            }
        };
        if *ty == Type::Int {
            return Val::Prim(r);
        }
        let r = self.t.to_real(r);
        let inv = self.t.real(scale.recip());
        let r = self.t.mul(r, inv);
        Val::Prim(r)
    }

    fn range(&mut self, args: &[Expr], span: Span) -> Val {
        let a = self.arg(args, 0, &Type::Int);
        let b = self.arg(args, 1, &Type::Int);
        let lt = self.t.lt(a, b);
        let diff = self.t.sub(b, a);
        let zero = self.t.int(0);
        let len = self.t.ite(lt, diff, zero);
        let max = self.t.int(MAX_RANGE);
        let too_long = self.t.lt(max, len);
        self.fail_detail(ErrorKind::Range, span, too_long, SiteDetail::Range { op: "range", values: vec![("start".into(), a), ("stop".into(), b), ("len".into(), len)] });
        if let Some(n) = self.t.as_num(len).and_then(|n| n.to_integer().to_usize())
            && n <= EXACT_RANGE
        {
            let items = (0..n).map(|i| Val::Prim(self.t.add_int(a, i))).collect();
            return Val::List { len, items: Arc::new(items), exact: true };
        }
        let items = (0..self.cfg.list_items as usize).map(|i| Val::Prim(self.t.add_int(a, i))).collect();
        Val::List { len, items: Arc::new(items), exact: false }
    }

    /// Invert the forward map once per day term. A valid Gregorian triple is unique.
    /// Never constrain the day itself: even dead branches can contain out-of-range days.
    fn civil_from_days(&mut self, days: TermId) -> (TermId, TermId, TermId) {
        if let Some(&parts) = self.calendar.get(&days) {
            return parts;
        }
        if let Node::Int(n) = self.t.node(days)
            && let Some(n) = n.to_i64().filter(|n| (min_date()..=max_date()).contains(n))
        {
            let (y, m, d) = value::civil_from_days(n);
            return (self.t.int(y), self.t.int(m), self.t.int(d));
        }
        let y = self.fresh_prim(&Type::Int);
        let m = self.fresh_prim(&Type::Int);
        let d = self.fresh_prim(&Type::Int);
        let valid = self.valid_month_day(y, m, d);
        let encoded = self.t.days_from_civil(y, m, d);
        let equal = self.t.eq(days, encoded);
        // Every day number has a triple: the month and day are valid, the year is any.
        let mut parts = vec![valid, equal];
        if self.fact_dates.contains(&days) {
            // Implied by the fact range of `days`; stated so the solver need not derive it.
            let lo = self.t.int(value::FACT_MIN_YEAR);
            let hi = self.t.int(value::FACT_MAX_YEAR);
            parts.push(self.t.le(lo, y));
            parts.push(self.t.le(y, hi));
        }
        let axiom = self.t.and(parts);
        self.definitions.push(Definition { about: vec![y, m, d], axiom });
        self.calendar.insert(days, (y, m, d));
        (y, m, d)
    }

    /// Ordering day numbers is equivalent to ordering (month index, day). Give Z3 the
    /// linear comparison for pairs already compared, even if the comparison came first.
    fn calendar_order(&mut self) {
        if self.calendar.len() < 2 {
            return;
        }
        for i in 0..self.t.nodes.len() {
            let Node::App(op @ (Op::Lt | Op::Le), args) = &self.t.nodes[i] else { continue };
            let (Some(&a), Some(&b)) = (self.calendar.get(&args[0]), self.calendar.get(&args[1])) else { continue };
            let strict = *op == Op::Lt;
            // A stride of 32 keeps even the 31st before day 1 of the next month.
            let mut key = |(y, m, d)| {
                let year = self.t.mul_int(y, 12);
                let month = self.t.add(year, m);
                let base = self.t.mul_int(month, 32);
                (month, self.t.add(base, d))
            };
            let ((ma, ka), (mb, kb)) = (key(a), key(b));
            let cmp = self.t.compare(ka, kb, strict);
            let order = self.t.eq(TermId(i as u32), cmp);
            // Equal month indices imply the same last day, including leap February.
            let same = self.t.eq(ma, mb);
            let different = self.t.not(same);
            let end_a = self.t.days_in_month(a.0, a.1);
            let end_b = self.t.days_in_month(b.0, b.1);
            let equal = self.t.eq(end_a, end_b);
            let month_end = self.t.or([different, equal]);
            let axiom = self.t.and([order, month_end]);
            self.definitions.push(Definition { about: vec![TermId(i as u32)], axiom });
        }
    }

    /// Year in -9999..=9999, month 1..=12, day within the month (Gregorian leap years).
    fn valid_date(&mut self, y: TermId, m: TermId, d: TermId) -> TermId {
        let min = self.t.int(-value::MAX_YEAR);
        let max = self.t.int(value::MAX_YEAR);
        let lo = self.t.le(min, y);
        let hi = self.t.le(y, max);
        let valid = self.valid_month_day(y, m, d);
        self.t.and([lo, hi, valid])
    }

    fn valid_month_day(&mut self, y: TermId, m: TermId, d: TermId) -> TermId {
        let t = &mut self.t;
        let mut conds = Vec::new();
        for (lo, x, hi) in [(1, m, 12), (1, d, 31)] {
            let lo = t.int(lo);
            let hi = t.int(hi);
            conds.push(t.le(lo, x));
            conds.push(t.le(x, hi));
        }
        let dim = self.t.days_in_month(y, m);
        conds.push(self.t.le(d, dim));
        self.t.and(conds)
    }

    /// `add_months(d, n)`: same day `n` months later, clamped to the end of a shorter month.
    fn add_months(&mut self, date: TermId, n: TermId, span: Span) -> TermId {
        let (y, m, d) = self.civil_from_days(date);
        let t = &mut self.t;
        let total = t.add_int(m, -1);
        let total = t.add(total, n);
        let years = t.idiv(total, 12);
        let y2 = t.add(y, years);
        let min = t.int(-value::MAX_YEAR);
        let max = t.int(value::MAX_YEAR);
        let low = t.lt(y2, min);
        let high = t.lt(max, y2);
        let bad = t.or([low, high]);
        let m2 = t.imod(total, 12);
        let m2 = t.add_int(m2, 1);
        self.fail_detail(ErrorKind::Date, span, bad, SiteDetail::DateShift { op: "add_months", base: date, delta: n });
        let dim = self.t.days_in_month(y2, m2);
        let shorter = self.t.lt(dim, d);
        let d2 = self.t.ite(shorter, dim, d);
        let days = self.t.days_from_civil(y2, m2, d2);
        self.calendar.insert(days, (y2, m2, d2));
        days
    }

    /// `months_between(a, b)` as `value::months_between`. `add_months(a, n)` with `n` the month
    /// difference lands in `b`'s month on day `min(day(a), days in b's month)`: compare days only.
    fn months_between(&mut self, a: TermId, b: TermId) -> TermId {
        let (ya, ma, da) = self.civil_from_days(a);
        let (yb, mb, db) = self.civil_from_days(b);
        let years = self.t.sub(yb, ya);
        let n = self.t.mul_int(years, 12);
        let n = self.t.add(n, mb);
        let n = self.t.sub(n, ma);
        let dim = self.t.days_in_month(yb, mb);
        let shorter = self.t.lt(dim, da);
        let xd = self.t.ite(shorter, dim, da);
        let forward = self.t.le(a, b);
        let over = self.t.lt(db, xd);
        let under = self.t.lt(xd, db);
        let less = self.t.add_int(n, -1);
        let more = self.t.add_int(n, 1);
        let fwd = self.t.ite(over, less, n);
        let back = self.t.ite(under, more, n);
        self.t.ite(forward, fwd, back)
    }

    // ---- values ----

    /// A leaf of an input: a constant, or a function of the dict keys it sits under.
    fn leaf(&mut self, name: &str, args: &[TermId], ty: &Type) -> TermId {
        let cents = *ty == Type::Money && !name.starts_with('!');
        let sort = if cents { Sort::Int } else { sort_of(ty) };
        let (t, new) = if args.is_empty() { self.t.var(name, sort) } else { self.t.uf(name, args.to_vec(), sort) };
        if cents {
            let cent = self.t.real(BigRational::new(1.into(), value::CENTS.into()));
            return self.t.mul(t, cent);
        }
        if new {
            let axiom = match ty {
                Type::Enum(id) => {
                    let n = self.program.enum_(*id).variants.len();
                    let zero = self.t.int(0);
                    let n = self.t.int(n);
                    let lo = self.t.le(zero, t);
                    let hi = self.t.lt(t, n);
                    Some(self.t.and([lo, hi]))
                }
                // A fresh value (`!`) may stand for a computed date, so it keeps the wider range.
                Type::Date if name.starts_with('!') => Some(self.date_in_range(t)),
                Type::Date => Some(self.fact_date(t)),
                _ => None,
            };
            if let Some(a) = axiom {
                self.axioms.push(a);
            }
        }
        t
    }

    fn materialize(&mut self, input: &Input) -> Val {
        let Input { name, args, ty, present } = input;
        let child = |name: String, ty: &Type, present: TermId| Val::Input(Arc::new(Input { name, args: args.clone(), ty: ty.clone(), present }));
        match ty {
            Type::Record(id) => {
                let fields: Arc<Vec<Val>> =
                    Arc::new(self.program.record(*id).fields.iter().map(|(f, fty)| child(format!("{name}.{f}"), fty, *present)).collect());
                self.assume_invariants(input, *id, &fields);
                Val::Record(fields)
            }
            Type::Optional(inner) => {
                let some = self.leaf(&format!("{name}?"), args, &Type::Bool);
                let inner_name = if matches!(**inner, Type::Optional(_)) { format!("{name}.val") } else { name.clone() };
                let present = self.t.and([*present, some]);
                Val::Opt { some, inner: Some(Arc::new(child(inner_name, inner, present))) }
            }
            Type::List(elem) => {
                let len = self.leaf(&format!("{name}.len"), args, &Type::Int);
                let zero = self.t.int(0);
                let axiom = self.t.le(zero, len);
                self.axioms.push(axiom);
                // Items past the length are never read, so any value fits them: when the list is
                // nonempty, item 0 shows that some value satisfies the invariants. Guarding each item
                // by `i < len` instead complicates solver queries over lists of records.
                let nonempty = self.t.lt(zero, len);
                let present = self.t.and([*present, nonempty]);
                let items = (0..self.cfg.list_items).map(|i| child(format!("{name}[{i}]"), elem, present)).collect();
                Val::List { len, items: Arc::new(items), exact: false }
            }
            Type::Dict(k, v) => {
                Val::Dict(Arc::new(Dict::Input { name: name.clone(), args: args.clone(), key: (**k).clone(), val: (**v).clone(), present: *present }))
            }
            Type::Unit | Type::Error => Val::Unit,
            Type::Norm => {
                let kind = self.leaf(&format!("{name}.kind"), args, &Type::Int);
                let z = self.t.int(0);
                let three = self.t.int(3);
                let k_lo = self.t.le(z, kind);
                let k_hi = self.t.lt(kind, three);
                let k_ax = self.t.and([k_lo, k_hi]);
                self.axioms.push(k_ax);
                let action = self.leaf(&format!("{name}.action"), args, &Type::Text);
                let by_some = self.leaf(&format!("{name}.by?"), args, &Type::Bool);
                let by_val = self.leaf(&format!("{name}.by"), args, &Type::Date);
                let status = self.leaf(&format!("{name}.status"), args, &Type::Int);
                let four = self.t.int(4);
                let s_lo = self.t.le(z, status);
                let s_hi = self.t.lt(status, four);
                let s_ax = self.t.and([s_lo, s_hi]);
                self.axioms.push(s_ax);
                Val::Norm(Arc::new(SymNorm {
                    kind,
                    who: SymNormField::Unknown,
                    action,
                    by_some,
                    by_val,
                    consequence: SymNormField::Unknown,
                    status,
                }))
            }
            _ => Val::Prim(self.leaf(name, args, ty)),
        }
    }

    /// The value with its top level made concrete (no `Input` or `Ite`).
    fn force(&mut self, v: &Val) -> Val {
        match v {
            Val::Input(i) => self.materialize(i),
            Val::Ite(c, a, b) => {
                let a = self.force(a);
                let b = self.force(b);
                self.combine(*c, a, b)
            }
            _ => v.clone(),
        }
    }

    /// `ite(c, a, b)` of two forced values, one level deep (children stay lazy).
    fn combine(&mut self, c: TermId, a: Val, b: Val) -> Val {
        match (a, b) {
            (Val::Prim(x), Val::Prim(y)) => Val::Prim(self.t.ite(c, x, y)),
            (Val::Record(xs), Val::Record(ys)) if xs.len() == ys.len() => {
                let fields = xs.iter().zip(ys.iter()).map(|(x, y)| self.merge(c, x.clone(), y.clone())).collect();
                Val::Record(Arc::new(fields))
            }
            (Val::Opt { some: s1, inner: i1 }, Val::Opt { some: s2, inner: i2 }) => {
                let some = self.t.ite(c, s1, s2);
                let inner = match (i1, i2) {
                    (Some(x), Some(y)) => Some(Arc::new(self.merge(c, (*x).clone(), (*y).clone()))),
                    (x, None) => x,
                    (None, y) => y,
                };
                Val::Opt { some, inner }
            }
            (Val::List { len: l1, items: i1, exact: e1 }, Val::List { len: l2, items: i2, exact: e2 }) => {
                let len = self.t.ite(c, l1, l2);
                let (short_exact, long_exact) = if i1.len() <= i2.len() { (e1, e2) } else { (e2, e1) };
                let (k, exact) = if i1.len() == i2.len() {
                    (i1.len(), e1 && e2)
                } else if short_exact {
                    // The short list never reaches the extra items: take them from the long one.
                    (i1.len().max(i2.len()), long_exact)
                } else {
                    (i1.len().min(i2.len()), false)
                };
                let items = (0..k)
                    .map(|j| match (i1.get(j), i2.get(j)) {
                        (Some(x), Some(y)) => self.merge(c, x.clone(), y.clone()),
                        (Some(x), None) | (None, Some(x)) => x.clone(),
                        (None, None) => Val::Unit,
                    })
                    .collect();
                Val::List { len, items: Arc::new(items), exact }
            }
            (Val::Dict(x), Val::Dict(y)) => Val::Dict(Arc::new(Dict::Ite(c, x, y))),
            (Val::Norm(x), Val::Norm(y)) => {
                let merge_field = |cx: &mut Self, a: &SymNormField, b: &SymNormField| match (a, b) {
                    (SymNormField::Absent, SymNormField::Absent) => SymNormField::Absent,
                    (SymNormField::Known(t1, v1), SymNormField::Known(t2, v2)) if t1 == t2 => {
                        SymNormField::Known(t1.clone(), cx.merge(c, v1.clone(), v2.clone()))
                    }
                    _ => SymNormField::Unknown,
                };
                let who = merge_field(self, &x.who, &y.who);
                let consequence = merge_field(self, &x.consequence, &y.consequence);
                Val::Norm(Arc::new(SymNorm {
                    kind: self.t.ite(c, x.kind, y.kind),
                    who,
                    action: self.t.ite(c, x.action, y.action),
                    by_some: self.t.ite(c, x.by_some, y.by_some),
                    by_val: self.t.ite(c, x.by_val, y.by_val),
                    consequence,
                    status: self.t.ite(c, x.status, y.status),
                }))
            }
            // Unit, or shapes the type checker rules out.
            (a, _) => a,
        }
    }

    fn merge(&mut self, c: TermId, a: Val, b: Val) -> Val {
        match self.t.as_bool(c) {
            Some(true) => return a,
            Some(false) => return b,
            None => {}
        }
        if same(&a, &b) {
            return a;
        }
        match (&a, &b) {
            (Val::Prim(x), Val::Prim(y)) => Val::Prim(self.t.ite(c, *x, *y)),
            _ => Val::Ite(c, Arc::new(a), Arc::new(b)),
        }
    }

    fn merge_env(&mut self, c: TermId, a: Vec<Option<Val>>, b: Vec<Option<Val>>) -> Vec<Option<Val>> {
        let n = a.len().max(b.len());
        let mut a = a.into_iter();
        let mut b = b.into_iter();
        (0..n)
            .map(|_| match (a.next().flatten(), b.next().flatten()) {
                (Some(x), Some(y)) => Some(self.merge(c, x, y)),
                (x, None) => x,
                (None, y) => y,
            })
            .collect()
    }

    /// Structural equality, as `Value`'s `==` in `eval.rs`.
    fn val_eq(&mut self, a: &Val, b: &Val, depth: u32) -> TermId {
        if same(a, b) {
            return self.tt();
        }
        if depth > MAX_EQ_DEPTH {
            let tt = self.tt();
            self.approx(tt, "comparing deeply nested values");
            return self.fresh_prim(&Type::Bool);
        }
        let fa = self.force(a);
        let fb = self.force(b);
        match (&fa, &fb) {
            (Val::Prim(x), Val::Prim(y)) => self.t.eq(*x, *y),
            (Val::Record(xs), Val::Record(ys)) => {
                let eqs: Vec<TermId> = xs.iter().zip(ys.iter()).map(|(x, y)| self.val_eq(x, y, depth + 1)).collect();
                self.t.and(eqs)
            }
            (Val::Opt { some: s1, inner: i1 }, Val::Opt { some: s2, inner: i2 }) => {
                let inner = match (i1, i2) {
                    (Some(x), Some(y)) => self.val_eq(x, y, depth + 1),
                    _ => self.tt(),
                };
                let flags = self.t.eq(*s1, *s2);
                let none = self.t.not(*s1);
                let rest = self.t.or([none, inner]);
                self.t.and([flags, rest])
            }
            (Val::List { len: l1, items: i1, exact: e1 }, Val::List { len: l2, items: i2, exact: e2 }) => {
                let mut eqs = vec![self.t.eq(*l1, *l2)];
                let k = i1.len().min(i2.len());
                for j in 0..k {
                    let jt = self.t.int(j);
                    let past = self.t.le(*l1, jt);
                    let e = self.val_eq(&i1[j], &i2[j], depth + 1);
                    eqs.push(self.t.or([past, e]));
                }
                let covered = match i1.len().cmp(&i2.len()) {
                    std::cmp::Ordering::Less => *e1,
                    std::cmp::Ordering::Greater => *e2,
                    std::cmp::Ordering::Equal => *e1 || *e2,
                };
                if !covered {
                    let kt = self.t.int(k);
                    let beyond = self.t.lt(kt, *l1);
                    let reason = format!("lists longer than {} items", self.cfg.list_items);
                    self.approx(beyond, &reason);
                    let u = self.fresh_prim(&Type::Bool);
                    let nb = self.t.not(beyond);
                    eqs.push(self.t.or([nb, u]));
                }
                self.t.and(eqs)
            }
            (Val::Unit, Val::Unit) => self.tt(),
            (Val::Norm(x), Val::Norm(y)) => {
                let k_eq = self.t.eq(x.kind, y.kind);
                let a_eq = self.t.eq(x.action, y.action);
                let bs_eq = self.t.eq(x.by_some, y.by_some);
                let no_by = self.t.not(x.by_some);
                let bv_eq = self.t.eq(x.by_val, y.by_val);
                let by_eq = self.t.or([no_by, bv_eq]);
                let s_eq = self.t.eq(x.status, y.status);
                let mut eqs = vec![k_eq, a_eq, bs_eq, by_eq, s_eq];
                let mut need_approx = false;
                for (f1, f2) in [(&x.who, &y.who), (&x.consequence, &y.consequence)] {
                    match (f1, f2) {
                        (SymNormField::Absent, SymNormField::Absent) => {}
                        (SymNormField::Absent, SymNormField::Known(..)) | (SymNormField::Known(..), SymNormField::Absent) => {
                            eqs.push(self.ff());
                        }
                        (SymNormField::Known(t1, v1), SymNormField::Known(t2, v2)) => {
                            if t1 != t2 {
                                eqs.push(self.ff());
                            } else {
                                eqs.push(self.val_eq(v1, v2, depth + 1));
                            }
                        }
                        _ => need_approx = true,
                    }
                }
                let known = self.t.and(eqs);
                if need_approx {
                    self.approx(known, "comparing Norm values");
                    let u = self.fresh_prim(&Type::Bool);
                    self.t.and([known, u])
                } else {
                    known
                }
            }
            _ => {
                let tt = self.tt();
                self.approx(tt, "comparing dicts");
                self.fresh_prim(&Type::Bool)
            }
        }
    }

    fn norm_of(&mut self, expr: Option<&Expr>) -> SymNorm {
        let fallback = |t: &mut Terms| SymNorm {
            kind: t.int(0),
            who: SymNormField::Unknown,
            action: t.str(""),
            by_some: t.bool(false),
            by_val: t.int(0),
            consequence: SymNormField::Unknown,
            status: t.int(0),
        };
        let Some(e) = expr else {
            return fallback(&mut self.t);
        };
        let v = self.expr(e);
        match self.force(&v) {
            Val::Norm(n) => (*n).clone(),
            _ => fallback(&mut self.t),
        }
    }

    fn default(&mut self, ty: &Type) -> Val {
        match ty {
            Type::Record(id) => {
                let fields = self.program.record(*id).fields.iter().map(|(_, fty)| self.default(fty)).collect();
                Val::Record(Arc::new(fields))
            }
            Type::Optional(_) => Val::Opt { some: self.ff(), inner: None },
            Type::List(_) => Val::List { len: self.t.int(0), items: Arc::new(vec![]), exact: true },
            Type::Dict(..) => Val::Dict(Arc::new(Dict::Empty)),
            Type::Unit | Type::Error => Val::Unit,
            Type::Norm => Val::Norm(Arc::new(SymNorm {
                kind: self.t.int(0),
                who: SymNormField::Unknown,
                action: self.t.str(""),
                by_some: self.ff(),
                by_val: self.t.int(0),
                consequence: SymNormField::Unknown,
                status: self.t.int(0),
            })),
            _ => {
                let sort = sort_of(ty);
                Val::Prim(self.t.zero(sort))
            }
        }
    }
}

/// Calendar arithmetic, for a valid month (1..=12) and day of any year.
impl Terms {
    /// Howard Hinnant's `days_from_civil` (value.rs) with floor division by constants.
    pub(crate) fn days_from_civil(&mut self, y: TermId, m: TermId, d: TermId) -> TermId {
        let t = self;
        let two = t.int(2);
        let early = t.le(m, two);
        let y1 = t.add_int(y, -1);
        let yy = t.ite(early, y1, y);
        let era = t.idiv(yy, 400);
        let era400 = t.mul_int(era, 400);
        let yoe = t.sub(yy, era400);
        let m_late = t.add_int(m, -3);
        let m_early = t.add_int(m, 9);
        let mp = t.ite(early, m_early, m_late);
        let mp153 = t.mul_int(mp, 153);
        let mp153 = t.add_int(mp153, 2);
        let doy = t.idiv(mp153, 5);
        let doy = t.add(doy, d);
        let doy = t.add_int(doy, -1);
        let y365 = t.mul_int(yoe, 365);
        let y4 = t.idiv(yoe, 4);
        let y100 = t.idiv(yoe, 100);
        let doe = t.add(y365, y4);
        let doe = t.sub(doe, y100);
        let doe = t.add(doe, doy);
        let days = t.mul_int(era, 146_097);
        let days = t.add(days, doe);
        t.add_int(days, -719_468)
    }
    /// Days in month `m` (1..=12) of year `y`, Gregorian leap years.
    pub(crate) fn days_in_month(&mut self, y: TermId, m: TermId) -> TermId {
        let t = self;
        let zero = t.int(0);
        let m4 = t.imod(y, 4);
        let m100 = t.imod(y, 100);
        let m400 = t.imod(y, 400);
        let div4 = t.eq(m4, zero);
        let div100 = t.eq(m100, zero);
        let not100 = t.not(div100);
        let div400 = t.eq(m400, zero);
        let either = t.or([not100, div400]);
        let leap = t.and([div4, either]);
        let (d28, d29, d30, d31) = (t.int(28), t.int(29), t.int(30), t.int(31));
        let feb_days = t.ite(leap, d29, d28);
        let short: Vec<TermId> = [4, 6, 9, 11]
            .iter()
            .map(|&k| {
                let k = t.int(k);
                t.eq(m, k)
            })
            .collect();
        let is_short = t.or(short);
        let two = t.int(2);
        let is_feb = t.eq(m, two);
        let other = t.ite(is_short, d30, d31);
        t.ite(is_feb, feb_days, other)
    }
}

impl Terms {
    fn add_int(&mut self, a: TermId, k: impl Into<BigInt>) -> TermId {
        let k = self.int(k);
        self.add(a, k)
    }

    fn mul_int(&mut self, a: TermId, k: i64) -> TermId {
        let k = self.int(k);
        self.mul(a, k)
    }
}

/// Cheap identity check: equal terms, shared nodes, or the same input.
fn same(a: &Val, b: &Val) -> bool {
    match (a, b) {
        (Val::Prim(x), Val::Prim(y)) => x == y,
        (Val::Record(x), Val::Record(y)) => Arc::ptr_eq(x, y),
        (Val::Opt { some: s1, inner: i1 }, Val::Opt { some: s2, inner: i2 }) => {
            s1 == s2
                && match (i1, i2) {
                    (None, None) => true,
                    (Some(x), Some(y)) => Arc::ptr_eq(x, y) || same(x, y),
                    _ => false,
                }
        }
        (Val::List { len: l1, items: i1, exact: e1 }, Val::List { len: l2, items: i2, exact: e2 }) => l1 == l2 && e1 == e2 && Arc::ptr_eq(i1, i2),
        (Val::Dict(x), Val::Dict(y)) => Arc::ptr_eq(x, y),
        (Val::Input(x), Val::Input(y)) => Arc::ptr_eq(x, y) || (x.name == y.name && x.args == y.args),
        (Val::Ite(c1, a1, b1), Val::Ite(c2, a2, b2)) => c1 == c2 && Arc::ptr_eq(a1, a2) && Arc::ptr_eq(b1, b2),
        (Val::Norm(x), Val::Norm(y)) => Arc::ptr_eq(x, y),
        (Val::Unit, Val::Unit) => true,
        _ => false,
    }
}

// ---------------------------------------------------------------------------------------------
// Witnesses: inputs and values rendered from a model
// ---------------------------------------------------------------------------------------------

impl SymFunc {
    /// What a query over `roots` asserts besides them, and the leaves it reads: the
    /// definitions about a term it reaches, until no more are reached.
    pub fn cone(&self, roots: &[TermId]) -> (Vec<TermId>, Vec<TermId>) {
        let mut seen = vec![false; self.terms.nodes.len()];
        self.terms.mark(roots, &mut seen);
        let mut kept = vec![false; self.definitions.len()];
        let mut asserts = Vec::new();
        loop {
            let before = asserts.len();
            for (i, d) in self.definitions.iter().enumerate() {
                if !kept[i] && d.about.iter().any(|t| seen[t.0 as usize]) {
                    kept[i] = true;
                    self.terms.mark(&[d.axiom], &mut seen);
                    asserts.push(d.axiom);
                }
            }
            if asserts.len() == before {
                break;
            }
        }
        let leaves = self.terms.leaves().into_iter().filter(|t| seen[t.0 as usize]).collect();
        (asserts, leaves)
    }

    /// Render a state-machine witness (numbered trace for BMC/base, or pre-state + event -> next-state for induction).
    pub fn render_trace_witness(&self, program: &Program, model: &mut Model) -> Option<String> {
        let tr = self.trace.as_ref()?;
        let mut lines = Vec::new();
        let mut ctx_parts: Vec<String> = self.params[..tr.ctx_count]
            .iter()
            .map(|(name, ty)| format!("{name} = {}", self.render_input(program, model, name, &[], ty)))
            .collect();
        if self.terms.find_var(TODAY).is_some() {
            ctx_parts.push(format!("{TODAY} = {}", self.render_input(program, model, TODAY, &[], &Type::Date)));
        }
        if tr.is_induction {
            let pre = self.render_val(program, model, &tr.steps[0].1, &tr.state_ty);
            let ev = tr.steps[1].0.as_ref().map_or_else(|| "?".into(), |e| self.render_val(program, model, e, &tr.event_ty));
            let post = self.render_val(program, model, &tr.steps[1].1, &tr.state_ty);
            ctx_parts.push(format!("{} = {pre}", tr.state_name));
            ctx_parts.push(format!("{} = {ev}", tr.event_name));
            ctx_parts.push(format!("next = {post}"));
            return Some(ctx_parts.join(", "));
        }
        if !ctx_parts.is_empty() {
            lines.push(ctx_parts.join(", "));
        }
        for (i, (ev, st)) in tr.steps.iter().enumerate() {
            let st_s = self.render_val(program, model, st, &tr.state_ty);
            match ev {
                None => lines.push(format!("  {i}. {} -> {st_s}", tr.init_name)),
                Some(ev) => {
                    let ev_s = self.render_val(program, model, ev, &tr.event_ty);
                    lines.push(format!("  {i}. {} = {ev_s} -> {st_s}", tr.event_name));
                }
            }
        }
        Some(lines.join("\n"))
    }

    /// Every parameter as `name = value`. Parts the law never reads show their default value.
    pub fn witness(&self, program: &Program, model: &mut Model) -> String {
        let mut parts: Vec<String> = self.params.iter().map(|(name, ty)| format!("{name} = {}", self.render_input(program, model, name, &[], ty))).collect();
        // The date of application, when the law depends on it.
        if self.terms.find_var(TODAY).is_some() {
            parts.push(format!("{TODAY} = {}", self.render_input(program, model, TODAY, &[], &Type::Date)));
        }
        parts.join(", ")
    }

    fn leaf_value(&self, model: &mut Model, name: &str, args: &[MVal]) -> Option<MVal> {
        if args.is_empty() {
            let t = self.terms.find_var(name)?;
            return model.eval(&self.terms, t);
        }
        for (t, targs) in self.terms.apps_of(name) {
            let vals: Vec<Option<MVal>> = targs.iter().map(|a| model.eval(&self.terms, *a)).collect();
            if vals.len() == args.len() && vals.iter().zip(args).all(|(v, a)| v.as_ref() == Some(a)) {
                return model.eval(&self.terms, t);
            }
        }
        None
    }

    pub fn render_input(&self, program: &Program, model: &mut Model, name: &str, args: &[MVal], ty: &Type) -> String {
        match ty {
            Type::Record(id) => {
                let info = program.record(*id);
                let fields: Vec<String> = info
                    .fields
                    .iter()
                    .map(|(f, fty)| format!("{f}={}", self.render_input(program, model, &format!("{name}.{f}"), args, fty)))
                    .collect();
                format!("{}({})", info.name, fields.join(", "))
            }
            Type::Optional(inner) => match self.leaf_value(model, &format!("{name}?"), args) {
                Some(MVal::Bool(true)) => {
                    let inner_name = if matches!(**inner, Type::Optional(_)) { format!("{name}.val") } else { name.to_string() };
                    self.render_input(program, model, &inner_name, args, inner)
                }
                _ => "None".into(),
            },
            Type::List(elem) => {
                let len = match self.leaf_value(model, &format!("{name}.len"), args) {
                    Some(MVal::Num(n)) => n.to_integer().to_usize().unwrap_or(usize::MAX),
                    _ => 0,
                };
                let shown = len.min(self.list_items as usize);
                let items: Vec<String> = (0..shown).map(|i| self.render_input(program, model, &format!("{name}[{i}]"), args, elem)).collect();
                if len > shown {
                    format!("[{}, ... {} more items of any value]", items.join(", "), len - shown)
                } else {
                    format!("[{}]", items.join(", "))
                }
            }
            Type::Dict(kty, vty) => {
                let mut seen: Vec<MVal> = Vec::new();
                let mut entries = Vec::new();
                for l in self.lookups.iter().filter(|l| l.dict == name) {
                    let largs: Vec<Option<MVal>> = l.args.iter().map(|a| model.eval(&self.terms, *a)).collect();
                    if largs.len() != args.len() || !largs.iter().zip(args).all(|(v, a)| v.as_ref() == Some(a)) {
                        continue;
                    }
                    let Some(key) = model.eval(&self.terms, l.key) else { continue };
                    if seen.contains(&key) {
                        continue;
                    }
                    seen.push(key.clone());
                    let key_text = render_prim(program, kty, Some(&key), self.currency);
                    let mut a = args.to_vec();
                    a.push(key);
                    let value = match model.bool(&self.terms, l.has) {
                        Some(true) => self.render_input(program, model, &format!("{name}[]"), &a, vty),
                        _ => "missing".into(),
                    };
                    entries.push(format!("{key_text}: {value}"));
                }
                format!("{{{}}}", entries.join(", "))
            }
            Type::Unit | Type::Error => "None".into(),
            Type::Norm => {
                let kind = self.leaf_value(model, &format!("{name}.kind"), args);
                let action = self.leaf_value(model, &format!("{name}.action"), args);
                let by_some = self.leaf_value(model, &format!("{name}.by?"), args);
                let by_val = self.leaf_value(model, &format!("{name}.by"), args);
                let status = self.leaf_value(model, &format!("{name}.status"), args);
                render_sym_norm(program, kind.as_ref(), action.as_ref(), by_some.as_ref(), by_val.as_ref(), status.as_ref(), self.currency)
            }
            _ => {
                let v = match self.leaf_value(model, name, args) {
                    Some(MVal::Num(r)) if *ty == Type::Money && !name.starts_with('!') => Some(MVal::Num(r / BigInt::from(value::CENTS))),
                    other => other,
                };
                render_prim(program, ty, v.as_ref(), self.currency)
            }
        }
    }

    /// A computed value (a rule's result) in the model.
    pub fn render_val(&self, program: &Program, model: &mut Model, v: &Val, ty: &Type) -> String {
        match (v, ty) {
            (Val::Prim(t), _) => match model.eval_default(&self.terms, *t) {
                Some(m) => render_prim(program, ty, Some(&m), self.currency),
                None => "?".into(),
            },
            (Val::Record(fields), Type::Record(id)) => {
                let info = program.record(*id);
                let parts: Vec<String> =
                    info.fields.iter().zip(fields.iter()).map(|((f, fty), fv)| format!("{f}={}", self.render_val(program, model, fv, fty))).collect();
                format!("{}({})", info.name, parts.join(", "))
            }
            (Val::Opt { some, inner }, Type::Optional(ity)) => match (model.bool_default(&self.terms, *some), inner) {
                (Some(true), Some(x)) => self.render_val(program, model, x, ity),
                _ => "None".into(),
            },
            (Val::List { len, items, .. }, Type::List(ety)) => {
                let n = match model.eval_default(&self.terms, *len) {
                    Some(MVal::Num(n)) => n.to_integer().to_usize().unwrap_or(0),
                    _ => 0,
                };
                let shown: Vec<String> = items.iter().take(n).map(|x| self.render_val(program, model, x, ety)).collect();
                if n > items.len() { format!("[{}, ...]", shown.join(", ")) } else { format!("[{}]", shown.join(", ")) }
            }
            (Val::Dict(d), Type::Dict(kty, vty)) => self.render_dict(program, model, d, kty, vty),
            (Val::Input(i), _) => {
                let args: Option<Vec<MVal>> = i.args.iter().map(|a| model.eval_default(&self.terms, *a)).collect();
                match args {
                    Some(args) => self.render_input(program, model, &i.name, &args, &i.ty),
                    None => "?".into(),
                }
            }
            (Val::Ite(c, a, b), _) => match model.bool_default(&self.terms, *c) {
                Some(true) => self.render_val(program, model, a, ty),
                Some(false) => self.render_val(program, model, b, ty),
                None => "?".into(),
            },
            (Val::Unit, _) => "None".into(),
            (Val::Norm(n), _) => {
                let kind = model.eval_default(&self.terms, n.kind);
                let action = model.eval_default(&self.terms, n.action);
                let by_some = model.eval_default(&self.terms, n.by_some);
                let by_val = model.eval_default(&self.terms, n.by_val);
                let status = model.eval_default(&self.terms, n.status);
                render_sym_norm(program, kind.as_ref(), action.as_ref(), by_some.as_ref(), by_val.as_ref(), status.as_ref(), self.currency)
            }
            _ => "?".into(),
        }
    }

    fn render_dict(&self, program: &Program, model: &mut Model, d: &Dict, kty: &Type, vty: &Type) -> String {
        match d {
            Dict::Empty => "{}".into(),
            Dict::Entries(entries) => {
                let mut pairs: Vec<(String, String)> = Vec::new();
                for (k, v) in entries {
                    let ks = match model.eval_default(&self.terms, *k) {
                        Some(m) => render_prim(program, kty, Some(&m), self.currency),
                        None => "?".into(),
                    };
                    let vs = self.render_val(program, model, v, vty);
                    if let Some(slot) = pairs.iter_mut().find(|(ek, _)| *ek == ks) {
                        slot.1 = vs;
                    } else {
                        pairs.push((ks, vs));
                    }
                }
                let shown: Vec<String> = pairs.into_iter().map(|(k, v)| format!("{k}: {v}")).collect();
                format!("{{{}}}", shown.join(", "))
            }
            Dict::Input { name, args, .. } => {
                let a: Option<Vec<MVal>> = args.iter().map(|x| model.eval_default(&self.terms, *x)).collect();
                match a {
                    Some(a) => self.render_input(program, model, name, &a, &Type::Dict(Box::new(kty.clone()), Box::new(vty.clone()))),
                    None => "?".into(),
                }
            }
            Dict::Ite(c, a, b) => match model.bool_default(&self.terms, *c) {
                Some(true) => self.render_dict(program, model, a, kty, vty),
                Some(false) => self.render_dict(program, model, b, kty, vty),
                None => "?".into(),
            },
        }
    }

    /// Human-readable explanation notes for a failed `Site`, evaluated on Z3's witness model.
    pub fn explain_site(&self, program: &Program, site: &Site, model: &mut Model) -> Vec<String> {
        let Some(detail) = &site.detail else { return vec![] };
        match detail {
            SiteDetail::Condition(cond) => self.render_cond_failure(program, cond, model).into_iter().collect(),
            SiteDetail::Precondition { callee, args, cond } => {
                let mut notes = Vec::new();
                let fn_name = &program.func(*callee).name;
                let rendered_args: Vec<String> = args
                    .iter()
                    .map(|(n, v, ty)| format!("{n}={}", crate::ir::truncate_text(&self.render_val(program, model, v, ty), 80)))
                    .collect();
                if let Some(reason) = self.render_cond_failure(program, cond, model) {
                    let indented = reason.replace('\n', "\n  ");
                    notes.push(format!("call: {fn_name}({})\n  {indented}", rendered_args.join(", ")));
                } else {
                    notes.push(format!("call: {fn_name}({})", rendered_args.join(", ")));
                }
                notes
            }
            SiteDetail::Invariant { record, fields, cond } => {
                let mut notes = Vec::new();
                let rec_name = &program.record(*record).name;
                let rendered_fields: Vec<String> = fields
                    .iter()
                    .map(|(n, v, ty)| format!("{n}={}", crate::ir::truncate_text(&self.render_val(program, model, v, ty), 80)))
                    .collect();
                if let Some(reason) = self.render_cond_failure(program, cond, model) {
                    let indented = reason.replace('\n', "\n  ");
                    notes.push(format!("record: {rec_name}({})\n  {indented}", rendered_fields.join(", ")));
                } else {
                    notes.push(format!("record: {rec_name}({})", rendered_fields.join(", ")));
                }
                notes
            }
            SiteDetail::Division { expr_text, lhs, lhs_ty, rhs_text, rhs, rhs_ty } => {
                let lv = self.render_val(program, model, lhs, lhs_ty);
                let rv = self.render_val(program, model, rhs, rhs_ty);
                let vals = format!("{lv} / {rv}");
                if *expr_text == vals {
                    vec![format!("division: {vals}")]
                } else if *rhs_text == rv {
                    vec![format!("division: {expr_text} -> {vals}")]
                } else {
                    vec![format!("division: {expr_text} -> {vals} ({rhs_text} = {rv})")]
                }
            }
            SiteDetail::MissingKey { dict_text, key_text, key, key_ty, known_keys } => {
                let kv = self.render_val(program, model, key, key_ty);
                let mut line = if *key_text == kv {
                    format!("missing key: {dict_text}[{kv}]")
                } else {
                    format!("missing key: {dict_text}[{kv}] ({key_text} = {kv})")
                };
                if let Some(ks) = known_keys {
                    if ks.is_empty() {
                        line.push_str(" (dict is empty)");
                    } else {
                        let shown: Vec<String> = ks
                            .iter()
                            .take(6)
                            .map(|(kt, ty)| self.render_val(program, model, &Val::Prim(*kt), ty))
                            .collect();
                        let more = if ks.len() > 6 { format!(", ... ({} more)", ks.len() - 6) } else { String::new() };
                        line.push_str(&format!(" (available keys: {}{more})", shown.join(", ")));
                    }
                }
                vec![line]
            }
            SiteDetail::Index { list_text, index_text, index, len } => {
                let iv = self.render_val(program, model, &Val::Prim(*index), &Type::Int);
                let lv = self.render_val(program, model, &Val::Prim(*len), &Type::Int);
                if *index_text == iv {
                    vec![format!("index {iv} is out of range for `{list_text}` (length {lv})")]
                } else {
                    vec![format!("index {index_text} = {iv} is out of range for `{list_text}` (length {lv})")]
                }
            }
            SiteDetail::Empty { op, filtered, source_len } => {
                let len_s = source_len.map(|l| self.render_val(program, model, &Val::Prim(l), &Type::Int));
                let msg = match (filtered, len_s.as_deref()) {
                    (true, Some("0")) => format!("{op}(...) received an empty sequence (source has 0 items)"),
                    (true, Some(n)) => format!("{op}(...) received an empty sequence (0 of {n} items matched the filter)"),
                    (false, Some(n)) => format!("{op}(...) received an empty sequence (length {n})"),
                    _ => format!("{op}(...) received an empty sequence"),
                };
                vec![msg]
            }
            SiteDetail::DateInvalid { y, m, d } => {
                let ys = self.render_val(program, model, &Val::Prim(*y), &Type::Int);
                let ms = self.render_val(program, model, &Val::Prim(*m), &Type::Int);
                let ds = self.render_val(program, model, &Val::Prim(*d), &Type::Int);
                vec![format!("invalid date: date({ys}, {ms}, {ds})")]
            }
            SiteDetail::DateShift { op, base, delta } => {
                let bs = self.render_val(program, model, &Val::Prim(*base), &Type::Date);
                let ds = self.render_val(program, model, &Val::Prim(*delta), &Type::Int);
                let text = if *op == "add_months" {
                    format!("date out of range: add_months({bs}, {ds}) leaves years -9999..=9999")
                } else {
                    format!("date out of range: {bs} {op} {ds} days leaves years -9999..=9999")
                };
                vec![text]
            }
            SiteDetail::Range { op, values } => {
                let mut get = |i: usize| values.get(i).map(|(_, t)| self.render_val(program, model, &Val::Prim(*t), &Type::Int)).unwrap_or_else(|| "?".into());
                let text = match *op {
                    "range" => format!("range({}, {}) has {} elements (maximum is {MAX_RANGE})", get(0), get(1), get(2)),
                    "add_months" => format!("add_months shift {} is outside -{}..={}", get(0), value::MAX_MONTH_SHIFT, value::MAX_MONTH_SHIFT),
                    other => format!("{other} digits = {} is outside -{}..={}", get(0), value::MAX_ROUND_DIGITS, value::MAX_ROUND_DIGITS),
                };
                vec![text]
            }
            SiteDetail::Repealed { callee, repeals } => {
                let today_s = self.terms.find_var(TODAY).map(|t| self.render_val(program, model, &Val::Prim(t), &Type::Date));
                let today_days = self.terms.find_var(TODAY).and_then(|t| model.eval_default(&self.terms, t)).and_then(|v| match v {
                    MVal::Num(r) => r.to_integer().to_i64(),
                    _ => None,
                });
                for (rep_fn, rep_term) in repeals {
                    if let (Some(td), Some(MVal::Num(rd))) = (today_days, model.eval_default(&self.terms, *rep_term))
                        && let Some(rd) = rd.to_integer().to_i64()
                        && rd <= td
                    {
                        return vec![format!(
                            "on {}, `{}` is repealed from {} by `{}`",
                            value::format_date(td),
                            program.func(*callee).name,
                            value::format_date(rd),
                            program.func(*rep_fn).qualified
                        )];
                    }
                }
                if let Some(ts) = today_s {
                    let f = program.func(*callee);
                    let versions = if f.versions.is_empty() { vec![*callee] } else { f.versions.clone() };
                    let windows: Vec<String> = versions.iter().map(|v| program.func(*v).in_force.describe()).collect();
                    vec![format!("on {ts}, `{}` is not in force (in force {})", f.name, windows.join(", "))]
                } else {
                    vec![]
                }
            }
            SiteDetail::RuleGroup { func, is_conflict, args, rules, ret } => {
                let fn_name = &program.func(*func).name;
                let rendered_args: Vec<String> = args
                    .iter()
                    .map(|(n, v, ty)| format!("{n}={}", crate::ir::truncate_text(&self.render_val(program, model, v, ty), 80)))
                    .collect();
                let header = format!("in {fn_name}({})", rendered_args.join(", "));
                if *is_conflict {
                    let remaining: Vec<&RuleSite> = rules.iter().filter(|r| model.bool_default(&self.terms, r.remaining) == Some(true)).collect();
                    if remaining.is_empty() {
                        let app: Vec<String> = rules
                            .iter()
                            .filter(|r| model.bool_default(&self.terms, r.applicable) == Some(true))
                            .map(|r| format!("{:?}", r.cite))
                            .collect();
                        vec![format!("{header}: every applicable rule is beaten ({})", app.join(", "))]
                    } else {
                        let mut lines = vec![format!("{header}: conflicting rules:")];
                        for r in remaining {
                            let val = r.value.as_ref().map_or_else(|| "?".into(), |v| self.render_val(program, model, v, ret));
                            match &r.quote {
                                Some(q) => lines.push(format!("  {:?} gives {val}: {:?}", r.cite, crate::ir::truncate_text(q, 90))),
                                None => lines.push(format!("  {:?} gives {val}", r.cite)),
                            }
                        }
                        vec![lines.join("\n")]
                    }
                } else {
                    let cites: Vec<String> = rules.iter().map(|r| format!("{:?}", r.cite)).collect();
                    vec![format!("{header}: no rule applies (considered {})", cites.join(", "))]
                }
            }
            SiteDetail::Constant { id } => {
                vec![format!("constant `{}` failed to evaluate", program.const_(*id).name)]
            }
        }
    }

    /// Quotes and beating-cycle notes for a standalone rule-group conflict.
    pub fn explain_conflict(&self, group: &GroupSite, model: &mut Model) -> Vec<String> {
        let mut notes = Vec::new();
        let remaining: Vec<usize> = (0..group.rules.len())
            .filter(|&i| model.bool_default(&self.terms, group.rules[i].remaining) == Some(true))
            .collect();
        if remaining.is_empty() {
            let applicable: Vec<usize> = (0..group.rules.len())
                .filter(|&i| model.bool_default(&self.terms, group.rules[i].applicable) == Some(true))
                .collect();
            let mut edges = Vec::new();
            for &j in &applicable {
                for &i in &applicable {
                    if j != i && group.rules[j].beats.contains(&i) {
                        edges.push(format!("{:?} beats {:?}", group.rules[j].cite, group.rules[i].cite));
                    }
                }
            }
            if !edges.is_empty() {
                notes.push(format!("beating cycle: {}", edges.join(", ")));
            }
        } else {
            let quotes: Vec<String> = remaining
                .iter()
                .filter_map(|&i| {
                    let r = &group.rules[i];
                    let q = r.quote.as_deref()?;
                    Some(format!("  {:?}: {:?}", r.cite, crate::ir::truncate_text(q, 100)))
                })
                .collect();
            if !quotes.is_empty() {
                notes.push(format!("quotes:\n{}", quotes.join("\n")));
            }
        }
        notes
    }

    /// Explain why no rule of `group` applied on the gap witness.
    pub fn explain_gap(&self, program: &Program, group: &GroupSite, model: &mut Model) -> Option<String> {
        const MAX_SHOWN: usize = 8;
        let rules: Vec<&RuleSite> = group.rules.iter().filter(|r| !r.is_else).collect();
        if rules.is_empty() {
            return None;
        }
        let mut lines = vec!["rules did not apply:".to_string()];
        for r in rules.iter().take(MAX_SHOWN) {
            let detail = r
                .cond_explain
                .as_ref()
                .and_then(|ex| self.render_cond_brief(program, ex, model))
                .or_else(|| r.cond_text.clone());
            match detail {
                Some(d) => lines.push(format!("  {:?}: {d}", r.cite)),
                None => lines.push(format!("  {:?}", r.cite)),
            }
        }
        if rules.len() > MAX_SHOWN {
            lines.push(format!("  ... and {} more rules", rules.len() - MAX_SHOWN));
        }
        Some(lines.join("\n"))
    }

    /// One-line summary of why a condition evaluated to False (for gap rules and nested calls).
    fn render_cond_brief(&self, program: &Program, cond: &CondExplain, model: &mut Model) -> Option<String> {
        match cond {
            CondExplain::And { lhs, rhs, lhs_val } => {
                if model.bool_default(&self.terms, *lhs_val) == Some(false) {
                    self.render_cond_brief(program, lhs, model)
                } else {
                    self.render_cond_brief(program, rhs, model)
                }
            }
            CondExplain::Or { lhs, rhs } => {
                let l = self.render_cond_brief(program, lhs, model);
                let r = self.render_cond_brief(program, rhs, model);
                match (l, r) {
                    (Some(a), Some(b)) => Some(format!("{a}; {b}")),
                    (a, b) => a.or(b),
                }
            }
            CondExplain::Not { text, inner_val, .. } => {
                let v = model.bool_default(&self.terms, *inner_val)?;
                Some(format!("{text} = {}", if v { "True" } else { "False" }))
            }
            CondExplain::Cmp { op, lhs_text, lhs, lhs_ty, rhs_text, rhs, rhs_ty, .. } => {
                let lv = self.render_val(program, model, lhs, lhs_ty);
                let rv = self.render_val(program, model, rhs, rhs_ty);
                let sym = op.symbol();
                if lhs_text == &lv && rhs_text == &rv {
                    Some(format!("{lv} {sym} {rv} is False"))
                } else {
                    Some(format!("{lhs_text} {sym} {rhs_text} -> {lv} {sym} {rv} is False"))
                }
            }
            CondExplain::In { x_text, x, x_ty, xs_text, xs, xs_ty } => {
                let xv = self.render_val(program, model, x, x_ty);
                let xsv = crate::ir::truncate_text(&self.render_val(program, model, xs, xs_ty), 80);
                Some(format!("{x_text} ({xv}) not in {xs_text} ({xsv})"))
            }
            CondExplain::All { text, items } => {
                for item in items {
                    if model.bool_default(&self.terms, item.active) == Some(true)
                        && model.bool_default(&self.terms, item.elem_val) == Some(false)
                    {
                        let bs: Vec<String> = item
                            .bindings
                            .iter()
                            .map(|(n, v, ty)| format!("{n} = {}", crate::ir::truncate_text(&self.render_val(program, model, v, ty), 60)))
                            .collect();
                        let inner = self.render_cond_brief(program, &item.elem, model).unwrap_or_else(|| "False".into());
                        return Some(format!("for {}: {inner}", bs.join(", ")));
                    }
                }
                Some(format!("{text} is False"))
            }
            CondExplain::Atom { text, val, .. } => {
                let v = model.bool_default(&self.terms, *val)?;
                Some(format!("{text} = {}", if v { "True" } else { "False" }))
            }
        }
    }

    /// Rich explanation of why a top-level condition (`assert`, `assume`, `invariant`) evaluated to False.
    fn render_cond_failure(&self, program: &Program, cond: &CondExplain, model: &mut Model) -> Option<String> {
        match cond {
            CondExplain::And { lhs, rhs, lhs_val } => {
                if model.bool_default(&self.terms, *lhs_val) == Some(false) {
                    self.render_cond_failure(program, lhs, model)
                } else {
                    self.render_cond_failure(program, rhs, model)
                }
            }
            CondExplain::Or { lhs, rhs } => {
                let mut parts = Vec::new();
                self.collect_false_disjuncts(program, lhs, model, &mut parts);
                self.collect_false_disjuncts(program, rhs, model, &mut parts);
                if parts.is_empty() {
                    None
                } else {
                    let mut out = String::from("failed:");
                    for p in parts {
                        out.push_str("\n  ");
                        out.push_str(&p);
                    }
                    Some(out)
                }
            }
            CondExplain::Not { text, inner, inner_val } => {
                if model.bool_default(&self.terms, *inner_val) != Some(true) {
                    return None;
                }
                match inner.as_ref() {
                    CondExplain::Cmp { op, lhs_text, lhs, lhs_ty, rhs_text, rhs, rhs_ty, .. } => {
                        let lv = self.render_val(program, model, lhs, lhs_ty);
                        let rv = self.render_val(program, model, rhs, rhs_ty);
                        Some(format!("failed: not ({lhs_text} {} {rhs_text}) -> {lv} {} {rv} is True", op.symbol(), op.symbol()))
                    }
                    CondExplain::Atom { callee: Some(cap), .. } => {
                        let mut out = format!("failed: {text} = True");
                        if let Some(extra) = self.format_call_explain(program, cap, model) {
                            out.push_str(&format!(" ({extra})"));
                        }
                        Some(out)
                    }
                    _ => Some(format!("failed: {text} = True")),
                }
            }
            CondExplain::Cmp { op, lhs_text, lhs, lhs_ty, lhs_subs, rhs_text, rhs, rhs_ty, rhs_subs } => {
                let lv = self.render_val(program, model, lhs, lhs_ty);
                let rv = self.render_val(program, model, rhs, rhs_ty);
                let sym = op.symbol();
                let header = if *lhs_text == lv && *rhs_text == rv {
                    format!("failed: {lv} {sym} {rv} is False")
                } else {
                    format!("failed: {lhs_text} {sym} {rhs_text} -> {lv} {sym} {rv} is False")
                };
                let mut lines = vec![header];
                let mut seen = HashSet::new();
                for sub in lhs_subs.iter().chain(rhs_subs.iter()) {
                    if let Some(line) = self.format_sub_explain(program, sub, lhs_text, rhs_text, model, &mut seen) {
                        lines.push(format!("  {line}"));
                    }
                }
                Some(lines.join("\n"))
            }
            CondExplain::In { x_text, x, x_ty, xs_text, xs, xs_ty } => {
                let xv = self.render_val(program, model, x, x_ty);
                let xsv = crate::ir::truncate_text(&self.render_val(program, model, xs, xs_ty), 120);
                Some(format!("failed: {x_text} in {xs_text} -> {xv} not in {xsv}"))
            }
            CondExplain::All { text, items } => {
                for item in items {
                    if model.bool_default(&self.terms, item.active) == Some(true)
                        && model.bool_default(&self.terms, item.elem_val) == Some(false)
                    {
                        let bs: Vec<String> = item
                            .bindings
                            .iter()
                            .map(|(n, v, ty)| format!("{n} = {}", crate::ir::truncate_text(&self.render_val(program, model, v, ty), 80)))
                            .collect();
                        let inner = self.render_cond_failure(program, &item.elem, model);
                        return Some(match inner {
                            Some(d) => {
                                let d = d.strip_prefix("failed: ").unwrap_or(&d);
                                format!("failed for {}: {d}", bs.join(", "))
                            }
                            None => format!("failed for {}", bs.join(", ")),
                        });
                    }
                }
                Some(format!("failed: {text} is False"))
            }
            CondExplain::Atom { text, val, callee } => {
                let v = model.bool_default(&self.terms, *val)?;
                if v {
                    return None;
                }
                let mut lines = vec![format!("failed: {text} = False")];
                if let Some(cap) = callee {
                    if let Some(extra) = self.format_call_explain(program, cap, model) {
                        lines.push(format!("  {extra}"));
                    }
                    for (guard, inner_cond) in &cap.conds {
                        if model.bool_default(&self.terms, *guard) == Some(true)
                            && let Some(why) = self.render_cond_brief(program, inner_cond, model)
                        {
                            lines.push(format!("  {why}"));
                            break;
                        }
                    }
                }
                Some(lines.join("\n"))
            }
        }
    }

    fn collect_false_disjuncts(&self, program: &Program, cond: &CondExplain, model: &mut Model, out: &mut Vec<String>) {
        match cond {
            CondExplain::Or { lhs, rhs } => {
                self.collect_false_disjuncts(program, lhs, model, out);
                self.collect_false_disjuncts(program, rhs, model, out);
            }
            _ => {
                if let Some(b) = self.render_cond_brief(program, cond, model) {
                    out.push(b);
                }
            }
        }
    }

    fn format_sub_explain(
        &self,
        program: &Program,
        sub: &SubExplain,
        lhs_text: &str,
        rhs_text: &str,
        model: &mut Model,
        seen: &mut HashSet<String>,
    ) -> Option<String> {
        let val = crate::ir::truncate_text(&self.render_val(program, model, &sub.val, &sub.ty), 80);
        let extra = sub.callee.as_ref().and_then(|cap| self.format_call_explain(program, cap, model));
        // Skip plain parameter/literal duplicates or whole-operand repeats that carry no extra breakdown.
        if extra.is_none()
            && (sub.text == val
                || sub.text == lhs_text
                || sub.text == rhs_text
                || self.params.iter().any(|(p, _)| p == &sub.text))
        {
            return None;
        }
        let key = format!("{}={val}", sub.text);
        if !seen.insert(key) {
            return None;
        }
        Some(match extra {
            Some(ex) => format!("{} = {val} ({ex})", sub.text),
            None => format!("{} = {val}", sub.text),
        })
    }

    fn format_call_explain(&self, program: &Program, cap: &CallExplain, model: &mut Model) -> Option<String> {
        let mut parts = Vec::new();
        // Winning rules of the called function (with short quote when present).
        let winners: Vec<String> = cap
            .rules
            .iter()
            .filter(|r| model.bool_default(&self.terms, r.remaining) == Some(true))
            .map(|r| match &r.quote {
                Some(q) => format!("by {:?}: {:?}", r.cite, crate::ir::truncate_text(q, 70)),
                None => format!("by {:?}", r.cite),
            })
            .collect();
        if !winners.is_empty() {
            parts.push(winners.join(", "));
        }
        // Locals or return sub-expressions evaluated inside the called function.
        let mut seen = HashSet::new();
        let mut sub_parts = Vec::new();
        for (guard, name, val, ty) in &cap.subs {
            if model.bool_default(&self.terms, *guard) == Some(true) && seen.insert(name.clone()) {
                let v = crate::ir::truncate_text(&self.render_val(program, model, val, ty), 60);
                if name != &v {
                    sub_parts.push(format!("{name} = {v}"));
                }
            }
        }
        if !sub_parts.is_empty() {
            parts.push(sub_parts.join(", "));
        }
        if parts.is_empty() { None } else { Some(parts.join("; ")) }
    }
}

fn expr_has_call(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Call { .. } => true,
        ExprKind::Field { base, .. } | ExprKind::Unwrap(base) => expr_has_call(base),
        _ => false,
    }
}

/// Render a symbolic `Norm` from its component model values.
fn render_sym_norm(
    program: &Program,
    kind: Option<&MVal>,
    action: Option<&MVal>,
    by_some: Option<&MVal>,
    by_val: Option<&MVal>,
    status: Option<&MVal>,
    currency: char,
) -> String {
    let kind_s = match kind {
        Some(MVal::Num(n)) if n.to_integer() == BigInt::from(1) => "may",
        Some(MVal::Num(n)) if n.to_integer() == BigInt::from(2) => "must_not",
        _ => "must",
    };
    let action_s = match action {
        Some(MVal::Str(s)) => format!("{s:?}"),
        _ => "\"\"".into(),
    };
    let mut args = vec![action_s];
    if matches!(by_some, Some(MVal::Bool(true))) {
        args.push(format!("by={}", render_prim(program, &Type::Date, by_val, currency)));
    }
    let status_s = match status {
        Some(MVal::Num(n)) if n.to_integer() == BigInt::from(1) => Some("fulfilled"),
        Some(MVal::Num(n)) if n.to_integer() == BigInt::from(2) => Some("breached"),
        Some(MVal::Num(n)) if n.to_integer() == BigInt::from(3) => Some("excused"),
        _ => None,
    };
    match status_s {
        Some(st) => format!("{kind_s}({}) [{st}]", args.join(", ")),
        None => format!("{kind_s}({})", args.join(", ")),
    }
}

/// A primitive value in Stone syntax: `$350,004`, `27.5%`, `2025-01-01`, `MARRIED_SEPARATE`.
/// `None` (a part the law never read) shows the type's default.
fn render_prim(program: &Program, ty: &Type, v: Option<&MVal>, currency: char) -> String {
    let zero = MVal::Num(BigRational::zero());
    let v = match (v, ty) {
        (Some(v), _) => v.clone(),
        (None, Type::Bool) => MVal::Bool(false),
        (None, Type::Text) => MVal::Str(String::new()),
        (None, _) => zero,
    };
    match (ty, v) {
        (_, MVal::Bool(b)) => if b { "True" } else { "False" }.into(),
        (_, MVal::Str(s)) => format!("{s:?}"),
        (Type::Money, MVal::Num(r)) => value::format_money(&r, Some(currency)),
        (Type::Percent, MVal::Num(r)) => format!("{}%", value::format_rational(&(r * BigRational::from_integer(100.into())))),
        (Type::Date, MVal::Num(r)) => match r.to_integer().to_i64() {
            Some(d) if (min_date()..=max_date()).contains(&d) => value::format_date(d),
            _ => format!("day {}", r.to_integer()),
        },
        (Type::Enum(id), MVal::Num(r)) => {
            let info = program.enum_(*id);
            match r.to_integer().to_usize().and_then(|i| info.variants.get(i)) {
                Some(v) => v.clone(),
                None => format!("{}?{}", info.name, r.to_integer()),
            }
        }
        (Type::Norm, _) => "<norm>".into(),
        (_, MVal::Num(r)) => value::format_rational(&r),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smart_constructors_fold() {
        let mut t = Terms::default();
        let (x, _) = t.var("x", Sort::Int);
        let two = t.int(2);
        let three = t.int(3);
        let five = t.add(two, three);
        assert_eq!(t.as_num(five), Some(BigRational::from_integer(5.into())));
        let c = t.lt(x, two);
        let nc = t.not(c);
        let both = t.and([c, nc]);
        assert_eq!(t.as_bool(both), Some(false));
        let tt = t.bool(true);
        let ff = t.bool(false);
        assert_eq!(t.ite(c, tt, ff), c);
        assert_eq!(t.ite(nc, x, two), t.ite(c, two, x));
        let half = t.real(BigRational::new(1.into(), 2.into()));
        let (r, _) = t.var("r", Sort::Real);
        // Division by a constant is a multiplication.
        let d = t.div(r, half);
        assert!(matches!(t.node(d), Node::App(Op::Mul, _)));
        // Multiplying or dividing by a constant-leaf ite stays linear.
        let rate = t.ite(c, two, three);
        let prod = t.mul(rate, r);
        assert!(t.is_linear(std::iter::once(prod)));
        let quot = t.div(r, rate);
        assert!(t.is_linear(std::iter::once(quot)));
    }

    #[test]
    fn products_with_a_rate_table_stay_linear() {
        let mut t = Terms::default();
        let (x, _) = t.var("x", Sort::Real);
        let (c, _) = t.var("c", Sort::Bool);
        let (d, _) = t.var("d", Sort::Bool);
        let rate = |r: i64| BigRational::new(r.into(), 100.into());
        let (low, high, top) = (t.real(rate(15)), t.real(rate(20)), t.real(rate(50)));
        let inner = t.ite(d, high, top);
        let table = t.ite(c, low, inner);
        let product = t.mul(table, x);
        assert!(t.is_linear([product].into_iter()));
        // Int tables reach Real arithmetic through `to_real`, and divisors can be tables too.
        let (n, _) = t.var("n", Sort::Int);
        let (k1, k2) = (t.int(168), t.int(182));
        let hours = t.ite(c, k1, k2);
        let quota = t.div(x, hours);
        let steps = t.mul(n, table);
        assert!(t.is_linear([quota, steps].into_iter()));
        assert_eq!(t.as_num(quota), None);
        // Two symbolic factors stay a product.
        let square = t.mul(x, x);
        assert!(!t.is_linear([square].into_iter()));
    }

    #[test]
    fn calendar_terms_match_value() {
        let mut t = Terms::default();
        for y in [-9999, -401, -400, -100, -1, 0, 1, 4, 100, 1900, 1969, 1970, 2000, 2023, 2024, 2100, 2400, 9999] {
            for m in 1..=12 {
                let (yt, mt) = (t.int(y), t.int(m));
                let dim = t.days_in_month(yt, mt);
                let expected = value::days_in_month(y, m as u32) as i64;
                assert_eq!(t.as_num(dim), Some(BigRational::from_integer(expected.into())), "{y}-{m}");
                for d in [1, expected] {
                    let dt = t.int(d);
                    let days = t.days_from_civil(yt, mt, dt);
                    let expected = value::days_from_civil(y, m as u32, d as u32);
                    assert_eq!(t.as_num(days), Some(BigRational::from_integer(expected.into())), "{y}-{m}-{d}");
                }
            }
        }
    }

    #[test]
    fn script_and_answer() {
        let mut t = Terms::default();
        let (x, _) = t.var("c.magi", Sort::Real);
        let ten = t.real(BigRational::new(21.into(), 2.into()));
        let gt = t.lt(ten, x);
        let s = t.script(&[gt], &[x], 1000);
        assert_eq!(
            s,
            "(set-option :timeout 1000)\n(declare-const |c.magi| Real)\n(define-fun t2 () Bool (< (/ 21.0 2.0) |c.magi|))\n(assert t2)\n(check-sat)\n(get-info :reason-unknown)\n(get-value (|c.magi|))\n"
        );
        let answer = parse_answer("sat\n(:reason-unknown \"\")\n((|c.magi| (/ 23.0 2.0)))\n(:rlimit 42)\n", 1);
        assert_eq!(answer, Answer::Sat(vec![Some(MVal::Num(BigRational::new(23.into(), 2.into())))]));
        assert_eq!(rlimit_used("sat\n(:rlimit 42)\n"), Some(42));
        assert_eq!(parse_answer("unsat\n(:reason-unknown \"\")\n(error \"model is not available\")\n", 1), Answer::Unsat);
        assert_eq!(parse_answer("(error \"line 3: unknown constant\")\nsat\n", 0), Answer::Unknown("z3 error: line 3: unknown constant".into()));
        let output = run_script("(set-option :timeout 0)\n(check-sat)\n(assert undeclared)", 0, None).unwrap_or_default();
        assert!(matches!(parse_answer(&output, 0), Answer::Unknown(reason) if reason.contains("undeclared")));
        assert!(rlimit_used(&output).is_some());
        // Integers use the plain SMT core instead of z3's default strategy.
        let (n, _) = t.var("n", Sort::Int);
        let one = t.int(1);
        let pos = t.lt(one, n);
        assert!(t.script(&[pos], &[], 1000).contains("(check-sat-using (then simplify solve-eqs smt))\n"));
        assert_eq!(unescape_string("caf\\u{e9}"), "café");
        assert_eq!(encode_string("a\"b\\é"), "\"a\"\"b\\u{5c}\\u{e9}\"");
    }

    #[test]
    fn stop_classification_and_answer_hardening() {
        // Variable or string containing "timeout" in a sat witness is decided, never a timeout.
        let sat_timeout_var = "sat\n(:reason-unknown \"\")\n((|timeout_days| 0))\n(:rlimit 72)\n";
        assert_eq!(classify_stop(sat_timeout_var, 40_000_000, 30_000, true), Stop::Decided);
        assert_eq!(parse_answer(sat_timeout_var, 1), Answer::Sat(vec![Some(MVal::Num(BigRational::zero()))]));

        // Trailing S-expression list after get-value must not overwrite the parsed model.
        let sat_trailing = "sat\n(:reason-unknown \"\")\n((|x| 7))\n(warning \"note\")\n(:rlimit 10)\n";
        assert_eq!(parse_answer(sat_trailing, 1), Answer::Sat(vec![Some(MVal::Num(BigRational::from_integer(7.into())))]));

        // Tactic `canceled` with rlimit reached is deterministic even if wall clock crossed timeout_ms.
        let rlimit_canceled = "unknown\n(:reason-unknown \"canceled\")\n(error \"model is not available\")\n(:rlimit 40004880)\n";
        assert_eq!(classify_stop(rlimit_canceled, 40_000_000, 30_000, true), Stop::Rlimit);

        // Tactic `canceled` well below rlimit is a timeout even if wall_timed_out flag was false.
        let timeout_canceled = "unknown\n(:reason-unknown \"canceled\")\n(error \"model is not available\")\n(:rlimit 209353)\n";
        assert_eq!(classify_stop(timeout_canceled, 40_000_000, 30_000, false), Stop::Timeout);

        // Explicit memout and resource limits reached.
        assert_eq!(classify_stop("unknown\n(:reason-unknown \"memout\")\n(:rlimit 50)\n", 40_000_000, 30_000, false), Stop::Memout);
        assert_eq!(classify_stop("unknown\n(:reason-unknown \"resource limits reached\")\n(:rlimit 50)\n", 40_000_000, 30_000, false), Stop::Rlimit);
        assert_eq!(parse_answer("(error \"line 1: max. resource limit exceeded\")\nunknown\n", 0), Answer::Unknown("max. resource limit exceeded".into()));

        // Invalid setup option must surface its error instead of silently running the body.
        let bad_setup = run_script("(set-option :timeout bad)\n(check-sat)", 0, None).unwrap_or_default();
        assert!(matches!(parse_answer(&bad_setup, 0), Answer::Unknown(reason) if reason.starts_with("z3 error:")), "{bad_setup}");
    }

}
