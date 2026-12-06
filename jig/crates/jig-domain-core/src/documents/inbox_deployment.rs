//! Party pages (`client/domain/pages.md`, sections 3 and 4;
//! Closed at once (jig/docs/design/domain/people/acts.md, 2).
//! `client/domain/contract/documents.md` and `client/domain/contract/watches.md`, 1.1). Needs page over all live
//! task projections across the party's projects; updates use a bounded cache. Reply
//! read positions and stored inbox rows are supplied by their owners.

use crate::{
    Core, Limits,
    documents::{Count, Cursor, Missing, Proposer, TaskLine, TaskLink, Window},
    reads::{Filter, Group},
    runs::waits,
};
use alloc::boxed::Box;
pub use jig_domain_core_vocabulary::documents::inbox_deployment::*;
use jig_domain_people as people;
use skein_lib::{List, Map, Wall};

pub(super) fn line_bound(limits: &Limits) -> usize {
    skein_lib::length::usize_of(limits.documents.lines)
}
fn object(kind: people::EntryKind) -> InboxObject {
    match kind {
        people::EntryKind::Words { message } => InboxObject::Words { message },
        people::EntryKind::Question { message } => InboxObject::Question { message },
        people::EntryKind::Proposal { proposer, number } => InboxObject::Proposal { proposer, number },
        people::EntryKind::Escalation { revision } => InboxObject::Escalation { revision },
        people::EntryKind::PersonTask => InboxObject::PersonTask,
        people::EntryKind::Reply { message } | people::EntryKind::ChatReply { message } => {
            InboxObject::Reply { message }
        }
    }
}
fn updates(value: InboxObject) -> bool {
    match value {
        InboxObject::Reply { .. } | InboxObject::Result { .. } => true,
        InboxObject::Words { .. }
        | InboxObject::Question { .. }
        | InboxObject::Proposal { .. }
        | InboxObject::Escalation { .. }
        | InboxObject::PersonTask => false,
    }
}
fn key(cursor: Cursor) -> Result<(bool, u64, u64, u64, InboxObject), Missing> {
    match cursor {
        Cursor::Inbox { task, object, at } => {
            let update = updates(object);
            let time = match at {
                Some(at) => at.as_nanos(),
                None => 0,
            };
            let order = match object {
                InboxObject::Result { position } => u64::MAX.checked_sub(position).expect("position fits"),
                InboxObject::Reply { message } => u64::MAX.checked_sub(message).expect("message fits"),
                InboxObject::Words { .. }
                | InboxObject::Question { .. }
                | InboxObject::Proposal { .. }
                | InboxObject::Escalation { .. }
                | InboxObject::PersonTask => task,
            };
            Ok((
                update,
                if update { u64::MAX.checked_sub(time).expect("wall time fits") } else { time },
                order,
                task,
                object,
            ))
        }
        Cursor::Number { .. } => Err(Missing::Unknown),
    }
}
fn reply_activity(core: &Core, task: u64, object: InboxObject) -> Option<u64> {
    match object {
        InboxObject::Reply { message } => {
            let row = core.tasks.task(task)?;
            if core.conversation_requester(row).is_some() {
                for reply in row.replies() {
                    if reply.number == message {
                        return Some(reply.activity);
                    }
                }
            }
            let notice = row.person_wait()?.notice?;
            if notice.message == message { Some(notice.activity) } else { None }
        }
        InboxObject::Words { .. }
        | InboxObject::Question { .. }
        | InboxObject::Proposal { .. }
        | InboxObject::Escalation { .. }
        | InboxObject::PersonTask
        | InboxObject::Result { .. } => None,
    }
}

