use crate::error::{DefError, DefResult, ErrorCode, Span};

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
    /// Source text between `{{` and `}}`, trimmed, with the source position
    /// of each of its characters, so the parser can lex it on its own and
    /// still report errors at the right place in the file.
    Code(String, Vec<Pos>),
}

/// A character's position in the source: 1-based line and column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pos {
    pub line: usize,
    pub column: usize,
}

/// A source token with its position.
pub type Spanned = (Token, Span);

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

/// Error for a character DefLang does not use. Characters other languages
/// use for the same job get a hint naming DefLang's spelling.
fn unexpected_character(ch: char, span: Span) -> DefError {
    let hint = match ch {
        '{' | '}' => Some("blocks use parentheses: if x > 1 ( ... ) else ( ... )"),
        '&' => Some("use 'and' for logical AND"),
        '|' => Some("use 'or' for logical OR"),
        '!' => Some("use 'not' for negation, or '!=' for inequality"),
        ';' => Some("statements end at the end of the line; no ';' needed"),
        '\'' => Some("strings use double quotes: \"text\""),
        '#' => Some("comments start with //"),
        _ => None,
    };
    let error = DefError::lex(format!("unexpected character '{ch}'"))
        .with_code(ErrorCode::UnexpectedCharacter)
        .at(span);
    match hint {
        Some(hint) => error.with_hint(hint),
        None => error,
    }
}

pub struct Lexer {
    input: Vec<char>,
    /// The source position of each input character, when the input is a
    /// piece cut out of a file (a `{{...}}` placeholder). Otherwise positions
    /// are counted from line 1, column 1.
    origins: Option<Vec<Pos>>,
    position: usize,
    line: usize,
    column: usize,
}

impl Lexer {
    pub fn new(input: &str) -> Self {
        Self {
            input: input.chars().collect(),
            origins: None,
            position: 0,
            line: 1,
            column: 1,
        }
    }

    /// A lexer for `input` cut out of a larger file, where `origins` holds
    /// the position of each character of `input` in that file. Ignored when
    /// the two don't line up, which leaves positions relative to `input`.
    pub fn with_origins(input: &str, origins: Vec<Pos>) -> Self {
        let mut lexer = Lexer::new(input);
        if !origins.is_empty() && origins.len() == lexer.input.len() {
            lexer.origins = Some(origins);
        }
        lexer
    }

    /// Position of the next character (or just past the end).
    fn here(&self) -> Pos {
        match &self.origins {
            Some(origins) => origins.get(self.position).copied().unwrap_or_else(|| {
                let last = origins.last().copied().unwrap_or(Pos { line: 1, column: 1 });
                Pos { line: last.line, column: last.column + 1 }
            }),
            None => Pos { line: self.line, column: self.column },
        }
    }

    /// The span from `start` (taken at input index `start_index`) to the
    /// current position. A token that runs onto later lines (a multiline
    /// string) spans the rest of its first line.
    fn span_from(&self, start: Pos, start_index: usize) -> Span {
        let end = self.here();
        let length = if end.line == start.line {
            end.column.saturating_sub(start.column)
        } else {
            self.input[start_index..].iter().take_while(|ch| **ch != '\n').count()
        };
        Span::new(start.line, start.column, length)
    }

    pub fn tokenize(&mut self) -> DefResult<Vec<Spanned>> {
        self.tokenize_all()
            .map_err(|mut errors| errors.swap_remove(0))
    }

    /// Like `tokenize`, but keeps going past characters it does not recognise,
    /// so `def check` can report all of them at once. Errors it cannot recover
    /// from (an unterminated string swallows the rest of the file) stop it.
    /// On failure the error list is never empty.
    pub fn tokenize_all(&mut self) -> Result<Vec<Spanned>, Vec<DefError>> {
        let mut errors = Vec::new();
        match self.tokenize_into(&mut errors) {
            Ok(tokens) if errors.is_empty() => Ok(tokens),
            Ok(_) => Err(errors),
            Err(error) => {
                errors.push(error);
                Err(errors)
            }
        }
    }

