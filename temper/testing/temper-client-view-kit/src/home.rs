use super as f;
use jig_client::contract as c;
use skein_lib::{List, Queue, Token};
use temper_client_domain::{self as d, Address};
use temper_client_protocol_wire::{self as wire, v1 as w};

#[must_use]
pub fn home_limits() -> d::Limits {
    let mut limits = f::domain_limits();
    // Home, stock ways, goal presence, Goals, standing Needs, trials and a running trial task (client/pages/README.md).
    limits.client.domain.handles = 24;
    limits.client.domain.watches = 22;
    limits.client.domain.reads = 16;
    limits.client.domain.rows = 8;
    limits
}

pub fn drive(root: &mut d::Domain, event: d::Event) -> Queue<d::Request> {
    let mut out = Queue::uncapped();
    d::step(root, &skein_lib::Env { now: skein_lib::Time::ZERO, wall: f::NOW, limits: home_limits() }, event, &mut out);
    out
}

pub fn deliver(root: &mut d::Domain, watch: Token, value: c::Delivery) {
    drive(
        root,
        d::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Watched { watch, event: c::WatchEvent::Delivered(value) },
            },
        },
    );
}

pub struct NeedsFixture<'a> {
    pub objects: &'a [c::ObjectKey],
    pub delivered: bool,
    pub decided: bool,
}

pub struct ChatFixture {
    pub live: c::Tasks,
    pub ended: c::TaskPage,
}

pub struct StatusFixture {
    pub document: Option<w::ProjectStatus>,
    pub changes: Option<w::ChangesPanel>,
    pub answered: bool,
    pub goals: bool,
    pub shown: bool,
    pub goal_rows: Option<ChatFixture>,
    pub decisions: Option<List<w::Decision>>,
}

#[expect(clippy::too_many_arguments, reason = "one fixture delivers Home documents and their public replies together")]
#[must_use]
pub fn home_documents_with_status(
    rows: List<w::ForgeRow>,
    configured: bool,
    chat: bool,
    needs: Option<NeedsFixture<'_>>,
    chats: Option<ChatFixture>,
    dismissed: Option<&[u32]>,
    settings_delivered: bool,
    status: Option<&StatusFixture>,
) -> (d::Domain, Token) {
    let (root, accounts, _) =
        home_documents_with_changes_watch(rows, configured, chat, needs, chats, dismissed, settings_delivered, status);
    (root, accounts)
}

#[must_use]
#[expect(clippy::too_many_arguments, reason = "the same Home fixture, with its changes watch for repeated delivery")]
pub fn home_documents_with_changes_watch(
    rows: List<w::ForgeRow>,
    configured: bool,
    chat: bool,
    needs: Option<NeedsFixture<'_>>,
    chats: Option<ChatFixture>,
    dismissed: Option<&[u32]>,
    settings_delivered: bool,
    status: Option<&StatusFixture>,
) -> (d::Domain, Token, Option<Token>) {
    let (root, accounts, traffic) = home_documents(
        rows,
        configured,
        chat,
        needs,
        chats,
        dismissed,
        settings_delivered,
        status,
        EmptyChanges::Deliver,
    );
    (root, accounts, traffic.changes)
}

#[must_use]
pub fn home_status_entry() -> (d::Domain, Token, Token) {
    let (root, traffic) = settled_project_home(EmptyChanges::Deliver);
    (root, traffic.watch.expect("Home opens status"), traffic.look.expect("Home sends the look"))
}

/// The project's Dashboard, with status, changes and summary still to deliver.
pub struct DashboardEntry {
    pub root: d::Domain,
    pub status: Token,
    pub changes: Token,
    pub work: Token,
    pub needs: Token,
    pub summary: Token,
}

#[must_use]
pub fn home_dashboard_entry() -> DashboardEntry {
    let (root, traffic) = settled_project_home(EmptyChanges::Wait);
    DashboardEntry {
        root,
        status: traffic.watch.expect("Home opens status"),
        changes: traffic.changes.expect("Home opens changes"),
        work: traffic.work.expect("Home opens live work roots"),
        needs: traffic.needs.expect("Home opens needs"),
        summary: traffic.summary.expect("Home opens the project summary"),
    }
}

#[derive(PartialEq, Eq)]
enum EmptyChanges {
    Deliver,
    Wait,
}

