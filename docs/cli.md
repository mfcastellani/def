# CLI Reference

```
Usage: def <command> [file] [--param KEY=VALUE]...

Commands:
  run    <file>   Execute a .def script
  check  <file>   Validate without hitting the network (dry-run)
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
def run workflow.def --update-snapshots
```

`--update-snapshots` re-records snapshots: `.snapshot()` and `.mock_with_snapshot()` call the API and overwrite their files, and `assert_snapshot()` saves the response instead of comparing. See [Snapshots](requests.md#updating-snapshots).

## check

Runs the script in dry-run mode: the full interpreter executes, but no request reaches the network. `print()` output and `delay()` pauses are suppressed, but their arguments are still evaluated and checked. `file(WRITE)`/`file(APPEND)` are stubbed — no file is created or written on disk. Imports are loaded and validated recursively.

Before running anything, `check` resolves names across the **whole** script and its imports — every `if`/`else` branch, every loop body, every function, even the ones the dry-run never executes. An undefined variable, an assignment to an undeclared variable, or a call to an undefined function anywhere is reported:

```def
if false (
  print(undefined_var)   // runtime error: undefined identifier 'undefined_var' at line 2
)
```

This pass is lenient about order (a name declared anywhere in a scope counts as defined there); using a variable before its `def` on a path that runs is still caught by the dry-run below.

Each `.do()` is resolved offline, in this order:

1. **Mock** — a mock passed with `.with_mocks(...)` that matches the method and URL answers the request exactly as in `def run` (without its `.delay()`). Assertions on that response are fully checked.
2. **Saved snapshot** — when the request uses `.snapshot()` or `.mock_with_snapshot()` and a snapshot already exists under `snapshots/`, it is replayed. Nothing is written.
3. **Live request** — otherwise the response is unknown. Statements that read data from it (`res.status()`, `res.json(...)`, `res.expect(...)`, `res.assert_snapshot()`, …) are **skipped**, not reported as failures. Variables that would get their value from a skipped statement — a `def`, an assignment, a `push(...)`, or any variable changed inside a skipped `if`/`for`/`while` — become *unknown*: they stay declared, statements that read them are skipped as well, and a later plain assignment (`x = 5`) makes them known again. Everything else is still checked normally. `check` prints how many statements it skipped:

```
workflow.def: syntax ok
note: 3 statements not verified — they read live HTTP responses (add a mock or a saved snapshot to check them offline)
```

Before resolving a request, `check` runs the same validation as `def run`: the path must be set, template files must exist, and every `{{placeholder}}` must have a `with_var(...)`.

Catches syntax errors, undefined variables and functions (on every path), unknown methods, wrong argument counts, type errors, and failing assertions on mocked or snapshot responses. It does not catch assertions on live HTTP responses (skipped, see above), network errors, or filesystem errors from `file(WRITE)`/`file(APPEND)` (a bad path or missing permissions there will only surface at `def run`).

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

## server

Starts a local HTTP server from the mocks declared at the top level of a `.def` file. Each mock becomes an endpoint; every request is logged. Default port: `8765`.

```bash
def server mocks.def
def server mocks.def --port 3000
```

Requests are matched with the same rules as in scripts: route parameters (`/users/:id`), conditions on query, headers and body (`.when_query`, `.when_header`, `.when_body`, `.when_json`), the most specific mock wins, and response sequences (`.then_reply`) advance with each request. See [Mocks](mocks.md#routes).

```
Def mock server running at http://localhost:8765
Loaded mocks:
  GET  /flaky -> 500, then 200
  GET  /users -> 200
  GET  /users [query page=2] -> 200
  GET  /users/:id -> 200
  POST /users [json $.name = "Ana"] -> 201
```

An unknown route returns `404` with the list of available mocks in the body. Requests are handled one at a time, in arrival order.

The server refuses to start if a mock has no `.reply()`/`.fail()`, or if two mocks have the same method, URL and conditions (the second could never answer). See the [README](../README.md#mock-server) for a full example.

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
