//! An overlay of method files (temper/docs/design/domain/worker/jobs.md, 2).
use alloc::boxed::Box;
use skein_lib::Set;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Request {
    pub message: Box<[u8]>,
    pub files: Box<[File]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct File {
    pub path: Box<[u8]>,
    pub text: Box<[u8]>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Directory {
    Temper,
    Ways,
    Charters,
}

impl Request {
    #[must_use]
    pub fn valid(&self) -> bool {
        if self.files.is_empty() {
            return false;
        }
        let Ok(count) = u32::try_from(self.files.len()) else { return false };
        let mut paths = Set::with_capacity(count);
        for file in &self.files {
            if split(&file.path).is_none() || paths.contains(&file.path) {
                return false;
            }
            paths.insert(file.path.clone()).expect("one path per file");
        }
        true
    }
}

#[must_use]
pub fn split(path: &[u8]) -> Option<(Directory, &[u8])> {
    let name = path.strip_prefix(b".temper/")?;
    if name == b"ways.toml" {
        return Some((Directory::Temper, name));
    }
    let (directory, name, suffix) = if let Some(name) = name.strip_prefix(b"ways/") {
        (Directory::Ways, name, b".toml".as_slice())
    } else {
        (Directory::Charters, name.strip_prefix(b"charters/")?, b".md".as_slice())
    };
    let stem = name.strip_suffix(suffix)?;
    if stem.is_empty() || stem.contains(&b'/') || stem.contains(&0) { None } else { Some((directory, name)) }
}

/// A single branch name, never a refspec, wildcard or a revision expression.
#[must_use]
pub fn valid_publication_branch(branch: &[u8]) -> bool {
    !branch.is_empty()
        && !branch.starts_with(b"-")
        && !branch.starts_with(b"refs/")
        && !branch.ends_with(b".")
        && skein_lib::bytes::find(branch, b"..").is_none()
        && skein_lib::bytes::find(branch, b"@{").is_none()
        && crate::documents::valid_components(branch)
}

pub(crate) fn fits(repository: &crate::Repository, branch: &[u8], request: &Request, limits: &crate::Limits) -> bool {
    repository.push.as_deref() == Some(branch)
        && repository.expected.is_some()
        && repository.save.is_none()
        && !repository.copy
        && !repository.admit
        && request.valid()
        && skein_lib::len_u64(request.message.len()) <= u64::from(limits.message_bytes)
}

pub(crate) fn publication_fits(
    repository: &crate::Repository,
    branch: &[u8],
    request: &Request,
    limits: &crate::Limits,
) -> bool {
    repository.push.is_none()
        && repository.save.is_none()
        && repository.prefixes.is_empty()
        && repository.expected.is_none()
        && repository.landing.is_none()
        && repository.delivered.is_none()
        && repository.pin.is_none()
        && repository.offer.is_none()
        && !repository.copy
        && repository.admit
        && skein_lib::len_u64(branch.len()) <= u64::from(limits.name_bytes)
        && valid_publication_branch(branch)
        && request.valid()
        && skein_lib::len_u64(request.message.len()) <= u64::from(limits.message_bytes)
}