fn settled_project_home(empty_changes_delivery: EmptyChanges) -> (d::Domain, StatusTraffic) {
    let (root, _, traffic) = home_documents(
        forge_rows(true),
        true,
        true,
        Some(NeedsFixture { objects: &[], delivered: true, decided: true }),
        None,
        Some(&[]),
        true,
        None,
        empty_changes_delivery,
    );
    (root, traffic)
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one fixture delivers Home documents and their public replies together"
)]
fn home_documents(
    rows: List<w::ForgeRow>,
    configured: bool,
    chat: bool,
    needs: Option<NeedsFixture<'_>>,
    chats: Option<ChatFixture>,
    dismissed: Option<&[u32]>,
    settings_delivered: bool,
    status: Option<&StatusFixture>,
    empty_changes_delivery: EmptyChanges,
) -> (d::Domain, Token, StatusTraffic) {
    let (mut root, me_watch, accounts, _settings, needs_watch) = f::home_root(&home_limits(), rows, dismissed);
    let template_root = f::chat::messaging_root();
    let template_me = template_root.pages().me(template_root.client()).unwrap();
    let mut me = root.pages().me(root.client()).unwrap().clone();
    let member = me.projects.get_mut(0).unwrap();
    member.role = c::HeldRole::Owner;
    member.templates = f::asking_me(template_me.clone()).projects.get(0).unwrap().templates.clone();
    if status.is_some_and(|fixture| fixture.goals) {
        let mut goal = member.templates.get(0).unwrap().clone();
        goal.number = jig_client::shapes::GOAL;
        goal.tracked = Some(1);
        let mut templates = List::uncapped();
        for template in &member.templates {
            templates.push(template.clone()).unwrap();
        }
        templates.push(goal).unwrap();
        member.templates = templates;
    }
    member.models = List::with_capacity(1);
    member
        .models
        .push(c::MeModel {
            new_until: None,
            number: 1,
            source: jig_client::contract::ModelSource::Stock,
            estimated: false,
            effort: None,
            shown: None,
            accounts: List::with_capacity(0),
            picker: true,
            name: c::Text::new(b"gpt-6-luna".as_slice().into(), 32).unwrap(),
            provider: Some(17),
            description: None,
            prices: c::ModelPrices { input: 0, cached: 0, cache_write: None, output: 0, unit: 1 },
            window: 200_000,
            output: 16_384,
            efforts: List::with_capacity(0),
            speeds: List::with_capacity(0),
            speed: None,
        })
        .unwrap();
    let mut out = drive(
        &mut root,
        d::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Watched {
                    watch: me_watch,
                    event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me))),
                },
            },
        },
    );
    let mut entered =
        drive(&mut root, d::Event::Went { place: d::Place::Address(Address::Home { project: f::PROJECT }) });
    while let Some(request) = entered.pop() {
        out.push(request);
    }
    let mut delivered = drive(
        &mut root,
        d::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Watched {
                    watch: needs_watch,
                    event: c::WatchEvent::Delivered(c::Delivery::Inbox(Box::new(
                        temper_fixtures::client_documents::inbox(
                            List::with_capacity(0),
                            0,
                            c::Count { value: 0, limited: false },
                            0,
                            false,
                        ),
                    ))),
                },
            },
        },
    );
    while let Some(request) = delivered.pop() {
        out.push(request);
    }
    let mut live = None;
    for request in &out {
        if let d::Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: jig_client::Down::Open { watch, subject: jig_client::Watchable::Jig(subject), .. },
                },
        } = request
        {
            match subject {
                c::Subject::Tasks { query, .. } if query.tracked != Some(true) && query.phase.is_none() => {
                    live = Some(*watch);
                }
                c::Subject::Tasks { .. }
                | c::Subject::Settings
                | c::Subject::Me
                | c::Subject::Task { .. }
                | c::Subject::Tree { .. }
                | c::Subject::Chips { .. }
                | c::Subject::Inbox { .. }
                | c::Subject::Run { .. }
                | c::Subject::Deployment
                | c::Subject::Terminal { .. }
                | c::Subject::Summary { .. }
                | c::Subject::Accounts => {}
            }
        }
    }
    if settings_delivered {
        let watch = ways_watch(&out).expect("Home opens the project's ways");
        let mut panel = starter_ways(configured);
        panel.offered = List::from_boxed(Box::new([
            w::WayRow {
                name: b"change".as_slice().into(),
                headline: b"Land a change".as_slice().into(),
                line: None,
                exit: None,
                takes: List::with_capacity(0),
                path: None,
                faults: List::with_capacity(0),
            },
            w::WayRow {
                name: b"goal".as_slice().into(),
                headline: b"Run a goal".as_slice().into(),
                line: None,
                exit: None,
                takes: List::with_capacity(0),
                path: None,
                faults: List::with_capacity(0),
            },
        ]));
        deliver_ways(&mut root, watch, &panel);
    }
    let mut rows = List::with_capacity(1);
    if chat {
        rows.push(super::chats::line()).unwrap();
    }
    let mut refreshed = drive(
        &mut root,
        d::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Watched {
                    watch: live.expect("Home chats"),
                    event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(
                        chats
                            .as_ref()
                            .map_or(c::Tasks { live_tail: None, ended_mark: 0, rows, more: false }, |chats| {
                                chats.live.clone()
                            }),
                    ))),
                },
            },
        },
    );
    while let Some(request) = refreshed.pop() {
        out.push(request);
    }
    let traffic =
        settle_home_traffic(&mut root, &mut out, needs.as_ref(), chats.as_ref(), status, empty_changes_delivery);
    (root, accounts, traffic)
}

