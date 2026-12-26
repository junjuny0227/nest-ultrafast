//! hbs 4.4 (`hbs.__express`) on handlebars 4.7.10: the view engine behind
//! `app.setViewEngine('hbs')`, for templates of a closed subset of Handlebars
//! ([`template`]).
//!
//! [`express`] is hbs's `middleware(filename, options, cb)`: the view, then the layout
//! (`layout` of the view's data, else `layout.hbs` of the views directories when there is
//! one) with the view as `body`. Files are read on every render, and kept only when
//! `options.cache` is true (Express's `view cache`). [`Template::render`] is what
//! Handlebars' compiled template does with hbs's options (`allowProtoMethodsByDefault`,
//! `allowProtoPropertiesByDefault`): a value a built-in prototype would give (a function
//! Handlebars calls) is a refusal, never `undefined`.
//!
//! @fastify/view calls Handlebars itself, with none of that ([`Template::render_direct`],
//! used by [`crate::fastify`]): only own properties are read, and every name is data.

mod template;

use std::{
    collections::HashMap,
    io,
    sync::{Arc, Mutex, PoisonError},
};

use template::{Data, Helper, Node, Path, Program};
pub use template::{Refused, Template};

use crate::{
    Thrown,
    js::{self, JsString, Object, Value, path},
    packages::serve_static::send::fs_error,
    releases,
};

/// The compiled templates hbs keeps, by file name.
static CACHE: Mutex<Option<HashMap<String, Arc<Template>>>> = Mutex::new(None);

fn cached(file: &str) -> Option<Arc<Template>> {
    let cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    cache.as_ref()?.get(file).cloned()
}

fn keep(file: &str, template: &Arc<Template>) {
    let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    cache
        .get_or_insert_default()
        .insert(file.to_owned(), Arc::clone(template));
}

/// `hbs.__express(filename, options, cb)`: `options` are the merged render options (without
/// Express's own `settings` and `_locals`, which a template may not read), `cache` its
/// `options.cache`, `views` the `views` setting.
pub fn express(
    file: &str,
    options: Object,
    cache: bool,
    views: &[String],
) -> Result<JsString, Thrown> {
    let own = |key: &str| options.get(&JsString::from(key)).cloned();
    let layout = own("layout").unwrap_or(Value::Undefined);
    if let Some(settings) = own("settings") {
        // `options.settings['view options']` and `options.settings.views` of the data.
        if settings.is_object() {
            return Err(Thrown::unsupported(
                "a view's data with an object as `settings`, which replaces Express's settings for hbs"
                    .to_owned(),
            ));
        }
        if matches!(layout, Value::Undefined) || layout.truthy() {
            if !releases::get().view_settings_checked {
                // `options.settings.views`, then `path.join(undefined, ...)`.
                return Err(match settings {
                    Value::Undefined | Value::Null => js::TypeError(format!(
                        "Cannot read properties of {} (reading 'views')",
                        settings.to_js_string()?
                    ))
                    .into(),
                    _ => js::node::invalid_arg_type(
                        "\"path\" argument",
                        "of type string",
                        &Value::Undefined,
                    ),
                });
            }
            return Err(Thrown::exact_error(
                "Error: hbs: unable to resolve the views directory for layout lookup. A \
                 \"settings\" property in the data passed to res.render overwrites the \
                 reserved \"settings\" value Express provides to view engines. Rename \
                 the conflicting property (reserved render-data keys include \
                 \"settings\", \"cache\", \"layout\" and \"_locals\").",
            ));
        }
    }
    let locals = Value::from_object(options);
    let view = || -> Result<JsString, Thrown> {
        let template = match cached(file) {
            Some(template) => template,
            None => load(file, &read(file).map_err(|e| unreadable(file, &e))?, cache)?,
        };
        run(file, &template, &locals)
    };
    if !matches!(layout, Value::Undefined) && !layout.truthy() {
        return view();
    }
    let name = match &layout {
        Value::Undefined => "layout".to_owned(),
        Value::String(name) => name.to_string_lossy(),
        _ => {
            return Err(Thrown::unsupported(
                "a view's `layout` that is no string (Node's `path.join()` throws for it)"
                    .to_owned(),
            ));
        }
    };
    let layouts: Vec<String> = views
        .iter()
        .map(|dir| {
            let mut layout = path::join(&[dir, &name]);
            if path::extname(&layout).is_empty() {
                layout.push_str(path::extname(file));
            }
            layout
        })
        .collect();
    let found = match layouts.iter().find(|layout| cached(layout).is_some()) {
        Some(layout) => Some((layout, None)),
        None => {
            let mut found = None;
            for (i, layout_file) in layouts.iter().enumerate() {
                match read(layout_file) {
                    Ok(source) => {
                        found = Some((layout_file, Some(source)));
                        break;
                    }
                    // Only a layout the data names must exist.
                    Err(error) if layout.truthy() && i + 1 == layouts.len() => {
                        return Err(unreadable(layout_file, &error));
                    }
                    Err(_) => {}
                }
            }
            found
        }
    };
    let Some((layout_file, source)) = found else {
        return view();
    };
    let body = view()?;
    if let Value::Object(locals) = &locals {
        locals
            .borrow()
            .set(JsString::from("body"), Value::String(body));
    }
    let template = match (cached(layout_file), source) {
        (Some(template), None) => template,
        (_, source) => load(layout_file, &source.unwrap_or_default(), cache)?,
    };
    run(layout_file, &template, &locals)
}

