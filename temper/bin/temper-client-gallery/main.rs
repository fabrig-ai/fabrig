//! The gallery tool's binary.
fn main() -> std::process::ExitCode {
    skein_fail_stop::install();
    temper_client_gallery_tool::main(temper_version::VERSION, temper_version::COMMIT)
}
