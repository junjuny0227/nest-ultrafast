//! `@nestjs/event-emitter`: `EventEmitterModule.forRoot(options)` is a global module (by
//! default) that provides and exports `EventEmitter2` and has an
//! `EventSubscribersLoader`, which subscribes the application's `@OnEvent()` methods
//! when the application bootstraps
//! (`nest_ultrafast_runtime::packages::event_emitter`). The build lists those methods
//! ([`EventEmitter::items`]); the loader finds their instances at run time, as Nest's
//! `DiscoveryService` does.

use std::fmt::Write;

use serde::Deserialize;

use nest_ultrafast_lir::packages::{self as lir, event_emitter as engine};

use super::{ModuleShape, Package, PackageClass, PackageDep, PackageToken, Provided};
use crate::ir::{PackageModule, Program};

pub struct EventEmitter;

const SPECIFIER: &str = "@nestjs/event-emitter";
const RUNTIME: &str = "packages::event_emitter";
/// The generated static with every `@OnEvent()` of the program.
const LISTENERS: &str = "EVENT_EMITTER_LISTENERS";

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Options {
    global: Option<bool>,
}

/// `@OnEvent(event, options)` as `frontend/lib/packages/event-emitter.mjs` writes it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct OnEvent {
    event: String,
    prepend_listener: Option<bool>,
    priority: Option<f64>,
    suppress_errors: Option<bool>,
}

/// Every `@OnEvent()` of every class, each class's methods in declaration order, each
/// method's decorators bottom to top (the order of `EVENT_LISTENER_METADATA`), with
/// where it is written.
fn listeners(
    program: &Program,
    class_index: &dyn Fn(&str) -> Option<usize>,
) -> Result<Vec<(engine::Listener, String)>, String> {
    let classes = program
        .providers
        .iter()
        .map(|p| (&p.id, &p.methods))
        .chain(program.controllers.iter().map(|c| (&c.id, &c.methods)));
    let mut out = Vec::new();
    for (id, methods) in classes {
        let class = class_index(id).ok_or_else(|| format!("unknown class `{id}`"))?;
        for method in methods {
            for decorator in &method.decorators {
                if decorator.specifier != SPECIFIER || decorator.name != "OnEvent" {
                    continue;
                }
                let on: OnEvent = serde_json::from_value(decorator.options.clone())
                    .map_err(|error| format!("the IR's `@OnEvent()` is invalid: {error}"))?;
                if on.suppress_errors == Some(false) {
                    return Err(
                        "`@OnEvent()` with `suppressErrors: false` is not supported".to_owned()
                    );
                }
                out.push((
                    engine::Listener {
                        class: class as u32,
                        method: method.name.clone(),
                        event: on.event,
                        priority: on.priority.unwrap_or(0.0),
                        prepend: on.prepend_listener.unwrap_or(false),
                    },
                    format!("{}:{}", decorator.source.file, decorator.source.line),
                ));
            }
        }
    }
    Ok(out)
}

fn parse(module: &PackageModule) -> Result<Options, String> {
    if module.method != "forRoot" {
        return Err(format!(
            "`{}.{}()` is not supported",
            module.export, module.method
        ));
    }
    serde_json::from_value(module.options.clone()).map_err(|error| {
        format!("the IR's options of `EventEmitterModule.forRoot()` are invalid: {error}")
    })
}

