//! `@nestjs/observe`: `ObserveModule.forRoot(options)` of the `ObserveModule` that
//! `createObserveModule()` returns, as the default `nest new` app wires it. The module
//! has one class the program sees, its `ObserveAgentWorker`, whose `onModuleInit`
//! logs Observe's notice and starts tracing requests
//! (`nest_ultrafast_runtime::packages::observe`). Whether `NestFactory.create()` got
//! the `instrument` is the package's data: without it, each routed request logs that
//! it produced no spans.
//!
//! Only the unconnected agent is reproduced (docs/architecture.md#nestjsobserve): the
//! frontend allows `appKey`/`appSecret` only as the `nest new` placeholders, directly
//! or as the fallback of `process.env.NAME ?? ...`, and the runtime refuses to start
//! when the environment would connect it.

use serde::Deserialize;

use nest_ultrafast_lir::packages::{self as lir, observe as engine};

use super::{ModuleShape, Package, PackageClass, PackageToken, Provided};
use crate::ir::{PackageModule, Program};

pub struct Observe;

const SPECIFIER: &str = "@nestjs/observe";
const RUNTIME: &str = "packages::observe";

/// `ObserveModule.forRoot(options)` as `frontend/lib/packages/observe.mjs` writes it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Options {
    app_key: Credential,
    app_secret: Credential,
    /// Only in what is sent; nothing is.
    #[serde(rename = "serviceId")]
    _service_id: Option<String>,
    enabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Credential {
    env: Option<EnvRead>,
    value: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EnvRead {
    name: String,
    /// `nullish` (`??`) or `falsy` (`||`).
    fallback: String,
}

fn parse(module: &PackageModule) -> Result<Options, String> {
    if module.method != "forRoot" {
        return Err(format!(
            "`{}.{}()` is not supported",
            module.export, module.method
        ));
    }
    serde_json::from_value(module.options.clone()).map_err(|error| {
        format!("the IR's options of `ObserveModule.forRoot()` are invalid: {error}")
    })
}

fn credential(credential: Credential) -> Result<engine::Credential, String> {
    let env = match credential.env {
        None => None,
        Some(read) => Some(engine::EnvRead {
            empty_falls_back: match read.fallback.as_str() {
                "nullish" => false,
                "falsy" => true,
                other => return Err(format!("the IR's credential fallback `{other}` is invalid")),
            },
            name: read.name,
        }),
    };
    Ok(engine::Credential {
        env,
        value: credential.value,
    })
}

impl Package for Observe {
    fn specifier(&self) -> &'static str {
        SPECIFIER
    }

    /// A range, unlike the other packages: Observe releases every few days, and a
    /// fresh `nest new` installs the newest 0.3.x (docs/architecture.md#version-policy).
    fn versions(&self) -> &'static [&'static str] {
        &[">=0.3.30 <0.4.0"]
    }

    /// One `ObserveModule.forRoot()` per application: a second agent would log a second
    /// notice and trace requests twice, which is not reproduced.
    fn check(&self, module: &PackageModule, program: &Program) -> Vec<String> {
        let mut problems: Vec<String> = parse(module).err().into_iter().collect();
        let first = program
            .modules
            .iter()
            .filter_map(|m| m.package.as_ref())
            .find(|call| call.specifier == SPECIFIER);
        if first.is_some_and(|first| !std::ptr::eq(first, module)) {
            problems
                .push("only one `ObserveModule.forRoot()` per application is supported".to_owned());
        }
        problems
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
        _class_index: &dyn Fn(&str) -> Option<usize>,
    ) -> Result<serde_json::Value, String> {
        let instrument = match &program.bootstrap.instrument {
            None => false,
            Some(instrument) if instrument.specifier == SPECIFIER => true,
            Some(other) => {
                return Err(format!(
                    "the instrument of {} is not one of {SPECIFIER}",
                    other.specifier
                ));
            }
        };
        Ok(lir::write(&engine::Data { instrument }))
    }

    /// `ObserveModule.forRoot()`'s providers, as far as the program sees them: the
    /// agent. It exports nothing the application can inject here (`TracerService` and
    /// the rest are `NU0010` in the frontend).
    fn module(&self, module: &PackageModule, id: &str) -> Result<ModuleShape, String> {
        let options = parse(module)?;
        let agent = format!("{id}:{}", engine::AGENT);
        let factory = engine::Agent {
            app_key: credential(options.app_key)?,
            app_secret: credential(options.app_secret)?,
            enabled: options.enabled.unwrap_or(true),
        };
        Ok(ModuleShape {
            global: false,
            classes: vec![PackageClass {
                key: agent.clone(),
                name: engine::AGENT.to_owned(),
                deps: Vec::new(),
                factory: Some(lir::write(&factory)),
            }],
            providers: vec![(PackageToken::Class(agent.clone()), Provided::Class(agent))],
            exports: Vec::new(),
        })
    }

    fn rust_factory(
        &self,
        name: &str,
        factory: &serde_json::Value,
        data: &serde_json::Value,
    ) -> Result<String, String> {
        if name != engine::AGENT {
            return Err(format!("{SPECIFIER} has no class `{name}` to create"));
        }
        let agent: engine::Agent = lir::read(factory, "the options of `ObserveModule.forRoot()`")?;
        let data: engine::Data = lir::read(data, "the data of @nestjs/observe")?;
        let credential = |c: &engine::Credential| {
            let env = match &c.env {
                None => "None".to_owned(),
                Some(read) => format!(
                    "Some({RUNTIME}::EnvRead {{ name: {:?}.to_owned(), empty_falls_back: {} }})",
                    read.name, read.empty_falls_back
                ),
            };
            format!(
                "{RUNTIME}::Credential {{ env: {env}, value: {:?}.to_owned() }}",
                c.value
            )
        };
        Ok(format!(
            "{RUNTIME}::agent({RUNTIME}::Options {{ app_key: {}, app_secret: {}, enabled: {}, instrument: {} }})",
            credential(&agent.app_key),
            credential(&agent.app_secret),
            agent.enabled,
            data.instrument
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(options: serde_json::Value) -> PackageModule {
        PackageModule {
            specifier: SPECIFIER.to_owned(),
            version: "0.3.30".to_owned(),
            export: "ObserveModule".to_owned(),
            method: "forRoot".to_owned(),
            options,
        }
    }

    #[test]
    fn for_root_has_one_agent_with_the_options() {
        let options = serde_json::json!({
            "appKey": { "env": { "name": "OBSERVE_APP_KEY", "fallback": "nullish" }, "value": "YOUR_APP_KEY" },
            "appSecret": { "env": null, "value": "YOUR_APP_SECRET" },
            "serviceId": "app-default",
        });
        let shape = Observe.module(&call(options), "m1").unwrap();
        assert!(!shape.global);
        assert_eq!(shape.classes.len(), 1);
        assert_eq!(shape.classes[0].key, "m1:ObserveAgentWorker");
        let agent: engine::Agent =
            lir::read(shape.classes[0].factory.as_ref().unwrap(), "agent").unwrap();
        assert!(agent.enabled);
        assert_eq!(agent.app_key.env.unwrap().name, "OBSERVE_APP_KEY");
        assert!(agent.app_secret.env.is_none());
        assert!(
            parse(&call(serde_json::json!({ "endpoint": "x" })))
                .unwrap_err()
                .contains("unknown field `endpoint`")
        );
    }
}
