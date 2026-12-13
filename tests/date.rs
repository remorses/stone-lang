use stone::analysis::{Options, Status, analyze};

#[test]
fn calendar_inversion_and_bounds() {
    let source = r#"
@check
def round_trip(d: Date):
    assert date(year(d), month(d), day(d)) == d

@check
def month_order(a: Date, b: Date):
    assume a <= b
    months = 12 * (year(b) - year(a)) + month(b) - month(a)
    assert months > 0 or (months == 0 and day(a) <= day(b))

@check
def leap_centuries(y: Int):
    assume y == -400 or y == 0 or y == 1900 or y == 2000
    d = add_months(date(y, 3, 31), -1)
    assert day(d) == (28 if y == 1900 else 29)
    assert day(d + 1) == 1

@check
def month_limit(n: Int):
    assume n == 120001
    assert year(add_months(date(-9000, 1, 1), n)) == 1000

@check
def upper(n: Int):
    assume n == 1
    assert year(date(9999, 12, 31) + n) == 10000

@check
def lower(n: Int):
    assume n == 1
    assert year(date(-9999, 1, 1) - n) == -10000

@check
def facts_in_range(d: Date):
    assert date(1900, 1, 1) <= d <= date(2199, 12, 31)
    assert date(1900, 1, 1) <= today() <= date(2199, 12, 31)

@check
def computed_dates_leave_the_fact_range(d: Date):
    assert year(add_months(d, 1200)) >= 2000
"#;
    let compiled = stone::compile_sources(&[("law", source)]);
    assert!(!compiled.has_errors(), "{}", compiled.sources.render(&compiled.diagnostics));
    let result = analyze(&compiled.program, &Options::default());
    let checks: Vec<_> = result.findings.iter().filter(|f| f.kind == "check").collect();
    let statuses: Vec<_> = checks.iter().map(|f| {
        let name = f.func.rsplit('.').next().unwrap();
        let status = match f.status {
            Status::Proved => "proved",
            Status::Failed { .. } => "failed",
            _ => "unknown",
        };
        format!("{name}: {status}")
    }).collect();
    insta::assert_snapshot!(statuses.join("\n"), @"
    round_trip: proved
    month_order: proved
    leap_centuries: proved
    month_limit: failed
    upper: failed
    lower: failed
    facts_in_range: proved
    computed_dates_leave_the_fact_range: proved
    ");
    for (name, n, error) in [("month_limit", 120001, "range"), ("upper", 1, "date"), ("lower", 1, "date")] {
        let f = compiled.program.find_func(name).unwrap();
        let args = stone::value::args_from_json(&compiled.program, f, &serde_json::json!({"n": n})).unwrap();
        let err = stone::eval::call(&compiled.program, f, args).unwrap_err();
        assert_eq!(err.diagnostic().code, error);
    }
    let f = compiled.program.find_func("computed_dates_leave_the_fact_range").unwrap();
    let args = stone::value::args_from_json(&compiled.program, f, &serde_json::json!({"d": "2199-12-31"})).unwrap();
    assert!(stone::eval::call(&compiled.program, f, args).is_ok());
    let errors: Vec<String> = ["1899-12-31", "2200-01-01", "-0001-01-01"]
        .iter()
        .map(|d| stone::value::args_from_json(&compiled.program, f, &serde_json::json!({"d": d})).unwrap_err())
        .collect();
    insta::assert_snapshot!(errors.join("\n"), @r#"
    d: 1899-12-31 is outside the date range 1900-01-01 to 2199-12-31
    d: 2200-01-01 is outside the date range 1900-01-01 to 2199-12-31
    d: expected a date like "2025-04-15"
    "#);
}

/// An absent record (optional, empty list, missing dict key) need not satisfy its invariants,
/// which no record may satisfy: on the last day of the range, with `--at`, through `year()`, or
/// at all. An input dict has no key outside the range. Each case once gave a wrong proof or a
/// witness `stone run` rejects.
#[test]
fn fact_range_edges() {
    let source = r#"
class Future:
    d: Date
    assume d > today()

class NextYear:
    d: Date
    assume year(d) > year(today())

class AfterRange:
    d: Date
    assume d > date(2199, 12, 31)

@check
def absent_record(h: Optional[Future]):
    if h is not None:
        assert h.d > today()
    assert today() < date(2199, 12, 31)

@check
def empty_list(hs: list[Future]):
    if len(hs) > 0:
        assert hs[0].d > today()
    assert today() < date(2199, 12, 31)

@check
def missing_key(xs: dict[Int, Future]):
    if 1 in xs:
        assert xs[1].d > today()
    assert today() < date(2199, 12, 31)

@check
def through_year(h: Optional[NextYear]):
    if h is not None:
        assert year(h.d) > year(today())
    assert year(today()) < 2199

@check
def impossible_record(h: Optional[AfterRange]):
    if h is not None:
        assert h.d > date(2199, 12, 31)
    assert False

@check
def no_key_after_range(xs: dict[Date, Int]):
    assert date(2200, 1, 1) not in xs
"#;
    let compiled = stone::compile_sources(&[("law", source)]);
    let checks = |options: &Options| {
        let result = analyze(&compiled.program, options);
        let lines: Vec<String> = result.findings.iter().filter(|f| f.kind == "check").map(|f| format!("{} {:?}", f.func, f.status)).collect();
        lines.join("\n")
    };
    insta::assert_snapshot!(checks(&Options::default()), @r#"
    law.absent_record Failed { witness: "h = None, today() = 2199-12-31" }
    law.empty_list Failed { witness: "hs = [], today() = 2199-12-31" }
    law.missing_key Failed { witness: "xs = {1: missing}, today() = 2199-12-31" }
    law.through_year Failed { witness: "h = None, today() = 2199-03-31" }
    law.impossible_record Failed { witness: "h = None" }
    law.no_key_after_range Proved
    "#);
    let last_day = stone::value::parse_date("2199-12-31");
    insta::assert_snapshot!(checks(&Options { today: last_day, ..Options::default() }), @r#"
    law.absent_record Failed { witness: "h = None" }
    law.empty_list Failed { witness: "hs = []" }
    law.missing_key Failed { witness: "xs = {1: missing}" }
    law.through_year Failed { witness: "h = None" }
    law.impossible_record Failed { witness: "h = None" }
    law.no_key_after_range Proved
    "#);
}

#[test]
fn test_date_is_a_fact() {
    let compiled = stone::compile_sources(&[("law", "test \"far future\" at date(2250, 1, 1):\n    pass\n")]);
    insta::assert_snapshot!(compiled.sources.render(&compiled.diagnostics), @r#"
    [type] Error: the date of a test, 2250-01-01, is outside the date range 1900-01-01 to 2199-12-31
       ╭─[ law.stone:1:22 ]
       │
     1 │ test "far future" at date(2250, 1, 1):
    ───╯
    "#);
}
