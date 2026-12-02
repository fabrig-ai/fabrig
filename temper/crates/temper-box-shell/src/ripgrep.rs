//! The box's ripgrep decision and child command (temper/docs/design/protocol/setup/box.md, 1).
use crate::{Directories, EnvironmentEntry, path};
use std::path::PathBuf;
use temper_box_machine::host::Ripgrep;
use temper_fetch::ripgrep::{VERSION, directory};

fn needs_fetch(path: Option<&[u8]>, find: impl FnOnce(Option<&[u8]>) -> Option<PathBuf>) -> bool {
    path.is_some() && find(path).is_none()
}

pub(crate) fn settings(
    environment: &[EnvironmentEntry],
    directories: &Directories,
    find: impl FnOnce(Option<&[u8]>) -> Option<PathBuf>,
) -> Option<Ripgrep> {
    let path = temper_shell::environment::PATH.value(environment);
    needs_fetch(path, find).then(|| Ripgrep {
        args: [b"internal".as_slice().into(), b"fetch-ripgrep".as_slice().into()]
            .into_iter()
            .chain(directories.flags().into_vec())
            .collect(),
        version: VERSION.as_bytes().into(),
    })
}

/// The box which supervises the fetch also makes the pin available to future agent runs.
pub(crate) fn agents_path(
    environment: &mut [EnvironmentEntry],
    under_box: bool,
    cache: &[u8],
    find: impl FnOnce(Option<&[u8]>) -> Option<PathBuf>,
) {
    if under_box
        && let Some((_, value)) = environment.iter_mut().find(|(name, _)| name.as_ref() == b"PATH")
        && needs_fetch(Some(value), find)
    {
        let mut updated = value.to_vec();
        updated.push(b':');
        updated.extend_from_slice(&directory(cache));
        *value = updated.into_boxed_slice();
    }
}

pub(crate) fn fetch(directories: &Directories, environment: &[EnvironmentEntry]) -> Result<u8, String> {
    use skein_forge::forgejo::pin::Platform;

    let platform = if cfg!(target_os = "macos") { Platform::Macos } else { Platform::Linux };
    let trust = skein_shell::Trust::Machine {
        ssl_cert_file: temper_shell::environment::SSL_CERT_FILE.value(environment).map(|value| path(value).into()),
    };
    temper_fetch_shell::fetch::ripgrep(
        &jig_protocol_config::stock().io,
        &trust,
        path(&directories.cache),
        platform,
        std::env::consts::ARCH,
    )
    .map(|()| 0)
    .map_err(|why| format!("{}\n", why.words()))
}

#[cfg(test)]
mod tests;
