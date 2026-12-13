//! `stone` CLI.
//!
//!   stone run <file.stone> <function> [--input facts.json] [--root dir] [--trace] [--at YYYY-MM-DD]
//!   stone check <file.stone>... [--root dir] [--timeout ms] [--rlimit n] [--dump-smt dir] [--at YYYY-MM-DD]
//!   stone test [file.stone...] [--root dir] [--filter text]

use stone::{analysis, eval, value};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
usage:
  stone run <file.stone> <function> [--input facts.json] [--root dir] [--trace] [--at YYYY-MM-DD]
  stone check <file.stone>... [--root dir] [--timeout ms] [--rlimit n] [--dump-smt dir] [--at YYYY-MM-DD]
  stone test [file.stone...] [--root dir] [--filter text]

--root     directory that module paths start from (default: current directory)
--input    JSON object mapping each parameter name to its value
--trace    print the rules that applied, in order
--timeout  wall-clock limit per solver query in milliseconds (0 disables it)
--rlimit   Z3 work limit per solver query (0 disables it)
--dump-smt write the SMT-LIB queries to this directory
--at       date of application: `today()` and the versions in force (run: default today;
           check: default any day from 1900-01-01 to 2199-12-31)
--filter   run only tests whose name contains this text
";

struct Args {
    positional: Vec<String>,
    input: Option<PathBuf>,
    root: Option<PathBuf>,
    timeout_ms: Option<u32>,
    rlimit: Option<u32>,
    dump_smt: Option<PathBuf>,
    trace: bool,
    /// `--at`: days since 1970.
    at: Option<i64>,
    filter: Option<String>,
}

fn parse_args(raw: &[String]) -> Result<Args, String> {
    let mut args = Args { positional: vec![], input: None, root: None, timeout_ms: None, rlimit: None, dump_smt: None, trace: false, at: None, filter: None };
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
            "--dump-smt" => args.dump_smt = Some(value("--dump-smt")?.into()),
            "--trace" => args.trace = true,
            "--at" => {
                let v = value("--at")?;
                let day = value::parse_date(&v).ok_or(format!("--at: not a date like 2026-12-08: {v}"))?;
                if !value::is_fact_date(day) {
                    return Err(format!("--at: {v} is outside the date range {}", value::FACT_DATE_RANGE));
                }
                args.at = Some(day);
            }
            "--filter" => args.filter = Some(value("--filter")?),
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
        return match stone::smt::solver_stdio(rlimit) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                ExitCode::from(1)
            }
        };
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
    match command.as_str() {
        "run" => run(&args),
        "check" => check(&args),
        "test" => test(&args),
        _ => {
            eprintln!("error: unknown command {command}");
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn root_of(args: &Args) -> PathBuf {
    args.root.clone().unwrap_or_else(|| PathBuf::from("."))
}

/// Paths given on the command line are relative to the current directory; the loader wants them under root.
fn entry_paths(args: &Args, files: &[String]) -> Vec<PathBuf> {
    let root = absolutize(&root_of(args));
    files
        .iter()
        .map(|f| {
            let p = absolutize(Path::new(f));
            p.strip_prefix(&root).map(Path::to_path_buf).unwrap_or(p)
        })
        .collect()
}

fn absolutize(p: &Path) -> PathBuf {
    if p.is_absolute() { p.to_path_buf() } else { std::env::current_dir().unwrap_or_default().join(p) }
}

fn run(args: &Args) -> ExitCode {
    let [file, function] = args.positional.as_slice() else {
        eprint!("{USAGE}");
        return ExitCode::from(2);
    };
    let entries = entry_paths(args, std::slice::from_ref(file));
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

fn check(args: &Args) -> ExitCode {
    if args.positional.is_empty() {
        eprint!("{USAGE}");
        return ExitCode::from(2);
    }
    let entries = entry_paths(args, &args.positional);
    let compiled = stone::compile_files(&root_of(args), &entries);
    if compiled.has_errors() {
        eprint!("{}", compiled.sources.render(&compiled.diagnostics));
        return ExitCode::from(1);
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
    let result = analysis::analyze_files(&compiled.program, &options, |file| {
        entries.iter().any(|entry| entry == Path::new(&compiled.sources.get(file).path))
    });
    let findings = result.findings;
    let mut diags = compiled.diagnostics;
    diags.extend(result.diagnostics);
    print!("{}", compiled.sources.render(&diags));
    for check in findings.iter().filter(|f| f.kind == "check" && f.status == analysis::Status::Proved) {
        println!("proved: {}", check.func.rsplit('.').next().unwrap_or(&check.func));
    }
    let explores: Vec<_> = findings.iter().filter(|f| f.kind == "explore").cloned().collect();
    print!("{}", analysis::render_findings(&explores));
    let count = |f: fn(&analysis::Status) -> bool| findings.iter().filter(|x| f(&x.status)).count();
    let proved = count(|s| matches!(s, analysis::Status::Proved));
    let failed = count(|s| matches!(s, analysis::Status::Failed { .. }));
    let unknown = count(|s| matches!(s, analysis::Status::Unknown { .. }));
    let explored = count(|s| matches!(s, analysis::Status::Explored(_)));
    let summary = if explored > 0 { format!(", {explored} explored") } else { String::new() };
    println!("{} queries: {proved} proved, {failed} failed, {unknown} unknown{summary}", findings.len());
    if diags.iter().any(|d| d.is_error()) { ExitCode::from(1) } else { ExitCode::SUCCESS }
}

fn test(args: &Args) -> ExitCode {
    let root = root_of(args);
    let entries = if args.positional.is_empty() { stone::law_files(&root) } else { entry_paths(args, &args.positional) };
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
