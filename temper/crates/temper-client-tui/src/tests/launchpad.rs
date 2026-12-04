//! The launchpad's states and hand-written frames (temper/docs/design/client/tui/pages/launchpad.md and temper/docs/design/client/tui/theme.md).
#[path = "launchpad/team.rs"]
pub(super) mod team;
use super::{fixtures as f, goldens};
use crate::{
    Local, Scheme, Told, Tui, look,
    view::{self, foot, launchpad},
};
use jig_client::{Down, Readable, Up, Watchable, contract as c};
use skein_lib::{Duration, List, Queue, Wall};
use skein_ui::Role;
use temper_client_domain::pages::findings::Counted;
use temper_client_domain::{self as d, Address, Domain, Event, Request};
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_client_view_parts::shared::NeedMark;

const PROJECT: u32 = 1;
const OTHER_PROJECT: u32 = 2;
const PARTY: u64 = 73;
const CHAT: u64 = 9;
const ENDED_CHAT: u64 = 10;
const OLDER_CHAT: u64 = 11;
// Read and draw states share one bounded failure list.
const FAILURES: u32 = 25;
// The longest state includes the header, rows, Start and notes.
const LINES: u32 = 16;
// Nine review frames; six needs are one past the design's five-line bound.
const FRAMES: u32 = 9;
const SIX_NEEDS: u32 = 6;
// Two hours after the landing, at 09:42; a brief is written at 07:42.
const MINUTE: u64 = 60_000_000_000;
const NOW: Wall = Wall::from_nanos(582 * MINUTE);
const START_BOUND: Duration = Duration::from_secs(3);
const JUST_BEFORE_BOUND: Duration = Duration::from_millis(2900);
const EARLIER: Wall = Wall::from_nanos(NOW.as_nanos() - START_BOUND.as_nanos());
const READING: &str = "Reading Hello…";
const ASKING_TITLE: &[u8] = b"Export the CSV";
const NEED_DUE: Wall = Wall::from_nanos(582 * MINUTE + 1);
const BRIEF_AT: u64 = 462 * MINUTE;
const SENTENCE: &str = "3 changes landed overnight.";
const LEDE: &str = "csv-export is two of three tasks in; one waits on you.";
const CLOSED_BYLINE: &str = "written by the status agent 07:42 · /brief";
const OPENED_BRIEF: [&str; 3] = [SENTENCE, LEDE, "written by the status agent 07:42"];
const THIRD_PROJECT: u32 = 3;

fn status(brief: bool) -> w::ProjectStatus {
    w::ProjectStatus {
        project: PROJECT,
        landed: 9,
        main: 3,
        seen: 4,
        seen_main: if brief { 0 } else { 3 },
        last_landed: Some(BRIEF_AT + MINUTE),
        last_main: Some(BRIEF_AT),
        read: None,
        read_main: 0,
        writing: false,
        recent_main: List::with_capacity(0),
        writing_since: None,
        brief_deferred: false,
        previous: Some(0),
        queued: 0,
        red: false,
        branch: b"main".as_slice().into(),
        unpaid: false,
        brief: if brief {
            Some({
                w::StatusBrief {
                    points: List::from_boxed(Box::new([SENTENCE.as_bytes().into(), LEDE.as_bytes().into()])),

                    purposes: List::with_capacity(0),
                    at: BRIEF_AT,
                    landed: 3,
                    main: 3,
                }
            })
        } else {
            None
        },
    }
}
fn family(bytes: Box<[u8]>) -> jig_client::Family {
    jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes }
}
pub(super) fn line(task: u64, title: &[u8], activity: u64, ended: bool) -> c::TaskLine {
    let bounds =
        jig_client_protocol_link::Limits::new(f::limits().client.domain, f::limits().client.exchanges).unwrap();
    let mut rows =
        jig_client_protocol_link::translate::documents::tasks(jig_client_test_records::tasks_rows_record(), &bounds)
            .unwrap()
            .rows;
    let mut row = rows.swap_remove(0).unwrap();
    row.chip.task = task;
    row.chip.title = c::DocumentText::complete(c::Text::new(title.into(), f::limits().client.domain.text).unwrap());
    row.chip.phase = if ended { c::Phase::Ended } else { c::Phase::Idle };
    row.chip.details.phase = if ended { c::ChipPhase::Ended } else { c::ChipPhase::Active(c::RunStage::Idle) };
    row.waits_on = c::WaitsOn::Party { whom: c::Whom::Person(PARTY), task, kind: c::WaitedFor::Question, entries: 1 };
    row.project = PROJECT;
    row.last_activity = Wall::from_nanos(activity);
    row
}
fn me(third_project: bool) -> c::Me {
    let names = [b"Hello".as_slice(), b"shop", b"docs"];
    let mut me = f::me(if third_project { &names } else { &names[..2] });
    me.party.number = PARTY;
    me.deployment_role = Some(c::HeldRole::Owner);
    let mut goal = super::foot::template(jig_client::shapes::GOAL);
    goal.label = 8;
    me.projects.get_mut(0).unwrap().templates =
        List::from_boxed(Box::new([super::foot::template(jig_client::shapes::CHAT), goal, {
            let mut draft = super::foot::template(6);
            draft.executor = c::TemplateExecutor::Charter(12);
            draft
        }]));
    me
}
fn inbox() -> c::Inbox {
    c::Inbox {
        party: PARTY,
        needs: List::with_capacity(0),
        updates: List::with_capacity(0),
        next: None,
        cached_needs: 0,
        cached_updates: c::Count { value: 0, limited: false },
        results_seen: 0,
        updates_time_complete: true,
        selection: None,
    }
}
// Home's watches and reads use the same public deliveries as the root's fixtures.
pub(super) fn home(brief: Option<bool>, chats: &[c::TaskLine]) -> Domain {
    home_cards(brief, chats, false)
}
fn home_cards(brief: Option<bool>, chats: &[c::TaskLine], needs: bool) -> Domain {
    home_read(brief, chats, needs, None)
}
pub(super) fn home_read(
    brief: Option<bool>,
    chats: &[c::TaskLine],
    needs: bool,
    playground: Option<(Option<u32>, w::PlaygroundState)>,
) -> Domain {
    home_at(brief, chats, needs, playground, Address::Home { project: PROJECT })
}
pub(super) fn question_root() -> Domain {
    home_at(Some(false), &[], true, None, Address::Chat { task: CHAT })
}
fn home_at(
    brief: Option<bool>,
    chats: &[c::TaskLine],
    needs: bool,
    playground: Option<(Option<u32>, w::PlaygroundState)>,
    address: Address,
) -> Domain {
    home_rows(brief, chats, &[], needs, playground, address, LEDE.as_bytes())
}
fn home_rows(
    brief: Option<bool>,
    chats: &[c::TaskLine],
    goals: &[c::TaskLine],
    needs: bool,
    playground: Option<(Option<u32>, w::PlaygroundState)>,
    address: Address,
    lede: &[u8],
) -> Domain {
    home_projects(brief, chats, goals, needs, playground, address, lede, false)
}
#[expect(clippy::too_many_arguments, reason = "Home's independent reads")]
fn home_projects(
    brief: Option<bool>,
    chats: &[c::TaskLine],
    goals: &[c::TaskLine],
    needs: bool,
    playground: Option<(Option<u32>, w::PlaygroundState)>,
    address: Address,
    lede: &[u8],
    third_project: bool,
) -> Domain {
    let needs = if needs { entries() } else { List::with_capacity(0) };
    home_team(brief, chats, goals, &needs, playground, address, lede, third_project, None)
}
#[expect(clippy::too_many_arguments, reason = "the fixture supplies independent public reads for two projects")]
fn home_team(
    brief: Option<bool>,
    chats: &[c::TaskLine],
    goals: &[c::TaskLine],
    needs: &List<c::InboxEntry>,
    playground: Option<(Option<u32>, w::PlaygroundState)>,
    address: Address,
    lede: &[u8],
    third_project: bool,
    team: Option<team::Fixture<'_>>,
) -> Domain {
    read_home(brief, chats, goals, needs, playground, address, lede, third_project, team, None).0
}

