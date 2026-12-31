use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    rc::Rc,
};

use crate::ast::{
    AssignmentOperator, AssignmentTarget, BinaryOperator, EnvVarsLoad, Expression, ForLoop,
    FunctionDefinition, IfStatement, ImportDefinition, InterpolatedPart, MatchArm, Program, Statement, Stmt, Type,
    UnaryOperator, VariableDefinition, WhileLoop,
};
use crate::error::{DefError, DefResult, ErrorCode};
use crate::lexer::Lexer;
use crate::parser::Parser;
use crate::session::Session;
use crate::value::{FileMode, FileValue, MockValue, ResponseValue, Value};

mod collections;
mod datetime;
mod files;
mod functions;
mod http;
mod mock;
mod mock_match;
mod snapshots;
mod strings;
mod values;

use collections::{
    call_array_method, call_array_push_on_global_variable, call_array_push_on_scoped_variable,
    call_tuple_method, get_array_index,
};
use files::{FileState, Files};
use datetime::{call_datetime_method, is_datetime_setter};
use functions::request_value_from_initializer;
use http::{
    apply_request_method, apply_response_xml_ns, call_response_method_in, new_request_value,
    RequestContext, RequestMethodResult,
};
use mock::{call_mock_method, next_mock_id};
pub(crate) use mock_match::{next_mock_step, select_mock, MockCalls, MockRequest};
use strings::call_string_method;
use values::{
    apply_assignment_operator, call_float_method, call_integer_method,
    coerce_assignment, coerce_value_to_type, default_value_for_type, evaluate_boolean_binary,
    evaluate_numeric_binary, evaluate_numeric_comparison, evaluate_unary, is_valid_tuple_value,
    describe_value, pattern_matches, printable_value, values_equal,
};

/// The default name of the snapshot for a request, also a good file name for it.
pub(crate) fn snapshot_name(method: &str, url: &str) -> String {
    snapshots::default_name(method, url, &[])
}

pub(crate) use values::{literal_value, resolve_import_path, undefined_identifier};

pub(super) struct ScopeFrame {
    pub(super) vars: HashMap<String, Value>,
    pub(super) consts: HashSet<String>,
}

impl ScopeFrame {
    pub(super) fn new() -> Self {
        Self { vars: HashMap::new(), consts: HashSet::new() }
    }

    pub(super) fn with_vars(vars: HashMap<String, Value>) -> Self {
        Self { vars, consts: HashSet::new() }
    }
}

type ScopeStack = Vec<ScopeFrame>;

#[derive(Debug)]
pub struct Interpreter {
    variables: HashMap<String, Value>,
    const_vars: HashSet<String>,
    functions: HashMap<String, FunctionDefinition>,
    imports: HashMap<String, Interpreter>,
    base_dir: PathBuf,
    source_file: String,
    pub(crate) dry_run: bool,
    params: HashMap<String, String>,
    file_states: HashMap<String, FileState>,
    dry_run_skipped: Vec<String>,
    /// `def check`: errors of top-level statements, collected so one failing
    /// statement does not hide the problems after it.
    dry_run_errors: Vec<DefError>,
    /// Call count per mock id, for response sequences (`.then_reply(...)`).
    mock_calls: MockCalls,
    /// `def run --update-snapshots`.
    update_snapshots: bool,
    /// Shared with imported modules.
    session: Rc<Session>,
}

impl Default for Interpreter {
    fn default() -> Self {
        Self {
            variables: HashMap::new(),
            const_vars: HashSet::new(),
            functions: HashMap::new(),
            imports: HashMap::new(),
            base_dir: PathBuf::from("."),
            source_file: String::new(),
            dry_run: false,
            params: HashMap::new(),
            file_states: HashMap::new(),
            dry_run_skipped: Vec::new(),
            dry_run_errors: Vec::new(),
            mock_calls: MockCalls::new(),
            update_snapshots: false,
            session: Rc::default(),
        }
    }
}

