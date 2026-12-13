use stone::analysis::{Extremum, Options, Status, analyze, render_findings};

#[test]
fn extrema_and_witnesses() {
    let c = stone::compile_sources(&[("law", r#"
class Lease:
    rent: Money

def forward(l: Lease) -> Money:
    return increase_bounds(l)

@explore
def increase_bounds(l: Lease):
    assume l.rent >= $0
    assume l.rent <= $10_000
    increase = max_increase(l)
    if l.rent == $0:
        return $0
    return increase

def max_increase(l: Lease) -> Money:
    return l.rent * 5%

@explore
def dates(d: Date) -> Date:
    assume d >= date(2025, 1, 1)
    assume d < date(2025, 1, 3)
    return d

@explore
def open_endpoint(x: Number):
    assume x > 0
    return x

@explore
def lower_unbounded(x: Int):
    assume x < 0
    return x

@explore
def percent(x: Percent):
    assume x == 100%
    return x / 3

@explore
def impossible(x: Int):
    assume x > 0
    assume x < 0
    return x
"#)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let a = analyze(&c.program, &Options::default());
    let explores: Vec<_> = a.findings.into_iter().filter(|f| f.kind == "explore").collect();
    insta::assert_snapshot!(render_findings(&explores), @r#"
    explore law.increase_bounds minimum: explored: $0 (witness: l = Lease(rent=$0))
    explore law.increase_bounds maximum: explored: $500 (witness: l = Lease(rent=$10,000))
    explore law.dates minimum: explored: 2025-01-01 (witness: d = 2025-01-01)
    explore law.dates maximum: explored: 2025-01-02 (witness: d = 2025-01-02)
    explore law.open_endpoint minimum: unknown: the solver reported an open bound, not an attained optimum
    explore law.open_endpoint maximum: explored: unbounded
    explore law.lower_unbounded minimum: explored: unbounded
    explore law.lower_unbounded maximum: explored: -1 (witness: x = -1)
    explore law.percent minimum: explored: 100/3% (witness: x = 100%)
    explore law.percent maximum: explored: 100/3% (witness: x = 100%)
    explore law.impossible minimum: explored: no inputs return a value
    explore law.impossible maximum: explored: no inputs return a value
    "#);
}

#[test]
fn optimizer_cannot_turn_approximations_into_extrema() {
    let c = stone::compile_sources(&[("law", r#"
@explore
def nonlinear(x: Number):
    assume x >= 0
    assume x <= 1
    return x * x

@explore
def list_tail(xs: list[Int]):
    assume len(xs) == 1
    return sum(x for x in xs)
"#)]);
    assert!(!c.has_errors(), "{}", c.sources.render(&c.diagnostics));
    let a = analyze(&c.program, &Options { list_items: 0, timeout_ms: 500, ..Options::default() });
    for (name, values) in [("law.nonlinear", [Some("0"), Some("1")]), ("law.list_tail", [None, None])] {
        let explores: Vec<_> = a.findings.iter().filter(|f| f.kind == "explore" && f.func == name).collect();
        assert_eq!(explores.len(), 2);
        for (f, expected) in explores.into_iter().zip(values) {
            match (&f.status, expected) {
                (Status::Unknown { .. }, _) => {}
                (Status::Explored(Extremum::Finite { value, .. }), Some(expected)) => assert_eq!(value, expected),
                (status, _) => panic!("unsound {} for {name}: {status:?}", f.subject),
            }
        }
    }
}

#[test]
fn invalid_explore_signatures() {
    let c = stone::compile_sources(&[("law", r#"
@explore(1)
def invalid_argument():
    return 1

@explore
def not_numeric():
    return True

@explore
def missing_return(x: Bool):
    if x:
        return 1

@explore
def inconsistent_returns(x: Bool):
    if x:
        return "text"
    return 1
"#)]);
    assert!(c.has_errors());
    let rendered = c.sources.render(&c.diagnostics);
    for msg in ["takes no arguments", "must return Int, Number, Money, Percent or Date", "needs a final `return`", "expected `Int`, found `Text`"] {
        assert!(rendered.contains(msg), "{rendered}");
    }
}
