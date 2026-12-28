//! The native backend: Rust source printed from the lowered program (LIR).
//!
//! The lowering ([`crate::lower`]) decides what the application does, once, for both
//! backends; the engine runs its result and this module prints it as Rust, so the two
//! cannot drift apart. Every class of the application becomes a struct (the
//! dependencies its code calls and its fields) with one Rust method per function of
//! the class ([`body`] prints the stack code back as Rust expressions). `main`
//! describes the modules to the runtime's dependency injection container, which creates
//! the instances and runs the lifecycle hooks, and then builds the route table in the
//! order the program lists it. The generated code only removes boilerplate: tokens,
//! visibility and order are the container's job, and every decision about Nest's
//! semantics is already in the program.

use std::fmt::Write;

use nest_ultrafast_lir as lir;

use crate::{
    naming::{snake_case, type_name},
    packages,
};

mod body;
mod gateway;

use body::{Context, Printer};

/// `f_<name>`: the struct field of a class field.
fn field(name: &str) -> String {
    format!("f_{}", name.replace('$', "_dollar_"))
}

/// The function that creates an instance of entity `index`: `entity_new_<index>`.
fn entity_constructor(index: u32) -> String {
    format!("entity_new_{index}")
}

/// How a class holds one of its dependencies, from what its code does with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hold {
    /// Nothing calls it (a value is a field of its own, `Reflector` is read through
    /// the context).
    Nothing,
    /// Its methods are called statically: always an instance of this class.
    Static(u32),
    /// Its methods are called by name (`di::call`).
    Dynamic,
}

/// The Rust names of the program's classes and methods.
struct Names {
    /// The struct of each class of the application.
    types: Vec<String>,
    /// The Rust method name of each function that is a method of a class.
    methods: Vec<Option<String>>,
    /// How each class holds each of its dependencies.
    holds: Vec<Vec<Hold>>,
}

/// The optional features of `nest-ultrafast-runtime` that the generated project needs:
/// `prisma` when the program calls Prisma's runtime support (`Op::Package` of a
/// `prisma.*` function), `file-type` when a `ParseFilePipe` has a `FileTypeValidator`
/// that reads the file's bytes. The native backend leaves every other feature off, so an
/// application that does not use Prisma never compiles Prisma's query compiler, and one
/// without such a validator never compiles file-type's detector and inflater.
/// `schedule` when the program has `@nestjs/schedule` or makes cron's objects itself
/// (`Op::Package` of a `cron.*` or `luxon.*` function: `new CronJob()` without
/// `ScheduleModule`).
pub fn runtime_features(program: &lir::Program) -> Vec<&'static str> {
    let mut prisma = false;
    let mut cron = false;
    for function in &program.functions {
        let mut find = |op: &lir::Op| {
            if let lir::Op::Package { function, .. } = op {
                prisma |= function.starts_with("prisma.");
                cron |= function.starts_with("cron.") || function.starts_with("luxon.");
            }
        };
        visit(&function.code, &mut find);
        for closure in &function.closures {
            visit(&closure.code, &mut find);
        }
    }
    // A FileTypeValidator that reads the file's bytes (not `skipMagicNumbersValidation`)
    // needs the runtime's file-type detector.
    let file_type = program.routes.iter().flat_map(|route| &route.params).flat_map(|param| &param.pipes).any(|pipe| {
        matches!(pipe, lir::Enhancer::ParseFilePipe { options } if options.validators.iter().any(|validator| matches!(
            validator,
            lir::FileValidator::FileType { skip_magic_numbers_validation: false, .. }
        )))
    });
    // @nestjs/schedule's jobs need cron's parser and the time zone database.
    let schedule = cron
        || program
            .packages
            .iter()
            .any(|package| package.specifier == lir::packages::schedule::SPECIFIER);
    let mut features = Vec::new();
    if prisma {
        features.push("prisma");
    }
    if schedule {
        features.push("schedule");
    }
    if file_type {
        features.push("file-type");
    }
    let releases = program.gateway_releases.as_ref();
    if releases.is_some_and(|releases| releases.socket_io.is_some()) {
        features.push("socketio");
    }
    features
}

/// Every instruction of `code`, nested blocks included (closures are separate).
fn visit(code: &[lir::Op], f: &mut impl FnMut(&lir::Op)) {
    for op in code {
        f(op);
        match op {
            lir::Op::If { then, otherwise } => {
                visit(then, f);
                visit(otherwise, f);
            }
            lir::Op::And { right } | lir::Op::Or { right } | lir::Op::Nullish { right } => {
                visit(right, f)
            }
            lir::Op::Loop { body, next } => {
                visit(body, f);
                visit(next, f);
            }
            lir::Op::Block { body } => visit(body, f),
            lir::Op::Try {
                body,
                catch,
                finally,
            } => {
                visit(body, f);
                if let Some(catch) = catch {
                    visit(&catch.body, f);
                }
                if let Some(finally) = finally {
                    visit(finally, f);
                }
            }
            _ => {}
        }
    }
}

impl Names {
    fn new(program: &lir::Program) -> Result<Names, String> {
        let mut taken_types: Vec<String> = Vec::new();
        let types = program
            .classes
            .iter()
            .enumerate()
            .map(|(index, class)| unique(type_name(&class.name), index, &mut taken_types))
            .collect();
        let mut methods = vec![None; program.functions.len()];
        let mut holds = Vec::new();
        for (index, _) in program.classes.iter().enumerate() {
            let index = index as u32;
            let mut taken = vec!["__new".to_owned(), "__dispatch".to_owned()];
            let deps = program.graph.classes[index as usize].deps.len();
            let mut hold = vec![Hold::Nothing; deps];
            for (id, function) in program.functions.iter().enumerate() {
                if function.class != Some(index) || function.entity.is_some() {
                    continue;
                }
                let name = function
                    .name
                    .rsplit_once('.')
                    .map_or(function.name.as_str(), |(_, method)| method);
                let mut ident = snake_case(name);
                let mut n = 2;
                while taken.contains(&ident) {
                    ident = format!("{}_{n}", snake_case(name).trim_start_matches("r#"));
                    n += 1;
                }
                taken.push(ident.clone());
                methods[id] = Some(ident);
                let mut conflict = None;
                let mut note = |dep: u32, how: Hold| {
                    let slot = &mut hold[dep as usize];
                    if *slot == Hold::Nothing {
                        *slot = how;
                    } else if *slot != how {
                        conflict = Some(dep);
                    }
                };
                let mut each = |op: &lir::Op| match op {
                    lir::Op::Call {
                        function: callee,
                        receiver: lir::Receiver::Dep { index: dep },
                        ..
                    } => {
                        if let Some(class) = program.functions[*callee as usize].class {
                            note(*dep, Hold::Static(class));
                        }
                    }
                    lir::Op::CallByName { dep, .. } => note(*dep, Hold::Dynamic),
                    _ => {}
                };
                visit(&function.code, &mut each);
                for closure in &function.closures {
                    visit(&closure.code, &mut each);
                }
                if let Some(dep) = conflict {
                    return Err(format!(
                        "`{}` calls dependency {dep} both statically and by name",
                        function.name
                    ));
                }
            }
            holds.push(hold);
        }
        Ok(Names {
            types,
            methods,
            holds,
        })
    }
}

/// `name`, or `name_<index>` if another item has it already.
fn unique(name: String, index: usize, taken: &mut Vec<String>) -> String {
    let name = if taken.contains(&name) {
        format!("{}_{index}", name.trim_start_matches("r#"))
    } else {
        name
    };
    taken.push(name.clone());
    name
}

fn instance_name(name: &str) -> String {
    let name = snake_case(name);
    name.strip_prefix("r#").map(str::to_owned).unwrap_or(name)
}

fn line(out: &mut String, text: &str) {
    writeln!(out, "{text}").expect("writing to a String cannot fail");
}

/// Prints one function's code.
struct Functions<'p> {
    program: &'p lir::Program,
    cx: Context<'p>,
}

impl Functions<'_> {
    fn function(&self, id: lir::FuncId) -> &lir::Function {
        &self.program.functions[id as usize]
    }

    /// The statements of function `id`, indented by `indent`. One that calls something can
    /// call itself, as deep as a request's value nests: it looks at the stack first.
    fn body(&self, id: lir::FuncId, indent: usize) -> Result<Vec<String>, String> {
        let pad = " ".repeat(indent);
        let calls = self.calls(id);
        // (`js::async_fn` finds the room for an async one.)
        let grows = calls && !self.function(id).is_async;
        let open =
            grows.then(|| "return nest_ultrafast_runtime::stack::room(|| -> Outcome {".to_owned());
        let check = calls.then(|| "nest_ultrafast_runtime::stack::check()?;".to_owned());
        let close = grows.then(|| "});".to_owned());
        let body = Printer::new(&self.cx, self.function(id))
            .body()
            .map_err(|error| format!("`{}`: {error}", self.function(id).name))?;
        Ok(open
            .into_iter()
            .chain(check)
            .chain(body)
            .chain(close)
            .map(|l| format!("{pad}{l}"))
            .collect())
    }

    /// Whether function `id` calls code of the application.
    fn calls(&self, id: lir::FuncId) -> bool {
        let function = self.function(id);
        let mut calls = false;
        let mut each = |op: &lir::Op| {
            calls |= matches!(
                op,
                lir::Op::Call { .. }
                    | lir::Op::CallFunction { .. }
                    | lir::Op::CallByName { .. }
                    | lir::Op::CallValue { .. }
                    | lir::Op::CallProvider { .. }
                    | lir::Op::New { .. }
            );
        };
        visit(&function.code, &mut each);
        for closure in &function.closures {
            visit(&closure.code, &mut each);
        }
        calls
    }

    /// A zero-parameter function as an expression of type `Result<Value, Thrown>`.
    fn thunk(&self, id: lir::FuncId) -> Result<String, String> {
        let function = self.function(id);
        if let Some(value) = Printer::new(&self.cx, function).single_value()? {
            return Ok(format!("(|| -> Result<Value, Thrown> {{ Ok({value}) }})()"));
        }
        Ok(format!(
            "(|| -> Result<Value, Thrown> {{ {} }})()",
            self.body(id, 0)?.join(" ")
        ))
    }

    /// The module arguments ([`lir::Op::LoadGlobal`]) function `id` reads.
    fn globals(&self, id: lir::FuncId) -> Vec<u32> {
        let function = self.function(id);
        let mut found = Vec::new();
        let mut each = |op: &lir::Op| {
            if let lir::Op::LoadGlobal { index } = op
                && !found.contains(index)
            {
                found.push(*index);
            }
        };
        visit(&function.code, &mut each);
        for closure in &function.closures {
            visit(&closure.code, &mut each);
        }
        found.sort_unstable();
        found
    }

    /// `let g0 = g0.clone(); `: copies of the module arguments a closure owns.
    fn copies(&self, id: lir::FuncId) -> String {
        self.globals(id)
            .iter()
            .map(|g| format!("let g{g} = g{g}.clone(); "))
            .collect()
    }

    fn doc(&self, id: lir::FuncId) -> String {
        let f = self.function(id);
        format!("{} ({}:{})", f.name, f.source.file, f.source.line)
    }
}

