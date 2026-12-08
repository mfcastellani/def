use crate::error::{DefError, DefResult};

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Def,
    As,
    Const,
    Function,
    Imported,
    EnvVars,
    Match,
    For,
    In,
    While,
    Do,
    DotDot,
    If,
    Else,
    And,
    Or,
    Not,
    TypeInteger,
    TypeFloat,
    TypeString,
    TypeBoolean,
    TypeArray,
    TypeTuple,
    TypeDateTime,
    TypeRequest,
    TypeMock,
    TypeFile,
    Identifier(String),
    Integer(i64),
    Float(f64),
    String(String),
    Boolean(bool),
    /// The `null` literal.
    Null,
    /// A string literal containing `{{expression}}` placeholders, split into
    /// literal text and placeholder source. Parsed into
    /// `Expression::Interpolated` by the parser.
    Template(Vec<TemplatePart>),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Equal,
    PlusEqual,
    MinusEqual,
    EqualEqual,
    BangEqual,
    Greater,
    GreaterEqual,
    Less,
    LessEqual,
    FatArrow,
    Dot,
    LeftBracket,
    RightBracket,
    LeftParen,
    RightParen,
    Comma,
    Newline,
    Eof,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TemplatePart {
    Literal(String),
    /// Source text between `{{` and `}}`, trimmed.
    Code(String),
}

/// Stand-in for an escaped `\{` while a string is being read, so it is never
/// taken as the start of a `{{` placeholder. Restored to `{` afterwards.
const ESCAPED_BRACE: char = '\u{E000}';

/// Source-level spelling of a token, used in parser error messages
/// ("found ')'" rather than the Rust-internal "found RightParen").
impl std::fmt::Display for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Token::Def => "'def'",
            Token::As => "'as'",
            Token::Const => "'const'",
            Token::Function => "'function'",
            Token::Imported => "'imported'",
            Token::EnvVars => "'envvars'",
            Token::Match => "'match'",
            Token::For => "'for'",
            Token::In => "'in'",
            Token::While => "'while'",
            Token::Do => "'do'",
            Token::DotDot => "'..'",
            Token::If => "'if'",
            Token::Else => "'else'",
            Token::And => "'and'",
            Token::Or => "'or'",
            Token::Not => "'not'",
            Token::TypeInteger => "'integer'",
            Token::TypeFloat => "'float'",
            Token::TypeString => "'string'",
            Token::TypeBoolean => "'boolean'",
            Token::TypeArray => "'array'",
            Token::TypeTuple => "'tuple'",
            Token::TypeDateTime => "'datetime'",
            Token::TypeRequest => "'request'",
            Token::TypeMock => "'mock'",
            Token::TypeFile => "'file'",
            Token::Identifier(name) => return write!(f, "identifier '{name}'"),
            Token::Integer(value) => return write!(f, "integer {value}"),
            Token::Float(value) => return write!(f, "float {value}"),
            Token::String(value) => return write!(f, "string {value:?}"),
            Token::Boolean(value) => return write!(f, "'{value}'"),
            Token::Template(_) => "interpolated string",
            Token::Null => "'null'",
            Token::Plus => "'+'",
            Token::Minus => "'-'",
            Token::Star => "'*'",
            Token::Slash => "'/'",
            Token::Percent => "'%'",
            Token::Equal => "'='",
            Token::PlusEqual => "'+='",
            Token::MinusEqual => "'-='",
            Token::EqualEqual => "'=='",
            Token::BangEqual => "'!='",
            Token::Greater => "'>'",
            Token::GreaterEqual => "'>='",
            Token::Less => "'<'",
            Token::LessEqual => "'<='",
            Token::FatArrow => "'=>'",
            Token::Dot => "'.'",
            Token::LeftBracket => "'['",
            Token::RightBracket => "']'",
            Token::LeftParen => "'('",
            Token::RightParen => "')'",
            Token::Comma => "','",
            Token::Newline => "end of line",
            Token::Eof => "end of file",
        };
        f.write_str(text)
    }
}

pub struct Lexer {
    input: Vec<char>,
    position: usize,
    line: usize,
}

impl Lexer {
    pub fn new(input: &str) -> Self {
        Self {
            input: input.chars().collect(),
            position: 0,
            line: 1,
        }
    }

