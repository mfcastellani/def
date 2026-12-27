mod ast;
mod checker;
mod diagnostic;
mod error;
mod help;
mod interpreter;
mod lexer;
mod lsp;
mod parser;
mod reference;
mod resolver;
mod server;
mod value;

use std::{collections::HashMap, fs, io::IsTerminal, path::Path, process};

use clap::{Parser, Subcommand, ValueEnum};
use diagnostic::{Diagnostic, Stage};
use error::{DefError, DefResult, ErrorCode};
use interpreter::Interpreter;
use lexer::Lexer;
use parser::Parser as DefParser;

#[derive(Parser)]
#[command(
    name = "def",
    about = "DefLang — a scripting language for HTTP workflows",
    version,
    disable_help_subcommand = true
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run a .def script
    Run {
        /// Path to the .def file to execute
        file: String,
        /// Pass a named parameter: --param key=value (repeatable)
        #[arg(long = "param", value_name = "KEY=VALUE")]
        params: Vec<String>,
        /// Re-record snapshots: .snapshot() and .mock_with_snapshot() overwrite
        /// existing recordings, and assert_snapshot() saves the response instead of comparing
        #[arg(long)]
        update_snapshots: bool,
    },
    /// Validate a .def script without touching the network (dry-run)
    Check {
        /// Path to the .def file to validate
        file: String,
        /// Pass a named parameter: --param key=value (repeatable)
        #[arg(long = "param", value_name = "KEY=VALUE")]
        params: Vec<String>,
        /// Output format: human-readable text, or JSON for editors, CI and AI agents
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },
    /// Start a local HTTP mock server from a .def file
    Server {
        /// Path to the .def file that declares the mocks
        file: String,
        /// Port to listen on
        #[arg(long, default_value_t = 8765)]
        port: u16,
    },
    /// Show DefLang language help and topic list
    Help {
        /// Topic to show details for (omit to list all topics)
        topic: Option<String>,
        /// Print the whole language on one page (same as `def help reference`)
        #[arg(long, conflicts_with = "topic")]
        all: bool,
    },
    /// Start the DefLang language server (speaks LSP over stdio)
    Lsp,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum OutputFormat {
    Text,
    Json,
}

fn main() {
    let cli = Cli::parse();

    match cli.command {
        Command::Run { file, params, update_snapshots } => {
            let result = parse_params(params).and_then(|p| run(&file, p, update_snapshots));
            if let Err(error) = result {
                print_error(&error, Stage::Run, &file);
                process::exit(1);
            }
        }
        Command::Check { file, params, format } => {
            if !check(&file, params, format) {
                process::exit(1);
            }
        }
        Command::Server { file, port } => {
            if let Err(error) = server::serve(&file, port) {
                print_error(&error, Stage::Run, &file);
                process::exit(1);
            }
        }
        Command::Help { all: true, .. } => help::print_topic("reference"),
        Command::Help { topic, all: false } => match topic {
            None => help::print_help(),
            Some(topic) => help::print_topic(&topic),
        },
        Command::Lsp => {
            if let Err(error) = lsp::run() {
                eprintln!("lsp error: {error}");
                process::exit(1);
            }
        }
    }
}

fn parse_params(raw: Vec<String>) -> DefResult<HashMap<String, String>> {
    let mut map = HashMap::new();
    for item in raw {
        let (key, value) = item.split_once('=').ok_or_else(|| {
            DefError::runtime(format!("invalid --param '{item}'"))
                .with_code(ErrorCode::InvalidParam)
                .with_hint("write it as --param KEY=VALUE")
        })?;
        map.insert(key.trim().to_string(), value.to_string());
    }
    Ok(map)
}

fn run(path: &str, params: HashMap<String, String>, update_snapshots: bool) -> DefResult<()> {
    let source = read_source(path)?;

    let mut lexer = Lexer::new(&source);
    let tokens = lexer.tokenize().map_err(|e| e.in_file(path))?;
    let program = DefParser::new(tokens)
        .parse_program()
        .map_err(|e| e.in_file(path))?;
    let base_dir = Path::new(path).parent().unwrap_or(Path::new("."));
    Interpreter::with_base_dir(base_dir)
        .with_source_file(path)
        .with_params(params)
        .with_update_snapshots(update_snapshots)
        .interpret(&program)?;

    Ok(())
}

/// Runs `def check` and prints its report. Returns whether the script is ok.
fn check(path: &str, params: Vec<String>, format: OutputFormat) -> bool {
    let report = check_report(path, params);
    match format {
        OutputFormat::Json => print_check_json(path, &report),
        OutputFormat::Text => print_check_text(path, &report),
    }
    report.is_ok()
}

fn check_report(path: &str, params: Vec<String>) -> checker::CheckReport {
    let failed = |error: DefError| checker::CheckReport {
        diagnostics: vec![Diagnostic::from_error(&error, Stage::Input, path)],
        skipped: 0,
    };
    let params = match parse_params(params) {
        Ok(params) => params,
        Err(error) => return failed(error),
    };
    let source = match read_source(path) {
        Ok(source) => source,
        Err(error) => return failed(error),
    };
    let base_dir = Path::new(path).parent().unwrap_or(Path::new("."));
    checker::check_source(&source, base_dir, path, params)
}

fn read_source(path: &str) -> DefResult<String> {
    fs::read_to_string(path).map_err(|error| {
        DefError::runtime(format!("failed to read '{path}': {error}"))
            .with_code(ErrorCode::UnreadableFile)
    })
}

/// Whether to color what goes to stderr: only for a terminal, and never when
/// NO_COLOR is set (https://no-color.org).
fn stderr_color() -> bool {
    std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none()
}

/// Renders diagnostics with an excerpt of their source. Files are read once
/// each; a file that can't be read is shown by location only.
fn print_diagnostics(diagnostics: &[Diagnostic]) {
    let color = stderr_color();
    let mut sources: HashMap<String, Option<String>> = HashMap::new();
    for (index, diagnostic) in diagnostics.iter().enumerate() {
        let source = sources
            .entry(diagnostic.file.clone())
            .or_insert_with(|| fs::read_to_string(&diagnostic.file).ok());
        if index > 0 {
            eprintln!();
        }
        eprintln!("{}", diagnostic.render(source.as_deref(), color));
    }
}

/// `def run` and `def server` failures.
fn print_error(error: &DefError, stage: Stage, path: &str) {
    print_diagnostics(&[Diagnostic::from_error(error, stage, path)]);
}

fn print_check_text(path: &str, report: &checker::CheckReport) {
    if !report.is_ok() {
        print_diagnostics(&report.diagnostics);
        let count = report.diagnostics.len();
        let noun = if count == 1 { "error" } else { "errors" };
        eprintln!();
        eprintln!("{path}: {count} {noun}");
        return;
    }

    println!("{path}: syntax ok");
    if report.skipped > 0 {
        let skipped = report.skipped;
        let noun = if skipped == 1 { "statement" } else { "statements" };
        println!(
            "note: {skipped} {noun} not verified — they read live HTTP responses \
             (add a mock or a saved snapshot to check them offline)"
        );
    }
}

/// The JSON report. Its shape is documented in docs/cli.md; keep the two in
/// step, since editors, CI scripts and AI agents parse it.
fn print_check_json(path: &str, report: &checker::CheckReport) {
    let errors: Vec<_> = report.diagnostics.iter().map(Diagnostic::to_json).collect();
    let output = serde_json::json!({
        "file": path,
        "ok": report.is_ok(),
        "errors": errors,
        "skipped": report.skipped,
    });
    println!("{}", serde_json::to_string_pretty(&output).expect("JSON values always serialize"));
}
