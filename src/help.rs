use std::process;

const VERSION: &str = env!("CARGO_PKG_VERSION");

// Prints `s` as data — braces in `s` are never interpreted as format tokens.
fn text(s: &str) {
    println!("{s}");
}

fn section(title: &str) {
    println!();
    text(title);
    println!();
}

// ── public API ────────────────────────────────────────────────────────────────

pub fn print_help() {
    println!("DefLang {VERSION} — a scripting language for HTTP workflows");
    println!();
    text("Usage: def <command> [file]");
    println!();
    text("Commands:");
    text("  run    <file>  Execute a .def script");
    text("  check  <file>  Validate without hitting the network (dry-run)");
    text("  parse  <cmd>   Turn a curl or wget command into a .def script");
    text("  server <file>  Start a local HTTP mock server from a .def file");
    text("  lsp            Start the language server (used by editor extensions)");
    text("  help   [topic] Show language help topics");
    println!();
    text("Options:");
    text("  --param KEY=VALUE   run, check: pass a parameter to the script (repeatable)");
    text("  --format FORMAT     check: text or json; run: text, json or junit");
    text("  --seed NUMBER       run, check: random() returns the same values on every run");
    text("  --update-snapshots  run: re-record snapshots");
    text("  --allow-net, --allow-read, --allow-write, --allow-env, --sandbox");
    text("                      run, check: limit what a script may touch ('def help run')");
    text("  --port NUMBER       server: port to listen on (default 8765)");
    text("  --version           Print the version number");
    text("  --help              Show this help message");
    println!();
    text("Topics:");
    text("  reference      The whole language on one page, for AI assistants and quick lookup");
    text("  array          Ordered collection of values with indexed access and iteration");
    text("  boolean        true and false, comparisons, and the and/or/not operators");
    text("  const          Immutable variable bindings — prevent reassignment after definition");
    text("  range          Generate an array of consecutive integers with range(start..end)");
    text("  run            Run a script; JSON and JUnit results for CI and AI agents");
    text("  parse          Turn a curl or wget command into a script");
    text("  assert         Abort execution when a boolean expression is false");
    text("  body           Request bodies from .jdef (JSON) and .tdef (text) template files");
    text("  check          Validate a script offline: every path, mocks, snapshots (dry-run)");
    text("  conditionals   if/else control flow with block scope");
    text("  loops          for and while do loops with break() and next()");
    text("  datetime       Current date and time with formatting and individual part access");
    text("  delay          Pause execution for a given number of milliseconds");
    text("  envvars        Load environment variable defaults from .edef files");
    text("  expect         Assert response conditions with readable error messages");
    text("  file           Read, write, and append text files");
    text("  inspect        Print request and response details for debugging");
    text("  params         Pass runtime parameters to scripts via --param KEY=VALUE");
    text("  float          Floating-point numbers and arithmetic operators");
    text("  function       Define and call named user functions");
    text("  headers        Request headers inline or from .hdef template files");
    text("  imported       Load another .def file as a reusable module");
    text("  integer        Integer numbers and arithmetic operators");
    text("  match          Pattern matching against literal values");
    text("  mock           Intercept HTTP requests with pre-configured responses");
    text("  null           The no-value literal; JSON null, comparisons, match");
    text("  query_string   URL query parameters inline or from .qdef template files");
    text("  request        Build and execute HTTP requests with a fluent API");
    text("  form           Submit HTML forms with .form_from() and .fdef files");
    text("  html           Query HTML responses with CSS selectors and regex");
    text("  json           JSON path assertions on response bodies");
    text("  xml            XML path assertions, namespaces, and .xdef request bodies");
    text("  response       Inspect HTTP response status, headers, and body");
    text("  retry          Retry, backoff strategies, and per-attempt timeout");
    text("  server         Start a local HTTP mock server from a .def file");
    text("  snapshot       Save response snapshot to disk; validate structure with assert_snapshot()");
    text("  string         Text values, multiline strings, and string operations");
    text("  tuple          Key/value pairs used for headers and query parameters");
    println!();
    text("Aliases:");
    text("  all, llm                     → reference");
    text("  while, for                   → loops");
    text("  hdef                         → headers");
    text("  qdef                         → query_string");
    text("  jdef, tdef, text             → body");
    text("  fdef                         → form");
    text("  json_assertions, jsonpath    → json");
    text("  xdef, xml_ns, namespaces     → xml");
    text("  files, text_files            → file");
    text("  from_cmd_param, cmdparam     → params");
    text("  curl, wget                   → parse");
    text("  nil                          → null");
    println!();
    text("Run 'def help <topic>' for details and examples.");
    text("Run 'def help about' for information about DefLang.");
}

pub fn print_topic(topic: &str) {
    match topic {
        "about" => print_about(),
        "reference" | "all" | "llm" => print!("{}", crate::reference::TEXT),
        "run" => print_run(),
        "parse" | "curl" | "wget" => print_parse(),
        "array" => print_array(),
        "boolean" => print_boolean(),
        "const" => print_const(),
        "range" => print_range(),
        "assert" => print_assert(),
        "body" | "jdef" | "tdef" | "text" => print_body(),
        "check" => print_check(),
        "conditionals" => print_conditionals(),
        "loops" | "while" | "for" => print_loops(),
        "datetime" => print_datetime(),
        "delay" => print_delay(),
        "envvars" => print_envvars(),
        "expect" => print_expect(),
        "file" | "files" | "text_files" => print_file(),
        "inspect" => print_inspect(),
        "json" | "json_assertions" | "jsonpath" => print_json(),
        "xml" | "xdef" | "xml_ns" | "namespaces" => print_xml(),
        "float" => print_float(),
        "params" | "from_cmd_param" | "cmdparam" => print_params(),
        "function" => print_function(),
        "headers" | "hdef" => print_headers(),
        "form" | "fdef" => print_form(),
        "html" => print_html(),
        "imported" => print_imported(),
        "integer" => print_integer(),
        "match" => print_match(),
        "mock" => print_mock(),
        "null" | "nil" => print_null(),
        "query_string" | "qdef" => print_query_string(),
        "request" => print_request(),
        "response" => print_response(),
        "retry" => print_retry(),
        "server" => print_server(),
        "snapshot" => print_snapshot(),
        "string" => print_string(),
        "tuple" => print_tuple(),
        other => {
            eprintln!("unknown help topic '{other}'");
            eprintln!("Run 'def help' for a list of all topics.");
            process::exit(1);
        }
    }
}

// ── about ─────────────────────────────────────────────────────────────────────

fn print_about() {
    text("DEFLANG");
    section("DESCRIPTION");
    text("  DefLang is a scripting language for HTTP workflows. It provides a typed,");
    text("  readable syntax for building requests, validating responses, and chaining");
    text("  multiple API calls — designed as a programmable alternative to tools like");
    text("  Postman or curl scripts.");
    println!();
    text("  The def keyword declares variables and functions. The language is typed,");
    text("  sequential, and designed to read like a test script. Each .def file is");
    text("  an executable workflow that runs top to bottom.");
    section("LANGUAGE PIPELINE");
    text("  Lexer → Parser → AST → Interpreter");
    text("  Written in Rust.");
    section("TYPES");
    text("  integer    64-bit signed integer");
    text("  float      64-bit floating-point number");
    text("  string     UTF-8 text");
    text("  boolean    true or false");
    text("  array      Ordered collection of values");
    text("  tuple      Key/value pair");
    text("  datetime   Current system date and time");
    text("  request    HTTP request builder");
    text("  response   HTTP response with status, headers, and body");
    text("  mock       Pre-configured answer to matching requests");
    text("  file       Text file, opened to read, write or append");
    section("FEATURES");
    text("  · User-defined functions with typed parameters");
    text("  · Module system via imported()");
    text("  · if/else, for, while, match control flow with block scope");
    text("  · Full HTTP client: GET, POST, PUT, PATCH, DELETE");
    text("  · Mocks, a local mock server, and recorded response snapshots");
    text("  · Template files for headers (.hdef), query strings (.qdef), forms (.fdef),");
    text("    and JSON (.jdef), XML (.xdef) and text (.tdef) bodies");
    text("  · Environment variable loading from .edef files");
    text("  · String interpolation with {{expression}} placeholders in any string literal");
    section("INSTALL");
    text("  cargo install deflang");
    section("SOURCE");
    text("  https://github.com/mfcastellani/def");
    println!();
    text("  by Marcelo Castellani, 2026");
}

// ── topics ────────────────────────────────────────────────────────────────────

fn print_parse() {
    text("PARSE  (def parse)");
    section("DESCRIPTION");
    text("  Turns a curl or wget command into a script that sends the same request.");
    text("  The body, if any, goes to a file next to it (.fdef, .jdef, .xdef, .tdef).");
    text("  The first run records the response under snapshots/; later runs replay it");
    text("  without network. 'def run FILE --update-snapshots' calls the API again.");
    section("SYNTAX");
    text("  def parse curl https://api.example.com/users -H 'Accept: application/json'");
    text("  def parse -o users wget -qO- https://api.example.com/users");
    text("  def parse 'curl https://api.example.com/users'     One quoted string");
    text("  def parse -                                        The command from stdin");
    section("OPTIONS (before the command)");
    text("  -o, --output FILE   Name of the script (default: from the method and URL)");
    text("  --force             Replace existing files");
    section("NOTES");
    text("  Options with no equivalent that could change the outcome (-k, --proxy) are");
    text("  left out with a note; those the request needs (-F, --digest) are errors.");
    text("  Credentials are copied into the script: use from_env_var before sharing it.");
}

fn print_run() {
    text("RUN  (def run)");
    section("DESCRIPTION");
    text("  Executes a script for real: requests reach the network, files are written.");
    text("  Stops at the first error. Exits with code 0 on success, 1 on error.");
    section("SYNTAX");
    text("  def run <file.def>");
    text("  def run <file.def> --param KEY=VALUE    See 'def help params'");
    text("  def run <file.def> --seed NUMBER        random() returns the same values each time");
    text("  def run <file.def> --update-snapshots   Re-record snapshots");
    text("  def run <file.def> --format json        One JSON object with every assertion");
    text("  def run <file.def> --format junit       The same as JUnit XML, for CI");
    section("PERMISSIONS");
    text("  Without these options a script may do everything. With any of them, only");
    text("  what they allow, plus reading its own folder:");
    text("  --allow-net=HOST,...     api.example.com, localhost:3000, *.example.com");
    text("  --allow-read=PATH,...    Files and folders outside the script's own");
    text("  --allow-write=PATH,...   Files and folders, snapshots included");
    text("  --allow-env=NAME,...     Environment variables");
    text("  --sandbox                Allow nothing more");
    text("  Without a value (--allow-net) an option allows everything of its kind.");
    text("  def check accepts them too.");
    section("JSON");
    text("  ok, duration_ms, passed, failed");
    text("  assertions    kind, ok, message, file, line, column, source");
    text("  errors        What stopped the script, in the same shape as def check");
    text("  output        What the script printed");
    text("  seed          Pass it as --seed to repeat the random values; null if none");
    section("RANDOM VALUES");
    text("  Without --seed each run picks a new seed. A run that fails after drawing");
    text("  random values prints the seed that repeats them.");
}

