//! `@nestjs/platform-express`'s file uploads: `MulterModule.register(options)`,
//! `MulterModule.registerAsync(...)`, `MulterModule` by itself, and the interceptor
//! classes `FileInterceptor()` and the others make, one per call.
//!
//! The module provides and exports `MULTER_MODULE_OPTIONS`: the application's own value
//! (the frontend writes `register()`'s object as a `useValue` and `registerAsync()`'s
//! factory as a `useFactory` provider of the module), so the core lowers it like the
//! application's; `MulterModule` by itself is `@Module({})`. Each interceptor class is
//! created by Nest in the module of the controller that uses it, with that module's
//! `@Optional() @Inject(MULTER_MODULE_OPTIONS)`, and reads the options then
//! (`nest_ultrafast_runtime::packages::multer`).

use nest_ultrafast_lir::packages::{self as lir, multer as engine};

use super::{Kind, ModuleShape, Package, PackageClass, PackageDep, PackageToken};
use crate::ir::{PackageModule, Program};

pub struct Multer;

const RUNTIME: &str = "packages::multer";

fn check_call(module: &PackageModule) -> Result<(), String> {
    match module.method.as_str() {
        "register" | "registerAsync" | "" if module.options == serde_json::json!({}) => Ok(()),
        "register" | "registerAsync" | "" => Err(format!(
            "the IR's options of `MulterModule.{}()` are invalid: {}",
            module.method, module.options
        )),
        other => Err(format!("`{}.{other}()` is not supported", module.export)),
    }
}

/// A limit as a Rust expression of `packages::multer::Limit`.
fn rust_limit(value: &serde_json::Value) -> Result<String, String> {
    Ok(match value {
        serde_json::Value::Null => format!("{RUNTIME}::Limit::Null"),
        serde_json::Value::Number(n) => {
            let n = n.as_f64().ok_or("a limit out of range")?;
            format!("{RUNTIME}::Limit::Number({n:?})")
        }
        serde_json::Value::String(s) => match s.as_str() {
            "undefined" => format!("{RUNTIME}::Limit::Undefined"),
            "NaN" => format!("{RUNTIME}::Limit::Number(f64::NAN)"),
            "Infinity" => format!("{RUNTIME}::Limit::Number(f64::INFINITY)"),
            "-Infinity" => format!("{RUNTIME}::Limit::Number(f64::NEG_INFINITY)"),
            other => return Err(format!("`{other}` is no limit")),
        },
        other => return Err(format!("`{other}` is no limit")),
    })
}

/// A literal option as a Rust expression of `Option<Value>`.
fn rust_option(value: &Option<serde_json::Value>) -> Result<String, String> {
    Ok(match value {
        None => "None".to_owned(),
        Some(serde_json::Value::Null) => "Some(Value::Null)".to_owned(),
        Some(serde_json::Value::Bool(b)) => format!("Some(Value::Bool({b}))"),
        Some(serde_json::Value::Number(n)) => {
            format!(
                "Some(Value::Number({:?}))",
                n.as_f64().ok_or("out of range")?
            )
        }
        Some(serde_json::Value::String(s)) => format!("Some(Value::str({s:?}))"),
        Some(other) => return Err(format!("`{other}` is no literal option")),
    })
}

fn rust_max(max: &Option<f64>) -> String {
    match max {
        Some(n) => format!("Some({n:?})"),
        None => "None".to_owned(),
    }
}

