//! `nest-ultrafast build --engine`: the application's lowered program attached to a
//! copy of the prebuilt engine. No Rust is generated and cargo does not run.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

use anyhow::{Context, Result, bail};
use nest_ultrafast_lir::{self as lir, payload};
use nest_ultrafast_translate::Program;

use crate::{build::fail, diagnostics, paths};

pub fn build(
    app: &Path,
    out: Option<&Path>,
    emit: bool,
    ir_json: &str,
    program: &Program,
) -> Result<ExitCode> {
    let lowered = match nest_ultrafast_translate::lower(program).map_err(anyhow::Error::msg)? {
        Ok(lowered) => lowered,
        Err(found) => {
            let found: Vec<diagnostics::Diagnostic> = found.into_iter().map(Into::into).collect();
            return Ok(fail(app, &found));
        }
    };
    if emit {
        println!("{ir_json}");
        println!("{}", serde_json::to_string_pretty(&lowered)?);
        return Ok(ExitCode::SUCCESS);
    }

    let engine_path = paths::engine_binary()?;
    let engine = fs::read(&engine_path)
        .with_context(|| format!("cannot read the engine {}", engine_path.display()))?;
    // The engine refuses a program of another version at startup; say so now.
    match payload::engine_lir_version(&engine) {
        Some(version) if version == lir::LIR_VERSION => {}
        Some(version) => bail!(
            "the engine {} runs LIR version {version}, but this nest-ultrafast writes version {}; build the engine again (`cargo build --release -p nest-ultrafast-engine`)",
            engine_path.display(),
            lir::LIR_VERSION
        ),
        None => bail!(
            "{} is not a nest-ultrafast engine (it has no engine marker)",
            engine_path.display()
        ),
    }
    let program_bytes = lir::encode(&lowered);
    let binary = payload::attach(&engine, &program_bytes)?;

    let out = out
        .map(Path::to_path_buf)
        .unwrap_or_else(|| app.join("dist").join("app"));
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    // A new file renamed over the old one: macOS caches the signature of a file it ran,
    // and rewriting that file in place gets the next run killed.
    let temporary = temporary_path(&out);
    fs::write(&temporary, &binary)
        .with_context(|| format!("cannot write {}", temporary.display()))?;
    let finished = finish(&temporary, payload::is_macho(&binary)).and_then(|()| {
        fs::rename(&temporary, &out).with_context(|| format!("cannot write {}", out.display()))
    });
    if let Err(error) = finished {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    eprintln!(
        "nest-ultrafast: built {} (engine {}, {} bytes of program)",
        out.display(),
        engine_path.display(),
        program_bytes.len()
    );
    Ok(ExitCode::SUCCESS)
}

fn temporary_path(out: &Path) -> PathBuf {
    let name = out
        .file_name()
        .map_or_else(|| "app".into(), |name| name.to_string_lossy().into_owned());
    out.with_file_name(format!(".{name}.{}.tmp", std::process::id()))
}

/// Makes the file executable and, for a Mach-O binary, signs it ad hoc (as the linker
/// signed the engine): arm64 macOS runs no unsigned code.
fn finish(path: &Path, macho: bool) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    }
    if !macho {
        return Ok(());
    }
    if !cfg!(target_os = "macos") {
        bail!("the engine is a macOS binary, which only macOS can sign (`codesign`)");
    }
    let output = Command::new("codesign")
        .args(["--sign", "-", "--force"])
        .arg(path)
        .output()
        .context("cannot run `codesign`")?;
    if !output.status.success() {
        bail!(
            "`codesign --sign - --force {}` failed ({}): {}",
            path.display(),
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}
