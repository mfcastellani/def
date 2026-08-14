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
