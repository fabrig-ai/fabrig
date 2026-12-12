//! The launchpad's states and hand-written frames (temper/docs/design/client/tui/pages/launchpad.md and temper/docs/design/client/tui/theme.md).
#[path = "launchpad/goldens.rs"]
mod goldens;
#[path = "launchpad/team.rs"]
pub(super) mod team;
#[path = "launchpad/word.rs"]
mod word;
use super::fixtures as f;
use crate::{
    Row, Scheme, Tab, Told, Tui, look,
    view::{self, foot, launchpad},
};
use jig_client::{Down, Readable, Up, Watchable, contract as c};
use skein_lib::{Duration, List, Queue, Wall};
use skein_ui::Role;
use skein_ui_screen::{Focus, Frame, Size, render};
use temper_client_domain::{self as d, Address, Domain, Event, Request};
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_client_view_parts::shared::NeedTarget;

pub(super) const PROJECT: u32 = 1;
pub(super) const OTHER_PROJECT: u32 = 2;
const PARTY: u64 = 73;
pub(super) const CHAT: u64 = 9;
const ENDED_CHAT: u64 = 10;
const OLDER_CHAT: u64 = 11;
const EDITED_NAME: &[u8] = b"Ledger tables";
const BOX_DRAFT: &[u8] = b"fix the flaky";
// Two hours after the landing, at 09:42; a brief is written at 07:42.
const MINUTE: u64 = 60_000_000_000;
const NOW: Wall = Wall::from_nanos(582 * MINUTE);
const START_BOUND: Duration = Duration::from_secs(3);
const JUST_BEFORE_BOUND: Duration = Duration::from_millis(2900);
const READING: &str = "Reading Hello…";
const ASKING_TITLE: &[u8] = b"Export the CSV";
const NEED_DUE: Wall = Wall::from_nanos(582 * MINUTE + 1);
const BRIEF_AT: u64 = 462 * MINUTE;
pub(super) const SENTENCE: &str = "3 changes landed overnight.";
pub(super) const LEDE: &str = "csv-export is two of three tasks in; one waits on you.";
const BRIEF_POINTS: [&[u8]; 2] = [SENTENCE.as_bytes(), LEDE.as_bytes()];
pub(super) const BYLINE: &str = "Written by the status agent at 07:42";
const LONG_POINT: &str = "Project URLs now use names, and you can choose how work runs in each project without changing the address or losing the conversation you already opened.";
const LAST_POINT: &str = "The Whiteboard walkthrough is ready to begin.";
const FOUR_POINTS: [&[u8]; 4] = [SENTENCE.as_bytes(), LEDE.as_bytes(), LONG_POINT.as_bytes(), LAST_POINT.as_bytes()];
const THIRD_PROJECT: u32 = 3;