impl Package for EventEmitter {
    fn specifier(&self) -> &'static str {
        SPECIFIER
    }

    fn versions(&self) -> &'static [&'static str] {
        &["12.0.3"]
    }

    fn check(&self, module: &PackageModule, _program: &Program) -> Vec<String> {
        parse(module).err().into_iter().collect()
    }

    fn on_module_init(
        &self,
        _module: &PackageModule,
        _program: &Program,
    ) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn layers(
        &self,
        _module: &PackageModule,
        _program: &Program,
    ) -> Result<Option<serde_json::Value>, String> {
        Ok(None)
    }

    fn data(
        &self,
        program: &Program,
        class_index: &dyn Fn(&str) -> Option<usize>,
    ) -> Result<serde_json::Value, String> {
        Ok(lir::write(&engine::Data {
            listeners: listeners(program, class_index)?
                .into_iter()
                .map(|(listener, _)| listener)
                .collect(),
        }))
    }

    /// `{ global: options?.global ?? true, module: EventEmitterModule, imports:
    /// [DiscoveryModule], providers: [EventSubscribersLoader, EventsMetadataAccessor,
    /// EventEmitterReadinessWatcher, { provide: EVENT_EMITTER_MODULE_OPTIONS, ... },
    /// { provide: EventEmitter2, useFactory: () => new EventEmitter2(options) }],
    /// exports: [EventEmitter2, EventEmitterReadinessWatcher] }`, as far as it is
    /// observable: the loader and the emitter. Each call has its own emitter.
    fn module(&self, module: &PackageModule, id: &str) -> Result<ModuleShape, String> {
        let options = parse(module)?;
        let emitter = format!("{id}:EventEmitter2");
        let loader = format!("{id}:EventSubscribersLoader");
        Ok(ModuleShape {
            global: options.global.unwrap_or(true),
            classes: vec![
                PackageClass {
                    key: loader.clone(),
                    name: engine::LOADER.to_owned(),
                    deps: vec![PackageDep {
                        token: PackageToken::Class("EventEmitter2".to_owned()),
                        optional: false,
                    }],
                    factory: Some(format!(
                        "Factory::new({RUNTIME}::Loader::construct).on_application_bootstrap(|i| {RUNTIME}::Loader::bootstrap(i, {LISTENERS})).on_application_shutdown(|i, _| {RUNTIME}::Loader::shutdown(i))"
                    )),
                    engine: Some(lir::no_data()),
                },
                PackageClass {
                    key: emitter.clone(),
                    name: engine::EVENT_EMITTER.to_owned(),
                    deps: Vec::new(),
                    factory: Some(format!(
                        "Factory::new({RUNTIME}::EventEmitter::construct).dispatch({RUNTIME}::EventEmitter::dispatch)"
                    )),
                    engine: Some(lir::no_data()),
                },
            ],
            providers: vec![
                (PackageToken::Class(loader.clone()), Provided::Class(loader)),
                (
                    PackageToken::Class("EventEmitter2".to_owned()),
                    Provided::Class(emitter),
                ),
            ],
            exports: vec![PackageToken::Class("EventEmitter2".to_owned())],
        })
    }

    fn classes(&self) -> Vec<PackageClass> {
        // `EventEmitter2`, the token.
        vec![PackageClass {
            key: "EventEmitter2".to_owned(),
            name: engine::EVENT_EMITTER.to_owned(),
            deps: Vec::new(),
            factory: None,
            engine: None,
        }]
    }

    /// `static EVENT_EMITTER_LISTENERS: &[Listen]`: every `@OnEvent()` of every class,
    /// each class's methods in declaration order, each method's decorators bottom to
    /// top (the order of `EVENT_LISTENER_METADATA`).
    fn items(
        &self,
        program: &Program,
        class_index: &dyn Fn(&str) -> Option<usize>,
    ) -> Result<String, String> {
        let mut out = String::new();
        let mut entries = Vec::new();
        for (listener, at) in listeners(program, class_index)? {
            entries.push(format!(
                "    // `@OnEvent({:?})` on `{}()` ({at})\n    {RUNTIME}::Listen {{ class: {}, method: {:?}, event: {:?}, priority: {:?}, prepend: {} }},",
                listener.event,
                listener.method,
                listener.class,
                listener.method,
                listener.event,
                listener.priority,
                listener.prepend,
            ));
        }
        writeln!(
            out,
            "/// Every `@OnEvent()` listener of the application, for the `EventSubscribersLoader`s."
        )
        .expect("writing to a String cannot fail");
        writeln!(out, "static {LISTENERS}: &[{RUNTIME}::Listen] = &[")
            .expect("writing to a String cannot fail");
        for entry in entries {
            writeln!(out, "{entry}").expect("writing to a String cannot fail");
        }
        writeln!(out, "];").expect("writing to a String cannot fail");
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(options: serde_json::Value) -> PackageModule {
        PackageModule {
            specifier: SPECIFIER.to_owned(),
            version: "12.0.3".to_owned(),
            export: "EventEmitterModule".to_owned(),
            method: "forRoot".to_owned(),
            options,
        }
    }

    #[test]
    fn for_root_is_global_by_default_and_exports_the_emitter() {
        let shape = EventEmitter
            .module(&call(serde_json::json!({})), "m1")
            .unwrap();
        assert!(shape.global);
        let keys: Vec<_> = shape.classes.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(keys, ["m1:EventSubscribersLoader", "m1:EventEmitter2"]);
        assert_eq!(
            shape.exports,
            [PackageToken::Class("EventEmitter2".to_owned())]
        );
        let local = EventEmitter
            .module(&call(serde_json::json!({ "global": false })), "m2")
            .unwrap();
        assert!(!local.global);
        assert!(
            parse(&call(serde_json::json!({ "wildcard": true })))
                .unwrap_err()
                .contains("unknown field `wildcard`")
        );
    }
}
