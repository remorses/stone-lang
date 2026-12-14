//! Finds and parses modules and their imports. `from a.b import x` loads `root/a/b.stone`;
//! `@amends(a.b.f)` and `@repeals(a.b.f)` also load module `a.b`. Modules come out in dependency order.

use crate::ast;
use crate::diag::{Diagnostic, SourceMap, Span};
use crate::parser;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

// Sorted by module path, plus an index of possible amendments.
include!(concat!(env!("OUT_DIR"), "/stdlib.rs"));

pub fn stdlib_source(path: &str) -> Option<&'static str> {
    STDLIB.binary_search_by_key(&path, |(name, _)| *name).ok().map(|i| STDLIB[i].1)
}

fn is_stdlib(path: &str) -> bool {
    path == "std" || path.starts_with("std.")
}

pub fn stdlib_hint(path: &str) -> String {
    let (closest, _) = STDLIB.iter().min_by_key(|(name, _)| strsim::levenshtein(path, name)).expect("nonempty standard library");
    format!("did you mean `{closest}`? Run `stone std` to list built-in modules")
}

/// Read the entry files, their imports, and amendments and repeals targeting any included module.
/// Only return diagnostics from that closure. Dependencies precede their users.
pub fn load(root: &Path, entries: &[PathBuf], sources: &mut SourceMap) -> (Vec<ast::Module>, Vec<Diagnostic>) {
    let fetch = |path: &str| -> Option<(String, String)> {
        let rel = module_file(path);
        let text = std::fs::read_to_string(root.join(&rel)).ok()?;
        Some((rel, text))
    };
    let mut loader = Loader { sources, fetch: &fetch, parsed: HashMap::new(), state: HashMap::new(), stack: vec![], out: vec![], diags: vec![] };
    let files = crate::law_files(root);
    for entry in entries.iter().chain(&files) {
        let path = module_path(root, entry);
        if loader.parsed.contains_key(&path) {
            continue;
        }
        // Relative entries are relative to the root.
        let file = if entry.is_absolute() { entry.clone() } else { root.join(entry) };
        match std::fs::read_to_string(&file) {
            Ok(text) => {
                let parsed = loader.parse(&path, entry.display().to_string(), text);
                loader.parsed.insert(path, parsed);
            }
            Err(e) if entries.contains(entry) => loader.diags.push(unlocated("name", format!("cannot read `{}`: {e}", entry.display()))),
            Err(_) => {}
        }
    }
    for entry in entries {
        let path = module_path(root, entry);
        if loader.parsed.contains_key(&path) {
            loader.visit(&path, None);
        }
    }
    loader.finish()
}

/// In-memory variant: `(module path, source)` pairs plus the standard library.
pub fn load_sources(files: &[(&str, &str)], sources: &mut SourceMap) -> (Vec<ast::Module>, Vec<Diagnostic>) {
    let map: HashMap<&str, &str> = files.iter().copied().collect();
    let fetch = |path: &str| map.get(path).map(|text| (module_file(path), text.to_string()));
    let mut loader = Loader { sources, fetch: &fetch, parsed: HashMap::new(), state: HashMap::new(), stack: vec![], out: vec![], diags: vec![] };
    for (path, _) in files {
        loader.visit(path, None);
    }
    loader.finish()
}

/// `usc.t26.s164` -> `usc/t26/s164.stone`
fn module_file(path: &str) -> String {
    format!("{}.stone", path.replace('.', "/"))
}

/// Dotted module path of a file: its path from `root` without the extension.
pub fn module_path(root: &Path, file: &Path) -> String {
    // Relative entries are already relative to the root.
    let rel = if file.is_relative() {
        Some(file.to_path_buf())
    } else {
        file.strip_prefix(root)
            .ok()
            .map(Path::to_path_buf)
            .or_else(|| file.canonicalize().ok()?.strip_prefix(root.canonicalize().ok()?).ok().map(Path::to_path_buf))
    };
    match rel {
        Some(rel) => {
            let rel = rel.with_extension("");
            let mut parts: Vec<String> = Vec::new();
            for c in rel.components() {
                match c {
                    std::path::Component::CurDir => {}
                    std::path::Component::ParentDir => {
                        parts.pop();
                    }
                    std::path::Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
                    std::path::Component::RootDir | std::path::Component::Prefix(_) => {}
                }
            }
            parts.join(".")
        }
        None => file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
    }
}

fn unlocated(code: &'static str, message: String) -> Diagnostic {
    Diagnostic { labels: vec![], ..Diagnostic::error(code, message, Span::default()) }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Visiting,
    Done,
    Missing,
}

struct Loader<'s, 'f> {
    sources: &'s mut SourceMap,
    fetch: &'f dyn Fn(&str) -> Option<(String, String)>,
    parsed: HashMap<String, (ast::Module, Vec<Diagnostic>)>,
    state: HashMap<String, State>,
    stack: Vec<String>,
    out: Vec<ast::Module>,
    diags: Vec<Diagnostic>,
}

