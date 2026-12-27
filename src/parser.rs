use crate::ast::{
    Assignment, AssignmentOperator, AssignmentTarget, BinaryOperator, EnvVarsLoad, Expression,
    ForLoop, FunctionDefinition, IfStatement, ImportDefinition, InterpolatedPart, MatchArm,
    MatchPattern, Parameter,
    Program, Statement, Stmt, Type, UnaryOperator, VariableDefinition, WhileLoop,
};
use crate::error::{DefError, DefResult, ErrorCode, Span};
use crate::lexer::{Lexer, Spanned, TemplatePart, Token};

pub struct Parser {
    tokens: Vec<Spanned>,
    position: usize,
    /// Span of the last token consumed.
    current_span: Span,
    /// Names seen so far, one frame per statement being parsed (innermost
    /// last), so each `Stmt` gets the names it mentions directly.
    names: Vec<Vec<(String, Span)>>,
    parsing_match_value: bool,
    parsing_block_header: bool,
}

/// Error for a `{{...}}` string in a position that needs a plain literal
/// (import paths, env file paths, match patterns, HTTP methods): those are
/// resolved before the script runs, or are constants.
fn literal_only_error(what: &str, span: Span) -> DefError {
    DefError::parse(format!("{what} must be a plain string literal"))
        .with_code(ErrorCode::InvalidInterpolation)
        .with_hint("{{...}} interpolation is not allowed here")
        .at(span)
}

impl Parser {
    pub fn new(tokens: Vec<Spanned>) -> Self {
        let first_span = tokens.first().map(|(_, span)| *span).unwrap_or_default();
        Self {
            tokens,
            position: 0,
            current_span: first_span,
            names: vec![Vec::new()],
            parsing_match_value: false,
            parsing_block_header: false,
        }
    }

    /// A syntax error at the token just consumed.
    fn error_at_current(&self, message: String) -> DefError {
        DefError::parse(message).at(self.current_span)
    }

    /// A syntax error at the next token, not yet consumed.
    fn error_at_peek(&self, message: String) -> DefError {
        DefError::parse(message).at(self.peek_span())
    }

    pub fn parse_program(&mut self) -> DefResult<Program> {
        let mut statements = Vec::new();

        self.skip_newlines();
        while !self.is_at_end() {
            statements.push(self.parse_statement()?);
            self.skip_newlines();
        }

        Ok(Program { statements })
    }

    /// Like `parse_program`, but after a statement fails to parse it skips to
    /// the next statement and carries on, so `def check` can report every
    /// syntax error at once. On failure the error list is never empty.
    pub fn parse_program_all(&mut self) -> Result<Program, Vec<DefError>> {
        let mut statements = Vec::new();
        let mut errors = Vec::new();

        self.skip_newlines();
        while !self.is_at_end() {
            let start = self.position;
            match self.parse_statement() {
                Ok(stmt) => statements.push(stmt),
                Err(error) => {
                    errors.push(error);
                    self.skip_statement_from(start);
                }
            }
            self.skip_newlines();
        }

        if errors.is_empty() {
            Ok(Program { statements })
        } else {
            Err(errors)
        }
    }

    /// Error recovery: moves to the end of the statement that starts at
    /// `start`. A statement ends at a line break outside any brackets, unless
    /// the next line continues the statement (`.header(...)`, `else`). An unclosed
    /// bracket therefore skips to the end of the file: one error, not a
    /// cascade of confusing ones.
    fn skip_statement_from(&mut self, start: usize) {
        self.position = start;
        let mut depth = 0usize;
        while !self.is_at_end() {
            match self.advance() {
                Token::LeftParen | Token::LeftBracket => depth += 1,
                Token::RightParen | Token::RightBracket => depth = depth.saturating_sub(1),
                Token::Newline if depth == 0 => {
                    let resume = self.position;
                    self.skip_newlines();
                    if !self.check(&Token::Dot) && !self.check(&Token::Else) {
                        self.position = resume;
                        return;
                    }
                }
                _ => {}
            }
        }
    }

    fn parse_statement(&mut self) -> DefResult<Stmt> {
        let start_position = self.position;
        let start = self.peek_span();
        self.names.push(Vec::new());
        let inner = self.parse_statement_kind();
        let names = self.names.pop().unwrap_or_default();
        Ok(Stmt { inner: inner?, span: self.statement_span(start_position, start), names })
    }

    /// From the statement's first token to the last of its tokens on the same
    /// line: a multi-line statement is shown by its first line.
    fn statement_span(&self, start_position: usize, start: Span) -> Span {
        let end = self.tokens[start_position..self.position]
            .iter()
            .filter(|(token, span)| {
                span.line == start.line && !matches!(token, Token::Newline | Token::Eof)
            })
            .map(|(_, span)| span.column + span.length)
            .max()
            .unwrap_or(start.column + start.length);
        Span::new(start.line, start.column, end.saturating_sub(start.column))
    }

    /// Records a consumed identifier in the statement being parsed.
    fn note_name(&mut self, token: &Token, span: Span) {
        if let (Token::Identifier(name), Some(frame)) = (token, self.names.last_mut()) {
            frame.push((name.clone(), span));
        }
    }

    fn parse_statement_kind(&mut self) -> DefResult<Statement> {
        if self.matches(&Token::Def) {
            return self.parse_def_statement();
        }

        if self.matches(&Token::For) {
            return self.parse_for_loop();
        }

        if self.matches(&Token::While) {
            return self.parse_while_loop();
        }

        if self.matches(&Token::If) {
            return self.parse_if_statement();
        }

        if self.is_assignment_start() {
            return self.parse_assignment();
        }

        Ok(Statement::Expression(self.parse_expression()?))
    }

    fn parse_assignment(&mut self) -> DefResult<Statement> {
        let target = self.parse_assignment_target()?;
        let operator = self.parse_assignment_operator()?;
        let expression = self.parse_expression()?;

        Ok(Statement::Assignment(Assignment {
            target,
            operator,
            expression,
        }))
    }

    fn parse_assignment_operator(&mut self) -> DefResult<AssignmentOperator> {
        match self.advance() {
            Token::Equal => Ok(AssignmentOperator::Assign),
            Token::PlusEqual => Ok(AssignmentOperator::AddAssign),
            Token::MinusEqual => Ok(AssignmentOperator::SubtractAssign),
            token => Err(self.error_at_current(format!("expected assignment operator, found {token}"))),
        }
    }

    fn parse_assignment_target(&mut self) -> DefResult<AssignmentTarget> {
        let name = self.consume_identifier("expected assignment target")?;

        if self.matches(&Token::Dot) {
            let member = self.consume_identifier("expected member name after '.'")?;
            return Ok(AssignmentTarget::Member {
                object: name,
                member,
            });
        }

        Ok(AssignmentTarget::Identifier(name))
    }