fn print_check() {
    text("CHECK  (def check)");
    section("DESCRIPTION");
    text("  Dry-run mode: executes the full script without touching the network.");
    text("  Each .do() is answered offline: by a matching mock, else by a saved snapshot");
    text("  (when the request uses .snapshot() or .mock_with_snapshot()), else the");
    text("  response is unknown and statements that read it are skipped (and counted).");
    text("  print() output and delay() pauses are suppressed; their arguments are still");
    text("  checked. Imports are loaded and validated recursively.");
    text("  Reports every error, in line order, not just the first one; a statement");
    text("  that failed leaves what it defines unknown, so later statements that");
    text("  depend on it are skipped instead of failing too.");
    text("  Exits with code 0 on success, 1 on error.");
    section("SYNTAX");
    text("  def check <file.def>");
    text("  def check <file.def> --format json   One JSON object: ok, errors, skipped");
    section("OUTPUT");
    text("  error[undefined-identifier]: undefined identifier 'nmae'");
    text("   --> broken.def:3:17                file:line:column");
    text("    |");
    text("  3 | print(\"Hello, {{nmae}}\")");
    text("    |                 ^^^^              the exact text the error is about");
    text("    = hint: did you mean 'name'?       when the likely fix is known");
    text("  The code in error[...] is stable. JSON errors carry code, stage, message,");
    text("  file, line, column, length and hint. Codes: docs/cli.md#json-output");
    text("  Colors are used on a terminal; set NO_COLOR to turn them off.");
    section("WHAT IS CAUGHT");
    text("  Lexer/parser errors   Syntax problems, invalid tokens");
    text("  Undefined variables   References to variables that were never declared,");
    text("                        in every branch, loop and function (even unexecuted)");
    text("  Undefined functions   Calls to functions that are not defined");
    text("  Unknown methods       Calling methods that do not exist on a value");
    text("  Wrong argument count  Calling functions with the wrong number of arguments");
    text("  Type errors           Assigning incompatible types");
    text("  Mocked responses      Assertions on responses from mocks or saved snapshots");
    section("WHAT IS NOT CAUGHT");
    text("  Live responses        Statements reading a live response are skipped");
    text("  Network errors        Connection failures or timeouts");
    section("EXAMPLE");
    text("  def check workflow.def");
    text("  # workflow.def: syntax ok");
    text("  # note: 2 statements not verified — they read live HTTP responses ...");
    println!();
    text("  def check broken.def --format json   # the same errors, for tools");
}

fn print_array() {
    text("ARRAY");
    section("DESCRIPTION");
    text("  Ordered collection of values with indexed access, iteration, and mutation.");
    text("  Arrays can hold mixed value types.");
    section("SYNTAX");
    text("  def items as array                               // empty");
    text("  def names as array(\"Marcelo\", \"Nicolas\")         // initialized");
    text("  def names as const array(\"GET\", \"POST\")          // immutable — push() is a runtime error");
    text("  names.push(\"Ana\")                                // append");
    text("  names[0]                                         // index access");
    text("  names.get(1)                                     // method access");
    section("METHODS");
    text("  len()          Number of elements");
    text("  is_empty()     True when the array has no elements");
    text("  get(index)     Value at the given 0-based index");
    text("  push(value)    Append a value to the end");
    text("  join(sep)      Join elements into a string: array(\"a\", \"b\").join(\", \")");
    section("EXAMPLE");
    text("  def names as array(\"Marcelo\", \"Ana\", \"Nicolas\")");
    text("  names.push(\"Felicia\")");
    println!();
    text("  print(names.len())    // 4");
    text("  print(names[0])       // Marcelo");
    text("  print(names.get(1))   // Ana");
    println!();
    text("  for name in names (");
    text("    print(name)");
    text("  )");
    println!();
    text("  assert(names.len() == 4)");
    text("  assert(names[0] == \"Marcelo\")");
    text("  assert(names.is_empty() == false)");
}

fn print_boolean() {
    text("BOOLEAN");
    section("DESCRIPTION");
    text("  true or false. Conditions of if, while, assert and expect must be boolean:");
    text("  numbers and strings are not converted.");
    section("SYNTAX");
    text("  def active as boolean(true)");
    text("  def active as boolean              // defaults to false");
    text("  def active as const boolean(true)  // immutable");
    section("OPERATORS");
    text("  and   True when both sides are true");
    text("  or    True when at least one side is true");
    text("  not   Negates. Binds tighter than ==: write not (a == b), or a != b");
    text("  ==  !=            Any type; different types are never equal, except 1 == 1.0");
    text("  <  >  <=  >=      Two numbers or two strings");
    section("EXAMPLE");
    text("  def status as integer(404)");
    text("  def failed as boolean(status >= 400)");
    text("");
    text("  assert(failed and not (status == 500))");
    text("");
    text("  if failed or status == 0 (");
    text("    print(\"request failed\")");
    text("  )");
}

fn print_range() {
    text("RANGE");
    section("DESCRIPTION");
    text("  range(start..end) generates an array of consecutive integers from start to end,");
    text("  inclusive on both ends. Bounds must be integers. The result is a regular array");
    text("  and can be iterated with for, assigned to an array variable, or passed anywhere");
    text("  an array is expected.");
    section("SYNTAX");
    text("  range(start..end)");
    println!();
    text("  start and end are integer expressions. end must be >= start.");
    section("EXAMPLE");
    text("  // iterate with for");
    text("  def total as integer(0)");
    text("  for n in range(1..10) (");
    text("    total += n");
    text("  )");
    text("  assert(total == 55)");
    println!();
    text("  // assign to array variable");
    text("  def nums as array");
    text("  nums = range(1..5)");
    text("  assert(nums.len() == 5)");
    text("  assert(nums.get(0) == 1)");
    text("  assert(nums.get(4) == 5)");
    println!();
    text("  // variable bounds");
    text("  def start as integer(3)");
    text("  def stop  as integer(7)");
    text("  def slice as array");
    text("  slice = range(start..stop)   // [3, 4, 5, 6, 7]");
    section("ERRORS");
    text("  · start > end          → range start (...) must not be greater than end");
    text("  · non-integer bounds   → range bounds must be integers");
    text("  · more than 10,000,000 elements → error (use while do instead)");
    text("  · wrong argument form  → range expects a range expression like range(1..5)");
}

fn print_assert() {
    text("ASSERT");
    section("DESCRIPTION");
    text("  Evaluates a boolean expression and aborts execution with an error if the");
    text("  result is false. Use assert to validate API responses and intermediate state.");
    text("  A failed assertion stops the script with error[assertion-failed].");
    text("  An optional second argument adds a message to the failure:");
    text("  'assertion failed: <message>'. The message is a string");
    text("  (with {{expression}} interpolation) evaluated only when the check fails.");
    section("SYNTAX");
    text("  assert(boolean_expression)");
    text("  assert(boolean_expression, \"message\")");
    section("EXAMPLE");
    text("  assert(1 + 2 == 3)");
    text("  assert(true)");
    text("  assert(not false)");
    println!();
    text("  def x as integer(10)");
    text("  assert(x > 0)");
    text("  assert(x == 10)");
    println!();
    text("  def res as response(request(GET).path(\"https://httpbingo.org/get\").do())");
    text("  assert(res.ok())");
    text("  assert(res.status() == 200)");
    text("  assert(res.body_contains(\"headers\"))");
    println!();
    text("  assert(res.status() == 200, \"GET /get returned {{res.describe_status()}}\")");
}

fn print_body() {
    text("BODY  (aliases: jdef, tdef, text)");
    section("DESCRIPTION");
    text("  Sends a request body loaded from a template file. Two formats are covered");
    text("  here: .jdef for JSON and .tdef for plain text. Both support {{variable}}");
    text("  placeholder substitution via with_var(). The Content-Type header is set");
    text("  automatically. For XML bodies (.xdef) and namespaces, see 'def help xml'.");
    section(".JDEF FORMAT");
    text("  Raw JSON with {{variable}} placeholders. No comments.");
    println!();
    text("  {");
    text("    \"title\":  \"{{title}}\",");
    text("    \"userId\": {{user_id}}");
    text("  }");
    println!();
    text("  Note: bare {{user_id}} (no quotes) renders as a JSON number.");
    section(".TDEF FORMAT");
    text("  Plain text with {{variable}} placeholders.");
    text("  Sent exactly as written. No comments: // and # lines are part of the body.");
    println!();
    text("  name: {{name}}");
    text("  purpose: HTTP testing");
    section("SYNTAX");
    text("  request(POST)");
    text("    .path(url)");
    text("    .body_from(\"path/to/file.jdef\")  // Content-Type inferred from extension");
    text("    .type(JSON)                      // override Content-Type (optional)");
    text("    .with_var(variable)              // registers a variable for substitution");
    text("    .do()");
    println!();
    text("  .jdef files set Content-Type: application/json automatically.");
    text("  .tdef files set Content-Type: text/plain automatically.");
    text("  Use .type(JSON) or .type(TEXT) to override the inferred type.");
    section("EXAMPLE");
    text("  def title   as string(\"DefLang post\")");
    text("  def user_id as string(\"1\")");
    println!();
    text("  def res as response(");
    text("    request(POST)");
    text("      .path(\"https://jsonplaceholder.typicode.com/posts\")");
    text("      .body_from(\"jdef/post.jdef\")");
    text("      .with_var(title)");
    text("      .with_var(user_id)");
    text("      .do()");
    text("  )");
    println!();
    text("  assert(res.status() == 201)");
    text("  print(\"created: {{res.describe_status()}}\")");
}

fn print_conditionals() {
    text("CONDITIONALS");
    section("DESCRIPTION");
    text("  if/else control flow. The condition must evaluate to a boolean.");
    text("  Blocks create a local scope: variables declared with def inside a block");
    text("  are not visible outside it. Assignments update the nearest enclosing");
    text("  variable — local if it exists in scope, global otherwise.");
    text("  The else branch is optional.");
    section("SYNTAX");
    text("  if condition (");
    text("    // then branch");
    text("  ) else (");
    text("    // else branch");
    text("  )");
    section("EXAMPLE");
    text("  def status  as integer(200)");
    text("  def message as string()");
    println!();
    text("  if status == 200 (");
    text("    message = \"ok\"");
    text("  ) else (");
    text("    message = \"unexpected\"");
    text("  )");
    println!();
    text("  assert(message == \"ok\")");
    println!();
    text("  // Conditional response handling");
    text("  def res as response(request(GET).path(\"https://httpbingo.org/get\").do())");
    println!();
    text("  if res.ok() (");
    text("    print(\"success: {{res.describe_status()}}\")");
    text("    assert(res.body_contains(\"headers\"))");
    text("  ) else (");
    text("    print(\"failure: {{res.describe_status()}}\")");
    text("  )");
}

fn print_loops() {
    text("LOOPS");
    section("DESCRIPTION");
    text("  DefLang has two loop constructs: for (collection iteration) and while do");
    text("  (condition-based repetition). Both support break() to exit early and next()");
    text("  to skip the rest of the current iteration. Both loops create a local scope:");
    text("  variables declared with def inside a loop body are not visible outside it.");
    section("FOR — iterate over a collection");
    text("  for <variable> in <array> (");
    text("    // body — variable is bound to each element");
    text("  )");
    println!();
    text("  def items as array(10, 20, 30)");
    text("  def total as integer(0)");
    text("  for item in items (");
    text("    total += item");
    text("  )");
    text("  assert(total == 60)");
    section("WHILE DO — repeat while a condition is true");
    text("  while <boolean expression> do (");
    text("    // body — runs as long as condition is true");
    text("  )");
    println!();
    text("  def i as integer(1)");
    text("  def sum as integer(0)");
    text("  while i <= 100 do (");
    text("    sum += i");
    text("    i += 1");
    text("  )");
    text("  assert(sum == 5050)");
    section("BREAK — exit the loop immediately");
    text("  break() stops the current loop and resumes after its closing ).");
    println!();
    text("  def n as integer(0)");
    text("  while true do (");
    text("    n += 1");
    text("    if n == 5 (");
    text("      break()");
    text("    )");
    text("  )");
    text("  assert(n == 5)");
    section("NEXT — skip the rest of the current iteration");
    text("  next() jumps to the next iteration, skipping remaining statements in the body.");
    println!();
    text("  def items as array(1, 2, 3, 4, 5)");
    text("  def evens as array");
    text("  for item in items (");
    text("    if item % 2 != 0 (");
    text("      next()");
    text("    )");
    text("    evens.push(item)");
    text("  )");
    text("  assert(evens.len() == 2)");
    section("NOTES");
    text("  · break() and next() take no arguments.");
    text("  · Calling break() or next() outside a loop is a runtime error.");
    text("  · Calling break() or next() inside a user function called from a loop");
    text("    is a runtime error — they do not propagate across function boundaries.");
}