fn status(brief: bool, points: &[&[u8]]) -> w::ProjectStatus {
    let mut items = List::with_capacity(u32::try_from(points.len()).unwrap());
    for &point in points {
        items.push(point.into()).unwrap();
    }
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
        status_agent: true,
        previous: Some(BRIEF_AT + 1),
        queued: 0,
        red: false,
        branch: b"main".as_slice().into(),
        unpaid: false,
        brief: if brief {
            Some({
                w::StatusBrief {
                    points: items,
                    purposes: List::with_capacity(0),
                    at: BRIEF_AT,
                    landed: 3,
                    main: 0,
                    tones: List::with_capacity(0),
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
    row.ended_at = ended.then_some(row.last_activity);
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
#[expect(clippy::manual_map, reason = "the fixture builds the optional playground record without a closure")]
pub(super) fn home_read(
    brief: Option<bool>,
    chats: &[c::TaskLine],
    needs: bool,
    playground: Option<(Option<u32>, w::PlaygroundState)>,
) -> Domain {
    let playground = match playground {
        Some((project, state)) => Some(w::PlaygroundAnswer {
            state,
            project,
            forge: wire::FORGE,
            provider: 17,
            owner: b"demo".as_slice().into(),
            name: b"demo".as_slice().into(),
            cues: List::with_capacity(0),
            tours: List::with_capacity(0),
        }),
        None => None,
    };
    home_at(brief, chats, needs, playground, Address::Home { project: PROJECT })
}
pub(super) fn question_root() -> Domain {
    home_at(Some(false), &[], true, None, Address::Chat { task: CHAT })
}
pub(super) fn home_at(
    brief: Option<bool>,
    chats: &[c::TaskLine],
    needs: bool,
    playground: Option<w::PlaygroundAnswer>,
    address: Address,
) -> Domain {
    home_rows(brief, chats, &[], needs, playground, address, &BRIEF_POINTS)
}
fn home_rows(
    brief: Option<bool>,
    chats: &[c::TaskLine],
    work: &[c::TaskLine],
    needs: bool,
    playground: Option<w::PlaygroundAnswer>,
    address: Address,
    points: &[&[u8]],
) -> Domain {
    home_projects(brief, chats, work, needs, playground, address, points, false)
}
#[expect(clippy::too_many_arguments, reason = "Home's independent reads")]
fn home_projects(
    brief: Option<bool>,
    chats: &[c::TaskLine],
    work: &[c::TaskLine],
    needs: bool,
    playground: Option<w::PlaygroundAnswer>,
    address: Address,
    points: &[&[u8]],
    third_project: bool,
) -> Domain {
    let needs = if needs { entries() } else { List::with_capacity(0) };
    home_team(brief, chats, work, &needs, playground, address, points, third_project, None)
}
#[expect(clippy::too_many_arguments, reason = "the fixture supplies independent public reads for two projects")]
#[expect(clippy::manual_map, reason = "the status fixture is built without a closure")]
fn home_team(
    brief: Option<bool>,
    chats: &[c::TaskLine],
    work: &[c::TaskLine],
    needs: &List<c::InboxEntry>,
    playground: Option<w::PlaygroundAnswer>,
    address: Address,
    points: &[&[u8]],
    third_project: bool,
    team: Option<team::Fixture<'_>>,
) -> Domain {
    let document = match brief {
        Some(brief) => Some(status(brief, points)),
        None => None,
    };
    read_home(document.as_ref(), chats, work, needs, playground, address, me(third_project), team, None).0
}

// A start fixture sees each delivery separately and can hold one of the start's reads.
struct Loading {
    staged: Option<Staged>,
    holding: Option<LoadRead>,
    held: Option<Up>,
    project_inbox: Option<skein_lib::Token>,
}
struct Staged {
    view: crate::View,
    tui: Tui,
    last: LoadRead,
}
impl Loading {
    fn holding(holding: Option<LoadRead>) -> Self {
        Self { staged: None, holding, held: None, project_inbox: None }
    }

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
    Chats,
    Goals,
    Ways,
    Inbox,
    ProjectInbox,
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
        Down::Open { subject: Watchable::Jig(c::Subject::Inbox { project: Some(PROJECT), .. }), .. } => {
            LoadRead::ProjectInbox
        }
        Down::Open { subject: Watchable::Jig(c::Subject::Inbox { .. }), .. }
        | Down::Read {
            what: Readable::Jig(c::Read::Question { .. } | c::Read::Escalation { .. } | c::Read::Inbox { .. }),
            ..
        } => LoadRead::Inbox,
        Down::Open { subject: Watchable::Jig(c::Subject::Settings), .. } => LoadRead::Ways,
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

struct HomeWatches {
    rail: Option<skein_lib::Token>,
    live_chats: Option<skein_lib::Token>,
    work: Option<skein_lib::Token>,
    ended: Option<skein_lib::Token>,
    status: Option<skein_lib::Token>,
    delegate: Option<skein_lib::Token>,
    roles: Option<skein_lib::Token>,
}

#[expect(clippy::too_many_arguments, reason = "the fixture supplies independent public reads for two projects")]
#[expect(clippy::too_many_lines, reason = "the fixture supplies Home's independent public reads and brief")]
fn read_home(
    status: Option<&w::ProjectStatus>,
    chats: &[c::TaskLine],
    work: &[c::TaskLine],
    needs: &List<c::InboxEntry>,
    playground: Option<w::PlaygroundAnswer>,
    address: Address,
    me: c::Me,
    team: Option<team::Fixture<'_>>,
    mut loading: Option<&mut Loading>,
) -> (Domain, HomeWatches) {
    let chat = address == (Address::Chat { task: CHAT });
    let open_brief = if let Address::Home { .. } = address { loading.is_none() } else { false };
    let mut playground = playground;
    let mut limits = f::limits();
    if me.projects.len() == THIRD_PROJECT {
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
                look: d::pages::terminal::Look { terminal: true, ..d::pages::terminal::Look::default() },
            },
        );
    }
    event(&mut root, Event::Launchpad);
    let mut out = event(
        &mut root,
        Event::Start { address, kept: List::with_capacity(0), with: Some(jig_client::With::Transport) },
    );
    append(&mut out, client(&mut root, jig_client::Event::Up { up: Up::Served { served: true } }));
    let picker = match me.projects.get(0) {
        Some(project) => !project.models.is_empty(),
        None => false,
    };
    let me_opened =
        Up::Watched { watch: skein_lib::Token::new(0), event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me))) };
    let mut me_output = client(&mut root, jig_client::Event::Up { up: me_opened });
    while let Some(request) = me_output.pop() {
        out.push(request);
    }
    if open_brief {
        append(&mut out, event(&mut root, Event::StatusTab { shown: true }));
    }
    if let Some(loading) = &mut loading {
        loading.frame_after(&root, LoadRead::Other);
    }
    let mut watches = HomeWatches {
        rail: None,
        live_chats: None,
        work: None,
        ended: None,
        status: None,
        delegate: None,
        roles: None,
    };
    while let Some(request) = next_read(&mut out, loading.is_some()) {
        let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request else { continue };
        let kind = if loading.is_some() { load_read(&down) } else { LoadRead::Other };
        let up = match down {
            Down::Open { watch, subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. }
                if query.label == Some(3) =>
            {
                if query.project == Some(PROJECT) {
                    watches.roles = Some(watch);
                }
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
            Down::Read { read, what: Readable::Jig(c::Read::Tasks { query, .. }) }
                if query.work_roots && query.phase == Some(c::PhaseClass::Ended) =>
            {
                watches.ended = Some(read);
                continue;
            }
            Down::Read { read, what: Readable::Jig(c::Read::Notes { scope, .. }) } if team.is_some() => Up::ReadDone {
                read,
                result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Notes(Box::new(team::now(scope))))),
            },
            Down::Open { watch, subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. } => {
                if let Some(c::Requester::Task(chat)) = query.requester {
                    if chat == CHAT {
                        watches.delegate = Some(watch);
                    }
                    continue;
                }
                let mut rows = List::with_capacity(u32::try_from(chats.len().max(work.len())).unwrap());
                let source = if query.phase.is_some() {
                    &[][..]
                } else if query.work_roots {
                    watches.work = Some(watch);
                    work
                } else {
                    if query.requester == Some(c::Requester::Person(PARTY)) && query.project == Some(PROJECT) {
                        watches.live_chats = Some(watch);
                    }
                    chats
                };
                for row in source {
                    if (query.project.is_none() || query.project == Some(row.project)) && row.ended_at.is_none() {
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
                if status.is_none() && !chat {
                    continue;
                }
                if project.is_none() {
                    watches.rail = Some(watch);
                } else if project == Some(PROJECT)
                    && let Some(loading) = &mut loading
                {
                    loading.project_inbox = Some(watch);
                }
                inbox_delivery(watch, matching_needs(needs, project))
            }
            Down::Open { watch, subject, .. }
                if Some(&subject) == d::pages::project_ways::watch(PROJECT, &limits.forge).as_ref() =>
            {
                let ways = temper_fixtures::client_documents::offered_ways(PROJECT, &OFFERED_WAYS);
                Up::FamilyDelivered { watch, record: family(wire::ways_panel(&ways)), digest: [0; 32] }
            }
            Down::Open { watch, subject, .. }
                if Some(&subject) == d::forge::changes::watch(PROJECT, &limits.forge).as_ref() =>
            {
                let changes = temper_fixtures::client_documents::empty_changes(PROJECT);
                Up::FamilyDelivered { watch, record: family(wire::changes_panel(&changes)), digest: [0; 32] }
            }
            Down::Open { watch, subject, .. }
                if Some(&subject) == d::forge::status::watch(PROJECT, &limits.forge).as_ref() =>
            {
                watches.status = Some(watch);
                let Some(document) = status else { continue };
                let record = family(wire::project_status(document));
                assert!(d::forge::status::document(&record, limits.forge).is_some(), "status decodes");
                Up::FamilyDelivered { watch, record, digest: [0; 32] }
            }
            Down::Open { watch, subject: Watchable::Jig(c::Subject::Settings), .. } if loading.is_some() => {
                Up::Watched {
                    watch,
                    event: c::WatchEvent::Delivered(c::Delivery::Settings(Box::new(c::SettingsDocument {
                        newest: 0,
                        settings: List::uncapped(),
                        held: List::uncapped(),
                        pending: List::uncapped(),
                    }))),
                }
            }
            // The start's all-read fixtures receive an empty, whole approvals answer.
            Down::Open { watch, subject, .. }
                if loading.is_some() && Some(&subject) == d::forge::approvals::watch(&f::limits().forge).as_ref() =>
            {
                let approvals = w::Approvals {
                    rows: List::with_capacity(0),
                    more: 0,
                    follows: List::with_capacity(0),
                    stock: List::with_capacity(0),
                    role_files: List::with_capacity(0),
                };
                Up::FamilyDelivered { watch, record: family(wire::approvals(&approvals)), digest: [0; 32] }
            }
            // Other fixtures deliver approval rows separately when a case needs them.
            Down::Open { subject, .. } if Some(&subject) == d::forge::approvals::watch(&f::limits().forge).as_ref() => {
                continue;
            }
            Down::Open { watch, subject: Watchable::Jig(c::Subject::Accounts), .. } if picker => Up::Watched {
                watch,
                event: c::WatchEvent::Delivered(c::Delivery::Accounts(Box::new(super::welcome::accounts(true)))),
            },
            Down::Open { watch, .. } => Up::WatchEnded { watch, end: c::WatchEnd::Unknown },
            Down::Read { read, what: Readable::Family { record, .. } }
                if wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap().read == w::Read::Playground =>
            {
                let Some(playground) = playground.take() else { continue };
                Up::ReadDone {
                    read,
                    result: jig_client::Readout::Family {
                        family: wire::FORGE,
                        record: Some(wire::playground_answer(&playground)),
                    },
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
            Down::Read { read, what: Readable::Jig(c::Read::Tasks { query, .. }) } => {
                let mut ended = List::with_capacity(u32::try_from(chats.len()).unwrap());
                for row in chats {
                    if row.ended_at.is_some() && query.project == Some(row.project) {
                        ended.push(row.clone()).unwrap();
                    }
                }
                Up::ReadDone {
                    read,
                    result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(Box::new(
                        c::TaskPage {
                            ended_mark: 0,
                            live: List::with_capacity(0),
                            live_after: None,
                            ended: c::EndedGroup::Rows { rows: ended, after: None, cut: false },
                        },
                    )))),
                }
            }
            Down::Read { read, what: Readable::Jig(c::Read::Inbox { group, .. }) } => {
                if status.is_none() {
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
            && loading.holding == Some(kind)
        {
            assert!(loading.held.replace(up).is_none(), "one document is held back");
            continue;
        }
        append(&mut out, client(&mut root, jig_client::Event::Up { up }));
        if let Some(loading) = &mut loading {
            loading.frame_after(&root, kind);
        }
    }
    (root, watches)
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
pub(super) fn build(root: &Domain, tui: &Tui) -> crate::View {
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
    let mut needs = entries();
    needs.swap_remove(1).unwrap(); // One listed question has an asking-task read.
    read_home(
        Some(&status(true, &BRIEF_POINTS)),
        &[chat],
        &[],
        &needs,
        None,
        Address::Home { project: PROJECT },
        me(false),
        Some(team::Fixture { roles: Some(&[b"Prover"]), areas: true, you: false }),
        Some(loading),
    )
    .0
}
fn all_start_reads() -> Domain {
    start_home(&mut Loading::holding(None))
}

#[expect(clippy::disallowed_methods, reason = "the frame print is validated UTF-8 for its row assertions")]
fn only_reading(view: &crate::View, root: &Domain, tui: &Tui, at: Wall, kind: LoadRead) {
    use skein_ui_screen::{Focus, Frame, Size, render};
    let tree = view.tree();
    assert_eq!(body(tree).as_slice(), &[Box::from(READING.as_bytes())], "after {kind:?}");
    let reading = f::find(tree, Role::Paragraph, READING.as_bytes());
    assert_eq!(reading.styles.as_slice(), &[look::HINT]);
    assert!(launchpad::read(root, tui, view.words(), at, &mut launchpad::FirstShown::new()).rows().is_empty());
    assert!(crate::arrow(view, crate::Arrow::Up).is_none());
    assert!(crate::arrow(view, crate::Arrow::Tab).is_none());
    assert_eq!(view.tab(), None);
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
fn the_start_draws_tabs_after_its_last_answer() {
    let mut loading = Loading {
        staged: Some(Staged { view: f::view(), tui: live_at(NOW), last: LoadRead::Other }),
        ..Loading::holding(None)
    };
    let root = start_home(&mut loading);
    assert!(root.pages().launchpad_status_tab().is_none());
    let staged = loading.staged.unwrap();
    assert_eq!(staged.last, LoadRead::Findings);
    assert_eq!(staged.view.tab(), Some(Tab::Chats));
    assert_eq!(staged.view.first_row(), Some(Row::Chat { task: CHAT }));
    let together = body(staged.view.tree());
    let mut at_once = f::view();
    frame_at(&mut at_once, &mut live_at(NOW), &all_start_reads(), NOW);
    assert_eq!(together, body(at_once.tree()));
}

#[test]
fn the_start_draws_at_its_bound_then_takes_late_reads() {
    let mut loading = Loading::holding(Some(LoadRead::Findings));
    let mut root = start_home(&mut loading);
    let mut tui = live_at(NOW);
    let mut view = f::view();
    let almost = later(NOW, JUST_BEFORE_BOUND);
    let bound = later(NOW, START_BOUND);
    frame_at(&mut view, &mut tui, &root, almost);
    only_reading(&view, &root, &tui, almost, LoadRead::Findings);
    assert_eq!(view.tick(), Some(bound));
    frame_at(&mut view, &mut tui, &root, bound);
    assert_eq!(view.tab(), Some(Tab::Chats));
    tui.step(Told::Tab { tab: Tab::Team });
    frame_at(&mut view, &mut tui, &root, bound);
    let partial = body(view.tree());
    assert!(skein_lib::bytes::find(need_row_words(&partial, b"Prover"), b"tests").is_none());
    f::client(&mut root, jig_client::Event::Up { up: loading.held.take().expect("findings read") });
    frame_at(&mut view, &mut tui, &root, bound);
    let complete = body(view.tree());
    assert!(skein_lib::bytes::find(need_row_words(&complete, b"Prover"), b"tests").is_some());
}

fn start_parts() -> [(d::pages::launchpad::Part, LoadRead); 3] {
    use d::pages::launchpad::Part;
    [(Part::Chats, LoadRead::Chats), (Part::Needs, LoadRead::Approvals), (Part::Team, LoadRead::Findings)]
}

fn held_part(read: LoadRead) -> (Domain, Up) {
    let mut loading = Loading::holding(Some(read));
    let root = start_home(&mut loading);
    (root, loading.held.expect("the part's last delivery"))
}

fn tab_lines(view: &crate::View) -> List<Box<[u8]>> {
    let tree = view.tree();
    for region in tree.nodes() {
        if region.region != Some(look::SECTIONS) {
            continue;
        }
        // The first region in SECTIONS's group is the tab body, before the notes.
        let start = f::index(tree, region.id).checked_add(2).unwrap();
        let end = start.checked_add(usize::try_from(tree.nodes()[start].size).unwrap()).unwrap();
        let mut lines = List::with_capacity(tree.len());
        for node in &tree.nodes()[start..end] {
            if node.role == Role::Paragraph || node.role == Role::Item {
                lines.push(f::text(tree, node)).unwrap();
            }
        }
        return lines;
    }
    panic!("a launchpad tab body")
}

fn only_tab_hint(view: &crate::View, line: &[u8]) {
    assert_eq!(tab_lines(view).as_slice(), &[Box::from(line)]);
    assert_eq!(f::find(view.tree(), Role::Paragraph, line).styles.as_slice(), &[look::HINT]);
}

#[test]
fn held_tabs_replace_their_lone_loading_line_with_rows() {
    let bound = later(NOW, START_BOUND);
    for (tab, read, hint, shown) in [
        (Tab::Chats, LoadRead::Chats, "Reading chats · 3 s", b"Away mode".as_slice()),
        (Tab::Needs, LoadRead::ProjectInbox, "Reading what needs you · 3 s", b"? csv-export: comma or semicolon?"),
    ] {
        let (mut root, up) = held_part(read);
        let mut tui = live_at(NOW);
        tui.step(Told::Tab { tab });
        let mut view = f::view();
        frame_at(&mut view, &mut tui, &root, NOW);
        frame_at(&mut view, &mut tui, &root, bound);
        only_tab_hint(&view, hint.as_bytes());
        f::client(&mut root, jig_client::Event::Up { up });
        frame_at(&mut view, &mut tui, &root, bound);
        assert!(item_lines(&view).get(0).unwrap().starts_with(shown));
        for line in &tab_lines(&view) {
            assert!(!line.starts_with(b"Reading"), "{line:?}");
        }
    }
}

fn cut_chats() -> (Domain, c::TaskLine, Queue<Request>) {
    let (mut root, mut up) = held_part(LoadRead::Chats);
    let Up::Watched { event: c::WatchEvent::Delivered(c::Delivery::Tasks(window)), .. } = &mut up else {
        panic!("a chats watch delivery")
    };
    window.more = true;
    window.live_tail = Some([1; 32]);
    let chat = window.rows.get(0).unwrap().clone();
    let out = f::client(&mut root, jig_client::Event::Up { up });
    (root, chat, out)
}

#[test]
fn chats_wait_for_the_whole_list_after_a_cut_window() {
    let (mut root, chat, out) = cut_chats();
    let mut tui = live_at(NOW);
    let mut view = f::view();
    frame_at(&mut view, &mut tui, &root, NOW);
    assert_eq!(view.tab(), Some(Tab::Chats), "the first window releases the start wait");
    only_tab_hint(&view, "Reading chats…".as_bytes());
    let second = later(NOW, Duration::from_secs(1));
    frame_at(&mut view, &mut tui, &root, second);
    only_tab_hint(&view, "Reading chats · 1 s".as_bytes());
    finish_chat_walk(&mut root, out, chat, c::PhaseClass::Waiting);
    frame_at(&mut view, &mut tui, &root, second);
    let lines = tab_lines(&view);
    let [heading, row, hint] = lines.as_slice() else { panic!("heading, row and hint: {lines:?}") };
    assert_eq!(heading.as_ref(), b"Open");
    assert!(row.starts_with(b"Away mode"));
    assert_eq!(hint.as_ref(), b"  c shows closed");
    let count = f::find(view.tree(), Role::Text, b" 1");
    assert_eq!(count.styles.as_slice(), &[look::TAB_OPEN]);
}

#[test]
fn chats_say_when_the_first_complete_list_is_refused() {
    let (mut root, _, out) = cut_chats();
    let read = task_page_read(&out, c::PhaseClass::Working);
    let up = Up::ReadDone { read, result: jig_client::Readout::Jig(c::ReadResult::None(c::ReadNone::Refused)) };
    f::client(&mut root, jig_client::Event::Up { up });
    let view = build(&root, &on(Tab::Chats));
    only_tab_hint(&view, b"Couldn't read chats.");
    assert_eq!(view.tick(), None);
}

#[test]
fn only_the_held_launchpad_part_is_out() {
    use d::pages::launchpad::{ReadState, read_state};
    for (held, read) in start_parts() {
        let (root, _) = held_part(read);
        for (part, _) in start_parts() {
            let expected = if part == held { ReadState::Out } else { ReadState::Answered };
            assert_eq!(read_state(&root, PROJECT, part), expected, "held {held:?}, read {part:?}");
        }
    }
}

#[test]
fn the_held_parts_late_value_finishes_the_start() {
    use d::pages::launchpad::{ReadState, answered, read_state};
    for (part, read) in start_parts() {
        let (mut root, up) = held_part(read);
        f::client(&mut root, jig_client::Event::Up { up });
        assert_eq!(read_state(&root, PROJECT, part), ReadState::Answered, "{part:?}");
        assert!(answered(&root, PROJECT), "{part:?}");
    }
}

#[test]
fn a_refused_part_does_not_finish_the_start() {
    use d::pages::launchpad::{ReadState, answered, read_state};
    for (part, read) in start_parts() {
        let (mut root, held) = held_part(read);
        let (Up::Watched { watch, .. } | Up::FamilyDelivered { watch, .. }) = held else {
            panic!("a watched part's delivery")
        };
        let up = Up::WatchEnded { watch, end: c::WatchEnd::NotAllowed };
        f::client(&mut root, jig_client::Event::Up { up });
        assert_eq!(read_state(&root, PROJECT, part), ReadState::Failed, "{part:?}");
        assert!(!answered(&root, PROJECT), "{part:?}");
    }
}

#[test]
fn returning_to_home_never_restarts_the_wait() {
    for end in [NOW, later(NOW, START_BOUND)] {
        let mut root =
            if end == NOW { all_start_reads() } else { start_home(&mut Loading::holding(Some(LoadRead::Findings))) };
        let mut tui = live_at(NOW);
        let mut view = f::view();
        frame_at(&mut view, &mut tui, &root, end);
        for address in [Address::Accounts, Address::Home { project: PROJECT }] {
            f::event(&mut root, Event::Went { place: d::Place::Address(address) });
            tui.step(Told::Went);
            frame_at(&mut view, &mut tui, &root, end);
        }
        // The wait stays ended even if the first Home reached the bound before answering.
        assert_eq!(d::pages::launchpad::answered(&root, PROJECT), end == NOW);
        frame_at(&mut view, &mut tui, &root, NOW);
        assert_eq!(tui.launchpad_deadline(), None);
        assert_eq!(view.tab(), Some(Tab::Chats));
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
pub(super) fn on(tab: Tab) -> Tui {
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Tab { tab });
    tui
}

#[test]
fn the_launchpad_says_each_state() {
    let before = f::live(None).0;
    let none = f::live(Some(f::me(&[]))).0;
    let mut stale = f::live(Some(f::me(&[b"Hello"]))).0;
    f::client(&mut stale, jig_client::Event::Up { up: Up::Served { served: false } });
    let ready = home(Some(false), &[]);
    let tui = Tui::new(f::ADDRESS);
    for (root, tab, line) in [
        (&before, None, b"Connecting to 127.0.0.1:8367".as_slice()),
        (&none, None, b"No project yet"),
        (&stale, None, b"127.0.0.1:8367 runs another build of temper."),
        (&ready, Some(Tab::Chats), "  No open chats  ·  c shows closed".as_bytes()),
    ] {
        let view = build(root, &tui);
        assert_eq!(view.tab(), tab);
        let mut tabs = false;
        for node in view.tree().nodes() {
            tabs |= node.region == Some(look::TABS);
        }
        assert_eq!(tabs, tab.is_some());
        f::find(view.tree(), Role::Paragraph, line);
    }
}

#[test]
fn follow_at_the_bound() {
    use temper_client_view_kit::needs::{FOLLOW_SHORT, FOLLOW_TITLE, approvals_with_follows, follow_need};
    const ONE_HOUR_AGO: Wall = Wall::from_nanos((582 - 60) * MINUTE);
    let mut root = home(Some(false), &[]);
    let follow =
        d::forge::approvals::FollowNeed { project: PROJECT, since: ONE_HOUR_AGO, bound: NEED_DUE, ..follow_need() };
    approvals_with_follows(&mut root, &[], 0, &[follow]);
    let mut tui = on(Tab::Needs);
    tui.step(Told::Size { columns: 150 });
    let mut view = build(&root, &tui);
    let before = body(view.tree());
    let expected = skein_lib::bytes::concat(&[
        "• ".as_bytes(),
        FOLLOW_TITLE.as_bytes(),
        b": ",
        FOLLOW_SHORT.as_bytes(),
        " asked 1 h ago".as_bytes(),
    ]);
    let row = need_row_words(&before, "• ".as_bytes());
    assert!(squeezed(row).starts_with(&expected), "before bound: {row:?}");
    assert!(skein_lib::bytes::find(row, b"overdue").is_none());
    assert_eq!(view.tick(), Some(NEED_DUE));
    crate::build(&mut view, &tui, &root, NEED_DUE, &mut Queue::uncapped());
    let after = body(view.tree());
    let row = need_row_words(&after, "• ".as_bytes());
    assert!(
        squeezed(row).starts_with(&skein_lib::bytes::concat(&[&expected, " · overdue".as_bytes()])),
        "at the bound: {row:?}"
    );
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
        &BRIEF_POINTS,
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

#[test]
fn needs_at_the_bound() {
    let root = bounded_needs_home();
    let mut tui = on(Tab::Needs);
    tui.step(Told::Size { columns: 110 });
    let mut view = build(&root, &tui);
    let before = body(view.tree());
    for (mark, line) in [
        ("? ", "? csv-export: comma or semicolon? asked 9 h 42 min ago"),
        ("✓ ", "✓ A change: Approve A change on Forgejo asked 9 h 42 min ago"),
    ] {
        let row = need_row_words(&before, mark.as_bytes());
        assert!(squeezed(row).starts_with(line.as_bytes()), "before bound: {row:?}");
        assert!(skein_lib::bytes::find(row, b"overdue").is_none());
    }
    assert_eq!(view.tick(), Some(NEED_DUE), "the bound comes before the next change of age");
    crate::build(&mut view, &tui, &root, NEED_DUE, &mut Queue::uncapped());
    let tree = view.tree();
    let after = body(tree);
    for (mark, line) in [
        ("? ", "? csv-export: comma or semicolon? asked 9 h 42 min ago · overdue"),
        ("✓ ", "✓ A change: Approve A change on Forgejo asked 9 h 42 min ago · overdue"),
    ] {
        let row = need_row_words(&after, mark.as_bytes());
        assert!(squeezed(row).starts_with(line.as_bytes()), "at the bound: {row:?}");
    }
    let mut count = 0_u32;
    for node in tree.nodes() {
        if node.role == Role::Text && f::text(tree, node).as_ref() == " · overdue".as_bytes() {
            assert_eq!(node.styles.as_slice(), [look::SIGNAL]);
            count = count.checked_add(1).unwrap();
        }
    }
    assert_eq!(count, 2);
    tui.step(Told::Tab { tab: Tab::Chats });
    for (wall, paint) in [(NOW, look::TAB_COUNT), (NEED_DUE, look::TAB_OVERDUE)] {
        crate::build(&mut view, &tui, &root, wall, &mut Queue::uncapped());
        assert_eq!(painted(view.tree(), paint), 1);
        if wall == NOW {
            assert_eq!(view.tick(), Some(NEED_DUE));
        }
    }
}

#[expect(clippy::disallowed_methods, reason = "compare validated frame words without their column padding")]
fn squeezed(bytes: &[u8]) -> Box<[u8]> {
    let mut out = List::with_capacity(u32::try_from(bytes.len()).unwrap());
    for word in core::str::from_utf8(bytes).unwrap().split_whitespace() {
        if !out.is_empty() {
            out.push(b' ').unwrap();
        }
        for byte in word.as_bytes() {
            out.push(*byte).unwrap();
        }
    }
    out.into_boxed()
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
    view::signed(&mut view, &view::Signed { body: view::Body::Launchpad(part), foot }, root, &mut Queue::uncapped());
    view
}
const OFFERED_WAYS: [&[u8]; 7] = [b"milestone", b"goal", b"change", b"design", b"review", b"plan", b"spike"];
pub(super) const WORK_HEADING: &[u8] = b"Your work in flight";

fn piece(task: u64, way: &[u8], title: &[u8], activity: u64) -> c::TaskLine {
    // Long enough to test title clipping in the wide frame, too.
    const TITLE_BYTES: u32 = 64;
    let mut row = line(task, b"", activity, false);
    row.chip.title = c::DocumentText::complete(c::Text::new(title.into(), TITLE_BYTES).unwrap());
    row.requester = c::Requester::Person(PARTY);
    row.delegates_total = 0;
    row.delegates_done = 0;
    temper_fixtures::client_documents::way_root(&mut row, way);
    row
}

fn change_piece(task: u64, title: &[u8], activity: u64) -> c::TaskLine {
    let mut row = piece(task, b"change", title, activity);
    row.waits_on = c::WaitsOn::Nothing;
    row.chip.executor = c::ChipExecutor::Procedure { connector: wire::FORGE, kind: 2 };
    row.chip.details.details.executor = c::Executor::Procedure { connector: wire::FORGE, code: 2 };
    row
}

#[expect(clippy::manual_map, reason = "the fixture owns the word it encodes without closures")]
fn with_change_part(mut row: c::TaskLine, step: Option<w::ChangeStep>, word: Option<&[u8]>) -> c::TaskLine {
    use w::Record;
    let doing = match word {
        Some(word) => Some(Box::from(word)),
        None => None,
    };
    let part = w::ChangePart { attention: None, goal_branch_landing: None, recipe: None, step, doing };
    row.parts = List::from_boxed(Box::new([
        c::RowPart::Nothing,
        c::RowPart::Value(family(part.encode(&w::CEILINGS).unwrap())),
    ]));
    row
}

fn work_home(chats: &[c::TaskLine], work: &[c::TaskLine]) -> Domain {
    home_rows(Some(false), chats, work, false, None, Address::Home { project: PROJECT }, &BRIEF_POINTS)
}

pub(super) fn work_roots_watch() -> (Domain, skein_lib::Token) {
    let (root, watches) = read_home(
        Some(&status(false, &[])),
        &[],
        &[],
        &List::with_capacity(0),
        None,
        Address::Home { project: PROJECT },
        me(false),
        None,
        None,
    );
    (root, watches.work.expect("work roots watch"))
}

const LANDED_WORK: u64 = 70;
const FAILED_WORK: u64 = 71;
const LANDED_TITLE: &[u8] = b"Index ended work";
const FAILED_TITLE: &[u8] = b"Old build";
const MORE_ENDED: Row = Row::ShowMoreEnded { project: PROJECT };
const DAY: u64 = 24 * 60 * MINUTE;

fn history_example(wall: Wall, failed_age: u64) -> [c::TaskLine; 2] {
    let mut landed = piece(LANDED_WORK, b"change", LANDED_TITLE, wall.as_nanos().checked_sub(26 * MINUTE).unwrap());
    landed.chip.phase = c::Phase::Done;
    landed.chip.details.details.ending = Some(c::ChipEnding::Done(c::ResultValue::Change {
        kind: 1,
        part: c::Part { connector: wire::FORGE, kind: c::PartKind::Result, key: c::PartKey::Number(LANDED_WORK) },
        words: landed.chip.title.clone(),
    }));
    let mut failed = piece(FAILED_WORK, b"change", FAILED_TITLE, wall.as_nanos().checked_sub(failed_age).unwrap());
    failed.chip.phase = c::Phase::Failed;
    failed.recipes = None;
    failed.summary_only = true;
    for row in [&mut landed, &mut failed] {
        row.chip.details.phase = c::ChipPhase::Ended;
        row.ended_at = Some(row.last_activity);
        row.chip.details.details.ended_at = row.ended_at;
    }
    [landed, failed]
}

fn deliver_history(root: &mut Domain, read: skein_lib::Token, rows: &[c::TaskLine], more: bool) {
    let after = if more { Some(c::Cursor::new(Box::from(b"older work".as_slice()), 32).unwrap()) } else { None };
    f::client(
        root,
        jig_client::Event::Up {
            up: Up::ReadDone {
                read,
                result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(Box::new(c::TaskPage {
                    ended_mark: 0,
                    live: List::with_capacity(0),
                    live_after: None,
                    ended: c::EndedGroup::Rows { rows: List::from_boxed(rows.into()), cut: more, after },
                })))),
            },
        },
    );
}

fn work_history_home(work: &[c::TaskLine], ended: &[c::TaskLine], more: bool) -> Domain {
    let (mut root, watches) = read_home(
        Some(&status(false, &[])),
        &[],
        work,
        &List::with_capacity(0),
        None,
        Address::Home { project: PROJECT },
        me(false),
        None,
        None,
    );
    deliver_history(&mut root, watches.ended.expect("first ended-work read"), ended, more);
    root
}

#[test]
fn status_words_and_openers_follow_the_ended_work_rows() {
    let wall = Wall::from_nanos(NOW.as_nanos() + DAY);
    let live = piece(7, b"goal", b"Live work", BRIEF_AT);
    let root = work_history_home(&[live], &history_example(wall, DAY), false);
    let mut tui = on(Tab::Status);
    let mut view = f::view();
    frame_at(&mut view, &mut tui, &root, wall);
    let lines = body(view.tree());
    let [_, in_flight, live, ended, landed, failed] = lines.as_slice() else {
        panic!("expected Status sections: {lines:?}")
    };
    assert_eq!(in_flight.as_ref(), WORK_HEADING);
    assert!(live.starts_with(b"goal  Live work"));
    assert_eq!(ended.as_ref(), b"Ended");
    assert_eq!(squeezed(landed).as_ref(), "change Index ended work 26 min ✓ landed".as_bytes());
    assert_eq!(squeezed(failed).trim_ascii(), "Old build 1 d ✕ failed".as_bytes());
    assert_eq!(span_style(view.tree(), b"change"), look::WAY_3);
    assert_eq!(span_style(view.tree(), "✓".as_bytes()), look::LIVE);
    assert_eq!(span_style(view.tree(), "✕".as_bytes()), look::DOWN);
    let full = Row::Goal { task: LANDED_WORK };
    let summary = Row::EndedSummary { task: FAILED_WORK };
    assert_eq!(view.rows().as_slice(), [Row::Goal { task: 7 }, full, summary], "no cursor, no paging row");
    let address = b"http://127.0.0.1:8367/tasks/70";
    pick(&mut tui, Some(full), true);
    frame_at(&mut view, &mut tui, &root, wall);
    for key in [crate::Arrow::Open, crate::Arrow::Web] {
        assert_eq!(crate::arrow(&view, key), Some(crate::Event::Open { address: address.as_slice().into() }));
    }
    for in_list in [true, false] {
        pick(&mut tui, Some(summary), in_list);
        frame_at(&mut view, &mut tui, &root, wall);
        assert!(crate::focus(&view).is_none());
        assert!(crate::arrow(&view, crate::Arrow::Open).is_none());
        assert!(crate::arrow(&view, crate::Arrow::Web).is_none());
        assert!(crate::command_for_input(&root, &tui, view.words(), b"/web").is_none());
    }
}

#[test]
fn status_show_more_is_reachable_in_a_small_body_even_without_pieces() {
    const SHORT: Size = Size { columns: 80, rows: 14 };
    const RIGHT_HINT: &str = "Enter shows more · ? keys";
    for empty in [true, false] {
        let history = if empty {
            List::with_capacity(0)
        } else {
            List::from_boxed(Box::new(history_example(NOW, 3 * 60 * MINUTE)))
        };
        let root = work_history_home(&[], history.as_slice(), true);
        let mut tui = on(Tab::Status);
        let mut frame = Frame::new(SHORT);
        let view = laid(&root, &mut tui, &mut frame);
        if empty {
            assert_eq!(view.rows().as_slice(), [MORE_ENDED]);
        } else {
            assert!(heading(&body(view.tree()), b"Show more").is_none(), "it starts below the body window");
        }
        // Up from the box goes to the last row, including a cursor-only page.
        let Some(crate::Event::Picked { row }) = crate::arrow(&view, crate::Arrow::Up) else {
            panic!("enter the list")
        };
        assert_eq!(row, Some(MORE_ENDED));
        pick(&mut tui, row, true);
        let view = laid(&root, &mut tui, &mut frame);
        let mut shown = false;
        for row in 0..SHORT.rows {
            shown |= super::header::row(&frame, row).trim_ascii_start().starts_with("❯ Show more".as_bytes());
        }
        assert!(shown, "the picked paging row fits in the small body");
        assert_eq!(f::text(view.tree(), f::bottom_halves(view.tree()).1).as_ref(), RIGHT_HINT.as_bytes());
        assert_eq!(
            crate::arrow(&view, crate::Arrow::Open),
            Some(crate::Event::Act { act: d::pages::Act::MoreEndedWork { project: PROJECT } })
        );
        assert!(crate::arrow(&view, crate::Arrow::Web).is_none());
        assert!(crate::command_for_input(&root, &tui, view.words(), b"/web").is_none());
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "row diagnostics count UTF-8 columns and check the painted frame")]
fn rows_keep_their_time_at_the_end() {
    for (columns, title, cut) in [
        (80, "Away mode", false),
        (40, "A long title with many words", true),
        (110, "A longer title", false),
        (40, "éééééééééééééé", true),
    ] {
        let root = home(None, &[line(CHAT, title.as_bytes(), BRIEF_AT, false)]);
        let mut tui = Tui::new(f::ADDRESS);
        tui.step(Told::Size { columns });
        let view = build(&root, &tui);
        let rows = item_lines(&view);
        let line = core::str::from_utf8(rows.get(0).unwrap()).unwrap();
        assert_eq!(line.contains('…'), cut, "{columns} {line}");
        assert!(line.ends_with("today 07:42"));
        assert_eq!(line.chars().count(), usize::from(columns - 4));
    }
}

fn editing_name(root: &mut Domain, tui: &mut Tui, task: u64, draft: &[u8]) {
    use d::pages::{Act, chat_name};
    f::event(root, Event::Act { action: d::Action::Pages(Act::ChatWords { words: draft.into() }) });
    f::event(
        root,
        Event::Act {
            action: d::Action::Pages(Act::ChatName(chat_name::Act::Open {
                project: PROJECT,
                task,
                words: EDITED_NAME.into(),
            })),
        },
    );
    tui.step(Told::Picked { row: Some(Row::Chat { task }), in_list: true });
    tui.step(Told::FocusBox);
}

fn row_name_view() -> crate::View {
    let mut root = home(None, &[line(CHAT, b"Rename the billing tables", BRIEF_AT, false)]);
    let mut tui = on(Tab::Chats);
    editing_name(&mut root, &mut tui, CHAT, BOX_DRAFT);
    build(&root, &tui)
}

#[test]
fn the_row_name_takes_focus_and_leaves_the_box_dim() {
    let view = row_name_view();
    let field = view.tree().find(view.row_name_node().unwrap()).unwrap();
    assert_eq!(field.role, Role::TextField);
    assert_eq!(field.styles.as_slice(), &[look::FIELD]);
    assert_eq!(field.value.as_ref().unwrap().text.as_ref(), EDITED_NAME);
    assert!(field.focus.is_some());

    let composer = view.tree().find(view.box_node().unwrap()).unwrap();
    assert_eq!(composer.value.as_ref().unwrap().text.as_ref(), BOX_DRAFT);
    assert_eq!(composer.focus, None);
    assert!(composer.styles.as_slice().contains(&look::HINT));
}

#[test]
fn the_row_name_field_reuses_the_boxs_events() {
    let view = row_name_view();
    let field = view.row_name_node().unwrap();
    for (act, event) in [
        (skein_ui::Act::Input { value: EDITED_NAME.into() }, crate::Event::Typed { value: EDITED_NAME.into() }),
        (skein_ui::Act::Submit, crate::Event::Send),
    ] {
        assert_eq!(view::event(&view, field, act), Some(event));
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
    let view = build(&root, &tui);
    assert_eq!(displayed_chats(&view).as_slice(), shown);
    let lines = item_lines(&view);
    assert_eq!(lines.len(), 3);
    for (line, title) in lines.iter().zip([b"Second".as_slice(), b"Third", b"Fourth"]) {
        assert!(line.starts_with(title));
        assert!(skein_lib::bytes::find(line, b"/chats ").is_none());
    }
}

fn displayed_chats(view: &crate::View) -> List<u64> {
    let mut chats = List::with_capacity(view.rows().len());
    for row in view.rows() {
        if let Row::Chat { task } = row {
            chats.push(*task).expect("at most one chat per row");
        }
    }
    chats
}

fn item_lines(view: &crate::View) -> List<Box<[u8]>> {
    let tree = view.tree();
    let mut lines = List::with_capacity(tree.len());
    for node in tree.nodes() {
        if node.role == Role::Item {
            lines.push(f::text(tree, node)).unwrap();
        }
    }
    lines
}
#[test]
fn chats_are_ordered_and_not_capped_at_three() {
    let root = work_home(
        &[
            line(OLDER_CHAT, b"Older", 1, false),
            line(ENDED_CHAT, b"Ended", 5, true),
            line(CHAT, b"Newest", 4, false),
            line(8, b"Tied", 4, false),
            line(12, b"Oldest", 0, false),
        ],
        &[piece(7, b"goal", b"Work", 5)],
    );
    let view = build(&root, &on(Tab::Chats));
    assert_eq!(view.rows().as_slice(), [8, CHAT, OLDER_CHAT, 12].map(|task| Row::Chat { task }));
    assert_eq!(item_lines(&view).len(), 4);
}

fn span_style(tree: &skein_ui::Tree, words: &[u8]) -> skein_ui::Style {
    for node in tree.nodes() {
        if node.role == Role::Text && f::text(tree, node).trim_ascii_end() == words {
            let [style] = node.styles.as_slice() else { unreachable!("one token per row span") };
            return *style;
        }
    }
    unreachable!("row span not found: {words:?}")
}

const WAITED_TASK: u64 = 20;
const ONE_DELEGATE: u32 = 1;
const TWO_DELEGATES: u32 = 2;
const THREE_DELEGATES: u32 = 3;

fn waiting_on(mut row: c::TaskLine, count: u32) -> c::TaskLine {
    row.waits_on = c::WaitsOn::Delegates;
    row.chip.details.details.live_delegates = count;
    row
}

fn delegating_home(count: u32) -> (Domain, HomeWatches) {
    chat_row_home(waiting_on(words_waiting_chat(BRIEF_AT), count))
}

fn chat_row_home(chat: c::TaskLine) -> (Domain, HomeWatches) {
    read_home(
        Some(&status(false, &[])),
        &[chat],
        &[],
        &List::with_capacity(0),
        None,
        Address::Home { project: PROJECT },
        me(false),
        None,
        None,
    )
}

fn deliver_line(root: &mut Domain, watch: skein_lib::Token, row: c::TaskLine, more: bool) {
    let up = Up::Watched {
        watch,
        event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(c::Tasks {
            live_tail: None,
            ended_mark: 0,
            rows: List::from_boxed(Box::new([row])),
            more,
        }))),
    };
    f::client(root, jig_client::Event::Up { up });
}

fn deliver_delegate(root: &mut Domain, watch: skein_lib::Token, mut delegate: c::TaskLine) {
    delegate.requester = c::Requester::Task(CHAT);
    deliver_line(root, watch, delegate, false);
}

const WAITING_WORDS: &[u8] = b"waiting on your words";
const WORKING_WORDS: &[u8] = "✦ Working".as_bytes();
const RUN_ATTEMPT: u64 = 1;

fn words_waiting_chat(at: u64) -> c::TaskLine {
    let mut row = line(CHAT, ASKING_TITLE, at, false);
    row.requester = c::Requester::Person(PARTY);
    row.waits_on = c::WaitsOn::News;
    row.chip.details.details.live_delegates = 0;
    row.chip.details.details.wake.words = c::WakeRule::Immediate;
    row
}

fn working_chat() -> c::TaskLine {
    let mut row = words_waiting_chat(BRIEF_AT);
    row.waits_on = c::WaitsOn::Nothing;
    row.chip.phase = c::Phase::Running;
    row.chip.details.phase = c::ChipPhase::Active(c::RunStage::Running { attempt: RUN_ATTEMPT });
    row.chip.details.details.observation = None;
    row
}

struct RunTransition {
    before: c::TaskLine,
    after: c::TaskLine,
    phase: c::PhaseClass,
    words: &'static [u8],
    paint: skein_ui::Style,
}

fn run_transitions() -> [RunTransition; 2] {
    let waiting = words_waiting_chat(BRIEF_AT);
    let working = working_chat();
    [
        RunTransition {
            before: waiting.clone(),
            after: working.clone(),
            phase: c::PhaseClass::Working,
            words: WORKING_WORDS,
            paint: look::CHAT_WORKING,
        },
        RunTransition {
            before: working,
            after: waiting,
            phase: c::PhaseClass::Waiting,
            words: WAITING_WORDS,
            paint: look::CHAT_IDLE,
        },
    ]
}

#[test]
fn standing_chat_rows_follow_the_run_and_its_end() {
    for RunTransition { before, after, words, paint, .. } in run_transitions() {
        let (mut root, watches) = chat_row_home(before);
        deliver_line(&mut root, watches.live_chats.unwrap(), after, false);
        assert_eq!(span_style(build(&root, &on(Tab::Chats)).tree(), words), paint);
    }
}

fn go(root: &mut Domain, address: Address) -> Queue<Request> {
    f::event(root, Event::Went { place: d::Place::Address(address) })
}

fn chat_document_watch(out: &Queue<Request>) -> skein_lib::Token {
    for request in out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: Down::Open { watch, subject: Watchable::Jig(c::Subject::Task { task: CHAT }), .. },
                },
        } = request
        {
            return *watch;
        }
    }
    panic!("the chat watches its document")
}

fn deliver_chat_document(root: &mut Domain, watch: skein_lib::Token, row: &c::TaskLine) {
    let mut task = task_document();
    task.chip = row.chip.clone();
    task.project = row.project;
    task.requester = row.requester;
    task.result = None;
    task.flags.conversation = true;
    task.wake = row.chip.details.details.wake;
    task.waits_on = row.waits_on.clone();
    let up = Up::Watched { watch, event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(task))) };
    f::client(root, jig_client::Event::Up { up });
}

fn task_page_read(out: &Queue<Request>, phase: c::PhaseClass) -> skein_lib::Token {
    for request in out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: Down::Read { read, what: Readable::Jig(c::Read::Tasks { query, .. }) },
                },
        } = request
            && query.phase == Some(phase)
            && query.requester == Some(c::Requester::Person(PARTY))
        {
            return *read;
        }
    }
    panic!("the kept Chats list reads its {phase:?} page: {out:?}")
}

