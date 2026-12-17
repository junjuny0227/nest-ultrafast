//! `@nestjs/platform-express`'s file uploads: the classes `FileInterceptor()` and the
//! others make (`nest_ultrafast_runtime::packages::multer`). `MulterModule`'s options are
//! the application's own provider, lowered like the application's.

use nest_ultrafast_lir::packages::{self as data, multer::*};
use nest_ultrafast_runtime::{
    Value,
    di::Factory,
    packages::multer::{self as runtime, Limit},
};

use super::{Enhancer, InstanceOf, Kind, Package};

pub struct Multer;

/// A limit as the frontend writes it.
fn limit(value: &serde_json::Value) -> Result<Limit, String> {
    Ok(match value {
        serde_json::Value::Null => Limit::Null,
        serde_json::Value::Number(n) => Limit::Number(n.as_f64().ok_or("a limit out of range")?),
        serde_json::Value::String(s) => match s.as_str() {
            "undefined" => Limit::Undefined,
            "NaN" => Limit::Number(f64::NAN),
            "Infinity" => Limit::Number(f64::INFINITY),
            "-Infinity" => Limit::Number(f64::NEG_INFINITY),
            other => return Err(format!("`{other}` is no limit")),
        },
        other => return Err(format!("`{other}` is no limit")),
    })
}

/// A literal option as the frontend writes it.
fn scalar(value: &serde_json::Value) -> Result<Value, String> {
    Ok(match value {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(b) => Value::Bool(*b),
        serde_json::Value::Number(n) => Value::Number(n.as_f64().ok_or("a number out of range")?),
        serde_json::Value::String(s) => Value::str(s),
        other => return Err(format!("`{other}` is no literal option")),
    })
}

fn accept(accept: &Accept) -> runtime::Accept {
    match accept {
        Accept::Single { name } => runtime::Accept::single(name),
        Accept::Array { name, max_count } => runtime::Accept::array(name, *max_count),
        Accept::Fields { fields } => runtime::Accept::fields(
            &fields
                .iter()
                .map(|(name, max)| (name.as_str(), *max))
                .collect::<Vec<_>>(),
        ),
        Accept::None => runtime::Accept::None,
        Accept::Any => runtime::Accept::Any,
    }
}

fn given(local: &Local) -> Result<runtime::Given, String> {
    let limits = match &local.limits {
        None => None,
        Some(None) => Some(None),
        Some(Some(entries)) => Some(Some(
            entries
                .iter()
                .map(|(key, value)| Ok((key.as_str(), limit(value)?)))
                .collect::<Result<Vec<_>, String>>()?,
        )),
    };
    let option = |value: &Option<serde_json::Value>| value.as_ref().map(scalar).transpose();
    Ok(runtime::Given::new(
        limits.as_ref().map(|l| l.as_deref()),
        option(&local.preserve_path)?,
        option(&local.def_param_charset)?,
        option(&local.def_charset)?,
    ))
}

impl Package for Multer {
    fn specifier(&self) -> &'static str {
        SPECIFIER
    }

    fn factory(
        &self,
        name: &str,
        factory: &serde_json::Value,
        _data: &'static serde_json::Value,
    ) -> Result<Factory, String> {
        if name != INTERCEPTOR {
            return Err(format!("{SPECIFIER} has no class `{name}` to create"));
        }
        let interceptor: Interceptor = data::read(factory, "an interceptor of multer")?;
        let local = given(&interceptor.local)?;
        let accept = accept(&interceptor.accept);
        let release = runtime::Release {
            from_12_6_1: interceptor.release.from_12_6_1,
            from_12_7_0: interceptor.release.from_12_7_0,
        };
        Ok(Factory::new(move |deps| {
            runtime::Interceptor::construct(deps, &local, &accept, release)
        }))
    }

    fn enhancer(
        &self,
        name: &str,
        kind: Kind,
        instance: InstanceOf<'_>,
    ) -> Result<Enhancer, String> {
        if kind != Kind::Interceptor {
            return Err(format!("`{name}` of {SPECIFIER} is an interceptor"));
        }
        let interceptor = instance.container.instance::<runtime::Interceptor>(
            instance.module,
            instance.class,
            instance.role,
        );
        Ok(Enhancer::Interceptor(runtime::interceptor(interceptor)))
    }
}