fn print_datetime() {
    text("DATETIME");
    section("DESCRIPTION");
    text("  Captures the current system date and time at the moment the variable is");
    text("  declared. Individual parts can be read and updated. Setters return the");
    text("  updated datetime value. Useful for timestamping workflow runs.");
    section("FORMAT TOKENS");
    text("  hh     Hour (24h)");
    text("  mm     Minutes (when after hh) or month (when after dd)");
    text("  ss     Seconds");
    text("  dd     Day");
    text("  yy     Two-digit year");
    text("  yyyy   Four-digit year");
    section("METHODS");
    text("  format(mask)   Format as string using the tokens above");
    text("  hour()         Read or set the hour component");
    text("  minute()       Read or set the minute component");
    text("  second()       Read or set the second component");
    text("  day()          Read or set the day component");
    text("  month()        Read or set the month component");
    text("  year()         Read or set the year component");
    println!();
    text("  Calling any part method with an integer argument sets that component.");
    section("SYNTAX");
    text("  def now   as datetime               // current system time");
    text("  def epoch as const datetime         // immutable — setter calls are a runtime error");
    section("EXAMPLE");
    text("  def now as datetime");
    println!();
    text("  print(now.format(\"hh:mm:ss dd/mm/yyyy\"))");
    println!();
    text("  now.year(2026)");
    text("  now.month(1)");
    text("  now.day(1)");
    println!();
    text("  print(\"{{now.day()}}/{{now.month()}}/{{now.year()}}\")  // 1/1/2026");
    println!();
    text("  // Capture start and end timestamps");
    text("  def start_time  as datetime");
    text("  def started_at  as string(start_time.format(\"hh:mm:ss\"))");
    text("  // ... workflow ...");
    text("  def end_time    as datetime");
    text("  def finished_at as string(end_time.format(\"hh:mm:ss\"))");
    println!();
    text("  print(\"started:  {{started_at}}\")");
    text("  print(\"finished: {{finished_at}}\")");
}

fn print_delay() {
    text("DELAY");
    section("DESCRIPTION");
    text("  Pauses execution for a given number of milliseconds.");
    text("  The argument must be a non-negative integer.");
    text("  Useful for rate limiting between repeated API calls.");
    section("SYNTAX");
    text("  delay(milliseconds)");
    section("EXAMPLE");
    text("  print(\"Sending request...\")");
    text("  delay(500)");
    text("  def res as response(request(GET).path(\"https://httpbingo.org/get\").do())");
    text("  assert(res.ok())");
    println!();
    text("  // Pause between calls in a loop");
    text("  def ids  as array(\"1\", \"2\", \"3\")");
    text("  def base as string(\"https://api.example.com/posts/\")");
    println!();
    text("  for id in ids (");
    text("    def url as string(concat(base, id))");
    text("    def res as response(request(GET).path(url).do())");
    text("    print(\"{{id}}: {{res.describe_status()}}\")");
    text("    delay(200)");
    text("  )");
}

fn print_envvars() {
    text("ENVVARS");
    section("DESCRIPTION");
    text("  Loads environment variable defaults from a .edef file into the process");
    text("  environment. Values are then read with from_env_var() on a string.");
    println!();
    text("  Resolution order:");
    text("    1. If the variable is already set in the system environment, it is used");
    text("       as-is and the .edef value is ignored (a warning is printed to stderr).");
    text("    2. Otherwise the value from the .edef file is loaded and used.");
    text("    3. If the variable is set in neither place, execution aborts with:");
    text("       error[runtime-error]: environment variable 'X' is not set");
    section(".EDEF FORMAT");
    text("  One NAME=value per line. // and # lines are comments.");
    println!();
    text("  # API settings");
    text("  API_HOST=https://api.example.com");
    text("  API_KEY=dev-key-1234");
    text("  TIMEOUT=5000");
    section("SYNTAX");
    text("  def env  as envvars(\"edef/settings.edef\")");
    text("  def host as string().from_env_var(\"API_HOST\")");
    section("EXAMPLE");
    text("  def env     as envvars(\"edef/settings.edef\")");
    text("  def host    as string().from_env_var(\"API_HOST\")");
    text("  def api_key as string().from_env_var(\"API_KEY\")");
    println!();
    text("  // Override at runtime without modifying the file:");
    text("  // API_KEY=prod-secret def run workflow.def");
    println!();
    text("  def res as response(");
    text("    request(GET)");
    text("      .path(concat(host, \"/users\"))");
    text("      .header(tuple(\"Authorization\", concat(\"Bearer \", api_key)))");
    text("      .do()");
    text("  )");
    println!();
    text("  assert(res.ok())");
    text("  print(\"status: {{res.describe_status()}}\")");
}

fn print_float() {
    text("FLOAT");
    section("DESCRIPTION");
    text("  64-bit floating-point numbers. Arithmetic operators +, -, *, /, % are");
    text("  supported. Mixed integer/float expressions produce float results.");
    section("SYNTAX");
    text("  def price as float(10.5)");
    text("  def price as float              // defaults to 0.0");
    text("  def price as const float(10.5)  // immutable — reassignment is a runtime error");
    section("OPERATORS");
    text("  +    Addition");
    text("  -    Subtraction");
    text("  *    Multiplication");
    text("  /    Division (by zero is a runtime error)");
    text("  %    Modulo");
    text("  +=   Add and assign");
    text("  -=   Subtract and assign");
    section("METHODS");
    text("  random(min, max)   Return a random float in [min, max] (inclusive)");
    text("                     Arguments may be float or integer.");
    text("  to_string()        Convert the float to its string representation (10.0 → \"10.0\")");
    text("  to_integer()       Truncate toward zero to an integer (3.9 → 3, -3.9 → -3)");
    section("EXAMPLE");
    text("  def price as float(19.99)");
    text("  def tax   as float(0.1)");
    text("  def total as float(price + price * tax)");
    println!();
    text("  print(\"price: {{price}}\")");
    text("  print(\"total: {{total}}\")");
    println!();
    text("  assert(total > price)");
    text("  assert(total < 30.0)");
    println!();
    text("  def discount   as float(0.15)");
    text("  def discounted as float(price - price * discount)");
    println!();
    text("  assert(discounted < price)");
    text("  assert(discounted > 0.0)");
    println!();
    text("  // Random float in a range");
    text("  def prob as float().random(0.0, 1.0)");
    text("  assert(prob >= 0.0)");
    text("  assert(prob <= 1.0)");
    println!();
    text("  // Convert to string");
    text("  def f as float(9.5)");
    text("  def s as string(f.to_string())");
    text("  assert(s == \"9.5\")");
}

fn print_function() {
    text("FUNCTION");
    section("DESCRIPTION");
    text("  Defines a named reusable function with typed parameters.");
    text("  Functions do not use 'return' — the last evaluated expression in the");
    text("  body is the return value. Functions can access module-level variables.");
    section("SYNTAX");
    text("  def name as function(param as type, ...) (");
    text("    // body");
    text("    expression  // return value");
    text("  )");
    section("EXAMPLE");
    text("  def sum as function(a as integer, b as integer) (");
    text("    a + b");
    text("  )");
    println!();
    text("  def n as integer(sum(10, 12))");
    text("  assert(n == 22)");
    println!();
    text("  // match as function body — maps a code to a label");
    text("  def http_label as function(code as integer) (");
    text("    match code (");
    text("      200 => \"200 OK\",");
    text("      201 => \"201 Created\",");
    text("      404 => \"404 Not Found\",");
    text("      _   => \"unknown\"");
    text("    )");
    text("  )");
    println!();
    text("  assert(http_label(200) == \"200 OK\")");
    text("  assert(http_label(999) == \"unknown\")");
    println!();
    text("  // Function accessing a module-level variable");
    text("  def base_url as string(\"https://api.example.com\")");
    println!();
    text("  def get_user as function(id as string) (");
    text("    request(GET)");
    text("      .path(concat(base_url, \"/users/\", id))");
    text("      .do()");
    text("  )");
    println!();
    text("  def res as response(get_user(\"1\"))");
    text("  assert(res.ok())");
}

fn print_headers() {
    text("HEADERS  (alias: hdef)");
    section("DESCRIPTION");
    text("  Set request headers inline, as .header(name, value) or");
    text("  .header(tuple(name, value)), or load them from a .hdef file. Values may be");
    text("  string, integer, float or boolean. The same two forms work on mocks.");
    text("  Headers are case-insensitive. If the same header appears more than once,");
    text("  the last value wins — so a .header() call after .headers_from() overrides");
    text("  the file value for that specific header.");
    section(".HDEF FORMAT");
    text("  One 'Name: value' per line. // and # lines are comments.");
    text("  {{variable}} placeholders are substituted via with_var(). Unresolved");
    text("  placeholders cause .do() to abort with a clear error.");
    println!();
    text("  // common request headers");
    text("  Authorization: Bearer {{token}}");
    text("  Accept: application/json");
    text("  X-Client: deflang");
    section("SYNTAX");
    text("  // Inline");
    text("  request(GET)");
    text("    .header(tuple(\"Accept\", \"application/json\"))");
    text("    .header(tuple(\"Authorization\", \"Bearer token\"))");
    text("    .do()");
    println!();
    text("  // From file");
    text("  request(GET)");
    text("    .headers_from(\"hdef/common.hdef\")");
    text("    .with_var(token)");
    text("    .do()");
    println!();
    text("  // Override a file header with an inline value");
    text("  request(GET)");
    text("    .headers_from(\"hdef/common.hdef\")");
    text("    .header(tuple(\"Authorization\", \"Bearer override\"))");
    text("    .do()");
    section("EXAMPLE");
    text("  def token as string(\"my-api-key\")");
    println!();
    text("  def res as response(");
    text("    request(GET)");
    text("      .path(\"https://httpbingo.org/headers\")");
    text("      .header(tuple(\"Accept\", \"application/json\"))");
    text("      .header(tuple(\"Authorization\", concat(\"Bearer \", token)))");
    text("      .do()");
    text("  )");
    println!();
    text("  assert(res.ok())");
    text("  print(res.body())   // httpbingo.org echoes the headers it received");
}

fn print_imported() {
    text("IMPORTED");
    section("DESCRIPTION");
    text("  Loads another .def file into its own isolated interpreter context and");
    text("  exposes its functions and variables as members of the binding name.");
    text("  The path is resolved relative to the importing file.");
    text("  The .def extension may be omitted.");
    println!();
    text("  Module-level variables can be read and assigned from outside.");
    text("  Functions inside a module have access to the module's own variables.");
    section("SYNTAX");
    text("  def mod as imported(\"path/to/module\")");
    println!();
    text("  mod.function_name(args)");
    text("  mod.variable_name");
    text("  mod.variable_name = new_value");
    section("EXAMPLE");
    text("  // math.def");
    text("  def add as function(a as integer, b as integer) (");
    text("    a + b");
    text("  )");
    text("  def multiplier as integer(2)");
    println!();
    text("  // main.def");
    text("  def math as imported(\"math\")");
    println!();
    text("  assert(math.add(10, 12) == 22)");
    println!();
    text("  math.multiplier = 3");
    text("  assert(math.multiplier == 3)");
    println!();
    text("  // API module pattern");
    text("  def api as imported(\"api\")");
    println!();
    text("  def res as response(api.get_user(\"1\"))");
    text("  assert(res.ok())");
    text("  print(\"{{api.base_url}} responded: {{res.describe_status()}}\")");
}

