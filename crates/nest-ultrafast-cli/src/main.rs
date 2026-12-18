//! `nest-ultrafast build`: frontend (TypeScript → IR), translate (IR → LIR) and a copy of
//! the prebuilt engine with the program attached, without cargo; with `--native`, the
//! LIR printed as Rust and compiled by cargo into a native executable. `--target` takes
//! another platform's prebuilt engine. `nest-ultrafast check` stops before building.

mod build;
mod check;
mod diagnostics;
mod engine;
mod frontend;
mod paths;
mod report;
mod target;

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
    #[command(after_help = frontend::ENVIRONMENT_HELP)]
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
        // so `--engine --debug` and `--target --debug` need their own conflicts.
        #[arg(long, requires = "native", conflicts_with_all = ["engine", "target"])]
        debug: bool,
        /// Deprecated: engine mode is the default. Accepted so existing scripts keep
        /// working; it does the same as no flag.
        #[arg(long, conflicts_with = "native")]
        engine: bool,
        /// Build for another platform, with its prebuilt engine (from the installed
        /// `@nest-ultrafast/<platform>` package, or NEST_ULTRAFAST_ENGINE). Not with
        /// `--native`, which compiles for this machine only.
        #[arg(
            long,
            value_name = "PLATFORM",
            value_parser = clap::builder::PossibleValuesParser::new(target::names()),
            conflicts_with = "native"
        )]
        target: Option<String>,
    },
    /// Report what `build` would report, without building: the located diagnostics, or
    /// a summary when the application is supported. Exit status 0 supported, 1 not,
    /// 2 usage or environment error.
    #[command(after_help = frontend::ENVIRONMENT_HELP)]
    Check {
        /// Application root (the directory with tsconfig.json).
        #[arg(long, default_value = ".")]
        app: PathBuf,
        /// Print the outcome as one JSON document on stdout instead of text on stderr
        /// (the same exit status).
        #[arg(long)]
        json: bool,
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
            target,
        } => {
            match build::run(&build::Options {
                app,
                out,
                emit,
                debug,
                native,
                // clap accepts only the table's names.
                target: target.as_deref().and_then(target::find),
            }) {
                Ok(code) => code,
                Err(error) => {
                    eprintln!("error: {error:#}");
                    ExitCode::FAILURE
                }
            }
        }
        Command::Check { app, json } => check::run(&app, json),
    }
}
