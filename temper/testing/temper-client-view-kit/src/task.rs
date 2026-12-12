use super::*;
use jig_client::contract as c;
use skein_lib::{Env, Queue, Time, Token};
pub const EXCHANGES: u32 = 8;
pub const SPENT: u64 = 7;
pub const BELOW: u64 = 2;
#[must_use]
pub fn document() -> c::Task {
    let mut record = jig_client_test_records::task_record();
    record.chip = jig_client_test_records::owner_waiting_chip_record();
    let record = record;
    let link = jig_client_protocol_link::Limits::new(limits().client.domain, EXCHANGES).expect("link");
    let mut task = jig_client_protocol_link::translate::documents::task(record, &link).expect("task");
    let c::ChipPhaseFacts { phase, .. } = task.chip.details.as_mut();
    *phase = c::ChipPhase::Active(c::RunStage::Idle);
    task.budget.numbers.spent = SPENT;
    task.budget.numbers.spent_below = BELOW;
    task
}
pub const TASK: u64 = 9;
pub const EMPTY: u32 = 0;
pub const NO_TIME: Time = Time::ZERO;
pub const AT_EPOCH: Wall = Wall::EPOCH;
#[must_use]
pub fn tree() -> c::Delivery {
    c::Delivery::Tree(Box::new(c::Tree {
        root: {
            let mut chip = document().chip;
            chip.task = TASK;
            chip
        },
        rows: List::with_capacity(EMPTY),
        folded: List::with_capacity(EMPTY),
        held_below: 0,
        next: None,
    }))
}
#[must_use]
pub fn root(executor: c::ChipExecutor, priority: Option<u32>) -> temper_client_domain::Domain {
    root_with_hold(executor, priority, false)
}
#[must_use]
pub fn held_root() -> temper_client_domain::Domain {
    root_with_hold(c::ChipExecutor::Agent { charter: 1, scope: None, kind: None }, Some(1), true)
}
#[must_use]
pub fn root_with_hold(executor: c::ChipExecutor, priority: Option<u32>, held: bool) -> temper_client_domain::Domain {
    let mut document = document();
    document.chip.task = TASK;
    document.chip.executor = executor;
    document.priority = priority;
    if held {
        phase(
            &mut document,
            c::ChipPhase::Held {
                reason: c::HoldCategory::Failures { class: c::HoldFailure::Run },
                revision: HOLD_REVISION.value,
            },
        );
        document.hold = Some(Box::new(c::ChipHold {
            placed: None,
            words: None,
            circle: None,
            account: None,
            source: None,
            reason: c::HoldCategory::Failures { class: c::HoldFailure::Run },
            revision: HOLD_REVISION.value,
            before: c::PriorPhase::Active(c::RunStage::Idle),
            escalation: None,
            tries: c::FailureTries {
                transient: 0,
                permanent: 0,
                run: 2,
                agent: 0,
                lost: 0,
                invalid: 0,
                infrastructure: 0,
            },
            hold_wait_since: None,
        }));
        document.acts = List::with_capacity(ONE_OFFER);
        document
            .acts
            .push(c::Offered {
                act: c::ActKind::Release,
                admission: c::Admission::Allowed,
                effect: Some(c::Effect::Release(c::ReleaseEffect::RunAgain)),
            })
            .expect("release");
    }
    supplied_root(document, held)
}
#[must_use]
pub fn root_with(mut document: c::Task) -> temper_client_domain::Domain {
    document.chip.task = TASK;
    document.chip.executor = c::ChipExecutor::Agent { charter: 1, scope: None, kind: None };
    document.priority = Some(1);
    supplied_root(document, false)
}
#[must_use]
pub fn supplied_root(document: c::Task, held: bool) -> temper_client_domain::Domain {
    supplied_root_watching(document, held).0
}
#[must_use]
pub fn supplied_root_watching(document: c::Task, held: bool) -> (temper_client_domain::Domain, Token) {
    let (root, watch, _) = supplied_root_with_forges(document, held);
    (root, watch)
}
#[must_use]
pub fn supplied_root_with_forges(document: c::Task, held: bool) -> (temper_client_domain::Domain, Token, Token) {
    use jig_client::{Event as E, Up};
    let limits = domain_limits();
    let (mut root, _, watch, tree_watch, _, forges) = super::root_at_with_forges(
        temper_client_domain::Address::Task { task: document.chip.task },
        &limits,
        b"Shop",
        None,
        None,
        None,
    );
    let card = document.clone();
    let mut tree = tree();
    if let c::Delivery::Tree(value) = &mut tree {
        value.root.task = document.chip.task;
    }
    if held && let c::Delivery::Tree(value) = &mut tree {
        value.root.phase = c::Phase::Held;
    }
    let mut out = Queue::uncapped();
    let env = Env { now: NO_TIME, wall: AT_EPOCH, limits };
    temper_client_domain::step(
        &mut root,
        &env,
        temper_client_domain::Event::Client {
            event: E::Up {
                up: Up::Watched {
                    watch: watch.expect("task watch"),
                    event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(document))),
                },
            },
        },
        &mut out,
    );
    if let Some(watch) = tree_watch {
        temper_client_domain::step(
            &mut root,
            &env,
            temper_client_domain::Event::Client {
                event: E::Up { up: Up::Watched { watch, event: c::WatchEvent::Delivered(tree) } },
            },
            &mut out,
        );
    }
    if held {
        while let Some(request) = out.pop() {
            if let temper_client_domain::Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down: jig_client::Down::Read { read, what: jig_client::Readable::Jig(c::Read::Task { .. }) },
                    },
            } = request
            {
                root_event(
                    &mut root,
                    temper_client_domain::Event::Client {
                        event: E::Up {
                            up: Up::ReadDone {
                                read,
                                result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Task(Box::new(
                                    card,
                                )))),
                            },
                        },
                    },
                );
                break;
            }
        }
    }
    (root, watch.expect("task watch"), forges.expect("Forges watch"))
}

