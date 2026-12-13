//! Method bodies: the supported JavaScript subset lowered to Rust over the runtime's
//! `Value` type, which keeps JavaScript's semantics (`nest_ultrafast_runtime::js`).
//!
//! Each JavaScript construct maps to one runtime operation, so the generated code can be
//! read next to the TypeScript: `a + b` is `js::add(&a, &b)?`, `x.y` is
//! `js::get(&x, "y")?`, and a `TypeError` propagates with `?` like a JavaScript throw.
//! `this.field` is a [`Field`](nest_ultrafast_runtime::di::Field) of the class's struct,
//! `this.service.method()` a Rust method call on the injected instance, and an arrow
//! function passed to an array method a Rust closure.

use std::collections::{HashMap, HashSet};

use crate::{
    codegen::meta_key,
    ir::{
        ArrayMethod, AssignOp, BinaryOp, Expr, Global, LogicalOp, Param, ParamDecorator, ParamKind,
        Property, Receiver, ReflectMethod, ReflectTarget, RxOperatorKind, Stmt, Target, UnaryOp,
        UpdateOp,
    },
    nest::builtin_exception,
};

/// A method's Rust name and its number of parameters.
#[derive(Clone, Debug)]
pub struct MethodName {
    pub ident: String,
    pub arity: usize,
    /// The kinds of the parameters (empty when every one is a value).
    pub kinds: Vec<ParamKind>,
}

/// What lowering needs to know about the classes: the Rust name of every method,
/// keyed by `(class id, TypeScript method name)`.
pub struct Ctx<'a> {
    pub methods: &'a HashMap<(String, String), MethodName>,
    /// The dependencies of the class being lowered whose methods are called by name
    /// ([`crate::wiring::Shape::Dynamic`]).
    pub dynamic: HashSet<String>,
}