impl Interpreter {
    #[allow(dead_code)]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_base_dir(base_dir: impl Into<PathBuf>) -> Self {
        Self {
            base_dir: base_dir.into(),
            ..Self::default()
        }
    }

    pub fn with_source_file(mut self, file: impl Into<String>) -> Self {
        self.source_file = file.into();
        self
    }

    pub fn with_dry_run(mut self, dry_run: bool) -> Self {
        self.dry_run = dry_run;
        self
    }

    /// `def run --update-snapshots`: `.snapshot()` and `.mock_with_snapshot()`
    /// re-record, and `assert_snapshot()` saves the response instead of comparing.
    pub fn with_update_snapshots(mut self, update: bool) -> Self {
        self.update_snapshots = update;
        self
    }

    pub fn with_session(mut self, session: Rc<Session>) -> Self {
        self.session = session;
        self
    }

    pub fn with_params(mut self, params: HashMap<String, String>) -> Self {
        self.params = params;
        self
    }

    /// Returns all global mock variables defined in this interpreter after execution.
    pub fn mocks(&self) -> Vec<(String, MockValue)> {
        self.variables
            .iter()
            .filter_map(|(name, v)| {
                if let Value::Mock(m) = v {
                    Some((name.clone(), m.clone()))
                } else {
                    None
                }
            })
            .collect()
    }

    pub fn interpret(&mut self, program: &Program) -> DefResult<Value> {
        let mut last_value = Value::Null;
        let mut scopes = Vec::new();

        for stmt in &program.statements {
            let result = self
                .execute_statement_tolerant(stmt, &mut scopes, false)
                .map_err(|e| match e {
                    DefError::LoopBreak => {
                        self.locate(DefError::runtime("break() called outside of a loop"), stmt)
                    }
                    DefError::LoopNext => {
                        self.locate(DefError::runtime("next() called outside of a loop"), stmt)
                    }
                    e => e,
                });
            match result {
                Ok(value) => last_value = value,
                // `def check` keeps going: what the failed statement would
                // have defined or changed becomes unknown, so the statements
                // after it are still checked without cascading errors.
                Err(error) if self.dry_run => {
                    self.forget_statement_effects(&stmt.inner, &mut scopes);
                    self.dry_run_errors.push(error);
                }
                Err(error) => return Err(error),
            }
        }

        match self.dry_run_errors.first() {
            Some(error) => Err(error.clone()),
            None => Ok(last_value),
        }
    }

    /// Every error `def check` collected from top-level statements, in order.
    /// `interpret` returns the first of them.
    pub fn dry_run_errors(&self) -> &[DefError] {
        &self.dry_run_errors
    }

    fn execute_statement(
        &mut self,
        statement: &Statement,
        scopes: &mut ScopeStack,
    ) -> DefResult<Value> {
        match statement {
            Statement::VariableDefinition(variable) => {
                self.define_variable(variable, scopes)?;
                Ok(Value::Null)
            }
            Statement::ImportDefinition(import) => {
                self.define_import(import)?;
                Ok(Value::Null)
            }
            Statement::EnvVarsLoad(load) => {
                self.load_env_vars(load)?;
                Ok(Value::Null)
            }
            Statement::Assignment(assignment) => {
                self.assign_variable(
                    &assignment.target,
                    assignment.operator,
                    &assignment.expression,
                    scopes,
                )?;
                Ok(Value::Null)
            }
            Statement::ForLoop(for_loop) => self.execute_for_loop(for_loop, scopes),
            Statement::WhileLoop(while_loop) => self.execute_while_loop(while_loop, scopes),
            Statement::IfStatement(if_statement) => self.execute_if_statement(if_statement, scopes),
            Statement::FunctionDefinition(function) => {
                self.functions
                    .insert(function.name.clone(), function.clone());
                Ok(Value::Null)
            }
            Statement::Expression(expression) => self.evaluate_expression(expression, scopes),
        }
    }

    fn define_variable(
        &mut self,
        variable: &VariableDefinition,
        scopes: &mut ScopeStack,
    ) -> DefResult<()> {
        let value = match &variable.initializer {
            Some(initializer) if variable.type_annotation == Type::Request => {
                request_value_from_initializer(initializer)?
            }
            Some(initializer) => {
                let value = self.evaluate_expression(initializer, scopes)?;
                coerce_value_to_type(&variable.type_annotation, value)?
            }
            None => default_value_for_type(&variable.type_annotation),
        };

        if let Some(frame) = scopes.last_mut() {
            frame.vars.insert(variable.name.clone(), value);
            if variable.is_const {
                frame.consts.insert(variable.name.clone());
            }
        } else {
            self.variables.insert(variable.name.clone(), value);
            if variable.is_const {
                self.const_vars.insert(variable.name.clone());
            }
        }
        Ok(())
    }

    fn assign_variable(
        &mut self,
        target: &AssignmentTarget,
        operator: AssignmentOperator,
        expression: &Expression,
        scopes: &mut ScopeStack,
    ) -> DefResult<()> {
        let value = self.evaluate_expression(expression, scopes)?;

        let AssignmentTarget::Identifier(name) = target else {
            return self.assign_import_member(target, operator, value);
        };

        if let Some(current) = get_scoped_variable(scopes, name).cloned() {
            if is_scoped_const(scopes, name) {
                return Err(DefError::runtime(format!(
                    "cannot assign to const variable '{name}'"
                ))
                .with_code(ErrorCode::ConstAssignment).with_focus(name));
            }
            let value = self.apply_assignment_operator(name, current.clone(), operator, value)?;
            let value = coerce_assignment(name, &current, value)?;
            assign_scoped_variable(scopes, name, value)?;
            return Ok(());
        }

        let Some(current) = self.variables.get(name) else {
            return Err(DefError::runtime(format!(
                "invalid assignment: undefined variable '{name}'"
            ))
            .with_code(ErrorCode::UndefinedVariable).with_focus(name));
        };

        if self.const_vars.contains(name) {
            return Err(DefError::runtime(format!(
                "cannot assign to const variable '{name}'"
            ))
            .with_code(ErrorCode::ConstAssignment).with_focus(name));
        }

        let value = self.apply_assignment_operator(name, current.clone(), operator, value)?;
        let value = coerce_assignment(name, current, value)?;
        self.variables.insert(name.to_string(), value);
        Ok(())
    }

    fn assign_import_member(
        &mut self,
        target: &AssignmentTarget,
        operator: AssignmentOperator,
        value: Value,
    ) -> DefResult<()> {
        let AssignmentTarget::Member { object, member } = target else {
            unreachable!();
        };

        let module = self
            .imports
            .get_mut(object)
            .ok_or_else(|| DefError::runtime(format!("undefined import '{object}'"))
            .with_code(ErrorCode::UndefinedImport).with_focus(object))?;

        let Some(current) = module.variables.get(member) else {
            return Err(DefError::runtime(format!(
                "invalid assignment: undefined imported variable '{object}.{member}'"
            ))
            .with_code(ErrorCode::UndefinedVariable).with_focus(member));
        };

        if module.const_vars.contains(member) {
            return Err(DefError::runtime(format!(
                "cannot assign to const imported variable '{object}.{member}'"
            ))
            .with_code(ErrorCode::ConstAssignment).with_focus(member));
        }

        let value = apply_assignment_operator(
            &format!("{object}.{member}"),
            current.clone(),
            operator,
            value,
        )?;
        let value = coerce_assignment(&format!("{object}.{member}"), current, value)?;
        module.variables.insert(member.clone(), value);
        Ok(())
    }

    fn apply_assignment_operator(
        &self,
        name: &str,
        current: Value,
        operator: AssignmentOperator,
        value: Value,
    ) -> DefResult<Value> {
        if matches!(current, Value::Unknown(_)) && operator != AssignmentOperator::Assign {
            return Err(DefError::DryRunUnknown(format!("'{name}'")));
        }
        apply_assignment_operator(name, current, operator, value)
    }

    fn execute_for_loop(
        &mut self,
        for_loop: &ForLoop,
        scopes: &mut ScopeStack,
    ) -> DefResult<Value> {
        let iterable = self.evaluate_expression(&for_loop.iterable, scopes)?;
        let Value::Array(items) = iterable else {
            return Err(DefError::type_error(
                "for loop expects an array expression".to_string(),
            ));
        };

        let mut last_value = Value::Null;

        'outer: for item in items {
            scopes.push(ScopeFrame::with_vars(HashMap::from([(for_loop.variable.clone(), item)])));
            for stmt in &for_loop.body {
                match self.execute_statement_tolerant(stmt, scopes, false) {
                    Ok(v) => last_value = v,
                    Err(DefError::LoopBreak) => {
                        scopes.pop();
                        break 'outer;
                    }
                    Err(DefError::LoopNext) => break,
                    Err(e) => {
                        scopes.pop();
                        return Err(e);
                    }
                }
            }
            scopes.pop();
        }

        Ok(last_value)
    }

    fn execute_while_loop(
        &mut self,
        while_loop: &WhileLoop,
        scopes: &mut ScopeStack,
    ) -> DefResult<Value> {
        let mut last_value = Value::Null;

        loop {
            let condition = self.evaluate_expression(&while_loop.condition, scopes)?;
            let Value::Boolean(condition) = condition else {
                return Err(DefError::runtime(
                    "while condition must evaluate to boolean".to_string(),
                ));
            };
            if !condition {
                break;
            }

            scopes.push(ScopeFrame::new());
            let mut break_loop = false;
            for stmt in &while_loop.body {
                match self.execute_statement_tolerant(stmt, scopes, false) {
                    Ok(v) => last_value = v,
                    Err(DefError::LoopBreak) => {
                        break_loop = true;
                        break;
                    }
                    Err(DefError::LoopNext) => break,
                    Err(e) => {
                        scopes.pop();
                        return Err(e);
                    }
                }
            }
            scopes.pop();
            if break_loop {
                break;
            }
        }

        Ok(last_value)
    }

    fn execute_if_statement(
        &mut self,
        if_statement: &IfStatement,
        scopes: &mut ScopeStack,
    ) -> DefResult<Value> {
        let condition = self.evaluate_expression(&if_statement.condition, scopes)?;
        let Value::Boolean(condition) = condition else {
            return Err(DefError::runtime(
                "if condition must evaluate to boolean".to_string(),
            ));
        };

        let body = if condition {
            &if_statement.then_body
        } else {
            &if_statement.else_body
        };

        self.execute_block(body, scopes)
    }

    fn execute_block(&mut self, body: &[Stmt], scopes: &mut ScopeStack) -> DefResult<Value> {
        scopes.push(ScopeFrame::new());
        let result = self.execute_body(body, scopes);
        scopes.pop();
        result
    }

    /// Runs a block or function body. The value of the last statement is the
    /// body's value, so under dry-run an unknown last statement keeps
    /// propagating (the caller can't use a value we don't have), while earlier
    /// unknown statements are skipped.
    pub(super) fn execute_body(&mut self, body: &[Stmt], scopes: &mut ScopeStack) -> DefResult<Value> {
        let mut last_value = Value::Null;
        for (index, stmt) in body.iter().enumerate() {
            let propagate_unknown = index + 1 == body.len();
            last_value = self.execute_statement_tolerant(stmt, scopes, propagate_unknown)?;
        }
        Ok(last_value)
    }

    /// `execute_statement`, plus dry-run tolerance: when a statement depends on
    /// a live HTTP response that `def check` did not execute
    /// (`DefError::DryRunUnknown`), the statement is skipped instead of failing
    /// the check. A skipped `def` still declares its variable with the type's
    /// default value, so later statements don't report it as undefined.
    ///
    /// An error is positioned at this statement, unless a statement nested in
    /// it (a block, a loop or function body) already did: the innermost
    /// statement is the most precise location.
    pub(super) fn execute_statement_tolerant(
        &mut self,
        stmt: &Stmt,
        scopes: &mut ScopeStack,
        propagate_unknown: bool,
    ) -> DefResult<Value> {
        let start = self.session.assertion_count();
        let result = self.execute_statement(&stmt.inner, scopes);
        let failed_assertion = self.session.finish_statement(start, stmt, &self.source_file);
        match result {
            Err(DefError::DryRunUnknown(what)) if self.dry_run && !propagate_unknown => {
                self.forget_statement_effects(&stmt.inner, scopes);
                self.dry_run_skipped.push(what);
                Ok(Value::Null)
            }
            Err(error) => {
                let error = match failed_assertion {
                    Some(span) => error.at(span),
                    None => error,
                };
                Err(self.locate(error, stmt))
            }
            ok => ok,
        }
    }

    /// Positions `error` at `stmt` in this interpreter's file, keeping any
    /// more precise position it already has.
    fn locate(&self, error: DefError, stmt: &Stmt) -> DefError {
        let error = error.locate(stmt);
        if self.source_file.is_empty() {
            error
        } else {
            error.in_file(&self.source_file)
        }
    }

    /// Dry-run recovery for a statement that did not run to completion: a
    /// `def` still declares its variable, with an unknown value, and anything
    /// the statement would have changed now holds a stale value, so it is
    /// marked unknown too and later statements don't assert on it.
    fn forget_statement_effects(&mut self, statement: &Statement, scopes: &mut ScopeStack) {
        if let Statement::VariableDefinition(variable) = statement {
            let unknown = Value::Unknown(variable.type_annotation.clone());
            if let Some(frame) = scopes.last_mut() {
                frame.vars.insert(variable.name.clone(), unknown);
            } else {
                self.variables.insert(variable.name.clone(), unknown);
            }
        }
        let mut mutated = Vec::new();
        collect_mutated_variables(statement, &mut mutated);
        for name in mutated {
            self.mark_unknown(&name, scopes);
        }
    }

    fn mark_unknown(&mut self, name: &str, scopes: &mut ScopeStack) {
        let slot = match scopes.iter_mut().rev().find_map(|frame| frame.vars.get_mut(name)) {
            Some(slot) => slot,
            None => match self.variables.get_mut(name) {
                Some(slot) => slot,
                None => return, // declared inside the skipped statement: gone
            },
        };
        if let Some(type_annotation) = slot.value_type() {
            *slot = Value::Unknown(type_annotation);
        }
    }

    /// Statements `def check` skipped because they read data from a request it
    /// did not execute. Reported by the CLI so users know what was not verified.
    pub fn dry_run_skipped(&self) -> usize {
        self.dry_run_skipped.len()
            + self.imports.values().map(Interpreter::dry_run_skipped).sum::<usize>()
    }

    fn define_import(&mut self, import: &ImportDefinition) -> DefResult<()> {
        let path = resolve_import_path(&self.base_dir, &import.path);
        self.session.permissions.check_read(&path)?;
        let path_str = path.to_string_lossy().into_owned();
        let source = fs::read_to_string(&path).map_err(|error| {
            DefError::runtime(format!("failed to import '{}': {error}", path.display()))
        })?;

        let mut lexer = Lexer::new(&source);
        let tokens = lexer.tokenize().map_err(|e| e.in_file(&path_str))?;
        let program = Parser::new(tokens)
            .parse_program()
            .map_err(|e| e.in_file(&path_str))?;
        if self.dry_run {
            // `def check` statically resolves imported modules too.
            crate::resolver::resolve_program(&program).map_err(|e| e.in_file(&path_str))?;
        }
        let base_dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
        let mut module = Interpreter::with_base_dir(base_dir)
            .with_source_file(path_str)
            .with_dry_run(self.dry_run)
            .with_update_snapshots(self.update_snapshots)
            .with_session(self.session.clone())
            .with_params(self.params.clone());
        module.interpret(&program)?;

        self.imports.insert(import.name.clone(), module);
        Ok(())
    }

    fn load_env_vars(&self, load: &EnvVarsLoad) -> DefResult<()> {
        let path = if std::path::Path::new(&load.path).is_absolute() {
            std::path::PathBuf::from(&load.path)
        } else {
            self.base_dir.join(&load.path)
        };

        self.session.permissions.check_read(&path)?;
        let content = fs::read_to_string(&path).map_err(|error| {
            DefError::runtime(format!(
                "failed to read env file '{}': {error}",
                path.display()
            ))
        })?;

        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with("//") || line.starts_with('#') {
                continue;
            }
            let Some(eq_pos) = line.find('=') else {
                continue;
            };
            let var_name = line[..eq_pos].trim();
            let var_value = &line[eq_pos + 1..];
            if var_name.is_empty() {
                continue;
            }
            if std::env::var(var_name).is_ok() {
                eprintln!(
                    "warning: env var '{var_name}' defined in '{}' is already set in the system environment — file value ignored",
                    path.display()
                );
            } else {
                std::env::set_var(var_name, var_value);
                self.session.note_env_from_file(var_name);
            }
        }

        Ok(())
    }

    fn evaluate_expression(
        &mut self,
        expression: &Expression,
        scopes: &mut ScopeStack,
    ) -> DefResult<Value> {
        match expression {
            Expression::Integer(value) => Ok(Value::Integer(*value)),
            Expression::Float(value) => Ok(Value::Float(*value)),
            Expression::String(value) => Ok(Value::String(value.clone())),
            Expression::Interpolated(parts) => {
                let mut output = String::new();
                for part in parts {
                    match part {
                        InterpolatedPart::Literal(text) => output.push_str(text),
                        InterpolatedPart::Expression(expression) => {
                            let value = self.evaluate_expression(expression, scopes)?;
                            output.push_str(&printable_value(&value));
                        }
                    }
                }
                Ok(Value::String(output))
            }
            Expression::Boolean(value) => Ok(Value::Boolean(*value)),
            Expression::Null => Ok(Value::Null),
            Expression::Array(items) => {
                let mut values = Vec::with_capacity(items.len());
                for item in items {
                    values.push(self.evaluate_expression(item, scopes)?);
                }
                Ok(Value::Array(values))
            }
            Expression::Tuple(items) => self.evaluate_tuple(items, scopes),
            Expression::Request { method } => Ok(new_request_value(method)),
            Expression::File { mode } => {
                let file_mode = match mode.as_str() {
                    "READ" => FileMode::Read,
                    "WRITE" => FileMode::Write,
                    "APPEND" => FileMode::Append,
                    _ => return Err(DefError::runtime(format!(
                        "invalid file mode '{mode}'; expected READ, WRITE, or APPEND"
                    ))),
                };
                Ok(Value::File(FileValue {
                    path: None,
                    mode: file_mode,
                    is_open: false,
                }))
            }
            Expression::Mock { method, url } => {
                let url_val = self.evaluate_expression(url, scopes)?;
                let Value::String(url) = url_val else {
                    return Err(DefError::runtime("mock URL must be a string".to_string()));
                };
                Ok(Value::Mock(crate::value::MockValue {
                    id: next_mock_id(),
                    method: method.clone(),
                    url,
                    status: 0,
                    body: String::new(),
                    headers: Vec::new(),
                    vars: Vec::new(),
                    delay_ms: 0,
                    configured: false,
                    conditions: Vec::new(),
                    then: Vec::new(),
                }))
            }
            Expression::Identifier(name) => {
                if let Some(value) =
                    get_scoped_variable(scopes, name).or_else(|| self.variables.get(name))
                {
                    return match value {
                        Value::Request(_) => Ok(Value::RequestHandle(name.clone())),
                        Value::Unknown(_) => Err(DefError::DryRunUnknown(format!("'{name}'"))),
                        value => Ok(value.clone()),
                    };
                }

                Err(undefined_identifier(name))
            }
            Expression::Binary {
                left,
                operator,
                right,
            } => {
                // Evaluate both sides before propagating an unknown (dry-run)
                // left operand, so a real error on the right (an undefined
                // name, a bad call) is still reported by `def check`.
                let left = self.evaluate_expression(left, scopes);
                let right = self.evaluate_expression(right, scopes);
                let (left, right) = match (left, right) {
                    (Ok(left), Ok(right)) => (left, right),
                    (Err(DefError::DryRunUnknown(_)), Err(error)) => return Err(error),
                    (Err(error), _) | (_, Err(error)) => return Err(error),
                };
                self.evaluate_binary(left, *operator, right)
            }
            Expression::Unary {
                operator,
                expression,
            } => {
                let value = self.evaluate_expression(expression, scopes)?;
                evaluate_unary(*operator, value)
            }
            Expression::FunctionCall { name, args } => self.call_function(name, args, scopes),
            Expression::MemberAccess { object, member } => self.get_member(object, member, scopes),
            Expression::MemberFunctionCall { object, name, args } => {
                self.call_member_function(object, name, args, scopes)
            }
            Expression::Index { object, index } => self.evaluate_index(object, index, scopes),
            Expression::Match { value, arms } => self.evaluate_match(value, arms, scopes),
            Expression::Block(stmts) => self.execute_block(stmts, scopes),
            Expression::Range { .. } => Err(DefError::runtime(  // only valid inside range()
                "range expression is only valid as an argument to range()".to_string(),
            )),
        }
    }

    fn evaluate_tuple(
        &mut self,
        items: &[Expression],
        scopes: &mut ScopeStack,
    ) -> DefResult<Value> {
        if items.len() != 2 {
            return Err(DefError::type_error(format!(
                "tuple expects 2 arguments, got {}",
                items.len()
            )));
        }

        let key = self.evaluate_expression(&items[0], scopes)?;
        let Value::String(key) = key else {
            return Err(DefError::runtime("tuple key must be a string".to_string()));
        };

        let value = self.evaluate_expression(&items[1], scopes)?;
        if !is_valid_tuple_value(&value) {
            return Err(DefError::runtime(
                "tuple value must be string, integer, float or boolean".to_string(),
            ));
        }

        Ok(Value::Tuple {
            key,
            value: Box::new(value),
        })
    }

    fn evaluate_index(
        &mut self,
        object: &Expression,
        index: &Expression,
        scopes: &mut ScopeStack,
    ) -> DefResult<Value> {
        let object = self.evaluate_expression(object, scopes)?;
        let index = self.evaluate_expression(index, scopes)?;
        get_array_index(object, index)
    }

    fn get_member(
        &mut self,
        object: &Expression,
        member: &str,
        scopes: &mut ScopeStack,
    ) -> DefResult<Value> {
        if let Expression::Identifier(object) = object {
            if self.imports.contains_key(object) {
                return self.get_import_member(object, member);
            }
        }

        let object = self.evaluate_expression(object, scopes)?;
        Err(DefError::runtime(format!(
            "undefined member '{member}' on {}",
            describe_value(&object)
        )))
    }

    fn get_import_member(&self, object: &str, member: &str) -> DefResult<Value> {
        self.imports
            .get(object)
            .ok_or_else(|| DefError::runtime(format!("undefined import '{object}'"))
            .with_code(ErrorCode::UndefinedImport).with_focus(object))?
            .variables
            .get(member)
            .cloned()
            .ok_or_else(|| {
                DefError::runtime(format!("undefined imported member '{object}.{member}'"))
                .with_code(ErrorCode::UndefinedIdentifier).with_focus(member)
            })
            .and_then(|value| match value {
                Value::Unknown(_) => Err(DefError::DryRunUnknown(format!("'{object}.{member}'"))),
                value => Ok(value),
            })
    }

    fn call_response_expect(
        &mut self,
        object: Value,
        args: &[Expression],
        scopes: &mut ScopeStack,
    ) -> DefResult<Value> {
        let response = match &object {
            Value::Response(r) if r.stub => {
                return Err(DefError::DryRunUnknown("response.expect()".to_string()))
            }
            Value::Response(r) => r,
            _ => {
                return Err(DefError::runtime(
                    "expect is only available on response values".to_string(),
                ))
            }
        };

        if args.len() != 1 {
            return Err(DefError::runtime(format!(
                "expect takes 1 predicate, got {}",
                args.len()
            )));
        }

        let status = response.status;
        let ok = response.status >= 200 && response.status < 300;
        let duration = response.duration_ms;
        let size = response.body.len() as i64;
        let body = response.body.clone();
        let content_type = response
            .headers
            .iter()
            .find(|(n, _)| n.to_lowercase() == "content-type")
            .map(|(_, v)| v.clone())
            .unwrap_or_default();

        let mut expect_vars = HashMap::new();
        expect_vars.insert("status".to_string(), Value::Integer(status));
        expect_vars.insert("ok".to_string(), Value::Boolean(ok));
        expect_vars.insert("duration".to_string(), Value::Integer(duration));
        expect_vars.insert("size".to_string(), Value::Integer(size));
        expect_vars.insert("body".to_string(), Value::String(body));
        expect_vars.insert("content_type".to_string(), Value::String(content_type));

        scopes.push(ScopeFrame::with_vars(expect_vars));
        let result = self.evaluate_expression(&args[0], scopes);
        scopes.pop();

        let Value::Boolean(passed) = result? else {
            return Err(DefError::runtime(
                "expect predicate must evaluate to a boolean".to_string(),
            ));
        };

        if !passed {
            let predicate = format_predicate(&args[0]);
            let message = format!(
                "expect({predicate}) failed: status={status}, ok={ok}, duration={duration}ms"
            );
            self.session.record_assertion("expect", Some(message.clone()));
            return Err(DefError::runtime(message)
            .with_code(ErrorCode::ExpectationFailed).with_focus("expect"));
        }

        self.session.record_assertion("expect", None);
        Ok(object)
    }

    fn call_member_function(
        &mut self,
        object: &Expression,
        name: &str,
        args: &[Expression],
        scopes: &mut ScopeStack,
    ) -> DefResult<Value> {
        if name == "expect" {
            let object_val = self.evaluate_expression(object, scopes)?;
            return self.call_response_expect(object_val, args, scopes);
        }

        let mut values = Vec::with_capacity(args.len());
        for arg in args {
            if name == "with_var" {
                let Expression::Identifier(var_name) = arg else {
                    return Err(DefError::type_error(
                        "request.with_var expects a variable identifier".to_string(),
                    ));
                };
                values.push(Value::Tuple {
                    key: var_name.clone(),
                    value: Box::new(self.evaluate_expression(arg, scopes)?),
                });
            } else if name == "type" {
                if let Expression::Identifier(type_name) = arg {
                    values.push(Value::String(type_name.clone()));
                } else {
                    values.push(self.evaluate_expression(arg, scopes)?);
                }
            } else {
                values.push(self.evaluate_expression(arg, scopes)?);
            }
        }

        if let Expression::Identifier(object_name) = object {
            if self.imports.contains_key(object_name) {
                return self
                    .imports
                    .get_mut(object_name)
                    .ok_or_else(|| DefError::runtime(format!("undefined import '{object_name}'"))
                    .with_code(ErrorCode::UndefinedImport).with_focus(object_name))?
                    .call_user_function_with_values(name, values);
            }
        }

        if let Expression::Identifier(object_name) = object {
            if matches!(
                get_scoped_variable(scopes, object_name).or_else(|| self.variables.get(object_name)),
                Some(Value::Unknown(_))
            ) {
                return Err(DefError::DryRunUnknown(format!("'{object_name}'")));
            }
            if name == "push" {
                if is_scoped_const(scopes, object_name) || self.const_vars.contains(object_name) {
                    return Err(DefError::runtime(format!(
                        "cannot call push() on const array '{object_name}'"
                    )));
                }
                if let Some(value) =
                    call_array_push_on_scoped_variable(scopes, object_name, &values)?
                {
                    return Ok(value);
                }
                if let Some(value) =
                    call_array_push_on_global_variable(&mut self.variables, object_name, &values)?
                {
                    return Ok(value);
                }
            }

            if is_datetime_setter(name, values.len()) {
                if let Some(value) = self.call_datetime_setter_on_scoped_variable(
                    scopes,
                    object_name,
                    name,
                    values.clone(),
                )? {
                    return Ok(value);
                }
                if let Some(value) =
                    self.call_datetime_setter_on_global_variable(object_name, name, values.clone())?
                {
                    return Ok(value);
                }
            }

            let is_file_var = matches!(
                get_scoped_variable(scopes, object_name).or_else(|| self.variables.get(object_name.as_str())),
                Some(Value::File(_))
            );
            if is_file_var {
                return self.call_file_method_on_variable(scopes, object_name, name, values);
            }

            let is_response_var = matches!(
                get_scoped_variable(scopes, object_name).or_else(|| self.variables.get(object_name.as_str())),
                Some(Value::Response(_))
            );
            if is_response_var && name == "xml_ns" {
                return self.call_xml_ns_on_variable(scopes, object_name, values);
            }
        }

        let object = self.evaluate_expression(object, scopes)?;

        match object {
            Value::RequestHandle(_) | Value::Request(_) => {
                self.call_request_method(object, name, values)
            }
            Value::Response(response) => {
                // A response `def check` doesn't have can't be asserted on, and
                // recording a snapshot isn't an assertion.
                let asserts = name == "assert_snapshot" && !response.stub && !self.update_snapshots;
                let result = call_response_method_in(
                    response,
                    name,
                    values,
                    &self.base_dir,
                    self.update_snapshots,
                    &self.session,
                );
                if asserts {
                    match &result {
                        Ok(_) => self.session.record_assertion("assert_snapshot", None),
                        // A malformed call never got to compare anything.
                        Err(e) if e.report().is_some_and(|r| r.code == ErrorCode::TypeError) => {}
                        Err(e) => {
                            self.session.record_assertion("assert_snapshot", Some(e.message()))
                        }
                    }
                }
                result
            }
            Value::Array(items) => call_array_method(items, name, values),
            Value::Tuple { key, value } => call_tuple_method(key, *value, name, values),
            Value::DateTime(value) => call_datetime_method(value, name, values),
            Value::String(s) => {
                if let ("from_env_var", [Value::String(variable)]) = (name, values.as_slice()) {
                    self.session.check_env(variable)?;
                }
                call_string_method(&s, name, values)
            }
            Value::Integer(n) => call_integer_method(n, name, values, &self.session),
            Value::Float(f) => call_float_method(f, name, values, &self.session),
            Value::Mock(mock) => {
                let files = Files { base_dir: &self.base_dir, session: &self.session };
                call_mock_method(mock, name, values, files)
            },
            Value::File(file_val) => {
                if name == "path" {
                    if values.len() != 1 {
                        return Err(DefError::type_error(format!(
                            "file.path expects 1 argument, got {}",
                            values.len()
                        )));
                    }
                    let Value::String(path) = values.into_iter().next().unwrap() else {
                        return Err(DefError::type_error(
                            "file.path expects a string argument".to_string(),
                        ));
                    };
                    let mut updated = file_val;
                    updated.path = Some(path);
                    Ok(Value::File(updated))
                } else {
                    Err(DefError::runtime(format!(
                        "file method '{name}' must be called on a named file variable, not an inline expression"
                    )))
                }
            }
            _ => Err(DefError::runtime(format!(
                "member function '{name}' is only available on request, response, array, tuple, datetime, string, integer, float, mock, or file values"
            ))),
        }
    }

    fn call_request_method(
        &mut self,
        object: Value,
        name: &str,
        args: Vec<Value>,
    ) -> DefResult<Value> {
        match object {
            Value::RequestHandle(request_name) => {
                let base_dir = self.base_dir.clone();
                let request = self.variables.get_mut(&request_name).ok_or_else(|| {
                    DefError::runtime(format!("undefined request '{request_name}'"))
                })?;

                let Value::Request(request) = request else {
                    return Err(DefError::runtime(format!(
                        "member function '{request_name}.{name}' is only available on request values"
                    )));
                };

                let mut ctx = RequestContext {
                    base_dir: &base_dir,
                    dry_run: self.dry_run,
                    update_snapshots: self.update_snapshots,
                    mock_calls: &mut self.mock_calls,
                    session: &self.session,
                };
                let result = apply_request_method(request, name, args, &mut ctx)?;
                Ok(match result {
                    RequestMethodResult::Request => Value::RequestHandle(request_name),
                    RequestMethodResult::Value(value) => value,
                })
            }
            Value::Request(mut request) => {
                let base_dir = self.base_dir.clone();
                let mut ctx = RequestContext {
                    base_dir: &base_dir,
                    dry_run: self.dry_run,
                    update_snapshots: self.update_snapshots,
                    mock_calls: &mut self.mock_calls,
                    session: &self.session,
                };
                let result = apply_request_method(&mut request, name, args, &mut ctx)?;
                Ok(match result {
                    RequestMethodResult::Request => Value::Request(request),
                    RequestMethodResult::Value(value) => value,
                })
            }
            _ => Err(DefError::runtime(format!(
                "member function '{name}' is only available on request values"
            ))),
        }
    }

    fn get_file_value(&self, scopes: &ScopeStack, var_name: &str) -> DefResult<FileValue> {
        for frame in scopes.iter().rev() {
            if let Some(Value::File(fv)) = frame.vars.get(var_name) {
                return Ok(fv.clone());
            }
        }
        if let Some(Value::File(fv)) = self.variables.get(var_name) {
            return Ok(fv.clone());
        }
        Err(DefError::runtime(format!(
            "undefined file variable '{var_name}'"
        )))
    }

    fn set_file_value(
        &mut self,
        scopes: &mut ScopeStack,
        var_name: &str,
        file_val: FileValue,
    ) -> DefResult<()> {
        for frame in scopes.iter_mut().rev() {
            if frame.vars.contains_key(var_name) {
                frame.vars.insert(var_name.to_string(), Value::File(file_val));
                return Ok(());
            }
        }
        if self.variables.contains_key(var_name) {
            self.variables
                .insert(var_name.to_string(), Value::File(file_val));
            return Ok(());
        }
        Err(DefError::runtime(format!(
            "undefined file variable '{var_name}'"
        )))
    }

    fn call_file_method_on_variable(
        &mut self,
        scopes: &mut ScopeStack,
        var_name: &str,
        method: &str,
        args: Vec<Value>,
    ) -> DefResult<Value> {
        match method {
            "path" => {
                if args.len() != 1 {
                    return Err(DefError::type_error(format!(
                        "file.path expects 1 argument, got {}",
                        args.len()
                    )));
                }
                let Value::String(path) = args.into_iter().next().unwrap() else {
                    return Err(DefError::type_error(
                        "file.path expects a string argument".to_string(),
                    ));
                };
                let mut fv = self.get_file_value(scopes, var_name)?;
                fv.path = Some(path);
                self.set_file_value(scopes, var_name, fv)?;
                Ok(Value::Null)
            }
            "open" => {
                if !args.is_empty() {
                    return Err(DefError::type_error(format!(
                        "file.open expects 0 arguments, got {}",
                        args.len()
                    )));
                }
                let fv = self.get_file_value(scopes, var_name)?;
                if fv.is_open {
                    return Err(DefError::runtime(format!(
                        "file '{var_name}' is already open"
                    )));
                }
                let path_str = fv.path.as_ref().ok_or_else(|| {
                    DefError::runtime(format!(
                        "file '{var_name}' has no path set; call .path(\"...\") first"
                    ))
                })?;
                let full_path = if Path::new(path_str.as_str()).is_absolute() {
                    PathBuf::from(path_str)
                } else {
                    self.base_dir.join(path_str)
                };
                match fv.mode {
                    FileMode::Read => self.session.permissions.check_read(&full_path)?,
                    FileMode::Write | FileMode::Append => {
                        self.session.permissions.check_write(&full_path)?
                    }
                }
                let state = if self.dry_run && matches!(fv.mode, FileMode::Write | FileMode::Append)
                {
                    FileState::DryRunStub
                } else {
                    match fv.mode {
                        FileMode::Read => {
                            let file = File::open(&full_path).map_err(|e| {
                                DefError::runtime(format!(
                                    "cannot open '{}' for reading: {e}",
                                    full_path.display()
                                ))
                            })?;
                            FileState::Read(files::ReaderState {
                                reader: BufReader::new(file),
                            })
                        }
                        FileMode::Write => {
                            let file = File::create(&full_path).map_err(|e| {
                                DefError::runtime(format!(
                                    "cannot open '{}' for writing: {e}",
                                    full_path.display()
                                ))
                            })?;
                            FileState::Write(BufWriter::new(file))
                        }
                        FileMode::Append => {
                            let file = OpenOptions::new()
                                .append(true)
                                .create(true)
                                .open(&full_path)
                                .map_err(|e| {
                                    DefError::runtime(format!(
                                        "cannot open '{}' for appending: {e}",
                                        full_path.display()
                                    ))
                                })?;
                            FileState::Append(BufWriter::new(file))
                        }
                    }
                };
                self.file_states.insert(var_name.to_string(), state);
                let mut updated = fv;
                updated.is_open = true;
                self.set_file_value(scopes, var_name, updated)?;
                Ok(Value::Null)
            }
            "eof" => {
                if !args.is_empty() {
                    return Err(DefError::type_error(format!(
                        "file.eof expects 0 arguments, got {}",
                        args.len()
                    )));
                }
                let state = self.file_states.get_mut(var_name).ok_or_else(|| {
                    DefError::runtime(format!("file '{var_name}' is not open; call .open() first"))
                })?;
                match state {
                    // Look ahead instead of waiting for a read to come back
                    // empty, so `while not f.eof() do ( f.read_line() )` stops
                    // right after the last line.
                    FileState::Read(rs) => rs
                        .reader
                        .fill_buf()
                        .map(|buffer| Value::Boolean(buffer.is_empty()))
                        .map_err(|e| DefError::runtime(format!("eof error: {e}"))),
                    _ => Err(DefError::runtime(
                        "file.eof is only available for files opened in READ mode".to_string(),
                    )),
                }
            }
            "read_line" => {
                if !args.is_empty() {
                    return Err(DefError::type_error(format!(
                        "file.read_line expects 0 arguments, got {}",
                        args.len()
                    )));
                }
                let state = self.file_states.get_mut(var_name).ok_or_else(|| {
                    DefError::runtime(format!("file '{var_name}' is not open; call .open() first"))
                })?;
                match state {
                    FileState::Read(rs) => {
                        let mut line = String::new();
                        let bytes = rs.reader.read_line(&mut line).map_err(|e| {
                            DefError::runtime(format!("read_line error: {e}"))
                        })?;
                        if bytes == 0 {
                            Ok(Value::String(String::new()))
                        } else {
                            if line.ends_with('\n') {
                                line.pop();
                                if line.ends_with('\r') {
                                    line.pop();
                                }
                            }
                            Ok(Value::String(line))
                        }
                    }
                    _ => Err(DefError::runtime(
                        "file.read_line is only available for files opened in READ mode"
                            .to_string(),
                    )),
                }
            }
            "read_all" => {
                if !args.is_empty() {
                    return Err(DefError::type_error(format!(
                        "file.read_all expects 0 arguments, got {}",
                        args.len()
                    )));
                }
                let state = self.file_states.get_mut(var_name).ok_or_else(|| {
                    DefError::runtime(format!("file '{var_name}' is not open; call .open() first"))
                })?;
                match state {
                    FileState::Read(rs) => {
                        let mut content = String::new();
                        rs.reader.read_to_string(&mut content).map_err(|e| {
                            DefError::runtime(format!("read_all error: {e}"))
                        })?;
                        Ok(Value::String(content))
                    }
                    _ => Err(DefError::runtime(
                        "file.read_all is only available for files opened in READ mode".to_string(),
                    )),
                }
            }
            "write" => {
                if args.len() != 1 {
                    return Err(DefError::type_error(format!(
                        "file.write expects 1 argument, got {}",
                        args.len()
                    )));
                }
                let Value::String(content) = args.into_iter().next().unwrap() else {
                    return Err(DefError::type_error(
                        "file.write expects a string argument".to_string(),
                    ));
                };
                let state = self.file_states.get_mut(var_name).ok_or_else(|| {
                    DefError::runtime(format!("file '{var_name}' is not open; call .open() first"))
                })?;
                match state {
                    FileState::Write(w) | FileState::Append(w) => {
                        w.write_all(content.as_bytes()).map_err(|e| {
                            DefError::runtime(format!("file.write error: {e}"))
                        })?;
                        Ok(Value::Null)
                    }
                    FileState::DryRunStub => Ok(Value::Null),
                    _ => Err(DefError::runtime(
                        "file.write is only available for files opened in WRITE or APPEND mode"
                            .to_string(),
                    )),
                }
            }
            "flush" => {
                if !args.is_empty() {
                    return Err(DefError::type_error(format!(
                        "file.flush expects 0 arguments, got {}",
                        args.len()
                    )));
                }
                let state = self.file_states.get_mut(var_name).ok_or_else(|| {
                    DefError::runtime(format!("file '{var_name}' is not open; call .open() first"))
                })?;
                match state {
                    FileState::Write(w) | FileState::Append(w) => {
                        w.flush().map_err(|e| {
                            DefError::runtime(format!("file.flush error: {e}"))
                        })?;
                        Ok(Value::Null)
                    }
                    FileState::DryRunStub => Ok(Value::Null),
                    _ => Err(DefError::runtime(
                        "file.flush is only available for files opened in WRITE or APPEND mode"
                            .to_string(),
                    )),
                }
            }
            "close" => {
                if !args.is_empty() {
                    return Err(DefError::type_error(format!(
                        "file.close expects 0 arguments, got {}",
                        args.len()
                    )));
                }
                if let Some(state) = self.file_states.remove(var_name) {
                    match state {
                        FileState::Write(mut w) | FileState::Append(mut w) => {
                            w.flush().map_err(|e| {
                                DefError::runtime(format!("file.close flush error: {e}"))
                            })?;
                        }
                        FileState::Read(_) => {}
                        FileState::DryRunStub => {}
                    }
                }
                let mut fv = self.get_file_value(scopes, var_name)?;
                fv.is_open = false;
                self.set_file_value(scopes, var_name, fv)?;
                Ok(Value::Null)
            }
            _ => Err(DefError::runtime(format!(
                "undefined file method '{method}'"
            ))
            .with_code(ErrorCode::UndefinedMethod).with_focus(method)),
        }
    }

    fn get_response_value(&self, scopes: &ScopeStack, var_name: &str) -> DefResult<ResponseValue> {
        for frame in scopes.iter().rev() {
            if let Some(Value::Response(r)) = frame.vars.get(var_name) {
                return Ok(r.clone());
            }
        }
        if let Some(Value::Response(r)) = self.variables.get(var_name) {
            return Ok(r.clone());
        }
        Err(DefError::runtime(format!(
            "undefined response variable '{var_name}'"
        )))
    }

    fn set_response_value(
        &mut self,
        scopes: &mut ScopeStack,
        var_name: &str,
        response: ResponseValue,
    ) -> DefResult<()> {
        for frame in scopes.iter_mut().rev() {
            if frame.vars.contains_key(var_name) {
                frame
                    .vars
                    .insert(var_name.to_string(), Value::Response(response));
                return Ok(());
            }
        }
        if self.variables.contains_key(var_name) {
            self.variables
                .insert(var_name.to_string(), Value::Response(response));
            return Ok(());
        }
        Err(DefError::runtime(format!(
            "undefined response variable '{var_name}'"
        )))
    }

    // `xml_ns` mutates the response's namespace registry in place so later
    // `res.xml(...)` calls on the same named variable can resolve `prefix:tag`
    // path segments — unlike `xml`/`xml_exists`/etc., which only read.
    fn call_xml_ns_on_variable(
        &mut self,
        scopes: &mut ScopeStack,
        var_name: &str,
        args: Vec<Value>,
    ) -> DefResult<Value> {
        let mut response = self.get_response_value(scopes, var_name)?;
        apply_response_xml_ns(&mut response, args)?;
        self.set_response_value(scopes, var_name, response)?;
        Ok(Value::Null)
    }

    fn call_datetime_setter_on_scoped_variable(
        &mut self,
        scopes: &mut ScopeStack,
        object_name: &str,
        name: &str,
        args: Vec<Value>,
    ) -> DefResult<Option<Value>> {
        for frame in scopes.iter_mut().rev() {
            let Some(value) = frame.vars.get_mut(object_name) else {
                continue;
            };

            if frame.consts.contains(object_name) {
                return Err(DefError::runtime(format!(
                    "cannot call '{name}()' on const datetime '{object_name}'"
                )));
            }

            let Value::DateTime(datetime) = value.clone() else {
                return Ok(None);
            };

            let updated = call_datetime_method(datetime, name, args)?;
            *value = updated.clone();
            return Ok(Some(updated));
        }

        Ok(None)
    }

    fn call_datetime_setter_on_global_variable(
        &mut self,
        object_name: &str,
        name: &str,
        args: Vec<Value>,
    ) -> DefResult<Option<Value>> {
        let Some(value) = self.variables.get_mut(object_name) else {
            return Ok(None);
        };

        if self.const_vars.contains(object_name) {
            return Err(DefError::runtime(format!(
                "cannot call '{name}()' on const datetime '{object_name}'"
            )));
        }

        let Value::DateTime(datetime) = value.clone() else {
            return Ok(None);
        };

        let updated = call_datetime_method(datetime, name, args)?;
        *value = updated.clone();
        Ok(Some(updated))
    }

    fn evaluate_match(
        &mut self,
        value: &Expression,
        arms: &[MatchArm],
        scopes: &mut ScopeStack,
    ) -> DefResult<Value> {
        let value = self.evaluate_expression(value, scopes)?;

        for arm in arms {
            if pattern_matches(&arm.pattern, &value) {
                return self.evaluate_expression(&arm.expression, scopes);
            }
        }

        Err(DefError::runtime(format!(
            "match expression did not match value {} (add a `_ => ...` arm as a fallback)",
            describe_value(&value)
        )))
    }

    fn evaluate_binary(
        &self,
        left: Value,
        operator: BinaryOperator,
        right: Value,
    ) -> DefResult<Value> {
        if operator == BinaryOperator::Equal {
            return Ok(Value::Boolean(values_equal(&left, &right)));
        }
        if operator == BinaryOperator::NotEqual {
            return Ok(Value::Boolean(!values_equal(&left, &right)));
        }
        if matches!(operator, BinaryOperator::And | BinaryOperator::Or) {
            return evaluate_boolean_binary(left, operator, right);
        }
        if matches!(
            operator,
            BinaryOperator::Greater
                | BinaryOperator::GreaterEqual
                | BinaryOperator::Less
                | BinaryOperator::LessEqual
        ) {
            return evaluate_numeric_comparison(left, operator, right);
        }

        evaluate_numeric_binary(left, operator, right)
    }
}

