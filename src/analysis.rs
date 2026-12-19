//! Static checks over `ir` (docs/spec.md section 9): cycles in the call graph, then for every
//! function, with its parameters as symbolic inputs (`smt::compile`), z3 queries for rule
//! conflicts, gaps, dead rules, reachable run-time errors, broken preconditions and failed
//! named properties. Each failure comes with a witness: concrete inputs.
//!
//! ```text
//! Program ──cycles()──────────────────────────────────────────▶ cycle findings
//!    │
//!    └─ per function, on all cores: smt::compile ──▶ SymFunc ──plan()──▶ questions, each 1-2
//!                                   queries (a query: guards that must hold; equal ones asked once)
//!                                                               │
//!        solve(): one pipeline on all cores; a query asserts the axioms, its goal and only the
//!        calendar definitions it reads (SymFunc::cone)          │
//!        sat: witness; when an approximation was reached, ask again without approximations
//!        unsat: proved (approximations only add behaviors)       │
//!                                                               ▼
//!                              Finding per question + Diagnostic per failure or unknown
//! ```
//!
//! Each error site and rule group is checked in the function that contains it, with that
//! function's parameters free and its own preconditions (`assume`) holding. Callees are inlined
//! for their values; their errors stop the caller's path, and they are reported in the callee.
//!
//! Every script goes through one `Solver`: recorded answers (`--merge`), else the cache, else z3.
//! A **unit** (one function or constant with all its questions) is the shard granularity, because
//! its queries depend on each other (`Query::after`, refine, polish).
//!
//! ```text
//! script ──record_key(z3 version, settings, script)──▶ replay (--merge) │ cache dir │ z3 worker
//!                                                                      ▼
//!                         Record { key, output, timed_out, rlimit } ──▶ Analysis::records (--json)
//! ```

use crate::diag::{Diagnostic, Span};
use crate::ir::{self, ConstId, Expr, ExprKind, Func, FuncId, Lit, Program, RecordId, Stmt, Type};
use crate::smt::{self, Answer, ErrorKind, MVal, Model, SymFunc, TermId};
use num_traits::Signed;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, mpsc};

pub struct Options {
    /// Path to Stone's solver worker. The library runs queries locally if unset.
    pub solver_exe: Option<PathBuf>,
    pub timeout_ms: u32,
    /// Z3 work units per query. Zero disables the limit.
    pub rlimit: u32,
    /// Calls of one function on the inline stack before its result becomes an unknown value.
    pub unroll: u32,
    /// Symbolic items per list; longer lists make a witness `unknown`, never a wrong proof.
    pub list_items: u32,
    /// Debug: write every SMT-LIB script to this directory.
    pub dump_smt: Option<PathBuf>,
    /// `today()` fixed to this date (days since 1970, `stone check --at`); else any fact date (1900-2199).
    pub today: Option<i64>,
    /// Bounded trace depth override (`stone check --depth k`) for `@invariant` properties.
    pub depth: Option<u32>,
    /// Directory of cached solver answers (`default_cache_dir`). `None` always asks z3.
    pub cache: Option<PathBuf>,
    /// Solve only the units of one shard (`stone check --shard`).
    pub shard: Option<Shard>,
    /// `stone check --merge`: every answer comes from these records, by key; z3 never runs.
    pub replay: Option<HashMap<String, Record>>,
}

impl Default for Options {
    fn default() -> Options {
        Options { solver_exe: None, timeout_ms: 30_000, rlimit: 40_000_000, unroll: 8, list_items: 3, dump_smt: None, today: None, depth: None, cache: None, shard: None, replay: None }
    }
}

pub struct Shard {
    pub index: u32,
    pub count: u32,
    /// Work per unit ID from an earlier run (`--timings`), to balance the shards.
    pub costs: HashMap<String, u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Proved,
    /// A witness: the inputs that break the property, rendered as readable text. Empty for
    /// dead rules (their failure is that no input exists).
    Failed { witness: String },
    Unknown { reason: String },
}

/// One verification question and its outcome (a property, a rule group conflict/gap check, ...).
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    /// "check", "conflict", "gap", "dead-rule", "cycle", or an error code: "missing-key",
    /// "division", "assert", "empty", "date", "range", "precondition", "invariant".
    pub kind: &'static str,
    /// Function (qualified name) the finding is about.
    pub func: String,
    /// What was checked: `rule group`, `rule "77.1"`, `division`, ...
    pub subject: String,
    pub span: Span,
    pub status: Status,
    /// Index into `Analysis::diagnostics`: every failed or unknown finding has one, unless an
    /// `@expect` accepts it.
    pub diagnostic: Option<usize>,
    /// The property (`test`, `@invariant`) that reached this error of `func`, a callee whose
    /// `@expect` or the property's own accepts it.
    pub via: Option<String>,
}

impl Finding {
    /// The code `@expect` names: the diagnostic code, `unknown` when the solver gave up.
    pub fn code(&self) -> &'static str {
        match (&self.status, self.kind) {
            (Status::Unknown { .. }, _) => "unknown",
            (_, "check") => "check-failed",
            (_, "state-invariant") => "invariant-failed",
            (_, kind) => kind,
        }
    }

    /// The kind an `@expect` must name to accept it. A callee error reached by a property keeps
    /// its kind when the solver cannot decide it: the `@expect` accepts that it can happen.
    pub fn expect_kind(&self) -> &'static str {
        if self.via.is_some() { self.kind } else { self.code() }
    }

    /// Failed or unknown: a finding the author must fix or accept with `@expect`.
    pub fn is_problem(&self) -> bool {
        matches!(self.status, Status::Failed { .. } | Status::Unknown { .. })
    }
}

/// A finding accepted by an `@expect` of its function, constant or rule.
#[derive(Clone, Debug, PartialEq)]
pub struct Expected {
    /// Index into `Analysis::findings`.
    pub finding: usize,
    pub reason: String,
    /// Why a dead rule never wins (`rule "(n)" beats it whenever it applies`): its witness.
    pub why: Option<String>,
}

#[derive(Default)]
pub struct Analysis {
    pub findings: Vec<Finding>,
    /// Errors for failed or unknown findings no `@expect` accepts and for unused `@expect`s,
    /// with witnesses in notes.
    pub diagnostics: Vec<Diagnostic>,
    /// Findings accepted by an `@expect`, in finding order; they have no diagnostic.
    pub expected: Vec<Expected>,
    /// Every unit of the plan, in order, solved here or by another shard.
    pub units: Vec<UnitRun>,
    /// The solver answers this run used, sorted by key.
    pub records: Vec<Record>,
}

impl Analysis {
    /// A finding with its diagnostic (every failed or unknown finding has one).
    fn add(&mut self, mut finding: Finding, diagnostic: Option<Diagnostic>) {
        if let Some(d) = diagnostic {
            finding.diagnostic = Some(self.diagnostics.len());
            self.diagnostics.push(d);
        }
        self.findings.push(finding);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct UnitRun {
    /// Stable across machines: the qualified name, `#2` for a later unit with the same name.
    pub id: String,
    /// False when another shard solves it.
    pub solved: bool,
    /// Z3 work units its queries used (cached answers included): the cost `--timings` balances.
    pub cost: u64,
}

pub fn analyze(program: &Program, options: &Options) -> Analysis {
    analyze_files(program, options, |_| true)
}

/// Analyze definitions owned by selected files. Calls still see the entire program.
pub fn analyze_files(program: &Program, options: &Options, selected: impl Fn(crate::diag::FileId) -> bool) -> Analysis {
    let _span = tracing::info_span!("analyze", units = tracing::field::Empty, queries = tracing::field::Empty).entered();
    let mut out = call_graph(program);
    out.findings.retain(|f| f.status != Status::Proved || selected(f.span.file));
    version_gaps(program, &selected, &mut out);
    // Cycles and version gaps need no solver: shard 0 reports them, so a merge counts them once.
    if options.shard.as_ref().is_some_and(|s| s.index != 0) {
        out = Analysis::default();
    }
    let cfg = smt::Config { unroll: options.unroll.max(1), list_items: options.list_items, today: options.today };
    let defs = definitions(program, &selected);
    let ids = ids_of(&defs);
    let solved: Vec<bool> = match &options.shard {
        Some(s) => assign(&ids, s.count, &s.costs).into_iter().map(|shard| shard == s.index).collect(),
        None => vec![true; defs.len()],
    };
    // Compile this run's definitions on all cores, then plan their questions in order.
    let mine: Vec<&(Def, Owner)> = defs.iter().zip(&solved).filter(|(_, s)| **s).map(|(d, _)| d).collect();
    let regular: Vec<(usize, &(Def, Owner))> = mine.iter().enumerate().filter(|(_, (d, _))| !matches!(d, Def::Invariant(_))).map(|(i, x)| (i, *x)).collect();
    let compiled = tracing::info_span!("encode", definitions = regular.len()).in_scope(|| {
        parallel_map(&regular, |(cost_index, (def, owner))| {
            let _span = tracing::info_span!("encode.unit", unit = %owner.qualified).entered();
            match def {
                Def::Const(i) => (*cost_index, owner.clone(), smt::compile_const(program, ConstId(*i as u32), &cfg)),
                Def::Func(id) => (*cost_index, owner.clone(), smt::compile(program, *id, &cfg)),
                Def::Invariant(_) => unreachable!(),
            }
        })
    });
    let mut units = Vec::new();
    let mut queries = Vec::new();
    tracing::info_span!("plan").in_scope(|| {
        for (cost_index, owner, sym) in compiled {
            units.push(unit(program, cost_index, owner, sym, units.len(), &mut queries));
        }
    });
    tracing::Span::current().record("units", units.len()).record("queries", queries.len());
    let solver = Solver::new(options);
    let outcomes = tracing::info_span!("solve", queries = queries.len()).in_scope(|| solve(&mut units, &queries, &solver));
    for unit in &units {
        report(program, unit, &outcomes, &mut out);
    }
    tracing::info_span!("invariants").in_scope(|| {
        for (cost_index, (def, _)) in mine.iter().enumerate() {
            if let Def::Invariant(fid) = def {
                analyze_invariant(program, program.func(*fid), cost_index, options, &cfg, &solver, &mut out);
            }
        }
    });
    apply_expects(program, &mine, options, &selected, &mut out);
    // Costs by unit of this run, then by plan position.
    let used = solver.used.into_inner().unwrap_or_else(|e| e.into_inner());
    let mut costs = vec![0u64; mine.len()];
    for (unit, record) in &used {
        if let Some(slot) = costs.get_mut(*unit) {
            *slot += record.rlimit;
        }
    }
    let mut costs = costs.into_iter();
    out.units = ids.into_iter().zip(solved).map(|(id, solved)| UnitRun { id, solved, cost: if solved { costs.next().unwrap_or(0) } else { 0 } }).collect();
    let mut records: Vec<Record> = used.into_iter().map(|(_, r)| r).collect();
    // One record per key; a deterministic answer wins over a timeout or crash of the same script.
    records.sort_by(|a, b| a.key.cmp(&b.key).then(b.deterministic().cmp(&a.deterministic())));
    records.dedup_by(|a, b| a.key == b.key);
    out.records = records;
    out
}

enum Def {
    Const(usize),
    Func(FuncId),
    Invariant(FuncId),
}

/// Every selected definition without type errors: one unit each.
fn definitions(program: &Program, selected: &impl Fn(crate::diag::FileId) -> bool) -> Vec<(Def, Owner)> {
    let mut defs = Vec::new();
    for (i, c) in program.consts.iter().enumerate() {
        if selected(c.span.file) && !has_error(&c.ty) {
            defs.push((Def::Const(i), Owner { name: c.name.clone(), qualified: c.qualified.clone(), span: c.span, is_check: false, func: None }));
        }
    }
    for f in &program.funcs {
        if selected(f.span.file) && !f.is_amendment && !has_error(&f.ret) && !f.params.iter().any(|p| has_error(&f.local(*p).ty)) {
            let def = if f.invariant.is_some() { Def::Invariant(f.id) } else { Def::Func(f.id) };
            defs.push((def, Owner { name: f.name.clone(), qualified: f.qualified.clone(), span: f.span, is_check: f.is_check, func: Some(f.id) }));
        }
    }
    defs
}

/// The qualified name, with `#2`, `#3` for later units of the same name (versions in time).
fn ids_of(defs: &[(Def, Owner)]) -> Vec<String> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    defs.iter()
        .map(|(_, o)| {
            let n = seen.entry(o.qualified.as_str()).or_default();
            *n += 1;
            if *n == 1 { o.qualified.clone() } else { format!("{}#{n}", o.qualified) }
        })
        .collect()
}

/// One line per finding, for snapshots and the CLI.
pub fn render_findings(findings: &[Finding]) -> String {
    let mut out = String::new();
    for f in findings {
        let status = match &f.status {
            Status::Proved => "proved".to_string(),
            Status::Failed { witness } if witness.is_empty() => "failed".to_string(),
            Status::Failed { witness } => format!("failed: {witness}"),
            Status::Unknown { reason } => format!("unknown: {reason}"),
        };
        out.push_str(&format!("{} {} {}: {status}\n", f.kind, f.func, f.subject));
    }
    out
}

/// `f` of every item, on all cores, in order.
fn parallel_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<R>>> = Mutex::new(items.iter().map(|_| None).collect());
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).min(items.len()).max(1);
    // Threads do not inherit the current span; workers enter the caller's span for `--profile`.
    let parent = tracing::Span::current();
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                let _enter = parent.enter();
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(i) else { break };
                    let r = f(item);
                    results.lock().unwrap_or_else(|e| e.into_inner())[i] = Some(r);
                }
            });
        }
    });
    results.into_inner().unwrap_or_else(|e| e.into_inner()).into_iter().flatten().collect()
}

