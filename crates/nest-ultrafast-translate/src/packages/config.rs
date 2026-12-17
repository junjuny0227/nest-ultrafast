//! `@nestjs/config`: `ConfigModule.forRoot(options)`, `ConfigModule.forFeature(config)`
//! and `ConfigModule` imported by itself (which provides `ConfigService` only).
//!
//! Each call is a module whose providers are its configuration factories (the `load`
//! list, or `forFeature()`'s one), which the frontend writes as the module's own
//! `useFactory` providers under Nest's tokens (`CONFIGURATION(<namespace>)`), so the
//! core lowers them like the application's factories; and a `ConfigService` that
//! injects them and merges their values into the process's configuration when it is
//! created (`nest_ultrafast_runtime::packages::config`). `forRoot()`'s environment
//! options are the package's data: the binary reads the env files before the
//! application's code runs ([`Package::rust_start`]), as Nest does while the module
//! that calls `forRoot()` loads.

use serde::Deserialize;

use nest_ultrafast_lir::packages::{self as lir, config as engine};

use super::{ModuleShape, Package, PackageClass, PackageDep, PackageToken, Provided};
use crate::ir::{PackageModule, Program};

pub struct Config;

const SPECIFIER: &str = "@nestjs/config";
const RUNTIME: &str = "packages::config";

/// `ConfigModule.forRoot(options)` as `frontend/lib/packages/config.mjs` writes it.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RootOptions {
    is_global: Option<bool>,
    /// Changes nothing observable: it caches values of `process.env`, which nothing
    /// changes after startup.
    #[serde(rename = "cache")]
    _cache: Option<bool>,
    env_file_path: Option<Vec<engine::EnvFile>>,
    ignore_env_file: Option<bool>,
    #[serde(rename = "override")]
    override_env: Option<bool>,
    skip_process_env: Option<bool>,
    #[serde(default)]
    load: Vec<Registration>,
}

/// `ConfigModule.forFeature(config)`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FeatureOptions {
    config: Registration,
}

/// A configuration factory: the token of the module's `useFactory` provider that calls
/// it, and the name `registerAs()` gave it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Registration {
    token: String,
    namespace: Option<String>,
}

enum Call {
    Root(RootOptions),
    Feature(FeatureOptions),
    /// `imports: [ConfigModule]`: the class's own `@Module()` metadata.
    Static,
}

fn parse(module: &PackageModule) -> Result<Call, String> {
    let invalid = |error: serde_json::Error| {
        format!(
            "the IR's options of `ConfigModule.{}()` are invalid: {error}",
            module.method
        )
    };
    match module.method.as_str() {
        "forRoot" => serde_json::from_value(module.options.clone())
            .map(Call::Root)
            .map_err(invalid),
        "forFeature" => serde_json::from_value(module.options.clone())
            .map(Call::Feature)
            .map_err(invalid),
        "" if module.options == serde_json::json!({}) => Ok(Call::Static),
        other => Err(format!("`{}.{other}()` is not supported", module.export)),
    }
}

fn root(options: &RootOptions) -> engine::Root {
    engine::Root {
        env_files: options.env_file_path.clone(),
        ignore_env_file: options.ignore_env_file.unwrap_or(false),
        override_env: options.override_env.unwrap_or(false),
        skip_process_env: options.skip_process_env.unwrap_or(false),
    }
}

/// The package's calls of `forRoot()`, in module order.
fn roots(program: &Program) -> impl Iterator<Item = &PackageModule> {
    program
        .modules
        .iter()
        .filter_map(|m| m.package.as_ref())
        .filter(|call| call.specifier == SPECIFIER && call.method == "forRoot")
}