    pub fn tokenize(&mut self) -> DefResult<Vec<(Token, usize)>> {
        let mut tokens = Vec::new();

        while let Some(ch) = self.peek() {
            let line = self.line;
            match ch {
                ' ' | '\t' | '\r' => {
                    self.advance();
                }
                '\n' => {
                    self.advance();
                    self.line += 1;
                    tokens.push((Token::Newline, line));
                }
                '+' => {
                    if self.peek_next() == Some('=') {
                        self.advance();
                        self.advance();
                        tokens.push((Token::PlusEqual, line));
                    } else {
                        self.advance();
                        tokens.push((Token::Plus, line));
                    }
                }
                '-' => {
                    if self.peek_next() == Some('=') {
                        self.advance();
                        self.advance();
                        tokens.push((Token::MinusEqual, line));
                    } else {
                        self.advance();
                        tokens.push((Token::Minus, line));
                    }
                }
                '*' => {
                    self.advance();
                    tokens.push((Token::Star, line));
                }
                '%' => {
                    self.advance();
                    tokens.push((Token::Percent, line));
                }
                '/' => {
                    if self.peek_next() == Some('/') {
                        self.skip_comment();
                    } else {
                        self.advance();
                        tokens.push((Token::Slash, line));
                    }
                }
                '=' => {
                    if self.peek_next() == Some('>') {
                        self.advance();
                        self.advance();
                        tokens.push((Token::FatArrow, line));
                    } else if self.peek_next() == Some('=') {
                        self.advance();
                        self.advance();
                        tokens.push((Token::EqualEqual, line));
                    } else {
                        self.advance();
                        tokens.push((Token::Equal, line));
                    }
                }
                '!' => {
                    if self.peek_next() == Some('=') {
                        self.advance();
                        self.advance();
                        tokens.push((Token::BangEqual, line));
                    } else {
                        return Err(DefError::Lex(format!(
                            "unexpected character '!' at line {line}"
                        )));
                    }
                }
                '>' => {
                    if self.peek_next() == Some('=') {
                        self.advance();
                        self.advance();
                        tokens.push((Token::GreaterEqual, line));
                    } else {
                        self.advance();
                        tokens.push((Token::Greater, line));
                    }
                }
                '<' => {
                    if self.peek_next() == Some('=') {
                        self.advance();
                        self.advance();
                        tokens.push((Token::LessEqual, line));
                    } else {
                        self.advance();
                        tokens.push((Token::Less, line));
                    }
                }
                '(' => {
                    self.advance();
                    tokens.push((Token::LeftParen, line));
                }
                '[' => {
                    self.advance();
                    tokens.push((Token::LeftBracket, line));
                }
                ']' => {
                    self.advance();
                    tokens.push((Token::RightBracket, line));
                }
                ')' => {
                    self.advance();
                    tokens.push((Token::RightParen, line));
                }
                ',' => {
                    self.advance();
                    tokens.push((Token::Comma, line));
                }
                '.' => {
                    self.advance();
                    if self.peek() == Some('.') {
                        self.advance();
                        tokens.push((Token::DotDot, line));
                    } else {
                        tokens.push((Token::Dot, line));
                    }
                }
                '"' => {
                    if self.peek_next() == Some('"') && self.peek_offset(2) == Some('"') {
                        self.advance(); self.advance(); self.advance();
                        tokens.push((self.read_multiline_string(line)?, line));
                    } else {
                        tokens.push((self.read_string(line)?, line));
                    }
                }
                ch if ch.is_ascii_digit() => tokens.push((self.read_numeric_literal()?, line)),
                ch if is_identifier_start(ch) => tokens.push((self.read_identifier(), line)),
                other => {
                    return Err(DefError::Lex(format!(
                        "unexpected character '{other}' at line {line}"
                    )));
                }
            }
        }

        tokens.push((Token::Eof, self.line));
        Ok(tokens)
    }

    fn read_multiline_string(&mut self, start_line: usize) -> DefResult<Token> {
        let mut value = String::new();

        loop {
            match self.peek() {
                None => {
                    return Err(DefError::Lex(format!(
                        "unterminated multiline string literal starting at line {start_line}"
                    )));
                }
                Some('"') if self.peek_next() == Some('"') && self.peek_offset(2) == Some('"') => {
                    self.advance();
                    self.advance();
                    self.advance();
                    break;
                }
                Some('\r') => {
                    self.advance();
                }
                Some('\n') => {
                    self.line += 1;
                    value.push('\n');
                    self.advance();
                }
                Some('\\') if self.peek_next() == Some('{') => {
                    value.push(ESCAPED_BRACE);
                    self.advance();
                    self.advance();
                }
                Some(ch) => {
                    value.push(ch);
                    self.advance();
                }
            }
        }

        string_token(process_multiline_string(value), start_line)
    }

