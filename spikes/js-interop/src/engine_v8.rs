//! V8 through the `v8` crate (rusty_v8, Deno's binding): Node's own engine, JIT included,
//! but none of Node: no module loader, no built-ins, no event loop.

use crate::host;
use serde_json::Value as Json;
use std::sync::Once;

pub const NAME: &str = "v8";

static INIT: Once = Once::new();

pub struct Engine {
    // Dropped in this order: the context handle before its isolate.
    context: v8::Global<v8::Context>,
    isolate: v8::OwnedIsolate,
    json: bool,
}

fn arg_string(scope: &mut v8::PinScope, args: &v8::FunctionCallbackArguments, i: i32) -> String {
    args.get(i).to_rust_string_lossy(scope)
}

fn random(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let n = args.get(0).uint32_value(scope).unwrap_or(0) as usize;
    let bytes = host::random(n);
    let array = v8::Array::new(scope, bytes.len() as i32);
    for (i, b) in bytes.into_iter().enumerate() {
        let v = v8::Integer::new(scope, b as i32);
        array.set_index(scope, i as u32, v.into());
    }
    rv.set(array.into());
}

fn set_header(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _rv: v8::ReturnValue<v8::Value>,
) {
    let name = arg_string(scope, &args, 0);
    let value = arg_string(scope, &args, 1);
    host::set_header(name, value);
}

fn get_header(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let name = arg_string(scope, &args, 0);
    match host::get_header(&name) {
        Some(v) => rv.set(v8::String::new(scope, &v).unwrap().into()),
        None => rv.set_undefined(),
    }
}

fn remove_header(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _rv: v8::ReturnValue<v8::Value>,
) {
    let name = arg_string(scope, &args, 0);
    host::remove_header(&name);
}

fn hmac(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let out = host::hmac(
        arg_string(scope, &args, 0),
        arg_string(scope, &args, 1),
        arg_string(scope, &args, 2),
    );
    rv.set(v8::String::new(scope, &out).unwrap().into());
}

fn install(
    scope: &mut v8::PinScope,
    global: v8::Local<v8::Object>,
    name: &str,
    callback: impl v8::MapFnTo<v8::FunctionCallback>,
) {
    let f = v8::Function::new(scope, callback).unwrap();
    let key = v8::String::new(scope, name).unwrap();
    global.set(scope, key.into(), f.into());
}

fn exception(tc: &mut v8::PinnedRef<'_, v8::TryCatch<v8::HandleScope>>) -> String {
    let Some(e) = tc.exception() else {
        return "terminated".into();
    };
    let message = e.to_rust_string_lossy(tc);
    match tc.stack_trace() {
        Some(stack) if stack.is_string() => stack.to_rust_string_lossy(tc),
        _ => message,
    }
}

impl Engine {
    pub fn new(prelude: &str, bundle: &str) -> Result<Engine, String> {
        INIT.call_once(|| {
            let platform = v8::new_default_platform(0, false).make_shared();
            v8::V8::initialize_platform(platform);
            v8::V8::initialize();
        });
        let mut isolate = v8::Isolate::new(Default::default());
        let context = {
            v8::scope!(let hs, &mut isolate);
            let context = v8::Context::new(hs, Default::default());
            let scope = &mut v8::ContextScope::new(hs, context);
            let global = context.global(scope);
            install(scope, global, "__host_random", random);
            install(scope, global, "__host_set_header", set_header);
            install(scope, global, "__host_get_header", get_header);
            install(scope, global, "__host_remove_header", remove_header);
            if host::host_crypto() {
                install(scope, global, "__host_hmac", hmac);
            }
            for (file, source) in [("prelude.js", prelude), ("bundle.js", bundle)] {
                v8::tc_scope!(let tc, scope);
                let code = v8::String::new(tc, source).ok_or("source too large")?;
                let Some(script) = v8::Script::compile(tc, code, None) else {
                    return Err(format!("{file}: {}", exception(tc)));
                };
                if script.run(tc).is_none() {
                    return Err(format!("{file}: {}", exception(tc)));
                }
                tc.perform_microtask_checkpoint();
            }
            v8::Global::new(scope, context)
        };
        Ok(Engine {
            context,
            isolate,
            json: host::json_boundary(),
        })
    }

