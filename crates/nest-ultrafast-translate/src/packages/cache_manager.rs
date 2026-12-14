//! `@nestjs/cache-manager`: `CacheModule.register(options)` provides `CACHE_MANAGER`
//! (the cache, `nest_ultrafast_runtime::packages::cache_manager::Cache`) and `Cache`
//! (an alias of it) and exports both; `CacheInterceptor` is an enhancer class whose
//! instance gets the `CACHE_MANAGER` of the module it is created in.

use serde::Deserialize;

use nest_ultrafast_lir::packages::{self as lir, cache_manager as engine};

use super::{Kind, ModuleShape, Package, PackageClass, PackageDep, PackageToken, Provided};
use crate::ir::{PackageModule, Program};

pub struct CacheManager;

/// `register()`'s options as `frontend/lib/packages/cache-manager.mjs` writes them.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Options {
    /// Milliseconds.
    ttl: Option<f64>,
    is_global: Option<bool>,
}

fn parse(module: &PackageModule) -> Result<Options, String> {
    if module.method != "register" {
        return Err(format!(
            "`{}.{}()` is not supported",
            module.export, module.method
        ));
    }
    serde_json::from_value(module.options.clone()).map_err(|error| {
        format!("the IR's options of `CacheModule.register()` are invalid: {error}")
    })
}

const RUNTIME: &str = "packages::cache_manager";

impl Package for CacheManager {
    fn specifier(&self) -> &'static str {
        "@nestjs/cache-manager"
    }

    fn versions(&self) -> &'static [&'static str] {
        &[">=12.0.5 <13.0.0"]
    }

    fn check(&self, module: &PackageModule, _program: &Program) -> Vec<String> {
        parse(module).err().into_iter().collect()
    }

    fn layers(
        &self,
        _module: &PackageModule,
        _program: &Program,
    ) -> Result<Option<serde_json::Value>, String> {
        Ok(None)
    }

    /// `{ global: options.isGlobal, module: CacheModule, providers: [createCacheManager(),
    /// { provide: Cache, useExisting: CACHE_MANAGER }, { provide: MODULE_OPTIONS_TOKEN,
    /// useValue: options }], exports: [CACHE_MANAGER, Cache] }`. The options provider is
    /// left out: the cache gets them as constants.
    fn module(&self, module: &PackageModule, id: &str) -> Result<ModuleShape, String> {
        let options = parse(module)?;
        let key = format!("{id}:CACHE_MANAGER");
        let manager = PackageToken::Name("CACHE_MANAGER".to_owned());
        Ok(ModuleShape {
            global: options.is_global.unwrap_or(false),
            classes: vec![PackageClass {
                key: key.clone(),
                name: engine::CACHE_MANAGER.to_owned(),
                deps: Vec::new(),
                factory: Some(lir::write(&engine::CacheManager { ttl: options.ttl })),
            }],
            providers: vec![
                (manager.clone(), Provided::Class(key)),
                (
                    PackageToken::Class("Cache".to_owned()),
                    Provided::Existing(manager.clone()),
                ),
            ],
            exports: vec![manager, PackageToken::Class("Cache".to_owned())],
        })
    }

    fn classes(&self) -> Vec<PackageClass> {
        vec![
            // `Cache`, a token (an alias of `CACHE_MANAGER`).
            PackageClass {
                key: "Cache".to_owned(),
                name: "Cache".to_owned(),
                deps: Vec::new(),
                factory: None,
            },
            // `constructor(@Inject(CACHE_MANAGER) cacheManager, reflector: Reflector)`
            PackageClass {
                key: engine::CACHE_INTERCEPTOR.to_owned(),
                name: engine::CACHE_INTERCEPTOR.to_owned(),
                deps: vec![
                    PackageDep {
                        token: PackageToken::Name("CACHE_MANAGER".to_owned()),
                        optional: false,
                    },
                    PackageDep {
                        token: PackageToken::Builtin("Reflector".to_owned()),
                        optional: false,
                    },
                ],
                factory: Some(lir::no_data()),
            },
        ]
    }

    fn rust_factory(
        &self,
        name: &str,
        factory: &serde_json::Value,
        _data: &serde_json::Value,
    ) -> Result<String, String> {
        match name {
            engine::CACHE_MANAGER => {
                let options: engine::CacheManager =
                    lir::read(factory, "the `CACHE_MANAGER` of `CacheModule.register()`")?;
                let ttl = match options.ttl {
                    Some(ttl) => format!("Some({ttl:?})"),
                    None => "None".to_owned(),
                };
                Ok(format!(
                    "Factory::new(|_| {RUNTIME}::Cache::construct({ttl})).dispatch({RUNTIME}::Cache::dispatch)"
                ))
            }
            engine::CACHE_INTERCEPTOR => Ok(format!(
                "Factory::new({RUNTIME}::CacheInterceptor::construct)"
            )),
            other => Err(format!(
                "{} has no class `{other}` to create",
                self.specifier()
            )),
        }
    }

    fn rust_enhancer(
        &self,
        name: &str,
        kind: Kind,
        instance: &dyn Fn(&str) -> String,
    ) -> Result<String, String> {
        if name != "CacheInterceptor" || kind != Kind::Interceptor {
            return Err(format!(
                "`{name}` of {} is no such enhancer",
                self.specifier()
            ));
        }
        Ok(format!(
            "{RUNTIME}::interceptor({})",
            instance(&format!("{RUNTIME}::CacheInterceptor"))
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(method: &str, options: serde_json::Value) -> PackageModule {
        PackageModule {
            specifier: "@nestjs/cache-manager".to_owned(),
            version: "12.0.5".to_owned(),
            export: "CacheModule".to_owned(),
            method: method.to_owned(),
            options,
        }
    }

    #[test]
    fn register_provides_the_cache_and_its_alias_and_is_global_only_when_asked() {
        let shape = CacheManager
            .module(
                &call("register", serde_json::json!({ "ttl": 5000.0 })),
                "m1",
            )
            .unwrap();
        assert!(!shape.global);
        assert_eq!(shape.classes.len(), 1);
        assert_eq!(shape.classes[0].key, "m1:CACHE_MANAGER");
        let factory = CacheManager
            .rust_factory(
                &shape.classes[0].name,
                shape.classes[0].factory.as_ref().unwrap(),
                &serde_json::Value::Null,
            )
            .unwrap();
        assert!(
            factory.contains("Cache::construct(Some(5000.0))"),
            "{factory}"
        );
        assert_eq!(
            shape.exports,
            [
                PackageToken::Name("CACHE_MANAGER".to_owned()),
                PackageToken::Class("Cache".to_owned())
            ]
        );
        let global = CacheManager
            .module(
                &call("register", serde_json::json!({ "isGlobal": true })),
                "m2",
            )
            .unwrap();
        assert!(global.global);
        assert!(
            CacheManager
                .rust_factory(
                    &global.classes[0].name,
                    global.classes[0].factory.as_ref().unwrap(),
                    &serde_json::Value::Null,
                )
                .unwrap()
                .contains("Cache::construct(None)")
        );
    }

    #[test]
    fn other_methods_and_options_are_rejected() {
        let program_free = |module: &PackageModule| parse(module).err();
        assert!(
            program_free(&call("registerAsync", serde_json::json!({})))
                .unwrap()
                .contains("`CacheModule.registerAsync()` is not supported")
        );
        assert!(
            program_free(&call("register", serde_json::json!({ "max": 10 })))
                .unwrap()
                .contains("unknown field `max`")
        );
    }
}