fn print_integer() {
    text("INTEGER");
    section("DESCRIPTION");
    text("  64-bit signed integer numbers. Arithmetic operators +, -, *, /, % are");
    text("  supported. Division of two integers produces a float.");
    section("SYNTAX");
    text("  def n as integer(10)");
    text("  def n as integer              // defaults to 0");
    text("  def n as const integer(10)    // immutable — reassignment is a runtime error");
    section("OPERATORS");
    text("  +    Addition");
    text("  -    Subtraction");
    text("  *    Multiplication");
    text("  /    Division (always produces float)");
    text("  %    Modulo");
    text("  +=   Add and assign");
    text("  -=   Subtract and assign");
    text("  Overflow (result outside the 64-bit range) and division or modulo by zero");
    text("  are runtime errors. Use (a / b).to_integer() for a truncated integer result.");
    section("COMPARISON");
    text("  ==   Equal          !=   Not equal   (1 == 1.0 is true: numbers compare by value)");
    text("  >    Greater than   <    Less than");
    text("  >=   Greater or equal   <=   Less or equal");
    section("METHODS");
    text("  random(min, max)   Return a random integer in [min, max] (inclusive)");
    text("  to_string()        Convert the integer to its string representation");
    section("EXAMPLE");
    text("  def a as integer(10)");
    text("  a += 5");
    text("  a -= 3");
    println!();
    text("  def b as integer(a * 2)");
    text("  def c as integer(b % 7)");
    println!();
    text("  print(\"a = {{a}}\")   // 12");
    text("  print(\"b = {{b}}\")   // 24");
    text("  print(\"c = {{c}}\")   // 3");
    println!();
    text("  assert(a == 12)");
    text("  assert(b > a)");
    text("  assert(c >= 0)");
    text("  assert(c <= 6)");
    println!();
    text("  // Random number in a range");
    text("  def roll as integer().random(1, 6)");
    text("  assert(roll >= 1)");
    text("  assert(roll <= 6)");
    println!();
    text("  // Convert to string");
    text("  def n as integer(42)");
    text("  def s as string(n.to_string())");
    text("  assert(s == \"42\")");
}

fn print_match() {
    text("MATCH");
    section("DESCRIPTION");
    text("  Compares a value against literal patterns in order and evaluates the");
    text("  expression of the first matching arm. _ is the catch-all wildcard.");
    text("  match is an expression — it can initialize a variable, serve as a function");
    text("  body, or appear anywhere a value is expected.");
    section("SYNTAX");
    text("  match value (");
    text("    pattern => expression,");
    text("    pattern => expression,");
    text("    _       => expression");
    text("  )");
    section("EXAMPLE");
    text("  def status as integer(201)");
    println!();
    text("  def label as string(");
    text("    match status (");
    text("      200 => \"ok\",");
    text("      201 => \"created\",");
    text("      404 => \"not found\",");
    text("      _   => \"unexpected\"");
    text("    )");
    text("  )");
    println!();
    text("  assert(label == \"created\")");
    println!();
    text("  // match as a function body");
    text("  def describe as function(code as integer) (");
    text("    match code (");
    text("      200 => \"200 OK\",");
    text("      201 => \"201 Created\",");
    text("      404 => \"404 Not Found\",");
    text("      500 => \"500 Internal Server Error\",");
    text("      _   => \"unknown\"");
    text("    )");
    text("  )");
    println!();
    text("  def res as response(request(GET).path(\"https://httpbingo.org/get\").do())");
    text("  print(\"verdict: {{describe(res.status())}}\")");
}

fn print_mock() {
    text("MOCK");
    section("DESCRIPTION");
    text("  Define pre-configured HTTP request/response pairs to intercept matching");
    text("  requests without making real network calls. A mock matches by method, path");
    text("  (with route parameters like /users/:id) and optional conditions; when several");
    text("  match, the most specific answers. Unmatched requests fall through to the");
    text("  real network. The same rules apply in def server.");
    text("  In dry-run (check) mode, mocks answer requests as usual (without .delay()),");
    text("  so assertions on mocked responses are checked offline.");
    section("SYNTAX");
    text("  mock(METHOD, url)               Create a mock for the given method and URL");
    println!();
    text("  STATUS & BODY");
    text("    .reply(status)                Configure status code (keep body set by body_from)");
    text("    .reply(status, body)          Configure status code and inline body string");
    text("    .fail(status)                 Alias for .reply() — semantic marker for errors");
    text("    .fail(status, body)           Alias for .reply(status, body)");
    println!();
    text("  RESPONSE HEADERS");
    text("    .header(\"Name\", \"value\")      Add a response header inline");
    text("    .header(tuple(\"Name\", value)) Same, tuple form");
    text("    .headers_from(\"file.hdef\")    Load response headers from a .hdef file");
    println!();
    text("  BODY FROM FILE");
    text("    .body_from(\"file.jdef\")       Load response body from any text file (.jdef,");
    text("                                  .tdef, .xdef, .json, .html, ...); needs .reply(status)");
    text("    .with_var(identifier)         Register a template variable for file templates");
    println!();
    text("  FROM A SNAPSHOT");
    text("    .from_snapshot()              Answer with the response recorded by .snapshot()");
    text("                                  for this mock's method and URL");
    text("    .from_snapshot(\"path\")        Answer with a specific snapshot (extension optional)");
    text("                                  Later .reply()/.header() calls override it.");
    println!();
    text("  ROUTES");
    text("    mock(GET, \"/users/:id\")        :id matches any one path segment");
    text("    mock(GET, \"/users?page=2\")     query in the URL = .when_query(\"page\", \"2\")");
    text("    A bare path matches any host; a full URL only its host.");
    println!();
    text("  CONDITIONS (all must hold)");
    text("    .when_query(\"page\", \"2\")       Query parameter with this value");
    text("    .when_header(\"Name\", \"value\")  Request header with this value");
    text("    .when_body(\"text\")             Body contains the text");
    text("    .when_json(\"$.name\", \"Ana\")    JSON body has this value at the path");
    text("    Most specific wins: more conditions, then fewer :params, then a host,");
    text("    then the first declared.");
    println!();
    text("  SEQUENCES");
    text("    .reply(500).then_reply(200, \"ok\")  1st request 500, then 200 from then on");
    text("    .then_fail(status[, body])        Alias of .then_reply");
    text("    Without a body, a step keeps the previous body. The last step repeats.");
    println!();
    text("  TIMING");
    text("    .delay(ms)                    Add delay in milliseconds before responding");
    section(".HDEF FORMAT (response headers)");
    text("  One 'Name: value' per line. // and # lines are comments.");
    text("  {{variable}} placeholders are substituted via with_var().");
    println!();
    text("  // response_headers.hdef");
    text("  Content-Type: application/json");
    text("  X-Request-Id: {{request_id}}");
    section(".JDEF / .TDEF FORMAT (response body)");
    text("  Any text file. {{variable}} placeholders are substituted via with_var().");
    println!();
    text("  // user.jdef");
    text("  {\"id\": 1, \"name\": \"{{username}}\", \"email\": \"{{email}}\"}");
    section("WITH_MOCKS");
    text("  Pass mocks to a request using .with_mocks():");
    println!();
    text("  request(GET)");
    text("    .path(url)");
    text("    .with_mocks(array_of_mocks)   // pass an array");
    text("    .with_mocks(single_mock)      // or a single mock value directly");
    text("    .do()");
    section("EXAMPLE");
    text("  // Inline body");
    text("  def users_mock as mock(GET, \"https://api.example.com/users\").reply(");
    text("    200,");
    text("    \"[{\\\"name\\\": \\\"Marcelo\\\"}]\"");
    text("  )");
    println!();
    text("  // Error scenario");
    text("  def error_mock as mock(POST, \"https://api.example.com/users\").fail(");
    text("    409,");
    text("    \"{\\\"error\\\": \\\"user already exists\\\"}\"");
    text("  )");
    println!();
    text("  // Body from file with template variables and custom headers");
    text("  def request_id as string(\"abc-123\")");
    text("  def username   as string(\"Marcelo\")");
    text("  def email      as string(\"marcelo@example.com\")");
    println!();
    text("  def user_mock as mock(GET, \"https://api.example.com/users/1\")");
    text("    .with_var(request_id)");
    text("    .with_var(username)");
    text("    .with_var(email)");
    text("    .headers_from(\"response_headers.hdef\")");
    text("    .body_from(\"user.jdef\")");
    text("    .reply(200)");
    println!();
    text("  // Use all mocks together");
    text("  def mocks as array(users_mock, error_mock, user_mock)");
    println!();
    text("  def res as response(");
    text("    request(GET)");
    text("      .path(\"https://api.example.com/users/1\")");
    text("      .with_mocks(mocks)");
    text("      .do()");
    text("  )");
    println!();
    text("  assert(res.ok())");
    text("  assert(res.body_contains(\"Marcelo\"))");
    text("  assert(res.header(\"Content-Type\") == \"application/json\")");
    section("SEE ALSO");
    text("  def help request   Full request builder method reference");
    text("  def help response  Response inspection methods");
    text("  def help body      Body template files (.jdef / .tdef)");
    text("  def help headers   Header files (.hdef)");
}

fn print_query_string() {
    text("QUERY_STRING  (alias: qdef)");
    section("DESCRIPTION");
    text("  Appends URL query parameters to a request inline, as .query_string(k, v)");
    text("  or .query_string(tuple(k, v)), or loads them from a .qdef file. Values");
    text("  may be string, integer, float or boolean. If the same parameter name");
    text("  appears more than once, the last value wins.");
    section(".QDEF FORMAT");
    text("  One 'name: value' per line. // and # lines are comments.");
    text("  {{variable}} placeholders are substituted via with_var(). Unresolved");
    text("  placeholders cause .do() to abort with a clear error.");
    println!();
    text("  // search parameters");
    text("  search: {{search_term}}");
    text("  page: 1");
    text("  per_page: 20");
    section("SYNTAX");
    text("  // Inline");
    text("  request(GET)");
    text("    .path(url)");
    text("    .query_string(tuple(\"page\", \"1\"))");
    text("    .query_string(tuple(\"search\", \"deflang\"))");
    text("    .do()");
    println!();
    text("  // From file");
    text("  request(GET)");
    text("    .path(url)");
    text("    .query_string_from(\"qdef/params.qdef\")");
    text("    .with_var(search_term)");
    text("    .do()");
    section("EXAMPLE");
    text("  def search_term as string(\"deflang\")");
    println!();
    text("  def res as response(");
    text("    request(GET)");
    text("      .path(\"https://httpbingo.org/anything\")");
    text("      .query_string(tuple(\"search\", search_term))");
    text("      .query_string(tuple(\"page\", \"1\"))");
    text("      .do()");
    text("  )");
    println!();
    text("  assert(res.ok())");
    text("  assert(res.body_contains(\"deflang\"))");
    text("  print(\"status: {{res.describe_status()}}\")");
}

