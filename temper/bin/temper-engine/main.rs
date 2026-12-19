//! The engine's entry point.
fn main() -> std::process::ExitCode {
    skein_fail_stop::install();
    temper_engine_shell::main(temper_version::VERSION, temper_version::COMMIT)
}
