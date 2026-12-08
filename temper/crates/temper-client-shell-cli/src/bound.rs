//! Box-bound ctl directories (temper/docs/design/protocol/setup/box-connect.md, 3).
//! All record I/O is relative to the checked directory descriptor. The directory's flock,
//! not a record's inode, serializes authorization and kept-request updates.
mod disk;
#[cfg(test)]
mod tests;

use jig_client_shell_native::Shell;
use skein_io::kernel::Fd;
use skein_lib::{Secret, bytes::hex_digit, sha256::Sha256};
use skein_shell::Clock;
use std::{
    ffi::OsStr,
    fs::{self, File},
    os::{fd::IntoRawFd, unix::ffi::OsStrExt},
    path::{Component, Path, PathBuf},
};
use temper_shell::directories::{EnvironmentEntry, state_home};

const BINDING: &str = "box-binding";
const AUTHORIZATION: &str = "box-authorization";
const STORE: &str = "box-store";
const PRIVATE: [&str; 3] = [BINDING, AUTHORIZATION, STORE];
const LEGACY: [&str; 4] = ["address", "token", "store", "party"];
const NAMESPACE: &str = "temper/ctl/boxes";
const PATH_BYTES: usize = 4096;
const ID_BYTES: usize = 16;
const PARTY_BYTES: usize = 8;
const BEARER_BYTES: usize = 40;
const BINDING_TAG: &[u8] = b"box-binding\x01";
const AUTHORIZATION_TAG: &[u8] = b"box-authorization\x01";
const AUTHORIZATION_BYTES: usize = AUTHORIZATION_TAG.len() + PARTY_BYTES + BEARER_BYTES;
const UNSAFE: &str = "Box ctl directory is unsafe or at the wrong path";
const NO_BINDING: &str = "Box ctl directory has no valid binding";
const NO_STATE: &str = "Box ctl needs an absolute XDG_STATE_HOME or HOME";
const BAD_AUTHORIZATION: &str = "Box ctl has an invalid authorization record";
const LOCK_REQUIRED: &str = "Box ctl needs the directory lock for this operation";

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Binding {
    data: PathBuf,
    deployment: [u8; ID_BYTES],
    key: String,
}

impl Binding {
    /// Resolve the effective data spelling while the local data directory exists.
    pub(crate) fn new(data: &Path, deployment: [u8; ID_BYTES]) -> Result<Self, String> {
        let data = data.canonicalize().map_err(|_| "Box data directory could not be resolved")?;
        if !data.is_dir() {
            return Err("Box data path is not a directory".into());
        }
        Self::from_canonical(data, deployment).ok_or_else(|| "Box data path cannot be bound".into())
    }

    fn from_canonical(data: PathBuf, deployment: [u8; ID_BYTES]) -> Option<Self> {
        let path = data.as_os_str().as_bytes();
        if !data.is_absolute()
            || path.len() > PATH_BYTES
            || path.contains(&0)
            || data.components().any(|c| matches!(c, Component::ParentDir))
            || data.components().collect::<PathBuf>().as_os_str().as_bytes() != path
        {
            return None;
        }
        let mut digest = Sha256::new();
        digest.update(path);
        digest.update(&deployment);
        let key = digest
            .finish()
            .into_iter()
            .flat_map(|byte| [char::from(hex_digit(byte >> 4)), char::from(hex_digit(byte))])
            .collect();
        Some(Self { data, deployment, key })
    }

    pub(crate) fn data(&self) -> &Path {
        &self.data
    }

    pub(crate) fn deployment(&self) -> [u8; ID_BYTES] {
        self.deployment
    }

    pub(crate) fn key(&self) -> &str {
        &self.key
    }

    /// Compute the absolute ctl path for skill preflight, without making directories or files.
    pub(crate) fn path(&self, environment: &[EnvironmentEntry]) -> Result<PathBuf, String> {
        self.path_in(&state_home(environment).ok_or(NO_STATE)?)
    }

    fn path_in(&self, state: &Path) -> Result<PathBuf, String> {
        let ctl = state.join(NAMESPACE).join(self.key());
        let bytes = ctl.as_os_str().as_bytes();
        if bytes.len() > PATH_BYTES || bytes.contains(&0) {
            return Err("Box ctl path cannot be bound".into());
        }
        Ok(ctl)
    }

    fn encode(&self) -> Vec<u8> {
        [BINDING_TAG, &self.deployment, self.data.as_os_str().as_bytes()].concat()
    }

