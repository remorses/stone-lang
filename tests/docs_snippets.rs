//! Compiles every `.stone` snippet under `website/snippets/` (each immediate subdirectory is a
//! module root) and runs its `test` blocks. `tests/examples.rs` runs the `stone run` commands the
//! pages show.

use std::path::{Path, PathBuf};
use stone::eval;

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

#[test]
fn docs_snippets_compile_and_pass() {
    let roots = snippet_roots();
    assert!(!roots.is_empty(), "expected snippet directories under website/snippets/");
    let mut failures = Vec::new();
    let mut tests = 0usize;
    for root in &roots {
        let files = stone::law_files(root);
        assert!(!files.is_empty(), "no .stone files in {}", root.display());
        let compiled = stone::compile_files(root, &files);
        if root.ends_with("checking") {
            // This snippet deliberately shows a call cycle.
            let errors: Vec<_> = compiled.diagnostics.iter().filter(|d| d.is_error()).map(|d| format!("[{}] {}", d.code, d.message)).collect();
            insta::assert_snapshot!(errors.join("\n"), @"[cycle] mutual recursion: `ping` -> `pong` -> `ping`");
            continue;
        }
        if compiled.has_errors() {
            failures.push(format!("{}:\n{}", root.display(), compiled.sources.render(&compiled.diagnostics)));
            continue;
        }
        for t in &compiled.program.tests {
            tests += 1;
            if let Err(e) = eval::run_test(&compiled.program, t) {
                failures.push(format!("{} {:?}:\n{}", root.display(), t.name, compiled.sources.render(std::slice::from_ref(e.diagnostic()))));
            }
        }
    }
    assert!(tests > 30, "expected the snippet cases as `test` blocks, found {tests}");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