#[must_use]
pub fn ways_watch(out: &Queue<d::Request>) -> Option<Token> {
    let ways = d::pages::project_ways::watch(f::PROJECT, &home_limits().forge).unwrap();
    out.iter().find_map(|request| {
        if let d::Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Open { watch, subject, .. } },
        } = request
            && *subject == ways
        {
            Some(*watch)
        } else {
            None
        }
    })
}

#[must_use]
pub fn starter_ways(own_ways: bool) -> w::WaysPanel {
    w::WaysPanel {
        project: f::PROJECT,
        own: w::BranchPath {
            branch: b"main".as_slice().into(),
            repository: None,
            stops: List::from_boxed(Box::new([w::Stop {
                actor: w::Actor::Bar,
                step: w::PathStep::Merge,
                words: b"main".as_slice().into(),
                needed: false,
                over: Box::default(),
                opens: w::Opens::Nothing,
                card: w::Card { who: Box::default(), name: Box::default(), facts: List::with_capacity(0), line: None },
            }])),
            gathered: None,
        },
        rules: w::PathRules { rows: List::with_capacity(0), note: Box::default() },
        may_change: false,
        files: List::with_capacity(0),
        offered: List::with_capacity(0),
        gallery: List::with_capacity(0),
        writing: None,
        own_ways,
        written_default: None,
        classes: None,
    }
}

pub fn deliver_ways(root: &mut d::Domain, watch: Token, panel: &w::WaysPanel) {
    drive(
        root,
        d::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::FamilyDelivered {
                    watch,
                    record: jig_client::Family {
                        family: wire::FORGE,
                        version: wire::CLIENT_VERSION,
                        bytes: wire::ways_panel(panel),
                    },
                    digest: [0; 32],
                },
            },
        },
    );
}

pub fn read_done(root: &mut d::Domain, read: Token, value: c::ReadValue) -> Queue<d::Request> {
    drive(
        root,
        d::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::ReadDone { read, result: jig_client::Readout::Jig(c::ReadResult::Value(value)) },
            },
        },
    )
}

