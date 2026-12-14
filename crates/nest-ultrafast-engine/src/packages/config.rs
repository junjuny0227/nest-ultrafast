//! `@nestjs/config`: the env files of `ConfigModule.forRoot()`, read before the
//! application starts, and the `ConfigService` of each `forRoot()` and `forFeature()`
//! (`nest_ultrafast_runtime::packages::config`).

use nest_ultrafast_lir::packages::{self as data, config::*};
use nest_ultrafast_runtime::{
    di::Factory,
    packages::{FsPath, config as runtime},
};

use super::Package;

pub struct Config;

/// The runtime's form of `forRoot()`'s environment options.
fn root(root: &Root) -> runtime::Root {
    runtime::Root {
        env_files: root.env_files.as_ref().map(|files| {
            files
                .iter()
                .map(|file| runtime::EnvFile {
                    path: match file.base {
                        Base::App => FsPath::app(&file.path),
                        Base::Cwd => FsPath::cwd(&file.path),
                        Base::Absolute => FsPath::absolute(&file.path),
                    },
                    shown: file.shown.clone(),
                })
                .collect()
        }),
        ignore_env_file: root.ignore_env_file,
        override_env: root.override_env,
        skip_process_env: root.skip_process_env,
    }
}

impl Package for Config {
    fn specifier(&self) -> &'static str {
        SPECIFIER
    }

    fn start(&self, data: &serde_json::Value) -> Result<(), String> {
        let found: Data = data::read(data, "the data of @nestjs/config")?;
        match &found.root {
            Some(options) => runtime::load_env(&root(options)),
            None => Ok(()),
        }
    }

    fn factory(
        &self,
        name: &str,
        factory: &serde_json::Value,
        _data: &'static serde_json::Value,
    ) -> Result<Factory, String> {
        if name != SERVICE {
            return Err(format!("{SPECIFIER} has no class `{name}` to create"));
        }
        let service: Service = data::read(factory, "the `ConfigService` of `ConfigModule`")?;
        Ok(runtime::service(service.namespaces))
    }
}