    fn parse_def_statement(&mut self) -> DefResult<Statement> {
        let name = self.consume_identifier("expected identifier after 'def'")?;
        if self.check(&Token::Equal) {
            return Err(self.error_at_peek(format!("expected 'as' after '{name}', found '='"))
                .with_hint(format!("variables are declared with a type: def {name} as integer(1)")));
        }
        self.consume(&Token::As, "expected 'as' after identifier")?;

        if self.matches(&Token::Function) {
            return self.parse_function_definition(name);
        }

        if self.matches(&Token::Imported) {
            return self.parse_import_definition(name);
        }

        if self.matches(&Token::EnvVars) {
            return self.parse_envvars_load(name);
        }

        let is_const = self.matches(&Token::Const);
        let type_annotation = self.parse_type()?;
        let initializer = if self.matches(&Token::LeftParen) {
            if self.check(&Token::RightParen)
                && !matches!(type_annotation, Type::Array | Type::Tuple | Type::Mock)
            {
                self.advance();
                if self.check(&Token::Dot) {
                    let base = match type_annotation {
                        Type::Integer => Expression::Integer(0),
                        Type::Float => Expression::Float(0.0),
                        _ => Expression::String(String::new()),
                    };
                    let expression = self.parse_postfix_expression(base)?;
                    return Ok(Statement::VariableDefinition(VariableDefinition {
                        name,
                        is_const,
                        type_annotation,
                        initializer: Some(expression),
                    }));
                }
                return Ok(Statement::VariableDefinition(VariableDefinition {
                    name,
                    is_const,
                    type_annotation,
                    initializer: None,
                }));
            }

            Some(self.parse_variable_initializer(&type_annotation)?)
        } else {
            None
        };

        Ok(Statement::VariableDefinition(VariableDefinition {
            name,
            is_const,
            type_annotation,
            initializer,
        }))
    }

    fn parse_variable_initializer(&mut self, type_annotation: &Type) -> DefResult<Expression> {
        match type_annotation {
            Type::Array => Ok(Expression::Array(
                self.parse_expression_list_until_right_paren()?,
            )),
            Type::Tuple => Ok(Expression::Tuple(
                self.parse_expression_list_until_right_paren()?,
            )),
            Type::File => {
                let mode = match self.advance() {
                    Token::Identifier(m) => m.to_uppercase(),
                    token => return Err(self.error_at_current(format!("expected file mode (READ, WRITE, or APPEND), found {token}"))),
                };
                self.consume(&Token::RightParen, "expected ')' after file mode")?;
                let base = Expression::File { mode };
                self.parse_postfix_expression(base)
            }
            Type::Mock => {
                self.skip_newlines();
                let method = match self.advance() {
                    Token::Identifier(m) => m.to_ascii_uppercase(),
                    Token::String(m) => m.to_ascii_uppercase(),
                    Token::Template(_) => {
                        return Err(literal_only_error("the HTTP method in mock(...)", self.current_span))
                    }
                    token => return Err(self.error_at_current(format!("expected HTTP method in mock(...), found {token}"))),
                };
                self.skip_newlines();
                self.consume(&Token::Comma, "expected ',' after mock method")?;
                self.skip_newlines();
                let url_expr = self.parse_expression()?;
                self.skip_newlines();
                self.consume(&Token::RightParen, "expected ')' after mock URL")?;
                let base = Expression::Mock { method, url: Box::new(url_expr) };
                self.parse_postfix_expression(base)
            }
            _ => {
                self.skip_newlines();
                if self.check(&Token::Def) {
                    return Ok(Expression::Block(
                        self.parse_statement_block_until_right_paren("variable initializer")?,
                    ));
                }
                let expression = self.parse_expression()?;
                self.skip_newlines();
                self.consume(
                    &Token::RightParen,
                    "expected ')' after variable initializer",
                )?;
                Ok(expression)
            }
        }
    }

    fn parse_for_loop(&mut self) -> DefResult<Statement> {
        let variable = self.consume_identifier("expected identifier after 'for'")?;
        self.consume(&Token::In, "expected 'in' after for variable")?;
        let iterable = self.parse_block_header_expression()?;
        self.skip_newlines();
        self.consume(&Token::LeftParen, "expected '(' before for body")?;
        let body = self.parse_statement_block_until_right_paren("for body")?;

        Ok(Statement::ForLoop(ForLoop {
            variable,
            iterable,
            body,
        }))
    }

    fn parse_while_loop(&mut self) -> DefResult<Statement> {
        let condition = self.parse_block_header_expression()?;
        self.skip_newlines();
        self.consume(&Token::Do, "expected 'do' after while condition")?;
        self.skip_newlines();
        self.consume(&Token::LeftParen, "expected '(' before while body")?;
        let body = self.parse_statement_block_until_right_paren("while body")?;

        Ok(Statement::WhileLoop(WhileLoop { condition, body }))
    }

    fn parse_if_statement(&mut self) -> DefResult<Statement> {
        let condition = self.parse_block_header_expression()?;
        self.skip_newlines();
        self.consume(&Token::LeftParen, "expected '(' before if body")?;
        let then_body = self.parse_statement_block_until_right_paren("if body")?;
        self.skip_newlines();

        let mut else_body = Vec::new();
        if self.matches(&Token::Else) {
            self.skip_newlines();
            if self.check(&Token::If) {
                return Err(self.error_at_peek("expected '(' before else body, found 'if'".into())
                    .with_hint("there is no 'else if': nest it, else ( if cond ( ... ) )"));
            }
            self.consume(&Token::LeftParen, "expected '(' before else body")?;
            else_body = self.parse_statement_block_until_right_paren("else body")?;
        }

        Ok(Statement::IfStatement(IfStatement {
            condition,
            then_body,
            else_body,
        }))
    }

    fn parse_import_definition(&mut self, name: String) -> DefResult<Statement> {
        self.consume(&Token::LeftParen, "expected '(' after 'imported'")?;
        let path = match self.advance() {
            Token::String(path) => path,
            Token::Template(_) => return Err(literal_only_error("the import path", self.current_span)),
            token => {
                return Err(self.error_at_current(format!("expected import path string, found {token}")));
            }
        };
        self.consume(&Token::RightParen, "expected ')' after import path")?;

        Ok(Statement::ImportDefinition(ImportDefinition { name, path }))
    }

    fn parse_envvars_load(&mut self, name: String) -> DefResult<Statement> {
        self.consume(&Token::LeftParen, "expected '(' after 'envvars'")?;
        let path = match self.advance() {
            Token::String(path) => path,
            Token::Template(_) => return Err(literal_only_error("the env file path", self.current_span)),
            token => {
                return Err(self.error_at_current(format!("expected env file path string, found {token}")));
            }
        };
        self.consume(&Token::RightParen, "expected ')' after env file path")?;

        Ok(Statement::EnvVarsLoad(EnvVarsLoad { name, path }))
    }

