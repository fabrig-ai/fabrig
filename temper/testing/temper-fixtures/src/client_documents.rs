//! Owner document fixtures for Temper's client consumers.
//! See temper/docs/design/client/testing.md.
use jig_client::contract as c;
use skein_lib::{List, Wall};
use temper_client_protocol_wire::v1::Record;

pub const LANDING_OFFER: u64 = 1;
pub const LANDING_CHANGE: u64 = 812;

/// The forge's reported wait, as Jig supplies it on a parked chat.
#[must_use]
pub fn landing_wait(task: u64, since: Wall) -> c::Wait {
    use temper_client_protocol_wire::waits::{COPY_LANDING, THING_OFFER};
    c::Wait {
        task,
        kind: c::WaitKind::Step,
        object: c::WaitObject::Procedure {
            step: COPY_LANDING,
            things: List::from_boxed(Box::new([c::Thing { what: THING_OFFER, number: LANDING_OFFER, owner: None }])),
        },
        since,
        bound: c::waits::Bound::None(c::Unbounded::Behind(LANDING_CHANGE)),
        hears: None,
        deferral: None,
    }
}

/// A `TaskLine`'s retained way, independent of its template and requester.
pub fn way_root(row: &mut c::TaskLine, name: &[u8]) {
    row.work = row.chip.task;
    row.flags.conversation = false;
    row.recipes = Some(c::WorkRecipes {
        name: name.into(),
        source: b"fixture.way".as_slice().into(),
        revision: 1,
        shown: name.into(),
    });
}

/// The project's ways watch in the supplied offer order.
pub fn offered_ways(project: u32, names: &[&[u8]]) -> temper_client_protocol_wire::v1::WaysPanel {
    use temper_client_protocol_wire::v1 as w;
    w::WaysPanel {
        project,
        own: w::BranchPath {
            repository: None,
            branch: b"main".as_slice().into(),
            stops: List::from_boxed(Box::new([w::Stop {
                actor: w::Actor::Person,
                step: w::PathStep::Ask,
                words: b"you ask".as_slice().into(),
                needed: false,
                over: Box::default(),
                opens: w::Opens::Nothing,
                card: w::Card { name: Box::default(), who: Box::default(), facts: List::uncapped(), line: None },
            }])),
            gathered: None,
        },
        rules: w::PathRules { rows: List::uncapped(), note: Box::default() },
        may_change: false,
        files: List::uncapped(),
        offered: List::from_boxed(
            names
                .iter()
                .map(|name| w::WayRow {
                    name: (*name).into(),
                    headline: Box::default(),
                    line: None,
                    exit: None,
                    takes: List::uncapped(),
                    path: None,
                    faults: List::uncapped(),
                })
                .collect(),
        ),
        gallery: List::uncapped(),
        writing: None,
        own_ways: false,
        written_default: None,
        classes: None,
        stock: None,
    }
}

/// A project with no queued or landed changes held by its watch.
pub fn empty_changes(project: u32) -> temper_client_protocol_wire::v1::ChangesPanel {
    use temper_client_protocol_wire::v1 as w;
    w::ChangesPanel {
        project,
        landing: b"main".as_slice().into(),
        queues: List::with_capacity(0),
        more: 0,
        landed: List::with_capacity(0),
        landed_more: 0,
        landed_default: List::with_capacity(0),
        landed_default_more: 0,
        landed_signoffs: None,
        catching_up: None,
        attending: List::with_capacity(0),
        attending_more: 0,
    }
}

pub fn entry(
    object: c::ObjectKey,
    project: u32,
    position: u64,
    at: Wall,
    reply: Option<Box<c::TaskLine>>,
) -> c::InboxEntry {
    let (number, object) = match object {
        c::ObjectKey::Words { task, message } => (task, c::InboxObject::Words { message }),
        c::ObjectKey::Question { task, message } => (task, c::InboxObject::Question { message }),
        c::ObjectKey::Proposal(key) => {
            let number = match key.proposer {
                c::Proposer::Task(n) | c::Proposer::Party(n) => n,
            };
            (number, c::InboxObject::Proposal { proposer: key.proposer, number: key.number })
        }
        c::ObjectKey::Escalation(task) => (task, c::InboxObject::Escalation { revision: position }),
        c::ObjectKey::PersonTask(task) => (task, c::InboxObject::PersonTask),
        c::ObjectKey::Result(task) => (task, c::InboxObject::Result { position }),
        c::ObjectKey::Task(task) => (task, c::InboxObject::Reply { message: position }),
        c::ObjectKey::Note { .. } => unreachable!("notes do not enter the inbox"),
    };
    c::InboxEntry {
        parts: skein_lib::List::with_capacity(0),
        card: None,
        projects: List::with_capacity(0),
        task: c::TaskLink::Stored { number, status: None },
        object,
        project: Some(project),
        activity: Some(position),
        at: Some(at),
        bound: None,
        unread: None,
        cursor: c::InboxCursor::Inbox { task: number, object, at: Some(at) },
        reply,
    }
}

