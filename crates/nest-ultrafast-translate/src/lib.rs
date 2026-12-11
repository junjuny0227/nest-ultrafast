//! Translation from the nest-ultrafast IR to Rust.
//!
//! The TypeScript frontend (`frontend/`) reads the Nest application and emits the IR as
//! JSON ([`ir`]). This crate applies Nest's semantics that do not depend on JavaScript
//! (route path joining, status codes, `@Header` order, exception classes, registration
//! order, [`nest`]) and prints a Rust program against `nest-ultrafast-runtime`
//! ([`codegen`], with handler bodies lowered by [`handler`]).
//!
//! The JSON IR is the boundary between the two halves: the frontend can move to another
//! TypeScript implementation without touching this crate, and the other way round.

pub mod codegen;
pub mod handler;
pub mod ir;
mod naming;
pub mod nest;

pub use codegen::generate;
pub use ir::{IR_VERSION, Program};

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
