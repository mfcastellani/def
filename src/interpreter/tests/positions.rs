//! Where errors point: every runtime error carries the line and column of
//! the innermost statement that failed, at the name it is about when there is
//! one, and the file it happened in.

use super::*;
use crate::error::{ErrorCode, Span};

fn span_of(error: &DefError) -> Option<Span> {
    error.report().and_then(|report| report.span)
}

#[test]
fn an_error_points_at_the_name_it_is_about() {
    let error = interpret_error("def age as integer(30)\nage.upper()", ".");
    assert_eq!(error.report().unwrap().code, ErrorCode::UndefinedMethod);
    assert_eq!(span_of(&error), Some(Span::new(2, 5, 5)));
}

#[test]
fn an_error_without_a_name_points_at_the_whole_statement() {
    let error = interpret_error("def x as integer(10 / 0)", ".");
    assert_eq!(span_of(&error), Some(Span::new(1, 1, 24)));
}

#[test]
fn an_error_in_a_block_points_inside_the_block_not_at_its_header() {
    let error = interpret_error(
        "def x as integer(1)\nif x > 0 (\n  print(x)\n  assert(x == 2, \"boom\")\n)",
        ".",
    );
    assert_eq!(error.report().unwrap().code, ErrorCode::AssertionFailed);
    assert_eq!(span_of(&error), Some(Span::new(4, 3, 6)));
}

#[test]
fn an_error_in_a_function_points_at_the_function_body() {
    let error = interpret_error(
        "def f as function(n as integer) (\n  n.nope()\n)\nprint(f(1))",
        ".",
    );
    assert_eq!(span_of(&error), Some(Span::new(2, 5, 4)));
}

#[test]
fn a_name_inside_a_placeholder_points_into_the_string() {
    // The escaped quotes before the placeholder shift nothing: columns are
    // counted in the source, not in the processed string.
    let error = interpret_error(r#"print("a \"b\" {{ nope }}")"#, ".");
    assert_eq!(span_of(&error), Some(Span::new(1, 19, 4)));
}

#[test]
fn an_error_in_an_imported_module_names_that_module() {
    let error = interpret_error(
        "def math as imported(\"imports/math\")\nprint(math.divide(1, 0))",
        "examples/language",
    );
    let report = error.report().unwrap();
    assert!(report.file.as_deref().is_some_and(|f| f.ends_with("math.def")), "{report:?}");
    // `a / b` in `divide`, in math.def.
    assert_eq!(report.span.map(|s| (s.line, s.column)), Some((17, 3)), "{report:?}");
}

#[test]
fn the_main_file_is_named_when_the_interpreter_has_one() {
    let tokens = Lexer::new("assert(false)").tokenize().unwrap();
    let program = Parser::new(tokens).parse_program().unwrap();
    let error = Interpreter::with_base_dir(".")
        .with_source_file("main.def")
        .interpret(&program)
        .unwrap_err();
    assert_eq!(error.to_string(), "runtime error: assertion failed at line 1 in 'main.def'");
}
