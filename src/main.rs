//! `stone` CLI.
//!
//!   stone run <file.stone> <function> [--input facts.json] [--root dir] [--trace] [--at YYYY-MM-DD]
//!   stone check <file.stone|dir>... [--root dir] [--timeout ms] [--rlimit n] [--dump-smt dir] [--at YYYY-MM-DD]
//!               [--shard i/n] [--timings file] [--json file] [--cache dir] [--no-cache]
//!   stone check --merge <result.json>... [--json file]
//!   stone test [file.stone...] [--root dir] [--filter text]
//!   stone --version

use stone::{analysis, eval, value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
usage:
  stone run <file.stone> <function> [--input facts.json] [--root dir] [--trace] [--at YYYY-MM-DD]
  stone run <file.stone> [step] --replay [--init init] [--input facts.json] [--root dir] [--trace] [--at YYYY-MM-DD]
  stone check <file.stone|dir>... [--root dir] [--timeout ms] [--rlimit n] [--depth k] [--dump-smt dir] [--at YYYY-MM-DD]
              [--shard i/n] [--timings file] [--json file] [--cache dir] [--no-cache]
  stone check --merge <result.json>... [--json file]
  stone test [file.stone...] [--root dir] [--filter text]
  (run, check and test take --profile)
  stone std [module|keyword]      List, search or read standard library modules
  stone --version                 Print the Stone and Z3 versions

--root     directory that module paths start from (default: current directory)
--input    JSON object mapping each parameter name to its value
--replay   replay a list of `events` from `--init` through `step`
--init     initial-state function for `--replay` (default: `init`)
--trace    print the rules that applied, in order (and each step with `--replay`)
--depth    bounded trace depth for `@invariant` checks (0..=32)
--timeout  wall-clock limit per solver query in milliseconds (0 disables it)
--rlimit   Z3 work limit per solver query (0 disables it)
--dump-smt write the SMT-LIB queries to this directory
--at       date of application: `today()` and the versions in force (run: default today;
           check: default any day from 1900-01-01 to 2199-12-31)
--shard    solve only shard i of n (0-based): whole functions and checks, split by a hash of
           their name, or balanced by --timings
--timings  a --json result of an earlier run: balance --shard by its work per function
--json     write the solver answers, findings and work per function to this file
--merge    print the report of the --json files of all shards, as one unsharded run would
--cache    directory of cached solver answers (default: $XDG_CACHE_HOME/stone or ~/.cache/stone)
--no-cache always ask the solver
--filter   run only tests whose name contains this text
--profile  record phases, files, functions and solver queries as spans in the local Strada
           project local-stone (start it with `strada dev`); prints the trace to open
";

struct Args {
    positional: Vec<String>,
    input: Option<PathBuf>,
    root: Option<PathBuf>,
    timeout_ms: Option<u32>,
    rlimit: Option<u32>,
    depth: Option<u32>,
    dump_smt: Option<PathBuf>,
    trace: bool,
    replay: bool,
    init: Option<String>,
    /// `--at`: days since 1970.
    at: Option<i64>,
    filter: Option<String>,
    /// `--shard i/n`.
    shard: Option<(u32, u32)>,
    timings: Option<PathBuf>,
    json: Option<PathBuf>,
    merge: bool,
    cache: Option<PathBuf>,
    no_cache: bool,
    profile: bool,
}

fn parse_args(raw: &[String]) -> Result<Args, String> {
    let mut args = Args {
        positional: vec![],
        input: None,
        root: None,
        timeout_ms: None,
        rlimit: None,
        depth: None,
        dump_smt: None,
        trace: false,
        replay: false,
        init: None,
        at: None,
        filter: None,
        shard: None,
        timings: None,
        json: None,
        merge: false,
        cache: None,
        no_cache: false,
        profile: false,
    };
    let mut it = raw.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().cloned().ok_or(format!("{name} needs a value"));
        match a.as_str() {
            "--input" => args.input = Some(value("--input")?.into()),
            "--root" => args.root = Some(value("--root")?.into()),
            "--timeout" => {
                let v = value("--timeout")?;
                args.timeout_ms = Some(v.parse().map_err(|_| format!("--timeout: not a number: {v}"))?);
            }
            "--rlimit" => {
                let v = value("--rlimit")?;
                args.rlimit = Some(v.parse().map_err(|_| format!("--rlimit: not a number: {v}"))?);
            }
            "--depth" => {
                let v = value("--depth")?;
                let d: u32 = v.parse().map_err(|_| format!("--depth: not a number: {v}"))?;
                if d > stone::typeck::MAX_BMC_DEPTH {
                    return Err(format!("--depth: {d} exceeds maximum depth {}", stone::typeck::MAX_BMC_DEPTH));
                }
                args.depth = Some(d);
            }
            "--dump-smt" => args.dump_smt = Some(value("--dump-smt")?.into()),
            "--trace" => args.trace = true,
            "--replay" => args.replay = true,
            "--init" => args.init = Some(value("--init")?),
            "--at" => {
                let v = value("--at")?;
                let day = value::parse_date(&v).ok_or(format!("--at: not a date like 2026-12-08: {v}"))?;
                if !value::is_fact_date(day) {
                    return Err(format!("--at: {v} is outside the date range {}", value::FACT_DATE_RANGE));
                }
                args.at = Some(day);
            }
            "--filter" => args.filter = Some(value("--filter")?),
            "--shard" => {
                let v = value("--shard")?;
                let shard = v.split_once('/').and_then(|(i, n)| Some((i.parse().ok()?, n.parse().ok()?)));
                args.shard = Some(shard.filter(|(i, n)| i < n).ok_or(format!("--shard: not i/n with 0 <= i < n: {v}"))?);
            }
            "--timings" => args.timings = Some(value("--timings")?.into()),
            "--json" => args.json = Some(value("--json")?.into()),
            "--merge" => args.merge = true,
            "--cache" => args.cache = Some(value("--cache")?.into()),
            "--no-cache" => args.no_cache = true,
            "--profile" => args.profile = true,
            "-h" | "--help" => return Err(String::new()),
            s if s.starts_with("--") => return Err(format!("unknown option {s}")),
            _ => args.positional.push(a.clone()),
        }
    }
    Ok(args)
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let Some((command, rest)) = raw.split_first() else {
        eprint!("{USAGE}");
        return ExitCode::from(2);
    };
    if command == "__solve" {
        let [rlimit] = rest else { return ExitCode::from(2) };
        let Ok(rlimit) = rlimit.parse() else { return ExitCode::from(2) };
        let _profile = std::env::var_os(stone::profile::CHILD_ENV).map(|_| stone::profile::init());
        let solved = tracing::info_span!("solver.worker", rlimit).in_scope(|| stone::smt::solver_stdio(rlimit));
        return match solved {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                ExitCode::from(1)
            }
        };
    }
    if command == "std" {
        return stdlib(rest);
    }
    if matches!(command.as_str(), "--version" | "-V" | "version") {
        println!("stone {} (z3 {})", env!("CARGO_PKG_VERSION"), stone::smt::z3_version());
        return ExitCode::SUCCESS;
    }
    if matches!(command.as_str(), "--help" | "-h" | "help") {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let args = match parse_args(rest) {
        Ok(a) => a,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("error: {e}");
            }
            eprint!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let profile = args.profile.then(stone::profile::init);
    let (code, trace_id) = tracing::info_span!("stone", command = %command, files = args.positional.len()).in_scope(|| {
        let trace_id = stone::otlp_json::current_trace_id();
        let code = match command.as_str() {
            "run" => run(&args),
            "check" => check(&args),
            "test" => test(&args),
            _ => {
                eprintln!("error: unknown command {command}");
                eprint!("{USAGE}");
                ExitCode::from(2)
            }
        };
        (code, trace_id)
    });
    // Flush before printing, so the trace is queryable when the hint appears.
    drop(profile);
    if let Some(id) = trace_id {
        eprintln!("profile: strada traces view {id} -p {}", stone::profile::PROJECT_ID);
    }
    code
}

