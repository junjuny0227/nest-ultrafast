//! Server-side views: `app.setBaseViewsDir()`, `app.setViewEngine('hbs')` and
//! `@Render(name)`, as Express 5 renders them (`res.render()`, `app.render()` and
//! `lib/view.js`). The template engine is a package ([`crate::packages::hbs`]).
//!
//! Views are files of the running process, read on every request as hbs reads them:
//! the binary holds none, and a deployment ships its views directory beside it as it
//! ships the files of `app.useStaticAssets()`. Under `NODE_ENV=production` Express
//! turns `view cache` on: a view is looked up and compiled once.

use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
};

use crate::{
    Thrown, Value, env,
    js::{self, JsString, Object, path},
    packages::{FsPath, hbs},
    releases,
};

/// What a directory of `app.setBaseViewsDir()` is relative to ([`FsPath`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base {
    /// The application's directory.
    App,
    /// `process.cwd()` when the call runs.
    Cwd,
    /// The path as the application wrote it, which Express resolves against
    /// `process.cwd()` when it looks a view up.
    Given,
}

impl Base {
    /// `path` relative to it.
    pub(crate) fn path(self, path: &str) -> FsPath {
        match self {
            Base::App => FsPath::app(path),
            Base::Cwd | Base::Given => FsPath::cwd(path),
        }
    }
}

/// Express's settings `views` and `view engine`.
#[derive(Debug, Default)]
struct Views {
    /// `None`: Express's default, `path.resolve('views')`.
    dirs: Option<Vec<String>>,
    /// `views` is an array (also of one directory).
    list: bool,
    /// `view engine` is `hbs`.
    engine: bool,
    /// `app.cache`: the files of the views looked up, by name.
    cache: Option<HashMap<String, String>>,
}

static VIEWS: Mutex<Views> = Mutex::new(Views {
    dirs: None,
    list: false,
    engine: false,
    cache: None,
});

fn with<T>(f: impl FnOnce(&mut Views) -> T) -> T {
    f(&mut VIEWS.lock().unwrap_or_else(PoisonError::into_inner))
}

/// `app.setBaseViewsDir(dirs)`: a path, or an array of them (`list`).
pub fn set_dirs(dirs: &[(Base, &str)], list: bool) {
    let dirs = dirs
        .iter()
        .map(|(base, path)| match base {
            Base::App => FsPath::app(path).resolve(),
            Base::Cwd => FsPath::cwd(path).resolve(),
            Base::Given => (*path).to_owned(),
        })
        .collect();
    with(|views| {
        views.dirs = Some(dirs);
        views.list = list;
    });
}

/// `app.setViewEngine('hbs')`
pub fn set_engine() {
    with(|views| views.engine = true);
}

/// `res.render(name, data)` of what a handler with `@Render(name)` returned: the HTML
/// `res.send()` gets, or the error Nest's exception filter answers.
pub(crate) fn render(name: &str, data: &Value) -> Result<JsString, Thrown> {
    let mut options = options(data)?;
    let cache_key = JsString::from("cache");
    // `renderOptions.cache == null`: the `view cache` setting.
    let cache = match options.get(&cache_key) {
        Some(value) if !value.is_nullish() => value.truthy(),
        _ => {
            let enabled = env::var("NODE_ENV").as_deref() == Some("production");
            // Without the setting `app.enabled()` is `Boolean(undefined)`.
            options.set(cache_key, Value::Bool(enabled));
            enabled
        }
    };
    let (dirs, list, engine, found) = with(|views| {
        let found = cache
            .then(|| views.cache.as_ref()?.get(name).cloned())
            .flatten();
        (views.dirs.clone(), views.list, views.engine, found)
    });
    let dirs = dirs.unwrap_or_else(|| vec![FsPath::cwd("views").resolve()]);
    let file = match found {
        Some(file) => file,
        None => {
            let file = lookup(name, &dirs, list, engine)?;
            if cache {
                with(|views| {
                    views
                        .cache
                        .get_or_insert_default()
                        .insert(name.to_owned(), file.clone())
                });
            }
            file
        }
    };
    hbs::express(&file, options, cache, &dirs)
}

