use std::{thread, time::Duration};

use crate::ast::{Expression, FunctionDefinition};
use crate::error::{DefError, DefResult, ErrorCode};
use crate::value::Value;

use super::{coerce_value_to_type, describe_value, new_request_value, printable_value, Interpreter, ScopeFrame, ScopeStack};

/// Largest array `range(start..end)` may produce.
const MAX_RANGE_LEN: i128 = 10_000_000;

impl Interpreter {
    pub(super) fn call_function(
        &mut self,
        name: &str,
        args: &[Expression],
        scopes: &mut ScopeStack,
    ) -> DefResult<Value> {
        if name == "assert" {
            return self.call_assert(args, scopes);
        }
        if name == "delay" {
            return self.call_delay(args, scopes);
        }
        if name == "print" {
            return self.call_print(args, scopes);
        }
        if name == "concat" {
            return self.call_concat(args, scopes);
        }
        if name == "from_cmd_param" {
            return self.call_from_cmd_param(args, scopes);
        }
        if name == "range" {
            return self.call_range(args, scopes);
        }
        if name == "break" {
            if !args.is_empty() {
                return Err(DefError::runtime("break() takes no arguments".to_string()));
            }
            return Err(DefError::LoopBreak);
        }
        if name == "next" {
            if !args.is_empty() {
                return Err(DefError::runtime("next() takes no arguments".to_string()));
            }
            return Err(DefError::LoopNext);
        }

        let function = self
            .functions
            .get(name)
            .cloned()
            .ok_or_else(|| DefError::runtime(format!("undefined function '{name}'"))
            .with_code(ErrorCode::UndefinedFunction).with_focus(name))?;

        let mut values = Vec::with_capacity(args.len());
        for arg in args {
            values.push(self.evaluate_expression(arg, scopes)?);
        }

        self.call_user_function(function, values)
    }

    pub(super) fn call_user_function_with_values(
        &mut self,
        name: &str,
        values: Vec<Value>,
    ) -> DefResult<Value> {
        let function = self
            .functions
            .get(name)
            .cloned()
            .ok_or_else(|| DefError::runtime(format!("undefined function '{name}'"))
            .with_code(ErrorCode::UndefinedFunction).with_focus(name))?;

        self.call_user_function(function, values)
    }

    fn call_user_function(
        &mut self,
        function: FunctionDefinition,
        values: Vec<Value>,
    ) -> DefResult<Value> {
        if function.params.len() != values.len() {
            return Err(DefError::type_error(format!(
                "function '{}' expects {} arguments, got {}",
                function.name,
                function.params.len(),
                values.len()
            )));
        }

        let mut function_scope = ScopeFrame::new();
        for (param, value) in function.params.iter().zip(values) {
            let value = coerce_value_to_type(&param.type_annotation, value)?;
            function_scope.vars.insert(param.name.clone(), value);
        }

        let mut function_scopes = vec![function_scope];
        self.execute_body(&function.body, &mut function_scopes)
            .map_err(|e| match e {
                DefError::LoopBreak => DefError::runtime(
                    "break() called outside of a loop".to_string(),
                ),
                DefError::LoopNext => DefError::runtime(
                    "next() called outside of a loop".to_string(),
                ),
                other => other,
            })
    }

    /// `assert(condition)` or `assert(condition, "message")`. The message is
    /// any string expression (interpolation included) and is appended to the
    /// failure: `assertion failed: <message>`. It is only evaluated when the
    /// assertion fails — except under `def check`, which always evaluates it so
    /// errors in the message are reported without needing a failing run.
    fn call_assert(&mut self, args: &[Expression], scopes: &mut ScopeStack) -> DefResult<Value> {
        if args.is_empty() || args.len() > 2 {
            return Err(DefError::type_error(format!(
                "assert expects a boolean expression and an optional message, got {} arguments",
                args.len()
            )));
        }

        let value = self.evaluate_expression(&args[0], scopes)?;
        let Value::Boolean(passed) = value else {
            return Err(DefError::type_error(
                "assert expects a boolean expression".to_string(),
            ));
        };

        let message = match args.get(1) {
            Some(message) if !passed || self.dry_run => {
                match self.evaluate_expression(message, scopes)? {
                    Value::String(text) => Some(text),
                    other => {
                        return Err(DefError::runtime(format!(
                            "assert message must be a string, got {}",
                            describe_value(&other)
                        )))
                    }
                }
            }
            _ => None,
        };

        if !passed {
            let message = match message {
                Some(message) => format!("assertion failed: {message}"),
                None => "assertion failed".to_string(),
            };
            self.session.record_assertion("assert", Some(message.clone()));
            return Err(DefError::runtime(message)
            .with_code(ErrorCode::AssertionFailed)
            .with_focus("assert"));
        }

        self.session.record_assertion("assert", None);
        Ok(Value::Boolean(passed))
    }

