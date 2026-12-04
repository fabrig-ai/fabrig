//! Goal brief, advisor authority and repair-row translations (domain/agent/tools-goal.md, 1; domain/red-repairs.md, 4.3–4.4).
use alloc::boxed::Box;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{List, Writer};
use temper_client_protocol_wire::GOAL_AGREED;
use temper_engine_domain_forge as forge;

/// An advisor gets forge reads and cannot delegate or write notes.
#[must_use]
pub fn advisor_authority(
    forge_connector: u16,
    context: &tasks::DelegationContext,
    read: jig_domain_core::authority::Tools,
    spend: u64,
) -> tasks::Authority {
    let mut authority = context.authority.clone();
    let mut grants = List::with_capacity(u32::try_from(authority.grants.len()).expect("bounded grants"));
    for grant in &authority.grants {
        if grant.connector == forge_connector && forge::READ_KINDS.contains(&grant.kind) {
            grants.push(grant.clone()).expect("narrowed grants fit");
        }
    }
    authority.grants = grants.into_boxed();
    authority.tools.0 &= read.0;
    authority.delegation.kinds = Box::new([]);
    authority.delegation.tasks = 0;
    authority.delegation.depth = 0;
    authority.budget.spend = spend;
    authority.notes = tasks::Scopes(0);
    authority.note_resources = Box::new([]);
    authority
}

pub fn stamp_repair(
    writes: &mut [forge::FindingWrite],
    goal: u64,
    wall: skein_lib::Wall,
    deadline_ms: u64,
    answered: bool,
) {
    let until = skein_lib::Wall::from_nanos(
        wall.as_nanos().saturating_add(skein_lib::Duration::from_millis(deadline_ms).as_nanos()),
    );
    for write in writes {
        let row = &mut write.row;
        let (attempts, failing) = match &row.repair {
            Some(repair) => (repair.attempts.saturating_add(1), repair.failing.clone()),
            None => (1, Box::default()),
        };
        row.state = forge::FindingState::Routed;
        row.goal = Some(goal);
        row.repair = Some(forge::FindingRepair {
            goal,
            made: true,
            attempts,
            cancelled: false,
            failing,
            until: Some(until),
            judging: None,
            answered,
        });
    }
}

const PERSON_WORDS: &[u8] = b"Your person's words, whole:";

/// Root lines and caller words are whole; only the person's archived words may be cut.
pub fn goal_brief(
    bound: u32,
    words: Box<[u8]>,
    scope: &[u8],
    person_words: Option<Box<[u8]>>,
) -> Result<Box<[u8]>, tasks::Refusal> {
    let agreed = if person_words.is_some() { GOAL_AGREED } else { b"" };
    let scope_break = if scope.is_empty() { b"".as_slice() } else { b"\n\n".as_slice() };
    let separator = if agreed.is_empty() {
        b"".as_slice()
    } else if scope.is_empty() {
        b"\n\n".as_slice()
    } else {
        b"\n".as_slice()
    };
    let heading = if person_words.is_some() { PERSON_WORDS } else { b"" };
    let before_heading = if heading.is_empty() { b"".as_slice() } else { b"\n\n".as_slice() };
    let after_heading = if heading.is_empty() { b"".as_slice() } else { b"\n".as_slice() };
    let parts = [words.as_ref(), scope_break, scope, separator, agreed, before_heading, heading, after_heading];
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len()).ok_or(tasks::Refusal::Spec)?;
    }
    let room = skein_lib::usize_of(bound).checked_sub(length).ok_or(tasks::Refusal::Spec)?;
    let person = match person_words {
        Some(bytes) => forge::ResultText { bytes, cut: 0 }
            .fitted(u32::try_from(room).expect("room within spec bound"))
            .ok_or(tasks::Refusal::Spec)?,
        None => Box::new([]),
    };
    length = length.checked_add(person.len()).ok_or(tasks::Refusal::Spec)?;
    let mut writer = Writer::new(length);
    for part in parts {
        writer.put(part).expect("measured goal brief");
    }
    writer.put(&person).expect("measured person's words");
    Ok(writer.finish())
}
