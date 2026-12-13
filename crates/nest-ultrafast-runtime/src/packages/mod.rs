//! Runtime support for official Nest packages, one module per package.
//!
//! A package module here reproduces what the package does at run time, against the
//! core's extension points only: so far [`crate::middleware::Layer`], for the Express
//! middleware a package mounts. The core (dispatch, container, server) never names a
//! package; generated code wires a package in through the functions its module
//! exports, and the translator decides which ones
//! (`crates/nest-ultrafast-translate/src/packages`). See
//! `docs/architecture.md#packages` for the boundary and how to add a package.
//!
//! - [`serve_static`]: `@nestjs/serve-static` 12.1.1 on Express (`ServeStaticModule.forRoot()`).

pub mod serve_static;

use crate::js::path;

/// A file system path an application computed while it started, and what it is
/// relative to. Nest resolves these against the running process; so does the binary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FsPath {
    /// Relative to the application's directory: a path built from the compiled module's
    /// own location (`dirname(fileURLToPath(import.meta.url))`, `__dirname`). The binary
    /// stands in for those modules: `nest-ultrafast build` writes it to
    /// `<app>/dist/app`, so the application's directory is its directory's parent.
    App(String),
    /// Relative to `process.cwd()` when the application starts (a relative string).
    Cwd(String),
    /// An absolute path.
    Absolute(String),
}

impl FsPath {
    pub fn app(path: &str) -> Self {
        FsPath::App(path.to_owned())
    }

    pub fn cwd(path: &str) -> Self {
        FsPath::Cwd(path.to_owned())
    }

    pub fn absolute(path: &str) -> Self {
        FsPath::Absolute(path.to_owned())
    }

    /// `path.resolve(...)` of the path in this process, as an absolute path.
    pub fn resolve(&self) -> String {
        let cwd = std::env::current_dir()
            .map(|dir| dir.to_string_lossy().into_owned())
            .unwrap_or_else(|_| "/".to_owned());
        match self {
            FsPath::App(relative) => {
                let app = std::env::current_exe()
                    .ok()
                    .and_then(|exe| Some(exe.parent()?.parent()?.to_path_buf()))
                    .map(|dir| dir.to_string_lossy().into_owned())
                    .unwrap_or_else(|| cwd.clone());
                path::resolve(&cwd, &[&app, relative])
            }
            FsPath::Cwd(relative) => path::resolve(&cwd, &[relative]),
            FsPath::Absolute(absolute) => path::resolve(&cwd, &[absolute]),
        }
    }
}
