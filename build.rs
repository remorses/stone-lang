use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=library/codex");
    let mut modules = Vec::new();
    let mut amendments = Vec::new();
    collect(Path::new("library/codex"), &mut modules, &mut amendments);
    modules.sort();
    amendments.sort();
    let out = Path::new(&env::var_os("OUT_DIR").unwrap()).join("codex.rs");
    let index = modules.join("\n");
    fs::write(out, format!(
        "pub const CODEX: &[(&str, &str)] = &[\n{index}\n];\nconst AMENDMENTS: &[&str] = &{amendments:?};"
    )).unwrap();
}

fn collect(dir: &Path, modules: &mut Vec<String>, amendments: &mut Vec<String>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.file_name().unwrap().to_string_lossy().starts_with('.') {
            continue;
        }
        if path.is_dir() {
            collect(&path, modules, amendments);
        } else if path.extension().is_some_and(|ext| ext == "stone") {
            let file = path
                .strip_prefix("library")
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/");
            let name = file.trim_end_matches(".stone").replace('/', ".");
            modules.push(format!(r#"({name:?}, include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/library/", {file:?}))),"#));
            // Only a prefilter. The parser resolves actual decorators and their targets.
            let text = fs::read_to_string(path).unwrap();
            if text.contains("amends") || text.contains("repeals") {
                amendments.push(name);
            }
        }
    }
}
