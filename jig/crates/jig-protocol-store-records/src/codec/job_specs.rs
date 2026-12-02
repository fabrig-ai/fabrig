//! The store-only context for a job's opaque bytes (jig/docs/design/protocol/store/job-specs.md, 3–4).
use super::layouts::ReadWork;
use crate::tasks_v13 as wire;
use alloc::boxed::Box;
use skein_codec::layout::Plan;
use skein_lib::Map;

#[derive(Debug)]
pub enum JobSpecs<'a> {
    Undeclared,
    Write(u16),
    Read { version: u16, binary: u16, keeping: &'a [u16], plans: &'a Map<u16, Plan>, work: &'a mut ReadWork },
}

impl JobSpecs<'_> {
    pub(crate) fn borrow(&mut self) -> JobSpecs<'_> {
        match self {
            Self::Undeclared => JobSpecs::Undeclared,
            Self::Write(id) => JobSpecs::Write(*id),
            Self::Read { version, binary, keeping, plans, work } => {
                JobSpecs::Read { version: *version, binary: *binary, keeping, plans, work }
            }
        }
    }

    pub(super) fn writing(&self) -> Option<u16> {
        match self {
            Self::Write(id) => Some(*id),
            Self::Undeclared | Self::Read { .. } => None,
        }
    }

    pub(super) fn reading(&self) -> bool {
        match self {
            Self::Read { .. } => true,
            Self::Undeclared | Self::Write(_) => false,
        }
    }

    pub(super) fn limits(&self, limits: &wire::Limits) -> wire::Limits {
        let mut read = *limits;
        if self.reading() {
            // The kept bytes may shrink; judge the configured bound after conversion.
            read.job_spec_bytes = wire::CEILINGS.job_spec_bytes;
        }
        read
    }

    pub(super) fn read(
        &mut self,
        layout: Option<u16>,
        bytes: Box<[u8]>,
        bound: u32,
    ) -> Result<Box<[u8]>, wire::Problem> {
        match self {
            Self::Read { version, binary, keeping, plans, work } => {
                let id = layout.unwrap_or(*version);
                if id != *binary && !keeping.contains(&id) {
                    // A spec the store cannot convert is still part of a readable task.
                    let Some(plan) = plans.get(&id) else { return Ok(bytes) };
                    if work.convert(plan, &bytes).is_err() {
                        return Ok(bytes);
                    }
                    check_bound(work.bytes(), bound)?;
                    return Ok(Box::from(work.bytes()));
                }
            }
            Self::Undeclared | Self::Write(_) => {}
        }
        check_bound(&bytes, bound)?;
        Ok(bytes)
    }
}

fn check_bound(bytes: &[u8], bound: u32) -> Result<(), wire::Problem> {
    if bytes.len() > skein_lib::length::usize_of(bound) {
        return Err(wire::paths::JOB_SPEC_BYTES.problem(skein_codec::Reason::Bound));
    }
    Ok(())
}
