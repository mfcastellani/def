//! The result of `def run --format json|junit`, for CI and AI agents.

use std::{collections::HashMap, fs, time::Duration};

use serde_json::{json, Value as Json};

use crate::diagnostic::Diagnostic;
use crate::session::Assertion;

pub struct RunReport {
    pub file: String,
    pub duration: Duration,
    /// Every assertion that ran, in order.
    pub assertions: Vec<Assertion>,
    /// What stopped the script. A run stops at the first error, so there is
    /// at most one.
    pub error: Option<Diagnostic>,
    /// The seed behind the script's random values, if it used any.
    pub seed: Option<u64>,
    /// What the script printed.
    pub output: String,
}

impl RunReport {
    pub fn is_ok(&self) -> bool {
        self.error.is_none()
    }

    fn failed(&self) -> usize {
        self.assertions.iter().filter(|a| !a.passed).count()
    }

    /// The JSON form. Its shape is documented in docs/cli.md#run-results;
    /// keep the two in step, since CI scripts and AI agents parse it.
    pub fn to_json(&self) -> Json {
        let mut sources = Sources::default();
        let assertions: Vec<_> = self
            .assertions
            .iter()
            .map(|a| {
                json!({
                    "kind": a.kind,
                    "ok": a.passed,
                    "message": a.message,
                    "file": a.file,
                    "line": a.span.map(|s| s.line),
                    "column": a.span.map(|s| s.column),
                    "source": sources.line(a),
                })
            })
            .collect();
        json!({
            "file": self.file,
            "ok": self.is_ok(),
            "duration_ms": self.duration.as_millis() as u64,
            "passed": self.assertions.len() - self.failed(),
            "failed": self.failed(),
            "assertions": assertions,
            // An array, like in `def check`, so tools read both the same way.
            "errors": self.error.iter().map(Diagnostic::to_json).collect::<Vec<_>>(),
            "output": self.output,
            "seed": self.seed,
        })
    }

    /// JUnit XML: a test case per assertion. An error that is not a failed
    /// assertion gets a test case of its own, and so does a script without
    /// assertions, since CI tools treat an empty suite as a mistake.
    pub fn to_junit(&self) -> String {
        let mut sources = Sources::default();
        let mut cases = String::new();
        for a in &self.assertions {
            let line = a.span.map_or(0, |s| s.line);
            let name = format!("line {line}: {}", sources.line(a).unwrap_or_else(|| a.kind.into()));
            let failure = (!a.passed).then(|| {
                // The error carries the hint and the exact text form.
                let detail = self.error.as_ref().map_or_else(String::new, |e| sources.render(e));
                ("failure", a.message.clone().unwrap_or_default(), a.kind, detail)
            });
            cases.push_str(&test_case(&name, &a.file, failure));
        }
        let error = self.error.as_ref().filter(|_| self.failed() == 0);
        if error.is_some() || self.assertions.is_empty() {
            let problem =
                error.map(|e| ("error", e.message.clone(), e.code.as_str(), sources.render(e)));
            cases.push_str(&test_case("script runs without errors", &self.file, problem));
        }

        let tests = cases.matches("<testcase ").count();
        let counts = format!(
            "tests=\"{tests}\" failures=\"{}\" errors=\"{}\" time=\"{:.3}\"",
            self.failed(),
            usize::from(error.is_some()),
            self.duration.as_secs_f64()
        );
        let properties = self.seed.map_or_else(String::new, |seed| {
            format!(
                "    <properties>\n      <property name=\"seed\" value=\"{seed}\"/>\n    </properties>\n"
            )
        });
        let output = if self.output.is_empty() {
            String::new()
        } else {
            format!("    <system-out>{}</system-out>\n", xml_escape(&self.output))
        };
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites {counts}>\n  \
             <testsuite name=\"{}\" {counts}>\n{properties}{cases}{output}  </testsuite>\n</testsuites>",
            xml_escape(&self.file)
        )
    }
}

fn test_case(
    name: &str,
    file: &str,
    problem: Option<(&str, String, &str, String)>,
) -> String {
    let open = format!(
        "    <testcase name=\"{}\" classname=\"{}\"",
        xml_escape(name),
        xml_escape(file)
    );
    match problem {
        None => format!("{open}/>\n"),
        Some((tag, message, kind, detail)) => format!(
            "{open}>\n      <{tag} message=\"{}\" type=\"{kind}\">{}</{tag}>\n    </testcase>\n",
            xml_escape(&message),
            xml_escape(&detail)
        ),
    }
}

/// Escapes text for XML content and attributes. Characters XML 1.0 can't
/// represent at all (most control characters) become U+FFFD.
fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("&#10;"),
            '\t' => out.push('\t'),
            c if c < ' ' || matches!(c, '\u{FFFE}' | '\u{FFFF}') => out.push('\u{FFFD}'),
            c => out.push(c),
        }
    }
    out
}

