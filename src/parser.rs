//! Recursive descent parser with a Pratt loop for expressions, following ruff_python_parser.
//! Errors are collected, never thrown: a bad item or statement is reported and skipped up to
//! the next line at the same indentation (with any block under it), so callers always get a tree.

use crate::ast::*;
use crate::diag::{Diagnostic, FileId, Span};
use crate::lexer::{self, Token, TokenKind as T};
use std::fmt::Write;

/// Parse one file. Always returns a module (possibly partial) plus syntax errors.
/// `Module::path` is left empty; the loader fills it.
pub fn parse(src: &str, file: FileId) -> (Module, Vec<Diagnostic>) {
    let (tokens, mut diags) = lexer::lex(src, file);
    let mut parser = Parser { src, file, tokens, pos: 0, last_end: 0, depth: 0, diags: Vec::new() };
    let module = parser.module();
    diags.extend(parser.diags);
    diags.sort_by_key(|d| d.labels.first().map_or(0, |(span, _)| span.start));
    (module, diags)
}

/// Deeper nesting of blocks, expressions or types is a syntax error (keeps recursion off the stack limit).
const MAX_DEPTH: u32 = 64;
/// Maximum left-associative binary, postfix or `elif` chain length (each builds a linked spine in AST/IR).
const MAX_CHAIN: u32 = 256;

/// The error is already in `Parser::diags` (or in the lexer's diagnostics for `Unknown` tokens).
struct Failed;
type PResult<T> = Result<T, Failed>;

/// Binding power, low to high (docs/spec.md section 6).
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Prec {
    Lowest,
    IfElse,
    Or,
    And,
    Not,
    Compare,
    Add,
    Mul,
    Unary,
    Pow,
}

struct Parser<'s> {
    src: &'s str,
    file: FileId,
    tokens: Vec<Token>,
    pos: usize,
    /// End of the last consumed token that is not `Newline`, `Indent` or `Dedent`.
    last_end: u32,
    depth: u32,
    diags: Vec<Diagnostic>,
}

