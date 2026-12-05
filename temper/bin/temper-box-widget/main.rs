//! A test-only box with the Widget playground (temper/docs/design/playground.md, 5.1).
fn main() -> std::process::ExitCode {
    skein_shell::helper::dispatch();
    skein_fail_stop::install();
    temper_box_shell::testing::widget_main(temper_version::VERSION, temper_version::COMMIT)
}