fn has_error(ty: &Type) -> bool {
    match ty {
        Type::Error => true,
        Type::Optional(t) | Type::List(t) => has_error(t),
        Type::Dict(k, v) => has_error(k) || has_error(v),
        _ => false,
    }
}

// ---------------------------------------------------------------------------------------------
// Questions and queries
// ---------------------------------------------------------------------------------------------

/// The function or constant a unit checks.
#[derive(Clone)]
struct Owner {
    name: String,
    qualified: String,
    span: Span,
    is_check: bool,
    func: Option<FuncId>,
}

struct Unit {
    /// Index into `mine` for per-unit cost accounting in sharded runs.
    cost_index: usize,
    owner: Owner,
    sym: SymFunc,
    /// Every constant and function application of `sym`: the values asked from z3.
    leaves: Vec<TermId>,
    questions: Vec<Question>,
}

enum Question {
    Conflict { group: usize, q: usize },
    Gap { group: usize, q: usize },
    Dead { group: usize, rule: usize, applicable: usize, remaining: usize },
    Error { kind: ErrorKind, span: Span, precondition: Option<(FuncId, Span)>, invariant: Option<(RecordId, Span)>, sites: Vec<usize>, q: usize },
    Check { property: usize, errors: usize },
    /// Errors of one callee function and kind that an `@expect` accepts, reached by a property.
    Accepted { sites: Vec<usize>, q: usize },
}

/// Satisfiable iff the asked-for situation can happen: the axioms and one of `goals`.
struct Query {
    unit: usize,
    goals: Vec<TermId>,
    label: String,
    approximations: usize,
    /// A model becomes a witness in a report (dead rules show none): worth polishing.
    witness: bool,
    /// Asked only when this other query is unsat; otherwise its answer is never read.
    after: Option<usize>,
}

fn unit(program: &Program, cost_index: usize, owner: Owner, sym: SymFunc, index: usize, queries: &mut Vec<Query>) -> Unit {
    let questions = plan(program, &owner, &sym, index, queries);
    let leaves = sym.terms.leaves();
    Unit { cost_index, owner, sym, leaves, questions }
}

fn plan(program: &Program, f: &Owner, sym: &SymFunc, unit: usize, queries: &mut Vec<Query>) -> Vec<Question> {
    let first = queries.len();
    // Equal goals give equal scripts (a rule nothing beats: applicable is remaining): ask once.
    let mut add = |goals: Vec<TermId>, label: String, approximations, witness, after: Option<usize>| {
        let same = queries[first..].iter().position(|q| q.goals == goals && q.approximations == approximations);
        if let Some(i) = same {
            let q = &mut queries[first + i];
            q.witness |= witness;
            if q.after != after {
                q.after = None;
            }
            return first + i;
        }
        queries.push(Query { unit, goals, label, approximations, witness, after });
        queries.len() - 1
    };
    let mut questions = Vec::new();
    for (gi, g) in sym.groups.iter().enumerate() {
        questions.push(Question::Conflict { group: gi, q: add(vec![g.conflict], format!("g{gi}-conflict"), sym.approx.len(), true, None) });
        questions.push(Question::Gap { group: gi, q: add(vec![g.gap], format!("g{gi}-gap"), g.condition_approximations, true, None) });
        for (ri, r) in g.rules.iter().enumerate() {
            // A rule that can remain is alive; whether it can apply only words the dead-rule note.
            let remaining = add(vec![r.remaining], format!("g{gi}-r{ri}-remaining"), g.condition_approximations, false, None);
            let applicable = add(vec![r.applicable], format!("g{gi}-r{ri}-applicable"), g.condition_approximations, false, Some(remaining));
            questions.push(Question::Dead { group: gi, rule: ri, applicable, remaining });
        }
    }
    // One question per error site; the same site can be reached several times (aggregates).
    let mut errors: Vec<(&smt::Site, Vec<usize>, Vec<TermId>)> = Vec::new();
    for (si, site) in sym.sites.iter().enumerate() {
        if !site.report || (f.is_check && site.kind == ErrorKind::Assert) {
            continue;
        }
        let same = |s: &smt::Site| s.kind == site.kind && s.span == site.span && s.precondition == site.precondition && s.invariant == site.invariant;
        match errors.iter_mut().find(|(s, _, _)| same(s)) {
            Some((_, idxs, guards)) => {
                idxs.push(si);
                guards.push(site.guard);
            }
            None => errors.push((site, vec![si], vec![site.guard])),
        }
    }
    for (i, (site, sites, guards)) in errors.into_iter().enumerate() {
        let q = add(guards, format!("e{i}-{}", site.kind.code()), sym.approx.len(), true, None);
        questions.push(Question::Error { kind: site.kind, span: site.span, precondition: site.precondition, invariant: site.invariant, sites, q });
    }
    if f.is_check {
        let accepted = accepted_sites(program, f.func, sym);
        let property = sym.sites.iter().filter(|s| s.report && s.kind == ErrorKind::Assert).map(|s| s.guard).collect();
        let errors = sym.sites.iter().zip(&accepted).filter(|(s, a)| !(s.report && s.kind == ErrorKind::Assert) && !**a).map(|(s, _)| s.guard).collect();
        let property = add(property, "check-assert".into(), sym.approx.len(), true, None);
        let errors = add(errors, "check-errors".into(), sym.approx.len(), true, None);
        questions.push(Question::Check { property, errors });
        for (i, (sites, guards)) in accepted_groups(sym, &accepted, false).into_iter().enumerate() {
            let q = add(guards, format!("x{i}-{}", sym.sites[sites[0]].kind.code()), sym.approx.len(), true, None);
            questions.push(Question::Accepted { sites, q });
        }
    }
    questions
}

/// Per site of a property: an `@expect` accepts it, so the property is checked without it.
fn accepted_sites(program: &Program, property: Option<FuncId>, sym: &SymFunc) -> Vec<bool> {
    sym.sites.iter().map(|s| property.is_some_and(|p| smt::accepting(program, p, s).is_some())).collect()
}

/// Accepted errors, one group per function and kind, each asked once to report it. A property
/// reports the errors of its own body with their own questions (`with_own` false).
fn accepted_groups(sym: &SymFunc, accepted: &[bool], with_own: bool) -> Vec<(Vec<usize>, Vec<TermId>)> {
    let mut groups: Vec<((Option<FuncId>, &str), Vec<usize>, Vec<TermId>)> = Vec::new();
    for (si, s) in sym.sites.iter().enumerate().filter(|(si, s)| accepted[*si] && (with_own || !s.report)) {
        let key = (s.owner, s.kind.code());
        match groups.iter_mut().find(|(k, _, _)| *k == key) {
            Some((_, sites, guards)) => {
                sites.push(si);
                guards.push(s.guard);
            }
            None => groups.push((key, vec![si], vec![s.guard])),
        }
    }
    groups.into_iter().map(|(_, sites, guards)| (sites, guards)).collect()
}

enum Outcome {
    Sat(Model),
    Unsat,
    Unknown(String),
}

