//! Errors with structure: every lexer, parser, runtime and request error is a
//! [`Report`] that carries a stable [`ErrorCode`], the message, an optional
//! hint, and where it happened ([`Span`] and file).
//!
//! Errors are created where the problem is detected, usually knowing only the
//! message. The position is attached on the way out, by whoever knows it: the
//! lexer and parser know the token, the resolver and interpreter know the
//! statement being run (see [`DefError::locate`]). Position setters never
//! overwrite: the innermost, most precise location wins.

use std::fmt;

use crate::ast::Stmt;

/// A position in a source file. `line` and `column` are 1-based; columns count
/// characters, not bytes. `length` is how many characters the problem spans
/// on that line (at least 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Span {
    pub line: usize,
    pub column: usize,
    pub length: usize,
}

impl Span {
    pub fn new(line: usize, column: usize, length: usize) -> Span {
        Span { line, column, length: length.max(1) }
    }
}

/// Stable identifier of an error kind. Tools and AI agents match on it
/// (`def check --format json`), so a variant keeps its meaning and its
/// spelling once released; messages may be reworded freely.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorCode {
    // Before checking.
    UnreadableFile,
    InvalidParam,
    // Lexer and parser.
    UnexpectedCharacter,
    UnterminatedString,
    InvalidInterpolation,
    SyntaxError,
    // Names.
    UndefinedIdentifier,
    UndefinedVariable,
    UndefinedFunction,
    UndefinedImport,
    UndefinedMethod,
    // Running.
    TypeError,
    ConstAssignment,
    MissingParam,
    AssertionFailed,
    ExpectationFailed,
    RequestError,
    PermissionDenied,
    RuntimeError,
}

impl ErrorCode {
    /// Every code, in documentation order.
    #[cfg(test)]
    pub const ALL: [ErrorCode; 19] = [
        ErrorCode::UnreadableFile,
        ErrorCode::InvalidParam,
        ErrorCode::UnexpectedCharacter,
        ErrorCode::UnterminatedString,
        ErrorCode::InvalidInterpolation,
        ErrorCode::SyntaxError,
        ErrorCode::UndefinedIdentifier,
        ErrorCode::UndefinedVariable,
        ErrorCode::UndefinedFunction,
        ErrorCode::UndefinedImport,
        ErrorCode::UndefinedMethod,
        ErrorCode::TypeError,
        ErrorCode::ConstAssignment,
        ErrorCode::MissingParam,
        ErrorCode::AssertionFailed,
        ErrorCode::ExpectationFailed,
        ErrorCode::RequestError,
        ErrorCode::PermissionDenied,
        ErrorCode::RuntimeError,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::UnreadableFile => "unreadable-file",
            ErrorCode::InvalidParam => "invalid-param",
            ErrorCode::UnexpectedCharacter => "unexpected-character",
            ErrorCode::UnterminatedString => "unterminated-string",
            ErrorCode::InvalidInterpolation => "invalid-interpolation",
            ErrorCode::SyntaxError => "syntax-error",
            ErrorCode::UndefinedIdentifier => "undefined-identifier",
            ErrorCode::UndefinedVariable => "undefined-variable",
            ErrorCode::UndefinedFunction => "undefined-function",
            ErrorCode::UndefinedImport => "undefined-import",
            ErrorCode::UndefinedMethod => "undefined-method",
            ErrorCode::TypeError => "type-error",
            ErrorCode::ConstAssignment => "const-assignment",
            ErrorCode::MissingParam => "missing-param",
            ErrorCode::AssertionFailed => "assertion-failed",
            ErrorCode::ExpectationFailed => "expectation-failed",
            ErrorCode::RequestError => "request-error",
            ErrorCode::PermissionDenied => "permission-denied",
            ErrorCode::RuntimeError => "runtime-error",
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One error, with everything needed to show it well.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub code: ErrorCode,
    /// What went wrong, without location or hint.
    pub message: String,
    /// The likely fix, when known: "did you mean 'name'?".
    pub hint: Option<String>,
    pub span: Option<Span>,
    pub file: Option<String>,
    /// The name the error is about (an identifier, a method). When the error
    /// is located by statement, the span points at this name inside the
    /// statement instead of at the statement's start.
    pub focus: Option<String>,
}

impl Report {
    fn new(code: ErrorCode, message: String) -> Report {
        Report { code, message, hint: None, span: None, file: None, focus: None }
    }
}

/// The one-line form: `message at line 3 in 'a.def' — hint`.
impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)?;
        if let Some(span) = self.span {
            write!(f, " at line {}", span.line)?;
        }
        if let Some(file) = &self.file {
            write!(f, " in '{file}'")?;
        }
        if let Some(hint) = &self.hint {
            write!(f, " — {hint}")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub enum DefError {
    Lex(Box<Report>),
    Parse(Box<Report>),
    Runtime(Box<Report>),
    Request(Box<Report>),
    LoopBreak, // internal signal: break() was called inside a loop body
    LoopNext,  // internal signal: next() was called inside a loop body
    /// Internal signal used only by `def check` (dry-run): the value depends on a
    /// live HTTP response that was not executed, so it cannot be verified. The
    /// interpreter skips the enclosing statement instead of reporting a failure.
    DryRunUnknown(String),
}

/// Two errors are equal when they read the same: same kind, same one-line
/// text. Tests compare errors this way without spelling out every field.
impl PartialEq for DefError {
    fn eq(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
            && self.to_string() == other.to_string()
    }
}

impl fmt::Display for DefError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DefError::Lex(report) => write!(f, "lexer error: {report}"),
            DefError::Parse(report) => write!(f, "parser error: {report}"),
            DefError::Runtime(report) => write!(f, "runtime error: {report}"),
            DefError::Request(report) => write!(f, "request error: {report}"),
            DefError::LoopBreak => write!(f, "runtime error: break() called outside of a loop"),
            DefError::LoopNext => write!(f, "runtime error: next() called outside of a loop"),
            DefError::DryRunUnknown(message) => write!(
                f,
                "runtime error: {message} depends on a live HTTP response that is not executed in dry-run mode"
            ),
        }
    }
}