pub const HOLD_REVISION: c::Revision = c::Revision { value: 7 };
pub const ONE_OFFER: u32 = 1;

pub const RUN_ATTEMPT: u64 = 2;
pub const RUN_SINCE: Wall = Wall::from_nanos(1_792_640_880_000_000_000);
#[must_use]
pub fn delegate() -> c::Task {
    let mut task = document();
    task.chip.task = TASK;
    task.chip.executor = c::ChipExecutor::Agent { charter: 1, scope: None, kind: None };
    task.chip.title = document_words(b"Refresh token handling");
    task.priority = None;
    task.requester = c::Requester::Task(12);
    task.lineage_chips = List::with_capacity(2);
    let mut ancestor = task.chip.clone();
    ancestor.task = 3;
    ancestor.title = document_words(b"The root goal");
    task.lineage_chips.push(ancestor).expect("ancestor");
    let mut parent = task.chip.clone();
    parent.task = 12;
    parent.title = document_words(b"Rotate the credentials");
    task.lineage_chips.push(parent).expect("parent");
    task.spec.specification.words = document_words(b"Rotate tokens **safely**.");
    task.waits_on = c::WaitsOn::Nothing;
    task.hold = None;
    task.result = None;
    task.dependencies = List::with_capacity(0);
    task.activity = 1;
    phase(&mut task, c::ChipPhase::Active(c::RunStage::Running { attempt: RUN_ATTEMPT }));
    let c::ChipPhaseFacts { details, .. } = task.chip.details.as_mut();
    details.attempt = Some(RUN_ATTEMPT);
    details.run_since = Some(RUN_SINCE);
    details.ending = None;
    details.observation = Some(c::ChipObservation {
        channel: Token::new(1),
        work: c::ChipWork::Writing,
        since: RUN_SINCE,
        reported_at: RUN_SINCE,
        started: None,
    });
    task
}
#[must_use]
pub fn document_words(bytes: &[u8]) -> c::DocumentText {
    c::DocumentText::complete(c::Text::new(Box::from(bytes), 32).expect("document words"))
}
pub fn phase(task: &mut c::Task, phase: c::ChipPhase) {
    task.chip.phase = phase.compact();
    let c::ChipPhaseFacts { phase: old, .. } = task.chip.details.as_mut();
    *old = phase;
}
#[must_use]
pub fn agent_root(document: c::Task, tree: Option<c::Delivery>, conversation: bool) -> temper_client_domain::Domain {
    agent_root_with_page(document, tree, activity(conversation))
}
#[must_use]
pub fn agent_root_with_page(
    document: c::Task,
    tree: Option<c::Delivery>,
    page: c::ActivityPage,
) -> temper_client_domain::Domain {
    agent_root_for(document, tree, page, fixture_me(b"Shop").party.number, TASK)
}
#[must_use]
pub fn agent_root_as(
    document: c::Task,
    tree: Option<c::Delivery>,
    page: c::ActivityPage,
    party: u64,
) -> temper_client_domain::Domain {
    let number = document.chip.task;
    agent_root_for(document, tree, page, party, number)
}
#[must_use]
pub fn agent_root_for(
    document: c::Task,
    tree: Option<c::Delivery>,
    page: c::ActivityPage,
    party: u64,
    number: u64,
) -> temper_client_domain::Domain {
    agent_root_with_findings(document, tree, page, party, number, None)
}
/// A task page with its project's findings, for fixtures of roles from files.
#[must_use]
pub fn role_root(
    document: c::Task,
    findings: &temper_client_protocol_wire::v1::Findings,
) -> temper_client_domain::Domain {
    let number = document.chip.task;
    agent_root_with_findings(document, None, activity(false), fixture_me(b"Shop").party.number, number, Some(findings))
}
#[expect(clippy::too_many_lines, reason = "the fixture dispatch answers a task page’s reads in one pump")]
fn agent_root_with_findings(
    document: c::Task,
    tree: Option<c::Delivery>,
    page: c::ActivityPage,
    party: u64,
    number: u64,
    findings: Option<&temper_client_protocol_wire::v1::Findings>,
) -> temper_client_domain::Domain {
    use jig_client::{Event as E, Up};
    use temper_client_domain::{Event, Request};
    let mut reader = fixture_me(b"Shop");
    reader.party.number = party;
    let limits = domain_limits();
    let env = Env { now: NO_TIME, wall: AT_EPOCH, limits };
    let mut root = temper_client_domain::unlinked(&limits, SEED);
    let mut out = Queue::uncapped();
    temper_client_domain::step(
        &mut root,
        &env,
        Event::Start {
            address: temper_client_domain::Address::Task { task: number },
            kept: List::with_capacity(0),
            with: None,
        },
        &mut out,
    );
    for event in [
        E::StartUnlinked { kept: List::with_capacity(0) },
        E::SignIn { with: jig_client::With::Transport },
        E::Up { up: Up::Served { served: true } },
        E::Up {
            up: Up::Watched {
                watch: skein_lib::Token::new(0),
                event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(reader))),
            },
        },
    ] {
        temper_client_domain::step(&mut root, &env, Event::Client { event }, &mut out);
    }
    for _ in 0..256 {
        let Some(request) = out.pop() else { return root };
        let up = match request {
            Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down:
                            jig_client::Down::Open { watch, subject: jig_client::Watchable::Family { record, .. }, .. },
                    },
            } if findings.is_some() => {
                use temper_client_protocol_wire::{self as wire, v1 as w};
                let findings = findings.unwrap();
                let Some(watching) = wire::decode_watching(&record.bytes, &w::CEILINGS) else { continue };
                let w::Watch::Findings(subject) = watching.watch else { continue };
                assert_eq!(subject.project, document.project);
                Some(Up::FamilyDelivered {
                    watch,
                    record: jig_client::Family {
                        family: wire::FORGE,
                        version: wire::CLIENT_VERSION,
                        bytes: wire::findings(findings),
                    },
                    digest: [0; 32],
                })
            }
            Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down: jig_client::Down::Open { watch, subject: jig_client::Watchable::Jig(subject), .. },
                    },
            } => {
                let value = match subject {
                    c::Subject::Task { task } if task == number => Some(c::Delivery::Task(Box::new(document.clone()))),
                    c::Subject::Tree { .. } => tree.clone(),
                    c::Subject::Task { .. }
                    | c::Subject::Me
                    | c::Subject::Chips { .. }
                    | c::Subject::Inbox { .. }
                    | c::Subject::Tasks { .. }
                    | c::Subject::Run { .. }
                    | c::Subject::Deployment
                    | c::Subject::Settings
                    | c::Subject::Terminal { .. }
                    | c::Subject::Summary { .. }
                    | c::Subject::Accounts => None,
                };
                let Some(value) = value else { continue };
                Some(Up::Watched { watch, event: c::WatchEvent::Delivered(value) })
            }
            Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down: jig_client::Down::Read { read, what: jig_client::Readable::Jig(c::Read::Activity { .. }) },
                    },
            } => Some(Up::ReadDone {
                read,
                result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Activity(Box::new(page.clone())))),
            }),
            Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down: jig_client::Down::Read { read, what: jig_client::Readable::Jig(c::Read::Task { task }) },
                    },
            } if task == number => Some(Up::ReadDone {
                read,
                result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Task(Box::new(document.clone())))),
            }),
            Request::Client { .. }
            | Request::Unlinked { .. }
            | Request::Show { .. }
            | Request::Leave { .. }
            | Request::SignOut
            | Request::Dropped { .. }
            | Request::Screen { .. }
            | Request::KeepLook { .. }
            | Request::Pick { .. }
            | Request::Save { .. }
            | Request::KeepSignIn { .. }
            | Request::Tab { .. }
            | Request::Copy { .. }
            | Request::Push(_)
            | Request::Fact { .. } => None,
        };
        if let Some(up) = up {
            temper_client_domain::step(&mut root, &env, Event::Client { event: E::Up { up } }, &mut out);
        }
    }
    panic!("the task page’s fixture did not settle: {:?}", out.pop());
}
#[must_use]
pub fn activity(conversation: bool) -> c::ActivityPage {
    let mut rows = List::with_capacity(1);
    if conversation {
        let mut blocks = List::with_capacity(2);
        blocks
            .push(c::Block::Text(c::Text::new(Box::from(*b"Checking the credentials."), 32).expect("turn text")))
            .expect("text");
        blocks
            .push(c::Block::Call(c::Call {
                number: 1,
                tool: c::Text::new(Box::from(*b"delegate"), 32).expect("tool"),
                input: c::Text::new(Box::from(*b"Review the change"), 32).expect("input"),
                outcome: Some(c::Text::new(Box::from(*b"Delegated tasks: 17"), 32).expect("outcome")),
                failed: false,
                answer: None,
                objects: {
                    let mut objects = List::with_capacity(1);
                    objects.push(c::ObjectKey::Task(17)).expect("delegate");
                    objects
                },
                parts: List::with_capacity(0),
            }))
            .expect("call");
        let mut messages = List::with_capacity(1);
        messages.push(c::Message { speaker: c::Speaker::Assistant, blocks }).expect("message");
        rows.push(temper_fixtures::client_documents::turn(
            1,
            RUN_SINCE,
            c::TurnName { attempt: RUN_ATTEMPT, number: 1 },
            c::TurnRead::Decoded(c::Turn {
                context_reference: None,
                messages,
                kind: c::TurnKind::Ordinary,
                used: c::Usage { input: 0, output: 0, cached: 0, cache_written: 0 },
                spent: 0,
                read_through: None,
                llm: None,
                cut: false,
            }),
        ))
        .expect("turn");
    }
    c::ActivityPage { rows, before: None, after: None, cut: false }
}

