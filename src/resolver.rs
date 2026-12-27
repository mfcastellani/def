//! Static name resolution for `def check`.
//!
//! The dry-run interpreter only sees the code paths it actually executes, so a
//! typo inside an `if` branch that isn't taken, a loop over an empty array, or
//! a function that is never called would pass `def check`. This pass walks the
//! whole program once, without running it, and reports identifiers and
//! functions that cannot be resolved anywhere.
//!
//! It is deliberately lenient about *order*: a name counts as defined in a
//! scope if it is declared anywhere in that scope. Use-before-definition on an
//! executed path is still caught by the dry-run interpreter.

use std::collections::HashSet;

use crate::ast::{
    AssignmentTarget, Expression, InterpolatedPart, Program, Statement, Stmt, Type,
};
use crate::error::{DefError, DefResult, ErrorCode};

/// Functions implemented by the interpreter itself.
pub(crate) const BUILTIN_FUNCTIONS: &[&str] = &[
    "assert", "delay", "print", "concat", "from_cmd_param", "range", "break", "next",
];

/// Names available inside a `response.expect(...)` predicate.
pub(crate) const EXPECT_FIELDS: &[&str] = &["status", "ok", "duration", "size", "body", "content_type"];

/// Member methods whose identifier arguments are names, not variables:
/// `.type(JSON)`.
const NAME_ARGUMENT_METHODS: &[&str] = &["type"];