fn finish_chat_walk(root: &mut Domain, mut out: Queue<Request>, row: c::TaskLine, phase: c::PhaseClass) {
    for reading in [c::PhaseClass::Working, c::PhaseClass::Waiting, c::PhaseClass::Held, c::PhaseClass::Closing] {
        let read = task_page_read(&out, reading);
        let live = if reading == phase { List::from_boxed(Box::new([row.clone()])) } else { List::with_capacity(0) };
        let page = c::TaskPage { ended_mark: 0, live, live_after: None, ended: c::EndedGroup::None };
        let up = Up::ReadDone {
            read,
            result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(Box::new(page)))),
        };
        out = f::client(root, jig_client::Event::Up { up });
    }
}

#[test]
fn kept_chat_rows_follow_the_run_and_its_end() {
    for RunTransition { before, after, phase, words, paint } in run_transitions() {
        let (mut root, watches) = chat_row_home(before.clone());
        let task = chat_document_watch(&go(&mut root, Address::Chat { task: CHAT }));
        deliver_chat_document(&mut root, task, &before);
        deliver_line(&mut root, watches.live_chats.unwrap(), after.clone(), true);
        let env = skein_lib::Env { now: skein_lib::Time::ZERO, wall: f::NOW, limits: f::limits() };
        let mut out = Queue::uncapped();
        d::fire(&mut root, &env, &mut out);
        deliver_chat_document(&mut root, task, &after);
        finish_chat_walk(&mut root, out, after, phase);
        go(&mut root, Address::Home { project: PROJECT });
        assert_eq!(span_style(build(&root, &on(Tab::Chats)).tree(), words), paint);
    }
}

