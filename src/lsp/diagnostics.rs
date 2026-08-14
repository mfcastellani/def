use lsp_server::{Message, Notification as ServerNotification};
use lsp_types::{
    notification::{Notification as _, PublishDiagnostics},
    Diagnostic, DiagnosticSeverity, Position, PublishDiagnosticsParams, Range, Uri,
};
use regex::Regex;

use crate::error::DefError;

/// Converts a DefError into exactly one Diagnostic. `DefError` has no
/// structured line field — line numbers are baked directly into the
/// formatted message string by `error.rs`'s `at_location`/`in_file` (e.g.
/// "... at line 5 in 'workflow.def'") — so this regex-extracts `at line N`
/// and builds a whole-line range (there's no column info anywhere in the
/// lexer/parser). Falls back to line 0 if the message has no line number
/// (e.g. DefError::Request).
///
/// Deliberately not refactoring DefError/lexer/parser to carry structured
/// (line, col) fields here — that would touch many call sites across the
/// lexer/parser/interpreter for a v1 whose job is just "does a squiggle
/// show up in the right place." Flagged as a fast-follow.
pub fn from_def_error(err: &DefError, source: &str) -> Diagnostic {
    let message = err.to_string();
    let line_re = Regex::new(r"at line (\d+)").expect("valid regex");
    let line0 = line_re
        .captures(&message)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<usize>().ok())
        .map(|line1based| line1based.saturating_sub(1))
        .unwrap_or(0);

    let line_len = source.lines().nth(line0).map(|l| l.len() as u32).unwrap_or(0);

    Diagnostic {
        range: Range {
            start: Position { line: line0 as u32, character: 0 },
            end: Position { line: line0 as u32, character: line_len },
        },
        severity: Some(DiagnosticSeverity::ERROR),
        source: Some("deflang".to_string()),
        message,
        ..Diagnostic::default()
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
    use crate::error::DefError;

    #[test]
    fn extracts_line_number_from_message() {
        // Mirrors the real shape lexer.rs/parser.rs produce: the line number
        // is baked into the message text at construction time.
        let err = DefError::Parse(
            "expected ')' after variable initializer at line 5 in 'workflow.def'".to_string(),
        );
        let diag = from_def_error(&err, "line one\nline two\nline three\nline four\nline five\n");
        assert_eq!(diag.range.start.line, 4);
        assert_eq!(diag.severity, Some(DiagnosticSeverity::ERROR));
    }

    #[test]
    fn falls_back_to_line_zero_without_a_line_number() {
        let err = DefError::Request("connection refused".to_string());
        let diag = from_def_error(&err, "def a as integer\n");
        assert_eq!(diag.range.start.line, 0);
    }
}
