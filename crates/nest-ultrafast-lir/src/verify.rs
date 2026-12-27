//! Checks that every index of a program points at something, before an engine runs it:
//! the engine then indexes without checking, and a corrupt or hand-edited payload is
//! an error at startup instead of a crash in the middle of a request.

use crate::{
    Class, Enhancer, Export, Extract, FieldInit, Function, Host, Metatype, Op, Param, ParamKind,
    Port, Program, Provide, Receiver, RxOperatorKind, Token,
};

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
    // The application's classes, the packages' classes, then classes that are only
    // tokens (which the container never creates).
    if program.classes.len() + program.package_classes.len() > program.graph.classes.len() {
        return Err("more classes than the graph has".to_owned());
    }
    let packages = program.packages.len();
    for class in &program.package_classes {
        if class.package as usize >= packages {
            return Err(format!("package class `{}` of no package", class.name));
        }
    }
    for layers in &program.bootstrap.layers {
        if layers.package as usize >= packages {
            return Err("layers of no package".to_owned());
        }
    }
    swagger(program)?;
    for schema in &program.schemas {
        if let crate::SchemaTree::Valibot { root } = &schema.tree {
            valibot_functions(root, &mut |id| {
                function(id, &format!("schema `{}`", schema.name))
            })?;
        }
    }
    for route in &program.routes {
        for param in &route.params {
            if param
                .schema
                .is_some_and(|s| s as usize >= program.schemas.len())
            {
                return Err("a parameter's schema that does not exist".to_owned());
            }
        }
    }
    for &class in &program.instances {
        if class as usize >= program.classes.len() {
            return Err(format!("`new` of class {class}, which does not exist"));
        }
    }
    for (index, entity) in program.entities.iter().enumerate() {
        let what = format!("entity `{}`", entity.name);
        let ids = std::iter::once(entity.constructor)
            .chain(entity.getters.iter().map(|g| g.function))
            .chain(
                entity
                    .transforms
                    .iter()
                    .flat_map(|t| t.functions.iter().copied()),
            );
        for id in ids {
            function(id, &what)?;
            if program.functions[id as usize].entity != Some(index as u32) {
                return Err(format!("{what} has a function of another `this`"));
            }
        }
    }
    for &id in &program.scope {
        function(id, "a module-level value")?;
        let f = &program.functions[id as usize];
        if f.params != 0 || f.is_async || f.class.is_some() || f.entity.is_some() {
            return Err(format!(
                "`{}`: a module-level value must be a plain function without parameters",
                f.name
            ));
        }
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
    bootstrap(program)?;
    for (index, class) in program.classes.iter().enumerate() {
        if let Some(id) = class.constructor {
            function(id, &format!("the constructor of `{}`", class.name))?;
            let f = &program.functions[id as usize];
            if f.class != Some(index as u32) || f.params != 0 || f.is_async {
                return Err(format!(
                    "the constructor of `{}` must be a method without parameters",
                    class.name
                ));
            }
        }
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
        parameters(program, &route.params, route.arity, &what)?;
        for enhancer in route.guards.iter().chain(&route.interceptors) {
            self::enhancer(program, enhancer).map_err(|error| format!("{what}: {error}"))?;
        }
    }
    gateways(program)?;
    for f in &program.functions {
        function_body(program, f).map_err(|error| format!("`{}`: {error}", f.name))?;
    }
    Ok(())
}

/// The parameters of a route or a message handler, with their pipes.
fn parameters(program: &Program, params: &[Param], arity: u32, what: &str) -> Result<(), String> {
    for param in params {
        if param.index >= arity {
            return Err(format!("{what} has a parameter past its arity"));
        }
        if let Metatype::Dto { index } = param.metatype
            && index as usize >= program.dtos.len()
        {
            return Err(format!("{what} names a DTO that does not exist"));
        }
        if let Extract::Custom { function: id } = param.extract {
            let factory = program.functions.get(id as usize).is_some_and(|f| {
                f.params == 2
                    && f.param_kinds == [ParamKind::Value, ParamKind::Context]
                    && !f.is_async
                    && f.class.is_none()
                    && f.entity.is_none()
            });
            if !factory {
                return Err(format!(
                    "{what}: a parameter factory must be a plain function of `data` and an `ExecutionContext`"
                ));
            }
        }
        for pipe in &param.pipes {
            self::enhancer(program, pipe).map_err(|error| format!("{what}: {error}"))?;
        }
    }
    Ok(())
}

