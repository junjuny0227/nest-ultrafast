//! The bytecode VM: runs the functions of a [`lir::Program`] over the runtime's
//! JavaScript values.
//!
//! Every instruction is one call into the runtime (`js::add`, `js::get`,
//! `Thrown::builtin`, ...), the same functions the native backend's generated Rust
//! calls, so both backends share JavaScript's and Nest's semantics instead of each
//! having its own copy. The VM itself only moves values between the operand stack and
//! the slots of a frame, and follows the structured blocks of [`Op::If`] and the
//! short-circuit operators.
//!
//! An `async` function is a Rust `async` block that interprets the body: at
//! [`Op::Await`] it awaits `js::await_value`, so the runtime's microtask queue suspends
//! and resumes it exactly like a native async method (docs/architecture.md, "Promises
//! and await"). A plain function runs the same interpreter to completion at once.

use std::{
    future::Future,
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Waker},
};

use nest_ultrafast_lir::{self as lir, ArrayMethod, BinaryOp, GlobalFunction, ObjectEntry, Op};
use nest_ultrafast_runtime::{
    Outcome, Thrown, Value,
    di::{self, Field, Injected},
    js::{self, Object},
    pipeline,
};

/// An instance of a class of the application: its injected dependencies (by
/// dependency index) and its fields (by [`lir::Class::fields`] index).
pub struct Instance {
    pub class: u32,
    pub deps: Vec<Injected>,
    pub fields: Vec<Field>,
}

/// The program and what it computed at startup. It lives as long as the process.
pub struct Vm {
    pub program: &'static lir::Program,
    globals: std::sync::OnceLock<Vec<Value>>,
}

/// How a block ended.
enum Flow {
    Return(Value),
    End,
}

/// The slots of one call, and `this`.
struct Frame {
    this: Option<Arc<Instance>>,
    slots: Vec<Value>,
}

/// An instruction stream that cannot have come from the lowering.
fn invalid(what: &str) -> Thrown {
    Thrown::Error(format!("Error: invalid engine bytecode ({what})"))
}

impl Vm {
    pub fn new(program: &'static lir::Program) -> Vm {
        Vm {
            program,
            globals: std::sync::OnceLock::new(),
        }
    }

    /// Evaluates the arguments of the dynamic modules, in order.
    pub fn init_globals(&'static self) -> Result<(), Thrown> {
        let mut values = Vec::new();
        for &function in &self.program.globals {
            values.push(self.call(function, None, Vec::new())?);
        }
        self.globals
            .set(values)
            .map_err(|_| invalid("globals set twice"))
    }

    /// Calls function `function` with `this` and `args` (missing ones are `undefined`,
    /// extra ones dropped): its value, or for an async function the promise it returns
    /// after running up to its first `await`.
    pub fn call(
        &'static self,
        function: lir::FuncId,
        this: Option<Arc<Instance>>,
        args: Vec<Value>,
    ) -> Outcome {
        let f = &self.program.functions[function as usize];
        let mut slots = vec![Value::Undefined; f.locals as usize];
        for (slot, arg) in slots.iter_mut().zip(args).take(f.params as usize) {
            *slot = arg;
        }
        let mut frame = Frame { this, slots };
        if f.is_async {
            Ok(js::async_fn(async move {
                let flow = self.run(&mut frame, &f.code, &f.closures).await?;
                Ok(flow_value(flow))
            }))
        } else {
            Ok(flow_value(self.run_sync(
                &mut frame,
                &f.code,
                &f.closures,
            )?))
        }
    }

    /// The instance of class `class` with its dependencies: the injected values and the
    /// field initializers, in order.
    pub fn construct(
        &'static self,
        class: u32,
        deps: &[Injected],
    ) -> Result<Arc<Instance>, Thrown> {
        let def = &self.program.classes[class as usize];
        let mut fields = Vec::with_capacity(def.fields.len());
        for field in &def.fields {
            let value = match field.init {
                lir::FieldInit::Undefined => Value::Undefined,
                lir::FieldInit::Dep { index } => di::value(deps, index as usize),
                lir::FieldInit::Value { function } => self.call(function, None, Vec::new())?,
            };
            fields.push(Field::new(value));
        }
        Ok(Arc::new(Instance {
            class,
            deps: deps.to_vec(),
            fields,
        }))
    }