// A start fixture sees each delivery separately and can hold the project's findings.
struct Loading {
    staged: Option<Staged>,
    hold_findings: bool,
    findings: Option<Up>,
    project_inbox: Option<skein_lib::Token>,
}
struct Staged {
    view: crate::View,
    tui: Tui,
    last: LoadRead,
}
impl Loading {
    fn frame_after(&mut self, root: &Domain, kind: LoadRead) {
        if let Some(staged) = &mut self.staged {
            frame_at(&mut staged.view, &mut staged.tui, root, NOW);
            if kind != LoadRead::Findings {
                only_reading(&staged.view, root, &staged.tui, NOW, kind);
            }
            staged.last = kind;
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum LoadRead {
    Other,
    Ways,
    Chats,
    Goals,
    Inbox,
    Approvals,
    Status,
    Asking,
    Roles,
    Project,
    Now,
    Findings,
}
fn load_read(down: &Down) -> LoadRead {
    let limits = f::limits().forge;
    match down {
        Down::Open { subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. } => {
            if query.phase.is_some() {
                LoadRead::Other
            } else if query.label == Some(3) {
                LoadRead::Roles
            } else if query.tracked == Some(true) {
                LoadRead::Goals
            } else {
                LoadRead::Chats
            }
        }
        Down::Open { subject: Watchable::Jig(c::Subject::Inbox { .. }), .. }
        | Down::Read {
            what: Readable::Jig(c::Read::Question { .. } | c::Read::Escalation { .. } | c::Read::Inbox { .. }),
            ..
        } => LoadRead::Inbox,
        Down::Open { subject, .. } if Some(subject) == d::forge::approvals::watch(&limits).as_ref() => {
            LoadRead::Approvals
        }
        Down::Open { subject, .. } if Some(subject) == d::forge::findings::watch(PROJECT, &limits).as_ref() => {
            LoadRead::Findings
        }
        Down::Open { subject, .. }
            if Some(subject) == d::forge::status::watch(PROJECT, &limits).as_ref()
                || Some(subject) == d::forge::status::watch(OTHER_PROJECT, &limits).as_ref() =>
        {
            LoadRead::Status
        }
        Down::Read { what: Readable::Jig(c::Read::Project { .. }), .. } => LoadRead::Project,
        Down::Read { what: Readable::Jig(c::Read::Notes { .. }), .. } => LoadRead::Now,
        Down::Read { what: Readable::Jig(c::Read::Task { .. }), .. } => LoadRead::Asking,
        Down::Read { what: Readable::Family { record, .. }, .. } if f::classes_read(&record.bytes) => LoadRead::Ways,
        Down::Save { .. }
        | Down::Erase { .. }
        | Down::Send { .. }
        | Down::Open { .. }
        | Down::Continue { .. }
        | Down::Close { .. }
        | Down::Read { .. } => LoadRead::Other,
    }
}
fn next_read(out: &mut Queue<Request>, staged: bool) -> Option<Request> {
    if staged {
        let mut next = 0;
        let mut first = LoadRead::Findings;
        for (index, request) in out.iter().enumerate() {
            let kind = if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request {
                load_read(down)
            } else {
                LoadRead::Other
            };
            if kind < first {
                next = index;
                first = kind;
            }
        }
        for _ in 0..next {
            let front = out.pop().unwrap();
            out.push(front);
        }
    }
    out.pop()
}

#[expect(clippy::too_many_arguments, reason = "the fixture supplies independent public reads for two projects")]
#[expect(clippy::too_many_lines, reason = "the fixture supplies Home's independent public reads and brief")]
fn read_home(
    brief: Option<bool>,
    chats: &[c::TaskLine],
    goals: &[c::TaskLine],
    needs: &List<c::InboxEntry>,
    playground: Option<(Option<u32>, w::PlaygroundState)>,
    address: Address,
    lede: &[u8],
    third_project: bool,
    team: Option<team::Fixture<'_>>,
    mut loading: Option<&mut Loading>,
) -> (Domain, Option<skein_lib::Token>) {
    let chat = address == (Address::Chat { task: CHAT });
    let mut playground = playground;
    let mut limits = f::limits();
    if third_project {
        limits.client.domain.projects = THIRD_PROJECT;
    }
    let mut root = d::unlinked(&limits, f::SEED);
    let event = |root: &mut Domain, event| {
        let env = skein_lib::Env { now: skein_lib::Time::ZERO, wall: f::NOW, limits };
        let mut out = Queue::uncapped();
        d::step(root, &env, event, &mut out);
        d::settle(root, &env, &mut out);
        out
    };
    let client = |root: &mut Domain, step| event(root, Event::Client { event: step });
    client(&mut root, jig_client::Event::StartUnlinked { kept: List::with_capacity(0) });
    if chat {
        event(
            &mut root,
            Event::LookKept {
                look: d::pages::terminal::Look {
                    terminal: true,
                    theme: d::pages::terminal::Theme::Dark,
                    font: d::pages::terminal::Font::DejaVu,
                    night: false,
                },
            },
        );
    }
    event(&mut root, Event::Launchpad);
    let mut out = event(
        &mut root,
        Event::Start { address, kept: List::with_capacity(0), with: Some(jig_client::With::Transport) },
    );
    append(&mut out, client(&mut root, jig_client::Event::Up { up: Up::Served { served: true } }));
    let me_opened = Up::Watched {
        watch: skein_lib::Token::new(0),
        event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me(third_project)))),
    };
    let mut me_output = client(&mut root, jig_client::Event::Up { up: me_opened });
    while let Some(request) = me_output.pop() {
        out.push(request);
    }
    if let Some(loading) = &mut loading {
        loading.frame_after(&root, LoadRead::Other);
    }
    let mut rail = None;
    while let Some(request) = next_read(&mut out, loading.is_some()) {
        let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request else { continue };
        let kind = if loading.is_some() { load_read(&down) } else { LoadRead::Other };
        let up = match down {
            Down::Open { watch, subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. }
                if query.label == Some(3) =>
            {
                let Some(team) = &team else { continue };
                let Some(roles) = team.roles else { continue };
                Up::Watched { watch, event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(team::roles(roles)))) }
            }
            Down::Read { read, what: Readable::Jig(c::Read::Project { .. }) } if team.is_some() => Up::ReadDone {
                read,
                result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Project(
                    Box::new(team::project()),
                ))),
            },
            Down::Open { watch, subject, .. }
                if team.is_some()
                    && Some(&subject) == d::forge::findings::watch(PROJECT, &f::limits().forge).as_ref() =>
            {
                Up::FamilyDelivered {
                    watch,
                    record: family(wire::findings(&team::findings(team.as_ref().unwrap()))),
                    digest: [0; 32],
                }
            }
            Down::Read { read, what: Readable::Jig(c::Read::Notes { scope, .. }) } if team.is_some() => Up::ReadDone {
                read,
                result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Notes(Box::new(team::now(scope))))),
            },
            Down::Open { watch, subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. } => {
                let mut rows = List::with_capacity(u32::try_from(chats.len().max(goals.len())).unwrap());
                let source = if query.phase.is_some() {
                    &[][..]
                } else if query.tracked == Some(true) {
                    goals
                } else {
                    chats
                };
                for row in source {
                    if query.project.is_none() || query.project == Some(row.project) {
                        rows.push(row.clone()).unwrap();
                    }
                }
                Up::Watched {
                    watch,
                    event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(c::Tasks {
                        live_tail: None,
                        ended_mark: 0,
                        rows,
                        more: false,
                    }))),
                }
            }
            Down::Open { watch, subject: Watchable::Jig(c::Subject::Task { task }), .. } => {
                let mut document = task_document();
                document.chip.task = task;
                document.project = PROJECT;
                document.result = None;
                document.flags.conversation = true;
                document.chip.details.phase = c::ChipPhase::Active(c::RunStage::Idle);
                document.waits_on =
                    c::WaitsOn::Party { whom: c::Whom::Person(PARTY), task, kind: c::WaitedFor::Question, entries: 1 };
                Up::Watched { watch, event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(document))) }
            }
            Down::Open { watch, subject: Watchable::Jig(c::Subject::Inbox { project, .. }), .. } => {
                if brief.is_none() && !chat {
                    continue;
                }
                if project.is_none() {
                    rail = Some(watch);
                } else if project == Some(PROJECT)
                    && let Some(loading) = &mut loading
                {
                    loading.project_inbox = Some(watch);
                }
                inbox_delivery(watch, matching_needs(needs, project))
            }
            Down::Open { watch, subject, .. }
                if Some(&subject) == d::forge::status::watch(PROJECT, &limits.forge).as_ref() =>
            {
                let Some(brief) = brief else { continue };
                let mut status = status(brief);
                if let Some(brief) = &mut status.brief {
                    brief.points = List::from_boxed(Box::new([SENTENCE.as_bytes().into(), lede.into()]));
                }
                let record = family(wire::project_status(&status));
                assert!(d::forge::status::document(&record, limits.forge).is_some(), "status decodes");
                Up::FamilyDelivered { watch, record, digest: [0; 32] }
            }
            // The start's all-read fixtures receive an empty, whole approvals answer.
            Down::Open { watch, subject, .. }
                if loading.is_some() && Some(&subject) == d::forge::approvals::watch(&f::limits().forge).as_ref() =>
            {
                let approvals = w::Approvals { rows: List::with_capacity(0), more: 0, follows: List::with_capacity(0) };
                Up::FamilyDelivered { watch, record: family(wire::approvals(&approvals)), digest: [0; 32] }
            }
            // Other fixtures deliver approval rows separately when a case needs them.
            Down::Open { subject, .. } if Some(&subject) == d::forge::approvals::watch(&f::limits().forge).as_ref() => {
                continue;
            }
            Down::Open { watch, .. } => Up::WatchEnded { watch, end: c::WatchEnd::Unknown },
            Down::Read { read, what: Readable::Family { record, .. } }
                if wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap().read == w::Read::Playground =>
            {
                let Some((project, state)) = playground.take() else { continue };
                Up::ReadDone {
                    read,
                    result: jig_client::Readout::Family {
                        family: wire::FORGE,
                        record: Some(wire::playground_answer(&w::PlaygroundAnswer {
                            state,
                            project,
                            forge: wire::FORGE,
                            provider: 17,
                            owner: b"demo".as_slice().into(),
                            name: b"demo".as_slice().into(),
                            cues: List::with_capacity(0),
                        })),
                    },
                }
            }
            Down::Read { read, what: Readable::Family { record, .. } } if f::classes_read(&record.bytes) => {
                Up::ReadDone {
                    read,
                    result: jig_client::Readout::Family { family: wire::FORGE, record: Some(f::classes_setting()) },
                }
            }
            Down::Read { read, what: Readable::Jig(c::Read::Task { task }) } if loading.is_some() => {
                let mut document = task_document();
                document.chip.task = task;
                document.chip.title = c::DocumentText::complete(
                    c::Text::new(ASKING_TITLE.into(), f::limits().client.domain.text).unwrap(),
                );
                Up::ReadDone {
                    read,
                    result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Task(Box::new(document)))),
                }
            }
            Down::Read { read, what: Readable::Jig(c::Read::Tasks { .. }) } => Up::ReadDone {
                read,
                result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(Box::new(c::TaskPage {
                    ended_mark: 0,
                    live: List::with_capacity(0),
                    live_after: None,
                    ended: c::EndedGroup::None,
                })))),
            },
            Down::Read { read, what: Readable::Jig(c::Read::Inbox { group, .. }) } => {
                if brief.is_none() {
                    continue;
                }
                Up::ReadDone {
                    read,
                    result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Inbox(Box::new(
                        c::InboxPage {
                            rows: if group == c::InboxReadGroup::Needs {
                                needs.clone()
                            } else {
                                List::with_capacity(0)
                            },
                            cut: false,
                            before: None,
                            after: None,
                            selection: None,
                        },
                    )))),
                }
            }
            Down::Send { attempt, request, .. }
                if Some(&request) == d::forge::status::ask(PROJECT, &limits.forge).as_ref() =>
            {
                Up::Answer {
                    attempt,
                    envelope: skein_lib::RequestEnvelope::Final,
                    why: None,
                    answer: Some(jig_client::Answered::Family(family(wire::answer(&w::Answer {
                        outcome: w::Outcome::Looked,
                    })))),
                }
            }
            Down::Read { read, what: Readable::Jig(c::Read::Question { task, message }) } => Up::ReadDone {
                read,
                result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Question(Box::new(
                    question_card(task, message),
                )))),
            },
            Down::Read { read, what: Readable::Jig(c::Read::Escalation { task }) } => Up::ReadDone {
                read,
                result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Escalation(Box::new(held_card(
                    task,
                ))))),
            },
            Down::Save { .. }
            | Down::Erase { .. }
            | Down::Send { .. }
            | Down::Continue { .. }
            | Down::Close { .. }
            | Down::Read { .. } => continue,
        };
        if let Some(loading) = &mut loading
            && loading.hold_findings
            && kind == LoadRead::Findings
        {
            assert!(loading.findings.replace(up).is_none(), "one findings document is held back");
            continue;
        }
        append(&mut out, client(&mut root, jig_client::Event::Up { up }));
        if let Some(loading) = &mut loading {
            loading.frame_after(&root, kind);
        }
    }
    (root, rail)
}
fn task_document() -> c::Task {
    let bounds =
        jig_client_protocol_link::Limits::new(f::limits().client.domain, f::limits().client.exchanges).unwrap();
    jig_client_protocol_link::translate::documents::task(jig_client_test_records::task_record(), &bounds).unwrap()
}
fn inbox_delivery(watch: skein_lib::Token, rows: List<c::InboxEntry>) -> Up {
    let mut document = inbox();
    document.cached_needs = rows.len();
    document.needs = rows;
    Up::Watched { watch, event: c::WatchEvent::Delivered(c::Delivery::Inbox(Box::new(document))) }
}
fn matching_needs(needs: &List<c::InboxEntry>, project: Option<u32>) -> List<c::InboxEntry> {
    let mut rows = List::with_capacity(needs.len());
    for entry in needs {
        if project.is_none() || project == entry.project {
            rows.push(entry.clone()).unwrap();
        }
    }
    rows
}
fn question_card(task: u64, message: u64) -> c::Question {
    let mut chip = task_document().chip;
    chip.task = task;
    chip.title = c::DocumentText::complete(
        c::Text::new(b"csv-export".as_slice().into(), f::limits().client.domain.text).unwrap(),
    );
    c::Question {
        task: chip,
        from: None,
        message,
        words: c::DocumentText::complete(
            c::Text::new(b"comma or semicolon?".as_slice().into(), f::limits().client.domain.text).unwrap(),
        ),
        since: Wall::EPOCH,
        acts: List::from_boxed(Box::new([c::Offered {
            act: c::ActKind::Answer,
            admission: c::Admission::Allowed,
            effect: None,
        }])),
        ending: None,
    }
}
fn held_card(task: u64) -> c::Escalation {
    let mut document = task_document();
    document.chip.task = task;
    document.chip.title = c::DocumentText::complete(
        c::Text::new(b"Held task".as_slice().into(), f::limits().client.domain.text).unwrap(),
    );
    document.hold = None;
    c::Escalation { task: Box::new(document), acts: List::with_capacity(0) }
}
fn entries() -> List<c::InboxEntry> {
    let mut entries = List::with_capacity(f::limits().client.domain.rows);
    for (number, object, card) in [
        (CHAT, c::InboxObject::Question { message: 1 }, c::Card::Question(Box::new(question_card(CHAT, 1)))),
        (ENDED_CHAT, c::InboxObject::Escalation { revision: 1 }, c::Card::Escalation(Box::new(held_card(ENDED_CHAT)))),
    ] {
        entries
            .push(c::InboxEntry {
                parts: List::with_capacity(0),
                card: Some(card),
                reply: None,
                task: c::TaskLink::Stored { number, status: None },
                project: Some(PROJECT),
                object,
                activity: Some(1),
                at: Some(Wall::EPOCH),
                bound: None,
                unread: None,
                cursor: c::InboxCursor::Inbox { task: number, object, at: Some(Wall::EPOCH) },
                projects: List::with_capacity(0),
            })
            .unwrap();
    }
    entries
}
fn append(out: &mut Queue<Request>, mut more: Queue<Request>) {
    while let Some(request) = more.pop() {
        out.push(request);
    }
}
fn build(root: &Domain, tui: &Tui) -> crate::View {
    build_with_words(root, tui, f::words())
}
fn build_with_words(root: &Domain, tui: &Tui, words: crate::words::Words) -> crate::View {
    let mut view = f::view_of(words);
    crate::build(&mut view, tui, root, NOW, &mut Queue::uncapped());
    view
}
fn live_at(at: Wall) -> Tui {
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Link { link: jig_client::Link::Live, at });
    tui
}
fn frame_at(view: &mut crate::View, tui: &mut Tui, root: &Domain, at: Wall) {
    if crate::build(view, tui, root, at, &mut Queue::uncapped()) {
        tui.step(Told::LaunchpadWaitEnded);
    }
}
fn later(at: Wall, span: Duration) -> Wall {
    Wall::from_nanos(at.as_nanos().checked_add(span.as_nanos()).unwrap())
}
fn start_home(loading: &mut Loading) -> Domain {
    let chat = line(CHAT, b"Away mode", BRIEF_AT, false);
    let goal = goal(OLDER_CHAT, BRIEF_AT, PARTY, false);
    let mut needs = entries();
    needs.swap_remove(1).unwrap(); // One listed question has an asking-task read.
    read_home(
        Some(true),
        &[chat],
        &[goal],
        &needs,
        None,
        Address::Home { project: PROJECT },
        LEDE.as_bytes(),
        false,
        Some(team::Fixture { roles: Some(&[b"Prover"]), areas: true, you: false }),
        Some(loading),
    )
    .0
}
fn all_start_reads() -> Domain {
    start_home(&mut Loading { staged: None, hold_findings: false, findings: None, project_inbox: None })
}

#[expect(clippy::disallowed_methods, reason = "the frame print is validated UTF-8 for its row assertions")]
fn only_reading(view: &crate::View, root: &Domain, tui: &Tui, at: Wall, kind: LoadRead) {
    use skein_ui_screen::{Focus, Frame, Size, render};
    let tree = view.tree();
    assert_eq!(body(tree).as_slice(), &[Box::from(READING.as_bytes())], "after {kind:?}");
    let reading = f::find(tree, Role::Paragraph, READING.as_bytes());
    assert_eq!(reading.styles.as_slice(), &[look::HINT]);
    assert!(launchpad::read(root, tui, view.words(), at).rows().is_empty());
    assert!(crate::arrow(view, crate::Arrow::Up).is_none());
    let size = Size { columns: 80, rows: 24 };
    let mut frame = Frame::new(size);
    render(tree, &crate::theme(Scheme::Dark, None), size, &mut Focus::default(), &mut frame);
    let printed = frame.print();
    let mut lines = core::str::from_utf8(&printed).unwrap().lines();
    assert_eq!(lines.next().unwrap().trim(), "");
    assert_eq!(lines.next().unwrap().trim_end(), "  ▄█▀▀   temper");
    assert_eq!(lines.next().unwrap().trim_end(), " ▄█▄█▄█  127.0.0.1:8367");
    assert_eq!(lines.next().unwrap().trim(), "");
    assert_eq!(lines.next().unwrap().trim(), READING);
}

#[test]
fn the_start_draws_all_sections_after_its_last_answer() {
    let mut loading = Loading {
        staged: Some(Staged { view: f::view(), tui: live_at(NOW), last: LoadRead::Other }),
        hold_findings: false,
        findings: None,
        project_inbox: None,
    };
    start_home(&mut loading);
    let staged = loading.staged.unwrap();
    assert_eq!(staged.last, LoadRead::Findings);
    for head in [b"Where you left off".as_slice(), b"Needs you", b"Team on Hello", b"Start"] {
        f::find(staged.view.tree(), Role::Paragraph, head);
    }
    f::find(staged.view.tree(), Role::Paragraph, SENTENCE.as_bytes());
    let together = body(staged.view.tree());
    let mut at_once = f::view();
    frame_at(&mut at_once, &mut live_at(NOW), &all_start_reads(), NOW);
    assert_eq!(together, body(at_once.tree()));
}