fn stdlib(args: &[String]) -> ExitCode {
    let query = match args {
        [] => "",
        [arg] if arg == "--help" || arg == "-h" => {
            println!("stone std [module|keyword]      List, search or read standard library modules");
            return ExitCode::SUCCESS;
        }
        [arg] => arg,
        _ => {
            eprint!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    if let Some(text) = stone::loader::stdlib_source(query) {
        print!("{text}");
        return ExitCode::SUCCESS;
    }
    let keyword = query.to_lowercase();
    let mut found = false;
    for &(path, text) in stone::loader::STDLIB {
        let title = text.lines().next().unwrap_or_default().trim_matches('"');
        if path.contains(&keyword) || title.to_lowercase().contains(&keyword) {
            println!("{path}  {title}");
            found = true;
        }
    }
    if !found {
        eprintln!("error: no standard library match for `{query}`; {}", stone::loader::stdlib_hint(query));
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

fn root_of(args: &Args) -> PathBuf {
    args.root.clone().unwrap_or_else(|| PathBuf::from("."))
}

/// Paths given on the command line are relative to the current directory; the loader wants them under root.
fn entry_paths(root: &Path, files: &[String]) -> Vec<PathBuf> {
    let root = absolutize(root);
    files
        .iter()
        .map(|f| {
            let p = absolutize(Path::new(f));
            p.strip_prefix(&root).map(Path::to_path_buf).unwrap_or(p)
        })
        .collect()
}

/// `stone check` arguments: a directory stands for every `.stone` file in it.
fn check_files(files: &[String]) -> Vec<String> {
    files
        .iter()
        .flat_map(|f| {
            let dir = Path::new(f);
            if dir.is_dir() { stone::law_files(dir).into_iter().map(|file| dir.join(file).display().to_string()).collect() } else { vec![f.clone()] }
        })
        .collect()
}

fn absolutize(p: &Path) -> PathBuf {
    if p.is_absolute() { p.to_path_buf() } else { std::env::current_dir().unwrap_or_default().join(p) }
}

fn run(args: &Args) -> ExitCode {
    if args.replay {
        return run_replay(args);
    }
    let [file, function] = args.positional.as_slice() else {
        eprint!("{USAGE}");
        return ExitCode::from(2);
    };
    let entries = entry_paths(&root_of(args), std::slice::from_ref(file));
    let compiled = stone::compile_files(&root_of(args), &entries);
    if compiled.has_errors() {
        eprint!("{}", compiled.sources.render(&compiled.diagnostics));
        return ExitCode::from(1);
    }
    let program = &compiled.program;
    // Prefer the function of the named file: two laws may use the same name.
    let module = stone::loader::module_path(&root_of(args), &entries[0]);
    let Some(fid) = program.find_func(&format!("{module}.{function}")).or_else(|| program.find_func(function)) else {
        eprintln!("error: no function named {function}");
        return ExitCode::from(1);
    };
    let func = program.func(fid);
    let facts: serde_json::Value = match &args.input {
        None => serde_json::json!({}),
        Some(path) => match std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string())) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("error: cannot read {}: {e}", path.display());
                return ExitCode::from(1);
            }
        },
    };
    let Some(facts) = facts.as_object() else {
        eprintln!("error: the input must be a JSON object mapping parameter names to values");
        return ExitCode::from(1);
    };
    let names: Vec<&str> = func.params.iter().map(|&p| func.local(p).name.as_str()).collect();
    if let Some(extra) = facts.keys().find(|k| !names.contains(&k.as_str())) {
        eprintln!("error: the input has `{extra}`, but `{function}` has no such parameter (parameters: {})", names.join(", "));
        return ExitCode::from(1);
    }
    let mut values = Vec::new();
    for &param in &func.params {
        let local = func.local(param);
        let null = serde_json::Value::Null;
        let json = match facts.get(&local.name) {
            Some(json) => json,
            None if matches!(local.ty, stone::ir::Type::Optional(_)) => &null,
            None => {
                eprintln!("error: the input has no value for parameter `{}`", local.name);
                return ExitCode::from(1);
            }
        };
        match value::from_json(program, &local.ty, json) {
            Ok(v) => values.push(v),
            Err(e) => {
                eprintln!("error: {}: {e}", local.name);
                return ExitCode::from(1);
            }
        }
    }
    let today = args.at.unwrap_or_else(value::system_today);
    match eval::call_at(program, fid, values, today) {
        Ok((result, trace)) => {
            if args.trace {
                eprint!("{}", eval::render_trace(program, &trace));
            }
            println!("{}", serde_json::to_string_pretty(&value::to_json(program, &func.ret, &result)).unwrap_or_default());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprint!("{}", compiled.sources.render(std::slice::from_ref(e.diagnostic())));
            ExitCode::from(1)
        }
    }
}

