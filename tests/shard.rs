//! `stone check --shard i/n --json` on every shard, then `--merge`: the same report and exit
//! code as one unsharded run. Plus the errors of a bad merge, shard balancing, and the answer cache.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

const STONE: &str = env!("CARGO_BIN_EXE_stone");

fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples")
}

/// A fresh directory for this test's results.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("stone-shard-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

/// Stdout, stderr and exit code of `stone check` run in `dir`.
fn stone(dir: &Path, args: &[&str]) -> (String, String, i32) {
    let out = Command::new(STONE).arg("check").args(args).current_dir(dir).output().expect("run stone");
    (String::from_utf8_lossy(&out.stdout).into(), String::from_utf8_lossy(&out.stderr).into(), out.status.code().unwrap_or(-1))
}

const FILES: [&str; 6] = ["it/tuir/art84.stone", "it/tuir/tests.stone", "it/l208_2015/art1.stone", "it/l208_2015/tests.stone", "us/usc/t16/s5502.stone", "us/usc/t26/s164.stone"];

#[test]
fn merged_shards_print_the_unsharded_report() {
    let out = scratch("merge");
    let dir = examples();
    let whole = stone(&dir, &[&FILES[..], &["--no-cache"]].concat());
    let mut merge_args = vec!["--merge".to_string()];
    // `N queries: ...`, the last line of a report.
    let queries = |stdout: &str| stdout.lines().last().and_then(|l| l.split(' ').next()?.parse::<usize>().ok()).unwrap_or(0);
    let mut shard_queries = 0;
    for i in 0..3 {
        let json = out.join(format!("shard-{i}.json")).display().to_string();
        let (stdout, stderr, _) = stone(&dir, &[&FILES[..], &["--no-cache", "--shard", &format!("{i}/3"), "--json", &json]].concat());
        assert!(stderr.starts_with(&format!("shard {i}/3: ")), "{stderr}");
        shard_queries += queries(&stdout);
        merge_args.push(json);
    }
    let merged_json = out.join("merged.json").display().to_string();
    merge_args.extend(["--json".into(), merged_json.clone()]);
    let merge_args: Vec<&str> = merge_args.iter().map(String::as_str).collect();
    let merged = stone(&dir, &merge_args);
    assert_eq!(merged, whole);
    assert_eq!(shard_queries, queries(&whole.0));
    insta::assert_snapshot!(merged.0.lines().filter(|l| l.contains("] Error:") || l.contains("] Warning:") || l.contains("queries:") || l.starts_with("proved") || l.starts_with("expected")).collect::<Vec<_>>().join("\n"), @"
    expected missing-key in `alive` (it/tuir/art84.stone:79, 6 findings): §3-bis reads revenue and staff costs of the two periods before the sale, and the facts may have no entry for them: a gap in the facts.
    expected conflict in `carried` (it/tuir/art84.stone:92): Comma 3 disapplies comma 1 only and 84.3 beats only 84.1, so a start-up loss hit by a sale is both carried (84.2) and blocked (84.3).
    expected gap in `length` (us/usc/t16/s5502.stone:19): (6)(A) covers vessels built after July 18, 1982 and (6)(B) those built before it: a vessel built on that day has no length.
    expected gap in `limitation_amount` (us/usc/t26/s164.stone:36): (7)(A) gives amounts only from 2025, but (6) applies from 2018: the text leaves tax years 2018 to 2024 open.
    expected gap in `threshold_amount` (us/usc/t26/s164.stone:54): (7)(B)(ii) gives threshold amounts only from 2025, but (6) applies from 2018: the text leaves tax years 2018 to 2024 open.
    expected check-failed in `separate_never_beats_joint` (us/usc/t26/s164.stone:95): The 10,000 floor of (7)(B)(iii) and the halved threshold apply per return, so two separate returns can give a larger total cap than one joint return.
    proved: losses_never_exceed_income
    proved: rate_is_bounded
    proved: banks_pay_more
    proved: cap_floor
    61 queries: 50 proved, 11 failed, 0 unknown; 11 expected, 0 unexpected
    ");
    assert_eq!(merged.2, 0, "every finding is expected");
    // The merged result covers every function once, and its costs can balance the next run.
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&merged_json).unwrap()).unwrap();
    assert_eq!(json["shard"], serde_json::json!({ "index": 0, "count": 1 }));
    let units = json["units"].as_array().unwrap();
    assert!(units.iter().all(|u| u["cost"].as_u64().is_some()));
    let timings = merged_json.as_str();
    let (_, stderr, _) = stone(&dir, &[&FILES[..], &["--no-cache", "--shard", "0/2", "--timings", timings]].concat());
    assert!(stderr.starts_with("shard 0/2: "), "{stderr}");
}

#[test]
fn merge_errors() {
    let out = scratch("errors");
    let dir = examples();
    let file = "us/usc/t16/s5502.stone";
    let json = |name: &str| out.join(name).display().to_string();
    for (i, extra) in [(0, "40000000"), (1, "40000000"), (2, "1000000")] {
        let shard = format!("{i}/3");
        stone(&dir, &[file, "--no-cache", "--shard", &shard, "--rlimit", extra, "--json", &json(&format!("s{i}.json"))]);
    }
    let (_, missing, code) = stone(&dir, &["--merge", &json("s0.json"), &json("s1.json")]);
    assert_eq!(code, 1);
    insta::assert_snapshot!(missing, @"error: missing shard 2/3");
    let (_, twice, _) = stone(&dir, &["--merge", &json("s0.json"), &json("s0.json"), &json("s1.json")]);
    assert!(twice.contains("shard 0/3 given more than once"), "{twice}");
    let (_, options, _) = stone(&dir, &["--merge", &json("s0.json"), &json("s1.json"), &json("s2.json")]);
    assert!(options.contains("come from different runs: options"), "{options}");
}