#[test]
fn the_start_draws_at_its_bound_then_takes_late_reads() {
    let mut loading = Loading { staged: None, hold_findings: true, findings: None, project_inbox: None };
    let mut root = start_home(&mut loading);
    let mut tui = live_at(NOW);
    let mut view = f::view();
    let almost = later(NOW, JUST_BEFORE_BOUND);
    let bound = later(NOW, START_BOUND);
    frame_at(&mut view, &mut tui, &root, almost);
    only_reading(&view, &root, &tui, almost, LoadRead::Findings);
    assert_eq!(view.tick(), Some(bound));
    frame_at(&mut view, &mut tui, &root, bound);
    f::find(view.tree(), Role::Paragraph, b"Start");
    let partial = body(view.tree());
    assert!(skein_lib::bytes::find(need_row_words(&partial, b"Prover"), b"tests").is_none());
    f::client(&mut root, jig_client::Event::Up { up: loading.findings.take().expect("findings read") });
    frame_at(&mut view, &mut tui, &root, bound);
    let complete = body(view.tree());
    assert!(skein_lib::bytes::find(need_row_words(&complete, b"Prover"), b"tests").is_some());
}

#[test]
fn returning_to_home_never_restarts_the_wait() {
    for end in [NOW, later(NOW, START_BOUND)] {
        let mut root = if end == NOW {
            all_start_reads()
        } else {
            start_home(&mut Loading { staged: None, hold_findings: true, findings: None, project_inbox: None })
        };
        let mut tui = live_at(NOW);
        let mut view = f::view();
        frame_at(&mut view, &mut tui, &root, end);
        for address in [Address::Accounts, Address::Home { project: PROJECT }] {
            f::event(&mut root, Event::Went { place: d::Place::Address(address) });
            tui.step(Told::Went);
            frame_at(&mut view, &mut tui, &root, end);
        }
        // A returned Home lacks LeftOff's answers. Even a wall adjustment cannot restart the wait.
        assert!(!d::pages::launchpad::answered(&root, PROJECT));
        frame_at(&mut view, &mut tui, &root, NOW);
        assert_eq!(tui.launchpad_deadline(), None);
        f::find(view.tree(), Role::Paragraph, b"Start");
    }
}

fn body(tree: &skein_ui::Tree) -> List<Box<[u8]>> {
    let mut result = List::with_capacity(tree.len());
    for region in tree.nodes() {
        if region.region != Some(look::TOP) && region.region != Some(look::SECTIONS) {
            continue;
        }
        let start = f::index(tree, region.id);
        let end = start.checked_add(usize::try_from(region.size).unwrap()).unwrap();
        for node in &tree.nodes()[start..end] {
            if node.role == (Role::Heading { level: 1 })
                || node.role == Role::Paragraph
                || node.role == Role::Item
                || node.role == Role::Alert
            {
                let text = f::text(tree, node);
                if !text.is_empty() {
                    result.push(text).unwrap();
                }
            }
        }
    }
    result
}
#[expect(
    clippy::disallowed_methods,
    reason = "read-state rows ignore padding; the room table and goldens check its exact columns"
)]
fn same_words(a: &[u8], b: &[u8]) -> bool {
    a.split(|byte| *byte == b' ')
        .filter(|word| !word.is_empty())
        .eq(b.split(|byte| *byte == b' ').filter(|word| !word.is_empty()))
}
fn start_lines(lines: &mut List<&'static [u8]>, project: Option<&[u8]>) {
    if project.is_some() {
        lines.push(b"Start").unwrap();
        lines.push(b"/ask   Ask temper").unwrap();
    }
}
#[test]
#[expect(clippy::too_many_lines, reason = "one table checks launchpad read states, their tick and bindings")]
fn the_launchpad_says_each_state() {
    let mut words = f::words();
    let brief = home(Some(true), &[]);
    let headline = home(Some(false), &[]);
    let unanswered = home(None, &[]);
    let left = home(None, &[line(CHAT, b"Away mode", 1, false), line(ENDED_CHAT, b"Ended", 3, true)]);
    let sorted = home(None, &[line(OLDER_CHAT, b"Older", 0, false), line(CHAT, b"Away mode", 1, false)]);
    let ended = home(None, &[line(ENDED_CHAT, b"Ended", 3, true)]);
    let mut session_line = line(CHAT, b"Away mode", 1, false);
    session_line.chip.executor = c::ChipExecutor::Agent { charter: 12, scope: None };
    let session = home(None, &[session_line]);
    let (mut start, _) = f::live(Some(f::me(&[b"Hello", b"Demo"])));
    f::event(&mut start, Event::Launchpad);
    f::event(&mut start, Event::Went { place: d::Place::Address(Address::Home { project: PROJECT }) });
    let (none, _) = f::live(Some(f::me(&[])));
    let (before, _) = f::live(None);
    let (starting, _) = f::starting();
    let (mut offline, watch) = f::live(Some(f::me(&[b"Hello"])));
    f::event(&mut offline, Event::Launchpad);
    f::event(&mut offline, Event::Went { place: d::Place::Address(Address::Home { project: PROJECT }) });
    f::client(&mut offline, jig_client::Event::Up { up: Up::WatchEnded { watch, end: c::WatchEnd::Dropped } });
    let (mut stale, _) = f::live(Some(f::me(&[b"Hello"])));
    f::client(&mut stale, jig_client::Event::Up { up: Up::Served { served: false } });
    let signed_out = f::signed_out();
    let until = Some(later(NOW, START_BOUND));
    let waiting = live_at(NOW);
    let mut unkept = live_at(NOW);
    unkept.step(Told::Kept { written: false });
    unkept.step(Told::NotOpened { address: Some(b"http://127.0.0.1:8367/home".as_slice().into()) });
    let mut signing = Tui::new(f::ADDRESS);
    signing.step(Told::Local { local: Local::Signing });
    let ordinary = live_at(EARLIER);
    let needs = home_cards(Some(false), &[], true);
    let (mut second, _) = f::live(Some(f::me(&[b"Hello", b"Demo"])));
    f::event(&mut second, Event::Launchpad);
    f::event(&mut second, Event::Went { place: d::Place::Address(Address::Home { project: OTHER_PROJECT }) });
    let mut noted = live_at(EARLIER);
    noted.step(Told::Notice { notice: Some(crate::Notice::Unknown { words: b"/unknown".as_slice().into() }) });
    let playground = home_read(
        Some(true),
        &[line(CHAT, b"Away mode", 1, false)],
        true,
        Some((Some(PROJECT), w::PlaygroundState::Running)),
    );
    let other_playground = home_read(Some(true), &[], false, Some((Some(OTHER_PROJECT), w::PlaygroundState::Running)));
    let starting_playground = home_read(Some(true), &[], false, Some((Some(PROJECT), w::PlaygroundState::Starting)));
    let rows = [
        (
            "design session",
            &session,
            &ordinary,
            &["Where you left off", "Away mode, a chat · today 00:00 · waiting on you"][..],
            Some(Wall::from_nanos(1440 * MINUTE)),
        ),
        (
            "the playground running in the project",
            &playground,
            &ordinary,
            &[
                "This is the playground: a scripted model and in-memory forge. Set temper up in your browser when you're ready to leave it.",
                "Where you left off",
                "Away mode, a chat · today 00:00 · waiting on you",
                "Needs you",
                "? csv-export: comma or semicolon? · asked 9 h 42 min ago",
                "• Held task: Held task  /needs walks them",
            ][..],
            Some(Wall::from_nanos(583 * MINUTE)),
        ),
        (
            "the playground in another project",
            &other_playground,
            &ordinary,
            &[
                "Three pieces of work landed since you last looked. Nothing needs you.",
                "3 changes landed overnight.",
                "written by the status agent 07:42 · /brief",
            ][..],
            Some(Wall::from_nanos(583 * MINUTE)),
        ),
        (
            "the playground starting",
            &starting_playground,
            &ordinary,
            &[
                "Three pieces of work landed since you last looked. Nothing needs you.",
                "3 changes landed overnight.",
                "written by the status agent 07:42 · /brief",
            ][..],
            Some(Wall::from_nanos(583 * MINUTE)),
        ),
        (
            "needs read",
            &needs,
            &ordinary,
            &[
                "The last piece of work landed 2 hours ago. Two things need you.",
                "Needs you",
                "? csv-export: comma or semicolon? · asked 9 h 42 min ago",
                "• Held task: Held task  /needs walks them",
            ][..],
            Some(Wall::from_nanos(583 * MINUTE)),
        ),
        ("Home project takes precedence", &second, &waiting, &["Reading Demo…"][..], until),
        (
            "notes follow sections",
            &left,
            &noted,
            &["Where you left off", "Away mode, a chat · today 00:00 · waiting on you"][..],
            Some(Wall::from_nanos(1440 * MINUTE)),
        ),
        (
            "new brief",
            &brief,
            &ordinary,
            &[
                "Three pieces of work landed since you last looked. Nothing needs you.",
                "3 changes landed overnight.",
                "written by the status agent 07:42 · /brief",
            ][..],
            Some(Wall::from_nanos(583 * MINUTE)),
        ),
        (
            "no brief",
            &headline,
            &ordinary,
            &["The last piece of work landed 2 hours ago. Nothing needs you."][..],
            Some(Wall::from_nanos(583 * MINUTE)),
        ),
        ("unanswered", &unanswered, &waiting, &[READING][..], until),
        (
            "left off skips ended and sorts activity",
            &left,
            &ordinary,
            &["Where you left off", "Away mode, a chat · today 00:00 · waiting on you"][..],
            Some(Wall::from_nanos(1440 * MINUTE)),
        ),
        (
            "left off sorts activity",
            &sorted,
            &ordinary,
            &[
                "Where you left off",
                "Away mode, a chat · today 00:00 · waiting on you",
                "Older, a chat · today 00:00 · waiting on you",
            ][..],
            Some(Wall::from_nanos(1440 * MINUTE)),
        ),
        ("no live chat", &ended, &ordinary, &[][..], None),
        ("start address", &start, &waiting, &[READING][..], until),
        ("offline cached project", &offline, &ordinary, &[][..], None),
        ("before me", &before, &waiting, &["Connecting to 127.0.0.1:8367"][..], None),
        ("starting", &starting, &ordinary, &["Connecting to 127.0.0.1:8367"][..], None),
        ("signing", &signed_out, &signing, &["Connecting to 127.0.0.1:8367"][..], None),
        (
            "out of date",
            &stale,
            &waiting,
            &[
                "temper",
                "127.0.0.1:8367 runs another build of temper.",
                "Start the build 127.0.0.1:8367 runs, then try again.",
            ][..],
            None,
        ),
        (
            "not kept",
            &start,
            &unkept,
            &[
                READING,
                "This sign-in could not be kept: the next temper asks for a link again.",
                "Open http://127.0.0.1:8367/home in your browser.",
            ][..],
            until,
        ),
        (
            "no project",
            &none,
            &waiting,
            &["No project yet", "Setting temper up makes your first project: open http://127.0.0.1:8367 in a browser."]
                [..],
            None,
        ),
    ];
    let mut failures = List::with_capacity(FAILURES);
    for (name, root, tui, lines, tick) in rows {
        let view = build_with_words(root, tui, words);
        let text = body(view.tree());
        let mut expected = List::with_capacity(LINES);
        let part = launchpad::read(root, tui, view.words(), NOW);
        for line in lines {
            expected.push(line.as_bytes()).unwrap();
        }
        if !crate::refused(root, tui) && tick != until {
            start_lines(&mut expected, part.project.as_deref());
        }
        if tui.notice().is_some() {
            let notice = f::find(view.tree(), Role::Text, "Unknown command /unknown · /help lists them".as_bytes());
            assert_eq!(notice.styles.as_slice(), &[look::SIGNAL]);
        }
        let mut good =
            text.len() == expected.len() && view.tick() == tick && skein_ui::outline::check(view.tree()).is_none();
        for (text, expected) in text.iter().zip(&expected) {
            good &= if expected.starts_with(b"/") { text.as_ref() == *expected } else { same_words(text, expected) };
        }
        let mut bound = 0_u32;
        for node in view.tree().nodes() {
            if node.binding.is_some() {
                bound = bound.checked_add(1).unwrap();
                good &= node.role == Role::TextArea;
            }
            if node.role == Role::Alert {
                good &= node.styles.as_slice() == [look::REFUSED];
            }
        }
        if !good || bound != u32::from(!crate::refused(root, tui)) {
            failures.push(name).unwrap();
        }
        words = view.into_words();
    }
    let mut ticking = build_with_words(&headline, &ordinary, words);
    let mut patches = Queue::uncapped();
    crate::build(&mut ticking, &ordinary, &headline, NOW, &mut patches);
    assert!(patches.is_empty(), "an unchanged frame does not rebuild");
    crate::build(&mut ticking, &ordinary, &headline, Wall::from_nanos(583 * MINUTE), &mut patches);
    if ticking.tick() != Some(Wall::from_nanos(584 * MINUTE)) {
        failures.push("the headline did not rebuild at its minute").unwrap();
    }
    words = ticking.into_words();
    for (root, tui, state, style, expected) in [
        (&brief, &ordinary, "● Live", look::LIVE, "● Live · Hello"),
        (&none, &ordinary, "● Live", look::LIVE, "● Live"),
        (&before, &ordinary, "● Connecting", look::WAITING, "● Connecting"),
        (&starting, &ordinary, "● Connecting", look::WAITING, "● Connecting"),
        (&signed_out, &signing, "● Connecting", look::WAITING, "● Connecting"),
        (&offline, &ordinary, "● Offline", look::DOWN, "● Offline · Hello"),
    ] {
        let view = build_with_words(root, tui, words);
        let (left, right) = f::bottom_halves(view.tree());
        assert_eq!(f::text(view.tree(), left).as_ref(), expected.as_bytes());
        assert!(f::text(view.tree(), right).is_empty());
        assert_eq!(f::find(view.tree(), Role::Text, state.as_bytes()).styles.as_slice(), &[style]);
        words = view.into_words();
    }
    let part = launchpad::read(&brief, &ordinary, &words, NOW);
    let view = draw_with_words(part, 80, 0, words);
    let (left, right) = f::bottom_halves(view.tree());
    assert_eq!(f::text(view.tree(), left).as_ref(), "● Live · Hello · Claude Opus 5.5 · high".as_bytes());
    assert!(f::text(view.tree(), right).is_empty());
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Brief);
    let part = launchpad::read(&brief, &tui, view.words(), NOW);
    let expected = [
        ("Three pieces of work landed since you last looked. Nothing needs you.", None),
        ("3 changes landed overnight.", None),
        (LEDE, None),
        ("written by the status agent 07:42", Some(look::BYLINE)),
    ];
    assert_eq!(usize::try_from(part.lines.len()).unwrap(), expected.len());
    for (line, (expected, style)) in part.lines.iter().zip(expected) {
        assert_eq!((line.words.as_ref(), line.style), (expected.as_bytes(), style));
    }
    draw_states(&mut failures, view.into_words());
    assert!(failures.is_empty(), "launchpad rows: {failures:?}");
    needs_at_the_bound();
    follow_at_the_bound();
}

