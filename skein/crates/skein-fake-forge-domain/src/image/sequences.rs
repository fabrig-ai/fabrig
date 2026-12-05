//! Opt-in CI pace, in repository slot order. No table means parallel checks.
use super::{Domain, Reader, Refusal, Sink, codec};
use crate::Limits;
use skein_lib::{List, usize_of};

const SECTION: &[u8; 8] = b"CISEQ001";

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