    pub fn call(&mut self, name: &str, args: &[Json]) -> Result<Json, String> {
        v8::scope_with_context!(let scope, &mut self.isolate, &self.context);
        v8::tc_scope!(let tc, scope);
        let global = tc.get_current_context().global(tc);
        let key = v8::String::new(tc, "spike").unwrap();
        let spike: v8::Local<v8::Object> = global
            .get(tc, key.into())
            .and_then(|v| v.try_into().ok())
            .ok_or("no spike")?;
        let key = v8::String::new(tc, name).unwrap();
        let f: v8::Local<v8::Function> = spike
            .get(tc, key.into())
            .and_then(|v| v.try_into().ok())
            .ok_or_else(|| format!("spike.{name} is not a function"))?;
        let json = self.json;
        let mut argv: Vec<v8::Local<v8::Value>> = Vec::with_capacity(args.len());
        for a in args {
            argv.push(if json {
                let text = v8::String::new(tc, &a.to_string()).unwrap();
                v8::json::parse(tc, text).ok_or("JSON.parse")?
            } else {
                to_v8(tc, a)
            });
        }
        let Some(value) = f.call(tc, spike.into(), &argv) else {
            return Err(exception(tc));
        };
        // Jobs the call queued (then() chains, the setTimeout shim) run now.
        tc.perform_microtask_checkpoint();
        if let Ok(promise) = v8::Local::<v8::Promise>::try_from(value) {
            return match promise.state() {
                v8::PromiseState::Fulfilled => {
                    let result = promise.result(tc);
                    Ok(out(tc, result, json))
                }
                v8::PromiseState::Rejected => {
                    let e = promise.result(tc);
                    let stack = v8::String::new(tc, "stack").unwrap();
                    let text = e
                        .to_object(tc)
                        .and_then(|o| o.get(tc, stack.into()))
                        .filter(|s| s.is_string())
                        .unwrap_or(e);
                    Err(text.to_rust_string_lossy(tc))
                }
                v8::PromiseState::Pending => Err("promise still pending".into()),
            };
        }
        Ok(out(tc, value, json))
    }
}

fn out(scope: &mut v8::PinScope, value: v8::Local<v8::Value>, json: bool) -> Json {
    if !json {
        return to_json(scope, value);
    }
    v8::json::stringify(scope, value)
        .and_then(|s| serde_json::from_str(&s.to_rust_string_lossy(scope)).ok())
        .unwrap_or(Json::Null)
}

fn to_v8<'s>(scope: &mut v8::PinScope<'s, '_>, json: &Json) -> v8::Local<'s, v8::Value> {
    match json {
        Json::Null => v8::null(scope).into(),
        Json::Bool(b) => v8::Boolean::new(scope, *b).into(),
        Json::Number(n) => match n.as_i64() {
            Some(i) if i32::try_from(i).is_ok() => v8::Integer::new(scope, i as i32).into(),
            _ => v8::Number::new(scope, n.as_f64().unwrap_or(f64::NAN)).into(),
        },
        Json::String(s) => v8::String::new(scope, s).unwrap().into(),
        Json::Array(items) => {
            let array = v8::Array::new(scope, items.len() as i32);
            for (i, item) in items.iter().enumerate() {
                let v = to_v8(scope, item);
                array.set_index(scope, i as u32, v);
            }
            array.into()
        }
        Json::Object(map) => {
            let object = v8::Object::new(scope);
            for (k, v) in map {
                let key = v8::String::new(scope, k).unwrap();
                let v = to_v8(scope, v);
                object.set(scope, key.into(), v);
            }
            object.into()
        }
    }
}

/// A JavaScript value as `JSON.stringify` would see it (no toJSON, no cycles: enough here).
fn to_json(scope: &mut v8::PinScope, value: v8::Local<v8::Value>) -> Json {
    convert(scope, value).unwrap_or(Json::Null)
}

fn convert(scope: &mut v8::PinScope, value: v8::Local<v8::Value>) -> Option<Json> {
    if value.is_undefined() || value.is_function() || value.is_symbol() {
        return None;
    }
    Some(if value.is_null() {
        Json::Null
    } else if value.is_boolean() {
        Json::Bool(value.boolean_value(scope))
    } else if value.is_number() {
        crate::number(value.number_value(scope)?)
    } else if value.is_string() {
        Json::String(value.to_rust_string_lossy(scope))
    } else if let Ok(array) = v8::Local::<v8::Array>::try_from(value) {
        let mut out = Vec::with_capacity(array.length() as usize);
        for i in 0..array.length() {
            let item = array.get_index(scope, i)?;
            out.push(convert(scope, item).unwrap_or(Json::Null));
        }
        Json::Array(out)
    } else {
        let object = value.to_object(scope)?;
        let names = object.get_own_property_names(scope, Default::default())?;
        let mut map = serde_json::Map::new();
        for i in 0..names.length() {
            let key = names.get_index(scope, i)?;
            let v = object.get(scope, key)?;
            if let Some(v) = convert(scope, v) {
                map.insert(key.to_rust_string_lossy(scope), v);
            }
        }
        Json::Object(map)
    })
}
