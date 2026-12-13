//! Runs `stone check` on every file listed in `examples/checks.json` and compares the failed
//! findings `(kind, function)` and the proved `@check` functions with the expected ones.
//! Analyze only definitions from files listed in the manifest, with imports available to inline:
//! one analysis per `"at"` date of application (entries without it check every day).
//! Unknown results are not listed as failures or proofs.
//!
//! Solver answers come from the shared cache (`default_cache_dir`) when the same script was
//! solved before; delete that directory to solve everything again.

use stone::analysis::{Finding, Options, Status, analyze_files, default_cache_dir};
use std::io::Write;
use std::collections::BTreeSet;
use std::path::Path;

fn short(qualified: &str) -> String {
    qualified.rsplit('.').next().unwrap_or(qualified).to_string()
}

/// `check` and `state-invariant` findings that fail are reported like the CLI's diagnostics.
fn failed_kind(f: &Finding) -> String {
    match f.kind {
        "check" => "check-failed".into(),
        "state-invariant" => "invariant-failed".into(),
        other => other.into(),
    }
}

/// `examples/` plus every pack under `laws/`: each is its own module root with its own manifests.
fn roots() -> Vec<std::path::PathBuf> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut roots = vec![base.join("examples")];
    if let Ok(entries) = std::fs::read_dir(base.join("laws")) {
        let mut packs: Vec<_> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        packs.sort();
        roots.extend(packs);
    }
    roots
}

/// One full run at a time on this machine, across worktrees: the suite loads every core, and
/// parallel runs make each other's queries hit the timeout. Released when the file drops.
fn lock_suite() -> Option<std::fs::File> {
    let dir = default_cache_dir()?;
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join("checks.lock");
    let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&path).ok()?;
    if let Err(std::fs::TryLockError::WouldBlock) = file.try_lock() {
        // Not `eprintln!`: the test harness captures it.
        let _ = writeln!(std::io::stderr(), "tests/checks.rs: waiting for another full check run to finish ({})", path.display());
        file.lock().ok()?;
    }
    Some(file)
}

#[test]
fn example_checks() {
    let _lock = lock_suite();
    let mut failures = Vec::new();
    for root in roots() {
        failures.extend(check_root(&root));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// `"at": "YYYY-MM-DD"` of a manifest entry: the date of application.
fn at_of(entry: &serde_json::Value) -> Option<&str> {
    entry.get("at").and_then(|v| v.as_str())
}

fn check_root(root: &Path) -> Vec<String> {
    let Ok(manifest) = std::fs::read_to_string(root.join("checks.json")) else { return vec![] };
    let entries: Vec<serde_json::Value> = serde_json::from_str(&manifest).expect("checks.json is JSON");
    let compiled = stone::compile_files(root, &stone::law_files(root));
    if compiled.has_errors() {
        return vec![format!("{}:\n{}", root.display(), compiled.sources.render(&compiled.diagnostics))];
    }
    // One analysis per date of application, over the files listed with that date.
    let mut analyses: Vec<(Option<&str>, stone::analysis::Analysis)> = Vec::new();
    let mut failures = Vec::new();
    for entry in &entries {
        let file = entry["file"].as_str().expect("file");
        let at = at_of(entry);
        if !analyses.iter().any(|(a, _)| *a == at) {
            let today = at.map(|d| stone::value::parse_date(d).unwrap_or_else(|| panic!("{file}: bad \"at\" {d}")));
            let listed: BTreeSet<_> = entries.iter().filter(|e| at_of(e) == at).filter_map(|e| e["file"].as_str()).collect();
            let options = Options { today, solver_exe: Some(env!("CARGO_BIN_EXE_stone").into()), cache: default_cache_dir(), ..Options::default() };
            let analysis = analyze_files(&compiled.program, &options, |f| listed.contains(compiled.sources.get(f).path.as_str()));
            analyses.push((at, analysis));
        }
        let Some((_, analysis)) = analyses.iter().find(|(a, _)| *a == at) else { continue };
        let module = stone::loader::module_path(root, Path::new(file));
        let in_file: Vec<&Finding> = analysis.findings.iter()
            .filter(|f| f.func.rsplit_once('.').is_some_and(|(owner, _)| owner == module)).collect();
        let failed: BTreeSet<(String, String)> = in_file
            .iter()
            .filter(|f| matches!(f.status, Status::Failed { .. }))
            .map(|f| (failed_kind(f), short(&f.func)))
            .collect();
        let checks: BTreeSet<String> = in_file.iter().filter(|f| matches!(f.kind, "check" | "state-invariant")).map(|f| short(&f.func)).collect();
        let proved: BTreeSet<String> = checks
            .into_iter()
            .filter(|name| {
                in_file.iter().filter(|f| matches!(f.kind, "check" | "state-invariant") && short(&f.func) == *name).all(|f| f.status == Status::Proved)
            })
            .collect();

        let expected_failed: BTreeSet<(String, String)> = entry["expect"]
            .as_array()
            .expect("expect")
            .iter()
            .map(|e| (e["kind"].as_str().unwrap().to_string(), e["func"].as_str().unwrap().to_string()))
            .collect();
        let expected_proved: BTreeSet<String> =
            entry["proved"].as_array().expect("proved").iter().map(|p| p.as_str().unwrap().to_string()).collect();
        if failed != expected_failed {
            failures.push(format!("{}/{file}: failed findings {failed:?}, expected {expected_failed:?}", root.display()));
        }
        if proved != expected_proved {
            failures.push(format!("{}/{file}: proved checks {proved:?}, expected {expected_proved:?}", root.display()));
        }
    }
    failures
}