#[test]
fn a_chat_row_stops_waiting_for_its_ended_delegate() {
    let (mut root, watches) = delegating_home(ONE_DELEGATE);
    let goal = piece(WAITED_TASK, b"goal", b"Goal", BRIEF_AT);
    deliver_delegate(&mut root, watches.delegate.unwrap(), goal);
    let tui = on(Tab::Chats);
    let before = build(&root, &tui);
    deliver_line(&mut root, watches.live_chats.unwrap(), words_waiting_chat(BRIEF_AT), false);
    let after = build(&root, &tui);
    assert_eq!(span_style(before.tree(), b"waiting on a goal"), look::CHAT_IDLE);
    assert_eq!(span_style(after.tree(), WAITING_WORDS), look::CHAT_IDLE);
}

#[test]
fn a_chat_rows_time_moves_with_its_last_activity() {
    const AT_2300_47: u64 = 23 * 60 * MINUTE + Duration::from_secs(47).as_nanos();
    const AFTER: Wall = Wall::from_nanos((23 * 60 + 1) * MINUTE);
    let (mut root, watches) = chat_row_home(words_waiting_chat(BRIEF_AT));
    deliver_line(&mut root, watches.live_chats.unwrap(), words_waiting_chat(AT_2300_47), false);
    let mut view = f::view();
    frame_at(&mut view, &mut on(Tab::Chats), &root, AFTER);
    let rows = item_lines(&view);
    assert!(rows.get(0).unwrap().ends_with(b"today 23:00"), "{rows:?}");
}

