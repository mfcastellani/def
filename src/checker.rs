use std::{collections::HashMap, path::Path};

use crate::error::DefResult;
use crate::interpreter::Interpreter;
use crate::lexer::Lexer;
use crate::parser::Parser as DefParser;

/// Lexes, parses, statically resolves names, and dry-run-interprets `source`. On success, returns how
/// many statements were skipped because they read data from a request that
/// would hit the network (no mock or saved snapshot answered it). `label` is used only for
/// error-message formatting (via `Interpreter::with_source_file`) — it does
/// not need to point at a real file on disk, so callers can feed in an
/// unsaved editor buffer under the path it would be saved to.
pub fn check_source(
    source: &str,
    base_dir: &Path,
    label: &str,
    params: HashMap<String, String>,
) -> DefResult<usize> {
    let mut lexer = Lexer::new(source);
    let tokens = lexer.tokenize().map_err(|e| e.in_file(label))?;
    let program = DefParser::new(tokens)
        .parse_program()
        .map_err(|e| e.in_file(label))?;

    // Every branch, loop body and function, including the ones the dry-run
    // below never executes.
    crate::resolver::resolve_program(&program).map_err(|e| e.in_file(label))?;

    let mut interpreter = Interpreter::with_base_dir(base_dir)
        .with_source_file(label)
        .with_dry_run(true)
        .with_params(params);
    interpreter.interpret(&program)?;

    Ok(interpreter.dry_run_skipped())
}
