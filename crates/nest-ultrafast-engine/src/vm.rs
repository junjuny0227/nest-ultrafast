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
//!
//! A frame holds what a call can refer to besides its slots: the class instance or
//! entity object that is `this`, and the `ExecutionContext` and `CallHandler` a guard
//! or an interceptor gets (they are no JavaScript values, so they have no slot value).

use std::{
    future::Future,
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Waker},
};

use nest_ultrafast_lir::{
    self as lir, ArrayMethod, BinaryOp, GlobalFunction, ObjectEntry, Op, ReflectMethod,
    ReflectTarget, RxOperatorKind,
};
use nest_ultrafast_runtime::{
    Outcome, Thrown, Value,
    di::{self, Field, Injected},
    js::{self, Object},
    log,
    pipeline::{self, CallHandler, ExecutionContext, Reflect, Target},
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
    /// The module-level values ([`lir::Program::scope`]).
    scope: nest_ultrafast_runtime::scope::Scope,
    /// The runtime's class of each entity ([`lir::Program::entities`]).
    entities: std::sync::OnceLock<Vec<&'static js::Class>>,
    /// What `app.get()` returned in `bootstrap()` ([`lir::Bootstrap::providers`]).
    providers: std::sync::OnceLock<Vec<Injected>>,
}

/// Where to go on when a nested block ends: the block holding it (`code`, at `pc`),
/// and for a loop or a breakable block what [`Op::Break`] and [`Op::Continue`] need.
enum Resume {
    /// The blocks of [`Op::If`] and the short-circuit operators.
    Plain(&'static [Op], usize),
    /// [`Op::Block`]
    Breakable(&'static [Op], usize),
    /// [`Op::Loop`]: `in_next` says which of its two blocks runs.
    Loop {
        code: &'static [Op],
        pc: usize,
        body: &'static [Op],
        next: &'static [Op],
        in_next: bool,
    },
}

/// How a block ended.
enum Flow {
    Return(Value),
    End,
    /// A [`Op::Break`] or [`Op::Continue`] (`continues`) to a block `levels` levels
    /// outside the [`Op::Try`] block that ran this code.
    Jump {
        continues: bool,
        levels: u32,
    },
}

/// Where a [`Op::Break`] or [`Op::Continue`] goes on.
enum Jump {
    /// In this run of the interpreter: the block and the instruction.
    At(&'static [Op], usize),
    /// Outside it, `levels` levels further out ([`Flow::Jump`]).
    Out(u32),
}

/// Leaves the blocks up to the target of a `break` or a `continue` (`continues`)
/// `levels` loops and breakable blocks out.
fn jump(blocks: &mut Vec<Resume>, continues: bool, levels: u32) -> Result<Jump, Thrown> {
    let mut levels = levels;
    let target = loop {
        match blocks.pop() {
            None => return Ok(Jump::Out(levels)),
            Some(Resume::Plain(..)) => {}
            Some(target) if levels == 0 => break target,
            Some(_) => levels -= 1,
        }
    };
    match (continues, target) {
        (false, Resume::Breakable(outer, at))
        | (
            false,
            Resume::Loop {
                code: outer,
                pc: at,
                ..
            },
        ) => Ok(Jump::At(outer, at)),
        (
            true,
            Resume::Loop {
                code: outer,
                pc: at,
                body,
                next,
                ..
            },
        ) => {
            blocks.push(Resume::Loop {
                code: outer,
                pc: at,
                body,
                next,
                in_next: true,
            });
            Ok(Jump::At(next, 0))
        }
        _ => Err(invalid("`continue` outside a loop")),
    }
}

/// What a call gets besides its arguments.
#[derive(Clone, Default)]
pub struct Call {
    /// The instance of a class of the application whose method runs.
    pub this: Option<Arc<Instance>>,
    /// The object that is `this` in an entity's code.
    pub object: Option<Value>,
    /// A guard's or an interceptor's `ExecutionContext`.
    pub context: Option<Arc<ExecutionContext>>,
    /// An interceptor's `CallHandler`.
    pub next: Option<CallHandler>,
}

impl Call {
    pub fn method(this: Arc<Instance>) -> Call {
        Call {
            this: Some(this),
            ..Call::default()
        }
    }
}

/// The slots of one call, and what [`Call`] gave it.
#[derive(Clone)]
struct Frame {
    call: Call,
    slots: Vec<Value>,
}

/// An instruction stream that cannot have come from the lowering.
fn invalid(what: &str) -> Thrown {
    Thrown::error(format!("Error: invalid engine bytecode ({what})"))
}

impl Vm {
    pub fn new(program: &'static lir::Program) -> Vm {
        Vm {
            program,
            globals: std::sync::OnceLock::new(),
            scope: nest_ultrafast_runtime::scope::Scope::new(),
            entities: std::sync::OnceLock::new(),
            providers: std::sync::OnceLock::new(),
        }
    }

    /// Makes the runtime's class of every entity: its getters and `@Transform()`
    /// functions are calls into this VM. Done once, before anything runs.
    pub fn init_entities(&'static self) -> Result<(), Thrown> {
        fn leak<T>(items: Vec<T>) -> &'static [T] {
            Box::leak(items.into_boxed_slice())
        }
        let mut classes = Vec::new();
        for entity in &self.program.entities {
            let getters = entity
                .getters
                .iter()
                .map(|getter| -> (&'static str, js::Getter) {
                    let f = getter.function;
                    let call = move |this: &Value| -> Outcome {
                        self.invoke(
                            f,
                            Call {
                                object: Some(this.clone()),
                                ..Call::default()
                            },
                            Vec::new(),
                        )
                    };
                    (&getter.name, Box::leak(Box::new(call)))
                })
                .collect();
            let transforms = entity
                .transforms
                .iter()
                .map(|t| -> (&'static str, &'static [js::Transform]) {
                    let functions = t
                        .functions
                        .iter()
                        .map(|&f| -> js::Transform {
                            let call = move |value: Value, key: Value, obj: Value| -> Outcome {
                                self.invoke(
                                    f,
                                    Call {
                                        object: Some(obj.clone()),
                                        ..Call::default()
                                    },
                                    vec![value, key, obj],
                                )
                            };
                            Box::leak(Box::new(call))
                        })
                        .collect();
                    (&t.property, leak(functions))
                })
                .collect();
            let names = |list: &'static [String]| leak(list.iter().map(String::as_str).collect());
            classes.push(&*Box::leak(Box::new(js::Class {
                name: &entity.name,
                getters: leak(getters),
                exposed: names(&entity.exposed),
                excluded: names(&entity.excluded),
                transforms: leak(transforms),
            })));
        }
        self.entities
            .set(classes)
            .map_err(|_| invalid("entities set twice"))
    }

    /// Evaluates the module-level values, in order (each may read the ones before it).
    pub fn init_scope(&'static self) -> Result<(), Thrown> {
        for &function in &self.program.scope {
            let value = self.call(function, None, Vec::new())?;
            self.scope.define(value);
        }
        Ok(())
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

    /// Sets what `app.get()` returns in `bootstrap()`, once the container made it.
    pub fn init_providers(&'static self, providers: Vec<Injected>) -> Result<(), Thrown> {
        self.providers
            .set(providers)
            .map_err(|_| invalid("providers set twice"))
    }

    fn provider(&self, index: u32) -> Result<&Injected, Thrown> {
        self.providers
            .get()
            .and_then(|providers| providers.get(index as usize))
            .ok_or_else(|| invalid("a provider of `app.get()` used before the container made it"))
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
        self.invoke(
            function,
            Call {
                this,
                ..Call::default()
            },
            args,
        )
    }

    /// [`Vm::call`] with everything a [`Call`] can give.
    pub fn invoke(&'static self, function: lir::FuncId, call: Call, args: Vec<Value>) -> Outcome {
        nest_ultrafast_runtime::stack::room(|| self.enter(function, call, args))
    }

    fn enter(&'static self, function: lir::FuncId, call: Call, args: Vec<Value>) -> Outcome {
        nest_ultrafast_runtime::stack::check()?;
        let f = &self.program.functions[function as usize];
        let mut slots = vec![Value::Undefined; f.locals as usize];
        for (slot, arg) in slots.iter_mut().zip(args).take(f.params as usize) {
            *slot = arg;
        }
        let mut frame = Frame { call, slots };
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
        let instance = Arc::new(Instance {
            class,
            deps: deps.to_vec(),
            fields,
        });
        if let Some(constructor) = def.constructor {
            self.call(constructor, Some(Arc::clone(&instance)), Vec::new())?;
        }
        Ok(instance)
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

    /// [`Op::Function`]: closure `index` as a function value. Each call runs it on a
    /// copy of the frame as it is now, with its parameters bound to the arguments; an
    /// async one returns its promise at once, as an async function does.
    fn function_value(
        &'static self,
        frame: &Frame,
        closures: &'static [lir::Closure],
        index: u32,
    ) -> Value {
        let snapshot = frame.clone();
        Value::function(js::Function::new(move |args: Vec<Value>| -> Outcome {
            let closure = &closures[index as usize];
            let mut frame = snapshot.clone();
            let mut args = args.into_iter();
            for &slot in &closure.params {
                frame.slots[slot as usize] = args.next().unwrap_or(Value::Undefined);
            }
            if closure.is_async {
                Ok(js::async_fn(async move {
                    let flow = self.run(&mut frame, &closure.code, closures).await?;
                    Ok(flow_value(flow))
                }))
            } else {
                Ok(flow_value(self.run_sync(
                    &mut frame,
                    &closure.code,
                    closures,
                )?))
            }
        }))
    }

    /// `new Entity(args)`: the object, after the field initializers and the constructor
    /// ran with it as `this`.
    fn construct_entity(&'static self, index: u32, args: Vec<Value>) -> Outcome {
        let class = self
            .entities
            .get()
            .and_then(|classes| classes.get(index as usize))
            .ok_or_else(|| invalid("an entity used before the entities were made"))?;
        let object = Value::from_object(Object::instance_of_class(class));
        let constructor = self.program.entities[index as usize].constructor;
        self.invoke(
            constructor,
            Call {
                object: Some(object.clone()),
                ..Call::default()
            },
            args,
        )?;
        Ok(object)
    }

    /// `source.pipe(...)`: each operator's callback runs, after this call returned, on
    /// a copy of the frame as it is now.
    fn rx_pipe(
        &'static self,
        frame: &Frame,
        closures: &'static [lir::Closure],
        source: &Value,
        counts: Vec<Value>,
        callee: &str,
        operators: &'static [lir::RxOperator],
    ) -> Outcome {
        let mut built = Vec::new();
        let mut counts = counts.into_iter();
        for operator in operators {
            let (snapshot, closure) = (frame.clone(), operator.closure.unwrap_or_default());
            let callback = move |value: Value, index: Value| -> Outcome {
                let mut frame = snapshot.clone();
                self.call_closure(&mut frame, closures, closure, vec![value, index])
            };
            built.push(match operator.kind {
                RxOperatorKind::Map => pipeline::map(callback),
                RxOperatorKind::Tap => pipeline::tap(callback),
                RxOperatorKind::Filter => pipeline::filter(callback),
                RxOperatorKind::Take => pipeline::take(
                    &counts
                        .next()
                        .ok_or_else(|| invalid("`take()` without its count"))?,
                )?,
            });
        }
        pipeline::rx_pipe(source, callee, built)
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
        let mut blocks: Vec<Resume> = Vec::new();
        let (mut code, mut pc) = (code, 0);
        loop {
            let Some(op) = code.get(pc) else {
                match blocks.pop() {
                    Some(Resume::Plain(outer, at) | Resume::Breakable(outer, at)) => {
                        (code, pc) = (outer, at);
                    }
                    // The body ran to its end: `next`, then the body again.
                    Some(Resume::Loop {
                        code: outer,
                        pc: at,
                        body,
                        next,
                        in_next,
                    }) => {
                        blocks.push(Resume::Loop {
                            code: outer,
                            pc: at,
                            body,
                            next,
                            in_next: !in_next,
                        });
                        (code, pc) = (if in_next { body } else { next }, 0);
                    }
                    None => return Ok(Flow::End),
                }
                continue;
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
                Op::LoadScope { index } => stack.push(self.scope.load(*index)?),
                Op::StoreScope { index } => {
                    let value = pop(&mut stack)?;
                    self.scope.store(*index, value)?;
                }
                Op::CallFunction { function, argc } => {
                    let args = pop_n(&mut stack, *argc as usize)?;
                    stack.push(self.call(*function, None, args)?);
                }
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
                Op::GetIndex => {
                    let index = pop(&mut stack)?;
                    let object = pop(&mut stack)?;
                    stack.push(js::get_index(&object, &index)?);
                }
                Op::GetChecked { key, prototypes } => {
                    let object = pop(&mut stack)?;
                    let prototypes: Vec<js::Prototype> =
                        prototypes.iter().map(|p| prototype(*p)).collect();
                    stack.push(js::get_checked(&object, key, &prototypes)?);
                }
                Op::Set { key } => {
                    let value = pop(&mut stack)?;
                    let object = pop(&mut stack)?;
                    js::set(&object, key, value)?;
                }
                Op::SetIndex => {
                    let value = pop(&mut stack)?;
                    let index = pop(&mut stack)?;
                    let object = pop(&mut stack)?;
                    js::set_index(&object, &index, value)?;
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
                Op::CallValue {
                    method,
                    callee,
                    argc,
                } => {
                    let args = pop_n(&mut stack, *argc as usize)?;
                    let target = pop(&mut stack)?;
                    stack.push(di::call_value(&target, method, callee, args)?);
                }
                Op::Package { function, argc } => {
                    let args = pop_n(&mut stack, *argc as usize)?;
                    stack.push(nest_ultrafast_runtime::packages::call(function, args)?);
                }
                Op::Builtin {
                    builtin,
                    this,
                    argc,
                    callee,
                    prototypes,
                    closures: called,
                } => {
                    let args = pop_n(&mut stack, *argc as usize)?;
                    let receiver = if *this { Some(pop(&mut stack)?) } else { None };
                    let prototypes: Vec<js::Prototype> =
                        prototypes.iter().map(|p| prototype(*p)).collect();
                    let mut callback = |i: usize, args: Vec<Value>| {
                        self.call_closure(frame, closures, called[i], args)
                    };
                    stack.push(js::builtins::call_with(
                        builtin,
                        receiver.as_ref(),
                        &args,
                        callee,
                        &prototypes,
                        if called.is_empty() {
                            None
                        } else {
                            Some(&mut callback)
                        },
                    )?);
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
                Op::Function { closure } => {
                    stack.push(self.function_value(frame, closures, *closure));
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
                    blocks.push(Resume::Plain(code, pc));
                    (code, pc) = (if test.truthy() { then } else { otherwise }, 0);
                }
                Op::Loop { body, next } => {
                    blocks.push(Resume::Loop {
                        code,
                        pc,
                        body,
                        next,
                        in_next: false,
                    });
                    (code, pc) = (body, 0);
                }
                Op::Block { body } => {
                    blocks.push(Resume::Breakable(code, pc));
                    (code, pc) = (body, 0);
                }
                Op::Break { depth } | Op::Continue { depth } => {
                    let continues = matches!(op, Op::Continue { .. });
                    match jump(&mut blocks, continues, *depth)? {
                        Jump::At(outer, at) => (code, pc) = (outer, at),
                        Jump::Out(levels) => return Ok(Flow::Jump { continues, levels }),
                    }
                }
                Op::Try {
                    body,
                    catch,
                    finally,
                } => {
                    // Each block runs in an interpreter of its own (on the same frame),
                    // which says how it ended.
                    let mut ended = Box::pin(self.run(frame, body, closures)).await;
                    if let (Some(catch), Err(thrown)) = (catch, &ended)
                        && thrown.catchable()
                    {
                        if let Some(slot) = catch.slot {
                            let thrown = thrown.clone();
                            frame.slots[slot as usize] =
                                nest_ultrafast_runtime::exception::caught(thrown);
                        }
                        ended = Box::pin(self.run(frame, &catch.body, closures)).await;
                    }
                    let refused = matches!(&ended, Err(thrown) if !thrown.catchable());
                    if let Some(finally) = finally
                        && !refused
                    {
                        match Box::pin(self.run(frame, finally, closures)).await {
                            Ok(Flow::End) => {}
                            own => ended = own,
                        }
                    }
                    match ended? {
                        Flow::End => {}
                        Flow::Return(value) => return Ok(Flow::Return(value)),
                        Flow::Jump { continues, levels } => {
                            match jump(&mut blocks, continues, levels)? {
                                Jump::At(outer, at) => (code, pc) = (outer, at),
                                Jump::Out(levels) => return Ok(Flow::Jump { continues, levels }),
                            }
                        }
                    }
                }
                Op::Throw => {
                    let value = pop(&mut stack)?;
                    return Err(nest_ultrafast_runtime::exception::rethrown(&value));
                }
                Op::ThrowNew { class, message } => {
                    let message = if *message {
                        Some(pop(&mut stack)?)
                    } else {
                        None
                    };
                    return Err(Thrown::new_error(class, message.as_ref())?);
                }
                Op::Caught { read } => {
                    let value = pop(&mut stack)?;
                    let thrown = nest_ultrafast_runtime::exception::caught_error(&value)
                        .ok_or_else(|| {
                            Thrown::Unsupported(
                                "reading a value that is not a caught error".to_owned(),
                            )
                        })?;
                    stack.push(thrown.read(caught_read(*read))?);
                }
                Op::IsNullish => {
                    let value = pop(&mut stack)?;
                    stack.push(js::syntax::is_nullish(&value));
                }
                Op::TypeOf => {
                    let value = pop(&mut stack)?;
                    stack.push(js::syntax::type_of(&value));
                }
                Op::InstanceOf { class } => {
                    let value = pop(&mut stack)?;
                    let names: Option<Vec<&str>> = match class {
                        lir::InstanceClass::Named { names } => {
                            Some(names.iter().map(String::as_str).collect())
                        }
                        lir::InstanceClass::Array => None,
                        lir::InstanceClass::Error { name } => {
                            stack.push(js::syntax::instance_of_error(&value, name));
                            continue;
                        }
                        lir::InstanceClass::Builtin { name } => {
                            stack.push(js::syntax::instance_of_builtin(&value, name));
                            continue;
                        }
                    };
                    stack.push(js::syntax::instance_of(&value, names.as_deref()));
                }
                Op::Iterable { message } => {
                    let value = pop(&mut stack)?;
                    stack.push(js::syntax::iterable(&value, message.as_deref())?);
                }
                Op::Element => {
                    let index = pop(&mut stack)?;
                    let array = pop(&mut stack)?;
                    stack.push(js::syntax::element(&array, &index)?);
                }
                Op::HasNext => {
                    let index = pop(&mut stack)?;
                    let iterable = pop(&mut stack)?;
                    stack.push(Value::Bool(js::syntax::has_next(&iterable, &index)?));
                }
                Op::RestFrom { start } => {
                    let array = pop(&mut stack)?;
                    stack.push(js::syntax::rest_from(&array, *start));
                }
                Op::Concat { count } => {
                    let arrays = pop_n(&mut stack, *count as usize)?;
                    stack.push(js::syntax::concat(&arrays));
                }
                Op::ObjectRest { excluded } => {
                    let value = pop(&mut stack)?;
                    let excluded: Vec<&str> = excluded.iter().map(String::as_str).collect();
                    stack.push(js::syntax::object_rest(&value, &excluded));
                }
                Op::Coercible { property, text } => {
                    let value = stack.last().ok_or_else(|| invalid("empty stack"))?;
                    js::syntax::coercible(value, property.as_deref(), text.as_deref())?;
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
                        blocks.push(Resume::Plain(code, pc));
                        (code, pc) = (right, 0);
                    }
                }
                Op::Await => {
                    let value = pop(&mut stack)?;
                    stack.push(js::await_value(value).await?);
                }
                Op::Return => return Ok(Flow::Return(pop(&mut stack)?)),
                Op::ThrowError { message } => return Err(Thrown::error(message.clone())),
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
                Op::This => stack.push(
                    frame
                        .call
                        .object
                        .clone()
                        .ok_or_else(|| invalid("`this` outside an entity"))?,
                ),
                Op::New { entity, argc } => {
                    let args = pop_n(&mut stack, *argc as usize)?;
                    stack.push(self.construct_entity(*entity, args)?);
                }
                Op::Define { key } => {
                    let value = pop(&mut stack)?;
                    let object = pop(&mut stack)?;
                    js::define_field(&object, key, value);
                }
                Op::ContextRequest { .. } => stack.push(context(frame)?.request()),
                Op::ContextStatus { .. } => stack.push(context(frame)?.status_code()?),
                Op::ContextMessage { part, .. } => {
                    let context = context(frame)?;
                    stack.push(match part {
                        lir::MessagePart::Type => context.kind(),
                        lir::MessagePart::Client => context.message()?.client,
                        lir::MessagePart::Data => context.message()?.data,
                        lir::MessagePart::Pattern => context.message()?.pattern,
                        lir::MessagePart::Args => context.args(),
                    });
                }
                Op::BaseWsFilter { .. } => {
                    let exception = pop(&mut stack)?;
                    stack.push(nest_ultrafast_runtime::gateway::base_filter(
                        &exception,
                        context(frame)?,
                    )?);
                }
                Op::ContextName { target, .. } => {
                    stack.push(context(frame)?.name(target_of(*target)))
                }
                Op::Reflect {
                    method,
                    key,
                    targets,
                    ..
                } => {
                    let method = match method {
                        ReflectMethod::Get => Reflect::Get,
                        ReflectMethod::GetAllAndOverride => Reflect::GetAllAndOverride,
                        ReflectMethod::GetAllAndMerge => Reflect::GetAllAndMerge,
                    };
                    let targets: Vec<Target> = targets.iter().map(|t| target_of(*t)).collect();
                    stack.push(context(frame)?.reflect(method, key, &targets)?);
                }
                Op::RequestQuery => {
                    let request = pop(&mut stack)?;
                    stack.push(pipeline::request_query(&request)?);
                }
                Op::RequestPath => {
                    let request = pop(&mut stack)?;
                    stack.push(pipeline::request_path(&request)?);
                }
                Op::Response { call } => {
                    let args =
                        stack.split_off(stack.len().checked_sub(call.arity()).ok_or_else(
                            || Thrown::unsupported("a broken response call".to_owned()),
                        )?);
                    let res = pop(&mut stack)?;
                    stack.push(response_call(call, &res, &args)?);
                }
                Op::Handle { .. } => {
                    let next = frame
                        .call
                        .next
                        .as_ref()
                        .ok_or_else(|| invalid("`next.handle()` without a `CallHandler`"))?;
                    stack.push(next.handle());
                }
                Op::RxPipe { callee, operators } => {
                    let takes = operators
                        .iter()
                        .filter(|o| o.kind == RxOperatorKind::Take)
                        .count();
                    let counts = pop_n(&mut stack, takes)?;
                    let source = pop(&mut stack)?;
                    stack.push(self.rx_pipe(frame, closures, &source, counts, callee, operators)?);
                }
                Op::RxSource { source, argc } => {
                    let args = pop_n(&mut stack, *argc as usize)?;
                    stack.push(pipeline::rx_source(rx_source_name(*source), args)?);
                }
                Op::CallProvider {
                    provider,
                    method,
                    callee,
                    argc,
                } => {
                    let args = pop_n(&mut stack, *argc as usize)?;
                    stack.push(di::call(self.provider(*provider)?, method, callee, args)?);
                }
                Op::UseLogger { setting } => {
                    let setting = match setting {
                        lir::LoggerSetting::Levels { levels } => {
                            log::Setting::Levels(levels.iter().map(|l| level(*l)).collect())
                        }
                        lir::LoggerSetting::Disabled => log::Setting::Disabled,
                        lir::LoggerSetting::Logger => {
                            log::Setting::Logger(log::context_of(&pop(&mut stack)?))
                        }
                        lir::LoggerSetting::App => log::Setting::App(pop(&mut stack)?),
                    };
                    // Methods of Nest's application: in its `ExceptionsZone`.
                    nest_ultrafast_runtime::boot::zoned(log::override_logger(setting))?;
                    stack.push(Value::Undefined);
                }
                Op::FlushLogs => {
                    nest_ultrafast_runtime::boot::zoned(log::flush())?;
                    stack.push(Value::Undefined);
                }
                Op::Boot { call } => {
                    let value = boot_call(call, &mut stack)?;
                    stack.push(value);
                }
            }
        }
    }
}

/// [`Op::Boot`]: pops what the call takes, runs it ([`nest_ultrafast_runtime::boot`]).
fn boot_call(call: &lir::BootCall, stack: &mut Vec<Value>) -> Result<Value, Thrown> {
    let call = boot_of(call);
    let args = pop_n(stack, call.arity())?;
    nest_ultrafast_runtime::boot::call(call, args)
}

/// A views directory of the bootstrap. Its code runs a call site once or a few times: the
/// path lives as long as the process.
fn views_dir(dir: &lir::ViewsDir) -> (nest_ultrafast_runtime::views::Base, &'static str) {
    use nest_ultrafast_runtime::views::Base;
    let base = match dir.base {
        lir::ViewsBase::App => Base::App,
        lir::ViewsBase::Cwd => Base::Cwd,
        lir::ViewsBase::Given => Base::Given,
    };
    (base, Box::leak(dir.path.clone().into_boxed_str()))
}

/// The runtime's form of a [`lir::BootCall`].
pub fn boot_of(call: &lir::BootCall) -> nest_ultrafast_runtime::boot::Call {
    use nest_ultrafast_runtime::{body::Kind, boot::Call, settings::Setting};
    match *call {
        lir::BootCall::Create { cors } => Call::Create { cors },
        lir::BootCall::Get { provider } => Call::Get { provider },
        lir::BootCall::Select { ref missing } => Call::Select {
            // A select of a module the container lacks throws once per run of the call.
            missing: missing
                .as_deref()
                .map(|name| -> &'static str { Box::leak(name.to_owned().into_boxed_str()) }),
        },
        lir::BootCall::Close => Call::Close,
        lir::BootCall::Init => Call::Init,
        lir::BootCall::Resolve { provider } => Call::Resolve { provider },
        lir::BootCall::Site { site } => Call::Site { site },
        lir::BootCall::EnableCors { options } => Call::EnableCors { options },
        lir::BootCall::WebSocketAdapter { options } => Call::WebSocketAdapter { options },
        lir::BootCall::Listen { host, callback } => Call::Listen { host, callback },
        lir::BootCall::Url => Call::Url,
        lir::BootCall::Set { setting, express } => Call::Set {
            setting: match setting {
                lir::ExpressSetting::TrustProxy => Setting::TrustProxy,
                lir::ExpressSetting::XPoweredBy => Setting::XPoweredBy,
                lir::ExpressSetting::Etag => Setting::Etag,
                lir::ExpressSetting::QueryParser => Setting::QueryParser,
            },
            express,
        },
        lir::BootCall::BodyParser {
            parser,
            nest,
            mounts,
            options,
            express,
        } => Call::BodyParser {
            kind: match parser {
                lir::BodyParserKind::Json => Kind::Json,
                lir::BodyParserKind::Urlencoded => Kind::Urlencoded,
                lir::BodyParserKind::Text => Kind::Text,
                lir::BodyParserKind::Raw => Kind::Raw,
            },
            nest,
            mounts,
            options,
            express,
        },
        lir::BootCall::Static { index } => Call::Static { index },
        lir::BootCall::Views { ref dirs, list } => {
            let dirs: Vec<_> = dirs.iter().map(views_dir).collect();
            Call::Views {
                dirs: Box::leak(dirs.into_boxed_slice()),
                list,
            }
        }
        lir::BootCall::ViewEngine => Call::ViewEngine,
        lir::BootCall::FastifyViews { ref templates } => Call::FastifyViews {
            templates: views_dir(templates),
        },
        lir::BootCall::SwaggerDocument { index } => Call::SwaggerDocument { index },
        lir::BootCall::Swagger { index } => Call::Swagger { index },
        lir::BootCall::Use {
            mounts,
            params,
            express,
        } => Call::Use {
            mounts,
            params,
            express,
        },
        lir::BootCall::Helmet {
            mounts,
            ref headers,
            express,
        } => {
            // Bootstrap code mounts helmet once per call site: the changes live as long
            // as the application.
            let leak = |text: &str| -> &'static str { Box::leak(text.to_owned().into_boxed_str()) };
            let headers: Vec<(&'static str, Option<&'static str>)> = headers
                .iter()
                .map(|change| (leak(&change.name), change.value.as_deref().map(leak)))
                .collect();
            Call::Helmet {
                mounts,
                headers: Box::leak(headers.into_boxed_slice()),
                express,
            }
        }
        lir::BootCall::CookieParser {
            mounts,
            secret,
            express,
        } => Call::CookieParser {
            mounts,
            secret,
            express,
        },
        lir::BootCall::Next { error } => Call::Next { error },
    }
}

fn flow_value(flow: Flow) -> Value {
    match flow {
        Flow::Return(value) => value,
        // A jump never leaves its function: `verify` checks every depth against the
        // blocks around it.
        Flow::End | Flow::Jump { .. } => Value::Undefined,
    }
}

fn prototype(prototype: lir::Prototype) -> js::Prototype {
    match prototype {
        lir::Prototype::String => js::Prototype::String,
        lir::Prototype::Array => js::Prototype::Array,
        lir::Prototype::Number => js::Prototype::Number,
        lir::Prototype::Boolean => js::Prototype::Boolean,
        lir::Prototype::Promise => js::Prototype::Promise,
        lir::Prototype::Object => js::Prototype::Object,
    }
}

fn caught_read(read: lir::CaughtRead) -> nest_ultrafast_runtime::exception::CaughtRead {
    use nest_ultrafast_runtime::exception::CaughtRead;
    match read {
        lir::CaughtRead::Status => CaughtRead::Status,
        lir::CaughtRead::Response => CaughtRead::Response,
        lir::CaughtRead::Message => CaughtRead::Message,
        lir::CaughtRead::Name => CaughtRead::Name,
        lir::CaughtRead::String => CaughtRead::String,
        lir::CaughtRead::Stack => CaughtRead::Stack,
    }
}

fn this(frame: &Frame) -> Result<&Arc<Instance>, Thrown> {
    frame
        .call
        .this
        .as_ref()
        .ok_or_else(|| invalid("`this` outside a method"))
}

fn context(frame: &Frame) -> Result<&Arc<ExecutionContext>, Thrown> {
    frame
        .call
        .context
        .as_ref()
        .ok_or_else(|| invalid("an `ExecutionContext` the call did not get"))
}

fn target_of(target: ReflectTarget) -> Target {
    match target {
        ReflectTarget::Handler => Target::Handler,
        ReflectTarget::Class => Target::Class,
    }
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
        GlobalFunction::ProcessEnv => nest_ultrafast_runtime::env::read(&first())?,
        GlobalFunction::Log {
            level: l,
            instance,
            timestamp,
        } => {
            let mut args = args;
            if instance {
                let context = if args.is_empty() {
                    Value::Undefined
                } else {
                    args.remove(0)
                };
                log::call(level(l), Some(&context), timestamp, args)?
            } else {
                log::call(level(l), None, false, args)?
            }
        }
    })
}

/// The runtime's level of a [`lir::LogLevel`].
pub fn level(level: lir::LogLevel) -> log::Level {
    match level {
        lir::LogLevel::Verbose => log::Level::Verbose,
        lir::LogLevel::Debug => log::Level::Debug,
        lir::LogLevel::Log => log::Level::Log,
        lir::LogLevel::Warn => log::Level::Warn,
        lir::LogLevel::Error => log::Level::Error,
        lir::LogLevel::Fatal => log::Level::Fatal,
    }
}

#[cfg(test)]
mod tests;

/// A method of `@Res()`'s response object.
fn response_call(call: &lir::ResponseCall, res: &Value, args: &[Value]) -> Result<Value, Thrown> {
    use nest_ultrafast_runtime::response;
    let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Undefined);
    match call {
        lir::ResponseCall::Status => response::status(res, &arg(0)),
        lir::ResponseCall::SetHeader { name } => response::set_header(res, name, &arg(0)),
        lir::ResponseCall::ContentType { value } => response::content_type(res, value),
        lir::ResponseCall::Cookie {
            name,
            ms,
            before,
            after,
        } => response::cookie(res, name, &arg(0), *ms, before, after),
        lir::ResponseCall::AppendCookie { line } => response::append_cookie(res, line),
        lir::ResponseCall::Json => response::json(res, &arg(0)),
        lir::ResponseCall::Send { .. } => response::send_body(res, &arg(0)),
        lir::ResponseCall::End { .. } => response::end_body(res, args.first()),
        lir::ResponseCall::Redirect { status, text } => {
            response::redirect(res, *status, text, &arg(0))
        }
        lir::ResponseCall::SendStatus { status, text } => response::send_status(res, *status, text),
    }
}

/// The RxJS function an [`Op::RxSource`] calls.
fn rx_source_name(source: lir::RxSourceKind) -> &'static str {
    match source {
        lir::RxSourceKind::Interval => "interval",
        lir::RxSourceKind::Timer => "timer",
        lir::RxSourceKind::Of => "of",
        lir::RxSourceKind::From => "from",
        lir::RxSourceKind::Empty => "EMPTY",
    }
}
