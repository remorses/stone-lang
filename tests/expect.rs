//! `@expect(kind, reason)`: `stone check` accepts the findings an author expects, and fails on
//! every other finding and on every `@expect` that finds nothing.

use std::process::Command;

/// `stone check` on one file with more arguments: stdout and the exit code.
fn check_cli(name: &str, src: &str, args: &[&str]) -> String {
    let dir = std::env::temp_dir().join(format!("stone-expect-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("law.stone"), src).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_stone")).args(["check", "law.stone", "--no-cache"]).args(args).current_dir(&dir).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    format!("{}exit: {}", String::from_utf8_lossy(&out.stdout), out.status.code().unwrap_or(-1))
}

const LAW: &str = r#"
@expect("gap", "the law says nothing about a zero income")
def rate(income: Money) -> Money:
    rule "1" if income > $0:
        return $1
    rule "2" if income > $10, beats "1":
        return $2

def fee(days: Int) -> Money:
    assume days > 0
    rule "a":
        return $5
    rule "b" if days > 10, beats "a", "c":
        return $10
    @expect("dead-rule", "paragraph b already covers every case of paragraph c")
    rule "c" if days > 20, beats "a":
        return $10

@expect("unknown", "the count needs lists longer than 3 items")
def ratio(xs: list[Int]) -> Number:
    return 10 / (count(x for x in xs + [1] if x > 0) - 5)

@expect("check-failed", "a fee of $10 is above the cap of the draft")
test capped(days: Int):
    assume days > 0
    assert fee(days) <= $5

@expect("check-failed", "the fee was once above $10")
test bounded(days: Int):
    assume days > 0
    assert fee(days) <= $10

def split(total: Money, parts: Int) -> Money:
    return total / parts

def share(xs: list[Int]) -> Number:
    return 1 / (count(x for x in xs + [1] if x > 0) - 5)
"#;

