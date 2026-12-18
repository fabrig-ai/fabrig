//! Full refs and commit dates in the fake forge's image (skein/docs/design/testing/fakes/forge.md, 2.7).
use super::{
    Refusal,
    codec::{Sink, bytes, count, require, u64},
};
use crate::{Domain, Limits};
use skein_lib::{Reader, Wall, usize_of};

const SECTION: &[u8; 8] = b"REFCTS01";

pub(super) fn put(out: &mut Sink, domain: &Domain) {
    if !present(domain) {
        return;
    }
    out.put(SECTION);
    for (_, repository) in &domain.repositories {
        out.u32(repository.refs.len());
        for (name, commit) in &repository.refs {
            out.bytes(name);
            out.u64(*commit);
        }
    }
    for (id, commit) in &domain.commits {
        out.u64(*id);
        out.u64(commit.time);
    }
}

pub(super) fn get(input: &mut Reader<'_>, domain: &mut Domain, limits: &Limits) -> Result<(), Refusal> {
    if input.is_empty() {
        return Ok(());
    }
    require(input.bytes(8) == Some(SECTION.as_slice()), "trailing bytes")?;
    for position in 0..domain.repositories.len() {
        let (id, _) = domain.repositories.iter().nth(usize_of(position)).expect("retained repository");
        let repository = domain.repositories.get_mut(id).expect("retained repository");
        for _ in 0..count(input, limits.branches, "refs")? {
            let name = bytes(input, limits.name_bytes, "ref")?;
            let commit = u64(input)?;
            require(crate::git::other_ref(&name) && repository.has.contains(&commit), "ref")?;
            require(repository.refs.insert(name, commit).expect("bounded refs").is_none(), "duplicate ref")?;
        }
    }
    let mut previous = 0;
    for _ in 0..domain.commits.len() {
        let id = u64(input)?;
        require(id > previous, "commit date order")?;
        previous = id;
        let commit = domain.commits.get_mut(&id).ok_or(Refusal::Malformed("commit date id"))?;
        commit.time = u64(input)?;
        require(commit.time <= Wall::from_nanos(u64::MAX).as_secs(), "commit time")?;
    }
    Ok(())
}

fn present(domain: &Domain) -> bool {
    if domain.apps.is_some() || domain.users.is_some() {
        return true;
    }
    for (_, repository) in &domain.repositories {
        if !repository.refs.is_empty() {
            return true;
        }
    }
    for (_, commit) in &domain.commits {
        if commit.time != 0 {
            return true;
        }
    }
    false
}