impl Package for Config {
    fn specifier(&self) -> &'static str {
        SPECIFIER
    }

    fn versions(&self) -> &'static [&'static str] {
        &[">=12.1.1 <13.0.0"]
    }

    /// Several `forRoot()` calls load their env files in the order the modules' files
    /// load, each assigning to `process.env` only what it does not hold yet (or, with
    /// `override`, the same values again): with the same environment options as the
    /// first, a later call changes nothing, so the first one's loading stands for all
    /// (e-invoice-eu's two calls). Other options would depend on that order.
    fn check(&self, module: &PackageModule, program: &Program) -> Vec<String> {
        let mut problems: Vec<String> = parse(module).err().into_iter().collect();
        let first = roots(program).next();
        if module.method == "forRoot"
            && let Some(first) = first.filter(|first| !std::ptr::eq(*first, module))
        {
            let environment = |call: &PackageModule| match parse(call) {
                Ok(Call::Root(options)) => Some(lir::write(&root(&options))),
                _ => None,
            };
            if environment(first) != environment(module) {
                problems.push(
                    "a second `ConfigModule.forRoot()` is supported with the same `envFilePath`, `ignoreEnvFile`, `override` and `skipProcessEnv` as the first: other ones would depend on the order the modules' files load".to_owned(),
                );
            }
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
        let root = match roots(program).next().map(parse).transpose()? {
            Some(Call::Root(options)) => Some(root(&options)),
            _ => None,
        };
        Ok(lir::write(&engine::Data { root }))
    }

    /// `{ module: ConfigModule, global: isGlobal, providers: [...factories,
    /// CONFIGURATION_LOADER, ConfigService], exports: [ConfigService, ...tokens] }`:
    /// the factories are the module's own providers (from the IR), the loader's merge is
    /// the `ConfigService`'s.
    fn module(&self, module: &PackageModule, id: &str) -> Result<ModuleShape, String> {
        let (global, registrations) = match parse(module)? {
            Call::Root(options) => (options.is_global.unwrap_or(false), options.load),
            Call::Feature(options) => (false, vec![options.config]),
            Call::Static => (false, Vec::new()),
        };
        let key = format!("{id}:{}", engine::SERVICE);
        let service = PackageToken::Class(engine::SERVICE.to_owned());
        let mut exports = vec![service.clone()];
        exports.extend(
            registrations
                .iter()
                .map(|r| PackageToken::Name(r.token.clone())),
        );
        Ok(ModuleShape {
            global,
            classes: vec![PackageClass {
                key: key.clone(),
                name: engine::SERVICE.to_owned(),
                deps: registrations
                    .iter()
                    .map(|r| PackageDep {
                        token: PackageToken::Name(r.token.clone()),
                        optional: false,
                    })
                    .collect(),
                factory: Some(lir::write(&engine::Service {
                    namespaces: registrations.iter().map(|r| r.namespace.clone()).collect(),
                })),
            }],
            providers: vec![(service, Provided::Class(key))],
            exports,
        })
    }

    /// `ConfigService`, the token the application injects.
    fn classes(&self) -> Vec<PackageClass> {
        vec![PackageClass {
            key: engine::SERVICE.to_owned(),
            name: engine::SERVICE.to_owned(),
            deps: Vec::new(),
            factory: None,
        }]
    }

    fn rust_factory(
        &self,
        name: &str,
        factory: &serde_json::Value,
        _data: &serde_json::Value,
    ) -> Result<String, String> {
        if name != engine::SERVICE {
            return Err(format!("{SPECIFIER} has no class `{name}` to create"));
        }
        let service: engine::Service = lir::read(factory, "the `ConfigService` of `ConfigModule`")?;
        let namespaces: Vec<String> = service
            .namespaces
            .iter()
            .map(|n| match n {
                Some(name) => format!("Some({name:?}.to_owned())"),
                None => "None".to_owned(),
            })
            .collect();
        Ok(format!(
            "{RUNTIME}::service(vec![{}])",
            namespaces.join(", ")
        ))
    }

    fn rust_start(&self, data: &serde_json::Value) -> Result<Option<String>, String> {
        let data: engine::Data = lir::read(data, "the data of @nestjs/config")?;
        let Some(root) = data.root else {
            return Ok(None);
        };
        let env_files = match &root.env_files {
            None => "None".to_owned(),
            Some(files) => {
                let files: Vec<String> = files
                    .iter()
                    .map(|file| {
                        let path = match file.base {
                            engine::Base::App => format!("FsPath::app({:?})", file.path),
                            engine::Base::Cwd => format!("FsPath::cwd({:?})", file.path),
                            engine::Base::Absolute => format!("FsPath::absolute({:?})", file.path),
                        };
                        format!(
                            "{RUNTIME}::EnvFile {{ path: {path}, shown: {:?}.to_owned() }}",
                            file.shown
                        )
                    })
                    .collect();
                format!("Some(vec![{}])", files.join(", "))
            }
        };
        Ok(Some(format!(
            "{RUNTIME}::load_env(&{RUNTIME}::Root {{ env_files: {env_files}, ignore_env_file: {}, override_env: {}, skip_process_env: {} }})",
            root.ignore_env_file, root.override_env, root.skip_process_env
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(method: &str, options: serde_json::Value) -> PackageModule {
        PackageModule {
            specifier: SPECIFIER.to_owned(),
            version: "12.1.1".to_owned(),
            export: "ConfigModule".to_owned(),
            method: method.to_owned(),
            options,
        }
    }

    #[test]
    fn for_root_provides_a_service_over_its_factories() {
        let options = serde_json::json!({
            "isGlobal": true,
            "load": [
                { "token": "CONFIGURATION(database)", "namespace": "database" },
                { "token": "CONFIGURATION(m1:0)", "namespace": null },
            ],
        });
        let shape = Config.module(&call("forRoot", options), "m1").unwrap();
        assert!(shape.global);
        assert_eq!(shape.classes[0].key, "m1:ConfigService");
        assert_eq!(
            shape.classes[0].deps[0].token,
            PackageToken::Name("CONFIGURATION(database)".to_owned())
        );
        assert_eq!(
            shape.exports,
            [
                PackageToken::Class("ConfigService".to_owned()),
                PackageToken::Name("CONFIGURATION(database)".to_owned()),
                PackageToken::Name("CONFIGURATION(m1:0)".to_owned()),
            ]
        );
        let factory = Config
            .rust_factory(
                "ConfigService",
                shape.classes[0].factory.as_ref().unwrap(),
                &serde_json::Value::Null,
            )
            .unwrap();
        assert_eq!(
            factory,
            "packages::config::service(vec![Some(\"database\".to_owned()), None])"
        );
    }

    #[test]
    fn for_feature_is_never_global_and_other_options_are_rejected() {
        let feature = serde_json::json!({ "config": { "token": "CONFIGURATION(cats)", "namespace": "cats" } });
        assert!(
            !Config
                .module(&call("forFeature", feature), "m2")
                .unwrap()
                .global
        );
        assert!(
            parse(&call(
                "forRoot",
                serde_json::json!({ "expandVariables": true })
            ))
            .err()
            .unwrap()
            .contains("unknown field `expandVariables`")
        );
        assert!(
            parse(&call("forRootAsync", serde_json::json!({})))
                .err()
                .unwrap()
                .contains("`ConfigModule.forRootAsync()` is not supported")
        );
    }
}
