//! `@nestjs/typeorm`: `TypeOrmModule.forRoot(options)` and `forRootAsync(...)`.
//!
//! Each is `TypeOrmModule` importing the global `TypeOrmCoreModule`, which provides
//! the `DataSource` (made by an async factory over `TYPEORM_MODULE_OPTIONS`) and
//! exports it. Here that is one global module providing and exporting `DataSource`,
//! whose one dependency is the options provider the frontend wrote into the module
//! (`forRoot()`'s object as a `useValue`, `forRootAsync()`'s factory as a
//! `useFactory`, with its `imports`), as for `@nestjs/jwt`. The data source reads the
//! options when it is created (`nest_ultrafast_runtime::packages::typeorm`), with the
//! metadata of the application's entity classes the frontend read from their
//! decorators (factory data `metadata`).
//!
//! `TypeOrmModule.forFeature([User, ...])` is a `TypeOrmModule` providing and exporting
//! `getRepositoryToken(User)` = `'UserRepository'` for each entity, made from the
//! `DataSource` (`dataSource.getRepository(User)`).

use serde::Deserialize;

use nest_ultrafast_lir::packages::typeorm as engine;

use super::{ModuleShape, Package, PackageClass, PackageDep, PackageToken, Provided};
use crate::ir::{PackageModule, Program};

pub struct TypeOrm;

const RUNTIME: &str = "packages::typeorm";

/// `forRoot()` and `forRootAsync()` as `frontend/lib/packages/typeorm.mjs` writes them:
/// the JSON of the entity classes' metadata (besides the options provider);
/// `forFeature()`: the entity classes' names.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    #[serde(default)]
    metadata: Option<String>,
    #[serde(default)]
    entities: Option<Vec<String>>,
}

fn is_root(module: &PackageModule) -> bool {
    matches!(module.method.as_str(), "forRoot" | "forRootAsync")
}

fn parse(module: &PackageModule) -> Result<Options, String> {
    match module.method.as_str() {
        "forRoot" | "forRootAsync" | "forFeature" => serde_json::from_value(module.options.clone())
            .map_err(|error| {
                format!(
                    "the IR's options of `TypeOrmModule.{}()` are invalid: {error}",
                    module.method
                )
            }),
        other => Err(format!("`{}.{other}()` is not supported", module.export)),
    }
}

