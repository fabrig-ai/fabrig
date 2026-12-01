//! Chat entries and hand-written frames (temper/docs/design/client/tui/pages/README.md and temper/docs/design/client/tui/theme.md).
use super::{fixtures as f, goldens, printed as p};
use crate::{
    Scheme, Told, Tui, look,
    view::{
        self,
        chat::{self, Chat, Entry, Piece},
        foot, printed,
    },
};
use jig_client::{Down, UnlinkedRequest, contract as c};
use skein_lib::{Duration, Env, List, Queue, Time, Wall};
use skein_ui::{Role, Style};
use temper_client_domain::pages::chat::Shown;
use temper_client_domain::{self as d, Address, Domain, Event};
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_client_view_parts::shared;

const TASK: u64 = 2;
const DELEGATE: u64 = 7;
const ATTEMPT: u64 = 44;
const SIX_SECONDS: Wall = Wall::from_nanos(6_000_000_000);
const REQUEST: &[u8] = b"What landed overnight?";
const CARD_TITLE: &[u8] =
    b"Should README.md hold just \"hello world\", or keep its \"# hello\" heading with \"hello world\" below it?";
const ANSWER: &[u8] = b"Three changes landed between 22:10 and 06:40:\n\n1. csv-export: the report's columns, the first of its three tasks.\n2. csv-export: the export button on the report page.\n3. fix-login: a session no longer ends when the forge restarts.\n\ncsv-export's last task waits on you: whether the file separates its\nvalues with a comma or a";
const COMMITTED: &[u8] = b"Three changes landed between 22:10 and 06:40:\n\n1. csv-export: the report's columns, the first of its three tasks.\n2. csv-export: the export button on the report page.\n3. fix-login: a session no longer ends when the forge restarts.\n\ncsv-export's last task waits on you: whether the file separates its\nvalues with a comma or a semicolon. Most spreadsheets expect a comma.";

