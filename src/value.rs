//! Runtime values and their JSON form (facts in, outcomes out).

use crate::ir::{self, EnumId, RecordId};
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::Signed;

pub const CENTS: u32 = 100;
pub(crate) const MAX_ROUND_DIGITS: u64 = 1000;
/// Any `Date` value, computed ones too, lies in years -9999 to 9999.
pub(crate) const MAX_YEAR: i64 = 9999;
/// Facts: input dates and `today()` lie in 1900-01-01 to 2199-12-31 (docs/spec.md section 3, Dates).
pub const FACT_MIN_YEAR: i64 = 1900;
pub const FACT_MAX_YEAR: i64 = 2199;
pub const FACT_MIN_DATE: i64 = days_from_civil(FACT_MIN_YEAR, 1, 1);
pub const FACT_MAX_DATE: i64 = days_from_civil(FACT_MAX_YEAR, 12, 31);
pub const FACT_DATE_RANGE: &str = "1900-01-01 to 2199-12-31";

pub fn is_fact_date(days: i64) -> bool {
    (FACT_MIN_DATE..=FACT_MAX_DATE).contains(&days)
}
pub(crate) const MAX_MONTH_SHIFT: i64 = 120_000;

pub(crate) fn decimal_scale(digits: i64, percent: bool) -> BigRational {
    let digits = digits + if percent { 2 } else { 0 };
    let scale = BigRational::from_integer(BigInt::from(10).pow(digits.unsigned_abs() as u32));
    if digits < 0 { scale.recip() } else { scale }
}

#[derive(Clone, Debug)]
pub enum Value {
    Bool(bool),
    Int(BigInt),
    /// `Number`, `Money` and `Percent`; the static type says which.
    Num(BigRational),
    Text(String),
    /// Days since 1970-01-01.
    Date(i64),
    Enum(EnumId, u32),
    Record(RecordId, Vec<Value>),
    /// `Optional[T]`: `Opt(None)` is `None`.
    Opt(Option<Box<Value>>),
    List(Vec<Value>),
    /// Insertion order kept; keys are unique. Equality is order-independent.
    Dict(Vec<(Value, Value)>),
    Norm(Box<NormValue>),
    Unit,
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Num(a), Value::Num(b)) => a == b,
            (Value::Text(a), Value::Text(b)) => a == b,
            (Value::Date(a), Value::Date(b)) => a == b,
            (Value::Enum(i1, v1), Value::Enum(i2, v2)) => i1 == i2 && v1 == v2,
            (Value::Record(i1, f1), Value::Record(i2, f2)) => i1 == i2 && f1 == f2,
            (Value::Opt(a), Value::Opt(b)) => a == b,
            (Value::List(a), Value::List(b)) => a == b,
            (Value::Dict(a), Value::Dict(b)) => {
                a.len() == b.len() && a.iter().all(|(k, v)| b.iter().any(|(k2, v2)| k == k2 && v == v2))
            }
            (Value::Norm(a), Value::Norm(b)) => a == b,
            (Value::Unit, Value::Unit) => true,
            _ => false,
        }
    }
}

impl Eq for Value {}

impl std::hash::Hash for Value {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        use std::hash::Hasher;
        std::mem::discriminant(self).hash(state);
        match self {
            Value::Bool(b) => b.hash(state),
            Value::Int(n) => n.hash(state),
            Value::Num(r) => r.hash(state),
            Value::Text(s) => s.hash(state),
            Value::Date(d) => d.hash(state),
            Value::Enum(id, v) => {
                id.hash(state);
                v.hash(state);
            }
            Value::Record(id, fields) => {
                id.hash(state);
                fields.hash(state);
            }
            Value::Opt(o) => o.hash(state),
            Value::List(xs) => xs.hash(state),
            Value::Dict(pairs) => {
                pairs.len().hash(state);
                // Order-independent hash matching order-independent `PartialEq`.
                let mut acc = 0u64;
                for pair in pairs {
                    let mut h = std::collections::hash_map::DefaultHasher::new();
                    pair.hash(&mut h);
                    acc = acc.wrapping_add(h.finish());
                }
                acc.hash(state);
            }
            Value::Norm(n) => n.hash(state),
            Value::Unit => {}
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NormKind {
    Must,
    May,
    MustNot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum NormStatus {
    #[default]
    Pending,
    Fulfilled,
    Breached,
    Excused,
}

impl NormStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            NormStatus::Pending => "pending",
            NormStatus::Fulfilled => "fulfilled",
            NormStatus::Breached => "breached",
            NormStatus::Excused => "excused",
        }
    }
}

