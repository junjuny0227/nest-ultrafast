//! Checks that every index of a program points at something, before an engine runs it:
//! the engine then indexes without checking, and a corrupt or hand-edited payload is
//! an error at startup instead of a crash in the middle of a request.

use crate::{Class, Export, FieldInit, Function, Metatype, Op, Program, Provide, Receiver, Token};

pub fn verify(program: &Program) -> Result<(), String> {
    let functions = program.functions.len();
    let function = |id: u32, what: &str| -> Result<(), String> {
        if (id as usize) < functions {
            Ok(())
        } else {
            Err(format!(
                "{what} refers to function {id}, but there are {functions}"
            ))
        }
    };
    graph(program)?;
    if program.classes.len() > program.graph.classes.len() {
        return Err("more classes than the graph has".to_owned());
    }
    for &id in program
        .globals
        .iter()
        .chain(&program.values)
        .chain(&program.factories)
    {
        function(id, "a provider or module argument")?;
    }
    if let Some(id) = program.bootstrap.after_listen {
        function(id, "`after_listen`")?;
    }
    for class in &program.classes {
        for field in &class.fields {
            if let FieldInit::Value { function: id } = field.init {
                function(id, &format!("field `{}.{}`", class.name, field.name))?;
            }
        }
        for hook in &class.hooks {
            function(hook.function, &format!("a hook of `{}`", class.name))?;
        }
        for method in class.dispatch.iter().flatten() {
            function(
                method.function,
                &format!("`{}.{}`", class.name, method.name),
            )?;
        }
    }
    for route in &program.routes {
        let what = format!("route `{}`", route.path);
        function(route.handler, &what)?;
        if route.class as usize >= program.classes.len()
            || route.module as usize >= program.graph.modules.len()
        {
            return Err(format!("{what} names a controller that does not exist"));
        }
        for entry in route.class_metadata.iter().chain(&route.handler_metadata) {
            function(entry.value, &what)?;
        }
        for param in &route.params {
            if param.index >= route.arity {
                return Err(format!("{what} has a parameter past its arity"));
            }
            if let Metatype::Dto { index } = param.metatype
                && index as usize >= program.dtos.len()
            {
                return Err(format!("{what} names a DTO that does not exist"));
            }
        }
    }
    for f in &program.functions {
        function_body(program, f).map_err(|error| format!("`{}`: {error}", f.name))?;
    }
    Ok(())
}

fn graph(program: &Program) -> Result<(), String> {
    let graph = &program.graph;
    let token = |token: &Token| -> Result<(), String> {
        match token {
            Token::Class { index } if *index as usize >= graph.classes.len() => {
                Err(format!("token class {index} does not exist"))
            }
            Token::Symbol { index } if *index as usize >= graph.symbols.len() => {
                Err(format!("symbol {index} does not exist"))
            }
            _ => Ok(()),
        }
    };
    let class = |index: u32| -> Result<(), String> {
        if (index as usize) < graph.classes.len() {
            Ok(())
        } else {
            Err(format!("class {index} does not exist"))
        }
    };
    let module = |index: u32| -> Result<(), String> {
        if (index as usize) < graph.modules.len() {
            Ok(())
        } else {
            Err(format!("module {index} does not exist"))
        }
    };
    for def in &graph.classes {
        for dep in &def.deps {
            token(&dep.token)?;
        }
    }
    for def in &graph.modules {
        for &import in def.imports.iter().flatten() {
            module(import)?;
        }
        for &controller in def.controllers.iter().flatten() {
            class(controller)?;
        }
        for &c in def.injectables.iter().chain(&def.enhancers) {
            class(c)?;
        }
        for provider in def.providers.iter().flatten() {
            token(&provider.token)?;
            match &provider.provide {
                Provide::Class { class: c } => class(*c)?,
                Provide::Value { value } if *value as usize >= program.values.len() => {
                    return Err(format!("value {value} does not exist"));
                }
                Provide::Factory { factory, inject } => {
                    if *factory as usize >= program.factories.len() {
                        return Err(format!("factory {factory} does not exist"));
                    }
                    for dep in inject {
                        token(&dep.token)?;
                    }
                }
                Provide::Existing { token: t } => token(t)?,
                Provide::Value { .. } => {}
            }
        }
        for export in def.exports.iter().flatten() {
            match export {
                Export::Token { token: t } => token(t)?,
                Export::Module { module: m } => module(*m)?,
            }
        }
    }
    Ok(())
}

