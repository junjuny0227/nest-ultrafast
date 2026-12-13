//! `nest-ultrafast build`: frontend (TypeScript → IR), translate (IR → LIR) and a copy of
//! the prebuilt engine with the program attached, without cargo; with `--native`, the
//! LIR printed as Rust and compiled by cargo into a native executable.

mod build;
mod diagnostics;
mod engine;
mod frontend;
mod paths;

use std::{path::PathBuf, process::ExitCode};

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "nest-ultrafast",
    version,
    about = "Build an unchanged NestJS application as a native executable"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Translate the application and build `dist/app`.
    Build {
        /// Application root (the directory with tsconfig.json).
        #[arg(long, default_value = ".")]
        app: PathBuf,
        /// Where to put the executable [default: <app>/dist/app].
        #[arg(long)]
        out: Option<PathBuf>,
        /// Print the IR and the lowered program (LIR) instead of building; with
        /// `--native`, the IR and the generated Rust.
        #[arg(long)]
        emit: bool,
        /// Generate Rust and compile it with cargo instead of attaching the program to
        /// the prebuilt engine (needs a Rust toolchain).
        #[arg(long)]
        native: bool,
        /// With `--native`: compile without optimizations (faster to compile).
        // clap checks `requires` only against arguments nothing present conflicts with,
        // so `--engine --debug` needs its own conflict.
        #[arg(long, requires = "native", conflicts_with = "engine")]
        debug: bool,
        /// Deprecated: engine mode is the default. Accepted so existing scripts keep
        /// working; it does the same as no flag.
        #[arg(long, conflicts_with = "native")]
        engine: bool,
    },
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Build {
            app,
            out,
            emit,
            native,
            debug,
            engine: _,
        } => {
            match build::run(&build::Options {
                app,
                out,
                emit,
                debug,
                native,
            }) {
                Ok(code) => code,
                Err(error) => {
                    eprintln!("error: {error:#}");
                    ExitCode::FAILURE
                }
            }
        }
    }
}
