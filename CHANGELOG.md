# Changelog

## 0.22.0

### Added — scripts from curl and wget commands

- **`def parse curl ...`** (or `wget`) writes the equivalent script, plus a file for the request body, with the response cached as a snapshot: the first run calls the API, later runs replay it. The command can also be a quoted string or come from stdin (`def parse -`). Options with no equivalent are reported, never silently dropped. See [CLI reference](docs/cli.md#parse).

### Added — permissions, to run scripts you have not read

- **`--allow-net=HOST`, `--allow-read=PATH`, `--allow-write=PATH`, `--allow-env=NAME` and `--sandbox`** (`def run` and `def check`) limit what a script may touch. Once any is given, everything else is denied with the new error code `permission-denied` and a hint naming the option that allows it; the script's own folder stays readable. Redirects and imported modules are held to the same limits. Without these options nothing changes. See [CLI reference](docs/cli.md#limiting-what-a-script-may-do).

### Added — machine-readable run results

- **`def run --format json`** prints one JSON object: every assertion that ran (`assert`, `expect`, `assert_snapshot`) with its position, source line and outcome, the error that stopped the script in the same shape as `def check --format json`, and what the script printed. **`--format junit`** prints the same as JUnit XML. See [CLI reference](docs/cli.md#run-results).

### Added — reproducible random values

- **`--seed NUMBER`** (`def run` and `def check`) makes `random()` return the same values on every run, imported modules included. Without it, a run that fails after drawing random values says which seed repeats them. See [CLI reference](docs/cli.md#repeating-random-values).

### Changed

- **A mock with `.body_from(...)` needs a `.reply(status)` or `.fail(status)`**: without one it answered with status `0`; now it is an error, in `def run`, `def check` and `def server`. If a script stops with `has no reply configured`, add `.reply(200)` to the mock.

### Fixed

- **Variables in form files**: with `.form_from("f.fdef").with_var(x)`, `{{x}}` was sent as literal text; it only worked with `.with_var` first. The order no longer matters, and a placeholder left without a variable is an error, as in the other template files.
- **Help and docs reviewed against the implementation**: error messages are shown in their current form, examples in `def help` run, the lists of topics, aliases and options are complete, and there is a `def help boolean`.
- **Documentation of `.tdef` files**: they are sent exactly as written. The docs said `//` and `#` lines were removed, but they are sent like any other.
- **`inspect()` no longer breaks `def check --format json`**: its output was printed before the JSON object.
- **A failed `expect` in a chain is underlined itself**: `res.expect(ok).expect(status == 201)` pointed at the first `expect` whichever one failed.

## 0.21.0

### Added — the language on one page, for AI assistants

- **`def help reference`** (also `def help --all`) prints [docs/reference.md](docs/reference.md): the grammar, every type, method, builtin, request/response call, template file and error code, with what DefLang spells differently from other languages, in one page meant for an AI assistant's context. Tests keep it in step with the interpreter: every `def` example in it must pass `def check`, and every method, builtin, `expect` field and error code must be documented in it.
- **`llms.txt`** at the repository root, pointing assistants to the reference.
- **More hints for other languages' habits**: `'single quotes'` (strings use double quotes), `# comments` (use `//`), `def x = 1` (declare with a type: `def x as integer(1)`), `else if` (nest an `if` in the `else`), and `return` (a function returns its last expression).

### Fixed

- **Function calls with variables in `if`, `for` and `while` headers**: `if is_valid(x) ( ... )`, `for i in range(a..b) ( ... )` and `while f(x) do ( ... )` were syntax errors, because `(x)` was read as the block. Blocks right after a name can now also start with a literal (`if ready ( "yes" ) else ( "no" )`) or follow a module variable (`if api.debug ( ... )`).

## 0.20.0

### Added — errors that point at the exact place, with a code and a fix

- **Every error shows where it is.** `def check`, `def run` and `def server` print each error with its position as `file:line:column`, the source line, and `^` under the exact text it is about: the unknown name, the method, the unexpected character. Colors are used on a terminal (`NO_COLOR` turns them off).

  ```
  error[undefined-identifier]: undefined identifier 'nmae'
   --> broken.def:3:17
    |
  3 | print("Hello, {{nmae}}")
    |                 ^^^^
    = hint: did you mean 'name'?
  ```

- **Precise everywhere.** Positions are exact inside `{{...}}` placeholders (escaped quotes and multiline strings included). An error inside a block, loop or function points at the statement inside it that failed, not at the `if`/`for`/call around it. An error inside an imported module names that module's file and line.
- **Every error at once.** `def check` no longer stops at the first problem: it reports every syntax error (skipping to the next statement after each), every undefined name, and the errors of every top-level statement in the dry-run. A statement that fails leaves what it defines *unknown*, so statements that depend on it are skipped instead of reported as failures of their own.
- **`def check --format json`** prints one JSON object (`ok`, `errors`, `skipped`), each error with a stable `code` (`undefined-identifier`, `assertion-failed`, `syntax-error`, …), `stage`, `message`, `file`, `line`, `column`, `length` and `hint`. Meant for editors, CI and AI agents. See [CLI Reference](docs/cli.md#json-output).
- **Hints.** A typo in a variable or function name suggests the closest defined name (`did you mean 'name'?`). Characters from other languages explain DefLang's spelling: `{ }` blocks use parentheses, `&&`/`||`/`!` are `and`/`or`/`not`, no `;` needed.
- **Language server**: shows every error of the document instead of only the first, underlining the exact text, with its code and hint.

### Changed

- Error output of `def check`, `def run` and `def server` uses the format above instead of one line per error. `def run` still stops at the first error.
- In one-line error messages (as used by the language server for imported files, and in logs), the position always comes at the end, before the hint: `expected type, found '(' at line 2` (it was `expected type at line 2, found '('`).
- `!` on its own, `&`, `|`, `{`, `}` and `;` are reported with a hint (they were plain "unexpected character" errors).

### Fixed

- Line numbers after a string literal that spans lines (`"a\nb"` written with a real line break) were one too low.
- Errors inside `if`/`else` blocks and loops reported the line of the `if`/`for`, not of the failing statement.

## 0.11.0

### Breaking — snapshot names

- **Snapshot files no longer have a timestamp in their name.** Names are now stable and include the query string: `GET https://api.example.com/users?page=2` is recorded as `snapshots/get-api-example-com-users-page-2.*` (it used to be `get-api-example-com-users-1780446191.*`, shared by every page). Snapshots in the old format are not found anymore. To migrate a project, either rename the files, removing the trailing `-<timestamp>` (and adding `-<name>-<value>` for each query parameter, sorted by name), or delete them and re-record with `def run --update-snapshots`.
- **XML and HTML bodies get their own files**: `.xdef` and `.html`, instead of `.tdef`.

### Added — snapshots

- **`def run --update-snapshots`** re-records snapshots. `.snapshot()` and `.mock_with_snapshot()` overwrite their files, and `assert_snapshot()` saves the response instead of comparing.
- **Explicit names**: `.snapshot("create-ana")` / `.mock_with_snapshot("create-ana")`, for requests that differ only by body or headers. `assert_snapshot()` uses the same name.
- **Ignored paths**: `res.assert_snapshot("$.updated_at", "$.items[*].id")` skips fields whose shape may change. `[*]` matches every array element and `*` any field name; XML bodies take XML paths (`/user/updated`, `/user/@version`).
- **XML structure comparison**: `assert_snapshot()` checks element names, nesting and attribute names of XML bodies, the way it checks JSON.
- **Every array element is compared**, not only the first one. Elements beyond the recorded ones are compared with the last recorded element.
- A failing `assert_snapshot()` lists every difference and names the snapshot it compared against. A body that changed type (JSON → XML, …) is reported as such.

### Added — mocks: routes, conditions, sequences

- **Route parameters**: `mock(GET, "/users/:id")` answers `/users/1`, `/users/42`, …
- **Conditions**: `.when_query("page", "2")`, `.when_header("Authorization", "Bearer x")`, `.when_body("text")` and `.when_json("$.user.name", "Ana")`. A query string in the mock URL (`/users?page=2`) works like `.when_query`. Several mocks can now share a route.
- **The most specific mock answers**: more conditions first, then fewer route parameters, then a mock with a host over a bare path, then the first declared.
- **Response sequences**: `.reply(500).then_reply(200, "ok")` answers 500 the first time and 200 from then on (`.then_fail` is an alias). The state is per mock, also under `def check` and `def server`.
- **`def server`**: lists conditions and sequences at startup, answers unknown routes with a `404` that lists the available mocks, and only rejects mocks that have the same method, URL *and* conditions.

### Changed — mock matching

- Scripts and `def server` now share one set of matching rules. In scripts, a mock used to match only the exact URL string. It now matches by path, so `mock(GET, "/users")` also answers `https://api.example.com/users`, and a request with a query string (`/users?page=1`) is answered by a mock without conditions on the query. A mock written as a full URL still only answers its own host. Unmatched requests still go to the network.

### Added — strings

- **String methods**: `len()`, `is_empty()`, `upper()`, `lower()`, `trim()`, `trim_start()`, `trim_end()`, `contains()`, `starts_with()`, `ends_with()`, `index_of()`, `replace()`, `split()`, `substring()`, `repeat()`, `to_integer()`, `to_float()`. Lengths and positions count characters, not bytes (`"São Paulo".len()` is `9`).
- **`s[n]`** returns the character at position `n`.
- **`+` and `+=` join strings.** Mixing a string and a number with `+` is an error that suggests `to_string()` or interpolation.
- **`<`, `>`, `<=`, `>=` compare strings** lexicographically.
- **`array.join(separator)`**, the counterpart of `split`.

### Added — mocks

- **`mock(...).from_snapshot()`** answers with a response recorded by `.snapshot()`: status, headers and body. Without an argument it uses the snapshot recorded for the mock's own method and URL. With a path it uses that specific snapshot (`.from_snapshot("snapshots/get-api-example-com-users-1")`, extension optional). It works in `def run`, `def check` and `def server`; a missing snapshot is an error on the line that declares the mock. Transport headers (`content-length`, `transfer-encoding`, …) are not replayed, and later `.reply()`/`.header()` calls override the recording. Before, the method was undocumented and broken: mocks answered with status `0`, and `def server` answered `501`.

### Fixed

- **Snapshot lookup matched by prefix**, so the snapshot of `GET /users/1` was also found for `GET /users`. `.mock_with_snapshot()` replayed the wrong response, and `.snapshot()` skipped recording `/users`. With stable names, snapshots are now matched exactly.
- `def server` sent two `Server` headers when a mock defined its own. It now adds `Server: DefLang Mock Server` only when the mock has none.
- `examples/snapshot/` had an incomplete snapshot (no status file; the body was a request, not a response), so `mock-with-snapshot.def` always went to the network. The snapshot was re-recorded (with the client IP replaced by a documentation address) and the example now runs offline. The comment in `basic-snapshot.def` wrongly said that `.snapshot()` compares responses; only `assert_snapshot()` does.
- Using `{{...}}` where a plain string literal is required (`imported(...)` and `envvars(...)` paths, `match` patterns, the HTTP method in `request(...)`/`mock(...)`) now reports an error that says interpolation is not allowed there, instead of a generic "found interpolated string". The docs list these exceptions.
- **`file.eof()` now looks ahead.** It is `true` as soon as nothing is left to read, so the documented `while not f.eof() do ( f.read_line() )` loop no longer returns an extra empty line at the end.
- A missing file in `mock.body_from(...)` / `mock.headers_from(...)` was reported as `request.body_from` / `request.headers_from`; the error now names the mock method.
- Docs and help: `def help file` (new topic for text files), the 7 `xml*` methods in `def help response`, `.type(XML)` and `.xdef` in `def help request`. The docs now say that `mock.body_from(...)` accepts any text file and doesn't set `Content-Type`.
- The VS Code extension's `samples/demo.def` referenced a file that doesn't exist and showed an error as soon as it was opened. It is fixed, and `examples/run_all.sh` now checks the extension samples too.
- Comparing two very large integers with `<`/`>` could give a wrong result, because they were compared as floats; integers are now compared exactly.

## 0.10.0

### Changed — `def check`

- **Mocks and snapshots answer requests offline.** A request matched by a mock gets the mock's response (its `.delay()` is skipped). A request using `.snapshot()` or `.mock_with_snapshot()` gets the saved snapshot when one exists. Assertions on these responses are fully checked. Before this change every request got an empty stub `200`, so scripts that were correct failed `check`.
- **Live responses are "unknown", not fake.** When a request would hit the network, the statements that read its data are skipped, and the variables they would set become unknown, so later statements that read those variables are skipped too. Nothing is reported as a failure. `check` prints how many statements it skipped.
- **Every path is checked.** Undefined variables, assignments to undeclared variables, and calls to undefined functions are now reported in `if`/`else` branches that don't run, empty loops, uncalled functions, `{{...}}` placeholders, and imported modules.
- `print(...)` and `delay(...)` arguments are evaluated under `check`; only the output and the pause are suppressed.

### Changed — language

- **`{{expression}}` interpolation works in every string literal**, not only in `print`: variable initializers, `.path(...)`, headers, mock bodies, multiline strings. A syntax error in a placeholder is reported at parse time. Write `\{{` for a literal `{{`. An unclosed `{{` is now a lexer error.
- **`integer` and `float` compare by value**: `1 == 1.0` and `6 / 3 == 2` are `true`. This also applies inside arrays and tuples and to `match` patterns.
- **Integer overflow is a runtime error.** Before, it panicked in debug builds and wrapped silently in release builds.
- **Division or modulo by zero is a runtime error** for integers and floats. Before, the result was `inf`/`NaN`, or a panic for integer `%`.
- `/` still always produces a `float`, which is now documented. The new `float.to_integer()` truncates toward zero.
- **`.header(...)` and `.query_string(...)` accept the same two forms everywhere**: `.header("Name", value)` or `.header(tuple("Name", value))`, on requests and on mocks (`.query_string` exists only on requests). The value may now be a `string`, `integer`, `float` or `boolean`, converted to text like `with_var` does; before, only strings were accepted.
- **`assert(condition, "message")`.** An optional second argument adds your message to the failure: `assertion failed: <message>`. It supports `{{...}}` interpolation and is only evaluated when the assertion fails (`def check` always evaluates it). `assert(condition)` works exactly as before. In the examples, `print` lines that only showed a value checked by a nearby `assert` were folded into that assert's message.
- **New `null` literal.** It is the no-value literal (internally this was `nil`, which couldn't be written in scripts). A JSON `null` read with `res.json(...)` is `null`, so `res.json("$.deleted_at") == null` and `match ... ( null => ... )` work. `null` is only equal to `null`, and it prints as `null` (it used to print as `nil`). Typed variables still can't hold `null`; the error now says so. `null` is a reserved word; `nil` is not, and using it reports an error suggesting `null`.
- `range(start..end)` with `start > end` is now an error, as the docs already said. `range` is limited to 10,000,000 elements.
- Floats always print with a decimal part: `10.0` instead of `10`. This also applies to `float.to_string()`.

### Fixed

- `print` and error messages no longer show internal Rust names. Arrays print as `[1, "x", true]`, type errors read `expected value of type integer, got string "x"`, and parser errors read `found identifier 'map'`.
- `examples/html/example_com.def` replays its recorded snapshot. example.com changed its markup and broke the example.
- `examples/run_all.sh` discovers examples automatically: 8 examples were never run before. It also runs `def check` on every example, and `--skip-http` still checks all of them offline.

### VS Code extension 0.1.1

- Highlights the new `\{` escape in string literals and the `null` literal.
- Its diagnostics come from `def lsp`, so they follow the new `def check` behavior once `def` 0.10.0 is installed.

### Removed

- The `def fmt` placeholder command. It was listed in the help but not implemented; a formatter is planned for a future release.