#[must_use]
pub fn home_need_page(object: c::ObjectKey) -> c::ReadValue {
    let mut task = f::task::document();
    task.chip.title = f::task::document_words(b"Add a README");
    match object {
        c::ObjectKey::Words { task, message } => c::ReadValue::Words(Box::new(c::Words {
            task,
            message,
            addressed: task,
            at: skein_lib::Wall::EPOCH,
            from: c::Requester::Task(task),
            words: f::task::document_words(b"Words"),
        })),
        c::ObjectKey::Question { task: number, message } => {
            task.chip.task = number;
            if message == 7 {
                task.chip.title = f::task::document_words(b"");
            }
            c::ReadValue::Question(Box::new(c::Question {
                task: task.chip,
                from: None,
                message,
                words: c::DocumentText::complete(
                    c::Text::new((if message == 8 { HOME_QUESTION } else { b"Which license?" }).into(), 4096).unwrap(),
                ),
                since: skein_lib::Wall::EPOCH,
                acts: {
                    let mut acts = List::with_capacity(1);
                    acts.push(c::Offered { act: c::ActKind::Answer, admission: c::Admission::Allowed, effect: None })
                        .unwrap();
                    acts
                },
                ending: None,
            }))
        }
        c::ObjectKey::PersonTask(_) => c::ReadValue::PersonTask(Box::new(c::PersonTask {
            task: task.chip,
            revision: task.spec_revision,
            requester: task.requester,
            spec: task.spec,
            address: c::PersonAddress::Party(73),
            taken_by: None,
            since: Some(skein_lib::Wall::EPOCH),
            stall: None,
            deadline: None,
            contract: task.result_contract,
            results: List::with_capacity(0),
            cut: false,
            acts: List::with_capacity(0),
        })),
        c::ObjectKey::Escalation(number) => {
            let held = f::task::held_root();
            let mut task = held.pages().task().unwrap().document(held.client()).unwrap().clone();
            task.chip.task = number;
            task.chip.title = f::task::document_words(b"Add a README");
            if number == 10 {
                task.hold.as_mut().unwrap().reason = c::HoldCategory::Budget;
                task.budget.numbers.spent = 31;
                task.budget.numbers.budget = 40;
            }
            let mut acts = List::with_capacity(2);
            for act in [c::ActKind::Release, c::ActKind::LeaveHeld] {
                acts.push(c::Offered { act, admission: c::Admission::Allowed, effect: None }).unwrap();
            }
            c::ReadValue::Escalation(Box::new(c::Escalation { task: Box::new(task), acts }))
        }
        c::ObjectKey::Proposal(_) => super::cards::batch_proposal(),
        c::ObjectKey::Task(_) | c::ObjectKey::Result(_) | c::ObjectKey::Note { .. } => {
            c::ReadValue::Task(Box::new(task))
        }
    }
}

/// A watch row with the same card document its object's read would return.
#[must_use]
pub fn need_row(object: c::ObjectKey, value: c::ReadValue) -> c::InboxEntry {
    let mut row = temper_fixtures::client_documents::entry(object, f::PROJECT, 1, f::NOW, None);
    row.parts = List::from_boxed(Box::new([c::RowPart::Nothing]));
    row.card = Some(match value {
        c::ReadValue::Question(card) => c::Card::Question(card),
        c::ReadValue::Proposal(card) => c::Card::Proposal(card),
        c::ReadValue::Escalation(card) => c::Card::Escalation(card),
        c::ReadValue::PersonTask(card) => c::Card::PersonTask(card),
        c::ReadValue::Result(card) => c::Card::Result(card),
        other => panic!("not an inbox card: {other:?}"),
    });
    row
}

pub fn settle_home(
    root: &mut d::Domain,
    out: &mut Queue<d::Request>,
    needs: Option<&NeedsFixture<'_>>,
    chats: Option<&ChatFixture>,
    status: Option<&StatusFixture>,
) {
    settle_home_traffic(root, out, needs, chats, status, EmptyChanges::Deliver);
}

#[derive(Default)]
struct StatusTraffic {
    summary: Option<Token>,
    needs: Option<Token>,
    changes: Option<Token>,
    work: Option<Token>,
    watch: Option<Token>,
    look: Option<Token>,
}

/// A project with no queued or landed changes held by its watch.
#[must_use]
pub fn empty_changes() -> w::ChangesPanel {
    w::ChangesPanel {
        project: f::PROJECT,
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

pub fn deliver_changes(root: &mut d::Domain, watch: Token, changes: &w::ChangesPanel) -> Queue<d::Request> {
    let bytes = wire::changes_panel(changes);
    let digest = skein_lib::sha256::digest(&bytes);
    drive(
        root,
        d::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::FamilyDelivered {
                    watch,
                    record: jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
                    digest,
                },
            },
        },
    )
}

pub fn deliver_status(root: &mut d::Domain, watch: Token, status: &w::ProjectStatus) -> Queue<d::Request> {
    drive(
        root,
        d::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::FamilyDelivered {
                    watch,
                    record: jig_client::Family {
                        family: wire::FORGE,
                        version: wire::CLIENT_VERSION,
                        bytes: wire::project_status(status),
                    },
                    digest: [0; 32],
                },
            },
        },
    )
}

