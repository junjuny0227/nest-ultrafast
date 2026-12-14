//! Where the CLI finds its other parts: the TypeScript frontend, the prebuilt engine and,
//! for `--native`, the runtime crate.
//!
//! `NEST_ULTRAFAST_FRONTEND` / `NEST_ULTRAFAST_ENGINE` / `NEST_ULTRAFAST_RUNTIME` override
//! each of them; one that names no file is an error, never replaced by a default.
//! Otherwise the CLI looks where it runs from, at run time ([`Layout`]):
//!
//! - **installed** from npm: the binary is `bin/nest-ultrafast` of an
//!   `@nest-ultrafast/<platform>` package. The engine is its sibling; the frontend is in
//!   the `nest-ultrafast` package Node would resolve from there (the nearest ancestor's
//!   `node_modules/nest-ultrafast`), which must be of the same version. The npm packages
//!   do not ship the runtime crate's sources, so `--native` needs `NEST_ULTRAFAST_RUNTIME`.
//! - **checkout**: the repository this binary was built from, if it is still there: its
//!   `frontend/`, `crates/nest-ultrafast-runtime/` and `target/release/nest-ultrafast-engine`.
//! - **detached**: neither; every part needs its variable.
//!
//! See docs/architecture.md, Distribution.

use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, anyhow, bail};

use crate::target::{self, Platform};

/// The checkout this binary was compiled from; used only if it is still there.
const CHECKOUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// The main npm package: the launcher and the frontend.
pub const MAIN_PACKAGE: &str = "nest-ultrafast";
/// The npm scope of the per-platform packages (`@nest-ultrafast/<platform>`).
pub const PLATFORM_SCOPE: &str = "@nest-ultrafast/";
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Where this CLI runs from.
#[derive(Debug, PartialEq, Eq)]
pub enum Layout {
    /// `bin/` of an installed `@nest-ultrafast/<platform>` package at `package`.
    Installed { package: PathBuf, name: String },
    /// The repository it was built from.
    Checkout { root: PathBuf },
    /// Neither: a binary copied somewhere else.
    Detached { exe: PathBuf },
}

impl Layout {
    /// The layout of the running binary.
    pub fn current() -> Layout {
        let exe = std::env::current_exe()
            .and_then(|exe| exe.canonicalize())
            .unwrap_or_default();
        Layout::of(&exe, Path::new(CHECKOUT))
    }

    /// The layout of the binary at `exe` (a canonical path), compiled in `checkout`.
    pub fn of(exe: &Path, checkout: &Path) -> Layout {
        let package = exe
            .parent()
            .filter(|bin| bin.file_name().is_some_and(|name| name == "bin"))
            .and_then(Path::parent);
        if let Some(package) = package
            && let Some((name, _)) = read_package(package)
            && name.starts_with(PLATFORM_SCOPE)
        {
            return Layout::Installed {
                package: package.to_path_buf(),
                name,
            };
        }
        match checkout.canonicalize() {
            Ok(root) if root.join("frontend/index.mjs").is_file() => Layout::Checkout { root },
            _ => Layout::Detached {
                exe: exe.to_path_buf(),
            },
        }
    }
}

pub fn frontend_script() -> Result<PathBuf> {
    frontend_in(
        std::env::var_os("NEST_ULTRAFAST_FRONTEND"),
        &Layout::current(),
    )
}

pub fn runtime_crate() -> Result<PathBuf> {
    runtime_in(
        std::env::var_os("NEST_ULTRAFAST_RUNTIME"),
        &Layout::current(),
    )
}

/// The prebuilt engine for this platform.
pub fn engine_binary() -> Result<PathBuf> {
    engine_in(
        std::env::var_os("NEST_ULTRAFAST_ENGINE"),
        &Layout::current(),
    )
}

/// The prebuilt engine of `target` for `build --target`, checked to be an executable of
/// that platform (see [`target_engine_in`]).
pub fn target_engine(target: &Platform) -> Result<PathBuf> {
    target_engine_in(
        std::env::var_os("NEST_ULTRAFAST_ENGINE"),
        &Layout::current(),
        target,
        target::host(),
    )
}