fn follow_at_the_bound() {
    use temper_client_view_kit::needs::{FOLLOW_SHORT, FOLLOW_TITLE, approvals_with_follows, follow_need};
    const ONE_HOUR_AGO: Wall = Wall::from_nanos((582 - 60) * MINUTE);
    let mut root = home(Some(false), &[]);
    let follow =
        d::forge::approvals::FollowNeed { project: PROJECT, since: ONE_HOUR_AGO, bound: NEED_DUE, ..follow_need() };
    approvals_with_follows(&mut root, &[], 0, &[follow]);
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns: 150 });
    let mut view = build(&root, &tui);
    let before = body(view.tree());
    let expected = skein_lib::bytes::concat(&[
        "• ".as_bytes(),
        FOLLOW_TITLE.as_bytes(),
        b": ",
        FOLLOW_SHORT.as_bytes(),
        " · asked 1 h ago".as_bytes(),
    ]);
    let row = need_row_words(&before, "• ".as_bytes());
    assert!(row.starts_with(&expected), "before bound: {row:?}");
    assert!(skein_lib::bytes::find(row, b"overdue").is_none());
    assert_eq!(view.tick(), Some(NEED_DUE));
    crate::build(&mut view, &tui, &root, NEED_DUE, &mut Queue::uncapped());
    let after = body(view.tree());
    let row = need_row_words(&after, "• ".as_bytes());
    assert!(row.starts_with(&skein_lib::bytes::concat(&[&expected, " · overdue".as_bytes()])), "at the bound: {row:?}");
}

fn bounded_needs_home() -> Domain {
    use temper_client_view_kit::{home as kit, needs};
    let object = needs::object(1);
    let c::ReadValue::Question(mut question) = kit::home_need_page(object) else { panic!("a question fixture") };
    question.task.title = needs::words("csv-export");
    question.words = needs::words("comma or semicolon?");
    let mut row = kit::need_row(object, c::ReadValue::Question(question));
    row.bound = Some(c::waits::Bound::At { at: NEED_DUE, then: c::AtBound::Overdue });
    let entries = List::from_boxed(Box::new([row]));
    let mut root = home_team(
        Some(false),
        &[],
        &[],
        &entries,
        None,
        Address::Home { project: PROJECT },
        LEDE.as_bytes(),
        false,
        None,
    );
    needs::approvals(&mut root, &[d::forge::approvals::Row { bound: Some(NEED_DUE), ..needs::approval_row() }], 0);
    root
}

fn need_row_words<'a>(lines: &'a List<Box<[u8]>>, marker: &[u8]) -> &'a [u8] {
    for line in lines {
        if line.starts_with(marker) {
            return line;
        }
    }
    panic!("missing need with marker {marker:?}: {lines:?}");
}

fn needs_at_the_bound() {
    let root = bounded_needs_home();
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns: 110 });
    let mut view = build(&root, &tui);
    let before = body(view.tree());
    for (mark, line) in [
        ("? ", "? csv-export: comma or semicolon? · asked 9 h 42 min ago"),
        ("✓ ", "✓ A change: Approve A change on Forgejo · asked 9 h 42 min ago"),
    ] {
        let row = need_row_words(&before, mark.as_bytes());
        assert!(row.starts_with(line.as_bytes()), "before bound: {row:?}");
        assert!(skein_lib::bytes::find(row, b"overdue").is_none());
    }
    assert_eq!(view.tick(), Some(NEED_DUE), "the bound comes before the next change of age");
    crate::build(&mut view, &tui, &root, NEED_DUE, &mut Queue::uncapped());
    let tree = view.tree();
    let after = body(tree);
    for (mark, line) in [
        ("? ", "? csv-export: comma or semicolon? · asked 9 h 42 min ago · overdue"),
        ("✓ ", "✓ A change: Approve A change on Forgejo · asked 9 h 42 min ago · overdue"),
    ] {
        let row = need_row_words(&after, mark.as_bytes());
        assert!(row.starts_with(line.as_bytes()), "at the bound: {row:?}");
    }
    let mut count = 0_u32;
    for node in tree.nodes() {
        if node.role == Role::Text && f::text(tree, node).as_ref() == " · overdue".as_bytes() {
            assert_eq!(node.styles.as_slice(), [look::SIGNAL]);
            count = count.checked_add(1).unwrap();
        }
    }
    assert_eq!(count, 2);
}

