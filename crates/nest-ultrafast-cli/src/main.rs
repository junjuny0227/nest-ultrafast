//! `nest-ultrafast build`: frontend (TypeScript → IR), translate (IR → Rust), cargo (Rust →
//! executable).

mod build;
mod diagnostics;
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
        /// Print the IR and the generated Rust instead of building.
        #[arg(long)]
        emit: bool,
        /// Build without optimizations (faster to compile).
        #[arg(long)]
        debug: bool,
    },
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Build {
            app,
            out,
            emit,
            debug,
        } => {
            match build::run(&build::Options {
                app,
                out,
                emit,
                debug,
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