#[test]
fn chats_word_a_lone_delegate_by_its_tag() {
    let goal = piece(WAITED_TASK, b"goal", b"Goal", BRIEF_AT);
    let mut task = line(WAITED_TASK, b"Plain task", BRIEF_AT, false);
    task.chip.executor = c::ChipExecutor::Agent { charter: 1, scope: None, kind: None };
    task.recipes = None;
    let mut question = task.clone();
    question.chip.executor = c::ChipExecutor::Party { party: PARTY };
    for (delegate, expected) in
        [(goal, b"waiting on a goal".as_slice()), (question, b"waiting on your answer"), (task, b"waiting on a task")]
    {
        let (mut root, watches) = delegating_home(ONE_DELEGATE);
        deliver_delegate(&mut root, watches.delegate.expect("lone delegate watch"), delegate);
        let view = build(&root, &on(Tab::Chats));
        assert_eq!(span_style(view.tree(), expected), look::CHAT_IDLE);
    }
}

#[test]
fn chats_show_the_count_without_a_lone_delegate_answer() {
    for (count, expected) in [(ONE_DELEGATE, b"waiting on a delegate".as_slice()), (THREE_DELEGATES, b"waiting on 3")] {
        let (root, _) = delegating_home(count);
        let view = build(&root, &on(Tab::Chats));
        assert_eq!(span_style(view.tree(), expected), look::CHAT_IDLE);
    }
}

#[test]
fn a_chat_row_names_its_delegate_when_the_watch_answers() {
    let (mut root, watches) = delegating_home(ONE_DELEGATE);
    let tui = on(Tab::Chats);
    let pending = build(&root, &tui);
    assert_eq!(span_style(pending.tree(), b"waiting on a delegate"), look::CHAT_IDLE);

    let goal = piece(WAITED_TASK, b"goal", b"Goal", BRIEF_AT);
    deliver_delegate(&mut root, watches.delegate.expect("lone delegate watch"), goal);
    let answered = build(&root, &tui);
    assert_eq!(span_style(answered.tree(), b"waiting on a goal"), look::CHAT_IDLE);
}

#[test]
fn status_tab_words_moving_pieces_like_in_flight() {
    use w::ChangeStep::{Building, Repairing, Resolving, Reviewing};
    const TASK: u64 = 20;
    let change = change_piece(TASK, b"Named project URLs", BRIEF_AT);
    let mut goal = piece(TASK, b"goal", b"Translate the guide", BRIEF_AT);
    goal.waits_on = c::WaitsOn::Nothing;
    goal.chip.phase = c::Phase::Running;
    goal.chip.details.phase = c::ChipPhase::Active(c::RunStage::Running { attempt: RUN_ATTEMPT });
    let rows = [
        (with_change_part(change.clone(), Some(Building), Some(b"implementing")), b"implementing".as_slice()),
        (with_change_part(change.clone(), Some(Building), None), b"building"),
        (with_change_part(change.clone(), Some(Repairing), Some(b"implementing")), b"repairing"),
        (with_change_part(change.clone(), Some(Resolving), Some(b"implementing")), b"resolving"),
        (with_change_part(change.clone(), Some(Reviewing), None), b"in review"),
        (with_change_part(change.clone(), None, None), b"running"),
        (change, b"running"),
        (with_change_part(goal.clone(), None, Some(b"translating")), b"translating"),
        (with_change_part(goal.clone(), None, None), WORKING_WORDS),
        (goal, WORKING_WORDS),
    ];
    for (row, words) in rows {
        let root = work_home(&[], &[row]);
        let view = build(&root, &on(Tab::Status));
        assert_eq!(span_style(view.tree(), words), look::CHAT_WORKING, "{words:?}");
    }
}

#[test]
fn status_tab_keeps_the_shared_words_for_a_pieces_wait() {
    let goal = waiting_on(piece(WAITED_TASK, b"goal", b"Goal", BRIEF_AT), TWO_DELEGATES);
    let root = work_home(&[], &[goal]);
    let view = build(&root, &on(Tab::Status));
    assert_eq!(span_style(view.tree(), b"waiting on 2 delegates"), look::CHAT_IDLE);
}

#[test]
fn status_tab_tags_follow_offer_places_in_work_order() {
    const TAGS: [(u64, &[u8], skein_ui::Style); 5] = [
        (22, b"milestone", look::WAY_1),
        (21, b"goal", look::WAY_2),
        (20, b"change", look::WAY_3),
        (19, b"spike", look::HINT),
        (18, b"land", look::HINT),
    ];
    // The activity order counts backward from a later moment, the reverse of Work's order here.
    const LATER: u64 = 30;
    let root = work_home(&[], &TAGS.map(|(task, tag, _)| piece(task, tag, b"In flight", LATER.saturating_sub(task))));
    let view = build(&root, &on(Tab::Status));
    assert_eq!(view.rows().as_slice(), TAGS.map(|(task, _, _)| Row::Goal { task }));
    for (_, tag, paint) in TAGS {
        assert_eq!(span_style(view.tree(), tag), paint, "{tag:?}");
    }
}

#[test]
fn status_tab_replaces_invalid_utf8_in_retained_way_names() {
    const PIECE: u64 = 22;
    let root = work_home(&[], &[piece(PIECE, b"old-\xff-way", b"In flight", BRIEF_AT)]);
    let view = build(&root, &on(Tab::Status));
    assert_eq!(span_style(view.tree(), b"old-?-way"), look::HINT);
}

const LIST_PIECE: u64 = 7;

fn list_home() -> Domain {
    list_home_with_chats(&[line(CHAT, b"Newest", 4, false), line(OLDER_CHAT, b"Older", 3, false)])
}

fn list_home_with_chats(chats: &[c::TaskLine]) -> Domain {
    home_team(
        Some(false),
        chats,
        &[piece(LIST_PIECE, b"milestone", b"In flight", 2)],
        &team::entries(),
        None,
        Address::Home { project: PROJECT },
        &BRIEF_POINTS,
        false,
        Some(team::Fixture { roles: Some(&[b"Prover"]), areas: true, you: true }),
    )
}

fn pick(tui: &mut Tui, row: Option<Row>, in_list: bool) {
    tui.step(Told::Picked { row, in_list });
}

#[expect(clippy::manual_map, reason = "step test cases convert optional chat numbers without closures")]
fn chat_row(selected: Option<u64>) -> Option<Row> {
    match selected {
        Some(task) => Some(Row::Chat { task }),
        None => None,
    }
}

fn close_rows(session_delegates: u32) -> Domain {
    let mut chat = line(CHAT, b"Newest", 4, false);
    chat.chip.details.details.live_delegates = 0;
    chat.ended_at = None;
    let mut session = chat.clone();
    session.chip.task = OLDER_CHAT;
    session.chip.executor = c::ChipExecutor::Agent { charter: 12, scope: None, kind: None };
    session.chip.details.details.live_delegates = session_delegates;
    list_home_with_chats(&[chat, session])
}

pub(super) fn command_home() -> (Domain, Row) {
    let mut me = me(false);
    let picker = super::commands::launchpad_with_speeds();
    let choices = picker.pages().me(picker.client()).unwrap().projects.get(0).unwrap();
    let here = me.projects.get_mut(0).unwrap();
    here.models = choices.models.clone();
    here.defaults = choices.defaults.clone();
    here.templates = choices.templates.clone();
    let mut chat = line(CHAT, b"Newest", 4, false);
    chat.chip.details.details.live_delegates = 0;
    let (root, _) = read_home(
        Some(&status(false, &[])),
        &[chat],
        &[],
        &team::entries(),
        None,
        Address::Home { project: PROJECT },
        me,
        Some(team::Fixture { roles: Some(&[b"Prover"]), areas: true, you: true }),
        None,
    );
    (root, Row::Chat { task: CHAT })
}

