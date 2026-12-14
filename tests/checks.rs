//! Runs `stone check` on every module root (`examples/`, `std/` and each pack under `laws/`): it must
//! succeed. Every `@check` must be proved and every finding must match an `@expect` with its
//! reason, so the expectations live in the `.stone` files (docs/spec.md section 9).
//!
//! Solver answers come from the shared cache (`default_cache_dir`) when the same script was
//! solved before; delete that directory to solve everything again.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use stone::analysis::default_cache_dir;

/// `examples/`, `std/` plus every pack under `laws/`: only `std/` uses the repository root.
fn roots() -> Vec<PathBuf> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut roots = vec![base.join("examples"), base.join("std")];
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
fn every_root_checks() {
    let _lock = lock_suite();
    let mut failures = Vec::new();
    for root in roots() {
        let base = if root.ends_with("std") { root.parent().unwrap() } else { &root };
        let out = Command::new(env!("CARGO_BIN_EXE_stone")).arg("check").arg(&root).arg("--root").arg(base).output().unwrap();
        if !out.status.success() {
            failures.push(format!("stone check {}:\n{}{}", root.display(), String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
