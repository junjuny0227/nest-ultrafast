//! `nest-ultrafast-engine`: see the crate documentation of `nest_ultrafast_engine`.

fn main() -> std::process::ExitCode {
    // Referenced so that the linker keeps the marker in the binary.
    std::hint::black_box(&nest_ultrafast_engine::ENGINE_MARKER);
    nest_ultrafast_engine::main()
}
