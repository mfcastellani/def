use std::{collections::HashMap, path::Path, rc::Rc};

use crate::diagnostic::{Diagnostic, Stage};
use crate::interpreter::Interpreter;
use crate::lexer::Lexer;
use crate::parser::Parser as DefParser;
use crate::session::Session;

/// What `def check` found.
#[derive(Debug, Default)]
pub struct CheckReport {
    /// Every problem found, in the order the passes found them.
    pub diagnostics: Vec<Diagnostic>,
    /// Statements the dry-run skipped because they read a live HTTP response
    /// (no mock or saved snapshot answered the request).
    pub skipped: usize,
    /// What `inspect()` printed. Returned rather than printed, so it can't get
    /// mixed into a JSON report or the language server's protocol stream.
    pub output: String,
}

impl CheckReport {
    pub fn is_ok(&self) -> bool {
        self.diagnostics.is_empty()
    }
}

/// Lexes, parses, statically resolves names, and dry-run-interprets `source`,
/// collecting every problem instead of stopping at the first.
///
/// The passes run in order, and a pass that found errors stops the ones that
/// depend on it: syntax errors leave no complete program to resolve or run.
/// Name errors don't stop the dry-run, which still finds failing assertions
/// elsewhere; a name error it trips over again is reported once.
///
/// `label` is used only for error-message formatting (via
/// `Interpreter::with_source_file`) — it does not need to point at a real file
/// on disk, so callers can feed in an unsaved editor buffer under the path it
/// would be saved to.
pub fn check_source(
    source: &str,
    base_dir: &Path,
    label: &str,
    params: HashMap<String, String>,
) -> CheckReport {
    check_with_session(source, base_dir, label, params, Session::capturing())
}

/// `check_source` under the options `session` was made with.
pub fn check_with_session(
    source: &str,
    base_dir: &Path,
    label: &str,
    params: HashMap<String, String>,
    session: Session,
) -> CheckReport {
    let to_diagnostics = |errors: Vec<_>, stage| {
        errors
            .into_iter()
            .map(|error: crate::error::DefError| Diagnostic::from_error(&error, stage, label))
            .collect::<Vec<_>>()
    };

    let tokens = match Lexer::new(source).tokenize_all() {
        Ok(tokens) => tokens,
        Err(errors) => return report(to_diagnostics(errors, Stage::Syntax)),
    };
    let program = match DefParser::new(tokens).parse_program_all() {
        Ok(program) => program,
        Err(errors) => return report(to_diagnostics(errors, Stage::Syntax)),
    };

    // Every branch, loop body and function, including the ones the dry-run
    // below never executes.
    let mut diagnostics =
        to_diagnostics(crate::resolver::resolve_program_all(&program), Stage::Names);

    let session = Rc::new(session);
    let mut interpreter = Interpreter::with_base_dir(base_dir)
        .with_source_file(label)
        .with_dry_run(true)
        .with_session(session.clone())
        .with_params(params);
    // The errors are collected below; the result only repeats the first.
    let _ = interpreter.interpret(&program);

    for error in interpreter.dry_run_errors() {
        let diagnostic = Diagnostic::from_error(error, Stage::DryRun, label);
        let already_reported = diagnostics.iter().any(|known| {
            known.stage == Stage::Names
                && known.file == diagnostic.file
                && known.message == diagnostic.message
        });
        if !already_reported {
            diagnostics.push(diagnostic);
        }
    }

    // Line order reads best. The checked file comes first, then imported
    // modules; the sort is stable, so diagnostics on one line keep pass order.
    diagnostics.sort_by_cached_key(|d| {
        (d.file != label, d.file.clone(), d.span.map(|s| (s.line, s.column)))
    });

    CheckReport {
        diagnostics,
        skipped: interpreter.dry_run_skipped(),
        output: session.take_output(),
    }
}

