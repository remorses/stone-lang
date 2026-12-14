//! Tokens with Python indentation (INDENT/DEDENT), following ruff_python_parser's lexer.
//! Trivia never reaches the parser: comments, blank lines and newlines inside `()`/`[]`/`{}`
//! produce no token. Literal values are read back from the token's span.

use crate::diag::{Diagnostic, FileId, Span};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TokenKind {
    Name,
    Int,
    Number,
    Percent,
    Money,
    String,
    /// End of a logical line.
    Newline,
    Indent,
    Dedent,
    Eof,
    /// A character the lexer rejected; the error is already reported.
    Unknown,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Colon,
    Pipe,
    Comma,
    Dot,
    Arrow,
    At,
    Assign,
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Star,
    /// `**`
    StarStar,
    Slash,
    Class,
    Def,
    Return,
    If,
    Elif,
    Else,
    Match,
    Case,
    Rule,
    Beats,
    Assert,
    Assume,
    From,
    Import,
    And,
    Or,
    Not,
    True,
    False,
    None,
    Pass,
    For,
    In,
    Is,
    Lambda,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

/// Lex a whole file. The token list always ends with `Eof`, after one `Newline` for an
/// unfinished line and one `Dedent` per open block.
pub fn lex(src: &str, file: FileId) -> (Vec<Token>, Vec<Diagnostic>) {
    let lexer = Lexer {
        src,
        bytes: src.as_bytes(),
        pos: 0,
        file,
        tokens: Vec::new(),
        diags: Vec::new(),
        indents: vec![0],
        open: Vec::new(),
        line_has_tokens: false,
    };
    lexer.run()
}

fn keyword(text: &str) -> Option<TokenKind> {
    use TokenKind as T;
    Some(match text {
        "class" => T::Class,
        "def" => T::Def,
        "return" => T::Return,
        "if" => T::If,
        "elif" => T::Elif,
        "else" => T::Else,
        "match" => T::Match,
        "case" => T::Case,
        "rule" => T::Rule,
        "beats" => T::Beats,
        "assert" => T::Assert,
        "assume" => T::Assume,
        "from" => T::From,
        "import" => T::Import,
        "and" => T::And,
        "or" => T::Or,
        "not" => T::Not,
        "True" => T::True,
        "False" => T::False,
        "None" => T::None,
        "pass" => T::Pass,
        "for" => T::For,
        "in" => T::In,
        "is" => T::Is,
        "lambda" => T::Lambda,
        _ => return None,
    })
}

/// Value of a string token: quotes removed, escapes applied. Never fails; unterminated
/// strings and unknown escapes (already reported by the lexer) are kept as written.
pub fn string_value(raw: &str) -> String {
    let quote = if raw.starts_with('\'') { "'" } else { "\"" };
    let n = if raw.starts_with(&quote.repeat(3)) { 3 } else { 1 };
    let close = quote.repeat(n);
    let body = raw.get(n..).unwrap_or("");
    let body = if raw.len() >= 2 * n && body.ends_with(&close) { &body[..body.len() - n] } else { body };
    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(c @ ('\\' | '"' | '\'')) => out.push(c),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

struct Lexer<'s> {
    src: &'s str,
    bytes: &'s [u8],
    pos: usize,
    file: FileId,
    tokens: Vec<Token>,
    diags: Vec<Diagnostic>,
    /// Indentation columns of the open blocks; the bottom is always 0.
    indents: Vec<usize>,
    /// Offsets of the open `(`, `[` and `{`. Newlines inside them are not logical.
    open: Vec<usize>,
    line_has_tokens: bool,
}

impl Lexer<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn peek_at(&self, n: usize) -> Option<u8> {
        self.bytes.get(self.pos + n).copied()
    }

    fn char_len(&self) -> usize {
        self.src[self.pos..].chars().next().map_or(0, char::len_utf8)
    }

    fn error(&mut self, start: usize, end: usize, message: impl Into<String>) {
        self.diags.push(Diagnostic::error("syntax", message, Span::new(self.file, start, end)));
    }

    fn push(&mut self, kind: TokenKind, start: usize, end: usize) {
        use TokenKind as T;
        if !matches!(kind, T::Newline | T::Indent | T::Dedent | T::Eof) {
            self.line_has_tokens = true;
        }
        self.tokens.push(Token { kind, span: Span::new(self.file, start, end) });
    }

    fn run(mut self) -> (Vec<Token>, Vec<Diagnostic>) {
        use TokenKind as T;
        let mut line_start = true;
        loop {
            if line_start {
                line_start = false;
                self.indentation();
            }
            while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\x0c')) {
                self.pos += 1;
            }
            let start = self.pos;
            let Some(b) = self.peek() else { break };
            match b {
                b'#' => {
                    while !matches!(self.peek(), None | Some(b'\n')) {
                        self.pos += 1;
                    }
                }
                b'\n' => {
                    self.pos += 1;
                    if let Some(&open) = self.open.last()
                        && self.next_line_starts_statement()
                    {
                        // A bracket left open: end the logical line here, like ruff's re-lexing.
                        self.error(open, open + 1, "this bracket is never closed");
                        self.open.clear();
                    }
                    if self.open.is_empty() {
                        if self.line_has_tokens {
                            self.push(T::Newline, start, start + 1);
                            self.line_has_tokens = false;
                        }
                        line_start = true;
                    }
                }
                b'\\' if self.peek_at(1) == Some(b'\n') => self.pos += 2,
                b'\\' if self.peek_at(1) == Some(b'\r') && self.peek_at(2) == Some(b'\n') => self.pos += 3,
                b'"' | b'\'' => self.string(b),
                b'0'..=b'9' => {
                    let kind = self.number();
                    self.push(kind, start, self.pos);
                }
                b'$' => self.money(1),
                b if b.is_ascii_alphabetic() || b == b'_' => {
                    while self.peek().is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_') {
                        self.pos += 1;
                    }
                    let kind = keyword(&self.src[start..self.pos]).unwrap_or(T::Name);
                    self.push(kind, start, self.pos);
                }
                _ if self.src[start..].starts_with('€') => self.money('€'.len_utf8()),
                _ => self.punct(),
            }
        }
        let end = self.src.len();
        if let Some(&open) = self.open.last() {
            self.error(open, open + 1, "this bracket is never closed");
        }
        if self.line_has_tokens {
            self.push(T::Newline, end, end);
        }
        for _ in 1..self.indents.len() {
            self.push(T::Dedent, end, end);
        }
        self.push(T::Eof, end, end);
        (self.tokens, self.diags)
    }

    /// The next line starts with a keyword that cannot appear inside brackets.
    fn next_line_starts_statement(&self) -> bool {
        let rest = self.src[self.pos..].trim_start_matches([' ', '\t']);
        let word: &str = rest.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').next().unwrap_or("");
        matches!(word, "def" | "class" | "from" | "import" | "return" | "assert" | "assume" | "pass" | "elif")
    }

    /// At the start of a line outside brackets: measure the indentation and emit
    /// `Indent` or `Dedent`s. Blank and comment-only lines emit nothing.
    fn indentation(&mut self) {
        use TokenKind as T;
        let start = self.pos;
        let mut tab = None;
        while let Some(b) = self.peek() {
            match b {
                b' ' | b'\x0c' => {}
                b'\t' => {
                    tab.get_or_insert(self.pos);
                }
                _ => break,
            }
            self.pos += 1;
        }
        if matches!(self.peek(), None | Some(b'\n' | b'\r' | b'#')) {
            return;
        }
        if let Some(tab) = tab {
            self.error(tab, tab + 1, "tabs are not allowed in indentation; use spaces");
        }
        let col = self.pos - start;
        let top = self.indents.last().copied().unwrap_or(0);
        if col > top {
            self.indents.push(col);
            self.push(T::Indent, start, self.pos);
        } else if col < top {
            while let [.., outer, inner] = self.indents[..] {
                if col >= inner {
                    break;
                }
                if col > outer {
                    // Between two levels: report, and keep the line in the inner block.
                    self.error(start, self.pos, "unindent does not match any outer indentation level");
                    if let Some(last) = self.indents.last_mut() {
                        *last = col;
                    }
                    break;
                }
                self.indents.pop();
                self.push(T::Dedent, self.pos, self.pos);
            }
        }
    }

    fn string(&mut self, quote: u8) {
        let start = self.pos;
        let triple = self.peek_at(1) == Some(quote) && self.peek_at(2) == Some(quote);
        self.pos += if triple { 3 } else { 1 };
        loop {
            match self.peek() {
                None => {
                    self.error(start, self.pos, "unterminated string");
                    break;
                }
                Some(b'\n') if !triple => {
                    self.error(start, self.pos, "unterminated string");
                    break;
                }
                Some(b'\\') => {
                    let escape = self.pos;
                    self.pos += 1;
                    match self.peek() {
                        Some(b'n' | b't' | b'\\' | b'"' | b'\'') => self.pos += 1,
                        None | Some(b'\n') => self.error(escape, escape + 1, "unknown escape; use \\n \\t \\\\ \\\" or \\'"),
                        Some(_) => {
                            self.pos += self.char_len();
                            self.error(escape, self.pos, "unknown escape; use \\n \\t \\\\ \\\" or \\'");
                        }
                    }
                }
                Some(b) if b == quote => {
                    if !triple {
                        self.pos += 1;
                        break;
                    }
                    if self.peek_at(1) == Some(quote) && self.peek_at(2) == Some(quote) {
                        self.pos += 3;
                        break;
                    }
                    self.pos += 1;
                }
                Some(_) => self.pos += self.char_len(),
            }
        }
        self.push(TokenKind::String, start, self.pos);
    }

    fn digits(&mut self) {
        while matches!(self.peek(), Some(b'0'..=b'9' | b'_')) {
            self.pos += 1;
        }
    }

    /// At a digit. Returns `Int`, `Number` or `Percent`; the caller pushes the token.
    fn number(&mut self) -> TokenKind {
        let start = self.pos;
        self.digits();
        let mut kind = TokenKind::Int;
        if self.peek() == Some(b'.') && self.peek_at(1).is_some_and(|b| b.is_ascii_digit()) {
            self.pos += 1;
            self.digits();
            kind = TokenKind::Number;
        }
        let text = &self.src[start..self.pos];
        if text.contains("__") || text.ends_with('_') || text.contains("_.") {
            self.error(start, self.pos, "`_` in a number must stand between two digits");
        }
        if self.peek() == Some(b'%') {
            self.pos += 1;
            kind = TokenKind::Percent;
        }
        if self.peek().is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_') {
            while self.peek().is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_') {
                self.pos += 1;
            }
            self.error(start, self.pos, "invalid number literal");
        }
        kind
    }

    /// At `$` or `€` (`sign_len` bytes).
    fn money(&mut self, sign_len: usize) {
        let start = self.pos;
        self.pos += sign_len;
        if !self.peek().is_some_and(|b| b.is_ascii_digit()) {
            self.error(start, self.pos, "expected an amount after the currency sign, like `$1_000`");
            self.push(TokenKind::Unknown, start, self.pos);
            return;
        }
        if self.number() == TokenKind::Percent {
            self.error(start, self.pos, "a money amount cannot be a percent");
        }
        self.push(TokenKind::Money, start, self.pos);
    }

    fn punct(&mut self) {
        use TokenKind as T;
        let start = self.pos;
        let next = self.peek_at(1);
        let (kind, len) = match self.bytes[start] {
            b'(' => (T::LParen, 1),
            b')' => (T::RParen, 1),
            b'[' => (T::LBracket, 1),
            b']' => (T::RBracket, 1),
            b'{' => (T::LBrace, 1),
            b'}' => (T::RBrace, 1),
            b':' => (T::Colon, 1),
            b'|' => (T::Pipe, 1),
            b',' => (T::Comma, 1),
            b'.' => (T::Dot, 1),
            b'@' => (T::At, 1),
            b'+' => (T::Plus, 1),
            b'*' if next == Some(b'*') => (T::StarStar, 2),
            b'*' => (T::Star, 1),
            b'/' => (T::Slash, 1),
            b'-' if next == Some(b'>') => (T::Arrow, 2),
            b'-' => (T::Minus, 1),
            b'=' if next == Some(b'=') => (T::EqEq, 2),
            b'=' => (T::Assign, 1),
            b'!' if next == Some(b'=') => (T::NotEq, 2),
            b'<' if next == Some(b'=') => (T::Le, 2),
            b'<' => (T::Lt, 1),
            b'>' if next == Some(b'=') => (T::Ge, 2),
            b'>' => (T::Gt, 1),
            _ => {
                let len = self.char_len().max(1);
                let text = &self.src[start..start + len];
                let message = match text {
                    "%" => "`%` must follow a number, like `24%`; there is no modulo operator".to_string(),
                    "\\" => "`\\` is only allowed at the end of a line".to_string(),
                    _ => format!("unexpected character `{text}`"),
                };
                self.error(start, start + len, message);
                (T::Unknown, len)
            }
        };
        match kind {
            T::LParen | T::LBracket | T::LBrace => self.open.push(start),
            T::RParen | T::RBracket | T::RBrace => {
                self.open.pop();
            }
            _ => {}
        }
        self.pos += len;
        self.push(kind, start, self.pos);
    }
}