    fn parse_function_definition(&mut self, name: String) -> DefResult<Statement> {
        self.consume(&Token::LeftParen, "expected '(' after 'function'")?;
        let mut params = Vec::new();

        if !self.check(&Token::RightParen) {
            loop {
                let param_name = self.consume_identifier("expected parameter name")?;
                self.consume(&Token::As, "expected 'as' after parameter name")?;
                let type_annotation = self.parse_type()?;
                params.push(Parameter {
                    name: param_name,
                    type_annotation,
                });

                if !self.matches(&Token::Comma) {
                    break;
                }
            }
        }

        self.consume(&Token::RightParen, "expected ')' after function parameters")?;
        self.skip_newlines();
        self.consume(&Token::LeftParen, "expected '(' before function body")?;
        let body = self.parse_statement_block_until_right_paren("function body")?;

        Ok(Statement::FunctionDefinition(FunctionDefinition {
            name,
            params,
            body,
        }))
    }

    fn parse_statement_block_until_right_paren(
        &mut self,
        context: &str,
    ) -> DefResult<Vec<Stmt>> {
        let mut body = Vec::new();
        self.skip_newlines();
        while !self.check(&Token::RightParen) && !self.is_at_end() {
            body.push(self.parse_statement()?);
            self.skip_newlines();
        }

        self.consume(&Token::RightParen, &format!("expected ')' after {context}"))?;
        Ok(body)
    }

    fn parse_block_header_expression(&mut self) -> DefResult<Expression> {
        let was_parsing_block_header = self.parsing_block_header;
        self.parsing_block_header = true;
        let expression = self.parse_expression();
        self.parsing_block_header = was_parsing_block_header;
        expression
    }

    /// Runs `parse` on something enclosed in brackets. No block can start in
    /// there, even when the brackets are part of an `if`/`for`/`while` header.
    fn inside_brackets<T>(&mut self, parse: impl FnOnce(&mut Self) -> DefResult<T>) -> DefResult<T> {
        let was_parsing_block_header = self.parsing_block_header;
        self.parsing_block_header = false;
        let result = parse(self);
        self.parsing_block_header = was_parsing_block_header;
        result
    }

    fn parse_type(&mut self) -> DefResult<Type> {
        match self.advance() {
            Token::TypeInteger => Ok(Type::Integer),
            Token::TypeFloat => Ok(Type::Float),
            Token::TypeString => Ok(Type::String),
            Token::TypeBoolean => Ok(Type::Boolean),
            Token::TypeArray => Ok(Type::Array),
            Token::TypeTuple => Ok(Type::Tuple),
            Token::TypeDateTime => Ok(Type::DateTime),
            Token::TypeRequest => Ok(Type::Request),
            Token::TypeMock => Ok(Type::Mock),
            Token::TypeFile => Ok(Type::File),
            Token::Identifier(name) if name == "response" => Ok(Type::Response),
            token => Err(self.error_at_current(format!("expected type, found {token}"))),
        }
    }

    fn parse_expression(&mut self) -> DefResult<Expression> {
        self.parse_range()
    }

    fn parse_range(&mut self) -> DefResult<Expression> {
        let expression = self.parse_or()?;

        if self.matches(&Token::DotDot) {
            // consume optional `=` (1..=5 is treated identically to 1..5)
            self.matches(&Token::Equal);
            let end = self.parse_or()?;
            return Ok(Expression::Range {
                start: Box::new(expression),
                end: Box::new(end),
            });
        }

        Ok(expression)
    }

    fn parse_or(&mut self) -> DefResult<Expression> {
        let mut expression = self.parse_and()?;

        while self.matches(&Token::Or) {
            let right = self.parse_and()?;
            expression = Expression::Binary {
                left: Box::new(expression),
                operator: BinaryOperator::Or,
                right: Box::new(right),
            };
        }

        Ok(expression)
    }

    fn parse_and(&mut self) -> DefResult<Expression> {
        let mut expression = self.parse_equality()?;

        while self.matches(&Token::And) {
            let right = self.parse_equality()?;
            expression = Expression::Binary {
                left: Box::new(expression),
                operator: BinaryOperator::And,
                right: Box::new(right),
            };
        }

        Ok(expression)
    }

    fn parse_equality(&mut self) -> DefResult<Expression> {
        let mut expression = self.parse_comparison()?;

        while self.matches(&Token::EqualEqual) || self.matches(&Token::BangEqual) {
            let operator = match self.previous() {
                Token::EqualEqual => BinaryOperator::Equal,
                Token::BangEqual => BinaryOperator::NotEqual,
                _ => unreachable!(),
            };
            let right = self.parse_comparison()?;
            expression = Expression::Binary {
                left: Box::new(expression),
                operator,
                right: Box::new(right),
            };
        }

        Ok(expression)
    }

    fn parse_comparison(&mut self) -> DefResult<Expression> {
        let mut expression = self.parse_term()?;

        while self.matches(&Token::Greater)
            || self.matches(&Token::GreaterEqual)
            || self.matches(&Token::Less)
            || self.matches(&Token::LessEqual)
        {
            let operator = match self.previous() {
                Token::Greater => BinaryOperator::Greater,
                Token::GreaterEqual => BinaryOperator::GreaterEqual,
                Token::Less => BinaryOperator::Less,
                Token::LessEqual => BinaryOperator::LessEqual,
                _ => unreachable!(),
            };
            let right = self.parse_term()?;
            expression = Expression::Binary {
                left: Box::new(expression),
                operator,
                right: Box::new(right),
            };
        }

        Ok(expression)
    }

    fn parse_term(&mut self) -> DefResult<Expression> {
        let mut expression = self.parse_factor()?;

        while self.matches(&Token::Plus) || self.matches(&Token::Minus) {
            let operator = match self.previous() {
                Token::Plus => BinaryOperator::Add,
                Token::Minus => BinaryOperator::Subtract,
                _ => unreachable!(),
            };
            let right = self.parse_factor()?;
            expression = Expression::Binary {
                left: Box::new(expression),
                operator,
                right: Box::new(right),
            };
        }

        Ok(expression)
    }

    fn parse_factor(&mut self) -> DefResult<Expression> {
        let mut expression = self.parse_unary()?;

        while self.matches(&Token::Star)
            || self.matches(&Token::Slash)
            || self.matches(&Token::Percent)
        {
            let operator = match self.previous() {
                Token::Star => BinaryOperator::Multiply,
                Token::Slash => BinaryOperator::Divide,
                Token::Percent => BinaryOperator::Modulo,
                _ => unreachable!(),
            };
            let right = self.parse_unary()?;
            expression = Expression::Binary {
                left: Box::new(expression),
                operator,
                right: Box::new(right),
            };
        }

        Ok(expression)
    }

    fn parse_unary(&mut self) -> DefResult<Expression> {
        if self.matches(&Token::Not) {
            let expression = self.parse_unary()?;
            return Ok(Expression::Unary {
                operator: UnaryOperator::Not,
                expression: Box::new(expression),
            });
        }

        if self.matches(&Token::Minus) {
            let right = self.parse_unary()?;
            return Ok(Expression::Binary {
                left: Box::new(Expression::Integer(0)),
                operator: BinaryOperator::Subtract,
                right: Box::new(right),
            });
        }

        self.parse_primary()
    }