#[test]
fn expected_unexpected_and_unused() {
    insta::assert_snapshot!(check_cli("law", LAW, &[]), @r#"
    [division] Error: division by zero can happen in `split`
        ╭─[ law.stone:34:12 ]
        │
     34 │     return total / parts
        │            ──────┬──────  
        │                  ╰──────── here
        │ 
        │ Note 1: division: total / parts -> $0 / 0 (parts = 0)
        │ 
        │ Note 2: witness: total = $0, parts = 0
    ────╯
    [unknown] Error: could not decide division in `share`
        ╭─[ law.stone:37:12 ]
        │
     37 │     return 1 / (count(x for x in xs + [1] if x > 0) - 5)
        │            ──────────────────────┬──────────────────────  
        │                                  ╰──────────────────────── not verified
        │ 
        │ Note: a witness may need lists longer than 3 items
    ────╯
    [unused-expect] Error: expected a "check-failed" finding here, but `stone check` found none
        ╭─[ law.stone:28:1 ]
        │
     28 │ @expect("check-failed", "the fee was once above $10")
        │ ──────────────────────────┬──────────────────────────  
        │                           ╰──────────────────────────── no such finding
        │ 
        │ Note 1: reason given: the fee was once above $10
        │ 
        │ Note 2: remove this `@expect` if the finding is gone for good
    ────╯
    expected gap in `rate` (law.stone:4): the law says nothing about a zero income
      witness: income = $0
    expected dead-rule in `fee` (law.stone:16): paragraph b already covers every case of paragraph c
      why: rule "b" beats it whenever it applies
    expected unknown in `ratio` (law.stone:21): the count needs lists longer than 3 items
      unknown: a witness may need lists longer than 3 items
    expected check-failed in `capped` (law.stone:26): a fee of $10 is above the cap of the draft
      witness: days = 21
    proved: bounded
    14 queries: 8 proved, 4 failed, 2 unknown; 4 expected, 2 unexpected, 1 unused @expect
    exit: 1
    "#);
}

/// `--at` checks one day, so the `@expect` of a finding that exists only on other days is not
/// reported as unused; without a date it must still match.
#[test]
fn at_a_date_an_expect_can_be_unused() {
    let src = r#"
@expect("gap", "the 2019 text says nothing about a zero income")
@in_force(until=date(2020, 1, 1))
def rate(income: Money) -> Money:
    rule "1" if income > $0:
        return $1

@in_force(since=date(2020, 1, 1))
def rate(income: Money) -> Money:
    rule "1":
        return $2
"#;
    insta::assert_snapshot!(check_cli("every-day", src, &[]), @"
    expected gap in `rate` (law.stone:5): the 2019 text says nothing about a zero income
      witness: income = $0, today() = 1970-01-01
    7 queries: 6 proved, 1 failed, 0 unknown; 1 expected, 0 unexpected
    exit: 0
    ");
    insta::assert_snapshot!(check_cli("one-day", src, &["--at", "2021-06-01"]), @"
    4 queries: 4 proved, 0 failed, 0 unknown; 0 expected, 0 unexpected
    exit: 0
    ");
}

/// A clause that an `@amends` rule beats in every case is `void`, not `dead-rule`; one the law
/// overrides only sometimes is no finding.
#[test]
fn clauses_the_law_always_beats_are_void() {
    let src = r#"
class Lease:
    deposit: Money
    fee: Money

def deposit_due(l: Lease) -> Money:
    rule "Lease §4":
        "Tenant pays a deposit of the stated amount."
        return l.deposit

@amends(deposit_due)
def deposit_cap(l: Lease) -> Money:
    rule "Civ. Code §1950.5(c)" if l.deposit > $1_000, beats "Lease §4":
        return $1_000

def fee_kept(l: Lease) -> Money:
    @expect("void", "§1950.5(n) bars nonrefundable fees in every case")
    rule "Lease §5":
        "Landlord keeps the cleaning fee."
        return l.fee

@amends(fee_kept)
def nothing_nonrefundable(l: Lease) -> Money:
    rule "Civ. Code §1950.5(n)", beats "Lease §5":
        return $0

def return_days(l: Lease) -> Int:
    rule "Lease §9(a)":
        "Landlord returns the deposit within 30 days."
        return 30

@amends(return_days)
def twenty_one_days(l: Lease) -> Int:
    rule "Civ. Code §1950.5(h)(1)", beats "Lease §9(a)":
        return 21
"#;
    insta::assert_snapshot!(check_cli("void", src, &[]), @r#"
    [void] Error: rule "Lease §9(a)" of `return_days` is void: a rule added by `@amends` beats it whenever it applies
        ╭─[ law.stone:28:5 ]
        │
     28 │     rule "Lease §9(a)":
        │     ─────────┬─────────  
        │              ╰─────────── rule "Civ. Code §1950.5(h)(1)" beats it whenever it applies
        │ 
     34 │     rule "Civ. Code §1950.5(h)(1)", beats "Lease §9(a)":
        │     ──────────────────────────┬─────────────────────────  
        │                               ╰─────────────────────────── beats "Lease §9(a)"
    ────╯
    expected void in `fee_kept` (law.stone:18): §1950.5(n) bars nonrefundable fees in every case
      why: rule "Civ. Code §1950.5(n)" beats it whenever it applies
    12 queries: 10 proved, 2 failed, 0 unknown; 1 expected, 1 unexpected
    exit: 1
    "#);
}

#[test]
fn expect_needs_a_kind_and_a_reason() {
    let src = r#"
@expect("gap")
def a(x: Int) -> Int:
    return x

@expect("gap", "")
def b(x: Int) -> Int:
    return x

@expect("hole", "no such kind")
def c(x: Int) -> Int:
    return x

@expect("dead-rule", "the dead rule is below")
def d(x: Int) -> Int:
    @expect("gap", "a rule cannot have a gap")
    rule "1" if x > 0:
        return 1
    rule "2" else:
        return 2

@invariant
LIMIT = $10
"#;
    let c = stone::compile_sources(&[("law", src)]);
    insta::assert_snapshot!(c.sources.render(&c.diagnostics), @r#"
    [syntax] Error: `@expect` takes a finding kind and a reason, both strings: `@expect("gap", "why the law leaves this case open")`
       ╭─[ law.stone:2:1 ]
       │
     2 │ @expect("gap")
    ───╯
    [syntax] Error: the reason of `@expect` cannot be empty: say why the finding is accepted
       ╭─[ law.stone:6:16 ]
       │
     6 │ @expect("gap", "")
    ───╯
    [syntax] Error: unknown finding kind "hole"; expected one of: "conflict", "gap", "dead-rule", "void", "missing-key", "division", "assert", "empty", "date", "range", "precondition", "invariant", "repealed-reference", "constant", "call", "check-failed", "invariant-failed", "version-gap", "unknown"
        ╭─[ law.stone:10:9 ]
        │
     10 │ @expect("hole", "no such kind")
    ────╯
    [syntax] Error: a dead-rule finding belongs to its rule: put `@expect("dead-rule", ...)` on the line above the `rule`
        ╭─[ law.stone:14:9 ]
        │
     14 │ @expect("dead-rule", "the dead rule is below")
    ────╯
    [name] Error: `@invariant` does not apply to a constant; only `@expect(kind, reason)` does
        ╭─[ law.stone:22:2 ]
        │
     22 │ @invariant
    ────╯
    [syntax] Error: a rule can only expect "dead-rule", "void" or "unknown"; put `@expect("gap", ...)` on the function
        ╭─[ law.stone:16:13 ]
        │
     16 │     @expect("gap", "a rule cannot have a gap")
    ────╯
    "#);
}

/// `stone <args>` in a fresh directory holding `files`: stdout, stderr and the exit code.
fn stone_in(name: &str, files: &[(&str, &str)], args: &[&str]) -> String {
    let dir = std::env::temp_dir().join(format!("stone-expect-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, src) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, src).unwrap();
    }
    let out = Command::new(env!("CARGO_BIN_EXE_stone")).args(args).current_dir(&dir).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    format!("{}{}exit: {}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr), out.status.code().unwrap_or(-1))
}

/// A law with one accepted conflict and one gap nobody accepted.
const FLAWED_LAW: &str = r#"
class Loss:
    startup: Bool
    sold: Bool

@expect("conflict", "comma 3 blocks only comma 1, so a start-up loss after a sale is both carried and blocked")
def carried(l: Loss) -> Bool:
    rule "1" if not l.startup:
        return True
    rule "2" if l.startup:
        return True
    rule "3" if l.sold, beats "1":
        return False

def rate(year: Int) -> Percent:
    rule "a" if year >= 2025:
        return 24%
"#;

/// A program that calls flawed law: the law's own `@expect` accepts its conflict in every
/// property that reaches it, and a property accepts a flaw the law does not with its own `@expect`.
#[test]
fn properties_accept_flaws_of_called_law() {
    let program = r#"
from law.tax import Loss, carried, rate

test sold_losses_are_blocked(l: Loss):
    assume l.sold
    assert not carried(l)

@expect("gap", "this program files only 2025 returns and later")
test rate_is_positive(year: Int):
    assert rate(year) > 0%

test rate_below_half(year: Int):
    assert rate(year) < 50%

@expect("conflict", "a carried loss is never sold")
test unsold_losses_are_carried(l: Loss):
    assume not l.sold
    assert carried(l)

class Count:
    n: Int

def init() -> Count:
    return Count(n=0)

def step(c: Count, l: Loss) -> Count:
    return Count(n=c.n + 1) if carried(l) else c

@invariant(init=init, step=step)
def never_negative(c: Count):
    assert c.n >= 0
"#;
    let files = [("law/tax.stone", FLAWED_LAW), ("user.stone", program)];
    insta::assert_snapshot!(stone_in("flawed-law", &files, &["check", "user.stone", "--no-cache"]), @r#"
    [check-failed] Error: check `rate_below_half` fails
        ╭─[ user.stone:12:1 ]
        │
     12 │ test rate_below_half(year: Int):
        │
        ├─[ law/tax.stone:16:5 ]
        │
     16 │     rule "a" if year >= 2025:
        │     ────────────┬────────────  
        │                 ╰────────────── gap fails here
        │ 
        │ Note 1: in rate(year=0): no rule applies (considered "a")
        │ 
        │ Note 2: witness: year = 0
    ────╯
    [unused-expect] Error: expected a "conflict" finding here, but `stone check` found none
        ╭─[ user.stone:15:1 ]
        │
     15 │ @expect("conflict", "a carried loss is never sold")
        │ ─────────────────────────┬─────────────────────────  
        │                          ╰─────────────────────────── no such finding
        │ 
        │ Note 1: reason given: a carried loss is never sold
        │ 
        │ Note 2: remove this `@expect` if the finding is gone for good
    ────╯
    expected conflict in `law.tax.carried`, reached from `sold_losses_are_blocked`, `never_negative` (law/tax.stone:8): comma 3 blocks only comma 1, so a start-up loss after a sale is both carried and blocked
      witness: l = Loss(startup=True, sold=True)
    expected gap in `law.tax.rate`, reached from `rate_is_positive` (law/tax.stone:16): this program files only 2025 returns and later
      witness: year = 0
    proved: sold_losses_are_blocked
    proved: rate_is_positive
    proved: unsold_losses_are_carried
    proved: never_negative
    9 queries: 5 proved, 4 failed, 0 unknown; 3 expected, 1 unexpected, 1 unused @expect
    exit: 1
    "#);
}

/// A reading decides the cases the law leaves in conflict: an `@amends` rule in the program, with
/// the cite it reads, beats the rule it overrides. `stone run` and `stone check` both follow it.
#[test]
fn a_reading_decides_a_conflict_of_called_law() {
    let program = r#"
from law.tax import Loss, carried

@amends(carried)
def startups_too(l: Loss) -> Bool:
    rule "3" if l.sold, beats "2":
        "reading: comma 3 blocks start-up losses too"
        return False

test sold_losses_are_blocked(l: Loss):
    assume l.sold
    assert not carried(l)
"#;
    let facts = r#"{"l": {"startup": true, "sold": true}}"#;
    let before = [("law/tax.stone", FLAWED_LAW), ("facts.json", facts)];
    insta::assert_snapshot!(stone_in("before-reading", &before, &["run", "law/tax.stone", "carried", "--input", "facts.json"]), @r#"
    [conflict] Error: rules of `carried` give different values: "2" gives True, "3" gives False
        ╭─[ law/tax.stone:8:5 ]
        │
      8 │     rule "1" if not l.startup:
        │ 
     10 │     rule "2" if l.startup:
        │     ───────────┬──────────  
        │                ╰──────────── "2" gives True
        │ 
     12 │     rule "3" if l.sold, beats "1":
        │     ───────────────┬──────────────  
        │                    ╰──────────────── "3" gives False
        │ 
        │ Note 1: arguments: l = Loss(startup=True, sold=True)
        │ 
        │ Note 2: a known flaw of `carried`, expected by the law: comma 3 blocks only comma 1, so a start-up loss after a sale is both carried and blocked
        │ 
        │ Note 3: to decide these cases, add a reading to your program: `@amends(carried)` with a rule that beats the conflicting ones
    ────╯
    exit: 1
    "#);
    let after = [("law/tax.stone", FLAWED_LAW), ("user.stone", program), ("facts.json", facts)];
    insta::assert_snapshot!(stone_in("reading-run", &after, &["run", "law/tax.stone", "carried", "--input", "facts.json"]), @"
    false
    exit: 0
    ");
    insta::assert_snapshot!(stone_in("reading-check", &after, &["check", "user.stone", "--no-cache"]), @"
    proved: sold_losses_are_blocked
    2 queries: 2 proved, 0 failed, 0 unknown; 0 expected, 0 unexpected
    exit: 0
    ");
}

/// An accepted error in the invariant keeps its pre-state in the induction hypothesis, so the
/// step from `n = 0` is still checked; an accepted error inside a callee's `assume` is not a
/// broken precondition.
#[test]
fn accepted_flaws_keep_proofs_sound() {
    let src = r#"
@expect("gap", "zero is undefined")
def valid(n: Int) -> Bool:
    rule "r" if n != 0:
        return n < 1

class Count:
    n: Int

def init() -> Count:
    return Count(n=0)

def step(c: Count, event: Int) -> Count:
    return Count(n=c.n + 1)

@invariant(init=init, step=step)
def never_positive(c: Count):
    assert valid(c.n)

def guarded(n: Int) -> Bool:
    assume valid(n) or True
    return True

test guarded_holds(n: Int):
    assert guarded(n)
"#;
    insta::assert_snapshot!(check_cli("sound", src, &[]), @r#"
    [invariant-failed] Error: invariant `never_positive` is not preserved by a step
        ╭─[ law.stone:18:5 ]
        │
     18 │     assert valid(c.n)
        │     ────────┬────────  
        │             ╰────────── this assert fails
        │ 
        │ Note 1: failed: valid(c.n) = False
        │           by "r"
        │           n < 1 -> 1 < 1 is False
        │ 
        │ Note 2: witness: c = Count(n=0), event = 0, next = Count(n=1)
        │ 
        │ Note 3: the invariant is not inductive; this state may be unreachable — strengthen the invariant or check bounded traces with `--depth k` or `depth=k`
    ────╯
    expected gap in `valid` (law.stone:4): zero is undefined
      witness: n = 0
    expected gap in `law.valid`, reached from `guarded_holds`, `never_positive` (law.stone:4): zero is undefined
      witness: n = 0
    proved: guarded_holds
    7 queries: 3 proved, 4 failed, 0 unknown; 3 expected, 1 unexpected
    exit: 1
    "#);
}
