//! The build pipeline, and for `--native` the generated Cargo project under
//! `<app>/.nest-ultrafast/`.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

use anyhow::{Context, Result, bail};

use nest_ultrafast_lir as lir;
use nest_ultrafast_translate::ir;

use crate::{diagnostics, frontend, paths, target::Platform};

pub struct Options {
    pub app: PathBuf,
    pub out: Option<PathBuf>,
    pub emit: bool,
    pub debug: bool,
    /// The native backend: Rust printed from the program and compiled by cargo. Without
    /// it, the prebuilt engine with the program attached ([`crate::engine`]).
    pub native: bool,
    /// `--target`: the platform whose prebuilt engine gets the program (engine mode only).
    pub target: Option<&'static Platform>,
}

/// What the application is, as far as nest-ultrafast can tell without building it.
pub enum Analysis {
    Supported(Box<Supported>),
    /// The located diagnostics that fail the build, and the stage that reported them.
    Unsupported(Stage, Vec<diagnostics::Diagnostic>),
}

/// Where the analysis stopped. A later stage runs only when the earlier ones found
/// nothing, so its diagnostics come on top of none from the earlier stages.
#[derive(Clone, Copy)]
pub enum Stage {
    /// The TypeScript frontend (NU0000..NU0008, NU0010).
    Frontend,
    /// Dependency injection Nest would reject at startup (NU0009).
    Wiring,
    /// The lowering both backends share (NU0011).
    Lowering,
}

impl Stage {
    pub fn name(self) -> &'static str {
        match self {
            Stage::Frontend => "frontend",
            Stage::Wiring => "wiring",
            Stage::Lowering => "lowering",
        }
    }
}

/// A supported application: the IR as the frontend wrote it, parsed, and lowered.
pub struct Supported {
    pub ir_json: String,
    pub program: ir::Program,
    pub lowered: lir::Program,
}

/// The application's canonical root.
pub fn app_root(app: &Path) -> Result<PathBuf> {
    app.canonicalize()
        .with_context(|| format!("no application at {}", app.display()))
}

/// Frontend, wiring check and lowering: everything either backend needs before it
/// writes anything.
pub fn analyze(app: &Path) -> Result<Analysis> {
    let ir_json = match frontend::run(app)? {
        frontend::Outcome::Ir(json) => json,
        frontend::Outcome::Unsupported(found) => {
            return Ok(Analysis::Unsupported(Stage::Frontend, found));
        }
    };
    let program = nest_ultrafast_translate::parse_ir(&ir_json).map_err(anyhow::Error::msg)?;
    // Wiring Nest would reject while it starts the application.
    let wiring = nest_ultrafast_translate::check(&program).map_err(anyhow::Error::msg)?;
    if !wiring.is_empty() {
        return Ok(Analysis::Unsupported(
            Stage::Wiring,
            wiring.into_iter().map(Into::into).collect(),
        ));
    }
    // One lowering for both backends: what it cannot express fails either build.
    match nest_ultrafast_translate::lower(&program).map_err(anyhow::Error::msg)? {
        Ok(lowered) => Ok(Analysis::Supported(Box::new(Supported {
            ir_json,
            program,
            lowered,
        }))),
        Err(found) => Ok(Analysis::Unsupported(
            Stage::Lowering,
            found.into_iter().map(Into::into).collect(),
        )),
    }
}

pub fn run(options: &Options) -> Result<ExitCode> {
    let app = app_root(&options.app)?;
    let (ir_json, lowered) = match analyze(&app)? {
        Analysis::Supported(supported) => (supported.ir_json, supported.lowered),
        Analysis::Unsupported(_, found) => return Ok(fail(&app, &found)),
    };
    if !options.native {
        return crate::engine::build(
            &app,
            options.out.as_deref(),
            options.emit,
            options.target,
            &ir_json,
            &lowered,
        );
    }
    let main_rs = nest_ultrafast_translate::generate(&lowered).map_err(anyhow::Error::msg)?;

    if options.emit {
        println!("{ir_json}");
        print!("{main_rs}");
        return Ok(ExitCode::SUCCESS);
    }

    let project = app.join(".nest-ultrafast");
    let features = nest_ultrafast_translate::runtime_features(&lowered);
    let name = project_name(&project);
    write_project(&project, &name, &main_rs, &features, &lowered.blob)?;
    let binary = cargo_build(&project, &name, options.debug)?;

    let out = options
        .out
        .clone()
        .unwrap_or_else(|| app.join("dist").join("app"));
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(&binary, &out).with_context(|| format!("cannot write {}", out.display()))?;
    eprintln!("nest-ultrafast: built {}", out.display());
    Ok(ExitCode::SUCCESS)
}

pub(crate) fn fail(app: &Path, found: &[diagnostics::Diagnostic]) -> ExitCode {
    report(app, found);
    ExitCode::FAILURE
}

/// Prints the diagnostics and the one-line summary `build` and `check` share.
pub(crate) fn report(app: &Path, found: &[diagnostics::Diagnostic]) {
    eprint!("{}", render_report(app, found));
}

/// The diagnostics, the one-line summary, and after it the prefilled issue links for
/// what nest-ultrafast does not support yet ([`crate::report`]), as `report` prints them.
pub(crate) fn render_report(app: &Path, found: &[diagnostics::Diagnostic]) -> String {
    let mut out: String = found.iter().map(diagnostics::render).collect();
    out.push_str(&format!(
        "error: could not translate {} ({} error{})\n",
        app.display(),
        found.len(),
        if found.len() == 1 { "" } else { "s" }
    ));
    out.push_str(&crate::report::render(app, found));
    out
}