pub(super) fn slash_words(root: &mut Domain) {
    chat_words(root, b"/");
}

fn chat_words(root: &mut Domain, words: &[u8]) {
    f::event(root, Event::Act { action: d::Action::Pages(d::pages::Act::ChatWords { words: words.into() }) });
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
                (Some(Row::Goal { task: LIST_PIECE }), false),
                (
                    Some(Row::Need { target: NeedTarget::Object(c::ObjectKey::Question { task: CHAT, message: 1 }) }),
                    false,
                ),
                (Some(Row::Role { project: PROJECT, task: ROLE }), false),
                (None, false),
            ] {
                tui.step(Told::Tab {
                    tab: match row {
                        Some(Row::Goal { .. } | Row::EndedSummary { .. } | Row::ShowMoreEnded { .. }) => Tab::Status,
                        Some(Row::Need { .. }) => Tab::Needs,
                        Some(Row::Role { .. }) => Tab::Team,
                        Some(Row::Preference { .. }) => Tab::Config,
                        Some(Row::Chat { .. }) | None => Tab::Chats,
                    },
                });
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
            (Some(Row::Goal { task: LIST_PIECE }), false),
            (Some(Row::Need { target: NeedTarget::Object(c::ObjectKey::Question { task: CHAT, message: 1 }) }), false),
            (Some(Row::Role { project: PROJECT, task: 40 }), false),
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
fn close_follows_rename_before_sign_in() {
    use crate::{Own, Row};
    let mut root = close_rows(0);
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Front { set_up: false, box_log: Box::default(), site: b"fabrig.ai".as_slice().into() });
    tui.step(Told::Stage { stage: crate::BoxStage::Running, at: NOW });
    tui.step(super::front::printed_link());
    pick(&mut tui, Some(Row::Chat { task: CHAT }), false);
    slash_words(&mut root);
    let view = build(&root, &tui);
    let expected = [b"/web".as_slice(), b"/rename", b"/close", b"/sign-in", b"/theme"];
    let mut own = List::with_capacity(u32::try_from(expected.len()).unwrap());
    for node in view.tree().nodes() {
        if node.role == Role::MenuItem
            && let Some(name) = node.name.as_deref()
            && (!own.is_empty() || name == b"/web")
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
    use Row;
    const COLUMNS: u16 = 120; // Room for both halves of the quiet line.
    let open = close_rows(1);
    let closed = list_home_with_chats(&[line(ENDED_CHAT, b"Closed", 0, true)]);
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns: COLUMNS });
    tui.step(Told::ClosedChats { shown: true });
    for (root, tab, row, right) in [
        (&open, Tab::Chats, Row::Chat { task: CHAT }, "Enter opens · r rename · d close · ? keys"),
        (&open, Tab::Chats, Row::Chat { task: OLDER_CHAT }, "Enter opens · r rename · ? keys"),
        (&closed, Tab::Chats, Row::Chat { task: ENDED_CHAT }, "Enter opens · ? keys"),
        (&open, Tab::Status, Row::Goal { task: LIST_PIECE }, "Enter opens on the web · ? keys"),
        (&open, Tab::Team, Row::Role { project: PROJECT, task: 40 }, "Enter talks · o on the web · ? keys"),
        (
            &open,
            Tab::Needs,
            Row::Need { target: NeedTarget::Object(c::ObjectKey::Question { task: CHAT, message: 1 }) },
            "Enter walks · o on the web · ? keys",
        ),
    ] {
        tui.step(Told::Tab { tab });
        pick(&mut tui, Some(row), true);
        let view = build(root, &tui);
        let tree = view.tree();
        assert_eq!(f::text(tree, f::bottom_halves(tree).1).as_ref(), right.as_bytes(), "{row:?}");
    }
    pick(&mut tui, None, false);
    let view = build(&open, &tui);
    let tree = view.tree();
    assert_eq!(f::text(tree, f::bottom_halves(tree).1).as_ref(), "2 need you · Tab".as_bytes());
}

#[test]
fn a_last_chat_has_a_predecessor_unless_it_stands_alone() {
    let rows = [line(OLDER_CHAT, b"Older", 1, false), line(CHAT, b"Newest", 4, false)];
    for (open, next) in [(&rows[..], Some(Row::Chat { task: CHAT })), (&rows[..1], None)] {
        let mut chats = List::with_capacity(3);
        for row in open {
            chats.push(row.clone()).unwrap();
        }
        chats.push(line(ENDED_CHAT, b"Closed", 0, true)).unwrap();
        let root = home(Some(false), chats.as_slice());
        let mut tui = on(Tab::Chats);
        tui.step(Told::ClosedChats { shown: true });
        assert_eq!(build(&root, &tui).adjacent_row(Row::Chat { task: OLDER_CHAT }), Some(next));
    }
}

#[test]
fn the_launchpad_list_goes_round_through_the_box() {
    use crate::{Arrow, Event};
    let root = list_home();
    let mut tui = on(Tab::Chats);
    let first = Row::Chat { task: CHAT };
    let last = Row::Chat { task: OLDER_CHAT };
    for (pick_row, arrow, next) in [
        (None, Arrow::Up, Some(last)),
        (None, Arrow::Down, Some(first)),
        (Some(first), Arrow::Up, None),
        (Some(first), Arrow::Down, Some(last)),
        (Some(last), Arrow::Down, None),
    ] {
        pick(&mut tui, pick_row, pick_row.is_some());
        assert_eq!(crate::arrow(&build(&root, &tui), arrow), Some(Event::Picked { row: next }));
    }
}

#[test]
fn the_launchpad_keys_cycle_tabs() {
    use crate::{Arrow, Event};
    let with_team = list_home();
    let without_team = team::root(team::Fixture { roles: Some(&[]), areas: false, you: false });
    for (root, tab, forward, back) in [
        (&with_team, Tab::Chats, Tab::Needs, Tab::Config),
        (&with_team, Tab::Needs, Tab::Team, Tab::Chats),
        (&with_team, Tab::Team, Tab::Status, Tab::Needs),
        (&with_team, Tab::Status, Tab::Config, Tab::Team),
        (&with_team, Tab::Config, Tab::Chats, Tab::Status),
        (&without_team, Tab::Chats, Tab::Needs, Tab::Config),
        (&without_team, Tab::Needs, Tab::Status, Tab::Chats),
        (&without_team, Tab::Status, Tab::Config, Tab::Needs),
        (&without_team, Tab::Config, Tab::Chats, Tab::Status),
    ] {
        let view = build(root, &on(tab));
        assert_eq!(crate::arrow(&view, Arrow::Tab), Some(Event::Tab { tab: forward }));
        assert_eq!(crate::arrow(&view, Arrow::BackTab), Some(Event::Tab { tab: back }));
    }
}

#[test]
fn the_launchpad_opens_each_row_as_its_own_object() {
    use crate::{Arrow, Event as E, Row};
    use d::pages::Act;
    let root = list_home();
    let mut tui = Tui::new(f::ADDRESS);
    let mut view = build(&root, &tui);
    for (row, event) in [
        (Row::Chat { task: CHAT }, E::Act { act: Act::Go { address: Address::Chat { task: CHAT } } }),
        (Row::Chat { task: OLDER_CHAT }, E::Act { act: Act::Go { address: Address::Chat { task: OLDER_CHAT } } }),
        (Row::Goal { task: 7 }, E::Open { address: b"http://127.0.0.1:8367/tasks/7".as_slice().into() }),
        (
            Row::Need { target: NeedTarget::Object(c::ObjectKey::Question { task: CHAT, message: 1 }) },
            E::WalkFrom { target: NeedTarget::Object(c::ObjectKey::Question { task: CHAT, message: 1 }) },
        ),
        (
            Row::Need { target: NeedTarget::Object(c::ObjectKey::Question { task: ENDED_CHAT, message: 1 }) },
            E::WalkFrom { target: NeedTarget::Object(c::ObjectKey::Question { task: ENDED_CHAT, message: 1 }) },
        ),
        (
            Row::Role { project: PROJECT, task: 40 },
            E::Act { act: Act::Go { address: Address::Talk { project: PROJECT, task: 40 } } },
        ),
    ] {
        let tab = match row {
            Row::Chat { .. } => Tab::Chats,
            Row::Goal { .. } | Row::EndedSummary { .. } | Row::ShowMoreEnded { .. } => Tab::Status,
            Row::Need { .. } => Tab::Needs,
            Row::Role { .. } => Tab::Team,
            Row::Preference { .. } => Tab::Config,
        };
        tui.step(Told::Tab { tab });
        pick(&mut tui, Some(row), true);
        crate::build(&mut view, &tui, &root, NOW, &mut Queue::uncapped());
        assert_eq!(crate::arrow(&view, Arrow::Open), Some(event), "{row:?}");
        assert_eq!(crate::escape(&view), Some(E::Picked { row: None }));
    }
}

