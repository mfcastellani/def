use std::{collections::HashMap, path::Path};

use crate::error::DefResult;
use crate::interpreter::Interpreter;
use crate::lexer::Lexer;
use crate::parser::Parser as DefParser;

/// Lexes, parses, and dry-run-interprets `source`. `label` is used only for
/// error-message formatting (via `Interpreter::with_source_file`) — it does
/// not need to point at a real file on disk, so callers can feed in an
/// unsaved editor buffer under the path it would be saved to.
pub fn check_source(
    source: &str,
    base_dir: &Path,
    label: &str,
    params: HashMap<String, String>,
) -> DefResult<()> {
    let mut lexer = Lexer::new(source);
    let tokens = lexer.tokenize().map_err(|e| e.in_file(label))?;
    let program = DefParser::new(tokens)
        .parse_program()
        .map_err(|e| e.in_file(label))?;

    Interpreter::with_base_dir(base_dir)
        .with_source_file(label)
        .with_dry_run(true)
        .with_params(params)
        .interpret(&program)?;

    Ok(())
}
