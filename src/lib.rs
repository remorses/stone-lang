//! Stone: a Python-syntax language for laws, contracts and norms.
//!
//! Pipeline (see AGENTS.md):
//! source -> `parser` (with `lexer`) -> `ast` -> `loader` (imports) -> `typeck` -> `ir`
//!        -> `eval` (run a law on facts) | `analysis` + `smt` (find conflicts, gaps, failed checks)

pub mod analysis;
pub mod ast;
pub mod diag;
pub mod eval;
pub mod ir;
pub mod lexer;
pub mod loader;
pub mod parser;
pub mod smt;
pub mod typeck;
pub mod value;

use diag::{Diagnostic, SourceMap};
use std::path::{Path, PathBuf};

/// Result of loading and type checking a program.
pub struct Compiled {
    pub program: ir::Program,
    pub sources: SourceMap,
    pub diagnostics: Vec<Diagnostic>,
}

impl Compiled {
    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(|d| d.is_error())
    }
}

/// Compile `entries`, their imports, and amendments targeting any included module.
pub fn compile_files(root: &Path, entries: &[PathBuf]) -> Compiled {
    let mut sources = SourceMap::default();
    let (modules, diagnostics) = loader::load(root, entries, &mut sources);
    if diagnostics.iter().any(|d| d.is_error()) {
        return Compiled { program: ir::Program::default(), sources, diagnostics };
    }
    finish(modules, sources, diagnostics)
}

fn finish(modules: Vec<ast::Module>, sources: SourceMap, mut diagnostics: Vec<Diagnostic>) -> Compiled {
    let (program, more) = typeck::lower(&modules);
    diagnostics.extend(more);
    if diagnostics.iter().all(|d| !d.is_error()) {
        diagnostics.extend(analysis::call_graph(&program).diagnostics);
    }
    if !program.assertions.is_empty() && diagnostics.iter().all(|d| !d.is_error()) {
        diagnostics.extend(eval::module_assertions(&program));
    }
    Compiled { program, sources, diagnostics }
}

/// In-memory variant for tests: `(module path, source)` pairs, for example `("tuir.art77", "...")`.
pub fn compile_sources(files: &[(&str, &str)]) -> Compiled {
    let mut sources = SourceMap::default();
    let (modules, diagnostics) = loader::load_sources(files, &mut sources);
    if diagnostics.iter().any(|d| d.is_error()) {
        return Compiled { program: ir::Program::default(), sources, diagnostics };
    }
    finish(modules, sources, diagnostics)
}

/// Every `.stone` file under `root` (relative paths, sorted), skipping hidden folders and `target`.
pub fn law_files(root: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.starts_with('.') || name == "target" {
                continue;
            }
            if p.is_dir() {
                walk(&p, base, out);
            } else if p.extension().is_some_and(|e| e == "stone") {
                out.push(p.strip_prefix(base).map(Path::to_path_buf).unwrap_or(p));
            }
        }
    }
    let mut out = vec![];
    walk(root, root, &mut out);
    out
}