/// The gateways: methods of their class, and plain functions for the decorators' arguments.
fn gateways(program: &Program) -> Result<(), String> {
    if !program.gateways.is_empty() && program.gateway_releases.is_none() {
        return Err("gateways without the releases of their packages".to_owned());
    }
    for gateway in &program.gateways {
        let what = format!("gateway `{}`", gateway.name);
        if gateway.class as usize >= program.classes.len()
            || gateway.module as usize >= program.graph.modules.len()
        {
            return Err(format!("{what} is an instance that does not exist"));
        }
        let plain = |id: u32| match program.functions.get(id as usize) {
            Some(f) if f.params == 0 && f.class.is_none() && !f.is_async => Ok(()),
            _ => Err(format!("{what}: function {id} is no value")),
        };
        let method = |id: u32| match program.functions.get(id as usize) {
            Some(f) if f.class == Some(gateway.class) => Ok(()),
            _ => Err(format!("{what}: function {id} is not one of its methods")),
        };
        let filters = |filters: &[crate::Filter]| {
            filters.iter().try_for_each(|filter| match &filter.filter {
                Enhancer::Class { .. } | Enhancer::Instance { .. } => {
                    enhancer(program, &filter.filter).map_err(|error| format!("{what}: {error}"))
                }
                _ => Err(format!("{what} has a filter that is no class")),
            })
        };
        for id in [gateway.port, gateway.options].into_iter().flatten() {
            plain(id)?;
        }
        for id in [gateway.set_server, gateway.after_init]
            .into_iter()
            .flatten()
        {
            method(id)?;
        }
        for hook in [&gateway.handle_connection, &gateway.handle_disconnect]
            .into_iter()
            .flatten()
        {
            method(hook.function)?;
            filters(&hook.filters)?;
        }
        for handler in &gateway.handlers {
            plain(handler.message)?;
            method(handler.handler)?;
            filters(&handler.filters)?;
            for entry in handler
                .class_metadata
                .iter()
                .chain(&handler.handler_metadata)
            {
                plain(entry.value)?;
            }
            parameters(program, &handler.params, handler.arity, &what)?;
            for enhancer in handler.guards.iter().chain(&handler.interceptors) {
                self::enhancer(program, enhancer).map_err(|error| format!("{what}: {error}"))?;
            }
        }
    }
    Ok(())
}

/// What `bootstrap()` refers to: the function before `app.listen()` (no parameters, not
/// async, since nothing awaits it), the providers `app.get()` returned, and a port or
/// host that it computes.
fn bootstrap(program: &Program) -> Result<(), String> {
    let b = &program.bootstrap;
    if let Some(id) = b.before_listen {
        let f = program.functions.get(id as usize).ok_or_else(|| {
            format!("`before_listen` refers to function {id}, which does not exist")
        })?;
        if f.params != 0 || f.is_async || f.class.is_some() || f.entity.is_some() {
            return Err("`before_listen` must be a plain function without parameters".to_owned());
        }
    }
    let computed = matches!(b.port, Port::Value) || matches!(b.host, Some(Host::Value));
    if let Some(id) = b.failure_handler {
        let f = program.functions.get(id as usize).ok_or_else(|| {
            format!("`failure_handler` refers to function {id}, which does not exist")
        })?;
        if f.params != 0 || f.is_async || f.class.is_some() || f.entity.is_some() {
            return Err("`failure_handler` must be a plain function without parameters".to_owned());
        }
    }
    if computed && b.before_listen.is_none() {
        return Err("a port or host from `before_listen` without it".to_owned());
    }
    for provider in &b.providers {
        let provides = |module: u32, made: &dyn Fn(&crate::Provide) -> bool| {
            program
                .graph
                .modules
                .get(module as usize)
                .is_some_and(|m| m.providers.iter().flatten().any(|def| made(&def.provide)))
        };
        let exists = match *provider {
            crate::BootstrapProvider::Class { module, class } => {
                (module as usize) < program.graph.modules.len()
                    && (class as usize) < program.graph.classes.len()
            }
            crate::BootstrapProvider::Value { module, value } => provides(
                module,
                &|p| matches!(p, crate::Provide::Value { value: v } if *v == value),
            ),
            crate::BootstrapProvider::Factory { module, factory } => provides(
                module,
                &|p| matches!(p, crate::Provide::Factory { factory: f, .. } if *f == factory),
            ),
            crate::BootstrapProvider::Missing { .. } => true,
        };
        if !exists {
            return Err("a provider of `app.get()` that does not exist".to_owned());
        }
    }
    Ok(())
}

