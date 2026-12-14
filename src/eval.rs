//! Concrete interpreter over `ir`: runs a law on facts and records which rules applied.
//!
//! Semantics mirror `smt.rs` (docs/spec.md, sections 3 to 6): exact rationals, rule groups
//! decided by applicability, `beats` and `else`, and every run-time failure (gap, conflict,
//! missing key, division by zero, failed assert) is an `EvalError` with the law's span.

use crate::diag::{Diagnostic, Span};
use crate::ir::{Agg, BinOp, Block, Builtin, ConstId, Expr, ExprKind, FuncId, Invariant, Iter, Lit, LocalId, Pat, Program, RecordId, RuleGroup, Stmt, Type, UnOp};
use crate::value::{self, NormKind, NormStatus, NormValue, Value};
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{Signed, ToPrimitive, Zero};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

/// Deepest call nesting allowed; deeper recursion is an error, not a stack overflow.
pub const MAX_DEPTH: usize = 1024;
/// Stack of the evaluation thread, sized so `MAX_DEPTH` nested calls fit in debug builds.
const STACK_SIZE: usize = 64 << 20;
/// Longest list `range(a, b)` may build.
pub const MAX_RANGE: usize = 1_000_000;

/// Every run-time error code accepted by `fails(expr, "kind")` in `test` blocks.
pub const ERROR_CODES: &[&str] = &[
    "conflict",
    "gap",
    "missing-key",
    "assert",
    "assume",
    "invariant",
    "repealed",
    "division",
    "recursion",
    "empty",
    "date",
    "range",
    "cycle",
];

/// One evaluated rule group.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupTrace {
    /// Qualified name of the function that owns the group.
    pub func: String,
    /// The function that owns the group; its return type is the type of `value`.
    pub func_id: FuncId,
    pub args: Arc<[Value]>,
    pub count: usize,
    /// Rule groups open around the first of these calls (0 for the outermost group). Functions
    /// without rules add no level, so a group always sits under the group that called it.
    pub depth: usize,
    /// Cites of the rules whose condition was true, before `beats`. The `else` rule is listed when it was used.
    pub applicable: Vec<String>,
    /// Cites of the rules that decided the value, with their quotes.
    pub winners: Vec<(String, Option<String>)>,
    pub value: Value,
}

/// Rule groups in the order they started (a caller's group comes before the groups of its callees).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trace {
    pub groups: Vec<GroupTrace>,
}

/// One step in a concrete state-machine replay: step 0 (`event: None`) is `init`,
/// steps `1..=n` apply `step` to each event.
#[derive(Clone, Debug, PartialEq)]
pub struct ReplayStep {
    pub event: Option<Value>,
    pub state: Value,
    pub trace: Trace,
}

/// A run-time failure. Each maps to a diagnostic with the law's location.
/// Codes: `gap`, `conflict`, `missing-key`, `assert`, `assume`, `invariant`, `division`, `recursion`,
/// `empty`, `date`, `range`, and `internal` for states the type checker should have ruled out.
#[derive(Clone, Debug, PartialEq)]
pub enum EvalError {
    Failed(Diagnostic),
}

impl EvalError {
    pub fn diagnostic(&self) -> &Diagnostic {
        match self {
            EvalError::Failed(d) => d,
        }
    }
}

type R<T> = Result<T, EvalError>;

fn fail(code: &'static str, message: impl Into<String>, span: Span) -> EvalError {
    EvalError::Failed(Diagnostic::error(code, message, span))
}

fn internal(message: impl std::fmt::Display, span: Span) -> EvalError {
    fail("internal", format!("internal error: {message}"), span)
}

/// Run `func` with `args` (one value per parameter, already typed), applying the law as in force today.
pub fn call(program: &Program, func: FuncId, args: Vec<Value>) -> Result<(Value, Trace), EvalError> {
    Evaluator::new(program).call(func, args)
}

/// `call` with `today()` set to `today` (days since 1970): the law as in force on that date.
pub fn call_at(program: &Program, func: FuncId, args: Vec<Value>, today: i64) -> Result<(Value, Trace), EvalError> {
    Evaluator::at(program, today).call(func, args)
}

/// Replay `events` from `init(ctx...)` through `step(ctx..., state, event)` at `today`.
/// Returns the final state and the numbered steps (`0..=events.len()`).
pub fn replay_at(
    program: &Program,
    init: FuncId,
    step: FuncId,
    ctx: Vec<Value>,
    events: Vec<Value>,
    today: i64,
) -> Result<(Value, Vec<ReplayStep>), EvalError> {
    let mut ev = Evaluator::at(program, today);
    let (mut state, init_trace) = ev.call(init, ctx.clone())?;
    let mut steps = Vec::with_capacity(events.len() + 1);
    steps.push(ReplayStep { event: None, state: state.clone(), trace: init_trace });
    for event in events {
        let mut args = ctx.clone();
        args.push(state);
        args.push(event.clone());
        let (next, step_trace) = ev.call(step, args)?;
        steps.push(ReplayStep { event: Some(event), state: next.clone(), trace: step_trace });
        state = next;
    }
    Ok((state, steps))
}

/// Replay `events` at today's system date (UTC).
pub fn replay(
    program: &Program,
    init: FuncId,
    step: FuncId,
    ctx: Vec<Value>,
    events: Vec<Value>,
) -> Result<(Value, Vec<ReplayStep>), EvalError> {
    replay_at(program, init, step, ctx, events, value::system_today())
}

/// Evaluate a top-level constant.
pub fn constant(program: &Program, id: ConstId) -> Result<Value, EvalError> {
    Evaluator::new(program).constant(id)
}

/// Run one `test` block.
pub fn run_test(program: &Program, test: &crate::ir::Test) -> Result<(), EvalError> {
    let mut ev = Evaluator::with_mode(program, Mode::Test(test.at));
    ev.on_big_stack(|ev| {
        let mut frame = Frame::new(None, test.locals.len());
        ev.exec_block(&test.body, &mut frame)?;
        Ok(())
    })
}

/// Run every assertion after linking, sharing constant values but not generator locals.
pub(crate) fn module_assertions(program: &Program) -> Vec<Diagnostic> {
    let mut ev = Evaluator::with_mode(program, Mode::ModuleAssert);
    let mut diagnostics = vec![];
    let result = ev.on_big_stack(|ev| {
        for stmt in &program.assertions {
            if let Err(EvalError::Failed(d)) = ev.exec(stmt, &mut Frame::new(None, 0)) {
                diagnostics.push(d);
            }
        }
        Ok(())
    });
    if let Err(EvalError::Failed(d)) = result {
        diagnostics.push(d);
    }
    diagnostics
}

/// Rule tables and citations are needed before functions and amendments are lowered.
pub(crate) fn comptime(program: &Program, expr: &Expr) -> R<Value> {
    let mut ev = Evaluator::with_mode(program, Mode::RuleTable);
    ev.on_big_stack(|ev| ev.eval(expr, &mut Frame::new(None, 0)))
}

#[derive(Clone)]
enum ConstState {
    Todo,
    Running,
    Done(Value),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Run(i64),
    Test(Option<i64>),
    RuleTable,
    ModuleAssert,
}

/// Runs functions of one program. Constants are computed on first use and kept across calls.
pub struct Evaluator<'p> {
    program: &'p Program,
    consts: Vec<ConstState>,
    trace: Trace,
    trace_slots: HashMap<(FuncId, Arc<[Value]>), usize>,
    depth: usize,
    /// Rule groups being evaluated: the trace depth of the next group.
    group_depth: usize,
    mode: Mode,
}

struct Frame {
    /// `None` while evaluating a constant.
    func: Option<FuncId>,
    locals: Vec<Option<Value>>,
    /// Index of the rule currently being evaluated in `func`'s rule group (for `prior`).
    rule_index: Option<usize>,
    /// Memoized `prior` results per amending origin within one rule-group evaluation.
    prior_cache: HashMap<String, R<Value>>,
}

