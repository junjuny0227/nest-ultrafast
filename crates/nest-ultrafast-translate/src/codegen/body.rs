//! Function bodies: the stack code of a [`lir::Function`] printed back as Rust over the
//! runtime's `Value` type, which keeps JavaScript's semantics
//! (`nest_ultrafast_runtime::js`).
//!
//! Each instruction is the same runtime call the engine's VM makes for it (`Binary
//! Add` is `js::add(&a, &b)?`, `Get` is `js::get(&x, "y")?`, a `TypeError` propagates
//! with `?` like a JavaScript throw), so the two backends cannot disagree about what
//! an instruction means. The printer turns the operand stack back into nested Rust
//! expressions: an instruction that pushes a value pushes the Rust *expression* of it,
//! not a statement, and an instruction that consumes values puts their expressions
//! into its own. Rust evaluates a call's arguments left to right, which is the order
//! the values were pushed in, so nesting keeps the evaluation order of the stack code.
//!
//! Only an instruction with an effect of its own (a store, a `return`, an `if`)
//! becomes a statement. Before it, every value still waiting on the stack is computed
//! into a `let` ([`Printer::flush`]): those values were pushed before the effect, so
//! they must be computed before it (`a + (a = 5)` adds the old `a`).
//!
//! Slots are Rust variables `s<slot>`, declared `Value::Undefined` where the code that
//! uses them is: at the top of the function, or in the closure that alone uses them.
//! An arrow function (a [`lir::Closure`]) is printed as a Rust closure where it is
//! used; like the VM, it sees the enclosing slots themselves. An RxJS operator's
//! callback runs after the method returned, so it is a `move` closure that owns `this`
//! and copies of the slots it reads (its captures, found from its slot reads below).

use std::collections::BTreeSet;

use nest_ultrafast_lir::{
    self as lir, ArrayMethod, BinaryOp, GlobalFunction, ObjectEntry, Op, ParamKind, ReflectMethod,
    ReflectTarget, ResponseCall, RxOperatorKind,
};

/// What a body refers to besides itself.
pub(super) struct Context<'p> {
    pub program: &'p lir::Program,
    /// The Rust method name of every function that is a method of a class.
    pub methods: &'p [Option<String>],
}

/// A value on the operand stack: the Rust expression that computes it.
#[derive(Clone, Debug)]
struct Operand {
    code: String,
    /// Computing it later gives the same value and does nothing else (a literal, a
    /// `let` of the printer, a module argument).
    settled: bool,
    /// The immutable Rust variable that holds the value, if one does.
    place: Option<String>,
    /// The variable can be moved out (it is used once).
    movable: bool,
}

impl Operand {
    fn expr(code: String) -> Operand {
        Operand {
            code,
            settled: false,
            place: None,
            movable: false,
        }
    }

    fn literal(code: impl Into<String>) -> Operand {
        Operand {
            code: code.into(),
            settled: true,
            place: None,
            movable: false,
        }
    }

    fn place(name: String) -> Operand {
        Operand {
            code: format!("{name}.clone()"),
            settled: true,
            place: Some(name),
            movable: false,
        }
    }

    /// The value, owned.
    fn value(&self) -> String {
        match &self.place {
            Some(name) if self.movable => name.clone(),
            _ => self.code.clone(),
        }
    }

    /// A `&Value`.
    fn by_ref(&self) -> String {
        match &self.place {
            Some(name) => format!("&{name}"),
            None => format!("&{}", self.code),
        }
    }

    /// The value as the receiver of a method (`x.truthy()`).
    fn receiver(&self) -> String {
        match &self.place {
            Some(name) => name.clone(),
            None => format!("({})", self.code),
        }
    }
}

/// Printed code of one block: statements, what it left on the stack, and whether it
/// returned or threw.
#[derive(Default)]
struct Block {
    lines: Vec<String>,
    stack: Vec<Operand>,
    ended: bool,
}

/// Which code of a function: its own, or one of its closures'.
type Unit = Option<u32>;

/// Prints the code of one function.
pub(super) struct Printer<'p> {
    cx: &'p Context<'p>,
    function: &'p lir::Function,
    /// Where each slot is declared ([`Unit`]).
    homes: Vec<Unit>,
    /// The slots each closure's code reads or writes, nested closures included.
    reach_slots: Vec<BTreeSet<u32>>,
    /// The closures each closure's code can run, itself included.
    reach: Vec<BTreeSet<u32>>,
    temps: usize,
    /// The enclosing [`Op::Loop`]s (`true`) and [`Op::Block`]s, innermost last, by the
    /// number of their Rust labels (`'l<n>`/`'c<n>`, `'b<n>`).
    labels: Vec<(usize, bool)>,
    next_label: usize,
    /// The [`Op::Try`]s around the code being printed, innermost last (each of its
    /// blocks is a Rust closure or `async` block, so `return`, `break` and `continue`
    /// out of it become a [`Completion`]).
    tries: Vec<TryFrame>,
    /// How many closures deep the code being printed is (a closure never awaits).
    in_closure: usize,
    /// The code being printed is an async closure's (it may await).
    async_closure: bool,
}

/// An [`Op::Try`] being printed: how many labels were around it, and the jumps out of
/// it its blocks make (`(index in labels, jump id)`).
#[derive(Default)]
struct TryFrame {
    base: usize,
    jumps: BTreeSet<(usize, u32)>,
}

/// The slots and closures one piece of code names directly (not inside its closures).
fn scan(code: &[Op], slots: &mut BTreeSet<u32>, closures: &mut BTreeSet<u32>) {
    for op in code {
        match op {
            Op::Load { slot } | Op::Store { slot } => {
                slots.insert(*slot);
            }
            Op::ContextRequest { param }
            | Op::ContextStatus { param }
            | Op::ContextMessage { param, .. }
            | Op::BaseWsFilter { param }
            | Op::ContextName { param, .. }
            | Op::Reflect { param, .. }
            | Op::Handle { param } => {
                slots.insert(*param);
            }
            Op::Iterate { closure, .. }
            | Op::CallClosure { closure, .. }
            | Op::Function { closure } => {
                closures.insert(*closure);
            }
            Op::Builtin { closures: used, .. } => closures.extend(used.iter().copied()),
            Op::RxPipe { operators, .. } => {
                closures.extend(operators.iter().filter_map(|o| o.closure));
            }
            Op::If { then, otherwise } => {
                scan(then, slots, closures);
                scan(otherwise, slots, closures);
            }
            Op::And { right } | Op::Or { right } | Op::Nullish { right } => {
                scan(right, slots, closures);
            }
            Op::Loop { body, next } => {
                scan(body, slots, closures);
                scan(next, slots, closures);
            }
            Op::Block { body } => scan(body, slots, closures),
            Op::Try {
                body,
                catch,
                finally,
            } => {
                scan(body, slots, closures);
                if let Some(catch) = catch {
                    slots.extend(catch.slot);
                    scan(&catch.body, slots, closures);
                }
                if let Some(finally) = finally {
                    scan(finally, slots, closures);
                }
            }
            _ => {}
        }
    }
}

/// The Rust function of a function without `this` ([`Op::CallFunction`]).
pub(super) fn function_name(id: u32) -> String {
    format!("function_{id}")
}

/// `v` as a Rust `f64` expression that reads back as the same number.
pub(super) fn number(v: f64) -> String {
    if v.is_nan() {
        "f64::NAN".to_owned()
    } else if v == f64::INFINITY {
        "f64::INFINITY".to_owned()
    } else if v == f64::NEG_INFINITY {
        "f64::NEG_INFINITY".to_owned()
    } else {
        // `{:?}` prints the shortest text that reads back as the same f64 (and `-0.0`).
        format!("{v:?}")
    }
}

fn indent(lines: Vec<String>) -> impl Iterator<Item = String> {
    lines.into_iter().map(|line| format!("    {line}"))
}

fn one_line(lines: &[String]) -> String {
    lines
        .iter()
        .map(|line| line.trim())
        .collect::<Vec<_>>()
        .join(" ")
}