impl Parser<'_> {
    // ---- token helpers ----

    fn tok(&self) -> Token {
        self.tokens[self.pos.min(self.tokens.len() - 1)]
    }

    fn kind(&self) -> T {
        self.tok().kind
    }

    fn nth(&self, n: usize) -> T {
        self.tokens.get(self.pos + n).map_or(T::Eof, |t| t.kind)
    }

    fn at(&self, kind: T) -> bool {
        self.kind() == kind
    }

    fn bump(&mut self) -> Token {
        let t = self.tok();
        if t.kind != T::Eof {
            self.pos += 1;
        }
        if !matches!(t.kind, T::Newline | T::Indent | T::Dedent | T::Eof) {
            self.last_end = t.span.end;
        }
        t
    }

    fn eat(&mut self, kind: T) -> bool {
        let found = self.at(kind);
        if found {
            self.bump();
        }
        found
    }

    fn expect(&mut self, kind: T, what: &str) -> PResult<Span> {
        if self.at(kind) { Ok(self.bump().span) } else { Err(self.expected(what)) }
    }

    fn text(&self, span: Span) -> &str {
        &self.src[span.start as usize..span.end as usize]
    }

    /// From `start` to the end of the last consumed token.
    fn span_from(&self, start: Span) -> Span {
        Span { file: self.file, end: self.last_end.max(start.end), ..start }
    }

    fn describe(&self, t: Token) -> String {
        match t.kind {
            T::Newline => "end of line".into(),
            T::Indent => "an indent".into(),
            T::Dedent => "end of block".into(),
            T::Eof => "end of file".into(),
            _ => {
                let text = self.text(t.span);
                if text.chars().count() > 24 {
                    format!("`{}...`", text.chars().take(24).collect::<String>())
                } else {
                    format!("`{text}`")
                }
            }
        }
    }

    fn error_at(&mut self, span: Span, message: impl Into<String>) {
        self.diags.push(Diagnostic::error("syntax", message, span));
    }

    /// Error at the current token. Silent on `Unknown` tokens: the lexer reported them.
    fn error_here(&mut self, message: impl Into<String>) -> Failed {
        let t = self.tok();
        if t.kind != T::Unknown {
            self.error_at(t.span, message);
        }
        Failed
    }

    fn expected(&mut self, what: &str) -> Failed {
        let found = self.describe(self.tok());
        self.error_here(format!("expected {what}, found {found}"))
    }

    fn expect_line_end(&mut self) -> PResult<()> {
        if self.eat(T::Newline) || self.at(T::Eof) || self.at(T::Dedent) { Ok(()) } else { Err(self.expected("end of line")) }
    }

    fn nested<R>(&mut self, f: impl FnOnce(&mut Self) -> PResult<R>) -> PResult<R> {
        if self.depth >= MAX_DEPTH {
            return Err(self.error_here("too deeply nested"));
        }
        self.depth += 1;
        let result = f(self);
        self.depth -= 1;
        result
    }

    // ---- error recovery ----

    /// Skip the rest of the logical line, and the indented block under it if any.
    fn recover(&mut self) {
        loop {
            match self.kind() {
                T::Eof | T::Dedent => return,
                T::Newline => {
                    self.bump();
                    if self.at(T::Indent) {
                        self.skip_block();
                    }
                    return;
                }
                T::Indent => self.skip_block(),
                _ => {
                    self.bump();
                }
            }
        }
    }

    /// At `Indent`: skip up to and including its `Dedent`.
    fn skip_block(&mut self) {
        let mut depth = 0u32;
        loop {
            match self.kind() {
                T::Eof => return,
                T::Indent => depth += 1,
                T::Dedent => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        self.bump();
                        return;
                    }
                }
                _ => {}
            }
            self.bump();
        }
    }

    /// Lines of an indented block, after its `Indent`, up to and including its `Dedent`.
    /// A failing line is skipped; the loop always makes progress.
    fn block_lines(&mut self, mut line: impl FnMut(&mut Self) -> PResult<()>) {
        while !self.at(T::Dedent) && !self.at(T::Eof) {
            let before = self.pos;
            if self.at(T::Indent) {
                let span = self.tok().span;
                self.error_at(span, "unexpected indent");
                self.skip_block();
            } else if line(self).is_err() {
                self.recover();
            }
            if self.pos == before {
                self.bump();
            }
        }
        self.eat(T::Dedent);
    }

    /// After `:` of a class: the `Newline` and `Indent`. On failure reports and returns false.
    fn open_block(&mut self) -> bool {
        if !self.eat(T::Newline) {
            self.expected("end of line after `:`");
            return false;
        }
        if !self.eat(T::Indent) {
            self.expected("an indented block");
            return false;
        }
        true
    }

    // ---- items ----

    fn module(&mut self) -> Module {
        let doc = if self.at_docstring() { self.docstring().ok().map(|s| s.value) } else { None };
        let mut items = Vec::new();
        while !self.at(T::Eof) {
            let before = self.pos;
            if self.at(T::Indent) {
                let span = self.tok().span;
                self.error_at(span, "unexpected indent");
                self.skip_block();
            } else if self.at(T::Dedent) {
                self.bump();
            } else {
                match self.item() {
                    Ok(item) => items.push(item),
                    Err(Failed) => self.recover(),
                }
            }
            if self.pos == before {
                self.bump();
            }
        }
        Module { file: self.file, path: String::new(), doc, items }
    }

    fn item(&mut self) -> PResult<Item> {
        match self.kind() {
            T::From => self.import().map(Item::Import),
            T::Assert => self.statement().map(|s| Item::Assert(Box::new(s))),
            T::Class => self.class(),
            T::At => {
                let decorators = self.decorators()?;
                self.decorated_item(decorators)
            }
            _ => self.decorated_item(Vec::new()),
        }
    }

    fn decorated_item(&mut self, decorators: Vec<Decorator>) -> PResult<Item> {
        let has_dec = !decorators.is_empty();
        if self.at(T::Def) {
            return self.func(decorators, FuncKind::Def).map(Item::Func);
        }
        if self.at_soft("test") && !matches!(self.nth(1), T::Assign | T::Colon) {
            if self.nth(1) == T::String {
                if has_dec {
                    self.error_at(decorators[0].span, "decorators are not allowed on concrete `test` cases");
                }
                return self.test_def().map(Item::Test);
            }
            return self.func(decorators, FuncKind::Property).map(Item::Func);
        }
        if self.at_soft("explore") && !matches!(self.nth(1), T::Assign | T::Colon) {
            return self.func(decorators, FuncKind::Explore).map(Item::Func);
        }
        if self.at(T::For) {
            if has_dec {
                self.error_at(decorators[0].span, "decorators are not allowed on a `for` loop");
            }
            return self.test_loop().map(Item::TestLoop);
        }
        if self.at_name() && matches!(self.nth(1), T::Assign | T::Colon) {
            return self.constant(decorators).map(Item::Const);
        }
        if has_dec {
            Err(self.expected("`def`, `test`, `explore` or a constant after the decorators"))
        } else {
            Err(self.expected("`from`, `class`, `def`, `test`, `explore`, `for`, `assert`, a decorator or `NAME = value`"))
        }
    }

    /// `match`, `case`, `rule` and `beats` are soft keywords, like Python's `match`: they are
    /// names wherever a name is expected (`def f(case: Case)`, `case.filed`).
    fn at_name(&self) -> bool {
        matches!(self.kind(), T::Name | T::Match | T::Case | T::Rule | T::Beats)
    }

    fn at_soft(&self, kw: &str) -> bool {
        self.at_name() && self.text(self.tok().span) == kw
    }

    fn ident(&mut self, what: &str) -> PResult<Ident> {
        if !self.at_name() {
            return Err(self.expected(what));
        }
        let span = self.bump().span;
        Ok(Ident { name: self.text(span).to_string(), span })
    }

    fn import(&mut self) -> PResult<Import> {
        let start = self.bump().span;
        let mut module = vec![self.ident("a module name")?];
        while self.eat(T::Dot) {
            module.push(self.ident("a module name")?);
        }
        self.expect(T::Import, "`import`")?;
        let paren = self.eat(T::LParen);
        let mut names = vec![self.ident("a name to import")?];
        while self.eat(T::Comma) {
            if paren && self.at(T::RParen) {
                break;
            }
            names.push(self.ident("a name to import")?);
        }
        if paren {
            self.expect(T::RParen, "`)`")?;
        }
        let span = self.span_from(start);
        self.expect_line_end()?;
        Ok(Import { module, names, span })
    }

    fn class(&mut self) -> PResult<Item> {
        let start = self.bump().span;
        let name = self.ident("a class name")?;
        let is_enum = self.eat(T::LParen);
        if is_enum {
            let base = self.ident("`Enum`")?;
            if base.name != "Enum" {
                self.error_at(base.span, "a class can only inherit from `Enum`");
                return Err(Failed);
            }
            self.expect(T::RParen, "`)`")?;
        }
        self.expect(T::Colon, "`:`")?;
        let mut doc = None;
        let mut variants = Vec::new();
        let mut fields = Vec::new();
        let mut invariants = Vec::new();
        if self.open_block() {
            if self.at_docstring() {
                doc = Some(self.docstring()?.value);
            }
            self.block_lines(|p| {
                if p.eat(T::Pass) {
                    return p.expect_line_end();
                }
                if p.at(T::Assume) {
                    let start = p.bump().span;
                    let cond = p.expr()?;
                    let message = if p.eat(T::Comma) { Some(p.expr()?) } else { None };
                    let span = p.span_from(start);
                    if is_enum {
                        p.error_at(span, "an enum cannot have invariants");
                    }
                    let text = p.text(cond.span).to_string();
                    p.expect_line_end()?;
                    invariants.push(Invariant { cond, message, text, span });
                    return Ok(());
                }
                if is_enum {
                    let variant = p.ident("an enum variant name")?;
                    p.expect_line_end()?;
                    variants.push(variant);
                } else {
                    let name = p.ident("a field name")?;
                    p.expect(T::Colon, "`:` and the field type")?;
                    let ty = p.type_expr()?;
                    let span = name.span.to(ty.span);
                    p.expect_line_end()?;
                    fields.push(Field { name, ty, span });
                }
                Ok(())
            });
        }
        let span = self.span_from(start);
        Ok(if is_enum {
            Item::Enum(EnumDef { name, doc, variants, span })
        } else {
            Item::Record(RecordDef { name, doc, fields, invariants, span })
        })
    }

    fn constant(&mut self, decorators: Vec<Decorator>) -> PResult<ConstDef> {
        let name = self.ident("a name")?;
        let ty = if self.eat(T::Colon) { Some(self.type_expr()?) } else { None };
        self.expect(T::Assign, "`=`")?;
        let value = self.expr()?;
        let span = self.span_from(name.span);
        self.expect_line_end()?;
        Ok(ConstDef { decorators, name, ty, value, span })
    }

    /// `@name` or `@name(args)` lines, one per line.
    fn decorators(&mut self) -> PResult<Vec<Decorator>> {
        let mut decorators = Vec::new();
        while self.at(T::At) {
            let at = self.bump().span;
            let name = self.ident("a decorator name")?;
            let args = if self.eat(T::LParen) { self.call_args()? } else { Vec::new() };
            let span = self.span_from(at);
            self.expect_line_end()?;
            decorators.push(Decorator { name, args, span });
        }
        Ok(decorators)
    }

    fn func(&mut self, decorators: Vec<Decorator>, kind: FuncKind) -> PResult<FuncDef> {
        let start = decorators.first().map_or(self.tok().span, |d| d.span);
        self.bump();
        let what = match kind {
            FuncKind::Def => "a function name",
            FuncKind::Property => "a property name or test string",
            FuncKind::Explore => "an explore name",
        };
        let name = self.ident(what)?;
        if kind == FuncKind::Property && name.name == "explore" && self.at_name() {
            let target = self.ident("an explore name")?;
            self.error_at(
                name.span.to(target.span),
                format!("write standalone `explore {}(...):` instead of `test explore {}(...):`", target.name, target.name),
            );
            return Err(Failed);
        }
        self.expect(T::LParen, "`(`")?;
        let mut params = Vec::new();
        while !self.eat(T::RParen) {
            let name = self.ident("a parameter name")?;
            self.expect(T::Colon, "`:` and the parameter type")?;
            let ty = self.type_expr()?;
            params.push(Param { span: name.span.to(ty.span), name, ty });
            if !self.eat(T::Comma) {
                self.expect(T::RParen, "`,` or `)`")?;
                break;
            }
        }
        let ret = if self.eat(T::Arrow) { Some(self.type_expr()?) } else { None };
        if kind != FuncKind::Def && self.at_soft("at") {
            let at_span = self.bump().span;
            let _ = self.expr();
            self.error_at(at_span, "`at` is only allowed on quoted concrete `test \"...\"` cases; use `stone check --at YYYY-MM-DD` for symbolic checks");
        }
        self.expect(T::Colon, "`:`")?;
        let (doc, body) = self.suite(true)?;
        let span = self.span_from(start);
        Ok(FuncDef { kind, decorators, name, params, ret, doc: doc.map(|d| d.value), body, span })
    }

    fn test_def(&mut self) -> PResult<TestDef> {
        let start = self.bump().span;
        let name = self.strlit("a test name string, like `test \"case\":`")?;
        let at = if self.at_soft("at") {
            self.bump();
            Some(self.expr()?)
        } else {
            None
        };
        self.expect(T::Colon, "`:`")?;
        let (doc, body) = self.suite(true)?;
        let span = self.span_from(start);
        Ok(TestDef { name, at, doc: doc.map(|d| d.value), body, span })
    }

    fn test_loop(&mut self) -> PResult<TestLoop> {
        let start = self.bump().span;
        let paren = self.eat(T::LParen);
        let mut vars = vec![self.ident("a loop variable name")?];
        while self.eat(T::Comma) {
            if paren && self.at(T::RParen) {
                break;
            }
            vars.push(self.ident("a loop variable name")?);
        }
        if paren {
            self.expect(T::RParen, "`)`")?;
        }
        self.expect(T::In, "`in`")?;
        let iter = if vars.len() > 1 && self.at(T::LBracket) {
            self.tuple_list()?
        } else {
            TestLoopIter::Expr(self.expr()?)
        };
        self.expect(T::Colon, "`:`")?;
        let mut tests = Vec::new();
        let mut body_errors = false;
        if self.open_block() {
            self.block_lines(|p| {
                if p.at_soft("test") && p.nth(1) == T::String {
                    tests.push(p.test_def()?);
                    return Ok(());
                }
                body_errors = true;
                if p.at(T::For) {
                    return Err(p.error_here("nested `for` loops are not supported; use one top-level `for` loop"));
                }
                if p.at(T::At) {
                    return Err(p.error_here("decorators are not allowed inside a `for` test loop"));
                }
                if p.at_soft("test") {
                    let msg = if p.nth(2) == T::LParen {
                        "a `for` loop may contain only quoted concrete `test \"...\":` cases, not symbolic properties"
                    } else {
                        "test names in a `for` loop must be quoted strings, like `test \"case\":`"
                    };
                    return Err(p.error_here(msg));
                }
                if p.at_soft("explore") {
                    return Err(p.error_here("`explore` is not allowed inside a `for` loop; define it at top level"));
                }
                Err(p.error_here("a top-level `for` loop may contain only quoted `test \"...\":` blocks"))
            });
        }
        let span = self.span_from(start);
        if tests.is_empty() && !body_errors {
            self.error_at(span, "a top-level `for` loop must contain at least one `test \"...\":` block");
        }
        Ok(TestLoop { vars, iter, tests, span })
    }

    /// `[(e1, e2), ...]` as the iterable of a multi-variable top-level test loop.
    fn tuple_list(&mut self) -> PResult<TestLoopIter> {
        let start = self.bump().span;
        let mut rows = Vec::new();
        while !self.eat(T::RBracket) {
            if !self.at(T::LParen) {
                let item = self.expr()?;
                self.error_at(item.span, "each item in a multi-variable `for` loop must be a tuple like `(a, b)`");
                return Err(Failed);
            }
            let row_start = self.bump().span;
            let mut items = Vec::new();
            while !self.eat(T::RParen) {
                items.push(self.expr()?);
                if !self.eat(T::Comma) {
                    self.expect(T::RParen, "`,` or `)`")?;
                    break;
                }
            }
            rows.push(TupleRow { items, span: self.span_from(row_start) });
            if !self.eat(T::Comma) {
                self.expect(T::RBracket, "`,` or `]`")?;
                break;
            }
        }
        Ok(TestLoopIter::Tuples { rows, span: self.span_from(start) })
    }

    fn type_expr(&mut self) -> PResult<TypeExpr> {
        self.nested(|p| {
            let name = p.ident("a type")?;
            let mut args = Vec::new();
            if p.eat(T::LBracket) {
                loop {
                    args.push(p.type_expr()?);
                    if !p.eat(T::Comma) || p.at(T::RBracket) {
                        break;
                    }
                }
                p.expect(T::RBracket, "`,` or `]`")?;
            }
            let span = p.span_from(name.span);
            Ok(TypeExpr { name, args, span })
        })
    }

    // ---- strings, docstrings, quotes ----

    fn strlit(&mut self, what: &str) -> PResult<StrLit> {
        let first = self.expect(T::String, what)?;
        let mut value = lexer::string_value(self.text(first));
        // Adjacent strings concatenate, like Python: ("a" "b").
        while self.at(T::String) {
            let t = self.bump();
            value.push_str(&lexer::string_value(self.text(t.span)));
        }
        Ok(StrLit { value, span: self.span_from(first) })
    }

    /// A string alone on its line: a docstring or a rule quote.
    fn at_docstring(&self) -> bool {
        let mut n = 0;
        while self.nth(n) == T::String {
            n += 1;
        }
        n > 0 && matches!(self.nth(n), T::Newline | T::Eof)
    }

    fn docstring(&mut self) -> PResult<StrLit> {
        let mut lit = self.strlit("a string")?;
        lit.value = clean_doc(&lit.value);
        self.expect_line_end()?;
        Ok(lit)
    }

    // ---- statements ----

    /// The body after a `:`: an indented block, or one simple statement on the same line.
    /// With `allow_doc`, a leading string line is returned apart (docstring or rule quote).
    fn suite(&mut self, allow_doc: bool) -> PResult<(Option<StrLit>, Vec<Stmt>)> {
        if !self.at(T::Newline) {
            if matches!(self.kind(), T::If | T::Match | T::Rule | T::For) {
                return Err(self.expected("end of line and an indented block"));
            }
            return Ok((None, vec![self.statement()?]));
        }
        self.bump();
        if !self.at(T::Indent) {
            self.expected("an indented block");
            return Ok((None, Vec::new()));
        }
        self.bump();
        let doc = if allow_doc && self.at_docstring() { Some(self.docstring()?) } else { None };
        let mut body = Vec::new();
        self.block_lines(|p| {
            body.push(p.statement()?);
            Ok(())
        });
        Ok((doc, body))
    }

    fn block(&mut self) -> PResult<Vec<Stmt>> {
        Ok(self.suite(false)?.1)
    }

    fn statement(&mut self) -> PResult<Stmt> {
        self.nested(|p| p.statement_inner())
    }

    fn statement_inner(&mut self) -> PResult<Stmt> {
        let start = self.tok().span;
        match self.kind() {
            T::Return => {
                self.bump();
                let value = self.expr()?;
                let span = self.span_from(start);
                self.expect_line_end()?;
                Ok(Stmt::Return { value, span })
            }
            T::Assert | T::Assume => {
                let is_assert = self.bump().kind == T::Assert;
                let cond = self.expr()?;
                let message = if self.eat(T::Comma) { Some(self.expr()?) } else { None };
                let span = self.span_from(start);
                self.expect_line_end()?;
                Ok(if is_assert { Stmt::Assert { cond, message, span } } else { Stmt::Assume { cond, message, span } })
            }
            T::Pass => {
                self.bump();
                self.expect_line_end()?;
                Ok(Stmt::Pass { span: start })
            }
            _ if self.at_name() && self.nth(1) == T::Assign => {
                let name = self.ident("a name")?;
                self.bump();
                let value = self.expr()?;
                let span = self.span_from(start);
                self.expect_line_end()?;
                Ok(Stmt::Let { name, value, span })
            }
            _ if self.at_name() && self.nth(1) == T::Colon => Err(self.error_here("local names have no type annotation; write `name = value`")),
            T::If => self.if_stmt(),
            T::Match => self.match_stmt(),
            T::Rule => self.rule(Vec::new()).map(Stmt::Rule),
            T::At => {
                let decorators = self.decorators()?;
                if !self.at(T::Rule) {
                    return Err(self.error_here("inside a function, only a `rule` can have decorators (`@expect`)"));
                }
                self.rule(decorators).map(Stmt::Rule)
            }
            T::For => {
                self.bump();
                let var = self.ident("a loop variable name")?;
                self.expect(T::In, "`in`")?;
                let iter = self.expr()?;
                self.expect(T::Colon, "`:`")?;
                let body = self.block()?;
                Ok(Stmt::RuleLoop { var, iter, body, span: self.span_from(start) })
            }
            T::String => Err(self.error_here("a string line is only allowed first in a `def` (docstring) or a `rule` block (quote)")),
            T::Def | T::Class | T::From => Err(self.error_here("definitions are only allowed at the top level")),
            T::Elif | T::Else => Err(self.error_here("`elif` and `else` need a matching `if` just before")),
            T::Case => Err(self.error_here("`case` is only allowed inside `match`")),
            _ if self.at_expr_start() => {
                let expr = self.expr()?;
                self.error_at(expr.span, "an expression is not a statement; did you mean `return ...`?");
                Err(Failed)
            }
            _ => Err(self.expected("a statement")),
        }
    }

    fn if_stmt(&mut self) -> PResult<Stmt> {
        let start = self.bump().span;
        let mut branches = Vec::new();
        loop {
            if branches.len() as u32 >= MAX_CHAIN {
                return Err(self.error_here("too deeply nested"));
            }
            let cond = self.expr()?;
            self.expect(T::Colon, "`:`")?;
            branches.push((cond, self.block()?));
            if !self.eat(T::Elif) {
                break;
            }
        }
        let else_ = if self.eat(T::Else) {
            self.expect(T::Colon, "`:`")?;
            Some(self.block()?)
        } else {
            None
        };
        Ok(Stmt::If { branches, else_, span: self.span_from(start) })
    }

    fn match_stmt(&mut self) -> PResult<Stmt> {
        let start = self.bump().span;
        let scrutinee = self.expr()?;
        self.expect(T::Colon, "`:`")?;
        let mut cases = Vec::new();
        if self.open_block() {
            self.block_lines(|p| {
                let case = p.expect(T::Case, "`case`")?;
                let mut patterns = vec![p.pattern()?];
                while p.eat(T::Pipe) {
                    patterns.push(p.pattern()?);
                }
                p.expect(T::Colon, "`:`")?;
                let body = p.block()?;
                cases.push(Case { patterns, body, span: p.span_from(case) });
                Ok(())
            });
        }
        Ok(Stmt::Match { scrutinee, cases, span: self.span_from(start) })
    }

    fn pattern(&mut self) -> PResult<Pattern> {
        match self.kind() {
            T::Minus | T::Int => {
                let start = self.tok().span;
                let sign = if self.eat(T::Minus) { "-" } else { "" };
                let digits = self.expect(T::Int, "an integer")?;
                Ok(Pattern::Int(format!("{sign}{}", self.text(digits).replace('_', "")), self.span_from(start)))
            }
            T::None => Ok(Pattern::None(self.bump().span)),
            _ if self.at_name() => {
                let first = self.ident("a pattern")?;
                if !self.at(T::Dot) {
                    return Ok(if first.name == "_" { Pattern::Wildcard(first.span) } else { Pattern::Name(first) });
                }
                let mut path = vec![first];
                while self.eat(T::Dot) {
                    path.push(self.ident("a variant name")?);
                }
                Ok(Pattern::Path(path))
            }
            _ => Err(self.expected("a pattern (`_`, `None`, an integer, a name or `Enum.VARIANT`)")),
        }
    }

    fn rule(&mut self, decorators: Vec<Decorator>) -> PResult<Rule> {
        let start = self.bump().span;
        if !self.at_name() && !matches!(self.kind(), T::String | T::LParen) {
            return Err(self.expected("the rule's citation string, like `rule \"77.1\":`"));
        }
        let cite = self.expr_bp(Prec::IfElse)?;
        let cond = if self.eat(T::If) {
            RuleCond::If(self.expr()?)
        } else if self.eat(T::Else) {
            RuleCond::Else
        } else {
            RuleCond::Always
        };
        let mut beats = Vec::new();
        if self.eat(T::Comma) {
            let keyword = self.expect(T::Beats, "`beats`")?;
            loop {
                beats.push(self.expr()?);
                if !self.eat(T::Comma) {
                    break;
                }
            }
            if matches!(cond, RuleCond::Else) {
                let span = self.span_from(keyword);
                self.error_at(span, "an `else` rule cannot beat other rules");
            }
        }
        self.expect(T::Colon, "`:`")?;
        let (quote, body) = self.suite(true)?;
        Ok(Rule { decorators, cite, cond, beats, quote, body, span: self.span_from(start) })
    }

    // ---- expressions ----

    fn at_expr_start(&self) -> bool {
        self.at_name()
            || matches!(
                self.kind(),
                T::Int
                    | T::Number
                    | T::Percent
                    | T::Money
                    | T::String
                    | T::True
                    | T::False
                    | T::None
                    | T::LParen
                    | T::LBracket
                    | T::LBrace
                    | T::Minus
                    | T::Not
                    | T::Lambda
            )
    }

    fn expr(&mut self) -> PResult<Expr> {
        self.expr_bp(Prec::Lowest)
    }

    /// Pratt loop: parse operators that bind tighter than `min`.
    fn expr_bp(&mut self, min: Prec) -> PResult<Expr> {
        self.nested(|p| {
            if min == Prec::Lowest && p.at(T::Lambda) {
                return p.lambda_expr();
            }
            let mut lhs = p.prefix()?;
            let mut chain = 0u32;
            loop {
                let prec = match p.kind() {
                    T::If => Prec::IfElse,
                    T::Or => Prec::Or,
                    T::And => Prec::And,
                    T::EqEq | T::NotEq | T::Lt | T::Le | T::Gt | T::Ge | T::In | T::Is => Prec::Compare,
                    T::Not if p.nth(1) == T::In => Prec::Compare,
                    T::Plus | T::Minus => Prec::Add,
                    T::Star | T::Slash => Prec::Mul,
                    T::StarStar => Prec::Pow,
                    _ => break,
                };
                if prec <= min {
                    break;
                }
                chain += 1;
                if chain > MAX_CHAIN {
                    return Err(p.error_here("too deeply nested"));
                }
                if let Some(op) = p.cmp_op() {
                    // `a < b <= c` is one chain, not nested comparisons.
                    let mut rest = vec![(op, p.expr_bp(Prec::Compare)?)];
                    while let Some(op) = p.cmp_op() {
                        rest.push((op, p.expr_bp(Prec::Compare)?));
                    }
                    let span = p.span_from(lhs.span);
                    lhs = Expr { kind: ExprKind::Compare { first: Box::new(lhs), rest }, span };
                    continue;
                }
                let kind = p.bump().kind;
                lhs = if kind == T::If {
                    // `then if cond else else_`: cond is an `or` expression, else_ nests to the right.
                    let cond = p.expr_bp(Prec::IfElse)?;
                    p.expect(T::Else, "`else`")?;
                    let else_ = p.expr_bp(Prec::Lowest)?;
                    let span = lhs.span.to(else_.span);
                    Expr { kind: ExprKind::IfElse { cond: Box::new(cond), then: Box::new(lhs), else_: Box::new(else_) }, span }
                } else {
                    let op = match kind {
                        T::Or => BinOp::Or,
                        T::And => BinOp::And,
                        T::Plus => BinOp::Add,
                        T::Minus => BinOp::Sub,
                        T::Star => BinOp::Mul,
                        T::StarStar => BinOp::Pow,
                        _ => BinOp::Div,
                    };
                    // `**` is right associative and binds tighter than a unary minus on its left.
                    let rhs = if op == BinOp::Pow { p.expr_bp(Prec::Unary)? } else { p.expr_bp(prec)? };
                    let span = lhs.span.to(rhs.span);
                    Expr { kind: ExprKind::Binary { op, lhs: Box::new(lhs), rhs: Box::new(rhs) }, span }
                };
            }
            Ok(lhs)
        })
    }

    /// A comparison operator at the current token (`not in` and `is not` are two tokens); consumed.
    fn cmp_op(&mut self) -> Option<CmpOp> {
        let op = match (self.kind(), self.nth(1)) {
            (T::Not, T::In) => CmpOp::NotIn,
            (T::Is, T::Not) => CmpOp::IsNot,
            (T::In, _) => CmpOp::In,
            (T::Is, _) => CmpOp::Is,
            (kind, _) => cmp_op(kind)?,
        };
        self.bump();
        if matches!(op, CmpOp::NotIn | CmpOp::IsNot) {
            self.bump();
        }
        Some(op)
    }

    fn prefix(&mut self) -> PResult<Expr> {
        let (op, prec) = match self.kind() {
            T::Not => (UnOp::Not, Prec::Not),
            T::Minus => (UnOp::Neg, Prec::Unary),
            _ => {
                let atom = self.atom()?;
                return self.postfix(atom);
            }
        };
        let start = self.bump().span;
        let expr = self.expr_bp(prec)?;
        let span = start.to(expr.span);
        Ok(Expr { kind: ExprKind::Unary { op, expr: Box::new(expr) }, span })
    }

    fn postfix(&mut self, mut expr: Expr) -> PResult<Expr> {
        let mut chain = 0u32;
        loop {
            let start = expr.span;
            let kind = match self.kind() {
                T::LParen => {
                    chain += 1;
                    if chain > MAX_CHAIN {
                        return Err(self.error_here("too deeply nested"));
                    }
                    self.bump();
                    ExprKind::Call { func: Box::new(expr), args: self.call_args()? }
                }
                T::Dot => {
                    chain += 1;
                    if chain > MAX_CHAIN {
                        return Err(self.error_here("too deeply nested"));
                    }
                    self.bump();
                    ExprKind::Attr { base: Box::new(expr), attr: self.ident("an attribute name")? }
                }
                T::LBracket => {
                    chain += 1;
                    if chain > MAX_CHAIN {
                        return Err(self.error_here("too deeply nested"));
                    }
                    self.bump();
                    let index = self.expr()?;
                    self.expect(T::RBracket, "`]`")?;
                    ExprKind::Index { base: Box::new(expr), index: Box::new(index) }
                }
                _ => return Ok(expr),
            };
            expr = Expr { kind, span: self.span_from(start) };
        }
    }

    /// After `(`: arguments up to and including `)`. A generator must be the only argument.
    fn call_args(&mut self) -> PResult<Vec<Arg>> {
        let mut args: Vec<Arg> = Vec::new();
        while !self.eat(T::RParen) {
            if self.at_name() && self.nth(1) == T::Assign {
                let name = self.ident("an argument name")?;
                self.bump();
                let value = self.expr()?;
                args.push(Arg { name: Some(name), value });
            } else {
                let value = self.expr()?;
                if self.at(T::For) {
                    if !args.is_empty() {
                        return Err(self.error_here("a generator must be the only argument of a call"));
                    }
                    let generator = self.generator(value)?;
                    args.push(Arg { name: None, value: generator });
                    self.expect(T::RParen, "`)`: a generator must be the only argument of a call")?;
                    break;
                }
                if args.iter().any(|a| a.name.is_some()) {
                    self.error_at(value.span, "positional argument after keyword argument");
                }
                args.push(Arg { name: None, value });
            }
            if !self.eat(T::Comma) {
                self.expect(T::RParen, "`,` or `)`")?;
                break;
            }
        }
        Ok(args)
    }

    /// `lambda x[, y...]: expr`
    fn lambda_expr(&mut self) -> PResult<Expr> {
        let start = self.bump().span;
        let mut params = Vec::new();
        if !self.at(T::Colon) {
            params.push(self.ident("a parameter name")?);
            while self.eat(T::Comma) {
                params.push(self.ident("a parameter name")?);
            }
        }
        self.expect(T::Colon, "`:`")?;
        let body = self.expr()?;
        let span = self.span_from(start);
        Ok(Expr { kind: ExprKind::Lambda { params, body: Box::new(body) }, span })
    }

    /// At `for`: `elem for var[, var2...] in iter [if cond]`.
    fn generator(&mut self, elem: Expr) -> PResult<Expr> {
        self.bump();
        let mut vars = vec![self.ident("a loop variable name")?];
        while self.eat(T::Comma) {
            vars.push(self.ident("a loop variable name")?);
        }
        self.expect(T::In, "`in`")?;
        let iter = self.expr_bp(Prec::IfElse)?;
        let cond = if self.eat(T::If) { Some(Box::new(self.expr_bp(Prec::IfElse)?)) } else { None };
        let span = self.span_from(elem.span);
        Ok(Expr { kind: ExprKind::Generator { elem: Box::new(elem), vars, iter: Box::new(iter), cond }, span })
    }

    fn atom(&mut self) -> PResult<Expr> {
        let t = self.tok();
        let text = self.text(t.span);
        let kind = match t.kind {
            T::Int => ExprKind::Int(text.replace('_', "")),
            T::Number => ExprKind::Number(text.replace('_', "")),
            T::Percent => ExprKind::Percent(text.replace(['_', '%'], "")),
            T::Money => {
                let currency = if text.starts_with('$') { Currency::Usd } else { Currency::Eur };
                let amount = text.trim_start_matches(['$', '€']).replace(['_', '%'], "");
                ExprKind::Money { currency, amount }
            }
            T::String => {
                let lit = self.strlit("a string")?;
                return Ok(Expr { kind: ExprKind::Str(lit.value), span: lit.span });
            }
            T::True => ExprKind::Bool(true),
            T::False => ExprKind::Bool(false),
            T::None => ExprKind::None,
            T::Name | T::Match | T::Case | T::Rule | T::Beats => ExprKind::Name(Ident { name: text.to_string(), span: t.span }),
            T::LParen => {
                self.bump();
                let mut inner = self.expr()?;
                if self.at(T::For) {
                    let mut generator = self.generator(inner)?;
                    self.expect(T::RParen, "`)`")?;
                    generator.span = self.span_from(t.span);
                    return Ok(generator);
                }
                if self.at(T::Comma) {
                    return Err(self.error_here("tuples are not supported"));
                }
                self.expect(T::RParen, "`)`")?;
                inner.span = self.span_from(t.span);
                return Ok(inner);
            }
            T::LBracket => {
                self.bump();
                let mut items = Vec::new();
                while !self.eat(T::RBracket) {
                    let item = self.expr()?;
                    if items.is_empty() && self.at(T::For) {
                        let generator = self.generator(item)?;
                        self.expect(T::RBracket, "`]`")?;
                        return Ok(Expr { kind: ExprKind::Comprehension(Box::new(generator)), span: self.span_from(t.span) });
                    }
                    items.push(item);
                    if !self.eat(T::Comma) {
                        self.expect(T::RBracket, "`,` or `]`")?;
                        break;
                    }
                }
                return Ok(Expr { kind: ExprKind::List(items), span: self.span_from(t.span) });
            }
            T::LBrace => {
                self.bump();
                let mut pairs = Vec::new();
                while !self.eat(T::RBrace) {
                    let key = self.expr()?;
                    self.expect(T::Colon, "`:` and the value")?;
                    pairs.push((key, self.expr()?));
                    if !self.eat(T::Comma) {
                        self.expect(T::RBrace, "`,` or `}`")?;
                        break;
                    }
                }
                return Ok(Expr { kind: ExprKind::Dict(pairs), span: self.span_from(t.span) });
            }
            _ => return Err(self.expected("an expression")),
        };
        self.bump();
        Ok(Expr { kind, span: t.span })
    }
}

