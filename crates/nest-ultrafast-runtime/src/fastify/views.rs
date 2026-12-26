//! `app.setViewEngine({ engine: { handlebars }, templates })` and `@Render(name)` on
//! Fastify: @fastify/view 10 to 12, which hands a view to Handlebars itself, not to hbs.
//! There is no layout, no file name in an error, and no name with a meaning in the data.
//!
//! A view is read on every request. Under `NODE_ENV=production` its compiled template is
//! kept, in the plugin's cache of 100 entries, two for each view.

use std::{
    io,
    sync::{Arc, Mutex, PoisonError},
};

use crate::{
    env,
    exception::Thrown,
    js::{JsString, Object, Value, path},
    packages::{
        FsPath,
        hbs::{Refused, Template},
        serve_static::send::fs_error,
    },
};

/// `maxCache`
const MAX_CACHE: usize = 100;

pub(crate) struct Views {
    /// `resolve(templates)`
    templates: String,
    /// `NODE_ENV` is `production` when the plugin loads.
    production: bool,
    cache: Mutex<Lru>,
}

impl Views {
    pub(crate) fn new(templates: &FsPath) -> Views {
        Views {
            templates: templates.resolve(),
            production: env::var("NODE_ENV").as_deref() == Some("production"),
            cache: Mutex::default(),
        }
    }

    /// `reply.view(name, data)`: the HTML it sends.
    pub(super) fn render(&self, name: &str, data: &Value) -> Result<JsString, Thrown> {
        let data = context(data)?;
        let page = page(name);
        let file = path::join(&[&self.templates, &page]);
        let template = self.template(name, &page, &file)?;
        template
            .render_direct(&data)
            .map_err(|thrown| match thrown {
                Thrown::Unsupported(what) => {
                    Thrown::Unsupported(format!("{what} in the view `{file}`"))
                }
                other => other,
            })
    }

    /// `getPage()`, then `getTemplate()`: without production what the cache holds is never
    /// used.
    fn template(&self, name: &str, page: &str, file: &str) -> Result<Arc<Template>, Thrown> {
        let cache = || self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        let key = Key::Template(page.to_owned());
        if self.production {
            let mut cache = cache();
            let name = Key::Page(name.to_owned());
            if cache.get(&name).is_none() {
                cache.set(name, None);
            }
            if let Some(Some(template)) = cache.get(&key) {
                return Ok(template);
            }
        }
        let source = std::fs::read(file).map_err(|error| unreadable(&error, file))?;
        let template = Template::parse(&String::from_utf8_lossy(&source)).map_err(
            |Refused { line, what }| {
                Thrown::unsupported(format!("the view `{file}` with {what} (line {line})"))
            },
        )?;
        let template = Arc::new(template);
        if self.production {
            cache().set(key, Some(Arc::clone(&template)));
        }
        Ok(template)
    }
}

/// `getPage(page, 'hbs')`: the view's own extension, whatever it is, else `.hbs`.
fn page(name: &str) -> String {
    let own = path::extname(name);
    let extension = if own.is_empty() { ".hbs" } else { own };
    let file = format!("{}{extension}", path::basename(name, Some(own)));
    path::join(&[&path::dirname(name), &file])
}

/// The error of `readFile()` of `node:fs/promises`.
fn unreadable(error: &io::Error, file: &str) -> Thrown {
    if error.kind() != io::ErrorKind::IsADirectory {
        return fs_error(error, "open", Some(file));
    }
    // Opened, then not read: an error with a JavaScript stack.
    Thrown::exact_error("Error: EISDIR: illegal operation on a directory, read")
        .showing("errno", format!("-{}", error.raw_os_error().unwrap_or(0)))
        .showing("code", "'EISDIR'".to_owned())
        .showing("syscall", "'read'".to_owned())
}

/// `Object.assign({}, defaultContext, reply.locals, data)`, of which the application sets
/// only `data`: its own properties.
fn context(data: &Value) -> Result<Value, Thrown> {
    let mut context = Object::new();
    match data {
        Value::Array(items) => {
            for (i, item) in items.borrow().iter().enumerate() {
                context.set(JsString::from(i.to_string().as_str()), item.clone());
            }
        }
        Value::String(text) => {
            for (i, unit) in text.units().iter().enumerate() {
                let unit = JsString::from_units(vec![*unit]);
                context.set(JsString::from(i.to_string().as_str()), Value::String(unit));
            }
        }
        Value::Object(object) => {
            let object = object.borrow();
            if object.collection().is_none()
                && (object.function().is_some() || !object.own_properties_known())
            {
                return Err(Thrown::unsupported(
                    "a function or an object of a built-in class as a view's data".to_owned(),
                ));
            }
            for (key, value) in object.entries() {
                if !key.eq_str("__proto__") {
                    context.set(key.clone(), value.clone());
                } else if value.is_object() || matches!(value, Value::Null) {
                    // An assignment to it sets the prototype.
                    return Err(Thrown::unsupported(
                        "an own `__proto__` key in a view's data".to_owned(),
                    ));
                }
            }
        }
        Value::Promise(_) | Value::Observable(_) => {
            return Err(Thrown::unsupported(
                "a promise or an Observable as a view's data".to_owned(),
            ));
        }
        _ => {}
    }
    Ok(Value::from_object(context))
}

#[derive(PartialEq)]
enum Key {
    /// `getPage-<name>-hbs`: the file of a view's name.
    Page(String),
    /// `view|<file>`: a compiled template.
    Template(String),
}

/// `LruMap` of toad-cache, the least recently used entry first.
#[derive(Default)]
struct Lru(Vec<(Key, Option<Arc<Template>>)>);

impl Lru {
    fn get(&mut self, key: &Key) -> Option<Option<Arc<Template>>> {
        let at = self.0.iter().position(|(k, _)| k == key)?;
        self.0[at..].rotate_left(1);
        self.0.last().map(|(_, value)| value.clone())
    }

    fn set(&mut self, key: Key, value: Option<Arc<Template>>) {
        if let Some(at) = self.0.iter().position(|(k, _)| *k == key) {
            self.0.remove(at);
        } else if self.0.len() == MAX_CACHE {
            self.0.remove(0);
        }
        self.0.push((key, value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_of_a_name() {
        for (name, file) in [
            ("index", "index.hbs"),
            ("index.hbs", "index.hbs"),
            ("page.html", "page.html"),
            ("a.b", "a.b"),
            ("sub/page", "sub/page.hbs"),
            ("./sub/page.hbs", "sub/page.hbs"),
            ("/sub/page.hbs", "/sub/page.hbs"),
            ("../outside.hbs", "../outside.hbs"),
            ("sub/", "sub.hbs"),
            (".hbs", ".hbs.hbs"),
        ] {
            assert_eq!(page(name), file, "{name}");
        }
    }

    /// @fastify/view keeps two entries for each view: the first of 50 is still there, a
    /// 51st takes its place.
    #[test]
    fn a_hundred_entries() {
        let view = |cache: &mut Lru, name: &str| {
            let page = Key::Page(name.to_owned());
            if cache.get(&page).is_none() {
                cache.set(page, None);
            }
            let kept = cache.get(&Key::Template(name.to_owned())).is_some();
            if !kept {
                cache.set(Key::Template(name.to_owned()), None);
            }
            kept
        };
        for (others, kept) in [(49, true), (50, false)] {
            let mut cache = Lru::default();
            assert!(!view(&mut cache, "first"));
            for i in 0..others {
                assert!(!view(&mut cache, &format!("other-{i}")));
            }
            assert_eq!(view(&mut cache, "first"), kept, "{others}");
        }
    }
}
