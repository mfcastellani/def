# Changelog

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