/// Run every query.
///
/// One pipeline, no rounds: a z3 answer can start a follow-up query (ask again without
/// approximations, polish a witness, or a query waiting for an unsat answer) while other
/// queries still run, so a slow query delays only its own follow-ups.
fn solve(units: &mut [Unit], queries: &[Query], solver: &Solver) -> Vec<Outcome> {
    let options = solver.options;
    // Every term a query can assert, made before the solver threads share the units. A query
    // reads its goal, the axioms and its approximations, plus the definitions those reach.
    let (base, leaves): (Vec<Vec<TermId>>, Vec<Vec<TermId>>) = queries
        .iter()
        .map(|q| {
            let sym = &mut units[q.unit].sym;
            let goal = sym.terms.or(q.goals.iter().copied());
            let mut roots = sym.axioms.clone();
            roots.push(goal);
            roots.extend(sym.approx[..q.approximations].iter().map(|p| p.reached));
            let (definitions, leaves) = sym.cone(&roots);
            let mut a = sym.axioms.clone();
            a.extend(definitions);
            a.push(goal);
            (a, leaves)
        })
        .unzip();
    let extras: Vec<Extras> = units.iter_mut().map(extras).collect();
    let units: &[Unit] = units;
    let mut waiting: Vec<Vec<usize>> = vec![vec![]; queries.len()];
    for (d, query) in queries.iter().enumerate() {
        if let Some(q) = query.after {
            waiting[q].push(d);
        }
    }
    // Parallel CLI queries isolate Z3's shared native state in separate processes.
    let workers = if options.solver_exe.is_some() {
        std::thread::available_parallelism().map_or(4, |n| n.get()).min(queries.len()).max(1)
    } else {
        1
    };
    let (job_tx, job_rx) = mpsc::channel::<(usize, usize, Vec<TermId>)>();
    let job_rx = Mutex::new(job_rx);
    let (done_tx, done_rx) = mpsc::channel::<(usize, Answer)>();
    let dumped = AtomicUsize::new(0);
    let parent = tracing::Span::current();
    std::thread::scope(|s| {
        for _ in 0..workers {
            let done_tx = done_tx.clone();
            let (job_rx, dumped, leaves, parent) = (&job_rx, &dumped, &leaves, &parent);
            s.spawn(move || {
                loop {
                    let job = job_rx.lock().unwrap_or_else(|e| e.into_inner()).recv();
                    let Ok((id, q, asserts)) = job else { break };
                    let unit = &units[queries[q].unit];
                    let _span = tracing::info_span!(parent: parent, "query", unit = %unit.owner.qualified, label = %queries[q].label).entered();
                    let (terms, name, leaves) = (&unit.sym.terms, unit.owner.qualified.as_str(), &leaves[q]);
                    let script = terms.script(&asserts, leaves, options.timeout_ms);
                    if options.dump_smt.is_some() {
                        dump_script(options, &format!("{:04}-{name}-{}", dumped.fetch_add(1, Ordering::Relaxed), queries[q].label), &script);
                    }
                    let answer = ask(solver, unit.cost_index, &script, leaves.len());
                    if done_tx.send((id, answer)).is_err() {
                        break;
                    }
                }
            });
        }
        let mut p = Pipeline { units, queries, base: &base, leaves: &leaves, extras: &extras, waiting: &waiting, job_tx, jobs: vec![], ready: VecDeque::new(), in_flight: 0, outcomes: queries.iter().map(|_| None).collect() };
        for (q, query) in queries.iter().enumerate() {
            if query.after.is_none() {
                p.start(q, Stage::Main, base[q].clone());
            }
        }
        loop {
            let (id, answer) = match p.ready.pop_front() {
                Some(next) => next,
                None if p.in_flight > 0 => {
                    p.in_flight -= 1;
                    match done_rx.recv() {
                        Ok(next) => next,
                        Err(_) => break,
                    }
                }
                None => break,
            };
            p.finish(id, answer);
        }
        p.outcomes.into_iter().map(|o| o.unwrap_or_else(|| Outcome::Unknown("not asked".into()))).collect()
    })
}

/// Terms follow-up queries assert: each approximation excluded, and leaves held whole.
struct Extras {
    excluded: Vec<TermId>,
    whole: HashMap<TermId, TermId>,
}

fn extras(unit: &mut Unit) -> Extras {
    let sym = &mut unit.sym;
    let excluded = sym.approx.iter().map(|p| p.reached).collect::<Vec<_>>().into_iter().map(|r| sym.terms.not(r)).collect();
    let mut whole = HashMap::new();
    for &t in &unit.leaves {
        if sym.terms.sort(t) == smt::Sort::Real && sym.terms.leaf_name(t).is_some_and(|n| !n.starts_with('!')) {
            whole.insert(t, sym.terms.is_whole(t));
        }
    }
    Extras { excluded, whole }
}

enum Stage {
    Main,
    /// Asked again with every approximation excluded, for these reasons.
    Refine(Vec<String>),
    /// Asked again with fractional inputs whole; this model stands if that fails.
    Polish(Model),
}

struct Pipeline<'a> {
    units: &'a [Unit],
    queries: &'a [Query],
    base: &'a [Vec<TermId>],
    /// The leaves each query reads: the values its model holds.
    leaves: &'a [Vec<TermId>],
    extras: &'a [Extras],
    /// Queries that start when this one is unsat (`Query::after`).
    waiting: &'a [Vec<usize>],
    /// Job id, query and asserts for the solver threads.
    job_tx: mpsc::Sender<(usize, usize, Vec<TermId>)>,
    /// Started jobs by id: query, stage and asserts (taken when the answer comes).
    jobs: Vec<Option<(usize, Stage, Vec<TermId>)>>,
    /// Answers known without z3 (a query that folded to `false`).
    ready: VecDeque<(usize, Answer)>,
    in_flight: usize,
    outcomes: Vec<Option<Outcome>>,
}

impl Pipeline<'_> {
    fn start(&mut self, q: usize, stage: Stage, asserts: Vec<TermId>) {
        let id = self.jobs.len();
        let unit = &self.units[self.queries[q].unit];
        let folded = asserts.iter().any(|a| unit.sym.terms.as_bool(*a) == Some(false));
        if folded {
            self.ready.push_back((id, Answer::Unsat));
        } else {
            self.in_flight += 1;
            let _ = self.job_tx.send((id, q, asserts.clone()));
        }
        self.jobs.push(Some((q, stage, asserts)));
    }

    fn finish(&mut self, id: usize, answer: Answer) {
        let Some((q, stage, asserts)) = self.jobs[id].take() else { return };
        let unit = &self.units[self.queries[q].unit];
        let n = self.queries[q].approximations;
        match stage {
            Stage::Main => match answer {
                Answer::Unsat => self.settle(q, Outcome::Unsat),
                Answer::Unknown(r) => self.settle(q, Outcome::Unknown(r)),
                Answer::Sat(values) => match classify(unit, &self.leaves[q], n, &asserts, values) {
                    Ok(model) => self.polish(q, model),
                    Err(Classified::Bad(r)) => self.settle(q, Outcome::Unknown(r)),
                    Err(Classified::Approximate(reasons)) => {
                        // Ask again with every approximation excluded: a model then is exact.
                        let mut a = asserts;
                        a.extend_from_slice(&self.extras[self.queries[q].unit].excluded[..n]);
                        self.start(q, Stage::Refine(reasons), a);
                    }
                },
            },
            Stage::Refine(reasons) => {
                let needs = format!("a witness may need {}", reasons.join(" and "));
                match answer {
                    Answer::Unsat => self.settle(q, Outcome::Unknown(needs)),
                    Answer::Unknown(r) => self.settle(q, Outcome::Unknown(r)),
                    Answer::Sat(values) => match classify(unit, &self.leaves[q], n, &asserts, values) {
                        Ok(model) => self.polish(q, model),
                        Err(Classified::Bad(r)) => self.settle(q, Outcome::Unknown(r)),
                        Err(Classified::Approximate(_)) => self.settle(q, Outcome::Unknown(needs)),
                    },
                }
            }
            Stage::Polish(model) => {
                let better = match answer {
                    Answer::Sat(values) => classify(unit, &self.leaves[q], n, &asserts, values).ok(),
                    _ => None,
                };
                self.settle(q, Outcome::Sat(better.unwrap_or(model)));
            }
        }
    }

    /// Witnesses read better in whole amounts: ask once more with every fractional input whole,
    /// and keep the new model when there is one.
    fn polish(&mut self, q: usize, mut model: Model) {
        let query = &self.queries[q];
        let unit = &self.units[query.unit];
        let extras = &self.extras[query.unit];
        let fractional: Vec<TermId> = if query.witness {
            self.leaves[q]
                .iter()
                .filter(|t| extras.whole.contains_key(t))
                .filter(|&&t| matches!(model.eval(&unit.sym.terms, t), Some(smt::MVal::Num(r)) if !r.is_integer()))
                .map(|t| extras.whole[t])
                .collect()
        } else {
            vec![]
        };
        if fractional.is_empty() {
            return self.settle(q, Outcome::Sat(model));
        }
        let mut a = self.base[q].clone();
        a.extend_from_slice(&extras.excluded[..query.approximations]);
        a.extend(fractional);
        self.start(q, Stage::Polish(model), a);
    }

    /// The final outcome of `q`; queries waiting for it start when it is unsat.
    fn settle(&mut self, q: usize, outcome: Outcome) {
        let unsat = matches!(outcome, Outcome::Unsat);
        self.outcomes[q] = Some(outcome);
        if unsat {
            for &d in &self.waiting[q] {
                self.start(d, Stage::Main, self.base[d].clone());
            }
        }
    }
}

enum Classified {
    /// The model does not satisfy the query: an encoding bug.
    Bad(String),
    /// The model uses approximated values; the reasons of those reached.
    Approximate(Vec<String>),
}

/// Self-check the model on the query (Cedar's decoder does the same) and look for approximations.
fn classify(unit: &Unit, leaves: &[TermId], approximations: usize, asserts: &[TermId], values: Vec<Option<MVal>>) -> Result<Model, Classified> {
    let terms = &unit.sym.terms;
    if values.iter().any(|v| v.is_none()) {
        return Err(Classified::Bad("the solver's model has values that are not rational numbers".into()));
    }
    let mut model = Model::new(leaves, values);
    if asserts.iter().any(|a| model.bool(terms, *a) != Some(true)) {
        return Err(Classified::Bad("internal: the solver's model does not satisfy the query".into()));
    }
    let mut reasons: Vec<String> = Vec::new();
    for p in &unit.sym.approx[..approximations] {
        if model.bool(terms, p.reached) != Some(false) && !reasons.contains(&p.reason) {
            reasons.push(p.reason.clone());
        }
    }
    if reasons.is_empty() { Ok(model) } else { Err(Classified::Approximate(reasons)) }
}

/// Run one script. A tactic strategy reports both an expired timeout and an exhausted
/// work limit as `canceled`; classify it from the parsed output, `(:rlimit n)` and timeout state.
fn ask(solver: &Solver, unit: usize, script: &str, values: usize) -> Answer {
    let record = solver.run(unit, script);
    let output = match record.output {
        Ok(output) => output,
        Err(reason) => return Answer::Unknown(reason),
    };
    let options = solver.options;
    match smt::parse_answer(&output, values) {
        Answer::Unknown(reason) => match smt::classify_stop(&output, options.rlimit, options.timeout_ms, record.timed_out) {
            smt::Stop::Rlimit => Answer::Unknown("resource limit exceeded".into()),
            smt::Stop::Timeout => Answer::Unknown("timeout".into()),
            smt::Stop::Memout => Answer::Unknown("out of memory".into()),
            smt::Stop::Decided | smt::Stop::Other => Answer::Unknown(reason),
        },
        answer => answer,
    }
}

// ---------------------------------------------------------------------------------------------
// Answers: records, cache, shards
// ---------------------------------------------------------------------------------------------

/// One solver answer. Shard results (`--json`) and the cache hold the same records.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    /// `record_key`: the stable ID of a question.
    pub key: String,
    /// Z3's output, or why there is none (a crashed or killed worker).
    pub output: Result<String, String>,
    /// The wall-clock safety net stopped it: kept in shard results, never cached.
    pub timed_out: bool,
    /// Z3 work units used; the work limit when Z3 did not say.
    pub rlimit: u64,
}

impl Record {
    /// Decided by z3 and the work limit, not by the wall clock or a crash: the same on every machine.
    pub fn deterministic(&self) -> bool {
        self.output.is_ok() && !self.timed_out
    }

