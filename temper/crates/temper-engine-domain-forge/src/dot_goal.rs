//! The pinned `.goal` probe shared by the making, check and close
//! (temper/docs/design/domain/forge/goal-plan.md, sections 2, 5 and 6).
use alloc::boxed::Box;
use skein_forge::api::{Answer, Commit, Entry, EntryKind, Error, Read};
use skein_lib::{List, Set, bytes};

const PATH: &[u8] = b".goal";
const LIST_BYTES: u32 = 65_536;
const FILES: u32 = 32;

#[cfg(test)]
mod tests;

#[derive(Debug, PartialEq, Eq, Hash)]
pub(crate) enum Probe {
    None,
    Holds { files: Box<[Box<[u8]>]>, others: u32 },
}

pub(crate) fn read(head: Commit) -> Read {
    Read::File { head, path: bytes::copy_of(PATH), max_bytes: LIST_BYTES }
}

pub(crate) fn read_bounded(head: Commit, bound: u32) -> Read {
    let mut read = read(head);
    let Read::File { max_bytes, .. } = &mut read else { unreachable!("a .goal probe is a file read") };
    *max_bytes = (*max_bytes).min(bound);
    read
}

/// A missing path is tied to the read by its caller, not by an `Answer`.
pub(crate) fn result(head: Commit, result: &Result<Answer, Error>) -> Option<Probe> {
    match result {
        Ok(answer) => answered(head, answer),
        Err(error) => {
            if *error == Error::Missing {
                Some(Probe::None)
            } else {
                None
            }
        }
    }
}

pub(crate) fn answered(head: Commit, answer: &Answer) -> Option<Probe> {
    match answer {
        Answer::Directory { head: found, path, entries, .. } => {
            if *found == head && path.as_ref() == PATH {
                Some(listed(entries))
            } else {
                None
            }
        }
        Answer::File { head: found, path, .. } => {
            if *found == head && path.as_ref() == PATH {
                Some(Probe::Holds { files: Box::new([]), others: 1 })
            } else {
                None
            }
        }
        Answer::Items { .. }
        | Answer::Runs { .. }
        | Answer::Run(_)
        | Answer::Tree { .. }
        | Answer::Commits { .. }
        | Answer::Located { .. }
        | Answer::Item { .. }
        | Answer::Pull(_)
        | Answer::Reviews { .. }
        | Answer::Statuses { .. }
        | Answer::Remarks { .. }
        | Answer::Commit(_)
        | Answer::Branches(_)
        | Answer::PullFiles { .. }
        | Answer::Compare { .. }
        | Answer::Checks(_)
        | Answer::JobState { .. }
        | Answer::Job { .. }
        | Answer::Protection(_)
        | Answer::Settings(_)
        | Answer::Collaborators { .. }
        | Answer::Permission(_)
        | Answer::Created(_)
        | Answer::Commented(_)
        | Answer::Reviewed(_)
        | Answer::Merged(_)
        | Answer::Queued
        | Answer::Branch(_)
        | Answer::Done => None,
    }
}

fn listed(entries: &[Entry]) -> Probe {
    let mut names = Set::with_capacity(FILES);
    let mut others = 0_u32;
    for (index, entry) in entries.iter().enumerate() {
        if entry.kind != EntryKind::File || !entry.name.ends_with(b".md") {
            others = others.saturating_add(1);
            continue;
        }
        // Retain the first names in byte order, not the forge's listing order.
        let key = (entry.name.as_ref(), index);
        if names.len() == FILES {
            others = others.saturating_add(1);
            let last = *names.last().expect("a full plan listing has a last entry");
            if key >= last {
                continue;
            }
            assert!(names.remove(&last), "the last listed entry is kept");
        }
        assert!(names.insert(key).expect("a slot for the listed name"), "one key per listed entry");
    }
    let mut files = List::with_capacity(names.len());
    for &(name, _) in &names {
        files.push(bytes::copy_of(name)).expect("one file per kept name");
    }
    Probe::Holds { files: files.into_boxed(), others }
}