impl Loader<'_, '_> {
    fn finish(mut self) -> (Vec<ast::Module>, Vec<Diagnostic>) {
        // An amendment may target a law that does not import it.
        for &path in AMENDMENTS {
            if !self.state.contains_key(path) && !self.parsed.contains_key(path) {
                let text = stdlib_source(path).expect("indexed standard library amendment");
                let parsed = self.parse(path, module_file(path), text.to_string());
                self.parsed.insert(path.to_string(), parsed);
            }
        }
        loop {
            let mut amendments: Vec<_> = self.parsed.iter()
                .filter(|(_, (module, _))| amendment_targets(module).iter().any(|(path, _)| self.state.get(path) == Some(&State::Done)))
                .map(|(path, _)| path.clone()).collect();
            if amendments.is_empty() {
                break;
            }
            amendments.sort();
            for path in amendments {
                self.visit(&path, None);
            }
        }
        (self.out, self.diags)
    }

    fn parse(&mut self, path: &str, file_path: String, text: String) -> (ast::Module, Vec<Diagnostic>) {
        let _span = tracing::info_span!("parse", module = %path, bytes = text.len()).entered();
        let file = self.sources.add(file_path, text.clone());
        let (mut module, mut diags) = parser::parse(&text, file);
        if is_stdlib(path) && stdlib_source(path) != Some(text.as_str()) {
            diags.push(unlocated("name", format!("`{path}` differs from the standard library. Rename the local module or rebuild Stone after editing the library.")));
        }
        module.path = path.to_string();
        (module, diags)
    }

    /// Depth-first: dependencies are pushed to `out` before the module that needs them.
    fn visit(&mut self, path: &str, from: Option<Span>) {
        match self.state.get(path) {
            Some(State::Done | State::Missing) => return,
            Some(State::Visiting) => {
                let start = self.stack.iter().position(|p| p == path).unwrap_or(0);
                let mut cycle = self.stack[start..].to_vec();
                cycle.push(path.to_string());
                let message = format!("import cycle: {}", cycle.join(" -> "));
                self.diags.push(match from {
                    Some(span) => Diagnostic::error("import-cycle", message, span),
                    None => unlocated("import-cycle", message),
                });
                return;
            }
            None => {}
        }
        let Some((module, diags)) = self.parsed.remove(path)
            .or_else(|| (self.fetch)(path).map(|(file, text)| self.parse(path, file, text)))
            .or_else(|| stdlib_source(path).map(|text| self.parse(path, module_file(path), text.to_string())))
        else {
            let message = format!("module `{path}` not found");
            let d = match from {
                Some(span) => Diagnostic::error("name", message, span),
                None => unlocated("name", message),
            };
            let note = if is_stdlib(path) {
                stdlib_hint(path)
            } else {
                format!("looked for `{}`", module_file(path))
            };
            self.diags.push(d.with_note(note));
            self.state.insert(path.to_string(), State::Missing);
            return;
        };
        self.diags.extend(diags);
        self.state.insert(path.to_string(), State::Visiting);
        self.stack.push(path.to_string());
        for (dep, span) in dependencies(&module) {
            self.visit(&dep, Some(span));
        }
        self.stack.pop();
        self.state.insert(path.to_string(), State::Done);
        self.out.push(module);
    }
}

/// Modules named by `from a.b import x` and by qualified `@amends(a.b.f)` and `@repeals(a.b.f)` targets.
fn dependencies(module: &ast::Module) -> Vec<(String, Span)> {
    let mut deps = vec![];
    for item in &module.items {
        match item {
            ast::Item::Import(imp) => {
                let path = import_path(imp);
                let span = match (imp.module.first(), imp.module.last()) {
                    (Some(a), Some(b)) => a.span.to(b.span),
                    _ => imp.span,
                };
                deps.push((path, span));
            }
            _ => {}
        }
    }
    deps.extend(amendment_targets(module));
    deps
}

fn import_path(imp: &ast::Import) -> String {
    imp.module.iter().map(|i| i.name.as_str()).collect::<Vec<_>>().join(".")
}

/// Modules that `@amends` and `@repeals` decorators of `module` change.
fn amendment_targets(module: &ast::Module) -> Vec<(String, Span)> {
    let mut targets = Vec::new();
    for item in &module.items {
        let ast::Item::Func(f) = item else { continue };
        for d in &f.decorators {
            if !matches!(d.name.name.as_str(), "amends" | "repeals") {
                continue;
            }
            for arg in &d.args {
                let Some(parts) = dotted(&arg.value) else { continue };
                let path = match parts.as_slice() {
                    [name] => module.items.iter().find_map(|item| match item {
                        ast::Item::Import(imp) if imp.names.iter().any(|n| n.name == *name) => Some(import_path(imp)),
                        _ => None,
                    }),
                    _ => Some(parts[..parts.len() - 1].join(".")),
                };
                if let Some(path) = path.filter(|p| p != &module.path) {
                    targets.push((path, arg.value.span));
                }
            }
        }
    }
    targets
}

fn dotted(mut e: &ast::Expr) -> Option<Vec<String>> {
    let mut parts = Vec::new();
    loop {
        match &e.kind {
            ast::ExprKind::Name(id) => {
                parts.push(id.name.clone());
                parts.reverse();
                return Some(parts);
            }
            ast::ExprKind::Attr { base, attr } => {
                parts.push(attr.name.clone());
                e = base;
            }
            _ => return None,
        }
    }
}
