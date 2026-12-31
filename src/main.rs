mod ast;
mod checker;
mod diagnostic;
mod error;
mod help;
mod interpreter;
mod lexer;
mod lsp;
mod parse_command;
mod parser;
mod permissions;
mod reference;
mod resolver;
mod run_report;
mod server;
mod session;
mod value;

use std::{collections::HashMap, fs, io::{IsTerminal, Read}, path::{Path, PathBuf}, process, rc::Rc, time::Instant};

use clap::{Args, Parser, Subcommand, ValueEnum};
use diagnostic::{Diagnostic, Stage};
use error::{DefError, DefResult, ErrorCode};
use interpreter::Interpreter;
use lexer::Lexer;
use parser::Parser as DefParser;
use permissions::{HostGrant, PathGrant, Permissions};
use run_report::RunReport;
use session::Session;

#[derive(Parser)]
#[command(
    name = "def",
    about = "DefLang, a scripting language for HTTP workflows\nby Marcelo Castellani - 2026",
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
        /// Make random() return the same values on every run
        #[arg(long, value_name = "NUMBER")]
        seed: Option<u64>,
        /// Re-record snapshots: .snapshot() and .mock_with_snapshot() overwrite
        /// existing recordings, and assert_snapshot() saves the response instead of comparing
        #[arg(long)]
        update_snapshots: bool,
        /// Output format: the script's own output, or a report of every
        /// assertion as JSON (AI agents, scripts) or JUnit XML (CI)
        #[arg(long, value_enum, default_value_t = RunFormat::Text)]
        format: RunFormat,
        #[command(flatten)]
        permissions: PermissionArgs,
    },
    /// Validate a .def script without touching the network (dry-run)
    Check {
        /// Path to the .def file to validate
        file: String,
        /// Pass a named parameter: --param key=value (repeatable)
        #[arg(long = "param", value_name = "KEY=VALUE")]
        params: Vec<String>,
        /// Make random() return the same values on every run
        #[arg(long, value_name = "NUMBER")]
        seed: Option<u64>,
        /// Output format: human-readable text, or JSON for editors, CI and AI agents
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
        #[command(flatten)]
        permissions: PermissionArgs,
    },
    /// Turn a curl or wget command into a .def script
    Parse {
        /// Name of the script to write [default: from the method and URL]
        #[arg(short, long, value_name = "FILE")]
        output: Option<String>,
        /// Replace existing files
        #[arg(long)]
        force: bool,
        /// The command, as is or as one quoted string; `-` reads it from stdin
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true, value_name = "COMMAND")]
        command: Vec<String>,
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

/// Limits on what a script may touch. Any of these options turns on the
/// limits: what is not allowed is denied.
#[derive(Args)]
#[command(next_help_heading = "Permissions (all allowed unless one of these is given)")]
struct PermissionArgs {
    /// Deny network, writing, environment variables, and reading outside the
    /// script's folder, except for what the other options allow
    #[arg(long)]
    sandbox: bool,
    /// Allow connecting to these hosts, or to any if none is given
    /// [api.example.com, localhost:3000, *.example.com]
    #[arg(long, value_name = "HOST,...", value_parser = HostGrant::parse,
          num_args = 0..=1, require_equals = true, value_delimiter = ',')]
    allow_net: Option<Vec<HostGrant>>,
    /// Allow reading these files and folders, or any if none is given
    #[arg(long, value_name = "PATH,...", value_parser = PathGrant::parse,
          num_args = 0..=1, require_equals = true, value_delimiter = ',')]
    allow_read: Option<Vec<PathGrant>>,
    /// Allow writing these files and folders, or any if none is given
    #[arg(long, value_name = "PATH,...", value_parser = PathGrant::parse,
          num_args = 0..=1, require_equals = true, value_delimiter = ',')]
    allow_write: Option<Vec<PathGrant>>,
    /// Allow reading these environment variables, or any if none is given
    #[arg(long, value_name = "NAME,...", value_parser = permissions::parse_env_name,
          num_args = 0..=1, require_equals = true, value_delimiter = ',')]
    allow_env: Option<Vec<String>>,
}