pub fn answer_status_look(root: &mut d::Domain, attempt: Token) -> Queue<d::Request> {
    drive(
        root,
        d::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Answer {
                    attempt,
                    envelope: skein_lib::RequestEnvelope::Final,
                    why: None,
                    answer: Some(jig_client::Answered::Family(jig_client::Family {
                        family: wire::FORGE,
                        version: wire::CLIENT_VERSION,
                        bytes: wire::answer(&w::Answer { outcome: w::Outcome::Looked }),
                    })),
                },
            },
        },
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "test fixtures and assertions inspect semantic nodes and public event deliveries"
)]
fn settle_home_traffic(
    root: &mut d::Domain,
    out: &mut Queue<d::Request>,
    needs: Option<&NeedsFixture<'_>>,
    chats: Option<&ChatFixture>,
    status: Option<&StatusFixture>,
    empty_changes_delivery: EmptyChanges,
) -> StatusTraffic {
    let mut traffic = StatusTraffic::default();
    while let Some(request) = out.pop() {
        let d::Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request else { continue };
        let mut more = match down {
            jig_client::Down::Open { watch, subject, .. }
                if status.and_then(|s| s.decisions.as_ref()).is_none()
                    && needs.is_some_and(|n| n.decided)
                    && Some(&subject) == d::forge::decided::watch(f::PROJECT, &home_limits().forge).as_ref() =>
            {
                drive(
                    root,
                    d::Event::Client {
                        event: jig_client::Event::Up {
                            up: jig_client::Up::FamilyDelivered {
                                watch,
                                record: jig_client::Family {
                                    family: wire::FORGE,
                                    version: wire::CLIENT_VERSION,
                                    bytes: wire::decisions(&w::Decisions {
                                        project: f::PROJECT,
                                        rows: List::with_capacity(0),
                                        asked: List::with_capacity(0),
                                        cut: false,
                                    }),
                                },
                                digest: [0; 32],
                            },
                        },
                    },
                )
            }
            jig_client::Down::Open { watch, subject, .. }
                if let Some(rows) = status.and_then(|s| s.decisions.as_ref())
                    && Some(&subject) == d::forge::decided::watch(f::PROJECT, &home_limits().forge).as_ref() =>
            {
                let bytes = wire::decisions(&w::Decisions {
                    project: f::PROJECT,
                    rows: rows.clone(),
                    asked: List::with_capacity(0),
                    cut: false,
                });
                drive(
                    root,
                    d::Event::Client {
                        event: jig_client::Event::Up {
                            up: jig_client::Up::FamilyDelivered {
                                watch,
                                record: jig_client::Family {
                                    family: wire::FORGE,
                                    version: wire::CLIENT_VERSION,
                                    bytes,
                                },
                                digest: [0; 32],
                            },
                        },
                    },
                )
            }

            jig_client::Down::Open { watch, subject, .. }
                if Some(&subject) == d::forge::status::watch(f::PROJECT, &home_limits().forge).as_ref() =>
            {
                traffic.watch = Some(watch);
                let Some(document) = status.and_then(|status| status.document.as_ref()) else { continue };
                deliver_status(root, watch, document)
            }
            jig_client::Down::Open { watch, subject, .. }
                if Some(&subject) == d::forge::changes::watch(f::PROJECT, &home_limits().forge).as_ref() =>
            {
                traffic.changes = Some(watch);
                match status.and_then(|s| s.changes.as_ref()) {
                    Some(changes) => deliver_changes(root, watch, changes),
                    None if empty_changes_delivery == EmptyChanges::Deliver => {
                        deliver_changes(root, watch, &empty_changes())
                    }
                    None => continue,
                }
            }
            jig_client::Down::Send { attempt, request, .. }
                if Some(&request) == d::forge::status::ask(f::PROJECT, &home_limits().forge).as_ref() =>
            {
                traffic.look = Some(attempt);
                if !status.is_some_and(|status| status.answered) {
                    continue;
                }
                answer_status_look(root, attempt)
            }
            jig_client::Down::Open { watch, subject, .. }
                if Some(&subject) == d::pages::project_ways::watch(f::PROJECT, &home_limits().forge).as_ref() =>
            {
                let ways = temper_fixtures::client_documents::offered_ways(f::PROJECT, &[b"goal", b"change"]);
                drive(
                    root,
                    d::Event::Client {
                        event: jig_client::Event::Up {
                            up: jig_client::Up::FamilyDelivered {
                                watch,
                                record: jig_client::Family {
                                    family: wire::FORGE,
                                    version: wire::CLIENT_VERSION,
                                    bytes: wire::ways_panel(&ways),
                                },
                                digest: [0; 32],
                            },
                        },
                    },
                )
            }
            jig_client::Down::Open {
                watch,
                subject: jig_client::Watchable::Jig(c::Subject::Tasks { query, .. }),
                ..
            } if query.work_roots => {
                traffic.work = Some(watch);
                let mut rows = List::uncapped();
                if let Some(goals) = status.and_then(|fixture| fixture.goal_rows.as_ref()) {
                    for row in &goals.live.rows {
                        if row.recipes.is_some() && row.work == row.chip.task {
                            rows.push(row.clone()).expect("fixture roots");
                        }
                    }
                }
                drive(
                    root,
                    d::Event::Client {
                        event: jig_client::Event::Up {
                            up: jig_client::Up::Watched {
                                watch,
                                event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(c::Tasks {
                                    rows,
                                    more: false,
                                    ended_mark: 0,
                                    live_tail: None,
                                }))),
                            },
                        },
                    },
                )
            }
            jig_client::Down::Open {
                watch,
                subject: jig_client::Watchable::Jig(c::Subject::Tasks { query, .. }),
                ..
            } if query.tracked == Some(true) => {
                if let Some(goals) = status.and_then(|fixture| fixture.goal_rows.as_ref()) {
                    let mut more = drive(
                        root,
                        d::Event::Client {
                            event: jig_client::Event::Up {
                                up: jig_client::Up::Watched {
                                    watch,
                                    event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(goals.live.clone()))),
                                },
                            },
                        },
                    );
                    while let Some(request) = more.pop() {
                        out.push(request);
                    }
                    continue;
                }
                let mut rows = List::uncapped();
                if status.is_some_and(|fixture| fixture.goals) {
                    let mut goal = super::chats::line();
                    goal.tracked = Some(1);
                    goal.parts = List::from_boxed(Box::new([temper_fixtures::client_documents::goal_part(
                        Some((b"A goal report.", f::NOW)),
                        None,
                    )]));
                    rows.push(goal).unwrap();
                }
                drive(
                    root,
                    d::Event::Client {
                        event: jig_client::Event::Up {
                            up: jig_client::Up::Watched {
                                watch,
                                event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(c::Tasks {
                                    live_tail: None,
                                    ended_mark: 0,
                                    rows,
                                    more: false,
                                }))),
                            },
                        },
                    },
                )
            }

            jig_client::Down::Open {
                watch,
                subject: jig_client::Watchable::Jig(c::Subject::Summary { project: f::PROJECT }),
                ..
            } => {
                traffic.summary = Some(watch);
                continue;
            }
            jig_client::Down::Open {
                watch,
                subject: jig_client::Watchable::Jig(c::Subject::Inbox { project: Some(f::PROJECT), window, .. }),
                ..
            } if needs.is_some_and(|needs| needs.delivered) => {
                traffic.needs = Some(watch);
                let needs = needs.unwrap();
                let mut rows = List::with_capacity(window);
                for object in needs.objects.iter().take(usize::try_from(window).unwrap()) {
                    rows.push(need_row(*object, home_need_page(*object))).unwrap();
                }
                let total = u32::try_from(needs.objects.len()).unwrap();
                let more = total > rows.len();
                let mut value = temper_fixtures::client_documents::inbox(
                    rows,
                    total,
                    c::Count { value: 0, limited: false },
                    0,
                    more,
                );
                if let Some(row) = value.needs.get(0)
                    && status.is_some_and(|fixture| fixture.goals)
                {
                    value.selection = Some(List::from_boxed(Box::new([c::InboxSelection {
                        cursor: row.cursor,
                        goals: List::from_boxed(Box::new([9])),
                    }])));
                }
                drive(
                    root,
                    d::Event::Client {
                        event: jig_client::Event::Up {
                            up: jig_client::Up::Watched {
                                watch,
                                event: c::WatchEvent::Delivered(c::Delivery::Inbox(Box::new(value))),
                            },
                        },
                    },
                )
            }
            jig_client::Down::Read { read, what: jig_client::Readable::Jig(c::Read::Inbox { group, .. }) } => {
                if let Address::Home { .. } = root.pages().address() {
                    panic!("project Home reads no inbox page");
                }
                let Some(needs) = needs else { continue };
                let mut rows = List::with_capacity(u32::try_from(needs.objects.len()).unwrap());
                if group == c::InboxReadGroup::Needs {
                    for object in needs.objects {
                        rows.push(temper_fixtures::client_documents::entry(*object, f::PROJECT, 1, f::NOW, None))
                            .unwrap();
                    }
                }
                read_done(
                    root,
                    read,
                    c::ReadValue::Inbox(Box::new(c::InboxPage {
                        rows,
                        cut: false,
                        before: None,
                        after: None,
                        selection: None,
                    })),
                )
            }
            jig_client::Down::Read { read, what: jig_client::Readable::Jig(c::Read::Question { task, message }) }
                if needs.is_some_and(|needs| needs.delivered) =>
            {
                read_done(root, read, home_need_page(c::ObjectKey::Question { task, message }))
            }
            jig_client::Down::Read { read, what: jig_client::Readable::Jig(c::Read::Tasks { query, .. }) }
                if query.tracked == Some(true) && status.and_then(|fixture| fixture.goal_rows.as_ref()).is_some() =>
            {
                read_done(
                    root,
                    read,
                    c::ReadValue::Tasks(Box::new(status.unwrap().goal_rows.as_ref().unwrap().ended.clone())),
                )
            }
            jig_client::Down::Read { what: jig_client::Readable::Jig(c::Read::Notes { .. }), .. }
                if status.is_some_and(|fixture| fixture.goals) =>
            {
                panic!("Home goal rows read no report notes")
            }
            jig_client::Down::Read { read, what: jig_client::Readable::Jig(c::Read::Tasks { .. }) } => read_done(
                root,
                read,
                c::ReadValue::Tasks(Box::new(chats.map_or(
                    c::TaskPage {
                        ended_mark: 0,
                        live: List::with_capacity(0),
                        live_after: None,
                        ended: c::EndedGroup::Rows { rows: List::with_capacity(0), after: None, cut: false },
                    },
                    |chats| chats.ended.clone(),
                ))),
            ),
            jig_client::Down::Open { watch, subject: jig_client::Watchable::Jig(c::Subject::Tasks { .. }), .. }
                if chats.is_some() =>
            {
                drive(
                    root,
                    d::Event::Client {
                        event: jig_client::Event::Up {
                            up: jig_client::Up::Watched {
                                watch,
                                event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(chats.map_or(
                                    c::Tasks {
                                        live_tail: None,
                                        ended_mark: 0,
                                        rows: List::with_capacity(0),
                                        more: false,
                                    },
                                    |chats| chats.live.clone(),
                                )))),
                            },
                        },
                    },
                )
            }
            jig_client::Down::Close { watch } => drive(
                root,
                d::Event::Client {
                    event: jig_client::Event::Up { up: jig_client::Up::WatchEnded { watch, end: c::WatchEnd::Closed } },
                },
            ),
            jig_client::Down::Save { .. }
            | jig_client::Down::Erase { .. }
            | jig_client::Down::Send { .. }
            | jig_client::Down::Open { .. }
            | jig_client::Down::Continue { .. }
            | jig_client::Down::Read { .. } => continue,
        };
        while let Some(request) = more.pop() {
            out.push(request);
        }
    }
    traffic
}

