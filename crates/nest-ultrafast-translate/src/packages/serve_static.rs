//! `@nestjs/serve-static`: `ServeStaticModule.forRoot(...options)` mounts, for each
//! options object, `express.static`, the `index.html` fallback and the missing-file
//! handler in its module's `onModuleInit`
//! (`nest_ultrafast_runtime::packages::serve_static`).

use serde::Deserialize;

use nest_ultrafast_lir::packages::{self as lir, serve_static as engine};
use nest_ultrafast_runtime::path_pattern::PathPattern;

use super::{Package, rust_str};
use crate::ir::{PackageModule, Program};

pub struct ServeStatic;

/// One options object as `frontend/lib/packages/serve-static.mjs` writes it: only
/// the keys the application gave.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Options {
    root_path: Option<FsPath>,
    serve_root: Option<String>,
    #[serde(default)]
    use_global_prefix: bool,
    #[serde(default)]
    exclude: Vec<String>,
    #[serde(default)]
    serve_static_options: StaticOptions,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StaticOptions {
    fallthrough: Option<bool>,
    redirect: Option<bool>,
    accept_ranges: Option<bool>,
    cache_control: Option<bool>,
    etag: Option<bool>,
    dotfiles: Option<Dotfiles>,
    extensions: Option<Vec<String>>,
    immutable: Option<bool>,
    /// `false` is written as `[]`, a string as a list of one.
    index: Option<Vec<String>>,
    last_modified: Option<bool>,
    max_age: Option<f64>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Dotfiles {
    Allow,
    Deny,
    Ignore,
}

/// A path the application computed, and what it is relative to.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FsPath {
    base: Base,
    path: String,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Base {
    App,
    Cwd,
    Absolute,
}

fn parse(module: &PackageModule) -> Result<Vec<Options>, String> {
    if module.method != "forRoot" {
        return Err(format!(
            "`{}.{}()` is not supported",
            module.export, module.method
        ));
    }
    serde_json::from_value(module.options.clone()).map_err(|error| {
        format!("the IR's options of `ServeStaticModule.forRoot()` are invalid: {error}")
    })
}

/// A path that Express's router mounts literally: `/segment/segment`, without
/// path-to-regexp syntax.
fn is_plain_path(path: &str) -> bool {
    path.strip_prefix('/').is_some_and(|rest| {
        rest.split('/').all(|segment| {
            !segment.is_empty()
                && segment
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._~-".contains(c))
        })
    })
}

fn global_prefix(program: &Program) -> &str {
    program
        .bootstrap
        .global_prefix
        .as_ref()
        .map_or("", |prefix| prefix.prefix.as_str())
}

impl Package for ServeStatic {
    fn specifier(&self) -> &'static str {
        "@nestjs/serve-static"
    }

    fn versions(&self) -> &'static [&'static str] {
        &[">=12.1.1 <13.0.0"]
    }

    fn check(&self, module: &PackageModule, program: &Program) -> Vec<String> {
        let options = match parse(module) {
            Ok(options) => options,
            Err(message) => return vec![message],
        };
        let mut problems = Vec::new();
        let prefix = global_prefix(program);
        for options in &options {
            for path in &options.exclude {
                if let Err(error) = PathPattern::parse(path) {
                    problems.push(format!(
                        "`exclude` entry {path:?} of `ServeStaticModule.forRoot()` is not a path: {error}"
                    ));
                }
            }
            if let Some(serve_root) = &options.serve_root
                && !is_plain_path(serve_root)
            {
                problems.push(format!(
                    "`serveRoot` {serve_root:?} must be a plain path such as '/assets' here"
                ));
            }
            let trimmed = prefix.trim_matches('/');
            if options.use_global_prefix
                && !trimmed.is_empty()
                && !is_plain_path(&format!("/{trimmed}"))
            {
                problems.push(format!(
                    "`useGlobalPrefix` with the global prefix {prefix:?} is not supported yet: only plain prefixes such as 'api' are"
                ));
            }
        }
        problems
    }

    fn layers(
        &self,
        module: &PackageModule,
        program: &Program,
    ) -> Result<Option<serde_json::Value>, String> {
        let options = parse(module)?;
        Ok(Some(lir::write(&engine::Layers {
            options: options.iter().map(engine_options).collect(),
            global_prefix: global_prefix(program).to_owned(),
        })))
    }

    fn rust_factory(
        &self,
        name: &str,
        _factory: &serde_json::Value,
        _data: &serde_json::Value,
    ) -> Result<String, String> {
        Err(format!(
            "{} has no class `{name}` to create",
            self.specifier()
        ))
    }

    fn rust_layers(&self, config: &serde_json::Value) -> Result<String, String> {
        let layers: engine::Layers =
            lir::read(config, "the options of `ServeStaticModule.forRoot()`")?;
        let items: Vec<String> = layers.options.iter().map(options_code).collect();
        Ok(format!(
            "packages::serve_static::register(vec![{}], {})",
            items.join(", "),
            rust_str(&layers.global_prefix)
        ))
    }
}