fn frontend_in(variable: Option<OsString>, layout: &Layout) -> Result<PathBuf> {
    if let Some(path) = variable {
        return named("NEST_ULTRAFAST_FRONTEND", path.into(), "the frontend");
    }
    match layout {
        Layout::Installed { package, name } => {
            let (main, version) = find_main_package(package).ok_or_else(|| {
                anyhow!(
                    "cannot find the `{MAIN_PACKAGE}` package from {}: {name} holds only the \
                     binaries, the TypeScript frontend is in `{MAIN_PACKAGE}`; install it with \
                     `npm i -D {MAIN_PACKAGE}@{VERSION}`, or set NEST_ULTRAFAST_FRONTEND",
                    package.display()
                )
            })?;
            if version != VERSION {
                bail!(
                    "the `{MAIN_PACKAGE}` package at {} is version {version}, but {name} is \
                     {VERSION}; they are released together: install `{MAIN_PACKAGE}` again",
                    main.display()
                );
            }
            let script = main.join("frontend/index.mjs");
            existing(&script).ok_or_else(|| {
                anyhow!(
                    "the `{MAIN_PACKAGE}` package at {} has no frontend/index.mjs; install it \
                     again",
                    main.display()
                )
            })
        }
        Layout::Checkout { root } => {
            let script = root.join("frontend/index.mjs");
            existing(&script).ok_or_else(|| {
                anyhow!(
                    "cannot find {} (set NEST_ULTRAFAST_FRONTEND to override)",
                    script.display()
                )
            })
        }
        Layout::Detached { exe } => Err(detached(exe, "the TypeScript frontend", "FRONTEND")),
    }
}

fn runtime_in(variable: Option<OsString>, layout: &Layout) -> Result<PathBuf> {
    if let Some(path) = variable {
        return named("NEST_ULTRAFAST_RUNTIME", path.into(), "the runtime crate");
    }
    match layout {
        Layout::Installed { .. } => bail!(
            "`--native` compiles the application against the Rust sources of the runtime \
             crate, which the npm package does not ship: build without `--native` (no Rust \
             needed), or from a checkout of https://github.com/junjuny0227/nest-ultrafast \
             (`cargo run --release -p nest-ultrafast-cli -- build --native --app <dir>`), or \
             set NEST_ULTRAFAST_RUNTIME to that checkout's crates/nest-ultrafast-runtime"
        ),
        Layout::Checkout { root } => {
            let runtime = root.join("crates/nest-ultrafast-runtime");
            existing(&runtime).ok_or_else(|| {
                anyhow!(
                    "cannot find {} (set NEST_ULTRAFAST_RUNTIME to override)",
                    runtime.display()
                )
            })
        }
        Layout::Detached { exe } => Err(detached(exe, "the runtime crate", "RUNTIME")),
    }
}

fn engine_in(variable: Option<OsString>, layout: &Layout) -> Result<PathBuf> {
    let file = format!("nest-ultrafast-engine{}", std::env::consts::EXE_SUFFIX);
    match (variable, layout) {
        (Some(path), _) => {
            let path = PathBuf::from(path);
            existing(&path).ok_or_else(|| {
                anyhow!(
                    "cannot find the nest-ultrafast engine at {}: NEST_ULTRAFAST_ENGINE names no \
                     file; point it at an engine binary or unset it (or build with `--native`, \
                     which compiles the application with cargo instead)",
                    path.display()
                )
            })
        }
        (None, Layout::Installed { package, name }) => {
            let engine = package.join("bin").join(&file);
            existing(&engine).ok_or_else(|| {
                anyhow!(
                    "cannot find the nest-ultrafast engine at {}: the {name} package is \
                     incomplete; install `{MAIN_PACKAGE}` again",
                    engine.display()
                )
            })
        }
        (None, Layout::Checkout { root }) => {
            let engine = root.join("target/release").join(&file);
            existing(&engine).ok_or_else(|| {
                anyhow!(
                    "cannot find the nest-ultrafast engine at {}: build it with `cargo build \
                     --release -p nest-ultrafast-engine`, or set NEST_ULTRAFAST_ENGINE to an \
                     engine binary (or build with `--native`, which compiles the application \
                     with cargo instead)",
                    engine.display()
                )
            })
        }
        (None, Layout::Detached { exe }) => Err(detached(exe, "the engine", "ENGINE")),
    }
}