fn ended_conversation(core: &Core, limits: &Limits, party: u64, task: u64) -> Option<TaskLine> {
    let archive = core.inbox.ended_chat(task)?;
    if archive.party != party
        || (archive.project != people::DEPLOYMENT && !core.open_project(archive.project))
        || core.people.role(party, archive.project).is_none()
    {
        return None;
    }
    let mut line = archive.line.as_ref()?.clone();
    let conversation = line.conversation.as_mut()?;
    conversation.seen = core.people.conversation_seen(party, task)?;
    let unread = archive.last_reply.saturating_sub(conversation.seen);
    let capped = u32::try_from(unread.min(u64::from(limits.people.inbox_entries))).expect("bounded unread");
    conversation.unread =
        if unread > u64::from(limits.people.inbox_entries) { Count::AtLeast(capped) } else { Count::Known(capped) };
    Some(line)
}

fn inbox_reply(
    core: &Core,
    limits: &Limits,
    party: u64,
    task: u64,
    chat: bool,
) -> Result<Option<Box<TaskLine>>, Missing> {
    if !chat {
        return Ok(None);
    }
    match core.tasks.task(task) {
        Some(row) => Ok(Some(Box::new(super::task_line(core, limits, party, row, None)?))),
        None => match ended_conversation(core, limits, party, task) {
            Some(line) => Ok(Some(Box::new(line))),
            None => Ok(None),
        },
    }
}

#[derive(Clone, Copy)]
pub(super) struct Watch {
    pub(super) project: Option<u32>,
    pub(super) decision: Wall,
}

fn make_card(
    core: &Core,
    limits: &Limits,
    party: u64,
    cursor: Cursor,
    decision: Wall,
) -> Result<Option<Card>, Missing> {
    let Cursor::Inbox { task, object, .. } = cursor else { return Ok(None) };
    let card = match object {
        InboxObject::Words { message } => {
            Card::Words(Box::new(super::objects::words(core, limits, party, task, message)?))
        }
        InboxObject::Question { message } => {
            Card::Question(Box::new(super::objects::question(core, limits, party, task, message, decision)?))
        }
        InboxObject::Proposal { proposer, number } => {
            Card::Proposal(Box::new(super::objects::proposal(core, limits, party, proposer, number, decision)?))
        }
        InboxObject::Escalation { .. } => {
            Card::Escalation(Box::new(super::objects::escalation(core, limits, party, task, decision)?))
        }
        InboxObject::PersonTask => {
            Card::PersonTask(Box::new(super::objects::person(core, limits, party, task, decision)?))
        }
        InboxObject::Result { .. } => {
            Card::Result(Box::new(super::objects::result(core, limits, party, task, decision)?))
        }
        InboxObject::Reply { .. } => return Ok(None),
    };
    Ok(Some(card))
}

fn card(core: &Core, limits: &Limits, party: u64, cursor: Cursor, watch: Option<Watch>) -> Option<Card> {
    let watch = watch?;
    match make_card(core, limits, party, cursor, watch.decision) {
        Ok(card) => card,
        Err(Missing::TooLarge) => Some(Card::LeftOff),
        Err(Missing::Ended | Missing::Unknown | Missing::NotAllowed) => None,
    }
}

fn projects(core: &Core, party: u64, task: u64, object: InboxObject) -> List<u32> {
    match object {
        InboxObject::Proposal { proposer, number } if task == jig_domain_tasks::PROPOSAL_WITHOUT_TASK => {
            core.settings_row_projects(party, (proposer, u32::try_from(number).expect("settings proposal number")))
        }
        InboxObject::Proposal { .. }
        | InboxObject::Words { .. }
        | InboxObject::Question { .. }
        | InboxObject::Escalation { .. }
        | InboxObject::PersonTask
        | InboxObject::Reply { .. }
        | InboxObject::Result { .. } => List::with_capacity(0),
    }
}

fn subtree(core: &Core, task: u64, root: u64, depth: u32) -> bool {
    let mut number = task;
    for _ in 0..=depth {
        if number == root {
            return true;
        }
        let Some(row) = core.tasks.task(number) else {
            return false;
        };
        match row.requester {
            jig_domain_tasks::Party::Task(parent) => number = parent,
            jig_domain_tasks::Party::Person(_) | jig_domain_tasks::Party::Deployment { .. } => return false,
        }
    }
    false
}