/// Reports the first unresolved name, if any.
pub fn resolve_program(program: &Program) -> DefResult<()> {
    match resolve_program_all(program).into_iter().next() {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// Every unresolved name in the program: at most one per statement, so a
/// typo is not reported once for each place the statement mentions it.
pub fn resolve_program_all(program: &Program) -> Vec<DefError> {
    let mut resolver = Resolver::default();

    // Top-level names (variables, imports, env loads) and all function names
    // are visible from everywhere, including function bodies.
    let mut globals = HashSet::new();
    declare_block(&program.statements, &mut globals);
    collect_functions(&program.statements, &mut resolver.functions);
    resolver.scopes.push(globals);

    // resolve_body records errors per statement and never fails itself.
    let _ = resolver.resolve_body(&program.statements, false);
    resolver.errors
}

#[derive(Default)]
struct Resolver {
    scopes: Vec<HashSet<String>>,
    functions: HashSet<String>,
    errors: Vec<DefError>,
}

/// Names a block declares directly (not inside nested blocks).
fn declare_block(statements: &[Stmt], names: &mut HashSet<String>) {
    for stmt in statements {
        match &stmt.inner {
            Statement::VariableDefinition(variable) => {
                names.insert(variable.name.clone());
            }
            Statement::ImportDefinition(import) => {
                names.insert(import.name.clone());
            }
            Statement::EnvVarsLoad(load) => {
                names.insert(load.name.clone());
            }
            _ => {}
        }
    }
}

/// Every function defined anywhere in the program. Functions are registered
/// globally by the interpreter, even when defined inside a block.
fn collect_functions(statements: &[Stmt], functions: &mut HashSet<String>) {
    for stmt in statements {
        match &stmt.inner {
            Statement::FunctionDefinition(function) => {
                functions.insert(function.name.clone());
                collect_functions(&function.body, functions);
            }
            Statement::IfStatement(if_statement) => {
                collect_functions(&if_statement.then_body, functions);
                collect_functions(&if_statement.else_body, functions);
            }
            Statement::ForLoop(for_loop) => collect_functions(&for_loop.body, functions),
            Statement::WhileLoop(while_loop) => collect_functions(&while_loop.body, functions),
            _ => {}
        }
    }
}

impl Resolver {
    /// Adds "did you mean 'name'?" to an error about the variable `name`
    /// when a name in scope is a likely typo fix.
    fn suggest_variable(&self, error: DefError, name: &str) -> DefError {
        let candidates = self.scopes.iter().flatten().map(String::as_str);
        error.or_hint(suggestion(name, candidates))
    }

    fn is_defined(&self, name: &str) -> bool {
        self.scopes.iter().any(|scope| scope.contains(name))
    }

    /// Resolves a list of statements. `new_scope` is false for the program's
    /// top level, whose scope was already pushed with the globals.
    fn resolve_body(&mut self, statements: &[Stmt], new_scope: bool) -> DefResult<()> {
        if new_scope {
            let mut names = HashSet::new();
            declare_block(statements, &mut names);
            self.scopes.push(names);
        }
        for stmt in statements {
            if let Err(error) = self.resolve_statement(&stmt.inner) {
                self.errors.push(error.locate(stmt));
            }
        }
        if new_scope {
            self.scopes.pop();
        }
        Ok(())
    }

    fn with_scope(
        &mut self,
        names: HashSet<String>,
        f: impl FnOnce(&mut Self) -> DefResult<()>,
    ) -> DefResult<()> {
        self.scopes.push(names);
        let result = f(self);
        self.scopes.pop();
        result
    }

    fn resolve_statement(&mut self, statement: &Statement) -> DefResult<()> {
        match statement {
            Statement::VariableDefinition(variable) => match &variable.initializer {
                // `request(GET)`: the identifier is the HTTP method.
                Some(Expression::Identifier(_)) if variable.type_annotation == Type::Request => {
                    Ok(())
                }
                Some(initializer) => self.resolve_expression(initializer),
                None => Ok(()),
            },
            Statement::ImportDefinition(_) | Statement::EnvVarsLoad(_) => Ok(()),
            Statement::Assignment(assignment) => {
                match &assignment.target {
                    AssignmentTarget::Identifier(name) if !self.is_defined(name) => {
                        let error = DefError::runtime(format!(
                            "invalid assignment: undefined variable '{name}'"
                        ))
                        .with_code(ErrorCode::UndefinedVariable)
                        .with_focus(name);
                        return Err(self.suggest_variable(error, name));
                    }
                    AssignmentTarget::Member { object, .. } if !self.is_defined(object) => {
                        let error = DefError::runtime(format!("undefined import '{object}'"))
                            .with_code(ErrorCode::UndefinedImport)
                            .with_focus(object);
                        return Err(self.suggest_variable(error, object));
                    }
                    _ => {}
                }
                self.resolve_expression(&assignment.expression)
            }
            Statement::ForLoop(for_loop) => {
                self.resolve_expression(&for_loop.iterable)?;
                let names = HashSet::from([for_loop.variable.clone()]);
                self.with_scope(names, |this| this.resolve_body(&for_loop.body, true))
            }
            Statement::WhileLoop(while_loop) => {
                self.resolve_expression(&while_loop.condition)?;
                self.resolve_body(&while_loop.body, true)
            }
            Statement::IfStatement(if_statement) => {
                self.resolve_expression(&if_statement.condition)?;
                self.resolve_body(&if_statement.then_body, true)?;
                self.resolve_body(&if_statement.else_body, true)
            }
            Statement::FunctionDefinition(function) => {
                // A function body sees its parameters, its own locals, and the
                // globals — not the locals of the block it is defined in.
                let saved = std::mem::take(&mut self.scopes);
                self.scopes.push(saved.first().cloned().unwrap_or_default());
                let params = function.params.iter().map(|p| p.name.clone()).collect();
                let result =
                    self.with_scope(params, |this| this.resolve_body(&function.body, true));
                self.scopes = saved;
                result
            }
            Statement::Expression(expression) => self.resolve_expression(expression),
        }
    }

    fn resolve_all(&mut self, expressions: &[Expression]) -> DefResult<()> {
        expressions.iter().try_for_each(|e| self.resolve_expression(e))
    }

    fn resolve_expression(&mut self, expression: &Expression) -> DefResult<()> {
        match expression {
            Expression::Integer(_)
            | Expression::Float(_)
            | Expression::String(_)
            | Expression::Boolean(_)
            | Expression::Null
            | Expression::Request { .. }
            | Expression::File { .. } => Ok(()),
            Expression::Interpolated(parts) => parts.iter().try_for_each(|part| match part {
                InterpolatedPart::Literal(_) => Ok(()),
                InterpolatedPart::Expression(expression) => self.resolve_expression(expression),
            }),
            Expression::Array(items) | Expression::Tuple(items) => self.resolve_all(items),
            Expression::Mock { url, .. } => self.resolve_expression(url),
            Expression::Identifier(name) => {
                if self.is_defined(name) {
                    Ok(())
                } else {
                    Err(self.suggest_variable(crate::interpreter::undefined_identifier(name), name))
                }
            }
            Expression::Binary { left, right, .. } => {
                self.resolve_expression(left)?;
                self.resolve_expression(right)
            }
            Expression::Unary { expression, .. } => self.resolve_expression(expression),
            Expression::FunctionCall { name, args } => {
                if !BUILTIN_FUNCTIONS.contains(&name.as_str()) && !self.functions.contains(name) {
                    let candidates = BUILTIN_FUNCTIONS
                        .iter()
                        .copied()
                        .chain(self.functions.iter().map(String::as_str));
                    return Err(DefError::runtime(format!("undefined function '{name}'"))
                        .with_code(ErrorCode::UndefinedFunction)
                        .with_focus(name)
                        .or_hint(suggestion(name, candidates)));
                }
                self.resolve_all(args)
            }
            Expression::MemberAccess { object, .. } => self.resolve_expression(object),
            Expression::MemberFunctionCall { object, name, args } => {
                self.resolve_expression(object)?;
                if name == "expect" {
                    let fields = EXPECT_FIELDS.iter().map(|f| f.to_string()).collect();
                    return self.with_scope(fields, |this| this.resolve_all(args));
                }
                if NAME_ARGUMENT_METHODS.contains(&name.as_str()) {
                    return args.iter().try_for_each(|arg| match arg {
                        Expression::Identifier(_) => Ok(()),
                        other => self.resolve_expression(other),
                    });
                }
                self.resolve_all(args)
            }
            Expression::Index { object, index } => {
                self.resolve_expression(object)?;
                self.resolve_expression(index)
            }
            Expression::Match { value, arms } => {
                self.resolve_expression(value)?;
                arms.iter().try_for_each(|arm| self.resolve_expression(&arm.expression))
            }
            Expression::Block(statements) => self.resolve_body(statements, true),
            Expression::Range { start, end } => {
                self.resolve_expression(start)?;
                self.resolve_expression(end)
            }
        }
    }
}

/// "did you mean '…'?" when one of `candidates` is close to `name`.
fn suggestion<'a>(name: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<String> {
    crate::diagnostic::closest_match(name, candidates)
        .map(|suggestion| format!("did you mean '{suggestion}'?"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    fn resolve(source: &str) -> DefResult<()> {
        let tokens = Lexer::new(source).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        resolve_program(&program)
    }

    fn error(source: &str) -> String {
        match resolve(source).unwrap_err() {
            DefError::Runtime(message) => message.to_string(),
            other => panic!("expected runtime error, got {other:?}"),
        }
    }

    #[test]
    fn reports_undefined_identifier_in_branch_not_taken() {
        assert_eq!(
            error("if false (\n  print(undefined_var)\n)"),
            "undefined identifier 'undefined_var' at line 2"
        );
        assert_eq!(
            error("def x as integer(1)\nif x == 1 ( print(x) ) else ( print(nope) )"),
            "undefined identifier 'nope' at line 2"
        );
    }

    #[test]
    fn reports_errors_in_uncalled_functions_and_empty_loops() {
        assert_eq!(
            error("def f as function(a as integer) (\n  a + b\n)"),
            "undefined identifier 'b' at line 2"
        );
        assert_eq!(
            error("for i in array() (\n  print(missing)\n)"),
            "undefined identifier 'missing' at line 2"
        );
    }

    #[test]
    fn reports_undefined_functions_and_assignment_targets() {
        assert_eq!(error("if false ( print(g()) )"), "undefined function 'g' at line 1");
        assert_eq!(
            error("if false ( zz = 1 )"),
            "invalid assignment: undefined variable 'zz' at line 1"
        );
    }

    #[test]
    fn reports_undefined_names_inside_interpolation() {
        assert_eq!(
            error("if false ( print(\"{{typo}}\") )"),
            "undefined identifier 'typo' at line 1"
        );
    }

    #[test]
    fn functions_see_globals_and_params_but_not_block_locals() {
        assert!(resolve(
            "def base as string(\"x\")\n\
             def f as function(a as string) ( concat(base, a, later) )\n\
             def later as string(\"z\")"
        )
        .is_ok());
        assert_eq!(
            error("if true (\n  def local as integer(1)\n  def f as function() ( local )\n)"),
            "undefined identifier 'local' at line 3"
        );
    }

    #[test]
    fn accepts_special_name_positions() {
        assert!(resolve(
            r#"
def r as request(GET)
def m as mock(GET, "https://a.example/").reply(200, "x")
def t as string("v")
def res as response(
  request(POST).path("https://a.example/").type(JSON).with_var(t).with_mocks(m).do()
)
res.expect(status == 200 and ok and duration < 10 and size > 0)
for n in range(1..3) ( print(n) )
while false do ( break() )
def math as imported("math")
math.value = 1
print(math.add(1, 2))
"#
        )
        .is_ok());
    }

    fn errors(source: &str) -> Vec<String> {
        let tokens = Lexer::new(source).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        resolve_program_all(&program).iter().map(ToString::to_string).collect()
    }

    #[test]
    fn reports_every_unresolved_name_with_suggestions() {
        assert_eq!(
            errors(
                "def name as string(\"x\")\nprint(nmae)\nif true (\n  print(other)\n)\nprnt(name)\nnmae = \"y\"\n"
            ),
            vec![
                "runtime error: undefined identifier 'nmae' at line 2 — did you mean 'name'?",
                "runtime error: undefined identifier 'other' at line 4",
                "runtime error: undefined function 'prnt' at line 6 — did you mean 'print'?",
                "runtime error: invalid assignment: undefined variable 'nmae' at line 7 — did you mean 'name'?",
            ]
        );
    }

    #[test]
    fn keeps_existing_hints_instead_of_suggesting() {
        assert_eq!(
            errors("def nul as integer(1)\nprint(nil)\n"),
            vec!["runtime error: undefined identifier 'nil' at line 2 — DefLang uses null"]
        );
    }

    #[test]
    fn errors_point_at_the_unresolved_name() {
        let tokens = Lexer::new("def name as string(\"x\")\nprint(\"hi {{nmae}}\")").tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        let errors = resolve_program_all(&program);
        let report = errors[0].report().unwrap();
        assert_eq!(report.code, crate::error::ErrorCode::UndefinedIdentifier);
        assert_eq!(report.span, Some(crate::error::Span::new(2, 13, 4)));
        assert_eq!(report.hint.as_deref(), Some("did you mean 'name'?"));
    }
}