    fn tokenize_into(&mut self, errors: &mut Vec<DefError>) -> DefResult<Vec<Spanned>> {
        let mut tokens = Vec::new();

        while let Some(ch) = self.peek() {
            let start = self.here();
            let start_index = self.position;
            match ch {
                ' ' | '\t' | '\r' => {
                    self.advance();
                }
                '\n' => {
                    self.advance();
                    tokens.push((Token::Newline, self.span_from(start, start_index)));
                }
                '+' => {
                    if self.peek_next() == Some('=') {
                        self.advance();
                        self.advance();
                        tokens.push((Token::PlusEqual, self.span_from(start, start_index)));
                    } else {
                        self.advance();
                        tokens.push((Token::Plus, self.span_from(start, start_index)));
                    }
                }
                '-' => {
                    if self.peek_next() == Some('=') {
                        self.advance();
                        self.advance();
                        tokens.push((Token::MinusEqual, self.span_from(start, start_index)));
                    } else {
                        self.advance();
                        tokens.push((Token::Minus, self.span_from(start, start_index)));
                    }
                }
                '*' => {
                    self.advance();
                    tokens.push((Token::Star, self.span_from(start, start_index)));
                }
                '%' => {
                    self.advance();
                    tokens.push((Token::Percent, self.span_from(start, start_index)));
                }
                '/' => {
                    if self.peek_next() == Some('/') {
                        self.skip_comment();
                    } else {
                        self.advance();
                        tokens.push((Token::Slash, self.span_from(start, start_index)));
                    }
                }
                '=' => {
                    if self.peek_next() == Some('>') {
                        self.advance();
                        self.advance();
                        tokens.push((Token::FatArrow, self.span_from(start, start_index)));
                    } else if self.peek_next() == Some('=') {
                        self.advance();
                        self.advance();
                        tokens.push((Token::EqualEqual, self.span_from(start, start_index)));
                    } else {
                        self.advance();
                        tokens.push((Token::Equal, self.span_from(start, start_index)));
                    }
                }
                '!' => {
                    if self.peek_next() == Some('=') {
                        self.advance();
                        self.advance();
                        tokens.push((Token::BangEqual, self.span_from(start, start_index)));
                    } else {
                        self.advance();
                        errors.push(unexpected_character('!', self.span_from(start, start_index)));
                    }
                }
                '>' => {
                    if self.peek_next() == Some('=') {
                        self.advance();
                        self.advance();
                        tokens.push((Token::GreaterEqual, self.span_from(start, start_index)));
                    } else {
                        self.advance();
                        tokens.push((Token::Greater, self.span_from(start, start_index)));
                    }
                }
                '<' => {
                    if self.peek_next() == Some('=') {
                        self.advance();
                        self.advance();
                        tokens.push((Token::LessEqual, self.span_from(start, start_index)));
                    } else {
                        self.advance();
                        tokens.push((Token::Less, self.span_from(start, start_index)));
                    }
                }
                '(' => {
                    self.advance();
                    tokens.push((Token::LeftParen, self.span_from(start, start_index)));
                }
                '[' => {
                    self.advance();
                    tokens.push((Token::LeftBracket, self.span_from(start, start_index)));
                }
                ']' => {
                    self.advance();
                    tokens.push((Token::RightBracket, self.span_from(start, start_index)));
                }
                ')' => {
                    self.advance();
                    tokens.push((Token::RightParen, self.span_from(start, start_index)));
                }
                ',' => {
                    self.advance();
                    tokens.push((Token::Comma, self.span_from(start, start_index)));
                }
                '.' => {
                    self.advance();
                    if self.peek() == Some('.') {
                        self.advance();
                        tokens.push((Token::DotDot, self.span_from(start, start_index)));
                    } else {
                        tokens.push((Token::Dot, self.span_from(start, start_index)));
                    }
                }
                '"' => {
                    let token = if self.peek_next() == Some('"') && self.peek_offset(2) == Some('"') {
                        self.advance(); self.advance(); self.advance();
                        self.read_multiline_string(start)?
                    } else {
                        self.read_string(start)?
                    };
                    tokens.push((token, self.span_from(start, start_index)));
                }
                ch if ch.is_ascii_digit() => {
                    let token = self.read_numeric_literal(start)?;
                    tokens.push((token, self.span_from(start, start_index)));
                }
                ch if is_identifier_start(ch) => {
                    let token = self.read_identifier();
                    tokens.push((token, self.span_from(start, start_index)));
                }
                other => {
                    self.advance();
                    // `&&` and `||` are one mistake, not two.
                    if matches!(other, '&' | '|') && self.peek() == Some(other) {
                        self.advance();
                    }
                    errors.push(unexpected_character(other, self.span_from(start, start_index)));
                }
            }
        }

        // "found end of file" points just past the last line's text, not at
        // an empty line after the final newline.
        let eof = match tokens.iter().rev().find(|(t, _)| *t != Token::Newline) {
            Some((_, last)) => Span::new(last.line, last.column + last.length, 1),
            None => Span::new(1, 1, 1),
        };
        tokens.push((Token::Eof, eof));
        Ok(tokens)
    }

