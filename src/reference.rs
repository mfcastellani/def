//! The compact language reference, `docs/reference.md`: the whole language
//! on one page, for AI assistants and quick lookup. It is embedded in the
//! binary (`def help reference`), so it always matches the installed version.
//!
//! The tests below keep it true: every `def` code block must pass `def check`
//! with no errors, and every method, builtin function, `expect` field and
//! error code the interpreter knows must be mentioned. Adding a method without
//! documenting it here fails the build.

pub const TEXT: &str = include_str!("../docs/reference.md");

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::Path;

    use regex::Regex;

    use super::TEXT;
    use crate::error::ErrorCode;
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    /// Code blocks of the reference: (info string, code, line of the fence).
    fn code_blocks() -> Vec<(String, String, usize)> {
        let mut blocks = Vec::new();
        let mut current: Option<(String, String, usize)> = None;
        for (index, line) in TEXT.lines().enumerate() {
            match (&mut current, line.strip_prefix("```")) {
                (None, Some(info)) => current = Some((info.trim().to_string(), String::new(), index + 1)),
                (Some(_), Some(_)) => blocks.extend(current.take()),
                (Some((_, code, _)), None) => {
                    code.push_str(line);
                    code.push('\n');
                }
                (None, None) => {}
            }
        }
        assert!(current.is_none(), "unclosed code block in docs/reference.md");
        blocks
    }

    #[test]
    fn every_def_example_passes_check() {
        let blocks: Vec<_> = code_blocks().into_iter().filter(|(info, _, _)| info == "def").collect();
        assert!(blocks.len() >= 8, "expected the reference to have def examples");
        for (_, code, line) in blocks {
            let report = crate::checker::check_source(
                &code,
                Path::new("."),
                "reference.def",
                HashMap::new(),
            );
            let errors: Vec<_> = report
                .diagnostics
                .iter()
                .map(|d| d.render(Some(&code), false))
                .collect();
            assert!(
                errors.is_empty(),
                "the def block at docs/reference.md:{line} does not pass def check:\n{}",
                errors.join("\n\n")
            );
        }
    }

    /// Blocks marked `def syntax` use files that don't exist here (templates,
    /// modules), so they only need to be valid DefLang.
    #[test]
    fn every_syntax_only_example_parses() {
        let blocks: Vec<_> =
            code_blocks().into_iter().filter(|(info, _, _)| info == "def syntax").collect();
        assert!(!blocks.is_empty());
        for (_, code, line) in blocks {
            let tokens = Lexer::new(&code).tokenize_all();
            let result = tokens.map(|tokens| Parser::new(tokens).parse_program_all());
            assert!(
                matches!(result, Ok(Ok(_))),
                "the def syntax block at docs/reference.md:{line} does not parse: {result:?}"
            );
        }
    }

    /// Method names the interpreter dispatches on: the `"name" =>` arms of the
    /// files that implement methods.
    fn interpreter_methods() -> Vec<String> {
        let sources = [
            include_str!("interpreter/values.rs"),
            include_str!("interpreter/strings.rs"),
            include_str!("interpreter/collections.rs"),
            include_str!("interpreter/datetime.rs"),
            include_str!("interpreter/mock.rs"),
            include_str!("interpreter/http.rs"),
            include_str!("interpreter/mod.rs"),
        ];
        let arm = Regex::new(r#"(?m)^\s+("[a-z_]+"(?:\s*\|\s*"[a-z_]+")*)\s*=>"#).unwrap();
        let name = Regex::new(r#""([a-z_]+)""#).unwrap();
        let mut methods: Vec<String> = sources
            .iter()
            .flat_map(|source| arm.captures_iter(source).map(|c| c[1].to_string()))
            .flat_map(|names| {
                name.captures_iter(&names).map(|c| c[1].to_string()).collect::<Vec<_>>()
            })
            .collect();
        methods.sort();
        methods.dedup();
        methods
    }

    #[test]
    fn every_method_is_documented() {
        let methods = interpreter_methods();
        assert!(methods.len() > 80, "found only {} methods: {methods:?}", methods.len());
        let missing: Vec<_> =
            methods.iter().filter(|m| !TEXT.contains(&format!("{m}("))).collect();
        assert!(missing.is_empty(), "methods missing from docs/reference.md: {missing:?}");
    }

    #[test]
    fn every_builtin_function_and_expect_field_is_documented() {
        for function in crate::resolver::BUILTIN_FUNCTIONS {
            assert!(TEXT.contains(&format!("{function}(")), "builtin {function}() is missing");
        }
        for field in crate::resolver::EXPECT_FIELDS {
            assert!(TEXT.contains(&format!("`{field}`")), "expect field {field} is missing");
        }
    }

    #[test]
    fn every_error_code_is_documented() {
        let cli_docs = include_str!("../docs/cli.md");
        for code in ErrorCode::ALL {
            let code = format!("`{}`", code.as_str());
            assert!(TEXT.contains(&code), "error code {code} missing from docs/reference.md");
            assert!(cli_docs.contains(&code), "error code {code} missing from docs/cli.md");
        }
    }

    /// The point of the reference is to fit in a model's context next to the
    /// task. Around 10k tokens at most; past that, cut rather than grow.
    #[test]
    fn stays_compact() {
        assert!(TEXT.len() < 40_000, "docs/reference.md is {} bytes; keep it under 40 KB", TEXT.len());
    }
}
