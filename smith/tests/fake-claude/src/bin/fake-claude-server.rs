//! Scripted MCP peer entry point.

fn main() -> std::process::ExitCode {
    skein_fail_stop::install();
    smith_fake_claude::server_main()
}