/// The engine of `target`: `NEST_ULTRAFAST_ENGINE` if set; this platform's own engine if
/// `target` is `host`; else `bin/nest-ultrafast-engine` of the `@nest-ultrafast/<target>`
/// package Node would resolve from the installed CLI's package (the same ancestor walk
/// as for the main package), of this CLI's version; from a checkout,
/// `target/<rust triple>/release/nest-ultrafast-engine`. Whichever it is must be an
/// executable of `target`, so a wrong file never turns into an application for another
/// platform.
fn target_engine_in(
    variable: Option<OsString>,
    layout: &Layout,
    target: &Platform,
    host: Option<&Platform>,
) -> Result<PathBuf> {
    let platform = &target.name;
    let from_variable = variable.is_some();
    let engine = if from_variable || host == Some(target) {
        engine_in(variable, layout)?
    } else {
        match layout {
            Layout::Installed { package, .. } => {
                let wanted = format!("{PLATFORM_SCOPE}{platform}");
                let install = format!(
                    "`npm i --no-save --force {wanted}@{VERSION}` (npm refuses a package for \
                     another platform without `--force`; `--no-save` keeps it out of \
                     package.json, where every later `npm install` would need `--force` too)"
                );
                let (found, version) = find_package(package, &wanted).ok_or_else(|| {
                    anyhow!(
                        "`--target {platform}` needs the {platform} engine, which is in the \
                         {wanted} package, and that is not installed (npm installs only this \
                         machine's): install it with {install}, or set NEST_ULTRAFAST_ENGINE \
                         to a {platform} engine"
                    )
                })?;
                if version != VERSION {
                    bail!(
                        "the {wanted} package at {} is version {version}, but this \
                         nest-ultrafast is {VERSION}; they are released together: install it \
                         with {install}",
                        found.display()
                    );
                }
                let engine = found.join("bin/nest-ultrafast-engine");
                existing(&engine).ok_or_else(|| {
                    anyhow!(
                        "cannot find the nest-ultrafast engine at {}: the {wanted} package is \
                         incomplete; install it again with {install}",
                        engine.display()
                    )
                })?
            }
            Layout::Checkout { root } => {
                let engine = root
                    .join("target")
                    .join(&target.rust)
                    .join("release/nest-ultrafast-engine");
                existing(&engine).ok_or_else(|| {
                    anyhow!(
                        "`--target {platform}` needs the {platform} engine, and there is none \
                         at {}: build it with `cargo build --release -p nest-ultrafast-engine \
                         --target {}` (with a linker for that target), or set \
                         NEST_ULTRAFAST_ENGINE to a {platform} engine (the one in the \
                         {PLATFORM_SCOPE}{platform} npm package)",
                        engine.display(),
                        target.rust
                    )
                })?
            }
            Layout::Detached { exe } => {
                return Err(detached(exe, &format!("the {platform} engine"), "ENGINE"));
            }
        }
    };
    let bytes = fs::read(&engine)
        .with_context(|| format!("cannot read the engine {}", engine.display()))?;
    let kind = target::kind(&bytes);
    if !kind.is(target) {
        let source = if from_variable {
            " (NEST_ULTRAFAST_ENGINE)"
        } else {
            ""
        };
        bail!(
            "the engine {}{source} is {kind}, not a {platform} one ({}); `--target {platform}` \
             needs the {platform} engine",
            engine.display(),
            target.rust
        );
    }
    Ok(engine)
}

/// The `nest-ultrafast` package Node would resolve from `from` (the nearest ancestor's
/// `node_modules/nest-ultrafast`), with its version.
fn find_main_package(from: &Path) -> Option<(PathBuf, String)> {
    find_package(from, MAIN_PACKAGE)
}