fn draw(part: launchpad::Launchpad, columns: u16, needs: u32) -> crate::View {
    draw_with_words(part, columns, needs, f::words())
}
fn draw_with_words(part: launchpad::Launchpad, columns: u16, needs: u32, words: crate::words::Words) -> crate::View {
    let (root, _) = f::live(Some(f::me(if part.project.is_some() { &[b"Hello"] } else { &[] })));
    draw_for(&root, part, columns, needs, words)
}
fn draw_for(
    root: &Domain,
    mut part: launchpad::Launchpad,
    columns: u16,
    needs: u32,
    words: crate::words::Words,
) -> crate::View {
    part.columns = columns;
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Went);
    let mut foot = foot::read(root, &tui, &words, NOW);
    foot.columns = columns;
    foot.needs = d::pages::needs::Count { count: needs, cut: false };
    foot.closed = if part.project.is_some() { Some("Claude Opus 5.5 · high".as_bytes().into()) } else { None };
    let mut view = f::view_of(words);
    view::signed(&mut view, &view::Signed { body: view::Body::Launchpad(part), foot }, &mut Queue::uncapped());
    view
}
fn draw_states(failures: &mut List<&'static str>, mut words: crate::words::Words) {
    let root = home(None, &[]);
    let (foot_root, _) = f::live(Some(f::me(&[b"Hello"])));
    let tui = Tui::new(f::ADDRESS);
    // Money, sign-off and proposal cards, and the six-card bound, are drawn from data.
    for (name, count, expected) in [
        ("zero needs", 0_u32, &[][..]),
        ("question", 1, &["? need 0 /needs walks them"][..]),
        ("money", 2, &["? need 0", "$ need 1 /needs walks them"][..]),
        ("six needs", SIX_NEEDS, &["? need 0", "$ need 1", "✓ need 2", "• need 3", "• need 4 /needs walks them"][..]),
    ] {
        let mut part = launchpad::read(&root, &tui, &words, NOW);
        let mut needs = List::with_capacity(count);
        for number in 0..count {
            needs
                .push(launchpad::NeedRow {
                    object: c::ObjectKey::Task(9),
                    overdue: false,
                    since: None,
                    mark: match number {
                        0 => NeedMark::Question,
                        1 => NeedMark::Money,
                        2 => NeedMark::SignOff,
                        _ => NeedMark::Other,
                    },
                    words: skein_lib::bytes::concat(&[b"need ", skein_lib::Decimal::of(u64::from(number)).as_bytes()]),
                })
                .unwrap();
        }
        part.needs = needs.into_boxed();
        let view = draw_for(&foot_root, part, 80, count, words);
        let mut lines = List::with_capacity(count);
        let mut heads = 0_usize;
        let mut signals = 0_usize;
        for node in view.tree().nodes() {
            if node.role == Role::Item
                && !f::text(view.tree(), node).starts_with(b"/draft")
                && !f::text(view.tree(), node).starts_with(b"/change")
                && !f::text(view.tree(), node).starts_with(b"/ask")
            {
                lines.push(f::text(view.tree(), node)).unwrap();
            }
            if node.styles.as_slice() == [look::HEAD] {
                heads = heads.checked_add(1).unwrap();
            }
            if node.styles.as_slice() == [look::SIGNAL] && f::text(view.tree(), node).len() <= 3 {
                signals = signals.checked_add(1).unwrap();
            }
        }
        let mut good = usize::try_from(lines.len()).unwrap() == expected.len()
            && heads == usize::from(count > 0).checked_add(1).unwrap()
            && signals == expected.len();
        for (line, expected) in lines.iter().zip(expected) {
            good &= same_words(line, expected.as_bytes());
        }
        if !good {
            failures.push(name).unwrap();
        }
        words = view.into_words();
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the golden table embeds its hand-written frames")]
#[expect(clippy::too_many_lines, reason = "one table holds six launchpad review frames and their shared inputs")]
fn the_launchpads_are_their_goldens() {
    use skein_ui_screen::{Focus, Size};
    const FULL: Size = Size { columns: 80, rows: 24 };
    const NARROW: Size = Size { columns: 40, rows: 12 };
    let rows = [
        (
            "launchpad-80x24-dark",
            Scheme::Dark,
            FULL,
            false,
            include_bytes!("golden/launchpad-80x24-dark.txt").as_slice(),
        ),
        (
            "launchpad-80x24-light",
            Scheme::Light,
            FULL,
            false,
            include_bytes!("golden/launchpad-80x24-light.txt").as_slice(),
        ),
        (
            "launchpad-110x32-dark",
            Scheme::Dark,
            Size { columns: 110, rows: 32 },
            false,
            include_bytes!("golden/launchpad-110x32-dark.txt").as_slice(),
        ),
        (
            "launchpad-brief-80x24-dark",
            Scheme::Dark,
            FULL,
            false,
            include_bytes!("golden/launchpad-brief-80x24-dark.txt").as_slice(),
        ),
        (
            "launchpad-40x12-dark",
            Scheme::Dark,
            NARROW,
            false,
            include_bytes!("golden/launchpad-40x12-dark.txt").as_slice(),
        ),
        (
            "launchpad-none-80x24-dark",
            Scheme::Dark,
            FULL,
            true,
            include_bytes!("golden/launchpad-none-80x24-dark.txt").as_slice(),
        ),
        (
            "launchpad-team-80x24-dark",
            Scheme::Dark,
            FULL,
            false,
            include_bytes!("golden/launchpad-team-80x24-dark.txt").as_slice(),
        ),
        (
            "launchpad-team-80x24-light",
            Scheme::Light,
            FULL,
            false,
            include_bytes!("golden/launchpad-team-80x24-light.txt").as_slice(),
        ),
        (
            "launchpad-team-110x32-dark",
            Scheme::Dark,
            Size { columns: 110, rows: 32 },
            false,
            include_bytes!("golden/launchpad-team-110x32-dark.txt").as_slice(),
        ),
    ];
    let mut goal = goal(7, BRIEF_AT, PARTY, false);
    goal.waits_on = c::WaitsOn::Nothing;
    goal.chip.phase = c::Phase::Running;
    goal.chip.details.phase = c::ChipPhase::Active(c::RunStage::Running { attempt: 1 });
    let chat = line(CHAT, b"Away mode", 492 * MINUTE, false);
    let root = home_team(
        Some(true),
        &[chat],
        &[goal],
        &project_needs(true, false),
        None,
        Address::Home { project: PROJECT },
        LEDE.as_bytes(),
        false,
        None,
    );
    let team_root = team::root(team::Fixture { roles: Some(&[b"Prover", b"Triager"]), areas: true, you: true });
    let (none, _) = f::live(Some(f::me(&[])));
    let mut views = List::with_capacity(FRAMES);
    for (name, _, size, empty, _) in rows {
        // These review frames pin the sections even without a complete set of start answers.
        let mut tui = live_at(EARLIER);
        if name == "launchpad-brief-80x24-dark" {
            tui.step(Told::Brief);
        }
        let mut part = launchpad::read(
            if empty {
                &none
            } else if name.starts_with("launchpad-team-") {
                &team_root
            } else {
                &root
            },
            &tui,
            &f::words(),
            NOW,
        );
        if !empty && !name.starts_with("launchpad-team-") {
            part.needs = Box::new([launchpad::NeedRow {
                object: c::ObjectKey::Task(9),
                overdue: true,
                since: Some(Wall::from_nanos(562 * MINUTE)),
                mark: NeedMark::Question,
                words: b"csv-export: comma or semicolon?".as_slice().into(),
            }]);
            if size.columns == 110 {
                part.needs = Box::new([
                    launchpad::NeedRow {
                        object: c::ObjectKey::Task(9),
                        overdue: true,
                        since: Some(Wall::from_nanos(562 * MINUTE)),
                        mark: NeedMark::Question,
                        words: b"csv-export: comma or semicolon?".as_slice().into(),
                    },
                    launchpad::NeedRow {
                        object: c::ObjectKey::Task(9),
                        overdue: false,
                        since: Some(Wall::from_nanos(562 * MINUTE)),
                        mark: NeedMark::Money,
                        words: b"Porter: raise its weekly budget?".as_slice().into(),
                    },
                    launchpad::NeedRow {
                        object: c::ObjectKey::Task(9),
                        overdue: true,
                        since: Some(Wall::from_nanos(562 * MINUTE)),
                        mark: NeedMark::SignOff,
                        words: b"Monthly totals: ready for review".as_slice().into(),
                    },
                    launchpad::NeedRow {
                        object: c::ObjectKey::Task(9),
                        overdue: false,
                        since: Some(Wall::from_nanos(562 * MINUTE)),
                        mark: NeedMark::Other,
                        words: b"Proposal: review the new way".as_slice().into(),
                    },
                ]);
            }
        }
        let count = u32::try_from(part.needs.len()).unwrap();
        if !empty && !name.starts_with("launchpad-team-") {
            let facts = d::pages::home::facts(&root, PROJECT, NOW);
            let needs = d::pages::home::Needs::Count { count, cut: false, findings: Counted::default() };
            part.lines.get_mut(0).unwrap().words = launchpad::headline(&f::words(), b"Hello", &facts, needs, NOW).0;
        }
        views.push(draw(part, size.columns, count)).unwrap();
    }
    let mut checks = List::with_capacity(FRAMES);
    for ((name, scheme, size, _, want), view) in rows.iter().zip(&views) {
        checks
            .push(goldens::Golden {
                background: Some(crate::theme::palette(*scheme)[0].1),
                name,
                tree: view.tree(),
                scheme: *scheme,
                size: *size,
                focus: Focus::default(),
                want,
            })
            .unwrap();
    }
    goldens::check(checks.as_slice());
}

fn goal(task: u64, activity: u64, requester: u64, ended: bool) -> c::TaskLine {
    let mut row = line(task, b"csv-export", activity, ended);
    row.requester = c::Requester::Person(requester);
    row.tracked = Some(1);
    row.label = 8;
    row.flags.conversation = false;
    row
}
fn goals_home(chats: &[c::TaskLine], goals: &[c::TaskLine]) -> Domain {
    home_rows(None, chats, goals, false, None, Address::Home { project: PROJECT }, LEDE.as_bytes())
}

#[test]
#[expect(clippy::disallowed_methods, reason = "row diagnostics count UTF-8 columns and check the painted frame")]
fn rows_keep_their_hint_in_the_room() {
    use skein_ui_screen::{Focus, Frame, Size, render};
    for (columns, title, hint, cut) in [
        (80, "Away mode", true, false),
        (80, "A long title with many words that would cross the end of the row and hide its hint", true, true),
        (40, "Away mode", false, true),
        (48, "Away mode", false, true),
        (49, "Away mode", true, true),
        (110, "A longer title", true, false),
        (80, "éééééééééééééééééééééééééééééééééééééééééééééééééééééééééééé", true, true),
    ] {
        let root = home(None, &[line(CHAT, b"Away mode", BRIEF_AT, false)]);
        let mut tui = Tui::new(f::ADDRESS);
        tui.step(Told::Size { columns });
        let mut part = launchpad::read(&root, &tui, &f::words(), NOW);
        part.left_off.get_mut(0).unwrap().title = title.as_bytes().into();
        part.needs = Box::new([launchpad::NeedRow {
            object: c::ObjectKey::Task(9),
            overdue: false,
            since: None,
            mark: NeedMark::Question,
            words: title.as_bytes().into(),
        }]);
        let view = draw(part, columns, 1);
        let left = left_off_lines(&view).swap_remove(0).unwrap();
        assert!(skein_lib::bytes::find(&left, b"/chats ").is_none(), "{columns} {title}");
        assert_eq!(core::str::from_utf8(&left).unwrap().contains('…'), cut, "{columns} {title}");
        assert!(core::str::from_utf8(&left).unwrap().chars().count() <= usize::from(columns - 4));
        let need = view
            .tree()
            .nodes()
            .iter()
            .find(|node| node.role == Role::Item && f::text(view.tree(), node).starts_with(b"? "))
            .unwrap();
        assert_eq!(f::text(view.tree(), need).ends_with(b"/needs walks them"), hint, "need at {columns}");
        let size = Size { columns, rows: 32 };
        let mut frame = Frame::new(size);
        render(view.tree(), &crate::theme(Scheme::Dark, None), size, &mut Focus::default(), &mut frame);
        let printed = frame.print();
        let printed = core::str::from_utf8(&printed).unwrap();
        assert_eq!(printed.lines().any(|line| line.trim_end().ends_with("/needs walks them")), hint);
    }
}

#[test]
fn a_chat_closed_here_is_skipped_before_the_bound() {
    const CLOSED: u64 = 12;
    const SECOND: u64 = 8;
    const THIRD: u64 = 9;
    const FOURTH: u64 = 10;
    let shown = [SECOND, THIRD, FOURTH];
    let root = home(
        None,
        &[
            line(CLOSED, b"Away mode", 5, false),
            line(SECOND, b"Second", 3, false),
            line(THIRD, b"Third", 2, false),
            line(FOURTH, b"Fourth", 1, false),
        ],
    );
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Closed { task: CLOSED });
    tui.step(Told::Went);
    let part = launchpad::read(&root, &tui, &f::words(), NOW);
    assert_eq!(part.left_off.len(), 3);
    for (row, task) in part.left_off.iter().zip(shown) {
        assert_eq!(row.task, task);
        assert_eq!(row.kind, launchpad::LeftKind::Chat);
    }
    let view = build(&root, &tui);
    assert_eq!(displayed_chats(&view).as_slice(), shown);
    let lines = left_off_lines(&view);
    assert_eq!(lines.len(), 3);
    for (line, title) in lines.iter().zip([b"Second".as_slice(), b"Third", b"Fourth"]) {
        assert_eq!(f::text(view.tree(), f::find(view.tree(), Role::Text, title)).as_ref(), title);
        assert!(skein_lib::bytes::find(line, b"/chats ").is_none());
    }
}

fn displayed_chats(view: &crate::View) -> List<u64> {
    let mut chats = List::with_capacity(view.rows().len());
    for row in view.rows() {
        if let crate::Row::Chat { task } = row {
            chats.push(*task).expect("at most one chat per row");
        }
    }
    chats
}

fn left_off_lines(view: &crate::View) -> List<Box<[u8]>> {
    let tree = view.tree();
    let mut lines = List::with_capacity(3);
    for (index, node) in tree.nodes().iter().enumerate() {
        if node.role != Role::Paragraph || f::text(tree, node).as_ref() != b"Where you left off" {
            continue;
        }
        let list = index.checked_add(usize::try_from(node.size).unwrap()).unwrap();
        let node = &tree.nodes()[list];
        assert_eq!(node.role, Role::List);
        let end = list.checked_add(usize::try_from(node.size).unwrap()).unwrap();
        for item in &tree.nodes()[list..end] {
            if item.role == Role::Item {
                lines.push(f::text(tree, item)).unwrap();
            }
        }
        break;
    }
    lines
}
#[test]
fn where_you_left_off_shows_the_chats_name() {
    let mut row = line(CHAT, b"Disconnected status", BRIEF_AT, false);
    row.chip.name = Some(c::Text::new(b"Away mode".as_slice().into(), c::TASK_NAME_BYTES).unwrap());
    let root = home(None, &[row]);
    let view = build(&root, &Tui::new(f::ADDRESS));
    let lines = left_off_lines(&view);
    assert!(lines.get(0).expect("named chat row").starts_with("Away mode, a chat · ".as_bytes()));
}

#[test]
fn the_left_off_chats_are_ordered_and_bounded() {
    for (name, chats, expected) in [
        (
            "activity and ended",
            &[
                line(OLDER_CHAT, b"Older", 1, false),
                line(ENDED_CHAT, b"Ended", 5, true),
                line(8, b"Second", 3, false),
                line(CHAT, b"Newest", 4, false),
            ][..],
            &[("Newest", "today 00:00"), ("Second", "today 00:00"), ("Older", "today 00:00")][..],
        ),
        (
            "tie and bound",
            &[
                line(12, b"Fourth", 0, false),
                line(11, b"Third", 1, false),
                line(9, b"Higher", 2, false),
                line(8, b"Lower", 2, false),
            ][..],
            &[("Lower", "today 00:00"), ("Higher", "today 00:00"), ("Third", "today 00:00")][..],
        ),
        ("clock", &[line(CHAT, b"Morning", BRIEF_AT, false)][..], &[("Morning", "today 07:42")][..]),
    ] {
        let root = home(None, chats);
        let part = launchpad::read(&root, &Tui::new(f::ADDRESS), &f::words(), NOW);
        assert_eq!(usize::try_from(part.left_off.len()).unwrap(), expected.len(), "{name} read bound");
        for (row, (_, at)) in part.left_off.iter().zip(expected) {
            assert_eq!(row.kind, launchpad::LeftKind::Chat, "{name}");
            assert_eq!(row.at.as_ref(), at.as_bytes(), "{name}");
        }
        let view = build(&root, &Tui::new(f::ADDRESS));
        let lines = left_off_lines(&view);
        assert_eq!(usize::try_from(lines.len()).unwrap(), expected.len(), "{name}");
        for (line, (title, _)) in lines.iter().zip(expected) {
            assert!(
                f::text(view.tree(), f::find(view.tree(), Role::Text, title.as_bytes())).as_ref() == title.as_bytes(),
                "{name}"
            );
            assert!(line.starts_with(title.as_bytes()), "{name}");
        }
        assert_eq!(f::count(view.tree(), Role::List), 2, "{name}");
        for node in view.tree().nodes() {
            if node.role == Role::List {
                assert_eq!(node.styles.as_slice(), &[look::LEFT_OFF], "{name}");
            }
        }
    }
    for (name, activity, expected) in [
        (
            "goal newest",
            5,
            &[(7, launchpad::LeftKind::Goal), (9, launchpad::LeftKind::Chat), (8, launchpad::LeftKind::Chat)][..],
        ),
        (
            "goal between chats",
            3,
            &[(9, launchpad::LeftKind::Chat), (7, launchpad::LeftKind::Goal), (8, launchpad::LeftKind::Chat)][..],
        ),
        (
            "goal oldest",
            1,
            &[(9, launchpad::LeftKind::Chat), (8, launchpad::LeftKind::Chat), (7, launchpad::LeftKind::Goal)][..],
        ),
        (
            "goal fourth",
            0,
            &[(9, launchpad::LeftKind::Chat), (8, launchpad::LeftKind::Chat), (11, launchpad::LeftKind::Chat)][..],
        ),
        (
            "goal tie",
            4,
            &[(7, launchpad::LeftKind::Goal), (9, launchpad::LeftKind::Chat), (8, launchpad::LeftKind::Chat)][..],
        ),
    ] {
        let chats = [line(9, b"Newest", 4, false), line(8, b"Second", 2, false), line(11, b"Third", 1, false)];
        let root = goals_home(
            &chats,
            &[
                goal(7, activity, PARTY, false),
                goal(6, 9, PARTY + 1, false),
                goal(5, 10, PARTY, true),
                goal(20, 0, PARTY, false),
            ],
        );
        assert!(root.pages().goals().is_some(), "fixture reads goals");
        let part = launchpad::read(&root, &Tui::new(f::ADDRESS), &f::words(), NOW);
        assert_eq!(usize::try_from(part.left_off.len()).unwrap(), expected.len(), "{name}");
        for (row, (task, kind)) in part.left_off.iter().zip(expected) {
            assert_eq!((row.task, row.kind), (*task, *kind), "{name}");
        }
    }
}
const LIST_GOAL: u64 = 7;

fn list_home() -> Domain {
    list_home_with_chats(&[line(CHAT, b"Newest", 4, false), line(OLDER_CHAT, b"Older", 3, false)])
}

fn list_home_with_chats(chats: &[c::TaskLine]) -> Domain {
    home_team(
        Some(false),
        chats,
        &[goal(LIST_GOAL, 2, PARTY, false)],
        &team::entries(),
        None,
        Address::Home { project: PROJECT },
        LEDE.as_bytes(),
        false,
        Some(team::Fixture { roles: Some(&[b"Prover"]), areas: true, you: true }),
    )
}

fn pick(tui: &mut Tui, row: Option<crate::Row>, in_list: bool) {
    tui.step(Told::Picked { row, in_list });
}

#[expect(clippy::manual_map, reason = "step test cases convert optional chat numbers without closures")]
fn chat_row(selected: Option<u64>) -> Option<crate::Row> {
    match selected {
        Some(task) => Some(crate::Row::Chat { task }),
        None => None,
    }
}

fn close_rows(session_delegates: u32) -> Domain {
    let mut chat = line(CHAT, b"Newest", 4, false);
    chat.chip.details.details.live_delegates = 0;
    chat.ended_at = None;
    let mut session = chat.clone();
    session.chip.task = OLDER_CHAT;
    session.chip.executor = c::ChipExecutor::Agent { charter: 12, scope: None };
    session.chip.details.details.live_delegates = session_delegates;
    list_home_with_chats(&[chat, session])
}

fn slash_words(root: &mut Domain) {
    f::event(root, Event::Act { action: d::Action::Pages(d::pages::Act::ChatWords { words: b"/".as_slice().into() }) });
}

#[test]
#[expect(clippy::manual_map, reason = "the picked row is paired with its focus without a closure")]
fn close_is_offered_only_for_a_picked_chat_without_work() {
    use crate::{Own, Row};
    const ROLE: u64 = 40; // Prover's row from the team fixture.
    let mut tui = Tui::new(f::ADDRESS);
    for (delegates, session_close) in [(0, true), (1, false)] {
        let mut root = close_rows(delegates);
        for in_list in [true, false] {
            for (row, close) in [
                (Some(Row::Chat { task: CHAT }), true),
                (Some(Row::Chat { task: OLDER_CHAT }), session_close),
                (Some(Row::Goal { task: LIST_GOAL }), false),
                (Some(Row::Need { object: c::ObjectKey::Question { task: CHAT, message: 1 } }), false),
                (Some(Row::Role { project: PROJECT, task: ROLE }), false),
                (Some(Row::Start { command: Own::Ask }), false),
                (None, false),
            ] {
                pick(&mut tui, row, in_list);
                let picked = build(&root, &tui).picked();
                assert_eq!(
                    picked,
                    match row {
                        Some(row) => Some((row, in_list)),
                        None => None,
                    }
                );
                assert_eq!(crate::offered_own(&root, &tui).contains(&Own::Close), close, "{row:?}");
            }
            slash_words(&mut root);
        }
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test looks for a command among the rendered help lines")]
fn rename_and_its_help_are_offered_only_on_picked_chat_rows() {
    use crate::{Own, Row};
    let mut root = close_rows(1); // The design session has work; it can still be renamed.
    let mut tui = Tui::new(f::ADDRESS);
    f::event(
        &mut root,
        Event::Act {
            action: d::Action::Pages(d::pages::Act::Terminal(d::pages::terminal::Act::Run {
                command: d::pages::terminal::Command::Help,
            })),
        },
    );
    for in_list in [true, false] {
        if !in_list {
            slash_words(&mut root);
        }
        for (row, offered) in [
            (Some(Row::Chat { task: CHAT }), true),
            (Some(Row::Chat { task: OLDER_CHAT }), true),
            (Some(Row::Goal { task: LIST_GOAL }), false),
            (Some(Row::Need { object: c::ObjectKey::Question { task: CHAT, message: 1 } }), false),
            (Some(Row::Role { project: PROJECT, task: 40 }), false),
            (Some(Row::Start { command: Own::Ask }), false),
            (None, false),
        ] {
            pick(&mut tui, row, in_list);
            let commands = crate::offered_own(&root, &tui);
            let notes = foot::read_notes(&root, &tui, &f::words());
            assert_eq!(commands.contains(&Own::Rename), offered, "{row:?}");
            assert_eq!(notes.lines.iter().any(|line| line.starts_with(b"/rename")), offered, "{row:?}");
        }
    }
}

#[test]
fn close_follows_open_before_web_and_tell() {
    use crate::{Own, Row};
    let mut root = close_rows(0);
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Front { set_up: false, box_log: Box::default(), site: b"fabrig.ai".as_slice().into() });
    tui.step(Told::Stage { stage: crate::BoxStage::Running, at: NOW });
    pick(&mut tui, Some(Row::Chat { task: CHAT }), false);
    slash_words(&mut root);
    let view = build(&root, &tui);
    let expected = [b"/open".as_slice(), b"/rename", b"/close", b"/web", b"/tell"];
    let mut own = List::with_capacity(u32::try_from(expected.len()).unwrap());
    for node in view.tree().nodes() {
        if node.role == Role::MenuItem
            && let Some(name) = node.name.as_deref()
            && (!own.is_empty() || name == b"/open")
        {
            own.push(name).unwrap();
            if usize::try_from(own.len()).unwrap() == expected.len() {
                break;
            }
        }
    }
    assert_eq!(own.as_slice(), expected);
    let rename = f::find(view.tree(), Role::MenuItem, b"/rename");
    assert_eq!(rename.description.as_deref(), Some(b"Rename this chat".as_slice()));
    assert_eq!(crate::event(&view, rename.id, skein_ui::Act::Press), Some(crate::Event::Own { command: Own::Rename }));
    let close = f::find(view.tree(), Role::MenuItem, b"/close");
    assert_eq!(close.description.as_deref(), Some(b"Close this chat; it stays in Chats".as_slice()));
    assert_eq!(crate::event(&view, close.id, skein_ui::Act::Press), Some(crate::Event::Own { command: Own::Close }));
}

#[test]
fn the_quiet_line_names_the_picked_rows_keys() {
    use crate::Row;
    const COLUMNS: u16 = 120; // Room for both halves of the quiet line.
    let root = close_rows(1);
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns: COLUMNS });
    for (row, right) in [
        (Row::Chat { task: CHAT }, "Enter opens · /rename · /close · Esc back to the box"),
        (Row::Chat { task: OLDER_CHAT }, "Enter opens · /rename · Esc back to the box"),
        (Row::Goal { task: LIST_GOAL }, "Enter opens · Tab sections · Esc back to the box"),
    ] {
        pick(&mut tui, Some(row), true);
        let view = build(&root, &tui);
        let tree = view.tree();
        assert_eq!(f::text(tree, f::bottom_halves(tree).1).as_ref(), right.as_bytes(), "{row:?}");
    }
}