#[test]
fn the_picked_chat_row_has_its_mark_and_paint() {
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
            (Some(CHAT), None) => Some(crate::theme::neutral_band(Scheme::Dark)),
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
            row[78].paint.fore,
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
    let mut tui = on(Tab::Needs);
    let size = Size { columns: 110, rows: 32 };
    tui.step(Told::Size { columns: size.columns });
    pick(
        &mut tui,
        Some(Row::Need { target: NeedTarget::Object(c::ObjectKey::Question { task: CHAT, message: 1 }) }),
        true,
    );
    let theme = crate::theme(Scheme::Dark, Some(Rgb { red: 20, green: 30, blue: 40 }));
    let mut frame = Frame::new(size);
    for notice in [None, Some(crate::Notice::SigningIn)] {
        let noticed = notice.is_some();
        tui.step(Told::Notice { notice });
        let view = build(&root, &tui);
        assert_eq!(f::find(view.tree(), Role::Text, b"?").styles.as_slice(), [look::NEED_QUESTION]);
        let field = view.tree().find(view.box_node().unwrap()).unwrap();
        assert!(field.styles.as_slice().contains(&look::HINT));
        assert_eq!(field.focus, None);
        render(view.tree(), &theme, size, &mut Focus::default(), &mut frame);
        assert_eq!(frame.cursor(), None);
        let printed = frame.print();
        assert!(skein_lib::bytes::find(&printed, "❯ ?".as_bytes()).is_some());
        assert!(skein_lib::bytes::find(&printed, b"half").is_some());
        let hint = "Enter walks · o on the web · ? keys".as_bytes();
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
            Some(b"http://127.0.0.1:8367/Hello".as_slice()),
        ),
        (
            "stale selection",
            SurfacePage::Home { brief: false, needs: false },
            Some(ENDED_CHAT),
            Some(b"http://127.0.0.1:8367/Hello".as_slice()),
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
            &[Own::Ask, Own::Project, Own::Web, Own::Theme][..],
        ),
        (
            "neither",
            SurfacePage::Home { brief: false, needs: false },
            &[Own::Ask, Own::Project, Own::Web, Own::Theme][..],
        ),
        ("chat", SurfacePage::Chat, &[Own::Web, Own::Theme][..]),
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
fn needs_age_and_overdue_stay_whole_when_the_words_are_cut() {
    let root = bounded_needs_home();
    let mut tui = on(Tab::Needs);
    let mut view = build(&root, &tui);
    for columns in [50, 80, 110] {
        tui.step(Told::Size { columns });
        crate::build(&mut view, &tui, &root, NEED_DUE, &mut Queue::uncapped());
        let tree = view.tree();
        let lines = body(tree);
        let row = need_row_words(&lines, b"? ");
        assert!(row.ends_with("asked 9 h 42 min ago · overdue".as_bytes()), "{columns}: {row:?}");
        assert_eq!(skein_lib::bytes::find(row, "…".as_bytes()).is_some(), columns == 50);
        assert_eq!(f::find(tree, Role::Text, b"asked 9 h 42 min ago").styles.as_slice(), [look::HINT]);
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the frame print is validated UTF-8 for its row assertions")]
fn the_tab_band_sits_under_the_header_and_above_the_body() {
    let root = home(None, &[]);
    for section in [true, false] {
        let mut part =
            launchpad::read(&root, &Tui::new(f::ADDRESS), &f::words(), NOW, &mut launchpad::FirstShown::new());
        if !section {
            part.project = None;
            part.tab = None;
            part.before.clear();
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
        let first = lines.next().unwrap().trim();
        if section {
            assert_eq!(first.strip_suffix("Tab switches").unwrap().trim_end(), "Chats   Needs you   Status   Config");
            assert!(first.ends_with("Tab switches"));
            assert_eq!(lines.next().unwrap().trim(), "─────");
            assert_eq!(lines.next().unwrap().trim(), "Open");
            assert_eq!(lines.next().unwrap().trim(), "No open chats  ·  c shows closed");
        } else {
            assert_eq!(first, "A note");
        }
    }
}

// Four header rows and two tab rows before a tab's body at these widths.
const BODY_TOP: u16 = 6;
// The requested width and just enough height for two open rows and one closed row with their headings and hint.
const CHAT_WINDOW: Size = Size { columns: 100, rows: 17 };
const BRIEF_WINDOW: Size = Size { columns: 100, rows: 24 };

fn laid(root: &Domain, tui: &mut Tui, frame: &mut Frame) -> crate::View {
    let size = frame.most();
    tui.step(Told::Size { columns: size.columns });
    let theme = crate::theme(Scheme::Dark, None);
    let mut focus = Focus::default();
    let view = build(root, tui);
    render(view.tree(), &theme, size, &mut focus, frame);
    if tui.body_rows() == focus.rows {
        return view;
    }
    tui.step(Told::Body { rows: focus.rows });
    let view = build(root, tui);
    render(view.tree(), &theme, size, &mut focus, frame);
    view
}

fn chats_with_closed() -> Domain {
    home(
        Some(false),
        &[
            line(CHAT, b"Away mode", BRIEF_AT, false),
            line(OLDER_CHAT, b"CSV export", BRIEF_AT - MINUTE, false),
            line(ENDED_CHAT, b"Old report", BRIEF_AT - 2 * MINUTE, true),
        ],
    )
}

#[test]
fn toggling_closed_chats_keeps_open_rows_in_place() {
    use super::header::row;
    let root = chats_with_closed();
    let mut tui = on(Tab::Chats);
    pick(&mut tui, Some(Row::Chat { task: CHAT }), true);
    let mut frame = Frame::new(CHAT_WINDOW);
    for (closed, hint) in [(false, "c shows closed"), (true, "c hides them"), (false, "c shows closed")] {
        let view = laid(&root, &mut tui, &mut frame);
        assert_eq!(row(&frame, BODY_TOP).as_ref(), b" Open");
        assert!(row(&frame, BODY_TOP + 1).starts_with(" ❯ Away mode ".as_bytes()));
        assert!(row(&frame, BODY_TOP + 2).starts_with(b"   CSV export "));
        let hint_row = if closed { BODY_TOP + 6 } else { BODY_TOP + 3 };
        assert_eq!(row(&frame, hint_row).trim_ascii_start(), hint.as_bytes());
        let crate::Event::ClosedChats { shown } = crate::arrow(&view, crate::Arrow::ClosedChats).unwrap() else {
            panic!("c toggles closed chats");
        };
        tui.step(Told::ClosedChats { shown });
    }
}

#[test]
fn the_open_head_scrolls_out_with_its_chats() {
    use super::header::row;
    // The window starts at the second open chat; one chat stands above it.
    const FIRST: usize = 1;
    let root = chats_with_closed();
    let mut tui = on(Tab::Chats);
    pick(&mut tui, Some(Row::Chat { task: OLDER_CHAT }), true);
    tui.step(Told::Window { first: FIRST });
    let mut frame = Frame::new(CHAT_WINDOW);
    let view = laid(&root, &mut tui, &mut frame);
    assert_eq!(row(&frame, BODY_TOP).as_ref(), "   ↑ 1 more".as_bytes());
    assert!(row(&frame, BODY_TOP + 1).starts_with(" ❯ CSV export ".as_bytes()));
    assert!(heading(&body(view.tree()), b"Open").is_none());
}

pub(super) fn brief_with_points(points: &[&[u8]]) -> Domain {
    home_rows(Some(true), &[], &[], false, None, Address::Home { project: PROJECT }, points)
}

fn briefs_home(brief: Option<bool>, chats: &[c::TaskLine]) -> Domain {
    home_projects(brief, chats, &[], false, None, Address::Home { project: PROJECT }, &BRIEF_POINTS, false)
}

pub(super) const BRIEF_HEADLINE: &str = "Three pieces of work landed since you last looked. Nothing needs you.";

#[test]
fn the_brief_shows_only_after_status_and_shows_the_latest_whole() {
    for (brief, expected) in [
        (Some(true), &[BRIEF_HEADLINE, SENTENCE, LEDE, BYLINE][..]),
        (Some(false), &["The last piece of work landed 2 hours ago. Nothing needs you."][..]),
        (None, &["Reading Hello's brief…"][..]),
    ] {
        let root = briefs_home(brief, &[]);
        let view = build(&root, &on(Tab::Status));
        assert_body(&view, expected);
        let chats = build(&root, &on(Tab::Chats));
        assert!(heading(&body(chats.tree()), SENTENCE.as_bytes()).is_none());
        if brief == Some(true) {
            assert!(d::pages::home::facts(&root, PROJECT, NOW).brief().is_none());
            assert_eq!(f::find(view.tree(), Role::Paragraph, BYLINE.as_bytes()).styles.as_slice(), [look::BYLINE]);
        }
    }
}

#[test]
fn a_kept_brief_appears_when_the_status_agent_turns_on() {
    let mut document = status(true, &BRIEF_POINTS);
    document.status_agent = false;
    let (mut root, watches) = read_home(
        Some(&document),
        &[],
        &[],
        &List::with_capacity(0),
        None,
        Address::Home { project: PROJECT },
        me(false),
        None,
        None,
    );
    let tui = on(Tab::Status);
    assert_body(&build(&root, &tui), &[BRIEF_HEADLINE]);

    document.status_agent = true;
    let watch = watches.status.expect("the open status watch");
    let record = family(wire::project_status(&document));
    f::client(&mut root, jig_client::Event::Up { up: Up::FamilyDelivered { watch, record, digest: [1; 32] } });
    assert_body(&build(&root, &tui), &[BRIEF_HEADLINE, SENTENCE, LEDE, BYLINE]);
}

fn assert_body(view: &crate::View, expected: &[&str]) {
    let lines = body(view.tree());
    assert_eq!(lines.as_slice().len(), expected.len(), "Status body: {lines:?}");
    for (line, expected) in lines.iter().zip(expected) {
        assert_eq!(line.as_ref(), expected.as_bytes());
    }
}

#[test]
fn brief_wraps_every_point_beneath_its_own_words() {
    use super::header::row;
    let root = brief_with_points(&FOUR_POINTS);
    let mut frame = Frame::new(BRIEF_WINDOW);
    let view = laid(&root, &mut on(Tab::Status), &mut frame);
    assert_eq!(row(&frame, BODY_TOP), skein_lib::bytes::concat(&[b" ", BRIEF_HEADLINE.as_bytes()]));
    for (offset, expected) in [
        "",
        "  • 3 changes landed overnight.",
        "  • csv-export is two of three tasks in; one waits on you.",
        "  • Project URLs now use names, and you can choose how work runs in each project without changing",
        "    the address or losing the conversation you already opened.",
        "  • The Whiteboard walkthrough is ready to begin.",
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(row(&frame, BODY_TOP + 1 + u16::try_from(offset).unwrap()).as_ref(), expected.as_bytes());
    }
    let byline = row(&frame, BODY_TOP + 7);
    assert_eq!(byline.trim_ascii_start(), BYLINE.as_bytes());
    assert_eq!(byline.len(), usize::from(BRIEF_WINDOW.columns - 1));
    let tree = view.tree();
    assert_eq!(f::find(tree, Role::Paragraph, BRIEF_HEADLINE.as_bytes()).styles.as_slice(), [look::HEADLINE]);
    assert_eq!(f::find(tree, Role::Paragraph, BYLINE.as_bytes()).styles.as_slice(), [look::BYLINE]);
}

#[test]
fn a_wrapped_brief_point_takes_a_work_row() {
    use super::header::row;
    // Four header rows, two tab rows and four footer rows leave thirteen in the body.
    // The brief takes eight, the work's blank and heading two, leaving two tasks and the hint.
    const SHORT_BRIEF: Size = Size { columns: 100, rows: 23 };
    const LAST_BODY_ROW: u16 = SHORT_BRIEF.rows - 4 - 1;
    const TASKS: [u64; 4] = [7, 8, 12, 13];
    let root = home_rows(
        Some(true),
        &[],
        &TASKS.map(|task| piece(task, b"goal", b"csv-export", BRIEF_AT)),
        false,
        None,
        Address::Home { project: PROJECT },
        &FOUR_POINTS,
    );
    let mut frame = Frame::new(SHORT_BRIEF);
    laid(&root, &mut on(Tab::Status), &mut frame);
    assert_eq!(row(&frame, LAST_BODY_ROW).as_ref(), "   ↓ 2 more".as_bytes());
}

#[test]
fn the_status_tab_survives_sending_and_leaving() {
    let root = briefs_home(Some(true), &[]);
    for end in [Told::Cleared, Told::Went] {
        let mut tui = on(Tab::Status);
        tui.step(end);
        assert_eq!(build(&root, &tui).tab(), Some(Tab::Status));
    }
}

#[test]
fn tabs_show_only_the_root_projects_conversations() {
    let mut shop_chat = line(OLDER_CHAT, b"Shop chat", 493 * MINUTE, false);
    shop_chat.project = OTHER_PROJECT;
    let mut shop_goal = piece(7, b"goal", b"Shop work", 480 * MINUTE);
    shop_goal.project = OTHER_PROJECT;
    let root = home_rows(
        Some(true),
        &[line(CHAT, b"Away mode", 492 * MINUTE, false), shop_chat],
        &[piece(8, b"goal", b"Hello work", BRIEF_AT), shop_goal],
        false,
        None,
        Address::Home { project: PROJECT },
        &BRIEF_POINTS,
    );
    assert_eq!(build(&root, &on(Tab::Chats)).rows().as_slice(), [Row::Chat { task: CHAT }]);
    assert_eq!(build(&root, &on(Tab::Status)).rows().as_slice(), [Row::Goal { task: 8 }]);
}

const SHOP_QUESTION: u64 = 20;
const SHOP_HOLD: u64 = 21;
const DOCS_QUESTION: u64 = 22;
const HELLO_NEED: &str = "? csv-export: comma or semicolon? asked 20 min ago";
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

fn read_needs_home(
    project: u32,
    rows: &List<c::InboxEntry>,
    third: bool,
    loading: Option<&mut Loading>,
) -> (Domain, HomeWatches) {
    read_home(
        Some(&status(true, &BRIEF_POINTS)),
        &[],
        &[],
        rows,
        None,
        Address::Home { project },
        me(third),
        None,
        loading,
    )
}

fn needs_home(local: bool, third: bool) -> (Domain, skein_lib::Token) {
    let (root, watches) = read_needs_home(PROJECT, &project_needs(local, third), third, None);
    (root, watches.rail.expect("party-wide watch"))
}

enum DemoStatus {
    Unread,
    Delivered(Option<u64>),
}

fn project_list_home(needs: bool, activity: DemoStatus) -> Domain {
    use d::pages::Act;
    let needs = if needs { project_needs(false, false) } else { List::with_capacity(0) };
    let (mut root, _) = read_home(
        Some(&status(true, &BRIEF_POINTS)),
        &[],
        &[],
        &needs,
        None,
        Address::Home { project: PROJECT },
        me(false),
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
        let document =
            w::ProjectStatus { project: OTHER_PROJECT, last_landed: None, last_main: at, ..status(false, &[]) };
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

#[expect(clippy::manual_find, reason = "find the project by its menu item role and name without a closure")]
fn project_item<'a>(view: &'a crate::View, name: &[u8]) -> Option<&'a skein_ui::Node> {
    for node in view.tree().nodes() {
        if node.role == Role::MenuItem && node.name.as_deref() == Some(name) {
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
        let demo = project_item(&view, b"/project Demo").expect("Demo's picker item");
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
    let tui = on(Tab::Needs);
    let lines = body(build(&root, &tui).tree());
    let [need, other] = lines.as_slice() else { panic!("a need and the other projects: {lines:?}") };
    assert_eq!(squeezed(need).as_ref(), HELLO_NEED.as_bytes());
    assert_eq!(other.as_ref(), ALSO_NEEDS.as_bytes());
    let rows = matching_needs(&project_needs(true, false), Some(PROJECT));
    f::client(&mut root, jig_client::Event::Up { up: inbox_delivery(rail, rows) });
    assert_eq!(body(build(&root, &tui).tree()).len(), 1, "no other-project summary remains");
}

#[test]
fn the_other_needs_line_sums_projects_and_marks_cut_counts() {
    use temper_client_view_kit::needs::approvals;
    let (mut root, _) = needs_home(true, true);
    let tui = on(Tab::Needs);
    for (more, expected) in [(0, "  Also 3 in 2 projects · /project"), (1, "  Also 3+ in 2 projects · /project")] {
        approvals(&mut root, &[], more);
        let view = build(&root, &tui);
        assert_eq!(body(view.tree()).last().unwrap().as_ref(), expected.as_bytes());
    }
}

#[test]
fn the_picker_and_other_projects_use_the_cut_standing_count() {
    let rows = project_needs(true, false);
    let (mut root, watches) = read_needs_home(OTHER_PROJECT, &rows, false, None);
    // The standing window has three rows; the next one is outside it.
    let total = rows.len().checked_add(1).unwrap();
    deliver_cut_needs(&mut root, watches.rail.expect("standing inbox"), rows, total);
    let tui = on(Tab::Needs);
    let view = build(&root, &tui);
    assert_eq!(body(view.tree()).last().unwrap().as_ref(), "  Also 1+ in Hello · /project Hello".as_bytes());

    chat_words(&mut root, b"/project ");
    let view = build(&root, &tui);
    let hello = project_item(&view, b"/project Hello").expect("Hello's picker item");
    assert_eq!(hello.description.as_deref(), Some(b"1+ need you".as_slice()));
}

fn deliver_cut_needs(root: &mut Domain, watch: skein_lib::Token, rows: List<c::InboxEntry>, total: u32) {
    let document =
        temper_fixtures::client_documents::inbox(rows, total, c::Count { value: 0, limited: false }, 0, true);
    f::client(root, jig_client::Event::Up { up: temper_fixtures::client_documents::inbox_delivery(watch, document) });
}

#[test]
fn the_tab_and_quiet_line_use_the_home_count() {
    // With the hold in Hello, two of its three rows are in the standing window.
    const HELLO_TOTAL: u32 = 3;
    const PARTY_TOTAL: u32 = HELLO_TOTAL + 1; // shop's question.
    let mut loading = Loading::holding(None);
    let mut rows = project_needs(true, false);
    for row in rows.iter_mut() {
        if row.card_key() == c::ObjectKey::Escalation(SHOP_HOLD) {
            row.project = Some(PROJECT);
        }
    }
    let (mut root, watches) = read_needs_home(PROJECT, &rows, false, Some(&mut loading));
    let local = matching_needs(&rows, Some(PROJECT));
    deliver_cut_needs(&mut root, watches.rail.expect("standing inbox"), rows, PARTY_TOTAL);
    deliver_cut_needs(&mut root, loading.project_inbox.expect("project inbox"), local, HELLO_TOTAL);
    let facts = d::pages::rail::facts(&root, PROJECT, NOW);
    assert_eq!((facts.needs, facts.needs_cut), (HELLO_TOTAL, false));
    let view = build(&root, &on(Tab::Needs));
    let tree = view.tree();
    assert_eq!(f::find(tree, Role::Text, b" 3").styles.as_slice(), &[look::TAB_COUNT]);
    assert_eq!(f::text(tree, f::bottom_halves(tree).1).as_ref(), "3 need you · Tab".as_bytes());
}

#[test]
fn the_empty_sentence_uses_the_rails_uncut_count() {
    // The local inbox is known and empty; the approvals watch signals more rows.
    const APPROVALS_OFF_WINDOW: u32 = 1;
    let (mut root, standing) = needs_home(false, false);
    temper_client_view_kit::needs::approvals(&mut root, &[], APPROVALS_OFF_WINDOW);
    refuse_inbox(&mut root, standing);
    let view = build(&root, &on(Tab::Needs));
    assert_eq!(body(view.tree()).get(0).unwrap().as_ref(), b"Nothing needs you.");
}

#[test]
fn other_projects_alone_do_not_add_a_local_need() {
    let (mut root, _) = needs_home(false, false);
    temper_client_view_kit::needs::approvals(&mut root, &[], 0);
    let tui = on(Tab::Needs);
    let view = build(&root, &tui);
    let lines = body(view.tree());
    assert_eq!(lines.get(0).unwrap().as_ref(), b"Nothing needs you.");
    assert_eq!(lines.last().unwrap().as_ref(), "  2 in shop · /project shop".as_bytes());
    assert_eq!(crate::arrow(&view, crate::Arrow::Up), None);
    assert_eq!(foot::read(&root, &tui, &f::words(), NOW).needs.count, 0);
}

#[test]
fn the_quiet_line_counts_and_walks_only_hello() {
    let (root, _) = needs_home(true, false);
    let mut tui = on(Tab::Status);
    let words = f::words();
    let view = build(&root, &tui);
    assert!(
        heading(&body(view.tree()), b"Three pieces of work landed since you last looked. One thing needs you.")
            .is_some()
    );
    f::find(view.tree(), Role::Text, b"1 needs you");
    let object = c::ObjectKey::Question { task: CHAT, message: 1 };
    tui.step(Told::Walk { first: NeedTarget::Object(object) });
    let prompt = foot::read(&root, &tui, &words, NOW).list.unwrap();
    assert_eq!(prompt.head.as_deref(), Some(b"comma or semicolon?".as_slice()));
    assert_eq!(
        prompt.items.last().unwrap().event,
        crate::Event::Walk { target: NeedTarget::Object(object), step: crate::WalkStep::Next }
    );
    tui.step(Told::Walked { target: NeedTarget::Object(object) });
    assert!(heading(&body(build(&root, &tui).tree()), b"Nothing else needs you.").is_some());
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
        home_team(Some(false), &[], &[], &rows, None, Address::Home { project: PROJECT }, &BRIEF_POINTS, false, None);
    let tui = on(Tab::Needs);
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
            money |= node.styles.as_slice() == [look::NEED_MONEY] && said.as_ref() == b"$";
        }
        assert_eq!(holds, SINGLE_HOLD);
        assert_eq!(money, funds);
    }
}

fn refuse_inbox(root: &mut Domain, watch: skein_lib::Token) {
    f::client(
        root,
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

#[test]
#[expect(clippy::disallowed_methods, reason = "the test checks adjacent lines on the terminal screen")]
fn launchpad_inbox_refusal_replaces_its_rows_until_the_next_delivery() {
    use skein_ui_screen::{Focus, Frame, Size, render};
    let mut loading = Loading::holding(None);
    let rows = project_needs(true, false);
    let (mut root, watches) = read_home(
        Some(&status(true, &BRIEF_POINTS)),
        &[line(CHAT, b"Away mode", BRIEF_AT, false)],
        &[],
        &rows,
        None,
        Address::Home { project: PROJECT },
        me(false),
        None,
        Some(&mut loading),
    );
    let watch = loading.project_inbox.expect("project watch");
    let tui = on(Tab::Needs);
    let print = |view: &crate::View| {
        let size = Size { columns: 100, rows: 35 };
        let mut frame = Frame::new(size);
        render(view.tree(), &crate::theme(Scheme::Dark, None), size, &mut Focus::default(), &mut frame);
        frame.print()
    };
    assert!(str::from_utf8(&print(&build(&root, &tui))).unwrap().contains("comma or semicolon?"));
    for watch in [watch, watches.rail.expect("standing inbox watch")] {
        refuse_inbox(&mut root, watch);
    }
    let printed = print(&build(&root, &tui));
    let frame = str::from_utf8(&printed).unwrap();
    let lines: Box<[_]> = frame.lines().map(str::trim).collect();
    let notice = "This couldn't be shown: it's too large to read.";
    assert!(
        lines.windows(2).any(|lines| lines == [notice, "Needs you: Charter.alternatives passes its bound of 16."]),
        "{frame}"
    );
    for still_shown in ["Chats 1", "Needs you", "Live"] {
        assert!(frame.contains(still_shown), "missing {still_shown}: {frame}");
    }
    assert!(!frame.contains("comma or semicolon?"));
    assert!(!frame.contains("1 need you"));
    assert!(!frame.contains("Couldn't read what needs you."), "{frame}");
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

#[test]
fn closed_rows_open_but_cannot_be_renamed_or_closed() {
    use crate::{Arrow, Event, Own};
    let rows = [line(ENDED_CHAT, b"Old report", 1, true), line(CHAT, b"Open report", 2, false)];
    for (rows, next) in [(&rows[..], Some(Row::Chat { task: CHAT })), (&rows[..1], None)] {
        let root = home(Some(false), rows);
        let closed = Row::Chat { task: ENDED_CHAT };
        let mut tui = on(Tab::Chats);
        assert!(!build(&root, &tui).rows().as_slice().contains(&closed));
        tui.step(Told::ClosedChats { shown: true });
        pick(&mut tui, Some(closed), true);
        let view = build(&root, &tui);
        assert_eq!(view.picked(), Some((closed, true)));
        assert_eq!(crate::arrow(&view, Arrow::ClosedChats), Some(Event::ClosedChats { shown: false }));
        assert_eq!(view.hiding_closed_pick(), Some(next));
        assert_eq!(
            crate::arrow(&view, Arrow::Open),
            Some(Event::Act { act: d::pages::Act::Go { address: Address::Chat { task: ENDED_CHAT } } })
        );
        let lines = item_lines(&view);
        let last = lines.last().unwrap();
        assert!(last.starts_with(b"Old report"));
        assert!(skein_lib::bytes::find(last, b"waiting").is_none());
        let tree = view.tree();
        assert_eq!(f::find(tree, Role::Paragraph, b"Closed").styles.as_slice(), [look::HEAD]);
        assert_eq!(painted(tree, look::CHAT_CLOSED), 2);
        assert!(crate::picked_closable_chat(&root, &tui).is_none());
        assert!(crate::rename_target(&root, &tui).is_none());
        let offered = crate::offered_own(&root, &tui);
        assert!(!offered.contains(&Own::Rename) && !offered.contains(&Own::Close));
    }
}

#[test]
fn keys_replace_the_tabs_and_put_close_in_the_quiet_line() {
    let root = home(Some(false), &[line(CHAT, b"Open report", 2, false)]);
    let mut tui = on(Tab::Chats);
    pick(&mut tui, Some(Row::Chat { task: CHAT }), true);
    tui.step(Told::Keys { shown: true });
    let view = build(&root, &tui);
    let tree = view.tree();
    f::find(tree, Role::Heading { level: 1 }, b"Keys");
    assert!(!draws_tabs(&view));
    assert_eq!(f::count(tree, Role::Item), 0);
    let (_, right) = f::bottom_halves(tree);
    assert_eq!(f::text(tree, right).as_ref(), b"? or Esc closes");
}

#[test]
fn leaving_the_launchpad_lowers_the_keys_screen() {
    let root = home(Some(false), &[]);
    let mut tui = on(Tab::Chats);
    tui.step(Told::Keys { shown: true });
    tui.step(Told::Went);
    let view = build(&root, &tui);
    assert!(draws_tabs(&view));
}

fn draws_tabs(view: &crate::View) -> bool {
    for node in view.tree().nodes() {
        if node.region == Some(look::TABS) {
            return true;
        }
    }
    false
}

#[test]
fn narrow_keys_stack_moving_tabs_chat_then_box() {
    const NARROW: u16 = 40;
    let root = home(Some(false), &[]);
    let mut tui = on(Tab::Chats);
    tui.step(Told::Size { columns: NARROW });
    tui.step(Told::Keys { shown: true });
    let view = build(&root, &tui);
    let tree = view.tree();
    f::find(tree, Role::Paragraph, "1 2 3 4    Chats … Config".as_bytes());
    let mut prev = f::index(tree, f::find(tree, Role::Heading { level: 1 }, b"Keys").id);
    for head in [b"Moving".as_slice(), b"Tabs", b"On a chat", b"The box"] {
        let row = f::find(tree, Role::Paragraph, head);
        let next = f::index(tree, row.id);
        assert!(prev < next);
        prev = next;
    }
}

fn painted(tree: &skein_ui::Tree, style: skein_ui::Style) -> usize {
    let mut count = 0_usize;
    for node in tree.nodes() {
        if node.styles.as_slice() == [style] {
            count = count.saturating_add(1);
        }
    }
    count
}
