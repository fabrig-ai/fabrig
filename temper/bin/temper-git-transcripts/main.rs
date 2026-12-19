//! The git transcripts tool's binary.
fn main() -> std::process::ExitCode {
    skein_fail_stop::install();
    temper_git_transcripts_tool::main(temper_version::VERSION, temper_version::COMMIT)
}