    fn read_string(&mut self, start_line: usize) -> DefResult<Token> {
        self.advance();
        let mut value = String::new();

        while let Some(ch) = self.peek() {
            if ch == '"' {
                self.advance();
                return string_token(value, start_line);
            }
            if ch == '\\' {
                self.advance();
                match self.peek() {
                    Some('n') => { value.push('\n'); self.advance(); }
                    Some('t') => { value.push('\t'); self.advance(); }
                    Some('r') => { value.push('\r'); self.advance(); }
                    Some('\\') => { value.push('\\'); self.advance(); }
                    Some('"') => { value.push('"'); self.advance(); }
                    Some('{') => { value.push(ESCAPED_BRACE); self.advance(); }
                    Some(ch) => { value.push('\\'); value.push(ch); self.advance(); }
                    None => return Err(DefError::Lex(format!(
                        "unterminated string literal at line {start_line}"
                    ))),
                }
                continue;
            }
            value.push(ch);
            self.advance();
        }

        Err(DefError::Lex(format!(
            "unterminated string literal at line {start_line}"
        )))
    }

    fn read_numeric_literal(&mut self) -> DefResult<Token> {
        let start = self.position;
        let mut seen_dot = false;

        while let Some(ch) = self.peek() {
            if ch == '.' && !seen_dot && self.peek_next() != Some('.') {
                seen_dot = true;
                self.advance();
            } else if ch.is_ascii_digit() {
                self.advance();
            } else {
                break;
            }
        }

        let text: String = self.input[start..self.position].iter().collect();
        if seen_dot {
            let value = text
                .parse::<f64>()
                .map_err(|_| DefError::Lex(format!("invalid float literal '{text}'")))?;
            Ok(Token::Float(value))
        } else {
            let value = text
                .parse::<i64>()
                .map_err(|_| DefError::Lex(format!("invalid integer literal '{text}'")))?;
            Ok(Token::Integer(value))
        }
    }

    fn read_identifier(&mut self) -> Token {
        let start = self.position;

        while let Some(ch) = self.peek() {
            if is_identifier_part(ch) {
                self.advance();
            } else {
                break;
            }
        }

        let text: String = self.input[start..self.position].iter().collect();
        match text.as_str() {
            "def" => Token::Def,
            "as" => Token::As,
            "const" => Token::Const,
            "function" => Token::Function,
            "imported" => Token::Imported,
            "envvars" => Token::EnvVars,
            "match" => Token::Match,
            "for" => Token::For,
            "in" => Token::In,
            "while" => Token::While,
            "do" => Token::Do,
            "if" => Token::If,
            "else" => Token::Else,
            "and" => Token::And,
            "or" => Token::Or,
            "not" => Token::Not,
            "integer" => Token::TypeInteger,
            "float" => Token::TypeFloat,
            "string" => Token::TypeString,
            "boolean" => Token::TypeBoolean,
            "array" => Token::TypeArray,
            "tuple" => Token::TypeTuple,
            "datetime" => Token::TypeDateTime,
            "request" => Token::TypeRequest,
            "mock" => Token::TypeMock,
            "file" => Token::TypeFile,
            "true" => Token::Boolean(true),
            "false" => Token::Boolean(false),
            "null" => Token::Null,
            _ => Token::Identifier(text),
        }
    }

    fn peek(&self) -> Option<char> {
        self.input.get(self.position).copied()
    }

    fn peek_next(&self) -> Option<char> {
        self.input.get(self.position + 1).copied()
    }

    fn peek_offset(&self, offset: usize) -> Option<char> {
        self.input.get(self.position + offset).copied()
    }

    fn advance(&mut self) {
        self.position += 1;
    }

    fn skip_comment(&mut self) {
        while let Some(ch) = self.peek() {
            if ch == '\n' {
                break;
            }
            self.advance();
        }
    }
}

