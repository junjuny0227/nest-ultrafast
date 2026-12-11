//! Handler bodies: the supported JavaScript subset lowered to Rust over the runtime's
//! `Value` type, which keeps JavaScript's semantics (`nest_ultrafast_runtime::js`).
//!
//! Each JavaScript construct maps to one runtime operation, so the generated code can be
//! read next to the TypeScript: `a + b` is `js::add(&a, &b)?`, `x.y` is
//! `js::get(&x, "y")?`, and a `TypeError` propagates with `?` like a JavaScript throw.

use crate::{
    ir::{BinaryOp, Expr, Global, LogicalOp, Param, ParamDecorator, Pipe, Route, Stmt, UnaryOp},
    nest::builtin_exception,
};

/// The statements of a handler method `fn x(&self, req: &Request<'_>) -> Outcome`,
/// each line indented by `indent` spaces.
pub fn handler_body(route: &Route, indent: usize) -> Result<Vec<String>, String> {
    let mut out = Lines {
        lines: Vec::new(),
        indent,
    };
    for param in &route.params {
        out.push(format!(
            "let {} = {};",
            local(&param.name),
            param_value(param)
        ));
    }
    statements(&route.body, &mut out)?;
    out.push("Ok(Value::Undefined)".to_owned());
    Ok(out.lines)
}

struct Lines {
    lines: Vec<String>,
    indent: usize,
}

impl Lines {
    fn push(&mut self, line: String) {
        self.lines
            .push(format!("{}{line}", " ".repeat(self.indent)));
    }
}

/// `v_<name>`: never a Rust keyword, never one of the generated code's own names.
pub fn local(name: &str) -> String {
    format!("v_{}", name.replace('$', "_dollar_"))
}

/// What Nest's route params factory passes for the parameter, after its pipes.
fn param_value(param: &Param) -> String {
    let key = param.key.as_deref();
    let mut value = match (param.decorator, key) {
        (ParamDecorator::Param, Some(key)) => format!("req.param({key:?})"),
        (ParamDecorator::Param, None) => "req.params()".to_owned(),
        (ParamDecorator::Query, Some(key)) => format!("req.query_value({key:?})"),
        (ParamDecorator::Query, None) => "req.query()".to_owned(),
        (ParamDecorator::Body, Some(key)) => format!("req.body_value({key:?})"),
        (ParamDecorator::Body, None) => "req.body()".to_owned(),
        // `req.headers[data.toLowerCase()]`
        (ParamDecorator::Headers, Some(key)) => {
            format!("req.header({:?})", key.to_ascii_lowercase())
        }
        (ParamDecorator::Headers, None) => "req.headers()".to_owned(),
    };
    for pipe in &param.pipes {
        let function = match pipe {
            Pipe::ParseIntPipe => "parse_int",
            Pipe::ParseFloatPipe => "parse_float",
            Pipe::ParseBoolPipe => "parse_bool",
        };
        value = format!("pipes::{function}({value})?");
    }
    value
}

fn statements(body: &[Stmt], out: &mut Lines) -> Result<(), String> {
    for statement in body {
        match statement {
            Stmt::Const { name, value } => {
                out.push(format!("let {} = {};", local(name), expr(value)?));
            }
            Stmt::Return { value: None } => out.push("return Ok(Value::Undefined);".to_owned()),
            Stmt::Return { value: Some(value) } => {
                out.push(format!("return Ok({});", expr(value)?));
            }
            Stmt::If {
                test,
                then,
                otherwise,
            } => {
                out.push(format!("if ({}).truthy() {{", expr(test)?));
                block(then, out)?;
                if !otherwise.is_empty() {
                    out.push("} else {".to_owned());
                    block(otherwise, out)?;
                }
                out.push("}".to_owned());
            }
            Stmt::Block { body } => {
                out.push("{".to_owned());
                block(body, out)?;
                out.push("}".to_owned());
            }
            Stmt::Throw {
                exception,
                args,
                status,
            } => out.push(format!("return Err({});", throw(exception, args, *status)?)),
        }
    }
    Ok(())
}

fn block(body: &[Stmt], out: &mut Lines) -> Result<(), String> {
    out.indent += 4;
    let result = statements(body, out);
    out.indent -= 4;
    result
}

fn throw(exception: &str, args: &[Expr], status: Option<u16>) -> Result<String, String> {
    let args: Vec<String> = args.iter().map(expr).collect::<Result<_, _>>()?;
    if exception == "HttpException" {
        let status = status.ok_or("`HttpException` without a constant status")?;
        let response = args.first().map_or("Value::Undefined", String::as_str);
        let options = args
            .get(2)
            .map_or("None".to_owned(), |options| format!("Some(&{options})"));
        return Ok(format!(
            "Thrown::http_exception({response}, {status}, {options})"
        ));
    }
    let (status, description) = builtin_exception(exception)
        .ok_or_else(|| format!("unknown exception class `{exception}`"))?;
    Ok(format!(
        "Thrown::builtin({status}, {description:?}, &[{}])",
        args.join(", ")
    ))
}

