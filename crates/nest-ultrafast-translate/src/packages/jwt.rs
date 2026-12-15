//! `@nestjs/jwt`: `JwtModule.register(options)`, `JwtModule.registerAsync(...)` and
//! `JwtModule` imported by itself.
//!
//! Each is a module that provides and exports `JwtService`, whose one dependency is
//! `@Optional() @Inject(JWT_MODULE_OPTIONS)`. The options provider is the application's
//! own value: the frontend writes `register()`'s object as a `useValue` and
//! `registerAsync()`'s factory as a `useFactory` provider of the module, and the
//! module's `imports`, so the core lowers them like the application's. Only `global` is
//! the package's (`{ global }`, as the frontend read it). The service reads the options
//! on each call (`nest_ultrafast_runtime::packages::jwt`).

use serde::Deserialize;

use nest_ultrafast_lir::packages::{self as lir, jwt as engine};

use super::{ModuleShape, Package, PackageClass, PackageDep, PackageToken, Provided};
use crate::ir::{PackageModule, Program};

pub struct Jwt;

const RUNTIME: &str = "packages::jwt";

/// `register()` and `registerAsync()` as `frontend/lib/packages/jwt.mjs` writes them.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Options {
    global: bool,
}

fn parse(module: &PackageModule) -> Result<Options, String> {
    match module.method.as_str() {
        "register" | "registerAsync" => {
            serde_json::from_value(module.options.clone()).map_err(|error| {
                format!(
                    "the IR's options of `JwtModule.{}()` are invalid: {error}",
                    module.method
                )
            })
        }
        "" if module.options == serde_json::json!({}) => Ok(Options::default()),
        other => Err(format!("`{}.{other}()` is not supported", module.export)),
    }
}

impl Package for Jwt {
    fn specifier(&self) -> &'static str {
        engine::SPECIFIER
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

    /// `{ module: JwtModule, global, providers: [JwtService, JWT_MODULE_OPTIONS],
    /// exports: [JwtService] }`: the options provider is the module's own (from the IR).
    fn module(&self, module: &PackageModule, id: &str) -> Result<ModuleShape, String> {
        let options = parse(module)?;
        let key = format!("{id}:{}", engine::SERVICE);
        let service = PackageToken::Class(engine::SERVICE.to_owned());
        Ok(ModuleShape {
            global: options.global,
            classes: vec![PackageClass {
                key: key.clone(),
                name: engine::SERVICE.to_owned(),
                deps: vec![PackageDep {
                    token: PackageToken::Name(engine::OPTIONS.to_owned()),
                    optional: true,
                }],
                factory: Some(lir::no_data()),
            }],
            providers: vec![(service.clone(), Provided::Class(key))],
            exports: vec![service],
        })
    }

    /// `JwtService`, the token the application injects.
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
        _factory: &serde_json::Value,
        _data: &serde_json::Value,
    ) -> Result<String, String> {
        if name != engine::SERVICE {
            return Err(format!(
                "{} has no class `{name}` to create",
                engine::SPECIFIER
            ));
        }
        Ok(format!("{RUNTIME}::service()"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(method: &str, options: serde_json::Value) -> PackageModule {
        PackageModule {
            specifier: engine::SPECIFIER.to_owned(),
            version: "12.0.5".to_owned(),
            export: "JwtModule".to_owned(),
            method: method.to_owned(),
            options,
        }
    }

    #[test]
    fn a_module_provides_a_service_over_its_options() {
        let shape = Jwt
            .module(
                &call("registerAsync", serde_json::json!({ "global": true })),
                "m3",
            )
            .unwrap();
        assert!(shape.global);
        assert_eq!(shape.classes[0].key, "m3:JwtService");
        assert_eq!(
            shape.classes[0].deps[0].token,
            PackageToken::Name("JWT_MODULE_OPTIONS".to_owned())
        );
        assert!(shape.classes[0].deps[0].optional);
        assert_eq!(
            shape.exports,
            [PackageToken::Class("JwtService".to_owned())]
        );
        assert!(
            !Jwt.module(&call("", serde_json::json!({})), "m4")
                .unwrap()
                .global
        );
        assert!(
            parse(&call(
                "register",
                serde_json::json!({ "global": true, "secret": "x" })
            ))
            .err()
            .unwrap()
            .contains("unknown field `secret`")
        );
        assert_eq!(
            Jwt.rust_factory("JwtService", &lir::no_data(), &serde_json::Value::Null)
                .unwrap(),
            "packages::jwt::service()"
        );
    }
}