/// `fs.readFile(file, 'utf8')`
fn read(file: &str) -> io::Result<String> {
    std::fs::read(file).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// The error of `fs.readFile()`, which has no stack: `util.inspect` puts it in brackets.
fn unreadable(file: &str, error: &io::Error) -> Thrown {
    match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied => {
            fs_error(error, "open", Some(file))
        }
        _ => Thrown::unsupported(format!("reading the view `{file}` ({error})")),
    }
}

fn load(file: &str, source: &str, cache: bool) -> Result<Arc<Template>, Thrown> {
    let template = Template::parse(source).map_err(|Refused { line, what }| {
        Thrown::unsupported(format!("the view `{file}` with {what} (line {line})"))
    })?;
    let template = Arc::new(template);
    if cache {
        keep(file, &template);
    }
    Ok(template)
}

/// `template(locals, handlebarsOpts)`. The errors it can throw are V8's (a value that
/// has no text), which are never printed as exact, with the file before their message
/// (`prependFilenameToError`).
fn run(file: &str, template: &Template, locals: &Value) -> Result<JsString, Thrown> {
    template.render(locals).map_err(|thrown| match thrown {
        Thrown::Unsupported(what) => Thrown::Unsupported(format!("{what} in the view `{file}`")),
        Thrown::Error(error) => {
            let (class, message) = error.text().split_once(": ").unwrap_or(("Error", ""));
            Thrown::error(format!("{class}: {file}: {message}"))
        }
        other => other,
    })
}

/// What `@index` and the others give inside an `{{#each}}`.
#[derive(Clone)]
struct Frame {
    key: Value,
    index: usize,
    last: bool,
}

struct Renderer<'a> {
    /// The render options, whose `settings` and `_locals` are Express's.
    root: &'a Value,
    /// Handlebars without hbs: its default runtime options.
    direct: bool,
    /// `container.nullContext`: `this` of a helper whose context is `null` or `undefined`.
    null_context: Value,
}

impl Template {
    /// The compiled template called with `locals` (an object).
    pub fn render(&self, locals: &Value) -> Result<JsString, Thrown> {
        self.render_as(locals, false)
    }

    /// `handlebars.compile(source)(data)`: a property that is not the object's own reads as
    /// `undefined`, and the first read of each such name writes Handlebars' notice.
    pub fn render_direct(&self, data: &Value) -> Result<JsString, Thrown> {
        self.render_as(data, true)
    }

    fn render_as(&self, locals: &Value, direct: bool) -> Result<JsString, Thrown> {
        let renderer = Renderer {
            root: locals,
            direct,
            null_context: Value::from_object(Object::new()),
        };
        let out = renderer.program(&self.program, locals, std::slice::from_ref(locals), None)?;
        // `'' + templateSpec.main(...)`
        text(&out)
    }
}

/// `'' + value`
fn text(value: &Value) -> Result<JsString, Thrown> {
    match js::add(&Value::str(""), value)? {
        Value::String(text) => Ok(text),
        other => Ok(other.to_js_string()?),
    }
}