impl PermissionArgs {
    fn for_script(self, path: &str) -> Permissions {
        let limited = self.sandbox
            || self.allow_net.is_some()
            || self.allow_read.is_some()
            || self.allow_write.is_some()
            || self.allow_env.is_some();
        if !limited {
            return Permissions::default();
        }
        Permissions::restricted(self.allow_net, self.allow_read, self.allow_write, self.allow_env)
            .with_script_folder(Path::new(path).parent().unwrap_or(Path::new(".")))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum OutputFormat {
    Text,
    Json,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum RunFormat {
    Text,
    Json,
    Junit,
}

fn main() {
    let cli = Cli::parse();

    match cli.command {
        Command::Run { file, params, seed, permissions, update_snapshots, format } => {
            let record = format != RunFormat::Text;
            let permissions = permissions.for_script(&file);
            let report = run_script(&file, RunOptions { params, seed, permissions, update_snapshots, record });
            match format {
                RunFormat::Text => {
                    print_diagnostics(report.error.as_slice());
                    if let (false, Some(used)) = (report.is_ok(), report.seed) {
                        eprintln!("\nnote: this run used random values; --seed {used} repeats them");
                    }
                }
                RunFormat::Json => print_json(&report.to_json()),
                RunFormat::Junit => println!("{}", report.to_junit()),
            }
            if !report.is_ok() {
                process::exit(1);
            }
        }
        Command::Check { file, params, seed, permissions, format } => {
            let session = Session::capturing()
                .with_seed(seed)
                .with_permissions(permissions.for_script(&file));
            if !check(&file, params, session, format) {
                process::exit(1);
            }
        }
        Command::Parse { output, force, command } => {
            if let Err(message) = parse_to_script(command, output, force) {
                eprintln!("error: {message}");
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

/// Runs `def parse`: writes the script and says what it did.
fn parse_to_script(command: Vec<String>, output: Option<String>, force: bool) -> Result<(), String> {
    let command = match command.as_slice() {
        [stdin] if stdin == "-" => {
            let mut text = String::new();
            std::io::stdin().read_to_string(&mut text).map_err(|e| format!("failed to read stdin: {e}"))?;
            // Always a whole command, even one that is a single word.
            vec![format!("{} ", text.trim())]
        }
        _ => command,
    };
    let parsed = parse_command::parse(&command)?;
    let mut script = PathBuf::from(output.unwrap_or_else(|| parsed.default_name()));
    if script.extension().is_none_or(|extension| extension != "def") {
        let name = script.file_name().ok_or("-o needs a file name")?.to_string_lossy().into_owned();
        script.set_file_name(format!("{name}.def"));
    }
    let name = script.file_stem().ok_or("-o needs a file name")?.to_string_lossy().into_owned();

    let written = parse_command::write(&parsed.generate(&name), &script, force)?;
    for file in &written {
        println!("wrote {file}");
    }
    println!("run it with: def run {}", script.display());

    for note in &parsed.notes {
        eprintln!("note: {note}");
    }
    if parsed.has_secrets() {
        eprintln!("note: the script contains credentials from the command; before sharing it, read them with from_env_var");
    }
    let snapshot = parse_command::snapshot_file_name(&name);
    if script.with_file_name("snapshots").join(format!("{snapshot}.sdef")).exists() {
        eprintln!("note: snapshots/{snapshot} already exists and will be replayed; run with --update-snapshots to record the new request");
    }
    Ok(())
}

/// The options of `def run`, as given on the command line.
#[derive(Default)]
struct RunOptions {
    params: Vec<String>,
    seed: Option<u64>,
    permissions: Permissions,
    update_snapshots: bool,
    /// Capture the output and every assertion for a machine-readable report,
    /// instead of printing as the script runs.
    record: bool,
}

/// Runs a script. Errors, including an unreadable file, are in the report.
fn run_script(path: &str, options: RunOptions) -> RunReport {
    let session = if options.record { Session::recording() } else { Session::default() };
    let session = Rc::new(session.with_seed(options.seed).with_permissions(options.permissions.clone()));
    let start = Instant::now();
    let result = execute(path, options, &session);
    RunReport {
        file: path.to_string(),
        duration: start.elapsed(),
        assertions: session.take_assertions(),
        error: result.err().map(|(error, stage)| Diagnostic::from_error(&error, stage, path)),
        seed: session.used_seed(),
        output: session.take_output(),
    }
}

fn execute(path: &str, options: RunOptions, session: &Rc<Session>) -> Result<(), (DefError, Stage)> {
    let input = |error| (error, Stage::Input);
    let syntax = |error: DefError| (error.in_file(path), Stage::Syntax);

    let params = parse_params(options.params).map_err(input)?;
    let source = read_source(path).map_err(input)?;
    let tokens = Lexer::new(&source).tokenize().map_err(syntax)?;
    let program = DefParser::new(tokens).parse_program().map_err(syntax)?;
    let base_dir = Path::new(path).parent().unwrap_or(Path::new("."));
    Interpreter::with_base_dir(base_dir)
        .with_source_file(path)
        .with_params(params)
        .with_update_snapshots(options.update_snapshots)
        .with_session(session.clone())
        .interpret(&program)
        .map_err(|error| (error, Stage::Run))?;
    Ok(())
}

/// Runs `def check` and prints its report. Returns whether the script is ok.
fn check(path: &str, params: Vec<String>, session: Session, format: OutputFormat) -> bool {
    let report = check_report(path, params, session);
    match format {
        OutputFormat::Json => print_check_json(path, &report),
        OutputFormat::Text => print_check_text(path, &report),
    }
    report.is_ok()
}

fn check_report(path: &str, params: Vec<String>, session: Session) -> checker::CheckReport {
    let failed = |error: DefError| checker::CheckReport {
        diagnostics: vec![Diagnostic::from_error(&error, Stage::Input, path)],
        ..Default::default()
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
    checker::check_with_session(&source, base_dir, path, params, session)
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

/// `def server` failures.
fn print_error(error: &DefError, stage: Stage, path: &str) {
    print_diagnostics(&[Diagnostic::from_error(error, stage, path)]);
}

fn print_check_text(path: &str, report: &checker::CheckReport) {
    print!("{}", report.output);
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
    print_json(&output);
}

fn print_json(value: &serde_json::Value) {
    println!("{}", serde_json::to_string_pretty(value).expect("JSON values always serialize"));
}
