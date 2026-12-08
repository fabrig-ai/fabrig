//! Serve's native link file, derived without the connector's environment.
use std::{
    fs,
    net::SocketAddr,
    os::unix::{ffi::OsStrExt, fs::DirBuilderExt},
    path::{Path, PathBuf},
};

use rustix::fs::{Mode, open};
use temper_client_protocol_wire::LINK_PAGE;

use super::{DIRECTORY, check_private_directory, private_file, random_id, read_bounded};
use crate::link_file;

// Linux's system temporary directory, independent of either process's TMPDIR.
const FALLBACK_BASE: &str = "/tmp";
const SOURCE: &str = "could not prepare the managed Box local link source";

#[derive(Clone, Copy)]
pub(super) enum Choice<'a> {
    Data,
    Runtime(&'a Path),
    Fallback(u128),
}

/// The prepared location for serve's existing `link_file::keep`.
#[must_use]
pub struct ManagedSource {
    spelling: PathBuf,
    path: PathBuf,
    native: Native,
}

enum Native {
    Data,
    Runtime(PathBuf),
    Fallback { id: u128, root: PathBuf },
}

impl ManagedSource {
    /// `data` is serve's absolute spelling. Pass the captured XDG runtime
    /// setting, if present; a missing or relative Linux setting uses a fresh
    /// private runtime. Call only for a managed serve that can keep a local link.
    pub fn prepare(data: &Path, runtime: Option<&Path>) -> Result<Self, String> {
        let canonical = canonical(data).ok_or(SOURCE)?;
        let native = if !cfg!(target_os = "linux") {
            Native::Data
        } else if let Some(runtime) = runtime.filter(|path| path.is_absolute()) {
            Native::Runtime(runtime.into())
        } else {
            let id = random_id().map_err(|_| SOURCE)?;
            let root = fallback(id, &canonical).ok_or(SOURCE)?;
            fs::DirBuilder::new().mode(0o700).create(&root).map_err(|_| SOURCE)?;
            Native::Fallback { id, root }
        };
        let runtime = match &native {
            Native::Data => None,
            Native::Runtime(path) | Native::Fallback { root: path, .. } => Some(path.as_os_str().as_bytes()),
        };
        // Linux keys the filename by serve's spelling; macOS keeps it in DATA itself.
        let basis = if cfg!(target_os = "linux") { data } else { &canonical };
        let path = link_file::path(basis.as_os_str().as_bytes(), runtime, cfg!(target_os = "linux"))
            .expect("a prepared source can derive its native path");
        Ok(Self { spelling: data.into(), path, native })
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// After withdrawing `live`, remove the owned temporary runtime, if any.
    /// Ordinary native link files remain the caller's to forget as usual.
    pub fn finish(self) {
        if let Native::Fallback { root, .. } = self.native {
            let _ = fs::remove_dir_all(root);
        }
    }

    pub(super) fn choice(&self, data: &Path, canonical: &Path) -> Option<Choice<'_>> {
        if data.as_os_str().as_bytes() != self.spelling.as_os_str().as_bytes() {
            return None;
        }
        match &self.native {
            Native::Data => Some(Choice::Data),
            Native::Runtime(runtime) => Some(Choice::Runtime(runtime)),
            Native::Fallback { id, root } if *root == fallback(*id, canonical)? => Some(Choice::Fallback(*id)),
            Native::Fallback { .. } => None,
        }
    }
}

/// Pinned publication's link location. Rotation replaces the leaf, not the
/// publication; each read opens the current leaf from its checked parent.
pub(super) struct Link {
    path: PathBuf,
    fallback: Option<PathBuf>,
}

impl Link {
    pub(super) fn resolve(spelling: &Path, data: &Path, choice: Choice<'_>) -> Option<Self> {
        if canonical(spelling)?.as_path() != data {
            return None;
        }
        let (path, fallback) = match choice {
            Choice::Data if !cfg!(target_os = "linux") => {
                (link_file::path(data.as_os_str().as_bytes(), None, false)?, None)
            }
            Choice::Runtime(runtime) if cfg!(target_os = "linux") => (linux_link(spelling, runtime)?, None),
            Choice::Fallback(id) if cfg!(target_os = "linux") => {
                let root = fallback(id, data)?;
                (linux_link(spelling, &root)?, Some(root))
            }
            Choice::Data | Choice::Runtime(_) | Choice::Fallback(_) => return None,
        };
        Some(Self { path, fallback })
    }

    pub(super) fn read(&self, address: SocketAddr, user: u32) -> Option<Box<[u8]>> {
        let directory = if let Some(root) = &self.fallback {
            let root = open(root, DIRECTORY, Mode::empty()).ok()?;
            check_private_directory(&root, user).ok()?;
            super::child_directory(&root, "temper", false).ok()?
        } else {
            open(self.path.parent()?, DIRECTORY, Mode::empty()).ok()?
        };
        check_private_directory(&directory, user).ok()?;
        let file = private_file(&directory, Path::new(self.path.file_name()?), user).ok()?;
        let url = read_bounded(&file, usize::try_from(link_file::MOST).ok()?).ok()?;
        local_url(&url, address)
    }
}

pub(super) fn canonical(path: &Path) -> Option<PathBuf> {
    if path.is_absolute() { fs::canonicalize(path).ok() } else { None }
}

fn fallback(id: u128, data: &Path) -> Option<PathBuf> {
    let root = fs::canonicalize(FALLBACK_BASE).ok()?.join(format!("temper-box-connect-{id:032x}"));
    (!root.starts_with(data)).then_some(root)
}

fn linux_link(spelling: &Path, runtime: &Path) -> Option<PathBuf> {
    link_file::path(spelling.as_os_str().as_bytes(), Some(runtime.as_os_str().as_bytes()), true)
}

fn local_url(bytes: &[u8], address: SocketAddr) -> Option<Box<[u8]>> {
    let url = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    let mapping = jig_client_protocol_http::Mapping::with_page(b"/jig", LINK_PAGE).expect("Temper's local link page");
    let parsed = jig_client_protocol_http::printed(&mapping, url).ok()?;
    if std::str::from_utf8(&parsed.host).ok()?.parse::<SocketAddr>().ok()? != address {
        return None;
    }
    Some(url.into())
}