impl Renderer<'_> {
    /// `depths` are the contexts `../` reaches from `depths[1]` on; `depths[0]` is the
    /// context, or one it equals (`==`). They are read only where `program.depths`.
    ///
    /// The compiled program is `return a + b + ...`, so the raw values (`{{{a}}}{{{b}}}`)
    /// before the first text are added as JavaScript adds them: `1` and `2` give `3`.
    fn program(
        &self,
        program: &Program,
        context: &Value,
        depths: &[Value],
        frame: Option<&Frame>,
    ) -> Result<Value, Thrown> {
        let child = |inner: &Program, to: &Value, frame: Option<&Frame>| {
            if program.depths {
                self.child(inner, to, depths, frame)
            } else {
                self.program(inner, to, &[], frame)
            }
        };
        let mut out: Option<Value> = None;
        for node in &program.body {
            let value = match node {
                Node::Comment(_) => continue,
                Node::Content(content) if content.value.is_empty() => continue,
                Node::Content(content) => Value::str(&content.value),
                Node::Mustache { path, escaped, .. } => {
                    let value = self.path(path, context, depths, frame)?;
                    if value.is_nullish() {
                        Value::str("")
                    } else if *escaped {
                        Value::String(self.escaped(&value)?)
                    } else {
                        value
                    }
                }
                Node::Block(block) => {
                    let value = self.path(&block.param, context, depths, frame)?;
                    // `depth0 != null ? depth0 : container.nullContext`
                    let this = if context.is_nullish() {
                        &self.null_context
                    } else {
                        context
                    };
                    let inverse = |program: &Option<Program>| match program {
                        Some(inner) => child(inner, this, frame),
                        None => Ok(Value::str("")),
                    };
                    let empty = !value.truthy()
                        || matches!(&value, Value::Array(items) if items.borrow().is_empty());
                    match (block.helper, empty) {
                        (Helper::If, false) | (Helper::Unless, true) => {
                            child(&block.program, this, frame)?
                        }
                        (Helper::If, true) | (Helper::Unless, false) => inverse(&block.inverse)?,
                        (Helper::Each, _) => {
                            let items = self.items(&value)?;
                            if items.is_empty() {
                                inverse(&block.inverse)?
                            } else {
                                let count = items.len();
                                let mut joined = Value::str("");
                                for (index, (key, item)) in items.into_iter().enumerate() {
                                    let frame = Frame {
                                        key,
                                        index,
                                        last: index + 1 == count,
                                    };
                                    let one = child(&block.program, &item, Some(&frame))?;
                                    joined = js::add(&joined, &one)?;
                                }
                                joined
                            }
                        }
                    }
                }
            };
            out = Some(match out {
                None => value,
                Some(before) => js::add(&before, &value)?,
            });
        }
        Ok(out.unwrap_or_else(|| Value::str("")))
    }

    /// `Utils.escapeExpression(value)` of a value that is not nullish.
    fn escaped(&self, value: &Value) -> Result<JsString, Thrown> {
        if let Value::Object(object) = value {
            // Node's own objects have none; the rest is read as a view reads it.
            let node = object.borrow().node().is_some();
            let to_html = if node {
                Value::Undefined
            } else {
                js::get(value, "toHTML")?
            };
            if to_html.as_function().is_some() {
                return Err(Thrown::unsupported(
                    "a function in a view's data (Handlebars calls it)".to_owned(),
                ));
            }
            if to_html.truthy() && !releases::get().to_html_checked {
                return Err(js::TypeError("string.toHTML is not a function".to_owned()).into());
            }
        }
        Ok(escape(&text(value)?))
    }

    /// `wrapProgram`'s `prog(context)` with `depths`: a context other than the last one
    /// (`!=`) is a new depth.
    fn child(
        &self,
        program: &Program,
        context: &Value,
        depths: &[Value],
        frame: Option<&Frame>,
    ) -> Result<Value, Thrown> {
        let same = loosely_equal(context, &depths[0])?
            || (context.strict_equals(&self.null_context) && matches!(depths[0], Value::Null));
        if same {
            return self.program(program, context, depths, frame);
        }
        let mut inner = Vec::with_capacity(depths.len() + 1);
        inner.push(context.clone());
        inner.extend_from_slice(depths);
        self.program(program, context, &inner, frame)
    }

    /// The keys and values `each` runs its block for.
    fn items(&self, value: &Value) -> Result<Vec<(Value, Value)>, Thrown> {
        Ok(match value {
            Value::Array(items) => items
                .borrow()
                .iter()
                .enumerate()
                .map(|(i, item)| (Value::Number(i as f64), item.clone()))
                .collect(),
            Value::Object(object) => {
                if !self.direct && value.strict_equals(self.root) {
                    return Err(Thrown::unsupported(
                        "`{{#each}}` over all of a view's data, which has Express's settings"
                            .to_owned(),
                    ));
                }
                let object = object.borrow();
                if !object.own_properties_known()
                    || object.function().is_some()
                    || object.collection().is_some()
                    || object.cursor().is_some()
                {
                    return Err(Thrown::unsupported(
                        "`{{#each}}` over an object of a built-in class".to_owned(),
                    ));
                }
                object
                    .entries()
                    .map(|(key, item)| (Value::String(key.clone()), item.clone()))
                    .collect()
            }
            Value::Observable(_) => {
                return Err(Thrown::unsupported(
                    "`{{#each}}` over an Observable".to_owned(),
                ));
            }
            _ => Vec::new(),
        })
    }

    fn path(
        &self,
        path: &Path,
        context: &Value,
        depths: &[Value],
        frame: Option<&Frame>,
    ) -> Result<Value, Thrown> {
        let value = match path {
            Path::Data(data) => match (data, frame) {
                (_, None) => Value::Undefined,
                (Data::Index, Some(frame)) => Value::Number(frame.index as f64),
                (Data::Key, Some(frame)) => frame.key.clone(),
                (Data::First, Some(frame)) => Value::Bool(frame.index == 0),
                (Data::Last, Some(frame)) => Value::Bool(frame.last),
            },
            Path::Context { depth, parts } => {
                let mut value = match depth {
                    0 => context.clone(),
                    _ => depths.get(*depth).cloned().unwrap_or(Value::Undefined),
                };
                for name in parts {
                    if value.is_nullish() {
                        break;
                    }
                    value = self.property(&value, name)?;
                }
                value
            }
        };
        if matches!(&value, Value::Object(object) if object.borrow().function().is_some()) {
            return Err(Thrown::unsupported(
                "a function in a view's data (Handlebars calls it)".to_owned(),
            ));
        }
        Ok(value)
    }

    /// `container.lookupProperty(parent, name)` with Handlebars' own options.
    fn own_property(&self, parent: &Value, name: &JsString) -> Result<Value, Thrown> {
        let inherited = |names: &[&str]| names.iter().any(|n| name.eq_str(n));
        let found = match parent {
            Value::Object(object) => {
                let object = object.borrow();
                if let Some(own) = object.get(name) {
                    return Ok(own.clone());
                }
                let modelled = object.is_plain()
                    || object.class().is_some()
                    || object.class_name().is_some()
                    || (object.collection().is_some()
                        && (name.eq_str("size") || !inherited(COLLECTION_NAMES)));
                if !modelled {
                    return Err(Thrown::unsupported(format!(
                        "a view reading `{name}` of an object of a built-in class"
                    )));
                }
                drop(object);
                !js::get(parent, &name.to_string_lossy())?.is_nullish()
            }
            Value::String(_) if inherited(STRING_NAMES) => true,
            Value::Array(_) if inherited(ARRAY_NAMES) => true,
            Value::Number(_) if inherited(NUMBER_NAMES) => true,
            Value::Promise(_) | Value::Observable(_) => {
                return Err(Thrown::unsupported(format!(
                    "a view reading `{name}` of a promise or an Observable"
                )));
            }
            _ => return Ok(parent.get(name)?),
        };
        if found {
            denied(name);
        }
        Ok(Value::Undefined)
    }

    /// `container.lookupProperty(parent, name)` with hbs's options.
    fn property(&self, parent: &Value, name: &JsString) -> Result<Value, Thrown> {
        if self.direct {
            return self.own_property(parent, name);
        }
        let refuse = |what: &str| {
            Err(Thrown::unsupported(format!(
                "a view reading `{name}` of {what} (its prototype's, which hbs lets it read)"
            )))
        };
        let inherited = |names: &[&str]| names.iter().any(|n| name.eq_str(n));
        match parent {
            Value::Object(object) => {
                let object = object.borrow();
                if let Some(own) = object.get(name) {
                    return Ok(own.clone());
                }
                if parent.strict_equals(self.root)
                    && (name.eq_str("settings") || name.eq_str("_locals"))
                {
                    return Err(Thrown::unsupported(format!(
                        "a view reading `{name}`, which Express puts in every view's data"
                    )));
                }
                if object.is_plain() || object.class().is_some() || object.class_name().is_some() {
                    drop(object);
                    return js::get(parent, &name.to_string_lossy());
                }
                if object.collection().is_some() && name.eq_str("size") {
                    drop(object);
                    return js::get(parent, "size");
                }
                Err(Thrown::unsupported(format!(
                    "a view reading `{name}` of an object of a built-in class"
                )))
            }
            Value::String(_) if inherited(STRING_NAMES) => refuse("a string"),
            Value::Array(_) if inherited(ARRAY_NAMES) => refuse("an array"),
            Value::Number(_) if inherited(NUMBER_NAMES) => refuse("a number"),
            Value::Promise(_) | Value::Observable(_) => refuse("a promise or an Observable"),
            _ => Ok(parent.get(name)?),
        }
    }
}