/// Source files the report quotes, read once each.
#[derive(Default)]
struct Sources(HashMap<String, Option<String>>);

impl Sources {
    fn text(&mut self, file: &str) -> Option<&str> {
        self.0
            .entry(file.to_string())
            .or_insert_with(|| fs::read_to_string(file).ok())
            .as_deref()
    }

    /// The line an assertion is on, trimmed.
    fn line(&mut self, assertion: &Assertion) -> Option<String> {
        let line = assertion.span?.line;
        let text = self.text(&assertion.file)?;
        Some(text.lines().nth(line - 1)?.trim().to_string())
    }

    fn render(&mut self, diagnostic: &Diagnostic) -> String {
        let source = self.text(&diagnostic.file);
        diagnostic.render(source, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{run_script, RunOptions};

    /// Both forms of a report, made while the files it quotes still exist.
    struct Rendered {
        json: Json,
        junit: String,
    }

    impl Rendered {
        fn to_json(&self) -> Json {
            self.json.clone()
        }
        fn to_junit(&self) -> String {
            self.junit.clone()
        }
    }

    /// Runs `source` from a real file, as `def run --format json` does.
    fn report(name: &str, source: &str) -> Rendered {
        let dir = std::env::temp_dir().join(format!("def-report-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("lib.def"), "def even as function(n as integer) (\n  assert(n % 2 == 0)\n  true\n)\n").unwrap();
        let file = dir.join("main.def");
        fs::write(&file, source).unwrap();
        let report = run_script(file.to_str().unwrap(), RunOptions { record: true, ..Default::default() });
        let rendered = Rendered { json: report.to_json(), junit: report.to_junit() };
        fs::remove_dir_all(&dir).unwrap();
        rendered
    }

    fn positions(json: &Json) -> Vec<(String, bool, u64, u64)> {
        json["assertions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| {
                (
                    a["kind"].as_str().unwrap().to_string(),
                    a["ok"].as_bool().unwrap(),
                    a["line"].as_u64().unwrap(),
                    a["column"].as_u64().unwrap(),
                )
            })
            .collect()
    }

    const MOCKED: &str = "def m as mock(GET, \"/u\").reply(404, \"no\")\n\
        def res as response(request(GET).path(\"https://api.example.com/u\").with_mocks(m).do())\n";

    #[test]
    fn lists_every_assertion_and_captures_output() {
        let json = report(
            "pass",
            "print(\"hi\")\nassert(1 == 1, \"never shown\")\nfor i in range(1..2) (\n  assert(i > 0)\n)\nprint(\"bye\")\n",
        )
        .to_json();
        assert_eq!(json["ok"], true);
        assert_eq!(json["passed"], 3);
        assert_eq!(json["failed"], 0);
        assert_eq!(json["errors"], json!([]));
        assert_eq!(json["output"], "hi\nbye\n");
        let assert = |line, column| ("assert".to_string(), true, line, column);
        assert_eq!(positions(&json), [assert(2, 1), assert(4, 3), assert(4, 3)]);
        assert_eq!(json["assertions"][0]["message"], Json::Null);
        assert_eq!(json["assertions"][1]["source"], "assert(i > 0)");
    }

    #[test]
    fn stops_at_the_failed_assertion_and_explains_it() {
        let json = report("fail", "assert(true)\nassert(1 == 2, \"math {{1 + 1}}\")\nassert(true)\n").to_json();
        assert_eq!(json["ok"], false);
        assert_eq!((&json["passed"], &json["failed"]), (&json!(1), &json!(1)));
        assert_eq!(json["assertions"][1]["message"], "assertion failed: math 2");
        assert_eq!(json["errors"][0]["code"], "assertion-failed");
        assert_eq!(json["errors"][0]["stage"], "run");
        assert_eq!(json["errors"][0]["line"], 2);
    }

    #[test]
    fn chained_expects_each_have_their_own_position() {
        let json = report("chain", &format!("{MOCKED}res.expect(size == 2).expect(status == 200)\n")).to_json();
        assert_eq!(
            positions(&json),
            [("expect".to_string(), true, 3, 5), ("expect".to_string(), false, 3, 23)]
        );
        assert_eq!(json["errors"][0]["column"], 23, "the error points at the expect that failed");
    }

    #[test]
    fn assertions_in_modules_name_the_module() {
        let json = report("module", "def lib as imported(\"lib\")\nassert(lib.even(2))\nassert(lib.even(3))\n").to_json();
        let files: Vec<_> = json["assertions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["file"].as_str().unwrap().rsplit('/').next().unwrap())
            .collect();
        assert_eq!(files, ["lib.def", "main.def", "lib.def"]);
        assert_eq!(json["assertions"][2]["ok"], false);
    }

    #[test]
    fn missing_snapshots_are_failed_assertions_but_bad_calls_are_not() {
        let missing = report("snap", &format!("{MOCKED}res.assert_snapshot()\n")).to_json();
        assert_eq!(positions(&missing), [("assert_snapshot".to_string(), false, 3, 5)]);
        let bad_call = report("badcall", &format!("{MOCKED}res.assert_snapshot(1)\nassert(1)\n")).to_json();
        assert_eq!(bad_call["failed"], 0);
        assert_eq!(bad_call["errors"][0]["code"], "type-error");
    }

    #[test]
    fn input_and_syntax_errors_are_reported_too() {
        let missing = run_script("no/such.def", RunOptions { record: true, ..Default::default() }).to_json();
        assert_eq!(missing["errors"][0]["code"], "unreadable-file");
        assert_eq!(missing["errors"][0]["stage"], "input");
        let syntax = report("syntax", "def x = 1\n").to_json();
        assert_eq!(syntax["errors"][0]["stage"], "syntax");
        assert_eq!(syntax["assertions"], json!([]));
    }

    #[test]
    fn junit_has_a_case_per_assertion_and_is_valid_xml() {
        let xml = report(
            "junit",
            "print(\"<a> & \\\"b\\\"\")\nassert(1 < 2)\nassert(2 < 1, \"a & b <c>\")\n",
        )
        .to_junit();
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let suite = doc.descendants().find(|n| n.has_tag_name("testsuite")).unwrap();
        assert_eq!(suite.attribute("tests"), Some("2"));
        assert_eq!(suite.attribute("failures"), Some("1"));
        assert_eq!(suite.attribute("errors"), Some("0"));
        let cases: Vec<_> = suite.children().filter(|n| n.has_tag_name("testcase")).collect();
        assert_eq!(cases[0].attribute("name"), Some("line 2: assert(1 < 2)"));
        assert!(!cases[0].children().any(|n| n.is_element()));
        let failure = cases[1].children().find(|n| n.has_tag_name("failure")).unwrap();
        assert_eq!(failure.attribute("message"), Some("assertion failed: a & b <c>"));
        assert!(failure.text().unwrap().contains("^^^^^^"));
        let out = suite.children().find(|n| n.has_tag_name("system-out")).unwrap();
        assert_eq!(out.text(), Some("<a> & \"b\"\n"));
    }

    #[test]
    fn a_reported_seed_reproduces_the_run() {
        let source = "def a as integer().random(1, 1000000000)\n\
            def b as float().random(0, 1)\nprint(a)\nprint(b)\n";
        let options = |seed| RunOptions { record: true, seed, ..Default::default() };
        let dir = std::env::temp_dir().join(format!("def-seed-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("main.def");
        fs::write(&file, source).unwrap();
        let run = |seed| run_script(file.to_str().unwrap(), options(seed));

        let unseeded = run(None);
        let seed = unseeded.seed.expect("the run used random values");
        assert_eq!(run(Some(seed)).output, unseeded.output);
        assert_eq!(run(Some(seed)).to_json()["seed"], seed);
        assert_ne!(run(Some(seed + 1)).output, unseeded.output);
        assert!(run(Some(7)).to_junit().contains("<property name=\"seed\" value=\"7\"/>"));
        // Fixed on purpose: a change here breaks every `--seed` in use.
        assert_eq!(run(Some(42)).output, "526557410\n0.542725209903144\n");

        let not_random = report("noseed", "print(1)\n");
        assert_eq!(not_random.to_json()["seed"], Json::Null);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn modules_draw_from_the_same_seeded_sequence() {
        let dir = std::env::temp_dir().join(format!("def-seedmod-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("dice.def"), "def roll as function() (\n  def n as integer().random(1, 1000000)\n  n\n)\n").unwrap();
        let run = |source: &str| {
            let file = dir.join("main.def");
            fs::write(&file, source).unwrap();
            run_script(
                file.to_str().unwrap(),
                RunOptions { record: true, seed: Some(5), ..Default::default() },
            )
            .output
        };
        let own = run("def a as integer().random(1, 1000000)\ndef b as integer().random(1, 1000000)\nprint(a)\nprint(b)\n");
        let mixed = run("def dice as imported(\"dice\")\nprint(dice.roll())\ndef b as integer().random(1, 1000000)\nprint(b)\n");
        assert_eq!(own, mixed);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn junit_never_reports_an_empty_suite() {
        let ok = report("empty", "def x as integer(1)\n").to_junit();
        assert!(ok.contains("tests=\"1\" failures=\"0\" errors=\"0\""), "{ok}");
        let broken = report("broken", "assert(true)\nprint(1 / 0)\n").to_junit();
        assert!(broken.contains("tests=\"2\" failures=\"0\" errors=\"1\""), "{broken}");
        assert!(broken.contains("<error message="), "{broken}");
    }

    #[test]
    fn xml_escape_drops_characters_xml_cannot_hold() {
        assert_eq!(xml_escape("a\u{1b}[0m<"), "a\u{FFFD}[0m&lt;");
    }
}