fn text(bytes: &[u8]) -> c::Text {
    c::Text::new(bytes.into(), chat_limits().client.domain.long_text).unwrap()
}
fn line(position: u64, activity: c::Activity) -> c::DecodedActivityLine {
    c::DecodedActivityLine {
        source: Box::new(c::ActivityLine { task: TASK, position, at: Wall::EPOCH, line: activity }),
        decoded: None,
    }
}
fn words(by: c::Requester, bytes: &[u8]) -> c::DecodedActivityLine {
    line(1, c::Activity::Words { message: 1, by, kind: c::MessageKind::Words, words: text(bytes) })
}
fn call(number: u64, tool: &[u8], input: &[u8], failed: bool) -> c::Block {
    c::Block::Call(c::Call {
        number,
        tool: text(tool),
        input: text(input),
        outcome: Some(text(b"denied\nprivate details")),
        failed,
        answer: None,
        objects: List::with_capacity(0),
        parts: List::with_capacity(0),
    })
}
fn turn(blocks: &[c::Block]) -> c::DecodedActivityLine {
    let mut turn = jig_client_protocol_link::translate::pages::activity_page(
        jig_client_test_records::decoded_activity_record(),
        &link(),
    )
    .unwrap()
    .rows
    .swap_remove(0)
    .unwrap()
    .decoded
    .unwrap();
    let c::TurnRead::Decoded(ref mut value) = turn.turn else { unreachable!() };
    value.messages = List::from_boxed(Box::new([c::Message {
        speaker: c::Speaker::Assistant,
        blocks: List::from_boxed(blocks.into()),
    }]));
    turn.task = TASK;
    turn.name = c::TurnName { attempt: ATTEMPT, number: 1 };
    turn.at = SIX_SECONDS;
    let mut row = line(1, c::Activity::Turn { reply: 1, attempt: ATTEMPT, turn: 1, read: None });
    row.source.at = SIX_SECONDS;
    row.decoded = Some(turn);
    row
}
fn chat_limits() -> d::Limits {
    let mut limits = f::limits();
    // The run watch carries the task address in its bounded raw input.
    limits.client.domain.text = 64;
    limits.client.domain.long_text = 2048;
    limits.client.domain.turn_text = 2048;
    limits
}
pub(super) fn chat_event(root: &mut Domain, event: Event) -> Queue<d::Request> {
    let mut out = Queue::uncapped();
    d::step(root, &Env { now: Time::ZERO, wall: f::NOW, limits: chat_limits() }, event, &mut out);
    out
}
fn link() -> jig_client_protocol_link::Limits {
    jig_client_protocol_link::Limits::new(chat_limits().client.domain, 8).unwrap()
}
fn task() -> c::Task {
    let mut task =
        jig_client_protocol_link::translate::documents::task(jig_client_test_records::task_record(), &link()).unwrap();
    task.project = 1;
    task.chip.task = TASK;
    task.chip.title = c::DocumentText::complete(text(REQUEST));
    task.chip.executor = c::ChipExecutor::Agent { charter: 1 };
    task.chip.details.phase = c::ChipPhase::Active(c::RunStage::Running { attempt: ATTEMPT });
    task.chip.phase = c::Phase::Active;
    task.chip.details.details.live_delegates = 0;
    task.requester = c::Requester::Person(73);
    task.result = None;
    task.run_wait = None;
    task.waits_on = c::WaitsOn::Nothing;
    task.delegates.clear();
    task.proposals.clear();
    task.flags.conversation = true;
    task.activity = 1;
    task.spec.specification.words = c::DocumentText::complete(text(REQUEST));
    task
}
fn cancelled_task() -> c::Task {
    let mut task = task();
    task.chip.details.phase = c::ChipPhase::Ended;
    task.chip.phase = c::Phase::Cancelled;
    task.result = Some(c::TaskResult::Ending(Box::new(c::ChipEnding::Cancelled {
        reason: c::DocumentText::complete(text(b"closed")),
        result: None,
        by: c::Requester::Person(73),
        at: Wall::EPOCH,
    })));
    task
}
#[expect(clippy::struct_excessive_bools, reason = "fixture flags independently supply chat, prompt and document facts")]
struct Input {
    proposal: bool,
    talk: bool,
    now: bool,
    weekly: bool,
    task: Option<Box<c::Task>>,
    rows: Box<[c::DecodedActivityLine]>,
    writing: Option<&'static [u8]>,
    current: Option<jig_client_protocol_wire::CurrentCall>,
    working: bool,
    older: bool,
    shown: Option<Shown>,
    question: bool,
    session: bool,
    asking: bool,
    draft: bool,
    body: Option<&'static [u8]>,
    draft_title: Option<&'static [u8]>,
    goal: Option<bool>,
}
impl Input {
    fn empty() -> Self {
        Self {
            proposal: false,
            talk: false,
            now: false,
            weekly: true,
            task: None,
            rows: Box::default(),
            writing: None,
            current: None,
            working: false,
            older: false,
            shown: None,
            question: false,
            session: false,
            asking: false,
            draft: false,
            body: None,
            draft_title: None,
            goal: None,
        }
    }
}
fn current_call(tool: &[u8], input: &[u8], began: Option<Wall>) -> jig_client_protocol_wire::CurrentCall {
    let mut call = jig_client_test_records::current_call_record();
    call.tool = tool.into();
    call.input = input.into();
    if let Some(began) = began {
        call.began = Some(began.as_nanos());
    }
    call
}
fn activity_page(input: &Input, before: Option<c::Cursor>, answered: &mut bool) -> c::ActivityPage {
    let rows = if before.is_some() {
        assert!(input.older && *answered, "only the older fixture continues its first page");
        List::with_capacity(0)
    } else {
        assert!(!*answered, "fixture requested its latest activity page twice");
        *answered = true;
        List::from_boxed(input.rows.clone())
    };
    c::ActivityPage {
        rows,
        cut: false,
        before: if input.older { Some(c::Cursor::new(b"older".as_slice().into(), 32).unwrap()) } else { None },
        after: None,
    }
}
#[expect(clippy::wildcard_enum_match_arm, reason = "the fixture answers its task, activity and run documents alone")]
#[expect(clippy::too_many_lines, reason = "the fixture answers chat and view reads through the root's events")]
#[expect(clippy::manual_map, reason = "the read answer uses an explicit match rather than a closure")]
fn root(input: &Input) -> Domain {
    let mut root = d::unlinked(&chat_limits(), f::SEED);
    chat_event(&mut root, Event::Client { event: jig_client::Event::StartUnlinked { kept: List::with_capacity(0) } });
    chat_event(
        &mut root,
        Event::LookKept { look: d::pages::terminal::Look { terminal: true, ..d::pages::terminal::Look::default() } },
    );
    let mut opened = chat_event(
        &mut root,
        Event::Start {
            address: if input.talk { Address::Talk { project: 1, task: TASK } } else { Address::Chat { task: TASK } },
            kept: List::with_capacity(0),
            with: Some(jig_client::With::Transport),
        },
    );
    chat_event(
        &mut root,
        Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Served { served: true } } },
    );
    let mut out = Queue::uncapped();
    let mut me = f::me(&[b"Hello"]);
    if input.session || input.asking {
        let mut template = super::foot::template(if input.session { 6 } else { 5 });
        template.executor = c::TemplateExecutor::Charter(if input.session { 12 } else { 1 });
        me.projects.get_mut(0).unwrap().templates = List::from_boxed(Box::new([template]));
    }
    let mut replies = chat_event(
        &mut root,
        Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Watched {
                    watch: skein_lib::Token::new(0),
                    event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me))),
                },
            },
        },
    );
    while let Some(reply) = replies.pop() {
        out.push(reply);
    }
    while let Some(request) = opened.pop() {
        out.push(request);
    }
    let mut task = match &input.task {
        Some(task) => task.as_ref().clone(),
        None => task(),
    };
    task.activity = match input.rows.last() {
        Some(row) => row.source.position,
        None => 0,
    };
    if !input.working && task.result.is_none() {
        task.chip.details.phase = c::ChipPhase::Active(c::RunStage::Idle);
        task.waits_on = c::WaitsOn::News;
    }
    if input.session {
        task.chip.executor = c::ChipExecutor::Agent { charter: 12 };
    }
    if input.question {
        task.waits_on =
            c::WaitsOn::Party { whom: c::Whom::Person(73), entries: 1, task: TASK, kind: c::WaitedFor::Question };
    }
    let mut run = jig_client_test_records::run_state_record();
    run.task = TASK;
    run.attempt = Some(ATTEMPT);
    run.committed_turn = 0;
    if let Some(bytes) = input.writing {
        let mut writing = jig_client_test_records::run_text_record();
        writing.attempt = ATTEMPT;
        writing.turn = jig_client_protocol_wire::ProvisionalTurnName { attempt: ATTEMPT, number: 2, retry: 0 };
        writing.from = 0;
        writing.through = u32::try_from(bytes.len()).unwrap();
        writing.text = bytes.into();
        run.writing = Some(writing);
    }
    run.call.clone_from(&input.current);
    let run = jig_client_protocol_link::translate::live::run_state(run, &link()).unwrap();
    let mut activity_answered = false;
    while let Some(request) = out.pop() {
        let up = match request {
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Read { read, what: jig_client::Readable::Jig(c::Read::Proposal { .. }) },
                    },
            } if input.proposal => {
                let mut proposal = jig_client_protocol_link::translate::objects::proposal(
                    jig_client_test_records::pending_proposal_record(),
                    &link(),
                )
                .unwrap();
                proposal.project = 1;
                proposal.reason = c::DocumentText::complete(text(b"Use plain conditions"));
                proposal.acts = List::from_boxed(Box::new([c::Offered {
                    act: c::ActKind::Accept,
                    admission: c::Admission::Allowed,
                    effect: None,
                }]));
                Some(jig_client::Up::ReadDone {
                    read,
                    result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Proposal(Box::new(proposal)))),
                })
            }
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Open { watch, subject: jig_client::Watchable::Family { record, .. }, .. },
                    },
            } if input.talk => {
                let watching = wire::decode_watching(&record.bytes, &w::CEILINGS).unwrap();
                if let w::Watch::Findings(_) = &watching.watch {
                    let holder = w::Holder::Task(w::HolderTask { number: TASK });
                    let owner = w::AreaOwner::Task(w::AreaTask { number: TASK });
                    let areas = List::from_boxed(Box::new([w::AreaRow {
                        name: b"vsr-rs".as_slice().into(),
                        words: b"The port".as_slice().into(),
                        owner: Some(owner.clone()),
                        holder: Some(holder.clone()),
                    }]));
                    let value = w::Findings {
                        project: 1,
                        rows: List::with_capacity(0),
                        areas,
                        triager: if input.weekly { None } else { Some(owner) },
                        holder,
                        cut: false,
                        areas_from: None,
                    };
                    Some(jig_client::Up::FamilyDelivered {
                        watch,
                        record: jig_client::Family {
                            family: wire::FORGE,
                            version: wire::CLIENT_VERSION,
                            bytes: wire::findings(&value),
                        },
                        digest: [0; 32],
                    })
                } else {
                    None
                }
            }
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Read { read, what: jig_client::Readable::Jig(c::Read::Project { .. }) },
                    },
            } if input.talk => {
                let mut project = super::launchpad::team::project();
                if input.weekly {
                    project.current_period = Some(c::PoolLedger {
                        source: c::Funder::Period { project: 1, period: 1 },
                        parent: None,
                        numbers: c::Numbers { budget: 100, spent: 0, spent_below: 0, reserved: 0 },
                        left: 100,
                        began: Some(Wall::EPOCH),
                        next: Some(Wall::from_nanos(604_800_000_000_000)),
                        closed: false,
                    });
                }
                Some(jig_client::Up::ReadDone {
                    read,
                    result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Project(Box::new(project)))),
                })
            }
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Read { read, what: jig_client::Readable::Jig(c::Read::Notes { scope, .. }) },
                    },
            } if input.talk && input.now => {
                let mut page = super::launchpad::team::now(scope);
                let note = page.rows.get_mut(0).unwrap();
                note.body = c::DocumentText::complete(text(
                    b"two landings behind; porting the witness catch-up check, waiting on the handoff fix",
                ));
                note.changed = Some(Wall::from_nanos(418 * 60_000_000_000));
                Some(jig_client::Up::ReadDone {
                    read,
                    result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Notes(Box::new(page)))),
                })
            }
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Read { read, what: jig_client::Readable::Jig(c::Read::Notes { scope, .. }) },
                    },
            } if input.draft => Some(jig_client::Up::ReadDone {
                read,
                result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Notes(Box::new(c::NotePage {
                    rows: List::from_boxed(Box::new([c::Note {
                        number: 1,
                        revision: c::Revision { value: 1 },
                        scope,
                        description: c::DocumentText::complete(text(input.draft_title.unwrap_or(b"Migration"))),
                        body: c::DocumentText::complete(text(input.body.unwrap_or(b"# Migration\nMove the cluster."))),
                        writer: c::NoteAuthor::Task { task: TASK, attempt: ATTEMPT },
                        tasks: List::with_capacity(0),
                        changed: None,
                        acts: List::with_capacity(0),
                        cut: false,
                    }])),
                    before: None,
                    after: None,
                    cut: false,
                })))),
            }),
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Open { watch, subject: jig_client::Watchable::Jig(c::Subject::Inbox { .. }), .. },
                    },
            } if input.question => Some(jig_client::Up::Watched {
                watch,
                event: c::WatchEvent::Delivered(c::Delivery::Inbox(Box::new(c::Inbox {
                    party: 73,
                    needs: List::with_capacity(0),
                    updates: List::with_capacity(0),
                    next: None,
                    cached_needs: 0,
                    cached_updates: c::Count { value: 0, limited: false },
                    results_seen: 0,
                    updates_time_complete: true,
                    selection: None,
                }))),
            }),
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down:
                            Down::Open {
                                watch, subject: jig_client::Watchable::Jig(c::Subject::Task { task: TASK }), ..
                            },
                    },
            } => Some(jig_client::Up::Watched {
                watch,
                event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(task.clone()))),
            }),
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down:
                            Down::Open {
                                watch,
                                subject: jig_client::Watchable::Jig(c::Subject::Task { task: DELEGATE }),
                                ..
                            },
                    },
            } => {
                let mut delegate = task.clone();
                delegate.chip.task = DELEGATE;
                delegate.chip.title = c::DocumentText::complete(text(b"Check the records"));
                delegate.requester = c::Requester::Task(TASK);
                Some(jig_client::Up::Watched {
                    watch,
                    event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(delegate))),
                })
            }
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down:
                            Down::Open {
                                watch,
                                subject: jig_client::Watchable::Jig(c::Subject::Run { task: TASK, .. }),
                                ..
                            },
                    },
            } => Some(jig_client::Up::Watched {
                watch,
                event: c::WatchEvent::Delivered(c::Delivery::RunState(Box::new(run.clone()))),
            }),
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Read { read, what: jig_client::Readable::Jig(c::Read::Activity { before, .. }) },
                    },
            } => Some(jig_client::Up::ReadDone {
                read,
                result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Activity(Box::new(
                    activity_page(input, before, &mut activity_answered),
                )))),
            }),
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Read { read, what: jig_client::Readable::Jig(c::Read::Inbox { .. }) },
                    },
            } if input.question => Some(jig_client::Up::ReadDone {
                read,
                result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Inbox(Box::new(c::InboxPage {
                    rows: List::from_boxed(Box::new([c::InboxEntry {
                        parts: List::with_capacity(0),
                        card: None,
                        reply: None,
                        task: c::TaskLink::Stored { number: TASK, status: None },
                        project: Some(1),
                        object: c::InboxObject::Question { message: 1 },
                        activity: Some(1),
                        at: Some(f::NOW),
                        bound: None,
                        unread: None,
                        cursor: c::InboxCursor::Inbox {
                            task: TASK,
                            object: c::InboxObject::Question { message: 1 },
                            at: Some(f::NOW),
                        },
                        projects: List::with_capacity(0),
                    }])),
                    cut: false,
                    before: None,
                    after: None,
                    selection: None,
                })))),
            }),
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down:
                            Down::Read { read, what: jig_client::Readable::Jig(c::Read::Question { task: _, message }) },
                    },
            } if input.question => Some(jig_client::Up::ReadDone {
                read,
                result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Question(Box::new(c::Question {
                    task: task.chip.clone(),
                    from: None,
                    message,
                    words: c::DocumentText::complete(text(
                        b"Which separator?\nChoice: Comma (recommended)\nChoice: Semicolon",
                    )),
                    since: f::NOW,
                    acts: List::from_boxed(Box::new([c::Offered {
                        act: c::ActKind::Answer,
                        admission: c::Admission::Allowed,
                        effect: None,
                    }])),
                    ending: None,
                })))),
            }),
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Open { watch, subject: jig_client::Watchable::Family { record, .. }, .. },
                    },
            } if input.goal.is_some() => {
                let bytes = match &wire::decode_watching(&record.bytes, &w::CEILINGS).unwrap().watch {
                    w::Watch::Forges => wire::forges(&w::Forges {
                        forges: f::goal_forges(true),
                        full: List::with_capacity(0),
                        linked: false,
                    }),
                    w::Watch::Dismissed => {
                        let mut dismissed = List::with_capacity(wire::DISMISSED);
                        if input.goal == Some(true) {
                            dismissed
                                .push(w::PersonFact::GoalFrom(w::GoalFrom { project: 1, chat: TASK, goal: 25, at: 1 }))
                                .unwrap();
                        }
                        wire::dismissals(&w::Dismissals { dismissed })
                    }
                    _ => continue,
                };
                Some(jig_client::Up::FamilyDelivered {
                    watch,
                    record: jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
                    digest: [0; 32],
                })
            }
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Open { watch, subject: jig_client::Watchable::Jig(c::Subject::Chips { .. }), .. },
                    },
            } if input.goal == Some(true) => Some(jig_client::Up::Watched {
                watch,
                event: c::WatchEvent::Delivered(c::Delivery::Chips(List::from_boxed(Box::new([f::goal_chip(
                    task.chip.clone(),
                )])))),
            }),
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down { down: Down::Read { read, what: jig_client::Readable::Family { record, .. } } },
            } => {
                if input.goal.is_some() && f::ways_read(&record.bytes) {
                    Some(jig_client::Up::ReadDone {
                        read,
                        result: jig_client::Readout::Family {
                            family: wire::FORGE,
                            record: Some(f::draft_setting(true)),
                        },
                    })
                } else {
                    let reading = wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap();
                    if let w::Read::View(view) = &reading.read {
                        assert_eq!(view.address.as_ref(), p::ADDRESS);
                        let result = match &input.shown {
                            None | Some(Shown::Asking) => None,
                            Some(Shown::Failed) => {
                                Some(jig_client::Readout::Jig(c::ReadResult::None(c::ReadNone::Refused)))
                            }
                            Some(Shown::Drawn(view)) => {
                                let answer = w::ViewAnswer { view: *view.clone() };
                                Some(jig_client::Readout::Family {
                                    family: wire::FORGE,
                                    record: Some(wire::view_answer(&answer)),
                                })
                            }
                        };
                        match result {
                            Some(result) => Some(jig_client::Up::ReadDone { read, result }),
                            None => None,
                        }
                    } else {
                        None
                    }
                }
            }
            _ => None,
        };
        if let Some(up) = up {
            let mut replies = chat_event(&mut root, Event::Client { event: jig_client::Event::Up { up } });
            while let Some(reply) = replies.pop() {
                out.push(reply);
            }
        }
    }
    root
}
pub(super) const CHOICES: &[u8] = "One point is yours. Move at once, or side by side?\n\n1. Move it at once — no mixed state\n2. Side by side\n3. Tell me something else".as_bytes();
pub(super) const REPLY_TURN: c::TurnName = c::TurnName { attempt: ATTEMPT, number: 1 };