/// The render options: `{ ...app.locals, ...res.locals, ...data }`, of which the
/// application sets only `data` (`app.locals` holds `settings`, `res.locals` nothing).
fn options(data: &Value) -> Result<Object, Thrown> {
    let mut options = Object::new();
    match data {
        // `options || {}`
        value if !value.truthy() => {}
        Value::Array(items) => {
            if !releases::get().render_copies {
                return Err(Thrown::unsupported(
                    "an array as a view's data below @nestjs/platform-express 12.5.0, which leaves `_locals` on it"
                        .to_owned(),
                ));
            }
            for (i, item) in items.borrow().iter().enumerate() {
                options.set(JsString::from(i.to_string().as_str()), item.clone());
            }
        }
        Value::Object(object) => {
            {
                let object = object.borrow();
                if object.function().is_some() || !object.own_properties_known() {
                    return Err(Thrown::unsupported(
                        "a function or an object of a built-in class as a view's data".to_owned(),
                    ));
                }
                for (key, value) in object.entries() {
                    // The spread copies `_locals` too; Express's own replaces it first.
                    if !key.eq_str("_locals") {
                        options.set(key.clone(), value.clone());
                    }
                }
            }
            // `opts._locals = res.locals` on the handler's own object.
            if !releases::get().render_copies {
                object.borrow().set(
                    JsString::from("_locals"),
                    Value::from_object(Object::with_null_prototype()),
                );
            }
        }
        Value::Promise(_) | Value::Observable(_) => {
            return Err(Thrown::unsupported(
                "a promise or an Observable as a view's data".to_owned(),
            ));
        }
        other => {
            let kind = match other {
                Value::String(_) => "string",
                Value::Number(_) => "number",
                _ => "boolean",
            };
            return Err(Thrown::error(format!(
                "TypeError: Cannot create property '_locals' on {kind} '{}'",
                other.to_js_string()?.to_string_lossy()
            )));
        }
    }
    Ok(options)
}

/// `new View(name, { defaultEngine, root, engines }).path`, or `app.render()`'s error.
fn lookup(name: &str, dirs: &[String], list: bool, engine: bool) -> Result<String, Thrown> {
    let given = path::extname(name);
    let mut file = name.to_owned();
    match (given, engine) {
        ("", false) => {
            return Err(Thrown::exact_error(
                "Error: No default engine was specified and no extension was provided.",
            ));
        }
        ("", true) => file.push_str(".hbs"),
        (".hbs", _) => {}
        (other, _) => {
            return Err(Thrown::unsupported(format!(
                "the view `{name}`, whose extension `{other}` names another view engine,"
            )));
        }
    }
    let cwd = FsPath::cwd("").resolve();
    for root in dirs {
        let full = path::resolve(&cwd, &[root, &file]);
        let (dir, base) = (path::dirname(&full), path::basename(&full, None));
        let candidates = [
            path::join(&[&dir, &base]),
            path::join(&[&dir, &path::basename(&base, Some(".hbs")), "index.hbs"]),
        ];
        for candidate in candidates {
            if std::fs::metadata(&candidate).is_ok_and(|stat| stat.is_file()) {
                return Ok(candidate);
            }
        }
    }
    let place = match dirs {
        [first @ .., last] if !first.is_empty() => {
            format!("directories \"{}\" or \"{last}\"", first.join("\", \""))
        }
        _ => format!("directory \"{}\"", dirs.join(",")),
    };
    let error = Thrown::exact_error(format!(
        "Error: Failed to lookup view \"{name}\" in views {place}"
    ));
    Err(error.showing("view", shown_view(name, dirs, list, engine)))
}

/// `util.inspect(view)` as Nest's logger prints the error's `view` property.
fn shown_view(name: &str, dirs: &[String], list: bool, engine: bool) -> String {
    let quoted = |text: &str| js::inspect::inspect(&Value::str(text)).to_string_lossy();
    let root = match dirs {
        [one] if !list => quoted(one),
        many => {
            let items: Vec<String> = many
                .iter()
                .map(|dir| format!("      {}", quoted(dir)))
                .collect();
            format!("[\n{}\n    ]", items.join(",\n"))
        }
    };
    let engine = if engine { "'hbs'" } else { "undefined" };
    format!(
        "View {{\n    defaultEngine: {engine},\n    ext: '.hbs',\n    name: {},\n    root: {root},\n    engine: [Function: bound middleware],\n    path: undefined\n  }}",
        quoted(name)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A template changed since the build to a form the port does not have: a refusal
    /// that names the file and the line, never other HTML.
    #[test]
    fn a_view_changed_to_a_form_outside_the_subset_is_refused() {
        let dir = std::env::temp_dir().join(format!("nest-ultrafast-views-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let root = dir.to_string_lossy().into_owned();
        set_dirs(&[(Base::Given, &root)], false);
        set_engine();
        let data = Value::object(vec![("a", Value::str("<x>"))]);
        std::fs::write(dir.join("page.hbs"), "1 {{a}}\n").unwrap();
        assert_eq!(
            render("page", &data).unwrap().to_string_lossy(),
            "1 &lt;x&gt;\n"
        );
        std::fs::write(dir.join("page.hbs"), "1 {{a}}\n2 {{> nav}}\n").unwrap();
        assert_eq!(
            render("page", &data).unwrap_err().report(),
            format!(
                "nest-ultrafast does not support the view `{root}/page.hbs` with a partial (`{{{{> name}}}}`) (line 2) yet"
            )
        );
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            render("page", &data).unwrap_err().text().unwrap(),
            format!("Error: Failed to lookup view \"page\" in views directory \"{root}\"")
        );
    }
}