/// Builds the token for a string literal whose escapes are already processed:
/// a plain `Token::String`, or a `Token::Template` when it has `{{...}}`
/// placeholders. `\{` (marked with `ESCAPED_BRACE`) is a literal `{`.
fn string_token(value: String, line: usize) -> DefResult<Token> {
    let restore = |text: &str| text.replace(ESCAPED_BRACE, "{");

    if !value.contains("{{") {
        return Ok(Token::String(restore(&value)));
    }

    let mut parts = Vec::new();
    let mut remaining = value.as_str();
    while let Some(open) = remaining.find("{{") {
        if open > 0 {
            parts.push(TemplatePart::Literal(restore(&remaining[..open])));
        }
        let after_open = &remaining[open + 2..];
        let Some(close) = after_open.find("}}") else {
            return Err(DefError::Lex(format!(
                "unclosed '{{{{' in string literal at line {line} — \
                 close it with '}}}}', or write \\{{{{ for a literal '{{{{'"
            )));
        };
        let code = after_open[..close].trim();
        if code.is_empty() {
            return Err(DefError::Lex(format!(
                "empty '{{{{}}}}' placeholder in string literal at line {line}"
            )));
        }
        parts.push(TemplatePart::Code(restore(code)));
        remaining = &after_open[close + 2..];
    }
    if !remaining.is_empty() {
        parts.push(TemplatePart::Literal(restore(remaining)));
    }
    Ok(Token::Template(parts))
}

fn process_multiline_string(raw: String) -> String {
    // Strip the leading newline that typically follows the opening """
    let s = raw.strip_prefix('\n').unwrap_or(&raw);

    let lines: Vec<&str> = s.split('\n').collect();

    // Determine content lines: exclude the last line if it's all whitespace
    // (it's the indentation before the closing """)
    let (content_lines, trailing_indent) = match lines.last() {
        Some(last) if last.chars().all(char::is_whitespace) => {
            (&lines[..lines.len() - 1], *last)
        }
        _ => (&lines[..], ""),
    };

    // Common indentation = minimum leading-whitespace count among non-empty content lines.
    // If the closing """ is indented, also factor that in so content dedents accordingly.
    let closing_indent = trailing_indent.len();
    let content_indent = content_lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start_matches(|c: char| c == ' ' || c == '\t').len())
        .min()
        .unwrap_or(0);
    let strip = content_indent.min(closing_indent.max(content_indent));

    // Strip common indent from each content line
    let stripped: Vec<&str> = content_lines
        .iter()
        .map(|l| if l.len() >= strip { &l[strip..] } else { l.trim_start() })
        .collect();

    stripped.join("\n")
}

fn is_identifier_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_'
}