/// What `Map` and `Set` instances inherit from their prototypes, but for `size`.
const COLLECTION_NAMES: &[&str] = &[
    "add",
    "clear",
    "delete",
    "difference",
    "entries",
    "forEach",
    "get",
    "getOrInsert",
    "getOrInsertComputed",
    "has",
    "intersection",
    "isDisjointFrom",
    "isSubsetOf",
    "isSupersetOf",
    "keys",
    "set",
    "symmetricDifference",
    "union",
    "values",
];

/// `logUnexpecedPropertyAccessOnce(name)`: once per name while the process runs.
fn denied(name: &JsString) {
    static LOGGED: Mutex<Vec<JsString>> = Mutex::new(Vec::new());
    let mut logged = LOGGED.lock().unwrap_or_else(PoisonError::into_inner);
    if !logged.contains(name) {
        logged.push(name.clone());
        eprintln!(
            "Handlebars: Access has been denied to resolve the property \"{name}\" because it is not an \"own property\" of its parent.\nYou can add a runtime option to disable the check or this warning:\nSee https://handlebarsjs.com/api-reference/runtime-options.html#options-to-control-prototype-access for details"
        );
    }
}

/// `a == b`
fn loosely_equal(a: &Value, b: &Value) -> Result<bool, Thrown> {
    let primitive = |value: &Value| -> Result<Value, Thrown> { Ok(value.to_primitive()?) };
    Ok(match (a, b) {
        _ if a.is_nullish() || b.is_nullish() => a.is_nullish() && b.is_nullish(),
        _ if a.is_object() && b.is_object() => a.strict_equals(b),
        (Value::String(a), Value::String(b)) => a == b,
        // `ToPrimitive` of the object, which can itself throw, then the primitives.
        _ if a.is_object() => loosely_equal(&primitive(a)?, b)?,
        _ if b.is_object() => loosely_equal(a, &primitive(b)?)?,
        _ => a.to_number()? == b.to_number()?,
    })
}

