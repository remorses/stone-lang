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
def month_limit(d: Date):
    assume year(d) == -9000 and month(d) == 1
    assert year(add_months(d, 120001)) == 1000

@check
def upper(d: Date):
    assume d == date(9999, 12, 31)
    assert year(d + 1) == 10000

@check
def lower(d: Date):
    assume year(d) == -9999 and month(d) == 1 and day(d) == 1
    assert year(d - 1) == -10000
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
    ");
    for (name, day, error) in [
        ("month_limit", "-9000-01-01", "range"),
        ("upper", "9999-12-31", "date"),
        ("lower", "-9999-01-01", "date"),
    ] {
        let f = compiled.program.find_func(name).unwrap();
        let args = stone::value::args_from_json(&compiled.program, f, &serde_json::json!({"d": day})).unwrap();
        let err = stone::eval::call(&compiled.program, f, args).unwrap_err();
        assert_eq!(err.diagnostic().code, error);
    }
}
