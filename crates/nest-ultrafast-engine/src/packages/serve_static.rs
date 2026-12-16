//! `@nestjs/serve-static`: what `ServeStaticModule.forRoot()` mounts in `onModuleInit`
//! (`nest_ultrafast_runtime::packages::serve_static`).

use nest_ultrafast_lir::packages::{self as data, serve_static::*};
use nest_ultrafast_runtime::{
    di::Factory,
    middleware::Layer,
    packages::{FsPath as RuntimePath, serve_static as runtime},
};

use super::Package;

pub struct ServeStatic;

impl Package for ServeStatic {
    fn specifier(&self) -> &'static str {
        SPECIFIER
    }

    fn factory(
        &self,
        name: &str,
        _factory: &serde_json::Value,
        _data: &'static serde_json::Value,
    ) -> Result<Factory, String> {
        Err(format!("{SPECIFIER} has no class `{name}` to create"))
    }

    fn layers(&self, config: &serde_json::Value) -> Result<Vec<Box<dyn Layer>>, String> {
        let layers: Layers = data::read(config, "the options of `ServeStaticModule.forRoot()`")?;
        let options = layers.options.into_iter().map(options).collect();
        Ok(runtime::register(options, &layers.global_prefix))
    }
}

/// The runtime's options: what the application gave, the package's defaults otherwise
/// (also for `app.useStaticAssets()`, [`lir::Bootstrap::static_assets`]).
///
/// [`lir::Bootstrap::static_assets`]: nest_ultrafast_lir::Bootstrap::static_assets
pub(crate) fn options(given: Options) -> runtime::Options {
    let defaults = runtime::Options::default();
    runtime::Options {
        root_path: match given.root_path {
            Some(FsPath { base, path }) => match base {
                Base::App => RuntimePath::app(&path),
                Base::Cwd => RuntimePath::cwd(&path),
                Base::Absolute => RuntimePath::absolute(&path),
            },
            None => defaults.root_path,
        },
        serve_root: given.serve_root,
        use_global_prefix: given.use_global_prefix,
        exclude: given.exclude,
        fallthrough: given.fallthrough.unwrap_or(defaults.fallthrough),
        redirect: given.redirect.unwrap_or(defaults.redirect),
        accept_ranges: given.accept_ranges.unwrap_or(defaults.accept_ranges),
        cache_control: given.cache_control.unwrap_or(defaults.cache_control),
        etag: given.etag.unwrap_or(defaults.etag),
        dotfiles: match given.dotfiles {
            Some(Dotfiles::Allow) => runtime::Dotfiles::Allow,
            Some(Dotfiles::Deny) => runtime::Dotfiles::Deny,
            Some(Dotfiles::Ignore) => runtime::Dotfiles::Ignore,
            None => defaults.dotfiles,
        },
        extensions: given.extensions.unwrap_or(defaults.extensions),
        immutable: given.immutable.unwrap_or(defaults.immutable),
        index: given.index.unwrap_or(defaults.index),
        last_modified: given.last_modified.unwrap_or(defaults.last_modified),
        max_age: given.max_age.unwrap_or(defaults.max_age),
    }
}