    pub fn to_json(&self) -> serde_json::Value {
        let mut v = serde_json::json!({ "key": self.key, "rlimit": self.rlimit });
        match &self.output {
            Ok(output) => v["output"] = output.as_str().into(),
            Err(error) => v["error"] = error.as_str().into(),
        }
        if self.timed_out {
            v["timed_out"] = true.into();
        }
        v
    }

    pub fn from_json(v: &serde_json::Value) -> Option<Record> {
        let output = match (v["output"].as_str(), v["error"].as_str()) {
            (Some(o), _) => Ok(o.to_string()),
            (None, Some(e)) => Err(e.to_string()),
            (None, None) => return None,
        };
        Some(Record { key: v["key"].as_str()?.to_string(), output, timed_out: v["timed_out"].as_bool().unwrap_or(false), rlimit: v["rlimit"].as_u64()? })
    }
}

/// `$XDG_CACHE_HOME/stone`, else `~/.cache/stone`: one cache for every checkout and worktree.
pub fn default_cache_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    base.or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache"))).map(|dir| dir.join("stone"))
}

/// FNV-1a, 128 bits: stable shard assignment hash for unit IDs.
fn fnv(text: &str) -> u128 {
    text.bytes().fold(0x6c62272e07bb014262b821756295c58d, |h, b| (h ^ b as u128).wrapping_mul(0x0000000001000000000000000000013b))
}

/// SHA-256 (FIPS 180-4) in pure Rust with no extra crate: collision-resistant cache & merge keys
/// for large SMT-LIB scripts that often differ by a single assertion.
fn sha256_hex(parts: &[&[u8]]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut state: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut block = [0u8; 64];
    let mut blen = 0usize;
    let mut total_bytes = 0u64;
    let compress = |state: &mut [u32; 8], chunk: &[u8; 64]| {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (s, v) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *s = s.wrapping_add(v);
        }
    };
    for &part in parts {
        total_bytes += part.len() as u64;
        let mut rest = part;
        if blen > 0 {
            let take = (64 - blen).min(rest.len());
            block[blen..blen + take].copy_from_slice(&rest[..take]);
            blen += take;
            rest = &rest[take..];
            if blen == 64 {
                compress(&mut state, &block);
                blen = 0;
            }
        }
        while rest.len() >= 64 {
            let chunk: &[u8; 64] = rest[..64].try_into().unwrap();
            compress(&mut state, chunk);
            rest = &rest[64..];
        }
        if !rest.is_empty() {
            block[..rest.len()].copy_from_slice(rest);
            blen = rest.len();
        }
    }
    block[blen] = 0x80;
    blen += 1;
    if blen > 56 {
        block[blen..64].fill(0);
        compress(&mut state, &block);
        blen = 0;
    }
    block[blen..56].fill(0);
    block[56..64].copy_from_slice(&(total_bytes * 8).to_be_bytes());
    compress(&mut state, &block);
    let mut out = String::with_capacity(64);
    for word in state {
        use std::fmt::Write as _;
        let _ = write!(out, "{word:08x}");
    }
    out
}

/// Everything that decides a z3 answer: the solver build and settings (`smt::solver_id`) and the
/// script. The timeout line is left out: only answers it did not stop are cached.
fn record_key(solver_id: &str, script: &str) -> String {
    let body = smt::split_timeout(script).map_or(script, |(_, body)| body);
    sha256_hex(&[solver_id.as_bytes(), b"\n", body.as_bytes()])
}

/// Pool of idle persistent `stone __solve` workers; closes all stdins in parallel on drop.
struct WorkerPool(Mutex<Vec<smt::Worker>>);

impl Drop for WorkerPool {
    fn drop(&mut self) {
        let mut workers = self.0.lock().unwrap_or_else(|e| e.into_inner());
        for w in workers.iter_mut() {
            w.close_stdin();
        }
        workers.clear();
    }
}

/// Where answers come from: recorded answers (`--merge`), else the cache, else a pooled z3 worker.
struct Solver<'a> {
    options: &'a Options,
    /// `smt::solver_id`: part of every key.
    id: String,
    /// Idle persistent `stone __solve` workers reused across queries (fresh `Z3_context` each).
    workers: WorkerPool,
    /// Every record used, with the unit (index into this run's units) that asked.
    used: Mutex<Vec<(usize, Record)>>,
}

impl Solver<'_> {
    fn new(options: &Options) -> Solver<'_> {
        Solver { options, id: smt::solver_id(options.rlimit), workers: WorkerPool(Mutex::new(vec![])), used: Mutex::new(vec![]) }
    }

    fn eval(&self, script: &str) -> Result<String, String> {
        let Some(exe) = self.options.solver_exe.as_deref() else {
            return smt::run_script(script, self.options.rlimit, None);
        };
        let mut worker = match self.workers.0.lock().unwrap_or_else(|e| e.into_inner()).pop() {
            Some(worker) => worker,
            None => smt::Worker::spawn(exe, self.options.rlimit)?,
        };
        let (result, reusable) = worker.eval(script);
        if reusable {
            self.workers.0.lock().unwrap_or_else(|e| e.into_inner()).push(worker);
        }
        result
    }

    fn run(&self, unit: usize, script: &str) -> Record {
        let options = self.options;
        let span = tracing::info_span!("solver.answer", source = tracing::field::Empty, rlimit = tracing::field::Empty, bytes = script.len()).entered();
        let key = record_key(&self.id, script);
        let record = if let Some(replay) = &options.replay {
            // Never ask z3 here: a record that is not in `replay` makes `--merge` fail.
            span.record("source", "replay");
            replay.get(&key).cloned().unwrap_or_else(|| Record { key, output: Err("no recorded answer".into()), timed_out: false, rlimit: 0 })
        } else if let Some(record) = options.cache.as_deref().and_then(|dir| read_cached(dir, &key)) {
            span.record("source", "cache");
            record
        } else {
            span.record("source", "z3");
            let started = std::time::Instant::now();
            let raw_output = self.eval(script);
            let wall_timed_out = options.timeout_ms > 0 && started.elapsed() >= std::time::Duration::from_millis(options.timeout_ms as u64);
            let rlimit = raw_output.as_deref().ok().and_then(smt::rlimit_used).unwrap_or(options.rlimit as u64);
            let (output, timed_out) = match raw_output {
                Ok(text) => match smt::classify_stop(&text, options.rlimit, options.timeout_ms, wall_timed_out) {
                    smt::Stop::Timeout => (Ok(text), true),
                    smt::Stop::Memout => (Err("out of memory".into()), false),
                    smt::Stop::Decided | smt::Stop::Rlimit | smt::Stop::Other => (Ok(text), false),
                },
                Err(err) => {
                    let timed_out = err == "timeout";
                    (Err(err), timed_out)
                }
            };
            let record = Record { key, output, timed_out, rlimit };
            if let Some(dir) = &options.cache
                && record.deterministic()
            {
                write_cached(dir, &record);
            }
            record
        };
        span.record("rlimit", record.rlimit);
        self.used.lock().unwrap_or_else(|e| e.into_inner()).push((unit, record.clone()));
        record
    }
}

fn read_cached(dir: &std::path::Path, key: &str) -> Option<Record> {
    let text = std::fs::read_to_string(dir.join(format!("{key}.json"))).ok()?;
    Record::from_json(&serde_json::from_str(&text).ok()?).filter(|r| r.key == key)
}

