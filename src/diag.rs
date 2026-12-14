//! Source files, spans and diagnostics shared by every phase.

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct FileId(pub u32);

/// Byte range in one source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Span {
    pub file: FileId,
    pub start: u32,
    pub end: u32,
    /// Distinguish rules generated from the same loop in diagnostics.
    pub row: Option<u32>,
}

impl Span {
    pub fn new(file: FileId, start: usize, end: usize) -> Span {
        Span { file, start: start as u32, end: end as u32, row: None }
    }

    /// Smallest span covering both.
    pub fn to(self, other: Span) -> Span {
        Span { start: self.start.min(other.start), end: self.end.max(other.end), ..self }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Note,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    pub severity: Severity,
    /// Short stable code: "syntax", "name", "type", "cycle", "gap", "conflict", "dead-rule", "check-failed", ...
    pub code: &'static str,
    pub message: String,
    /// The first label is the primary location.
    pub labels: Vec<(Span, String)>,
    pub notes: Vec<String>,
}

impl Diagnostic {
    pub fn error(code: &'static str, message: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic { severity: Severity::Error, code, message: message.into(), labels: vec![(span, String::new())], notes: vec![] }
    }

    pub fn warning(code: &'static str, message: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic { severity: Severity::Warning, code, message: message.into(), labels: vec![(span, String::new())], notes: vec![] }
    }

    pub fn note_at(code: &'static str, message: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic { severity: Severity::Note, code, message: message.into(), labels: vec![(span, String::new())], notes: vec![] }
    }

    pub fn with_label(mut self, span: Span, text: impl Into<String>) -> Diagnostic {
        self.labels.push((span, text.into()));
        self
    }

    pub fn with_note(mut self, text: impl Into<String>) -> Diagnostic {
        self.notes.push(text.into());
        self
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}

/// All loaded source files. `FileId(i)` is `files[i]`.
#[derive(Default, Debug)]
pub struct SourceMap {
    pub files: Vec<SourceFile>,
}

#[derive(Debug)]
pub struct SourceFile {
    pub path: String,
    pub text: String,
}

impl SourceMap {
    pub fn add(&mut self, path: impl Into<String>, text: impl Into<String>) -> FileId {
        self.files.push(SourceFile { path: path.into(), text: text.into() });
        FileId(self.files.len() as u32 - 1)
    }

    pub fn get(&self, id: FileId) -> &SourceFile {
        &self.files[id.0 as usize]
    }

    /// 1-based line and column of a byte offset.
    pub fn line_col(&self, id: FileId, offset: u32) -> (usize, usize) {
        let text = &self.get(id).text;
        let offset = (offset as usize).min(text.len());
        let before = &text[..offset];
        let line = before.matches('\n').count() + 1;
        let col = before.rsplit('\n').next().map(|s| s.chars().count()).unwrap_or(0) + 1;
        (line, col)
    }

    /// Render diagnostics as plain text (no colors), stable for snapshots and agents.
    pub fn render(&self, diags: &[Diagnostic]) -> String {
        use ariadne::{Config, Label, Report, ReportKind};
        let mut out = Vec::new();
        for d in diags {
            let kind = match d.severity {
                Severity::Error => ReportKind::Error,
                Severity::Warning => ReportKind::Warning,
                Severity::Note => ReportKind::Advice,
            };
            let Some((primary, _)) = d.labels.first() else {
                out.extend_from_slice(format!("{}[{}]: {}\n", severity_word(d.severity), d.code, d.message).as_bytes());
                for n in &d.notes {
                    out.extend_from_slice(format!("  = {n}\n").as_bytes());
                }
                continue;
            };
            let path = self.get(primary.file).path.clone();
            let primary_range = self.first_line(*primary);
            let mut report = Report::build(kind, (path.clone(), primary_range))
                .with_config(Config::default().with_color(false).with_index_type(ariadne::IndexType::Byte))
                .with_code(d.code)
                .with_message(&d.message);
            for (span, text) in &d.labels {
                let p = self.get(span.file).path.clone();
                // Multi-line spans (a whole rule or `if`) are shown by their first line only.
                let mut label = Label::new((p, self.first_line(*span)));
                if let Some(i) = span.row {
                    label = label.with_message(if text.is_empty() { format!("row {i}") } else { format!("row {i}: {text}") });
                } else if !text.is_empty() {
                    label = label.with_message(text);
                }
                report = report.with_label(label);
            }
            for n in &d.notes {
                report = report.with_note(n);
            }
            let sources: Vec<(String, String)> = self.files.iter().map(|f| (f.path.clone(), f.text.clone())).collect();
            report.finish().write(ariadne::sources(sources), &mut out).ok();
        }
        String::from_utf8_lossy(&out).into_owned()
    }
}

impl SourceMap {
    fn first_line(&self, span: Span) -> std::ops::Range<usize> {
        let text = &self.get(span.file).text;
        let mut end = (span.end as usize).min(text.len());
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        let mut start = (span.start as usize).min(end);
        while start > 0 && !text.is_char_boundary(start) {
            start -= 1;
        }
        // Skip leading blank space so a span that starts on the previous line break still points at its code.
        while start < end && text.as_bytes()[start].is_ascii_whitespace() {
            start += 1;
        }
        let end = text[start..end].find('\n').map(|i| start + i).unwrap_or(end);
        let end = if end > start {
            end
        } else {
            text[start..].chars().next().map_or(start, |c| start + c.len_utf8())
        };
        start..end.min(text.len())
    }
}

fn severity_word(s: Severity) -> &'static str {
    match s {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Note => "note",
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}[{}]: {}", severity_word(self.severity), self.code, self.message)
    }
}
