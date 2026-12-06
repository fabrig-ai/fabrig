//! Backfill the wall index before the forge opens (temper/docs/design/domain/landing-history.md, 5.4).
use super::refusal;
use crate::{Bounds, keys, records};
use alloc::boxed::Box;
use jig_protocol_store::{JobAnswer, JobPage, JobRefusal, JobWrite};
use skein_lib::List;
use temper_engine_domain_forge_vocabulary::{Key, Stored, history::WallIndex};

pub(super) fn page(page: &JobPage, bounds: &Bounds) -> Result<JobAnswer, JobRefusal> {
    let mut writes = List::uncapped();
    let mut bytes = page.room.bytes;
    let mut last = None;
    let key_bytes = keys::largest(bounds.forge()).expect("checked store bounds");
    for row in &page.rows {
        let Ok(Stored::HistoryEvent(event)) = records::decode(&row.value, bounds) else {
            return Err(refusal(Some(row.key.clone()), "unreadable history event"));
        };
        let key = Key::HistoryEvent { project: event.project, number: event.number };
        if keys::decode(&row.key, bounds.forge()) != Some(key) {
            return Err(refusal(Some(row.key.clone()), "history event does not match its key"));
        }
        let wall = WallIndex::from_event(&event);
        let wall_write = JobWrite::Put {
            key: keys::encode(&wall.key(), key_bytes).expect("wall key fits"),
            value: records::encode(&Stored::HistoryWall(wall)),
        };
        let change = event.change_index();
        let change_key = Key::HistoryChange { project: change.project, change: change.change, number: change.number };
        let change_write = JobWrite::Put {
            key: keys::encode(&change_key, key_bytes).expect("change index key fits"),
            value: records::encode(&Stored::HistoryChange(change)),
        };
        let cost = wall_write.bytes().saturating_add(change_write.bytes());
        if writes.len().saturating_add(2) > page.room.writes || cost > bytes {
            let Some(key) = last else {
                return Err(refusal(Some(row.key.clone()), "event indexes exceed the history wall job edge"));
            };
            return Ok(JobAnswer { writes: writes.into_boxed(), through: Some(Box::from(key)), counts: Box::new([]) });
        }
        bytes = bytes.checked_sub(cost).expect("indexes fit the remaining room");
        writes.push(wall_write).expect("uncapped job writes");
        writes.push(change_write).expect("uncapped job writes");
        last = Some(row.key.as_ref());
    }
    Ok(JobAnswer { writes: writes.into_boxed(), through: None, counts: Box::new([]) })
}