    /// Parses each `{{...}}` placeholder of a string literal as a standalone
    /// expression, so syntax errors in placeholders are reported at parse time
    /// (and by `def check` / the editor) rather than when the string is used.
    fn parse_interpolated(&mut self, parts: Vec<TemplatePart>) -> DefResult<Expression> {
        let string_span = self.current_span;
        let mut result = Vec::with_capacity(parts.len());
        for part in parts {
            match part {
                TemplatePart::Literal(text) => result.push(InterpolatedPart::Literal(text)),
                TemplatePart::Code(code, origins) => {
                    // The placeholder is lexed and parsed on its own, but with
                    // the source position of each character, so an error
                    // inside it points into the string.
                    let invalid = |error: DefError| {
                        let span = error.report().and_then(|r| r.span).unwrap_or(string_span);
                        let hint = error.report().and_then(|r| r.hint.clone());
                        DefError::parse(format!(
                            "invalid expression '{{{{{code}}}}}' in string: {}",
                            error.message()
                        ))
                        .with_code(ErrorCode::InvalidInterpolation)
                        .or_hint(hint)
                        .at(span)
                    };
                    let tokens = Lexer::with_origins(&code, origins).tokenize().map_err(invalid)?;
                    let mut parser = Parser::new(tokens);
                    let expression = parser.parse_expression().map_err(invalid)?;
                    parser.skip_newlines();
                    if !parser.check(&Token::Eof) {
                        let error = parser.error_at_peek(format!(
                            "unexpected {} after expression",
                            parser.peek()
                        ));
                        return Err(invalid(error));
                    }
                    // Names inside the placeholder belong to this statement.
                    let names = parser.names.into_iter().flatten();
                    if let Some(frame) = self.names.last_mut() {
                        frame.extend(names);
                    }
                    result.push(InterpolatedPart::Expression(expression));
                }
            }
        }
        Ok(Expression::Interpolated(result))
    }

    fn parse_primary(&mut self) -> DefResult<Expression> {
        let expression = match self.advance() {
            Token::Integer(value) => Expression::Integer(value),
            Token::Float(value) => Expression::Float(value),
            Token::String(value) => Expression::String(value),
            Token::Template(parts) => self.parse_interpolated(parts)?,
            Token::Boolean(value) => Expression::Boolean(value),
            Token::Null => Expression::Null,
            Token::Match => return self.parse_match_expression(),
            Token::TypeArray => {
                self.consume(&Token::LeftParen, "expected '(' after 'array'")?;
                Expression::Array(self.parse_expression_list_until_right_paren()?)
            }
            Token::TypeTuple => {
                self.consume(&Token::LeftParen, "expected '(' after 'tuple'")?;
                Expression::Tuple(self.parse_expression_list_until_right_paren()?)
            }
            Token::TypeRequest => {
                self.consume(&Token::LeftParen, "expected '(' after 'request'")?;
                let method = match self.advance() {
                    Token::Identifier(method) => method,
                    Token::String(method) => method,
                    token => {
                        return Err(self.error_at_current(format!("request expression expects an HTTP method, found {token}")));
                    }
                };
                self.consume(&Token::RightParen, "expected ')' after request method")?;
                Expression::Request { method }
            }
            Token::TypeFile => {
                self.consume(&Token::LeftParen, "expected '(' after 'file'")?;
                let mode = match self.advance() {
                    Token::Identifier(m) => m.to_uppercase(),
                    token => {
                        return Err(self.error_at_current(format!("file expression expects a mode (READ, WRITE, or APPEND), found {token}")));
                    }
                };
                self.consume(&Token::RightParen, "expected ')' after file mode")?;
                Expression::File { mode }
            }
            Token::TypeMock => {
                self.consume(&Token::LeftParen, "expected '(' after 'mock'")?;
                self.skip_newlines();
                let method = match self.advance() {
                    Token::Identifier(m) => m.to_ascii_uppercase(),
                    Token::String(m) => m.to_ascii_uppercase(),
                    Token::Template(_) => {
                        return Err(literal_only_error("the HTTP method in mock(...)", self.current_span))
                    }
                    token => return Err(self.error_at_current(format!("expected HTTP method in mock(...), found {token}"))),
                };
                self.skip_newlines();
                self.consume(&Token::Comma, "expected ',' after mock method")?;
                self.skip_newlines();
                let url_expr = self.parse_expression()?;
                self.skip_newlines();
                self.consume(&Token::RightParen, "expected ')' after mock URL")?;
                Expression::Mock { method, url: Box::new(url_expr) }
            }
            Token::Identifier(name) => {
                if self.check(&Token::LeftParen)
                    && !(self.parsing_match_value && self.left_paren_starts_match_arms())
                    && !self.left_paren_starts_block(false)
                {
                    self.advance();
                    let args = self.parse_call_arguments()?;
                    Expression::FunctionCall { name, args }
                } else {
                    Expression::Identifier(name)
                }
            }
            Token::LeftParen => {
                let expression = self.inside_brackets(Self::parse_expression)?;
                self.consume(&Token::RightParen, "expected ')' after expression")?;
                expression
            }
            token => {
                return Err(self.error_at_current(format!("expected expression, found {token}")));
            }
        };

        self.parse_postfix_expression(expression)
    }

    fn parse_postfix_expression(&mut self, mut expression: Expression) -> DefResult<Expression> {
        loop {
            let before_newlines = self.position;
            self.skip_newlines();
            if self.matches(&Token::Dot) {
                let member = self.consume_member_name()?;
                expression = if !self.left_paren_starts_block(true) && self.matches(&Token::LeftParen) {
                    let args = self.parse_call_arguments()?;
                    Expression::MemberFunctionCall {
                        object: Box::new(expression),
                        name: member,
                        args,
                    }
                } else {
                    Expression::MemberAccess {
                        object: Box::new(expression),
                        member,
                    }
                };
                continue;
            }

            if self.matches(&Token::LeftBracket) {
                let index = self.inside_brackets(Self::parse_expression)?;
                self.consume(&Token::RightBracket, "expected ']' after index expression")?;
                expression = Expression::Index {
                    object: Box::new(expression),
                    index: Box::new(index),
                };
                continue;
            }

            self.position = before_newlines;
            break;
        }

        Ok(expression)
    }

    fn parse_call_arguments(&mut self) -> DefResult<Vec<Expression>> {
        self.parse_expression_list_until_right_paren()
    }

    fn parse_expression_list_until_right_paren(&mut self) -> DefResult<Vec<Expression>> {
        self.inside_brackets(Self::parse_expression_list)
    }

    fn parse_expression_list(&mut self) -> DefResult<Vec<Expression>> {
        let mut args = Vec::new();
        self.skip_newlines();

        if self.matches(&Token::RightParen) {
            return Ok(args);
        }

        loop {
            args.push(self.parse_expression()?);
            self.skip_newlines();

            if !self.matches(&Token::Comma) {
                break;
            }

            self.skip_newlines();
            if self.check(&Token::RightParen) {
                break;
            }
        }

        self.consume(&Token::RightParen, "expected ')' after expression list")?;
        Ok(args)
    }