fn run_replay(args: &Args) -> ExitCode {
    let (file, step_name) = match args.positional.as_slice() {
        [file] => (file.as_str(), "step"),
        [file, step] => (file.as_str(), step.as_str()),
        _ => {
            eprint!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let init_name = args.init.as_deref().unwrap_or("init");
    let entries = entry_paths(&root_of(args), &[file.to_string()]);
    let compiled = stone::compile_files(&root_of(args), &entries);
    if compiled.has_errors() {
        eprint!("{}", compiled.sources.render(&compiled.diagnostics));
        return ExitCode::from(1);
    }
    let program = &compiled.program;
    let module = stone::loader::module_path(&root_of(args), &entries[0]);
    let find = |name: &str| program.find_func(&format!("{module}.{name}")).or_else(|| program.find_func(name));
    let Some(init_id) = find(init_name) else {
        eprintln!("error: no init function named {init_name}");
        return ExitCode::from(1);
    };
    let Some(step_id) = find(step_name) else {
        eprintln!("error: no step function named {step_name}");
        return ExitCode::from(1);
    };
    let (init_fn, step_fn) = (program.func(init_id), program.func(step_id));
    let m = init_fn.params.len();
    let init_tys: Vec<_> = init_fn.params.iter().map(|&p| &init_fn.local(p).ty).collect();
    let step_tys: Vec<_> = step_fn.params.iter().map(|&p| &step_fn.local(p).ty).collect();
    if step_tys.len() != m + 2 || step_tys[..m] != init_tys[..] || *step_tys[m] != init_fn.ret || step_fn.ret != init_fn.ret {
        eprintln!("error: `{step_name}` does not match `{init_name}` as a state-machine transition");
        return ExitCode::from(1);
    }
    let raw_json: serde_json::Value = match &args.input {
        None => serde_json::json!({ "events": [] }),
        Some(path) => match std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string())) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("error: cannot read {}: {e}", path.display());
                return ExitCode::from(1);
            }
        },
    };
    let event_ty = step_tys[m + 1].clone();
    let mut ctx_values = Vec::with_capacity(m);
    let events_json = if m == 0 && raw_json.is_array() {
        raw_json
    } else {
        let Some(facts) = raw_json.as_object() else {
            eprintln!("error: replay input must be a JSON object with context parameters and `events`");
            return ExitCode::from(1);
        };
        let mut names: Vec<&str> = init_fn.params.iter().map(|&p| init_fn.local(p).name.as_str()).collect();
        names.push("events");
        if let Some(extra) = facts.keys().find(|k| !names.contains(&k.as_str())) {
            eprintln!("error: the input has `{extra}`, expected only: {}", names.join(", "));
            return ExitCode::from(1);
        }
        let null = serde_json::Value::Null;
        for &param in &init_fn.params {
            let local = init_fn.local(param);
            let json = match facts.get(&local.name) {
                Some(j) => j,
                None if matches!(local.ty, stone::ir::Type::Optional(_)) => &null,
                None => {
                    eprintln!("error: the input has no value for parameter `{}`", local.name);
                    return ExitCode::from(1);
                }
            };
            match value::from_json(program, &local.ty, json) {
                Ok(v) => ctx_values.push(v),
                Err(e) => {
                    eprintln!("error: {}: {e}", local.name);
                    return ExitCode::from(1);
                }
            }
        }
        facts.get("events").cloned().unwrap_or_else(|| serde_json::json!([]))
    };
    let events_ty = stone::ir::Type::List(Box::new(event_ty));
    let events = match value::from_json(program, &events_ty, &events_json) {
        Ok(value::Value::List(xs)) => xs,
        Ok(_) => unreachable!(),
        Err(e) => {
            eprintln!("error: events: {e}");
            return ExitCode::from(1);
        }
    };
    let today = args.at.unwrap_or_else(value::system_today);
    match eval::replay_at(program, init_id, step_id, ctx_values, events, today) {
        Ok((final_state, steps)) => {
            if args.trace {
                eprint!("{}", eval::render_replay_trace(program, init_id, step_id, &steps));
            }
            println!("{}", serde_json::to_string_pretty(&value::to_json(program, &init_fn.ret, &final_state)).unwrap_or_default());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprint!("{}", compiled.sources.render(std::slice::from_ref(e.diagnostic())));
            ExitCode::from(1)
        }
    }
}