/// A duty, permission or prohibition produced by running a law.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NormValue {
    pub kind: NormKind,
    pub who: (ir::Type, Value),
    pub action: String,
    pub by: Option<i64>,
    /// What applies after a violation (`else_=`).
    pub consequence: Option<(ir::Type, Value)>,
    pub status: NormStatus,
}

/// Days since 1970-01-01 for a civil date (proleptic Gregorian). Howard Hinnant's `days_from_civil`.
pub const fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = m as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Inverse of `days_from_civil`: (year, month, day).
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn days_in_month(y: i64, m: u32) -> u32 {
    let next = if m == 12 { days_from_civil(y + 1, 1, 1) } else { days_from_civil(y, m + 1, 1) };
    (next - days_from_civil(y, m, 1)) as u32
}

/// `add_months(d, n)`: same day `n` months later, clamped to the last day of a shorter month.
/// `n` must be small enough (callers bound it) for the year to stay in range.
pub fn add_months(days: i64, n: i64) -> i64 {
    let (y, m, d) = civil_from_days(days);
    let total = y * 12 + (m as i64 - 1) + n;
    let (ny, nm) = (total.div_euclid(12), (total.rem_euclid(12) + 1) as u32);
    days_from_civil(ny, nm, d.min(days_in_month(ny, nm)))
}

/// Whole months from `a` to `b`, truncated toward zero and anchored at `a` (dateutil's
/// `relativedelta(b, a)` in months): for `a <= b` the largest `n` with `add_months(a, n) <= b`,
/// for `b < a` the smallest `n` with `add_months(a, n) >= b`. 31 Jan to 28 Feb is 1.
pub fn months_between(a: i64, b: i64) -> i64 {
    let (ya, ma, _) = civil_from_days(a);
    let (yb, mb, _) = civil_from_days(b);
    let n = 12 * (yb - ya) + mb as i64 - ma as i64;
    let x = add_months(a, n);
    if a <= b && b < x {
        n - 1
    } else if b < a && x < b {
        n + 1
    } else {
        n
    }
}

/// The last day of the month of `days`.
pub fn end_of_month(days: i64) -> i64 {
    let (y, m, d) = civil_from_days(days);
    days + (days_in_month(y, m) - d) as i64
}

/// Today's date in UTC, as days since 1970: the default date of application.
pub fn system_today() -> i64 {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    (secs / 86_400) as i64
}

