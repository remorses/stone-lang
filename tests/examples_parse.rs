//! Every `.stone` file under `examples/` parses without syntax errors.

use stone::diag::SourceMap;
use stone::parser::parse;
use std::path::{Path, PathBuf};

fn law_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("read examples dir") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            law_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "stone") {
            out.push(path);
        }
    }
}

#[test]
fn examples_parse() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let mut files = Vec::new();
    law_files(&root, &mut files);
    files.sort();
    assert!(!files.is_empty(), "no .stone files under {}", root.display());
    let mut sources = SourceMap::default();
    let mut report = String::new();
    for path in &files {
        let text = std::fs::read_to_string(path).expect("read .stone file");
        let rel = path.strip_prefix(&root).unwrap_or(path).display().to_string();
        let file = sources.add(rel, text.clone());
        let (_, diags) = parse(&text, file);
        let errors: Vec<_> = diags.into_iter().filter(|d| d.is_error()).collect();
        if !errors.is_empty() {
            report.push_str(&sources.render(&errors));
        }
    }
    assert!(report.is_empty(), "syntax errors in examples:\n{report}");
}
