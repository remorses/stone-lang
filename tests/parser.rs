//! Parser snapshot tests: `check` dumps the AST and every diagnostic with its line:col and source text.

use stone::diag::FileId;
use stone::lexer::{TokenKind, lex};
use stone::parser::{dump, parse};

fn line_col(src: &str, offset: usize) -> (usize, usize) {
    let before = &src[..offset];
    (before.matches('\n').count() + 1, before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1)
}

fn check(src: &str) -> String {
    let (module, diags) = parse(src, FileId(0));
    let mut out = dump(&module);
    for d in &diags {
        let (span, _) = d.labels[0];
        let (line, col) = line_col(src, span.start as usize);
        let text = &src[span.start as usize..span.end as usize];
        out.push_str(&format!("! {line}:{col} {}: {} {text:?}\n", d.code, d.message));
    }
    out
}

#[test]
fn spec_art77_example() {
    let src = r#""""Art. 77 TUIR: Determinazione dell'imposta."""

class Company:
    net_income: Money
    financial_intermediary: Bool

def ires_rate(c: Company) -> Percent:
    rule "77.1":
        "con l'aliquota del 24 per cento"
        return 24%
    rule "L. 208/2015, 1.65" if c.financial_intermediary, beats "77.1":
        return 27.5%

def ires(c: Company) -> Money:
    return ires_rate(c) * c.net_income

test rate_is_bounded(c: Company):
    assert ires_rate(c) <= 30%
"#;
    assert_eq!(check(&src.replace('\n', "\r\n")), check(src));
    insta::assert_snapshot!(check(src), @r#"
    doc "Art. 77 TUIR: Determinazione dell'imposta."
    record Company
      net_income: Money
      financial_intermediary: Bool
    def ires_rate(c: Company) -> Percent
      rule "77.1"
        quote "con l'aliquota del 24 per cento"
        return 24%
      rule "L. 208/2015, 1.65" if c.financial_intermediary beats "77.1"
        return 27.5%
    def ires(c: Company) -> Money
      return (* (call ires_rate c) c.net_income)
    test rate_is_bounded(c: Company)
      assert (cmp (call ires_rate c) <= 30%)
    "#);
}

#[test]
fn items() {
    let src = r#"
from usc.t26.s164 import salt_cap, Filing   # comment
from a import (x, y,)

class Filing(Enum):
    """Filing status."""
    JOINT
    SINGLE

class Taxpayer:
    filing: Filing
    magi: Money
    spouse: Optional[Taxpayer]
    revenue: dict[Int, Money]
    losses: list[Loss]

class Empty:
    pass

LIMIT = $10_000
RATE: Percent = 3.5%
EURO = €500
CENTS = $1.50

@in_force(since=START)
@amends(usc.t11.s1182.debt_limit)
def name(a: Int, b: list[Money],) -> Optional[Money]:
    """Optional
       docstring.
    """
    pass
"#;
    insta::assert_snapshot!(check(src), @r#"
    from usc.t26.s164 import salt_cap, Filing
    from a import x, y
    enum Filing
      doc "Filing status."
      JOINT
      SINGLE
    record Taxpayer
      filing: Filing
      magi: Money
      spouse: Optional[Taxpayer]
      revenue: dict[Int, Money]
      losses: list[Loss]
    record Empty
    const LIMIT = $10000
    const RATE: Percent = 3.5%
    const EURO = €500
    const CENTS = $1.50
    @in_force(since=START)
    @amends(usc.t11.s1182.debt_limit)
    def name(a: Int, b: list[Money]) -> Optional[Money]
      doc "Optional\ndocstring."
      pass
    "#);
}

#[test]
fn statements() {
    let src = r#"
def f(t: Taxpayer, year: Int) -> Money:
    x = 1
    if t.magi > $100_000:
        return $0
    elif t.filing == Filing.JOINT:
        y = 2
        return $1
    elif year < 2020:
        pass
    else:
        if True: return $2
        return $3
    match t.filing:
        case JOINT:
            return $4
        case Filing.SINGLE: return $5
        case None:
            return $6
        case _:
            return $7

test p(t: Taxpayer):
    assume t.magi >= $0
    assert f(t, 2025) >= $0
"#;
    insta::assert_snapshot!(check(src), @"
    def f(t: Taxpayer, year: Int) -> Money
      let x = 1
      if (cmp t.magi > $100000)
        return $0
      elif (cmp t.filing == Filing.JOINT)
        let y = 2
        return $1
      elif (cmp year < 2020)
        pass
      else
        if True
          return $2
        return $3
      match t.filing
        case JOINT
          return $4
        case Filing.SINGLE
          return $5
        case None
          return $6
        case _
          return $7
    test p(t: Taxpayer)
      assume (cmp t.magi >= $0)
      assert (cmp (call f t 2025) >= $0)
    ");
}

#[test]
fn rules() {
    let src = r#"
def limit(case: Case) -> Money:
    base = $5_000
    rule "(1)(A)":
        """The debt limit is
           five thousand."""
        return base
    rule "(1)(B)" if case.joint:
        return base * 2
    rule "(2)" if case.filed >= date(2020, 3, 27), beats "(1)(A)", "(1)(B)":
        'quoted \'words\''
        return $7_500_000
    rule "(3)", beats "(2)":
        return $1
    rule "(4)" else:
        return $0
    rule "(5)" if x: return $9
    rule "(6)" " concatenated":
        return $8
"#;
    insta::assert_snapshot!(check(src), @r#"
    def limit(case: Case) -> Money
      let base = $5000
      rule "(1)(A)"
        quote "The debt limit is\nfive thousand."
        return base
      rule "(1)(B)" if case.joint
        return (* base 2)
      rule "(2)" if (cmp case.filed >= (call date 2020 3 27)) beats "(1)(A)" "(1)(B)"
        quote "quoted 'words'"
        return $7500000
      rule "(3)" beats "(2)"
        return $1
      rule "(4)" else
        return $0
      rule "(5)" if x
        return $9
      rule "(6) concatenated"
        return $8
    "#);
}

#[test]
fn expressions() {
    let src = r#"
def f(x: Int) -> Int:
    a = 1 + 2 * 3 - 4 / 5
    b = (1 + 2) * -x.y
    c = not a and b or c
    d = 2026 < year <= 2030 != z
    e = x if c else y if d else z
    g = sum(l.amount for l in xs if l.amount > $0 and not l.void)
    h = count(x for x in range(0, 10))
    i = must(who, "pay", by=date(2025, 4, 15), else_=$100)
    j = [1, 2.5, 3%, "s", True, False, None, []]
    k = d[k][0].field(1)(2)
    l = -x * y
    m = not x == y
    n = a or b and c
    o = 1_000.000_5
    p = "esc \n \t \\ \" end"
    q = f(a if b else c, key=x or y)
    rule = match + case.rule(beats=1)
    match case:
        case case:
            return case
    return a
"#;
    insta::assert_snapshot!(check(src), @r#"
    def f(x: Int) -> Int
      let a = (- (+ 1 (* 2 3)) (/ 4 5))
      let b = (* (+ 1 2) (neg x.y))
      let c = (or (and (not a) b) c)
      let d = (cmp 2026 < year <= 2030 != z)
      let e = (if c x (if d y z))
      let g = (call sum (gen l.amount for l in xs if (and (cmp l.amount > $0) (not l.void))))
      let h = (call count (gen x for x in (call range 0 10)))
      let i = (call must who "pay" by=(call date 2025 4 15) else_=$100)
      let j = (list 1 2.5 3% "s" True False None (list))
      let k = (call (call (index (index d k) 0).field 1) 2)
      let l = (* (neg x) y)
      let m = (not (cmp x == y))
      let n = (or a (and b c))
      let o = 1000.0005
      let p = "esc \n \t \\ \" end"
      let q = (call f (if b a c) key=(or x y))
      let rule = (+ match (call case.rule beats=1))
      match case
        case case
          return case
      return a
    "#);
}

#[test]
fn nested_blocks_dedent_several_levels() {
    let src = "
def f(x: Int) -> Int:
    if x > 0:
        if x > 1:
            match x:
                case _:
                    rule \"a\":
                        return 1

        # comment-only line at another indentation
  # and another

    return 2
X = 1
";
    insta::assert_snapshot!(check(src), @r#"
    def f(x: Int) -> Int
      if (cmp x > 0)
        if (cmp x > 1)
          match x
            case _
              rule "a"
                return 1
      return 2
    const X = 1
    "#);
}

#[test]
fn lexer_tokens() {
    let src = "def f(\n    a,\n\n  b):\n    x = 1   # c\n\n        # deeper comment\n    y = [1,\n2]\nz = 3";
    let (tokens, diags) = lex(src, FileId(0));
    let kinds: Vec<String> = tokens
        .iter()
        .map(|t| match t.kind {
            TokenKind::Name | TokenKind::Int => src[t.span.start as usize..t.span.end as usize].to_string(),
            k => format!("{k:?}"),
        })
        .collect();
    assert!(diags.is_empty());
    insta::assert_snapshot!(kinds.join(" "), @"Def f LParen a Comma b RParen Colon Newline Indent x Assign 1 Newline y Assign LBracket 1 Comma 2 RBracket Newline Dedent z Assign 3 Newline Eof");
}

#[test]
fn literals_and_lexer_errors() {
    let src = "X = 24%\nY = $40_000\nZ = 1__0\nW = 5 % 2\nV = $\nU = 'open\nT = \"\"\"never closed\n";
    insta::assert_snapshot!(check(src), @r#"
    const X = 24%
    const Y = $40000
    const Z = 10
    const U = "open"
    const T = "never closed\n"
    ! 3:5 syntax: `_` in a number must stand between two digits "1__0"
    ! 4:7 syntax: `%` must follow a number, like `24%`; there is no modulo operator "%"
    ! 5:5 syntax: expected an amount after the currency sign, like `$1_000` "$"
    ! 6:5 syntax: unterminated string "'open"
    ! 7:5 syntax: unterminated string "\"\"\"never closed\n"
    "#);
}

#[test]
fn tabs_and_bad_dedent() {
    let src = "def f() -> Int:\n\treturn 1\ndef g() -> Int:\n    if x:\n        return 1\n      return 2\n";
    insta::assert_snapshot!(check(src), @r#"
    def f() -> Int
      return 1
    def g() -> Int
      if x
        return 1
        return 2
    ! 2:1 syntax: tabs are not allowed in indentation; use spaces "\t"
    ! 6:1 syntax: unindent does not match any outer indentation level "      "
    "#);
}

#[test]
fn error_recovery() {
    let src = r#"
def f(x: Int) -> Int:
    a = 1 +
    if x x:
        return 1
    b = 2
    f(x)
    "stray string"
    c: Int = 3
    return a

def g(: Int) -> Int:
    return 1

class Bad(Base):
    x: Int

def h(y: Int) -> Int:
        return y
    return (1, 2)

return 5
x = [1, 2
def after() -> Int:
    return 1
"#;
    insta::assert_snapshot!(check(src), @r#"
    def f(x: Int) -> Int
      let b = 2
      return a
    def h(y: Int) -> Int
      return y
    def after() -> Int
      return 1
    ! 3:12 syntax: expected an expression, found end of line "\n"
    ! 4:10 syntax: expected `:`, found `x` "x"
    ! 7:5 syntax: an expression is not a statement; did you mean `return ...`? "f(x)"
    ! 8:5 syntax: a string line is only allowed first in a `def` (docstring) or a `rule` block (quote) "\"stray string\""
    ! 9:5 syntax: local names have no type annotation; write `name = value` "c"
    ! 12:7 syntax: expected a parameter name, found `:` ":"
    ! 15:11 syntax: a class can only inherit from `Enum` "Base"
    ! 20:1 syntax: unindent does not match any outer indentation level "    "
    ! 20:14 syntax: tuples are not supported ","
    ! 22:1 syntax: expected `from`, `class`, `def`, `test`, `explore`, `for`, `assert`, a decorator or `NAME = value`, found `return` "return"
    ! 23:5 syntax: this bracket is never closed "["
    ! 23:10 syntax: expected `,` or `]`, found end of line "\n"
    "#);
}

#[test]
fn error_recovery_rules_and_calls() {
    let src = r#"
def f(c: Case) -> Money:
    rule 77:
        return $1
    rule "a" else, beats "b":
        return $2
    rule "c" if x beats "d":
        return $3
    y = sum(x, z for z in zs)
    w = g(a=1, 2)
    match c:
        return 1
        case X:
            return 2
    else:
        pass
    rule "ok":
        return $4
"#;
    insta::assert_snapshot!(check(src), @r#"
    def f(c: Case) -> Money
      rule "a" else beats "b"
        return $2
      let w = (call g a=1 2)
      match c
        case X
          return 2
      rule "ok"
        return $4
    ! 3:10 syntax: expected the rule's citation string, like `rule "77.1":`, found `77` "77"
    ! 5:20 syntax: an `else` rule cannot beat other rules "beats \"b\""
    ! 7:19 syntax: expected `:`, found `beats` "beats"
    ! 9:18 syntax: a generator must be the only argument of a call "for"
    ! 10:16 syntax: positional argument after keyword argument "2"
    ! 12:9 syntax: expected `case`, found `return` "return"
    ! 15:5 syntax: `elif` and `else` need a matching `if` just before "else"
    "#);
}

#[test]
fn node_spans() {
    use stone::ast::{ExprKind, Item, Stmt};
    let src = "explore f(c: Case) -> Money:\n    x = (a + b) * f(c, k=1)[0]\n    rule \"r\" if 1 < x <= 3, beats \"q\":\n        \"quote\"\n        return x\n\n# end\n";
    let (module, diags) = parse(src, FileId(0));
    assert!(diags.is_empty());
    let text = |s: stone::diag::Span| src[s.start as usize..s.end as usize].to_string();
    let mut out = Vec::new();
    let Item::Func(f) = &module.items[0] else { panic!("expected a def") };
    out.push(text(f.span));
    for stmt in &f.body {
        out.push(text(stmt.span()));
        if let Stmt::Let { value, .. } = stmt
            && let ExprKind::Binary { lhs, rhs, .. } = &value.kind
        {
            out.push(text(lhs.span));
            out.push(text(rhs.span));
        }
        if let Stmt::Rule(r) = stmt {
            out.push(text(r.cite.span));
            out.push(text(r.quote.as_ref().map_or(r.span, |q| q.span)));
        }
    }
    insta::assert_snapshot!(out.join("\n---\n"), @r#"
    explore f(c: Case) -> Money:
        x = (a + b) * f(c, k=1)[0]
        rule "r" if 1 < x <= 3, beats "q":
            "quote"
            return x
    ---
    x = (a + b) * f(c, k=1)[0]
    ---
    (a + b)
    ---
    f(c, k=1)[0]
    ---
    rule "r" if 1 < x <= 3, beats "q":
            "quote"
            return x
    ---
    "r"
    ---
    "quote"
    "#);
}

/// Deterministic xorshift, so failures reproduce.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn assert_sane(src: &str) {
    let (module, diags) = parse(src, FileId(3));
    assert_eq!(module.file, FileId(3));
    for d in &diags {
        for (span, _) in &d.labels {
            let (start, end) = (span.start as usize, span.end as usize);
            assert!(start <= end && end <= src.len(), "span {start}..{end} out of bounds in {src:?}");
            assert!(src.is_char_boundary(start) && src.is_char_boundary(end), "span not on char boundary in {src:?}");
        }
    }
    let _ = dump(&module);
}

#[test]
fn garbage_never_panics() {
    const FRAGMENTS: &[&str] = &[
        "def", "f", "(", ")", "[", "]", ":", ",", ".", "\n", "    ", "  ", "\t", "rule", "\"x\"", "'y'", "if", "elif",
        "else", "beats", "$1_0", "€5", "$", "€", "24%", "1.5", "1_", "'", "\"", "\"\"\"", "@", "check", "test", "explore", "class", "Enum",
        "match", "case", "_", "return", "+", "-", "*", "/", "==", "<", ">=", "!=", "not", "and", "or", "for", "in",
        "#c", "\\", "\\\n", "é", "\r\n", "%", "=", "->", "None", "True", "assert", "assume", "pass", "from", "import",
        "x", "Int", "\"a\\", "\\q", "😀",
    ];
    let base = include_str!("parser.rs");
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for _ in 0..4000 {
        let mut src = String::new();
        for _ in 0..rng.below(40) {
            src.push_str(FRAGMENTS[rng.below(FRAGMENTS.len())]);
            if rng.below(3) == 0 {
                src.push(' ');
            }
        }
        assert_sane(&src);
    }
    // Mutations of a real program: cut and paste random char ranges.
    let program = &base[base.find("\"\"\"Art. 77").unwrap_or(0)..];
    let program = &program[..program.find("\"#;").unwrap_or(program.len())];
    let chars: Vec<char> = program.chars().collect();
    for _ in 0..2000 {
        let mut c = chars.clone();
        for _ in 0..1 + rng.below(4) {
            let a = rng.below(c.len());
            let b = (a + rng.below(12)).min(c.len());
            if rng.below(2) == 0 {
                c.drain(a..b);
            } else {
                let at = rng.below(c.len());
                let piece: Vec<char> = c[a..b].to_vec();
                c.splice(at..at, piece);
            }
        }
        assert_sane(&c.into_iter().collect::<String>());
    }
}

#[test]
fn deep_nesting_is_an_error_not_a_crash() {
    for src in [
        format!("X = {}1{}", "(".repeat(5000), ")".repeat(5000)),
        format!("X = {}1", "-".repeat(5000)),
        format!("X = {}x", "not ".repeat(5000)),
        format!("X = {}1{}", "[".repeat(5000), "]".repeat(5000)),
        format!("X: {}Int{} = 1", "list[".repeat(5000), "]".repeat(5000)),
        "def f():\n".to_string() + &(1..500).map(|i| format!("{}if x:\n", " ".repeat(i))).collect::<String>(),
    ] {
        let (_, diags) = parse(&src, FileId(0));
        assert!(diags.iter().any(|d| d.message == "too deeply nested"), "{diags:?}");
    }
    let ok = format!("X = {}1{}", "(".repeat(40), ")".repeat(40));
    assert!(parse(&ok, FileId(0)).1.is_empty());
}
