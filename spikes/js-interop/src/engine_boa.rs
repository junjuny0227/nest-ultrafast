//! Boa: a JavaScript engine written in Rust, an interpreter (no JIT).

use crate::host;
use boa_engine::builtins::promise::PromiseState;
use boa_engine::object::builtins::{JsArray, JsFunction, JsPromise};
use boa_engine::{Context, JsResult, JsString, JsValue, NativeFunction, Source, js_string};
use serde_json::Value as Json;

pub const NAME: &str = "boa";

pub struct Engine {
    context: Context,
    /// JSON.parse and JSON.stringify, when values cross as JSON text.
    json: Option<(JsFunction, JsFunction)>,
}

fn json_functions(ctx: &mut Context) -> JsResult<(JsFunction, JsFunction)> {
    let json = ctx.global_object().get(js_string!("JSON"), ctx)?;
    let json = json.as_object().expect("JSON").clone();
    let f = |name, ctx: &mut Context| -> JsResult<JsFunction> {
        Ok(json
            .get(name, ctx)?
            .as_object()
            .and_then(|o| JsFunction::from_object(o.clone()))
            .expect("a JSON function"))
    };
    Ok((
        f(js_string!("parse"), ctx)?,
        f(js_string!("stringify"), ctx)?,
    ))
}

fn arg_string(args: &[JsValue], i: usize, ctx: &mut Context) -> JsResult<String> {
    Ok(args
        .get(i)
        .cloned()
        .unwrap_or_default()
        .to_string(ctx)?
        .to_std_string_escaped())
}

fn random(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let n = args.first().cloned().unwrap_or_default().to_u32(ctx)? as usize;
    let bytes = host::random(n).into_iter().map(JsValue::from);
    Ok(JsArray::from_iter(bytes, ctx).into())
}

fn set_header(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    host::set_header(arg_string(args, 0, ctx)?, arg_string(args, 1, ctx)?);
    Ok(JsValue::undefined())
}

fn get_header(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    Ok(match host::get_header(&arg_string(args, 0, ctx)?) {
        Some(v) => JsString::from(v.as_str()).into(),
        None => JsValue::undefined(),
    })
}

fn hmac(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let out = host::hmac(
        arg_string(args, 0, ctx)?,
        arg_string(args, 1, ctx)?,
        arg_string(args, 2, ctx)?,
    );
    Ok(JsString::from(out.as_str()).into())
}

fn remove_header(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    host::remove_header(&arg_string(args, 0, ctx)?);
    Ok(JsValue::undefined())
}

impl Engine {
    pub fn new(prelude: &str, bundle: &str) -> Result<Engine, String> {
        let mut context = Context::default();
        let e = |e: boa_engine::JsError| e.to_string();
        for (name, length, f) in [
            (
                js_string!("__host_random"),
                1,
                random as boa_engine::native_function::NativeFunctionPointer,
            ),
            (js_string!("__host_set_header"), 2, set_header),
            (js_string!("__host_get_header"), 1, get_header),
            (js_string!("__host_remove_header"), 1, remove_header),
        ] {
            context
                .register_global_callable(name, length, NativeFunction::from_fn_ptr(f))
                .map_err(e)?;
        }
        if host::host_crypto() {
            context
                .register_global_callable(
                    js_string!("__host_hmac"),
                    3,
                    NativeFunction::from_fn_ptr(hmac),
                )
                .map_err(e)?;
        }
        for (file, source) in [("prelude.js", prelude), ("bundle.js", bundle)] {
            context
                .eval(Source::from_bytes(source))
                .map_err(|err| format!("{file}: {err}"))?;
            context.run_jobs().map_err(e)?;
        }
        let json = if host::json_boundary() {
            Some(json_functions(&mut context).map_err(e)?)
        } else {
            None
        };
        Ok(Engine { context, json })
    }

    pub fn call(&mut self, name: &str, args: &[Json]) -> Result<Json, String> {
        let ctx = &mut self.context;
        let e = |e: boa_engine::JsError| e.to_string();
        let spike = ctx
            .global_object()
            .get(js_string!("spike"), ctx)
            .map_err(e)?;
        let spike_object = spike.as_object().ok_or("no spike")?.clone();
        let f = spike_object
            .get(JsString::from(name), ctx)
            .map_err(e)?
            .as_object()
            .and_then(|o| JsFunction::from_object(o.clone()))
            .ok_or_else(|| format!("spike.{name} is not a function"))?;
        let js_args = args
            .iter()
            .map(|a| match &self.json {
                Some((parse, _)) => {
                    let text = JsValue::from(JsString::from(a.to_string().as_str()));
                    parse.call(&JsValue::undefined(), &[text], ctx)
                }
                None => JsValue::from_json(a, ctx),
            })
            .collect::<JsResult<Vec<_>>>()
            .map_err(e)?;
        let value = f.call(&spike, &js_args, ctx).map_err(e)?;
        // Jobs the call queued (then() chains, the setTimeout shim) run now.
        ctx.run_jobs().map_err(e)?;
        let value = match value.as_object().map(|o| JsPromise::from_object(o.clone())) {
            Some(Ok(promise)) => match promise.state() {
                PromiseState::Fulfilled(v) => v,
                PromiseState::Rejected(err) => {
                    return Err(err
                        .to_string(ctx)
                        .map(|s| s.to_std_string_escaped())
                        .unwrap_or_else(|_| "rejected".into()));
                }
                PromiseState::Pending => return Err("promise still pending".into()),
            },
            _ => value,
        };
        match &self.json {
            Some((_, stringify)) => {
                let text = stringify
                    .call(&JsValue::undefined(), &[value], ctx)
                    .map_err(e)?;
                Ok(text
                    .as_string()
                    .and_then(|t| serde_json::from_str(&t.to_std_string_escaped()).ok())
                    .unwrap_or(Json::Null))
            }
            None => Ok(value.to_json(ctx).map_err(e)?.unwrap_or(Json::Null)),
        }
    }
}