/// What a block may refer to.
struct Scope<'a> {
    program: &'a Program,
    function: &'a Function,
    class: Option<&'a Class>,
    /// Whether `await` may appear (an async function's own code, not a closure's).
    awaits: bool,
}

fn function_body(program: &Program, f: &Function) -> Result<(), String> {
    if f.params > f.locals {
        return Err("more parameters than slots".to_owned());
    }
    let class = match f.class {
        Some(c) => Some(
            program
                .classes
                .get(c as usize)
                .ok_or_else(|| format!("class {c} does not exist"))?,
        ),
        None => None,
    };
    let scope = Scope {
        program,
        function: f,
        class,
        awaits: f.is_async,
    };
    block(&scope, &f.code)?;
    let closures = Scope {
        awaits: false,
        ..scope
    };
    for closure in &f.closures {
        for &slot in &closure.params {
            closures.slot(slot)?;
        }
        block(&closures, &closure.code)?;
    }
    Ok(())
}

impl Scope<'_> {
    fn slot(&self, slot: u32) -> Result<(), String> {
        if slot < self.function.locals {
            Ok(())
        } else {
            Err(format!("slot {slot} of {}", self.function.locals))
        }
    }

    fn class(&self) -> Result<(u32, &Class), String> {
        match (self.function.class, self.class) {
            (Some(index), Some(class)) => Ok((index, class)),
            _ => Err("`this` in a function without one".to_owned()),
        }
    }

    fn dep(&self, dep: u32) -> Result<(), String> {
        let (index, _) = self.class()?;
        let deps = self.program.graph.classes[index as usize].deps.len();
        if (dep as usize) < deps {
            Ok(())
        } else {
            Err(format!("dependency {dep} of {deps}"))
        }
    }
}

fn block(scope: &Scope<'_>, code: &[Op]) -> Result<(), String> {
    for op in code {
        match op {
            Op::Load { slot } | Op::Store { slot } => scope.slot(*slot)?,
            Op::LoadGlobal { index } if *index as usize >= scope.program.globals.len() => {
                return Err(format!("global {index} does not exist"));
            }
            Op::GetField { field } | Op::SetField { field } => {
                let (_, class) = scope.class()?;
                if *field as usize >= class.fields.len() {
                    return Err(format!("field {field} of `{}`", class.name));
                }
            }
            Op::Template { quasis } if quasis.is_empty() => {
                return Err("a template without quasis".to_owned());
            }
            Op::Call {
                function, receiver, ..
            } => {
                let callee = scope
                    .program
                    .functions
                    .get(*function as usize)
                    .ok_or_else(|| format!("function {function} does not exist"))?;
                match receiver {
                    Receiver::This => {
                        let (index, _) = scope.class()?;
                        if callee.class != Some(index) {
                            return Err(format!("`{}` is not a method of `this`", callee.name));
                        }
                    }
                    Receiver::Dep { index } => {
                        scope.dep(*index)?;
                        if callee.class.is_none() {
                            return Err(format!("`{}` is not a method", callee.name));
                        }
                    }
                }
            }
            Op::CallByName { dep, .. } => scope.dep(*dep)?,
            Op::Iterate { closure, .. } | Op::CallClosure { closure, .. }
                if *closure as usize >= scope.function.closures.len() =>
            {
                return Err(format!("closure {closure} does not exist"));
            }
            Op::If { then, otherwise } => {
                block(scope, then)?;
                block(scope, otherwise)?;
            }
            Op::And { right } | Op::Or { right } | Op::Nullish { right } => block(scope, right)?,
            Op::Await if !scope.awaits => {
                return Err("`await` outside an async function".to_owned());
            }
            _ => {}
        }
    }
    Ok(())
}