/// Version of the `--json` result format.
const RESULT_FORMAT: u64 = 1;

/// What `stone check` was asked to check, as typed: `--json` keeps it so `--merge` compiles the
/// same program from the same directory.
struct Plan {
    root: String,
    files: Vec<String>,
}

fn check(args: &Args) -> ExitCode {
    if args.merge {
        return merge(args).unwrap_or_else(|e| {
            eprintln!("error: {e}");
            ExitCode::from(1)
        });
    }
    if args.positional.is_empty() {
        eprint!("{USAGE}");
        return ExitCode::from(2);
    }
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => {
            eprintln!("error: cannot locate Stone's solver worker: {e}");
            return ExitCode::from(1);
        }
    };
    let mut options = analysis::Options { solver_exe: Some(exe), ..analysis::Options::default() };
    if let Some(t) = args.timeout_ms {
        options.timeout_ms = t;
    }
    if let Some(n) = args.rlimit {
        options.rlimit = n;
    }
    if let Some(dir) = &args.dump_smt
        && let Err(e) = std::fs::create_dir_all(dir)
    {
        eprintln!("error: cannot create SMT dump directory `{}`: {e}", dir.display());
        return ExitCode::from(1);
    }
    options.dump_smt = args.dump_smt.clone();
    options.today = args.at;
    options.depth = args.depth;
    options.cache = if args.no_cache { None } else { args.cache.clone().or_else(analysis::default_cache_dir) };
    if let Some((index, count)) = args.shard {
        let costs = args.timings.as_deref().map(read_timings).unwrap_or_default();
        options.shard = Some(analysis::Shard { index, count, costs });
    }
    let plan = Plan { root: root_of(args).display().to_string(), files: args.positional.clone() };
    let (compiled, entries) = match plan.compile() {
        Ok(c) => c,
        Err(code) => return code,
    };
    check_plan(&plan, compiled, &entries, &options, args.json.as_deref())
}