#[expect(clippy::too_many_lines, reason = "one bounded projection preserves both groups and their parallel contexts")]
pub(super) fn inbox(
    core: &Core,
    limits: &Limits,
    party: u64,
    window: &Window,
    watch: Option<Watch>,
    choose: Option<(Group, Filter)>,
) -> Result<Inbox, Missing> {
    let scope = match watch {
        Some(watch) => watch.project,
        None => None,
    };
    if let Some(project) = scope
        && ((project != people::DEPLOYMENT && !core.open_project(project))
            || core.people.role(party, project).is_none())
    {
        return Err(Missing::NotAllowed);
    }
    super::inbox_selection_bound(window.rows, limits.tasks.depth).ok_or(Missing::TooLarge)?;
    let entries = core.people.inbox_needs(party).ok_or(Missing::Unknown)?;
    let recent = core.people.cached_updates_for(&limits.people, party, scope).ok_or(Missing::Unknown)?;
    let mut ordered = Map::with_capacity(
        u32::try_from(entries.len())
            .ok()
            .ok_or(Missing::TooLarge)?
            .checked_add(limits.people.inbox_entries)
            .ok_or(Missing::TooLarge)?
            .checked_add(limits.settings.proposals)
            .ok_or(Missing::TooLarge)?,
    );
    let mut cached_needs = core
        .people
        .needs(party)
        .ok_or(Missing::Unknown)?
        .checked_add(core.settings_needs(party))
        .ok_or(Missing::TooLarge)?;
    let counts = core.people.inbox_counts(&limits.people, party, scope).ok_or(Missing::Unknown)?;
    if core.people.role(party, people::DEPLOYMENT) == Some(people::Role::Owner) {
        for (&(proposer, number), _) in core.settings.proposals() {
            let Proposer::Task(task) = proposer else { continue };
            let Some(row) = core.tasks.proposal(task, u64::from(number)) else { continue };
            let jig_domain_tasks::ProposalState::Pending { since, .. } = row.state else { continue };
            let (since, bound) = waits::policy_proposal_timing(core, limits, since);
            let object = InboxObject::Proposal { proposer, number: u64::from(number) };
            let cursor = Cursor::Inbox { task: jig_domain_tasks::PROPOSAL_WITHOUT_TASK, object, at: Some(since) };
            ordered
                .insert(
                    key(cursor)?,
                    (
                        jig_domain_tasks::PROPOSAL_WITHOUT_TASK,
                        0,
                        object,
                        None,
                        since,
                        Some(bound),
                        false,
                        cursor,
                        false,
                    ),
                )
                .expect("bounded settings needs");
        }
        for (_, row) in core.tasks.person_proposals() {
            match row.action {
                jig_domain_tasks::PersonAction::Settings { .. } => {
                    let since = match row.state {
                        jig_domain_tasks::PersonProposalState::Pending { since } => since,
                        jig_domain_tasks::PersonProposalState::Accepted { .. }
                        | jig_domain_tasks::PersonProposalState::SettingsAccepted { .. }
                        | jig_domain_tasks::PersonProposalState::Rejected { .. }
                        | jig_domain_tasks::PersonProposalState::Withdrawn { .. } => continue,
                    };
                    let (since, bound) = waits::policy_proposal_timing(core, limits, since);
                    let object = InboxObject::Proposal { proposer: Proposer::Party(row.proposer), number: row.number };
                    let cursor =
                        Cursor::Inbox { task: jig_domain_tasks::PROPOSAL_WITHOUT_TASK, object, at: Some(since) };
                    ordered
                        .insert(
                            key(cursor)?,
                            (
                                jig_domain_tasks::PROPOSAL_WITHOUT_TASK,
                                0,
                                object,
                                None,
                                since,
                                Some(bound),
                                false,
                                cursor,
                                false,
                            ),
                        )
                        .expect("bounded settings needs");
                }
                jig_domain_tasks::PersonAction::Batch(_) | jig_domain_tasks::PersonAction::Amend { .. } => {}
            }
        }
    }
    for entry in &entries {
        if (entry.project != people::DEPLOYMENT && !core.open_project(entry.project))
            || core.people.role(party, entry.project).is_none()
        {
            continue;
        }
        let value = object(entry.kind);
        let (at, bound) = waits::inbox_timing(core, limits, *entry);
        let cursor = Cursor::Inbox { task: entry.task, object: value, at: Some(at) };
        ordered
            .insert(key(cursor)?, (entry.task, entry.project, value, None, at, bound, false, cursor, false))
            .expect("bounded live need census");
    }
    for update in &recent {
        let (task, project, value, activity, at, chat) = match *update {
            people::Update::Result(row) => {
                (row.task, row.project, InboxObject::Result { position: row.position }, None, row.at, false)
            }
            people::Update::Reply(row) => {
                let value = object(row.kind);
                (row.task, row.project, value, reply_activity(core, row.task, value), row.at, false)
            }
            people::Update::ChatReply(row) => {
                (row.entry.task, row.entry.project, object(row.entry.kind), Some(row.activity), row.entry.at, true)
            }
        };
        if (project != people::DEPLOYMENT && !core.open_project(project)) || core.people.role(party, project).is_none()
        {
            continue;
        }
        let cursor = Cursor::Inbox { task, object: value, at: Some(at) };
        ordered
            .insert(key(cursor)?, (task, project, value, activity, at, None, true, cursor, chat))
            .expect("bounded shared update prefix");
    }
    let after = match window.after {
        Some(cursor) => Some(key(cursor)?),
        None => None,
    };
    let mut needs = List::with_capacity(window.rows);
    let mut changes = List::with_capacity(window.rows);
    let mut selection = List::with_capacity(window.rows);
    let mut used = 0_u32;
    let mut last = None;
    let mut more = false;
    if scope.is_some() {
        cached_needs = 0;
    }
    for (position, (task, project, object, activity, at, bound, unread, cursor, chat)) in &ordered {
        let projects = projects(core, party, *task, *object);
        if let Some(scope) = scope {
            if scope != *project && !projects.as_slice().contains(&scope) {
                continue;
            }
            if !updates(*object) {
                cached_needs = cached_needs.checked_add(1).expect("bounded scoped needs");
            }
        }
        if let Some(after) = after
            && *position <= after
        {
            continue;
        }
        if let Some((group, filter)) = choose {
            if group.updates() != updates(*object) || !group.includes(*object) {
                continue;
            }
            if let Some(wanted) = filter.project
                && wanted != *project
                && !projects.as_slice().contains(&wanted)
            {
                continue;
            }
            if let Some(goal) = filter.goal
                && !subtree(core, *task, goal, limits.tasks.depth)
            {
                continue;
            }
        }
        if more || used == window.rows {
            more = true;
            if scope.is_none() {
                break;
            }
            continue;
        }
        let reply = inbox_reply(core, limits, party, *task, *chat)?;
        if *chat && reply.is_none() {
            more = true;
            break;
        }
        let link = if *task == jig_domain_tasks::PROPOSAL_WITHOUT_TASK {
            TaskLink::Stored { number: jig_domain_tasks::PROPOSAL_WITHOUT_TASK, status: None }
        } else {
            match core.inbox.ended_chat(*task) {
                Some(archive) if archive.party == party => {
                    TaskLink::Retained { chip: archive.chip.clone(), at: archive.at }
                }
                Some(_) | None => super::task_tree::link(core, limits, party, *task)?,
            }
        };
        let entry = InboxEntry {
            parts: List::with_capacity(0),
            card: card(core, limits, party, *cursor, watch),
            reply,
            task: link,
            project: Some(*project),
            object: *object,
            activity: *activity,
            at: Some(*at),
            bound: *bound,
            unread: Some(*unread),
            cursor: *cursor,
            projects,
        };
        let context = super::inbox_selection::live(core, limits, *task, *cursor)?;
        selection.push(context).expect("one context per bounded inbox row");
        if updates(*object) {
            changes.push(entry).expect("bounded updates");
        } else {
            needs.push(entry).expect("bounded needs");
        }
        used = used.checked_add(1).expect("bounded window");
        last = Some(*cursor);
    }
    Ok(Inbox {
        card_bytes: limits.documents.card_bytes,
        party,
        needs,
        updates: changes,
        next: if more { last } else { None },
        cached_needs,
        cached_updates: if counts.more_unread { Count::AtLeast(counts.unread) } else { Count::Known(counts.unread) },
        results_seen: core.people.results_seen(party).ok_or(Missing::Unknown)?,
        updates_time_complete: true,
        selection: Some(selection),
    })
}