    fn read_multiline_string(&mut self, start: Pos) -> DefResult<Token> {
        let mut value = Vec::new();
        let mut positions = Vec::new();

        loop {
            let pos = self.here();
            match self.peek() {
                None => {
                    return Err(DefError::lex("unterminated multiline string literal")
                        .with_code(ErrorCode::UnterminatedString)
                        .with_hint("close it with \"\"\"")
                        .at(Span::new(start.line, start.column, 3)));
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
                Some(ch @ '\n') => {
                    value.push(ch);
                    positions.push(pos);
                    self.advance();
                }
                Some('\\') if self.peek_next() == Some('{') => {
                    value.push(ESCAPED_BRACE);
                    positions.push(pos);
                    self.advance();
                    self.advance();
                }
                Some(ch) => {
                    value.push(ch);
                    positions.push(pos);
                    self.advance();
                }
            }
        }

        // Placeholders are found before dedenting, which only removes
        // whitespace at line starts, so they come out the same afterwards.
        let placeholders = find_placeholders(&value, &positions)?;
        let raw: String = value.into_iter().collect();
        string_token(&process_multiline_string(raw), placeholders)
    }

    fn read_string(&mut self, start: Pos) -> DefResult<Token> {
        let unterminated = || {
            DefError::lex("unterminated string literal")
                .with_code(ErrorCode::UnterminatedString)
                .with_hint("close it with '\"'")
                .at(Span::new(start.line, start.column, 1))
        };
        self.advance();
        let mut value = Vec::new();
        let mut positions = Vec::new();

        while let Some(ch) = self.peek() {
            let pos = self.here();
            if ch == '"' {
                self.advance();
                let placeholders = find_placeholders(&value, &positions)?;
                let value: String = value.into_iter().collect();
                return string_token(&value, placeholders);
            }
            if ch == '\\' {
                self.advance();
                let escaped = match self.peek() {
                    Some('n') => vec!['\n'],
                    Some('t') => vec!['\t'],
                    Some('r') => vec!['\r'],
                    Some('\\') => vec!['\\'],
                    Some('"') => vec!['"'],
                    Some('{') => vec![ESCAPED_BRACE],
                    Some(ch) => vec!['\\', ch],
                    None => return Err(unterminated()),
                };
                // Escaped characters all point at their backslash.
                positions.extend(std::iter::repeat_n(pos, escaped.len()));
                value.extend(escaped);
                self.advance();
                continue;
            }
            value.push(ch);
            positions.push(pos);
            self.advance();
        }

        Err(unterminated())
    }

    fn read_numeric_literal(&mut self, start: Pos) -> DefResult<Token> {
        let start_index = self.position;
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

        let text: String = self.input[start_index..self.position].iter().collect();
        let invalid = |kind: &str| {
            DefError::lex(format!("invalid {kind} literal '{text}'"))
                .at(self.span_from(start, start_index))
        };
        if seen_dot {
            let value = text.parse::<f64>().map_err(|_| invalid("float"))?;
            Ok(Token::Float(value))
        } else {
            let value = text.parse::<i64>().map_err(|_| invalid("integer"))?;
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
        if self.peek() == Some('\n') {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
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

/// A `{{...}}` placeholder of a string literal, found in the literal as read
/// (escapes processed, before any dedent).
struct Placeholder {
    /// Source positions of the trimmed code between the braces.
    code: Vec<Pos>,
}

/// Finds the `{{...}}` placeholders in a string literal's characters, whose
/// source positions are `positions`, and reports malformed ones where they
/// are. Scans exactly like `string_token`, so the n-th placeholder found here
/// is the n-th code part there.
fn find_placeholders(value: &[char], positions: &[Pos]) -> DefResult<Vec<Placeholder>> {
    let opens_at = |i: usize| value.get(i) == Some(&'{') && value.get(i + 1) == Some(&'{');
    let closes_at = |i: usize| value.get(i) == Some(&'}') && value.get(i + 1) == Some(&'}');
    let span_at = |i: usize, length: usize| {
        let pos = positions[i];
        Span::new(pos.line, pos.column, length)
    };

    let mut placeholders = Vec::new();
    let mut i = 0;
    while i < value.len() {
        if !opens_at(i) {
            i += 1;
            continue;
        }
        let open = i;
        let Some(close) = (open + 2..value.len()).find(|&j| closes_at(j)) else {
            return Err(DefError::lex("unclosed '{{' in string literal")
                .with_code(ErrorCode::InvalidInterpolation)
                .with_hint("close it with '}}', or write \\{{ for a literal '{{'")
                .at(span_at(open, 2)));
        };
        let mut start = open + 2;
        let mut end = close;
        while start < end && value[start].is_whitespace() {
            start += 1;
        }
        while end > start && value[end - 1].is_whitespace() {
            end -= 1;
        }
        if start == end {
            return Err(DefError::lex("empty '{{}}' placeholder in string literal")
                .with_code(ErrorCode::InvalidInterpolation)
                .with_hint("put an expression inside, as in {{name}}")
                .at(span_at(open, close + 2 - open)));
        }
        placeholders.push(Placeholder { code: positions[start..end].to_vec() });
        i = close + 2;
    }
    Ok(placeholders)
}

/// Builds the token for a string literal whose escapes are already processed:
/// a plain `Token::String`, or a `Token::Template` when it has `{{...}}`
/// placeholders. `\{` (marked with `ESCAPED_BRACE`) is a literal `{`.
/// `placeholders` come from `find_placeholders`, which already rejected
/// malformed ones.
fn string_token(value: &str, placeholders: Vec<Placeholder>) -> DefResult<Token> {
    let restore = |text: &str| text.replace(ESCAPED_BRACE, "{");

    if !value.contains("{{") {
        return Ok(Token::String(restore(value)));
    }

    let mut placeholders = placeholders.into_iter();
    let mut parts = Vec::new();
    let mut remaining = value;
    while let Some(open) = remaining.find("{{") {
        if open > 0 {
            parts.push(TemplatePart::Literal(restore(&remaining[..open])));
        }
        let after_open = &remaining[open + 2..];
        let close = after_open.find("}}").unwrap_or(after_open.len());
        let code = after_open[..close].trim();
        let origins = placeholders.next().map(|p| p.code).unwrap_or_default();
        parts.push(TemplatePart::Code(restore(code), origins));
        remaining = after_open.get(close + 2..).unwrap_or("");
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
        .map(|l| l.len() - l.trim_start_matches([' ', '\t']).len())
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

    #[test]
    fn tokenize_all_reports_every_unexpected_character_with_hints() {
        let errors = Lexer::new("if a > 1 {\n  b = a && c\n}\n").tokenize_all().unwrap_err();
        let messages: Vec<String> = errors.iter().map(ToString::to_string).collect();
        assert_eq!(
            messages,
            vec![
                "lexer error: unexpected character '{' at line 1 — blocks use parentheses: if x > 1 ( ... ) else ( ... )",
                "lexer error: unexpected character '&' at line 2 — use 'and' for logical AND",
                "lexer error: unexpected character '}' at line 3 — blocks use parentheses: if x > 1 ( ... ) else ( ... )",
            ]
        );
    }

    #[test]
    fn tokenize_still_stops_at_the_first_error() {
        let error = Lexer::new("a ; b ;").tokenize().unwrap_err();
        assert!(error.to_string().starts_with("lexer error: unexpected character ';' at line 1"));
    }

    fn spans(input: &str) -> Vec<(Token, Span)> {
        Lexer::new(input).tokenize().unwrap()
    }

    #[test]
    fn tokens_carry_line_column_and_length() {
        let tokens = spans("def name as string(\"x\")\n  print(name)");
        let at = |i: usize| tokens[i].1;
        assert_eq!(tokens[1].0, Token::Identifier("name".into()));
        assert_eq!(at(1), Span::new(1, 5, 4));
        assert_eq!(at(5), Span::new(1, 20, 3), "a string token spans its quotes");
        assert_eq!(tokens[8].0, Token::Identifier("print".into()));
        assert_eq!(at(8), Span::new(2, 3, 5), "columns restart after a newline");
    }

    #[test]
    fn lines_count_newlines_inside_strings() {
        let tokens = spans("def s as string(\"a\nb\")\nx");
        let x = tokens.iter().find(|(t, _)| *t == Token::Identifier("x".into())).unwrap();
        assert_eq!(x.1, Span::new(3, 1, 1));
    }

    #[test]
    fn end_of_file_points_past_the_last_line() {
        let tokens = spans("print(a\n\n");
        assert_eq!(tokens.last().unwrap(), &(Token::Eof, Span::new(1, 8, 1)));
    }

    #[test]
    fn placeholders_know_where_their_code_is() {
        let tokens = spans("print(\"\\\"q\\\" {{ ab }}\")");
        let Token::Template(parts) = &tokens[2].0 else { panic!("{tokens:?}") };
        let TemplatePart::Code(code, origins) = &parts[1] else { panic!("{parts:?}") };
        assert_eq!(code, "ab");
        assert_eq!(origins, &vec![Pos { line: 1, column: 17 }, Pos { line: 1, column: 18 }]);
    }

    #[test]
    fn errors_point_at_the_offending_text() {
        let error = Lexer::new("def s as string(\"a {{ b\")").tokenize().unwrap_err();
        assert_eq!(error.report().unwrap().span, Some(Span::new(1, 20, 2)));
        let error = Lexer::new("x = 1\nprint(\"open").tokenize().unwrap_err();
        assert_eq!(error.report().unwrap().code, ErrorCode::UnterminatedString);
        assert_eq!(error.report().unwrap().span, Some(Span::new(2, 7, 1)));
    }
}
