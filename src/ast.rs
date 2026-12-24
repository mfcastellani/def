use crate::error::Span;

#[derive(Debug, Clone)]
pub struct Stmt {
    pub inner: Statement,
    /// From the statement's first token to the last token on that line.
    pub span: Span,
    /// Every name the statement mentions directly (identifiers, function and
    /// method names, names inside `{{...}}`), in source order, not counting
    /// nested statements, which have their own. Errors about a name use it to
    /// point at the name instead of at the start of the statement.
    pub names: Vec<(String, Span)>,
}

impl Stmt {
    /// A statement with no source position, for tests and synthesized code.
    #[cfg(test)]
    pub fn new(inner: Statement) -> Stmt {
        Stmt { inner, span: Span::default(), names: Vec::new() }
    }

    /// Where `name` first appears in this statement.
    pub fn span_of(&self, name: &str) -> Option<Span> {
        self.names.iter().find(|(n, _)| n == name).map(|(_, span)| *span)
    }
}

impl PartialEq for Stmt {
    fn eq(&self, other: &Self) -> bool {
        self.inner == other.inner
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub statements: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    VariableDefinition(VariableDefinition),
    ImportDefinition(ImportDefinition),
    EnvVarsLoad(EnvVarsLoad),
    Assignment(Assignment),
    ForLoop(ForLoop),
    WhileLoop(WhileLoop),
    IfStatement(IfStatement),
    FunctionDefinition(FunctionDefinition),
    Expression(Expression),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ForLoop {
    pub variable: String,
    pub iterable: Expression,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WhileLoop {
    pub condition: Expression,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IfStatement {
    pub condition: Expression,
    pub then_body: Vec<Stmt>,
    pub else_body: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportDefinition {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnvVarsLoad {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VariableDefinition {
    pub name: String,
    pub is_const: bool,
    pub type_annotation: Type,
    pub initializer: Option<Expression>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Assignment {
    pub target: AssignmentTarget,
    pub operator: AssignmentOperator,
    pub expression: Expression,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignmentOperator {
    Assign,
    AddAssign,
    SubtractAssign,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AssignmentTarget {
    Identifier(String),
    Member { object: String, member: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDefinition {
    pub name: String,
    pub params: Vec<Parameter>,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub name: String,
    pub type_annotation: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    Integer,
    Float,
    String,
    Boolean,
    Array,
    Tuple,
    DateTime,
    Request,
    Response,
    Mock,
    File,
}

/// The type's keyword as written in source (`integer`, `response`, …).
impl std::fmt::Display for Type {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Type::Integer => "integer",
            Type::Float => "float",
            Type::String => "string",
            Type::Boolean => "boolean",
            Type::Array => "array",
            Type::Tuple => "tuple",
            Type::DateTime => "datetime",
            Type::Request => "request",
            Type::Response => "response",
            Type::Mock => "mock",
            Type::File => "file",
        })
    }
}

/// One piece of an interpolated string literal (`"id={{user.id}}"`).
#[derive(Debug, Clone, PartialEq)]
pub enum InterpolatedPart {
    Literal(String),
    Expression(Expression),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expression {
    Integer(i64),
    Float(f64),
    String(String),
    /// A string literal with `{{expression}}` placeholders, evaluated to a
    /// `string` each time the expression is evaluated.
    Interpolated(Vec<InterpolatedPart>),
    Boolean(bool),
    Null,
    Array(Vec<Expression>),
    Tuple(Vec<Expression>),
    Request {
        method: String,
    },
    Mock {
        method: String,
        url: Box<Expression>,
    },
    File {
        mode: String,
    },
    Identifier(String),
    Binary {
        left: Box<Expression>,
        operator: BinaryOperator,
        right: Box<Expression>,
    },
    Unary {
        operator: UnaryOperator,
        expression: Box<Expression>,
    },
    FunctionCall {
        name: String,
        args: Vec<Expression>,
    },
    MemberAccess {
        object: Box<Expression>,
        member: String,
    },
    MemberFunctionCall {
        object: Box<Expression>,
        name: String,
        args: Vec<Expression>,
    },
    Index {
        object: Box<Expression>,
        index: Box<Expression>,
    },
    Match {
        value: Box<Expression>,
        arms: Vec<MatchArm>,
    },
    Block(Vec<Stmt>),
    Range {
        start: Box<Expression>,
        end: Box<Expression>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatchArm {
    pub pattern: MatchPattern,
    pub expression: Expression,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MatchPattern {
    Integer(i64),
    Float(f64),
    String(String),
    Boolean(bool),
    Null,
    Wildcard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOperator {
    Add,
    Subtract,
    Multiply,
    Divide,
    Modulo,
    Equal,
    NotEqual,
    Greater,
    GreaterEqual,
    Less,
    LessEqual,
    And,
    Or,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOperator {
    Not,
}
