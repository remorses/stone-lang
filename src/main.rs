//! `stone` CLI.
//!
//!   stone run <file.stone> <function> [--input facts.json] [--root dir] [--trace] [--at YYYY-MM-DD]
//!   stone check <file.stone>... [--root dir] [--z3 path] [--timeout ms] [--at YYYY-MM-DD]

use stone::{analysis, eval, value};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
usage:
  stone run <file.stone> <function> [--input facts.json] [--root dir] [--trace] [--at YYYY-MM-DD]
  stone check <file.stone>... [--root dir] [--z3 path] [--timeout ms] [--at YYYY-MM-DD]

--root     directory that module paths start from (default: current directory)
--input    JSON object mapping each parameter name to its value
--trace    print the rules that applied, in order
--at       date of application: `today()` and the versions in force (run: default today;
           check: default any day of 1900-2200)
";

struct Args {
    positional: Vec<String>,
    input: Option<PathBuf>,
    root: Option<PathBuf>,
    z3: Option<String>,
    timeout_ms: Option<u32>,
    trace: bool,
    /// `--at`: days since 1970.
    at: Option<i64>,
}

fn parse_args(raw: &[String]) -> Result<Args, String> {
    let mut args = Args { positional: vec![], input: None, root: None, z3: None, timeout_ms: None, trace: false, at: None };
    let mut it = raw.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().cloned().ok_or(format!("{name} needs a value"));
        match a.as_str() {
            "--input" => args.input = Some(value("--input")?.into()),
            "--root" => args.root = Some(value("--root")?.into()),
            "--z3" => args.z3 = Some(value("--z3")?),
            "--timeout" => {
                let v = value("--timeout")?;
                args.timeout_ms = Some(v.parse().map_err(|_| format!("--timeout: not a number: {v}"))?);
            }
            "--trace" => args.trace = true,
            "--at" => {
                let v = value("--at")?;
                args.at = Some(stone::value::parse_date(&v).ok_or(format!("--at: not a date like 2026-12-08: {v}"))?);
            }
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

/// Entries to load: the given files plus every other `.stone` file under the root.
fn load_set(args: &Args, files: &[String]) -> Vec<PathBuf> {
    let mut set = entry_paths(args, files);
    for p in stone::law_files(&root_of(args)) {
        if !set.contains(&p) {
            set.push(p);
        }
    }
    set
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
    let compiled = stone::compile_files(&root_of(args), &load_set(args, std::slice::from_ref(file)));
    if compiled.has_errors() {
        eprint!("{}", compiled.sources.render(&compiled.diagnostics));
        return ExitCode::from(1);
    }
    let program = &compiled.program;
    // Prefer the function of the named file: two laws may use the same name.
    let entry = entry_paths(args, std::slice::from_ref(file)).remove(0);
    let module = entry.with_extension("").to_string_lossy().replace(['/', '\\'], ".");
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
    let compiled = stone::compile_files(&root_of(args), &load_set(args, &args.positional));
    if compiled.has_errors() {
        eprint!("{}", compiled.sources.render(&compiled.diagnostics));
        return ExitCode::from(1);
    }
    let mut options = analysis::Options::default();
    if let Some(z3) = &args.z3 {
        options.z3 = z3.clone();
    }
    if let Some(t) = args.timeout_ms {
        options.timeout_ms = t;
    }
    options.today = args.at;
    let result = analysis::analyze(&compiled.program, &options);
    // Report only findings located in the files named on the command line.
    let wanted: Vec<String> = entry_paths(args, &args.positional).iter().map(|p| p.to_string_lossy().into_owned()).collect();
    let span_wanted = |span: &stone::diag::Span| {
        let path = &compiled.sources.get(span.file).path;
        wanted.iter().any(|w| path.ends_with(w.as_str()))
    };
    let in_wanted = |d: &stone::diag::Diagnostic| d.labels.first().is_none_or(|(span, _)| span_wanted(span));
    let findings: Vec<&analysis::Finding> = result.findings.iter().filter(|f| span_wanted(&f.span)).collect();
    let mut diags = compiled.diagnostics.clone();
    diags.extend(result.diagnostics.iter().filter(|d| in_wanted(d)).cloned());
    print!("{}", compiled.sources.render(&diags));
    let count = |f: fn(&analysis::Status) -> bool| findings.iter().filter(|x| f(&x.status)).count();
    let proved = count(|s| matches!(s, analysis::Status::Proved));
    let failed = count(|s| matches!(s, analysis::Status::Failed { .. }));
    let unknown = count(|s| matches!(s, analysis::Status::Unknown { .. }));
    println!("{} queries: {proved} proved, {failed} failed, {unknown} unknown", findings.len());
    if diags.iter().any(|d| d.is_error()) { ExitCode::from(1) } else { ExitCode::SUCCESS }
}
