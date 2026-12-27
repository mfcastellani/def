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
  --format text|json  Output format of `check` (default: text)
  --version           Print the version number
  --help              Show this help message
```

## run

Executes a `.def` script. HTTP calls are made against the network. It stops at the first error, which is shown the same way as by `check` (see [Every error at once](#every-error-at-once)):

```
error[assertion-failed]: assertion failed: POST /users should return 201, got 409
  --> workflow.def:12:3
   |
12 |   assert(res.status() == 201, "POST /users should return 201, got {{res.status()}}")
   |   ^^^^^^
```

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
  print(undefined_var)   // error[undefined-identifier]: undefined identifier 'undefined_var'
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
```

### Every error at once

`check` does not stop at the first problem. It reports all of them, in line order, so a broken script is fixed in one pass instead of one error per run:

```
$ def check broken.def
error[undefined-identifier]: undefined identifier 'nmae'
 --> broken.def:3:17
  |
3 | print("Hello, {{nmae}}")
  |                 ^^^^
  = hint: did you mean 'name'?

error[undefined-method]: undefined integer method 'upper'
 --> broken.def:5:5
  |
5 | age.upper()
  |     ^^^^^

error[expectation-failed]: expect(status == 200) failed: status=404, ok=false, duration=0ms
 --> broken.def:8:5
  |
8 | res.expect(status == 200)
  |     ^^^^^^

broken.def: 3 errors
```

Each error shows:

- `error[code]` and the message. The code is stable; see the [list of codes](#json-output).
- `-->` and the position as `file:line:column`, which editors and terminals turn into a link.
- The source line, with `^` under the exact text the error is about: the unknown name, the method, the unexpected character. When an error is not about one name (a division by zero, say), it underlines the statement.
- `= hint:` when the likely fix is known: a close name for a typo, or DefLang's spelling of something from another language (`{ }` blocks, `&&`, `||`, `!`, `;`, `nil`).

Positions are precise inside strings too: a name inside a `{{...}}` placeholder is underlined where it is. An error inside a block, a loop or a function points at the statement inside it that failed, and an error inside an imported module names that module's file and line. Colors are used when stderr is a terminal; set `NO_COLOR` to turn them off.

How far it gets depends on the kind of problem:

- **Syntax errors** are reported for every statement that does not parse; `check` then skips to the next statement. Nothing runs while there are syntax errors, since the program is incomplete. An unclosed `(` or `[` swallows the rest of the file, so it is one error, not many.
- **Name errors** (undefined variables and functions) are reported everywhere, one per statement.
- **Dry-run errors** (failing assertions, unknown methods, type errors, …) are reported once per top-level statement. What a failed statement would have defined or changed becomes *unknown*, exactly like a value from a live response, so the statements that depend on it are skipped rather than reported as failures of their own.

The exit code is `1` when there is at least one error, `0` otherwise.

[`examples/check_errors/broken.def`](../examples/check_errors/broken.def) is an intentionally invalid script that shows each kind of report; its expected output is checked by `examples/run_all.sh`.

### JSON output

`--format json` prints a single JSON object on stdout, for editors, CI scripts and AI agents that fix their own scripts:

```bash
def check broken.def --format json
```

```json
{
  "file": "broken.def",
  "ok": false,
  "skipped": 2,
  "errors": [
    {
      "code": "undefined-identifier",
      "stage": "names",
      "message": "undefined identifier 'nmae'",
      "file": "broken.def",
      "line": 3,
      "column": 17,
      "length": 4,
      "hint": "did you mean 'name'?"
    }
  ]
}
```

| Field | Meaning |
|---|---|
| `ok` | `true` when there are no errors (same as exit code `0`) |
| `errors` | Every problem found, in line order; empty when `ok` |
| `skipped` | Statements not verified because they read a live response, or a value an earlier error left unknown |
| `code` | Stable identifier: match on it, not on the message, which may be reworded |
| `stage` | Which pass found it: `input`, `syntax`, `names` or `dry-run` |
| `message` | The error, without its location or hint |
| `file` | The file the error is in: the checked file or an imported module |
| `line` | 1-based line number, or `null` when the error is not tied to a place in the file |
| `column` | 1-based column where the problem starts, counted in characters (a tab is one), or `null` |
| `length` | How many characters the problem spans on that line (at least 1), or `null` |
| `hint` | The likely fix, or `null` |

Error codes:

| Code | Raised for |
|---|---|
| `unreadable-file` | The file to check could not be read |
| `invalid-param` | A `--param` not in `KEY=VALUE` form |
| `unexpected-character` | A character DefLang does not use, such as `{` or `&` |
| `unterminated-string` | A string literal with no closing quote |
| `invalid-interpolation` | A malformed `{{...}}` placeholder |
| `syntax-error` | Any other statement that does not parse |
| `undefined-identifier` | A name that is not defined in scope |
| `undefined-variable` | An assignment to a variable that was never declared |
| `undefined-function` | A call to a function that is not defined |
| `undefined-import` | Use of an import name that was never declared |
| `undefined-method` | A method that does not exist on the value's type |
| `type-error` | Wrong argument types or counts, or a value of the wrong type |
| `const-assignment` | An assignment to a `const` variable |
| `missing-param` | A required `from_cmd_param` that was not passed |
| `assertion-failed` | An `assert(...)` that failed |
| `expectation-failed` | A `response.expect(...)` that failed |
| `request-error` | A request that could not be built or sent |
| `runtime-error` | Any other error found by the dry-run |

New codes may be added; existing codes keep their meaning. `def run` keeps its one-line error format and still stops at the first error, since its statements have real side effects.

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

It provides live diagnostics only (no hover, completion, or go-to-definition yet): as a `.def` document is opened or edited, the server re-runs the same dry-run check as `def check` against the in-memory buffer and publishes every error it reports, underlining the exact text each one is about, with its code and hint. An error inside an imported module is shown on the first line, with the module's file and position in the message. Two things to know if a script behaves differently in the editor than from the CLI:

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

Available topics: `array`, `assert`, `body`, `check`, `conditionals`, `datetime`, `delay`, `envvars`, `expect`, `float`, `function`, `headers`, `imported`, `inspect`, `integer`, `json`, `loops`, `match`, `mock`, `params`, `query_string`, `reference`, `request`, `response`, `retry`, `string`, `tuple`.

### The whole language on one page

```bash
def help reference
def help --all        # the same
```

Prints [docs/reference.md](reference.md): the grammar, every type, method, builtin, request and response call, template file, error code, and the things DefLang does differently from other languages (`else if`, `return`, `{ }` blocks, `def x = 1`, …), in about 22 KB of text. It is written for AI assistants: put it in the assistant's context and it can write DefLang without guessing. `def help all` and `def help llm` are aliases.

The reference is tested with the binary: every ```` ```def ```` example in it must pass `def check`, and every method, builtin function, `expect` field and error code the interpreter knows must appear in it, so it can't fall behind the language.