impl Plan {
    fn compile(&self) -> Result<(stone::Compiled, Vec<PathBuf>), ExitCode> {
        let root = PathBuf::from(&self.root);
        let entries = entry_paths(&root, &check_files(&self.files));
        let compiled = stone::compile_files(&root, &entries);
        if compiled.has_errors() {
            eprint!("{}", compiled.sources.render(&compiled.diagnostics));
            return Err(ExitCode::from(1));
        }
        Ok((compiled, entries))
    }
}

/// Check a compiled plan, print the report, and write the `--json` result.
fn check_plan(plan: &Plan, compiled: stone::Compiled, entries: &[PathBuf], options: &analysis::Options, json: Option<&Path>) -> ExitCode {
    let result = analysis::analyze_files(&compiled.program, options, selected(&compiled, entries));
    if let Some(replay) = &options.replay {
        let missing = result.records.iter().filter(|r| !replay.contains_key(&r.key)).count();
        if missing > 0 {
            eprintln!("error: the shards have no answer for {missing} of {} queries: they ran on other sources, with another Stone build or with different --timings; run them again", result.records.len());
            return ExitCode::from(1);
        }
    }
    if let Some(shard) = &options.shard {
        let solved = result.units.iter().filter(|u| u.solved).count();
        eprintln!("shard {}/{}: {solved} of {} functions", shard.index, shard.count, result.units.len());
    }
    if let Some(path) = json {
        let mut out = result_header(plan, options);
        out["units"] = result.units.iter().filter(|u| u.solved).map(|u| serde_json::json!({ "id": u.id, "cost": u.cost })).collect();
        let mut findings: Vec<serde_json::Value> = result.findings.iter().map(|f| finding_json(&compiled.sources, f)).collect();
        for e in &result.expected {
            findings[e.finding]["expected"] = e.reason.as_str().into();
        }
        out["findings"] = findings.into();
        out["records"] = result.records.iter().map(analysis::Record::to_json).collect();
        let text = serde_json::to_string_pretty(&out).unwrap_or_default();
        let written = path.parent().filter(|p| !p.as_os_str().is_empty()).map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(path, text));
        if let Err(e) = written {
            eprintln!("error: cannot write `{}`: {e}", path.display());
            return ExitCode::from(1);
        }
    }
    let findings = result.findings;
    let mut diags = compiled.diagnostics;
    diags.extend(result.diagnostics);
    print!("{}", compiled.sources.render(&diags));
    print!("{}", render_expected(&compiled.sources, &findings, &result.expected));
    for check in findings.iter().filter(|f| matches!(f.kind, "check" | "state-invariant") && f.status == analysis::Status::Proved) {
        let short = check.func.rsplit('.').next().unwrap_or(&check.func);
        if check.kind == "state-invariant" && check.subject != "induction" {
            println!("proved: {short} ({})", check.subject);
        } else {
            println!("proved: {short}");
        }
    }
    let explores: Vec<_> = findings.iter().filter(|f| f.kind == "explore").cloned().collect();
    print!("{}", analysis::render_findings(&explores));
    let count = |f: fn(&analysis::Status) -> bool| findings.iter().filter(|x| f(&x.status)).count();
    let proved = count(|s| matches!(s, analysis::Status::Proved));
    let failed = count(|s| matches!(s, analysis::Status::Failed { .. }));
    let unknown = count(|s| matches!(s, analysis::Status::Unknown { .. }));
    let explored = count(|s| matches!(s, analysis::Status::Explored(_)));
    let summary = if explored > 0 { format!(", {explored} explored") } else { String::new() };
    let expected = result.expected.len();
    let unexpected = failed + unknown - expected;
    let unused = diags.iter().filter(|d| d.code == "unused-expect").count();
    let unused = if unused > 0 { format!(", {unused} unused @expect") } else { String::new() };
    println!("{} queries: {proved} proved, {failed} failed, {unknown} unknown{summary}; {expected} expected, {unexpected} unexpected{unused}", findings.len());
    if diags.iter().any(|d| d.is_error()) { ExitCode::from(1) } else { ExitCode::SUCCESS }
}