impl std::error::Error for DefError {}

impl DefError {
    pub fn lex(message: impl Into<String>) -> DefError {
        DefError::Lex(Box::new(Report::new(ErrorCode::SyntaxError, message.into())))
    }

    pub fn parse(message: impl Into<String>) -> DefError {
        DefError::Parse(Box::new(Report::new(ErrorCode::SyntaxError, message.into())))
    }

    pub fn runtime(message: impl Into<String>) -> DefError {
        DefError::Runtime(Box::new(Report::new(ErrorCode::RuntimeError, message.into())))
    }

    /// A runtime error for a value of the wrong type, or the wrong number or
    /// type of arguments.
    pub fn type_error(message: impl Into<String>) -> DefError {
        DefError::runtime(message).with_code(ErrorCode::TypeError)
    }

    pub fn request(message: impl Into<String>) -> DefError {
        DefError::Request(Box::new(Report::new(ErrorCode::RequestError, message.into())))
    }

    /// The report of a real error; `None` for the internal control signals.
    pub fn report(&self) -> Option<&Report> {
        match self {
            DefError::Lex(report)
            | DefError::Parse(report)
            | DefError::Runtime(report)
            | DefError::Request(report) => Some(report),
            _ => None,
        }
    }

    fn report_mut(&mut self) -> Option<&mut Report> {
        match self {
            DefError::Lex(report)
            | DefError::Parse(report)
            | DefError::Runtime(report)
            | DefError::Request(report) => Some(report),
            _ => None,
        }
    }

    /// The message alone, without location or hint.
    pub fn message(&self) -> String {
        match self.report() {
            Some(report) => report.message.clone(),
            None => self.to_string(),
        }
    }

    fn update(mut self, f: impl FnOnce(&mut Report)) -> DefError {
        if let Some(report) = self.report_mut() {
            f(report);
        }
        self
    }

    pub fn with_code(self, code: ErrorCode) -> DefError {
        self.update(|report| report.code = code)
    }

    pub fn with_hint(self, hint: impl Into<String>) -> DefError {
        let hint = hint.into();
        self.update(|report| report.hint = Some(hint))
    }

    /// Adds a hint unless the error already has one.
    pub fn or_hint(self, hint: Option<String>) -> DefError {
        self.update(|report| {
            if report.hint.is_none() {
                report.hint = hint;
            }
        })
    }

    pub fn with_focus(self, name: impl Into<String>) -> DefError {
        let name = name.into();
        self.update(|report| report.focus = Some(name))
    }

    /// Sets the position, unless a more precise one is already known.
    pub fn at(self, span: Span) -> DefError {
        self.update(|report| {
            report.span.get_or_insert(span);
        })
    }

    /// Sets the file, unless the error already names one (an error from an
    /// imported module keeps that module's name).
    pub fn in_file(self, file: &str) -> DefError {
        self.update(|report| {
            if report.file.is_none() {
                report.file = Some(file.to_string());
            }
        })
    }

    /// Positions an error raised while running or resolving `stmt`: at the
    /// error's focus name inside the statement when there is one, else at the
    /// statement itself. Errors already positioned keep their position.
    pub fn locate(self, stmt: &Stmt) -> DefError {
        self.update(|report| {
            if report.span.is_some() {
                return;
            }
            let focused = report.focus.as_deref().and_then(|name| stmt.span_of(name));
            report.span = Some(focused.unwrap_or(stmt.span));
        })
    }
}

pub type DefResult<T> = Result<T, DefError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_form_puts_location_before_hint() {
        let error = DefError::runtime("undefined identifier 'nil'")
            .with_hint("DefLang uses null")
            .at(Span::new(3, 7, 3))
            .in_file("a.def");
        assert_eq!(
            error.to_string(),
            "runtime error: undefined identifier 'nil' at line 3 in 'a.def' — DefLang uses null"
        );
    }

    #[test]
    fn the_innermost_location_wins() {
        let error = DefError::runtime("boom")
            .at(Span::new(5, 3, 1))
            .in_file("lib.def")
            .at(Span::new(1, 1, 1))
            .in_file("main.def");
        let report = error.report().unwrap();
        assert_eq!(report.span, Some(Span::new(5, 3, 1)));
        assert_eq!(report.file.as_deref(), Some("lib.def"));
    }

    #[test]
    fn control_signals_ignore_builders() {
        let error = DefError::LoopBreak.with_hint("x").at(Span::new(1, 1, 1));
        assert!(error.report().is_none());
        assert_eq!(error, DefError::LoopBreak);
    }
}
