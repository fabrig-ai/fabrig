//! Party pages (`client/domain/pages.md`, sections 3 and 4;
//! Closed at once (jig/docs/design/domain/people/acts.md, 2).
//! `client/domain/contract/documents.md` and `client/domain/contract/watches.md`, 1.1). Entries are bounded cache views;
//! needs count all live task projections across the party's projects. Reply
//! read positions and stored inbox rows are supplied by their owners.

pub use jig_domain_contract::parts::InboxObject;

use super::{Count, Cursor, TaskLine, TaskLink};
use alloc::boxed::Box;
use skein_lib::{List, Wall};

/// The document of an inbox object, or the notice that it exceeded the inline bound.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Card {
    Question(Box<super::Question>),
    Proposal(Box<super::Proposal>),
    Escalation(Box<super::Escalation>),
    PersonTask(Box<super::PersonTask>),
    Result(Box<super::ResultDoc>),
    LeftOff,
    Words(Box<super::Words>),
}

/// One owner-supplied inbox reference, with a chat header when it is a reply.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InboxEntry {
    pub reply: Option<Box<TaskLine>>,
    pub task: TaskLink,
    pub project: Option<u32>,
    pub object: InboxObject,
    /// Exact child activity to load, separate from a chat ordinal or notice message number.
    pub activity: Option<u64>,
    pub at: Option<Wall>,
    /// The current party wait's bound. Updates have none.
    pub bound: Option<crate::waits::Bound>,
    pub unread: Option<bool>,
    pub cursor: Cursor,
    pub projects: List<u32>,
    pub card: Option<Card>,
    pub parts: List<super::RowPart>,
}
impl InboxEntry {
    #[must_use]
    pub fn shows_in(&self, project: u32) -> bool {
        self.project == Some(project) || self.projects.as_slice().contains(&project)
    }
}
/// A bounded page across both groups. Needs precede updates. Known-time needs
/// are oldest first and updates newest first.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Inbox {
    /// Bytes the clients’ component may inline per card; not part of the wire document.
    pub card_bytes: u64,
    pub party: u64,
    pub needs: List<InboxEntry>,
    pub updates: List<InboxEntry>,
    pub next: Option<Cursor>,
    /// Exact needs across every project the party currently holds a role in.
    pub cached_needs: u32,
    pub cached_updates: Count,
    pub results_seen: u64,
    pub updates_time_complete: bool,
    /// None is unsupplied; Some carries complete roots for each emitted row.
    pub selection: Option<List<super::InboxSelection>>,
}

/// Maximum wire bytes of one watch row, including its selection and prefixes.
/// A reply has two chips and a wait, but no card. Other rows have one chip
/// and at most one card.
#[must_use]
pub fn inbox_row_bytes(limits: &crate::Limits) -> Option<u64> {
    inbox_row_with_parts(limits, 0)
}

fn inbox_row_with_parts(limits: &crate::Limits, extra_part_bytes: u64) -> Option<u64> {
    let documents = &limits.documents;
    let lines = u64::from(documents.lines);
    let text = u64::from(documents.text_bytes);
    let path = u64::from(limits.tasks.hold_bytes).checked_add(u64::from(limits.tasks.hold_segments).checked_mul(4)?)?;
    // Each resource is a path plus its piece header, names and writer facts.
    let resources = u64::from(documents.lines.min(limits.tasks.holdings)).checked_mul(path.checked_add(48)?)?;
    // The five chip pieces: title; rejected escalation and placed reason;
    // cancelled reason, result words and field bytes; hold words; observation.
    // Fixed fields and piece prefixes take at most 512 bytes. The five lists
    // add: phase dependencies (8), details dependencies (30), connectors (2),
    // a hold's circle (8) and a result's field headers (8), per bounded line.
    let chip = 512_u64
        .checked_add(text.checked_mul(6)?)?
        .checked_add(lines.checked_mul(56)?)?
        .checked_add(u64::try_from(jig_domain_tasks::HOLD_WORDS).ok()?)?
        .checked_add(limits.fleet.call_name_bytes.min(text))?
        .checked_add(limits.fleet.progress_bytes.min(text))?
        .checked_add(path)?
        .checked_add(resources)?;
    // A TaskLine with no parts: fixed fields, dependencies, and a possible
    // resource wait. Its other wait variants fit within the fixed room.
    // Work number, two option tags, the revision and the four length prefixes.
    let work_frame = 8 + 2 + 8 + 4 * 4;
    let reply = 384_u64
        .checked_add(lines.checked_mul(8)?)?
        .checked_add(path)?
        .checked_add(chip)?
        .checked_add(work_frame)?
        .checked_add(super::task_tree::work_heap_bound()?)?;
    // The row part count plus four NotServed parts (owner and at most
    // sixteen served ranges). The component may restore these after the core.
    let not_served = 4_u64.checked_add(4_u64.checked_mul(INBOX_NOT_SERVED_BYTES)?)?;
    240_u64
        .checked_add(not_served)?
        .checked_add(chip)?
        .checked_add(documents.card_bytes.checked_add(extra_part_bytes)?.max(reply))?
        // Selection cursor, both piece lengths and roots (self and lineage).
        .checked_add(48)?
        .checked_add(u64::from(limits.tasks.depth).checked_add(1)?.checked_mul(8)?)
}

/// One `RowPart::NotServed`, including the maximum list of served owners.
pub const INBOX_NOT_SERVED_BYTES: u64 = 1 + 3 + 4 + 16 * (3 + 4 + 4);

/// Inbox's fixed fields, maximum continuation cursor, and `DeliveryValue` tag.
pub const INBOX_HEADER_BYTES: u64 = 77;

/// Admission window (client/domain/contract/cards.md, 3).
#[must_use]
pub fn inbox_rows(limits: &crate::Limits) -> Option<u32> {
    inbox_rows_with_parts(limits, 0)
}

/// Clamp accounting for the room served parts need beyond the reserved slots.
#[must_use]
pub fn inbox_rows_with_parts(limits: &crate::Limits, extra_part_bytes: u64) -> Option<u32> {
    let documents = &limits.documents;
    if documents.card_bytes == 0 || documents.rows == 0 {
        return None;
    }
    let rows = documents
        .inbox_bytes
        .checked_sub(INBOX_HEADER_BYTES)?
        .checked_div(inbox_row_with_parts(limits, extra_part_bytes)?)?
        .min(u64::from(documents.rows));
    if rows == 0 { None } else { u32::try_from(rows).ok() }
}

/// Room for the task names carried by one inbox window, including its cards.
#[must_use]
pub fn inbox_task_capacity(limits: &crate::Limits, rows: u32) -> Option<u32> {
    let lines = limits.documents.lines;
    let person = lines.checked_mul(lines.checked_mul(2)?.checked_add(1)?)?;
    let escalation = lines.checked_mul(3)?.checked_add(limits.tasks.depth)?.checked_add(limits.tasks.delegates)?;
    rows.checked_mul(person.max(escalation).max(2).checked_add(1)?)
}