pub fn format_date(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Exact decimal text of a rational when it has a finite expansion, else `num/den`.
pub fn format_rational(r: &BigRational) -> String {
    use num_integer::Integer;
    use num_traits::{Signed, Zero};
    let mut den = r.denom().clone();
    let two = BigInt::from(2);
    let five = BigInt::from(5);
    let (mut twos, mut fives) = (0usize, 0usize);
    while den.is_even() {
        den /= &two;
        twos += 1;
    }
    while (&den % &five).is_zero() {
        den /= &five;
        fives += 1;
    }
    if den != BigInt::from(1) {
        return format!("{}/{}", r.numer(), r.denom());
    }
    let digits = twos.max(fives);
    let scaled = r * BigRational::from_integer(BigInt::from(10).pow(digits as u32));
    let n = scaled.to_integer();
    let neg = n.is_negative();
    let s = n.abs().to_string();
    if digits == 0 {
        return if neg { format!("-{s}") } else { s };
    }
    let s = format!("{s:0>width$}", width = digits + 1);
    let (int, frac) = s.split_at(s.len() - digits);
    format!("{}{int}.{frac}", if neg { "-" } else { "" })
}

/// Parse an exact decimal like "-12.50" into a rational.
pub fn parse_decimal(text: &str) -> Option<BigRational> {
    let text = text.trim().replace('_', "");
    let (neg, body) = match text.strip_prefix('-') {
        Some(rest) => (true, rest.to_string()),
        None => (false, text.clone()),
    };
    let (int, frac) = body.split_once('.').unwrap_or((&body, ""));
    if int.is_empty() && frac.is_empty() {
        return None;
    }
    if !int.chars().all(|c| c.is_ascii_digit()) || !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let digits = format!("{int}{frac}");
    let n: BigInt = if digits.is_empty() { BigInt::from(0) } else { digits.parse().ok()? };
    let d = BigInt::from(10).pow(frac.len() as u32);
    let r = BigRational::new(n, d);
    Some(if neg { -r } else { r })
}

/// Parse an exact number from text: a decimal (`-12.50`), with an exponent (`1.5e3`) or a fraction (`1/3`).
pub fn parse_exact(text: &str) -> Option<BigRational> {
    use num_traits::Zero;
    let text = text.trim();
    if let Some((n, d)) = text.split_once('/') {
        let n: BigInt = n.trim().parse().ok()?;
        let d: BigInt = d.trim().parse().ok()?;
        return if d.is_zero() { None } else { Some(BigRational::new(n, d)) };
    }
    let Some(at) = text.find(['e', 'E']) else {
        return parse_decimal(text);
    };
    let mantissa = parse_decimal(&text[..at])?;
    let exp: i32 = text[at + 1..].strip_prefix('+').unwrap_or(&text[at + 1..]).parse().ok()?;
    if exp.unsigned_abs() > MAX_EXPONENT {
        return None;
    }
    let scale = BigRational::from_integer(BigInt::from(10).pow(exp.unsigned_abs()));
    Some(if exp >= 0 { mantissa * scale } else { mantissa / scale })
}

/// Largest decimal exponent accepted in JSON numbers, so `1e999999999` cannot exhaust memory.
const MAX_EXPONENT: u32 = 1000;

/// `"YYYY-MM-DD"` to days since 1970; rejects impossible days like `2025-02-30`.
/// Callers check the fact range, to name it in their error.
pub fn parse_date(text: &str) -> Option<i64> {
    let mut parts = text.splitn(3, '-');
    let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
    let digits = |s: &str, n: usize| s.len() == n && s.chars().all(|c| c.is_ascii_digit());
    if !digits(y, 4) || !digits(m, 2) || !digits(d, 2) {
        return None;
    }
    let (y, m, d): (i64, u32, u32) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let days = days_from_civil(y, m, d);
    (civil_from_days(days) == (y, m, d)).then_some(days)
}

/// Exact text of a `Percent` value: the fraction 0.275 is `27.5%`.
pub fn format_percent(r: &BigRational) -> String {
    format!("{}%", format_rational(&(r * BigRational::from_integer(BigInt::from(100)))))
}

fn at(path: &str, message: impl std::fmt::Display) -> String {
    if path.is_empty() { message.to_string() } else { format!("{path}: {message}") }
}

fn number_text(json: &serde_json::Value) -> Option<String> {
    match json {
        serde_json::Value::Number(n) => Some(n.to_string()),
        serde_json::Value::String(s) => Some(s.clone()),
        _ => None,
    }
}

/// Read a fact of type `ty` from its JSON form (docs/spec.md section 8).
/// Errors name the path of the bad field, for example `taxpayer.magi: expected a number`.
pub fn from_json(program: &ir::Program, ty: &ir::Type, json: &serde_json::Value) -> Result<Value, String> {
    from_json_at(program, ty, json, "")
}

/// Read the arguments of `func` from a JSON object that maps parameter names to values.
pub fn args_from_json(program: &ir::Program, func: ir::FuncId, json: &serde_json::Value) -> Result<Vec<Value>, String> {
    let f = program.func(func);
    let serde_json::Value::Object(map) = json else {
        return Err("expected an object that maps parameter names to values".into());
    };
    let names: Vec<&str> = f.params.iter().map(|p| f.local(*p).name.as_str()).collect();
    if let Some(key) = map.keys().find(|k| !names.contains(&k.as_str())) {
        return Err(at(key, format!("unknown parameter (`{}` takes: {})", f.name, names.join(", "))));
    }
    f.params
        .iter()
        .map(|p| {
            let local = f.local(*p);
            match map.get(&local.name) {
                Some(v) => from_json_at(program, &local.ty, v, &local.name),
                None => Err(at(&local.name, "missing")),
            }
        })
        .collect()
}

fn from_json_at(program: &ir::Program, ty: &ir::Type, json: &serde_json::Value, path: &str) -> Result<Value, String> {
    use ir::Type as T;
    use serde_json::Value as J;
    match ty {
        T::Bool => json.as_bool().map(Value::Bool).ok_or_else(|| at(path, "expected true or false")),
        T::Text => json.as_str().map(|s| Value::Text(s.into())).ok_or_else(|| at(path, "expected a string")),
        T::Int => {
            let r = number_text(json).and_then(|t| parse_exact(&t));
            match r {
                Some(r) if r.is_integer() => Ok(Value::Int(r.to_integer())),
                _ => Err(at(path, "expected an integer")),
            }
        }
        T::Number | T::Money => {
            let r = number_text(json).and_then(|t| parse_exact(&t)).ok_or_else(|| at(path, "expected a number or a string with an exact decimal"))?;
            if *ty == T::Money && !(&r * BigInt::from(CENTS)).is_integer() {
                return Err(at(path, "Money inputs must be in whole cents"));
            }
            Ok(Value::Num(r))
        }
        T::Percent => {
            let r = match json {
                J::String(s) => match s.trim().strip_suffix('%') {
                    Some(pct) => parse_exact(pct).map(|r| r / BigRational::from_integer(BigInt::from(100))),
                    None => parse_exact(s),
                },
                _ => number_text(json).and_then(|t| parse_exact(&t)),
            };
            r.map(Value::Num).ok_or_else(|| at(path, "expected a fraction like 0.24 or a string like \"24%\""))
        }
        T::Date => match json.as_str().and_then(parse_date) {
            Some(d) if is_fact_date(d) => Ok(Value::Date(d)),
            Some(d) => Err(at(path, format!("{} is outside the date range {FACT_DATE_RANGE}", format_date(d)))),
            None => Err(at(path, "expected a date like \"2025-04-15\"")),
        },
        T::Enum(id) => {
            let info = program.enum_(*id);
            let name = json.as_str().map(|s| s.strip_prefix(&format!("{}.", info.name)).unwrap_or(s));
            match name.and_then(|n| info.variants.iter().position(|v| v == n)) {
                Some(i) => Ok(Value::Enum(*id, i as u32)),
                None => Err(at(path, format!("expected one of {}", info.variants.join(", ")))),
            }
        }
        T::Record(id) => {
            let info = program.record(*id);
            let J::Object(map) = json else {
                return Err(at(path, format!("expected an object with the fields of {}", info.name)));
            };
            let child = |name: &str| if path.is_empty() { name.to_string() } else { format!("{path}.{name}") };
            if let Some(key) = map.keys().find(|k| info.field_index(k).is_none()) {
                let fields: Vec<&str> = info.fields.iter().map(|(n, _)| n.as_str()).collect();
                return Err(at(&child(key), format!("unknown field ({} has: {})", info.name, fields.join(", "))));
            }
            let fields = info
                .fields
                .iter()
                .map(|(name, fty)| match map.get(name) {
                    Some(v) => from_json_at(program, fty, v, &child(name)),
                    None => Err(at(&child(name), "missing")),
                })
                .collect::<Result<_, _>>()?;
            Ok(Value::Record(*id, fields))
        }
        T::Optional(inner) => match json {
            J::Null => Ok(Value::Opt(None)),
            _ => Ok(Value::Opt(Some(Box::new(from_json_at(program, inner, json, path)?)))),
        },
        T::List(elem) => {
            let J::Array(items) = json else {
                return Err(at(path, "expected an array"));
            };
            let items = items.iter().enumerate().map(|(i, v)| from_json_at(program, elem, v, &format!("{path}[{i}]"))).collect::<Result<_, _>>()?;
            Ok(Value::List(items))
        }
        T::Dict(kty, vty) => {
            let mut pairs: Vec<(Value, Value)> = Vec::new();
            match json {
                J::Object(map) => {
                    for (k, v) in map {
                        let key_path = format!("{path}[{k}]");
                        // Object keys are strings; an `Int` key parses from its text like a number.
                        let key = from_json_at(program, kty, &J::String(k.clone()), &key_path)?;
                        pairs.push((key, from_json_at(program, vty, v, &key_path)?));
                    }
                }
                J::Array(items) => {
                    for (i, item) in items.iter().enumerate() {
                        let item_path = format!("{path}[{i}]");
                        let pair = item.as_array().filter(|p| p.len() == 2).ok_or_else(|| at(&item_path, "expected a [key, value] pair"))?;
                        let key = from_json_at(program, kty, &pair[0], &format!("{item_path}[0]"))?;
                        let value = from_json_at(program, vty, &pair[1], &format!("{item_path}[1]"))?;
                        pairs.push((key, value));
                    }
                }
                _ => return Err(at(path, "expected an array of [key, value] pairs or an object")),
            }
            for (i, (k, _)) in pairs.iter().enumerate() {
                if pairs[..i].iter().any(|(other, _)| other == k) {
                    return Err(at(path, format!("duplicate key {}", format_value(program, kty, k))));
                }
            }
            Ok(Value::Dict(pairs))
        }
        T::Norm => Err(at(path, "a Norm cannot be a fact")),
        T::Unit | T::Error => Err(at(path, "this type has no JSON form")),
    }
}

/// The JSON form of an outcome (docs/spec.md section 8). Numbers, money and percents are exact strings.
pub fn to_json(program: &ir::Program, ty: &ir::Type, value: &Value) -> serde_json::Value {
    use ir::Type as T;
    use serde_json::Value as J;
    match (ty, value) {
        (_, Value::Bool(b)) => J::Bool(*b),
        (_, Value::Int(i)) => match i64::try_from(i) {
            Ok(n) => J::from(n),
            Err(_) => J::String(i.to_string()),
        },
        (T::Percent, Value::Num(r)) => J::String(format_percent(r)),
        (T::Money, Value::Num(r)) => J::String(format_money(r, None)),
        (_, Value::Num(r)) => J::String(format_rational(r)),
        (_, Value::Text(s)) => J::String(s.clone()),
        (_, Value::Date(d)) => J::String(format_date(*d)),
        (_, Value::Enum(id, i)) => J::String(program.enum_(*id).variants[*i as usize].clone()),
        (_, Value::Record(id, fields)) => {
            let info = program.record(*id);
            J::Object(info.fields.iter().zip(fields).map(|((name, fty), v)| (name.clone(), to_json(program, fty, v))).collect())
        }
        (_, Value::Opt(None)) => J::Null,
        (T::Optional(inner), Value::Opt(Some(v))) => to_json(program, inner, v),
        (_, Value::Opt(Some(v))) => to_json(program, &infer_type(v), v),
        (T::List(elem), Value::List(items)) => J::Array(items.iter().map(|v| to_json(program, elem, v)).collect()),
        (T::Dict(kty, vty), Value::Dict(pairs)) => {
            if matches!(**kty, T::Text | T::Int) {
                J::Object(pairs.iter().map(|(k, v)| (key_text(k), to_json(program, vty, v))).collect())
            } else {
                J::Array(pairs.iter().map(|(k, v)| J::Array(vec![to_json(program, kty, k), to_json(program, vty, v)])).collect())
            }
        }
        (_, Value::List(_) | Value::Dict(_)) => to_json(program, &infer_type(value), value),
        (_, Value::Norm(n)) => {
            let kind = match n.kind {
                NormKind::Must => "must",
                NormKind::May => "may",
                NormKind::MustNot => "must_not",
            };
            let mut obj = serde_json::json!({
                "kind": kind,
                "who": to_json(program, &n.who.0, &n.who.1),
                "action": n.action,
                "by": n.by.map(format_date),
                "else": n.consequence.as_ref().map(|(ty, c)| to_json(program, ty, c)),
            });
            if n.status != NormStatus::Pending
                && let Some(map) = obj.as_object_mut()
            {
                map.insert("status".into(), n.status.as_str().into());
            }
            obj
        }
        (_, Value::Unit) => J::Null,
    }
}

fn key_text(key: &Value) -> String {
    match key {
        Value::Text(s) => s.clone(),
        Value::Int(i) => i.to_string(),
        other => format!("{other:?}"),
    }
}

/// Best guess of a value's type when the static type is not available.
pub fn infer_type(value: &Value) -> ir::Type {
    use ir::Type as T;
    match value {
        Value::Bool(_) => T::Bool,
        Value::Int(_) => T::Int,
        Value::Num(_) => T::Number,
        Value::Text(_) => T::Text,
        Value::Date(_) => T::Date,
        Value::Enum(id, _) => T::Enum(*id),
        Value::Record(id, _) => T::Record(*id),
        Value::Opt(v) => T::Optional(Box::new(v.as_deref().map(infer_type).unwrap_or(T::Unit))),
        Value::List(items) => T::List(Box::new(items.first().map(infer_type).unwrap_or(T::Unit))),
        Value::Dict(pairs) => match pairs.first() {
            Some((k, v)) => T::Dict(Box::new(infer_type(k)), Box::new(infer_type(v))),
            None => T::Dict(Box::new(T::Unit), Box::new(T::Unit)),
        },
        Value::Norm(_) => T::Norm,
        Value::Unit => T::Unit,
    }
}

/// Short readable text of a value in Stone syntax, for diagnostics and traces: `27.5%`, `Filing.JOINT`.
pub fn format_value(program: &ir::Program, ty: &ir::Type, value: &Value) -> String {
    format_value_with_currency(program, ty, value, None)
}

/// Like `format_value`, optionally prefixing `Money` values with `currency` (e.g. `'$'`).
pub fn format_value_with_currency(program: &ir::Program, ty: &ir::Type, value: &Value, currency: Option<char>) -> String {
    use ir::Type as T;
    let list = |items: Vec<String>| items.join(", ");
    match (ty, value) {
        (_, Value::Bool(b)) => if *b { "True" } else { "False" }.into(),
        (_, Value::Int(i)) => i.to_string(),
        (T::Percent, Value::Num(r)) => format_percent(r),
        (T::Money, Value::Num(r)) => format_money(r, currency),
        (_, Value::Num(r)) => format_rational(r),
        (_, Value::Text(s)) => format!("{s:?}"),
        (_, Value::Date(d)) => format_date(*d),
        (_, Value::Enum(id, i)) => {
            let info = program.enum_(*id);
            format!("{}.{}", info.name, info.variants[*i as usize])
        }
        (_, Value::Record(id, fields)) => {
            let info = program.record(*id);
            let fields = info
                .fields
                .iter()
                .zip(fields)
                .map(|((name, fty), v)| format!("{name}={}", format_value_with_currency(program, fty, v, currency)));
            format!("{}({})", info.name, list(fields.collect()))
        }
        (_, Value::Opt(None)) => "None".into(),
        (T::Optional(inner), Value::Opt(Some(v))) => format_value_with_currency(program, inner, v, currency),
        (_, Value::Opt(Some(v))) => format_value_with_currency(program, &infer_type(v), v, currency),
        (T::List(elem), Value::List(items)) => {
            format!("[{}]", list(items.iter().map(|v| format_value_with_currency(program, elem, v, currency)).collect()))
        }
        (T::Dict(kty, vty), Value::Dict(pairs)) => {
            let pairs = pairs.iter().map(|(k, v)| {
                format!(
                    "{}: {}",
                    format_value_with_currency(program, kty, k, currency),
                    format_value_with_currency(program, vty, v, currency)
                )
            });
            format!("{{{}}}", list(pairs.collect()))
        }
        (_, Value::List(_) | Value::Dict(_)) => format_value_with_currency(program, &infer_type(value), value, currency),
        (_, Value::Norm(n)) => {
            let kind = match n.kind {
                NormKind::Must => "must",
                NormKind::May => "may",
                NormKind::MustNot => "must_not",
            };
            let mut args = vec![format_value_with_currency(program, &n.who.0, &n.who.1, currency), format!("{:?}", n.action)];
            if let Some(by) = n.by {
                args.push(format!("by={}", format_date(by)));
            }
            if let Some((ty, c)) = &n.consequence {
                args.push(format!("else_={}", format_value_with_currency(program, ty, c, currency)));
            }
            if n.status == NormStatus::Pending {
                format!("{kind}({})", list(args))
            } else {
                format!("{kind}({}) [{}]", list(args), n.status.as_str())
            }
        }
        (_, Value::Unit) => "None".into(),
    }
}

/// Money in JSON has no symbol or grouping. Diagnostics may add the module symbol.
pub fn format_money(r: &BigRational, symbol: Option<char>) -> String {
    let exact = format_rational(r);
    if symbol.is_none() && !exact.contains('/') {
        return exact;
    }
    let nonterminating = exact.contains('/');
    let amount = r.abs();
    let text = if nonterminating {
        let cents = BigInt::from(CENTS);
        format_rational(&((&amount * &cents).round() / cents))
    } else {
        format_rational(&amount)
    };
    let (int, frac) = text.split_once('.').unwrap_or((&text, ""));
    let mut result = String::new();
    if r.is_negative() {
        result.push('-');
    }
    if let Some(symbol) = symbol {
        result.push(symbol);
    }
    for (i, ch) in int.chars().enumerate() {
        if symbol.is_some() && i > 0 && (int.len() - i) % 3 == 0 {
            result.push(',');
        }
        result.push(ch);
    }
    if nonterminating || !frac.is_empty() {
        result.push('.');
        result.push_str(frac);
        for _ in frac.len()..2 {
            result.push('0');
        }
    }
    if nonterminating {
        result.push_str(&format!(" ({exact})"));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_round_trip() {
        for (y, m, d) in [(1970, 1, 1), (1982, 7, 18), (2000, 2, 29), (2025, 4, 15), (1600, 3, 1)] {
            let days = days_from_civil(y, m, d);
            assert_eq!(civil_from_days(days), (y, m, d));
        }
        assert_eq!(days_from_civil(1970, 1, 2), 1);
    }

    #[test]
    fn decimals_round_trip() {
        for (input, shown) in [("0", "0"), ("1.5", "1.5"), ("-12.50", "-12.5"), ("40000", "40000"), ("0.035", "0.035")] {
            assert_eq!(format_rational(&parse_decimal(input).unwrap()), shown);
        }
        let third = BigRational::new(BigInt::from(1), BigInt::from(3));
        assert_eq!(format_rational(&third), "1/3");
    }
}