impl<'p> Printer<'p> {
    pub fn new(cx: &'p Context<'p>, function: &'p lir::Function) -> Printer<'p> {
        let count = function.closures.len();
        let mut main_slots = BTreeSet::new();
        scan(&function.code, &mut main_slots, &mut BTreeSet::new());
        let mut own_slots = Vec::with_capacity(count);
        let mut calls = Vec::with_capacity(count);
        for closure in &function.closures {
            let (mut slots, mut closures) = (BTreeSet::new(), BTreeSet::new());
            slots.extend(closure.params.iter().copied());
            scan(&closure.code, &mut slots, &mut closures);
            own_slots.push(slots);
            calls.push(closures);
        }
        let mut reach = Vec::with_capacity(count);
        for start in 0..count as u32 {
            let mut seen = BTreeSet::from([start]);
            let mut todo = vec![start];
            while let Some(c) = todo.pop() {
                for &next in &calls[c as usize] {
                    if seen.insert(next) {
                        todo.push(next);
                    }
                }
            }
            reach.push(seen);
        }
        let reach_slots = reach
            .iter()
            .map(|closures: &BTreeSet<u32>| {
                closures
                    .iter()
                    .flat_map(|&c| own_slots[c as usize].iter().copied())
                    .collect()
            })
            .collect();
        // A slot lives in the innermost closure whose code covers every use of it;
        // otherwise (or when the function's own code uses it) in the function.
        let homes = (0..function.locals)
            .map(|slot| {
                if slot < function.params || main_slots.contains(&slot) {
                    return None;
                }
                let users: Vec<u32> = (0..count as u32)
                    .filter(|&c| own_slots[c as usize].contains(&slot))
                    .collect();
                (0..count as u32)
                    .filter(|&c| {
                        !users.is_empty() && users.iter().all(|u| reach[c as usize].contains(u))
                    })
                    .min_by_key(|&c| reach[c as usize].len())
            })
            .collect();
        Printer {
            cx,
            function,
            homes,
            reach_slots,
            reach,
            temps: 0,
            labels: Vec::new(),
            next_label: 0,
            tries: Vec::new(),
            in_closure: 0,
            async_closure: false,
        }
    }

    /// `return value` where the code is: from the function, or out of the [`Op::Try`]
    /// block it is in.
    fn return_line(&self, value: &str) -> String {
        if self.tries.is_empty() {
            format!("return Ok({value});")
        } else {
            format!("return Ok(Completion::Return({value}));")
        }
    }

    /// A `break`/`continue` to the label at `at` in `labels` (`direct` is its Rust
    /// statement there): out of the innermost [`Op::Try`] block when the label is
    /// outside it, as jump `id`.
    fn jump_line(&mut self, at: usize, id: u32, direct: String) -> String {
        match self.tries.last_mut() {
            Some(frame) if at < frame.base => {
                frame.jumps.insert((at, id));
                format!("return Ok(Completion::Jump({id}));")
            }
            _ => direct,
        }
    }

    /// One block of an [`Op::Try`] as a Rust expression of its [`Completion`].
    fn completion(&self, lines: Vec<String>) -> String {
        let body = one_line(&lines);
        if (self.function.is_async || self.async_closure) && self.in_closure == 0 {
            format!("async {{ {body} Ok::<Completion, Thrown>(Completion::Normal) }}.await")
        } else {
            format!("(|| -> Result<Completion, Thrown> {{ {body} Ok(Completion::Normal) }})()")
        }
    }

    fn temp(&mut self) -> String {
        self.temps += 1;
        format!("t{}", self.temps - 1)
    }

    /// `let mut s<n>: Value = Value::Undefined;` for the slots that live in `unit`,
    /// except the ones that are parameters of its Rust function or closure.
    fn declarations(&self, unit: Unit, params: &[u32]) -> Vec<String> {
        self.homes
            .iter()
            .enumerate()
            .filter(|(slot, home)| {
                **home == unit
                    && !params.contains(&(*slot as u32))
                    && (unit.is_some() || *slot as u32 >= self.function.params)
            })
            .map(|(slot, _)| format!("let mut s{slot}: Value = Value::Undefined;"))
            .collect()
    }

    /// The Rust parameters of the function: `mut s0: Value`, `s1: Arc<ExecutionContext>`.
    pub fn params(&self) -> String {
        (0..self.function.params)
            .map(|slot| {
                match self
                    .function
                    .param_kinds
                    .get(slot as usize)
                    .copied()
                    .unwrap_or(ParamKind::Value)
                {
                    ParamKind::Value => format!("mut s{slot}: Value"),
                    ParamKind::Context => format!("s{slot}: Arc<ExecutionContext>"),
                    ParamKind::CallHandler => format!("s{slot}: CallHandler"),
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The statements of the whole function (its parameters are already bound), ending
    /// in its `Ok(...)` when the code can reach its end.
    pub fn body(&mut self) -> Result<Vec<String>, String> {
        let function = self.function;
        let mut lines = self.declarations(None, &[]);
        let block = self.block(&function.code)?;
        lines.extend(self.finish(block));
        Ok(lines)
    }

    /// The function's value as one Rust expression, when its code is only `return
    /// <expression>` (an initializer, a metadata value): `None` otherwise.
    pub fn single_value(&mut self) -> Result<Option<String>, String> {
        let function = self.function;
        let Some((Op::Return, head)) = function.code.split_last() else {
            return Ok(None);
        };
        if !self.declarations(None, &[]).is_empty() {
            return Ok(None);
        }
        let block = self.block(head)?;
        Ok(match block.stack.as_slice() {
            [value] if block.lines.is_empty() && !block.ended => Some(value.value()),
            _ => None,
        })
    }

    /// A block's lines, then what its end means: values left on the stack are still
    /// computed, and the end returns `undefined`.
    fn finish(&mut self, mut block: Block) -> Vec<String> {
        if !block.ended {
            for operand in std::mem::take(&mut block.stack) {
                if !operand.settled {
                    block.lines.push(format!("let _ = {};", operand.code));
                }
            }
            block.lines.push("Ok(Value::Undefined)".to_owned());
        }
        block.lines
    }

    fn block(&mut self, code: &[Op]) -> Result<Block, String> {
        let mut block = Block::default();
        for op in code {
            if block.ended {
                break;
            }
            self.op(op, &mut block)?;
        }
        Ok(block)
    }

    /// Computes every value waiting on the stack into a `let`, in push order.
    fn flush(&mut self, block: &mut Block) {
        for i in 0..block.stack.len() {
            if !block.stack[i].settled {
                let name = self.temp();
                block
                    .lines
                    .push(format!("let {name} = {};", block.stack[i].code));
                block.stack[i] = Operand::place(name);
            }
        }
    }

    /// A statement, after the values pushed before it.
    fn effect(&mut self, block: &mut Block, line: String) {
        self.flush(block);
        block.lines.push(line);
    }

    fn pop(block: &mut Block) -> Result<Operand, String> {
        block
            .stack
            .pop()
            .ok_or_else(|| "the stack code pops a value it never pushed".to_owned())
    }

    fn pop_n(block: &mut Block, n: usize) -> Result<Vec<Operand>, String> {
        let at = block
            .stack
            .len()
            .checked_sub(n)
            .ok_or_else(|| "the stack code pops values it never pushed".to_owned())?;
        Ok(block.stack.split_off(at))
    }

    /// The first `keep` arguments, and a prefix of `let`s that computes them (and the
    /// others, which are dropped) in order when there are more than `keep`, or when
    /// `always`.
    fn bind(&mut self, args: Vec<Operand>, keep: usize, always: bool) -> (Vec<Operand>, String) {
        if args.len() <= keep && !always {
            return (args, String::new());
        }
        let mut prefix = String::new();
        let mut kept = Vec::new();
        for (i, arg) in args.into_iter().enumerate() {
            if i < keep {
                prefix.push_str(&format!("let a{i} = {}; ", arg.value()));
                let mut operand = Operand::place(format!("a{i}"));
                operand.movable = true;
                kept.push(operand);
            } else if !arg.settled {
                prefix.push_str(&format!("let _ = {}; ", arg.code));
            }
        }
        (kept, prefix)
    }

    /// `callee(args)` with exactly `arity` arguments: missing ones are `undefined`,
    /// extra ones are computed and dropped.
    fn call(
        &mut self,
        callee: &str,
        arity: usize,
        args: Vec<Operand>,
        always_bind: bool,
    ) -> String {
        let (args, prefix) = self.bind(args, arity, always_bind);
        let mut passed: Vec<String> = args.iter().map(Operand::value).collect();
        passed.resize(arity, "Value::Undefined".to_owned());
        let call = format!("{callee}({})?", passed.join(", "));
        if prefix.is_empty() {
            call
        } else {
            format!("{{ {prefix}{call} }}")
        }
    }

    fn values(args: &[Operand]) -> String {
        args.iter()
            .map(Operand::value)
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn field(&self, field: u32) -> Result<String, String> {
        let class = self
            .function
            .class
            .ok_or("a field of `this` outside a method")?;
        let name = &self.cx.program.classes[class as usize].fields[field as usize].name;
        Ok(super::field(name))
    }

    /// One instruction.
    fn op(&mut self, op: &Op, b: &mut Block) -> Result<(), String> {
        let (cx, function) = (self.cx, self.function);
        match op {
            Op::Undefined => b.stack.push(Operand::literal("Value::Undefined")),
            Op::Null => b.stack.push(Operand::literal("Value::Null")),
            Op::Bool { value } => b
                .stack
                .push(Operand::literal(format!("Value::Bool({value})"))),
            Op::Number { value } => b.stack.push(Operand::literal(format!(
                "Value::Number({})",
                number(*value)
            ))),
            Op::String { value } => b
                .stack
                .push(Operand::literal(format!("Value::str({value:?})"))),
            Op::Load { slot } => b.stack.push(Operand::expr(format!("s{slot}.clone()"))),
            Op::Store { slot } => {
                let value = Self::pop(b)?;
                self.effect(b, format!("s{slot} = {};", value.value()));
            }
            Op::LoadGlobal { index } => b.stack.push(Operand::place(format!("g{index}"))),
            Op::LoadScope { index } => b.stack.push(Operand::expr(format!("SCOPE.load({index})?"))),
            Op::StoreScope { index } => {
                let value = Self::pop(b)?;
                self.effect(b, format!("SCOPE.store({index}, {})?;", value.value()));
            }
            Op::CallFunction { function, argc } => {
                let args = Self::pop_n(b, *argc as usize)?;
                let arity = cx.program.functions[*function as usize].params as usize;
                let code = self.call(&function_name(*function), arity, args, false);
                b.stack.push(Operand::expr(code));
            }
            Op::GetField { field } => {
                let field = self.field(*field)?;
                b.stack.push(Operand::expr(format!("this.{field}.get()")));
            }
            Op::SetField { field } => {
                let field = self.field(*field)?;
                let value = Self::pop(b)?;
                self.effect(b, format!("this.{field}.set({});", value.value()));
            }
            Op::Dup => {
                self.flush(b);
                let top = b.stack.last().cloned().ok_or("`Dup` on an empty stack")?;
                b.stack.push(top);
            }
            Op::Pop => {
                let value = Self::pop(b)?;
                if !value.settled {
                    self.effect(b, format!("let _ = {};", value.code));
                }
            }
            Op::Get { key } => {
                let object = Self::pop(b)?;
                b.stack.push(Operand::expr(format!(
                    "js::get({}, {key:?})?",
                    object.by_ref()
                )));
            }
            Op::GetIndex => {
                let index = Self::pop(b)?;
                let object = Self::pop(b)?;
                b.stack.push(Operand::expr(format!(
                    "js::get_index({}, {})?",
                    object.by_ref(),
                    index.by_ref()
                )));
            }
            Op::GetChecked { key, prototypes } => {
                let object = Self::pop(b)?;
                let prototypes: Vec<String> = prototypes
                    .iter()
                    .map(|p| format!("js::Prototype::{p:?}"))
                    .collect();
                b.stack.push(Operand::expr(format!(
                    "js::get_checked({}, {key:?}, &[{}])?",
                    object.by_ref(),
                    prototypes.join(", ")
                )));
            }
            Op::Set { key } => {
                let value = Self::pop(b)?;
                let object = Self::pop(b)?;
                self.effect(
                    b,
                    format!("js::set({}, {key:?}, {})?;", object.by_ref(), value.value()),
                );
            }
            Op::SetIndex => {
                let value = Self::pop(b)?;
                let index = Self::pop(b)?;
                let object = Self::pop(b)?;
                self.effect(
                    b,
                    format!(
                        "js::set_index({}, {}, {})?;",
                        object.by_ref(),
                        index.by_ref(),
                        value.value()
                    ),
                );
            }
            Op::Binary { operator } => {
                let right = Self::pop(b)?;
                let left = Self::pop(b)?;
                let (l, r) = (left.by_ref(), right.by_ref());
                let function = match operator {
                    BinaryOp::StrictEquals => {
                        b.stack.push(Operand::expr(format!(
                            "Value::Bool(js::strict_equals({l}, {r}))"
                        )));
                        return Ok(());
                    }
                    BinaryOp::StrictNotEquals => {
                        b.stack.push(Operand::expr(format!(
                            "Value::Bool(!js::strict_equals({l}, {r}))"
                        )));
                        return Ok(());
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
                b.stack
                    .push(Operand::expr(format!("js::{function}({l}, {r})?")));
            }
            Op::Not => {
                let value = Self::pop(b)?;
                b.stack.push(Operand::expr(format!(
                    "Value::Bool(!{}.truthy())",
                    value.receiver()
                )));
            }
            Op::Negate => {
                let value = Self::pop(b)?;
                b.stack
                    .push(Operand::expr(format!("js::negate({})?", value.by_ref())));
            }
            Op::ToNumber => {
                let value = Self::pop(b)?;
                b.stack
                    .push(Operand::expr(format!("js::to_number({})?", value.by_ref())));
            }
            Op::Template { quasis } => {
                let count = quasis
                    .len()
                    .checked_sub(1)
                    .ok_or("a template without quasis")?;
                let values = Self::pop_n(b, count)?;
                b.stack.push(Operand::expr(format!(
                    "js::template(&{quasis:?}, &[{}])?",
                    Self::values(&values)
                )));
            }
            Op::Array { count } => {
                let items = Self::pop_n(b, *count as usize)?;
                b.stack.push(Operand::expr(format!(
                    "Value::array(vec![{}])",
                    Self::values(&items)
                )));
            }
            Op::Object { entries } => {
                let values = Self::pop_n(b, entries.len())?;
                b.stack.push(Operand::expr(object(entries, &values)));
            }
            Op::CallGlobal { function, argc } => {
                let args = Self::pop_n(b, *argc as usize)?;
                let code = self.global(*function, args);
                b.stack.push(Operand::expr(code));
            }
            Op::Call {
                function,
                receiver,
                argc,
            } => {
                let args = Self::pop_n(b, *argc as usize)?;
                let ident = cx.methods[*function as usize]
                    .as_deref()
                    .ok_or_else(|| format!("function {function} is not a method"))?;
                let arity = cx.program.functions[*function as usize].params as usize;
                let callee = match receiver {
                    lir::Receiver::This => format!("this.{ident}"),
                    lir::Receiver::Dep { index } => format!("this.d{index}.{ident}"),
                };
                let code = self.call(&callee, arity, args, false);
                b.stack.push(Operand::expr(code));
            }
            Op::CallByName {
                dep,
                method,
                callee,
                argc,
            } => {
                let args = Self::pop_n(b, *argc as usize)?;
                b.stack.push(Operand::expr(format!(
                    "di::call(&this.d{dep}, {method:?}, {callee:?}, vec![{}])?",
                    Self::values(&args)
                )));
            }
            Op::CallValue {
                method,
                callee,
                argc,
            } => {
                let args = Self::pop_n(b, *argc as usize)?;
                let target = Self::pop(b)?;
                b.stack.push(Operand::expr(format!(
                    "di::call_value({}, {method:?}, {callee:?}, vec![{}])?",
                    target.by_ref(),
                    Self::values(&args)
                )));
            }
            Op::Package { function, argc } => {
                let args = Self::pop_n(b, *argc as usize)?;
                b.stack.push(Operand::expr(format!(
                    "packages::call({function:?}, vec![{}])?",
                    Self::values(&args)
                )));
            }
            Op::Builtin {
                builtin,
                this,
                argc,
                callee,
                prototypes,
                closures,
            } => {
                let args = Self::pop_n(b, *argc as usize)?;
                let receiver = if *this { Some(Self::pop(b)?) } else { None };
                let prototypes: Vec<String> = prototypes
                    .iter()
                    .map(|p| format!("js::Prototype::{p:?}"))
                    .collect();
                if closures.is_empty() {
                    let receiver = match &receiver {
                        Some(receiver) => format!("Some({})", receiver.by_ref()),
                        None => "None".to_owned(),
                    };
                    b.stack.push(Operand::expr(format!(
                        "js::builtins::call({builtin:?}, {receiver}, &[{}], {callee:?}, &[{}])?",
                        Self::values(&args),
                        prototypes.join(", ")
                    )));
                    return Ok(());
                }
                // The receiver and the arguments are computed (owned) before the
                // callbacks borrow the slots they use; callback `i` gets up to four
                // arguments (`value, key, collection`; `accumulator, value, index, array`).
                let mut arms = String::new();
                for (i, closure) in closures.iter().enumerate() {
                    let callback = self.closure(*closure, 4)?;
                    arms.push_str(&format!(
                        "{i} => ({callback})(a.next().unwrap_or(Value::Undefined), a.next().unwrap_or(Value::Undefined), a.next().unwrap_or(Value::Undefined), a.next().unwrap_or(Value::Undefined)), "
                    ));
                }
                let receiver = match &receiver {
                    Some(receiver) => format!("let r = {}; ", receiver.value()),
                    None => String::new(),
                };
                let passed = if *this { "Some(&r)" } else { "None" };
                b.stack.push(Operand::expr(format!(
                    "{{ {receiver}let args: [Value; {}] = [{}]; js::builtins::call_with({builtin:?}, {passed}, &args, {callee:?}, &[{}], Some(&mut |i: usize, a: Vec<Value>| -> Result<Value, Thrown> {{ let mut a = a.into_iter(); match i {{ {arms}_ => unreachable!(\"a built-in's callback {{i}}\") }} }}))? }}",
                    args.len(),
                    Self::values(&args),
                    prototypes.join(", ")
                )));
            }
            Op::MethodOf { method } => {
                // Reading `array.method` throws for `null` and `undefined` before the
                // arguments are computed.
                self.flush(b);
                let array = b.stack.last().ok_or("`MethodOf` on an empty stack")?;
                let line = format!("js::method_of({}, {method:?})?;", array.by_ref());
                b.lines.push(line);
            }
            Op::Push { callee, argc } => {
                let items = Self::pop_n(b, *argc as usize)?;
                let array = Self::pop(b)?;
                b.stack.push(Operand::expr(format!(
                    "js::push({}, {callee:?}, vec![{}])?",
                    array.by_ref(),
                    Self::values(&items)
                )));
            }
            Op::Iterate {
                method,
                callee,
                closure,
            } => {
                let array = Self::pop(b)?;
                let callback = self.closure(*closure, 3)?;
                let function = match method {
                    ArrayMethod::Find => "find",
                    ArrayMethod::FindIndex => "find_index",
                    ArrayMethod::Filter => "filter",
                    ArrayMethod::Map => "map",
                    ArrayMethod::Some => "some",
                };
                b.stack.push(Operand::expr(format!(
                    "js::{function}({}, {callee:?}, {callback})?",
                    array.by_ref()
                )));
            }
            Op::Function { closure } => {
                let code = self.function_value(*closure)?;
                b.stack.push(Operand::expr(code));
            }
            Op::CallClosure { closure, argc } => {
                let args = Self::pop_n(b, *argc as usize)?;
                let arity = function
                    .closures
                    .get(*closure as usize)
                    .ok_or_else(|| format!("closure {closure} does not exist"))?
                    .params
                    .len();
                let callee = format!("({})", self.closure(*closure, arity)?);
                // The arguments are computed before the closure borrows the slots it
                // uses.
                let code = self.call(&callee, arity, args, true);
                b.stack.push(Operand::expr(code));
            }
            Op::Update { delta, prefix } => {
                let value = Self::pop(b)?;
                self.flush(b);
                let (old, new) = (self.temp(), self.temp());
                b.lines.push(format!(
                    "let ({old}, {new}) = js::update({}, {delta:?})?;",
                    value.by_ref()
                ));
                b.stack
                    .push(Operand::place(if *prefix { new.clone() } else { old }));
                b.stack.push(Operand::place(new));
            }
            Op::If { then, otherwise } => {
                let test = Self::pop(b)?;
                let then = self.block(then)?;
                let otherwise = self.block(otherwise)?;
                self.branch(b, test, then, otherwise)?;
            }
            Op::And { right } | Op::Or { right } | Op::Nullish { right } => {
                let left = Self::pop(b)?;
                let mut right = self.block(right)?;
                if right.ended || right.stack.len() != 1 {
                    return Err("a short-circuit operand that is not one value".to_owned());
                }
                let value = right.stack.pop().expect("one value");
                // When the right side runs (instead of keeping the left value).
                let take = |l: &str| match op {
                    Op::And { .. } => format!("{l}.truthy()"),
                    Op::Or { .. } => format!("!{l}.truthy()"),
                    _ => format!("{l}.is_nullish()"),
                };
                if right.lines.is_empty() {
                    b.stack.push(Operand::expr(format!(
                        "{{ let l = {}; if {} {{ {} }} else {{ l }} }}",
                        left.value(),
                        take("l"),
                        value.value()
                    )));
                } else {
                    self.flush(b);
                    let name = self.temp();
                    b.lines.push(format!("let mut {name} = {};", left.value()));
                    b.lines.push(format!("if {} {{", take(&name)));
                    b.lines.extend(indent(right.lines));
                    b.lines.push(format!("    {name} = {};", value.value()));
                    b.lines.push("}".to_owned());
                    b.stack.push(Operand::place(name));
                }
            }
            Op::Await => {
                let value = Self::pop(b)?;
                b.stack.push(Operand::expr(format!(
                    "js::await_value({}).await?",
                    value.value()
                )));
            }
            Op::Return => {
                let value = Self::pop(b)?;
                let line = self.return_line(&value.value());
                self.effect(b, line);
                b.ended = true;
            }
            Op::Try {
                body,
                catch,
                finally,
            } => {
                self.flush(b);
                self.tries.push(TryFrame {
                    base: self.labels.len(),
                    ..TryFrame::default()
                });
                let blocks = self.block(body).and_then(|body| {
                    let catch = match catch {
                        Some(catch) => Some((catch.slot, self.block(&catch.body)?)),
                        None => None,
                    };
                    let finally = match finally {
                        Some(finally) => Some(self.block(finally)?),
                        None => None,
                    };
                    Ok((body, catch, finally))
                });
                let frame = self.tries.pop().expect("pushed above");
                let (body, catch, finally) = blocks?;
                let r = self.temp();
                b.lines.push(format!(
                    "let {r}: Result<Completion, Thrown> = {};",
                    self.completion(body.lines)
                ));
                if let Some((slot, handler)) = catch {
                    let bind = slot.map_or(String::new(), |slot| {
                        format!("s{slot} = exception::caught(thrown); ")
                    });
                    // A refusal of the runtime is no JavaScript error: `catch` never
                    // gets it (and `finally` does not run before it is answered).
                    b.lines.push(format!(
                        "let {r} = match {r} {{ Err(thrown) if thrown.catchable() => {{ let _ = &thrown; {bind}{} }} other => other }};",
                        self.completion(handler.lines)
                    ));
                }
                if let Some(finally) = finally {
                    b.lines.push(format!(
                        "let {r} = if matches!(&{r}, Err(thrown) if !thrown.catchable()) {{ {r} }} else {{ match {} {{ Ok(Completion::Normal) => {r}, own => own }} }};",
                        self.completion(finally.lines)
                    ));
                }
                let mut arms = vec![
                    "Completion::Normal => {}".to_owned(),
                    format!(
                        "Completion::Return(value) => {{ {} }}",
                        self.return_line("value")
                    ),
                ];
                for (at, id) in frame.jumps {
                    let (label, _) = self.labels[at];
                    let direct = match id % 3 {
                        0 => format!("break 'l{label};"),
                        1 => format!("break 'b{label};"),
                        _ => format!("break 'c{label};"),
                    };
                    let line = self.jump_line(at, id, direct);
                    arms.push(format!("Completion::Jump({id}) => {{ {line} }}"));
                }
                arms.push("Completion::Jump(_) => {}".to_owned());
                b.lines.push(format!("match {r}? {{ {} }}", arms.join(" ")));
            }
            Op::Throw => {
                let value = Self::pop(b)?;
                self.effect(
                    b,
                    format!("return Err(exception::rethrown({}));", value.by_ref()),
                );
                b.ended = true;
            }
            Op::ThrowNew { class, message } => {
                let message = if *message {
                    format!("Some({})", Self::pop(b)?.by_ref())
                } else {
                    "None".to_owned()
                };
                self.effect(
                    b,
                    format!("return Err(Thrown::new_error({class:?}, {message})?);"),
                );
                b.ended = true;
            }
            Op::Caught { read } => {
                let value = Self::pop(b)?;
                let read = match read {
                    lir::CaughtRead::Status => "Status",
                    lir::CaughtRead::Response => "Response",
                    lir::CaughtRead::Message => "Message",
                    lir::CaughtRead::Name => "Name",
                    lir::CaughtRead::String => "String",
                    lir::CaughtRead::Stack => "Stack",
                };
                b.stack.push(Operand::expr(format!(
                    "exception::caught_error({}).ok_or_else(|| Thrown::Unsupported(\"reading a value that is not a caught error\".to_owned()))?.read(exception::CaughtRead::{read})?",
                    value.by_ref()
                )));
            }
            Op::ThrowError { message } => {
                self.effect(b, format!("return Err(Thrown::error({message:?}));"));
                b.ended = true;
            }
            Op::ThrowBuiltin {
                status,
                description,
                argc,
            } => {
                let args = Self::pop_n(b, *argc as usize)?;
                self.effect(
                    b,
                    format!(
                        "return Err(Thrown::builtin({status}, {description:?}, &[{}]));",
                        Self::values(&args)
                    ),
                );
                b.ended = true;
            }
            Op::ThrowHttp { status, options } => {
                let options = if *options {
                    format!("Some({})", Self::pop(b)?.by_ref())
                } else {
                    "None".to_owned()
                };
                let response = Self::pop(b)?;
                self.effect(
                    b,
                    format!(
                        "return Err(Thrown::http_exception({}, {status}, {options}));",
                        response.value()
                    ),
                );
                b.ended = true;
            }
            Op::Delay => {
                let ms = Self::pop(b)?;
                b.stack.push(Operand::expr(format!(
                    "js::timers::delay({})?",
                    ms.by_ref()
                )));
            }
            Op::This => b.stack.push(Operand::place("this".to_owned())),
            Op::New { entity, argc } => {
                let args = Self::pop_n(b, *argc as usize)?;
                b.stack.push(Operand::expr(format!(
                    "{}(vec![{}])?",
                    super::entity_constructor(*entity),
                    Self::values(&args)
                )));
            }
            Op::Define { key } => {
                let value = Self::pop(b)?;
                let object = Self::pop(b)?;
                self.effect(
                    b,
                    format!(
                        "js::define_field({}, {key:?}, {});",
                        object.by_ref(),
                        value.value()
                    ),
                );
            }
            Op::ContextRequest { param } => {
                b.stack.push(Operand::expr(format!("s{param}.request()")))
            }
            Op::ContextStatus { param } => {
                b.stack.push(Operand::expr(format!("s{param}.status_code()?")))
            }
            Op::ContextMessage { param, part } => {
                let read = match part {
                    lir::MessagePart::Type => "kind()",
                    lir::MessagePart::Client => "message()?.client",
                    lir::MessagePart::Data => "message()?.data",
                    lir::MessagePart::Pattern => "message()?.pattern",
                    lir::MessagePart::Args => "args()",
                };
                b.stack.push(Operand::expr(format!("s{param}.{read}")))
            }
            Op::BaseWsFilter { param } => {
                let exception = Self::pop(b)?;
                b.stack.push(Operand::expr(format!(
                    "gateway::base_filter({}, &s{param})?",
                    exception.by_ref()
                )));
            }
            Op::ContextName { param, target } => b.stack.push(Operand::expr(format!(
                "s{param}.name({})",
                reflect_target(*target)
            ))),
            Op::Reflect {
                param,
                method,
                key,
                targets,
            } => {
                let method = match method {
                    ReflectMethod::Get => "Get",
                    ReflectMethod::GetAllAndOverride => "GetAllAndOverride",
                    ReflectMethod::GetAllAndMerge => "GetAllAndMerge",
                };
                let targets: Vec<&str> = targets.iter().map(|t| reflect_target(*t)).collect();
                b.stack.push(Operand::expr(format!(
                    "s{param}.reflect(Reflect::{method}, {key:?}, &[{}])?",
                    targets.join(", ")
                )));
            }
            Op::RequestQuery => {
                let request = Self::pop(b)?;
                b.stack.push(Operand::expr(format!(
                    "pipeline::request_query({})?",
                    request.by_ref()
                )));
            }
            Op::RequestPath => {
                let request = Self::pop(b)?;
                b.stack.push(Operand::expr(format!(
                    "pipeline::request_path({})?",
                    request.by_ref()
                )));
            }
            Op::Response { call } => {
                let mut args = Vec::new();
                for _ in 0..call.arity() {
                    args.push(Self::pop(b)?);
                }
                args.reverse();
                let res = Self::pop(b)?;
                let r = res.by_ref();
                let args: Vec<String> = args.iter().map(|a| a.by_ref()).collect();
                let call = match call {
                    ResponseCall::Status => format!("status({r}, {})", args[0]),
                    ResponseCall::SetHeader { name } => {
                        format!("set_header({r}, {name:?}, {})", args[0])
                    }
                    ResponseCall::ContentType { value } => format!("content_type({r}, {value:?})"),
                    ResponseCall::Cookie {
                        name,
                        ms,
                        before,
                        after,
                    } => format!(
                        "cookie({r}, {name:?}, {}, {}, {before:?}, {after:?})",
                        args[0],
                        match ms {
                            Some(ms) => format!("Some({})", number(*ms)),
                            None => "None".to_owned(),
                        }
                    ),
                    ResponseCall::AppendCookie { line } => format!("append_cookie({r}, {line:?})"),
                    ResponseCall::Json => format!("json({r}, {})", args[0]),
                    ResponseCall::Send { arg: true } => format!("send_body({r}, {})", args[0]),
                    ResponseCall::Send { arg: false } => {
                        format!("send_body({r}, &Value::Undefined)")
                    }
                    ResponseCall::End { arg: true } => format!("end_body({r}, Some({}))", args[0]),
                    ResponseCall::End { arg: false } => format!("end_body({r}, None)"),
                    ResponseCall::Redirect { status, text } => {
                        format!("redirect({r}, {status}, {text:?}, {})", args[0])
                    }
                    ResponseCall::SendStatus { status, text } => {
                        format!("send_status({r}, {status}, {text:?})")
                    }
                };
                b.stack.push(Operand::expr(format!(
                    "nest_ultrafast_runtime::response::{call}?"
                )));
            }
            Op::Handle { param } => b.stack.push(Operand::expr(format!("s{param}.handle()"))),
            Op::RxPipe { callee, operators } => {
                let takes = operators
                    .iter()
                    .filter(|o| o.kind == RxOperatorKind::Take)
                    .count();
                let mut counts = Self::pop_n(b, takes)?.into_iter();
                let source = Self::pop(b)?;
                let mut built = Vec::new();
                for operator in operators {
                    let function = match operator.kind {
                        RxOperatorKind::Map => "map",
                        RxOperatorKind::Tap => "tap",
                        RxOperatorKind::Filter => "filter",
                        RxOperatorKind::Take => {
                            let count = counts.next().ok_or("`take()` without its count")?;
                            built.push(format!("pipeline::take({})?", count.by_ref()));
                            continue;
                        }
                    };
                    let closure = operator.closure.ok_or("an RxJS operator without its callback")?;
                    built.push(format!(
                        "pipeline::{function}({})",
                        self.moving_closure(closure, 2)?
                    ));
                }
                b.stack.push(Operand::expr(format!(
                    "pipeline::rx_pipe({}, {callee:?}, vec![{}])?",
                    source.by_ref(),
                    built.join(", ")
                )));
            }
            Op::RxSource { source, argc } => {
                let args = Self::pop_n(b, *argc as usize)?;
                let name = match source {
                    lir::RxSourceKind::Interval => "interval",
                    lir::RxSourceKind::Timer => "timer",
                    lir::RxSourceKind::Of => "of",
                    lir::RxSourceKind::From => "from",
                    lir::RxSourceKind::Empty => "EMPTY",
                };
                b.stack.push(Operand::expr(format!(
                    "pipeline::rx_source({name:?}, vec![{}])?",
                    Self::values(&args)
                )));
            }
            // `p<n>` is what `app.get()` returned, a variable of `main()`.
            Op::CallProvider {
                provider,
                method,
                callee,
                argc,
            } => {
                let args = Self::pop_n(b, *argc as usize)?;
                b.stack.push(Operand::expr(format!(
                    "di::call(&p{provider}, {method:?}, {callee:?}, vec![{}])?",
                    Self::values(&args)
                )));
            }
            Op::UseLogger { setting } => {
                let setting = match setting {
                    lir::LoggerSetting::Levels { levels } => format!(
                        "nest_ultrafast_runtime::log::Setting::Levels(vec![{}])",
                        levels
                            .iter()
                            .map(|l| log_level(*l))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    lir::LoggerSetting::Disabled => {
                        "nest_ultrafast_runtime::log::Setting::Disabled".to_owned()
                    }
                    lir::LoggerSetting::Logger => format!(
                        "nest_ultrafast_runtime::log::Setting::Logger(nest_ultrafast_runtime::log::context_of({}))",
                        Self::pop(b)?.by_ref()
                    ),
                    lir::LoggerSetting::App => format!(
                        "nest_ultrafast_runtime::log::Setting::App({})",
                        Self::pop(b)?.value()
                    ),
                };
                b.stack.push(Operand::expr(format!(
                    "{{ nest_ultrafast_runtime::boot::zoned(nest_ultrafast_runtime::log::override_logger({setting}))?; Value::Undefined }}"
                )));
            }
            Op::FlushLogs => b.stack.push(Operand::expr(
                "{ nest_ultrafast_runtime::boot::zoned(nest_ultrafast_runtime::log::flush())?; Value::Undefined }"
                    .to_owned(),
            )),
            Op::Boot { call } => {
                let args = Self::pop_n(b, call.arity())?;
                let call = match *call {
                    lir::BootCall::Create { cors } => format!("Create {{ cors: {cors} }}"),
                    lir::BootCall::Get { provider } => format!("Get {{ provider: {provider} }}"),
                    lir::BootCall::Select { ref missing } => {
                        format!("Select {{ missing: {missing:?} }}")
                    }
                    lir::BootCall::Close => "Close".to_owned(),
                    lir::BootCall::Init => "Init".to_owned(),
                    lir::BootCall::Resolve { provider } => {
                        format!("Resolve {{ provider: {provider} }}")
                    }
                    lir::BootCall::Site { site } => format!("Site {{ site: {site} }}"),
                    lir::BootCall::WebSocketAdapter { options } => {
                        format!("WebSocketAdapter {{ options: {options} }}")
                    }
                    lir::BootCall::EnableCors { options } => {
                        format!("EnableCors {{ options: {options} }}")
                    }
                    lir::BootCall::Listen { host, callback } => {
                        format!("Listen {{ host: {host}, callback: {callback} }}")
                    }
                    lir::BootCall::Url => "Url".to_owned(),
                    lir::BootCall::Set { setting, express } => format!(
                        "Set {{ setting: nest_ultrafast_runtime::settings::Setting::{setting:?}, express: {express} }}"
                    ),
                    lir::BootCall::BodyParser {
                        parser,
                        nest,
                        mounts,
                        options,
                        express,
                    } => format!(
                        "BodyParser {{ kind: nest_ultrafast_runtime::body::Kind::{parser:?}, nest: {nest}, mounts: {mounts}, options: {options}, express: {express} }}"
                    ),
                    lir::BootCall::Static { index } => format!("Static {{ index: {index} }}"),
                    lir::BootCall::Views { ref dirs, list } => {
                        let dirs: Vec<String> = dirs
                            .iter()
                            .map(|dir| {
                                format!(
                                    "(nest_ultrafast_runtime::views::Base::{:?}, {:?})",
                                    dir.base, dir.path
                                )
                            })
                            .collect();
                        format!("Views {{ dirs: &[{}], list: {list} }}", dirs.join(", "))
                    }
                    lir::BootCall::ViewEngine => "ViewEngine".to_owned(),
                    lir::BootCall::FastifyViews { ref templates } => format!(
                        "FastifyViews {{ templates: (nest_ultrafast_runtime::views::Base::{:?}, {:?}) }}",
                        templates.base, templates.path
                    ),
                    lir::BootCall::SwaggerDocument { index } => {
                        format!("SwaggerDocument {{ index: {index} }}")
                    }
                    lir::BootCall::Swagger { index } => format!("Swagger {{ index: {index} }}"),
                    lir::BootCall::Use {
                        mounts,
                        params,
                        express,
                    } => {
                        format!("Use {{ mounts: {mounts}, params: {params}, express: {express} }}")
                    }
                    lir::BootCall::Helmet {
                        mounts,
                        ref headers,
                        express,
                    } => format!(
                        "Helmet {{ mounts: {mounts}, headers: &[{}], express: {express} }}",
                        headers
                            .iter()
                            .map(|change| format!(
                                "({:?}, {:?})",
                                change.name,
                                change.value.as_deref()
                            ))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    lir::BootCall::CookieParser {
                        mounts,
                        secret,
                        express,
                    } => format!(
                        "CookieParser {{ mounts: {mounts}, secret: {secret}, express: {express} }}"
                    ),
                    lir::BootCall::Next { error } => format!("Next {{ error: {error} }}"),
                };
                b.stack.push(Operand::expr(format!(
                    "nest_ultrafast_runtime::boot::call(nest_ultrafast_runtime::boot::Call::{call}, vec![{}])?",
                    Self::values(&args)
                )));
            }
            // `'l<n>: loop { 'c<n>: { body } next }`: `continue` leaves the body's block.
            Op::Loop { body, next } => {
                self.flush(b);
                let label = self.next_label;
                self.next_label += 1;
                self.labels.push((label, true));
                let body = self
                    .block(body)
                    .and_then(|body| Ok((body, self.block(next)?)));
                self.labels.pop();
                let (body, next) = body?;
                b.lines.push(format!("'l{label}: loop {{"));
                b.lines.push(format!("    'c{label}: {{"));
                b.lines.extend(indent(indent(body.lines).collect()));
                b.lines.push("    }".to_owned());
                b.lines.extend(indent(next.lines));
                b.lines.push("}".to_owned());
            }
            Op::Block { body } => {
                self.flush(b);
                let label = self.next_label;
                self.next_label += 1;
                self.labels.push((label, false));
                let body = self.block(body);
                self.labels.pop();
                b.lines.push(format!("'b{label}: {{"));
                b.lines.extend(indent(body?.lines));
                b.lines.push("}".to_owned());
            }
            Op::Break { depth } | Op::Continue { depth } => {
                let at = self
                    .labels
                    .len()
                    .checked_sub(*depth as usize + 1)
                    .ok_or("`break` outside its block")?;
                let (label, is_loop) = self.labels[at];
                // The jump's id: its label, and which of the label's three statements.
                let (line, kind) = match (op, is_loop) {
                    (Op::Break { .. }, true) => (format!("break 'l{label};"), 0),
                    (Op::Break { .. }, false) => (format!("break 'b{label};"), 1),
                    (_, true) => (format!("break 'c{label};"), 2),
                    (_, false) => return Err("`continue` outside a loop".to_owned()),
                };
                let line = self.jump_line(at, label as u32 * 3 + kind, line);
                self.effect(b, line);
                b.ended = true;
            }
            Op::IsNullish => {
                let value = Self::pop(b)?;
                b.stack.push(Operand::expr(format!(
                    "js::syntax::is_nullish({})",
                    value.by_ref()
                )));
            }
            Op::TypeOf => {
                let value = Self::pop(b)?;
                b.stack.push(Operand::expr(format!(
                    "js::syntax::type_of({})",
                    value.by_ref()
                )));
            }
            Op::InstanceOf { class } => {
                let value = Self::pop(b)?;
                let class = match class {
                    lir::InstanceClass::Named { names } => format!("Some(&{names:?})"),
                    lir::InstanceClass::Array => "None".to_owned(),
                    lir::InstanceClass::Error { name } => {
                        b.stack.push(Operand::expr(format!(
                            "js::syntax::instance_of_error({}, {name:?})",
                            value.by_ref()
                        )));
                        return Ok(());
                    }
                    lir::InstanceClass::Builtin { name } => {
                        b.stack.push(Operand::expr(format!(
                            "js::syntax::instance_of_builtin({}, {name:?})",
                            value.by_ref()
                        )));
                        return Ok(());
                    }
                };
                b.stack.push(Operand::expr(format!(
                    "js::syntax::instance_of({}, {class})",
                    value.by_ref()
                )));
            }
            Op::Iterable { message } => {
                let value = Self::pop(b)?;
                b.stack.push(Operand::expr(format!(
                    "js::syntax::iterable({}, {message:?})?",
                    value.by_ref()
                )));
            }
            Op::Element => {
                let index = Self::pop(b)?;
                let array = Self::pop(b)?;
                b.stack.push(Operand::expr(format!(
                    "js::syntax::element({}, {})?",
                    array.by_ref(),
                    index.by_ref()
                )));
            }
            Op::HasNext => {
                let index = Self::pop(b)?;
                let iterable = Self::pop(b)?;
                b.stack.push(Operand::expr(format!(
                    "Value::Bool(js::syntax::has_next({}, {})?)",
                    iterable.by_ref(),
                    index.by_ref()
                )));
            }
            Op::RestFrom { start } => {
                let array = Self::pop(b)?;
                b.stack.push(Operand::expr(format!(
                    "js::syntax::rest_from({}, {start})",
                    array.by_ref()
                )));
            }
            Op::Concat { count } => {
                let arrays = Self::pop_n(b, *count as usize)?;
                b.stack.push(Operand::expr(format!(
                    "js::syntax::concat(&[{}])",
                    Self::values(&arrays)
                )));
            }
            Op::ObjectRest { excluded } => {
                let value = Self::pop(b)?;
                b.stack.push(Operand::expr(format!(
                    "js::syntax::object_rest({}, &{excluded:?})",
                    value.by_ref()
                )));
            }
            Op::Coercible { property, text } => {
                // Like `MethodOf`: the check runs before anything after it.
                self.flush(b);
                let value = b.stack.last().ok_or("`Coercible` on an empty stack")?;
                let line = format!(
                    "js::syntax::coercible({}, {:?}, {:?})?;",
                    value.by_ref(),
                    property.as_deref(),
                    text.as_deref()
                );
                b.lines.push(line);
            }
        }
        Ok(())
    }

    /// An `if`: a statement when its blocks leave no value, an expression of the value
    /// each leaves otherwise.
    fn branch(
        &mut self,
        b: &mut Block,
        test: Operand,
        mut then: Block,
        mut otherwise: Block,
    ) -> Result<(), String> {
        let leaves = |block: &Block| (!block.ended).then_some(block.stack.len());
        let values = [leaves(&then), leaves(&otherwise)];
        let condition = format!("{}.truthy()", test.receiver());
        if values.iter().all(|v| matches!(v, None | Some(0))) {
            self.flush(b);
            b.lines.push(format!("if {condition} {{"));
            b.lines.extend(indent(then.lines));
            if !otherwise.lines.is_empty() {
                b.lines.push("} else {".to_owned());
                b.lines.extend(indent(otherwise.lines));
            }
            b.lines.push("}".to_owned());
            return Ok(());
        }
        if !values.iter().all(|v| matches!(v, None | Some(1))) {
            return Err("an `if` whose blocks leave different values".to_owned());
        }
        let tail = |block: &mut Block| block.stack.pop().map(|v| v.value());
        let (then_value, otherwise_value) = (tail(&mut then), tail(&mut otherwise));
        if then.lines.is_empty()
            && otherwise.lines.is_empty()
            && let (Some(t), Some(o)) = (&then_value, &otherwise_value)
        {
            b.stack.push(Operand::expr(format!(
                "if {condition} {{ {t} }} else {{ {o} }}"
            )));
            return Ok(());
        }
        self.flush(b);
        let name = self.temp();
        b.lines.push(format!("let {name} = if {condition} {{"));
        b.lines.extend(indent(then.lines));
        b.lines.extend(then_value.map(|v| format!("    {v}")));
        b.lines.push("} else {".to_owned());
        b.lines.extend(indent(otherwise.lines));
        b.lines.extend(otherwise_value.map(|v| format!("    {v}")));
        b.lines.push("};".to_owned());
        b.stack.push(Operand::place(name));
        Ok(())
    }

    /// Closure `index` as a Rust closure of `arity` parameters, on one line.
    fn closure(&mut self, index: u32, arity: usize) -> Result<String, String> {
        let (params, body) = self.closure_parts(index, arity)?;
        Ok(format!(
            "|{params}| -> Result<Value, Thrown> {{ {} }}",
            one_line(&body)
        ))
    }

    /// Closure `index` as a `move` closure that runs after the function returned: it
    /// owns `this` and copies of the slots it reads that live outside it.
    fn moving_closure(&mut self, index: u32, arity: usize) -> Result<String, String> {
        let (params, body) = self.closure_parts(index, arity)?;
        let reach = &self.reach[index as usize];
        let mut head = String::new();
        let mut rebind = "";
        if self.function.class.is_some() {
            head.push_str("let this = Arc::clone(this); ");
            rebind = "let this = &this; ";
        } else if self.function.entity.is_some() {
            head.push_str("let this = this.clone(); ");
        }
        for slot in &self.reach_slots[index as usize] {
            let inside = self.homes[*slot as usize].is_some_and(|home| reach.contains(&home));
            if !inside {
                head.push_str(&format!("let s{slot} = s{slot}.clone(); "));
            }
        }
        Ok(format!(
            "{{ {head}move |{params}| -> Result<Value, Thrown> {{ {rebind}{} }} }}",
            one_line(&body)
        ))
    }

    /// [`Op::Function`]: closure `index` as a function value, a `move` closure that owns
    /// `this` and copies of the slots it reads that live outside it (as
    /// [`Printer::moving_closure`]) and copies them again for each call; an async one
    /// returns its promise at once.
    fn function_value(&mut self, index: u32) -> Result<String, String> {
        let function = self.function;
        let closure = function
            .closures
            .get(index as usize)
            .ok_or_else(|| format!("closure {index} does not exist"))?;
        let is_async = closure.is_async;
        let params: String = closure
            .params
            .iter()
            .enumerate()
            .map(|(i, slot)| format!("let mut s{slot} = di::arg(&args, {i}); "))
            .collect();
        let mut lines = self.declarations(Some(index), &closure.params);
        let tries = std::mem::take(&mut self.tries);
        let saved = (self.in_closure, self.async_closure);
        if is_async {
            (self.in_closure, self.async_closure) = (0, true);
        } else {
            self.in_closure += 1;
        }
        let block = self.block(&closure.code);
        (self.in_closure, self.async_closure) = saved;
        self.tries = tries;
        lines.extend(self.finish(block?));
        let body = one_line(&lines);
        let reach = &self.reach[index as usize];
        let (mut head, mut each, mut rebind) = (String::new(), String::new(), "");
        if function.class.is_some() {
            head.push_str("let this = Arc::clone(this); ");
            each.push_str("let this = Arc::clone(&this); ");
            rebind = "let this = &this; ";
        } else if function.entity.is_some() {
            head.push_str("let this = this.clone(); ");
            each.push_str("let this = this.clone(); ");
        }
        for slot in &self.reach_slots[index as usize] {
            let inside = self.homes[*slot as usize].is_some_and(|home| reach.contains(&home));
            if !inside {
                head.push_str(&format!("let s{slot} = s{slot}.clone(); "));
                each.push_str(&format!("let s{slot} = s{slot}.clone(); "));
            }
        }
        let run = if is_async {
            format!("Ok(js::async_fn(async move {{ {rebind}{body} }}))")
        } else {
            format!("{rebind}{body}")
        };
        Ok(format!(
            "{{ {head}Value::function(js::Function::new(move |args: Vec<Value>| -> Result<Value, Thrown> {{ {each}{params}{run} }})) }}"
        ))
    }

    fn closure_parts(&mut self, index: u32, arity: usize) -> Result<(String, Vec<String>), String> {
        let function = self.function;
        let closure = function
            .closures
            .get(index as usize)
            .ok_or_else(|| format!("closure {index} does not exist"))?;
        let params: Vec<String> = (0..arity)
            .map(|i| match closure.params.get(i) {
                Some(slot) => format!("mut s{slot}: Value"),
                None => "_: Value".to_owned(),
            })
            .collect();
        let bound = &closure.params[..arity.min(closure.params.len())];
        let mut lines = self.declarations(Some(index), bound);
        // A `return` in the closure is its own, whatever `try` it is in.
        let tries = std::mem::take(&mut self.tries);
        self.in_closure += 1;
        let block = self.block(&closure.code);
        self.in_closure -= 1;
        self.tries = tries;
        let block = block?;
        lines.extend(self.finish(block));
        Ok((params.join(", "), lines))
    }

    /// A global function with exactly the arguments the lowering pushed.
    fn global(&mut self, function: GlobalFunction, args: Vec<Operand>) -> String {
        let reads = match function {
            GlobalFunction::ConsoleLog
            | GlobalFunction::ConsoleError
            | GlobalFunction::ObjectAssign
            | GlobalFunction::Log { .. } => args.len(),
            GlobalFunction::DateNow | GlobalFunction::RandomUuid => 0,
            _ => 1,
        };
        let (args, prefix) = self.bind(args, reads, false);
        let first = || {
            args.first()
                .cloned()
                .unwrap_or_else(|| Operand::literal("Value::Undefined"))
        };
        let code = match function {
            GlobalFunction::String => format!("js::string({})?", first().by_ref()),
            GlobalFunction::Number => format!("js::to_number({})?", first().by_ref()),
            GlobalFunction::JsonStringify => format!("js::json_stringify({})?", first().by_ref()),
            GlobalFunction::PromiseResolve => format!("js::promise_resolve({})", first().value()),
            GlobalFunction::PromiseAll => format!("js::promise_all({})", first().by_ref()),
            GlobalFunction::ConsoleLog => format!("js::console_log(&[{}])?", Self::values(&args)),
            GlobalFunction::ConsoleError => {
                format!("js::console_error(&[{}])?", Self::values(&args))
            }
            GlobalFunction::DateNow => "pipeline::date_now()".to_owned(),
            GlobalFunction::ParseInt { radix_ten } => {
                format!("js::parse_int({}, {radix_ten})?", first().by_ref())
            }
            GlobalFunction::IsNaN => format!("js::is_nan({})?", first().by_ref()),
            GlobalFunction::RandomUuid => "js::random_uuid()?".to_owned(),
            GlobalFunction::ObjectAssign => format!(
                "js::object_assign({}, &[{}])?",
                first().by_ref(),
                Self::values(args.get(1..).unwrap_or_default())
            ),
            GlobalFunction::ProcessEnv => {
                format!("nest_ultrafast_runtime::env::read({})?", first().by_ref())
            }
            GlobalFunction::Log {
                level,
                instance,
                timestamp,
            } => {
                let level = log_level(level);
                if instance {
                    format!(
                        "nest_ultrafast_runtime::log::call({level}, Some({}), {timestamp}, vec![{}])?",
                        first().by_ref(),
                        Self::values(args.get(1..).unwrap_or_default())
                    )
                } else {
                    format!(
                        "nest_ultrafast_runtime::log::call({level}, None, false, vec![{}])?",
                        Self::values(&args)
                    )
                }
            }
        };
        if prefix.is_empty() {
            code
        } else {
            format!("{{ {prefix}{code} }}")
        }
    }
}

/// The runtime's `log::Level` of a [`lir::LogLevel`], as Rust.
pub(super) fn log_level(level: lir::LogLevel) -> &'static str {
    match level {
        lir::LogLevel::Verbose => "nest_ultrafast_runtime::log::Level::Verbose",
        lir::LogLevel::Debug => "nest_ultrafast_runtime::log::Level::Debug",
        lir::LogLevel::Log => "nest_ultrafast_runtime::log::Level::Log",
        lir::LogLevel::Warn => "nest_ultrafast_runtime::log::Level::Warn",
        lir::LogLevel::Error => "nest_ultrafast_runtime::log::Level::Error",
        lir::LogLevel::Fatal => "nest_ultrafast_runtime::log::Level::Fatal",
    }
}

/// An object literal: `Value::object(...)`, or with spreads an `Object` filled in
/// order (each spread copies the properties when it is reached, as in JavaScript).
fn object(entries: &[ObjectEntry], values: &[Operand]) -> String {
    if entries
        .iter()
        .all(|e| matches!(e, ObjectEntry::Property { .. }))
    {
        let properties: Vec<String> = entries
            .iter()
            .zip(values)
            .map(|(entry, value)| match entry {
                ObjectEntry::Property { key } => format!("({key:?}, {})", value.value()),
                ObjectEntry::Spread => unreachable!("checked above"),
            })
            .collect();
        return format!("Value::object(vec![{}])", properties.join(", "));
    }
    let mut out = "{ let mut o = Object::new(); ".to_owned();
    for (entry, value) in entries.iter().zip(values) {
        match entry {
            ObjectEntry::Property { key } => {
                out.push_str(&format!("js::put(&mut o, {key:?}, {}); ", value.value()));
            }
            ObjectEntry::Spread => {
                out.push_str(&format!("js::spread_into(&mut o, {}); ", value.by_ref()));
            }
        }
    }
    out.push_str("Value::from_object(o) }");
    out
}

fn reflect_target(target: ReflectTarget) -> &'static str {
    match target {
        ReflectTarget::Handler => "Target::Handler",
        ReflectTarget::Class => "Target::Class",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn function(
        params: u32,
        locals: u32,
        code: Vec<Op>,
        closures: Vec<lir::Closure>,
    ) -> lir::Function {
        lir::Function {
            name: "f".into(),
            source: lir::Source {
                file: "src/a.ts".into(),
                line: 1,
                column: 1,
            },
            params,
            param_kinds: vec![],
            locals,
            is_async: false,
            class: None,
            entity: None,
            code,
            closures,
        }
    }

    fn print(f: &lir::Function) -> Vec<String> {
        let program = lir::Program {
            lir_version: lir::LIR_VERSION,
            blob: Vec::new(),
            bootstrap: lir::Bootstrap {
                port: lir::Port::Fixed { value: 3000 },
                global_prefix: None,
                shutdown_signals: None,
                layers: vec![],
                host: None,
                cors: None,
                start_failure: None,
                after_listen: None,
                before_listen: None,
                providers: vec![],
                logger: None,
                buffer_logs: false,
                failure_handler: None,
                entry: None,
                sites: Vec::new(),
                raw_body: false,
                force_close_connections: false,
                no_body_parser: false,
                no_abort_on_error: false,
                static_assets: Vec::new(),
                serve_files: false,
                swagger: None,
                route_lines: Vec::new(),
                releases: lir::Releases::LATEST,
                context: false,
                fastify: None,
            },
            graph: lir::Graph {
                classes: vec![],
                modules: vec![],
                symbols: vec![],
            },
            classes: vec![],
            functions: vec![],
            globals: vec![],
            scope: vec![],
            values: vec![],
            factories: vec![],
            dtos: vec![],
            entities: vec![],
            instances: vec![],
            packages: vec![],
            schemas: vec![],
            package_classes: vec![],
            gateways: Vec::new(),
            gateway_releases: None,
            routes: vec![],
        };
        let cx = Context {
            program: &program,
            methods: &[],
        };
        Printer::new(&cx, f).body().unwrap()
    }

    #[test]
    fn numbers_read_back_as_the_same_f64() {
        assert_eq!(number(1e21), "1e21");
        assert_eq!(number(3.25), "3.25");
        assert_eq!(number(2.0), "2.0");
        assert_eq!(number(5e-324), "5e-324");
        assert_eq!(number(-0.0), "-0.0");
        assert_eq!(number(f64::INFINITY), "f64::INFINITY");
        assert_eq!(number(f64::NAN), "f64::NAN");
    }

    /// `a + (a = 5)`: the old `a` is read before the assignment.
    #[test]
    fn values_pushed_before_an_effect_are_computed_before_it() {
        let f = function(
            1,
            1,
            vec![
                Op::Load { slot: 0 },
                Op::Number { value: 5.0 },
                Op::Dup,
                Op::Store { slot: 0 },
                Op::Binary {
                    operator: BinaryOp::Add,
                },
                Op::Return,
            ],
            vec![],
        );
        assert_eq!(
            print(&f),
            [
                "let t0 = s0.clone();",
                "s0 = Value::Number(5.0);",
                "return Ok(js::add(&t0, &Value::Number(5.0))?);",
            ]
        );
    }

    /// `b = a.x;` as a statement: the value is computed once, not once for the store and
    /// once for the dropped expression value.
    #[test]
    fn a_duplicated_value_is_computed_once() {
        let f = function(
            1,
            2,
            vec![
                Op::Load { slot: 0 },
                Op::Get { key: "x".into() },
                Op::Dup,
                Op::Store { slot: 1 },
                Op::Pop,
            ],
            vec![],
        );
        assert_eq!(
            print(&f),
            [
                "let mut s1: Value = Value::Undefined;",
                "let t0 = js::get(&s0.clone(), \"x\")?;",
                "s1 = t0.clone();",
                "Ok(Value::Undefined)",
            ]
        );
    }

    /// Nested values stay one expression, in push order.
    #[test]
    fn pure_nesting_keeps_one_expression() {
        let f = function(
            1,
            1,
            vec![
                Op::Load { slot: 0 },
                Op::Get { key: "id".into() },
                Op::String { value: "x".into() },
                Op::Binary {
                    operator: BinaryOp::StrictEquals,
                },
                Op::Return,
            ],
            vec![],
        );
        assert_eq!(
            print(&f),
            [
                "return Ok(Value::Bool(js::strict_equals(&js::get(&s0.clone(), \"id\")?, &Value::str(\"x\"))));"
            ]
        );
    }

    /// A closure's own slots live in it; the arguments of a call to it are computed
    /// before it borrows the slots.
    #[test]
    fn closures_declare_their_own_slots() {
        let closure = lir::Closure {
            is_async: false,
            params: vec![1],
            code: vec![
                Op::Load { slot: 1 },
                Op::Store { slot: 2 },
                Op::Load { slot: 2 },
                Op::Load { slot: 0 },
                Op::Binary {
                    operator: BinaryOp::Add,
                },
                Op::Return,
            ],
        };
        let f = function(
            1,
            3,
            vec![
                Op::Number { value: 1.0 },
                Op::CallClosure {
                    closure: 0,
                    argc: 1,
                },
                Op::Return,
            ],
            vec![closure],
        );
        assert_eq!(
            print(&f),
            [
                "return Ok({ let a0 = Value::Number(1.0); (|mut s1: Value| -> Result<Value, Thrown> { let mut s2: Value = Value::Undefined; s2 = s1.clone(); return Ok(js::add(&s2.clone(), &s0.clone())?); })(a0)? });"
            ]
        );
    }

    /// A short-circuit whose right side has statements becomes an `if` that stores.
    #[test]
    fn short_circuits_with_statements() {
        let f = function(
            1,
            1,
            vec![
                Op::Load { slot: 0 },
                Op::Nullish {
                    right: vec![Op::Number { value: 2.0 }, Op::Dup, Op::Store { slot: 0 }],
                },
                Op::Return,
            ],
            vec![],
        );
        assert_eq!(
            print(&f),
            [
                "let mut t0 = s0.clone();",
                "if t0.is_nullish() {",
                "    s0 = Value::Number(2.0);",
                "    t0 = Value::Number(2.0);",
                "}",
                "return Ok(t0.clone());",
            ]
        );
    }
}
