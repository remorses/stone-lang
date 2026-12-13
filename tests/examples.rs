//! Runs every case in `examples/runs.json` and compares the output with the expected JSON.

use stone::{eval, value};
use std::path::Path;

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

#[test]
fn example_runs() {
    let mut failures = Vec::new();
    for root in roots() {
        failures.extend(run_root(&root));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn run_root(root: &Path) -> Vec<String> {
    let Ok(manifest) = std::fs::read_to_string(root.join("runs.json")) else { return vec![] };
    let runs: Vec<serde_json::Value> = serde_json::from_str(&manifest).expect("runs.json is JSON");
    let compiled = stone::compile_files(root, &stone::law_files(root));
    if compiled.has_errors() {
        return vec![format!("{}:\n{}", root.display(), compiled.sources.render(&compiled.diagnostics))];
    }
    let program = &compiled.program;
    let mut failures = Vec::new();
    for run in &runs {
        let file = run["file"].as_str().unwrap();
        let function = run["function"].as_str().unwrap();
        let module = file.trim_end_matches(".stone").replace('/', ".");
        let qualified = format!("{module}.{function}");
        let Some(fid) = program.find_func(&qualified) else {
            failures.push(format!("{qualified}: no such function"));
            continue;
        };
        let func = program.func(fid);
        let input: serde_json::Value = match run["input"].as_str() {
            Some(p) => serde_json::from_str(&std::fs::read_to_string(root.join(p)).unwrap()).unwrap(),
            None => serde_json::json!({}),
        };
        let mut args = Vec::new();
        let mut bad = None;
        for &p in &func.params {
            let local = func.local(p);
            let json = input.get(&local.name).cloned().unwrap_or(serde_json::Value::Null);
            match value::from_json(program, &local.ty, &json) {
                Ok(v) => args.push(v),
                Err(e) => bad = Some(format!("{qualified} ({}): {}: {e}", run["input"], local.name)),
            }
        }
        if let Some(b) = bad {
            failures.push(b);
            continue;
        }
        // `"at": "YYYY-MM-DD"` fixes the date of application, so runs do not depend on the clock.
        let today = match run.get("at").and_then(|v| v.as_str()) {
            Some(at) => value::parse_date(at).unwrap_or_else(|| panic!("{qualified}: bad \"at\" {at}")),
            None => value::system_today(),
        };
        match eval::call_at(program, fid, args, today) {
            Ok((v, _)) => {
                let got = value::to_json(program, &func.ret, &v);
                if got != run["expected"] {
                    failures.push(format!("{qualified} ({}): expected {}, got {}", run["input"], run["expected"], got));
                }
            }
            Err(e) => {
                let expected_error = run.get("error").and_then(|v| v.as_str());
                if expected_error != Some(e.diagnostic().code) {
                    failures.push(format!("{qualified} ({}): {}", run["input"], e.diagnostic()));
                }
            }
        }
    }
    failures.into_iter().map(|f| format!("{}: {f}", root.display())).collect()
}