fn cmp_op(kind: T) -> Option<CmpOp> {
    Some(match kind {
        T::EqEq => CmpOp::Eq,
        T::NotEq => CmpOp::Ne,
        T::Lt => CmpOp::Lt,
        T::Le => CmpOp::Le,
        T::Gt => CmpOp::Gt,
        T::Ge => CmpOp::Ge,
        _ => return None,
    })
}

/// Docstring cleanup like Python's `inspect.cleandoc`: trim the first line, remove the common
/// indentation of the others, drop leading and trailing blank lines.
fn clean_doc(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let is_blank = |l: &str| l.trim_matches([' ', '\t']).is_empty();
    let indent = lines.iter().skip(1).filter(|l| !is_blank(l)).map(|l| l.len() - l.trim_start_matches([' ', '\t']).len()).min().unwrap_or(0);
    let mut out: Vec<&str> = Vec::with_capacity(lines.len());
    for (i, line) in lines.iter().enumerate() {
        out.push(if i == 0 {
            line.trim()
        } else if is_blank(line) {
            ""
        } else {
            line[indent..].trim_end()
        });
    }
    let first = out.iter().position(|l| !l.is_empty()).unwrap_or(out.len());
    let last = out.iter().rposition(|l| !l.is_empty()).map_or(first, |i| i + 1);
    out[first..last].join("\n")
}

