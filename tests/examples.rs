//! The examples and law packs: every `test` block of every root passes, and every `stone run`
//! command the docs show runs on real files. Expected values live in the `test` blocks; the
//! JSON inputs left in the repo are the ones the docs show.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use stone::{compile_files, eval, law_files};

fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn dirs(parent: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(parent).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    out.sort();
    out
}

/// `examples/`, `std/` plus every pack under `laws/`: only `std/` uses the repository root.
fn roots() -> Vec<PathBuf> {
    let mut roots = vec![repo().join("examples"), repo().join("std")];
    roots.extend(dirs(&repo().join("laws")));
    roots
}

#[test]
fn every_test_block_passes() {
    let mut failures = Vec::new();
    let mut total = 0usize;
    for root in roots() {
        let compiled = if root.ends_with("std") {
            stone::compile_sources(stone::loader::STDLIB)
        } else {
            compile_files(&root, &law_files(&root))
        };
        if compiled.has_errors() {
            failures.push(format!("{}:\n{}", root.display(), compiled.sources.render(&compiled.diagnostics)));
            continue;
        }
        for t in &compiled.program.tests {
            total += 1;
            if let Err(e) = eval::run_test(&compiled.program, t) {
                failures.push(format!("FAIL {} {:?}:\n{}", t.module, t.name, compiled.sources.render(std::slice::from_ref(e.diagnostic()))));
            }
        }
    }
    assert!(total > 400, "expected the runs of every pack as `test` blocks, found {total}");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Markdown and MDX files that can show `stone run` commands.
fn doc_files() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = entry.path();
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if p.is_dir() && name != "node_modules" && !name.starts_with('.') {
                walk(&p, out);
            } else if name.ends_with(".md") || name.ends_with(".mdx") {
                out.push(p);
            }
        }
    }
    let mut out = vec![repo().join("README.md")];
    for dir in ["docs", "examples", "laws", "website/src"] {
        walk(&repo().join(dir), &mut out);
    }
    out.sort();
    out
}

/// The arguments after `stone run` on each line, with `\` continuations joined and the prompt,
/// a trailing `# comment` and inline-code backticks removed.
fn run_commands(text: &str) -> Vec<Vec<String>> {
    let mut joined = Vec::new();
    let mut line = String::new();
    for raw in text.lines() {
        match raw.trim_end().strip_suffix('\\') {
            Some(head) => line.push_str(head),
            None => {
                line.push_str(raw);
                joined.push(std::mem::take(&mut line));
            }
        }
    }
    let mut out = Vec::new();
    for l in joined {
        let Some((_, rest)) = l.split_once("stone run ") else { continue };
        let rest = rest.split('`').next().unwrap_or("");
        let rest = rest.split(" #").next().unwrap_or("");
        out.push(rest.split_whitespace().map(str::to_string).collect());
    }
    out
}

/// Every `stone run` command shown in the docs on a real `.stone` file runs: its input file
/// exists and parses, and the function exists. A run-time error the docs show (a `[gap]`) is
/// fine; a usage or input error (`error: ...`) is not, except in `ISSUES.md`, which shows such errors
/// on purpose. Commands on files that do not exist (toy examples like `a.stone`, `<file>`) are
/// skipped.
#[test]
fn documented_run_commands_work() {
    let mut cwds = vec![repo().to_path_buf(), repo().join("examples")];
    cwds.extend(dirs(&repo().join("laws")));
    cwds.extend(dirs(&repo().join("website/snippets")));
    let mut seen = BTreeSet::new();
    let mut failures = Vec::new();
    for doc in doc_files() {
        let text = std::fs::read_to_string(&doc).unwrap_or_default();
        for args in run_commands(&text) {
            let Some(file) = args.iter().find(|a| a.ends_with(".stone")) else { continue };
            let option = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
            let root_of = |cwd: &Path| option("--root").map_or(cwd.to_path_buf(), |r| cwd.join(r));
            // The first directory that has the file, preferring one that also has the input.
            let candidates: Vec<PathBuf> = doc.parent().map(Path::to_path_buf).into_iter().chain(cwds.iter().cloned()).filter(|cwd| cwd.join(file).exists() && root_of(cwd).exists()).collect();
            let has_input = |cwd: &&PathBuf| option("--input").is_none_or(|input| cwd.join(input).exists());
            let Some(cwd) = candidates.iter().find(has_input).or(candidates.first()).cloned() else { continue };
            if !seen.insert((cwd.clone(), args.clone())) {
                continue;
            }
            let shown = format!("{}: stone run {}", doc.strip_prefix(repo()).unwrap_or(&doc).display(), args.join(" "));
            if let Some(input) = option("--input")
                && !cwd.join(input).exists()
            {
                failures.push(format!("{shown}: no input file {} in {}", input, cwd.display()));
                continue;
            }
            if doc.ends_with("ISSUES.md") {
                continue;
            }
            let out = Command::new(env!("CARGO_BIN_EXE_stone")).arg("run").args(&args).current_dir(&cwd).output().unwrap();
            let stderr = String::from_utf8_lossy(&out.stderr);
            if let Some(error) = stderr.lines().find(|l| l.starts_with("error:")) {
                failures.push(format!("{shown}: {error}"));
            }
        }
    }
    assert!(seen.len() > 50, "expected the docs to show many `stone run` commands, found {}", seen.len());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
