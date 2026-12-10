use super::*;

fn write_script(path: &str) -> String {
    format!(
        "def f as file(WRITE).path(\"{path}\")\n\
         f.open()\n\
         f.write(\"hello\\n\")\n\
         f.close()"
    )
}

#[test]
fn dry_run_write_does_not_create_file() {
    let dir = temp_dir();
    let script = write_script("output.txt");
    let mut lexer = Lexer::new(&script);
    let tokens = lexer.tokenize().unwrap();
    let program = Parser::new(tokens).parse_program().unwrap();

    Interpreter::with_base_dir(dir.clone())
        .with_dry_run(true)
        .interpret(&program)
        .unwrap();

    assert!(!dir.join("output.txt").exists());
}

#[test]
fn write_creates_file_when_not_dry_run() {
    let dir = temp_dir();
    let script = write_script("output.txt");
    let mut lexer = Lexer::new(&script);
    let tokens = lexer.tokenize().unwrap();
    let program = Parser::new(tokens).parse_program().unwrap();

    Interpreter::with_base_dir(dir.clone())
        .interpret(&program)
        .unwrap();

    assert_eq!(
        fs::read_to_string(dir.join("output.txt")).unwrap(),
        "hello\n"
    );
}

#[test]
fn dry_run_append_does_not_create_file() {
    let dir = temp_dir();
    let script = "def f as file(APPEND).path(\"log.txt\")\n\
                  f.open()\n\
                  f.write(\"entry\\n\")\n\
                  f.flush()\n\
                  f.close()";
    let mut lexer = Lexer::new(script);
    let tokens = lexer.tokenize().unwrap();
    let program = Parser::new(tokens).parse_program().unwrap();

    Interpreter::with_base_dir(dir.clone())
        .with_dry_run(true)
        .interpret(&program)
        .unwrap();

    assert!(!dir.join("log.txt").exists());
}

#[test]
fn dry_run_read_still_reads_real_file() {
    let dir = temp_dir();
    fs::write(dir.join("data.txt"), "line one\n").unwrap();
    let script = "def f as file(READ).path(\"data.txt\")\n\
                  f.open()\n\
                  def content as string(f.read_all())\n\
                  f.close()\n\
                  assert(content == \"line one\\n\")";
    let mut lexer = Lexer::new(script);
    let tokens = lexer.tokenize().unwrap();
    let program = Parser::new(tokens).parse_program().unwrap();

    Interpreter::with_base_dir(dir.clone())
        .with_dry_run(true)
        .interpret(&program)
        .unwrap();
}

// ── eof() looks ahead ─────────────────────────────────────────────────────────

fn read_loop_lines(content: &str) -> Value {
    let dir = temp_dir();
    fs::write(dir.join("in.txt"), content).unwrap();
    let interpreter = interpreter_after(
        "def f as file(READ).path(\"in.txt\")\n\
         def lines as array\n\
         f.open()\n\
         while not f.eof() do (\n\
           lines.push(f.read_line())\n\
         )\n\
         f.close()",
        &dir,
    );
    interpreter.variables.get("lines").cloned().unwrap()
}

#[test]
fn eof_read_loop_has_no_trailing_empty_line() {
    assert_eq!(
        read_loop_lines("one\ntwo\n"),
        Value::Array(vec![Value::String("one".into()), Value::String("two".into())])
    );
}

#[test]
fn eof_read_loop_handles_missing_final_newline_and_empty_file() {
    assert_eq!(
        read_loop_lines("one\ntwo"),
        Value::Array(vec![Value::String("one".into()), Value::String("two".into())])
    );
    assert_eq!(read_loop_lines(""), Value::Array(vec![]));
}

#[test]
fn read_line_at_eof_returns_empty_string() {
    let dir = temp_dir();
    fs::write(dir.join("in.txt"), "only\n").unwrap();
    let value = run_with_base_dir(
        "def f as file(READ).path(\"in.txt\")\n\
         f.open()\n\
         assert(f.read_line() == \"only\")\n\
         assert(f.eof())\n\
         assert(f.read_line() == \"\")",
        dir.to_str().unwrap(),
    );
    assert_eq!(value, Value::Boolean(true));
}