/// Write to a temporary file, then rename: parallel runs never read half a record.
fn write_cached(dir: &std::path::Path, record: &Record) {
    static NEXT_TMP: AtomicUsize = AtomicUsize::new(0);
    let seq = NEXT_TMP.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!("{}.{}.{seq}.tmp", record.key, std::process::id()));
    let written = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&tmp, record.to_json().to_string()));
    if written.is_ok() {
        let _ = std::fs::rename(&tmp, dir.join(format!("{}.json", record.key)));
    } else {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// The shard of every unit. Units with a known cost go longest first to the least loaded shard
/// (ties: the lower ID, the lower shard); the rest by a hash of their ID, at the mean known cost.
pub fn assign(ids: &[String], count: u32, costs: &HashMap<String, u64>) -> Vec<u32> {
    let count = count.max(1);
    let mut loads = vec![0u64; count as usize];
    let mut shards = vec![0u32; ids.len()];
    let (mut known, unknown): (Vec<usize>, Vec<usize>) = (0..ids.len()).partition(|&i| costs.contains_key(&ids[i]));
    let mean = known.iter().map(|&i| costs[&ids[i]]).sum::<u64>().checked_div(known.len() as u64).unwrap_or(0);
    for i in unknown {
        let shard = (fnv(&ids[i]) % count as u128) as u32;
        shards[i] = shard;
        loads[shard as usize] += mean;
    }
    known.sort_by(|&a, &b| costs[&ids[b]].cmp(&costs[&ids[a]]).then_with(|| ids[a].cmp(&ids[b])));
    for i in known {
        let shard = (0..count).min_by_key(|&s| loads[s as usize]).unwrap_or(0);
        shards[i] = shard;
        loads[shard as usize] += costs[&ids[i]];
    }
    shards
}

fn dump_script(options: &Options, name: &str, script: &str) {
    if let Some(dir) = &options.dump_smt {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(dir.join(format!("{name}.smt2")), script);
    }
}

// ---------------------------------------------------------------------------------------------
// Findings and diagnostics
// ---------------------------------------------------------------------------------------------

fn report(program: &Program, unit: &Unit, outcomes: &[Outcome], out: &mut Analysis) {
    let f = &unit.owner;
    let name = &f.name;
    let push = |out: &mut Analysis, kind: &'static str, subject: String, span: Span, status: Status, diag: Option<Diagnostic>| {
        let diag = match &status {
            Status::Unknown { reason } => {
                let what = if kind == "check" {
                    format!("check `{name}`")
                } else if kind == subject {
                    format!("{kind} in `{name}`")
                } else {
                    format!("{kind} ({subject}) in `{name}`")
                };
                let mut d = Diagnostic::error("unknown", format!("could not decide {what}"), span).with_note(reason.clone());
                d.labels[0].1 = "not verified".into();
                Some(d)
            }
            _ => diag,
        };
        out.add(Finding { kind, func: f.qualified.clone(), subject, span, status, diagnostic: None, via: None }, diag);
    };
    let sym = &unit.sym;
    for question in &unit.questions {
        match question {
            Question::Conflict { group, q } => {
                let g = &sym.groups[*group];
                let (status, diag) = match &outcomes[*q] {
                    Outcome::Sat(model) => {
                        let mut model = model.clone();
                        let witness = sym.witness(program, &mut model);
                        let remaining: Vec<usize> = (0..g.rules.len()).filter(|&i| model.bool(&sym.terms, g.rules[i].remaining) == Some(true)).collect();
                        let mut d = if remaining.is_empty() {
                            let mut d = Diagnostic::error("conflict", format!("every applicable rule of `{name}` is beaten by another"), g.span);
                            for r in g.rules.iter().filter(|r| model.bool(&sym.terms, r.applicable) == Some(true)) {
                                d = d.with_label(r.span, format!("{:?} applies and is beaten", r.cite));
                            }
                            d
                        } else {
                            let mut listed = Vec::new();
                            let mut labels = Vec::new();
                            for &i in &remaining {
                                let r = &g.rules[i];
                                let value = match &r.value {
                                    Some(v) => sym.render_val(program, &mut model, v, &g.ret),
                                    None => "?".into(),
                                };
                                listed.push(format!("{:?} gives {value}", r.cite));
                                labels.push((r.span, format!("{:?} gives {value}", r.cite)));
                            }
                            let mut d = Diagnostic::error("conflict", format!("rules of `{name}` give different values: {}", listed.join(", ")), g.span);
                            for (span, text) in labels {
                                d = d.with_label(span, text);
                            }
                            d
                        };
                        d.labels[0].1 = "these rules".into();
                        let notes = sym.explain_conflict(g, &mut model);
                        for note in notes {
                            d = d.with_note(note);
                        }
                        if !witness.is_empty() || d.notes.is_empty() {
                            d = d.with_note(witness_note(&witness));
                        }
                        (Status::Failed { witness }, Some(d))
                    }
                    other => (status_of(other), None),
                };
                push(out, "conflict", "rule group".into(), g.span, status, diag);
            }
            Question::Gap { group, q } => {
                let g = &sym.groups[*group];
                let (status, diag) = match &outcomes[*q] {
                    Outcome::Sat(model) => {
                        let mut model = model.clone();
                        let witness = sym.witness(program, &mut model);
                        let mut d = Diagnostic::error("gap", format!("no rule of `{name}` applies"), g.span);
                        d.labels[0].1 = "no rule applies".into();
                        if let Some(why) = sym.explain_gap(program, g, &mut model) {
                            d = d.with_note(why);
                        }
                        if !witness.is_empty() || d.notes.is_empty() {
                            d = d.with_note(witness_note(&witness));
                        }
                        (Status::Failed { witness }, Some(d))
                    }
                    other => (status_of(other), None),
                };
                push(out, "gap", "rule group".into(), g.span, status, diag);
            }
            Question::Dead { group, rule, applicable, remaining } => {
                let g = &sym.groups[*group];
                let r = &g.rules[*rule];
                let mut kind = "dead-rule";
                let (status, diag) = match (&outcomes[*remaining], &outcomes[*applicable]) {
                    (Outcome::Sat(_), _) => (Status::Proved, None),
                    (Outcome::Unknown(reason), _) => (Status::Unknown { reason: reason.clone() }, None),
                    (Outcome::Unsat, applicable) => {
                        let beaten = !matches!(applicable, Outcome::Unsat);
                        // A clause the law overrides in every case: the beaters all come from `@amends`.
                        if beaten && r.beaten_by_amendments {
                            kind = "void";
                        }
                        let why = match applicable {
                            Outcome::Unsat if r.is_else => "another rule always applies".into(),
                            Outcome::Unsat => "its condition is never true where the group is reached".into(),
                            _ if r.beaters.len() == 1 => format!("rule {:?} beats it whenever it applies", r.beaters[0]),
                            _ if !r.beaters.is_empty() => format!("always beaten by one of: {}", r.beaters.iter().map(|b| format!("{b:?}")).collect::<Vec<_>>().join(", ")),
                            _ => "another applicable rule always beats it".into(),
                        };
                        let mut d = if kind == "void" {
                            Diagnostic::error("void", format!("rule {:?} of `{name}` is void: a rule added by `@amends` beats it whenever it applies", r.cite), r.span)
                        } else {
                            Diagnostic::error("dead-rule", format!("rule {:?} of `{name}` can never win", r.cite), r.span)
                        };
                        d.labels[0].1 = why;
                        if beaten {
                            let mut seen = HashSet::new();
                            for (j, other) in g.rules.iter().enumerate() {
                                if j != *rule && other.beats.contains(rule) && other.span != r.span && seen.insert(other.span) {
                                    d = d.with_label(other.span, format!("beats {:?}", r.cite));
                                }
                            }
                        }
                        (Status::Failed { witness: String::new() }, Some(d))
                    }
                };
                push(out, kind, format!("rule {:?}", r.cite), r.span, status, diag);
            }
            Question::Error { kind, span, precondition, invariant, sites, q } => {
                let (status, diag) = match &outcomes[*q] {
                    Outcome::Sat(model) => {
                        let mut model = model.clone();
                        let witness = sym.witness(program, &mut model);
                        let active = sites
                            .iter()
                            .map(|&si| &sym.sites[si])
                            .find(|s| model.bool(&sym.terms, s.guard) == Some(true));
                        let msg = active.and_then(|s| site_message(sym, s, &mut model));
                        let explain = active.map(|s| sym.explain_site(program, s, &mut model)).unwrap_or_default();
                        let mut d = match (precondition, invariant) {
                            (Some((callee, window)), _) if *kind == ErrorKind::Repealed => {
                                let message = format!("`{name}` can call `{}` when it is not in force", program.func(*callee).name);
                                let d = Diagnostic::error(kind.code(), message, *span);
                                if *window == Span::default() {
                                    d.with_note(in_force_text(program, *callee))
                                } else {
                                    d.with_label(*window, in_force_text(program, *callee))
                                }
                            }
                            (Some((callee, assume)), _) => {
                                let callee = &program.func(*callee).name;
                                let message = format!("`{name}` can call `{callee}` when its precondition does not hold");
                                Diagnostic::error(kind.code(), message, *span).with_label(*assume, format!("precondition of `{callee}`"))
                            }
                            (None, Some((record, assume))) => {
                                let record = &program.record(*record).name;
                                let message = format!("`{name}` can build a `{record}` that breaks its invariant");
                                Diagnostic::error(kind.code(), message, *span).with_label(*assume, format!("invariant of `{record}`"))
                            }
                            (None, None) => Diagnostic::error(kind.code(), format!("{} in `{name}`", error_message(*kind)), *span),
                        };
                        d.labels[0].1 = if precondition.is_some() {
                            "this call".into()
                        } else if invariant.is_some() {
                            "this record".into()
                        } else {
                            "here".into()
                        };
                        if let Some(m) = msg {
                            d = d.with_note(format!("message: {m}"));
                        }
                        let has_explain = !explain.is_empty();
                        for note in explain {
                            d = d.with_note(note);
                        }
                        if !witness.is_empty() || !has_explain {
                            d = d.with_note(witness_note(&witness));
                        }
                        (Status::Failed { witness }, Some(d))
                    }
                    other => (status_of(other), None),
                };
                push(out, kind.code(), error_subject(*kind).into(), *span, status, diag);
            }
            Question::Check { property, errors } => {
                let outcome = match (&outcomes[*property], &outcomes[*errors]) {
                    (sat @ Outcome::Sat(_), _) | (_, sat @ Outcome::Sat(_)) => sat,
                    (unknown @ Outcome::Unknown(_), _) | (_, unknown @ Outcome::Unknown(_)) => unknown,
                    (unsat @ Outcome::Unsat, _) => unsat,
                };
                let (status, diag, span) = match outcome {
                    Outcome::Sat(model) => {
                        let mut model = model.clone();
                        let witness = sym.witness(program, &mut model);
                        let site = sym.sites.iter().find(|s| model.bool(&sym.terms, s.guard) == Some(true));
                        let msg = site.and_then(|s| site_message(sym, s, &mut model));
                        let explain = site.map(|s| sym.explain_site(program, s, &mut model)).unwrap_or_default();
                        let at = site.filter(|s| s.report && s.kind == ErrorKind::Assert).map_or(f.span, |s| s.span);
                        let mut d = Diagnostic::error("check-failed", format!("check `{name}` fails"), at);
                        if let Some(m) = msg {
                            d = d.with_note(format!("message: {m}"));
                        }
                        let has_explain = !explain.is_empty();
                        for note in explain {
                            d = d.with_note(note);
                        }
                        if !witness.is_empty() || !has_explain {
                            d = d.with_note(witness_note(&witness));
                        }
                        if let Some(s) = site {
                            let span = match (s.precondition, s.invariant) {
                                (Some((_, assume)), _) | (None, Some((_, assume))) => assume,
                                (None, None) => s.span,
                            };
                            if at == span {
                                d.labels[0].1 = "this assert fails".into();
                            } else {
                                d = d.with_label(span, format!("{} fails here", s.kind.code()));
                            }
                        }
                        (Status::Failed { witness }, Some(d), at)
                    }
                    other => (status_of(other), None, f.span),
                };
                push(out, "check", "check".into(), span, status, diag);
            }
            Question::Accepted { sites, q } => report_accepted(program, f, sym, sites, &outcomes[*q], out),
        }
    }
}

/// One callee error group an `@expect` accepts, reached by property `f`: a finding of the callee
/// with `via` set, so `apply_expects` accepts it with the property's or the callee's `@expect`.
fn report_accepted(program: &Program, f: &Owner, sym: &SymFunc, sites: &[usize], outcome: &Outcome, out: &mut Analysis) {
    let first = &sym.sites[sites[0]];
    let callee = first.owner.map_or(f.qualified.as_str(), |o| program.func(o).qualified.as_str());
    let what = format!("{} in `{callee}`, reached from `{}`", error_message(first.kind), f.name);
    let (status, span, diag) = match outcome {
        Outcome::Sat(model) => {
            let mut model = model.clone();
            let witness = sym.render_trace_witness(program, &mut model).unwrap_or_else(|| sym.witness(program, &mut model));
            let site = sites.iter().map(|&si| &sym.sites[si]).find(|s| model.bool(&sym.terms, s.guard) == Some(true)).unwrap_or(first);
            let mut d = Diagnostic::error(first.kind.code(), what, site.span);
            for note in sym.explain_site(program, site, &mut model) {
                d = d.with_note(note);
            }
            d = d.with_note(witness_note(&witness));
            (Status::Failed { witness }, site.span, Some(d))
        }
        Outcome::Unknown(reason) => {
            let d = Diagnostic::error("unknown", format!("could not decide if {what}"), first.span).with_note(reason.clone());
            (Status::Unknown { reason: reason.clone() }, first.span, Some(d))
        }
        Outcome::Unsat => (Status::Proved, first.span, None),
    };
    let finding = Finding { kind: first.kind.code(), func: callee.to_string(), subject: error_subject(first.kind).into(), span, status, diagnostic: None, via: Some(f.qualified.clone()) };
    out.add(finding, diag);
}

/// `in force 2020-01-01..2024-07-01, 2024-07-01..; repealed by `m.from_date``.
fn in_force_text(program: &Program, f: FuncId) -> String {
    let func = program.func(f);
    let versions = if func.versions.is_empty() { vec![f] } else { func.versions.clone() };
    let windows: Vec<String> = versions.iter().map(|v| program.func(*v).in_force.describe()).collect();
    let mut text = format!("in force {}", windows.join(", "));
    let repeals: Vec<String> = func.in_force.repealed_by.iter().map(|r| format!("`{}`", program.func(*r).qualified)).collect();
    if !repeals.is_empty() {
        text.push_str(&format!("; repealed by {}", repeals.join(", ")));
    }
    text
}

fn site_message(sym: &SymFunc, site: &smt::Site, model: &mut Model) -> Option<String> {
    let t = site.message?;
    match model.eval(&sym.terms, t) {
        Some(MVal::Str(s)) => Some(s),
        _ => None,
    }
}