    /// Runs a block that cannot `await` (the lowering puts no [`Op::Await`] in plain
    /// functions and closures) to its end.
    fn run_sync(
        &'static self,
        frame: &mut Frame,
        code: &'static [Op],
        closures: &'static [lir::Closure],
    ) -> Result<Flow, Thrown> {
        let mut future = pin!(self.run(frame, code, closures));
        match future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready(result) => result,
            Poll::Pending => Err(invalid("`await` in a function that is not async")),
        }
    }

    /// Calls closure `index` of the current function on the same frame: a JavaScript
    /// arrow function sees the enclosing variables themselves.
    fn call_closure(
        &'static self,
        frame: &mut Frame,
        closures: &'static [lir::Closure],
        index: u32,
        args: Vec<Value>,
    ) -> Outcome {
        let closure = &closures[index as usize];
        let mut args = args.into_iter();
        for &slot in &closure.params {
            frame.slots[slot as usize] = args.next().unwrap_or(Value::Undefined);
        }
        Ok(flow_value(self.run_sync(frame, &closure.code, closures)?))
    }

    fn global(&self, index: u32) -> Result<Value, Thrown> {
        self.globals
            .get()
            .and_then(|globals| globals.get(index as usize))
            .cloned()
            .ok_or_else(|| invalid("a module argument read before it was set"))
    }

    /// The interpreter. `code` is the block being run; `blocks` remembers where to
    /// continue when a nested block ends.
    async fn run(
        &'static self,
        frame: &mut Frame,
        code: &'static [Op],
        closures: &'static [lir::Closure],
    ) -> Result<Flow, Thrown> {
        let mut stack: Vec<Value> = Vec::new();
        let mut blocks: Vec<(&'static [Op], usize)> = Vec::new();
        let (mut code, mut pc) = (code, 0);
        loop {
            let Some(op) = code.get(pc) else {
                match blocks.pop() {
                    Some((outer, next)) => {
                        (code, pc) = (outer, next);
                        continue;
                    }
                    None => return Ok(Flow::End),
                }
            };
            pc += 1;
            match op {
                Op::Undefined => stack.push(Value::Undefined),
                Op::Null => stack.push(Value::Null),
                Op::Bool { value } => stack.push(Value::Bool(*value)),
                Op::Number { value } => stack.push(Value::Number(*value)),
                Op::String { value } => stack.push(Value::str(value)),
                Op::Load { slot } => stack.push(frame.slots[*slot as usize].clone()),
                Op::Store { slot } => frame.slots[*slot as usize] = pop(&mut stack)?,
                Op::LoadGlobal { index } => stack.push(self.global(*index)?),
                Op::GetField { field } => {
                    let this = this(frame)?;
                    stack.push(this.fields[*field as usize].get());
                }
                Op::SetField { field } => {
                    let value = pop(&mut stack)?;
                    this(frame)?.fields[*field as usize].set(value);
                }
                Op::Dup => {
                    let top = stack
                        .last()
                        .cloned()
                        .ok_or_else(|| invalid("empty stack"))?;
                    stack.push(top);
                }
                Op::Pop => {
                    pop(&mut stack)?;
                }
                Op::Get { key } => {
                    let object = pop(&mut stack)?;
                    stack.push(js::get(&object, key)?);
                }
                Op::Set { key } => {
                    let value = pop(&mut stack)?;
                    let object = pop(&mut stack)?;
                    js::set(&object, key, value)?;
                }
                Op::Binary { operator } => {
                    let right = pop(&mut stack)?;
                    let left = pop(&mut stack)?;
                    stack.push(binary(*operator, &left, &right)?);
                }
                Op::Not => {
                    let value = pop(&mut stack)?;
                    stack.push(Value::Bool(!value.truthy()));
                }
                Op::Negate => {
                    let value = pop(&mut stack)?;
                    stack.push(js::negate(&value)?);
                }
                Op::ToNumber => {
                    let value = pop(&mut stack)?;
                    stack.push(js::to_number(&value)?);
                }
                Op::Template { quasis } => {
                    let values = pop_n(&mut stack, quasis.len() - 1)?;
                    let quasis: Vec<&str> = quasis.iter().map(String::as_str).collect();
                    stack.push(js::template(&quasis, &values)?);
                }
                Op::Array { count } => {
                    let items = pop_n(&mut stack, *count as usize)?;
                    stack.push(Value::array(items));
                }
                Op::Object { entries } => {
                    let values = pop_n(&mut stack, entries.len())?;
                    let mut object = Object::new();
                    for (entry, value) in entries.iter().zip(values) {
                        match entry {
                            ObjectEntry::Property { key } => js::put(&mut object, key, value),
                            ObjectEntry::Spread => js::spread_into(&mut object, &value),
                        }
                    }
                    stack.push(Value::from_object(object));
                }
                Op::CallGlobal { function, argc } => {
                    let args = pop_n(&mut stack, *argc as usize)?;
                    stack.push(global(*function, args)?);
                }
                Op::Call {
                    function,
                    receiver,
                    argc,
                } => {
                    let args = pop_n(&mut stack, *argc as usize)?;
                    let target = match receiver {
                        lir::Receiver::This => Arc::clone(this(frame)?),
                        lir::Receiver::Dep { index } => match &this(frame)?.deps[*index as usize] {
                            Injected::Object { instance, .. } => Arc::clone(instance)
                                .downcast::<Instance>()
                                .map_err(|_| invalid("a dependency of another kind"))?,
                            Injected::Value(_) => {
                                return Err(invalid("a method call on a value"));
                            }
                        },
                    };
                    stack.push(self.call(*function, Some(target), args)?);
                }
                Op::CallByName {
                    dep,
                    method,
                    callee,
                    argc,
                } => {
                    let args = pop_n(&mut stack, *argc as usize)?;
                    let target = &this(frame)?.deps[*dep as usize];
                    stack.push(di::call(target, method, callee, args)?);
                }
                Op::MethodOf { method } => {
                    let object = stack.last().ok_or_else(|| invalid("empty stack"))?;
                    js::method_of(object, method)?;
                }
                Op::Push { callee, argc } => {
                    let items = pop_n(&mut stack, *argc as usize)?;
                    let array = pop(&mut stack)?;
                    stack.push(js::push(&array, callee, items)?);
                }
                Op::Iterate {
                    method,
                    callee,
                    closure,
                } => {
                    let array = pop(&mut stack)?;
                    let callback = |item: Value, index: Value, all: Value| {
                        self.call_closure(frame, closures, *closure, vec![item, index, all])
                    };
                    stack.push(match method {
                        ArrayMethod::Find => js::find(&array, callee, callback)?,
                        ArrayMethod::FindIndex => js::find_index(&array, callee, callback)?,
                        ArrayMethod::Filter => js::filter(&array, callee, callback)?,
                        ArrayMethod::Map => js::map(&array, callee, callback)?,
                        ArrayMethod::Some => js::some(&array, callee, callback)?,
                    });
                }
                Op::CallClosure { closure, argc } => {
                    let args = pop_n(&mut stack, *argc as usize)?;
                    stack.push(self.call_closure(frame, closures, *closure, args)?);
                }
                Op::Update { delta, prefix } => {
                    let value = pop(&mut stack)?;
                    let (old, new) = js::update(&value, *delta)?;
                    stack.push(if *prefix { new.clone() } else { old });
                    stack.push(new);
                }
                Op::If { then, otherwise } => {
                    let test = pop(&mut stack)?;
                    blocks.push((code, pc));
                    (code, pc) = (if test.truthy() { then } else { otherwise }, 0);
                }
                Op::And { right } | Op::Or { right } | Op::Nullish { right } => {
                    let left = stack.last().ok_or_else(|| invalid("empty stack"))?;
                    let take_right = match op {
                        Op::And { .. } => left.truthy(),
                        Op::Or { .. } => !left.truthy(),
                        _ => left.is_nullish(),
                    };
                    if take_right {
                        stack.pop();
                        blocks.push((code, pc));
                        (code, pc) = (right, 0);
                    }
                }
                Op::Await => {
                    let value = pop(&mut stack)?;
                    stack.push(js::await_value(value).await?);
                }
                Op::Return => return Ok(Flow::Return(pop(&mut stack)?)),
                Op::ThrowError { message } => return Err(Thrown::Error(message.clone())),
                Op::ThrowBuiltin {
                    status,
                    description,
                    argc,
                } => {
                    let args = pop_n(&mut stack, *argc as usize)?;
                    return Err(Thrown::builtin(*status, description, &args));
                }
                Op::ThrowHttp { status, options } => {
                    let options = if *options {
                        Some(pop(&mut stack)?)
                    } else {
                        None
                    };
                    let response = pop(&mut stack)?;
                    return Err(Thrown::http_exception(response, *status, options.as_ref()));
                }
                Op::Delay => {
                    let ms = pop(&mut stack)?;
                    stack.push(js::timers::delay(&ms)?);
                }
            }
        }
    }
}