#[test]
fn a_last_row_has_a_predecessor_unless_it_stands_alone() {
    use crate::Row;
    const COLUMNS: u16 = 120;
    // Start always stands when Home has a project, so exercise the list's end with a body of chat rows alone.
    const CHAT_ROWS: u32 = 2;
    let root = close_rows(0);
    let tui = Tui::new(f::ADDRESS);
    for (include_other, next) in [(true, Some(Row::Chat { task: CHAT })), (false, None)] {
        let mut body = launchpad::read(&root, &tui, &f::words(), NOW);
        body.project = None;
        body.needs = Box::default();
        body.team.clear();
        body.left_off.truncate(CHAT_ROWS); // Keep the two chat rows before the goal.
        if !include_other {
            body.left_off.swap_remove(0).expect("first chat");
        }
        let view = draw(body, COLUMNS, 0);
        assert_eq!(view.adjacent_row(Row::Chat { task: OLDER_CHAT }), Some(next));
    }
}

#[test]
fn the_launchpad_list_goes_round_through_the_box() {
    use crate::{Arrow, Event as E, Own, Row};
    let mut root = list_home();
    let mut tui = Tui::new(f::ADDRESS);
    f::event(
        &mut root,
        Event::Act { action: d::Action::Pages(d::pages::Act::ChatWords { words: b"half".as_slice().into() }) },
    );
    let first = Row::Chat { task: CHAT };
    let last = Row::Start { command: Own::Ask };
    let mut view = build(&root, &tui);
    for (from, arrow, to) in [
        (None, Arrow::Down, Some(first)),
        (Some(first), Arrow::Up, None),
        (None, Arrow::Up, Some(first)),
        (Some(last), Arrow::Down, None),
    ] {
        pick(&mut tui, from, from.is_some());
        crate::build(&mut view, &tui, &root, NOW, &mut Queue::uncapped());
        assert_eq!(crate::arrow(&view, arrow), Some(E::Picked { row: to }), "{from:?}, {arrow:?}");
    }
    let empty = surface_root(SurfacePage::NoProject);
    let view = build(&empty, &Tui::new(f::ADDRESS));
    assert_eq!(crate::arrow(&view, Arrow::Down), None);
}

#[test]
fn the_launchpad_keys_move_by_row_and_section() {
    use crate::{Arrow, Event as E, Own, Row};
    let mut root = list_home();
    let mut tui = Tui::new(f::ADDRESS);
    let first = Row::Chat { task: CHAT };
    let second = Row::Chat { task: OLDER_CHAT };
    let need = Row::Need { object: c::ObjectKey::Question { task: CHAT, message: 1 } };
    let held = Row::Need { object: c::ObjectKey::Question { task: ENDED_CHAT, message: 1 } };
    let role = Row::Role { project: PROJECT, task: 40 };
    let talk = Row::Start { command: Own::Talk };
    let ask = Row::Start { command: Own::Ask };
    let mut view = build(&root, &tui);
    assert_eq!(crate::arrow(&view, Arrow::Up), Some(E::Picked { row: Some(first) }));
    f::event(
        &mut root,
        Event::Act { action: d::Action::Pages(d::pages::Act::ChatWords { words: b"half".as_slice().into() }) },
    );
    crate::build(&mut view, &tui, &root, NOW, &mut Queue::uncapped());
    for (arrow, row) in [
        (Arrow::Up, Some(first)),
        (Arrow::Down, Some(second)),
        (Arrow::Down, Some(Row::Goal { task: 7 })),
        (Arrow::Down, Some(need)),
        (Arrow::Down, Some(held)),
        (Arrow::Down, Some(role)),
        (Arrow::Down, Some(talk)),
        (Arrow::Down, Some(ask)),
        (Arrow::Down, None),
    ] {
        assert_eq!(crate::arrow(&view, arrow), Some(E::Picked { row }));
        pick(&mut tui, row, row.is_some());
        assert_eq!(crate::arrow(&view, arrow), Some(E::Picked { row }), "keys wait for a new tree");
        crate::build(&mut view, &tui, &root, NOW, &mut Queue::uncapped());
        assert_eq!(view.list_focused(), row.is_some());
        let field = view.tree().find(view.box_node().unwrap()).unwrap();
        assert_eq!(field.value.as_ref().unwrap().text.as_ref(), b"half");
    }
    for (from, arrow, to) in [
        (first, Arrow::Tab, need),
        (ask, Arrow::Tab, ask),
        (role, Arrow::BackTab, need),
        (second, Arrow::BackTab, first),
    ] {
        pick(&mut tui, Some(from), true);
        crate::build(&mut view, &tui, &root, NOW, &mut Queue::uncapped());
        assert_eq!(crate::arrow(&view, arrow), Some(E::Picked { row: Some(to) }));
    }
    let empty = surface_root(SurfacePage::NoProject);
    assert_eq!(crate::arrow(&build(&empty, &Tui::new(f::ADDRESS)), Arrow::Up), None);
}

#[test]
fn the_launchpad_opens_each_row_as_its_own_object() {
    use crate::{Arrow, Event as E, Own, Row};
    use d::pages::Act;
    let root = list_home();
    let mut tui = Tui::new(f::ADDRESS);
    let mut view = build(&root, &tui);
    for (row, event) in [
        (Row::Chat { task: CHAT }, E::Act { act: Act::Go { address: Address::Chat { task: CHAT } } }),
        (Row::Chat { task: OLDER_CHAT }, E::Act { act: Act::Go { address: Address::Chat { task: OLDER_CHAT } } }),
        (Row::Goal { task: 7 }, E::Open { address: b"http://127.0.0.1:8367/tasks/7".as_slice().into() }),
        (
            Row::Need { object: c::ObjectKey::Question { task: CHAT, message: 1 } },
            E::WalkFrom { object: c::ObjectKey::Question { task: CHAT, message: 1 } },
        ),
        (
            Row::Need { object: c::ObjectKey::Question { task: ENDED_CHAT, message: 1 } },
            E::WalkFrom { object: c::ObjectKey::Question { task: ENDED_CHAT, message: 1 } },
        ),
        (
            Row::Role { project: PROJECT, task: 40 },
            E::Act { act: Act::Go { address: Address::Talk { project: PROJECT, task: 40 } } },
        ),
        (Row::Start { command: Own::Talk }, E::Own { command: Own::Talk }),
        (Row::Start { command: Own::Ask }, E::Own { command: Own::Ask }),
    ] {
        pick(&mut tui, Some(row), true);
        crate::build(&mut view, &tui, &root, NOW, &mut Queue::uncapped());
        assert_eq!(crate::arrow(&view, Arrow::Open), Some(event), "{row:?}");
        assert_eq!(crate::escape(&view), Some(E::Picked { row: None }));
    }
}

#[test]
fn the_picked_left_off_row_has_its_mark_and_paint() {
    use skein_ui_screen::{Focus, Frame, Rgb, Size, render};
    let accent = Rgb { red: 0xb1, green: 0xb9, blue: 0xf9 };
    let root = home(None, &[line(CHAT, b"Newest", 4, false)]);
    for (selected, background) in
        [(Some(CHAT), Some(Rgb { red: 20, green: 30, blue: 40 })), (Some(CHAT), None), (None, None), (Some(99), None)]
    {
        let mut tui = Tui::new(f::ADDRESS);
        pick(&mut tui, chat_row(selected), true);
        let view = build(&root, &tui);
        let mut picked = 0_usize;
        for node in view.tree().nodes() {
            if node.styles.as_slice().contains(&look::PICKED) {
                assert_eq!(node.role, Role::Item);
                picked = picked.checked_add(1).unwrap();
            }
        }
        assert_eq!(picked, usize::from(selected == Some(CHAT)));
        let size = Size { columns: 80, rows: 24 };
        let mut frame = Frame::new(size);
        render(view.tree(), &crate::theme(Scheme::Dark, background), size, &mut Focus::default(), &mut frame);
        let mut picked_row = None;
        for row in 0..size.rows {
            let cells = frame.row(row).unwrap();
            if cells[3].glyph == 'N' {
                picked_row = Some(cells);
                break;
            }
        }
        let row = picked_row.unwrap();
        let band = match (selected, background) {
            (Some(CHAT), Some(background)) => Some(crate::theme::band(background)),
            (Some(_) | None, Some(_) | None) => None,
        };
        assert_eq!(row[1].glyph, if selected == Some(CHAT) { '❯' } else { ' ' });
        assert_eq!(row[3].paint.fore, if selected == Some(CHAT) { Some(accent) } else { None });
        for cell in &row[1..79] {
            assert_eq!(cell.paint.back, band);
        }
        assert_eq!(row[0].paint.back, None);
        assert_eq!(row[79].paint.back, None);
        assert_eq!(
            row[10].paint.fore,
            Some(if selected == Some(CHAT) { accent } else { Rgb { red: 0x9a, green: 0x93, blue: 0x88 } })
        );
    }
}

#[test]
fn a_picked_need_keeps_its_mark_and_dims_the_box() {
    use skein_ui_screen::{Focus, Frame, Rgb, Size, render};
    let mut root = list_home();
    f::event(
        &mut root,
        Event::Act { action: d::Action::Pages(d::pages::Act::ChatWords { words: b"half".as_slice().into() }) },
    );
    let mut tui = Tui::new(f::ADDRESS);
    let size = Size { columns: 110, rows: 32 };
    tui.step(Told::Size { columns: size.columns });
    pick(&mut tui, Some(crate::Row::Need { object: c::ObjectKey::Question { task: CHAT, message: 1 } }), true);
    let theme = crate::theme(Scheme::Dark, Some(Rgb { red: 20, green: 30, blue: 40 }));
    let mut frame = Frame::new(size);
    for notice in [None, Some(crate::Notice::SigningIn)] {
        let noticed = notice.is_some();
        tui.step(Told::Notice { notice });
        let view = build(&root, &tui);
        let field = view.tree().find(view.box_node().unwrap()).unwrap();
        assert!(field.styles.as_slice().contains(&look::HINT));
        assert_eq!(field.focus, None);
        render(view.tree(), &theme, size, &mut Focus::default(), &mut frame);
        assert_eq!(frame.cursor(), None);
        let printed = frame.print();
        assert!(skein_lib::bytes::find(&printed, "❯ ?".as_bytes()).is_some());
        assert!(skein_lib::bytes::find(&printed, b"half").is_some());
        let hint = "Enter opens · Tab sections · Esc back to the box".as_bytes();
        assert_eq!(skein_lib::bytes::find(&printed, hint).is_some(), !noticed);
        assert_eq!(skein_lib::bytes::find(&printed, b"Still signing in").is_some(), noticed);
    }
}