fn witness_note(witness: &str) -> String {
    if witness.is_empty() { "this happens for every input".into() } else { format!("witness: {witness}") }
}

fn status_of(outcome: &Outcome) -> Status {
    match outcome {
        Outcome::Sat(_) => Status::Failed { witness: String::new() },
        Outcome::Unsat => Status::Proved,
        Outcome::Unknown(r) => Status::Unknown { reason: r.clone() },
    }
}

fn error_message(kind: ErrorKind) -> &'static str {
    match kind {
        ErrorKind::Division => "division by zero can happen",
        ErrorKind::MissingKey => "a dict key can be missing",
        ErrorKind::Index => "a list index can be out of range",
        ErrorKind::Assert => "an assertion can fail",
        ErrorKind::Empty => "min or max of an empty sequence can happen",
        ErrorKind::Date => "a date can be invalid or out of range (years -9999 to 9999)",
        ErrorKind::Range => "a value can be out of range",
        ErrorKind::Precondition => "a call can break a precondition",
        ErrorKind::Gap => "no rule applies",
        ErrorKind::Conflict => "applicable rules conflict",
        ErrorKind::Constant => "a constant fails",
        ErrorKind::UnencodedCall => "a call is not fully encoded",
        ErrorKind::Repealed => "a call can reach a function that is not in force",
        ErrorKind::Invariant => "a record can break its invariant",
    }
}

fn error_subject(kind: ErrorKind) -> &'static str {
    match kind {
        ErrorKind::Division => "division",
        ErrorKind::MissingKey => "dict lookup",
        ErrorKind::Index => "list index",
        ErrorKind::Assert => "assert",
        ErrorKind::Empty => "min/max",
        ErrorKind::Date => "date",
        ErrorKind::Range => "range",
        ErrorKind::Precondition | ErrorKind::Repealed => "call",
        ErrorKind::Gap | ErrorKind::Conflict => "rule group",
        ErrorKind::Constant => "constant",
        ErrorKind::UnencodedCall => "call",
        ErrorKind::Invariant => "record",
    }
}

// ---------------------------------------------------------------------------------------------
// Expectations (`@expect`, docs/spec.md section 9)
// ---------------------------------------------------------------------------------------------

/// Match every failed or unknown finding with an `@expect` of the item it belongs to: a dead
/// rule belongs to its rule, every other finding to its function or constant. An accepted
/// finding loses its diagnostic. An `@expect` that no finding of an item analyzed in this run
/// used is an error too, like an unused `@ts-expect-error`.
fn apply_expects(program: &Program, mine: &[&(Def, Owner)], options: &Options, selected: &impl Fn(crate::diag::FileId) -> bool, out: &mut Analysis) {
    let mut used: HashSet<Span> = HashSet::new();
    let mut keep = vec![true; out.diagnostics.len()];
    for (i, finding) in out.findings.iter_mut().enumerate() {
        if !finding.is_problem() {
            continue;
        }
        let code = finding.expect_kind();
        if let Some(e) = expects_of(program, finding).into_iter().find(|e| e.kind == code) {
            used.insert(e.span);
            let why = finding.diagnostic.filter(|_| matches!(finding.kind, "dead-rule" | "void")).and_then(|d| out.diagnostics[d].labels.first()).map(|l| l.1.clone());
            out.expected.push(Expected { finding: i, reason: e.reason.clone(), why });
            if let Some(d) = finding.diagnostic.take() {
                keep[d] = false;
            }
        }
    }
    // Drop the accepted diagnostics and renumber the others.
    let mut index = Vec::with_capacity(keep.len());
    let mut next = 0;
    for &k in &keep {
        index.push(next);
        next += usize::from(k);
    }
    let mut kept = keep.iter();
    out.diagnostics.retain(|_| kept.next().copied().unwrap_or(true));
    for finding in &mut out.findings {
        finding.diagnostic = finding.diagnostic.map(|d| index[d]);
    }
    // `--at` checks one day: an `@expect` for a finding of another day has nothing to accept.
    if options.today.is_some() {
        return;
    }
    // Expectations of the items this run analyzed. Version gaps need no solver: shard 0 finds them.
    let mut judged: Vec<&ir::Expect> = Vec::new();
    for (def, _) in mine {
        match def {
            Def::Const(i) => judged.extend(&program.consts[*i].expects),
            Def::Func(id) | Def::Invariant(id) => {
                let f = program.func(*id);
                judged.extend(f.expects.iter().filter(|e| e.kind != "version-gap"));
                judged.extend(rules_of(f).iter().flat_map(|r| &r.expects));
            }
        }
    }
    if options.shard.as_ref().is_none_or(|s| s.index == 0) {
        for f in program.funcs.iter().filter(|f| selected(f.span.file)) {
            judged.extend(f.expects.iter().filter(|e| e.kind == "version-gap"));
        }
    }
    let mut seen = HashSet::new();
    for e in judged {
        if used.contains(&e.span) || !seen.insert(e.span) {
            continue;
        }
        let mut d = Diagnostic::error("unused-expect", format!("expected a {:?} finding here, but `stone check` found none", e.kind), e.span)
            .with_note(format!("reason given: {}", e.reason))
            .with_note("remove this `@expect` if the finding is gone for good");
        d.labels[0].1 = "no such finding".into();
        out.diagnostics.push(d);
    }
}

/// The `@expect`s that can accept a finding: of its rule for a dead or void rule, else of its constant or
/// function (the version whose span holds the finding, or every version when none does). A callee
/// error reached by a property is accepted first by the property, then by the callee.
fn expects_of<'p>(program: &'p Program, finding: &Finding) -> Vec<&'p ir::Expect> {
    if let Some(property) = &finding.via {
        let own = program.funcs.iter().filter(|f| &f.qualified == property).flat_map(|f| &f.expects);
        let callee = expects_of(program, &Finding { via: None, ..finding.clone() });
        return own.chain(callee).collect();
    }
    if let Some(c) = program.consts.iter().find(|c| c.qualified == finding.func) {
        return c.expects.iter().collect();
    }
    let funcs: Vec<&Func> = program.funcs.iter().filter(|f| f.qualified == finding.func).collect();
    if matches!(finding.kind, "dead-rule" | "void") {
        return funcs.iter().flat_map(|f| rules_of(f)).filter(|r| r.span == finding.span).flat_map(|r| &r.expects).collect();
    }
    let holds = |f: &&&Func| f.span.file == finding.span.file && f.span.start <= finding.span.start && finding.span.end <= f.span.end;
    let inside: Vec<&&Func> = funcs.iter().filter(holds).collect();
    if inside.is_empty() { funcs.iter().flat_map(|f| &f.expects).collect() } else { inside.iter().flat_map(|f| &f.expects).collect() }
}

/// The rules of a function: its rule group is the last statement of the body.
fn rules_of(f: &Func) -> &[ir::Rule] {
    match f.body.last() {
        Some(Stmt::Rules(g)) => &g.rules,
        _ => &[],
    }
}

// ---------------------------------------------------------------------------------------------
// Versions in time (docs/spec.md section 10)
// ---------------------------------------------------------------------------------------------

/// The versions of a function must cover every day from the first `since` to the last `until`.
/// Windows are literal dates, so no solver is needed (overlaps are type errors).
fn version_gaps(program: &Program, selected: &impl Fn(crate::diag::FileId) -> bool, out: &mut Analysis) {
    for f in program.funcs.iter().filter(|f| f.versions.first() == Some(&f.id) && selected(f.span.file)) {
        let windows: Vec<&crate::ir::Window> = f.versions.iter().map(|v| &program.func(*v).in_force).collect();
        let first = windows.iter().map(|w| w.since).min().flatten();
        let last = if windows.iter().any(|w| w.until.is_none()) { None } else { windows.iter().filter_map(|w| w.until).max() };
        let gaps = crate::ir::uncovered(first, last, &windows);
        let Some(&(Some(from), Some(to))) = gaps.first() else {
            out.add(Finding { kind: "version-gap", func: f.qualified.clone(), subject: "versions".into(), span: f.in_force.span, status: Status::Proved, diagnostic: None, via: None }, None);
            continue;
        };
        // The version that starts after the gap, and the previous version that ended before it.
        let prev = windows.iter().find(|w| w.until == Some(from)).map(|w| w.span);
        let next = windows.iter().find(|w| w.since == Some(to)).map_or(f.in_force.span, |w| w.span);
        let (a, b) = (crate::value::format_date(from), crate::value::format_date(to - 1));
        let mut d = Diagnostic::error("version-gap", format!("no version of `{}` is in force from {a} to {b}", f.name), next)
            .with_note("a call on those days is a `repealed` error; if the law was suspended on purpose, accept it with `@expect(\"version-gap\", reason)`");
        d.labels[0].1 = "the next version starts here".into();
        if let Some(prev) = prev
            && prev != next
        {
            d = d.with_label(prev, format!("previous version ends before {a}"));
        }
        let witness = format!("{} = {a}", smt::TODAY);
        out.add(Finding { kind: "version-gap", func: f.qualified.clone(), subject: "versions".into(), span: next, status: Status::Failed { witness }, diagnostic: None, via: None }, Some(d));
    }
}

// ---------------------------------------------------------------------------------------------
// Cycles (docs/spec.md section 7)
// ---------------------------------------------------------------------------------------------

struct CallSite<'a> {
    callee: FuncId,
    args: &'a [Expr],
    span: Span,
    /// Inside a branch, match arm, conditional rule, `and`/`or` right side or generator body.
    guarded: bool,
}

fn calls_of(f: &Func) -> Vec<CallSite<'_>> {
    let mut out = Vec::new();
    walk_block(&f.body, false, &mut out);
    out
}

fn walk_block<'a>(block: &'a [Stmt], guarded: bool, out: &mut Vec<CallSite<'a>>) {
    let mut guarded = guarded;
    for s in block {
        match s {
            Stmt::Let { value: e, .. } | Stmt::Return(e) => walk_expr(e, guarded, out),
            Stmt::Assert { cond, message, .. } | Stmt::Assume { cond, message, .. } => {
                walk_expr(cond, guarded, out);
                if let Some(m) = message {
                    walk_expr(m, true, out);
                }
            }
            Stmt::If { cond, then, else_ } => {
                walk_expr(cond, guarded, out);
                walk_block(then, true, out);
                walk_block(else_, true, out);
                // A branch that returns early guards everything after the `if`.
                guarded |= returns(then) || returns(else_);
            }
            Stmt::Match { scrutinee, arms, .. } => {
                walk_expr(scrutinee, guarded, out);
                for a in arms {
                    walk_block(&a.body, true, out);
                }
                guarded |= arms.iter().any(|a| returns(&a.body));
            }
            Stmt::Rules(g) => {
                for (i, r) in g.rules.iter().enumerate() {
                    if let Some(c) = &r.cond {
                        walk_expr(c, guarded, out);
                    }
                    let beatable = g.rules.iter().enumerate().any(|(j, o)| j != i && o.beats.contains(&i));
                    let stoppable = r.cond.is_some() || r.is_else || beatable;
                    walk_block(&r.body, guarded || stoppable, out);
                }
            }
        }
    }
}