pub(super) fn reply_root(case: &str) -> Domain {
    let mut rows = List::uncapped();
    rows.push(turn(&[c::Block::Text(text(if case == "no choices" { b"No question." } else { CHOICES }))])).unwrap();
    if case == "newer" || case == "newer without choices" || case == "newer without text" {
        let mut newer =
            turn(&[c::Block::Text(text(if case == "newer without choices" { b"No question." } else { CHOICES }))]);
        newer.source.position = 2;
        let archive = newer.decoded.as_mut().unwrap();
        archive.name.number = 2;
        if case == "newer without text" {
            let c::TurnRead::Decoded(turn) = &mut archive.turn else { unreachable!() };
            turn.messages.clear();
        }
        newer.source.line = c::Activity::Turn { reply: 2, attempt: ATTEMPT, turn: 2, read: None };
        rows.push(newer).unwrap();
    }
    if case == "person after" {
        let mut said = words(c::Requester::Person(73), b"My own words");
        said.source.position = 2;
        rows.push(said).unwrap();
    }
    let mut task = task();
    if case == "writing draft" {
        task.acts = List::from_boxed(Box::new([c::Offered {
            act: c::ActKind::Message,
            admission: c::Admission::Allowed,
            effect: None,
        }]));
    }
    task.chip.title = c::DocumentText::complete(text(b"Move the cluster"));
    task.spec.specification.words = c::DocumentText::complete(text(b"Plan the cluster's move."));
    root(&Input {
        task: Some(Box::new(task)),
        rows: rows.into_boxed(),
        writing: if case == "provisional after" { Some(b"Thinking") } else { None },
        working: case == "working" || case == "provisional after",
        question: case == "held question" || case == "walk",
        session: case != "plain chat" && case != "writing draft" && case != "document",
        draft: case == "document" || case == "choices",
        asking: case == "writing draft",
        ..Input::empty()
    })
}

pub(super) const ROLE_CHOICES: &[u8] = "That's a rule for every port. Add it to my rules?\n\n1. Yes, add it — it applies from my next run\n2. Just for this port\n3. Tell it something else".as_bytes();
pub(super) fn talk_root(case: &str) -> Domain {
    let mut role = task();
    role.chip.title = c::DocumentText::complete(text(b"Porter"));
    role.budget.numbers.spent = 49;
    role.budget.numbers.budget = 60;
    role.talk =
        if case == "closed" { None } else { Some(c::Talk { party: 73, opened: Wall::EPOCH, last: Wall::EPOCH }) };
    if case == "proposal" {
        role.proposals = List::from_boxed(Box::new([c::ProposalKey { proposer: c::Proposer::Party(11), number: 13 }]));
    }
    let mut rows = List::uncapped();
    rows.push(words(c::Requester::Person(73), b"Earlier activity is private to an earlier talk")).unwrap();
    if case != "unknown cost" {
        rows.push(line(2, c::Activity::TalkOpened { party: 73 })).unwrap();
    }
    let mut said =
        words(c::Requester::Person(73), b"Fine. From now on, port likely() and unlikely() as plain conditions.");
    said.source.position = 3;
    rows.push(said).unwrap();
    let mut reply = turn(&[c::Block::Text(text(ROLE_CHOICES))]);
    reply.source.position = 4;
    rows.push(reply).unwrap();
    for (position, spent) in [(5, 30), (6, 12)] {
        rows.push(line(position, c::Activity::RunEnded { attempt: ATTEMPT, spent, end: c::RunEnd::Parked })).unwrap();
    }
    root(&Input {
        proposal: case == "proposal",
        talk: true,
        now: case != "no Now",
        weekly: case != "period",
        task: Some(Box::new(role)),
        rows: rows.into_boxed(),
        ..Input::empty()
    })
}