/// The options as engine data: the same fields, the same defaults left to the runtime.
fn engine_options(options: &Options) -> engine::Options {
    let s = &options.serve_static_options;
    engine::Options {
        root_path: options.root_path.as_ref().map(|root| engine::FsPath {
            base: match root.base {
                Base::App => engine::Base::App,
                Base::Cwd => engine::Base::Cwd,
                Base::Absolute => engine::Base::Absolute,
            },
            path: root.path.clone(),
        }),
        serve_root: options.serve_root.clone(),
        use_global_prefix: options.use_global_prefix,
        exclude: options.exclude.clone(),
        fallthrough: s.fallthrough,
        redirect: s.redirect,
        accept_ranges: s.accept_ranges,
        cache_control: s.cache_control,
        etag: s.etag,
        dotfiles: s.dotfiles.map(|d| match d {
            Dotfiles::Allow => engine::Dotfiles::Allow,
            Dotfiles::Deny => engine::Dotfiles::Deny,
            Dotfiles::Ignore => engine::Dotfiles::Ignore,
        }),
        extensions: s.extensions.clone(),
        immutable: s.immutable,
        index: s.index.clone(),
        last_modified: s.last_modified,
        max_age: s.max_age,
    }
}

/// `app.useStaticAssets()`'s options ([`nest_ultrafast_lir::Bootstrap::static_assets`])
/// as runtime code, every path in full.
pub(crate) fn static_options_code(options: &engine::Options) -> String {
    options_code(options)
        .replace("FsPath::", "nest_ultrafast_runtime::packages::FsPath::")
        .replace(
            "packages::serve_static::",
            "nest_ultrafast_runtime::packages::serve_static::",
        )
}

/// `serve_static::Options { ... }` with the fields the application set.
fn options_code(options: &engine::Options) -> String {
    let mut fields = Vec::new();
    if let Some(root) = &options.root_path {
        let constructor = match root.base {
            engine::Base::App => "app",
            engine::Base::Cwd => "cwd",
            engine::Base::Absolute => "absolute",
        };
        fields.push(format!(
            "root_path: FsPath::{constructor}({})",
            rust_str(&root.path)
        ));
    }
    if let Some(serve_root) = &options.serve_root {
        fields.push(format!(
            "serve_root: Some({}.to_owned())",
            rust_str(serve_root)
        ));
    }
    if options.use_global_prefix {
        fields.push("use_global_prefix: true".to_owned());
    }
    let list = |items: &[String]| {
        let items: Vec<String> = items
            .iter()
            .map(|item| format!("{}.to_owned()", rust_str(item)))
            .collect();
        format!("vec![{}]", items.join(", "))
    };
    if !options.exclude.is_empty() {
        fields.push(format!("exclude: {}", list(&options.exclude)));
    }
    for (name, value) in [
        ("fallthrough", options.fallthrough),
        ("redirect", options.redirect),
        ("accept_ranges", options.accept_ranges),
        ("cache_control", options.cache_control),
        ("etag", options.etag),
        ("immutable", options.immutable),
        ("last_modified", options.last_modified),
    ] {
        if let Some(value) = value {
            fields.push(format!("{name}: {value}"));
        }
    }
    if let Some(dotfiles) = &options.dotfiles {
        fields.push(format!(
            "dotfiles: packages::serve_static::Dotfiles::{dotfiles:?}"
        ));
    }
    if let Some(extensions) = &options.extensions {
        fields.push(format!("extensions: {}", list(extensions)));
    }
    if let Some(index) = &options.index {
        fields.push(format!("index: {}", list(index)));
    }
    if let Some(max_age) = options.max_age {
        fields.push(format!("max_age: {max_age:?}"));
    }
    fields.push("..Default::default()".to_owned());
    format!(
        "packages::serve_static::Options {{ {} }}",
        fields.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module(options: serde_json::Value) -> PackageModule {
        PackageModule {
            specifier: "@nestjs/serve-static".to_owned(),
            version: "12.1.1".to_owned(),
            export: "ServeStaticModule".to_owned(),
            method: "forRoot".to_owned(),
            options,
        }
    }

    #[test]
    fn options_become_runtime_options() {
        let options = parse(&module(serde_json::json!([{
            "rootPath": { "base": "app", "path": "client" },
            "exclude": ["/api/{*test}"],
            "serveStaticOptions": { "fallthrough": false, "index": [], "maxAge": 60000, "dotfiles": "deny" }
        }])))
        .unwrap();
        assert_eq!(
            options_code(&engine_options(&options[0])),
            "packages::serve_static::Options { root_path: FsPath::app(\"client\"), exclude: vec![\"/api/{*test}\".to_owned()], fallthrough: false, dotfiles: packages::serve_static::Dotfiles::Deny, index: vec![], max_age: 60000.0, ..Default::default() }"
        );
    }

    #[test]
    fn unknown_options_break_the_ir_contract() {
        let error = parse(&module(serde_json::json!([{ "setHeaders": true }]))).unwrap_err();
        assert!(error.contains("unknown field `setHeaders`"), "{error}");
    }

    #[test]
    fn plain_paths() {
        assert!(is_plain_path("/assets"));
        assert!(is_plain_path("/api/v1.2/static-files"));
        assert!(!is_plain_path("/assets/"));
        assert!(!is_plain_path("assets"));
        assert!(!is_plain_path("/:id"));
        assert!(!is_plain_path("/a//b"));
    }
}