/// The block can return (or end in a rule group).
fn returns(block: &[Stmt]) -> bool {
    block.iter().any(|s| match s {
        Stmt::Return(_) | Stmt::Rules(_) => true,
        Stmt::If { then, else_, .. } => returns(then) || returns(else_),
        Stmt::Match { arms, .. } => arms.iter().any(|a| returns(&a.body)),
        _ => false,
    })
}

fn walk_expr<'a>(e: &'a Expr, guarded: bool, out: &mut Vec<CallSite<'a>>) {
    match &e.kind {
        ExprKind::Call { func, args } => {
            out.push(CallSite { callee: *func, args, span: e.span, guarded });
            for a in args {
                walk_expr(a, guarded, out);
            }
        }
        ExprKind::If { cond, then, else_ } => {
            walk_expr(cond, guarded, out);
            walk_expr(then, true, out);
            walk_expr(else_, true, out);
        }
        ExprKind::Binary { op: crate::ir::BinOp::And | crate::ir::BinOp::Or, lhs, rhs } => {
            walk_expr(lhs, guarded, out);
            walk_expr(rhs, true, out);
        }
        ExprKind::Aggregate { iter, cond, elem, .. } => {
            walk_iter(iter, guarded, out);
            if let Some(c) = cond {
                walk_expr(c, true, out);
            }
            walk_expr(elem, true, out);
        }
        ExprKind::Next { iter, cond, elem, default } => {
            walk_iter(iter, guarded, out);
            if let Some(c) = cond {
                walk_expr(c, true, out);
            }
            walk_expr(elem, true, out);
            if let Some(d) = default {
                walk_expr(d, guarded, out);
            }
        }
        ExprKind::ArgExtreme { iter, key, .. } => {
            walk_expr(iter, guarded, out);
            walk_expr(key, true, out);
        }
        ExprKind::Sorted { iter, key, reverse, .. } => {
            walk_expr(iter, guarded, out);
            walk_expr(key, true, out);
            walk_expr(reverse, guarded, out);
        }
        ExprKind::Reduce { iter, init, body, .. } => {
            walk_expr(iter, guarded, out);
            walk_expr(init, guarded, out);
            walk_expr(body, true, out);
        }
        ExprKind::Some(x) | ExprKind::IntToNum(x) | ExprKind::Unary { expr: x, .. } | ExprKind::Field { base: x, .. } | ExprKind::Unwrap(x) | ExprKind::Fails { expr: x, .. } | ExprKind::Cites(x) => {
            walk_expr(x, guarded, out)
        }
        ExprKind::Replace { base, fields } => {
            walk_expr(base, guarded, out);
            for (_, v) in fields {
                walk_expr(v, guarded, out);
            }
        }
        ExprKind::Dict(pairs) => {
            for (k, v) in pairs {
                walk_expr(k, guarded, out);
                walk_expr(v, guarded, out);
            }
        }
        ExprKind::Binary { lhs, rhs, .. } | ExprKind::Index { base: lhs, index: rhs } => {
            walk_expr(lhs, guarded, out);
            walk_expr(rhs, guarded, out);
        }
        ExprKind::Builtin { args: xs, .. } | ExprKind::Record { fields: xs, .. } | ExprKind::List(xs) => {
            for x in xs {
                walk_expr(x, guarded, out);
            }
        }
        ExprKind::Lit(_) | ExprKind::NoneLit | ExprKind::Local(_) | ExprKind::Const(_) | ExprKind::Variant { .. } | ExprKind::Prior => {}
    }
}

/// `param - k` with a constant `k > 0`.
fn walk_iter<'a>(iter: &'a crate::ir::Iter, guarded: bool, out: &mut Vec<CallSite<'a>>) {
    match iter {
        crate::ir::Iter::Single { iter, .. } => walk_expr(iter, guarded, out),
        crate::ir::Iter::Zip { iters, .. } => {
            for it in iters {
                walk_expr(it, guarded, out);
            }
        }
        crate::ir::Iter::Enumerate { iter, start, .. } => {
            walk_expr(iter, guarded, out);
            walk_expr(start, guarded, out);
        }
    }
}

fn decreases(arg: Option<&Expr>, param: crate::ir::LocalId) -> bool {
    let Some(Expr { kind: ExprKind::Binary { op: crate::ir::BinOp::Sub, lhs, rhs }, .. }) = arg else { return false };
    matches!(lhs.kind, ExprKind::Local(l) if l == param) && matches!(&rhs.kind, ExprKind::Lit(Lit::Int(k)) if k.is_positive())
}

pub(crate) fn call_graph(program: &Program) -> Analysis {
    let mut out = Analysis::default();
    let n = program.funcs.len();
    let calls: Vec<Vec<CallSite>> = program.funcs.iter().map(|f| if f.is_amendment { vec![] } else { calls_of(f) }).collect();
    // A call reaches every version of the callee (a version calling its own name reaches
    // itself: one date, one version) and the callee's repeal dates.
    let mut edges: Vec<Vec<usize>> = vec![vec![]; n];
    for (i, cs) in calls.iter().enumerate() {
        let f = &program.funcs[i];
        for c in cs.iter().filter(|c| (c.callee.0 as usize) < n) {
            let callee = program.func(c.callee);
            if own_call(f, c.callee) {
                edges[i].push(i);
            } else if callee.versions.is_empty() {
                edges[i].push(c.callee.0 as usize);
            } else {
                edges[i].extend(callee.versions.iter().map(|v| v.0 as usize));
            }
        }
        edges[i].extend(f.in_force.repealed_by.iter().map(|r| r.0 as usize).filter(|&r| r < n));
    }
    for scc in tarjan(&edges) {
        if scc.len() > 1 {
            mutual_recursion(program, &calls, &edges, &scc, &mut out);
        } else if edges[scc[0]].contains(&scc[0]) {
            self_recursion(&program.funcs[scc[0]], &calls[scc[0]], &mut out);
        }
    }
    out
}

fn mutual_recursion(program: &Program, calls: &[Vec<CallSite>], edges: &[Vec<usize>], scc: &[usize], out: &mut Analysis) {
    let start = scc.iter().copied().min().unwrap_or(0);
    // Shortest way back to `start` inside the component (BFS).
    let mut prev = vec![usize::MAX; edges.len()];
    let mut queue = std::collections::VecDeque::from([start]);
    let mut back = None;
    while let Some(v) = queue.pop_front() {
        for &w in &edges[v] {
            if w == start && v != start {
                back = Some(v);
                queue.clear();
                break;
            }
            if scc.contains(&w) && prev[w] == usize::MAX && w != start {
                prev[w] = v;
                queue.push_back(w);
            }
        }
    }
    let mut path = vec![start];
    let mut v = back.unwrap_or(start);
    let mut tail = Vec::new();
    while v != start && v != usize::MAX {
        tail.push(v);
        v = prev[v];
    }
    tail.reverse();
    path.extend(tail);
    path.push(start);
    let names: Vec<String> = path.iter().map(|&i| format!("`{}`", program.funcs[i].name)).collect();
    let chain = names.join(" -> ");
    let edge_span = |from: usize, to: usize| calls[from].iter().find(|c| c.callee.0 as usize == to).map(|c| c.span);
    let first = edge_span(path[0], path[1]).unwrap_or(program.funcs[start].span);
    let mut d = Diagnostic::error("cycle", format!("mutual recursion: {chain}"), first).with_note("only a function calling itself on a smaller `Int` (like `year - 1`) is allowed");
    d.labels[0].1 = format!("calls `{}`", program.funcs[path[1]].name);
    for pair in path.windows(2).skip(1) {
        if let Some(span) = edge_span(pair[0], pair[1]) {
            d = d.with_label(span, format!("calls `{}`", program.funcs[pair[1]].name));
        }
    }
    let witness = path.iter().map(|&i| program.funcs[i].name.clone()).collect::<Vec<_>>().join(" -> ");
    out.add(Finding { kind: "cycle", func: program.funcs[start].qualified.clone(), subject: "call graph".into(), span: first, status: Status::Failed { witness }, diagnostic: None, via: None }, Some(d));
}

/// `callee` is `f` itself or another version of it.
fn own_call(f: &Func, callee: FuncId) -> bool {
    callee == f.id || f.versions.contains(&callee)
}

fn self_recursion(f: &Func, calls: &[CallSite], out: &mut Analysis) {
    let own: Vec<&CallSite> = calls.iter().filter(|c| own_call(f, c.callee)).collect();
    let param = f.params.iter().enumerate().find(|(i, p)| f.local(**p).ty == Type::Int && own.iter().all(|c| decreases(c.args.get(*i), **p)));
    let problem = if let Some(c) = own.iter().find(|c| !c.guarded) {
        Some((c.span, format!("the recursive call of `{}` always runs; put it under an `if` or a rule with a condition so a base case can stop it", f.name)))
    } else if param.is_none() {
        own.first().map(|c| (c.span, format!("every recursive call of `{}` must pass one `Int` parameter minus a positive constant, like `year - 1`", f.name)))
    } else {
        None
    };
    match (problem, param) {
        (Some((span, message)), _) => {
            let mut d = Diagnostic::error("cycle", message, span);
            d.labels[0].1 = "recursive call".into();
            out.add(Finding { kind: "cycle", func: f.qualified.clone(), subject: "recursion".into(), span, status: Status::Failed { witness: String::new() }, diagnostic: None, via: None }, Some(d));
        }
        (None, Some((_, p))) => {
            let subject = format!("recursion on `{}`", f.local(*p).name);
            out.add(Finding { kind: "cycle", func: f.qualified.clone(), subject, span: f.span, status: Status::Proved, diagnostic: None, via: None }, None);
        }
        (None, None) => {}
    }
}

/// Strongly connected components (Tarjan), each sorted, in discovery order.
fn tarjan(edges: &[Vec<usize>]) -> Vec<Vec<usize>> {
    struct State<'e> {
        edges: &'e [Vec<usize>],
        index: Vec<Option<usize>>,
        low: Vec<usize>,
        on_stack: Vec<bool>,
        stack: Vec<usize>,
        next: usize,
        out: Vec<Vec<usize>>,
    }
    fn visit(s: &mut State, v: usize) {
        s.index[v] = Some(s.next);
        s.low[v] = s.next;
        s.next += 1;
        s.stack.push(v);
        s.on_stack[v] = true;
        for i in 0..s.edges[v].len() {
            let w = s.edges[v][i];
            match s.index[w] {
                None => {
                    visit(s, w);
                    s.low[v] = s.low[v].min(s.low[w]);
                }
                Some(iw) if s.on_stack[w] => s.low[v] = s.low[v].min(iw),
                Some(_) => {}
            }
        }
        if Some(s.low[v]) == s.index[v] {
            let mut scc = Vec::new();
            while let Some(w) = s.stack.pop() {
                s.on_stack[w] = false;
                scc.push(w);
                if w == v {
                    break;
                }
            }
            scc.sort();
            s.out.push(scc);
        }
    }
    let n = edges.len();
    let mut s = State { edges, index: vec![None; n], low: vec![0; n], on_stack: vec![false; n], stack: vec![], next: 0, out: vec![] };
    for v in 0..n {
        if s.index[v].is_none() {
            visit(&mut s, v);
        }
    }
    s.out.sort_by_key(|scc| scc[0]);
    s.out
}