// ---- dump ----

/// Compact, span-free dump of a module: items and statements one per line (indented by
/// nesting), expressions as S-expressions. Used by snapshot tests.
pub fn dump(module: &Module) -> String {
    let mut out = String::new();
    if let Some(doc) = &module.doc {
        line(&mut out, 0, format!("doc {doc:?}"));
    }
    for item in &module.items {
        dump_item(&mut out, item);
    }
    out
}

fn line(out: &mut String, depth: usize, text: String) {
    let _ = writeln!(out, "{}{}", "  ".repeat(depth), text);
}

fn dump_item(out: &mut String, item: &Item) {
    match item {
        Item::Assert(s) => dump_stmts(out, 0, std::slice::from_ref(s.as_ref())),
        Item::Import(i) => line(out, 0, format!("from {} import {}", path(&i.module), names(&i.names))),
        Item::Enum(e) => {
            line(out, 0, format!("enum {}", e.name.name));
            if let Some(doc) = &e.doc {
                line(out, 1, format!("doc {doc:?}"));
            }
            for v in &e.variants {
                line(out, 1, v.name.clone());
            }
        }
        Item::Record(r) => {
            line(out, 0, format!("record {}", r.name.name));
            if let Some(doc) = &r.doc {
                line(out, 1, format!("doc {doc:?}"));
            }
            for f in &r.fields {
                line(out, 1, format!("{}: {}", f.name.name, ty(&f.ty)));
            }
            for inv in &r.invariants {
                match &inv.message {
                    Some(m) => line(out, 1, format!("assume {}, {}", expr(&inv.cond), expr(m))),
                    None => line(out, 1, format!("assume {}", expr(&inv.cond))),
                }
            }
        }
        Item::Const(c) => {
            dump_decorators(out, 0, &c.decorators);
            let annot = c.ty.as_ref().map_or(String::new(), |t| format!(": {}", ty(t)));
            line(out, 0, format!("const {}{} = {}", c.name.name, annot, expr(&c.value)));
        }
        Item::Func(f) => {
            dump_decorators(out, 0, &f.decorators);
            let kw = match f.kind {
                FuncKind::Def => "def",
                FuncKind::Property => "test",
                FuncKind::Explore => "explore",
            };
            let params: Vec<String> = f.params.iter().map(|p| format!("{}: {}", p.name.name, ty(&p.ty))).collect();
            let ret = f.ret.as_ref().map_or(String::new(), |t| format!(" -> {}", ty(t)));
            line(out, 0, format!("{kw} {}({}){}", f.name.name, params.join(", "), ret));
            if let Some(doc) = &f.doc {
                line(out, 1, format!("doc {doc:?}"));
            }
            dump_stmts(out, 1, &f.body);
        }
        Item::Test(t) => dump_test(out, 0, t),
        Item::TestLoop(l) => {
            let vars = names(&l.vars);
            let iter = match &l.iter {
                TestLoopIter::Expr(e) => expr(e),
                TestLoopIter::Tuples { rows, .. } => {
                    let rs: Vec<String> = rows
                        .iter()
                        .map(|r| format!("({})", r.items.iter().map(expr).collect::<Vec<_>>().join(", ")))
                        .collect();
                    format!("[{}]", rs.join(", "))
                }
            };
            line(out, 0, format!("for {vars} in {iter}"));
            for t in &l.tests {
                dump_test(out, 1, t);
            }
        }
    }
}