/// A Rust expression of type `Value`.
fn expr(e: &Expr) -> Result<String, String> {
    Ok(match e {
        Expr::Undefined => "Value::Undefined".to_owned(),
        Expr::Null => "Value::Null".to_owned(),
        Expr::Bool { value } => format!("Value::Bool({value})"),
        Expr::Number { value } => format!("Value::Number({})", number_literal(value)?),
        Expr::String { value } => format!("Value::str({value:?})"),
        Expr::Local { name } => format!("{}.clone()", local(name)),
        Expr::Member { object, property } => {
            format!("js::get(&{}, {property:?})?", expr(object)?)
        }
        Expr::Template { quasis, values } => {
            if quasis.len() != values.len() + 1 {
                return Err("a template literal needs one more quasi than values".to_owned());
            }
            let values: Vec<String> = values.iter().map(expr).collect::<Result<_, _>>()?;
            format!("js::template(&{quasis:?}, &[{}])?", values.join(", "))
        }
        Expr::Binary { op, left, right } => {
            let (left, right) = (expr(left)?, expr(right)?);
            match op {
                BinaryOp::Add => format!("js::add(&{left}, &{right})?"),
                BinaryOp::StrictEquals => {
                    format!("Value::Bool(js::strict_equals(&{left}, &{right}))")
                }
                BinaryOp::StrictNotEquals => {
                    format!("Value::Bool(!js::strict_equals(&{left}, &{right}))")
                }
            }
        }
        Expr::Logical { op, left, right } => {
            let (left, right) = (expr(left)?, expr(right)?);
            // The right side runs only when needed; the result is an operand, as in JS.
            let take_left = match op {
                LogicalOp::And => "!l.truthy()",
                LogicalOp::Or => "l.truthy()",
                LogicalOp::Nullish => "!l.is_nullish()",
            };
            format!("{{ let l = {left}; if {take_left} {{ l }} else {{ {right} }} }}")
        }
        Expr::Unary { op, operand } => {
            let operand = expr(operand)?;
            match op {
                UnaryOp::Not => format!("Value::Bool(!({operand}).truthy())"),
                UnaryOp::Minus => format!("js::negate(&{operand})?"),
                UnaryOp::Plus => format!("js::to_number(&{operand})?"),
            }
        }
        Expr::Conditional {
            test,
            then,
            otherwise,
        } => format!(
            "if ({}).truthy() {{ {} }} else {{ {} }}",
            expr(test)?,
            expr(then)?,
            expr(otherwise)?
        ),
        Expr::Array { items } => {
            let items: Vec<String> = items.iter().map(expr).collect::<Result<_, _>>()?;
            format!("Value::array(vec![{}])", items.join(", "))
        }
        Expr::Object { properties } => {
            let properties: Vec<String> = properties
                .iter()
                .map(|p| Ok(format!("({:?}, {})", p.key, expr(&p.value)?)))
                .collect::<Result<_, String>>()?;
            format!("Value::object(vec![{}])", properties.join(", "))
        }
        Expr::Call { callee, args } => {
            let arg = args.first().map(expr).transpose()?;
            match (callee, arg) {
                (Global::String, Some(arg)) => format!("js::string(&{arg})?"),
                (Global::String, None) => "Value::str(\"\")".to_owned(),
                (Global::Number, Some(arg)) => format!("js::to_number(&{arg})?"),
                (Global::Number, None) => "Value::Number(0.0)".to_owned(),
                (Global::JsonStringify, Some(arg)) => format!("js::json_stringify(&{arg})?"),
                (Global::JsonStringify, None) => "Value::Undefined".to_owned(),
            }
        }
    })
}

/// A Rust `f64` expression for JavaScript's `String(n)` of a number literal.
fn number_literal(text: &str) -> Result<String, String> {
    Ok(match text {
        "NaN" => "f64::NAN".to_owned(),
        "Infinity" => "f64::INFINITY".to_owned(),
        "-Infinity" => "f64::NEG_INFINITY".to_owned(),
        _ => {
            let value: f64 = text
                .parse()
                .map_err(|_| format!("invalid number literal {text:?}"))?;
            // `{:?}` prints the shortest text that reads back as the same f64.
            format!("{value:?}")
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_literals_round_trip() {
        assert_eq!(number_literal("1e+21").unwrap(), "1e21");
        assert_eq!(number_literal("3.25").unwrap(), "3.25");
        assert_eq!(number_literal("2").unwrap(), "2.0");
        assert_eq!(number_literal("5e-324").unwrap(), "5e-324");
        assert_eq!(number_literal("Infinity").unwrap(), "f64::INFINITY");
    }

    #[test]
    fn locals_cannot_clash_with_keywords() {
        assert_eq!(local("type"), "v_type");
        assert_eq!(local("$x"), "v__dollar_x");
    }
}