    fn is_assignment_start(&self) -> bool {
        if !matches!(self.peek(), Token::Identifier(_)) {
            return false;
        }

        if self.check_next(&Token::Equal) {
            return true;
        }
        if self.check_next(&Token::PlusEqual) || self.check_next(&Token::MinusEqual) {
            return true;
        }

        self.check_next(&Token::Dot)
            && matches!(self.peek_at(2), Token::Identifier(_))
            && matches!(
                self.peek_at(3),
                Token::Equal | Token::PlusEqual | Token::MinusEqual
            )
    }

    fn parse_match_expression(&mut self) -> DefResult<Expression> {
        let was_parsing_match_value = self.parsing_match_value;
        self.parsing_match_value = true;
        let value = self.parse_expression();
        self.parsing_match_value = was_parsing_match_value;

        let value = value?;
        self.skip_newlines();
        self.consume(&Token::LeftParen, "expected '(' after match value")?;
        self.skip_newlines();

        let mut arms = Vec::new();
        while !self.check(&Token::RightParen) && !self.is_at_end() {
            let pattern = self.parse_match_pattern()?;
            self.consume(&Token::FatArrow, "expected '=>' after match pattern")?;
            let expression = self.inside_brackets(Self::parse_expression)?;
            arms.push(MatchArm {
                pattern,
                expression,
            });

            self.skip_newlines();
            if !self.matches(&Token::Comma) {
                break;
            }
            self.skip_newlines();
        }

        self.consume(&Token::RightParen, "expected ')' after match arms")?;

        Ok(Expression::Match {
            value: Box::new(value),
            arms,
        })
    }

    fn left_paren_starts_match_arms(&self) -> bool {
        if !self.check(&Token::LeftParen) {
            return false;
        }

        let mut position = self.position + 1;
        while matches!(self.token_at(position), Some(Token::Newline)) {
            position += 1;
        }

        if !matches!(
            self.token_at(position),
            Some(Token::Integer(_))
                | Some(Token::Float(_))
                | Some(Token::String(_))
                | Some(Token::Boolean(_))
                | Some(Token::Null)
                | Some(Token::Identifier(_))
        ) {
            return false;
        }

        position += 1;
        while matches!(self.token_at(position), Some(Token::Newline)) {
            position += 1;
        }

        matches!(self.token_at(position), Some(Token::FatArrow))
    }

    /// In an `if`/`for`/`while` header, a `(` after a name (`if ready (`) or
    /// a member (`if api.debug (`) can open the block or a call's arguments.
    /// What follows the matching `)` tells: a header still needs its block,
    /// so it is a call when the header goes on (`f(x) (`, `f(x) == 1`,
    /// `f(x) do`).
    fn left_paren_starts_block(&self, after_member: bool) -> bool {
        if !self.parsing_block_header || !self.check(&Token::LeftParen) {
            return false;
        }

        let first = self.position + 1;
        if matches!(self.token_at(first), Some(Token::RightParen)) {
            return false;
        }

        let mut depth = 1usize;
        let mut close = first;
        loop {
            match self.token_at(close) {
                Some(Token::LeftParen | Token::LeftBracket) => depth += 1,
                Some(Token::RightParen | Token::RightBracket) => depth -= 1,
                // Unclosed: an error either way, reported as an unclosed block.
                None | Some(Token::Eof) => return true,
                _ => {}
            }
            if depth == 0 {
                break;
            }
            close += 1;
        }

        let mut next = close + 1;
        while matches!(self.token_at(next), Some(Token::Newline)) {
            next += 1;
        }
        let same_line = next == close + 1;

        let header_goes_on = match self.token_at(next) {
            Some(Token::Do | Token::Dot | Token::LeftBracket) => true,
            // On a later line, `(` is the block of `if f(x)`, or a statement
            // after the block of `if ready`. Arguments of a plain call that
            // span lines look like a block, unless they start with a literal.
            Some(Token::LeftParen) => {
                same_line
                    || after_member
                    || !self.tokens[first..close].iter().any(|(t, _)| *t == Token::Newline)
                    || self.first_token_is_literal(first)
            }
            Some(
                Token::EqualEqual
                | Token::BangEqual
                | Token::Less
                | Token::LessEqual
                | Token::Greater
                | Token::GreaterEqual
                | Token::Plus
                | Token::Minus
                | Token::Star
                | Token::Slash
                | Token::Percent
                | Token::And
                | Token::Or
                | Token::DotDot,
            ) => same_line,
            _ => false,
        };
        !header_goes_on
    }

    /// Whether the first token from `position` on, past line breaks, is a literal.
    fn first_token_is_literal(&self, mut position: usize) -> bool {
        while matches!(self.token_at(position), Some(Token::Newline)) {
            position += 1;
        }
        matches!(
            self.token_at(position),
            Some(
                Token::Integer(_)
                    | Token::Float(_)
                    | Token::String(_)
                    | Token::Template(_)
                    | Token::Boolean(_)
                    | Token::Null
            )
        )
    }

    fn parse_match_pattern(&mut self) -> DefResult<MatchPattern> {
        match self.advance() {
            Token::Integer(value) => Ok(MatchPattern::Integer(value)),
            Token::Float(value) => Ok(MatchPattern::Float(value)),
            Token::String(value) => Ok(MatchPattern::String(value)),
            Token::Boolean(value) => Ok(MatchPattern::Boolean(value)),
            Token::Null => Ok(MatchPattern::Null),
            Token::Identifier(name) if name == "_" => Ok(MatchPattern::Wildcard),
            Token::Template(_) => Err(literal_only_error("a match pattern", self.current_span)),
            token => Err(self.error_at_current(format!("expected match pattern, found {token}"))),
        }
    }

    fn skip_newlines(&mut self) {
        while self.matches(&Token::Newline) {}
    }

    fn consume(&mut self, expected: &Token, message: &str) -> DefResult<()> {
        if self.matches(expected) {
            Ok(())
        } else {
            Err(self.error_at_peek(format!("{message}, found {}", self.peek())))
        }
    }

    fn consume_identifier(&mut self, message: &str) -> DefResult<String> {
        match self.advance() {
            Token::Identifier(name) => Ok(name),
            token => Err(self.error_at_current(format!("{message}, found {token}"))),
        }
    }

    // Like consume_identifier but also accepts contextual keywords that can be method names.
    fn consume_member_name(&mut self) -> DefResult<String> {
        match self.advance() {
            Token::Identifier(name) => Ok(name),
            Token::Do => Ok("do".to_string()),
            token => Err(self.error_at_current(format!("expected member name after '.', found {token}"))),
        }
    }

    fn matches(&mut self, expected: &Token) -> bool {
        if self.check(expected) {
            if let Some((token, span)) = self.tokens.get(self.position).cloned() {
                self.current_span = span;
                self.note_name(&token, span);
            }
            self.position += 1;
            true
        } else {
            false
        }
    }

