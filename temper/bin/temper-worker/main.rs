//! The worker's binary.
fn main() -> std::process::ExitCode {
    skein_shell::helper::dispatch();
    skein_fail_stop::install();
    temper_worker_shell::main(temper_version::VERSION, temper_version::COMMIT)
}