fn view() -> crate::View {
    let words = f::words();
    let page = temper_client_view_words::Limits::of(&f::limits(), words.view()).unwrap();
    crate::View::new(&crate::limits(&f::limits(), &page.tree, 512).unwrap(), words)
}
fn draw(part: Chat, list: Option<foot::Options>, columns: u16) -> crate::View {
    draw_request(part, list, columns, REQUEST)
}
fn draw_request(part: Chat, list: Option<foot::Options>, columns: u16, request: &[u8]) -> crate::View {
    let mut view = view();
    let root = f::live(Some(f::me(&[b"Hello"]))).0;
    draw_into(&mut view, &root, part, list, columns, request);
    view
}
fn draw_into(
    view: &mut crate::View,
    root: &Domain,
    part: Chat,
    list: Option<foot::Options>,
    columns: u16,
    request: &[u8],
) {
    let mut foot = foot::read(root, &Tui::new(f::ADDRESS), view.words(), f::NOW);
    foot.columns = columns;
    foot.launchpad = false;
    foot.rule = Some(foot::Rule {
        project: b"Hello".as_slice().into(),
        title: chat::cut(&shared::heading(request), view.words()),
        task: Some(TASK),
        place: f::ADDRESS.authority(),
    });
    foot.closed = Some("Claude Opus 5.5 · high".as_bytes().into());
    foot.needs = d::pages::needs::Count { count: 1, cut: false };
    foot.composer.as_mut().unwrap().placeholder = view.words().say(crate::words::Word::ChatReply, &[]);
    foot.composer.as_mut().unwrap().focus = 1;
    foot.running = if list.is_some() { None } else { Some(b"working".as_slice().into()) };
    foot.list = list;
    view::signed(view, &view::Signed { body: view::Body::Chat(part), foot }, &mut Queue::uncapped());
}
fn data(entries: Box<[Entry]>) -> Chat {
    Chat {
        head: None,
        to_end: 1,
        entries,
        pane: None,
        wall: f::NOW,
        notes: foot::Notes { lines: Box::default(), gave_up: None, log: None, stopping: None, link: None },
    }
}
struct Row {
    name: &'static str,
    input: Option<Input>,
    data: Option<Chat>,
    entries: &'static [(Style, &'static str)],
    end: usize,
    ordered: Option<u32>,
    failed: bool,
    code: usize,
}
fn row(name: &'static str, input: Input, entries: &'static [(Style, &'static str)]) -> Row {
    Row { name, input: Some(input), data: None, entries, end: 0, ordered: None, failed: false, code: 0 }
}
#[test]
fn the_request_title_is_cut_at_word_boundaries() {
    let words = f::words();
    for (title, expected) in [
        ("", ""),
        ("A short title", "A short title"),
        ("12345678901234567890", "12345678901234567890"),
        ("What can you tell me about Hello?", "What can you tell…"),
        ("123456789 123456789 next", "123456789 123456789…"),
        ("123456789 123456789  next", "123456789 123456789…"),
        ("123456789012345678901", "1234567890123456789…"),
        ("ééééééééé ééééééééé next", "ééééééééé ééééééééé…"),
        ("界界界界界界界界界界界界界界界界界界界界界", "界界界界界界界界界界界界界界界界界界界…"),
    ] {
        assert_eq!(chat::cut(title.as_bytes(), &words).as_ref(), expected.as_bytes(), "{title}");
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one table inspects semantic trees and formats per-row failure diagnostics"
)]
fn the_chat_draws_each_entry() {
    let mut rows = [
        row(
            "request and later words",
            Input {
                rows: Box::new([words(c::Requester::Person(73), b"Later words\nNext paragraph")]),
                ..Input::empty()
            },
            &[(look::SAID, "What landed overnight?"), (look::SAID, "Later wordsNext paragraph")],
        ),
        row(
            "task words",
            Input { rows: Box::new([words(c::Requester::Task(DELEGATE), b"A delegate's words")]), ..Input::empty() },
            &[(look::SAID, "What landed overnight?"), (look::AGENT, "T7 · A delegate's words")],
        ),
        row(
            "two calls then text and time",
            Input {
                rows: Box::new([
                    line(
                        1,
                        c::Activity::RunBegan { attempt: ATTEMPT, why: c::RunWhy::Made, resumed: false, fresh: None },
                    ),
                    {
                        let mut t = turn(&[
                            call(1, b"settings", b"{}", false),
                            call(2, b"settings", b"{}", false),
                            c::Block::Text(text(b"The answer")),
                        ]);
                        t.source.position = 2;
                        t
                    },
                ]),
                ..Input::empty()
            },
            &[
                (look::SAID, "What landed overnight?"),
                (look::RUN, "Checked settings 2×  6 s"),
                (look::AGENT, "The answer"),
            ],
        ),
        row(
            "see phrases",
            Input {
                rows: Box::new([turn(&[
                    call(1, b"see", b"{\"address\":\"changes\"}", false),
                    call(2, b"see", b"{\"address\":\"change 1\"}", false),
                    call(3, b"see", b"{\"address\":\"change 2\"}", false),
                    call(4, b"see", b"{\"address\":\"change 3\"}", false),
                ])]),
                ..Input::empty()
            },
            &[(look::SAID, "What landed overnight?"), (look::RUN, "Listed changes, read 3 changes")],
        ),
        row(
            "failed run description",
            Input { rows: Box::new([turn(&[call(1, b"settings", b"{}", true)])]), ..Input::empty() },
            &[(look::SAID, "What landed overnight?"), (look::RUN, "Checked the inventory  failed: denied")],
        ),
        row(
            "ended call and current call",
            Input {
                working: true,
                current: Some(current_call(b"see", br#"{"address":"change 3"}"#, None)),
                rows: Box::new([turn(&[call(1, b"see", b"{\"address\":\"changes\"}", false)])]),
                ..Input::empty()
            },
            &[(look::SAID, "What landed overnight?"), (look::RUN, "Listing changes, reading 1 change…└  change 3")],
        ),
        row(
            "three dots",
            Input { working: true, ..Input::empty() },
            &[(look::SAID, "What landed overnight?"), (look::DOTS, "…")],
        ),
        row(
            "growing blocks",
            Input { working: true, writing: Some(b"A paragraph\n\n1. First\n2. Last"), ..Input::empty() },
            &[(look::SAID, "What landed overnight?"), (look::AGENT, "A paragraphFirstLast ")],
        ),
        row(
            "committed blocks",
            Input {
                rows: Box::new([turn(&[c::Block::Text(text(b"A paragraph\n\n1. First\n2. Last"))])]),
                ..Input::empty()
            },
            &[(look::SAID, "What landed overnight?"), (look::AGENT, "A paragraphFirstLast")],
        ),
        row(
            "a reply with a view between two paragraphs",
            Input {
                rows: Box::new([turn(&[c::Block::Text(text(p::MIXED))])]),
                shown: Some(Shown::Drawn(Box::new(p::way(false)))),
                ..Input::empty()
            },
            &[
                (look::SAID, "What landed overnight?"),
                (
                    look::AGENT,
                    "Under You approve:You approveAn agent makes each change; nothing reaches main until you approve it.○ you ask✦ produce▪ check✦ repair▪ check○ you approve✦ resolve▪ merge┃ mainNothing lands without you.",
                ),
            ],
        ),
        row(
            "a reply with a view still asking",
            Input { rows: Box::new([turn(&[c::Block::Text(text(p::MIXED))])]), ..Input::empty() },
            &[
                (look::SAID, "What landed overnight?"),
                (look::AGENT, "Under You approve:Drawing way You approve…Nothing lands without you."),
            ],
        ),
        row(
            "provisional text with a view block",
            Input { working: true, writing: Some(p::MIXED), ..Input::empty() },
            &[
                (look::SAID, "What landed overnight?"),
                (look::AGENT, "Under You approve:way You approve\nNothing lands without you. "),
            ],
        ),
        row(
            "hidden blocks",
            Input {
                rows: Box::new([turn(&[
                    c::Block::Opaque { dialect: text(b"reason"), size: 10 },
                    call(1, b"note", "{}".as_bytes(), false),
                ])]),
                older: true,
                ..Input::empty()
            },
            &[(look::RUN, "note")],
        ),
        Row {
            name: "card lines",
            input: None,
            data: Some(data(Box::new([
                Entry::Delegation { title: b"csv-export".as_slice().into(), state: b"Landed".as_slice().into() },
                Entry::Proposal(b"Change the settings".as_slice().into()),
            ]))),
            entries: &[(look::AGENT, "csv-export · Landed"), (look::AGENT, "Proposal Change the settings")],
            end: 0,
            ordered: None,
            failed: false,
            code: 0,
        },
        row(
            "requester cancellation is hidden",
            Input {
                task: Some(Box::new(cancelled_task())),
                rows: Box::new([line(1, c::Activity::Decided { revision: 1, proposal: None })]),
                ..Input::empty()
            },
            &[(look::SAID, "What landed overnight?")],
        ),
    ];
    rows[4].failed = true;
    rows[7].end = 1;
    rows[7].ordered = Some(1);
    rows[8].ordered = Some(1);
    rows[11].end = 1;
    rows[11].code = 1;
    let mut view = view();
    let foot_root = f::live(Some(f::me(&[b"Hello"]))).0;
    let mut failures = List::uncapped();
    for mut row in rows {
        let part = if let Some(input) = row.input {
            let root = root(&input);
            let tui = Tui::new(f::ADDRESS);
            chat::read(&root, &tui, view.words(), f::NOW)
        } else {
            row.data.take().unwrap()
        };
        draw_into(&mut view, &foot_root, part, None, 80, REQUEST);
        let tree = view.tree();
        if row.name == "card lines" {
            for (bytes, styles) in [
                (b"csv-export".as_slice(), &[][..]),
                (" · ".as_bytes(), &[look::FAINT][..]),
                (b"Landed".as_slice(), &[look::HINT][..]),
                (b"Proposal".as_slice(), &[look::SIGNAL][..]),
            ] {
                assert_eq!(f::find(tree, Role::Text, bytes).styles.as_slice(), styles);
            }
        }
        let entries: Vec<_> = tree
            .nodes()
            .iter()
            .filter(|n| {
                n.role == Role::Item
                    && n.styles.as_slice().iter().any(|s| [look::SAID, look::AGENT, look::RUN, look::DOTS].contains(s))
            })
            .map(|n| (n.styles.as_slice()[0], f::text(tree, n)))
            .collect();
        let expected: Vec<_> =
            row.entries.iter().map(|(style, words)| (*style, Box::<[u8]>::from(words.as_bytes()))).collect();
        let end = tree.nodes().iter().filter(|n| n.styles.as_slice().contains(&look::END)).count();
        let ordered = tree.nodes().iter().find_map(|n| n.ordered);
        let failed = tree.nodes().iter().any(|n| n.styles.as_slice().contains(&look::RUN_FAILED));
        let code = tree.nodes().iter().filter(|n| n.role == Role::Code).count();
        let log = tree.nodes().iter().find(|n| n.role == Role::Log);
        let unbound = log.is_some_and(|n| {
            let at = f::index(tree, n.id);
            tree.nodes()[at..at + usize::try_from(n.size).unwrap()].iter().all(|n| n.binding.is_none())
        });
        if entries != expected
            || end != row.end
            || ordered != row.ordered
            || failed != row.failed
            || !unbound
            || code != row.code
        {
            failures.push(format!("{}: entries {entries:?}, expected {expected:?}; end {end}/{}, ordered {ordered:?}/{:?}, failed {failed}/{}, unbound {unbound}, code {code}/{}", row.name,row.end,row.ordered,row.failed,row.code)).unwrap();
        }
    }
    assert!(failures.is_empty(), "{}", failures.as_slice().join("\n"));
}

fn card_entries() -> Box<[Entry]> {
    let mut task = task();
    task.chip.title = c::DocumentText::complete(text(CARD_TITLE));
    let mut page = temper_client_view_kit::cards::batch_proposal();
    let c::ReadValue::Proposal(proposal) = &mut page else { unreachable!() };
    let c::ProposalAction::Batch(tasks) = &mut proposal.action else { unreachable!() };
    tasks.get_mut(0).unwrap().spec.specification.words = c::DocumentText::complete(text(&skein_lib::bytes::concat(&[
        CARD_TITLE,
        b"\nCompare both layouts before changing the file.",
    ])));
    let root = temper_client_view_kit::chat::proposal_root_with_document(None, Some(page));
    let card = root.pages().chat().unwrap().cards.as_slice().first().unwrap();
    Box::new([chat::read::delegated(&task, &f::words()), chat::read::proposal(card).unwrap()])
}

#[test]
fn the_chat_reads_card_titles_whole() {
    assert_eq!(CARD_TITLE.len(), 100);
    let words = f::words();
    let mut task = task();
    task.chip.title = c::DocumentText::complete(text(CARD_TITLE));
    let expected = shared::delegation_line(&task, words.view()).state;
    assert_eq!(expected.as_ref(), b"Running");
    let entries = card_entries();
    let Entry::Delegation { title, state } = &entries[0] else { unreachable!() };
    assert_eq!(title.as_ref(), CARD_TITLE);
    assert_eq!(state, &expected);
    let Entry::Proposal(title) = &entries[1] else { unreachable!() };
    assert_eq!(title.as_ref(), CARD_TITLE);
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the golden rows embed generated frame literals")]
fn the_chat_cards_are_their_goldens() {
    use skein_ui_screen::{Focus, Size};
    let mut views = List::uncapped();
    for columns in [150, 80] {
        let mut entries = List::uncapped();
        entries.push(Entry::Said(b"Check README.md".as_slice().into())).unwrap();
        entries
            .push(Entry::Agent { words: b"I will compare the two README layouts.".as_slice().into(), growing: false })
            .unwrap();
        for entry in card_entries() {
            entries.push(entry).unwrap();
        }
        views.push(draw_request(data(entries.into_boxed()), None, columns, b"Check README.md")).unwrap();
    }
    let mut checks = List::uncapped();
    for ((name, size, want), view) in [
        (
            "chat-cards-150x39-dark",
            Size { columns: 150, rows: 39 },
            include_bytes!("golden/chat-cards-150x39-dark.txt").as_slice(),
        ),
        (
            "chat-cards-80x24-dark",
            Size { columns: 80, rows: 24 },
            include_bytes!("golden/chat-cards-80x24-dark.txt").as_slice(),
        ),
    ]
    .iter()
    .zip(&views)
    {
        checks
            .push(goldens::Golden {
                name,
                size: *size,
                want,
                tree: view.tree(),
                scheme: Scheme::Dark,
                background: Some(crate::theme::palette(Scheme::Dark)[0].1),
                focus: Focus::default(),
            })
            .unwrap();
    }
    goldens::check(checks.as_slice());
}

#[test]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the request's frame rows are compared as text"
)]
fn the_request_rule_names_its_place() {
    use skein_ui_screen::{Focus, Frame, Size, render};
    let request = b"What can you tell me about Hello?";
    let mut task = task();
    task.chip.title = c::DocumentText::complete(c::Text::new(request.as_slice().into(), 64).unwrap());
    task.spec.specification.words = c::DocumentText::complete(c::Text::new(request.as_slice().into(), 64).unwrap());
    let root = root(&Input { task: Some(Box::new(task)), ..Input::empty() });
    let mut view = f::view();
    for (boxed, expected) in [
        (true, "Hello / What can you tell… T2 on box:40691"),
        (false, "Hello / What can you tell… T2 on 127.0.0.1:40691"),
    ] {
        let mut tui = Tui::new(&crate::Origin::Http("127.0.0.1:40691".parse().expect("fixture socket")));
        tui.step(Told::Size { columns: 80 });
        if boxed {
            tui.step(Told::Boxed);
        }
        f::build(&mut view, &tui, &root);
        for scheme in [Scheme::Dark, Scheme::Light] {
            let size = Size { columns: 80, rows: 24 };
            let mut frame = Frame::new(size);
            render(view.tree(), &crate::theme(scheme, None), size, &mut Focus::default(), &mut frame);
            let printed = String::from_utf8(frame.print().into_vec()).unwrap();
            assert_eq!(printed.lines().next(), Some("❯ What can you tell me about Hello?"));
            let rule = printed.lines().find(|line| line.starts_with('─')).unwrap();
            assert_eq!(rule.trim_matches('─').trim(), expected);
            assert!(rule.ends_with(" ──"), "{rule}");
        }
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the golden rows embed hand-written frame literals")]
#[expect(clippy::too_many_lines, reason = "one table checks the chat frames and printed views at their review sizes")]
fn the_chats_are_their_goldens() {
    use skein_ui_screen::{Focus, Size};
    let full = Size { columns: 80, rows: 24 };
    let narrow = Size { columns: 40, rows: 12 };
    let rows = [
        ("chat-80x24-dark", full, false, true, include_bytes!("golden/chat-80x24-dark.txt").as_slice()),
        (
            "chat-80x24-dark-no-band",
            full,
            false,
            false,
            include_bytes!("golden/chat-80x24-dark-no-band.txt").as_slice(),
        ),
        (
            "chat-question-80x24-dark",
            full,
            true,
            true,
            include_bytes!("golden/chat-question-80x24-dark.txt").as_slice(),
        ),
        ("chat-40x12-dark", narrow, false, true, include_bytes!("golden/chat-40x12-dark.txt").as_slice()),
    ];
    let mut views = List::uncapped();
    for (_, size, question, _, _) in &rows {
        let mut entries = List::uncapped();
        entries.push(Entry::Said(REQUEST.into())).unwrap();
        entries
            .push(Entry::Run(shared::RunLine {
                name: b"Listed changes, read 3 changes".as_slice().into(),
                counts: Box::new([shared::RunCount { from: 21, to: 22 }]),
                description: Some(b"6 s".as_slice().into()),
                failed: 0,
                running: false,
                call: None,
                began: None,
                calls: Box::default(),
            }))
            .unwrap();
        entries
            .push(Entry::Agent { words: if *question { COMMITTED.into() } else { ANSWER.into() }, growing: !question })
            .unwrap();
        let list = if *question {
            entries.push(Entry::Said(b"Answer it with a comma".as_slice().into())).unwrap();
            foot::lists::question_list(
                shared::Question {
                    object: c::ObjectKey::Question { task: DELEGATE, message: 1 },
                    head: b"Answer csv-export's question with \"Comma\"?".as_slice().into(),
                    choices: Box::new([
                        shared::QuestionChoice { words: b"Answer Comma".as_slice().into(), recommended: true },
                        shared::QuestionChoice { words: b"Answer Semicolon".as_slice().into(), recommended: false },
                    ]),
                    primary: Some(0),
                },
                None,
                &f::words(),
            )
        } else {
            None
        };
        views.push(draw(data(entries.into_boxed()), list, size.columns)).unwrap();
    }
    let mut checks = List::uncapped();
    for ((name, size, _, band, want), view) in rows.iter().zip(&views) {
        checks
            .push(goldens::Golden {
                background: band.then_some(crate::theme::palette(Scheme::Dark)[0].1),
                name,
                tree: view.tree(),
                scheme: Scheme::Dark,
                size: *size,
                focus: Focus::default(),
                want,
            })
            .unwrap();
    }
    goldens::check(checks.as_slice());
    let view_rows = [
        ("chat-views-80x24-dark", full, Scheme::Dark, include_bytes!("golden/chat-views-80x24-dark.txt").as_slice()),
        ("chat-views-80x24-light", full, Scheme::Light, include_bytes!("golden/chat-views-80x24-light.txt").as_slice()),
        (
            "chat-views-110x32-dark",
            Size { columns: 110, rows: 32 },
            Scheme::Dark,
            include_bytes!("golden/chat-views-110x32-dark.txt").as_slice(),
        ),
    ];
    let request = b"How does a change land?";
    let mut views = List::uncapped();
    for (_, size, _, _) in &view_rows {
        let part = data(Box::new([
            Entry::Said(request.as_slice().into()),
            Entry::Viewed(Box::new([
                Piece::Text(b"Under You approve:".as_slice().into()),
                Piece::View(printed::Printed::Drawn(Box::new(p::way(false)))),
                Piece::Text(b"Nothing lands without you.".as_slice().into()),
            ])),
        ]));
        views.push(draw_request(part, None, size.columns, request)).unwrap();
    }
    let mut checks = List::uncapped();
    for ((name, size, scheme, want), view) in view_rows.iter().zip(&views) {
        checks
            .push(goldens::Golden {
                name,
                size: *size,
                scheme: *scheme,
                want,
                tree: view.tree(),
                focus: Focus::default(),
                background: Some(crate::theme::palette(*scheme)[0].1),
            })
            .unwrap();
    }
    goldens::check(checks.as_slice());
    pane_goldens();
    choice_goldens();
}

#[expect(clippy::disallowed_macros, reason = "the golden rows embed hand-written frame oracles")]
fn choice_goldens() {
    use skein_ui_screen::{Focus, Size};
    let root = reply_root("choices");
    assert!(foot::read(&root, &Tui::new(f::ADDRESS), &f::words(), f::NOW).session);
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns: 80 });
    let mut view = view();
    crate::build(&mut view, &tui, &root, f::NOW, &mut Queue::uncapped());
    let mut checks = List::uncapped();
    for (name, scheme, want) in [
        ("chat-choices-80x24-dark", Scheme::Dark, include_bytes!("golden/chat-choices-80x24-dark.txt").as_slice()),
        ("chat-choices-80x24-light", Scheme::Light, include_bytes!("golden/chat-choices-80x24-light.txt").as_slice()),
    ] {
        checks
            .push(goldens::Golden {
                name,
                scheme,
                want,
                tree: view.tree(),
                size: Size { columns: 80, rows: 24 },
                focus: Focus::default(),
                background: Some(crate::theme::palette(scheme)[0].1),
            })
            .unwrap();
    }
    goldens::check(checks.as_slice());
}

#[test]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "the rendered rows are collected as text for comparison"
)]
fn agent_markdown_bullets_keep_their_own_mark_at_every_depth() {
    use skein_ui_screen::{Focus, Frame, Size, render};
    let bytes = b"Here is how:\n\n- **How temper works**: a box.\n  - nested\n- second\n\n1. one\n2. two";
    let expected =
        ["✦ Here is how:", "  • How temper works: a box.", "    • nested", "  • second", "  1. one", "  2. two"];
    let size = Size { columns: 80, rows: 24 };
    for growing in [false, true] {
        let view = draw(data(Box::new([Entry::Agent { words: bytes.as_slice().into(), growing }])), None, 80);
        let mut frame = Frame::new(size);
        render(view.tree(), &crate::theme(Scheme::Dark, None), size, &mut Focus::default(), &mut frame);
        let lines: Vec<String> = (0..size.rows)
            .map(|row| frame.row(row).unwrap().iter().map(|cell| cell.glyph).collect::<String>().trim_end().into())
            .filter(|row: &String| !row.is_empty())
            .take(expected.len())
            .collect();
        assert_eq!(lines, expected, "growing: {growing}");
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test compares nonblank lines of the frame's UTF-8 text")]
fn agent_markdown_tables_share_columns() {
    use skein_ui_screen::{Focus, Frame, Size, render};
    let bytes = b"Two paths:\n\n| Step | Notes |\n| --- | --- |\n\
                  | Send | Pack the files carefully before handing them over |\n| Done | Ready |";
    for (columns, expected) in [
        (
            80,
            concat!(
                "✦ Two paths:\n",
                "  Step │ Notes\n",
                "  ─────┼──────────────────────────────────────────────────\n",
                "  Send │ Pack the files carefully before handing them over\n",
                "  ─────┼──────────────────────────────────────────────────\n",
                "  Done │ Ready\n",
            ),
        ),
        (
            40,
            concat!(
                "✦ Two paths:\n",
                "  Step │ Notes\n",
                "  ─────┼────────────────────────────────\n",
                "  Send │ Pack the files carefully before\n",
                "       │ handing them over\n",
                "  ─────┼────────────────────────────────\n",
                "  Done │ Ready\n",
            ),
        ),
    ] {
        let size = Size { rows: 24, columns };
        for growing in [false, true] {
            let view = draw(data(Box::new([Entry::Agent { words: bytes.as_slice().into(), growing }])), None, columns);
            let mut frame = Frame::new(size);
            render(view.tree(), &crate::theme(Scheme::Dark, None), size, &mut Focus::default(), &mut frame);
            let text = frame.text();
            let mut lines = core::str::from_utf8(&text).unwrap().lines().filter(|line| !line.is_empty());
            for expected in expected.lines() {
                assert_eq!(lines.next(), Some(expected), "{columns} columns; growing: {growing}");
            }
        }
    }
}

// A later edit moves the lines written earlier in the turn before sections are found.
#[expect(clippy::disallowed_macros, clippy::disallowed_types, reason = "table rows name their line changes")]
#[test]
fn pane_marks_follow_writes_across_sections() {
    use d::pages::chat::document::NoteChange::{First, Later};
    let body = b"# A\n\none\n\n## B\n\ntwo\n";
    for (name, writes, want) in [
        ("none", vec![], vec![]),
        ("first", vec![First { lines: 7 }], vec![0, 1]),
        ("last line", vec![Later { added: 1, removed: 1, first: 7 }], vec![1]),
        ("removal", vec![Later { added: 0, removed: 1, first: 7 }], vec![1]),
        ("spans sections", vec![Later { added: 3, removed: 0, first: 4 }], vec![0, 1]),
        (
            "moves down",
            vec![Later { added: 1, removed: 1, first: 4 }, Later { added: 3, removed: 0, first: 1 }],
            vec![0, 1],
        ),
        (
            "moves up",
            vec![Later { added: 1, removed: 1, first: 10 }, Later { added: 0, removed: 3, first: 2 }],
            vec![0, 1],
        ),
        ("each once", vec![Later { added: 1, removed: 1, first: 7 }; 2], vec![1]),
        ("past end", vec![Later { added: u32::MAX, removed: 0, first: u32::MAX }], vec![1]),
    ] {
        assert_eq!(crate::marked(body, &writes).as_ref(), want, "{name}");
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "one table inspects pane states, keys and Markdown roles")]
fn panes_show_the_selected_mode() {
    use d::pages::chat::document::Mode;
    const BODY: &[u8] = b"# A\n\none\n\n## B\n\ntwo\n\n```mermaid\nflowchart LR\nA --> B\n```\n";
    let mut view = view();
    let signed_out = f::signed_out();
    for (name, draft, writing, mode, columns, shown, next) in [
        ("folded", true, false, Mode::Chat, 80, Some(Mode::Chat), Some(Mode::Split)),
        ("half", true, false, Mode::Split, 80, Some(Mode::Split), Some(Mode::Draft)),
        ("all", true, false, Mode::Draft, 80, Some(Mode::Draft), Some(Mode::Chat)),
        ("narrow half", true, false, Mode::Split, 79, Some(Mode::Draft), Some(Mode::Chat)),
        ("narrow folded", true, false, Mode::Chat, 79, Some(Mode::Chat), Some(Mode::Draft)),
        ("no draft folded", false, false, Mode::Chat, 80, None, None),
        ("no draft half", false, false, Mode::Split, 80, None, None),
        ("no draft all", false, false, Mode::Draft, 80, None, None),
        ("writing half", false, true, Mode::Split, 80, Some(Mode::Split), Some(Mode::Draft)),
        ("writing all", false, true, Mode::Draft, 80, Some(Mode::Draft), Some(Mode::Chat)),
    ] {
        let mut task = task();
        if writing {
            task.acts = List::from_boxed(Box::new([c::Offered {
                act: c::ActKind::Message,
                admission: c::Admission::Allowed,
                effect: None,
            }]));
        }
        let mut root = root(&Input {
            task: Some(Box::new(task)),
            draft,
            asking: writing,
            body: Some(BODY),
            rows: if draft {
                Box::new([turn(&[note_call(b"note", "Note 1 revision 2 written · +1 −1 · line 7".as_bytes(), false)])])
            } else {
                Box::default()
            },
            ..Input::empty()
        });
        if writing {
            chat_event(&mut root, Event::Act { action: d::Action::Pages(d::pages::Act::AddDraft) });
        }
        chat_event(&mut root, Event::Act { action: d::Action::Pages(d::pages::Act::Mode { mode }) });
        let mut tui = Tui::new(f::ADDRESS);
        tui.step(Told::Size { columns });
        crate::build(&mut view, &tui, &root, f::NOW, &mut Queue::uncapped());
        assert_eq!(view.pane_mode(), shown, "{name}");
        let event = next.map(|mode| crate::Event::Act { act: d::pages::Act::Mode { mode } });
        assert_eq!(crate::pane_key(&view), event, "{name}");
        let tree = view.tree();
        assert_eq!(tree.nodes().iter().any(|n| n.region == Some(look::PANE)), shown == Some(Mode::Split), "{name}");
        assert_eq!(tree.nodes().iter().any(|n| n.role == Role::Log), shown != Some(Mode::Draft), "{name}");
        assert!(tree.nodes().iter().any(|n| n.region == Some(look::BOX)), "{name}");
        let open = shown == Some(Mode::Split) || shown == Some(Mode::Draft);
        assert_eq!(tree.nodes().iter().any(|n| n.role == Role::Code), draft && open, "{name}");
        assert!(!tree.nodes().iter().any(|n| n.role == Role::Drawing), "{name}: no pane drawing");
        if draft && open {
            assert!(
                tree.nodes()
                    .iter()
                    .any(|n| n.styles.as_slice() == [look::NAME] && f::text(tree, n).as_ref() == b"migration.md"),
                "{name}"
            );
            assert!(
                tree.nodes()
                    .iter()
                    .any(|n| n.styles.as_slice() == [look::SIGNAL] && f::text(tree, n).as_ref() == b"  new"),
                "{name}: mark"
            );
            assert_eq!(
                tree.nodes().iter().any(|n| n.role == Role::Heading { level: 3 } && f::text(tree, n).as_ref() == b"A"),
                shown == Some(Mode::Draft),
                "{name}: half starts at new"
            );
        }
        if writing && open {
            assert!(tree.nodes().iter().any(|n| f::text(tree, n).as_ref() == b"untitled.md"), "{name}");
            assert!(
                tree.nodes()
                    .iter()
                    .any(|n| f::text(tree, n).as_ref() == b"The draft appears here as you write it together."),
                "{name}"
            );
        }
        // Changing the root alone cannot change a key decoded against the last tree.
        chat_event(&mut root, Event::Act { action: d::Action::Pages(d::pages::Act::Mode { mode: Mode::Chat }) });
        assert_eq!(crate::pane_key(&view), event, "{name}: last tree");
        crate::build(&mut view, &tui, &signed_out, f::NOW, &mut Queue::uncapped());
        assert_eq!(crate::pane_key(&view), None, "{name}: tree replaced");
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the tree's drawing and code roles are counted")]
fn drawings_stay_in_the_conversation_not_the_pane() {
    use d::pages::chat::document::Mode;
    // Each fixture has one closed fence in each of the conversation and document.
    const FENCES: usize = 1;
    let mut view = view();
    let foot_root = f::live(Some(f::me(&[b"Hello"]))).0;
    for body in [
        b"```mermaid\nflowchart LR\nA --> B\n```\n".as_slice(),
        b"``` mermaid\nflowchart LR\nA --> B\n```\n".as_slice(),
    ] {
        let mut root = root(&Input { draft: true, body: Some(body), ..Input::empty() });
        for (mode, drawings, code) in [(Mode::Chat, FENCES, 0), (Mode::Split, FENCES, FENCES), (Mode::Draft, 0, FENCES)]
        {
            chat_event(&mut root, Event::Act { action: d::Action::Pages(d::pages::Act::Mode { mode }) });
            let mut tui = Tui::new(f::ADDRESS);
            tui.step(Told::Size { columns: 80 });
            let mut part = chat::read(&root, &tui, view.words(), f::NOW);
            part.entries = Box::new([Entry::Agent { words: body.into(), growing: false }]);
            draw_into(&mut view, &foot_root, part, None, 80, REQUEST);
            let tree = view.tree();
            assert_eq!(tree.nodes().iter().filter(|n| n.role == Role::Drawing).count(), drawings, "{mode:?}");
            assert_eq!(tree.nodes().iter().filter(|n| n.role == Role::Code).count(), code, "{mode:?}");
        }
    }
}

fn note_call(tool: &[u8], outcome: &[u8], failed: bool) -> c::Block {
    let mut block = call(1, tool, b"{}", failed);
    if let c::Block::Call(call) = &mut block {
        call.outcome = Some(text(outcome));
    }
    block
}
#[test]
#[expect(clippy::disallowed_macros, clippy::disallowed_types, reason = "write rows format tool outcomes")]
fn pane_writes_select_successful_writes_to_its_note() {
    use d::pages::chat::document::NoteChange::First;
    for (name, tool, failed, note, person, want) in [
        ("note", b"note".as_slice(), false, 1_u64, false, vec![First { lines: 7 }]),
        ("document", b"document".as_slice(), false, 1_u64, false, vec![First { lines: 7 }]),
        ("failed", b"note".as_slice(), true, 1, false, vec![]),
        ("other note", b"note".as_slice(), false, 2, false, vec![]),
        ("before person", b"note".as_slice(), false, 1, true, vec![]),
        ("not a writer", b"read".as_slice(), false, 1, false, vec![]),
    ] {
        let outcome = format!("Note {note} revision 1 written · 7 lines");
        let mut rows = vec![turn(&[note_call(tool, outcome.as_bytes(), failed)])];
        if person {
            let mut said = words(c::Requester::Person(73), b"Next turn");
            said.source.position = 2;
            rows.push(said);
        }
        let root = root(&Input { draft: true, rows: rows.into_boxed_slice(), ..Input::empty() });
        assert_eq!(view::pane::writes(root.pages().chat().unwrap()).as_ref(), want, "{name}");
    }
}

#[test]
fn pane_writes_follow_the_latest_persons_turn() {
    use d::pages::chat::document::NoteChange::Later;
    let mut before = turn(&[note_call(b"note", "Note 1 revision 1 written · 7 lines".as_bytes(), false)]);
    before.source.position = 1;
    let mut said = words(c::Requester::Person(73), b"Update B");
    said.source.position = 2;
    let mut after = turn(&[
        note_call(b"note", "Note 1 revision 2 written · +1 −1 · line 7".as_bytes(), false),
        note_call(b"document", "Note 1 revision 3 written · +2 −1 · line 1\nSaved".as_bytes(), false),
    ]);
    after.source.position = 3;
    after.decoded.as_mut().unwrap().name.number = 2;
    after.source.line = c::Activity::Turn { reply: 2, attempt: ATTEMPT, turn: 2, read: None };
    let root = root(&Input { draft: true, rows: Box::new([before, said, after]), ..Input::empty() });
    assert_eq!(
        view::pane::writes(root.pages().chat().unwrap()).as_ref(),
        [Later { added: 1, removed: 1, first: 7 }, Later { added: 2, removed: 1, first: 1 }]
    );
}

const PANE_BODY: &[u8] = b"# Raft to vsr\n\nReplace raft with vsr in cowsql.\n\n## 4. Snapshots and state transfer\n\n4.1 cowsql keeps its WAL page format; vsr's checkpoint is the host's.\n\n4.2 A witness keeps the log and never a checkpoint.\n\n## 5. What changes for users\n\n5.1 Nothing in the SQL API.\n";
const PANE_REQUEST: &[u8] = b"Snapshots: can vsr's state transfer carry cowsql's WAL pages?";
const PANE_ANSWER: &[u8] = b"Mostly. vsr's checkpoint is the host's to make, so cowsql keeps its page format. I've written it as 4.1 and 4.2, beside.";
const PANE_QUESTION: &[u8] = b"One point is yours. While a cluster moves, run raft and vsr side by side, or move it at once?\n\n1. Move it at once: no mixed state\n2. Side by side, raft the fallback\n3. Tell me something else";

fn pane_golden(mode: d::pages::chat::document::Mode, columns: u16, linked: bool) -> crate::View {
    let mut task = task();
    task.chip.title = c::DocumentText::complete(text(b"Raft to vsr"));
    let mut root = root(&Input {
        task: Some(Box::new(task)),
        session: true,
        draft: true,
        body: Some(PANE_BODY),
        draft_title: Some(b"Raft to vsr"),
        goal: Some(linked),
        rows: Box::new([turn(&[note_call(
            b"document",
            "Note 1 revision 2 written · +1 −1 · line 7".as_bytes(),
            false,
        )])]),
        ..Input::empty()
    });
    chat_event(&mut root, Event::Act { action: d::Action::Pages(d::pages::Act::Mode { mode }) });
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns });
    let mut part = chat::read(&root, &tui, &f::words(), f::NOW);
    part.entries = Box::new([
        Entry::Said(PANE_REQUEST.into()),
        Entry::Agent { words: PANE_ANSWER.into(), growing: false },
        Entry::Run(shared::RunLine {
            name: b"Read 6 files in vsr, 4 in cowsql".as_slice().into(),
            counts: Box::new([shared::RunCount { from: 5, to: 6 }, shared::RunCount { from: 21, to: 22 }]),
            description: Some(b"41 s".as_slice().into()),
            failed: 0,
            running: false,
            call: None,
            began: None,
            calls: Box::default(),
        }),
        Entry::Agent { words: PANE_QUESTION.into(), growing: false },
    ]);
    let mut foot = foot::read(&root, &tui, &f::words(), f::NOW);
    foot.project = Some(b"cowsql".as_slice().into());
    foot.closed = Some("Opus 5.5 · xhigh".as_bytes().into());
    let rule = foot.rule.as_mut().unwrap();
    rule.project = b"cowsql".as_slice().into();
    rule.place = b"box".as_slice().into();
    let composer = foot.composer.as_mut().unwrap();
    composer.value = b"1".as_slice().into();
    composer.focus = 1;
    let mut view = view();
    view::signed(&mut view, &view::Signed { body: view::Body::Chat(part), foot }, &mut Queue::uncapped());
    view
}

#[expect(
    clippy::disallowed_macros,
    clippy::too_many_lines,
    reason = "the rows embed both sizes, themes, pane states and a linked goal"
)]
fn pane_goldens() {
    use d::pages::chat::document::Mode;
    use skein_ui_screen::{Focus, Size};
    let rows = [
        (
            "chat-pane-folded-80x24-dark",
            Mode::Chat,
            Size { columns: 80, rows: 24 },
            Scheme::Dark,
            false,
            include_bytes!("golden/chat-pane-folded-80x24-dark.txt").as_slice(),
        ),
        (
            "chat-pane-folded-80x24-light",
            Mode::Chat,
            Size { columns: 80, rows: 24 },
            Scheme::Light,
            false,
            include_bytes!("golden/chat-pane-folded-80x24-light.txt").as_slice(),
        ),
        (
            "chat-pane-folded-110x32-dark",
            Mode::Chat,
            Size { columns: 110, rows: 32 },
            Scheme::Dark,
            false,
            include_bytes!("golden/chat-pane-folded-110x32-dark.txt").as_slice(),
        ),
        (
            "chat-pane-folded-110x32-light",
            Mode::Chat,
            Size { columns: 110, rows: 32 },
            Scheme::Light,
            false,
            include_bytes!("golden/chat-pane-folded-110x32-light.txt").as_slice(),
        ),
        (
            "chat-pane-half-80x24-dark",
            Mode::Split,
            Size { columns: 80, rows: 24 },
            Scheme::Dark,
            false,
            include_bytes!("golden/chat-pane-half-80x24-dark.txt").as_slice(),
        ),
        (
            "chat-pane-half-80x24-light",
            Mode::Split,
            Size { columns: 80, rows: 24 },
            Scheme::Light,
            false,
            include_bytes!("golden/chat-pane-half-80x24-light.txt").as_slice(),
        ),
        (
            "chat-pane-half-110x32-dark",
            Mode::Split,
            Size { columns: 110, rows: 32 },
            Scheme::Dark,
            false,
            include_bytes!("golden/chat-pane-half-110x32-dark.txt").as_slice(),
        ),
        (
            "chat-pane-half-110x32-light",
            Mode::Split,
            Size { columns: 110, rows: 32 },
            Scheme::Light,
            false,
            include_bytes!("golden/chat-pane-half-110x32-light.txt").as_slice(),
        ),
        (
            "chat-pane-all-80x24-dark",
            Mode::Draft,
            Size { columns: 80, rows: 24 },
            Scheme::Dark,
            false,
            include_bytes!("golden/chat-pane-all-80x24-dark.txt").as_slice(),
        ),
        (
            "chat-pane-all-80x24-light",
            Mode::Draft,
            Size { columns: 80, rows: 24 },
            Scheme::Light,
            false,
            include_bytes!("golden/chat-pane-all-80x24-light.txt").as_slice(),
        ),
        (
            "chat-pane-all-110x32-dark",
            Mode::Draft,
            Size { columns: 110, rows: 32 },
            Scheme::Dark,
            false,
            include_bytes!("golden/chat-pane-all-110x32-dark.txt").as_slice(),
        ),
        (
            "chat-pane-all-110x32-light",
            Mode::Draft,
            Size { columns: 110, rows: 32 },
            Scheme::Light,
            false,
            include_bytes!("golden/chat-pane-all-110x32-light.txt").as_slice(),
        ),
        (
            "chat-pane-goal-110x32-dark",
            Mode::Split,
            Size { columns: 110, rows: 32 },
            Scheme::Dark,
            true,
            include_bytes!("golden/chat-pane-goal-110x32-dark.txt").as_slice(),
        ),
    ];
    let mut views = List::uncapped();
    for (_, mode, size, _, linked, _) in &rows {
        views.push(pane_golden(*mode, size.columns, *linked)).unwrap();
    }
    let mut checks = List::uncapped();
    for ((name, _, size, scheme, _, want), view) in rows.iter().zip(&views) {
        checks
            .push(goldens::Golden {
                name,
                tree: view.tree(),
                scheme: *scheme,
                size: *size,
                background: Some(crate::theme::palette(*scheme)[0].1),
                focus: Focus::default(),
                want,
            })
            .unwrap();
    }
    goldens::check(checks.as_slice());
}

// The current call comes after the two committed checks, and begins at an even period.
const RUN_BEGAN: Wall = Wall::from_nanos(Duration::from_secs(12).as_nanos());
const LIVE_TASK: &[u8] = br#"{"address":"task 19177 activity"}"#;
// The two tasks already read before the live call, and the six in the ended example.
const EARLIER_TASKS: [u64; 2] = [19175, 19176];
const ENDED_TASKS: [u64; 6] = [19172, 19173, 19174, 19175, 19176, 19177];
const RUN_FRAME: skein_ui_screen::Size = skein_ui_screen::Size { columns: 150, rows: 39 };
const RUN_NAME: &str = "Listing goals, reading 3 tasks…";
const CALL_ROW: &str = "  └  task 19177 activity";

fn goals_run(tasks: &[u64]) -> Box<[c::Block]> {
    let mut calls = List::uncapped();
    calls.push(call(1, b"see", br#"{"address":"goals"}"#, false)).unwrap();
    for (index, task) in tasks.iter().enumerate() {
        let task = skein_lib::Decimal::of(*task);
        let address = skein_lib::bytes::concat(&[br#"{"address":"task "#, task.as_bytes(), br#""}"#]);
        calls.push(call(u64::try_from(index).unwrap().checked_add(2).unwrap(), b"see", &address, false)).unwrap();
    }
    calls.into_boxed()
}
fn live_run(current: jig_client_protocol_wire::CurrentCall) -> Domain {
    root(&Input {
        working: true,
        rows: Box::new([turn(&goals_run(&EARLIER_TASKS))]),
        current: Some(current),
        ..Input::empty()
    })
}
fn ended_run(calls: &[c::Block]) -> Domain {
    let mut turn = turn(calls);
    turn.source.position = 2;
    turn.source.at = Wall::from_nanos(Duration::from_secs(8).as_nanos());
    root(&Input {
        rows: Box::new([
            line(1, c::Activity::RunBegan { attempt: ATTEMPT, why: c::RunWhy::Made, resumed: false, fresh: None }),
            turn,
        ]),
        ..Input::empty()
    })
}
fn run_tui() -> Tui {
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns: RUN_FRAME.columns });
    tui
}
fn run_frame(view: &mut crate::View, tui: &Tui, root: &Domain, wall: Wall) -> skein_ui_screen::Frame {
    run_frame_at(view, tui, root, wall, RUN_FRAME)
}
fn run_frame_at(
    view: &mut crate::View,
    tui: &Tui,
    root: &Domain,
    wall: Wall,
    size: skein_ui_screen::Size,
) -> skein_ui_screen::Frame {
    let mut frame = skein_ui_screen::Frame::new(size);
    crate::build(view, tui, root, wall, &mut Queue::uncapped());
    let theme = crate::theme(Scheme::Dark, Some(crate::theme::palette(Scheme::Dark)[0].1));
    skein_ui_screen::render(view.tree(), &theme, size, &mut skein_ui_screen::Focus::default(), &mut frame);
    frame
}
#[expect(clippy::disallowed_methods, reason = "the frame's validated text is compared a row at a time")]
fn frame_row<'a>(frame: &'a [u8], contains: &str) -> (u16, &'a str) {
    for (row, words) in core::str::from_utf8(frame).unwrap().lines().enumerate() {
        if words.contains(contains) {
            return (u16::try_from(row).unwrap(), words);
        }
    }
    unreachable!("row is absent: {contains}");
}
fn after_run_began(millis: u64) -> Wall {
    Wall::from_nanos(RUN_BEGAN.as_nanos().checked_add(Duration::from_millis(millis).as_nanos()).unwrap())
}

#[test]
fn a_live_run_draws_its_argument_on_a_faint_branch() {
    let root = live_run(current_call(b"see", LIVE_TASK, Some(RUN_BEGAN)));
    let frame = run_frame(&mut view(), &run_tui(), &root, RUN_BEGAN);
    let printed = frame.text();
    let (row, name) = frame_row(&printed, RUN_NAME);
    let (arg_row, argument) = frame_row(&printed, "task 19177 activity");
    let palette = crate::theme::palette(Scheme::Dark);
    let cells = frame.row(arg_row).unwrap();
    // The branch sits at the first letter's column; its words begin three later.
    let (branch, words) = (&cells[2], &cells[5]);
    assert_eq!(
        (name, argument, arg_row, branch.paint.fore, words.paint.fore),
        ("▸ Listing goals, reading 3 tasks…", CALL_ROW, row + 1, Some(palette[3].1), Some(palette[2].1)),
    );
    for cell in frame.row(row).unwrap() {
        assert!(!cell.paint.bold);
    }
}

#[test]
fn a_live_call_times_whole_seconds_then_whole_minutes() {
    let root = live_run(current_call(b"see", LIVE_TASK, Some(RUN_BEGAN)));
    let tui = run_tui();
    // The 2 s threshold and the switch to whole minutes (client/tui/pages/chat.md, 1).
    for (millis, expected) in [
        (1000, CALL_ROW),
        (1999, CALL_ROW),
        (2000, "  └  task 19177 activity · 2 s"),
        (3000, "  └  task 19177 activity · 3 s"),
        (61000, "  └  task 19177 activity · 1 min"),
    ] {
        // Force a fresh view at each supplied wall, independent of the blink tick.
        let frame = run_frame(&mut view(), &tui, &root, after_run_began(millis));
        assert_eq!(frame_row(&frame.text(), CALL_ROW).1, expected, "{millis} ms");
    }
}

#[test]
fn an_unreadable_live_input_draws_no_argument_row() {
    let mut current = current_call(b"read", br#"{"path":"unfinished"#, Some(RUN_BEGAN));
    current.cut = true;
    let root = live_run(current);
    let frame = run_frame(&mut view(), &run_tui(), &root, RUN_BEGAN);
    let printed = frame.text();
    let (_, name) = frame_row(&printed, "Listing goals");
    assert_eq!(name, "▸ Listing goals, reading 2 tasks, reading 1 file…");
    assert_eq!(skein_lib::bytes::find(&printed, "└".as_bytes()), None);
}

#[test]
fn the_run_mark_blinks_without_moving_the_name() {
    let root = live_run(current_call(b"see", LIVE_TASK, Some(RUN_BEGAN)));
    let mut view = view();
    let tui = run_tui();
    // The mark changes on the 600 ms boundary and the name stays in column 2.
    let mut rows = List::uncapped();
    for (millis, expected, next) in [
        (100, "▸ Listing goals, reading 3 tasks…", 600),
        (599, "▸ Listing goals, reading 3 tasks…", 600),
        (600, "  Listing goals, reading 3 tasks…", 1200),
        (1200, "▸ Listing goals, reading 3 tasks…", 1800),
    ] {
        let frame = run_frame(&mut view, &tui, &root, after_run_began(millis));
        let printed = frame.text();
        let (row, run) = frame_row(&printed, RUN_NAME);
        assert_eq!((run, view.tick()), (expected, Some(after_run_began(next))), "{millis} ms");
        rows.push(row).unwrap();
    }
    for row in &rows {
        assert_eq!(Some(row), rows.as_slice().first());
    }
}

#[test]
fn the_chat_adds_no_tick_without_a_running_run() {
    let tui = run_tui();
    let idle = root(&Input::empty());
    let ended = ended_run(&goals_run(&ENDED_TASKS));
    for root in [&idle, &ended] {
        let mut view = view();
        crate::build(&mut view, &tui, root, RUN_BEGAN, &mut Queue::uncapped());
        assert_eq!(view.tick(), None);
    }
}

#[test]
fn the_ended_run_bolds_only_the_count_digits() {
    let root = ended_run(&goals_run(&ENDED_TASKS));
    let frame = run_frame(&mut view(), &run_tui(), &root, RUN_BEGAN);
    let printed = frame.text();
    let (row, words) = frame_row(&printed, "Listed goals");
    let expected = "▸ Listed goals, read 6 tasks  8 s";
    let mut bold = List::uncapped();
    for (column, cell) in frame.row(row).unwrap().iter().enumerate() {
        if cell.paint.bold {
            bold.push((column, cell.glyph)).unwrap();
        }
    }
    assert_eq!((words, bold.as_slice()), (expected, [(21, '6')].as_slice()));
}

#[test]
fn the_failed_runs_description_keeps_its_signal_paint() {
    let root = ended_run(&[call(1, b"settings", b"{}", true)]);
    let frame = run_frame(&mut view(), &run_tui(), &root, RUN_BEGAN);
    let printed = frame.text();
    let (row, words) = frame_row(&printed, "Checked the inventory");
    let prefix = "▸ Checked the inventory  ";
    let expected = "failed: denied · 8 s";
    let start = prefix.chars().count();
    let end = start + expected.chars().count();
    let cells = frame.row(row).unwrap();
    let palette = crate::theme::palette(Scheme::Dark);
    assert_eq!(words.strip_prefix(prefix), Some(expected));
    for cell in &cells[start..end] {
        assert_eq!(cell.paint.fore, Some(palette[4].1));
    }
}

fn result(call: u64, summary: &str, failed: bool) -> c::Block {
    c::Block::Result { call, summary: text(summary.as_bytes()), failed }
}

#[expect(clippy::disallowed_methods, reason = "the frame's validated text is compared a row at a time")]
fn frame_rows(frame: &[u8], start: &str, expected: &[&str]) {
    let (row, _) = frame_row(frame, start);
    let words = core::str::from_utf8(frame).unwrap();
    let mut rows = words.lines().skip(usize::from(row));
    for expected in expected {
        assert_eq!(rows.next(), Some(*expected));
    }
}

#[test]
fn toggling_calls_shows_the_whole_see_result_then_the_run_line_again() {
    let root = ended_run(&[
        call(1, b"see", br#"{"address":"task 28860"}"#, false),
        result(
            1,
            "task 28860 · waiting to retry\nrequested by: task 28859, jig's core children become private to the engine\nexecutor: a job, kind 6\ndelegates: 0 live\nsee: task 28860 activity · task 28860 tree\n",
            false,
        ),
        c::Block::Text(text(b"There are five goals in flight.")),
    ]);
    let mut tui = run_tui();
    tui.step(Told::Calls);
    let mut view = view();
    let frame = run_frame(&mut view, &tui, &root, RUN_BEGAN);
    let printed = frame.text();
    let expected = [
        "▸ see task 28860",
        "  └  task 28860 · waiting to retry",
        "     requested by: task 28859, jig's core children become private to the engine",
        "     executor: a job, kind 6",
        "     delegates: 0 live",
        "",
        "✦ There are five goals in flight.",
    ];
    frame_rows(&printed, "▸ see", &expected);
    assert_eq!(f::find(view.tree(), Role::Text, b"see").styles.as_slice(), &[look::NAME]);
    let tree = view.tree();
    let first = f::find(tree, Role::Text, "task 28860 · waiting to retry".as_bytes());
    let item = &tree.nodes()[f::index(tree, first.id) - 1];
    assert_eq!(item.role, Role::Item);
    assert_eq!(item.styles.as_slice(), &[look::RESULT]);
    let (row, _) = frame_row(&printed, "waiting to retry");
    let palette = crate::theme::palette(Scheme::Dark);
    assert_eq!(frame.row(row).unwrap()[2].paint.fore, Some(palette[3].1));
    let dim = palette[2].1;
    for (offset, line) in expected[1..5].iter().enumerate() {
        for cell in &frame.row(row + u16::try_from(offset).unwrap()).unwrap()[5..line.chars().count()] {
            assert_eq!(cell.paint.fore, Some(dim));
        }
    }

    tui.step(Told::Calls);
    let frame = run_frame(&mut view, &tui, &root, RUN_BEGAN);
    frame_rows(&frame.text(), "▸ Read task", &["▸ Read task 28860  8 s", "", "✦ There are five goals in flight."]);
    assert_eq!(skein_lib::bytes::find(&frame.text(), "└".as_bytes()), None);
}

#[test]
fn shown_result_lines_and_wraps_hang_five_columns_in() {
    // The width of the wrapped result in pages/chat.md, 1, with room for the foot.
    const SIZE: skein_ui_screen::Size = skein_ui_screen::Size { columns: 120, rows: RUN_FRAME.rows };
    const FIRST: &str = "task 19179, A task's record keeps one part per kind of executor · a goal · idle. Each kind has a private state and its own lifecycle.";
    const SECOND: &str = "report: The design is written and four steps are being built in order: the executor part with a person's and a procedure's state, then a hosted run, then an …";
    let summary = skein_lib::bytes::concat(&[FIRST.as_bytes(), b"\n", SECOND.as_bytes()]);
    let root = ended_run(&[
        call(1, b"see", br#"{"address":"task 19179"}"#, false),
        c::Block::Result { call: 1, summary: text(&summary), failed: false },
    ]);
    let mut tui = run_tui();
    tui.step(Told::Size { columns: SIZE.columns });
    tui.step(Told::Calls);
    let mut view = view();
    let frame = run_frame_at(&mut view, &tui, &root, RUN_BEGAN, SIZE);
    frame_rows(
        &frame.text(),
        "▸ see task 19179",
        &[
            "▸ see task 19179",
            "  └  task 19179, A task's record keeps one part per kind of executor · a goal · idle. Each kind has a private state and",
            "     its own lifecycle.",
            "     report: The design is written and four steps are being built in order: the executor part with a person's and a",
            "     procedure's state, then a hosted run, then an …",
        ],
    );
    for line in [FIRST, SECOND] {
        f::find(view.tree(), Role::Text, line.as_bytes());
    }
}

#[test]
fn shown_calls_keep_order_outcomes_and_failed_result_lines() {
    let mut absent = call(2, b"list", br#"{"path":"src"}"#, false);
    if let c::Block::Call(call) = &mut absent {
        call.outcome = None;
    }
    let root = ended_run(&[
        call(1, b"read", br#"{"path":"src/lib.rs"}"#, false),
        result(1, "src/lib.rs: lines 1–3\n\nsee: literal text from the file\n\n", false),
        absent,
        call(3, b"settings", b"{}", true),
        result(3, "not permitted\nask an administrator\n\n", true),
        call(4, b"read_docs", br#"{"topic":"index"}"#, false),
        c::Block::Text(text(b"Those are the results.")),
    ]);
    let mut tui = run_tui();
    tui.step(Told::Calls);
    let mut view = view();
    let frame = run_frame(&mut view, &tui, &root, RUN_BEGAN);
    frame_rows(
        &frame.text(),
        "▸ read src",
        &[
            "▸ read src/lib.rs",
            "  └  src/lib.rs: lines 1–3",
            "",
            "     see: literal text from the file",
            "",
            "▸ list src",
            "",
            "▸ settings the inventory",
            "  └  failed: not permitted",
            "     ask an administrator",
            "",
            "▸ read_docs index",
            "  └  denied",
            "     private details",
            "",
            "✦ Those are the results.",
        ],
    );
    for words in [b"failed: not permitted".as_slice(), b"ask an administrator"] {
        assert_eq!(f::find(view.tree(), Role::Text, words).styles.as_slice(), &[look::RUN_FAILED]);
    }
}

#[test]
fn only_the_shown_call_under_way_blinks() {
    let root = root(&Input {
        working: true,
        rows: Box::new([turn(&[
            call(1, b"see", br#"{"address":"task 2"}"#, false),
            result(1, "task 2 · done\nfinished earlier", false),
        ])]),
        current: Some(current_call(b"see", br#"{"address":"task 3"}"#, Some(Wall::EPOCH))),
        ..Input::empty()
    });
    let mut tui = run_tui();
    tui.step(Told::Calls);
    let mut view = view();
    for (millis, mark, style, next) in
        [(599, "▸ see task 3", look::RUN, 600), (600, "  see task 3", look::RUN_OFF, 1200)]
    {
        let frame = run_frame(&mut view, &tui, &root, after_run_began(millis));
        let printed = frame.text();
        frame_rows(
            &printed,
            "▸ see task 2",
            &["▸ see task 2", "  └  task 2 · done", "     finished earlier", "", mark],
        );
        assert_eq!(f::find(view.tree(), Role::Item, b"see task 3").styles.as_slice(), &[style]);
        let (row, _) = frame_row(&printed, mark);
        assert_eq!(frame_row(&printed, "└").0 + 3, row);
        assert_eq!(skein_lib::bytes::count(&printed, "└".as_bytes(), 2), 1);
        assert_eq!(skein_lib::bytes::find(&printed, b"Reading"), None);
        assert_eq!(view.tick(), Some(after_run_began(next)));
    }
}

#[test]
fn shown_calls_leave_an_accepted_finish_as_the_reply() {
    let root = ended_run(&[c::Block::Text(text(b"The change is ready.")), result(1, "accepted", false)]);
    let mut tui = run_tui();
    tui.step(Told::Calls);
    let printed = run_frame(&mut view(), &tui, &root, RUN_BEGAN).text();
    assert_eq!(frame_row(&printed, "ready").1, "✦ The change is ready.");
    for absent in ["▸", "└", "finish", "accepted"] {
        assert_eq!(skein_lib::bytes::find(&printed, absent.as_bytes()), None);
    }
}

#[test]
fn showing_calls_keeps_cards_and_text_but_not_their_calls_or_document_writes() {
    let key = c::ProposalKey { proposer: c::Proposer::Task(TASK), number: 13 };
    let mut delegated = call(1, b"delegate", br#"{"title":"Check the records"}"#, false);
    if let c::Block::Call(call) = &mut delegated {
        call.objects = List::from_boxed(Box::new([c::ObjectKey::Task(DELEGATE)]));
    }
    let mut proposed = call(2, b"propose", br#"{"reason":"Use plain conditions"}"#, false);
    if let c::Block::Call(call) = &mut proposed {
        call.objects = List::from_boxed(Box::new([c::ObjectKey::Proposal(key)]));
    }
    let root = root(&Input {
        proposal: true,
        rows: Box::new([
            turn(&[
                delegated,
                proposed,
                note_call(b"document", "Note 1 revision 1 written · 7 lines".as_bytes(), false),
                c::Block::Text(text(b"Please review the proposal.")),
            ]),
            line(
                2,
                c::Activity::Decided {
                    revision: 1,
                    proposal: Some(c::DecidedProposal { number: key.number, made: true }),
                },
            ),
        ]),
        ..Input::empty()
    });
    let mut view = view();
    let mut tui = run_tui();
    let folded = run_frame(&mut view, &tui, &root, RUN_BEGAN).text();
    tui.step(Told::Calls);
    let opened = run_frame(&mut view, &tui, &root, RUN_BEGAN).text();
    for words in ["Please review the proposal.", "Check the records", "Use plain conditions"] {
        let (folded_row, folded_words) = frame_row(&folded, words);
        assert!(folded_words.starts_with("✦ "));
        assert_eq!(frame_row(&opened, words), (folded_row, folded_words));
    }
    for absent in ["▸", "└", "Note 1 revision 1 written"] {
        assert_eq!(skein_lib::bytes::find(&opened, absent.as_bytes()), None);
    }
}
