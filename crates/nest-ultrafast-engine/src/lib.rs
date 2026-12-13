//! The nest-ultrafast engine: the runtime plus a bytecode VM, built once per platform
//! with no application inside. `nest-ultrafast build --engine` attaches an
//! application's lowered program (LIR) to a copy of it; at startup the engine finds
//! the program at the end of its own file ([`nest_ultrafast_lir::payload`]), checks its
//! version and indices, and runs it ([`app`], [`vm`]).

pub mod app;
pub mod packages;
pub mod vm;

use std::process::ExitCode;

use nest_ultrafast_lir::{self as lir, payload};

/// What the engine binary carries so that a build can tell, without running it, which
/// LIR version it reads (`payload::engine_lir_version`). `#[used]`: kept even though
/// nothing reads it at run time.
#[used]
pub static ENGINE_MARKER: [u8; 31] = payload::marker();

/// Reads the program attached to the binary at `exe`.
pub fn load(exe: &std::path::Path) -> Result<lir::Program, String> {
    let bytes =
        std::fs::read(exe).map_err(|error| format!("cannot read {}: {error}", exe.display()))?;
    let program = payload::find(&bytes).map_err(|error| error.to_string())?;
    lir::decode(program).map_err(|error| error.to_string())
}

/// The engine's `main`: load the attached program and serve it.
pub fn main() -> ExitCode {
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(error) => {
            eprintln!("nest-ultrafast: cannot find the executable: {error}");
            return ExitCode::FAILURE;
        }
    };
    match load(&exe) {
        // The program lives as long as the process: its strings are the `&'static str`
        // the runtime takes for names, keys and paths.
        Ok(program) => app::run(Box::leak(Box::new(program))),
        Err(message) => {
            eprintln!("nest-ultrafast: {message}");
            ExitCode::FAILURE
        }
    }
}