#[must_use]
pub fn added_dependency(number: u64, by: c::Requester, keeps: bool) -> c::Dependency {
    c::Dependency { number, pending: keeps, added: Some(c::DependencyAdded { at: RUN_SINCE, by }), keeps, status: None }
}
#[must_use]
pub fn amended_dependency_facts() -> List<c::Dependency> {
    let added_by_viewer = added_dependency(17, c::Requester::Person(73), true);
    let added_by_task = added_dependency(23, c::Requester::Task(7), false);
    let original = c::Dependency { number: 13, pending: true, added: None, keeps: true, status: None };
    let mut facts = List::with_capacity(3);
    for fact in [added_by_task, original, added_by_viewer] {
        facts.push(fact).expect("amended dependency facts");
    }
    facts
}

/// Supply the live tree before the document, then optionally answer its ended read.
#[must_use]
pub fn root_with_ended(
    document: c::Task,
    tree: c::Delivery,
    page: Option<c::TaskPage>,
) -> temper_client_domain::Domain {
    root_with_optional_tree_and_ended(document, Some(tree), page)
}

/// Optionally deliver the tree before the document, then answer its ended read.
#[must_use]
pub fn root_with_optional_tree_and_ended(
    document: c::Task,
    tree: Option<c::Delivery>,
    page: Option<c::TaskPage>,
) -> temper_client_domain::Domain {
    root_with_ended_and_held(document, tree, page, None)
}
/// As above, also answering a held delegate's card read before the ended page.
#[must_use]
pub fn root_with_ended_and_held(
    document: c::Task,
    tree: Option<c::Delivery>,
    page: Option<c::TaskPage>,
    held: Option<c::Task>,
) -> temper_client_domain::Domain {
    use jig_client::{Event as E, Up};
    use temper_client_domain::{Event, Request};
    let limits = domain_limits();
    let (mut root, _, watch, tree_watch) =
        root_at_with_tree(temper_client_domain::Address::Task { task: document.chip.task }, &limits);
    let env = Env { now: NO_TIME, wall: AT_EPOCH, limits };
    let mut out = Queue::uncapped();
    for (watch, value) in [
        (tree_watch.expect("tree watch"), tree),
        (watch.expect("task watch"), Some(c::Delivery::Task(Box::new(document)))),
    ] {
        let Some(value) = value else { continue };
        temper_client_domain::step(
            &mut root,
            &env,
            Event::Client { event: E::Up { up: Up::Watched { watch, event: c::WatchEvent::Delivered(value) } } },
            &mut out,
        );
    }
    if let Some(page) = page {
        let mut token = None;
        let mut held_token = None;
        while let Some(request) = out.pop() {
            if let Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down:
                            jig_client::Down::Read {
                                read,
                                what:
                                    jig_client::Readable::Jig(c::Read::Tasks {
                                        query: c::TaskQuery { phase: Some(c::PhaseClass::Ended), .. },
                                        ..
                                    }),
                            },
                    },
            } = request
            {
                assert!(token.is_none(), "one ended read");
                token = Some(read);
            } else if let Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down: jig_client::Down::Read { read, what: jig_client::Readable::Jig(c::Read::Task { task }) },
                    },
            } = request
                && let Some(held) = &held
                && held.chip.task == task
            {
                held_token = Some(read);
            }
        }
        if let Some(held) = held {
            root_event(
                &mut root,
                Event::Client {
                    event: E::Up {
                        up: Up::ReadDone {
                            read: held_token.expect("held card read"),
                            result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Task(Box::new(held)))),
                        },
                    },
                },
            );
        }
        temper_client_domain::step(
            &mut root,
            &env,
            Event::Client {
                event: E::Up {
                    up: Up::ReadDone {
                        read: token.expect("ended read"),
                        result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(Box::new(page)))),
                    },
                },
            },
            &mut out,
        );
    }
    root
}