pub fn inbox(
    entries: List<c::InboxEntry>,
    cached_needs: u32,
    cached_updates: c::Count,
    results_seen: u64,
    more: bool,
) -> c::Inbox {
    let mut needs = List::with_capacity(entries.len());
    let mut updates = List::with_capacity(entries.len());
    for row in entries.into_boxed() {
        match c::InboxReadGroup::of(row.group()) {
            c::InboxReadGroup::Needs => needs.push(row).expect("bounded needs"),
            c::InboxReadGroup::Updates => updates.push(row).expect("bounded updates"),
        }
    }
    c::Inbox {
        party: 1,
        needs,
        updates,
        next: if more { Some(c::InboxCursor::Number { number: 1 }) } else { None },
        cached_needs,
        cached_updates,
        results_seen,
        updates_time_complete: true,
        selection: None,
    }
}

/// A party-wide inbox opening, with whether it asks for card parts rather than rail counts.
#[must_use]
pub fn inbox_open(down: &jig_client::Down) -> Option<(skein_lib::Token, bool)> {
    if let jig_client::Down::Open {
        watch,
        subject: jig_client::Watchable::Jig(c::Subject::Inbox { project: None, parts, .. }),
        ..
    } = down
    {
        Some((*watch, !parts.is_empty()))
    } else {
        None
    }
}

#[must_use]
pub fn inbox_delivery(watch: skein_lib::Token, inbox: c::Inbox) -> jig_client::Up {
    jig_client::Up::Watched { watch, event: c::WatchEvent::Delivered(c::Delivery::Inbox(Box::new(inbox))) }
}

pub fn line(position: u64, at: Wall, event: c::Activity) -> c::DecodedActivityLine {
    c::DecodedActivityLine { source: Box::new(c::ActivityLine { task: 9, position, at, line: event }), decoded: None }
}

pub fn turn(position: u64, at: Wall, name: c::TurnName, turn: c::TurnRead) -> c::DecodedActivityLine {
    let read = match &turn {
        c::TurnRead::Decoded(value) => value.read_through,
        c::TurnRead::Undecodable { .. } => None,
    };
    c::DecodedActivityLine {
        source: Box::new(c::ActivityLine {
            task: 9,
            position,
            at,
            line: c::Activity::Turn { reply: position, attempt: name.attempt, turn: name.number, read },
        }),
        decoded: Some(c::ArchivedTurn { task: 9, name, cumulative: position, read, at, turn }),
    }
}

pub fn result(position: u64, at: Wall, result: c::Result) -> c::DecodedActivityLine {
    let task = result.task.task;
    let words =
        if let Some(c::ResultValue::Report(words)) = result.value { words.bytes } else { result.task.title.bytes };
    line(
        position,
        at,
        c::Activity::Heard(c::Word {
            number: position,
            from: c::Requester::Task(task),
            kind: c::MessageKind::Result(c::WordResult::Report),
            words,
            at,
            hits: 1,
            eligible: true,
        }),
    )
}

/// A goal query's first part, including its milestone even when it has no report.
pub fn goal_part(report: Option<(&[u8], Wall)>, milestone: Option<u64>) -> c::RowPart {
    goal_part_with_branch(report, milestone, false)
}

/// A goal part with the forge's branch-hold fact.
pub fn goal_part_with_branch(report: Option<(&[u8], Wall)>, milestone: Option<u64>, own_branch: bool) -> c::RowPart {
    goal_part_with_attention(report, milestone, own_branch, None)
}