/// The statements of a method body, each line indented by `indent` spaces. The body
/// refers to the instance as `this` (a `&Arc<Self>`), so the same lines work in a plain
/// method and inside the `async` block of an async one.
pub fn function_body(body: &[Stmt], ctx: &Ctx<'_>, indent: usize) -> Result<Vec<String>, String> {
    let mut out = Lines {
        lines: Vec::new(),
        indent,
    };
    statements(body, ctx, &mut out)?;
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

/// The function that creates an instance of an entity: `entity_new_<id>`.
pub fn entity_constructor(id: &str) -> String {
    format!("entity_new_{}", id.replace('$', "_dollar_"))
}

/// The struct field of a class field: `f_<name>`.
pub fn field(name: &str) -> String {
    format!("f_{}", name.replace('$', "_dollar_"))
}

/// The struct field of an injected dependency: `d_<name>`.
pub fn dependency(name: &str) -> String {
    format!("d_{}", name.replace('$', "_dollar_"))
}

/// What Nest's route params factory extracts for the parameter (before its pipes),
/// as an expression over `req: &Request`.
pub fn param_extract(param: &Param) -> String {
    let key = param.key.as_deref();
    match (param.decorator, key) {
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
    }
}

fn statements(body: &[Stmt], ctx: &Ctx<'_>, out: &mut Lines) -> Result<(), String> {
    for statement in body {
        match statement {
            Stmt::Const { name, value } => {
                out.push(format!("let {} = {};", local(name), expr(value, ctx)?));
            }
            Stmt::Let { name, value } => {
                let value = match value {
                    Some(value) => expr(value, ctx)?,
                    None => "Value::Undefined".to_owned(),
                };
                out.push(format!("let mut {} = {value};", local(name)));
            }
            Stmt::Expression { value } => out.push(format!("let _ = {};", expr(value, ctx)?)),
            Stmt::Return { value: None } => out.push("return Ok(Value::Undefined);".to_owned()),
            Stmt::Return { value: Some(value) } => {
                out.push(format!("return Ok({});", expr(value, ctx)?));
            }
            Stmt::If {
                test,
                then,
                otherwise,
            } => {
                out.push(format!("if ({}).truthy() {{", expr(test, ctx)?));
                block(then, ctx, out)?;
                if !otherwise.is_empty() {
                    out.push("} else {".to_owned());
                    block(otherwise, ctx, out)?;
                }
                out.push("}".to_owned());
            }
            Stmt::Block { body } => {
                out.push("{".to_owned());
                block(body, ctx, out)?;
                out.push("}".to_owned());
            }
            Stmt::ThrowError { name, message } => out.push(format!(
                "return Err(Thrown::Error({:?}.to_owned()));",
                format!("{name}: {message}")
            )),
            Stmt::Throw {
                exception,
                args,
                status,
            } => out.push(format!(
                "return Err({});",
                throw(exception, args, *status, ctx)?
            )),
        }
    }
    Ok(())
}

fn block(body: &[Stmt], ctx: &Ctx<'_>, out: &mut Lines) -> Result<(), String> {
    out.indent += 4;
    let result = statements(body, ctx, out);
    out.indent -= 4;
    result
}

fn throw(
    exception: &str,
    args: &[Expr],
    status: Option<u16>,
    ctx: &Ctx<'_>,
) -> Result<String, String> {
    let args = exprs(args, ctx)?;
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

fn exprs(list: &[Expr], ctx: &Ctx<'_>) -> Result<Vec<String>, String> {
    list.iter().map(|e| expr(e, ctx)).collect()
}

/// A Rust expression of type `Value` (a field initializer, for example).
pub fn expression(e: &Expr, ctx: &Ctx<'_>) -> Result<String, String> {
    expr(e, ctx)
}

/// A Rust expression of type `Value`.
fn expr(e: &Expr, ctx: &Ctx<'_>) -> Result<String, String> {
    Ok(match e {
        Expr::Undefined => "Value::Undefined".to_owned(),
        Expr::Null => "Value::Null".to_owned(),
        Expr::Bool { value } => format!("Value::Bool({value})"),
        Expr::Number { value } => format!("Value::Number({})", number_literal(value)?),
        Expr::String { value } => format!("Value::str({value:?})"),
        Expr::Local { name } => format!("{}.clone()", local(name)),
        Expr::This => "this.clone()".to_owned(),
        Expr::New { class, args } => format!(
            "{}(vec![{}])?",
            entity_constructor(class),
            exprs(args, ctx)?.join(", ")
        ),
        Expr::Call {
            callee: Global::ObjectAssign,
            args,
        } => {
            let mut args = exprs(args, ctx)?.into_iter();
            let target = args.next().unwrap_or_else(|| "Value::Undefined".to_owned());
            format!(
                "js::object_assign(&{target}, &[{}])?",
                args.collect::<Vec<_>>().join(", ")
            )
        }
        Expr::Field { name } => format!("this.{}.get()", field(name)),
        Expr::Member { object, property } => {
            format!("js::get(&{}, {property:?})?", expr(object, ctx)?)
        }
        Expr::Template { quasis, values } => {
            if quasis.len() != values.len() + 1 {
                return Err("a template literal needs one more quasi than values".to_owned());
            }
            format!(
                "js::template(&{quasis:?}, &[{}])?",
                exprs(values, ctx)?.join(", ")
            )
        }
        Expr::Binary { op, left, right } => {
            let (left, right) = (expr(left, ctx)?, expr(right, ctx)?);
            let function = match op {
                BinaryOp::StrictEquals => {
                    return Ok(format!("Value::Bool(js::strict_equals(&{left}, &{right}))"));
                }
                BinaryOp::StrictNotEquals => {
                    return Ok(format!(
                        "Value::Bool(!js::strict_equals(&{left}, &{right}))"
                    ));
                }
                BinaryOp::Add => "add",
                BinaryOp::Subtract => "subtract",
                BinaryOp::Multiply => "multiply",
                BinaryOp::Divide => "divide",
                BinaryOp::Remainder => "remainder",
                BinaryOp::Less => "lt",
                BinaryOp::LessOrEqual => "le",
                BinaryOp::Greater => "gt",
                BinaryOp::GreaterOrEqual => "ge",
            };
            format!("js::{function}(&{left}, &{right})?")
        }
        Expr::Logical { op, left, right } => {
            let (left, right) = (expr(left, ctx)?, expr(right, ctx)?);
            // The right side runs only when needed; the result is an operand, as in JS.
            let take_left = match op {
                LogicalOp::And => "!l.truthy()",
                LogicalOp::Or => "l.truthy()",
                LogicalOp::Nullish => "!l.is_nullish()",
            };
            format!("{{ let l = {left}; if {take_left} {{ l }} else {{ {right} }} }}")
        }
        Expr::Unary { op, operand } => {
            let operand = expr(operand, ctx)?;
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
            expr(test, ctx)?,
            expr(then, ctx)?,
            expr(otherwise, ctx)?
        ),
        Expr::Array { items } => format!("Value::array(vec![{}])", exprs(items, ctx)?.join(", ")),
        Expr::Object { properties } => object(properties, ctx)?,
        Expr::Call {
            callee:
                callee @ (Global::ConsoleLog
                | Global::ConsoleInfo
                | Global::ConsoleDebug
                | Global::ConsoleError
                | Global::ConsoleWarn),
            args,
        } => {
            let function = match callee {
                Global::ConsoleError | Global::ConsoleWarn => "console_error",
                _ => "console_log",
            };
            format!("js::{function}(&[{}])?", exprs(args, ctx)?.join(", "))
        }
        Expr::Call { callee, args } => {
            let arg = args.first().map(|a| expr(a, ctx)).transpose()?;
            match (callee, arg) {
                (Global::String, Some(arg)) => format!("js::string(&{arg})?"),
                (Global::String, None) => "Value::str(\"\")".to_owned(),
                (Global::Number, Some(arg)) => format!("js::to_number(&{arg})?"),
                (Global::Number, None) => "Value::Number(0.0)".to_owned(),
                (Global::JsonStringify, Some(arg)) => format!("js::json_stringify(&{arg})?"),
                (Global::JsonStringify, None) => "Value::Undefined".to_owned(),
                (Global::PromiseResolve, Some(arg)) => format!("js::promise_resolve({arg})"),
                (Global::PromiseResolve, None) => {
                    "js::promise_resolve(Value::Undefined)".to_owned()
                }
                (Global::PromiseAll, Some(arg)) => format!("js::promise_all(&{arg})"),
                (Global::PromiseAll, None) => "js::promise_all(&Value::Undefined)".to_owned(),
                (Global::DateNow, _) => "pipeline::date_now()".to_owned(),
                (Global::RandomUuid, _) => "js::random_uuid()?".to_owned(),
                (Global::IsNaN, Some(arg)) => format!("js::is_nan(&{arg})?"),
                (Global::IsNaN, None) => "Value::Bool(true)".to_owned(),
                (Global::ParseInt, arg) => {
                    let arg = arg.unwrap_or_else(|| "Value::Undefined".to_owned());
                    // The frontend allows no radix or the literal 10.
                    let radix_ten = args.len() > 1;
                    format!("js::parse_int(&{arg}, {radix_ten})?")
                }
                (_, _) => unreachable!("console calls and `Object.assign` are handled above"),
            }
        }
        Expr::MethodCall {
            receiver,
            class,
            method,
            args,
        } => {
            if let Receiver::Dependency { name } = receiver
                && (class.is_none() || ctx.dynamic.contains(name))
            {
                // `this.dependency.method(...)` through a token: whatever class the
                // provider is, or `undefined`, gets the call by name.
                let callee = format!("this.{name}.{method}");
                return Ok(format!(
                    "di::call(&this.{}, {method:?}, {callee:?}, vec![{}])?",
                    dependency(name),
                    exprs(args, ctx)?.join(", ")
                ));
            }
            let class = class
                .as_ref()
                .ok_or_else(|| format!("`this.{method}()` needs its class"))?;
            let target = ctx
                .methods
                .get(&(class.clone(), method.clone()))
                .ok_or_else(|| format!("unknown method `{method}` of `{class}`"))?;
            let receiver = match receiver {
                Receiver::This => "this".to_owned(),
                Receiver::Dependency { name } => format!("this.{}", dependency(name)),
            };
            call(
                &format!("{receiver}.{}", target.ident),
                target.arity,
                args,
                ctx,
            )?
        }
        Expr::ArrayCall {
            method,
            object,
            args,
            callee,
        } => {
            let object = expr(object, ctx)?;
            let name = match method {
                ArrayMethod::Push => "push",
                ArrayMethod::Find => "find",
                ArrayMethod::FindIndex => "findIndex",
                ArrayMethod::Filter => "filter",
                ArrayMethod::Map => "map",
                ArrayMethod::Some => "some",
            };
            // Reading `object.push` throws for `null` and `undefined` before the
            // arguments are evaluated; any other non-array throws when it is called.
            let head = format!("let o = {object}; js::method_of(&o, {name:?})?;");
            match method {
                ArrayMethod::Push => format!(
                    "{{ {head} js::push(&o, {callee:?}, vec![{}])? }}",
                    exprs(args, ctx)?.join(", ")
                ),
                _ => {
                    let [callback] = args.as_slice() else {
                        return Err(format!("`{callee}` takes one callback"));
                    };
                    let function = match method {
                        ArrayMethod::FindIndex => "find_index",
                        _ => name,
                    };
                    format!(
                        "{{ {head} js::{function}(&o, {callee:?}, {})? }}",
                        expr(callback, ctx)?
                    )
                }
            }
        }
        Expr::Arrow { params, body } => {
            if params.len() > 3 {
                return Err("an array callback takes at most three parameters".to_owned());
            }
            let params: Vec<String> = (0..3)
                .map(|i| match params.get(i) {
                    Some(name) => format!("mut {}: Value", local(name)),
                    None => "_: Value".to_owned(),
                })
                .collect();
            let body = function_body(body, ctx, 0)?;
            format!(
                "|{}| -> Result<Value, Thrown> {{ {} }}",
                params.join(", "),
                body.join(" ")
            )
        }
        Expr::Assign { target, op, value } => {
            let value = expr(value, ctx)?;
            let combine = |old: &str| match op {
                AssignOp::Assign => "r".to_owned(),
                AssignOp::Add => format!("js::add(&{old}, &r)?"),
                AssignOp::Subtract => format!("js::subtract(&{old}, &r)?"),
            };
            // `target op= value`: the target's old value is read before `value` runs.
            match target {
                Target::Local { name } => {
                    let name = local(name);
                    format!(
                        "{{ let old = {name}.clone(); let r = {value}; let v = {}; {name} = v.clone(); v }}",
                        combine("old")
                    )
                }
                Target::Field { name } => {
                    let name = field(name);
                    format!(
                        "{{ let old = this.{name}.get(); let r = {value}; let v = {}; this.{name}.set(v.clone()); v }}",
                        combine("old")
                    )
                }
                Target::Member { object, property } => {
                    let old = if *op == AssignOp::Assign {
                        String::new()
                    } else {
                        format!("let old = js::get(&o, {property:?})?; ")
                    };
                    format!(
                        "{{ let o = {}; {old}let r = {value}; let v = {}; js::set(&o, {property:?}, v.clone())?; v }}",
                        expr(object, ctx)?,
                        combine("old")
                    )
                }
            }
        }
        Expr::Update { target, op, prefix } => {
            let delta = match op {
                UpdateOp::Increment => "1.0",
                UpdateOp::Decrement => "-1.0",
            };
            let result = if *prefix { "new" } else { "old" };
            match target {
                Target::Local { name } => {
                    let name = local(name);
                    format!(
                        "{{ let (old, new) = js::update(&{name}, {delta})?; {name} = new.clone(); {result} }}"
                    )
                }
                Target::Field { name } => {
                    let name = field(name);
                    format!(
                        "{{ let (old, new) = js::update(&this.{name}.get(), {delta})?; this.{name}.set(new.clone()); {result} }}"
                    )
                }
                Target::Member { object, property } => format!(
                    "{{ let o = {}; let (old, new) = js::update(&js::get(&o, {property:?})?, {delta})?; js::set(&o, {property:?}, new.clone())?; {result} }}",
                    expr(object, ctx)?
                ),
            }
        }
        // `PerformPromiseThen` on `PromiseResolve(value)`; a rejection throws here.
        Expr::Await { value } => format!("js::await_value({}).await?", expr(value, ctx)?),
        Expr::LocalCall { name, args } => {
            if args.len() > 3 {
                return Err("a local function takes at most three arguments here".to_owned());
            }
            call(&local(name), 3, args, ctx)?
        }
        Expr::ContextRequest { context } => format!("{}.request()", local(context)),
        Expr::ContextName { context, target } => {
            format!("{}.name({})", local(context), reflect_target(*target))
        }
        Expr::Reflect {
            method,
            key,
            context,
            targets,
        } => {
            let method = match method {
                ReflectMethod::Get => "Get",
                ReflectMethod::GetAllAndOverride => "GetAllAndOverride",
                ReflectMethod::GetAllAndMerge => "GetAllAndMerge",
            };
            let targets: Vec<&str> = targets.iter().map(|t| reflect_target(*t)).collect();
            format!(
                "{}.reflect(Reflect::{method}, {:?}, &[{}])?",
                local(context),
                meta_key(key),
                targets.join(", ")
            )
        }
        Expr::RequestQuery { object } => {
            format!("pipeline::request_query(&{})?", expr(object, ctx)?)
        }
        Expr::Handle { next } => format!("{}.handle()", local(next)),
        Expr::RxPipe {
            source,
            callee,
            operators,
        } => {
            let mut ops = Vec::new();
            for operator in operators {
                let Expr::Arrow { params, body } = &operator.callback else {
                    return Err("an RxJS operator takes an arrow function".to_owned());
                };
                if params.len() > 2 {
                    return Err("an operator callback takes at most two parameters".to_owned());
                }
                // The callback runs after the method returned: it owns `this` and copies
                // of the locals it reads (the frontend allows only ones never reassigned).
                let mut captures = "let this = Arc::clone(this); ".to_owned();
                for name in &operator.captures {
                    captures.push_str(&format!("let {0} = {0}.clone(); ", local(name)));
                }
                let params: Vec<String> = (0..2)
                    .map(|i| match params.get(i) {
                        Some(name) => format!("mut {}: Value", local(name)),
                        None => "_: Value".to_owned(),
                    })
                    .collect();
                let function = match operator.kind {
                    RxOperatorKind::Map => "map",
                    RxOperatorKind::Tap => "tap",
                };
                ops.push(format!(
                    "pipeline::{function}({{ {captures}move |{}| -> Result<Value, Thrown> {{ let this = &this; {} }} }})",
                    params.join(", "),
                    function_body(body, ctx, 0)?.join(" ")
                ));
            }
            format!(
                "pipeline::rx_pipe(&{}, {callee:?}, vec![{}])?",
                expr(source, ctx)?,
                ops.join(", ")
            )
        }
        Expr::AppUrl => "Value::str(url)".to_owned(),
        Expr::Delay { ms } => format!("js::timers::delay(&{})?", expr(ms, ctx)?),
    })
}

fn reflect_target(target: ReflectTarget) -> &'static str {
    match target {
        ReflectTarget::Handler => "Target::Handler",
        ReflectTarget::Class => "Target::Class",
    }
}

/// `receiver(args)` for a method with `arity` parameters: missing arguments are
/// `undefined`, extra ones are evaluated (in order) and dropped.
fn call(callee: &str, arity: usize, args: &[Expr], ctx: &Ctx<'_>) -> Result<String, String> {
    let args = exprs(args, ctx)?;
    if args.len() <= arity {
        let mut passed = args;
        passed.resize(arity, "Value::Undefined".to_owned());
        return Ok(format!("{callee}({})?", passed.join(", ")));
    }
    let mut lets = String::new();
    let mut passed = Vec::new();
    for (i, arg) in args.iter().enumerate() {
        if i < arity {
            lets.push_str(&format!("let a{i} = {arg}; "));
            passed.push(format!("a{i}"));
        } else {
            lets.push_str(&format!("let _ = {arg}; "));
        }
    }
    Ok(format!("{{ {lets}{callee}({})? }}", passed.join(", ")))
}

/// An object literal: `Value::object(...)`, or with spreads an `Object` filled in order.
fn object(properties: &[Property], ctx: &Ctx<'_>) -> Result<String, String> {
    if properties
        .iter()
        .all(|p| matches!(p, Property::Property { .. }))
    {
        let properties: Vec<String> = properties
            .iter()
            .map(|p| match p {
                Property::Property { key, value } => {
                    Ok(format!("({key:?}, {})", expr(value, ctx)?))
                }
                Property::Spread { .. } => unreachable!("checked above"),
            })
            .collect::<Result<_, String>>()?;
        return Ok(format!("Value::object(vec![{}])", properties.join(", ")));
    }
    let mut out = "{ let mut o = Object::new(); ".to_owned();
    for property in properties {
        match property {
            Property::Property { key, value } => {
                out.push_str(&format!(
                    "js::put(&mut o, {key:?}, {}); ",
                    expr(value, ctx)?
                ));
            }
            Property::Spread { value } => {
                out.push_str(&format!(
                    "js::spread_into(&mut o, &{}); ",
                    expr(value, ctx)?
                ));
            }
        }
    }
    out.push_str("Value::from_object(o) }");
    Ok(out)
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
        assert_eq!(field("self"), "f_self");
        assert_eq!(dependency("cats"), "d_cats");
    }

    #[test]
    fn calls_pad_and_evaluate_extra_arguments() {
        let methods = HashMap::new();
        let ctx = Ctx {
            methods: &methods,
            dynamic: HashSet::new(),
        };
        let one = Expr::Number { value: "1".into() };
        let two = Expr::Number { value: "2".into() };
        assert_eq!(
            call("this.m", 2, std::slice::from_ref(&one), &ctx).unwrap(),
            "this.m(Value::Number(1.0), Value::Undefined)?"
        );
        assert_eq!(
            call("this.m", 1, &[one, two], &ctx).unwrap(),
            "{ let a0 = Value::Number(1.0); let _ = Value::Number(2.0); this.m(a0)? }"
        );
    }
}