    fn call_delay(&mut self, args: &[Expression], scopes: &mut ScopeStack) -> DefResult<Value> {
        if args.len() != 1 {
            return Err(DefError::type_error(format!(
                "delay expects 1 argument, got {}",
                args.len()
            )));
        }

        // Under dry-run the argument is still evaluated and validated; only the
        // sleep itself is skipped.
        let milliseconds = self.evaluate_expression(&args[0], scopes)?;
        let Value::Integer(milliseconds) = milliseconds else {
            return Err(DefError::type_error(
                "delay expects an integer argument in milliseconds".to_string(),
            ));
        };

        if milliseconds < 0 {
            return Err(DefError::type_error(
                "delay expects a non-negative integer".to_string(),
            ));
        }

        if !self.dry_run {
            thread::sleep(Duration::from_millis(milliseconds as u64));
        }
        Ok(Value::Null)
    }

    fn call_print(&mut self, args: &[Expression], scopes: &mut ScopeStack) -> DefResult<Value> {
        if args.len() != 1 {
            return Err(DefError::type_error(format!(
                "print expects 1 argument, got {}",
                args.len()
            )));
        }

        // Under dry-run the argument is still evaluated so `def check` reports
        // errors in it; only the output is suppressed.
        let output = printable_value(&self.evaluate_expression(&args[0], scopes)?);
        if !self.dry_run {
            self.session.print(&output);
        }
        Ok(Value::Null)
    }

    fn call_concat(&mut self, args: &[Expression], scopes: &mut ScopeStack) -> DefResult<Value> {
        if args.len() < 2 {
            return Err(DefError::type_error(format!(
                "concat expects at least 2 arguments, got {}",
                args.len()
            )));
        }

        let mut output = String::new();
        for arg in args {
            let value = self.evaluate_expression(arg, scopes)?;
            let Value::String(value) = value else {
                return Err(DefError::type_error(
                    "concat expects only string arguments".to_string(),
                ));
            };
            output.push_str(&value);
        }

        Ok(Value::String(output))
    }

    fn call_from_cmd_param(
        &mut self,
        args: &[Expression],
        scopes: &mut ScopeStack,
    ) -> DefResult<Value> {
        if args.is_empty() || args.len() > 2 {
            return Err(DefError::type_error(format!(
                "from_cmd_param expects 1 or 2 arguments, got {}",
                args.len()
            )));
        }

        let name_val = self.evaluate_expression(&args[0], scopes)?;
        let Value::String(param_name) = name_val else {
            return Err(DefError::type_error(
                "from_cmd_param expects a string param name as the first argument".to_string(),
            ));
        };

        let default = if args.len() == 2 {
            Some(self.evaluate_expression(&args[1], scopes)?)
        } else {
            None
        };

        if let Some(raw) = self.params.get(&param_name).cloned() {
            return match &default {
                None => Ok(Value::String(raw)),
                Some(def) => parse_cmd_param(def, &param_name, &raw),
            };
        }

        match default {
            Some(def) => Ok(def),
            None => Err(DefError::runtime(format!("required param '{param_name}' not provided"))
            .with_code(ErrorCode::MissingParam)
                .with_hint(format!("pass --param {param_name}=<value>"))),
        }
    }