/// A goal row with a supplied attention fact.
pub fn goal_part_with_attention(
    report: Option<(&[u8], Wall)>,
    milestone: Option<u64>,
    own_branch: bool,
    attention: Option<temper_client_protocol_wire::v1::Attention>,
) -> c::RowPart {
    goal_part_with_closing(report, milestone, own_branch, attention, temper_client_protocol_wire::v1::GoalClosing::None)
}

/// A goal row with supplied attention and closing facts.
pub fn goal_part_with_closing(
    report: Option<(&[u8], Wall)>,
    milestone: Option<u64>,
    own_branch: bool,
    attention: Option<temper_client_protocol_wire::v1::Attention>,
    closing: temper_client_protocol_wire::v1::GoalClosing,
) -> c::RowPart {
    goal_part_with_work(report, milestone, own_branch, attention, closing, 0)
}

/// A goal row with independent reds and the other Work facts supplied by its part.
pub fn goal_part_with_work(
    report: Option<(&[u8], Wall)>,
    milestone: Option<u64>,
    own_branch: bool,
    attention: Option<temper_client_protocol_wire::v1::Attention>,
    closing: temper_client_protocol_wire::v1::GoalClosing,
    reds_owed: u32,
) -> c::RowPart {
    use temper_client_protocol_wire::{self as wire, v1 as w};
    let report = report.map(|(headline, at)| w::GoalReport { headline: headline.into(), at: at.as_nanos() });
    let part = w::GoalPart { report, milestone, own_branch, attention, closing, reds_owed, live_tasks: None };
    let mut writer = skein_lib::Writer::new(
        part.measure(&temper_client_protocol_wire::v1::CEILINGS)
            .expect("within ceilings")
            .try_into()
            .expect("part size"),
    );
    part.write(&temper_client_protocol_wire::v1::CEILINGS, &mut writer).expect("encoded goal part");
    c::RowPart::Value(jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: writer.finish() })
}

/// A chat query's first part; a document needs no notes read.
pub fn chat_part(document: Option<&[u8]>) -> c::RowPart {
    use temper_client_protocol_wire::{self as wire, v1 as w};
    let document = document.map(Into::into);
    let part = w::ChatPart { document };
    let mut writer = skein_lib::Writer::new(
        part.measure(&temper_client_protocol_wire::v1::CEILINGS)
            .expect("within ceilings")
            .try_into()
            .expect("part size"),
    );
    part.write(&temper_client_protocol_wire::v1::CEILINGS, &mut writer).expect("encoded chat part");
    c::RowPart::Value(jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: writer.finish() })
}

/// A need part for a question passed up to a chat, or empty for a direct question.
pub fn need_path(path: &[temper_client_protocol_wire::v1::NeedNode]) -> c::RowPart {
    use temper_client_protocol_wire::v1 as w;
    need_part(&w::NeedPart {
        requester: None,
        milestone: None,
        goal: None,
        path: List::from_boxed(path.into()),
        card: None,
    })
}

pub fn need_part(part: &temper_client_protocol_wire::v1::NeedPart) -> c::RowPart {
    use temper_client_protocol_wire::{self as wire, v1 as w};
    let mut writer =
        skein_lib::Writer::new(part.measure(&w::CEILINGS).expect("within ceilings").try_into().expect("part size"));
    part.write(&w::CEILINGS, &mut writer).expect("encoded need part");
    c::RowPart::Value(jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: writer.finish() })
}

/// The builder, change and chat of the dependency question.
pub fn dependency_path(build: u64, change: u64, chat: u64) -> [temper_client_protocol_wire::v1::NeedNode; 3] {
    use temper_client_protocol_wire::v1::{NeedNode, NeedNodeKind};
    [
        NeedNode { task: build, kind: NeedNodeKind::Build },
        NeedNode { task: change, kind: NeedNodeKind::Change },
        NeedNode { task: chat, kind: NeedNodeKind::Chat },
    ]
}

/// The same close-check fact for the Home and Work fixtures.
pub fn close_attention(current: bool) -> temper_client_protocol_wire::v1::Attention {
    use temper_client_protocol_wire::v1 as w;
    let refusal = current.then(|| w::CloseFailures {
        names: List::from_boxed(Box::new([b"F1".as_slice().into(), b"F2".as_slice().into()])),
        more: 3,
    });
    w::Attention::CloseRepairing(Box::new(w::AttentionClose { refusal }))
}
