# CLI Reference

```
Usage: def <command> [file] [options]

Commands:
  run    <file>    Execute a .def script
  check  <file>    Validate without hitting the network (dry-run)
  parse  <command> Turn a curl or wget command into a .def script
  server <file>    Start a local HTTP mock server from a .def file
  help   [topic]   Show language help topics
  lsp              Start the DefLang language server (speaks LSP over stdio)

Options:
  --param KEY=VALUE   Pass a named parameter to the script (repeatable)
  --update-snapshots  run: re-record snapshots instead of replaying or comparing
  --seed NUMBER       Make random() return the same values on every run
  --format FORMAT     check: text or json; run: text, json or junit (default: text)
  --sandbox           Deny everything the --allow-* options don't allow
  --allow-net[=HOST,...]    Allow connecting to these hosts (no value: any)
  --allow-read[=PATH,...]   Allow reading outside the script's folder
  --allow-write[=PATH,...]  Allow writing files
  --allow-env[=NAME,...]    Allow reading environment variables
  --port NUMBER       server: port to listen on (default: 8765)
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
def run workflow.def --format json
```

`--update-snapshots` re-records snapshots: `.snapshot()` and `.mock_with_snapshot()` call the API and overwrite their files, and `assert_snapshot()` saves the response instead of comparing. See [Snapshots](requests.md#updating-snapshots).

### Run results

`--format json` prints a single JSON object with the result of every assertion that ran, for AI agents and scripts:

```bash
def run workflow.def --format json
```

```json
{
  "file": "workflow.def",
  "ok": false,
  "duration_ms": 184,
  "passed": 1,
  "failed": 1,
  "assertions": [
    {
      "kind": "assert",
      "ok": true,
      "message": null,
      "file": "workflow.def",
      "line": 4,
      "column": 1,
      "source": "assert(res.ok())"
    },
    {
      "kind": "expect",
      "ok": false,
      "message": "expect(size < 100) failed: status=200, ok=true, duration=180ms",
      "file": "workflow.def",
      "line": 5,
      "column": 5,
      "source": "res.expect(size < 100)"
    }
  ],
  "errors": [
    {
      "code": "expectation-failed",
      "stage": "run",
      "message": "expect(size < 100) failed: status=200, ok=true, duration=180ms",
      "file": "workflow.def",
      "line": 5,
      "column": 5,
      "length": 6,
      "hint": null
    }
  ],
  "output": "user created\n",
  "seed": null
}
```

| Field | Meaning |
|---|---|
| `ok` | `true` when the script ran to the end (same as exit code `0`) |
| `passed`, `failed` | How many assertions passed and failed |
| `assertions` | Every assertion executed, in order; one inside a loop or function appears once per execution |
| `kind` | `assert`, `expect` or `assert_snapshot` |
| `message` | The failure, or `null` when it passed |
| `file`, `line`, `column` | Where the assertion is: in the script or in an imported module |
| `source` | The source line, trimmed |
| `errors` | What stopped the script, in the same shape as in [`check`](#json-output); empty when `ok` |
| `output` | What the script printed with `print()` and `inspect()` |
| `seed` | The seed behind the script's random values (see [`--seed`](#repeating-random-values)), or `null` when it used none |

`--format junit` prints the same results as JUnit XML, which GitLab, Jenkins and most CI services display natively. Each assertion is a test case; an error that is not a failed assertion (a request that could not be sent, say) is a test case of its own:

```bash
def run workflow.def --format junit > results.xml
```

With both formats, stdout holds only the report: the script's output goes inside it. A run still stops at the first error, since its statements have real side effects, so assertions after a failed one are not listed. The exit code is the same as in text mode: `0` when `ok`, `1` otherwise.

### Repeating random values

`--seed` makes `integer().random(min, max)` and `float().random(min, max)` return the same values on every run, in the script and in the modules it imports:

```bash
$ def run examples/brazilian_docs/cnpj.def --seed 42
CNPJ: 55.640.478/0001-78
$ def run examples/brazilian_docs/cnpj.def --seed 42
CNPJ: 55.640.478/0001-78
```

Without `--seed`, every run picks a new seed. When such a run fails after drawing random values, it says which seed it used, so the failure can be repeated (`--format json` always reports it, in `seed`; `junit`, as a property of the suite):

```
note: this run used random values; --seed 2874093671 repeats them
```

The seed is any integer from 0 up. `def check` accepts it too. It fixes the sequence of random values, not the rest of the script: `datetime` is still the current time and live responses still vary, and a script edited to draw more values, or in another order, gets different ones. The same seed may give different values in another version of DefLang.

### Limiting what a script may do

By default a script can do whatever you can: call any host, read and write any file, read environment variables. To run a script you have not read, such as one written by an AI assistant, say what it may touch:

```bash
def run generated.def --allow-net=api.example.com
def run generated.def --allow-net=api.example.com,localhost:3000 --allow-write=reports
def run generated.def --sandbox                    # nothing but its own folder, read-only
```

Any of these options turns the limits on, and **everything that is not allowed is then denied**: with only `--allow-net=api.example.com`, the script can't write files either.

| Option | Allows | When limits are on and it is absent |
|---|---|---|
| `--allow-net=HOST,...` | Connecting to these hosts | No network; mocks and `.mock_with_snapshot()` recordings still answer |
| `--allow-read=PATH,...` | Reading these files and folders | Only the script's folder and what is inside it (its templates, modules, snapshots) |
| `--allow-write=PATH,...` | Creating and writing these files, or files in these folders, snapshots included | No writing |
| `--allow-env=NAME,...` | `from_env_var` on these variables | Only variables that came from the script's own `.edef` files |
| `--sandbox` | Nothing: it only turns the limits on | |

An `--allow-*` option without a value (`--allow-net`) allows everything of its kind. Options can be repeated; values need the `=`.

- **Hosts**: `api.example.com` is that host on any port, `localhost:3000` that port only, `*.example.com` any subdomain (not `example.com` itself). Redirects are held to the same list.
- **Paths** are relative to the current directory, not to the script. Links and `..` are resolved first, so they don't lead out of an allowed folder.
- The limits also apply to imported modules.

A denied operation stops the script with the code `permission-denied` and the option that would allow it:

```
error[permission-denied]: connecting to 'other.com:443' is not allowed
 --> generated.def:8:1
  |
8 | def r as response(request(GET).path("https://other.com/x").do())
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  = hint: allow it with --allow-net=other.com
```

`def check` takes the same options and reports what would be denied without running anything for real, as far as the offline run gets.

These limits are enforced by the interpreter, not by the operating system. They don't limit time, memory, or how many requests a script sends, and an allowed host can receive anything the script can read. For code you actively distrust, add a container or another OS-level sandbox.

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
| `stage` | Which pass found it: `input`, `syntax`, `names` or `dry-run`; in `def run`, `input`, `syntax` or `run` |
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
| `permission-denied` | Something [`--sandbox` or the `--allow-*` options](#limiting-what-a-script-may-do) don't allow |
| `runtime-error` | Any other error found by the dry-run |

New codes may be added; existing codes keep their meaning. `def run` stops at the first error, since its statements have real side effects.

## parse

Turns a `curl` or `wget` command into a script. Put `def parse` in front of the command:

```bash
$ def parse curl https://api.example.com/users -H 'Authorization: Bearer abc' --json '{"name":"Ana"}'
wrote post-api-example-com-users.def
wrote post-api-example-com-users.jdef
run it with: def run post-api-example-com-users.def
note: the script contains credentials from the command; before sharing it, read them with from_env_var
```

```def syntax
def authorization as string("Bearer abc")

def res as response(
  request(POST)
    .path("https://api.example.com/users")
    .header("Authorization", authorization)
    .header("Content-Type", "application/json")
    .header("Accept", "application/json")
    .body_from("post-api-example-com-users.jdef")
    .mock_with_snapshot("post-api-example-com-users")
    .do()
)

print(res.body())
res.expect(ok)
```

The response is cached: the first `def run` calls the API and records the response under `snapshots/`, and later runs replay it without network, whatever the method. `def run FILE --update-snapshots` calls the API again; to always call it, remove the `.mock_with_snapshot(...)` line. See [Snapshots](requests.md#snapshots).

| Option | Effect |
|---|---|
| `-o FILE`, `--output FILE` | Name of the script (default: from the method and URL). The body file and the snapshot take the same name |
| `--force` | Replace existing files; without it, nothing is overwritten |

They go before the command: everything from `curl` on belongs to it. The command can also be one quoted string, or come from standard input with `-`, which suits a request copied from the browser ("Copy as cURL (bash)"):

```bash
def parse -o users 'curl https://api.example.com/users -H "Accept: application/json"'
xclip -o | def parse -o users -
```

Request bodies become files, since DefLang reads them from files: `.fdef` for forms, `.jdef` for JSON, `.xdef` for XML, `.tdef` for anything else. Methods, headers, data (`-d`, `--data-*`, `--json`, `@file`), `-G`, basic and bearer authentication, cookies, timeouts and retries are translated.

The script sends the request the command would send. Options about output and progress (`-s`, `-o`, `-v`, …) are dropped. An option with no equivalent in DefLang that could change the outcome (`-k`, `--proxy`, `--cert`, …) is left out with a note, and one the request can't do without (`-F`, `--digest`, …) is an error. Three differences remain:

- DefLang always follows redirects; `curl` only does with `-L`.
- The default `User-Agent` is DefLang's, unless the command sets one.
- Bodies must be text, and text with `{{` in a header or body can't be sent.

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

The server refuses to start if a mock has no `.reply()`, `.fail()` or `.from_snapshot()`, or if two mocks have the same method, URL and conditions (the second could never answer). See the [README](../README.md#mock-server) for a full example.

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
def help mock
```

Available topics: `array`, `assert`, `body`, `boolean`, `check`, `conditionals`, `const`, `datetime`, `delay`, `envvars`, `expect`, `file`, `float`, `form`, `function`, `headers`, `html`, `imported`, `inspect`, `integer`, `json`, `loops`, `match`, `mock`, `null`, `params`, `parse`, `query_string`, `range`, `reference`, `request`, `response`, `retry`, `run`, `server`, `snapshot`, `string`, `tuple`, `xml`, and `about`.

### The whole language on one page

```bash
def help reference
def help --all        # the same
```

Prints [docs/reference.md](reference.md): the grammar, every type, method, builtin, request and response call, template file, error code, and the things DefLang does differently from other languages (`else if`, `return`, `{ }` blocks, `def x = 1`, …), in about 22 KB of text. It is written for AI assistants: put it in the assistant's context and it can write DefLang without guessing. `def help all` and `def help llm` are aliases.

The reference is tested with the binary: every ```` ```def ```` example in it must pass `def check`, and every method, builtin function, `expect` field and error code the interpreter knows must appear in it, so it can't fall behind the language.
