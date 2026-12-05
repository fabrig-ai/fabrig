//! Opt-in CI sequence and head pace settings, in repository slot order.
use super::{Domain, Reader, Refusal, Sink, codec};
use crate::Limits;
use crate::api::{HEAD_PACES, HeadPace};
use skein_lib::{List, usize_of};

const SECTION: &[u8; 8] = b"CISEQ001";
const HEAD_PACE: &[u8; 8] = b"CIPACE01";

pub(super) fn put(out: &mut Sink, domain: &Domain) {
    if !present(domain) {
        return;
    }
    out.put(SECTION);
    out.u32(domain.repositories.len());
    for (_, repository) in &domain.repositories {
        out.flag(repository.checks.sequence.is_some());
        if let Some(sequence) = &repository.checks.sequence {
            out.len(sequence.len());
            for range in sequence {
                out.flag(range.is_some());
                if let Some((min, max)) = range {
                    out.u64(min.as_nanos());
                    out.u64(max.as_nanos());
                }
            }
        }
    }
}

fn present(domain: &Domain) -> bool {
    for (_, repository) in &domain.repositories {
        if repository.checks.sequence.is_some() {
            return true;
        }
    }
    false
}

pub(super) fn get(input: &mut Reader<'_>, domain: &mut Domain, limits: &Limits) -> Result<(), Refusal> {
    let mut section = input.clone();
    if section.bytes(8) != Some(SECTION.as_slice()) {
        return Ok(());
    }
    *input = section;
    codec::require(codec::u32(input)? == domain.repositories.len(), "check sequence repositories")?;
    for index in 0..domain.repositories.len() {
        if !codec::flag(input)? {
            continue;
        }
        let count = codec::count(input, limits.contexts, "check sequence ranges")?;
        let (id, _) = domain.repositories.iter().nth(usize_of(index)).expect("bounded repository");
        let repository = domain.repositories.get_mut(id).expect("retained repository");
        codec::require(usize_of(count) == repository.checks.contexts.len(), "check sequence ranges")?;
        let mut sequence = List::with_capacity(count);
        for _ in 0..count {
            let range =
                if codec::flag(input)? { Some((codec::duration(input)?, codec::duration(input)?)) } else { None };
            sequence.push(range).expect("bounded ranges");
        }
        repository.checks.sequence = Some(sequence.into_boxed());
        crate::ci::validate_sequence(&repository.checks, limits).or(Err(Refusal::Malformed("check sequence")))?;
    }
    Ok(())
}

/// Keep the sequence-only encoding when there are no head pace rules.
pub(super) fn put_head_pace(out: &mut Sink, domain: &Domain) {
    if !head_pace_present(domain) {
        return;
    }
    out.put(HEAD_PACE);
    out.u32(domain.repositories.len());
    for (_, repository) in &domain.repositories {
        out.len(repository.checks.head_pace.len());
        for rule in &repository.checks.head_pace {
            out.bytes(&rule.path);
            out.u64(rule.min.as_nanos());
            out.u64(rule.max.as_nanos());
        }
    }
}

fn head_pace_present(domain: &Domain) -> bool {
    for (_, repository) in &domain.repositories {
        if !repository.checks.head_pace.is_empty() {
            return true;
        }
    }
    false
}

pub(super) fn get_head_pace(input: &mut Reader<'_>, domain: &mut Domain, limits: &Limits) -> Result<(), Refusal> {
    let mut section = input.clone();
    if section.bytes(8) != Some(HEAD_PACE.as_slice()) {
        return Ok(());
    }
    *input = section;
    codec::require(codec::u32(input)? == domain.repositories.len(), "head pace repositories")?;
    for index in 0..domain.repositories.len() {
        let count = codec::count(input, HEAD_PACES, "head pace rules")?;
        if count == 0 {
            continue;
        }
        let mut rules = List::with_capacity(count);
        for _ in 0..count {
            let path = codec::bytes(input, limits.name_bytes, "head pace path")?;
            let min = codec::duration(input)?;
            let max = codec::duration(input)?;
            rules.push(HeadPace { path, min, max }).expect("bounded head pace rules");
        }
        let (id, _) = domain.repositories.iter().nth(usize_of(index)).expect("bounded repository");
        let repository = domain.repositories.get_mut(id).expect("retained repository");
        repository.checks.head_pace = rules.into_boxed();
        crate::ci::validate_sequence(&repository.checks, limits).or(Err(Refusal::Malformed("head pace rules")))?;
    }
    Ok(())
}
