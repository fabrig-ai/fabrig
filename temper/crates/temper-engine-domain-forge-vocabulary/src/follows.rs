//! Hearing source landings.
use crate::Limits;
use alloc::boxed::Box;
use skein_forge::api::{Commit, Repository};
pub mod acts;
pub mod words;
pub use acts::FollowAct;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FollowRow {
    pub project: u32,
    pub follow: u32,
    pub source: Repository,
    pub branch: Box<[u8]>,
    pub heard: Option<Commit>,
    pub task: Option<u64>,
    pub stopped: Option<Box<[u8]>>,
    pub queue: Box<[FollowEntry]>,
    pub skips: Box<[FollowSkip]>,
    pub parity: Option<FollowParity>,
    pub questions: Box<[FollowQuestion]>,
    pub pending: Option<FollowAct>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FollowEntry {
    pub before: Commit,
    pub after: Commit,
    pub pull: Option<u64>,
    pub commits: Box<[FollowCommit]>,
    pub more_commits: u32,
    pub files: Option<Box<[Box<[u8]>]>>,
    pub more_files: u32,
    pub change: Option<u64>,
    pub state: FollowState,
    pub word: bool,
    pub remake: bool,
    /// A standing role has not yet been told that this change ended.
    pub notice_owed: bool,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FollowQuestion {
    pub change: u64,
    pub number: u64,
    pub words: Box<[u8]>,
    pub person: Option<u64>,
    pub relayed: Option<u64>,
    pub answer: Option<Box<[u8]>>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FollowCommit {
    pub id: Commit,
    pub message: Box<[u8]>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum FollowState {
    NotMade,
    WaitsWord,
    HeldByOwner(Box<[u8]>),
    WaitsFor(u64),
    Producing,
    Held(Box<[u8]>),
    Ended(Box<[u8]>),
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FollowSkip {
    pub after: Commit,
    pub reason: Box<[u8]>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FollowParity {
    pub source: Commit,
    pub head: Commit,
    pub verdict: FollowVerdict,
    pub run: Box<[u8]>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum FollowVerdict {
    Passed,
    Failing(u32),
    Many,
}
/// Pure snapshot, in the queue's oldest-first order.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FollowLag {
    pub count: u32,
    pub entries: Box<[FollowEntry]>,
}
pub fn capacity(l: &Limits) -> Option<u32> {
    l.judge_projects.checked_mul(l.follows)
}
/// Refusals of the domain's owner-word entrance.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FollowRefusal {
    UnknownFollow,
    Stopped,
    UnknownEntry,
    Skipped,
    AlreadyStarted,
    NotConsecutive,
    MergeBound,
    ReasonBound,
    NoWord,
    Pending,
    NotOwner,
}
pub(crate) fn row_bytes(row: &FollowRow) -> Option<u64> {
    let mut bytes = skein_lib::len_u64(row.branch.len());
    let pending = match &row.pending {
        Some(FollowAct::Hold { reason, .. } | FollowAct::Skip { reason, .. }) => skein_lib::len_u64(reason.len()),
        Some(FollowAct::Merge { afters }) => skein_lib::len_u64(afters.len()).checked_mul(32)?,
        Some(FollowAct::Start { .. }) | None => 0,
    };
    bytes = bytes.checked_add(pending)?;
    bytes = bytes.checked_add(
        skein_lib::len_u64(row.questions.len()).checked_mul(u64::try_from(size_of::<FollowQuestion>()).ok()?)?,
    )?;
    for question in &row.questions {
        bytes = bytes.checked_add(skein_lib::len_u64(question.words.len()))?;
        if let Some(answer) = &question.answer {
            bytes = bytes.checked_add(skein_lib::len_u64(answer.len()))?;
        }
    }
    if let Some(stopped) = &row.stopped {
        bytes = bytes.checked_add(skein_lib::len_u64(stopped.len()))?;
    }
    bytes = bytes
        .checked_add(skein_lib::len_u64(row.queue.len()).checked_mul(u64::try_from(size_of::<FollowEntry>()).ok()?)?)?;
    for entry in &row.queue {
        bytes = bytes.checked_add(
            skein_lib::len_u64(entry.commits.len()).checked_mul(u64::try_from(size_of::<FollowCommit>()).ok()?)?,
        )?;
        for commit in &entry.commits {
            bytes = bytes.checked_add(skein_lib::len_u64(commit.message.len()))?;
        }
        if let Some(files) = &entry.files {
            bytes = bytes.checked_add(
                skein_lib::len_u64(files.len()).checked_mul(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?,
            )?;
            for file in files {
                bytes = bytes.checked_add(skein_lib::len_u64(file.len()))?;
            }
        }
        match &entry.state {
            FollowState::HeldByOwner(words) | FollowState::Held(words) | FollowState::Ended(words) => {
                bytes = bytes.checked_add(skein_lib::len_u64(words.len()))?;
            }
            FollowState::NotMade | FollowState::WaitsWord | FollowState::WaitsFor(_) | FollowState::Producing => {}
        }
    }
    bytes = bytes
        .checked_add(skein_lib::len_u64(row.skips.len()).checked_mul(u64::try_from(size_of::<FollowSkip>()).ok()?)?)?;
    for skip in &row.skips {
        bytes = bytes.checked_add(skein_lib::len_u64(skip.reason.len()))?;
    }
    if let Some(parity) = &row.parity {
        bytes = bytes.checked_add(skein_lib::len_u64(parity.run.len()))?;
    }
    Some(bytes)
}

/// A new requester remakes only the prefix before an independently ended entry.
pub fn remaking(row: &mut FollowRow) {
    row.questions = Box::new([]);
    for entry in &mut row.queue {
        entry.notice_owed = false;
    }
    for entry in &mut row.queue {
        if let FollowState::Ended(_) = entry.state {
            break;
        }
        entry.change = None;
        if let FollowState::HeldByOwner(_) = entry.state {
        } else {
            entry.state = FollowState::NotMade;
        }
        entry.remake = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_owner_remakes_only_the_live_prefix_and_keeps_words_and_holds() {
        let held = FollowState::HeldByOwner(b"wait".as_slice().into());
        let ended = FollowState::Ended(b"cancelled independently".as_slice().into());
        let rows = [
            (1, FollowState::Producing, true, None, FollowState::NotMade),
            (2, held.clone(), false, None, held),
            (3, ended.clone(), false, Some(3), ended),
            (4, FollowState::WaitsWord, true, Some(4), FollowState::WaitsWord),
        ];
        let mut queue = skein_lib::List::with_capacity(4);
        for (number, state, word, _, _) in &rows {
            queue
                .push(FollowEntry {
                    before: [0; 32],
                    after: [*number; 32],
                    pull: None,
                    commits: Box::new([]),
                    more_commits: 0,
                    files: None,
                    more_files: 0,
                    change: Some(u64::from(*number)),
                    state: state.clone(),
                    word: *word,
                    remake: false,
                    notice_owed: false,
                })
                .expect("room for a queued landing");
        }
        let mut row = FollowRow {
            project: 2,
            follow: 1,
            source: Repository { forge: 1, repository: 3 },
            branch: b"main".as_slice().into(),
            heard: Some([4; 32]),
            task: Some(5),
            stopped: None,
            queue: queue.into_boxed(),
            skips: Box::new([]),
            parity: None,
            questions: Box::new([]),
            pending: None,
        };
        remaking(&mut row);
        let [first, second, third, fourth] = row.queue.as_ref() else { panic!("the whole queue is retained") };
        for ((number, _, word, change, state), entry) in rows.into_iter().zip([first, second, third, fourth]) {
            assert_eq!(entry.after, [number; 32], "the landing stays in queue order");
            assert_eq!(entry.change, change, "change at landing {number}");
            assert_eq!(entry.state, state, "state at landing {number}");
            assert_eq!(entry.word, word, "owner's word at landing {number}");
        }
    }
}
