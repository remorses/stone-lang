//! Compiles every `.stone` snippet under `website/snippets/` (each immediate subdirectory
//! is a module root) and runs every `<stem>.<case>.json` paired with `<stem>.<case>.expected.json`.

use stone::{eval, value};
use std::path::{Path, PathBuf};

fn snippet_roots() -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("website").join("snippets");
    let mut roots: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    roots.sort();
    roots
}

fn find_expected_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return out };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            out.extend(find_expected_files(&p));
        } else if p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with(".expected.json")) {
            out.push(p);
        }
    }
    out.sort();
    out
}

#[test]
fn docs_snippets_compile_and_run() {
    let roots = snippet_roots();
    assert!(!roots.is_empty(), "expected snippet directories under website/snippets/");
    let mut failures = Vec::new();
    let mut compiled_files = 0usize;
    let mut executed_cases = 0usize;

    for root in &roots {
        let files = stone::law_files(root);
        assert!(!files.is_empty(), "no .stone files in {}", root.display());
        compiled_files += files.len();

        let compiled = stone::compile_files(root, &files);
        if root.ends_with("checking") {
            // This snippet deliberately shows a call cycle.
            let errors: Vec<_> = compiled.diagnostics.iter().filter(|d| d.is_error())
                .map(|d| format!("[{}] {}", d.code, d.message)).collect();
            insta::assert_snapshot!(errors.join("\n"), @"[cycle] mutual recursion: `ping` -> `pong` -> `ping`");
            assert!(find_expected_files(root).is_empty(), "a compile-error snippet cannot have run cases");
            continue;
        }
        if compiled.has_errors() {
            failures.push(format!("{}:\n{}", root.display(), compiled.sources.render(&compiled.diagnostics)));
            continue;
        }
        let program = &compiled.program;

        for expected_path in find_expected_files(root) {
            executed_cases += 1;
            let rel_expected = expected_path.strip_prefix(root).unwrap();
            let file_name = expected_path.file_name().unwrap().to_str().unwrap();
            let prefix = file_name.strip_suffix(".expected.json").unwrap();
            let Some((stem, _case)) = prefix.split_once('.') else {
                failures.push(format!("{}: expected filename `<stem>.<case>.expected.json`", expected_path.display()));
                continue;
            };
            let input_path = expected_path.with_file_name(format!("{prefix}.json"));
            if !input_path.exists() {
                failures.push(format!("{}: missing input file {}", expected_path.display(), input_path.display()));
                continue;
            }
            let stone_rel = rel_expected.with_file_name(format!("{stem}.stone"));
            let module = stone_rel.with_extension("").to_string_lossy().replace(['/', '\\'], ".");

            let spec: serde_json::Value = match std::fs::read_to_string(&expected_path).and_then(|s| serde_json::from_str(&s).map_err(Into::into)) {
                Ok(v) => v,
                Err(e) => {
                    failures.push(format!("{}: invalid expected json: {e}", expected_path.display()));
                    continue;
                }
            };
            let Some(function) = spec.get("function").and_then(|v| v.as_str()) else {
                failures.push(format!("{}: missing \"function\" field", expected_path.display()));
                continue;
            };
            let qualified = format!("{module}.{function}");
            let Some(fid) = program.find_func(&qualified) else {
                failures.push(format!("{}: function `{qualified}` not found", expected_path.display()));
                continue;
            };
            let input: serde_json::Value = match std::fs::read_to_string(&input_path).and_then(|s| serde_json::from_str(&s).map_err(Into::into)) {
                Ok(v) => v,
                Err(e) => {
                    failures.push(format!("{}: invalid input json: {e}", input_path.display()));
                    continue;
                }
            };
            let func = program.func(fid);
            let mut args = Vec::new();
            let mut bad = None;
            for &p in &func.params {
                let local = func.local(p);
                let json = input.get(&local.name).cloned().unwrap_or(serde_json::Value::Null);
                match value::from_json(program, &local.ty, &json) {
                    Ok(v) => args.push(v),
                    Err(e) => bad = Some(format!("{qualified} ({}): {}: {e}", input_path.display(), local.name)),
                }
            }
            if let Some(b) = bad {
                failures.push(b);
                continue;
            }
            let today = match spec.get("at").and_then(|v| v.as_str()) {
                Some(at) => value::parse_date(at).unwrap_or_else(|| panic!("{}: bad \"at\" {at}", expected_path.display())),
                None => value::system_today(),
            };
            match eval::call_at(program, fid, args, today) {
                Ok((v, _)) => {
                    if let Some(err_code) = spec.get("error").and_then(|v| v.as_str()) {
                        failures.push(format!("{qualified} ({}): expected error `{err_code}`, got {}", input_path.display(), value::to_json(program, &func.ret, &v)));
                        continue;
                    }
                    let got = value::to_json(program, &func.ret, &v);
                    let expected = &spec["expected"];
                    if got != *expected {
                        failures.push(format!("{qualified} ({}): expected {expected}, got {got}", input_path.display()));
                    }
                }
                Err(e) => {
                    let expected_error = spec.get("error").and_then(|v| v.as_str());
                    if expected_error != Some(e.diagnostic().code) {
                        failures.push(format!("{qualified} ({}): {}", input_path.display(), e.diagnostic()));
                    }
                }
            }
        }
    }

    assert!(compiled_files > 0 && executed_cases > 0);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