/// The package `name` Node would resolve from `from` (the nearest ancestor's
/// `node_modules/<name>`), with its version.
fn find_package(from: &Path, name: &str) -> Option<(PathBuf, String)> {
    from.ancestors().find_map(|dir| {
        let candidate = dir.join("node_modules").join(name);
        let (found, version) = read_package(&candidate)?;
        (found == name).then_some((candidate, version))
    })
}

/// `name` and `version` of `dir/package.json`.
fn read_package(dir: &Path) -> Option<(String, String)> {
    let text = fs::read_to_string(dir.join("package.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let field = |key: &str| json.get(key)?.as_str().map(str::to_owned);
    Some((field("name")?, field("version").unwrap_or_default()))
}

fn named(variable: &str, path: PathBuf, what: &str) -> Result<PathBuf> {
    existing(&path).ok_or_else(|| {
        anyhow!(
            "cannot find {what} at {}: {variable} names no file; point it at one or unset it",
            path.display()
        )
    })
}

fn detached(exe: &Path, what: &str, variable: &str) -> anyhow::Error {
    anyhow!(
        "cannot find {what}: this nest-ultrafast ({}) is neither in an installed \
         {PLATFORM_SCOPE}<platform> package nor in the checkout it was built from; install it \
         with `npm i -D {MAIN_PACKAGE}`, or set NEST_ULTRAFAST_{variable}",
        exe.display()
    )
}

fn existing(path: &Path) -> Option<PathBuf> {
    path.canonicalize().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An empty scratch directory.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "nest-ultrafast-paths-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    fn package(dir: &Path, name: &str, version: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(
            dir.join("package.json"),
            format!(r#"{{"name":"{name}","version":"{version}"}}"#),
        )
        .unwrap();
    }

    fn main_package(dir: &Path, version: &str) {
        package(dir, "nest-ultrafast", version);
        fs::create_dir_all(dir.join("frontend")).unwrap();
        fs::write(dir.join("frontend/index.mjs"), "").unwrap();
    }

    /// `<dir>/bin/nest-ultrafast` of a platform package at `dir`, laid out as `of` sees it.
    fn platform_package(dir: &Path) -> Layout {
        package(dir, "@nest-ultrafast/test-os-cpu", VERSION);
        fs::create_dir_all(dir.join("bin")).unwrap();
        Layout::of(&dir.join("bin/nest-ultrafast"), Path::new("/no/checkout"))
    }

    #[test]
    fn a_binary_in_a_platform_package_finds_the_main_package_next_to_it() {
        let root = scratch("installed");
        let main = root.join("app/node_modules/nest-ultrafast");
        main_package(&main, VERSION);
        let platform = root.join("app/node_modules/@nest-ultrafast/test-os-cpu");
        let layout = platform_package(&platform);
        assert_eq!(
            layout,
            Layout::Installed {
                package: platform.clone(),
                name: "@nest-ultrafast/test-os-cpu".into()
            }
        );
        assert_eq!(
            frontend_in(None, &layout).unwrap(),
            main.join("frontend/index.mjs")
        );

        let error = engine_in(None, &layout).unwrap_err().to_string();
        assert_eq!(
            error,
            format!(
                "cannot find the nest-ultrafast engine at {}: the @nest-ultrafast/test-os-cpu \
                 package is incomplete; install `nest-ultrafast` again",
                platform.join("bin/nest-ultrafast-engine").display()
            )
        );
        fs::write(platform.join("bin/nest-ultrafast-engine"), "").unwrap();
        assert_eq!(
            engine_in(None, &layout).unwrap(),
            platform.join("bin/nest-ultrafast-engine")
        );

        let error = runtime_in(None, &layout).unwrap_err().to_string();
        assert!(
            error.starts_with(
                "`--native` compiles the application against the Rust sources of the runtime \
                 crate, which the npm package does not ship"
            ),
            "{error}"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_main_package_of_another_version_is_refused() {
        let root = scratch("other-version");
        let main = root.join("node_modules/nest-ultrafast");
        main_package(&main, "0.0.0-other");
        let layout = platform_package(&root.join("node_modules/@nest-ultrafast/test-os-cpu"));
        let error = frontend_in(None, &layout).unwrap_err().to_string();
        assert_eq!(
            error,
            format!(
                "the `nest-ultrafast` package at {} is version 0.0.0-other, but \
                 @nest-ultrafast/test-os-cpu is {VERSION}; they are released together: install \
                 `nest-ultrafast` again",
                main.display()
            )
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_platform_package_without_the_main_package_says_to_install_it() {
        let root = scratch("no-main");
        let layout = platform_package(&root.join("node_modules/@nest-ultrafast/test-os-cpu"));
        let error = frontend_in(None, &layout).unwrap_err().to_string();
        assert!(
            error.starts_with("cannot find the `nest-ultrafast` package from"),
            "{error}"
        );
        assert!(
            error.contains(&format!("`npm i -D nest-ultrafast@{VERSION}`")),
            "{error}"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_platform_package_nested_in_the_main_package_finds_it() {
        let root = scratch("nested");
        let main = root.join("node_modules/nest-ultrafast");
        main_package(&main, VERSION);
        let layout = platform_package(&main.join("node_modules/@nest-ultrafast/test-os-cpu"));
        assert_eq!(
            frontend_in(None, &layout).unwrap(),
            main.join("frontend/index.mjs")
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_binary_outside_any_package_uses_its_checkout_or_nothing() {
        let checkout = Path::new(CHECKOUT).canonicalize().unwrap();
        // `target/release/` is no package's `bin/`.
        let exe = checkout.join("target/release/nest-ultrafast");
        assert_eq!(
            Layout::of(&exe, &checkout),
            Layout::Checkout {
                root: checkout.clone()
            }
        );
        // Nor is the `bin/` of a package outside the scope.
        let root = scratch("detached");
        package(&root, "some-app", "1.0.0");
        let exe = root.join("bin/nest-ultrafast");
        let layout = Layout::of(&exe, &root.join("gone"));
        assert_eq!(layout, Layout::Detached { exe: exe.clone() });
        let error = engine_in(None, &layout).unwrap_err().to_string();
        assert_eq!(
            error,
            format!(
                "cannot find the engine: this nest-ultrafast ({}) is neither in an installed \
                 @nest-ultrafast/<platform> package nor in the checkout it was built from; \
                 install it with `npm i -D nest-ultrafast`, or set NEST_ULTRAFAST_ENGINE",
                exe.display()
            )
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_missing_engine_says_how_to_build_one() {
        let root = scratch("no-engine");
        let layout = Layout::Checkout { root: root.clone() };
        let error = engine_in(None, &layout).unwrap_err().to_string();
        assert_eq!(
            error,
            format!(
                "cannot find the nest-ultrafast engine at {}: build it with `cargo build \
                 --release -p nest-ultrafast-engine`, or set NEST_ULTRAFAST_ENGINE to an engine \
                 binary (or build with `--native`, which compiles the application with cargo \
                 instead)",
                root.join("target/release/nest-ultrafast-engine").display()
            )
        );
        let _ = fs::remove_dir_all(root);
    }

    fn platform(name: &str) -> &'static Platform {
        target::find(name).unwrap()
    }

    fn engine_file(path: &Path, bytes: Vec<u8>) -> PathBuf {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
        path.to_path_buf()
    }

    #[test]
    fn a_target_package_is_found_where_node_would_resolve_it() {
        let x64_musl = platform("linux-x64-musl");
        let host = Some(platform("darwin-arm64"));
        let root = scratch("target-layouts");
        let target = root.join("node_modules/@nest-ultrafast/linux-x64-musl");
        package(&target, "@nest-ultrafast/linux-x64-musl", VERSION);
        let engine = engine_file(
            &target.join("bin/nest-ultrafast-engine"),
            target::tests::elf(62, None),
        );
        // npm hoisted, npm nested under the main package, and pnpm's store.
        for installed in [
            "node_modules/@nest-ultrafast/test-os-cpu",
            "node_modules/nest-ultrafast/node_modules/@nest-ultrafast/test-os-cpu",
            "node_modules/.pnpm/@nest-ultrafast+test-os-cpu@0.1.0/node_modules/@nest-ultrafast/test-os-cpu",
        ] {
            let layout = platform_package(&root.join(installed));
            assert_eq!(
                target_engine_in(None, &layout, x64_musl, host).unwrap(),
                engine,
                "{installed}"
            );
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn the_target_of_this_machine_is_its_own_engine() {
        // As if this CLI were the linux-x64-musl one.
        let x64_musl = platform("linux-x64-musl");
        let root = scratch("target-host");
        let installed = root.join("node_modules/@nest-ultrafast/test-os-cpu");
        let layout = platform_package(&installed);
        let own = engine_file(
            &installed.join("bin/nest-ultrafast-engine"),
            target::tests::elf(62, None),
        );
        assert_eq!(
            target_engine_in(None, &layout, x64_musl, Some(x64_musl)).unwrap(),
            own
        );
        // And still checked: a linux-arm64-musl CLI never builds with an x64 engine.
        let error = target_engine_in(
            None,
            &layout,
            platform("linux-arm64-musl"),
            Some(platform("linux-arm64-musl")),
        )
        .unwrap_err()
        .to_string();
        assert_eq!(
            error,
            format!(
                "the engine {} is a linux x64 musl executable, not a linux-arm64-musl one \
                 (aarch64-unknown-linux-musl); `--target linux-arm64-musl` needs the \
                 linux-arm64-musl engine",
                own.display()
            )
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_checkout_takes_the_engine_cargo_builds_for_the_target() {
        let arm64_gnu = platform("linux-arm64-gnu");
        let host = Some(platform("darwin-arm64"));
        let root = scratch("target-checkout");
        let layout = Layout::Checkout { root: root.clone() };
        let engine = root.join("target/aarch64-unknown-linux-gnu/release/nest-ultrafast-engine");
        let error = target_engine_in(None, &layout, arm64_gnu, host)
            .unwrap_err()
            .to_string();
        assert_eq!(
            error,
            format!(
                "`--target linux-arm64-gnu` needs the linux-arm64-gnu engine, and there is none \
                 at {}: build it with `cargo build --release -p nest-ultrafast-engine --target \
                 aarch64-unknown-linux-gnu` (with a linker for that target), or set \
                 NEST_ULTRAFAST_ENGINE to a linux-arm64-gnu engine (the one in the \
                 @nest-ultrafast/linux-arm64-gnu npm package)",
                engine.display()
            )
        );
        engine_file(
            &engine,
            target::tests::elf(183, Some("/lib/ld-linux-aarch64.so.1")),
        );
        assert_eq!(
            target_engine_in(None, &layout, arm64_gnu, host).unwrap(),
            engine
        );

        let exe = root.join("elsewhere/nest-ultrafast");
        let error = target_engine_in(
            None,
            &Layout::Detached { exe: exe.clone() },
            arm64_gnu,
            host,
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.starts_with(&format!(
                "cannot find the linux-arm64-gnu engine: this nest-ultrafast ({})",
                exe.display()
            )),
            "{error}"
        );
        // The variable wins over every layout, and is checked too.
        let error = target_engine_in(
            Some(root.join("no-engine").into()),
            &Layout::Detached { exe },
            arm64_gnu,
            host,
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.contains("NEST_ULTRAFAST_ENGINE names no file"),
            "{error}"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_variable_naming_no_file_is_not_replaced_by_the_default() {
        let layout = Layout::Checkout {
            root: Path::new(CHECKOUT).canonicalize().unwrap(),
        };
        let error = engine_in(Some("/no/engine".into()), &layout)
            .unwrap_err()
            .to_string();
        assert!(
            error.starts_with(
                "cannot find the nest-ultrafast engine at /no/engine: NEST_ULTRAFAST_ENGINE \
                 names no file"
            ),
            "{error}"
        );
        let error = frontend_in(Some("/no/frontend.mjs".into()), &layout)
            .unwrap_err()
            .to_string();
        assert_eq!(
            error,
            "cannot find the frontend at /no/frontend.mjs: NEST_ULTRAFAST_FRONTEND names no \
             file; point it at one or unset it"
        );
    }
}