fn print_request() {
    text("REQUEST");
    section("DESCRIPTION");
    text("  Builds and executes an HTTP request using a fluent method chain.");
    text("  Call .do() to send the request — it returns a response value.");
    text("  Supports GET, POST, PUT, PATCH, DELETE, and any other HTTP method.");
    section("BUILDER METHODS");
    text("  .path(url)                       Set the request URL");
    text("  .header(name, value)             Add or replace a request header");
    text("  .header(tuple(name, value))      Same, tuple form");
    text("  .headers_from(path)              Load headers from a .hdef file");
    text("  .query_string(k, v)              Append a query parameter");
    text("  .query_string(tuple(k, v))       Same, tuple form");
    text("  .query_string_from(path)         Load query params from a .qdef file");
    text("  .body_from(path)                 Load body; infers Content-Type from .jdef/.tdef/.xdef");
    text("  .type(JSON)                      Override Content-Type: application/json");
    text("  .type(TEXT)                      Override Content-Type: text/plain");
    text("  .type(XML)                       Override Content-Type: application/xml");
    text("  .with_var(variable)              Register a variable for template substitution");
    text("                                   Accepts string, integer, float, or boolean.");
    text("                                   Unresolved {{placeholders}} abort at .do().");
    text("  .inspect()                       Print request details to stdout; returns self");
    text("  .form_from(path)                 Load form fields from a .fdef file; sets Content-Type: application/x-www-form-urlencoded");
    text("  .snapshot()                      Save the response under snapshots/ the first time");
    text("  .mock_with_snapshot()            Use saved response as mock; save on first run");
    text("  .retries(n)                      Retry up to n times on failure");
    text("  .fixed_backoff(ms)               Wait ms between retries (constant)");
    text("  .linear_backoff(ms)              Wait ms, 2×ms, 3×ms, ... between retries");
    text("  .exponential_backoff(ms)         Wait ms, 2×ms, 4×ms, ... between retries");
    text("  .timeout(ms)                     Max time per attempt in milliseconds");
    text("  .timeout(ms, \"message\")          Max time per attempt; show message on failure");
    text("  .do()                            Send the request, return a response");
    text("  .status()                        Status of the last .do(), on a request variable");
    section("EXAMPLE");
    text("  // GET with headers and query string");
    text("  def res as response(");
    text("    request(GET)");
    text("      .path(\"https://httpbingo.org/anything\")");
    text("      .header(tuple(\"Accept\", \"application/json\"))");
    text("      .query_string(tuple(\"page\", \"1\"))");
    text("      .do()");
    text("  )");
    println!();
    text("  assert(res.ok())");
    text("  print(\"{{res.describe_status()}} in {{res.duration()}}ms\")");
    println!();
    text("  // POST with JSON body");
    text("  def title as string(\"My post\")");
    println!();
    text("  def create as response(");
    text("    request(POST)");
    text("      .path(\"https://jsonplaceholder.typicode.com/posts\")");
    text("      .body_from(\"jdef/post.jdef\")");
    text("      .with_var(title)");
    text("      .do()");
    text("  )");
    println!();
    text("  assert(create.status() == 201)");
    text("  print(\"created: {{create.describe_status()}}\")");
}

fn print_response() {
    text("RESPONSE");
    section("DESCRIPTION");
    text("  The value returned by request.do(). Provides access to the HTTP status,");
    text("  headers, and body. A default response (status 0, empty body) is the");
    text("  zero value when declared without an initializer.");
    println!();
    text("  HTTP responses with 4xx or 5xx status codes are returned as normal response");
    text("  values — they do not stop the script. Use res.status() or res.ok() to");
    text("  inspect the result and branch with if/else. Only network failures (connection");
    text("  refused, DNS errors, timeouts) cause a request error that stops the script.");
    section("METHODS");
    text("  status()              HTTP status code as integer");
    text("  ok()                  True when status is 2xx");
    text("  describe_status()     Human-readable label: \"200 OK\", \"404 Not Found\", ...");
    text("  duration()            Round-trip time in milliseconds");
    text("  size()                Response body size in bytes");
    text("  body()                Response body as string");
    text("  body_contains(text)   True when the body contains the given substring");
    text("  body_matches(pattern) True when the body matches the given regex pattern");
    text("  html(selector)        Text content of the first element matching the CSS selector");
    text("  html_all(selector)    Array of text content for all matching elements");
    text("  html_attr(sel, attr)  Attribute value of the first matching element");
    text("  content_type()        Value of the Content-Type response header");
    text("  header(name)          Value of a header (case-insensitive), \"\" when absent");
    text("  headers()             All headers as an array of tuple(name, value)");
    text("  json(path)            Extract a value from a JSON body by JSONPath-like path");
    text("  json_exists(path)     True when the JSON path exists in the body");
    text("  expect(predicate)     Assert a condition; aborts with a readable error if false");
    text("  inspect()             Print response details to stdout; returns self");
    text("  assert_snapshot()     Assert structure matches saved snapshot; returns self");
    text("  xml(path)             Text of the first element matching the XML path");
    text("  xml_all(path)         Array of text for all matching sibling elements");
    text("  xml_attr(path, attr)  Attribute value of the matching element");
    text("  xml_attr_all(p, attr) Attribute value of every matching element");
    text("  xml_exists(path)      True when the XML path exists");
    text("  xml_count(path)       Number of elements matching the XML path");
    text("  xml_ns(prefix, uri)   Register a namespace prefix (see 'def help xml')");
    section("EXAMPLE");
    text("  def res as response(");
    text("    request(GET)");
    text("      .path(\"https://httpbingo.org/anything\")");
    text("      .do()");
    text("  )");
    println!();
    text("  assert(res.ok())");
    text("  assert(res.status() == 200)");
    println!();
    text("  print(\"status:       {{res.describe_status()}}\")");
    text("  print(\"duration:     {{res.duration()}}ms\")");
    text("  print(\"size:         {{res.size()}} bytes\")");
    text("  print(\"content-type: {{res.content_type()}}\")");
    println!();
    text("  // Iterate all response headers");
    text("  for h in res.headers() (");
    text("    print(\"{{h.key()}}: {{h.value()}}\")");
    text("  )");
    println!();
    text("  // Read a specific header");
    text("  def ct as string(res.header(\"content-type\"))");
    text("  assert(ct != \"\")");
    println!();
    text("  // Handle HTTP error responses — script does not stop on 4xx/5xx");
    text("  def res as response(");
    text("    request(POST)");
    text("      .path(\"https://api.example.com/cpf\")");
    text("      .do()");
    text("  )");
    println!();
    text("  if res.ok() (");
    text("    print(\"registered successfully\")");
    text("  ) else (");
    text("    def status as integer(res.status())");
    text("    print(\"failed with status: {{status}}\")");
    text("    print(\"body: {{res.body()}}\")");
    text("  )");
}

fn print_server() {
    text("SERVER");
    section("DESCRIPTION");
    text("  Start a local HTTP mock server that responds to requests using mocks defined");
    text("  in a .def file. Useful for frontend development, integration testing, and");
    text("  offline workflows without a real backend.");
    section("USAGE");
    text("  def server <file>              Start server on default port 8765");
    text("  def server <file> --port 3000  Start server on a custom port");
    section("MOCK SYNTAX");
    text("  Mocks are declared at the top level of the .def file using the same syntax");
    text("  as inline mocks. They must have a .reply(), .fail() or .from_snapshot() call.");
    println!();
    text("  def list_users as mock(GET, \"/users\")");
    text("    .header(\"Content-Type\", \"application/json\")");
    text("    .reply(200, \"\"\"{\"users\": []}\"\"\")\n");
    println!();
    text("  def create_user as mock(POST, \"/users\")");
    text("    .header(\"Content-Type\", \"application/json\")");
    text("    .reply(201, \"\"\"{\"id\": 1}\"\"\")\n");
    println!();
    text("  // Add a simulated delay (milliseconds)");
    text("  def slow as mock(GET, \"/reports\")");
    text("    .delay(300)");
    text("    .reply(200, \"ok\")");
    section("MATCHING RULES");
    text("  Same as in scripts (see 'def help mock'): route parameters (/users/:id),");
    text("  conditions (.when_query, .when_header, .when_body, .when_json), the most");
    text("  specific mock wins, and .then_reply sequences advance with each request.");
    text("  If no mock matches: 404 listing the available mocks.");
    section("STARTUP VALIDATION");
    text("  The server refuses to start if:");
    text("  - A mock has no .reply(), .fail() or .from_snapshot()");
    text("  - Two mocks have the same method, URL and conditions");
    section("REQUEST LOG");
    text("  Each request is logged to stdout:");
    text("  [127.0.0.1:54321] GET /users -> 200 (1ms)");
    section("EXAMPLE");
    text("  def server examples/server/mocks.def");
    text("  def server examples/server/mocks.def --port 3000");
    println!();
    text("  # Then in another terminal:");
    text("  curl http://localhost:8765/users");
    text("  curl -X POST http://localhost:8765/users");
}

fn print_retry() {
    text("RETRY");
    section("DESCRIPTION");
    text("  Adds automatic retry and backoff to any request. retries(n) re-sends the");
    text("  request up to n additional times on network failure (connection refused,");
    text("  DNS error, timeout). HTTP error responses (4xx/5xx) are not retried — they");
    text("  are returned as normal response values. A backoff strategy controls the wait");
    text("  between attempts. timeout sets the maximum time allowed per attempt.");
    section("RETRY");
    text("  .retries(n)   Re-send the request up to n times on failure. Default: 0.");
    section("BACKOFF STRATEGIES");
    text("  Only the last backoff method set takes effect.");
    println!();
    text("  .fixed_backoff(ms)");
    text("      Wait ms milliseconds before each retry (constant).");
    text("      Attempt 1: ms   Attempt 2: ms   Attempt 3: ms");
    println!();
    text("  .linear_backoff(ms)");
    text("      Wait increases by ms on each retry.");
    text("      Attempt 1: ms   Attempt 2: 2×ms   Attempt 3: 3×ms");
    println!();
    text("  .exponential_backoff(ms)");
    text("      Wait doubles on each retry.");
    text("      Attempt 1: ms   Attempt 2: 2×ms   Attempt 3: 4×ms");
    section("TIMEOUT");
    text("  .timeout(ms)               Abort the attempt after ms milliseconds.");
    text("  .timeout(ms, \"message\")    Abort after ms ms; show message on network failure.");
    println!();
    text("  The message replaces low-level network error text. Useful for user-facing");
    text("  workflows where 'connection refused' is less readable than a custom string.");
    section("EXAMPLE");
    text("  // 3 retries with exponential backoff, 2-second timeout per attempt");
    text("  def res as response(");
    text("    request(GET)");
    text("      .path(\"https://api.example.com/data\")");
    text("      .retries(3)");
    text("      .exponential_backoff(100)");
    text("      .timeout(2000, \"service did not respond within 2 seconds\")");
    text("      .do()");
    text("  )");
    println!();
    text("  assert(res.ok())");
    println!();
    text("  // Fixed backoff, no timeout message");
    text("  request(POST)");
    text("    .path(\"https://api.example.com/jobs\")");
    text("    .retries(2)");
    text("    .fixed_backoff(500)");
    text("    .do()");
    section("SEE ALSO");
    text("  def help request   Full builder method reference");
}