    fn call_range(&mut self, args: &[Expression], scopes: &mut ScopeStack) -> DefResult<Value> {
        if args.len() != 1 {
            return Err(DefError::type_error(format!(
                "range expects 1 argument, got {}",
                args.len()
            )));
        }

        let Expression::Range { start, end } = &args[0] else {
            return Err(DefError::type_error(
                "range expects a range expression like range(1..5)".to_string(),
            ));
        };

        let start_val = self.evaluate_expression(start, scopes)?;
        let end_val = self.evaluate_expression(end, scopes)?;

        let (Value::Integer(start_int), Value::Integer(end_int)) = (start_val, end_val) else {
            return Err(DefError::runtime(
                "range bounds must be integers".to_string(),
            ));
        };

        if start_int > end_int {
            return Err(DefError::runtime(format!(
                "range start ({start_int}) must not be greater than end ({end_int})"
            )));
        }

        // `range` materializes an array, so bound its size instead of letting a
        // typo like range(1..10000000000) exhaust memory. i128 avoids overflow
        // when computing the length near the i64 limits.
        let len = i128::from(end_int) - i128::from(start_int) + 1;
        if len > MAX_RANGE_LEN {
            return Err(DefError::runtime(format!(
                "range({start_int}..{end_int}) has {len} elements; the maximum is {MAX_RANGE_LEN}"
            )));
        }

        let items = (start_int..=end_int).map(Value::Integer).collect();
        Ok(Value::Array(items))
    }
}

fn parse_cmd_param(default: &Value, param_name: &str, raw: &str) -> DefResult<Value> {
    match default {
        Value::String(_) => Ok(Value::String(raw.to_string())),
        Value::Integer(_) => raw.parse::<i64>().map(Value::Integer).map_err(|_| {
            DefError::runtime(format!(
                "cannot parse param '{param_name}' value \"{raw}\" as integer"
            ))
        }),
        Value::Float(_) => raw.parse::<f64>().map(Value::Float).map_err(|_| {
            DefError::runtime(format!(
                "cannot parse param '{param_name}' value \"{raw}\" as float"
            ))
        }),
        Value::Boolean(_) => match raw {
            "true" => Ok(Value::Boolean(true)),
            "false" => Ok(Value::Boolean(false)),
            _ => Err(DefError::runtime(format!(
                "cannot parse param '{param_name}' value \"{raw}\" as boolean: expected true or false"
            ))),
        },
        Value::DateTime(_) => {
            use chrono::{DateTime, NaiveDate, TimeZone as _};
            if let Ok(dt) = DateTime::parse_from_rfc3339(raw) {
                return Ok(Value::DateTime(dt.with_timezone(&chrono::Local)));
            }
            if let Ok(date) = NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
                let naive_dt = date.and_hms_opt(0, 0, 0).unwrap();
                return chrono::Local
                    .from_local_datetime(&naive_dt)
                    .single()
                    .map(Value::DateTime)
                    .ok_or_else(|| {
                        DefError::runtime(format!(
                            "cannot parse param '{param_name}' value \"{raw}\" as datetime: ambiguous local time"
                        ))
                    });
            }
            Err(DefError::runtime(format!(
                "cannot parse param '{param_name}' value \"{raw}\" as datetime: \
                 expected RFC3339 (2026-01-15T10:30:00+00:00) or date (2026-01-15)"
            )))
        }
        _ => Err(DefError::runtime(
            "from_cmd_param default must be a string, integer, float, boolean, or datetime value".to_string(),
        )),
    }
}

pub(super) fn request_value_from_initializer(initializer: &Expression) -> DefResult<Value> {
    let method = match initializer {
        Expression::Identifier(method) => method.clone(),
        Expression::String(method) => method.clone(),
        Expression::Interpolated(_) => {
            return Err(DefError::runtime(
                "the HTTP method in request(...) must be a plain string literal or a name like GET: {{...}} interpolation is not allowed here".to_string(),
            ));
        }
        _ => {
            return Err(DefError::type_error(
                "request initializer expects an HTTP method, e.g. request(GET)".to_string(),
            ));
        }
    };

    Ok(new_request_value(&method))
}
