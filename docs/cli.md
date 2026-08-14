# CLI Reference

```
Usage: def <command> [file] [--param KEY=VALUE]...

Commands:
  run    <file>   Execute a .def script
  check  <file>   Validate without executing HTTP calls (dry-run)
  fmt    <file>   Format a .def script (not yet implemented)
  server <file>   Start a local HTTP mock server from a .def file
  help   [topic]  Show language help topics
  lsp             Start the DefLang language server (speaks LSP over stdio)

Options:
  --param KEY=VALUE   Pass a named parameter to the script (repeatable)
  --version           Print the version number
  --help              Show this help message
```

## run

Executes a `.def` script. HTTP calls are made against the network. Prints errors with the line number and file name:

```bash
def run workflow.def
def run workflow.def --param env=staging --param timeout=3000
```

## check

Runs the script in dry-run mode: the full interpreter executes, but HTTP calls return a stub `200` response instead of hitting the network. `print()` and `delay()` are suppressed. `file(WRITE)`/`file(APPEND)` are stubbed the same way — no file is created or written on disk. Imports are loaded and validated recursively.

Catches syntax errors, undefined variables, unknown methods, wrong argument counts, and type errors — everything except assertions on HTTP response values or filesystem errors from `file(WRITE)`/`file(APPEND)` (a bad path or missing permissions there will only surface at `def run`, not `def check`).

```bash
def check workflow.def
# workflow.def: syntax ok

def check broken.def
# runtime error: unknown request method 'retry' at line 5 in 'broken.def'
```

All errors include the line number and file name:

```
parser error: expected ')' after variable initializer at line 5 in 'workflow.def'
runtime error: undefined identifier 'base_url' at line 12 in 'helpers.def'
```

## lsp

Starts the DefLang language server, speaking the Language Server Protocol over stdio. This isn't meant to be run directly from a terminal — it's spawned by an editor extension (see `vscode-extension/` in this repo) and blocks reading/writing LSP-framed JSON-RPC messages until the client sends `shutdown`/`exit`.

```bash
def lsp
```

It provides live diagnostics only (no hover, completion, or go-to-definition yet): as a `.def` document is opened or edited, the server re-runs the same dry-run check as `def check` against the in-memory buffer and publishes the result as-is. Two things to know if a script behaves differently in the editor than from the CLI:

- There's no equivalent of `--param KEY=VALUE` — checks always run with no parameters, so a script relying on `from_cmd_param` may show a diagnostic in the editor that `def check --param ...` wouldn't.
- A check that runs for more than a few seconds (e.g. a runaway loop) is abandoned and reported as a warning rather than left to hang the editor; it's superseded automatically by the next edit or completed check.

## help

Shows the built-in language reference. Run without a topic to list all available topics:

```bash
def help
def help request
def help loops
def help mocks
```

Available topics: `array`, `assert`, `body`, `check`, `conditionals`, `datetime`, `delay`, `envvars`, `expect`, `float`, `function`, `headers`, `imported`, `inspect`, `integer`, `json`, `loops`, `match`, `mock`, `params`, `query_string`, `request`, `response`, `retry`, `string`, `tuple`.
