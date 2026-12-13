//! Runs `stone check` on every file listed in `examples/checks.json` and compares the failed
//! findings `(kind, function)` and the proved `@check` functions with the expected ones.
//! One analysis of the whole examples root; findings are split by the file of their span.
//! Unknown results are ignored: they depend on solver limits, not on the law.

use stone::analysis::{Finding, Options, Status, analyze};
use std::collections::BTreeSet;
use std::path::Path;

fn short(qualified: &str) -> String {
    qualified.rsplit('.').next().unwrap_or(qualified).to_string()
}

/// `check` findings that fail are reported as `check-failed`, like the CLI's diagnostics.
fn failed_kind(f: &Finding) -> String {
    if f.kind == "check" { "check-failed".into() } else { f.kind.into() }
}

#[test]
fn example_checks() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let manifest = std::fs::read_to_string(root.join("checks.json")).expect("examples/checks.json");
    let entries: Vec<serde_json::Value> = serde_json::from_str(&manifest).expect("checks.json is JSON");
    let compiled = stone::compile_files(&root, &stone::law_files(&root));
    assert!(!compiled.has_errors(), "{}", compiled.sources.render(&compiled.diagnostics));
    let analysis = analyze(&compiled.program, &Options::default());
    assert!(!analysis.diagnostics.iter().any(|d| d.code == "z3"), "z3 is not available");

    let mut failures = Vec::new();
    for entry in &entries {
        let file = entry["file"].as_str().expect("file");
        let in_file: Vec<&Finding> =
            analysis.findings.iter().filter(|f| compiled.sources.get(f.span.file).path == file).collect();
        let failed: BTreeSet<(String, String)> = in_file
            .iter()
            .filter(|f| matches!(f.status, Status::Failed { .. }))
            .map(|f| (failed_kind(f), short(&f.func)))
            .collect();
        let checks: BTreeSet<String> = in_file.iter().filter(|f| f.kind == "check").map(|f| short(&f.func)).collect();
        let proved: BTreeSet<String> = checks
            .into_iter()
            .filter(|name| {
                in_file.iter().filter(|f| f.kind == "check" && short(&f.func) == *name).all(|f| f.status == Status::Proved)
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
            failures.push(format!("{file}: failed findings {failed:?}, expected {expected_failed:?}"));
        }
        if proved != expected_proved {
            failures.push(format!("{file}: proved checks {proved:?}, expected {expected_proved:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