fn flow_value(flow: Flow) -> Value {
    match flow {
        Flow::Return(value) => value,
        Flow::End => Value::Undefined,
    }
}

fn this(frame: &Frame) -> Result<&Arc<Instance>, Thrown> {
    frame
        .this
        .as_ref()
        .ok_or_else(|| invalid("`this` outside a method"))
}

fn pop(stack: &mut Vec<Value>) -> Result<Value, Thrown> {
    stack.pop().ok_or_else(|| invalid("empty stack"))
}

/// The last `n` values, in the order they were pushed.
fn pop_n(stack: &mut Vec<Value>, n: usize) -> Result<Vec<Value>, Thrown> {
    let at = stack
        .len()
        .checked_sub(n)
        .ok_or_else(|| invalid("empty stack"))?;
    Ok(stack.split_off(at))
}

fn binary(operator: BinaryOp, left: &Value, right: &Value) -> Result<Value, Thrown> {
    Ok(match operator {
        BinaryOp::Add => js::add(left, right)?,
        BinaryOp::Subtract => js::subtract(left, right)?,
        BinaryOp::Multiply => js::multiply(left, right)?,
        BinaryOp::Divide => js::divide(left, right)?,
        BinaryOp::Remainder => js::remainder(left, right)?,
        BinaryOp::StrictEquals => Value::Bool(js::strict_equals(left, right)),
        BinaryOp::StrictNotEquals => Value::Bool(!js::strict_equals(left, right)),
        BinaryOp::Less => js::lt(left, right)?,
        BinaryOp::LessOrEqual => js::le(left, right)?,
        BinaryOp::Greater => js::gt(left, right)?,
        BinaryOp::GreaterOrEqual => js::ge(left, right)?,
    })
}

/// A global function with the arguments the lowering pushed for it.
fn global(function: GlobalFunction, args: Vec<Value>) -> Result<Value, Thrown> {
    let first = || args.first().cloned().unwrap_or(Value::Undefined);
    Ok(match function {
        GlobalFunction::String => js::string(&first())?,
        GlobalFunction::Number => js::to_number(&first())?,
        GlobalFunction::JsonStringify => js::json_stringify(&first())?,
        GlobalFunction::PromiseResolve => js::promise_resolve(first()),
        GlobalFunction::PromiseAll => js::promise_all(&first()),
        GlobalFunction::ConsoleLog => js::console_log(&args)?,
        GlobalFunction::ConsoleError => js::console_error(&args)?,
        GlobalFunction::DateNow => pipeline::date_now(),
        GlobalFunction::ParseInt { radix_ten } => js::parse_int(&first(), radix_ten)?,
        GlobalFunction::IsNaN => js::is_nan(&first())?,
        GlobalFunction::RandomUuid => js::random_uuid()?,
        GlobalFunction::ObjectAssign => {
            let target = first();
            js::object_assign(&target, args.get(1..).unwrap_or_default())?
        }
    })
}

#[cfg(test)]
mod tests;