    fn read(file: &File) -> Result<Self, String> {
        let bytes = disk::read(file, BINDING, BINDING_TAG.len() + ID_BYTES + PATH_BYTES)?.ok_or(NO_BINDING)?;
        let (deployment, path) =
            bytes.strip_prefix(BINDING_TAG).and_then(<[u8]>::split_first_chunk::<ID_BYTES>).ok_or(NO_BINDING)?;
        Self::from_canonical(PathBuf::from(OsStr::from_bytes(path)), *deployment).ok_or_else(|| NO_BINDING.into())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Authorization {
    pub(crate) party: u64,
    pub(crate) bearer: Option<Secret>,
}

impl Authorization {
    fn decode(bytes: &[u8]) -> Result<Self, String> {
        let (party, bearer) = bytes
            .strip_prefix(AUTHORIZATION_TAG)
            .and_then(<[u8]>::split_first_chunk::<PARTY_BYTES>)
            .ok_or(BAD_AUTHORIZATION)?;
        let bearer = match bearer.len() {
            0 => None,
            BEARER_BYTES => Some(Secret::new(bearer.into())),
            _ => return Err(BAD_AUTHORIZATION.into()),
        };
        Ok(Self { party: u64::from_be_bytes(*party), bearer })
    }

    fn encode(&self) -> Result<Secret, String> {
        let bearer = self.bearer.as_ref().map_or(&[][..], Secret::expose);
        if self.bearer.as_ref().is_some_and(|bearer| bearer.len() != BEARER_BYTES) {
            return Err(BAD_AUTHORIZATION.into());
        }
        Ok(Secret::new([AUTHORIZATION_TAG, &self.party.to_be_bytes(), bearer].concat().into_boxed_slice()))
    }
}

/// The validated inode, with its flock if this call writes. Keep it through the last
/// directory effect, then drop it and all duplicates to release the lock.
pub(crate) struct BoundDirectory {
    file: File,
    state: PathBuf,
    binding: Binding,
    locked: bool,
}

impl BoundDirectory {
    /// Setup alone may create a binding, and only on a newly made directory.
    pub(crate) fn setup(binding: Binding, environment: &[EnvironmentEntry], clock: &Clock) -> Result<Self, String> {
        let state = state_home(environment).ok_or(NO_STATE)?;
        let _path = binding.path_in(&state)?;
        let namespace = disk::namespace(&state, true)?;
        let fresh = disk::make_directory(&namespace, binding.key())?;
        let file = disk::private_child(&namespace, binding.key())?;
        disk::lock(&file, clock)?;
        let bound = Self { file, state, binding, locked: true };
        bound.check_layout()?;
        if fresh {
            if disk::has_any(&bound.file, &PRIVATE)? {
                return Err(NO_BINDING.into());
            }
            disk::publish(&bound.file, BINDING, &bound.binding.encode(), true, |_| bound.check_layout())?;
        }
        if Binding::read(&bound.file)? != bound.binding {
            return Err(NO_BINDING.into());
        }
        // Settle a visible binding if an earlier parent sync failed.
        disk::sync_directory(&namespace)?;
        disk::sync_directory(&bound.file)?;
        Ok(bound)
    }

    /// `Ok(None)` is manual; an unsafe, mixed or relocated bound directory is never manual.
    /// Use the same `locked` decision as ctl's call class, except setup always locks.
    pub(crate) fn open(
        directory: &Path,
        environment: &[EnvironmentEntry],
        locked: bool,
        clock: &Clock,
    ) -> Result<Option<Self>, String> {
        Self::open_inner(directory, state_home(environment), locked.then_some(clock))
    }

    pub(crate) fn classify(directory: &Path, state: Option<PathBuf>) -> Result<Option<Self>, String> {
        Self::open_inner(directory, state, None)
    }

    fn open_inner(directory: &Path, state: Option<PathBuf>, lock: Option<&Clock>) -> Result<Option<Self>, String> {
        let managed = state.as_ref().is_some_and(|state| disk::in_namespace(directory, &state.join(NAMESPACE)));
        let leaf = directory.file_name();
        let file = leaf.and_then(|leaf| disk::open_leaf(directory, leaf).ok());
        let recognized = if let Some(file) = &file {
            disk::has_any(file, &PRIVATE)?
        } else {
            // Detection only. A symlink at the final name is never an acceptable bound root.
            PRIVATE.iter().any(|name| fs::symlink_metadata(directory.join(name)).is_ok())
        };
        if !managed && !recognized {
            return Ok(None);
        }
        let file = file.ok_or(UNSAFE)?;
        let state = state.ok_or(NO_STATE)?;
        disk::private_directory(&file, true)?;
        if let Some(clock) = lock {
            disk::lock(&file, clock)?;
        }
        let binding = Binding::read(&file)?;
        if leaf != Some(OsStr::new(binding.key())) {
            return Err(UNSAFE.into());
        }
        let bound = Self { file, state, binding, locked: lock.is_some() };
        bound.check_layout()?;
        Ok(Some(bound))
    }

    pub(crate) fn binding(&self) -> &Binding {
        &self.binding
    }

    /// For an ordinary call, acquire the writer lock on the checked open description
    /// once the call's parsed class is known. The shell schedules a contended retry.
    pub(crate) fn try_lock(&mut self) -> Result<bool, String> {
        if !self.locked {
            self.locked = disk::try_lock(&self.file)?;
        }
        if self.locked {
            self.check()?;
        }
        Ok(self.locked)
    }

    /// Recheck that the original inode still sits at its key and still holds this binding.
    pub(crate) fn check(&self) -> Result<(), String> {
        self.check_layout()?;
        if Binding::read(&self.file)? != self.binding {
            return Err(NO_BINDING.into());
        }
        Ok(())
    }

    fn check_layout(&self) -> Result<(), String> {
        let namespace = disk::namespace(&self.state, false)?;
        let file = disk::private_child(&namespace, self.binding.key())?;
        if !disk::same_directory(&self.file, &file)? {
            return Err(UNSAFE.into());
        }
        if disk::has_any(&self.file, &LEGACY)? {
            return Err("Box ctl refuses a directory with legacy ctl files".into());
        }
        for name in PRIVATE {
            disk::check_entry(&self.file, name)?;
        }
        Ok(())
    }

    pub(crate) fn authorization(&self) -> Result<Option<Authorization>, String> {
        self.check()?;
        self.read_authorization()
    }

    fn read_authorization(&self) -> Result<Option<Authorization>, String> {
        let bytes = disk::read(&self.file, AUTHORIZATION, AUTHORIZATION_BYTES)?.map(Secret::new);
        bytes.as_ref().map(|bytes| Authorization::decode(bytes.expose())).transpose()
    }

    pub(crate) fn publish_authorization(&self, authorization: &Authorization) -> Result<(), String> {
        self.publish_with(authorization, |_| Ok(()))
    }

    /// Recheck the live setup selection after syncing the temporary record,
    /// just before its rename makes the authorization callable.
    pub(crate) fn publish_authorization_checked(
        &self,
        authorization: &Authorization,
        mut check: impl FnMut() -> Result<(), String>,
    ) -> Result<(), String> {
        self.publish_with(authorization, |stage| match stage {
            disk::Checkpoint::BeforeRename => check(),
            disk::Checkpoint::BeforeDirectorySync => Ok(()),
        })
    }

    fn publish_with(
        &self,
        authorization: &Authorization,
        mut checkpoint: impl FnMut(disk::Checkpoint) -> Result<(), String>,
    ) -> Result<(), String> {
        self.require_lock()?;
        if self.authorization()?.is_some_and(|saved| saved.party != authorization.party) {
            return Err("Box ctl cannot change its bound party".into());
        }
        let bytes = authorization.encode()?;
        disk::publish(&self.file, AUTHORIZATION, bytes.expose(), false, |stage| {
            self.check()?;
            checkpoint(stage)
        })
    }

    /// Settle the verified visible authorization, without changing its bytes or minting again.
    pub(crate) fn resync_authorization(&self, authorization: &Authorization) -> Result<(), String> {
        self.require_lock()?;
        self.check()?;
        let record = disk::read_open(&self.file, AUTHORIZATION, AUTHORIZATION_BYTES)?.ok_or(BAD_AUTHORIZATION)?;
        if Authorization::decode(&record.bytes)? != *authorization {
            return Err("Box ctl authorization changed before sync".into());
        }
        record.sync()?;
        disk::sync_directory(&self.file)
    }

    /// Preserve the party, even on a rerun after a directory-sync failure.
    pub(crate) fn clear_bearer(&self) -> Result<(), String> {
        self.require_lock()?;
        if let Some(mut authorization) = self.authorization()? {
            if authorization.bearer.take().is_some() {
                self.publish_authorization(&authorization)?;
            } else {
                self.resync_authorization(&authorization)?;
            }
        }
        Ok(())
    }

    /// Duplicate the checked open description, sharing the flock instead of acquiring it again.
    pub(crate) fn duplicate(&self) -> Result<File, String> {
        self.check()?;
        self.file.try_clone().map_err(|_| "Box ctl could not share its directory".into())
    }

    /// Use only after the owner check, and only for a call that owns the write lock.
    /// The native shell closes this duplicate; it neither opens nor keeps a token file.
    pub(crate) fn adopt_store(&self, shell: &mut Shell, seed: u64) -> Result<(), String> {
        self.require_lock()?;
        let file = self.duplicate()?;
        shell.adopt_store(Fd::new(file.into_raw_fd()), skein_shell::effective_user(), seed, STORE.as_bytes().into());
        Ok(())
    }

    /// Offline pending needs neither authorization nor a connection nor a write lock.
    pub(crate) fn records(&self, max: u32) -> Result<Vec<jig_client::Record>, String> {
        self.check()?;
        match disk::read(&self.file, STORE, skein_lib::length::usize_of(max))? {
            Some(bytes) => jig_client_shell_native::store_records(&bytes)
                .ok_or_else(|| "Box ctl kept-request store is invalid".into()),
            None => Ok(Vec::new()),
        }
    }

    fn require_lock(&self) -> Result<(), String> {
        self.locked.then_some(()).ok_or_else(|| LOCK_REQUIRED.into())
    }
}