// ---------------------------------------------------------------------------------------------
// State-machine invariants (induction and bounded traces)
// ---------------------------------------------------------------------------------------------

fn analyze_invariant(
    program: &Program,
    f: &Func,
    cost_index: usize,
    options: &Options,
    cfg: &smt::Config,
    solver: &Solver<'_>,
    out: &mut Analysis,
) {
    let Some(spec) = &f.invariant else { return };
    if let Some(d) = spec.depth {
        let max_d = options.depth.unwrap_or(d);
        check_bounded_invariant(program, f, cost_index, max_d, cfg, solver, out);
    } else {
        check_inductive_invariant(program, f, cost_index, cfg, options, solver, out);
    }
}

fn solve_invariant_sym(program: &Program, f: &Func, cost_index: usize, sym: SymFunc, label: &str, solver: &Solver<'_>, out: &mut Analysis, reported: &mut Vec<(Option<FuncId>, &'static str)>) -> (Unit, Outcome) {
    let owner = Owner { name: f.name.clone(), qualified: f.qualified.clone(), span: f.span, is_check: true, func: Some(f.id) };
    let accepted = accepted_sites(program, Some(f.id), &sym);
    let prop_guards: Vec<TermId> = sym.sites.iter().filter(|s| s.report && s.kind == ErrorKind::Assert).map(|s| s.guard).collect();
    let err_guards: Vec<TermId> = sym.sites.iter().zip(&accepted).filter(|(s, a)| !(s.report && s.kind == ErrorKind::Assert) && !**a).map(|(s, _)| s.guard).collect();
    let approx = sym.approx.len();
    let mut queries = vec![
        Query { unit: 0, goals: prop_guards, label: format!("{label}-assert"), approximations: approx, witness: true, after: None },
        Query { unit: 0, goals: err_guards, label: format!("{label}-errors"), approximations: approx, witness: true, after: None },
    ];
    // An invariant has no error questions of its own: its accepted errors are reported here too.
    let groups = accepted_groups(&sym, &accepted, true);
    for (i, (sites, guards)) in groups.iter().enumerate() {
        let label = format!("{label}-x{i}-{}", sym.sites[sites[0]].kind.code());
        queries.push(Query { unit: 0, goals: guards.clone(), label, approximations: approx, witness: true, after: None });
    }
    let leaves = sym.terms.leaves();
    let mut units = vec![Unit { cost_index, owner, sym, leaves, questions: vec![] }];
    let outcomes = solve(&mut units, &queries, solver);
    let outcome = match (&outcomes[0], &outcomes[1]) {
        (Outcome::Sat(m), _) | (_, Outcome::Sat(m)) => Outcome::Sat(m.clone()),
        (Outcome::Unknown(r), _) | (_, Outcome::Unknown(r)) => Outcome::Unknown(r.clone()),
        (Outcome::Unsat, Outcome::Unsat) => Outcome::Unsat,
    };
    let unit = units.pop().unwrap();
    // Every trace length and the inductive step ask again: report each accepted error once.
    for ((sites, _), outcome) in groups.iter().zip(&outcomes[2..]) {
        let first = &unit.sym.sites[sites[0]];
        let key = (first.owner, first.kind.code());
        if matches!(outcome, Outcome::Unsat) || reported.contains(&key) {
            continue;
        }
        reported.push(key);
        report_accepted(program, &unit.owner, &unit.sym, sites, outcome, out);
    }
    (unit, outcome)
}

fn check_bounded_invariant(
    program: &Program,
    f: &Func,
    cost_index: usize,
    max_d: u32,
    cfg: &smt::Config,
    solver: &Solver<'_>,
    out: &mut Analysis,
) {
    let mut reported = Vec::new();
    let subject = format!("bounded (depth {max_d})");
    let mut first_unknown: Option<String> = None;
    for d in 0..=max_d {
        let sym = smt::compile_invariant_bmc(program, f.id, d, cfg);
        let (unit, outcome) = solve_invariant_sym(program, f, cost_index, sym, &format!("bmc-d{d}"), solver, out, &mut reported);
        match outcome {
            Outcome::Sat(model) => {
                report_invariant_failure(program, f, &unit.sym, model, subject, Some(d), None, out);
                return;
            }
            Outcome::Unknown(reason) => {
                if first_unknown.is_none() {
                    first_unknown = Some(reason);
                }
            }
            Outcome::Unsat => {}
        }
    }
    match first_unknown {
        Some(reason) => push_invariant_unknown(f, subject, reason, out),
        None => out.add(Finding { kind: "state-invariant", func: f.qualified.clone(), subject, span: f.span, status: Status::Proved, diagnostic: None, via: None }, None),
    }
}

fn check_inductive_invariant(
    program: &Program,
    f: &Func,
    cost_index: usize,
    cfg: &smt::Config,
    options: &Options,
    solver: &Solver<'_>,
    out: &mut Analysis,
) {
    let mut reported = Vec::new();
    let subject = "induction".to_string();
    // 1. Base case: `init` satisfies the invariant.
    let base_sym = smt::compile_invariant_bmc(program, f.id, 0, cfg);
    let (base_unit, base_outcome) = solve_invariant_sym(program, f, cost_index, base_sym, "ind-base", solver, out, &mut reported);
    let base_unknown = match base_outcome {
        Outcome::Sat(model) => {
            report_invariant_failure(program, f, &base_unit.sym, model, subject, Some(0), None, out);
            return;
        }
        Outcome::Unknown(r) => Some(r),
        Outcome::Unsat => None,
    };

    // 2. Inductive step: `Inv(c, s) => Inv(c, step(c, s, ev))`.
    let step_sym = smt::compile_invariant_step(program, f.id, cfg);
    let (step_unit, step_outcome) = solve_invariant_sym(program, f, cost_index, step_sym, "ind-step", solver, out, &mut reported);
    match step_outcome {
        Outcome::Unsat => match base_unknown {
            Some(reason) => push_invariant_unknown(f, subject, reason, out),
            None => out.add(Finding { kind: "state-invariant", func: f.qualified.clone(), subject, span: f.span, status: Status::Proved, diagnostic: None, via: None }, None),
        },
        Outcome::Unknown(reason) => push_invariant_unknown(f, subject, reason, out),
        Outcome::Sat(ind_model) => {
            // If `--depth k` was passed, check bounded traces to tell a real bug from a weak invariant.
            if let Some(max_d) = options.depth
                && max_d > 0
            {
                let mut bmc_unknown = base_unknown;
                for d in 1..=max_d {
                    let sym = smt::compile_invariant_bmc(program, f.id, d, cfg);
                    let (unit, outcome) = solve_invariant_sym(program, f, cost_index, sym, &format!("bmc-d{d}"), solver, out, &mut reported);
                    match outcome {
                        Outcome::Sat(bmc_model) => {
                            report_invariant_failure(program, f, &unit.sym, bmc_model, subject, Some(d), None, out);
                            return;
                        }
                        Outcome::Unknown(reason) => {
                            if bmc_unknown.is_none() {
                                bmc_unknown = Some(reason);
                            }
                        }
                        Outcome::Unsat => {}
                    }
                }
                let steps = if max_d == 1 { "step" } else { "steps" };
                let hint = match bmc_unknown {
                    None => format!(
                        "the invariant is not inductive (no counterexample trace within {max_d} {steps} from init); this state may be unreachable — strengthen the invariant"
                    ),
                    Some(reason) => format!(
                        "the invariant is not inductive (bounded search within {max_d} {steps} from init was inconclusive: {reason}); strengthen the invariant or check with a higher limit"
                    ),
                };
                report_invariant_failure(program, f, &step_unit.sym, ind_model, subject, None, Some(hint), out);
            } else {
                let hint = "the invariant is not inductive; this state may be unreachable — strengthen the invariant or check bounded traces with `--depth k` or `depth=k`".to_string();
                report_invariant_failure(program, f, &step_unit.sym, ind_model, subject, None, Some(hint), out);
            }
        }
    }
}

fn push_invariant_unknown(f: &Func, subject: String, reason: String, out: &mut Analysis) {
    let mut d = Diagnostic::error("unknown", format!("could not decide invariant `{}`", f.name), f.span).with_note(reason.clone());
    d.labels[0].1 = "not verified".into();
    out.add(Finding { kind: "state-invariant", func: f.qualified.clone(), subject, span: f.span, status: Status::Unknown { reason }, diagnostic: None, via: None }, Some(d));
}

fn report_invariant_failure(
    program: &Program,
    f: &Func,
    sym: &SymFunc,
    mut model: Model,
    subject: String,
    trace_depth: Option<u32>,
    hint: Option<String>,
    out: &mut Analysis,
) {
    let witness = sym.render_trace_witness(program, &mut model).unwrap_or_else(|| sym.witness(program, &mut model));
    let site = sym.sites.iter().find(|s| model.bool(&sym.terms, s.guard) == Some(true));
    let msg = site.and_then(|s| site_message(sym, s, &mut model));
    let explain = site.map(|s| sym.explain_site(program, s, &mut model)).unwrap_or_default();
    let at = site.filter(|s| s.report && s.kind == ErrorKind::Assert).map_or(f.span, |s| s.span);
    let title = match trace_depth {
        Some(0) => format!("invariant `{}` fails at init", f.name),
        Some(1) => format!("invariant `{}` fails after 1 step", f.name),
        Some(d) => format!("invariant `{}` fails after {d} steps", f.name),
        None => format!("invariant `{}` is not preserved by a step", f.name),
    };
    let mut d = Diagnostic::error("invariant-failed", title, at);
    if let Some(m) = msg {
        d = d.with_note(format!("message: {m}"));
    }
    for note in explain {
        d = d.with_note(note);
    }
    if trace_depth.is_some() {
        d = d.with_note(format!("trace:\n{witness}"));
    } else {
        d = d.with_note(witness_note(&witness));
    }
    if let Some(h) = hint {
        d = d.with_note(h);
    }
    if let Some(s) = site {
        let span = match (s.precondition, s.invariant) {
            (Some((_, assume)), _) | (None, Some((_, assume))) => assume,
            (None, None) => s.span,
        };
        if at == span {
            d.labels[0].1 = "this assert fails".into();
        } else {
            d = d.with_label(span, format!("{} fails here", s.kind.code()));
        }
    }
    out.add(Finding { kind: "state-invariant", func: f.qualified.clone(), subject, span: at, status: Status::Failed { witness }, diagnostic: None, via: None }, Some(d));
}

#[cfg(test)]
mod tests {
    use super::sha256_hex;

    #[test]
    fn sha256_matches_fips_vectors() {
        assert_eq!(sha256_hex(&[]), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(&[b"abc"]), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        // Multi-block NIST vector split across arbitrary part boundaries.
        let msg = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        let expected = "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1";
        assert_eq!(sha256_hex(&[msg]), expected);
        assert_eq!(sha256_hex(&[&msg[..13], &msg[13..40], &msg[40..]]), expected);
    }
}