#[must_use]
pub fn forge_rows(in_project: bool) -> List<w::ForgeRow> {
    let mut rows = super::connect_forge::first_rows(super::connect_forge::connected(), super::connect_forge::made());
    if in_project {
        let mut parts = rows.get(0).unwrap().clone();
        parts.repositories = List::with_capacity(1);
        parts
            .repositories
            .push(w::Adoption {
                owner: b"work".as_slice().into(),
                name: b"hello".as_slice().into(),
                project: f::PROJECT,
                landing: Some(b"main".as_slice().into()),
            })
            .unwrap();
        *rows.get_mut(0).unwrap() = parts;
    }
    rows
}

pub const STATUS_NOW: u64 = 345_600_000_000_000;

pub const STATUS_MINUTE: u64 = 60_000_000_000;

#[must_use]
pub fn status_parts() -> w::ProjectStatus {
    w::ProjectStatus {
        project: f::PROJECT,
        landed: 3,
        main: 3,
        last_landed: Some(STATUS_NOW - 6 * STATUS_MINUTE),
        last_main: Some(STATUS_NOW - 6 * STATUS_MINUTE),
        read: None,
        read_main: 0,
        writing: false,
        recent_main: List::with_capacity(0),
        writing_since: None,
        brief_deferred: false,
        brief: None,
        previous: Some(STATUS_NOW - 9 * 60 * STATUS_MINUTE),
        seen: 1,
        seen_main: 1,
        queued: 3,
        red: false,
        branch: b"main".as_slice().into(),
        unpaid: false,
    }
}