fn print_string() {
    text("STRING");
    section("DESCRIPTION");
    text("  UTF-8 text values, immutable: methods return new strings. Lengths and");
    text("  positions count characters, not bytes (\"São\".len() is 3).");
    text("  + joins two strings and += appends; mixing a string and a number with +");
    text("  is an error (use to_string() or interpolation). <, >, <=, >= compare");
    text("  strings lexicographically. s[n] is the character at position n.");
    text("  Every string literal supports {{expression}} interpolation, e.g.");
    text("  \"{{base}}/users/{{id}}\". Write \\{{ for a literal {{. Exceptions, which need");
    text("  a plain literal: imported(...) and envvars(...) paths, match patterns, and");
    text("  the HTTP method in request(...) / mock(...).");
    section("SYNTAX");
    text("  def name as string(\"Marcelo\")");
    text("  def name as string()              // defaults to empty string \"\"");
    text("  def name as string                // same default");
    text("  def name as const string(\"Def\")  // immutable — reassignment is a runtime error");
    section("MULTILINE STRINGS");
    text("  Use triple-quote delimiters \"\"\"...\"\"\" to write multi-line strings.");
    text("  The leading newline after the opening \"\"\" is stripped automatically.");
    text("  If the closing \"\"\" is indented, that indentation is stripped from every");
    text("  content line (dedent). Inner lines with deeper indentation keep their");
    text("  relative indent.");
    println!();
    text("  def body as string(\"\"\"");
    text("    {");
    text("      \"name\": \"Marcelo\"");
    text("    }");
    text("    \"\"\")");
    println!();
    text("  // Produces the string:");
    text("  //   {");
    text("  //     \"name\": \"Marcelo\"");
    text("  //   }");
    section("METHODS");
    text("  len()                     Number of characters");
    text("  is_empty()                True for \"\"");
    text("  upper() / lower()         Upper / lower case");
    text("  trim()                    Remove surrounding whitespace");
    text("  trim_start() / trim_end() Remove whitespace from one side");
    text("  contains(text)            True when text appears in the string");
    text("  starts_with(text)         Prefix test");
    text("  ends_with(text)           Suffix test");
    text("  index_of(text)            Position of the first occurrence, -1 if absent");
    text("  replace(from, to)         Replace every occurrence of from");
    text("  split(separator)          Array of parts; split(\"\") gives characters");
    text("  substring(start[, end])   Characters from start to end (exclusive)");
    text("  repeat(n)                 The string repeated n times");
    text("  to_integer() / to_float() Parse a number (surrounding spaces ignored)");
    text("  from_env_var(\"VAR\")       Read the value of an environment variable");
    section("BUILTINS");
    text("  concat(a, b, ...)   Join two or more strings (same as a + b + ...)");
    section("EXAMPLE");
    text("  def first as string(\"Marcelo\")");
    text("  def last  as string(\"Castellani\")");
    text("  def full  as string(concat(first, \" \", last))");
    println!();
    text("  print(full)                   // Marcelo Castellani");
    text("  print(\"Hello, {{full}}!\")       // Hello, Marcelo Castellani!");
    text("  def hello as string(\"Hi {{first}}\")   // works outside print() too");
    println!();
    text("  assert(full == \"Marcelo Castellani\")");
    text("  assert(full != \"\")");
    println!();
    text("  // Build a URL from parts");
    text("  def base as string(\"https://api.example.com\")");
    text("  def id   as string(\"42\")");
    text("  def url  as string(concat(base, \"/users/\", id))");
    println!();
    text("  // Reading from the system environment");
    text("  def home as string().from_env_var(\"HOME\")");
    text("  print(\"home: {{home}}\")");
}

fn print_json() {
    text("JSON  (aliases: json_assertions, jsonpath)");
    section("DESCRIPTION");
    text("  response.json(path) extracts a value from a JSON response body using a");
    text("  simple JSONPath-like syntax. response.json_exists(path) returns true when");
    text("  the path exists, false otherwise — no error on missing paths.");
    section("PATH SYNTAX");
    text("  $                   Root of the document");
    text("  $.field             Field access");
    text("  $.parent.child      Nested field access");
    text("  $.array[0]          Array element by index");
    text("  $.array[1].field    Combined array and field access");
    println!();
    text("  Rules:");
    text("  - Path must start with $");
    text("  - Field names: letters, digits, _ and -");
    text("  - Array indices: non-negative integers only");
    text("  - No wildcards, filters, slices, or recursive descent (..)");
    section("RETURN TYPES");
    text("  JSON string   →  string");
    text("  JSON integer  →  integer");
    text("  JSON float    →  float");
    text("  JSON boolean  →  boolean");
    text("  JSON null     →  null   (compare with == null; distinct from a missing path)");
    text("  JSON object   →  string (compact JSON representation)");
    text("  JSON array    →  string (compact JSON representation)");
    section("ERRORS");
    text("  response body is not valid JSON");
    text("  invalid json path '...'          Path does not follow the syntax rules");
    text("  json path '...' not found        Path exists check failed in json()");
    text("  json_exists() returns false, not an error, when the path is absent");
    section("SYNTAX");
    text("  res.json(\"path\")         Extract value at path (error if missing)");
    text("  res.json_exists(\"path\")  True when path exists");
    section("EXAMPLE");
    text("  def m as mock(GET, \"https://api.example.com/users/1\")");
    text("    .header(\"Content-Type\", \"application/json\")");
    text("    .reply(200, \"\"\"{\"id\": 1, \"active\": true, \"address\": {\"city\": \"São Paulo\"}, \"roles\": [\"admin\"]}\"\"\")");
    println!();
    text("  def res as response(");
    text("    request(GET)");
    text("      .path(\"https://api.example.com/users/1\")");
    text("      .with_mocks(m)");
    text("      .do()");
    text("  )");
    println!();
    text("  assert(res.json(\"$.id\") == 1)");
    text("  assert(res.json(\"$.active\") == true)");
    text("  assert(res.json(\"$.address.city\") == \"São Paulo\")");
    text("  assert(res.json(\"$.roles[0]\") == \"admin\")");
    println!();
    text("  assert(res.json_exists(\"$.id\"))");
    text("  assert(not res.json_exists(\"$.missing\"))");
    section("SEE ALSO");
    text("  def help response  Full list of response methods");
    text("  def help assert    Global assert() builtin");
    text("  def help mock      Intercept HTTP requests with pre-configured responses");
}

fn print_xml() {
    text("XML  (aliases: xdef, xml_ns, namespaces)");
    section("DESCRIPTION");
    text("  response.xml(path) extracts the text content of an element from an XML");
    text("  response body using a slash-separated path syntax. response.xml_exists(path)");
    text("  returns true when the path exists, false otherwise — no error on missing");
    text("  paths. response.xml_ns(prefix, uri) registers a namespace prefix so path");
    text("  segments can use prefix:tag to match namespaced elements (SOAP and similar).");
    section("PATH SYNTAX");
    text("  /tag                Root element");
    text("  /a/b                Child element");
    text("  /a/b[n]             N-th sibling with that tag name (zero-based)");
    text("  /ns:tag             Element qualified by a registered namespace prefix");
    println!();
    text("  Rules:");
    text("  - Path must start with /");
    text("  - Tag names and namespace prefixes: letters, digits, _ and -");
    text("  - Indices: non-negative integers only");
    text("  - Unprefixed segments match by local name only, regardless of namespace —");
    text("    this is the pre-namespace behavior, preserved unconditionally");
    text("  - No attribute predicates, wildcards, or XPath axes (//, .., etc.)");
    section("RETURN TYPES");
    text("  xml / xml_attr           →  string (trimmed text / attribute value)");
    text("  xml_all / xml_attr_all   →  array of string");
    text("  xml_exists               →  boolean");
    text("  xml_count                →  integer");
    text("  xml_ns                   →  null (side-effecting builder call)");
    section("NAMESPACES");
    text("  xml_ns(prefix, uri) must be called directly on a named response variable,");
    text("  as its own statement — it mutates that variable's namespace registry in");
    text("  place, the same way request.header(...) mutates a named request. It is not");
    text("  chainable off another call.");
    println!();
    text("  Matching is done by the element's expanded name (namespace URI + local");
    text("  name), so a registered prefix resolves an element correctly even when the");
    text("  source document used a different prefix or a default (unprefixed) xmlns=.");
    println!();
    text("  res.xml_ns(\"soap\", \"http://schemas.xmlsoap.org/soap/envelope/\")");
    text("  res.xml_ns(\"user\", \"https://api.example.com/users\")");
    text("  assert(res.xml(\"/soap:Envelope/soap:Body/user:GetUserResponse/user:User/user:Id\") == \"123\")");
    println!();
    text("  Re-registering a prefix replaces its URI (last registration wins). An");
    text("  unqualified path segment always matches by local name only.");
    section("ERRORS");
    text("  response body is not valid XML         Applies to every xml_* method,");
    text("                                          including xml_exists and xml_count —");
    text("                                          an empty/malformed body is a body-");
    text("                                          level error, not a \"not found\" case");
    text("  invalid xml path '...'                 Path does not follow the syntax rules");
    text("  xml path '...' not found               Path exists check failed in xml()");
    text("  unknown xml namespace prefix '...'     prefix:tag used without xml_ns() first");
    text("  xml attribute '...' not found at '...' xml_attr() found the element but not");
    text("                                          the attribute");
    text("  xml_exists()/xml_count() return false/0 on a missing path — not an error");
    section("SYNTAX");
    text("  res.xml(\"path\")                 Text of first match (error if missing)");
    text("  res.xml_all(\"path\")             Array of text for every match");
    text("  res.xml_attr(\"path\", \"attr\")    Attribute of first match (error if missing)");
    text("  res.xml_attr_all(\"path\", \"attr\")  Attribute of every match (\"\" where absent)");
    text("  res.xml_exists(\"path\")          True when path exists");
    text("  res.xml_count(\"path\")           Number of matches");
    text("  res.xml_ns(\"prefix\", \"uri\")     Register a namespace prefix (named var only)");
    section("EXAMPLE");
    text("  def m as mock(GET, \"https://api.example.com/users/1\")");
    text("    .header(\"Content-Type\", \"application/xml\")");
    text("    .body_from(\"user.xml\")   // <user id=\"1\"><name>Marcelo</name></user>");
    text("    .reply(200)");
    println!();
    text("  def res as response(");
    text("    request(GET)");
    text("      .path(\"https://api.example.com/users/1\")");
    text("      .with_mocks(m)");
    text("      .do()");
    text("  )");
    println!();
    text("  assert(res.xml(\"/user/name\") == \"Marcelo\")");
    text("  assert(res.xml_attr(\"/user\", \"id\") == \"1\")");
    text("  assert(res.xml_exists(\"/user/name\"))");
    text("  assert(not res.xml_exists(\"/user/email\"))");
    println!();
    text("  // Sending XML: .type(XML) sets Content-Type, or load a body from .xdef");
    text("  def name as string(\"Marcelo\")");
    text("  request(POST)");
    text("    .path(\"https://api.example.com/users\")");
    text("    .body_from(\"user.xdef\")   // Content-Type inferred as application/xml");
    text("    .with_var(name)");
    text("    .do()");
    section("SEE ALSO");
    text("  def help response  Full list of response methods");
    text("  def help body      .jdef/.tdef/.xdef request body templates");
    text("  def help assert    Global assert() builtin");
}

fn print_expect() {
    text("EXPECT");
    section("DESCRIPTION");
    text("  Asserts a condition on a response value using readable field names.");
    text("  If the predicate is false, execution aborts with a descriptive error message");
    text("  that includes the predicate text and the current response values.");
    text("  expect() returns the response, so calls can be chained.");
    println!();
    text("  Available fields inside the predicate:");
    text("    status         HTTP status code (integer)");
    text("    ok             True when status is 2xx (boolean)");
    text("    duration       Round-trip time in milliseconds (integer)");
    text("    size           Response body size in bytes (integer)");
    text("    body           Response body (string)");
    text("    content_type   Value of the Content-Type header (string)");
    section("SYNTAX");
    text("  res.expect(predicate)");
    text("  res.expect(predicate).expect(predicate)   // chainable");
    section("EXAMPLE");
    text("  def res as response(");
    text("    request(GET)");
    text("      .path(\"https://httpbingo.org/anything\")");
    text("      .do()");
    text("  )");
    println!();
    text("  res.expect(ok)");
    text("  res.expect(status == 200)");
    text("  res.expect(duration < 5000)");
    println!();
    text("  // Chainable");
    text("  res.expect(ok).expect(status == 200).expect(duration < 5000)");
    println!();
    text("  // Error message when a predicate fails:");
    text("  // error[expectation-failed]: expect(status == 201) failed: status=200, ok=true, duration=142ms");
    section("SEE ALSO");
    text("  def help assert    Global assert() builtin");
    text("  def help response  Full list of response methods");
}

