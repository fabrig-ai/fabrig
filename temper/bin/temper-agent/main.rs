//! The agent's binary.
fn main() -> std::process::ExitCode {
    skein_fail_stop::install();
    temper_agent_shell::main(temper_version::VERSION, temper_version::COMMIT)
}
