//! `@nestjs/throttler`: `ThrottlerModule.forRoot(options)` and
//! `ThrottlerModule.forRootAsync({ imports, inject, useFactory })`.
//!
//! Each is a global module that provides `THROTTLER:MODULE_OPTIONS` and the storage
//! (`ThrottlerStorage`: the in-memory `ThrottlerStorageService`, whose one dependency is
//! the options) and exports both. The options provider is the application's own value:
//! the frontend writes `forRoot()`'s argument as a `useValue` and `forRootAsync()`'s
//! factory as a `useFactory` provider of the module, and its `imports`, so the core
//! lowers them like the application's. `ThrottlerGuard` is no class of the package
//! here: the frontend writes it (and an application class that extends it) as a class
//! of the application whose methods call the package's runtime support
//! (`nest_ultrafast_runtime::packages::throttler`), with the dependencies Nest injects
//! into it (`THROTTLER:MODULE_OPTIONS`, `ThrottlerStorage`, `Reflector`).

use nest_ultrafast_lir::packages::{self as lir, throttler as engine};

use super::{
    ModuleShape, Package, PackageClass, PackageDep, PackageToken, Provided, version_matches,
};
use crate::ir::{PackageModule, Program};

pub struct Throttler;

const RUNTIME: &str = "packages::throttler";

/// The releases whose storage lifts an expired block before recording the hit.
const RESET_BEFORE_HIT: &str = ">=6.8.0 <7.0.0";

fn parse(module: &PackageModule) -> Result<(), String> {
    match module.method.as_str() {
        "forRoot" | "forRootAsync" if module.options == serde_json::json!({}) => Ok(()),
        "forRoot" | "forRootAsync" => Err(format!(
            "the IR's options of `ThrottlerModule.{}()` are invalid: {}",
            module.method, module.options
        )),
        other => Err(format!("`{}.{other}()` is not supported", module.export)),
    }
}

impl Package for Throttler {
    fn specifier(&self) -> &'static str {
        engine::SPECIFIER
    }

    fn versions(&self) -> &'static [&'static str] {
        &[">=6.6.0 <7.0.0"]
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

    /// `{ global: true, module: ThrottlerModule, providers: [THROTTLER:MODULE_OPTIONS,
    /// ThrottlerStorageProvider], exports: [the same] }`: the options provider is the
    /// module's own (from the IR).
    fn module(&self, module: &PackageModule, id: &str) -> Result<ModuleShape, String> {
        parse(module)?;
        let key = format!("{id}:{}", engine::STORAGE_SERVICE);
        let storage = PackageToken::Class(engine::STORAGE.to_owned());
        let options = PackageToken::Name(engine::OPTIONS.to_owned());
        Ok(ModuleShape {
            global: true,
            classes: vec![PackageClass {
                key: key.clone(),
                name: engine::STORAGE_SERVICE.to_owned(),
                // `ThrottlerStorageProvider`: `useFactory(options)`, `inject:
                // [THROTTLER_OPTIONS]`.
                deps: vec![PackageDep {
                    token: options.clone(),
                    optional: false,
                }],
                factory: Some(lir::write(&engine::Storage {
                    reset_before_hit: version_matches(RESET_BEFORE_HIT, &module.version),
                })),
            }],
            providers: vec![(storage.clone(), Provided::Class(key))],
            exports: vec![options, storage],
        })
    }

    /// `ThrottlerStorage`, the token `ThrottlerGuard` injects (a symbol: Nest's messages
    /// show it as `Symbol(ThrottlerStorage)`).
    fn classes(&self) -> Vec<PackageClass> {
        vec![PackageClass {
            key: engine::STORAGE.to_owned(),
            name: format!("Symbol({})", engine::STORAGE),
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
        if name != engine::STORAGE_SERVICE {
            return Err(format!(
                "{} has no class `{name}` to create",
                engine::SPECIFIER
            ));
        }
        let storage: engine::Storage = lir::read(factory, "the storage of `ThrottlerModule`")?;
        Ok(format!(
            "Factory::new(|_| {RUNTIME}::Storage::construct({})).dispatch({RUNTIME}::Storage::dispatch)",
            storage.reset_before_hit
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(method: &str, version: &str) -> PackageModule {
        PackageModule {
            specifier: engine::SPECIFIER.to_owned(),
            version: version.to_owned(),
            export: "ThrottlerModule".to_owned(),
            method: method.to_owned(),
            options: serde_json::json!({}),
        }
    }

    #[test]
    fn a_module_provides_and_exports_its_options_and_storage() {
        let shape = Throttler.module(&call("forRoot", "6.8.0"), "m2").unwrap();
        assert!(shape.global);
        assert_eq!(shape.classes[0].key, "m2:ThrottlerStorageService");
        assert_eq!(
            shape.classes[0].deps[0].token,
            PackageToken::Name("THROTTLER:MODULE_OPTIONS".to_owned())
        );
        assert_eq!(
            shape.exports,
            [
                PackageToken::Name("THROTTLER:MODULE_OPTIONS".to_owned()),
                PackageToken::Class("ThrottlerStorage".to_owned())
            ]
        );
        let factory = |version| {
            let shape = Throttler
                .module(&call("forRootAsync", version), "m")
                .unwrap();
            Throttler
                .rust_factory(
                    &shape.classes[0].name,
                    shape.classes[0].factory.as_ref().unwrap(),
                    &serde_json::Value::Null,
                )
                .unwrap()
        };
        assert!(factory("6.8.0").contains("Storage::construct(true)"));
        assert!(factory("6.7.1").contains("Storage::construct(false)"));
        assert!(
            parse(&call("register", "6.8.0"))
                .unwrap_err()
                .contains("`ThrottlerModule.register()` is not supported")
        );
    }
}