/// One line per accepted finding, `expected gap in `f` (file.stone:12): reason`, then its witness
/// (or the solver's reason for an unknown) indented below. Findings of one item with the same
/// kind and reason share a line and show the first witness.
fn render_expected(sources: &stone::diag::SourceMap, findings: &[analysis::Finding], expected: &[analysis::Expected]) -> String {
    // (item, reached by a property, kind, reason) -> first accepted finding, count and the properties.
    type Group<'a> = ((&'a str, bool, &'a str, &'a str), &'a analysis::Expected, usize, Vec<&'a str>);
    let mut groups: Vec<Group> = Vec::new();
    for e in expected {
        let f = &findings[e.finding];
        let key = (f.func.as_str(), f.via.is_some(), f.expect_kind(), e.reason.as_str());
        let via = f.via.as_deref().map(|p| p.rsplit('.').next().unwrap_or(p));
        match groups.iter_mut().find(|(k, ..)| *k == key) {
            Some(group) => {
                group.2 += 1;
                group.3.extend(via.filter(|p| !group.3.contains(p)));
            }
            None => groups.push((key, e, 1, via.into_iter().collect())),
        }
    }
    let mut out = String::new();
    for ((func, via, code, reason), first, count, properties) in groups {
        let f = &findings[first.finding];
        let (line, _) = sources.line_col(f.span.file, f.span.start);
        let path = &sources.get(f.span.file).path;
        let more = if count > 1 && !via { format!(", {count} findings") } else { String::new() };
        let item = if via {
            let properties: Vec<String> = properties.iter().map(|p| format!("`{p}`")).collect();
            format!("`{func}`, reached from {}", properties.join(", "))
        } else {
            format!("`{}`", func.rsplit('.').next().unwrap_or(func))
        };
        out.push_str(&format!("expected {code} in {item} ({path}:{line}{more}): {reason}\n"));
        match &f.status {
            analysis::Status::Failed { witness } if witness.contains('\n') => {
                out.push_str("  trace:\n");
                for l in witness.lines() {
                    out.push_str(&format!("  {l}\n"));
                }
            }
            analysis::Status::Failed { witness } if !witness.is_empty() => out.push_str(&format!("  witness: {witness}\n")),
            analysis::Status::Unknown { reason } => out.push_str(&format!("  unknown: {reason}\n")),
            _ => {}
        }
        if let Some(why) = &first.why {
            out.push_str(&format!("  why: {why}\n"));
        }
    }
    out
}