pub const HOME_QUESTION: &[u8] = b"Which license?\n\nThe README needs a license.\n\nSaw: No license file.\nChoice: MIT (recommended)\nChoice: Apache";

#[must_use]
pub fn decisions_fixture(count: u32) -> List<w::Decision> {
    let mut rows = List::with_capacity(count);
    for number in 1..=count {
        rows.push(w::Decision {
            goal: None,
            goal_title: None,
            number,
            task: 99,
            at: STATUS_NOW - 55 * STATUS_MINUTE,
            question: b"Fix in the store or serve?".as_slice().into(),
            took: b"In serve".as_slice().into(),
            why: b"The store changes a record.".as_slice().into(),
            overturned: false,
            reach: w::Reach {
                kind: w::ReachKind::Wording,
                class: w::ReachClass::Decide,
                reason: w::ReachReason::Kind,
                under: 0,
                sets: 0,
                matched: 0,
                dial: w::ReachDial::AsSet,
                words: Box::default(),
            },
            facts: Some(w::DecidedTask { title: b"welcome-stall".as_slice().into(), milestone: None, ended: None }),
            answered: None,
        })
        .unwrap();
    }
    rows
}

#[must_use]
pub fn decided_home(
    rows: List<w::Decision>,
    beginning: bool,
    objects: &[c::ObjectKey],
    parts: w::ProjectStatus,
) -> d::Domain {
    decided_home_with_needs(rows, beginning, NeedsFixture { objects, delivered: true, decided: true }, parts)
}