#[test]
fn the_launchpad_surface_follows_the_displayed_facts() {
    use crate::Own;
    let mut ordinary = Tui::new(f::ADDRESS);
    let root = home(None, &[line(OLDER_CHAT, b"Older", 1, false), line(CHAT, b"Newest", 2, false)]);
    for (name, page, selected, expected) in [
        (
            "chat selected",
            SurfacePage::Home { brief: false, needs: false },
            Some(CHAT),
            Some(b"http://127.0.0.1:8367/chats/9".as_slice()),
        ),
        (
            "home",
            SurfacePage::Home { brief: false, needs: false },
            None,
            Some(b"http://127.0.0.1:8367/projects/1".as_slice()),
        ),
        (
            "stale selection",
            SurfacePage::Home { brief: false, needs: false },
            Some(ENDED_CHAT),
            Some(b"http://127.0.0.1:8367/projects/1".as_slice()),
        ),
        ("chat page", SurfacePage::Chat, None, Some(b"http://127.0.0.1:8367/chats/9".as_slice())),
        ("signed out", SurfacePage::SignedOut, None, None),
    ] {
        let root = surface_root(page);
        pick(&mut ordinary, chat_row(selected), false);
        assert_eq!(crate::focus(&build(&root, &ordinary)), expected, "{name}");
    }
    let tui = Tui::new(f::ADDRESS);
    let mut view = build(&root, &tui);
    assert_eq!(displayed_chats(&view).as_slice(), [CHAT, OLDER_CHAT]);
    for (name, page, expected) in [
        (
            "brief and need",
            SurfacePage::Home { brief: true, needs: true },
            &[Own::Ask, Own::Project, Own::Brief, Own::Needs, Own::Open, Own::Tell, Own::Theme][..],
        ),
        (
            "neither",
            SurfacePage::Home { brief: false, needs: false },
            &[Own::Ask, Own::Project, Own::Open, Own::Tell, Own::Theme][..],
        ),
        ("chat", SurfacePage::Chat, &[Own::Open, Own::Tell, Own::Theme][..]),
        ("no project", SurfacePage::NoProject, &[Own::Theme][..]),
        ("signed out", SurfacePage::SignedOut, &[Own::Theme][..]),
    ] {
        let root = surface_root(page);
        assert_eq!(crate::offered_own(&root, &tui).as_ref(), expected, "{name}");
    }
    // Facts used by the keys and focus are replaced when a view is reused.
    crate::build(&mut view, &tui, &f::signed_out(), NOW, &mut Queue::uncapped());
    assert_eq!(crate::focus(&view), None);
    assert!(displayed_chats(&view).is_empty());
}

#[derive(Clone, Copy)]
enum SurfacePage {
    Home { brief: bool, needs: bool },
    Chat,
    NoProject,
    SignedOut,
}
fn surface_root(page: SurfacePage) -> Domain {
    match page {
        SurfacePage::Home { brief, needs } => home_cards(Some(brief), &[line(CHAT, b"Chat", BRIEF_AT, false)], needs),
        SurfacePage::Chat => question_root(),
        SurfacePage::NoProject => f::live(Some(f::me(&[]))).0,
        SurfacePage::SignedOut => f::signed_out(),
    }
}

#[test]
fn needs_age_is_a_hint_cut_from_the_end_and_keeps_the_soonest_tick() {
    let root = home_cards(Some(true), &[line(CHAT, b"Away mode", 492 * MINUTE, false)], true);
    let part = launchpad::read(&root, &Tui::new(f::ADDRESS), &f::words(), NOW);
    assert_eq!(part.needs[0].since, Some(Wall::EPOCH));
    assert_eq!(part.tick, Some(Wall::from_nanos(583 * MINUTE)));
    assert_eq!(part.left_off.get(0).unwrap().at.as_ref(), b"today 08:12");
    for (columns, since, expected) in [
        (110, Some(Wall::from_nanos(562 * MINUTE)), "csv-export: comma or semicolon? · asked 20 min ago"),
        (110, None, "csv-export: comma or semicolon?"),
        (74, Some(Wall::from_nanos(562 * MINUTE)), "csv-export: comma or semicolon? · asked 20 min…"),
    ] {
        let mut part = launchpad::read(&root, &Tui::new(f::ADDRESS), &f::words(), NOW);
        part.needs = Box::new([launchpad::NeedRow {
            object: c::ObjectKey::Task(9),
            mark: NeedMark::Question,
            words: b"csv-export: comma or semicolon?".as_slice().into(),
            overdue: false,
            since,
        }]);
        let view = draw(part, columns, 1);
        let mut line = None;
        let mut age_hint = false;
        for node in view.tree().nodes() {
            if node.role == Role::Item && line.is_none() {
                let text = f::text(view.tree(), node);
                if text.starts_with(b"? ") {
                    line = Some(text);
                }
            }
            if node.styles.as_slice() == [look::HINT]
                && f::text(view.tree(), node).as_ref() == b" \xc2\xb7 asked 20 min ago"
            {
                age_hint = true;
            }
        }
        let line = line.unwrap();
        assert!(skein_lib::bytes::find(&line, expected.as_bytes()).is_some(), "{line:?}");
        assert_eq!(age_hint, since.is_some() && columns == 110);
    }

    let overdue = bounded_needs_home();
    let after_due = Wall::from_nanos(NEED_DUE.as_nanos().checked_add(1).unwrap());
    let part = launchpad::read(&overdue, &Tui::new(f::ADDRESS), &f::words(), after_due);
    let view = draw(part, 50, 2);
    let lines = body(view.tree());
    assert_eq!(need_row_words(&lines, b"? "), "? csv-export: comma or semicolon? ·… · overdue".as_bytes());
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the frame print is validated UTF-8 for its row assertions")]
fn the_headers_frame_has_one_blank_row_before_a_section_or_note() {
    use skein_ui_screen::{Focus, Frame, Size, render};
    let root = home(None, &[]);
    for section in [true, false] {
        let mut part = launchpad::read(&root, &Tui::new(f::ADDRESS), &f::words(), NOW);
        if !section {
            part.project = None;
            part.notes.lines = Box::new([b"A note".as_slice().into()]);
        }
        let view = draw(part, 80, 0);
        let size = Size { columns: 80, rows: 24 };
        let mut frame = Frame::new(size);
        render(view.tree(), &crate::theme(Scheme::Dark, None), size, &mut Focus::default(), &mut frame);
        let printed = frame.print();
        let printed = core::str::from_utf8(&printed).unwrap();
        let mut lines = printed.lines();
        assert_eq!(lines.next().unwrap().trim_end(), "");
        assert_eq!(lines.next().unwrap().trim_end(), "  ▄█▀▀   temper");
        assert_eq!(lines.next().unwrap().trim_end(), " ▄█▄█▄█  127.0.0.1:8367");
        assert_eq!(lines.next().unwrap().trim(), "");
        assert_eq!(lines.next().unwrap().trim(), if section { "Start" } else { "A note" });
    }
}

fn briefs_home(brief: Option<bool>, chats: &[c::TaskLine]) -> Domain {
    home_projects(brief, chats, &[], false, None, Address::Home { project: PROJECT }, LEDE.as_bytes(), false)
}

const BRIEF_HEADLINE: &str = "Three pieces of work landed since you last looked. Nothing needs you.";

#[test]
fn the_headline_and_closed_brief_are_the_projects() {
    for (brief, expected) in [
        (Some(true), &[BRIEF_HEADLINE, SENTENCE, CLOSED_BYLINE][..]),
        (Some(false), &["The last piece of work landed 2 hours ago. Nothing needs you."][..]),
        (None, &[][..]),
    ] {
        let root = briefs_home(brief, &[]);
        let part = launchpad::read(&root, &Tui::new(f::ADDRESS), &f::words(), NOW);
        assert_eq!(usize::try_from(part.lines.len()).unwrap(), expected.len());
        for (line, expected) in part.lines.iter().zip(expected) {
            assert_eq!(line.words.as_ref(), expected.as_bytes());
            assert!(skein_lib::bytes::find(&line.words, b"Coupons are two of three in.").is_none());
            assert!(skein_lib::bytes::find(&line.words, LEDE.as_bytes()).is_none());
        }
    }
}

#[test]
fn the_header_opens_the_project_brief_with_headline_paint() {
    // The headline and three opened brief lines, the last of which is the byline.
    const HEADER_LINES: u32 = 4;
    let root = briefs_home(Some(true), &[]);
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Brief);
    let part = launchpad::read(&root, &tui, &f::words(), NOW);
    let expected = [BRIEF_HEADLINE].into_iter().chain(OPENED_BRIEF);
    assert_eq!(part.lines.len(), HEADER_LINES);
    for (index, (line, expected)) in part.lines.iter().zip(expected).enumerate() {
        let style = if index == OPENED_BRIEF.len() { Some(look::BYLINE) } else { None };
        assert_eq!((line.words.as_ref(), line.role, line.style), (expected.as_bytes(), Role::Paragraph, style));
    }
    assert_eq!(part.tick, Some(Wall::from_nanos(583 * MINUTE)));
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the frame comparison ignores padding around whole rows")]
fn the_brief_expands_in_place_above_the_sections() {
    use skein_ui_screen::{Focus, Frame, Size, render};
    const SIZE: Size = Size { columns: 80, rows: 24 };
    // A closed brief is one paragraph and one byline; both fit on one row.
    const CLOSED_ROWS: usize = 2;
    let root = briefs_home(Some(true), &[line(CHAT, b"Away mode", BRIEF_AT, false)]);
    let mut opened = Tui::new(f::ADDRESS);
    opened.step(Told::Brief);
    let [closed, opened] = [Tui::new(f::ADDRESS), opened].map(|tui| {
        let part = launchpad::read(&root, &tui, &f::words(), NOW);
        let view = draw(part, SIZE.columns, 0);
        let mut frame = Frame::new(SIZE);
        render(view.tree(), &crate::theme(Scheme::Dark, None), SIZE, &mut Focus::default(), &mut frame);
        frame.print()
    });
    let [closed, opened] = [&closed, &opened].map(|frame| {
        let text = core::str::from_utf8(frame).unwrap();
        let mut rows = List::with_capacity(u32::from(SIZE.rows));
        for row in text.lines().take(usize::from(SIZE.rows)) {
            rows.push(row.trim()).unwrap();
        }
        rows
    });
    let closed = closed.as_slice();
    let opened = opened.as_slice();
    let at = closed.iter().position(|row| *row == SENTENCE).unwrap();
    assert_eq!(&closed[at..][..CLOSED_ROWS], &[SENTENCE, CLOSED_BYLINE]);
    assert_eq!(&opened[at..][..OPENED_BRIEF.len()], &OPENED_BRIEF);
    let where_off = closed.iter().position(|row| *row == "Where you left off").unwrap();
    let opened_where_off = where_off + OPENED_BRIEF.len() - CLOSED_ROWS;
    assert_eq!(opened[opened_where_off], "Where you left off");
    assert!(opened[opened_where_off..].contains(&"Start"));
    assert!(
        closed[where_off..]
            .iter()
            .filter(|row| !row.is_empty())
            .eq(opened[opened_where_off..].iter().filter(|row| !row.is_empty()))
    );
}

#[test]
fn sending_or_changing_screen_closes_the_brief_header() {
    let root = briefs_home(Some(true), &[]);
    for end in [Told::Cleared, Told::Went] {
        let mut tui = Tui::new(f::ADDRESS);
        tui.step(Told::Brief);
        tui.step(end);
        let part = launchpad::read(&root, &tui, &f::words(), NOW);
        let expected = [BRIEF_HEADLINE, SENTENCE, CLOSED_BYLINE];
        assert_eq!(usize::try_from(part.lines.len()).unwrap(), expected.len());
        for (line, words) in part.lines.iter().zip(expected) {
            assert_eq!(line.words.as_ref(), words.as_bytes());
        }
    }
}

#[test]
fn left_off_shows_only_the_root_projects_conversations() {
    let mut shop_chat = line(OLDER_CHAT, b"Shop chat", 493 * MINUTE, false);
    shop_chat.project = OTHER_PROJECT;
    let mut shop_goal = goal(7, 480 * MINUTE, PARTY, false);
    shop_goal.project = OTHER_PROJECT;
    let root = home_rows(
        None,
        &[line(CHAT, b"Away mode", 492 * MINUTE, false), shop_chat],
        &[goal(8, BRIEF_AT, PARTY, false), shop_goal],
        false,
        None,
        Address::Home { project: PROJECT },
        LEDE.as_bytes(),
    );
    let mut tui = Tui::new(f::ADDRESS);
    let view = build(&root, &tui);
    let lines = left_off_lines(&view);
    let [chat, goal] = lines.as_slice() else { panic!("the two Hello rows: {lines:?}") };
    assert_eq!(chat.as_ref(), "Away mode, a chat · today 08:12 · waiting on you".as_bytes());
    assert!(goal.starts_with(b"csv-export, a goal"), "{goal:?}");
    assert_eq!(
        crate::arrow(&view, crate::Arrow::Up),
        Some(crate::Event::Picked { row: Some(crate::Row::Chat { task: CHAT }) })
    );
    pick(&mut tui, Some(crate::Row::Chat { task: CHAT }), true);
    let view = build(&root, &tui);
    assert_eq!(
        crate::arrow(&view, crate::Arrow::Open),
        Some(crate::Event::Act { act: d::pages::Act::Go { address: Address::Chat { task: CHAT } } })
    );
}

const SHOP_QUESTION: u64 = 20;
const SHOP_HOLD: u64 = 21;
const DOCS_QUESTION: u64 = 22;
const HELLO_NEED: &str = "? csv-export: comma or semicolon? · asked 20 min ago";
const ALSO_NEEDS: &str = "  Also 2 in shop · /project shop";

fn project_needs(local: bool, third: bool) -> List<c::InboxEntry> {
    use temper_client_view_kit::home::need_row;
    let mut needs = List::with_capacity(4);
    if local {
        let mut question = question_card(CHAT, 1);
        question.since = Wall::from_nanos(NOW.as_nanos().checked_sub(20 * MINUTE).unwrap());
        needs
            .push(need_row(
                c::ObjectKey::Question { task: CHAT, message: 1 },
                c::ReadValue::Question(Box::new(question)),
            ))
            .unwrap();
    }
    let mut shop_question = need_row(
        c::ObjectKey::Question { task: SHOP_QUESTION, message: 1 },
        c::ReadValue::Question(Box::new(question_card(SHOP_QUESTION, 1))),
    );
    shop_question.project = Some(OTHER_PROJECT);
    needs.push(shop_question).unwrap();
    let mut shop_hold =
        need_row(c::ObjectKey::Escalation(SHOP_HOLD), c::ReadValue::Escalation(Box::new(held_card(SHOP_HOLD))));
    shop_hold.project = Some(OTHER_PROJECT);
    needs.push(shop_hold).unwrap();
    if third {
        let mut docs = need_row(
            c::ObjectKey::Question { task: DOCS_QUESTION, message: 1 },
            c::ReadValue::Question(Box::new(question_card(DOCS_QUESTION, 1))),
        );
        docs.project = Some(THIRD_PROJECT);
        needs.push(docs).unwrap();
    }
    needs
}

fn needs_home(local: bool, third: bool) -> (Domain, skein_lib::Token) {
    let (root, rail) = read_home(
        Some(true),
        &[],
        &[],
        &project_needs(local, third),
        None,
        Address::Home { project: PROJECT },
        LEDE.as_bytes(),
        third,
        None,
        None,
    );
    (root, rail.expect("party-wide watch"))
}

enum DemoStatus {
    Unread,
    Delivered(Option<u64>),
}

fn project_list_home(needs: bool, activity: DemoStatus) -> Domain {
    use d::pages::Act;
    let needs = if needs { project_needs(false, false) } else { List::with_capacity(0) };
    let (mut root, _) = read_home(
        Some(true),
        &[],
        &[],
        &needs,
        None,
        Address::Home { project: PROJECT },
        LEDE.as_bytes(),
        false,
        None,
        None,
    );
    let mut me = me(false);
    me.projects.get_mut(1).unwrap().name =
        c::DocumentText::complete(c::Text::new(b"Demo".as_slice().into(), 32).unwrap());
    f::deliver(&mut root, skein_lib::Token::new(0), me);
    f::event(&mut root, Event::Act { action: d::Action::Pages(Act::ChatWords { words: Box::from(*b"/project ") }) });
    let out = f::event(&mut root, Event::Projects { open: true });
    if let DemoStatus::Delivered(at) = activity {
        let subject = d::forge::status::watch(OTHER_PROJECT, &f::limits().forge).unwrap();
        let watch = project_list_watch(&out, &subject).expect("Demo status watch");
        let document = w::ProjectStatus { project: OTHER_PROJECT, last_landed: None, last_main: at, ..status(false) };
        let up = Up::FamilyDelivered { watch, record: family(wire::project_status(&document)), digest: [0; 32] };
        f::client(&mut root, jig_client::Event::Up { up });
    }
    root
}

fn project_list_watch(out: &Queue<Request>, subject: &Watchable) -> Option<skein_lib::Token> {
    for request in out {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject: opened, .. } },
        } = request
            && opened == subject
        {
            return Some(*watch);
        }
    }
    None
}