impl Package for Multer {
    fn specifier(&self) -> &'static str {
        engine::SPECIFIER
    }

    fn versions(&self) -> &'static [&'static str] {
        &[">=12.5.0 <13.0.0"]
    }

    fn check(&self, module: &PackageModule, _program: &Program) -> Vec<String> {
        check_call(module).err().into_iter().collect()
    }

    fn layers(
        &self,
        _module: &PackageModule,
        _program: &Program,
    ) -> Result<Option<serde_json::Value>, String> {
        Ok(None)
    }

    /// `register()`/`registerAsync()`: `{ module: MulterModule, providers:
    /// [MULTER_MODULE_OPTIONS, MULTER_MODULE_ID], exports: [MULTER_MODULE_OPTIONS] }`,
    /// the options provider the module's own (from the IR); `MULTER_MODULE_ID` (a random
    /// string nothing reads) is left out. `MulterModule` by itself provides nothing.
    fn module(&self, module: &PackageModule, _id: &str) -> Result<ModuleShape, String> {
        check_call(module)?;
        if module.method.is_empty() {
            return Ok(ModuleShape::default());
        }
        Ok(ModuleShape {
            global: false,
            classes: Vec::new(),
            providers: Vec::new(),
            exports: vec![PackageToken::Name(engine::OPTIONS.to_owned())],
        })
    }

    fn program_classes(&self, program: &Program) -> Result<Vec<PackageClass>, String> {
        let mut classes = Vec::new();
        for (name, options) in super::enhancers_made(program, engine::SPECIFIER) {
            let interceptor: engine::Interceptor = lir::read(options, "an interceptor of multer")?;
            classes.push(PackageClass {
                key: name.to_owned(),
                name: engine::INTERCEPTOR.to_owned(),
                // `constructor(@Optional() @Inject(MULTER_MODULE_OPTIONS) options = {})`
                deps: vec![PackageDep {
                    token: PackageToken::Name(engine::OPTIONS.to_owned()),
                    optional: true,
                }],
                factory: Some(lir::write(&interceptor)),
            });
        }
        Ok(classes)
    }

    fn rust_factory(
        &self,
        name: &str,
        factory: &serde_json::Value,
        _data: &serde_json::Value,
    ) -> Result<String, String> {
        if name != engine::INTERCEPTOR {
            return Err(format!(
                "{} has no class `{name}` to create",
                engine::SPECIFIER
            ));
        }
        let interceptor: engine::Interceptor = lir::read(factory, "an interceptor of multer")?;
        let accept = match &interceptor.accept {
            engine::Accept::Single { name } => format!("{RUNTIME}::Accept::single({name:?})"),
            engine::Accept::Array { name, max_count } => format!(
                "{RUNTIME}::Accept::array({name:?}, {})",
                rust_max(max_count)
            ),
            engine::Accept::Fields { fields } => format!(
                "{RUNTIME}::Accept::fields(&[{}])",
                fields
                    .iter()
                    .map(|(name, max)| format!("({name:?}, {})", rust_max(max)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            engine::Accept::None => format!("{RUNTIME}::Accept::None"),
            engine::Accept::Any => format!("{RUNTIME}::Accept::Any"),
        };
        let local = &interceptor.local;
        let limits = match &local.limits {
            None => "None".to_owned(),
            Some(None) => "Some(None)".to_owned(),
            Some(Some(entries)) => format!(
                "Some(Some(&[{}]))",
                entries
                    .iter()
                    .map(|(key, value)| Ok(format!("({key:?}, {})", rust_limit(value)?)))
                    .collect::<Result<Vec<_>, String>>()?
                    .join(", ")
            ),
        };
        let given = format!(
            "{RUNTIME}::Given::new({limits}, {}, {}, {})",
            rust_option(&local.preserve_path)?,
            rust_option(&local.def_param_charset)?,
            rust_option(&local.def_charset)?,
        );
        let release = format!(
            "{RUNTIME}::Release {{ from_12_6_1: {}, from_12_7_0: {} }}",
            interceptor.release.from_12_6_1, interceptor.release.from_12_7_0
        );
        Ok(format!(
            "{{ let local = {given}; let accept = {accept}; Factory::new(move |deps| {RUNTIME}::Interceptor::construct(deps, &local, &accept, {release})) }}"
        ))
    }

    fn rust_enhancer(
        &self,
        name: &str,
        kind: Kind,
        instance: &dyn Fn(&str) -> String,
    ) -> Result<String, String> {
        if kind != Kind::Interceptor {
            return Err(format!(
                "`{name}` of {} is an interceptor",
                self.specifier()
            ));
        }
        Ok(format!(
            "{RUNTIME}::interceptor({})",
            instance(&format!("{RUNTIME}::Interceptor"))
        ))
    }
}
