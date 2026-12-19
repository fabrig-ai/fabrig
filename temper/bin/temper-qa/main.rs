//! The QA tool's binary.
fn main() -> std::process::ExitCode {
    skein_fail_stop::install();
    temper_qa_tool::main(temper_version::VERSION, temper_version::COMMIT)
}