#[expect(clippy::manual_find, reason = "find Demo by its menu item role and name without a closure")]
fn demo_item(view: &crate::View) -> Option<&skein_ui::Node> {
    for node in view.tree().nodes() {
        if node.role == Role::MenuItem && node.name.as_deref() == Some(b"/project Demo".as_slice()) {
            return Some(node);
        }
    }
    None
}

#[test]
fn project_picker_words_join_needs_and_dated_activity() {
    // The epoch was a Thursday. Draw on Saturday after both fixture times.
    const DAY: u64 = 24 * 60 * MINUTE;
    const SATURDAY: Wall = Wall::from_nanos(2 * DAY + NOW.as_nanos());
    const SATURDAY_ACTIVITY: u64 = 2 * DAY + (8 * 60 + 12) * MINUTE;
    const FRIDAY_ACTIVITY: u64 = DAY + (18 * 60 + 40) * MINUTE;
    for (needs, activity, expected) in [
        (true, DemoStatus::Delivered(Some(SATURDAY_ACTIVITY)), "2 need you · today 08:12"),
        (false, DemoStatus::Delivered(Some(FRIDAY_ACTIVITY)), "Fri 18:40"),
        (false, DemoStatus::Delivered(None), "nothing yet"),
        (true, DemoStatus::Unread, "2 need you"),
        (false, DemoStatus::Unread, ""),
    ] {
        let root = project_list_home(needs, activity);
        let mut view = f::view();
        crate::build(&mut view, &Tui::new(f::ADDRESS), &root, SATURDAY, &mut Queue::uncapped());
        let demo = demo_item(&view).expect("Demo's picker item");
        assert_eq!(demo.description.as_deref().unwrap_or_default(), expected.as_bytes(), "{expected}");
    }
}

fn heading(lines: &List<Box<[u8]>>, words: &[u8]) -> Option<usize> {
    for (index, line) in lines.iter().enumerate() {
        if line.as_ref() == words {
            return Some(index);
        }
    }
    None
}

#[test]
fn the_other_needs_line_follows_open_counts() {
    let (mut root, rail) = needs_home(true, false);
    let tui = Tui::new(f::ADDRESS);
    let view = build(&root, &tui);
    let lines = body(view.tree());
    let start = heading(&lines, b"Needs you").unwrap();
    let following = &lines.as_slice()[start + 1..];
    let need = following.first().unwrap();
    assert!(need.starts_with(HELLO_NEED.as_bytes()) && need.ends_with(b"/needs walks them"), "{need:?}");
    assert_eq!(following.get(1).unwrap().as_ref(), ALSO_NEEDS.as_bytes());
    let rows = matching_needs(&project_needs(true, false), Some(PROJECT));
    f::client(&mut root, jig_client::Event::Up { up: inbox_delivery(rail, rows) });
    let view = build(&root, &tui);
    let lines = body(view.tree());
    let start = heading(&lines, b"Needs you").unwrap();
    assert_eq!(lines.as_slice()[start + 2].as_ref(), b"Start", "no summary remains after the local row");
}

#[test]
fn the_other_needs_line_sums_projects_and_marks_cut_counts() {
    use temper_client_view_kit::needs::approvals;
    let (mut root, _) = needs_home(true, true);
    let tui = Tui::new(f::ADDRESS);
    let words = f::words();
    for (more, expected) in [(0, "Also 3 in 2 projects · /project"), (1, "Also 3+ in 2 projects · /project")] {
        approvals(&mut root, &[], more);
        let part = launchpad::read(&root, &tui, &words, NOW);
        assert_eq!(part.other_needs.as_deref(), Some(expected.as_bytes()));
    }
}

#[test]
fn other_projects_alone_do_not_add_a_row_or_walk() {
    let (root, _) = needs_home(false, false);
    let mut tui = Tui::new(f::ADDRESS);
    let view = build(&root, &tui);
    let lines = body(view.tree());
    let start = heading(&lines, b"Needs you").unwrap();
    let following = &lines.as_slice()[start + 1..];
    assert_eq!(following[0].as_ref(), "  2 in shop · /project shop".as_bytes());
    assert_eq!(following[1].as_ref(), b"Start");
    assert_eq!(
        crate::arrow(&view, crate::Arrow::Up),
        Some(crate::Event::Picked { row: Some(crate::Row::Start { command: crate::Own::Ask }) })
    );
    assert!(!crate::offered_own(&root, &tui).contains(&crate::Own::Needs));
    assert_eq!(foot::read(&root, &tui, &f::words(), NOW).needs.count, 0);
    tui.step(Told::Walk { first: None });
    assert!(foot::lists::walk(&root, &tui, &f::words()).is_none());
}

#[test]
fn the_quiet_line_counts_and_walks_only_hello() {
    let (root, _) = needs_home(true, false);
    let mut tui = Tui::new(f::ADDRESS);
    let words = f::words();
    let view = build(&root, &tui);
    assert!(
        heading(&body(view.tree()), b"Three pieces of work landed since you last looked. One thing needs you.")
            .is_some()
    );
    assert_eq!(f::text(view.tree(), f::find(view.tree(), Role::Text, b"1 needs you")).as_ref(), b"1 needs you");
    assert!(crate::offered_own(&root, &tui).contains(&crate::Own::Needs));
    let object = c::ObjectKey::Question { task: CHAT, message: 1 };
    tui.step(Told::Walk { first: None });
    let prompt = foot::lists::walk(&root, &tui, &words).unwrap();
    assert_eq!(prompt.head.as_deref(), Some(b"comma or semicolon?".as_slice()));
    assert_eq!(prompt.items.last().unwrap().event, crate::Event::Walk { object, step: crate::WalkStep::Next });
    tui.step(Told::Walked { object });
    let view = build(&root, &tui);
    assert!(heading(&body(view.tree()), b"Nothing else needs you.").is_some());
}

#[test]
fn named_launchpad_places_and_open_pages_follow_the_origin() {
    for (port, place, origin) in [
        (443, b"dev.fabrig.ai".as_slice(), b"https://dev.fabrig.ai".as_slice()),
        (8443, b"dev.fabrig.ai:8443", b"https://dev.fabrig.ai:8443"),
    ] {
        let tui = Tui::new(&super::origin::named(port));
        let root = home(Some(true), &[]);
        let view = build(&root, &tui);
        assert_eq!(f::find(view.tree(), Role::Text, place).styles.as_slice(), &[look::HINT]);
        let before = f::live(None).0;
        let view = build(&before, &tui);
        f::find(view.tree(), Role::Paragraph, &skein_lib::bytes::concat(&[b"Connecting to ", place]));
        let none = f::live(Some(f::me(&[]))).0;
        let view = build(&none, &tui);
        f::find(
            view.tree(),
            Role::Paragraph,
            &skein_lib::bytes::concat(&[
                b"Setting temper up makes your first project: open ",
                origin,
                b" in a browser.",
            ]),
        );
        let chat = surface_root(SurfacePage::Chat);
        let view = build(&chat, &tui);
        let url = skein_lib::bytes::concat(&[origin, b"/chats/9"]);
        assert_eq!(crate::focus(&view), Some(url.as_ref()));
    }
}

#[test]
fn a_launchpad_budget_hold_changes_from_money_to_an_ordinary_mark() {
    const HOLD_ENTRY: u32 = 1; // `entries` supplies the hold after the question.
    const SINGLE_HOLD: u32 = 1;
    const SPENT: u64 = 31;
    const LIMIT: u64 = 40;
    let mut rows = entries();
    let esc = rows.get_mut(HOLD_ENTRY).unwrap();
    let Some(c::Card::Escalation(held)) = &mut esc.card else { panic!("hold fixture") };
    held.task.hold = temper_client_view_kit::needs::held(Some(c::HoldCategory::Budget)).task.hold;
    held.task.budget.numbers.spent = SPENT;
    held.task.budget.numbers.budget = LIMIT;
    let mut root =
        home_team(Some(false), &[], &[], &rows, None, Address::Home { project: PROJECT }, LEDE.as_bytes(), false, None);
    let tui = Tui::new(f::ADDRESS);
    for (budgets, mark, funds) in [(c::Budgets::On, "$", true), (c::Budgets::Off, "•", false)] {
        temper_client_view_kit::set_fixture_budgets(&mut root, budgets);
        let view = build(&root, &tui);
        let tree = view.tree();
        let mut holds = 0_u32;
        let mut money = false;
        for node in tree.nodes() {
            let said = f::text(tree, node);
            if node.role == Role::Item && skein_lib::bytes::find(&said, b"Held task").is_some() {
                holds += 1;
                assert!(said.starts_with(mark.as_bytes()), "{said:?}");
                assert_eq!(skein_lib::bytes::find(&said, b"31 of 40").is_some(), funds);
            }
            money |= node.styles.as_slice() == [look::SIGNAL] && said.as_ref() == b"$";
        }
        assert_eq!(holds, SINGLE_HOLD);
        assert_eq!(money, funds);
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test checks adjacent lines on the terminal screen")]
fn launchpad_inbox_refusal_replaces_its_rows_until_the_next_delivery() {
    use skein_ui_screen::{Focus, Frame, Size, render};
    let mut loading = Loading { staged: None, hold_findings: false, findings: None, project_inbox: None };
    let rows = project_needs(true, false);
    let (mut root, rail) = read_home(
        Some(true),
        &[line(CHAT, b"Away mode", BRIEF_AT, false)],
        &[],
        &rows,
        None,
        Address::Home { project: PROJECT },
        LEDE.as_bytes(),
        false,
        None,
        Some(&mut loading),
    );
    let watch = loading.project_inbox.expect("project watch");
    let tui = Tui::new(f::ADDRESS);
    let print = |view: &crate::View| {
        let size = Size { columns: 100, rows: 35 };
        let mut frame = Frame::new(size);
        render(view.tree(), &crate::theme(Scheme::Dark, None), size, &mut Focus::default(), &mut frame);
        frame.print()
    };
    assert!(str::from_utf8(&print(&build(&root, &tui))).unwrap().contains("comma or semicolon?"));
    for watch in [watch, rail.expect("standing inbox watch")] {
        f::client(
            &mut root,
            jig_client::Event::Up {
                up: Up::Watched {
                    watch,
                    event: c::WatchEvent::TooLarge {
                        refused: jig_client::TooLarge { field: "Charter.alternatives", bound: 16 },
                        digest: Some([1; 32]),
                    },
                },
            },
        );
    }
    let printed = print(&build(&root, &tui));
    let frame = str::from_utf8(&printed).unwrap();
    let lines: Box<[_]> = frame.lines().map(str::trim).collect();
    let notice = "This couldn't be shown: it's too large to read.";
    assert!(
        lines
            .windows(3)
            .any(|lines| lines == ["Needs you", notice, "Needs you: Charter.alternatives passes its bound of 16.",]),
        "{frame}"
    );
    for still_shown in [SENTENCE, "Away mode", "Start", "Live"] {
        assert!(frame.contains(still_shown), "missing {still_shown}: {frame}");
    }
    assert!(!frame.contains("comma or semicolon?"));
    assert!(!frame.contains("1 need you"));
    let mut document = inbox();
    document.needs = matching_needs(&rows, Some(PROJECT));
    document.cached_needs = document.needs.len();
    f::client(
        &mut root,
        jig_client::Event::Up {
            up: Up::Watched {
                watch,
                event: c::WatchEvent::Document { value: c::Delivery::Inbox(Box::new(document)), digest: [2; 32] },
            },
        },
    );
    let printed = print(&build(&root, &tui));
    let healed = str::from_utf8(&printed).unwrap();
    assert!(healed.contains("comma or semicolon?"));
    assert!(!healed.contains(notice));
}
