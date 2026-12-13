//! Finds and parses modules and their imports. `from a.b import x` loads `root/a/b.stone`;
//! `@amends(a.b.f)` also loads module `a.b`. Modules come out in dependency order.

use crate::ast;
use crate::diag::{Diagnostic, SourceMap, Span};
use crate::parser;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Parse `entries` and, transitively, every module they import (`from a.b import x` is `root/a/b.stone`).
/// Returns modules in dependency order (imports first).
pub fn load(root: &Path, entries: &[PathBuf], sources: &mut SourceMap) -> (Vec<ast::Module>, Vec<Diagnostic>) {
    let fetch = |path: &str| -> Option<(String, String)> {
        let rel = module_file(path);
        let text = std::fs::read_to_string(root.join(&rel)).ok()?;
        Some((rel, text))
    };
    let mut loader = Loader { sources, fetch: &fetch, state: HashMap::new(), stack: vec![], out: vec![], diags: vec![] };
    for entry in entries {
        let path = module_path(root, entry);
        if loader.state.contains_key(&path) {
            continue;
        }
        // Relative entries are relative to the root.
        let file = if entry.is_absolute() { entry.clone() } else { root.join(entry) };
        match std::fs::read_to_string(&file) {
            Ok(text) => loader.visit(&path, Some((entry.display().to_string(), text)), None),
            Err(e) => loader.diags.push(unlocated("name", format!("cannot read `{}`: {e}", entry.display()))),
        }
    }
    (loader.out, loader.diags)
}

/// In-memory variant: `(module path, source)` pairs. Imports must name one of the given modules.
pub fn load_sources(files: &[(&str, &str)], sources: &mut SourceMap) -> (Vec<ast::Module>, Vec<Diagnostic>) {
    let map: HashMap<&str, &str> = files.iter().copied().collect();
    let fetch = |path: &str| map.get(path).map(|text| (module_file(path), text.to_string()));
    let mut loader = Loader { sources, fetch: &fetch, state: HashMap::new(), stack: vec![], out: vec![], diags: vec![] };
    for (path, _) in files {
        loader.visit(path, None, None);
    }
    (loader.out, loader.diags)
}

/// `usc.t26.s164` -> `usc/t26/s164.stone`
fn module_file(path: &str) -> String {
    format!("{}.stone", path.replace('.', "/"))
}

/// Dotted module path of a file: its path from `root` without the extension.
fn module_path(root: &Path, file: &Path) -> String {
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
            rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join(".")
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
    state: HashMap<String, State>,
    stack: Vec<String>,
    out: Vec<ast::Module>,
    diags: Vec<Diagnostic>,
}

impl Loader<'_, '_> {
    /// Depth-first: dependencies are pushed to `out` before the module that needs them.
    fn visit(&mut self, path: &str, source: Option<(String, String)>, from: Option<Span>) {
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
        let Some((file_path, text)) = source.or_else(|| (self.fetch)(path)) else {
            let message = format!("module `{path}` not found");
            let d = match from {
                Some(span) => Diagnostic::error("name", message, span),
                None => unlocated("name", message),
            };
            self.diags.push(d.with_note(format!("looked for `{}`", module_file(path))));
            self.state.insert(path.to_string(), State::Missing);
            return;
        };
        let file = self.sources.add(file_path, text.clone());
        let (mut module, diags) = parser::parse(&text, file);
        self.diags.extend(diags);
        module.path = path.to_string();
        self.state.insert(path.to_string(), State::Visiting);
        self.stack.push(path.to_string());
        for (dep, span) in dependencies(&module) {
            self.visit(&dep, None, Some(span));
        }
        self.stack.pop();
        self.state.insert(path.to_string(), State::Done);
        self.out.push(module);
    }
}

/// Modules named by `from a.b import x` and by qualified `@amends(a.b.f)` targets.
fn dependencies(module: &ast::Module) -> Vec<(String, Span)> {
    let mut deps = vec![];
    for item in &module.items {
        match item {
            ast::Item::Import(imp) => {
                let path = imp.module.iter().map(|i| i.name.as_str()).collect::<Vec<_>>().join(".");
                let span = match (imp.module.first(), imp.module.last()) {
                    (Some(a), Some(b)) => a.span.to(b.span),
                    _ => imp.span,
                };
                deps.push((path, span));
            }
            ast::Item::Func(f) => {
                for d in &f.decorators {
                    if d.name.name != "amends" {
                        continue;
                    }
                    let Some(arg) = d.args.first() else { continue };
                    let Some(parts) = dotted(&arg.value) else { continue };
                    if parts.len() < 2 {
                        continue;
                    }
                    let path = parts[..parts.len() - 1].join(".");
                    if path != module.path {
                        deps.push((path, arg.value.span));
                    }
                }
            }
            _ => {}
        }
    }
    deps
}

fn dotted(e: &ast::Expr) -> Option<Vec<String>> {
    match &e.kind {
        ast::ExprKind::Name(id) => Some(vec![id.name.clone()]),
        ast::ExprKind::Attr { base, attr } => {
            let mut parts = dotted(base)?;
            parts.push(attr.name.clone());
            Some(parts)
        }
        _ => None,
    }
}