/// The record keys are what makes a merge safe: a query of the merged plan that no shard
/// answered (a dropped function, other sources) fails it.
#[test]
fn merge_needs_an_answer_for_every_query() {
    let root = scratch("answers");
    let source = std::fs::read_to_string(examples().join("us/usc/t16/s5502.stone")).unwrap();
    std::fs::write(root.join("law.stone"), &source).unwrap();
    let whole = stone(&root, &["law.stone", "--no-cache", "--json", "whole.json"]);
    assert_eq!(stone(&root, &["--merge", "whole.json"]), whole);
    // A shard result without one of its answers.
    let mut json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root.join("whole.json")).unwrap()).unwrap();
    json["records"].as_array_mut().unwrap().pop();
    std::fs::write(root.join("dropped.json"), json.to_string()).unwrap();
    let (stdout, dropped, code) = stone(&root, &["--merge", "dropped.json"]);
    assert_eq!((stdout.as_str(), code), ("", 1));
    insta::assert_snapshot!(dropped, @"error: the shards have no answer for 1 of 4 queries: they ran on other sources, with another Stone build or with different --timings; run them again");
    // The law changed after the shards ran.
    std::fs::write(root.join("law.stone"), source.replace("date(1982, 7, 18)", "date(1982, 7, 19)")).unwrap();
    let (stdout, changed, code) = stone(&root, &["--merge", "whole.json"]);
    assert_eq!((stdout.as_str(), code), ("", 1));
    assert!(changed.starts_with("error: the shards have no answer for "), "{changed}");
}

#[test]
fn cache_answers_the_same_question_once() {
    let out = scratch("cache");
    let dir = examples();
    let file = "us/usc/t16/s5502.stone";
    let cache = out.join("cache");
    let records = |dir: &Path| {
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
        files.sort();
        files
    };
    let cached = |extra: &[&str]| stone(&dir, &[&[file, "--cache", cache.to_str().unwrap()], extra].concat());
    let fresh = stone(&dir, &[file, "--no-cache"]);
    assert_eq!(cached(&[]), fresh);
    let first = records(&cache);
    assert!(!first.is_empty() && first.iter().all(|f| f.extension().is_some_and(|e| e == "json")), "{first:?}");
    // The timeout is not part of a question; the work limit is.
    cached(&["--timeout", "60000"]);
    assert_eq!(records(&cache), first);
    cached(&["--rlimit", "1000000"]);
    assert_eq!(records(&cache).len(), 2 * first.len());
    // Answers come from the records: a changed record changes the report.
    for path in &first {
        let mut record: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        record["output"] = "unknown\n(:reason-unknown \"from the cache\")\n".into();
        std::fs::write(path, record.to_string()).unwrap();
    }
    insta::assert_snapshot!(cached(&[]).0.lines().last().unwrap_or(""), @"4 queries: 0 proved, 0 failed, 4 unknown; 0 expected, 4 unexpected, 1 unused @expect");
    // A broken record is solved again and replaced.
    for path in &first {
        std::fs::write(path, "{\"key\":").unwrap();
    }
    assert_eq!(cached(&[]), fresh);
    assert!(first.iter().all(|f| serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(f).unwrap()).is_ok()));
    // A query that actually hits the wall-clock timeout is never cached.
    let stopped_root = out.join("stopped-src");
    std::fs::create_dir_all(&stopped_root).unwrap();
    std::fs::write(
        stopped_root.join("slow.stone"),
        "test cubic(x: Int, y: Int, z: Int):\n    assert x * x * x + y * y * y + z * z * z != 42\n",
    )
    .unwrap();
    let stopped = out.join("stopped");
    let (_, _, _) = stone(&stopped_root, &["slow.stone", "--cache", stopped.to_str().unwrap(), "--timeout", "1", "--rlimit", "0"]);
    assert_eq!(records(&stopped), Vec::<PathBuf>::new());

    // A sat witness whose variable name contains "timeout" IS deterministic and cached.
    let var_root = out.join("timeout-var-src");
    std::fs::create_dir_all(&var_root).unwrap();
    std::fs::write(
        var_root.join("t.stone"),
        "def f(timeout_days: Int) -> Int:\n    rule \"1\" if timeout_days > 0:\n        return timeout_days\n",
    )
    .unwrap();
    let var_cache = out.join("timeout-var-cache");
    let var_json = out.join("timeout-var.json");
    stone(&var_root, &["t.stone", "--cache", var_cache.to_str().unwrap(), "--json", var_json.to_str().unwrap()]);
    assert!(!records(&var_cache).is_empty(), "sat query with timeout_days parameter must be cached");
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&var_json).unwrap()).unwrap();
    assert!(json["records"].as_array().unwrap().iter().all(|r| r["timed_out"].is_null()), "{json}");
}

#[test]
fn timings_balance_longest_first() {
    let ids: Vec<String> = ["a", "b", "c", "d", "e", "new"].map(String::from).to_vec();
    let costs: HashMap<String, u64> = [("a", 50), ("b", 40), ("c", 30), ("d", 20), ("e", 10)].map(|(k, v)| (k.to_string(), v)).into();
    // `new` has no cost: hashed, counted at the mean (30); the rest fill the lighter shard.
    let shards = stone::analysis::assign(&ids, 2, &costs);
    let load = |s: u32| ids.iter().zip(&shards).filter(|(_, x)| **x == s).map(|(id, _)| costs.get(id).copied().unwrap_or(30)).sum::<u64>();
    assert_eq!((load(0), load(1)), (90, 90));
    assert_eq!(shards, stone::analysis::assign(&ids, 2, &costs));
}