/// Variables a statement may change: assignment targets and receivers of
/// method-call statements (`items.push(x)`, `now.year(2026)`), searched
/// recursively through `if`, `for` and `while` bodies.
fn collect_mutated_variables(statement: &Statement, out: &mut Vec<String>) {
    let body = |stmts: &[Stmt], out: &mut Vec<String>| {
        for stmt in stmts {
            collect_mutated_variables(&stmt.inner, out);
        }
    };
    match statement {
        Statement::Assignment(assignment) => {
            if let AssignmentTarget::Identifier(name) = &assignment.target {
                out.push(name.clone());
            }
        }
        Statement::Expression(Expression::MemberFunctionCall { object, name: method, .. }) => {
            // A failed or skipped check leaves the value it checked as it was.
            const READ_ONLY_METHODS: &[&str] = &["expect", "assert_snapshot", "inspect"];
            if READ_ONLY_METHODS.contains(&method.as_str()) {
                return;
            }
            if let Expression::Identifier(name) = object.as_ref() {
                out.push(name.clone());
            }
        }
        Statement::IfStatement(if_statement) => {
            body(&if_statement.then_body, out);
            body(&if_statement.else_body, out);
        }
        Statement::ForLoop(for_loop) => body(&for_loop.body, out),
        Statement::WhileLoop(while_loop) => body(&while_loop.body, out),
        _ => {}
    }
}

