//! QuickJS (QuickJS-ng through rquickjs): a small C interpreter, no JIT.

use crate::host;
use rquickjs::function::Args;
use rquickjs::promise::PromiseState;
use rquickjs::{Array, CatchResultExt, Context, Ctx, Function, Object, Runtime, Type, Value};
use serde_json::Value as Json;

pub const NAME: &str = "quickjs";

pub struct Engine {
    _runtime: Runtime,
    context: Context,
    json: bool,
}

impl Engine {
    pub fn new(prelude: &str, bundle: &str) -> Result<Engine, String> {
        let runtime = Runtime::new().map_err(|e| e.to_string())?;
        let context = Context::full(&runtime).map_err(|e| e.to_string())?;
        context.with(|ctx| -> Result<(), String> {
            let g = ctx.globals();
            let e = |e: rquickjs::Error| e.to_string();
            g.set(
                "__host_random",
                Function::new(ctx.clone(), host::random).map_err(e)?,
            )
            .map_err(e)?;
            g.set(
                "__host_set_header",
                Function::new(ctx.clone(), host::set_header).map_err(e)?,
            )
            .map_err(e)?;
            g.set(
                "__host_get_header",
                Function::new(ctx.clone(), |name: String| host::get_header(&name)).map_err(e)?,
            )
            .map_err(e)?;
            g.set(
                "__host_remove_header",
                Function::new(ctx.clone(), |name: String| host::remove_header(&name)).map_err(e)?,
            )
            .map_err(e)?;
            if host::host_crypto() {
                g.set(
                    "__host_hmac",
                    Function::new(ctx.clone(), host::hmac).map_err(e)?,
                )
                .map_err(e)?;
            }
            for (file, source) in [("prelude.js", prelude), ("bundle.js", bundle)] {
                ctx.eval::<(), _>(source)
                    .catch(&ctx)
                    .map_err(|e| format!("{file}: {e}"))?;
            }
            Ok(())
        })?;
        Ok(Engine {
            _runtime: runtime,
            context,
            json: host::json_boundary(),
        })
    }

    pub fn call(&mut self, name: &str, args: &[Json]) -> Result<Json, String> {
        self.context.with(|ctx| -> Result<Json, String> {
            let spike: Object = ctx.globals().get("spike").map_err(|e| e.to_string())?;
            let f: Function = spike.get(name).map_err(|e| e.to_string())?;
            let mut a = Args::new(ctx.clone(), args.len());
            a.this(spike.clone()).map_err(|e| e.to_string())?;
            for arg in args {
                let v = if self.json {
                    ctx.json_parse(arg.to_string())
                } else {
                    to_js(&ctx, arg)
                };
                a.push_arg(v.map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            }
            let value: Value = f.call_arg(a).catch(&ctx).map_err(|e| e.to_string())?;
            // Jobs the call queued (then() chains, the setTimeout shim) run now.
            let _ = ctx.drain_jobs();
            if let Some(promise) = value.as_promise().cloned() {
                return match promise.state() {
                    PromiseState::Resolved => {
                        let v: Value = promise.result().unwrap().map_err(|e| e.to_string())?;
                        Ok(self.out(&ctx, &v))
                    }
                    PromiseState::Rejected => {
                        let e = promise
                            .result::<Value>()
                            .unwrap()
                            .catch(&ctx)
                            .err()
                            .map(|e| e.to_string());
                        Err(e.unwrap_or_else(|| "rejected".into()))
                    }
                    PromiseState::Pending => Err("promise still pending".into()),
                };
            }
            Ok(self.out(&ctx, &value))
        })
    }

    fn out<'js>(&self, ctx: &Ctx<'js>, value: &Value<'js>) -> Json {
        if !self.json {
            return to_json(value);
        }
        match ctx.json_stringify(value.clone()) {
            Ok(Some(text)) => text
                .to_string()
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or(Json::Null),
            _ => Json::Null,
        }
    }
}

fn to_js<'js>(ctx: &Ctx<'js>, json: &Json) -> rquickjs::Result<Value<'js>> {
    Ok(match json {
        Json::Null => Value::new_null(ctx.clone()),
        Json::Bool(b) => Value::new_bool(ctx.clone(), *b),
        Json::Number(n) => match n.as_i64() {
            Some(i) if i32::try_from(i).is_ok() => Value::new_int(ctx.clone(), i as i32),
            _ => Value::new_float(ctx.clone(), n.as_f64().unwrap_or(f64::NAN)),
        },
        Json::String(s) => rquickjs::String::from_str(ctx.clone(), s)?.into_value(),
        Json::Array(items) => {
            let array = Array::new(ctx.clone())?;
            for (i, item) in items.iter().enumerate() {
                array.set(i, to_js(ctx, item)?)?;
            }
            array.into_value()
        }
        Json::Object(map) => {
            let object = Object::new(ctx.clone())?;
            for (k, v) in map {
                object.set(k.as_str(), to_js(ctx, v)?)?;
            }
            object.into_value()
        }
    })
}

/// A JavaScript value as `JSON.stringify` would see it (no toJSON, no cycles: enough here).
fn to_json(value: &Value) -> Json {
    convert(value).unwrap_or(Json::Null)
}

fn convert(value: &Value) -> Option<Json> {
    Some(match value.type_of() {
        Type::Null => Json::Null,
        Type::Bool => Json::Bool(value.as_bool()?),
        Type::Int => Json::from(value.as_int()?),
        Type::Float => crate::number(value.as_float()?),
        Type::String => Json::String(value.as_string()?.to_string().ok()?),
        Type::Array => {
            let array = value.as_array()?;
            Json::Array(
                (0..array.len())
                    .map(|i| {
                        array
                            .get::<Value>(i)
                            .ok()
                            .and_then(|v| convert(&v))
                            .unwrap_or(Json::Null)
                    })
                    .collect(),
            )
        }
        Type::Object | Type::Exception => {
            let object = value.as_object()?;
            let mut map = serde_json::Map::new();
            for prop in object.props::<String, Value>() {
                let (k, v) = prop.ok()?;
                if let Some(v) = convert(&v) {
                    map.insert(k, v);
                }
            }
            Json::Object(map)
        }
        // undefined, functions, symbols: dropped from objects, null in arrays.
        _ => return None,
    })
}