fn is_identifier_part(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokenize(input: &str) -> Vec<Token> {
        Lexer::new(input)
            .tokenize()
            .unwrap()
            .into_iter()
            .map(|(t, _)| t)
            .collect()
    }

    #[test]
    fn lexes_integer_variable_definition() {
        assert_eq!(
            tokenize("def i as integer"),
            vec![
                Token::Def,
                Token::Identifier("i".to_string()),
                Token::As,
                Token::TypeInteger,
                Token::Eof
            ]
        );
    }

    #[test]
    fn lexes_arithmetic_expression() {
        assert_eq!(
            tokenize("1 + 2"),
            vec![
                Token::Integer(1),
                Token::Plus,
                Token::Integer(2),
                Token::Eof
            ]
        );
    }

    #[test]
    fn lexes_float_type_and_literal() {
        assert_eq!(
            tokenize("def price as float(10.5)"),
            vec![
                Token::Def,
                Token::Identifier("price".to_string()),
                Token::As,
                Token::TypeFloat,
                Token::LeftParen,
                Token::Float(10.5),
                Token::RightParen,
                Token::Eof
            ]
        );
    }

    #[test]
    fn lexes_boolean_variable_definition_and_literal() {
        assert_eq!(
            tokenize("def ok as boolean\ntrue"),
            vec![
                Token::Def,
                Token::Identifier("ok".to_string()),
                Token::As,
                Token::TypeBoolean,
                Token::Newline,
                Token::Boolean(true),
                Token::Eof
            ]
        );
    }

    #[test]
    fn lexes_datetime_variable_definition() {
        assert_eq!(
            tokenize("def now as datetime"),
            vec![
                Token::Def,
                Token::Identifier("now".to_string()),
                Token::As,
                Token::TypeDateTime,
                Token::Eof,
            ]
        );
    }

    #[test]
    fn lexes_assignment() {
        assert_eq!(
            tokenize("a = 10"),
            vec![
                Token::Identifier("a".to_string()),
                Token::Equal,
                Token::Integer(10),
                Token::Eof
            ]
        );
    }

    #[test]
    fn lexes_compound_and_equality_operators() {
        assert_eq!(
            tokenize("a += 10\nb -= 2\na == b\na != b\na > b\na >= b\na < b\na <= b"),
            vec![
                Token::Identifier("a".to_string()),
                Token::PlusEqual,
                Token::Integer(10),
                Token::Newline,
                Token::Identifier("b".to_string()),
                Token::MinusEqual,
                Token::Integer(2),
                Token::Newline,
                Token::Identifier("a".to_string()),
                Token::EqualEqual,
                Token::Identifier("b".to_string()),
                Token::Newline,
                Token::Identifier("a".to_string()),
                Token::BangEqual,
                Token::Identifier("b".to_string()),
                Token::Newline,
                Token::Identifier("a".to_string()),
                Token::Greater,
                Token::Identifier("b".to_string()),
                Token::Newline,
                Token::Identifier("a".to_string()),
                Token::GreaterEqual,
                Token::Identifier("b".to_string()),
                Token::Newline,
                Token::Identifier("a".to_string()),
                Token::Less,
                Token::Identifier("b".to_string()),
                Token::Newline,
                Token::Identifier("a".to_string()),
                Token::LessEqual,
                Token::Identifier("b".to_string()),
                Token::Eof
            ]
        );
    }

    #[test]
    fn lexes_boolean_operators() {
        assert_eq!(
            tokenize("not true and false or true"),
            vec![
                Token::Not,
                Token::Boolean(true),
                Token::And,
                Token::Boolean(false),
                Token::Or,
                Token::Boolean(true),
                Token::Eof
            ]
        );
    }

    #[test]
    fn ignores_comments_until_newline() {
        assert_eq!(
            tokenize("def a as integer // ignored\na = 10"),
            vec![
                Token::Def,
                Token::Identifier("a".to_string()),
                Token::As,
                Token::TypeInteger,
                Token::Newline,
                Token::Identifier("a".to_string()),
                Token::Equal,
                Token::Integer(10),
                Token::Eof
            ]
        );
    }

    #[test]
    fn lexes_match_expression() {
        assert_eq!(
            tokenize("match n (\n  1 => \"one\",\n  _ => \"other\"\n)"),
            vec![
                Token::Match,
                Token::Identifier("n".to_string()),
                Token::LeftParen,
                Token::Newline,
                Token::Integer(1),
                Token::FatArrow,
                Token::String("one".to_string()),
                Token::Comma,
                Token::Newline,
                Token::Identifier("_".to_string()),
                Token::FatArrow,
                Token::String("other".to_string()),
                Token::Newline,
                Token::RightParen,
                Token::Eof
            ]
        );
    }

    #[test]
    fn lexes_multiline_string() {
        let src = "\"\"\"hello\nworld\"\"\"";
        assert_eq!(
            tokenize(src),
            vec![Token::String("hello\nworld".to_string()), Token::Eof]
        );
    }

    #[test]
    fn multiline_string_strips_leading_newline() {
        // Opening """ immediately followed by a newline — that newline is stripped
        let src = "\"\"\"\nhello\nworld\n\"\"\"";
        assert_eq!(
            tokenize(src),
            vec![Token::String("hello\nworld".to_string()), Token::Eof]
        );
    }

    #[test]
    fn multiline_string_dedents_to_closing_indent() {
        // Content and closing """ are indented by 2 spaces; dedent should strip them
        let src = "\"\"\"\n  hello\n  world\n  \"\"\"";
        assert_eq!(
            tokenize(src),
            vec![Token::String("hello\nworld".to_string()), Token::Eof]
        );
    }

    #[test]
    fn multiline_string_error_on_unterminated() {
        let result = Lexer::new("\"\"\"hello").tokenize();
        assert!(result.is_err());
        let msg = result.unwrap_err().to_string();
        assert!(msg.contains("unterminated multiline string"));
    }
}