impl Package for TypeOrm {
    fn specifier(&self) -> &'static str {
        engine::SPECIFIER
    }

    fn versions(&self) -> &'static [&'static str] {
        &[">=12.0.3 <13.0.0"]
    }

    /// Besides the call's own shape: one default data source per application (a second
    /// `forRoot[Async]()` would make a second pool and connection that Nest also
    /// initializes, which is not reproduced).
    fn check(&self, module: &PackageModule, program: &Program) -> Vec<String> {
        let mut problems: Vec<String> = parse(module).err().into_iter().collect();
        let calls: Vec<&PackageModule> = program
            .modules
            .iter()
            .filter_map(|m| m.package.as_ref())
            .filter(|call| call.specifier == engine::SPECIFIER && is_root(call))
            .collect();
        if is_root(module) && calls.len() > 1 && !std::ptr::eq(calls[0], module) {
            problems.push(format!(
                "a second `TypeOrmModule.{}()` is not supported yet: nest-ultrafast reproduces one data source per application",
                module.method
            ));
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

    /// `TypeOrmCoreModule` (`@Global()`): `providers: [TYPEORM_MODULE_OPTIONS,
    /// DataSource]`, `exports: [DataSource]`; the options provider is the module's own
    /// (from the IR).
    fn module(&self, module: &PackageModule, id: &str) -> Result<ModuleShape, String> {
        let options = parse(module)?;
        if !is_root(module) {
            // `forFeature()`: `{ provide: 'UserRepository', useFactory: (dataSource) =>
            // dataSource.getRepository(User), inject: [DataSource] }` for each entity.
            let mut shape = ModuleShape::default();
            for entity in options.entities.unwrap_or_default() {
                let name = format!("{entity}{}", engine::REPOSITORY);
                let key = format!("{id}:{name}");
                if shape.exports.contains(&PackageToken::Name(name.clone())) {
                    continue;
                }
                shape.classes.push(PackageClass {
                    key: key.clone(),
                    name: name.clone(),
                    deps: vec![PackageDep {
                        token: PackageToken::Class(engine::DATA_SOURCE.to_owned()),
                        optional: false,
                    }],
                    factory: Some(serde_json::json!({ "entity": entity })),
                });
                shape
                    .providers
                    .push((PackageToken::Name(name.clone()), Provided::Class(key)));
                shape.exports.push(PackageToken::Name(name));
            }
            return Ok(shape);
        }
        let key = format!("{id}:{}", engine::DATA_SOURCE);
        let data_source = PackageToken::Class(engine::DATA_SOURCE.to_owned());
        Ok(ModuleShape {
            global: true,
            classes: vec![PackageClass {
                key: key.clone(),
                name: engine::DATA_SOURCE.to_owned(),
                deps: vec![PackageDep {
                    token: PackageToken::Name(engine::OPTIONS.to_owned()),
                    optional: false,
                }],
                factory: Some(serde_json::json!({
                    "metadata": options.metadata.unwrap_or_else(|| "{\"entities\":[]}".to_owned())
                })),
            }],
            providers: vec![(data_source.clone(), Provided::Class(key))],
            exports: vec![data_source],
        })
    }

    /// `DataSource`, the token the application injects.
    fn classes(&self) -> Vec<PackageClass> {
        vec![PackageClass {
            key: engine::DATA_SOURCE.to_owned(),
            name: engine::DATA_SOURCE.to_owned(),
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
        let text = |key: &str| {
            factory[key].as_str().map(str::to_owned).ok_or_else(|| {
                format!(
                    "{}: the factory of `{name}` has no `{key}`",
                    engine::SPECIFIER
                )
            })
        };
        if name == engine::DATA_SOURCE {
            Ok(format!("{RUNTIME}::data_source({:?})", text("metadata")?))
        } else if name.ends_with(engine::REPOSITORY) {
            Ok(format!("{RUNTIME}::repository({:?})", text("entity")?))
        } else {
            Err(format!(
                "{} has no class `{name}` to create",
                engine::SPECIFIER
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(method: &str, options: serde_json::Value) -> PackageModule {
        PackageModule {
            specifier: engine::SPECIFIER.to_owned(),
            version: "12.0.3".to_owned(),
            export: "TypeOrmModule".to_owned(),
            method: method.to_owned(),
            options,
        }
    }

    #[test]
    fn a_module_provides_a_global_data_source_over_its_options() {
        let shape = TypeOrm
            .module(&call("forRootAsync", serde_json::json!({})), "m2")
            .unwrap();
        assert!(shape.global);
        assert_eq!(shape.classes[0].key, "m2:DataSource");
        assert_eq!(
            shape.classes[0].deps[0].token,
            PackageToken::Name("TYPEORM_MODULE_OPTIONS".to_owned())
        );
        assert_eq!(
            shape.exports,
            [PackageToken::Class("DataSource".to_owned())]
        );
        assert!(
            parse(&call("forRootAsync", serde_json::json!({ "other": 1 })))
                .err()
                .unwrap()
                .contains("are invalid")
        );
        assert_eq!(
            TypeOrm
                .rust_factory(
                    "DataSource",
                    &serde_json::json!({ "metadata": "{\"entities\":[]}" }),
                    &serde_json::Value::Null
                )
                .unwrap(),
            r#"packages::typeorm::data_source("{\"entities\":[]}")"#
        );
    }

    #[test]
    fn for_feature_provides_a_repository_per_entity() {
        let shape = TypeOrm
            .module(
                &call(
                    "forFeature",
                    serde_json::json!({ "entities": ["User", "Post", "User"] }),
                ),
                "m4",
            )
            .unwrap();
        assert!(!shape.global);
        assert_eq!(shape.classes.len(), 2);
        assert_eq!(shape.classes[0].key, "m4:UserRepository");
        assert_eq!(
            shape.classes[0].deps[0].token,
            PackageToken::Class("DataSource".to_owned())
        );
        assert_eq!(
            shape.exports,
            [
                PackageToken::Name("UserRepository".to_owned()),
                PackageToken::Name("PostRepository".to_owned())
            ]
        );
        assert_eq!(
            TypeOrm
                .rust_factory(
                    "UserRepository",
                    &serde_json::json!({ "entity": "User" }),
                    &serde_json::Value::Null
                )
                .unwrap(),
            r#"packages::typeorm::repository("User")"#
        );
    }
}
