//! Captured base commits that an image cannot recover from its branch tips.
use super::{
    Refusal,
    codec::{Sink, count, optional_u64, require, u64},
};
use crate::{Domain, Limits, store::Repository};
use skein_lib::Reader;

pub(super) const SECTION: &[u8; 8] = b"PULLBASE";

pub(super) fn put(out: &mut Sink, domain: &Domain) {
    let mut present = false;
    for (_, repository) in &domain.repositories {
        if different_bases(repository) != 0 {
            present = true;
            break;
        }
    }
    if !present {
        return;
    }
    out.put(SECTION);
    for (_, repository) in &domain.repositories {
        out.u32(different_bases(repository));
        for (number, item) in &repository.items {
            if let Some(pull) = &item.pull
                && pull.base_at_push != repository.branches.get(&*pull.base).copied()
            {
                out.u64(*number);
                out.optional_u64(pull.base_at_push);
            }
        }
    }
}

fn different_bases(repository: &Repository) -> u32 {
    let mut total = 0u32;
    for (_, item) in &repository.items {
        if let Some(pull) = &item.pull
            && pull.base_at_push != repository.branches.get(&*pull.base).copied()
        {
            total = total.checked_add(1).expect("bounded pull requests");
        }
    }
    total
}

pub(super) fn get(input: &mut Reader<'_>, domain: &mut Domain, limits: &Limits) -> Result<(), Refusal> {
    for (_, repository) in &mut domain.repositories {
        let mut previous = 0;
        for _ in 0..count(input, limits.items, "pull bases")? {
            let number = u64(input)?;
            require(number > previous, "pull base order")?;
            previous = number;
            let base = optional_u64(input)?;
            if let Some(commit) = base {
                require(repository.has.contains(&commit), "pull base commit")?;
            }
            let item = repository.items.get_mut(&number).ok_or(Refusal::Malformed("pull base item"))?;
            let pull = item.pull.as_mut().ok_or(Refusal::Malformed("pull base item"))?;
            pull.base_at_push = base;
        }
    }
    Ok(())
}