/// The environment variable that points every native build at one cargo target
/// directory instead of `<app>/.nest-ultrafast/target`. CI sets it: with one directory
/// the runtime crate compiles once per feature set instead of once per application,
/// which was about 90% of an application's cargo time.
const TARGET_DIR_VAR: &str = "NEST_ULTRAFAST_CARGO_TARGET_DIR";

/// The generated package's name, unique per project directory. Every generated
/// project has the same layout (`Cargo.toml`, `src/main.rs`), so in a shared target
/// directory one package name would give every application the same fingerprint and
/// cargo would hand the first application's binary to the next ones as up to date.
/// FNV-1a 64 of the application directory's absolute path (it exists; the project
/// directory may not yet): stable across runs and Rust versions.
fn project_name(project: &Path) -> String {
    let app = project.parent().unwrap_or(project);
    let path = fs::canonicalize(app).unwrap_or_else(|_| app.to_path_buf());
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in path.to_string_lossy().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("nest-ultrafast-app-{hash:016x}")
}

/// The generated cargo project. The runtime's default features are off: only those the
/// program needs are on (`runtime_features`), so a native application that does not
/// use Prisma never compiles Prisma's query compiler (nor one without a byte-reading
/// FileTypeValidator file-type's detector). `blob` (the Swagger UI files'
/// zstd frame) is `src/assets.zst`, which `main.rs` includes.
fn write_project(
    project: &Path,
    name: &str,
    main_rs: &str,
    features: &[&str],
    blob: &[u8],
) -> Result<()> {
    let runtime = paths::runtime_crate()?;
    let features: Vec<String> = features.iter().map(|f| format!("{f:?}")).collect();
    let manifest = format!(
        r#"# @generated by nest-ultrafast. Do not edit.
[package]
name = {name:?}
version = "0.0.0"
edition = "2024"
publish = false

[[bin]]
name = {name:?}
path = "src/main.rs"

[dependencies]
nest-ultrafast-runtime = {{ path = {runtime:?}, default-features = false, features = [{features}] }}

[profile.release]
strip = true

# Not part of any enclosing workspace.
[workspace]
"#,
        runtime = runtime.display().to_string(),
        features = features.join(", ")
    );
    write_if_changed(&project.join("Cargo.toml"), &manifest)?;
    let assets = project.join("src").join("assets.zst");
    if blob.is_empty() {
        if assets.exists() {
            fs::remove_file(&assets)
                .with_context(|| format!("cannot remove {}", assets.display()))?;
        }
    } else {
        write_bytes_if_changed(&assets, blob)?;
    }
    write_if_changed(&project.join("src").join("main.rs"), main_rs)
}

/// [`write_if_changed`] for bytes.
fn write_bytes_if_changed(path: &Path, contents: &[u8]) -> Result<()> {
    if fs::read(path).is_ok_and(|existing| existing == contents) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, contents).with_context(|| format!("cannot write {}", path.display()))
}

/// Leaves unchanged files untouched so cargo does not rebuild them.
fn write_if_changed(path: &Path, contents: &str) -> Result<()> {
    if fs::read_to_string(path).is_ok_and(|existing| existing == contents) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, contents).with_context(|| format!("cannot write {}", path.display()))
}

fn cargo_build(project: &Path, name: &str, debug: bool) -> Result<PathBuf> {
    let target = std::env::var_os(TARGET_DIR_VAR)
        .filter(|dir| !dir.is_empty())
        .map_or_else(|| project.join("target"), PathBuf::from);
    let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cargo
        .arg("build")
        .arg("--manifest-path")
        .arg(project.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", &target);
    if !debug {
        cargo.arg("--release");
    }
    let status = cargo.status().with_context(|| {
        format!(
            "cannot run `{}`: Rust (cargo) is needed only for `--native` builds; install it \
             (https://rustup.rs) or build without `--native` (engine mode needs no Rust)",
            Path::new(cargo.get_program()).display()
        )
    })?;
    if !status.success() {
        bail!("cargo build of the generated code failed ({status}); this is a nest-ultrafast bug");
    }
    let binary = target
        .join(if debug { "debug" } else { "release" })
        .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    Ok(binary)
}

#[cfg(test)]
mod tests {
    use super::project_name;
    use std::path::Path;

    #[test]
    fn project_names_differ_per_application_and_stay_put() {
        let dir = std::env::temp_dir().join(format!("nu-project-name-{}", std::process::id()));
        let (a, b) = (dir.join("a"), dir.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let name_a = project_name(&a.join(".nest-ultrafast"));
        let name_b = project_name(&b.join(".nest-ultrafast"));
        assert_ne!(name_a, name_b);
        assert_eq!(name_a, project_name(&a.join(".nest-ultrafast")));
        // The same application reached through a relative path keeps its name.
        let relative = pathdiff(&a);
        assert_eq!(name_a, project_name(&relative.join(".nest-ultrafast")));
        assert!(name_a.starts_with("nest-ultrafast-app-") && name_a.len() == 19 + 16);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// `path` relative to the current directory, through `..` from it.
    fn pathdiff(path: &Path) -> std::path::PathBuf {
        let cwd = std::fs::canonicalize(std::env::current_dir().unwrap()).unwrap();
        let path = std::fs::canonicalize(path).unwrap();
        let mut up = std::path::PathBuf::new();
        for _ in cwd.components().skip(1) {
            up.push("..");
        }
        up.join(path.strip_prefix("/").unwrap())
    }
}