/// Definitions of the named files are checked; imports are only inlined.
fn selected<'a>(compiled: &'a stone::Compiled, entries: &'a [PathBuf]) -> impl Fn(stone::diag::FileId) -> bool + 'a {
    move |file| entries.iter().any(|entry| entry == Path::new(&compiled.sources.get(file).path))
}

/// Everything shards of one run must share.
fn result_header(plan: &Plan, o: &analysis::Options) -> serde_json::Value {
    let (index, count) = o.shard.as_ref().map_or((0, 1), |s| (s.index, s.count));
    serde_json::json!({
        "format": RESULT_FORMAT,
        "stone": env!("CARGO_PKG_VERSION"),
        "z3": stone::smt::z3_version(),
        "root": plan.root,
        "files": plan.files,
        "options": { "rlimit": o.rlimit, "timeout_ms": o.timeout_ms, "at": o.today.map(value::format_date), "depth": o.depth, "unroll": o.unroll, "list_items": o.list_items },
        "shard": { "index": index, "count": count },
    })
}

fn finding_json(sources: &stone::diag::SourceMap, f: &analysis::Finding) -> serde_json::Value {
    use analysis::{Extremum, Status};
    let (line, column) = sources.line_col(f.span.file, f.span.start);
    let mut v = serde_json::json!({
        "kind": f.kind, "func": f.func, "subject": f.subject,
        "file": sources.get(f.span.file).path, "line": line, "column": column,
    });
    if let Some(via) = &f.via {
        v["via"] = via.as_str().into();
    }
    let (status, detail) = match &f.status {
        Status::Proved => ("proved", None),
        Status::Failed { witness } => ("failed", Some(("witness", witness.clone()))),
        Status::Unknown { reason } => ("unknown", Some(("reason", reason.clone()))),
        Status::Explored(Extremum::Finite { value, witness }) => {
            v["witness"] = witness.as_str().into();
            ("explored", Some(("value", value.clone())))
        }
        Status::Explored(Extremum::Unbounded) => ("explored", Some(("value", "unbounded".into()))),
        Status::Explored(Extremum::NoReturn) => ("explored", Some(("value", "no inputs return a value".into()))),
    };
    v["status"] = status.into();
    if let Some((key, text)) = detail {
        v[key] = text.into();
    }
    v
}

/// Work per unit from a `--json` result; nothing when the file does not exist yet.
fn read_timings(path: &Path) -> HashMap<String, u64> {
    let json: serde_json::Value = std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let units = json["units"].as_array().into_iter().flatten();
    units.filter_map(|u| Some((u["id"].as_str()?.to_string(), u["cost"].as_u64()?))).collect()
}