#[must_use]
pub fn decided_home_with_needs(
    rows: List<w::Decision>,
    beginning: bool,
    needs: NeedsFixture<'_>,
    parts: w::ProjectStatus,
) -> d::Domain {
    let fixture = StatusFixture {
        document: Some(parts),
        changes: None,
        answered: true,
        goals: false,
        shown: false,
        goal_rows: None,
        decisions: Some(rows),
    };
    home_documents_with_status(
        forge_rows(true),
        !beginning,
        !beginning,
        Some(needs),
        None,
        Some(&[]),
        true,
        Some(&fixture),
    )
    .0
}

#[must_use]
pub fn default_decided(rows: List<w::Decision>) -> d::Domain {
    decided_home(rows, false, &[], status_parts())
}

pub fn overturn_drive(root: &mut d::Domain, event: d::Event) -> Queue<d::Request> {
    let mut limits = home_limits();
    limits.client.domain.text = 512;
    let mut out = Queue::uncapped();
    d::step(
        root,
        &skein_lib::Env { now: skein_lib::Time::ZERO, wall: skein_lib::Wall::from_nanos(STATUS_NOW), limits },
        event,
        &mut out,
    );
    out
}

#[must_use]
pub fn overturn_attempt(out: &Queue<d::Request>) -> Token {
    for request in out {
        if let d::Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Send { attempt, .. } },
        } = request
        {
            return *attempt;
        }
    }
    panic!("overturn attempt")
}

#[must_use]
pub fn overturn_answer(outcome: w::Outcome, message: Option<c::Answer>) -> d::Domain {
    let mut root = default_decided(decisions_fixture(2));
    overturn_drive(
        &mut root,
        d::Event::Client {
            event: jig_client::Event::Up { up: jig_client::Up::FamilyServed { family: wire::FORGE, served: true } },
        },
    );
    let out = overturn_drive(
        &mut root,
        d::Event::Act {
            action: d::Action::Pages(d::pages::Act::Decided(d::pages::decided::Act::Overturn {
                project: f::PROJECT,
                number: 1,
            })),
        },
    );
    let attempt = overturn_attempt(&out);
    let out = overturn_drive(
        &mut root,
        d::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Answer {
                    attempt,
                    envelope: skein_lib::RequestEnvelope::Final,
                    why: None,
                    answer: Some(jig_client::Answered::Family(jig_client::Family {
                        family: wire::FORGE,
                        version: wire::CLIENT_VERSION,
                        bytes: wire::answer(&w::Answer { outcome }),
                    })),
                },
            },
        },
    );
    if let Some(answer) = message {
        let attempt = overturn_attempt(&out);
        overturn_drive(
            &mut root,
            d::Event::Client {
                event: jig_client::Event::Up {
                    up: jig_client::Up::Answer {
                        attempt,
                        envelope: skein_lib::RequestEnvelope::Final,
                        why: None,
                        answer: Some(jig_client::Answered::Jig(answer)),
                    },
                },
            },
        );
    }
    root
}