fn print_params() {
    text("PARAMS  (alias: from_cmd_param, cmdparam)");
    section("DESCRIPTION");
    text("  Scripts can accept runtime parameters so they can be run against different");
    text("  data without editing the file. Pass values on the command line with");
    text("  --param KEY=VALUE (repeatable). Read them inside the script with the");
    text("  from_cmd_param() built-in function.");
    section("CLI USAGE");
    text("  def run script.def --param cpf=999.000.111-00 --param page=2");
    text("  def check script.def --param cpf=999.000.111-00");
    section("SYNTAX");
    text("  from_cmd_param(\"name\", default)   Read param; use default if not passed");
    text("  from_cmd_param(\"name\")            Read param; abort if not passed");
    println!();
    text("  The default value's type determines how the CLI string is parsed:");
    println!();
    text("  def cpf    as string(from_cmd_param(\"cpf\",    \"000.000.000-00\"))");
    text("  def count  as integer(from_cmd_param(\"count\",  0))");
    text("  def price  as float(from_cmd_param(\"price\",   9.99))");
    text("  def active as boolean(from_cmd_param(\"active\", false))");
    println!();
    text("  For datetime, pass a datetime default:");
    text("  def now as datetime");
    text("  def start as datetime(from_cmd_param(\"start\", now))");
    text("  // --param start=2026-01-15  or  --param start=2026-01-15T10:30:00+00:00");
    section("ERRORS");
    text("  If the param is missing and no default is given:");
    text("    error[missing-param]: required param 'cpf' not provided");
    text("      = hint: pass --param cpf=<value>");
    println!();
    text("  If the value cannot be parsed into the target type:");
    text("    error[runtime-error]: cannot parse param 'count' value \"batata\" as integer");
    section("EXAMPLE");
    text("  // create_user.def");
    text("  def cpf   as string(from_cmd_param(\"cpf\",  \"111.222.333-44\"))");
    text("  def name  as string(from_cmd_param(\"name\", \"Test User\"))");
    text("  def page  as integer(from_cmd_param(\"page\",  1))");
    println!();
    text("  def res as response(");
    text("    request(POST)");
    text("      .path(concat(\"https://api.example.com/users/\", cpf))");
    text("      .body_from(\"body/user.jdef\")");
    text("      .with_var(name)");
    text("      .with_var(page)");
    text("      .do()");
    text("  )");
    println!();
    text("  assert(res.ok())");
    println!();
    text("  // Run: def run create_user.def --param cpf=999.000.111-00 --param name=\"João\"");
    section("SEE ALSO");
    text("  def help request   Request builder methods including with_var");
    text("  def help inspect   Debug requests and responses at runtime");
}

fn print_inspect() {
    text("INSPECT");
    section("DESCRIPTION");
    text("  inspect() prints the full details of a request or response to stdout.");
    text("  Both methods return self, so they can be placed inline without breaking");
    text("  a chain. Use them to debug unexpected behaviour without adding extra");
    text("  variables or print statements.");
    section("REQUEST — call before .do()");
    text("  request.inspect() prints:");
    text("    method and URL, headers, query parameters, body, template vars,");
    text("    retry count and backoff strategy, timeout.");
    println!();
    text("  request(POST)");
    text("    .path(url)");
    text("    .header(tuple(\"Authorization\", \"Bearer token\"))");
    text("    .body_from(\"post.jdef\")");
    text("    .with_var(title)");
    text("    .inspect()   // <-- here, before .do()");
    text("    .do()");
    println!();
    text("  Output:");
    text("    [inspect] POST https://api.example.com/posts");
    text("      headers:");
    text("        Authorization: Bearer token");
    text("        Content-Type: application/json");
    text("      body:");
    text("        {\"title\": \"DefLang post\"}");
    text("      vars:");
    text("        title: DefLang post");
    section("RESPONSE — call on a response value");
    text("  response.inspect() prints:");
    text("    status code, ok/error label, duration, headers, body.");
    println!();
    text("  res.inspect()");
    println!();
    text("  Output:");
    text("    [inspect] 201 (ok, 142ms)");
    text("      headers:");
    text("        content-type: application/json");
    text("      body:");
    text("        {\"id\": 101}");
    println!();
    text("  Because inspect() returns the response, it can be chained:");
    text("  res.inspect().expect(ok).expect(status == 201)");
    section("EXAMPLE");
    text("  def res as response(");
    text("    request(GET)");
    text("      .path(\"https://jsonplaceholder.typicode.com/posts/1\")");
    text("      .inspect()");
    text("      .do()");
    text("  )");
    println!();
    text("  res.inspect()");
    println!();
    text("  assert(res.ok())");
    section("SEE ALSO");
    text("  def help request   Full list of request builder methods");
    text("  def help response  Full list of response methods");
    text("  def help expect    Assert response conditions with readable error messages");
}

fn print_snapshot() {
    text("SNAPSHOT");
    section("DESCRIPTION");
    text("  A snapshot is a recorded response (status, headers, body) stored as files");
    text("  in snapshots/ next to the script. Record it once from the real API, then");
    text("  replay it offline, serve it from a mock, or check later responses against");
    text("  its structure with assert_snapshot().");
    section("SYNTAX");
    text("  request(METHOD).path(url)...snapshot().do()            record (live call)");
    text("  request(METHOD).path(url)...mock_with_snapshot().do()  replay, or record once");
    text("  .snapshot(\"name\") / .mock_with_snapshot(\"name\")       choose the name");
    text("  res.assert_snapshot()                                  compare structure");
    text("  res.assert_snapshot(\"$.updated_at\", \"$.items[*].id\")  ...ignoring paths");
    text("  mock(GET, url).from_snapshot()                         serve a recording");
    section("NAMES");
    text("  Stable: method + host + path + query parameters (sorted), no timestamp.");
    text("    GET https://api.example.com/users?page=2  →  get-api-example-com-users-page-2");
    text("  Use .snapshot(\"name\") when two requests differ only by body or headers.");
    text("  Names may use letters, digits, '-', '_' and '.'.");
    section("FILES");
    text("  snapshots/{name}.sdef   Status code");
    text("  snapshots/{name}.hdef   Headers");
    text("  snapshots/{name}.jdef   Body, JSON");
    text("  snapshots/{name}.xdef   Body, XML");
    text("  snapshots/{name}.html   Body, HTML");
    text("  snapshots/{name}.tdef   Body, anything else");
    section("RECORDING AND UPDATING");
    text("  .snapshot()             Always calls the API; saves the response if no");
    text("                          snapshot exists yet. Never compares.");
    text("  .mock_with_snapshot()   Replays an existing snapshot without any network");
    text("                          call; otherwise calls the API and saves it.");
    text("  def run --update-snapshots");
    text("                          Both re-record, overwriting existing snapshots, and");
    text("                          assert_snapshot() saves the response instead of");
    text("                          comparing. Review the changed files before committing.");
    text("  def check               Never writes; existing snapshots answer requests.");
    section("ASSERT SNAPSHOT");
    text("  Status must match exactly. Then, by body type:");
    text("    JSON   Field names and value types must match; values may change. Every");
    text("           array element is checked (extra elements against the last one).");
    text("    XML    Element names, nesting and attribute names must match; text and");
    text("           attribute values may change.");
    text("    HTML / text   Only the presence of a body is checked.");
    println!();
    text("  Arguments are paths to ignore — JSON paths for JSON bodies, XML paths for");
    text("  XML bodies. [*] matches every array element / repeated element, * any");
    text("  field name, @name an XML attribute:");
    text("    res.assert_snapshot(\"$.updated_at\", \"$.items[*].created_at\")");
    text("    res.assert_snapshot(\"/user/updated\", \"/user/@version\", \"/items/item[*]/price\")");
    println!();
    text("  A failure lists every difference:");
    text("    assert_snapshot failed for snapshots/get-api-example-com-users-1:");
    text("      $.id: expected number, got string");
    text("      $.email: missing field \"email\"");
    section("EXAMPLE");
    text("  def res as response(");
    text("    request(GET)");
    text("      .path(\"https://api.example.com/users\")");
    text("      .query_string(\"page\", 2)");
    text("      .mock_with_snapshot()        // snapshots/get-api-example-com-users-page-2.*");
    text("      .do()");
    text("  )");
    text("  res.assert_snapshot(\"$.generated_at\")");
}

fn print_const() {
    text("CONST");
    section("DESCRIPTION");
    text("  The const modifier makes a variable immutable after definition.");
    text("  Any attempt to reassign it — including compound operators (+=, -=)");
    text("  and mutation methods (push, datetime setters) — stops the script");
    text("  with a clear runtime error.");
    println!();
    text("  const applies to all basic types: integer, float, string, boolean,");
    text("  array, tuple, and datetime.");
    section("SYNTAX");
    text("  def name as const <type>(<value>)");
    println!();
    text("  def max_retries  as const integer(3)");
    text("  def pi           as const float(3.14159)");
    text("  def app_name     as const string(\"DefLang\")");
    text("  def debug_mode   as const boolean(false)");
    text("  def allowed      as const array(\"GET\", \"POST\")");
    text("  def content_type as const tuple(\"Content-Type\", \"application/json\")");
    text("  def frozen_date  as const datetime");
    section("SCOPE");
    text("  const is scoped. An outer const can be shadowed by a mutable inner");
    text("  binding, and vice versa — they are independent bindings.");
    println!();
    text("  def x as const integer(1)");
    text("  if true (");
    text("    def x as integer(99)   // new mutable binding in this scope");
    text("    x = 50                 // ok — modifies the inner x");
    text("  )");
    text("  // x = 2  // would fail — outer x is still const");
    section("ERRORS");
    text("  cannot assign to const variable 'x'");
    text("  cannot call push() on const array 'items'");
    text("  cannot call 'day()' on const datetime 'epoch'");
    section("SEE ALSO");
    text("  def help integer   integer type and operators");
    text("  def help float     float type and operators");
    text("  def help string    string type and methods");
    text("  def help boolean   boolean type and operators");
    text("  def help array     array type and methods");
    text("  def help tuple     tuple type and methods");
    text("  def help datetime  datetime type and methods");
}

fn print_file() {
    text("FILE  (aliases: files, text_files)");
    section("DESCRIPTION");
    text("  Read, write, and append text files. The mode is fixed at declaration.");
    text("  Relative paths are resolved from the directory of the running .def file.");
    text("  A file must be opened before reading or writing and closed when done;");
    text("  close() always flushes. Under def check, READ still reads the real file,");
    text("  but WRITE and APPEND are stubbed: nothing is created or written.");
    section("SYNTAX");
    text("  def f as file(READ).path(\"data.txt\")      // existing file");
    text("  def f as file(WRITE).path(\"out.txt\")      // create or truncate");
    text("  def f as file(APPEND).path(\"log.txt\")     // create if absent, write at end");
    section("METHODS");
    text("  open()        Open the file; error if already open or the path is missing");
    text("  close()       Flush buffered data and close the file");
    text("  read_line()   Read one line (READ), without the trailing newline");
    text("  read_all()    Read the rest of the file as one string (READ)");
    text("  eof()         True when there is nothing left to read (READ)");
    text("  write(text)   Write a string, buffered (WRITE / APPEND)");
    text("  flush()       Write buffered data to disk without closing (WRITE / APPEND)");
    section("EXAMPLE");
    text("  def out as file(WRITE).path(\"report.txt\")");
    text("  out.open()");
    text("  out.write(\"status: ok\\n\")");
    text("  out.close()");
    println!();
    text("  def src as file(READ).path(\"report.txt\")");
    text("  src.open()");
    text("  while not src.eof() do (");
    text("    print(src.read_line())");
    text("  )");
    text("  src.close()");
}