fn report(diagnostics: Vec<Diagnostic>) -> CheckReport {
    CheckReport { diagnostics, ..CheckReport::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(source: &str) -> CheckReport {
        check_source(
            source,
            Path::new("examples/language"),
            "main.def",
            HashMap::new(),
        )
    }

    fn codes_and_lines(report: &CheckReport) -> Vec<(&'static str, Option<usize>)> {
        report
            .diagnostics
            .iter()
            .map(|d| (d.code.as_str(), d.span.map(|s| s.line)))
            .collect()
    }

    #[test]
    fn a_clean_script_is_ok() {
        let report = check("def a as integer(1)\nassert(a == 1)\n");
        assert!(report.is_ok());
        assert_eq!(report.skipped, 0);
    }

    #[test]
    fn syntax_errors_stop_the_later_passes() {
        let report = check("print(missing)\ndef a as (1)\n");
        assert_eq!(codes_and_lines(&report), vec![("syntax-error", Some(2))]);
        assert_eq!(report.diagnostics[0].stage, Stage::Syntax);
    }

    #[test]
    fn name_and_dry_run_errors_are_merged_in_line_order_without_duplicates() {
        let report = check(
            "def name as string(\"x\")\nassert(name == \"y\", \"wrong name\")\nprint(nmae)\n",
        );
        assert_eq!(
            codes_and_lines(&report),
            vec![
                ("assertion-failed", Some(2)),
                ("undefined-identifier", Some(3))
            ]
        );
        let typo = &report.diagnostics[1];
        assert_eq!(
            typo.stage,
            Stage::Names,
            "the resolver's report, with its hint, wins"
        );
        assert_eq!(typo.hint.as_deref(), Some("did you mean 'name'?"));
        assert_eq!(typo.file, "main.def");
    }

    #[test]
    fn errors_inside_an_imported_module_name_that_module() {
        let report = check("def m as imported(\"imports/does_not_exist\")\n");
        assert_eq!(report.diagnostics.len(), 1, "{:?}", report.diagnostics);
        assert_eq!(report.diagnostics[0].stage, Stage::DryRun);
    }

    /// Spellings an assistant brings from other languages each get a hint with
    /// the DefLang way, so one `def check` is enough to fix them.
    #[test]
    fn spellings_from_other_languages_get_a_hint() {
        let cases = [
            ("print('x')\n", "strings use double quotes"),
            ("# note\n", "comments start with //"),
            ("def x = 1\n", "def x as integer(1)"),
            (
                "def x as integer(1)\nif (x > 1) ( print(x) ) else if (x < 0) ( print(x) )\n",
                "there is no 'else if'",
            ),
            ("def f as function() (\n  return\n)\nprint(f())\n", "there is no 'return'"),
        ];
        for (source, hint) in cases {
            let report = check(source);
            assert!(
                report
                    .diagnostics
                    .iter()
                    .any(|d| d.hint.as_deref().is_some_and(|h| h.contains(hint))),
                "{source:?} should hint {hint:?}, got {:?}",
                report.diagnostics
            );
        }
    }

    #[test]
    fn inspect_output_is_returned_not_printed() {
        let report = check(
            "def m as mock(GET, \"/u\").reply(200, \"hi\")\n\
             def r as response(request(GET).path(\"https://a.com/u\").with_mocks(m).do())\n\
             r.inspect()\nprint(\"suppressed\")\n",
        );
        assert!(report.is_ok());
        assert_eq!(report.output, "[inspect] 200 (ok, 0ms)\n  body:\n    hi\n");
    }

    /// `(` after a name in a header opens a call or the block, depending on
    /// what follows its `)`. The asserts run in the dry run, so each script
    /// must both parse and take the right branch.
    #[test]
    fn calls_and_blocks_in_headers_are_told_apart() {
        let prelude = "def big as function(n as integer) (\n  n > 1\n)\n\
                       def x as integer(5)\ndef one as integer(1)\n\
                       def yes as boolean(true)\ndef hits as integer(0)\n";
        let cases = [
            // calls
            ("if big(x) (\n  hits += 1\n)", 1),
            ("if big(x)\n(\n  hits += 1\n)", 1),
            ("if big(\n  x\n) (\n  hits += 1\n)", 1),
            ("if (big(x)) (\n  hits += 1\n)", 1),
            ("if big(x) == true (\n  hits += 1\n)", 1),
            ("if yes and big(x) (\n  hits += 1\n)", 1),
            ("if not big(x) (\n  hits += 1\n) else (\n  hits += 2\n)", 2),
            ("if big(5) and big(x - one) ( hits += 1 )", 1),
            ("if \"abc\".contains(concat(\"b\", \"c\")) ( hits += 1 )", 1),
            ("for i in range(one..x) (\n  hits += 1\n)", 5),
            ("while big(x) do (\n  x -= 1\n  hits += 1\n)", 4),
            ("while big(x)\ndo (\n  x -= 1\n  hits += 1\n)", 4),
            ("if match x ( 5 => big(x), _ => false ) ( hits += 1 )", 1),
            // blocks
            ("if yes ( hits += 1 )", 1),
            ("if yes (\n  big(x)\n  hits += 1\n)\nhits += 1", 2),
            ("if yes (\n  hits += 1\n)\n(hits)", 1),
            ("if yes ( if yes ( hits += 1 ) )", 1),
            ("def f as function() (\n  if yes ( 7 ) else ( 8 )\n)\nhits = f()", 7),
        ];
        for (body, hits) in cases {
            let source = format!("{prelude}{body}\nassert(hits == {hits}, \"hits: {{{{hits}}}}\")\n");
            let report = check(&source);
            assert!(report.is_ok(), "{body:?}: {:?}", report.diagnostics);
        }
    }

    #[test]
    fn a_while_without_do_still_says_so() {
        for source in ["def on as boolean(true)\nwhile on (\n  on = false\n)\n",
                       "def f as function(n as integer) ( n > 1 )\ndef x as integer(1)\nwhile f(x) ( x += 1 )\n"] {
            let report = check(source);
            assert!(
                report.diagnostics.iter().any(|d| d.message.contains("expected 'do'")),
                "{:?}", report.diagnostics
            );
        }
    }
}