fn dump_test(out: &mut String, depth: usize, t: &TestDef) {
    let at = t.at.as_ref().map_or(String::new(), |e| format!(" at {}", expr(e)));
    line(out, depth, format!("test {:?}{at}", t.name.value));
    if let Some(doc) = &t.doc {
        line(out, depth + 1, format!("doc {doc:?}"));
    }
    dump_stmts(out, depth + 1, &t.body);
}

fn dump_decorators(out: &mut String, depth: usize, decorators: &[Decorator]) {
    for d in decorators {
        if d.args.is_empty() {
            line(out, depth, format!("@{}", d.name.name));
        } else {
            line(out, depth, format!("@{}({})", d.name.name, args(&d.args, ", ")));
        }
    }
}

fn dump_stmts(out: &mut String, depth: usize, stmts: &[Stmt]) {
    for s in stmts {
        match s {
            Stmt::Let { name, value, .. } => line(out, depth, format!("let {} = {}", name.name, expr(value))),
            Stmt::Return { value, .. } => line(out, depth, format!("return {}", expr(value))),
            Stmt::If { branches, else_, .. } => {
                for (i, (cond, body)) in branches.iter().enumerate() {
                    line(out, depth, format!("{} {}", if i == 0 { "if" } else { "elif" }, expr(cond)));
                    dump_stmts(out, depth + 1, body);
                }
                if let Some(body) = else_ {
                    line(out, depth, "else".into());
                    dump_stmts(out, depth + 1, body);
                }
            }
            Stmt::Match { scrutinee, cases, .. } => {
                line(out, depth, format!("match {}", expr(scrutinee)));
                for c in cases {
                    line(out, depth + 1, format!("case {}", c.patterns.iter().map(pattern).collect::<Vec<_>>().join(" | ")));
                    dump_stmts(out, depth + 2, &c.body);
                }
            }
            Stmt::RuleLoop { var, iter, body, .. } => {
                line(out, depth, format!("for {} in {}", var.name, expr(iter)));
                dump_stmts(out, depth + 1, body);
            }
            Stmt::Rule(r) => {
                dump_decorators(out, depth, &r.decorators);
                let mut head = format!("rule {}", expr(&r.cite));
                match &r.cond {
                    RuleCond::Always => {}
                    RuleCond::If(c) => {
                        let _ = write!(head, " if {}", expr(c));
                    }
                    RuleCond::Else => head.push_str(" else"),
                }
                if !r.beats.is_empty() {
                    let beats: Vec<String> = r.beats.iter().map(expr).collect();
                    let _ = write!(head, " beats {}", beats.join(" "));
                }
                line(out, depth, head);
                if let Some(q) = &r.quote {
                    line(out, depth + 1, format!("quote {:?}", q.value));
                }
                dump_stmts(out, depth + 1, &r.body);
            }
            Stmt::Assert { cond, message: Some(m), .. } => line(out, depth, format!("assert {}, {}", expr(cond), expr(m))),
            Stmt::Assert { cond, message: None, .. } => line(out, depth, format!("assert {}", expr(cond))),
            Stmt::Assume { cond, message: Some(m), .. } => line(out, depth, format!("assume {}, {}", expr(cond), expr(m))),
            Stmt::Assume { cond, message: None, .. } => line(out, depth, format!("assume {}", expr(cond))),
            Stmt::Pass { .. } => line(out, depth, "pass".into()),
        }
    }
}