/// Generates `src/main.rs` from the lowered program.
pub fn generate(program: &lir::Program) -> Result<String, String> {
    let names = Names::new(program)?;
    let functions = Functions {
        program,
        cx: Context {
            program,
            methods: &names.methods,
        },
    };
    let mut out = String::new();
    let w = &mut out;

    line(
        w,
        "// @generated by nest-ultrafast from the NestJS sources named below. Do not edit.",
    );
    // Bodies keep the source's control flow, which can leave code unreachable, slots
    // unused or assigned without being read, and methods unused.
    line(
        w,
        "#![allow(unreachable_code, unused_labels, unused_variables, unused_mut, unused_assignments, unused_braces, non_snake_case, non_upper_case_globals, dead_code)]",
    );
    line(w, "");
    line(w, "use std::{process::ExitCode, sync::Arc};");
    line(w, "");
    line(w, "use nest_ultrafast_runtime::prelude::*;");
    if !program.scope.is_empty() {
        line(w, "");
        line(w, "/// The module-level values of the application.");
        line(w, "static SCOPE: scope::Scope = scope::Scope::new();");
    }
    helpers_code(w, program, &functions)?;

    for index in 0..program.classes.len() {
        class_code(w, program, &names, &functions, index as u32)?;
    }
    for index in 0..program.entities.len() {
        entity_code(w, program, &functions, index as u32)?;
    }
    // What the packages' factories use.
    for package in &program.packages {
        let items = support(&package.specifier)?.rust_items(&package.data)?;
        if !items.is_empty() {
            line(w, "");
            w.push_str(&items);
        }
    }

    line(w, "");
    line(
        w,
        "/// `bootstrap()`: `NestFactory.create()`, then `app.listen(...)`.",
    );
    line(w, "fn main() -> ExitCode {");
    // The installed Nest's releases, before anything of the application runs.
    line(
        w,
        &format!(
            "    nest_ultrafast_runtime::releases::set({});",
            releases_code(&program.bootstrap.releases)
        ),
    );
    if program.bootstrap.no_abort_on_error {
        line(
            w,
            "    nest_ultrafast_runtime::boot::abort_on_error(false);",
        );
    }
    if program.bootstrap.force_close_connections {
        line(w, "    nest_ultrafast_runtime::force_close_connections();");
    }
    // A failed start: Node's status 1 for an unhandled rejection, or what the
    // `.catch()` handler of `bootstrap()` sets.
    let status = program.bootstrap.start_failure.map_or_else(
        || "ExitCode::FAILURE".to_owned(),
        |f| format!("ExitCode::from({})", f.status),
    );
    // From `NestFactory.create()` on, the handler's `Logger` lines come first.
    let failure = if program.bootstrap.failure_handler.is_some() {
        format!("{{ nest_ultrafast_runtime::failed_start(); {status} }}")
    } else {
        status
    };
    // What the packages do while the application's modules load (env files), before
    // any of its code runs.
    for package in &program.packages {
        if let Some(start) = support(&package.specifier)?.rust_start(&package.data)? {
            line(
                w,
                &format!(
                    "    if let Err(message) = {start} {{ eprintln!(\"nest-ultrafast: {{message}}\"); return {failure}; }}"
                ),
            );
        }
    }
    // The module-level values, as the application's files load.
    for &id in &program.scope {
        line(w, &format!("    // {}", functions.doc(id)));
        line(
            w,
            &format!(
                "    match {} {{ Ok(value) => SCOPE.define(value), Err(thrown) => {{ eprintln!(\"nest-ultrafast: module-level code threw {{}}\", thrown.report()); return ExitCode::FAILURE; }} }}",
                functions.thunk(id)?
            ),
        );
    }
    graph_code(w, &program.graph);
    line(w, "    let classes = vec![");
    for (index, class) in program.classes.iter().enumerate() {
        let ty = &names.types[index];
        let mut factory = format!("Factory::new({ty}::__new)");
        if class.dispatch.is_some() {
            factory.push_str(&format!(".dispatch({ty}::__dispatch)"));
        }
        for hook in &class.hooks {
            let method = names.methods[hook.function as usize]
                .as_deref()
                .ok_or("a hook that is not a method")?;
            let mut args =
                vec!["Value::Undefined"; functions.function(hook.function).params as usize];
            let (setter, params) = match hook.hook {
                lir::Hook::OnModuleInit => ("on_module_init", "|i|"),
                lir::Hook::OnApplicationBootstrap => ("on_application_bootstrap", "|i|"),
                lir::Hook::OnModuleDestroy => ("on_module_destroy", "|i|"),
                lir::Hook::BeforeApplicationShutdown => {
                    ("before_application_shutdown", "|i, signal|")
                }
                lir::Hook::OnApplicationShutdown => ("on_application_shutdown", "|i, signal|"),
            };
            if params.contains("signal")
                && let Some(first) = args.first_mut()
            {
                *first = "signal";
            }
            factory.push_str(&format!(
                ".{setter}({params} di::cast::<{ty}>(i).{method}({}))",
                args.join(", ")
            ));
        }
        line(w, &format!("        {factory},"));
    }
    for class in &program.package_classes {
        let package = &program.packages[class.package as usize];
        let factory = match &class.factory {
            None => "Factory::new(di::token_only)".to_owned(),
            Some(factory) => {
                support(&package.specifier)?.rust_factory(&class.name, factory, &package.data)?
            }
        };
        line(
            w,
            &format!("        // `{}` of {}", class.name, package.specifier),
        );
        line(w, &format!("        {factory},"));
    }
    line(w, "    ];");
    for (index, dto) in program.dtos.iter().enumerate() {
        let properties: Vec<String> = dto
            .properties
            .iter()
            .map(|p| {
                format!(
                    "({:?}, vec![{}])",
                    p.name,
                    p.rules.iter().map(rule_code).collect::<Vec<_>>().join(", ")
                )
            })
            .collect();
        line(
            w,
            &format!(
                "    let dto_{index} = Arc::new(Dto {{ name: {:?}, printed: {:?}, define_fields: {}, properties: vec![{}] }});",
                dto.name,
                dto.printed,
                dto.define_fields,
                properties.join(", ")
            ),
        );
    }
    // The zod and valibot schemas of `schema` options (M21).
    for (index, schema) in program.schemas.iter().enumerate() {
        line(
            w,
            &format!(
                "    // `{}` ({}:{})",
                schema.name, schema.source.file, schema.source.line
            ),
        );
        line(
            w,
            &format!(
                "    let schema_{index} = Arc::new({});",
                schema_code(&schema.tree)
            ),
        );
    }
    // `new X()` enhancers: created when their decorator (or `bootstrap()`) runs.
    for (index, &class) in program.instances.iter().enumerate() {
        let ty = &names.types[class as usize];
        line(
            w,
            &format!(
                "    let new_{index}: Arc<{ty}> = match {ty}::__new(&[]) {{ Ok(instance) => di::cast::<{ty}>(&instance), Err(thrown) => {{ eprintln!(\"nest-ultrafast: new {}() threw {{}}\", thrown.report()); return ExitCode::FAILURE; }} }};",
                program.classes[class as usize].name
            ),
        );
    }
    providers_code(w, program, &functions)?;
    let bootstrap = &program.bootstrap;
    // `NestFactory.create()`: the logger options, then every instance. The lifecycle
    // hooks wait for `app.listen()`, after the statements before it.
    let setting = logger_setting(bootstrap.logger.as_ref());
    if let Some(entry) = bootstrap.entry {
        entry_main(w, program, &names, &functions, entry, &setting)?;
        return Ok(out);
    }
    line(
        w,
        &format!(
            "    let _ = nest_ultrafast_runtime::log::start({setting}, {});",
            bootstrap.buffer_logs
        ),
    );
    if let Some(handler) = bootstrap.failure_handler {
        line(w, &format!("    // {}", functions.doc(handler)));
        line(
            w,
            "    nest_ultrafast_runtime::on_failed_start(|| { if let Err(thrown) = (|| -> Result<Value, Thrown> {",
        );
        for body_line in functions.body(handler, 8)? {
            line(w, &body_line);
        }
        line(
            w,
            "    })() { eprintln!(\"nest-ultrafast: the .catch() handler of bootstrap() threw {}\", thrown.report()); } });",
        );
    }
    // Nest's `ExceptionsZone` around the instances: status 1 there, or (`abortOnError:
    // false`) the failed start.
    line(
        w,
        "    let container = match Container::create(&graph, code) {",
    );
    line(w, "        Ok(container) => container,");
    line(w, "        Err(error) => {");
    line(
        w,
        "            if let nest_ultrafast_runtime::boot::Zone::Ended = nest_ultrafast_runtime::boot::create_failed(&error.message) { return ExitCode::FAILURE; }",
    );
    line(
        w,
        "            eprintln!(\"nest-ultrafast: {}\", error.message);",
    );
    line(w, &format!("            return {failure};"));
    line(w, "        }");
    line(w, "    };");
    // What `app.get()` returns, then the statements before `app.listen()`, then
    // `init()`: the hooks, and the lines `bufferLogs` kept.
    for (index, provider) in bootstrap.providers.iter().enumerate() {
        let made = made_code(provider)
            .ok_or("an `app.get()` without a provider in the statement form of the bootstrap")?;
        line(w, &format!("    let p{index} = {made};"));
    }
    if let Some(before_listen) = bootstrap.before_listen {
        line(w, &format!("    // {}", functions.doc(before_listen)));
        line(
            w,
            "    let listen_args = match (|| -> Result<Value, Thrown> {",
        );
        line(
            w,
            "        let _realm = nest_ultrafast_runtime::realm::enter();",
        );
        for body_line in functions.body(before_listen, 8)? {
            line(w, &body_line);
        }
        line(w, "    })() {");
        line(w, "        Ok(value) => value,");
        // A method of the application threw in Nest's `ExceptionsZone`: its lines are
        // written, the process ends.
        line(
            w,
            "        Err(Thrown::Exit(status)) => return ExitCode::from(status),",
        );
        line(w, "        Err(thrown) => {");
        line(
            w,
            "            eprintln!(\"nest-ultrafast: bootstrap() threw {}\", thrown.report());",
        );
        line(w, &format!("            return {failure};"));
        line(w, "        }");
        line(w, "    };");
    }
    line(w, "    if let Err(message) = container.init() {");
    line(w, "        eprintln!(\"nest-ultrafast: {message}\");");
    line(w, &format!("        return {failure};"));
    line(w, "    }");

    // One controller instance per (module, class) that has routes.
    let mut controllers: Vec<(u32, u32)> = Vec::new();
    for route in &program.routes {
        if !controllers.contains(&(route.module, route.class)) {
            controllers.push((route.module, route.class));
        }
    }
    let controller_var = |module: u32, class: u32| {
        let base = instance_name(&names.types[class as usize]);
        if controllers.iter().filter(|(_, c)| *c == class).count() > 1 {
            format!(
                "{base}_in_{}",
                instance_name(&program.graph.modules[module as usize].name)
            )
        } else {
            base
        }
    };
    for &(module, class) in &controllers {
        line(
            w,
            &format!(
                "    let {} = container.controller::<{}>({module}, {class});",
                controller_var(module, class),
                names.types[class as usize]
            ),
        );
    }

    // Each distinct guard, interceptor and pipe once: the same enhancer is the same
    // instance of the container (or `new X()`), wherever it applies.
    let mut enhancers = Enhancers {
        names: &names,
        program,
        made: Vec::new(),
        lines: Vec::new(),
    };
    let mut routes = Vec::new();
    for route in &program.routes {
        routes.push(route_code(
            route,
            &mut enhancers,
            &controller_var(route.module, route.class),
            &names,
            &functions,
        )?);
    }
    for enhancer in &enhancers.lines {
        line(w, enhancer);
    }

    line(
        w,
        &format!("    App::new({})", port_code(&program.bootstrap.port)),
    );
    for route in &routes {
        line(w, &format!("        .route({route})"));
    }
    // What package modules mount in `onModuleInit`: after the routes, in hook order.
    for layers in &bootstrap.layers {
        let package = &program.packages[layers.package as usize];
        line(
            w,
            &format!("        // `onModuleInit` of {}", package.specifier),
        );
        line(
            w,
            &format!(
                "        .layers({})",
                support(&package.specifier)?.rust_layers(&layers.config)?
            ),
        );
    }
    if let Some(after_listen) = bootstrap.after_listen {
        let url = functions
            .function(after_listen)
            .params
            .checked_sub(1)
            .ok_or("`after_listen` without the URL parameter")?;
        line(w, &format!("        // {}", functions.doc(after_listen)));
        // It owns copies of what `app.get()` returned.
        let copies: String = (0..bootstrap.providers.len())
            .map(|p| format!("let p{p} = p{p}.clone(); "))
            .collect();
        line(
            w,
            &format!(
                "        .after_listen({{ {copies}move |url: &str| -> Result<Value, Thrown> {{"
            ),
        );
        line(w, &format!("            let mut s{url} = Value::str(url);"));
        for body_line in functions.body(after_listen, 12)? {
            line(w, &body_line);
        }
        line(w, "        }})");
    }
    if let Some(prefix) = &bootstrap.global_prefix {
        let mounts: Vec<String> = prefix.excluded.iter().map(|m| format!("{m:?}")).collect();
        line(
            w,
            &match &prefix.written {
                Some(written) => format!(
                    "        .global_prefix_written({written:?}, {:?}, &[{}])",
                    prefix.prefix,
                    mounts.join(", ")
                ),
                None => format!(
                    "        .global_prefix({:?}, &[{}])",
                    prefix.prefix,
                    mounts.join(", ")
                ),
            },
        );
    }
    if let Some(host) = &bootstrap.host {
        let host = match host {
            lir::Host::Fixed { value } => format!("Host::fixed({value:?})"),
            lir::Host::Env {
                name,
                default,
                empty_falls_back,
            } => format!("Host::env({name:?}, {default:?}, {empty_falls_back})"),
            lir::Host::Value => {
                "Host::value(nest_ultrafast_runtime::listen_arg(&listen_args, 1))".to_owned()
            }
        };
        line(w, &format!("        .host(nest_ultrafast_runtime::{host})"));
    }
    if let Some(options) = &bootstrap.cors {
        line(w, &format!("        .cors({})", cors_code(options)));
    }
    if let Some(failure) = bootstrap.start_failure {
        line(w, &format!("        .on_start_failure({})", failure.status));
    }
    if let Some(signals) = &bootstrap.shutdown_signals {
        line(
            w,
            &format!(
                "        .enable_shutdown_hooks(container, &[{}])",
                signals
                    .iter()
                    .map(|s| format!("{s:?}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        );
    }
    line(w, "        .run()");
    line(w, "}");
    Ok(out)
}

/// The runtime's `log::Setting` for the `logger` option of `NestFactory.create()`.
fn logger_setting(logger: Option<&lir::LoggerSetting>) -> String {
    match logger {
        None => "None".to_owned(),
        Some(lir::LoggerSetting::Levels { levels }) => format!(
            "Some(nest_ultrafast_runtime::log::Setting::Levels(vec![{}]))",
            levels
                .iter()
                .map(|l| body::log_level(*l))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Some(lir::LoggerSetting::Disabled) => {
            "Some(nest_ultrafast_runtime::log::Setting::Disabled)".to_owned()
        }
        // Lower refuses an object of the application as the `logger` option.
        Some(lir::LoggerSetting::Logger | lir::LoggerSetting::App) => {
            "Some(nest_ultrafast_runtime::log::Setting::Logger(None))".to_owned()
        }
    }
}

/// The rest of `main()` for a bootstrap read as application code
/// ([`lir::Bootstrap::entry`]): the runtime's `boot` plan (how `NestFactory.create()`
/// creates the container and `app.listen()` builds the routes), then the entry function.
fn entry_main(
    w: &mut String,
    program: &lir::Program,
    names: &Names,
    functions: &Functions<'_>,
    entry: lir::FuncId,
    setting: &str,
) -> Result<(), String> {
    let bootstrap = &program.bootstrap;
    if let Some(handler) = bootstrap.failure_handler {
        line(w, &format!("    // {}", functions.doc(handler)));
        line(
            w,
            "    nest_ultrafast_runtime::on_failed_start(|| { if let Err(thrown) = (|| -> Result<Value, Thrown> {",
        );
        for body_line in functions.body(handler, 8)? {
            line(w, &body_line);
        }
        line(
            w,
            "    })() { eprintln!(\"nest-ultrafast: the .catch() handler of bootstrap() threw {}\", thrown.report()); } });",
        );
    }
    if !bootstrap.route_lines.is_empty() {
        let lines: Vec<String> = bootstrap
            .route_lines
            .iter()
            .map(|l| format!("({:?}.to_owned(), {:?}.to_owned())", l.context, l.message))
            .collect();
        line(
            w,
            &format!(
                "    nest_ultrafast_runtime::log::set_route_lines(vec![{}]);",
                lines.join(", ")
            ),
        );
    }
    line(
        w,
        "    nest_ultrafast_runtime::boot::plan(nest_ultrafast_runtime::boot::Plan {",
    );
    line(w, "        create: Box::new(move || {");
    line(
        w,
        "            let container = Container::create(&graph, code)?;",
    );
    let provided: Vec<String> = bootstrap
        .providers
        .iter()
        .map(|p| match made_code(p) {
            Some(made) => format!("nest_ultrafast_runtime::boot::Provided::Instance({made})"),
            None => match p {
                lir::BootstrapProvider::Missing { name } => {
                    format!("nest_ultrafast_runtime::boot::Provided::Missing({name:?})")
                }
                _ => unreachable!("`made_code` covers every provider but a missing one"),
            },
        })
        .collect();
    line(
        w,
        &format!("            let providers = vec![{}];", provided.join(", ")),
    );
    line(w, "            Ok((container, providers))");
    line(w, "        }),");
    line(w, &gateway::plan_code(program, names, functions)?);
    line(
        w,
        "        routes: Box::new(move |container: &Container| -> Result<App, String> {",
    );
    let mut controllers: Vec<(u32, u32)> = Vec::new();
    for route in &program.routes {
        if !controllers.contains(&(route.module, route.class)) {
            controllers.push((route.module, route.class));
        }
    }
    let controller_var = |module: u32, class: u32| {
        let base = instance_name(&names.types[class as usize]);
        if controllers.iter().filter(|(_, c)| *c == class).count() > 1 {
            format!(
                "{base}_in_{}",
                instance_name(&program.graph.modules[module as usize].name)
            )
        } else {
            base
        }
    };
    for &(module, class) in &controllers {
        line(
            w,
            &format!(
                "    let {} = container.controller::<{}>({module}, {class});",
                controller_var(module, class),
                names.types[class as usize]
            ),
        );
    }
    let mut enhancers = Enhancers {
        names,
        program,
        made: Vec::new(),
        lines: Vec::new(),
    };
    let mut routes = Vec::new();
    for route in &program.routes {
        routes.push(route_code(
            route,
            &mut enhancers,
            &controller_var(route.module, route.class),
            names,
            functions,
        )?);
    }
    for enhancer in &enhancers.lines {
        line(w, enhancer);
    }
    line(w, "    Ok(App::new(nest_ultrafast_runtime::Port::fixed(0))");
    for route in &routes {
        line(w, &format!("        .route({route})"));
    }
    for layers in &bootstrap.layers {
        let package = &program.packages[layers.package as usize];
        line(
            w,
            &format!("        // `onModuleInit` of {}", package.specifier),
        );
        line(
            w,
            &format!(
                "        .layers({})",
                support(&package.specifier)?.rust_layers(&layers.config)?
            ),
        );
    }
    if let Some(prefix) = &bootstrap.global_prefix {
        let mounts: Vec<String> = prefix.excluded.iter().map(|m| format!("{m:?}")).collect();
        line(
            w,
            &match &prefix.written {
                Some(written) => format!(
                    "        .global_prefix_written({written:?}, {:?}, &[{}])",
                    prefix.prefix,
                    mounts.join(", ")
                ),
                None => format!(
                    "        .global_prefix({:?}, &[{}])",
                    prefix.prefix,
                    mounts.join(", ")
                ),
            },
        );
    }
    line(w, "    )");
    line(w, "        }),");
    line(w, &format!("        logger: {setting},"));
    line(
        w,
        &format!("        buffer_logs: {},", bootstrap.buffer_logs),
    );
    let sites: Vec<String> = bootstrap
        .sites
        .iter()
        .map(|site| format!("({:?}, {:?})", site.call, site.at))
        .collect();
    line(w, &format!("        sites: vec![{}],", sites.join(", ")));
    let signals = match &bootstrap.shutdown_signals {
        None => "None".to_owned(),
        Some(signals) => format!(
            "Some(vec![{}])",
            signals
                .iter()
                .map(|s| format!("{s:?}"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    line(w, &format!("        shutdown_signals: {signals},"));
    line(
        w,
        &format!(
            "        start_failure: {:?},",
            bootstrap.start_failure.map(|f| f.status)
        ),
    );
    line(w, &format!("        raw_body: {},", bootstrap.raw_body));
    line(
        w,
        &format!("        body_parser: {},", !bootstrap.no_body_parser),
    );
    let statics: Vec<String> = bootstrap
        .static_assets
        .iter()
        .map(crate::packages::serve_static::static_options_code)
        .collect();
    line(
        w,
        &format!("        static_assets: vec![{}],", statics.join(", ")),
    );
    line(
        w,
        &format!("        serve_files: {},", bootstrap.serve_files),
    );
    line(
        w,
        &format!(
            "        swagger: {},",
            swagger_plan_code(bootstrap.swagger.as_ref())
        ),
    );
    line(w, &format!("        context: {},", bootstrap.context));
    let fastify = match bootstrap.fastify {
        None => "None".to_owned(),
        Some(options) => format!(
            "Some(nest_ultrafast_runtime::fastify::Options {{ strict_media_type: {} }})",
            options.strict_media_type
        ),
    };
    line(w, &format!("        fastify: {fastify},"));
    line(w, "    });");
    line(w, &format!("    // {}", functions.doc(entry)));
    line(w, "    let outcome = {");
    line(
        w,
        "        let _realm = nest_ultrafast_runtime::realm::enter();",
    );
    line(
        w,
        &format!(
            "        nest_ultrafast_runtime::boot::settle({}())",
            body::function_name(entry)
        ),
    );
    line(w, "    };");
    line(w, "    nest_ultrafast_runtime::boot::finish(outcome)");
    line(w, "}");
    Ok(())
}

/// The runtime's `releases::Releases` of the installed Nest ([`lir::Releases`]).
fn releases_code(r: &lir::Releases) -> String {
    format!(
        "nest_ultrafast_runtime::releases::Releases {{ prefix_not_found: {}, excluded_not_found: {}, builtin_error_code: {}, uuid_v3_variant: {}, uuid_all: {}, console_logger_1211: {}, logger_args: {}, strip_falsy_constructor: {}, express_53: {}, property_hierarchy: {}, flush_on_init_failure: {}, listen_flush: {}, filter_error_code: {}, json_content_type: {}, object_body_warning: {}, sse_message_copy: {}, sse_error_event: {}, schema_path_keys: {}, schema_messages_cut: {}, schema_items_in_turn: {}, render_copies: {}, to_html_checked: {}, view_settings_checked: {}, closes_on_shutdown: {}, }}",
        r.prefix_not_found,
        r.excluded_not_found,
        r.builtin_error_code,
        r.uuid_v3_variant,
        r.uuid_all,
        r.console_logger_1211,
        r.logger_args,
        r.strip_falsy_constructor,
        r.express_53,
        r.property_hierarchy,
        r.flush_on_init_failure,
        r.listen_flush,
        r.filter_error_code,
        r.json_content_type,
        r.object_body_warning,
        r.sse_message_copy,
        r.sse_error_event,
        r.schema_path_keys,
        r.schema_messages_cut,
        r.schema_items_in_turn,
        r.render_copies,
        r.to_html_checked,
        r.view_settings_checked,
        r.closes_on_shutdown,
    )
}

/// `cors::Cors` with the options of `app.enableCors()`.
fn cors_code(options: &lir::Cors) -> String {
    let origin = match &options.origin {
        None => "None".to_owned(),
        Some(lir::CorsOrigin::Any) => "Some(cors::Origin::Any)".to_owned(),
        Some(lir::CorsOrigin::Fixed { value }) => {
            format!("Some(cors::Origin::Fixed({value:?}.to_owned()))")
        }
        Some(lir::CorsOrigin::Allowed { values: None }) => {
            "Some(cors::Origin::Allowed(None))".to_owned()
        }
        Some(lir::CorsOrigin::Allowed {
            values: Some(values),
        }) => format!(
            "Some(cors::Origin::Allowed(Some(vec![{}])))",
            values
                .iter()
                .map(|v| format!("{v:?}.to_owned()"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    format!(
        "nest_ultrafast_runtime::cors::Cors::new({}).methods({:?}).allowed_headers({:?}).exposed_headers({:?}).credentials({}).max_age({:?}).preflight_continue({}).options_success_status({})",
        origin.replace("cors::", "nest_ultrafast_runtime::cors::"),
        options.methods,
        options.allowed_headers,
        options.exposed_headers,
        options.credentials,
        options.max_age,
        options.preflight_continue,
        options.options_success_status
    )
}

/// The native support of a package of the program.
fn support(specifier: &str) -> Result<&'static dyn packages::Package, String> {
    packages::lookup(specifier).ok_or_else(|| format!("{specifier} is not supported"))
}

/// The struct, the factory, the dispatch and the methods of class `index`.
fn class_code(
    w: &mut String,
    program: &lir::Program,
    names: &Names,
    functions: &Functions<'_>,
    index: u32,
) -> Result<(), String> {
    let class = &program.classes[index as usize];
    let ty = &names.types[index as usize];
    let graph = &program.graph;
    let deps = &graph.classes[index as usize].deps;
    line(w, "");
    line(
        w,
        &format!(
            "/// `{}` ({}:{})",
            class.name, class.source.file, class.source.line
        ),
    );
    line(w, &format!("struct {ty} {{"));
    for (d, hold) in names.holds[index as usize].iter().enumerate() {
        let member = match hold {
            Hold::Nothing => continue,
            Hold::Static(target) => format!("d{d}: Arc<{}>", names.types[*target as usize]),
            Hold::Dynamic => format!("d{d}: Injected"),
        };
        line(
            w,
            &format!("    /// dependency {d}: `{}`", dep_label(graph, &deps[d])),
        );
        line(w, &format!("    {member},"));
    }
    for f in &class.fields {
        line(w, &format!("    /// `this.{}`", f.name));
        line(w, &format!("    {}: Field,", field(&f.name)));
    }
    line(w, "}");
    line(w, "");
    line(w, &format!("impl {ty} {{"));
    line(
        w,
        "    /// `new` with the container's dependencies, then the field initializers.",
    );
    line(
        w,
        "    fn __new(deps: &[Injected]) -> Result<Instance, Thrown> {",
    );
    let constructor = match class.constructor {
        Some(id) => Some(
            names.methods[id as usize]
                .as_deref()
                .ok_or("a constructor that is not a method")?,
        ),
        None => None,
    };
    if constructor.is_some() {
        line(w, &format!("        let this = Arc::new({ty} {{"));
    } else {
        line(w, &format!("        Ok(Arc::new({ty} {{"));
    }
    for (d, hold) in names.holds[index as usize].iter().enumerate() {
        match hold {
            Hold::Nothing => {}
            Hold::Static(_) => line(w, &format!("            d{d}: di::dep(deps, {d}),")),
            Hold::Dynamic => line(w, &format!("            d{d}: deps[{d}].clone(),")),
        }
    }
    for f in &class.fields {
        let value = match f.init {
            lir::FieldInit::Undefined => "Value::Undefined".to_owned(),
            lir::FieldInit::Dep { index } => format!("di::value(deps, {index})"),
            lir::FieldInit::Value { function } => {
                match Printer::new(&functions.cx, functions.function(function)).single_value()? {
                    Some(value) => value,
                    None => format!("{}?", functions.thunk(function)?),
                }
            }
        };
        line(
            w,
            &format!("            {}: Field::new({value}),", field(&f.name)),
        );
    }
    match constructor {
        // The constructor's body, once the instance has its fields.
        Some(ident) => {
            line(w, "        });");
            line(w, &format!("        this.{ident}()?;"));
            line(w, "        Ok(this)");
        }
        None => line(w, "        }))"),
    }
    line(w, "    }");

    if let Some(dispatch) = &class.dispatch {
        line(w, "");
        line(
            w,
            "    /// A method by name: `None` when the class has none of that name.",
        );
        line(
            w,
            "    fn __dispatch(instance: &Instance, method: &str, args: Vec<Value>) -> Option<Outcome> {",
        );
        line(
            w,
            &format!("        let this = di::cast::<{ty}>(instance);"),
        );
        line(w, "        match method {");
        for method in dispatch {
            let ident = names.methods[method.function as usize]
                .as_deref()
                .ok_or("a dispatched function that is not a method")?;
            let args: Vec<String> = (0..functions.function(method.function).params)
                .map(|i| format!("di::arg(&args, {i})"))
                .collect();
            line(
                w,
                &format!(
                    "            {:?} => Some(this.{ident}({})),",
                    method.name,
                    args.join(", ")
                ),
            );
        }
        line(w, "            _ => None,");
        line(w, "        }");
        line(w, "    }");
    }
    for (id, function) in program.functions.iter().enumerate() {
        if function.class != Some(index) || function.entity.is_some() {
            continue;
        }
        let id = id as u32;
        let ident = names.methods[id as usize]
            .as_deref()
            .ok_or("a method without a name")?;
        line(w, "");
        line(
            w,
            &format!(
                "    /// `{}()` ({}:{})",
                function.name, function.source.file, function.source.line
            ),
        );
        let params = Printer::new(&functions.cx, function).params();
        let params = if params.is_empty() {
            String::new()
        } else {
            format!(", {params}")
        };
        line(
            w,
            &format!("    fn {ident}(self: &Arc<Self>{params}) -> Outcome {{"),
        );
        // An async method returns a promise at once: its body is an `async` block that
        // the runtime's microtask queue resumes after each `await` (`js::async_fn`), so
        // it owns its parameters and a reference-counted `this`.
        if function.is_async {
            line(w, "        let this = Arc::clone(self);");
            line(w, "        Ok(js::async_fn(async move {");
            line(w, "            let this = &this;");
            for body_line in functions.body(id, 12)? {
                line(w, &body_line);
            }
            line(w, "        }))");
        } else {
            line(w, "        let this = self;");
            for body_line in functions.body(id, 8)? {
                line(w, &body_line);
            }
        }
        line(w, "    }");
    }
    line(w, "}");
    Ok(())
}

/// `standard_schema::Schema` of a schema tree (M21).
fn schema_code(tree: &lir::SchemaTree) -> String {
    fn text(s: &str) -> String {
        format!("js::JsString::from({s:?})")
    }
    fn number(n: f64) -> String {
        if n.is_finite() {
            format!("{n:?}_f64")
        } else if n.is_nan() {
            "f64::NAN".to_owned()
        } else if n > 0.0 {
            "f64::INFINITY".to_owned()
        } else {
            "f64::NEG_INFINITY".to_owned()
        }
    }
    fn checks(list: &[lir::ZodCheck]) -> String {
        let items: Vec<String> = list
            .iter()
            .map(|c| match c {
                lir::ZodCheck::Int => "zod::Check::Int".to_owned(),
                lir::ZodCheck::Gte { value } => format!("zod::Check::Gte({})", number(*value)),
                lir::ZodCheck::Lte { value } => format!("zod::Check::Lte({})", number(*value)),
                lir::ZodCheck::MinLength { value } => {
                    format!("zod::Check::MinLength({})", number(*value))
                }
                lir::ZodCheck::MaxLength { value } => {
                    format!("zod::Check::MaxLength({})", number(*value))
                }
            })
            .collect();
        format!("vec![{}]", items.join(", "))
    }
    fn zod(schema: &lir::ZodSchema) -> String {
        match schema {
            lir::ZodSchema::String { checks: c } => format!("zod::Schema::String({})", checks(c)),
            lir::ZodSchema::Number { checks: c } => format!("zod::Schema::Number({})", checks(c)),
            lir::ZodSchema::Boolean => "zod::Schema::Boolean".to_owned(),
            lir::ZodSchema::Object { shape } => format!(
                "zod::Schema::Object(vec![{}])",
                shape
                    .iter()
                    .map(|e| format!("({}, {})", text(&e.key), zod(&e.schema)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            lir::ZodSchema::Array { element, checks: c } => {
                format!(
                    "zod::Schema::Array(Box::new({}), {})",
                    zod(element),
                    checks(c)
                )
            }
            lir::ZodSchema::Enum { values } => format!(
                "zod::Schema::Enum(vec![{}])",
                values
                    .iter()
                    .map(|v| text(v))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            lir::ZodSchema::Literal { value } => format!(
                "zod::Schema::Literal({})",
                match value {
                    lir::ZodLiteral::String { value } =>
                        format!("zod::Literal::String({})", text(value)),
                    lir::ZodLiteral::Number { value } =>
                        format!("zod::Literal::Number({})", number(*value)),
                    lir::ZodLiteral::Bool { value } => format!("zod::Literal::Bool({value})"),
                    lir::ZodLiteral::Null => "zod::Literal::Null".to_owned(),
                }
            ),
            lir::ZodSchema::Optional { inner } => {
                format!("zod::Schema::Optional(Box::new({}))", zod(inner))
            }
            lir::ZodSchema::Nullable { inner } => {
                format!("zod::Schema::Nullable(Box::new({}))", zod(inner))
            }
        }
    }
    fn valibot(schema: &lir::ValibotSchema) -> String {
        match schema {
            lir::ValibotSchema::String => "valibot::Schema::String".to_owned(),
            lir::ValibotSchema::Number => "valibot::Schema::Number".to_owned(),
            lir::ValibotSchema::Object { entries } => format!(
                "valibot::Schema::Object(vec![{}])",
                entries
                    .iter()
                    .map(|e| format!("({}, {})", text(&e.key), valibot(&e.schema)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            lir::ValibotSchema::Pipe { schema, actions } => format!(
                "valibot::Schema::Pipe(Box::new({}), vec![{}])",
                valibot(schema),
                actions
                    .iter()
                    .map(|a| {
                        let lir::ValibotAction::Transform { function } = a;
                        format!(
                            "valibot::Action::Transform(js::Function::new(|args: Vec<Value>| {}(di::arg(&args, 0))))",
                            body::function_name(*function)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }
    match tree {
        lir::SchemaTree::Zod { root } => format!(
            "standard_schema::Schema::Zod({{ use nest_ultrafast_runtime::packages::zod; {} }})",
            zod(root)
        ),
        lir::SchemaTree::Valibot { root } => format!(
            "standard_schema::Schema::Valibot({{ use nest_ultrafast_runtime::packages::valibot; {} }})",
            valibot(root)
        ),
    }
}

/// The transform functions of the valibot schemas (M21): called from the runtime.
fn schema_functions(program: &lir::Program) -> Vec<lir::FuncId> {
    fn walk(schema: &lir::ValibotSchema, out: &mut Vec<lir::FuncId>) {
        match schema {
            lir::ValibotSchema::String | lir::ValibotSchema::Number => {}
            lir::ValibotSchema::Object { entries } => {
                for e in entries {
                    walk(&e.schema, out);
                }
            }
            lir::ValibotSchema::Pipe { schema, actions } => {
                walk(schema, out);
                for a in actions {
                    let lir::ValibotAction::Transform { function } = a;
                    out.push(*function);
                }
            }
        }
    }
    let mut out = Vec::new();
    for schema in &program.schemas {
        if let lir::SchemaTree::Valibot { root } = &schema.tree {
            walk(root, &mut out);
        }
    }
    out
}

/// The `exceptionFactory` functions of the pipes.
fn exception_factories(program: &lir::Program) -> impl Iterator<Item = lir::FuncId> {
    let routes = program.routes.iter().map(|route| &route.params);
    let handlers = program
        .gateways
        .iter()
        .flat_map(|gateway| &gateway.handlers);
    routes
        .chain(handlers.map(|handler| &handler.params))
        .flatten()
        .flat_map(|param| &param.pipes)
        .filter_map(|pipe| match pipe {
            lir::Enhancer::ValidationPipe {
                exception_factory, ..
            } => *exception_factory,
            _ => None,
        })
}

/// The functions without `this` that code calls ([`lir::Op::CallFunction`]): the
/// application's top-level functions, as `function_<id>`.
fn helpers_code(
    w: &mut String,
    program: &lir::Program,
    functions: &Functions<'_>,
) -> Result<(), String> {
    let mut called = std::collections::BTreeSet::new();
    // The entry file's code, which `main()` calls ([`lir::Bootstrap::entry`]).
    called.extend(program.bootstrap.entry);
    called.extend(schema_functions(program));
    called.extend(exception_factories(program));
    for function in &program.functions {
        let mut each = |op: &lir::Op| {
            if let lir::Op::CallFunction { function, .. } = op {
                called.insert(*function);
            }
        };
        visit(&function.code, &mut each);
        for closure in &function.closures {
            visit(&closure.code, &mut each);
        }
    }
    for id in called {
        let function = functions.function(id);
        line(w, "");
        line(
            w,
            &format!(
                "/// `{}()` ({}:{})",
                function.name, function.source.file, function.source.line
            ),
        );
        let params = Printer::new(&functions.cx, function).params();
        line(
            w,
            &format!("fn {}({params}) -> Outcome {{", body::function_name(id)),
        );
        if function.is_async {
            line(w, "    Ok(js::async_fn(async move {");
            for body_line in functions.body(id, 8)? {
                line(w, &body_line);
            }
            line(w, "    }))");
        } else {
            for body_line in functions.body(id, 4)? {
                line(w, &body_line);
            }
        }
        line(w, "}");
    }
    Ok(())
}

/// What a dependency's token is, for a comment.
fn dep_label(graph: &lir::Graph, dep: &lir::Dep) -> String {
    let token = match &dep.token {
        lir::Token::Class { index } => graph.classes[*index as usize].name.clone(),
        lir::Token::Name { value } => format!("{value:?}"),
        lir::Token::Symbol { index } => format!("Symbol({})", graph.symbols[*index as usize]),
        lir::Token::Undefined => "undefined".to_owned(),
        lir::Token::Global { name } | lir::Token::Builtin { name } => name.clone(),
    };
    match &dep.key {
        Some(key) => format!("this.{key}: {token}"),
        None => token,
    }
}

/// An entity class: its `js::Class` (getters and the class-transformer metadata that
/// applies to `instanceToPlain`), a function that creates an instance (`new X(...)`),
/// one per getter and one per `@Transform()`.
fn entity_code(
    w: &mut String,
    program: &lir::Program,
    functions: &Functions<'_>,
    index: u32,
) -> Result<(), String> {
    let entity = &program.entities[index as usize];
    let class = format!("entity_class_{index}");
    let getter = |i: usize| format!("entity_{index}_get_{i}");
    let transform = |f: lir::FuncId| format!("entity_{index}_transform_{f}");
    line(w, "");
    line(
        w,
        &format!(
            "/// `class {}` ({}:{}), created with `new`.",
            entity.name, entity.source.file, entity.source.line
        ),
    );
    let getters: Vec<String> = entity
        .getters
        .iter()
        .enumerate()
        .map(|(i, g)| format!("({:?}, &{} as js::Getter)", g.name, getter(i)))
        .collect();
    let list = |names: &[String]| {
        names
            .iter()
            .map(|n| format!("{n:?}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let transforms: Vec<String> = entity
        .transforms
        .iter()
        .map(|t| {
            let functions: Vec<String> = t
                .functions
                .iter()
                .map(|&f| format!("&{} as js::Transform", transform(f)))
                .collect();
            format!("({:?}, &[{}])", t.property, functions.join(", "))
        })
        .collect();
    line(
        w,
        &format!(
            "static {class}: js::Class = js::Class {{ name: {:?}, getters: &[{}], exposed: &[{}], excluded: &[{}], transforms: &[{}] }};",
            entity.name,
            getters.join(", "),
            list(&entity.exposed),
            list(&entity.excluded),
            transforms.join(", ")
        ),
    );
    line(w, "");
    line(
        w,
        &format!(
            "fn {}(args: Vec<Value>) -> Result<Value, Thrown> {{",
            entity_constructor(index)
        ),
    );
    line(
        w,
        &format!("    let this = Value::from_object(Object::instance_of_class(&{class}));"),
    );
    // The field initializers and the constructor's body; what it returns is dropped.
    line(w, "    (|| -> Result<Value, Thrown> {");
    for slot in 0..functions.function(entity.constructor).params {
        line(
            w,
            &format!("        let mut s{slot} = di::arg(&args, {slot});"),
        );
    }
    for body_line in functions.body(entity.constructor, 8)? {
        line(w, &body_line);
    }
    line(w, "    })()?;");
    line(w, "    Ok(this)");
    line(w, "}");
    for (i, g) in entity.getters.iter().enumerate() {
        line(w, &format!("/// `get {}()` of `{}`", g.name, entity.name));
        line(
            w,
            &format!("fn {}(this: &Value) -> Result<Value, Thrown> {{", getter(i)),
        );
        line(w, "    let this = this.clone();");
        for body_line in functions.body(g.function, 4)? {
            line(w, &body_line);
        }
        line(w, "}");
    }
    for t in &entity.transforms {
        for &f in &t.functions {
            line(
                w,
                &format!("/// `@Transform(...)` of `{}.{}`", entity.name, t.property),
            );
            // `value`, `key` and `obj`; `obj` is also `this`.
            line(
                w,
                &format!(
                    "fn {}(mut s0: Value, mut s1: Value, mut s2: Value) -> Result<Value, Thrown> {{",
                    transform(f)
                ),
            );
            line(w, "    let this = s2.clone();");
            for body_line in functions.body(f, 4)? {
                line(w, &body_line);
            }
            line(w, "}");
        }
    }
    Ok(())
}

/// The module arguments, the `useValue` values and `useFactory` functions, then
/// `let code = Code { ... };`.
fn providers_code(
    w: &mut String,
    program: &lir::Program,
    functions: &Functions<'_>,
) -> Result<(), String> {
    for (index, &id) in program.globals.iter().enumerate() {
        line(w, &format!("    // {}", functions.doc(id)));
        line(
            w,
            &format!(
                "    let g{index}: Value = {}.expect(\"the argument of a dynamic module\");",
                functions.thunk(id)?
            ),
        );
    }
    line(w, "    let values: Vec<di::ValueFn> = vec![");
    for &id in &program.values {
        line(w, &format!("        // {}", functions.doc(id)));
        let body = functions.body(id, 0)?.join(" ");
        let copies = functions.copies(id);
        let closure = format!("move || -> Result<Value, Thrown> {{ {body} }}");
        if copies.is_empty() {
            line(w, &format!("        Box::new({closure}),"));
        } else {
            line(w, &format!("        Box::new({{ {copies}{closure} }}),"));
        }
    }
    line(w, "    ];");
    line(w, "    let factories: Vec<di::FactoryFn> = vec![");
    for &id in &program.factories {
        let function = functions.function(id);
        line(w, &format!("        // {}", functions.doc(id)));
        let copies = functions.copies(id);
        let params: String = (0..function.params)
            .map(|i| format!("let mut s{i} = di::arg(&args, {i}); "))
            .collect();
        let open = if copies.is_empty() { "" } else { "{ " };
        line(
            w,
            &format!(
                "        Box::new({open}{copies}move |args: Vec<Value>| -> Result<Value, Thrown> {{ {copies}{params}"
            ),
        );
        if function.is_async {
            line(w, "            Ok(js::async_fn(async move {");
            for body_line in functions.body(id, 16)? {
                line(w, &body_line);
            }
            line(w, "            }))");
        } else {
            for body_line in functions.body(id, 12)? {
                line(w, &body_line);
            }
        }
        let close = if copies.is_empty() { "" } else { " }" };
        line(w, &format!("        }}{close}),"));
    }
    line(w, "    ];");
    line(w, "    let code = Code { classes, values, factories };");
    Ok(())
}

/// Which list an enhancer is in.
fn kind_type(kind: packages::Kind) -> &'static str {
    match kind {
        packages::Kind::Guard => "Guard",
        packages::Kind::Interceptor => "Interceptor",
        packages::Kind::Pipe => "Pipe",
    }
}

/// The guards, interceptors and pipes of the routes, each made once (`let e<n>`).
struct Enhancers<'a> {
    names: &'a Names,
    program: &'a lir::Program,
    made: Vec<(packages::Kind, &'a lir::Enhancer)>,
    lines: Vec<String>,
}

impl<'a> Enhancers<'a> {
    /// The variable of `enhancer` as a `kind`, made the first time.
    fn var(&mut self, kind: packages::Kind, enhancer: &'a lir::Enhancer) -> Result<String, String> {
        if let Some(index) = self
            .made
            .iter()
            .position(|(k, e)| *k == kind && *e == enhancer)
        {
            return Ok(format!("e{index}"));
        }
        let code = self.code(kind, enhancer)?;
        let index = self.made.len();
        self.made.push((kind, enhancer));
        self.lines.push(format!(
            "    let e{index}: pipeline::{} = {code};",
            kind_type(kind)
        ));
        Ok(format!("e{index}"))
    }

    fn list(
        &mut self,
        kind: packages::Kind,
        enhancers: &'a [lir::Enhancer],
    ) -> Result<String, String> {
        let mut vars = Vec::new();
        for enhancer in enhancers {
            vars.push(format!("{}.clone()", self.var(kind, enhancer)?));
        }
        Ok(format!("vec![{}]", vars.join(", ")))
    }

    fn code(&self, kind: packages::Kind, enhancer: &lir::Enhancer) -> Result<String, String> {
        let (instance, call) = match enhancer {
            lir::Enhancer::ParsePipe { pipe, options } => {
                let given = format!(
                    "pipes::Options::new({}, {:?}, {})",
                    options.status, options.error, options.optional
                );
                let call = match pipe {
                    lir::ParsePipe::Int => format!("pipes::parse_int(v, {given})"),
                    lir::ParsePipe::Float => format!("pipes::parse_float(v, {given})"),
                    lir::ParsePipe::Bool => format!("pipes::parse_bool(v, {given})"),
                    lir::ParsePipe::Uuid => format!(
                        "pipes::parse_uuid(v, {:?}, {given})",
                        options.version.as_deref()
                    ),
                };
                return Ok(format!("pipeline::parse_pipe(|v| {call})"));
            }
            lir::Enhancer::ParseFilePipe { options } => {
                let validators: Vec<String> = options
                    .validators
                    .iter()
                    .map(|v| match v {
                        lir::FileValidator::MaxSize {
                            max_size,
                            message,
                            error_message,
                        } => format!(
                            "packages::multer::parse_file::FileValidator::MaxSize {{ max_size: {max_size:?}, message: {message:?}, error_message: {error_message:?} }}"
                        ),
                        lir::FileValidator::FileType {
                            file_type,
                            regexp,
                            error_message,
                            skip_magic_numbers_validation,
                            fallback_to_mimetype,
                            override_mime_type,
                        } => format!(
                            "packages::multer::parse_file::FileValidator::FileType {{ file_type: {file_type:?}, regexp: {regexp}, error_message: {error_message:?}, skip_magic_numbers_validation: {skip_magic_numbers_validation}, fallback_to_mimetype: {fallback_to_mimetype}, override_mime_type: {override_mime_type} }}"
                        ),
                    })
                    .collect();
                return Ok(format!(
                    "packages::multer::parse_file::pipe(packages::multer::parse_file::ParseFile {{ status: {}, error: {:?}, file_is_required: {}, validators: vec![{}], from_12_7_0: {} }})",
                    options.status,
                    options.error,
                    options.file_is_required,
                    validators.join(", "),
                    options.from_12_7_0
                ));
            }
            lir::Enhancer::ValidationPipe {
                options,
                exception_factory,
            } => {
                let options = validation_options(options);
                return Ok(match *exception_factory {
                    None => format!("validation::validation_pipe({options})"),
                    Some(id) => {
                        let errors = match self.program.functions[id as usize].params {
                            0 => "",
                            _ => "errors",
                        };
                        format!(
                            "validation::validation_pipe_with({options}, Arc::new(|errors| {}({errors})))",
                            body::function_name(id)
                        )
                    }
                });
            }
            lir::Enhancer::ClassSerializer => {
                return Ok("serializer::class_serializer_interceptor()".to_owned());
            }
            lir::Enhancer::StandardSchemaPipe { options } => {
                let max = match options.max_error_messages_length {
                    Some(n) => format!("{n:?}_f64"),
                    None => "f64::INFINITY".to_owned(),
                };
                return Ok(format!(
                    "standard_schema::validation_pipe(standard_schema::PipeOptions {{ transform: {}, validate_custom_decorators: {}, status: {}, error: {:?}, max_error_messages_length: {max} }})",
                    options.transform,
                    options.validate_custom_decorators,
                    options.status,
                    options.error
                ));
            }
            lir::Enhancer::StandardSchemaSerializer {
                default,
                handler,
                class,
            } => {
                let schema = |index: &Option<u32>| match index {
                    Some(i) => format!("Some(Arc::clone(&schema_{i}))"),
                    None => "None".to_owned(),
                };
                return Ok(format!(
                    "standard_schema::serializer_interceptor(standard_schema::SerializerOptions {{ default: {}, handler: {}, class: {} }})",
                    schema(default),
                    schema(handler),
                    schema(class)
                ));
            }
            lir::Enhancer::Package {
                package,
                name,
                module,
                class,
                role: r,
            } => {
                let specifier = &self.program.packages[*package as usize].specifier;
                return support(specifier)?.rust_enhancer(name, kind, &|ty| {
                    format!(
                        "container.instance::<{ty}>({module}, {class}, {})",
                        role_code(*r)
                    )
                });
            }
            lir::Enhancer::Class { .. } | lir::Enhancer::Instance { .. } => {
                self.method_call(enhancer)?
            }
        };
        let (wrapper, params) = match kind {
            packages::Kind::Guard => ("guard", "ctx"),
            packages::Kind::Interceptor => ("interceptor", "ctx, next"),
            packages::Kind::Pipe => ("pipe", "v, m"),
        };
        Ok(format!(
            "pipeline::{wrapper}({{ let e = {instance}; move |{params}| {call} }})"
        ))
    }

    /// An enhancer of the application: its instance, and the call of its method on `e`.
    fn method_call(&self, enhancer: &lir::Enhancer) -> Result<(String, String), String> {
        let (instance, method, args) = match enhancer {
            lir::Enhancer::Class {
                module,
                class,
                role: r,
                method,
                args,
            } => (
                format!(
                    "container.instance::<{}>({module}, {class}, {})",
                    self.names.types[*class as usize],
                    role_code(*r)
                ),
                *method,
                args,
            ),
            lir::Enhancer::Instance {
                instance,
                method,
                args,
            } => (format!("Arc::clone(&new_{instance})"), *method, args),
            _ => return Err("an enhancer that is no class of the application".to_owned()),
        };
        let ident = self.names.methods[method as usize]
            .as_deref()
            .ok_or("an enhancer's method that is not a method")?;
        let args: Vec<&str> = args
            .iter()
            .map(|arg| match arg {
                lir::EnhancerArg::Context => "Arc::clone(ctx)",
                lir::EnhancerArg::Next => "next.clone()",
                lir::EnhancerArg::Value => "v",
                lir::EnhancerArg::Metadata => "m.to_js()",
                lir::EnhancerArg::Undefined => "Value::Undefined",
            })
            .collect();
        Ok((instance, format!("e.{ident}({})", args.join(", "))))
    }
}

fn role_code(role: lir::Role) -> &'static str {
    match role {
        lir::Role::Injectable => "di::Role::Injectable",
        lir::Role::Enhancer => "di::Role::Enhancer",
    }
}

fn validation_options(options: &lir::ValidationOptions) -> String {
    let flag = |o: Option<bool>| match o {
        None => "None".to_owned(),
        Some(b) => format!("Some({b})"),
    };
    format!(
        "validation::Options {{ transform: {}, disable_error_messages: {}, whitelist: {}, forbid_non_whitelisted: {}, forbid_unknown_values: {}, skip_missing_properties: {}, stop_at_first_error: {}, validate_custom_decorators: {} }}",
        options.transform,
        options.disable_error_messages,
        flag(options.whitelist),
        flag(options.forbid_non_whitelisted),
        flag(options.forbid_unknown_values),
        flag(options.skip_missing_properties),
        flag(options.stop_at_first_error),
        options.validate_custom_decorators,
    )
}

/// The `ParamSpec`s of a route or a message handler, as a `vec![]`.
fn params_code<'a>(
    params: &'a [lir::Param],
    enhancers: &mut Enhancers<'a>,
    functions: &Functions<'_>,
) -> Result<String, String> {
    let mut specs = Vec::new();
    for param in params {
        let read = |extract: &lir::Extract| match extract {
            lir::Extract::Param { name: Some(name) } => format!("req.param({name:?})"),
            lir::Extract::Param { name: None } => "req.params()".to_owned(),
            lir::Extract::Query { name: Some(name) } => format!("req.query_value({name:?})"),
            lir::Extract::Query { name: None } => "req.query()".to_owned(),
            lir::Extract::Body { name: Some(name) } => format!("req.body_value({name:?})"),
            lir::Extract::Body { name: None } => "req.body()".to_owned(),
            lir::Extract::Header { name } => format!("req.header({name:?})"),
            lir::Extract::Headers => "req.headers()".to_owned(),
            lir::Extract::Ip => "req.ip()".to_owned(),
            lir::Extract::Request => "req.js_object()".to_owned(),
            lir::Extract::File => "req.uploaded_file()".to_owned(),
            lir::Extract::Files => "req.uploaded_files()".to_owned(),
            lir::Extract::Custom { .. }
            | lir::Extract::Response
            | lir::Extract::Socket
            | lir::Extract::Payload { .. }
            | lir::Extract::Acknowledgement => {
                unreachable!("a value that is not read from the request")
            }
        };
        let extract = match &param.extract {
            // `factory(data, ctx)`: slot 0 holds `data`, slot 1 the context.
            lir::Extract::Custom { function } => {
                let data = param
                    .data
                    .as_deref()
                    .map_or("Value::Undefined".to_owned(), |d| {
                        format!("Value::str({d:?})")
                    });
                format!(
                    "Extract::Custom(Box::new({{ {}move |ctx: &Arc<ExecutionContext>| -> Result<Value, Thrown> {{ let mut s0: Value = {data}; let s1: Arc<ExecutionContext> = Arc::clone(ctx); {} }} }}))",
                    functions.copies(*function),
                    functions.body(*function, 0)?.join(" ")
                )
            }
            lir::Extract::Response => "Extract::Response".to_owned(),
            lir::Extract::Socket => "Extract::Socket".to_owned(),
            lir::Extract::Payload { name } => format!("Extract::Payload({name:?})"),
            lir::Extract::Acknowledgement => "Extract::Acknowledgement".to_owned(),
            other => format!(
                "Extract::Request(Box::new(|req: &Request| {}))",
                read(other)
            ),
        };
        let param_type = match param.param_type {
            lir::ParamType::Param => "Param",
            lir::ParamType::Query => "Query",
            lir::ParamType::Body => "Body",
            lir::ParamType::Headers => "Headers",
            lir::ParamType::Custom => "Custom",
            lir::ParamType::Socket => "Socket",
            lir::ParamType::Payload => "Payload",
            lir::ParamType::Acknowledgement => "Acknowledgement",
        };
        let data = match &param.data {
            Some(key) => format!("Some({key:?})"),
            None => "None".to_owned(),
        };
        let metatype = match &param.metatype {
            lir::Metatype::Undefined => "Metatype::Undefined".to_owned(),
            lir::Metatype::Global { name } => format!("Metatype::Global({name:?})"),
            lir::Metatype::Dto { index } => format!("Metatype::Class(Arc::clone(&dto_{index}))"),
        };
        let schema = match param.schema {
            Some(i) => format!("Some(Arc::clone(&schema_{i}))"),
            None => "None".to_owned(),
        };
        specs.push(format!(
            "ParamSpec {{ index: {}, extract: {extract}, metadata: ArgumentMetadata {{ param_type: ParamType::{param_type}, data: {data}, metatype: {metatype}, schema: {schema} }}, pipes: {} }}",
            param.index,
            enhancers.list(packages::Kind::Pipe, &param.pipes)?
        ));
    }
    Ok(format!("vec![{}]", specs.join(", ")))
}

/// `Route::pipeline(...)` with its `pipeline::Handler` and headers.
fn route_code<'a>(
    route: &'a lir::Route,
    enhancers: &mut Enhancers<'a>,
    controller: &str,
    names: &Names,
    functions: &Functions<'_>,
) -> Result<String, String> {
    let guards = enhancers.list(packages::Kind::Guard, &route.guards)?;
    let interceptors = enhancers.list(packages::Kind::Interceptor, &route.interceptors)?;
    let params = params_code(&route.params, enhancers, functions)?;
    let ident = names.methods[route.handler as usize]
        .as_deref()
        .ok_or("a route handler that is not a method")?;
    let args: Vec<String> = (0..functions.function(route.handler).params)
        .map(|i| format!("args[{i}].clone()"))
        .collect();
    let mut headers: String = route
        .headers
        .iter()
        .map(|h| format!(".header({:?}, {:?})", h.name, h.value))
        .collect();
    match route.response {
        lir::ResponseMode::Nest => {}
        lir::ResponseMode::Passthrough => {
            headers.push_str(".response(nest_ultrafast_runtime::response::Mode::Passthrough)")
        }
        lir::ResponseMode::Owned => {
            headers.push_str(".response(nest_ultrafast_runtime::response::Mode::Owned)")
        }
        lir::ResponseMode::Sse => {
            headers.push_str(".response(nest_ultrafast_runtime::response::Mode::Sse)")
        }
    }
    if let Some(view) = &route.render {
        headers.push_str(&format!(".render({view:?})"));
    }
    Ok(format!(
        "Route::pipeline(Method::{}, {:?}, {}, Handler {{ route: Arc::new(RouteInfo {{ class_name: {:?}, handler_name: {:?}, class_metadata: {}, handler_metadata: {} }}), guards: {guards}, interceptors: {interceptors}, params: {}, arity: {}, call: Box::new({{ let c = Arc::clone(&{controller}); move |args: Vec<Value>| c.{ident}({}) }}) }}){headers}",
        method_name(route.method),
        route.path,
        route.status,
        route.class_name,
        route.handler_name,
        metadata_code(&route.class_metadata, functions)?,
        metadata_code(&route.handler_metadata, functions)?,
        params,
        route.arity,
        args.join(", "),
    ))
}

fn metadata_code(entries: &[lir::Metadata], functions: &Functions<'_>) -> Result<String, String> {
    let mut items = Vec::new();
    for entry in entries {
        items.push(format!(
            "({:?}, {}.expect(\"constant metadata\"))",
            entry.key,
            functions.thunk(entry.value)?
        ));
    }
    Ok(format!("Metadata::new(vec![{}])", items.join(", ")))
}

fn rule_code(rule: &lir::Rule) -> String {
    let n = |v: f64| format!("{v:?}");
    match rule {
        lir::Rule::IsString => "Rule::IsString".to_owned(),
        lir::Rule::IsInt => "Rule::IsInt".to_owned(),
        lir::Rule::IsNumber => "Rule::IsNumber".to_owned(),
        lir::Rule::IsBoolean => "Rule::IsBoolean".to_owned(),
        lir::Rule::IsNotEmpty => "Rule::IsNotEmpty".to_owned(),
        lir::Rule::IsOptional => "Rule::IsOptional".to_owned(),
        lir::Rule::Min { value } => format!("Rule::Min({})", n(*value)),
        lir::Rule::Max { value } => format!("Rule::Max({})", n(*value)),
        lir::Rule::Length { min, max } => format!(
            "Rule::Length({}, {})",
            n(*min),
            max.map_or("None".to_owned(), |m| format!("Some({})", n(m)))
        ),
    }
}

fn port_code(port: &lir::Port) -> String {
    match port {
        lir::Port::Fixed { value } => format!("Port::fixed({value})"),
        lir::Port::Env {
            name,
            default,
            empty_falls_back: false,
        } => format!("Port::env_or({name:?}, {default})"),
        lir::Port::Env {
            name,
            default,
            empty_falls_back: true,
        } => format!("Port::env_or_if_empty({name:?}, {default})"),
        lir::Port::Value => {
            "Port::value(nest_ultrafast_runtime::listen_arg(&listen_args, 0))".to_owned()
        }
    }
}

fn method_name(method: lir::HttpMethod) -> &'static str {
    match method {
        lir::HttpMethod::Get => "Get",
        lir::HttpMethod::Post => "Post",
        lir::HttpMethod::Put => "Put",
        lir::HttpMethod::Patch => "Patch",
        lir::HttpMethod::Delete => "Delete",
    }
}

/// `let graph = Graph { ... };`: the modules and classes, as indices.
fn graph_code(w: &mut String, graph: &lir::Graph) {
    line(w, "    let graph = Graph {");
    line(w, "        classes: vec![");
    for (index, class) in graph.classes.iter().enumerate() {
        let deps: Vec<String> = class.deps.iter().map(dep_code).collect();
        line(
            w,
            &format!(
                "            /* {index} */ ClassDef::new({:?}, vec![{}]),",
                class.name,
                deps.join(", ")
            ),
        );
    }
    line(w, "        ],");
    line(w, "        modules: vec![");
    for (index, module) in graph.modules.iter().enumerate() {
        let list = |entries: &[Option<u32>]| {
            entries
                .iter()
                .map(|entry| match entry {
                    Some(i) => format!("Entry::Defined({i})"),
                    None => "Entry::Undefined".to_owned(),
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        let providers: Vec<String> = module
            .providers
            .iter()
            .map(|entry| match entry {
                Some(def) => {
                    let provide = match &def.provide {
                        lir::Provide::Class { class } => format!("Provide::Class({class})"),
                        lir::Provide::Value { value } => format!("Provide::Value({value})"),
                        lir::Provide::Factory { factory, inject } => format!(
                            "Provide::Factory {{ factory: {factory}, inject: vec![{}] }}",
                            inject.iter().map(dep_code).collect::<Vec<_>>().join(", ")
                        ),
                        lir::Provide::Existing { token } => {
                            format!("Provide::Existing({})", token_code(token))
                        }
                    };
                    format!(
                        "Entry::Defined(ProviderDef::new({}, {provide}))",
                        token_code(&def.token)
                    )
                }
                None => "Entry::Undefined".to_owned(),
            })
            .collect();
        let exports: Vec<String> = module
            .exports
            .iter()
            .map(|entry| match entry {
                Some(lir::Export::Token { token }) => {
                    format!("Entry::Defined(Export::Token({}))", token_code(token))
                }
                Some(lir::Export::Module { module }) => {
                    format!("Entry::Defined(Export::Module({module}))")
                }
                None => "Entry::Undefined".to_owned(),
            })
            .collect();
        // Settings a module of a dynamic module or `@Global()` has, and others do not.
        let mut special = String::new();
        if module.metatype != module.name {
            special.push_str(&format!(".metatype({:?})", module.metatype));
        }
        if module.global {
            special.push_str(".global(true)");
        }
        if module.dynamic_imports > 0 {
            special.push_str(&format!(".dynamic_imports({})", module.dynamic_imports));
        }
        line(
            w,
            &format!(
                "            /* {index} */ ModuleDef::new({:?}){special}.imports(vec![{}]).providers(vec![{}]).controllers(vec![{}]).exports(vec![{}]).injectables(vec!{:?}).enhancers(vec!{:?}),",
                module.name,
                list(&module.imports),
                providers.join(", "),
                list(&module.controllers),
                exports.join(", "),
                module.injectables,
                module.enhancers,
            ),
        );
    }
    line(w, "        ],");
    line(
        w,
        &format!(
            "        symbols: vec![{}],",
            graph
                .symbols
                .iter()
                .map(|s| format!("{s:?}.to_owned()"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    );
    line(w, "    };");
}

/// A `di::Token` as Rust.
fn token_code(token: &lir::Token) -> String {
    match token {
        lir::Token::Class { index } => format!("Token::Class({index})"),
        lir::Token::Name { value } => format!("Token::Name({value:?}.to_owned())"),
        lir::Token::Symbol { index } => format!("Token::Symbol({index})"),
        lir::Token::Undefined => "Token::Undefined".to_owned(),
        lir::Token::Global { name } => format!("Token::Global({name:?}.to_owned())"),
        lir::Token::Builtin { name } => format!("Token::Builtin({name:?}.to_owned())"),
    }
}

/// A `di::Dep` as Rust.
fn dep_code(dep: &lir::Dep) -> String {
    let mut code = format!("Dep::new({})", token_code(&dep.token));
    if dep.optional {
        code.push_str(".optional()");
    }
    if let Some(key) = &dep.key {
        code.push_str(&format!(".property({key:?})"));
    }
    code
}

/// The runtime's `SwaggerPlan` for the `SwaggerModule` calls; the files' zstd frame is
/// `assets.zst` beside `main.rs` (the CLI writes it).
/// The container's instance that `app.get()` returns for `provider`, as code reading the
/// `container`; `None` for a token no module provides.
fn made_code(provider: &lir::BootstrapProvider) -> Option<String> {
    let (module, make) = match *provider {
        lir::BootstrapProvider::Class { module, class } => (module, format!("Class({class})")),
        lir::BootstrapProvider::Value { module, value } => (module, format!("Value({value})")),
        lir::BootstrapProvider::Factory { module, factory } => {
            (module, format!("Factory({factory})"))
        }
        lir::BootstrapProvider::Missing { .. } => return None,
    };
    Some(format!(
        "container.made({module}, &nest_ultrafast_runtime::di::Make::{make})"
    ))
}

fn swagger_plan_code(swagger: Option<&lir::swagger::Swagger>) -> String {
    let Some(swagger) = swagger else {
        return "Default::default()".to_owned();
    };
    let s = "nest_ultrafast_runtime::packages::serve_static::swagger";
    let sites = |list: &[u32]| {
        format!(
            "vec![{}]",
            list.iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let documents: Vec<String> = swagger
        .documents
        .iter()
        .map(|d| {
            format!(
                "{s}::Document {{ prefix_sites: {}, at: {:?}.to_owned() }}",
                sites(&d.prefix_sites),
                d.at
            )
        })
        .collect();
    let setups: Vec<String> = swagger
        .setups
        .iter()
        .map(|setup| {
            let layers: Vec<String> = setup
                .layers
                .iter()
                .map(|layer| match layer {
                    lir::swagger::SwaggerLayer::Route { path, answer } => {
                        let answer = match answer {
                            lir::swagger::SwaggerAnswer::NotFound => format!("{s}::Answer::NotFound"),
                            lir::swagger::SwaggerAnswer::Send {
                                content_type,
                                plain,
                                folder,
                            } => format!(
                                "{s}::Answer::Send {{ content_type: {content_type:?}.to_owned(), plain: {plain:?}.into(), folder: {folder:?}.into() }}"
                            ),
                        };
                        format!("{s}::SetupLayer::Route {{ path: {path:?}.to_owned(), answer: {answer} }}")
                    }
                    lir::swagger::SwaggerLayer::Guard {
                        mount,
                        every_method,
                    } => format!(
                        "{s}::SetupLayer::Guard {{ mount: {mount:?}.to_owned(), every_method: {every_method} }}"
                    ),
                    lir::swagger::SwaggerLayer::Static { mount, root } => format!(
                        "{s}::SetupLayer::Static {{ mount: {mount:?}.to_owned(), root: {root} }}"
                    ),
                })
                .collect();
            format!(
                "{s}::Setup {{ prefix_sites: {}, at: {:?}.to_owned(), layers: vec![{}] }}",
                sites(&setup.prefix_sites),
                setup.at,
                layers.join(", ")
            )
        })
        .collect();
    let assets = if swagger.assets.is_empty() {
        "None".to_owned()
    } else {
        let roots: Vec<String> = swagger
            .assets
            .iter()
            .map(|root| {
                let files: Vec<String> = root
                    .files
                    .iter()
                    .map(|f| {
                        format!(
                            "{s}::File {{ name: {:?}.to_owned(), offset: {}, size: {}, mtime: {:?} }}",
                            f.name, f.offset, f.size, f.mtime
                        )
                    })
                    .collect();
                format!(
                    "{s}::Root {{ root: {:?}.to_owned(), files: vec![{}] }}",
                    root.root,
                    files.join(", ")
                )
            })
            .collect();
        format!(
            "Some({s}::Assets::new(vec![{}], &include_bytes!(\"assets.zst\")[..], {}))",
            roots.join(", "),
            swagger.assets_size
        )
    };
    format!(
        "nest_ultrafast_runtime::boot::SwaggerPlan {{ documents: vec![{}], setups: vec![{}], assets: {assets} }}",
        documents.join(", "),
        setups.join(", ")
    )
}