/// `Utils.escapeExpression` of a string.
fn escape(text: &JsString) -> JsString {
    let mut out = JsString::new();
    for &unit in text.units() {
        match u8::try_from(unit) {
            Ok(b'&') => out.push_str("&amp;"),
            Ok(b'<') => out.push_str("&lt;"),
            Ok(b'>') => out.push_str("&gt;"),
            Ok(b'"') => out.push_str("&quot;"),
            Ok(b'\'') => out.push_str("&#x27;"),
            Ok(b'`') => out.push_str("&#x60;"),
            Ok(b'=') => out.push_str("&#x3D;"),
            _ => out.push_unit(unit),
        }
    }
    out
}

// What the built-in prototypes have besides `Object.prototype`'s names and `length`
// (Node 26; `tests/hbs.rs` compares them).
pub const STRING_NAMES: &[&str] = &[
    "anchor",
    "at",
    "big",
    "blink",
    "bold",
    "charAt",
    "charCodeAt",
    "codePointAt",
    "concat",
    "endsWith",
    "fixed",
    "fontcolor",
    "fontsize",
    "includes",
    "indexOf",
    "isWellFormed",
    "italics",
    "lastIndexOf",
    "link",
    "localeCompare",
    "match",
    "matchAll",
    "normalize",
    "padEnd",
    "padStart",
    "repeat",
    "replace",
    "replaceAll",
    "search",
    "slice",
    "small",
    "split",
    "startsWith",
    "strike",
    "sub",
    "substr",
    "substring",
    "sup",
    "toLocaleLowerCase",
    "toLocaleUpperCase",
    "toLowerCase",
    "toUpperCase",
    "toWellFormed",
    "trim",
    "trimEnd",
    "trimLeft",
    "trimRight",
    "trimStart",
];
pub const ARRAY_NAMES: &[&str] = &[
    "at",
    "concat",
    "copyWithin",
    "entries",
    "every",
    "fill",
    "filter",
    "find",
    "findIndex",
    "findLast",
    "findLastIndex",
    "flat",
    "flatMap",
    "forEach",
    "includes",
    "indexOf",
    "join",
    "keys",
    "lastIndexOf",
    "map",
    "pop",
    "push",
    "reduce",
    "reduceRight",
    "reverse",
    "shift",
    "slice",
    "some",
    "sort",
    "splice",
    "toReversed",
    "toSorted",
    "toSpliced",
    "unshift",
    "values",
    "with",
];
pub const NUMBER_NAMES: &[&str] = &["toExponential", "toFixed", "toPrecision"];