fn named(tasks: &mut List<u64>, number: u64) {
    tasks.push(number).expect("bounded inbox task references");
}

fn link(tasks: &mut List<u64>, value: &TaskLink) {
    named(
        tasks,
        match value {
            TaskLink::Live(chip) | TaskLink::Retained { chip, .. } => chip.number,
            TaskLink::Stored { number, .. } => *number,
        },
    );
}

fn result_tasks(tasks: &mut List<u64>, value: &super::ResultDoc) {
    for row in &value.delegates {
        link(tasks, row);
    }
    if let Some(rows) = &value.followups {
        for row in rows {
            link(tasks, row);
        }
    }
}

fn card_tasks(tasks: &mut List<u64>, card: &Card) {
    match card {
        Card::Proposal(value) => {
            if let Proposer::Task(task) = value.proposer {
                named(tasks, task);
            }
            match &value.action {
                super::ProposalAction::Amend { task, .. }
                | super::ProposalAction::Widen { task, .. }
                | super::ProposalAction::Release { task, .. } => link(tasks, task),
                super::ProposalAction::Batch(_)
                | super::ProposalAction::Effect { .. }
                | super::ProposalAction::ProcedureEffect { .. }
                | super::ProposalAction::Settings { .. } => {}
            }
        }
        Card::PersonTask(value) => {
            for row in &value.results {
                link(tasks, &row.task);
                if let Some(result) = &row.result {
                    result_tasks(tasks, result);
                }
            }
        }
        Card::Escalation(value) => {
            for chip in &value.task.lineage {
                named(tasks, chip.number);
            }
            for row in &value.task.delegates {
                named(tasks, row.chip.number);
            }
            for row in &value.task.inputs {
                link(tasks, row);
            }
            for row in &value.task.dependencies {
                link(tasks, row);
            }
            for row in &value.task.references {
                link(tasks, row);
            }
        }
        Card::Result(value) => result_tasks(tasks, value),
        Card::Question(_) | Card::Words(_) | Card::LeftOff => {}
    }
}

/// Mark comparisons inspect only task numbers shown by the last made window.
pub(crate) fn inbox_tasks(inbox: &Inbox, limits: &Limits) -> List<u64> {
    let rows = inbox.needs.len().checked_add(inbox.updates.len()).expect("bounded window");
    let capacity = inbox_task_capacity(limits, rows).expect("bounded inbox task references");
    let mut tasks = List::with_capacity(capacity);
    for row in &inbox.needs {
        link(&mut tasks, &row.task);
        if let Some(card) = &row.card {
            card_tasks(&mut tasks, card);
        }
    }
    for row in &inbox.updates {
        link(&mut tasks, &row.task);
        if let Some(card) = &row.card {
            card_tasks(&mut tasks, card);
        }
    }
    tasks
}
