use lsp_server::{Message, Notification as ServerNotification};
use lsp_types::{
    notification::{Notification as _, PublishDiagnostics},
    Diagnostic, DiagnosticSeverity, NumberOrString, Position, PublishDiagnosticsParams, Range,
    Uri,
};

use crate::diagnostic::Diagnostic as DefDiagnostic;
use crate::error::Span;

/// Converts one `def check` diagnostic into an LSP Diagnostic over the exact
/// span. `label` is the name the open document was checked under: a problem
/// in another file (an imported module) is shown on the first line, with that
/// file and position named in the message.
pub fn from_diagnostic(diagnostic: &DefDiagnostic, source: &str, label: &str) -> Diagnostic {
    let in_this_file = diagnostic.file == label;
    let range = match diagnostic.span {
        Some(span) if in_this_file => span_range(source, span),
        _ => Range::default(),
    };

    let mut message = diagnostic.message.clone();
    if !in_this_file {
        let position = diagnostic
            .span
            .map(|s| format!(":{}:{}", s.line, s.column))
            .unwrap_or_default();
        message = format!("{}{position}: {message}", diagnostic.file);
    }
    if let Some(hint) = &diagnostic.hint {
        message.push_str(&format!("\nhint: {hint}"));
    }

    Diagnostic {
        range,
        severity: Some(DiagnosticSeverity::ERROR),
        code: Some(NumberOrString::String(diagnostic.code.to_string())),
        source: Some("deflang".to_string()),
        message,
        ..Diagnostic::default()
    }
}

/// The LSP range of `span`. Spans count characters; LSP counts UTF-16 code
/// units, which differ for characters outside the Basic Multilingual Plane.
fn span_range(source: &str, span: Span) -> Range {
    let line = span.line.saturating_sub(1);
    let text = source.lines().nth(line).unwrap_or("");
    let utf16_width = |chars: usize| -> u32 {
        text.chars().take(chars).map(|c| c.len_utf16() as u32).sum()
    };
    let start = span.column.saturating_sub(1);
    let end = start + span.length;
    Range {
        start: Position { line: line as u32, character: utf16_width(start) },
        end: Position { line: line as u32, character: utf16_width(end).max(utf16_width(start) + 1) },
    }
}

pub fn timeout_warning(timeout_ms: u64) -> Diagnostic {
    Diagnostic {
        range: Range {
            start: Position { line: 0, character: 0 },
            end: Position { line: 0, character: 0 },
        },
        severity: Some(DiagnosticSeverity::WARNING),
        source: Some("deflang".to_string()),
        message: format!(
            "def check timed out after {timeout_ms}ms (possible long-running loop); \
             diagnostics may be stale until this resolves"
        ),
        ..Diagnostic::default()
    }
}

pub fn publish(
    sender: &crossbeam_channel::Sender<Message>,
    uri: Uri,
    version: Option<i32>,
    diagnostics: Vec<Diagnostic>,
) {
    let params = PublishDiagnosticsParams { uri, diagnostics, version };
    let notification = ServerNotification::new(PublishDiagnostics::METHOD.to_string(), params);
    let _ = sender.send(Message::Notification(notification));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostic::Stage;
    use crate::error::{DefError, ErrorCode};

    fn def_diagnostic(error: DefError) -> DefDiagnostic {
        DefDiagnostic::from_error(&error, Stage::Syntax, "workflow.def")
    }

    #[test]
    fn covers_the_exact_span_with_code_and_hint() {
        let diagnostic = def_diagnostic(
            DefError::lex("unexpected character '{'")
                .with_code(ErrorCode::UnexpectedCharacter)
                .with_hint("blocks use parentheses")
                .at(Span::new(2, 11, 1)),
        );
        let diag = from_diagnostic(&diagnostic, "def a as integer(1)\nif a > 0 {\n", "workflow.def");
        assert_eq!(diag.range.start, Position { line: 1, character: 10 });
        assert_eq!(diag.range.end, Position { line: 1, character: 11 });
        assert_eq!(diag.severity, Some(DiagnosticSeverity::ERROR));
        assert_eq!(diag.code, Some(NumberOrString::String("unexpected-character".into())));
        assert_eq!(diag.message, "unexpected character '{'\nhint: blocks use parentheses");
    }

    #[test]
    fn counts_columns_in_utf16_code_units() {
        // '😀' is one character but two UTF-16 code units.
        let diagnostic = def_diagnostic(DefError::runtime("x").at(Span::new(1, 4, 2)));
        let diag = from_diagnostic(&diagnostic, "\"😀\" ab\n", "workflow.def");
        assert_eq!(diag.range.start.character, 4);
        assert_eq!(diag.range.end.character, 6);
    }

    #[test]
    fn falls_back_to_the_start_without_a_position() {
        let diagnostic = def_diagnostic(DefError::request("connection refused"));
        let diag = from_diagnostic(&diagnostic, "def a as integer\n", "workflow.def");
        assert_eq!(diag.range, Range::default());
    }

    #[test]
    fn errors_in_imported_files_name_the_file_and_position() {
        let diagnostic = def_diagnostic(
            DefError::runtime("undefined identifier 'x'").at(Span::new(9, 3, 1)).in_file("lib.def"),
        );
        let diag = from_diagnostic(&diagnostic, "a\nb\n", "workflow.def");
        assert_eq!(diag.range, Range::default());
        assert_eq!(diag.message, "lib.def:9:3: undefined identifier 'x'");
    }
}