impl Frame {
    fn new(func: Option<FuncId>, local_count: usize) -> Frame {
        Frame { func, locals: vec![None; local_count], rule_index: None, prior_cache: HashMap::new() }
    }

    fn set(&mut self, id: LocalId, value: Value) {
        let i = id.0 as usize;
        if i >= self.locals.len() {
            self.locals.resize(i + 1, None);
        }
        self.locals[i] = Some(value);
    }
}

enum Flow {
    Next,
    Return(Value),
}

impl<'p> Evaluator<'p> {
    /// An evaluator applying the law as in force today (the system date, UTC).
    pub fn new(program: &'p Program) -> Evaluator<'p> {
        Evaluator::at(program, value::system_today())
    }

    /// An evaluator applying the law as in force on `today` (days since 1970).
    pub fn at(program: &'p Program, today: i64) -> Evaluator<'p> {
        Self::with_mode(program, Mode::Run(today))
    }

    fn with_mode(program: &'p Program, mode: Mode) -> Evaluator<'p> {
        Evaluator {
            program,
            consts: vec![ConstState::Todo; program.consts.len()],
            trace: Trace::default(),
            trace_slots: HashMap::new(),
            depth: 0,
            group_depth: 0,
            mode,
        }
    }

    fn require_today(&self, span: Span) -> R<i64> {
        match self.mode {
            Mode::Run(day) | Mode::Test(Some(day)) => Ok(day),
            Mode::Test(None) => Err(fail("no-date", "this test reaches `today()` or a dated law; add `at date(YYYY, M, D)` to the test", span)),
            Mode::RuleTable | Mode::ModuleAssert => Err(fail("no-date", "a build-time expression cannot depend on the date of application", span)),
        }
    }

    /// Run `func` with `args` and return its value and the trace of this call.
    pub fn call(&mut self, func: FuncId, args: Vec<Value>) -> Result<(Value, Trace), EvalError> {
        self.on_big_stack(|ev| {
            ev.trace = Trace::default();
            ev.trace_slots.clear();
            ev.depth = 0;
            ev.group_depth = 0;
            let f = ev.program.func(func);
            if args.len() != f.params.len() {
                return Err(internal(format!("`{}` takes {} arguments, got {}", f.name, f.params.len(), args.len()), f.span));
            }
            for (param, arg) in f.params.iter().zip(&args) {
                let local = f.local(*param);
                ev.check_input(&local.ty, arg, &local.name)?;
            }
            // A `repealed` error of the called function points at its `@in_force`.
            let span = if f.in_force.dated() { f.in_force.span } else { f.span };
            let value = ev.invoke(func, args, span)?;
            Ok((value, std::mem::take(&mut ev.trace)))
        })
    }

    /// Value of a constant (memoized).
    pub fn constant(&mut self, id: ConstId) -> Result<Value, EvalError> {
        let span = self.program.const_(id).span;
        self.on_big_stack(|ev| {
            ev.depth = 0;
            ev.const_value(id, span)
        })
    }

    // Recursion in the law becomes recursion in this tree walker; a dedicated thread gives it a
    // known stack so `MAX_DEPTH` is reached before the stack runs out.
    // TODO: an explicit evaluation stack would remove the thread; not worth it at this size.
    fn on_big_stack<T: Send>(&mut self, run: impl FnOnce(&mut Self) -> R<T> + Send) -> R<T> {
        std::thread::scope(|scope| {
            let handle = std::thread::Builder::new().stack_size(STACK_SIZE).spawn_scoped(scope, || run(self));
            match handle {
                Ok(handle) => match handle.join() {
                    Ok(result) => result,
                    Err(panic) => std::panic::resume_unwind(panic),
                },
                Err(e) => Err(internal(format!("cannot start the evaluation thread: {e}"), Span::default())),
            }
        })
    }

    fn const_value(&mut self, id: ConstId, span: Span) -> R<Value> {
        match &self.consts[id.0 as usize] {
            ConstState::Done(v) => return Ok(v.clone()),
            ConstState::Running => {
                let name = &self.program.const_(id).name;
                return Err(fail("cycle", format!("constant `{name}` depends on itself"), span));
            }
            ConstState::Todo => {}
        }
        self.consts[id.0 as usize] = ConstState::Running;
        let info = self.program.const_(id);
        let mut frame = Frame::new(None, 0);
        let result = self.eval(&info.value, &mut frame);
        self.consts[id.0 as usize] = match &result {
            Ok(v) => ConstState::Done(v.clone()),
            Err(_) => ConstState::Todo,
        };
        result
    }

    /// Facts must satisfy the invariants of every record in them, at any depth.
    fn check_input(&mut self, ty: &Type, v: &Value, path: &str) -> R<()> {
        match (ty, v) {
            (Type::Record(id), Value::Record(_, fields)) => {
                let info = self.program.record(*id);
                if let Some((inv, msg)) = self.broken_invariant(*id, fields)? {
                    let detail = match msg {
                        Some(m) => format!("{m} (`{}`)", inv.text),
                        None => format!("`{}`", inv.text),
                    };
                    let message = format!("the input `{path}` breaks an invariant of `{}`: {detail}", info.name);
                    let mut d = Diagnostic::error("invariant", message, inv.span);
                    d.labels[0].1 = format!("invariant of `{}`", info.name);
                    return Err(EvalError::Failed(d));
                }
                for ((name, fty), fv) in info.fields.iter().zip(fields) {
                    self.check_input(fty, fv, &format!("{path}.{name}"))?;
                }
            }
            (Type::Optional(t), Value::Opt(Some(x))) => self.check_input(t, x, path)?,
            (Type::List(t), Value::List(items)) => {
                for (i, x) in items.iter().enumerate() {
                    self.check_input(t, x, &format!("{path}[{i}]"))?;
                }
            }
            (Type::Dict(kt, vt), Value::Dict(pairs)) => {
                for (k, x) in pairs {
                    let key = value::format_value(self.program, kt, k);
                    self.check_input(vt, x, &format!("{path}[{key}]"))?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// The first invariant of `record` that `fields` break, with its optional evaluated message.
    fn broken_invariant(&mut self, record: RecordId, fields: &[Value]) -> R<Option<(&'p Invariant, Option<String>)>> {
        let program = self.program;
        for inv in &program.record(record).invariants {
            if self.depth >= MAX_DEPTH {
                let name = &program.record(record).name;
                return Err(fail("recursion", format!("invariants nested deeper than {MAX_DEPTH} (in `{name}`)"), inv.span));
            }
            let mut frame = Frame::new(None, inv.locals.len());
            for (i, v) in fields.iter().enumerate() {
                frame.set(LocalId(i as u32), v.clone());
            }
            self.depth += 1;
            let holds = self.eval_bool(&inv.cond, &mut frame);
            let holds = match holds {
                Ok(h) => h,
                Err(e) => {
                    self.depth -= 1;
                    return Err(e);
                }
            };
            if !holds {
                let msg = self.eval_message(inv.message.as_ref(), &mut frame);
                self.depth -= 1;
                return Ok(Some((inv, msg?)));
            }
            self.depth -= 1;
        }
        Ok(None)
    }

    /// A record built in code: it must satisfy its invariants.
    fn construct(&mut self, record: RecordId, fields: Vec<Value>, span: Span) -> R<Value> {
        if let Some((inv, msg)) = self.broken_invariant(record, &fields)? {
            let name = &self.program.record(record).name;
            let detail = match msg {
                Some(m) => format!(": {m}"),
                None => String::new(),
            };
            let d = Diagnostic::error("invariant", format!("this `{name}` breaks its invariant `{}`{detail}", inv.text), span)
                .with_label(inv.span, format!("invariant of `{name}`"));
            return Err(EvalError::Failed(d));
        }
        Ok(Value::Record(record, fields))
    }

    fn invoke(&mut self, id: FuncId, args: Vec<Value>, span: Span) -> R<Value> {
        if self.depth >= MAX_DEPTH {
            let name = &self.program.func(id).qualified;
            return Err(fail("recursion", format!("recursion deeper than {MAX_DEPTH} calls (in `{name}`)"), span));
        }
        let id = self.version_in_force(id, span)?;
        let f = self.program.func(id);
        let mut frame = Frame::new(Some(id), f.locals.len());
        for (param, arg) in f.params.iter().zip(args) {
            frame.set(*param, arg);
        }
        self.depth += 1;
        let flow = self.exec_block(&f.body, &mut frame);
        self.depth -= 1;
        match flow? {
            Flow::Return(v) => Ok(v),
            Flow::Next if f.ret == Type::Unit => Ok(Value::Unit),
            Flow::Next => Err(internal(format!("`{}` ended without a return", f.name), f.span)),
        }
    }

    /// The version of `id` in force at `today`, or a `repealed` error. Every repeal date is
    /// evaluated (their errors propagate) before the windows are compared, as in `smt.rs`.
    fn version_in_force(&mut self, id: FuncId, span: Span) -> R<FuncId> {
        let f = self.program.func(id);
        if f.versions.is_empty() && f.in_force.always() {
            return Ok(id);
        }
        let today_days = self.require_today(span)?;
        let mut repealed = None;
        for &r in &f.in_force.repealed_by {
            match self.invoke(r, vec![], span)? {
                Value::Date(d) if d <= today_days => repealed = repealed.or(Some((r, d))),
                Value::Date(_) => {}
                other => return Err(internal(format!("repeal date {other:?}"), span)),
            }
        }
        let versions = if f.versions.is_empty() { std::slice::from_ref(&f.id) } else { f.versions.as_slice() };
        if repealed.is_none()
            && let Some(v) = versions.iter().find(|v| self.program.func(**v).in_force.contains(today_days))
        {
            return Ok(*v);
        }
        let today = value::format_date(today_days);
        let mut d = Diagnostic::error("repealed", format!("`{}` is not in force on {today}", f.name), span);
        match repealed {
            Some((r, day)) => d = d.with_note(format!("repealed from {} by `{}`", value::format_date(day), self.program.func(r).qualified)),
            None => {
                let windows: Vec<String> = versions.iter().map(|v| self.program.func(*v).in_force.describe()).collect();
                d = d.with_note(format!("in force {}", windows.join(", ")));
            }
        }
        Err(EvalError::Failed(d.with_note("set the date of application with `--at YYYY-MM-DD`")))
    }

    fn exec_block(&mut self, block: &Block, frame: &mut Frame) -> R<Flow> {
        for stmt in block {
            if let Flow::Return(v) = self.exec(stmt, frame)? {
                return Ok(Flow::Return(v));
            }
        }
        Ok(Flow::Next)
    }

    fn exec(&mut self, stmt: &Stmt, frame: &mut Frame) -> R<Flow> {
        match stmt {
            Stmt::Let { local, value } => {
                let v = self.eval(value, frame)?;
                frame.set(*local, v);
                Ok(Flow::Next)
            }
            Stmt::Return(e) => Ok(Flow::Return(self.eval(e, frame)?)),
            Stmt::If { cond, then, else_ } => {
                if self.eval_bool(cond, frame)? {
                    self.exec_block(then, frame)
                } else {
                    self.exec_block(else_, frame)
                }
            }
            Stmt::Match { scrutinee, arms, span } => {
                let v = self.eval(scrutinee, frame)?;
                for arm in arms {
                    let hit = arm.patterns.iter().any(|pat| match (pat, &v) {
                        (Pat::Int(i), Value::Int(n)) => i == n,
                        (Pat::Variant(e, i), Value::Enum(e2, i2)) => e == e2 && i == i2,
                        (Pat::None, Value::Opt(inner)) => inner.is_none(),
                        (Pat::Some(local), Value::Opt(Some(inner))) => {
                            frame.set(*local, (**inner).clone());
                            true
                        }
                        (Pat::Wildcard, _) => true,
                        _ => false,
                    });
                    if hit {
                        return self.exec_block(&arm.body, frame);
                    }
                }
                Err(internal("no case of the match applies", *span))
            }
            Stmt::Rules(group) => Ok(Flow::Return(self.eval_group(group, frame)?)),
            Stmt::Assert { cond, message, span } => {
                if matches!(self.mode, Mode::Test(_) | Mode::ModuleAssert) {
                    match &cond.kind {
                        ExprKind::Binary { op: op @ (BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge), lhs, rhs } => {
                            let l = self.eval(lhs, frame)?;
                            let r = self.eval(rhs, frame)?;
                            let holds = match binary(*op, l.clone(), r.clone(), cond.span)? {
                                Value::Bool(b) => b,
                                other => return Err(internal(format!("expected a Bool, found {other:?}"), cond.span)),
                            };
                            if holds {
                                return Ok(Flow::Next);
                            }
                            let msg = match self.eval_message(message.as_ref(), frame)? {
                                Some(m) => format!("assertion failed: {m}"),
                                None => "assertion failed".into(),
                            };
                            let cur = Some(self.program.currency(span.file));
                            let ls = value::format_value_with_currency(self.program, &lhs.ty, &l, cur);
                            let rs = value::format_value_with_currency(self.program, &rhs.ty, &r, cur);
                            let d = Diagnostic::error("assert", msg, *span).with_note(format!("left: {ls}, right: {rs}"));
                            return Err(EvalError::Failed(d));
                        }
                        ExprKind::Fails { expr, kind } => {
                            let (ok, detail) = self.eval_fails(expr, kind.as_deref(), *span, frame)?;
                            if ok {
                                return Ok(Flow::Next);
                            }
                            let msg = match self.eval_message(message.as_ref(), frame)? {
                                Some(m) => format!("assertion failed: {m}"),
                                None => "assertion failed".into(),
                            };
                            let mut d = Diagnostic::error("assert", msg, *span);
                            if let Some(note) = detail {
                                d = d.with_note(note);
                            }
                            return Err(EvalError::Failed(d));
                        }
                        _ => {}
                    }
                }
                if self.eval_bool(cond, frame)? {
                    Ok(Flow::Next)
                } else {
                    let msg = match self.eval_message(message.as_ref(), frame)? {
                        Some(m) => format!("assertion failed: {m}"),
                        None => "assertion failed".into(),
                    };
                    Err(fail("assert", msg, *span))
                }
            }
            Stmt::Assume { cond, message, span } => {
                if self.eval_bool(cond, frame)? {
                    Ok(Flow::Next)
                } else {
                    let msg = match self.eval_message(message.as_ref(), frame)? {
                        Some(m) => format!("assumption violated: {m}"),
                        None => "assumption violated".into(),
                    };
                    Err(fail("assume", msg, *span))
                }
            }
        }
    }

    /// docs/spec.md section 5: applicable rules, minus beaten ones, `else` as fallback, then all
    /// remaining bodies must agree.
    fn eval_group(&mut self, group: &RuleGroup, frame: &mut Frame) -> R<Value> {
        let Some(func_id) = frame.func else {
            return Err(internal("rule group outside a function", group.span));
        };
        let func = self.program.func(func_id);
        let rules = &group.rules;
        let args: Arc<[Value]> = func.params.iter().filter_map(|p| frame.locals[p.0 as usize].clone()).collect();
        let depth = self.group_depth;
        // Deduplicate only the trace, never the evaluation (nested calls count too).
        let slot = *self.trace_slots.entry((func_id, args.clone())).or_insert_with(|| {
            let slot = self.trace.groups.len();
            self.trace.groups.push(GroupTrace {
                func: func.qualified.clone(),
                func_id,
                args,
                count: 0,
                depth,
                applicable: vec![],
                winners: vec![],
                value: Value::Unit,
            });
            slot
        });
        self.trace.groups[slot].count += 1;
        self.group_depth += 1;
        let decided = self.decide(group, frame, func_id);
        self.group_depth -= 1;
        let (applicable, candidates, value) = decided?;
        let entry = &mut self.trace.groups[slot];
        entry.applicable = applicable.iter().map(|&i| rules[i].cite.clone()).collect();
        entry.winners = candidates.iter().map(|&i| (rules[i].cite.clone(), rules[i].quote.clone())).collect();
        entry.value = value.clone();
        Ok(value)
    }

    /// Applicable rules, the rules left after `beats`, and the value they agree on.
    fn decide(&mut self, group: &RuleGroup, frame: &mut Frame, func_id: FuncId) -> R<(Vec<usize>, Vec<usize>, Value)> {
        let all: Vec<usize> = (0..group.rules.len()).collect();
        self.decide_subset(group, &all, frame, func_id)
    }

    /// Evaluate a subset of rules of `group` (all rules normally, or `prior_rule_indices` for `prior`).
    fn decide_subset(&mut self, group: &RuleGroup, subset: &[usize], frame: &mut Frame, func_id: FuncId) -> R<(Vec<usize>, Vec<usize>, Value)> {
        let func = self.program.func(func_id);
        let rules = &group.rules;
        let prev_rule = frame.rule_index;
        let mut applicable = Vec::new();
        for &i in subset {
            let rule = &rules[i];
            if rule.is_else {
                continue;
            }
            frame.rule_index = Some(i);
            let holds = match &rule.cond {
                Some(cond) => self.eval_bool(cond, frame),
                None => Ok(true),
            };
            frame.rule_index = prev_rule;
            if holds? {
                applicable.push(i);
            }
        }
        let candidates: Vec<usize> = if applicable.is_empty() {
            applicable = subset.iter().copied().filter(|&i| rules[i].is_else).collect();
            applicable.clone()
        } else {
            applicable.iter().copied().filter(|&i| !applicable.iter().any(|&j| j != i && rules[j].beats.contains(&i))).collect()
        };

        if candidates.is_empty() {
            let mut cites: Vec<String> = Vec::new();
            for &i in subset {
                let cite = format!("{:?}", rules[i].cite);
                if !cites.contains(&cite) {
                    cites.push(cite);
                }
            }
            let message = if applicable.is_empty() {
                format!("no rule of `{}` applies", func.name)
            } else {
                format!("every applicable rule of `{}` is beaten by another", func.name)
            };
            let code = if applicable.is_empty() { "gap" } else { "conflict" };
            let diag = Diagnostic::error(code, message, group.span).with_note(format!("rules considered: {}", cites.join(", ")));
            return Err(EvalError::Failed(diag));
        }

        let mut results: Vec<(usize, Value)> = Vec::new();
        for &i in &candidates {
            frame.rule_index = Some(i);
            let flow = self.exec_block(&rules[i].body, frame);
            frame.rule_index = prev_rule;
            match flow? {
                Flow::Return(v) => results.push((i, v)),
                Flow::Next => return Err(internal(format!("rule {:?} ended without a return", rules[i].cite), rules[i].span)),
            }
        }
        let value = results[0].1.clone();
        if results.iter().any(|(_, v)| *v != value) {
            let show = |v: &Value| value::format_value(self.program, &func.ret, v);
            let listed: Vec<String> = results.iter().map(|(i, v)| format!("{:?} gives {}", rules[*i].cite, show(v))).collect();
            let mut diag = Diagnostic::error("conflict", format!("rules of `{}` give different values: {}", func.name, listed.join(", ")), group.span);
            for (i, v) in &results {
                diag = diag.with_label(rules[*i].span, format!("{:?} gives {}", rules[*i].cite, show(v)));
            }
            return Err(EvalError::Failed(diag));
        }
        Ok((applicable, candidates, value))
    }

    fn eval_message(&mut self, msg: Option<&Expr>, frame: &mut Frame) -> R<Option<String>> {
        let Some(e) = msg else { return Ok(None) };
        match self.eval(e, frame)? {
            Value::Text(s) => Ok(Some(s)),
            other => Err(internal(format!("expected Text, found {other:?}"), e.span)),
        }
    }

    fn eval_bool(&mut self, e: &Expr, frame: &mut Frame) -> R<bool> {
        match self.eval(e, frame)? {
            Value::Bool(b) => Ok(b),
            other => Err(internal(format!("expected a Bool, found {other:?}"), e.span)),
        }
    }

    fn eval_int(&mut self, e: &Expr, frame: &mut Frame) -> R<BigInt> {
        match self.eval(e, frame)? {
            Value::Int(i) => Ok(i),
            other => Err(internal(format!("expected an Int, found {other:?}"), e.span)),
        }
    }

    fn eval(&mut self, e: &Expr, frame: &mut Frame) -> R<Value> {
        let span = e.span;
        match &e.kind {
            ExprKind::Lit(lit) => Ok(match lit {
                Lit::Bool(b) => Value::Bool(*b),
                Lit::Int(i) => Value::Int(i.clone()),
                Lit::Num(r) => Value::Num(r.clone()),
                Lit::Text(s) => Value::Text(s.clone()),
                Lit::Date(d) => Value::Date(*d),
            }),
            ExprKind::NoneLit => Ok(Value::Opt(None)),
            ExprKind::Some(inner) => Ok(Value::Opt(Some(Box::new(self.eval(inner, frame)?)))),
            ExprKind::IntToNum(inner) => match self.eval(inner, frame)? {
                Value::Int(i) => Ok(Value::Num(BigRational::from_integer(i))),
                other => Ok(other),
            },
            ExprKind::Local(id) => match frame.locals.get(id.0 as usize) {
                Some(Some(v)) => Ok(v.clone()),
                _ if self.mode == Mode::RuleTable => Err(fail("rule", "a citation must be constant Text, not a local or parameter", span)),
                _ => Err(internal(format!("local {} read before it was bound", id.0), span)),
            },
            ExprKind::Const(id) => self.const_value(*id, span),
            ExprKind::Field { base, index } => match self.eval(base, frame)? {
                Value::Record(_, mut fields) if (*index as usize) < fields.len() => Ok(fields.swap_remove(*index as usize)),
                other => Err(internal(format!("field {index} of {other:?}"), span)),
            },
            ExprKind::Call { func, args } => {
                if self.mode == Mode::RuleTable {
                    return Err(fail("rule", "rule tables and citations cannot call user functions", span));
                }
                let args = args.iter().map(|a| self.eval(a, frame)).collect::<R<Vec<_>>>()?;
                self.invoke(*func, args, span)
            }
            ExprKind::Builtin { op, args } => self.builtin(*op, args, &e.ty, span, frame),
            ExprKind::Unary { op, expr } => match (op, self.eval(expr, frame)?) {
                (UnOp::Neg, Value::Int(i)) => Ok(Value::Int(-i)),
                (UnOp::Neg, Value::Num(r)) => Ok(Value::Num(-r)),
                (UnOp::Not, Value::Bool(b)) => Ok(Value::Bool(!b)),
                (op, v) => Err(internal(format!("{op:?} of {v:?}"), span)),
            },
            ExprKind::Binary { op: BinOp::And, lhs, rhs } => Ok(Value::Bool(self.eval_bool(lhs, frame)? && self.eval_bool(rhs, frame)?)),
            ExprKind::Binary { op: BinOp::Or, lhs, rhs } => Ok(Value::Bool(self.eval_bool(lhs, frame)? || self.eval_bool(rhs, frame)?)),
            ExprKind::Binary { op, lhs, rhs } => {
                let l = self.eval(lhs, frame)?;
                let r = self.eval(rhs, frame)?;
                binary(*op, l, r, span)
            }
            ExprKind::If { cond, then, else_ } => {
                if self.eval_bool(cond, frame)? {
                    self.eval(then, frame)
                } else {
                    self.eval(else_, frame)
                }
            }
            ExprKind::Variant { enum_id, index } => Ok(Value::Enum(*enum_id, *index)),
            ExprKind::Record { record, fields } => {
                let fields = fields.iter().map(|f| self.eval(f, frame)).collect::<R<Vec<_>>>()?;
                self.construct(*record, fields, span)
            }
            ExprKind::Replace { base, fields } => self.replace(base, fields, span, frame),
            ExprKind::Unwrap(x) => self.unwrap(x, span, frame),
            ExprKind::List(items) => Ok(Value::List(items.iter().map(|i| self.eval(i, frame)).collect::<R<Vec<_>>>()?)),
            ExprKind::Dict(pairs) => self.dict(pairs, frame),
            ExprKind::Index { base, index } => {
                let b = self.eval(base, frame)?;
                let k = self.eval(index, frame)?;
                match b {
                    Value::List(mut items) => {
                        let Value::Int(i) = k else {
                            return Err(internal(format!("list index {k:?}"), span));
                        };
                        match i.to_usize().filter(|i| *i < items.len()) {
                            Some(i) => Ok(items.swap_remove(i)),
                            None => Err(fail("missing-key", format!("index {i} is out of range for a list of length {}", items.len()), span)),
                        }
                    }
                    Value::Dict(pairs) => match pairs.into_iter().find(|(key, _)| *key == k) {
                        Some((_, v)) => Ok(v),
                        None => {
                            let key = value::format_value(self.program, &index.ty, &k);
                            Err(fail("missing-key", format!("key {key} is missing"), span))
                        }
                    },
                    other => Err(internal(format!("indexing {other:?}"), span)),
                }
            }
            ExprKind::Fails { expr, kind } => {
                let (ok, _) = self.eval_fails(expr, kind.as_deref(), span, frame)?;
                Ok(Value::Bool(ok))
            }
            ExprKind::Prior => self.eval_prior(span, frame),
            ExprKind::Aggregate { agg, iter, cond, elem } => self.eval_aggregate(*agg, iter, cond.as_deref(), elem, span, frame),
            ExprKind::Next { iter, cond, elem, default } => self.eval_next(iter, cond.as_deref(), elem, default.as_deref(), span, frame),
            ExprKind::ArgExtreme { is_max, var, iter, key } => self.eval_arg_extreme(*is_max, *var, iter, key, span, frame),
            ExprKind::Sorted { var, iter, key, reverse } => self.eval_sorted(*var, iter, key, reverse, span, frame),
            ExprKind::Reduce { acc, var, iter, init, body } => self.eval_reduce(*acc, *var, iter, init, body, span, frame),
        }
    }

    fn builtin(&mut self, op: Builtin, args: &[Expr], ty: &Type, span: Span, frame: &mut Frame) -> R<Value> {
        let arg = |i: usize| args.get(i).ok_or_else(|| internal(format!("{op:?} is missing argument {i}"), span));
        match op {
            Builtin::Min | Builtin::Max => {
                let want = if op == Builtin::Min { Ordering::Less } else { Ordering::Greater };
                let mut best = self.eval(arg(0)?, frame)?;
                for a in &args[1..] {
                    let v = self.eval(a, frame)?;
                    best = pick(best, v, want, span)?;
                }
                Ok(best)
            }
            Builtin::Abs => match self.eval(arg(0)?, frame)? {
                Value::Int(i) => Ok(Value::Int(i.abs())),
                Value::Num(r) => Ok(Value::Num(r.abs())),
                other => Err(internal(format!("abs of {other:?}"), span)),
            },
            Builtin::Floor | Builtin::Ceil | Builtin::Round => {
                let x = as_rational(self.eval(arg(0)?, frame)?, span)?;
                let digits = args.get(1).map(|d| self.eval_int(d, frame)).transpose()?.unwrap_or_default();
                let max = value::MAX_ROUND_DIGITS;
                let digits = digits.to_i64().filter(|d| d.unsigned_abs() <= max);
                let Some(digits) = digits else {
                    return Err(fail("range", format!("rounding accepts at most {max} digits"), span));
                };
                let scale = value::decimal_scale(digits, *ty == Type::Percent);
                let x = x * &scale;
                let result = match op {
                    Builtin::Floor => x.floor(),
                    Builtin::Ceil => x.ceil(),
                    _ => x.round(),
                };
                Ok(typed_rational(result / scale, ty))
            }
            Builtin::Len => match self.eval(arg(0)?, frame)? {
                Value::List(items) => Ok(Value::Int(items.len().into())),
                Value::Dict(pairs) => Ok(Value::Int(pairs.len().into())),
                Value::Text(s) => Ok(Value::Int(s.chars().count().into())),
                other => Err(internal(format!("len of {other:?}"), span)),
            },
            Builtin::Range => {
                let a = self.eval_int(arg(0)?, frame)?;
                let b = self.eval_int(arg(1)?, frame)?;
                let len = if b > a { (&b - &a).to_usize().unwrap_or(usize::MAX) } else { 0 };
                if len > MAX_RANGE {
                    return Err(fail("range", format!("range({a}, {b}) has more than {MAX_RANGE} elements"), span));
                }
                Ok(Value::List((0..len).map(|i| Value::Int(&a + i)).collect()))
            }
            Builtin::Date => {
                let y = self.eval_int(arg(0)?, frame)?;
                let m = self.eval_int(arg(1)?, frame)?;
                let d = self.eval_int(arg(2)?, frame)?;
                let parts = (y.to_i64().filter(|y| (-value::MAX_YEAR..=value::MAX_YEAR).contains(y)), m.to_u32(), d.to_u32());
                let (Some(y), Some(m), Some(d)) = parts else {
                    return Err(fail("date", format!("date({y}, {m}, {d}) is not a valid date"), span));
                };
                let days = value::days_from_civil(y, m, d);
                if !(1..=12).contains(&m) || d == 0 || value::civil_from_days(days) != (y, m, d) {
                    return Err(fail("date", format!("date({y}, {m}, {d}) is not a valid date"), span));
                }
                Ok(Value::Date(days))
            }
            Builtin::AddMonths => {
                let Value::Date(d) = self.eval(arg(0)?, frame)? else {
                    return Err(internal("add_months of a non-date", span));
                };
                let n = self.eval_int(arg(1)?, frame)?;
                let Some(n) = n.to_i64().filter(|n| (-value::MAX_MONTH_SHIFT..=value::MAX_MONTH_SHIFT).contains(n)) else {
                    return Err(fail("range", format!("add_months by {n} months is out of range"), span));
                };
                checked_date(Some(value::add_months(d, n)), span)
            }
            Builtin::MonthsBetween => {
                let (Value::Date(a), Value::Date(b)) = (self.eval(arg(0)?, frame)?, self.eval(arg(1)?, frame)?) else {
                    return Err(internal("months_between of a non-date", span));
                };
                Ok(Value::Int(value::months_between(a, b).into()))
            }
            Builtin::EndOfMonth => {
                let Value::Date(d) = self.eval(arg(0)?, frame)? else {
                    return Err(internal("end_of_month of a non-date", span));
                };
                Ok(Value::Date(value::end_of_month(d)))
            }
            Builtin::Today => Ok(Value::Date(self.require_today(span)?)),
            Builtin::Year | Builtin::Month | Builtin::Day => {
                let Value::Date(d) = self.eval(arg(0)?, frame)? else {
                    return Err(internal(format!("{op:?} of a non-date"), span));
                };
                let (y, m, dd) = value::civil_from_days(d);
                Ok(Value::Int(match op {
                    Builtin::Year => y.into(),
                    Builtin::Month => m.into(),
                    _ => dd.into(),
                }))
            }
            Builtin::Must | Builtin::May | Builtin::MustNot => {
                let kind = match op {
                    Builtin::Must => NormKind::Must,
                    Builtin::May => NormKind::May,
                    _ => NormKind::MustNot,
                };
                let who = (arg(0)?.ty.clone(), self.eval(arg(0)?, frame)?);
                let Value::Text(action) = self.eval(arg(1)?, frame)? else {
                    return Err(internal("the action of a norm must be Text", span));
                };
                let by = match args.get(2) {
                    Some(e) => match self.eval(e, frame)? {
                        Value::Opt(None) => None,
                        Value::Opt(Some(d)) => match *d {
                            Value::Date(d) => Some(d),
                            other => return Err(internal(format!("norm deadline {other:?}"), span)),
                        },
                        Value::Date(d) => Some(d),
                        other => return Err(internal(format!("norm deadline {other:?}"), span)),
                    },
                    None => None,
                };
                let consequence = match args.get(3) {
                    Some(e) => match (&e.ty, self.eval(e, frame)?) {
                        (Type::Optional(ty), Value::Opt(Some(v))) => Some(((**ty).clone(), *v)),
                        (_, Value::Opt(None)) => None,
                        (ty, other) => Some((ty.clone(), other)),
                    },
                    None => None,
                };
                Ok(Value::Norm(Box::new(NormValue { kind, who, action, by, consequence, status: NormStatus::Pending })))
            }
            Builtin::Fulfill | Builtin::Breach | Builtin::Excuse => {
                let Value::Norm(mut n) = self.eval(arg(0)?, frame)? else {
                    return Err(internal("expected a Norm value", span));
                };
                n.status = match op {
                    Builtin::Fulfill => NormStatus::Fulfilled,
                    Builtin::Breach => NormStatus::Breached,
                    _ => NormStatus::Excused,
                };
                Ok(Value::Norm(n))
            }
            Builtin::IsPending | Builtin::IsFulfilled | Builtin::IsBreached | Builtin::IsExcused => {
                let Value::Norm(n) = self.eval(arg(0)?, frame)? else {
                    return Err(internal("expected a Norm value", span));
                };
                let want = match op {
                    Builtin::IsPending => NormStatus::Pending,
                    Builtin::IsFulfilled => NormStatus::Fulfilled,
                    Builtin::IsBreached => NormStatus::Breached,
                    _ => NormStatus::Excused,
                };
                Ok(Value::Bool(n.status == want))
            }
            Builtin::IsOverdue => {
                let Value::Norm(n) = self.eval(arg(0)?, frame)? else {
                    return Err(internal("expected a Norm value", span));
                };
                let Value::Date(on) = self.eval(arg(1)?, frame)? else {
                    return Err(internal("expected a Date value", span));
                };
                let overdue = n.kind == NormKind::Must && n.status == NormStatus::Pending && n.by.is_some_and(|by| on > by);
                Ok(Value::Bool(overdue))
            }
            Builtin::NormBy => {
                let Value::Norm(n) = self.eval(arg(0)?, frame)? else {
                    return Err(internal("expected a Norm value", span));
                };
                Ok(Value::Opt(n.by.map(|d| Box::new(Value::Date(d)))))
            }
            Builtin::NormAction => {
                let Value::Norm(n) = self.eval(arg(0)?, frame)? else {
                    return Err(internal("expected a Norm value", span));
                };
                Ok(Value::Text(n.action))
            }
            Builtin::NormKind => {
                let Value::Norm(n) = self.eval(arg(0)?, frame)? else {
                    return Err(internal("expected a Norm value", span));
                };
                let kind = match n.kind {
                    NormKind::Must => "must",
                    NormKind::May => "may",
                    NormKind::MustNot => "must_not",
                };
                Ok(Value::Text(kind.into()))
            }
            Builtin::In => self.membership(arg(0)?, arg(1)?, span, frame),
            Builtin::Pow => self.power(arg(0)?, arg(1)?, span, frame),
        }
    }

    // The helpers below are apart from `eval` and `builtin` so their locals do not grow the
    // stack frame of every recursive call (debug builds do not share frame slots between arms).

    fn eval_seq(&mut self, iter: &Expr, span: Span, frame: &mut Frame) -> R<Vec<Value>> {
        match self.eval(iter, frame)? {
            Value::List(items) => Ok(items),
            Value::Dict(pairs) => Ok(pairs.into_iter().map(|(k, _)| k).collect()),
            other => Err(internal(format!("iterating {other:?}"), span)),
        }
    }

    fn eval_iter_bindings(&mut self, iter: &Iter, span: Span, frame: &mut Frame) -> R<Vec<Vec<(LocalId, Value)>>> {
        match iter {
            Iter::Single { var, iter } => {
                let items = self.eval_seq(iter, span, frame)?;
                Ok(items.into_iter().map(|v| vec![(*var, v)]).collect())
            }
            Iter::Zip { vars, iters } => {
                let mut seqs: Vec<Vec<Value>> = Vec::with_capacity(iters.len());
                for it in iters {
                    seqs.push(self.eval_seq(it, span, frame)?);
                }
                let n = seqs.iter().map(Vec::len).min().unwrap_or(0);
                let rows = (0..n)
                    .map(|i| vars.iter().zip(&seqs).map(|(&v, s)| (v, s[i].clone())).collect())
                    .collect();
                Ok(rows)
            }
            Iter::Enumerate { index, var, iter, start } => {
                let items = self.eval_seq(iter, span, frame)?;
                let start_n = self.eval_int(start, frame)?;
                Ok(items
                    .into_iter()
                    .enumerate()
                    .map(|(i, v)| vec![(*index, Value::Int(&start_n + i)), (*var, v)])
                    .collect())
            }
        }
    }

    #[inline(never)]
    fn eval_aggregate(&mut self, agg: Agg, iter: &Iter, cond: Option<&Expr>, elem: &Expr, span: Span, frame: &mut Frame) -> R<Value> {
        let rows = self.eval_iter_bindings(iter, span, frame)?;
        let mut acc: Option<Value> = match agg {
            Agg::Collect => Some(Value::List(vec![])),
            Agg::Sum => Some(zero_of(&elem.ty)),
            Agg::Count => Some(Value::Int(BigInt::zero())),
            Agg::Any => Some(Value::Bool(false)),
            Agg::All => Some(Value::Bool(true)),
            Agg::Min | Agg::Max => None,
        };
        for row in rows {
            for (l, v) in row {
                frame.set(l, v);
            }
            if let Some(c) = cond
                && !self.eval_bool(c, frame)?
            {
                continue;
            }
            if agg == Agg::Count {
                acc = acc.map(|a| binary(BinOp::Add, a, Value::Int(BigInt::from(1)), span)).transpose()?;
                continue;
            }
            let v = self.eval(elem, frame)?;
            acc = Some(match (agg, acc) {
                (Agg::Collect, Some(Value::List(mut xs))) => {
                    xs.push(v);
                    Value::List(xs)
                }
                (Agg::Sum, Some(a)) => binary(BinOp::Add, a, v, span)?,
                (Agg::Any, _) if v == Value::Bool(true) => return Ok(v),
                (Agg::All, _) if v == Value::Bool(false) => return Ok(v),
                (Agg::Any | Agg::All, Some(a)) => a,
                (Agg::Min, Some(a)) => pick(a, v, Ordering::Less, span)?,
                (Agg::Max, Some(a)) => pick(a, v, Ordering::Greater, span)?,
                (_, _) => v,
            });
        }
        acc.ok_or_else(|| fail("empty", format!("{} of an empty sequence", if agg == Agg::Min { "min" } else { "max" }), span))
    }

    #[inline(never)]
    fn eval_next(&mut self, iter: &Iter, cond: Option<&Expr>, elem: &Expr, default: Option<&Expr>, span: Span, frame: &mut Frame) -> R<Value> {
        let rows = self.eval_iter_bindings(iter, span, frame)?;
        let def = default.map(|d| self.eval(d, frame)).transpose()?;
        for row in rows {
            for (l, v) in row {
                frame.set(l, v);
            }
            if let Some(c) = cond
                && !self.eval_bool(c, frame)?
            {
                continue;
            }
            return self.eval(elem, frame);
        }
        def.ok_or_else(|| fail("empty", "next of an empty sequence", span))
    }

    #[inline(never)]
    fn eval_arg_extreme(&mut self, is_max: bool, var: LocalId, iter: &Expr, key: &Expr, span: Span, frame: &mut Frame) -> R<Value> {
        let items = self.eval_seq(iter, span, frame)?;
        let want = if is_max { Ordering::Greater } else { Ordering::Less };
        let mut best: Option<(Value, Value)> = None;
        for item in items {
            frame.set(var, item.clone());
            let k = self.eval(key, frame)?;
            let take = match &best {
                None => true,
                Some((_, bk)) => compare(&k, bk, span)? == want,
            };
            if take {
                best = Some((item, k));
            }
        }
        match best {
            Some((v, _)) => Ok(v),
            None => Err(fail("empty", format!("{} of an empty sequence", if is_max { "max" } else { "min" }), span)),
        }
    }

    #[inline(never)]
    fn eval_sorted(&mut self, var: LocalId, iter: &Expr, key: &Expr, reverse: &Expr, span: Span, frame: &mut Frame) -> R<Value> {
        let items = self.eval_seq(iter, span, frame)?;
        let rev = self.eval_bool(reverse, frame)?;
        let mut keyed: Vec<(Value, Value)> = Vec::with_capacity(items.len());
        for item in items {
            frame.set(var, item.clone());
            let k = self.eval(key, frame)?;
            keyed.push((item, k));
        }
        let mut err: Option<EvalError> = None;
        keyed.sort_by(|(_, ka), (_, kb)| {
            if err.is_some() {
                return Ordering::Equal;
            }
            match compare(ka, kb, span) {
                Ok(ord) => {
                    if rev {
                        ord.reverse()
                    } else {
                        ord
                    }
                }
                Err(e) => {
                    err = Some(e);
                    Ordering::Equal
                }
            }
        });
        if let Some(e) = err {
            return Err(e);
        }
        Ok(Value::List(keyed.into_iter().map(|(v, _)| v).collect()))
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn eval_reduce(&mut self, acc: LocalId, var: LocalId, iter: &Expr, init: &Expr, body: &Expr, span: Span, frame: &mut Frame) -> R<Value> {
        let items = self.eval_seq(iter, span, frame)?;
        let mut val = self.eval(init, frame)?;
        for item in items {
            frame.set(acc, val);
            frame.set(var, item);
            val = self.eval(body, frame)?;
        }
        Ok(val)
    }

    #[inline(never)]
    fn eval_prior(&mut self, span: Span, frame: &mut Frame) -> R<Value> {
        let (Some(func_id), Some(rule_index)) = (frame.func, frame.rule_index) else {
            return Err(internal("`prior` evaluated outside an amendment rule", span));
        };
        let Some(Stmt::Rules(group)) = self.program.func(func_id).body.last() else {
            return Err(internal("`prior` evaluated without a rule group", span));
        };
        let origin = group.rules[rule_index].origin.clone();
        if let Some(cached) = frame.prior_cache.get(&origin) {
            return cached.clone();
        }
        let subset = crate::ir::prior_rule_indices(group, &origin);
        let res = self.decide_subset(group, &subset, frame, func_id).map(|(_, _, v)| v);
        frame.prior_cache.insert(origin, res.clone());
        res
    }

    #[inline(never)]
    fn eval_fails(&mut self, expr: &Expr, kind: Option<&str>, span: Span, frame: &mut Frame) -> R<(bool, Option<String>)> {
        let saved_depth = self.depth;
        let saved_group_depth = self.group_depth;
        let res = self.eval(expr, frame);
        self.depth = saved_depth;
        self.group_depth = saved_group_depth;
        match res {
            Ok(v) => {
                let cur = Some(self.program.currency(span.file));
                let shown = value::format_value_with_currency(self.program, &expr.ty, &v, cur);
                let expected = match kind {
                    Some(k) => format!("error {k:?}"),
                    None => "an error".into(),
                };
                Ok((false, Some(format!("expected {expected}, but expression returned {shown}"))))
            }
            Err(e) => {
                let code = e.diagnostic().code;
                if matches!(code, "internal" | "no-date") {
                    return Err(e);
                }
                match kind {
                    None => Ok((true, None)),
                    Some(want) if code == want => Ok((true, None)),
                    Some(want) => Ok((false, Some(format!("expected error {want:?}, got {code:?} ({})", e.diagnostic().message)))),
                }
            }
        }
    }

    #[inline(never)]
    fn replace(&mut self, base: &Expr, fields: &[(u32, Expr)], span: Span, frame: &mut Frame) -> R<Value> {
        let Value::Record(record, mut values) = self.eval(base, frame)? else {
            return Err(internal("replace of a value that is not a record", span));
        };
        for (i, e) in fields {
            let v = self.eval(e, frame)?;
            match values.get_mut(*i as usize) {
                Some(slot) => *slot = v,
                None => return Err(internal(format!("replace of field {i}"), span)),
            }
        }
        self.construct(record, values, span)
    }

    #[inline(never)]
    fn unwrap(&mut self, x: &Expr, span: Span, frame: &mut Frame) -> R<Value> {
        match self.eval(x, frame)? {
            Value::Opt(Some(v)) => Ok(*v),
            other => Err(internal(format!("narrowed optional is {other:?}"), span)),
        }
    }

    #[inline(never)]
    fn dict(&mut self, pairs: &[(Expr, Expr)], frame: &mut Frame) -> R<Value> {
        let mut out: Vec<(Value, Value)> = Vec::with_capacity(pairs.len());
        for (k, v) in pairs {
            let k = self.eval(k, frame)?;
            let v = self.eval(v, frame)?;
            match out.iter_mut().find(|(x, _)| *x == k) {
                Some(slot) => slot.1 = v,
                None => out.push((k, v)),
            }
        }
        Ok(Value::Dict(out))
    }

    #[inline(never)]
    fn membership(&mut self, x: &Expr, xs: &Expr, span: Span, frame: &mut Frame) -> R<Value> {
        let x = self.eval(x, frame)?;
        match self.eval(xs, frame)? {
            Value::List(items) => Ok(Value::Bool(items.contains(&x))),
            Value::Dict(pairs) => Ok(Value::Bool(pairs.iter().any(|(k, _)| *k == x))),
            other => Err(internal(format!("`in` of {other:?}"), span)),
        }
    }

    #[inline(never)]
    fn power(&mut self, x: &Expr, n: &Expr, span: Span, frame: &mut Frame) -> R<Value> {
        let x = self.eval(x, frame)?;
        let Some(n) = self.eval_int(n, frame)?.to_usize() else {
            return Err(internal("negative exponent", span));
        };
        match x {
            Value::Int(i) => Ok(Value::Int(num_traits::pow(i, n))),
            Value::Num(r) => Ok(Value::Num(num_traits::pow(r, n))),
            other => Err(internal(format!("power of {other:?}"), span)),
        }
    }
}

fn zero_of(ty: &Type) -> Value {
    match ty {
        Type::Int => Value::Int(BigInt::zero()),
        _ => Value::Num(BigRational::zero()),
    }
}

/// A rational result as the static type wants it: `Int` for `floor(Number)`, else a `Num`.
fn typed_rational(r: BigRational, ty: &Type) -> Value {
    if *ty == Type::Int { Value::Int(r.to_integer()) } else { Value::Num(r) }
}

fn as_rational(v: Value, span: Span) -> R<BigRational> {
    match v {
        Value::Int(i) => Ok(BigRational::from_integer(i)),
        Value::Num(r) => Ok(r),
        other => Err(internal(format!("expected a number, found {other:?}"), span)),
    }
}

fn compare(a: &Value, b: &Value, span: Span) -> R<Ordering> {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => Ok(x.cmp(y)),
        (Value::Date(x), Value::Date(y)) => Ok(x.cmp(y)),
        (Value::Text(x), Value::Text(y)) => Ok(x.cmp(y)),
        (Value::Int(_) | Value::Num(_), Value::Int(_) | Value::Num(_)) => Ok(as_rational(a.clone(), span)?.cmp(&as_rational(b.clone(), span)?)),
        _ => Err(internal(format!("comparing {a:?} with {b:?}"), span)),
    }
}

/// `a` unless `b` compares `want` against it (min: `Less`, max: `Greater`).
fn pick(a: Value, b: Value, want: Ordering, span: Span) -> R<Value> {
    Ok(if compare(&b, &a, span)? == want { b } else { a })
}

/// Date range: years -9999 to 9999, so day arithmetic cannot overflow `civil_from_days`.
fn checked_date(days: Option<i64>, span: Span) -> R<Value> {
    let min = value::days_from_civil(-value::MAX_YEAR, 1, 1);
    let max = value::days_from_civil(value::MAX_YEAR, 12, 31);
    match days.filter(|d| (min..=max).contains(d)) {
        Some(d) => Ok(Value::Date(d)),
        None => Err(fail("date", "date out of range (years -9999 to 9999)", span)),
    }
}

/// Arithmetic and comparisons; the unit table of docs/spec.md section 3.
fn binary(op: BinOp, l: Value, r: Value, span: Span) -> R<Value> {
    use Value::{Date, Int, List, Num, Text};
    match op {
        BinOp::Eq => return Ok(Value::Bool(l == r)),
        BinOp::Ne => return Ok(Value::Bool(l != r)),
        BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
            let ord = compare(&l, &r, span)?;
            return Ok(Value::Bool(match op {
                BinOp::Lt => ord == Ordering::Less,
                BinOp::Le => ord != Ordering::Greater,
                BinOp::Gt => ord == Ordering::Greater,
                _ => ord != Ordering::Less,
            }));
        }
        _ => {}
    }
    match (op, l, r) {
        (BinOp::Add, Text(a), Text(b)) => Ok(Text(a + &b)),
        (BinOp::Add, List(mut a), List(b)) => {
            a.extend(b);
            Ok(List(a))
        }
        (BinOp::Add, Int(a), Int(b)) => Ok(Int(a + b)),
        (BinOp::Sub, Int(a), Int(b)) => Ok(Int(a - b)),
        (BinOp::Mul, Int(a), Int(b)) => Ok(Int(a * b)),
        (BinOp::Add, Date(d), Int(n)) | (BinOp::Add, Int(n), Date(d)) => checked_date(n.to_i64().and_then(|n| d.checked_add(n)), span),
        (BinOp::Sub, Date(d), Int(n)) => checked_date(n.to_i64().and_then(|n| d.checked_sub(n)), span),
        (BinOp::Sub, Date(a), Date(b)) => Ok(Int(BigInt::from(a) - BigInt::from(b))),
        (op @ (BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div), l @ (Int(_) | Num(_)), r @ (Int(_) | Num(_))) => {
            let (a, b) = (as_rational(l, span)?, as_rational(r, span)?);
            Ok(Num(match op {
                BinOp::Add => a + b,
                BinOp::Sub => a - b,
                BinOp::Mul => a * b,
                _ => {
                    if b.is_zero() {
                        return Err(fail("division", "division by zero", span));
                    }
                    a / b
                }
            }))
        }
        (op, l, r) => Err(internal(format!("{op:?} of {l:?} and {r:?}"), span)),
    }
}

/// The trace as readable text, one block per rule group, indented by call depth.
pub fn render_trace(program: &Program, trace: &Trace) -> String {
    let mut out = String::new();
    for g in &trace.groups {
        let pad = "  ".repeat(g.depth);
        let f = program.func(g.func_id);
        let args = f.params.iter().zip(g.args.iter()).map(|(id, v)| {
            let param = f.local(*id);
            let mut shown = value::format_value(program, &param.ty, v);
            if let Some((end, _)) = shown.char_indices().nth(96) {
                let close = shown.chars().last().filter(|ch| matches!(ch, ')' | ']' | '}' | '"'));
                shown.truncate(end);
                shown.push('…');
                shown.extend(close);
            }
            format!("{}={shown}", param.name)
        }).collect::<Vec<_>>().join(", ");
        let count = if g.count > 1 { format!(" ({} calls)", g.count) } else { String::new() };
        // Which version ran: its window.
        let window = if f.in_force.dated() { format!(" [in force {}]", f.in_force.describe()) } else { String::new() };
        out.push_str(&format!("{pad}{}({args}){window} = {}{count}\n", g.func, value::format_value(program, &f.ret, &g.value)));
        let applicable: Vec<String> = g.applicable.iter().map(|c| format!("{c:?}")).collect();
        out.push_str(&format!("{pad}  applicable: {}\n", applicable.join(", ")));
        for (cite, quote) in &g.winners {
            match quote {
                Some(q) => out.push_str(&format!("{pad}  by {cite:?}: {q:?}\n")),
                None => out.push_str(&format!("{pad}  by {cite:?}\n")),
            }
        }
    }
    out
}

/// A numbered state-machine replay trace (states, events, and any rule groups that fired).
pub fn render_replay_trace(program: &Program, init: FuncId, step: FuncId, steps: &[ReplayStep]) -> String {
    let init_fn = program.func(init);
    let step_fn = program.func(step);
    let state_ty = &init_fn.ret;
    let event_param = step_fn.params.last().map(|&p| step_fn.local(p));
    let currency = Some(program.currency(step_fn.span.file));
    let mut out = String::new();
    for (i, s) in steps.iter().enumerate() {
        let shown_state = value::format_value_with_currency(program, state_ty, &s.state, currency);
        match (&s.event, event_param) {
            (None, _) => out.push_str(&format!("{i}. {} -> {shown_state}\n", init_fn.name)),
            (Some(ev), Some(ep)) => {
                let shown_ev = value::format_value_with_currency(program, &ep.ty, ev, currency);
                out.push_str(&format!("{i}. {} = {shown_ev} -> {shown_state}\n", ep.name));
            }
            (Some(_), None) => out.push_str(&format!("{i}. -> {shown_state}\n")),
        }
        let rule_trace = render_trace(program, &s.trace);
        for line in rule_trace.lines() {
            out.push_str("  ");
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The trace as JSON, with unabridged arguments, plus `in_force` (`"2020-01-01..2024-07-01"`)
/// for a function with a window.
pub fn trace_to_json(program: &Program, trace: &Trace) -> serde_json::Value {
    let groups = trace.groups.iter().map(|g| {
        let f = program.func(g.func_id);
        let args = f.params.iter().zip(g.args.iter()).map(|(id, v)| {
            let param = f.local(*id);
            (param.name.clone(), value::to_json(program, &param.ty, v))
        }).collect::<serde_json::Map<_, _>>();
        let mut json = serde_json::json!({
            "func": g.func,
            "args": args,
            "count": g.count,
            "depth": g.depth,
            "applicable": g.applicable,
            "winners": g.winners.iter().map(|(cite, quote)| serde_json::json!({ "cite": cite, "quote": quote })).collect::<Vec<_>>(),
            "value": value::to_json(program, &f.ret, &g.value),
        });
        if f.in_force.dated()
            && let Some(map) = json.as_object_mut()
        {
            map.insert("in_force".into(), f.in_force.describe().into());
        }
        json
    });
    serde_json::Value::Array(groups.collect())
}
