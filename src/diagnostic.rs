//! Diagnostics: errors as `def check`, `def run` and the language server
//! present them.
//!
//! A [`Diagnostic`] is a [`DefError`] report plus the pass that found it and
//! the file it belongs to. It renders two ways: as JSON for tools
//! (`def check --format json`) and as a source excerpt for people:
//!
//! ```text
//! error[undefined-identifier]: undefined identifier 'nmae'
//!   --> broken.def:40:17
//!    |
//! 40 | print("Hello, {{nmae}}")
//!    |                 ^^^^
//!    = hint: did you mean 'name'?
//! ```

use serde_json::{json, Value as Json};

use crate::error::{DefError, ErrorCode, Span};

/// Which pass found the problem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Before checking: the file could not be read, or a --param is malformed.
    Input,
    /// Lexer and parser: the file is not valid DefLang.
    Syntax,
    /// Static name resolution over the whole program, including code the
    /// dry-run never executes.
    Names,
    /// The dry-run interpreter: the script ran (offline) and failed.
    DryRun,
    /// `def run`: the script ran for real and failed.
    Run,
}

impl Stage {
    pub fn as_str(self) -> &'static str {
        match self {
            Stage::Input => "input",
            Stage::Syntax => "syntax",
            Stage::Names => "names",
            Stage::DryRun => "dry-run",
            Stage::Run => "run",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Diagnostic {
    pub code: ErrorCode,
    pub stage: Stage,
    /// The message without its location or hint.
    pub message: String,
    pub file: String,
    /// `None` when the error is not tied to a place in the file.
    pub span: Option<Span>,
    pub hint: Option<String>,
}

impl Diagnostic {
    /// `default_file` is used when the error names no file.
    pub fn from_error(error: &DefError, stage: Stage, default_file: &str) -> Diagnostic {
        match error.report() {
            Some(report) => Diagnostic {
                code: report.code,
                // Whatever the command, these happen before any checking.
                stage: match report.code {
                    ErrorCode::UnreadableFile | ErrorCode::InvalidParam => Stage::Input,
                    _ => stage,
                },
                message: report.message.clone(),
                file: report.file.clone().unwrap_or_else(|| default_file.to_string()),
                span: report.span,
                hint: report.hint.clone(),
            },
            // Control signals never reach users as such; render them plainly.
            None => Diagnostic {
                code: ErrorCode::RuntimeError,
                stage,
                message: error.message(),
                file: default_file.to_string(),
                span: None,
                hint: None,
            },
        }
    }

    /// The JSON form. Its shape is documented in docs/cli.md#json-output;
    /// keep the two in step, since editors, CI scripts and AI agents parse it.
    pub fn to_json(&self) -> Json {
        json!({
            "code": self.code.as_str(),
            "stage": self.stage.as_str(),
            "message": self.message,
            "file": self.file,
            "line": self.span.map(|s| s.line),
            "column": self.span.map(|s| s.column),
            "length": self.span.map(|s| s.length),
            "hint": self.hint,
        })
    }

    /// The source-excerpt form. `source` is the text of `self.file`, when it
    /// can be read; without it only the location is shown. `color` adds ANSI
    /// colors, for terminals.
    pub fn render(&self, source: Option<&str>, color: bool) -> String {
        let paint = Paint { color };
        let mut out = format!(
            "{}{}",
            paint.error(&format!("error[{}]", self.code)),
            paint.bold(&format!(": {}", self.message))
        );

        let Some(span) = self.span else {
            // Input problems (an unreadable file, a bad --param) are not
            // inside the file, and their message already says what is wrong.
            if self.stage != Stage::Input {
                out.push_str(&format!("\n  {} {}", paint.blue("-->"), self.file));
            }
            self.render_hint(&mut out, "  ", paint);
            return out;
        };

        let number = span.line.to_string();
        let pad = " ".repeat(number.len());
        out.push_str(&format!(
            "\n{pad}{} {}:{}:{}",
            paint.blue("-->"),
            self.file,
            span.line,
            span.column
        ));

        let line_text = source.and_then(|text| text.lines().nth(span.line - 1));
        if let Some(line_text) = line_text {
            let (shown, before, under) = excerpt(line_text, span);
            let gutter = paint.blue("|");
            out.push_str(&format!("\n{pad} {gutter}"));
            out.push_str(&format!("\n{} {gutter} {}", paint.blue(&number), shown.trim_end()));
            out.push_str(&format!(
                "\n{pad} {gutter} {}{}",
                " ".repeat(before),
                paint.error(&"^".repeat(under))
            ));
        }
        self.render_hint(&mut out, &format!("{pad} "), paint);
        out
    }

    fn render_hint(&self, out: &mut String, indent: &str, paint: Paint) {
        if let Some(hint) = &self.hint {
            out.push_str(&format!("\n{indent}{} {}", paint.blue("="), paint.hint(&format!("hint: {hint}"))));
        }
    }
}

/// The source line as shown (tabs expanded), the width before the span, and
/// the width under it (at least 1, so a span at the end of the line, such as
/// "found end of file", still gets a caret).
fn excerpt(line: &str, span: Span) -> (String, usize, usize) {
    const TAB: &str = "    ";
    let width = |ch: char| if ch == '\t' { TAB.len() } else { 1 };
    let chars: Vec<char> = line.chars().collect();
    let start = span.column.saturating_sub(1).min(chars.len());
    let end = (start + span.length).min(chars.len());
    let shown = line.replace('\t', TAB);
    let before = chars[..start].iter().map(|c| width(*c)).sum();
    let under = chars[start..end].iter().map(|c| width(*c)).sum::<usize>().max(1);
    (shown, before, under)
}

/// ANSI styling, a no-op when color is off.
#[derive(Clone, Copy)]
struct Paint {
    color: bool,
}

impl Paint {
    fn wrap(self, code: &str, text: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }
    fn error(self, text: &str) -> String {
        self.wrap("1;31", text)
    }
    fn bold(self, text: &str) -> String {
        self.wrap("1", text)
    }
    fn blue(self, text: &str) -> String {
        self.wrap("1;34", text)
    }
    fn hint(self, text: &str) -> String {
        self.wrap("1;36", text)
    }
}

/// The candidate closest to `name` by edit distance, if it is close enough to
/// be a likely typo: one edit for names up to five characters, up to a third
/// of the name's length for longer ones. One- and two-letter names get no
/// suggestion: any other short name is one edit away. Ties go to the
/// alphabetically first candidate, so the suggestion does not depend on
/// hash-set order.
pub fn closest_match<'a>(
    name: &str,
    candidates: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let length = name.chars().count();
    if length < 3 {
        return None;
    }
    let max_distance = (length / 3).max(1);
    candidates
        .into_iter()
        .filter(|candidate| *candidate != name)
        .map(|candidate| (edit_distance(name, candidate), candidate))
        .filter(|(distance, _)| *distance <= max_distance)
        .min()
        .map(|(_, candidate)| candidate)
}

/// Levenshtein distance, counting an adjacent swap ("nmae" → "name") as one
/// edit, since that is the most common typo.
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut rows = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in rows.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in rows[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (rows[i - 1][j] + 1)
                .min(rows[i][j - 1] + 1)
                .min(rows[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(rows[i - 2][j - 2] + 1);
            }
            rows[i][j] = best;
        }
    }
    rows[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diagnostic(error: DefError) -> Diagnostic {
        Diagnostic::from_error(&error, Stage::Names, "main.def")
    }

    #[test]
    fn takes_every_field_from_the_error() {
        let d = diagnostic(
            DefError::runtime("undefined identifier 'nmae'")
                .with_code(ErrorCode::UndefinedIdentifier)
                .with_hint("did you mean 'name'?")
                .at(Span::new(3, 7, 4))
                .in_file("a.def"),
        );
        assert_eq!(d.code, ErrorCode::UndefinedIdentifier);
        assert_eq!(d.message, "undefined identifier 'nmae'");
        assert_eq!(d.file, "a.def");
        assert_eq!(d.span, Some(Span::new(3, 7, 4)));
        assert_eq!(d.hint.as_deref(), Some("did you mean 'name'?"));
        assert_eq!(
            d.to_json(),
            json!({
                "code": "undefined-identifier", "stage": "names",
                "message": "undefined identifier 'nmae'", "file": "a.def",
                "line": 3, "column": 7, "length": 4, "hint": "did you mean 'name'?",
            })
        );
    }

    #[test]
    fn falls_back_to_the_checked_file_and_no_position() {
        let d = diagnostic(DefError::request("connection refused"));
        assert_eq!(d.code, ErrorCode::RequestError);
        assert_eq!(d.file, "main.def");
        assert_eq!(d.span, None);
        assert_eq!(d.to_json()["line"], Json::Null);
    }

    #[test]
    fn renders_the_source_line_with_a_caret_under_the_span() {
        let d = diagnostic(
            DefError::runtime("undefined identifier 'nmae'")
                .with_code(ErrorCode::UndefinedIdentifier)
                .with_hint("did you mean 'name'?")
                .at(Span::new(2, 16, 4)),
        );
        let source = "def name as string(\"x\")\nprint(\"Hello, {{nmae}}\")\n";
        let expected = [
            "error[undefined-identifier]: undefined identifier 'nmae'",
            " --> main.def:2:16",
            "  |",
            "2 | print(\"Hello, {{nmae}}\")",
            "  |                ^^^^",
            "  = hint: did you mean 'name'?",
        ];
        assert_eq!(d.render(Some(source), false), expected.join("\n"));
    }

    #[test]
    fn aligns_the_caret_under_tabs_and_pads_the_gutter() {
        let d = diagnostic(DefError::parse("expected type, found '('").at(Span::new(10, 2, 1)));
        let source = format!("{}\tx(\n", "\n".repeat(9));
        let rendered = d.render(Some(&source), false);
        assert!(rendered.contains("\n10 |     x("), "{rendered}");
        assert!(rendered.contains("\n   |     ^"), "{rendered}");
    }

    #[test]
    fn without_source_or_position_shows_the_location_only() {
        let positioned = diagnostic(DefError::parse("boom").at(Span::new(4, 1, 1)));
        assert_eq!(
            positioned.render(None, false),
            "error[syntax-error]: boom\n --> main.def:4:1"
        );
        let unpositioned = diagnostic(DefError::request("refused"));
        assert_eq!(
            unpositioned.render(None, false),
            "error[request-error]: refused\n  --> main.def"
        );
    }

    #[test]
    fn colors_only_on_request() {
        let d = diagnostic(DefError::runtime("boom"));
        assert!(!d.render(None, false).contains('\x1b'));
        assert!(d.render(None, true).contains("\x1b[1;31merror[runtime-error]\x1b[0m"));
    }

    #[test]
    fn suggests_close_names_only() {
        let names = ["name", "status", "response"];
        assert_eq!(closest_match("nmae", names), Some("name"));
        assert_eq!(closest_match("respnse", names), Some("response"));
        assert_eq!(closest_match("statsu", names), Some("status"));
        assert_eq!(closest_match("x", names), None);
        assert_eq!(closest_match("b", ["a"]), None, "short names are all one edit apart");
        assert_eq!(closest_match("completely_different", names), None);
        assert_eq!(closest_match("name", names), None, "an exact match is not a typo");
    }
}
