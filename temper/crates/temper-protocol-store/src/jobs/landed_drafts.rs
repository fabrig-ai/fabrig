//! Erase landed drafts at open (temper/docs/design/protocol/store-versions.md, 1).
use super::refusal;
use alloc::boxed::Box;
use jig_protocol_store::{JobAnswer, JobPage, JobRefusal, JobWrite};
use skein_lib::List;

pub(super) fn page(page: &JobPage) -> Result<JobAnswer, JobRefusal> {
    let mut writes = List::uncapped();
    let mut bytes = page.room.bytes;
    let mut last = None;
    for row in &page.rows {
        let write = JobWrite::Erase { key: row.key.clone() };
        let cost = write.bytes();
        if writes.len() == page.room.writes || cost > bytes {
            let Some(key) = last else {
                return Err(refusal(Some(row.key.clone()), "row exceeds the landed drafts job edge"));
            };
            let counts = Box::new([u64::from(writes.len())]);
            return Ok(JobAnswer { writes: writes.into_boxed(), through: Some(Box::from(key)), counts });
        }
        bytes = bytes.checked_sub(cost).expect("erase fits the remaining room");
        writes.push(write).expect("uncapped job writes");
        last = Some(row.key.as_ref());
    }
    let counts = Box::new([u64::from(writes.len())]);
    Ok(JobAnswer { writes: writes.into_boxed(), through: None, counts })
}