fn print_null() {
    text("NULL");
    section("DESCRIPTION");
    text("  null is the no-value literal. A JSON null read with res.json(...) is null,");
    text("  which is different from a missing path (json() errors, json_exists() is");
    text("  false). null is only equal to null. Typed variables can't hold null:");
    text("  compare with == null before storing a value that may be null.");
    text("  Earlier versions printed this value as nil; nil is not a keyword.");
    section("SYNTAX");
    text("  value == null");
    text("  value != null");
    text("  match value ( null => ..., _ => ... )");
    section("EXAMPLE");
    text("  def m as mock(GET, \"/users/1\").reply(200, \"\"\"{\"id\": 1, \"deleted_at\": null}\"\"\")");
    text("  def res as response(");
    text("    request(GET).path(\"https://api.example.com/users/1\").with_mocks(m).do()");
    text("  )");
    text("  assert(res.json(\"$.deleted_at\") == null)");
    text("  assert(res.json(\"$.id\") != null)");
    println!();
    text("  def state as string(match res.json(\"$.deleted_at\") (");
    text("    null => \"active\",");
    text("    _    => \"deleted\"");
    text("  ))");
}

fn print_tuple() {
    text("TUPLE");
    section("DESCRIPTION");
    text("  A key/value pair. The key must be a string; the value may be string,");
    text("  integer, float, or boolean. Tuples are the primary way to pass headers");
    text("  and query parameters to requests. Response headers are returned as tuples.");
    section("SYNTAX");
    text("  tuple(\"key\", value)");
    text("  def t as const tuple(\"key\", value)  // immutable — reassignment is a runtime error");
    section("METHODS");
    text("  key()     The key string");
    text("  value()   The associated value");
    section("EXAMPLE");
    text("  def age as tuple(\"Age\", 48)");
    println!();
    text("  assert(age.key()   == \"Age\")");
    text("  assert(age.value() == 48)");
    println!();
    text("  // Tuples as request headers");
    text("  request(GET)");
    text("    .path(\"https://httpbingo.org/get\")");
    text("    .header(tuple(\"Accept\", \"application/json\"))");
    text("    .header(tuple(\"Authorization\", \"Bearer token\"))");
    text("    .do()");
    println!();
    text("  // Tuples as query parameters");
    text("  request(GET)");
    text("    .path(\"https://httpbingo.org/get\")");
    text("    .query_string(tuple(\"page\", \"1\"))");
    text("    .query_string(tuple(\"per_page\", \"20\"))");
    text("    .do()");
    println!();
    text("  // Response headers are an array of tuples");
    text("  def res as response(request(GET).path(\"https://httpbingo.org/get\").do())");
    println!();
    text("  for h in res.headers() (");
    text("    print(\"{{h.key()}}: {{h.value()}}\")");
    text("  )");
}

fn print_form() {
    text("FORM");
    section("DESCRIPTION");
    text("  .form_from(path) loads HTML form fields from a .fdef file and encodes them");
    text("  as application/x-www-form-urlencoded in the request body.");
    text("  Field values are URL-encoded automatically. Template variable substitution");
    text("  is supported via with_var(...).");
    section("SYNTAX");
    text("  request(POST)");
    text("    .path(url)");
    text("    .form_from(\"path/to/form.fdef\")");
    text("    .with_var(variable)");
    text("    .do()");
    section("FILE FORMAT (.fdef)");
    text("  One field per line: key: value");
    text("  Lines starting with // or # are comments.");
    text("  {{variable}} placeholders are substituted via with_var(...).");
    println!();
    text("  // login.fdef");
    text("  username: {{username}}");
    text("  password: {{password}}");
    text("  remember_me: true");
    section("EXAMPLE");
    text("  def username as string(\"alice\")");
    text("  def password as string(\"s3cr3t\")");
    println!();
    text("  def res as response(");
    text("    request(POST)");
    text("      .path(\"https://example.com/login\")");
    text("      .form_from(\"login.fdef\")");
    text("      .with_var(username)");
    text("      .with_var(password)");
    text("      .do()");
    text("  )");
    println!();
    text("  assert(res.ok())");
    section("SEE ALSO");
    text("  def help request   Full list of request builder methods");
    text("  def help body      .jdef and .tdef body file formats");
}

fn print_html() {
    text("HTML");
    section("DESCRIPTION");
    text("  Three response methods support querying HTML bodies using CSS selectors.");
    text("  body_matches(pattern) tests the body against a regular expression.");
    section("METHODS");
    text("  body_matches(pattern)");
    text("      True when the response body matches the given regex pattern.");
    text("      Works on any body type — HTML, JSON, or plain text.");
    println!();
    text("  html(selector)");
    text("      Returns the trimmed text content of the first element matching the");
    text("      CSS selector. Returns an empty string when nothing matches.");
    println!();
    text("  html_all(selector)");
    text("      Returns an array of trimmed text content for all matching elements.");
    text("      Declare the target variable as array() and assign:");
    text("        def items as array()");
    text("        items = res.html_all(\"li\")");
    println!();
    text("  html_attr(selector, attribute)");
    text("      Returns the attribute value of the first matching element.");
    text("      Returns an empty string when the element or attribute is not found.");
    section("EXAMPLE");
    text("  def res as response(");
    text("    request(GET)");
    text("      .path(\"https://example.com/\")");
    text("      .do()");
    text("  )");
    println!();
    text("  // Regex match");
    text("  assert(res.body_matches(\"Welcome\"))");
    text("  assert(res.body_matches(\"<title>.+</title>\"))");
    println!();
    text("  // First matching element text");
    text("  def title as string(res.html(\"title\"))");
    text("  def hero  as string(res.html(\"h1.hero\"))");
    println!();
    text("  // All matching elements");
    text("  def links as array()");
    text("  links = res.html_all(\"nav a\")");
    println!();
    text("  // Attribute of first match");
    text("  def url as string(res.html_attr(\"a.source\", \"href\"))");
    section("SEE ALSO");
    text("  def help response   All response methods");
    text("  def help json       JSON path assertions");
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};
    use std::path::Path;

    use regex::Regex;

    const DOCS: &[(&str, &str)] = &[
        ("README.md", include_str!("../README.md")),
        ("llms.txt", include_str!("../llms.txt")),
        ("docs/cli.md", include_str!("../docs/cli.md")),
        ("docs/envvars.md", include_str!("../docs/envvars.md")),
        ("docs/imports.md", include_str!("../docs/imports.md")),
        ("docs/json.md", include_str!("../docs/json.md")),
        ("docs/language.md", include_str!("../docs/language.md")),
        ("docs/mocks.md", include_str!("../docs/mocks.md")),
        ("docs/params.md", include_str!("../docs/params.md")),
        ("docs/reference.md", include_str!("../docs/reference.md")),
        ("docs/requests.md", include_str!("../docs/requests.md")),
        ("docs/text_files.md", include_str!("../docs/text_files.md")),
        ("docs/xml.md", include_str!("../docs/xml.md")),
    ];

    /// This file without its tests.
    fn source() -> &'static str {
        include_str!("help.rs").split("#[cfg(test)]").next().unwrap()
    }

    /// The names `def help <name>` accepts, one list per topic.
    fn topics() -> Vec<Vec<String>> {
        let arm = Regex::new(r#"(?m)^        ("[a-z_]+"(?: \| "[a-z_]+")*) => "#).unwrap();
        arm.captures_iter(source())
            .map(|c| c[1].split(" | ").map(|name| name.trim_matches('"').to_string()).collect())
            .collect()
    }

    /// What a help function prints: (function name, text).
    fn pages() -> Vec<(String, String)> {
        let line = Regex::new(r#"(?m)^    (?:text|section)\("(.*)"\);$|^    (println!\(\);)$"#).unwrap();
        source()
            .split("\nfn print_")
            .skip(1)
            .map(|function| {
                let name = function.split('(').next().unwrap().to_string();
                let lines: Vec<_> = line
                    .captures_iter(function)
                    .map(|c| unescape(c.get(1).map_or("", |text| text.as_str())))
                    .collect();
                (name, lines.join("\n"))
            })
            .collect()
    }

    fn unescape(literal: &str) -> String {
        let mut text = String::new();
        let mut chars = literal.chars();
        while let Some(c) = chars.next() {
            text.push(match c {
                '\\' => match chars.next() {
                    Some('n') => '\n',
                    Some(escaped) => escaped,
                    None => '\\',
                },
                c => c,
            });
        }
        text
    }

    #[test]
    fn every_topic_and_alias_is_listed() {
        let index = source().split("text(\"Topics:\")").nth(1).unwrap();
        let (listed, aliases) = index.split_once("text(\"Aliases:\")").unwrap();
        let aliases = aliases.split("pub fn").next().unwrap();
        let cli_list = DOCS
            .iter()
            .find_map(|(_, text)| text.lines().find(|line| line.starts_with("Available topics:")))
            .expect("docs/cli.md lists the topics");
        for names in topics() {
            let topic = &names[0];
            assert!(cli_list.contains(&format!("`{topic}`")), "'{topic}' missing from docs/cli.md");
            assert!(
                topic == "about" || listed.contains(&format!("text(\"  {topic} ")),
                "'{topic}' missing from the topics of `def help`"
            );
            for alias in &names[1..] {
                let word = Regex::new(&format!(r"\b{alias}\b[^→\n]*→ {topic}\b")).unwrap();
                assert!(word.is_match(aliases), "alias '{alias}' of '{topic}' missing from `def help`");
            }
        }
    }

    #[test]
    fn every_topic_mentioned_exists() {
        let known: HashSet<String> = topics().into_iter().flatten().collect();
        let mention = Regex::new(r"\bdef help ([a-z_]+)").unwrap();
        for (file, text) in DOCS.iter().copied().chain([("src/help.rs", source())]) {
            for topic in mention.captures_iter(text).map(|c| c[1].to_string()) {
                assert!(known.contains(&topic), "{file} mentions 'def help {topic}', which doesn't exist");
            }
        }
    }

    /// The EXAMPLE of each topic must pass `def check`, apart from files that
    /// don't exist here.
    #[test]
    fn every_example_passes_check() {
        // Shell sessions, or scripts that are about files.
        let skipped = ["check", "server", "envvars", "file", "imported"];
        let heading = Regex::new(r"(?m)^[A-Z][A-Z ]+$").unwrap();
        let mut checked = 0;
        for (name, page) in pages() {
            let Some((_, rest)) = page.split_once("\nEXAMPLE\n") else { continue };
            if skipped.contains(&name.as_str()) {
                continue;
            }
            let example = heading.split(rest).next().unwrap();
            let report = crate::checker::check_source(example, Path::new("."), "example.def", HashMap::new());
            let errors: Vec<_> = report
                .diagnostics
                .iter()
                .filter(|d| !d.message.contains("failed to read"))
                .map(|d| d.render(Some(example), false))
                .collect();
            assert!(errors.is_empty(), "the example of 'def help {name}' fails:\n{}", errors.join("\n\n"));
            checked += 1;
        }
        assert!(checked > 20, "only {checked} examples found");
    }

    /// Errors are shown as `error[code]: message`.
    #[test]
    fn errors_are_quoted_in_their_current_form() {
        let old = Regex::new(r"(?:runtime|lexer|parser|request) error: ").unwrap();
        for (file, text) in DOCS.iter().copied().chain([("src/help.rs", source())]) {
            assert!(!old.is_match(text), "{file} quotes an error in the old form: {:?}", old.find(text));
        }
    }
}
