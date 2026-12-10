mod ast;
mod checker;
mod error;
mod help;
mod interpreter;
mod lexer;
mod lsp;
mod parser;
mod resolver;
mod server;
mod value;

use std::{collections::HashMap, fs, path::Path, process};

use clap::{Parser, Subcommand};
use error::{DefError, DefResult};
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
    },
    /// Start the DefLang language server (speaks LSP over stdio)
    Lsp,
}

fn main() {
    let cli = Cli::parse();

    match cli.command {
        Command::Run { file, params, update_snapshots } => {
            let params = match parse_params(params) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("{e}");
                    process::exit(1);
                }
            };
            if let Err(error) = run(&file, params, update_snapshots) {
                eprintln!("{error}");
                process::exit(1);
            }
        }
        Command::Check { file, params } => {
            let params = match parse_params(params) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("{e}");
                    process::exit(1);
                }
            };
            if let Err(error) = check(&file, params) {
                eprintln!("{error}");
                process::exit(1);
            }
        }
        Command::Server { file, port } => {
            if let Err(error) = server::serve(&file, port) {
                eprintln!("{error}");
                process::exit(1);
            }
        }
        Command::Help { topic } => match topic {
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
            DefError::Runtime(format!("invalid --param '{item}': expected KEY=VALUE"))
        })?;
        map.insert(key.trim().to_string(), value.to_string());
    }
    Ok(map)
}

fn run(path: &str, params: HashMap<String, String>, update_snapshots: bool) -> DefResult<()> {
    let source = fs::read_to_string(path)
        .map_err(|error| DefError::Runtime(format!("failed to read '{path}': {error}")))?;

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

fn check(path: &str, params: HashMap<String, String>) -> DefResult<()> {
    let source = fs::read_to_string(path)
        .map_err(|error| DefError::Runtime(format!("failed to read '{path}': {error}")))?;

    let base_dir = Path::new(path).parent().unwrap_or(Path::new("."));
    let skipped = checker::check_source(&source, base_dir, path, params)?;

    println!("{path}: syntax ok");
    if skipped > 0 {
        let noun = if skipped == 1 { "statement" } else { "statements" };
        println!(
            "note: {skipped} {noun} not verified — they read live HTTP responses \
             (add a mock or a saved snapshot to check them offline)"
        );
    }
    Ok(())
}
