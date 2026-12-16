//! Fixtures for TUI starts and directories (temper/docs/design/client/tui/README.md, 4; temper/docs/design/client/tui/directory.md, 1).
use temper_client_tui::Origin;

#[must_use]
pub fn origin() -> Origin {
    Origin::Http("127.0.0.1:8367".parse().expect("origin"))
}

#[cfg(test)]
pub(crate) fn run_settings(engine: jig_client_shell_native::Engine, address: Origin) -> crate::run::Settings {
    use std::{os::unix::ffi::OsStrExt, path::Path};
    crate::run::Settings {
        engine,
        directory: Path::new("tui").join(super::deployment::relative(&address)).as_os_str().as_bytes().into(),
        preferences: Vec::new(),
        address,
        scheme: Some(temper_client_tui::Scheme::Dark),
        plain: false,
        version: Box::default(),
        boxed: false,
        link_file: None,
        attachment_root: None,
        download_directory: None,
        note: None,
        project: None,
        files: None,
        depth: skein_ui_screen_terminal::Depth::Indexed,
        size: skein_ui_screen::Size { rows: 24, columns: 80 },
        limits: crate::testing::stock(),
        opener: None,
        record: None,
        front: None,
    }
}