    fn check(&self, expected: &Token) -> bool {
        if self.is_at_end() {
            return matches!(expected, Token::Eof);
        }

        std::mem::discriminant(self.peek()) == std::mem::discriminant(expected)
    }

    fn check_next(&self, expected: &Token) -> bool {
        let token = self.peek_at(1);
        std::mem::discriminant(token) == std::mem::discriminant(expected)
    }

    fn advance(&mut self) -> Token {
        let (token, span) = match self.tokens.get(self.position) {
            Some((t, span)) => (t.clone(), *span),
            None => (Token::Eof, self.current_span),
        };
        self.current_span = span;
        self.note_name(&token, span);
        if !self.is_at_end() {
            self.position += 1;
        }
        token
    }

    fn previous(&self) -> &Token {
        &self.tokens[self.position - 1].0
    }

    fn peek(&self) -> &Token {
        self.tokens
            .get(self.position)
            .map(|(t, _)| t)
            .unwrap_or(&Token::Eof)
    }

    fn peek_at(&self, offset: usize) -> &Token {
        self.tokens
            .get(self.position + offset)
            .map(|(t, _)| t)
            .unwrap_or(&Token::Eof)
    }

    fn token_at(&self, position: usize) -> Option<&Token> {
        self.tokens.get(position).map(|(t, _)| t)
    }

    fn peek_span(&self) -> Span {
        self.tokens
            .get(self.position)
            .map(|(_, span)| *span)
            .unwrap_or(self.current_span)
    }