/// `stone check --merge`: run the normal check with the answers the shards recorded instead of
/// z3, so the report is the unsharded one. The record keys make it safe: an answer is used only
/// for the same script, and the merge fails when a query has none. The checks before that only
/// give clearer errors.
fn merge(args: &Args) -> Result<ExitCode, String> {
    if args.positional.is_empty() {
        return Err("--merge needs the --json results of every shard".into());
    }
    let mut shards: Vec<(&str, serde_json::Value)> = Vec::new();
    for name in &args.positional {
        let text = std::fs::read_to_string(name).map_err(|e| format!("cannot read `{name}`: {e}"))?;
        shards.push((name, serde_json::from_str(&text).map_err(|e| format!("`{name}` is not a Stone result: {e}"))?));
    }
    let (first_name, first) = &shards[0];
    let here = serde_json::json!({ "format": RESULT_FORMAT, "stone": env!("CARGO_PKG_VERSION"), "z3": stone::smt::z3_version() });
    for (name, shard) in &shards {
        for key in ["format", "stone", "z3"] {
            if shard[key] != here[key] {
                return Err(format!("`{name}` was made by another Stone: {key} {} vs {} here", shard[key], here[key]));
            }
        }
        for key in ["root", "files", "options"] {
            if shard[key] != first[key] {
                return Err(format!("`{name}` and `{first_name}` come from different runs: {key} {} vs {}", shard[key], first[key]));
            }
        }
        if shard["shard"]["count"] != first["shard"]["count"] {
            return Err(format!("`{name}` is one of {} shards, `{first_name}` one of {}", shard["shard"]["count"], first["shard"]["count"]));
        }
    }
    let count = first["shard"]["count"].as_u64().unwrap_or(0);
    let mut by_index: Vec<Vec<&str>> = vec![vec![]; count as usize];
    for (name, shard) in &shards {
        let index = shard["shard"]["index"].as_u64().filter(|&i| i < count).ok_or(format!("`{name}` has no valid shard index"))?;
        by_index[index as usize].push(name);
    }
    if let Some((i, names)) = by_index.iter().enumerate().find(|(_, names)| names.len() > 1) {
        return Err(format!("shard {i}/{count} given more than once: {}", names.join(", ")));
    }
    let missing: Vec<String> = (0..count).filter(|&i| by_index[i as usize].is_empty()).map(|i| format!("{i}/{count}")).collect();
    if !missing.is_empty() {
        return Err(format!("missing shard {}", missing.join(", ")));
    }
    let o = &first["options"];
    let number = |key: &str| o[key].as_u64().and_then(|n| u32::try_from(n).ok()).ok_or(format!("`{first_name}`: bad option {key}"));
    let mut options = analysis::Options { rlimit: number("rlimit")?, timeout_ms: number("timeout_ms")?, unroll: number("unroll")?, list_items: number("list_items")?, ..analysis::Options::default() };
    options.today = match o["at"].as_str() {
        Some(at) => Some(value::parse_date(at).ok_or(format!("`{first_name}`: bad date {at}"))?),
        None => None,
    };
    options.depth = match &o["depth"] {
        serde_json::Value::Null => None,
        v => Some(v.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or(format!("`{first_name}`: bad option depth"))?),
    };
    let strings = |v: &serde_json::Value| v.as_str().map(str::to_string);
    let plan = Plan {
        root: strings(&first["root"]).ok_or(format!("`{first_name}` has no root"))?,
        files: first["files"].as_array().into_iter().flatten().filter_map(strings).collect(),
    };
    let (compiled, entries) = match plan.compile() {
        Ok(c) => c,
        Err(code) => {
            eprintln!("note: --merge compiles the sources again: run it in the directory the shards ran in");
            return Ok(code);
        }
    };
    let mut replay = HashMap::new();
    for (name, shard) in &shards {
        for record in shard["records"].as_array().into_iter().flatten() {
            let record = analysis::Record::from_json(record).ok_or(format!("`{name}` has a bad record"))?;
            // Shards can disagree only through the wall clock: keep the deterministic answer.
            let kept: Option<&analysis::Record> = replay.get(&record.key);
            if kept.is_none_or(|kept| !kept.deterministic()) {
                replay.insert(record.key.clone(), record);
            }
        }
    }
    options.replay = Some(replay);
    Ok(check_plan(&plan, compiled, &entries, &options, args.json.as_deref()))
}

fn test(args: &Args) -> ExitCode {
    let root = root_of(args);
    let entries = if args.positional.is_empty() { stone::law_files(&root) } else { entry_paths(&root, &args.positional) };
    if entries.is_empty() {
        println!("0 passed, 0 failed");
        return ExitCode::SUCCESS;
    }
    let compiled = stone::compile_files(&root, &entries);
    if compiled.has_errors() {
        eprint!("{}", compiled.sources.render(&compiled.diagnostics));
        return ExitCode::from(1);
    }
    let mut passed = 0usize;
    let mut failed = 0usize;
    for t in &compiled.program.tests {
        let selected = entries.iter().any(|entry| entry == Path::new(&compiled.sources.get(t.file).path));
        if !selected {
            continue;
        }
        if let Some(filter) = &args.filter
            && !t.name.contains(filter.as_str())
        {
            continue;
        }
        match eval::run_test(&compiled.program, t) {
            Ok(()) => {
                println!("PASS {} {:?}", t.module, t.name);
                passed += 1;
            }
            Err(e) => {
                println!("FAIL {} {:?}", t.module, t.name);
                print!("{}", compiled.sources.render(std::slice::from_ref(e.diagnostic())));
                failed += 1;
            }
        }
    }
    println!("{passed} passed, {failed} failed");
    if failed > 0 { ExitCode::from(1) } else { ExitCode::SUCCESS }
}