/// The transform functions of a valibot schema.
fn valibot_functions(
    schema: &crate::ValibotSchema,
    each: &mut dyn FnMut(u32) -> Result<(), String>,
) -> Result<(), String> {
    match schema {
        crate::ValibotSchema::String | crate::ValibotSchema::Number => Ok(()),
        crate::ValibotSchema::Object { entries } => entries
            .iter()
            .try_for_each(|e| valibot_functions(&e.schema, each)),
        crate::ValibotSchema::Pipe { schema, actions } => {
            valibot_functions(schema, each)?;
            for action in actions {
                let crate::ValibotAction::Transform { function } = action;
                each(*function)?;
            }
            Ok(())
        }
    }
}

fn enhancer(program: &Program, enhancer: &Enhancer) -> Result<(), String> {
    let method = |id: u32, class: u32| -> Result<(), String> {
        match program.functions.get(id as usize) {
            Some(f) if f.class == Some(class) => Ok(()),
            Some(f) => Err(format!("`{}` is not a method of the enhancer", f.name)),
            None => Err(format!("function {id} does not exist")),
        }
    };
    let module = |m: u32| -> Result<(), String> {
        if (m as usize) < program.graph.modules.len() {
            Ok(())
        } else {
            Err(format!("module {m} does not exist"))
        }
    };
    match enhancer {
        Enhancer::ParsePipe { .. }
        | Enhancer::ParseFilePipe { .. }
        | Enhancer::StandardSchemaPipe { .. }
        | Enhancer::ClassSerializer => Ok(()),
        Enhancer::ValidationPipe {
            exception_factory, ..
        } => match exception_factory.map(|id| program.functions.get(id as usize)) {
            Some(None) => Err("an `exceptionFactory` that does not exist".to_owned()),
            _ => Ok(()),
        },
        Enhancer::StandardSchemaSerializer {
            default,
            handler,
            class,
        } => {
            for index in [default, handler, class].into_iter().flatten() {
                if *index as usize >= program.schemas.len() {
                    return Err(format!("schema {index} does not exist"));
                }
            }
            Ok(())
        }
        Enhancer::Class {
            module: m,
            class,
            method: id,
            ..
        } => {
            module(*m)?;
            if *class as usize >= program.classes.len() {
                return Err(format!("enhancer class {class} does not exist"));
            }
            method(*id, *class)
        }
        Enhancer::Instance {
            instance,
            method: id,
            ..
        } => {
            let class = program
                .instances
                .get(*instance as usize)
                .ok_or_else(|| format!("instance {instance} does not exist"))?;
            method(*id, *class)
        }
        Enhancer::Package {
            package,
            module: m,
            class,
            ..
        } => {
            module(*m)?;
            let own = (*class as usize)
                .checked_sub(program.classes.len())
                .and_then(|i| program.package_classes.get(i));
            match own {
                Some(c) if c.package == *package => Ok(()),
                _ => Err(format!("class {class} is not a class of package {package}")),
            }
        }
    }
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
    if !f.param_kinds.is_empty() && f.param_kinds.len() != f.params as usize {
        return Err("parameter kinds for some parameters only".to_owned());
    }
    if let Some(entity) = f.entity
        && entity as usize >= program.entities.len()
    {
        return Err(format!("entity {entity} does not exist"));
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
    block(&scope, &f.code, &mut Vec::new())?;
    let closures = Scope {
        awaits: false,
        ..scope
    };
    for closure in &f.closures {
        for &slot in &closure.params {
            closures.slot(slot)?;
        }
        let own = Scope {
            awaits: closure.is_async,
            ..closures
        };
        block(&own, &closure.code, &mut Vec::new())?;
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

    /// Parameter `slot`, which must be of `kind`.
    fn param(&self, slot: u32, kind: ParamKind) -> Result<(), String> {
        if self.function.param_kinds.get(slot as usize) == Some(&kind) {
            Ok(())
        } else {
            Err(format!("slot {slot} is no {kind:?} parameter"))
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

/// `breakables`: whether each enclosing [`Op::Loop`] (`true`) or [`Op::Block`] is a loop,
/// innermost last.
fn block(scope: &Scope<'_>, code: &[Op], breakables: &mut Vec<bool>) -> Result<(), String> {
    for op in code {
        match op {
            Op::Load { slot } | Op::Store { slot } => scope.slot(*slot)?,
            Op::LoadGlobal { index } if *index as usize >= scope.program.globals.len() => {
                return Err(format!("global {index} does not exist"));
            }
            Op::LoadScope { index } | Op::StoreScope { index }
                if *index as usize >= scope.program.scope.len() =>
            {
                return Err(format!("module-level value {index} does not exist"));
            }
            Op::CallFunction { function, .. } => {
                let callee = scope
                    .program
                    .functions
                    .get(*function as usize)
                    .ok_or_else(|| format!("function {function} does not exist"))?;
                if callee.class.is_some()
                    || callee.entity.is_some()
                    || !callee.param_kinds.is_empty()
                {
                    return Err(format!("`{}` is not a plain function", callee.name));
                }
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
            Op::Builtin {
                builtin,
                this,
                closures,
                ..
            } => {
                if !crate::BUILTINS.contains(&builtin.as_str()) {
                    return Err(format!("unknown built-in `{builtin}`"));
                }
                if let Some(closure) = closures
                    .iter()
                    .find(|&&closure| closure as usize >= scope.function.closures.len())
                {
                    return Err(format!("closure {closure} does not exist"));
                }
                if builtin.contains(".prototype.") != *this {
                    return Err(format!(
                        "built-in `{builtin}` called with the wrong receiver"
                    ));
                }
            }
            Op::CallProvider { provider, .. }
                if *provider as usize >= scope.program.bootstrap.providers.len() =>
            {
                return Err(format!("provider {provider} of `app.get()` does not exist"));
            }
            Op::Boot {
                call: crate::BootCall::SwaggerDocument { index },
                ..
            } if scope
                .program
                .bootstrap
                .swagger
                .as_ref()
                .is_none_or(|s| *index as usize >= s.documents.len()) =>
            {
                return Err(format!(
                    "`SwaggerModule.createDocument()` {index} does not exist"
                ));
            }
            Op::Boot {
                call: crate::BootCall::Swagger { index },
                ..
            } if scope
                .program
                .bootstrap
                .swagger
                .as_ref()
                .is_none_or(|s| *index as usize >= s.setups.len()) =>
            {
                return Err(format!("`SwaggerModule.setup()` {index} does not exist"));
            }
            Op::Iterate { closure, .. } | Op::CallClosure { closure, .. }
                if *closure as usize >= scope.function.closures.len() =>
            {
                return Err(format!("closure {closure} does not exist"));
            }
            Op::Iterate { closure, .. } | Op::CallClosure { closure, .. }
                if scope.function.closures[*closure as usize].is_async =>
            {
                return Err(format!("async closure {closure} called in place"));
            }
            Op::Function { closure } if *closure as usize >= scope.function.closures.len() => {
                return Err(format!("closure {closure} does not exist"));
            }
            Op::If { then, otherwise } => {
                block(scope, then, breakables)?;
                block(scope, otherwise, breakables)?;
            }
            Op::And { right } | Op::Or { right } | Op::Nullish { right } => {
                block(scope, right, breakables)?
            }
            Op::Loop { body, next } => {
                breakables.push(true);
                let result = block(scope, body, breakables).and(block(scope, next, breakables));
                breakables.pop();
                result?;
            }
            Op::Block { body } => {
                breakables.push(false);
                let result = block(scope, body, breakables);
                breakables.pop();
                result?;
            }
            Op::Try {
                body,
                catch,
                finally,
            } => {
                block(scope, body, breakables)?;
                if let Some(catch) = catch {
                    if let Some(slot) = catch.slot {
                        scope.slot(slot)?;
                    }
                    block(scope, &catch.body, breakables)?;
                }
                if let Some(finally) = finally {
                    block(scope, finally, breakables)?;
                }
            }
            Op::Break { depth } if *depth as usize >= breakables.len() => {
                return Err(format!(
                    "`break` {depth} levels out of {}",
                    breakables.len()
                ));
            }
            Op::Continue { depth } => {
                let target = breakables.len().checked_sub(*depth as usize + 1);
                if target.is_none_or(|i| !breakables[i]) {
                    return Err(format!("`continue` {depth} levels out is no loop"));
                }
            }
            Op::Await if !scope.awaits => {
                return Err("`await` outside an async function".to_owned());
            }
            Op::This if scope.function.entity.is_none() => {
                return Err("`this` of an entity outside its code".to_owned());
            }
            Op::New { entity, .. } if *entity as usize >= scope.program.entities.len() => {
                return Err(format!("entity {entity} does not exist"));
            }
            Op::ContextRequest { param }
            | Op::ContextStatus { param }
            | Op::ContextMessage { param, .. }
            | Op::BaseWsFilter { param }
            | Op::ContextName { param, .. }
            | Op::Reflect { param, .. } => scope.param(*param, ParamKind::Context)?,
            Op::Handle { param } => scope.param(*param, ParamKind::CallHandler)?,
            Op::RxPipe { operators, .. } => {
                for operator in operators {
                    match (operator.kind, operator.closure) {
                        (RxOperatorKind::Take, None) => {}
                        (RxOperatorKind::Take, Some(_)) | (_, None) => {
                            return Err(
                                "an RxJS operator without its callback, or `take` with one"
                                    .to_owned(),
                            );
                        }
                        (_, Some(closure)) if closure as usize >= scope.function.closures.len() => {
                            return Err(format!("closure {closure} does not exist"));
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// The Swagger setups: their static mounts name existing roots, the files lie inside the
/// decompressed blob, and there is a blob exactly when there are files.
fn swagger(program: &Program) -> Result<(), String> {
    let Some(swagger) = &program.bootstrap.swagger else {
        return if program.blob.is_empty() {
            Ok(())
        } else {
            Err("a blob without Swagger assets".to_owned())
        };
    };
    let sites = program.bootstrap.sites.len();
    let prefix_sites = swagger
        .documents
        .iter()
        .map(|d| &d.prefix_sites)
        .chain(swagger.setups.iter().map(|s| &s.prefix_sites));
    for list in prefix_sites {
        if list.iter().any(|&site| site as usize >= sites) {
            return Err("a Swagger call after a site that does not exist".to_owned());
        }
    }
    for setup in &swagger.setups {
        for layer in &setup.layers {
            if let crate::swagger::SwaggerLayer::Static { root, .. } = layer
                && *root as usize >= swagger.assets.len()
            {
                return Err(format!("Swagger static root {root} does not exist"));
            }
        }
    }
    for root in &swagger.assets {
        for file in &root.files {
            if file
                .offset
                .checked_add(file.size)
                .is_none_or(|end| end > swagger.assets_size)
            {
                return Err(format!(
                    "Swagger asset `{}` lies outside the blob",
                    file.name
                ));
            }
        }
    }
    if swagger.assets.is_empty() != program.blob.is_empty() {
        return Err("Swagger assets and the blob do not go together".to_owned());
    }
    Ok(())
}
