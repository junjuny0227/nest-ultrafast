//! Translation from the nest-ultrafast IR to the lowered program (LIR), and from LIR to
//! Rust.
//!
//! The TypeScript frontend (`frontend/`) reads the Nest application and emits the IR as
//! JSON ([`ir`]). This crate applies Nest's semantics once, in [`lower`]: route path
//! joining, status codes, `@Header` order, exception classes, registration order
//! ([`nest`]), and every method body as stack code. Both backends take the result, a
//! `nest_ultrafast_lir::Program`: the engine runs it, and [`codegen`] prints it as a
//! Rust program against `nest-ultrafast-runtime`. Dependency injection is resolved by
//! the runtime's own container, at build time too: [`wiring`] turns what Nest would
//! reject at startup into located diagnostics. Official packages that the build
//! supports each have a module in [`packages`].
//!
//! The JSON IR is the boundary between the two halves: the frontend can move to another
//! TypeScript implementation without touching this crate, and the other way round.

pub mod codegen;
pub mod ir;
pub mod lower;
mod naming;
pub mod nest;
pub mod packages;
pub mod wiring;

pub use codegen::{generate, runtime_features};
pub use ir::{IR_VERSION, Program};
pub use lower::lower;
pub use wiring::{Diagnostic, check};

/// Parses the frontend's JSON output.
pub fn parse_ir(json: &str) -> Result<Program, String> {
    let program: Program = serde_json::from_str(json)
        .map_err(|error| format!("invalid IR from the frontend: {error}"))?;
    if program.ir_version != IR_VERSION {
        return Err(format!(
            "IR version {} from the frontend, but this translator reads version {IR_VERSION}",
            program.ir_version
        ));
    }
    Ok(program)
}