fn get_scoped_variable<'a>(scopes: &'a ScopeStack, name: &str) -> Option<&'a Value> {
    scopes.iter().rev().find_map(|frame| frame.vars.get(name))
}

fn is_scoped_const(scopes: &ScopeStack, name: &str) -> bool {
    for frame in scopes.iter().rev() {
        if frame.vars.contains_key(name) {
            return frame.consts.contains(name);
        }
    }
    false
}

fn assign_scoped_variable(scopes: &mut ScopeStack, name: &str, value: Value) -> DefResult<()> {
    for frame in scopes.iter_mut().rev() {
        if frame.vars.contains_key(name) {
            if frame.consts.contains(name) {
                return Err(DefError::runtime(format!(
                    "cannot assign to const variable '{name}'"
                ))
                .with_code(ErrorCode::ConstAssignment).with_focus(name));
            }
            frame.vars.insert(name.to_string(), value);
            return Ok(());
        }
    }

    Err(DefError::runtime(format!(
        "invalid assignment: undefined local variable '{name}'"
    ))
    .with_code(ErrorCode::UndefinedVariable).with_focus(name))
}

fn format_predicate(expr: &Expression) -> String {
    match expr {
        Expression::Identifier(name) => name.clone(),
        Expression::Integer(n) => n.to_string(),
        Expression::Float(f) => f.to_string(),
        Expression::String(s) => format!("\"{s}\""),
        Expression::Boolean(b) => b.to_string(),
        Expression::Binary {
            left,
            operator,
            right,
        } => {
            let op = match operator {
                BinaryOperator::Equal => "==",
                BinaryOperator::NotEqual => "!=",
                BinaryOperator::Greater => ">",
                BinaryOperator::GreaterEqual => ">=",
                BinaryOperator::Less => "<",
                BinaryOperator::LessEqual => "<=",
                BinaryOperator::And => "and",
                BinaryOperator::Or => "or",
                BinaryOperator::Add => "+",
                BinaryOperator::Subtract => "-",
                BinaryOperator::Multiply => "*",
                BinaryOperator::Divide => "/",
                BinaryOperator::Modulo => "%",
            };
            format!("{} {op} {}", format_predicate(left), format_predicate(right))
        }
        Expression::Unary {
            operator: UnaryOperator::Not,
            expression,
        } => format!("not {}", format_predicate(expression)),
        _ => "...".to_string(),
    }
}

#[cfg(test)]
mod tests;