fn path(ids: &[Ident]) -> String {
    ids.iter().map(|i| i.name.as_str()).collect::<Vec<_>>().join(".")
}

fn names(ids: &[Ident]) -> String {
    ids.iter().map(|i| i.name.as_str()).collect::<Vec<_>>().join(", ")
}

fn ty(t: &TypeExpr) -> String {
    if t.args.is_empty() {
        return t.name.name.clone();
    }
    let args: Vec<String> = t.args.iter().map(ty).collect();
    format!("{}[{}]", t.name.name, args.join(", "))
}

fn pattern(p: &Pattern) -> String {
    match p {
        Pattern::Int(n, _) => n.clone(),
        Pattern::Wildcard(_) => "_".into(),
        Pattern::None(_) => "None".into(),
        Pattern::Name(i) => i.name.clone(),
        Pattern::Path(ids) => path(ids),
    }
}

fn args(args: &[Arg], sep: &str) -> String {
    let parts: Vec<String> = args
        .iter()
        .map(|a| match &a.name {
            Some(n) => format!("{}={}", n.name, expr(&a.value)),
            None => expr(&a.value),
        })
        .collect();
    parts.join(sep)
}

fn expr(e: &Expr) -> String {
    match &e.kind {
        ExprKind::Int(v) | ExprKind::Number(v) => v.clone(),
        ExprKind::Percent(v) => format!("{v}%"),
        ExprKind::Money { currency: Currency::Usd, amount } => format!("${amount}"),
        ExprKind::Money { currency: Currency::Eur, amount } => format!("€{amount}"),
        ExprKind::Str(s) => format!("{s:?}"),
        ExprKind::Bool(b) => if *b { "True" } else { "False" }.into(),
        ExprKind::None => "None".into(),
        ExprKind::Name(i) => i.name.clone(),
        ExprKind::Attr { base, attr } => format!("{}.{}", expr(base), attr.name),
        ExprKind::Call { func, args: a } if a.is_empty() => format!("(call {})", expr(func)),
        ExprKind::Call { func, args: a } => format!("(call {} {})", expr(func), args(a, " ")),
        ExprKind::Index { base, index } => format!("(index {} {})", expr(base), expr(index)),
        ExprKind::Unary { op: UnOp::Neg, expr: x } => format!("(neg {})", expr(x)),
        ExprKind::Unary { op: UnOp::Not, expr: x } => format!("(not {})", expr(x)),
        ExprKind::Binary { op, lhs, rhs } => {
            let op = match op {
                BinOp::Add => "+",
                BinOp::Sub => "-",
                BinOp::Mul => "*",
                BinOp::Div => "/",
                BinOp::Pow => "**",
                BinOp::And => "and",
                BinOp::Or => "or",
            };
            format!("({op} {} {})", expr(lhs), expr(rhs))
        }
        ExprKind::Compare { first, rest } => {
            let mut s = format!("(cmp {}", expr(first));
            for (op, e) in rest {
                let op = match op {
                    CmpOp::Eq => "==",
                    CmpOp::Ne => "!=",
                    CmpOp::Lt => "<",
                    CmpOp::Le => "<=",
                    CmpOp::Gt => ">",
                    CmpOp::Ge => ">=",
                    CmpOp::In => "in",
                    CmpOp::NotIn => "not in",
                    CmpOp::Is => "is",
                    CmpOp::IsNot => "is not",
                };
                let _ = write!(s, " {op} {}", expr(e));
            }
            s + ")"
        }
        ExprKind::IfElse { cond, then, else_ } => format!("(if {} {} {})", expr(cond), expr(then), expr(else_)),
        ExprKind::List(items) => {
            let items: Vec<String> = items.iter().map(expr).collect();
            format!("(list{})", items.iter().map(|i| format!(" {i}")).collect::<String>())
        }
        ExprKind::Comprehension(g) => format!("(list {})", expr(g)),
        ExprKind::Dict(pairs) => {
            format!("(dict{})", pairs.iter().map(|(k, v)| format!(" {}: {}", expr(k), expr(v))).collect::<String>())
        }
        ExprKind::Generator { elem, vars, iter, cond } => {
            let cond = cond.as_ref().map_or(String::new(), |c| format!(" if {}", expr(c)));
            let vars = names(vars);
            format!("(gen {} for {vars} in {}{})", expr(elem), expr(iter), cond)
        }
        ExprKind::Lambda { params, body } => format!("(lambda ({}) {})", names(params), expr(body)),
    }
}