    fn is_at_end(&self) -> bool {
        matches!(self.peek(), Token::Eof)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;

    fn s(stmt: Statement) -> Stmt {
        Stmt::new(stmt)
    }

    fn parse(input: &str) -> Program {
        let tokens = Lexer::new(input).tokenize().unwrap();
        Parser::new(tokens).parse_program().unwrap()
    }

    #[test]
    fn parses_integer_variable_definition() {
        let program = parse("def i as integer");

        assert_eq!(
            program.statements,
            vec![s(Statement::VariableDefinition(VariableDefinition {
                name: "i".to_string(),
                is_const: false,
                type_annotation: Type::Integer,
                initializer: None,
            }))]
        );
    }

    #[test]
    fn parses_float_variable_definition_with_initializer() {
        let program = parse("def price as float(10.5)");

        assert_eq!(
            program.statements,
            vec![s(Statement::VariableDefinition(VariableDefinition {
                name: "price".to_string(),
                is_const: false,
                type_annotation: Type::Float,
                initializer: Some(Expression::Float(10.5)),
            }))]
        );
    }

    #[test]
    fn parses_addition_expression() {
        let program = parse("1 + 2");

        assert_eq!(
            program.statements,
            vec![s(Statement::Expression(Expression::Binary {
                left: Box::new(Expression::Integer(1)),
                operator: BinaryOperator::Add,
                right: Box::new(Expression::Integer(2)),
            }))]
        );
    }

    #[test]
    fn parses_sum_function_definition() {
        let program = parse("def sum as function(a as integer, b as integer) (\n  a + b\n)");

        assert_eq!(program.statements.len(), 1);
        match &program.statements[0].inner {
            Statement::FunctionDefinition(function) => {
                assert_eq!(function.name, "sum");
                assert_eq!(function.params.len(), 2);
                assert_eq!(function.body.len(), 1);
            }
            statement => panic!("expected function definition, found {statement:?}"),
        }
    }

    #[test]
    fn parses_function_call() {
        let program = parse("sum(1, 2)");

        assert_eq!(
            program.statements,
            vec![s(Statement::Expression(Expression::FunctionCall {
                name: "sum".to_string(),
                args: vec![Expression::Integer(1), Expression::Integer(2)],
            }))]
        );
    }

    #[test]
    fn parses_boolean_variable_definition() {
        let program = parse("def ok as boolean");

        assert_eq!(
            program.statements,
            vec![s(Statement::VariableDefinition(VariableDefinition {
                name: "ok".to_string(),
                is_const: false,
                type_annotation: Type::Boolean,
                initializer: None,
            }))]
        );
    }

    #[test]
    fn parses_datetime_variable_definition() {
        let program = parse("def now as datetime");

        assert_eq!(
            program.statements,
            vec![s(Statement::VariableDefinition(VariableDefinition {
                name: "now".to_string(),
                is_const: false,
                type_annotation: Type::DateTime,
                initializer: None,
            }))]
        );
    }

    #[test]
    fn parses_variable_definition_with_initializer() {
        let program = parse("def ok as boolean(true)");

        assert_eq!(
            program.statements,
            vec![s(Statement::VariableDefinition(VariableDefinition {
                name: "ok".to_string(),
                is_const: false,
                type_annotation: Type::Boolean,
                initializer: Some(Expression::Boolean(true)),
            }))]
        );
    }

    #[test]
    fn parses_variable_definition_with_empty_initializer_as_default() {
        let program = parse("def message as string()");

        assert_eq!(
            program.statements,
            vec![s(Statement::VariableDefinition(VariableDefinition {
                name: "message".to_string(),
                is_const: false,
                type_annotation: Type::String,
                initializer: None,
            }))]
        );
    }

    #[test]
    fn parses_for_loop() {
        let program = parse("for name in names (\n  print(name)\n)");

        assert_eq!(program.statements.len(), 1);
        match &program.statements[0].inner {
            Statement::ForLoop(for_loop) => {
                assert_eq!(for_loop.variable, "name");
                assert_eq!(
                    for_loop.iterable,
                    Expression::Identifier("names".to_string())
                );
                assert_eq!(for_loop.body.len(), 1);
            }
            statement => panic!("expected for loop, found {statement:?}"),
        }
    }

    #[test]
    fn parses_if_statement() {
        let program = parse("if true (\n  print(\"ok\")\n)");

        assert_eq!(program.statements.len(), 1);
        match &program.statements[0].inner {
            Statement::IfStatement(if_statement) => {
                assert_eq!(if_statement.condition, Expression::Boolean(true));
                assert_eq!(if_statement.then_body.len(), 1);
                assert!(if_statement.else_body.is_empty());
            }
            statement => panic!("expected if statement, found {statement:?}"),
        }
    }

    #[test]
    fn parses_if_else_statement() {
        let program = parse("if true (\n  print(\"ok\")\n) else (\n  print(\"error\")\n)");

        assert_eq!(
            program.statements,
            vec![s(Statement::IfStatement(IfStatement {
                condition: Expression::Boolean(true),
                then_body: vec![s(Statement::Expression(Expression::FunctionCall {
                    name: "print".to_string(),
                    args: vec![Expression::String("ok".to_string())],
                }))],
                else_body: vec![s(Statement::Expression(Expression::FunctionCall {
                    name: "print".to_string(),
                    args: vec![Expression::String("error".to_string())],
                }))],
            }))]
        );
    }

    #[test]
    fn parses_match_expression() {
        let program = parse("match n (\n  1 => \"one\",\n  _ => \"other\"\n)");

        assert_eq!(
            program.statements,
            vec![s(Statement::Expression(Expression::Match {
                value: Box::new(Expression::Identifier("n".to_string())),
                arms: vec![
                    MatchArm {
                        pattern: MatchPattern::Integer(1),
                        expression: Expression::String("one".to_string()),
                    },
                    MatchArm {
                        pattern: MatchPattern::Wildcard,
                        expression: Expression::String("other".to_string()),
                    },
                ],
            }))]
        );
    }

    #[test]
    fn parses_assignment_with_match_expression() {
        let program =
            parse("message = match status (\n  200 => \"ok\",\n  _ => \"unexpected\"\n)");

        assert_eq!(
            program.statements,
            vec![s(Statement::Assignment(Assignment {
                target: AssignmentTarget::Identifier("message".to_string()),
                operator: AssignmentOperator::Assign,
                expression: Expression::Match {
                    value: Box::new(Expression::Identifier("status".to_string())),
                    arms: vec![
                        MatchArm {
                            pattern: MatchPattern::Integer(200),
                            expression: Expression::String("ok".to_string()),
                        },
                        MatchArm {
                            pattern: MatchPattern::Wildcard,
                            expression: Expression::String("unexpected".to_string()),
                        },
                    ],
                },
            }))]
        );
    }

    #[test]
    fn parses_import_definition() {
        let program = parse("def math as imported(\"imports/math\")");

        assert_eq!(
            program.statements,
            vec![s(Statement::ImportDefinition(ImportDefinition {
                name: "math".to_string(),
                path: "imports/math".to_string(),
            }))]
        );
    }

    #[test]
    fn parses_member_function_call() {
        let program = parse("math.add(10, 12)");

        assert_eq!(
            program.statements,
            vec![s(Statement::Expression(Expression::MemberFunctionCall {
                object: Box::new(Expression::Identifier("math".to_string())),
                name: "add".to_string(),
                args: vec![Expression::Integer(10), Expression::Integer(12)],
            }))]
        );
    }

    #[test]
    fn parses_chained_member_function_call() {
        let program = parse("r.path(\"https://example.com\").do()");

        assert_eq!(
            program.statements,
            vec![s(Statement::Expression(Expression::MemberFunctionCall {
                object: Box::new(Expression::MemberFunctionCall {
                    object: Box::new(Expression::Identifier("r".to_string())),
                    name: "path".to_string(),
                    args: vec![Expression::String("https://example.com".to_string())],
                }),
                name: "do".to_string(),
                args: Vec::new(),
            }))]
        );
    }

    #[test]
    fn parses_member_assignment() {
        let program = parse("math.variable = \"Marcelo\"");

        assert_eq!(
            program.statements,
            vec![s(Statement::Assignment(Assignment {
                target: AssignmentTarget::Member {
                    object: "math".to_string(),
                    member: "variable".to_string(),
                },
                operator: AssignmentOperator::Assign,
                expression: Expression::String("Marcelo".to_string()),
            }))]
        );
    }

    #[test]
    fn parses_equality_expression() {
        let program = parse("1 + 2 == 3");

        assert_eq!(
            program.statements,
            vec![s(Statement::Expression(Expression::Binary {
                left: Box::new(Expression::Binary {
                    left: Box::new(Expression::Integer(1)),
                    operator: BinaryOperator::Add,
                    right: Box::new(Expression::Integer(2)),
                }),
                operator: BinaryOperator::Equal,
                right: Box::new(Expression::Integer(3)),
            }))]
        );
    }

    #[test]
    fn parses_comparison_expression() {
        let program = parse("1 + 2 >= 3");

        assert_eq!(
            program.statements,
            vec![s(Statement::Expression(Expression::Binary {
                left: Box::new(Expression::Binary {
                    left: Box::new(Expression::Integer(1)),
                    operator: BinaryOperator::Add,
                    right: Box::new(Expression::Integer(2)),
                }),
                operator: BinaryOperator::GreaterEqual,
                right: Box::new(Expression::Integer(3)),
            }))]
        );
    }

    #[test]
    fn parses_not_equal_expression() {
        let program = parse("true != false");

        assert_eq!(
            program.statements,
            vec![s(Statement::Expression(Expression::Binary {
                left: Box::new(Expression::Boolean(true)),
                operator: BinaryOperator::NotEqual,
                right: Box::new(Expression::Boolean(false)),
            }))]
        );
    }

    #[test]
    fn parses_boolean_operator_expression() {
        let program = parse("true and false or true");

        assert_eq!(
            program.statements,
            vec![s(Statement::Expression(Expression::Binary {
                left: Box::new(Expression::Binary {
                    left: Box::new(Expression::Boolean(true)),
                    operator: BinaryOperator::And,
                    right: Box::new(Expression::Boolean(false)),
                }),
                operator: BinaryOperator::Or,
                right: Box::new(Expression::Boolean(true)),
            }))]
        );
    }

    #[test]
    fn parses_not_expression() {
        let program = parse("not true or false");

        assert_eq!(
            program.statements,
            vec![s(Statement::Expression(Expression::Binary {
                left: Box::new(Expression::Unary {
                    operator: UnaryOperator::Not,
                    expression: Box::new(Expression::Boolean(true)),
                }),
                operator: BinaryOperator::Or,
                right: Box::new(Expression::Boolean(false)),
            }))]
        );
    }

    #[test]
    fn parses_response_variable_definition_with_multiline_initializer() {
        let program = parse("def res as response(\n  r.path(\"https://example.com\").do()\n)");

        assert_eq!(
            program.statements,
            vec![s(Statement::VariableDefinition(VariableDefinition {
                name: "res".to_string(),
                is_const: false,
                type_annotation: Type::Response,
                initializer: Some(Expression::MemberFunctionCall {
                    object: Box::new(Expression::MemberFunctionCall {
                        object: Box::new(Expression::Identifier("r".to_string())),
                        name: "path".to_string(),
                        args: vec![Expression::String("https://example.com".to_string())],
                    }),
                    name: "do".to_string(),
                    args: Vec::new(),
                }),
            }))]
        );
    }

    #[test]
    fn parses_response_variable_definition_with_block_initializer() {
        let program = parse(
            "def res as response(\n  def accept_header as string(\"application/json\")\n  request(GET).with_var(accept_header).do()\n)",
        );

        assert_eq!(program.statements.len(), 1);
        let Statement::VariableDefinition(variable) = &program.statements[0].inner else {
            panic!("expected variable definition");
        };
        assert_eq!(variable.name, "res");
        assert_eq!(variable.type_annotation, Type::Response);
        let Some(Expression::Block(statements)) = &variable.initializer else {
            panic!("expected block initializer");
        };
        assert_eq!(statements.len(), 2);
    }

    #[test]
    fn parses_request_expression_with_fluent_methods() {
        let program = parse(
            "def res as response(\n  request(GET)\n    .path(\"https://example.com\")\n    .header(tuple(\"Accept\", \"application/json\"))\n    .do()\n)",
        );

        assert_eq!(
            program.statements,
            vec![s(Statement::VariableDefinition(VariableDefinition {
                name: "res".to_string(),
                is_const: false,
                type_annotation: Type::Response,
                initializer: Some(Expression::MemberFunctionCall {
                    object: Box::new(Expression::MemberFunctionCall {
                        object: Box::new(Expression::MemberFunctionCall {
                            object: Box::new(Expression::Request {
                                method: "GET".to_string(),
                            }),
                            name: "path".to_string(),
                            args: vec![Expression::String("https://example.com".to_string())],
                        }),
                        name: "header".to_string(),
                        args: vec![Expression::Tuple(vec![
                            Expression::String("Accept".to_string()),
                            Expression::String("application/json".to_string()),
                        ])],
                    }),
                    name: "do".to_string(),
                    args: Vec::new(),
                }),
            }))]
        );
    }

    #[test]
    fn parses_variable_definition_initialized_with_function_call() {
        let program = parse("def n as integer(sum(10, 12))");

        assert_eq!(
            program.statements,
            vec![s(Statement::VariableDefinition(VariableDefinition {
                name: "n".to_string(),
                is_const: false,
                type_annotation: Type::Integer,
                initializer: Some(Expression::FunctionCall {
                    name: "sum".to_string(),
                    args: vec![Expression::Integer(10), Expression::Integer(12)],
                }),
            }))]
        );
    }

    #[test]
    fn parses_assignment() {
        let program = parse("a = 10");

        assert_eq!(
            program.statements,
            vec![s(Statement::Assignment(Assignment {
                target: AssignmentTarget::Identifier("a".to_string()),
                operator: AssignmentOperator::Assign,
                expression: Expression::Integer(10),
            }))]
        );
    }

    #[test]
    fn parses_compound_assignment() {
        let program = parse("a += 10\nb -= 2");

        assert_eq!(
            program.statements,
            vec![
                s(Statement::Assignment(Assignment {
                    target: AssignmentTarget::Identifier("a".to_string()),
                    operator: AssignmentOperator::AddAssign,
                    expression: Expression::Integer(10),
                })),
                s(Statement::Assignment(Assignment {
                    target: AssignmentTarget::Identifier("b".to_string()),
                    operator: AssignmentOperator::SubtractAssign,
                    expression: Expression::Integer(2),
                })),
            ]
        );
    }

    #[test]
    fn parses_empty_array_literal() {
        let program = parse("array()");

        assert_eq!(
            program.statements,
            vec![s(Statement::Expression(Expression::Array(Vec::new())))]
        );
    }

    #[test]
    fn parses_assert_call() {
        let program = parse("assert(1 + 2 == 3)");

        assert_eq!(
            program.statements,
            vec![s(Statement::Expression(Expression::FunctionCall {
                name: "assert".to_string(),
                args: vec![Expression::Binary {
                    left: Box::new(Expression::Binary {
                        left: Box::new(Expression::Integer(1)),
                        operator: BinaryOperator::Add,
                        right: Box::new(Expression::Integer(2)),
                    }),
                    operator: BinaryOperator::Equal,
                    right: Box::new(Expression::Integer(3)),
                }],
            }))]
        );
    }

    #[test]
    fn parses_assert_call_with_boolean_expression() {
        let program = parse("assert(1 + 2 == 3)");

        assert_eq!(
            program.statements,
            vec![s(Statement::Expression(Expression::FunctionCall {
                name: "assert".to_string(),
                args: vec![Expression::Binary {
                    left: Box::new(Expression::Binary {
                        left: Box::new(Expression::Integer(1)),
                        operator: BinaryOperator::Add,
                        right: Box::new(Expression::Integer(2)),
                    }),
                    operator: BinaryOperator::Equal,
                    right: Box::new(Expression::Integer(3)),
                }],
            }))]
        );
    }

    fn parse_errors(input: &str) -> Vec<String> {
        let tokens = Lexer::new(input).tokenize().unwrap();
        Parser::new(tokens)
            .parse_program_all()
            .unwrap_err()
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn parse_program_all_reports_one_error_per_broken_statement() {
        let errors = parse_errors("def a as (1)\ndef ok as integer(1)\ndef b as (2)\n");
        assert_eq!(
            errors,
            vec![
                "parser error: expected type, found '(' at line 1",
                "parser error: expected type, found '(' at line 3",
            ]
        );
    }

    #[test]
    fn recovery_skips_whole_blocks_chains_and_else_branches() {
        // The broken statements span several lines; their continuation lines
        // must not be reported as errors of their own.
        let errors = parse_errors(
            "if x > 0 (\n  def a as (1)\n)\nelse (\n  print(x)\n)\n\
             def m as mock(GET, \"https://x.com\")\n  .reply(200 200)\n  .then_reply(500)\n\
             def c as (3)\n",
        );
        assert_eq!(errors.len(), 3, "{errors:?}");
        assert!(errors[0].contains("at line 2"), "{errors:?}");
        assert!(errors[2].contains("at line 10"), "{errors:?}");
    }

    #[test]
    fn an_unclosed_bracket_is_a_single_error() {
        let errors = parse_errors("def d as integer(\nprint(1)\ndef e as (2)\n");
        assert_eq!(errors.len(), 1, "{errors:?}");
    }

    #[test]
    fn statements_know_their_span_and_the_names_they_mention() {
        let program = parse("def total as integer(\n  price * qty\n)\nprint(\"{{total}}\")");
        let def = &program.statements[0];
        assert_eq!(def.span, Span::new(1, 1, 21), "a multi-line statement spans its first line");
        assert_eq!(def.span_of("price"), Some(Span::new(2, 3, 5)));
        assert_eq!(def.span_of("qty"), Some(Span::new(2, 11, 3)));
        let print = &program.statements[1];
        assert_eq!(print.span_of("total"), Some(Span::new(4, 10, 5)), "names inside {{...}} count");
        assert_eq!(print.span_of("price"), None, "names belong to their own statement");
    }

    #[test]
    fn nested_statements_keep_their_own_names() {
        let program = parse("if ok (\n  print(inner)\n)");
        let if_stmt = &program.statements[0];
        assert!(if_stmt.span_of("ok").is_some());
        assert_eq!(if_stmt.span_of("inner"), None);
        let Statement::IfStatement(if_statement) = &if_stmt.inner else { panic!() };
        assert_eq!(if_statement.then_body[0].span_of("inner"), Some(Span::new(2, 9, 5)));
    }

    #[test]
    fn syntax_errors_point_at_the_unexpected_token() {
        let tokens = Lexer::new("def a as integer(1)\ndef b as (2)").tokenize().unwrap();
        let error = Parser::new(tokens).parse_program().unwrap_err();
        assert_eq!(error.message(), "expected type, found '('");
        assert_eq!(error.report().unwrap().span, Some(Span::new(2, 10, 1)));
    }
}
