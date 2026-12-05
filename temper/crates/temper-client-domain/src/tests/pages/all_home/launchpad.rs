use super::*;
use crate::pages::findings::Counted;
use jig_client::{Readable, shapes};

const CHAT_LABEL: u32 = 7;
const GOAL_LABEL: u32 = 9;

fn offer_goals(fixture: &mut Across) {
    let mut me = fixture.root.pages().me(fixture.root.client()).expect("me delivered").clone();
    for project in me.projects.iter_mut() {
        let mut goal = project.templates.as_slice().first().expect("chat template").clone();
        goal.number = shapes::GOAL;
        goal.label = GOAL_LABEL;
        let chat = project.templates.as_slice().first().expect("chat template").clone();
        let mut ask = chat.clone();
        ask.number = pages::chats::ASKING_TEMPLATE;
        project.templates = List::from_boxed(Box::new([chat, goal, ask]));
    }
    fixture.frame_me(me);
}
fn task_subject(fixture: &Across, project: u32, tracked: Option<bool>, parts: bool) -> Watchable {
    Watchable::Jig(c::Subject::Tasks {
        query: c::TaskQuery {
            parts: if parts {
                List::from_boxed(Box::new([
                    temper_client_domain_forge::parts::asks(temper_client_protocol_wire::CHAT_PART),
                    temper_client_domain_forge::parts::asks(temper_client_protocol_wire::CHANGE_PART),
                ]))
            } else {
                List::with_capacity(0)
            },
            project: Some(project),
            requester: Some(c::Requester::Person(f::PARTY)),
            root: None,
            parent: None,
            label: Some(if tracked.is_some() { GOAL_LABEL } else { CHAT_LABEL }),
            phase: None,
            executor: None,
            tracked,
            work_roots: false,
            order: c::QueryOrder::Activity,
        },
        window: fixture.limits.client.domain.rows,
    })
}
fn project_needs(fixture: &Across) -> Watchable {
    Watchable::Jig(c::Subject::Inbox {
        window: fixture.limits.client.domain.rows,
        project: Some(FIRST),
        parts: List::from_boxed(Box::new([temper_client_domain_forge::parts::asks(wire::NEED_PART)])),
    })
}
fn inbox_watch(fixture: &Across) -> Token {
    fixture.watch(project_needs(fixture))
}
fn inbox(fixture: &mut Across, rows: List<c::InboxEntry>) -> Queue<Request> {
    let count = rows.len();
    let document = crate::tests::documents::inbox(rows, count, c::Count { value: 0, limited: false }, 0, false);
    fixture.up(Up::Watched {
        watch: inbox_watch(fixture),
        event: c::WatchEvent::Delivered(c::Delivery::Inbox(Box::new(document))),
    })
}
fn task_line(project: u32, tracked: Option<bool>) -> c::TaskLine {
    let mut line = super::super::chats::chat_line();
    line.project = project;
    line.tracked = if tracked == Some(true) { Some(1) } else { None };
    line.label = if tracked.is_some() { GOAL_LABEL } else { CHAT_LABEL };
    line
}
fn tasks(fixture: &mut Across, watch: Token, project: u32, tracked: Option<bool>, more: bool) {
    let mut rows = List::uncapped();
    rows.push(task_line(project, tracked)).expect("fixture rows grow");
    fixture.up(Up::Watched {
        watch,
        event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(c::Tasks {
            live_tail: None,
            rows,
            more,
            ended_mark: 0,
        }))),
    });
}

#[test]
fn launchpad_is_opt_in_and_applies_on_the_next_home_entry() {
    for enabled in [false, true] {
        let mut fixture = Across::new(&[FIRST, SECOND, THIRD], Address::Accounts);
        offer_goals(&mut fixture);
        assert!(fixture.root.pages().launchpad_brief().is_none(), "before Home");
        if enabled {
            fixture.event(Event::Launchpad);
        }
        fixture.go(Address::Home { project: FIRST });
        for project in [FIRST, SECOND, THIRD] {
            assert_eq!(
                fixture.watches(forge::status::watch(project, &fixture.limits.forge).expect("status subject")),
                usize::from(project == FIRST && !enabled),
                "enabled={enabled}, project={project}"
            );
        }
        assert_eq!(fixture.watches(project_needs(&fixture)), 1, "Home always reads its project needs");
        let filter = match fixture.root.pages().inbox() {
            Some(inbox) => Some(inbox.filter),
            None => None,
        };
        assert_eq!(
            filter,
            enabled.then_some(Filter { project: Some(FIRST), ..Filter::ALL }),
            "only launchpad Home keeps needs cards"
        );
        let out = inbox(&mut fixture, List::with_capacity(0));
        for request in &out {
            if let Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down: Down::Read { what: Readable::Jig(c::Read::Inbox { .. }), .. },
                    },
            } = request
            {
                panic!("neither project's Home nor an empty launchpad reads an inbox page");
            }
        }
        assert!(fixture.watches(task_subject(&fixture, FIRST, None, true)) > 0, "Home's chats");
        assert_eq!(fixture.watches(task_subject(&fixture, FIRST, None, false)), 0, "no duplicate chats");
        assert_eq!(fixture.watches(task_subject(&fixture, FIRST, Some(true), false)), 0, "no Brief goals yet");
        for (_, subject) in &fixture.opened {
            if let Watchable::Jig(c::Subject::Tasks { query: c::TaskQuery { project: None, .. }, .. }) = subject {
                panic!("no across-project task queries");
            }
        }
        assert!(fixture.root.pages().launchpad_brief().is_none());
        if !enabled {
            fixture.event(Event::Launchpad);
            fixture.event(Event::Brief { shown: true });
            assert!(fixture.root.pages().launchpad_brief().is_none(), "event waits for entry");
            fixture.go(Address::Accounts);
            fixture.go(Address::Home { project: FIRST });
            let opened = fixture.event(Event::Brief { shown: true });
            assert!(fixture.root.pages().launchpad_brief().is_some(), "flag kept for next entry");
            assert_eq!(opened_statuses(&opened).as_ref(), [FIRST]);
        }
    }
}

#[test]
fn brief_and_chats_stay_live_and_separate_from_the_chat() {
    let mut fixture = Across::new(&[FIRST, SECOND, THIRD], Address::Accounts);
    offer_goals(&mut fixture);
    fixture.event(Event::Launchpad);
    fixture.go(Address::Home { project: FIRST });
    let opened = fixture.event(Event::Brief { shown: true });
    assert_eq!(opened_statuses(&opened).as_ref(), [FIRST]);
    let chats = task_subject(&fixture, FIRST, None, true);
    let goals = task_subject(&fixture, FIRST, Some(true), false);
    let chat_watch = fixture.watch(chats.clone());
    let goal_watch = fixture.watch(goals.clone());
    let inbox_handle = fixture.root.pages().inbox().expect("Home inbox").entries;
    let home_chats = fixture.root.pages().chats().unwrap().live;
    fixture
        .event(Event::LookKept { look: pages::terminal::Look { terminal: true, ..pages::terminal::Look::default() } });
    let owned = launchpad_watches(&fixture);
    tasks(&mut fixture, chat_watch, FIRST, None, false);
    let brief = fixture.root.pages().launchpad_brief().expect("Brief reads are open");
    assert!(brief.goals(fixture.root.client()).is_none(), "goals still unknown");
    fixture.ack();
    let out = fixture.go(Address::Chat { task: f::acts::TASK });
    for watch in closes(&out) {
        assert!(!owned.contains(&watch), "Home watch {watch:?} stays open");
    }
    assert!(fixture.root.pages().home().is_none());
    assert!(fixture.root.pages().launchpad_brief().is_none());
    waiting_chat(&mut fixture);
    let chat_inbox = fixture.root.pages().inbox().expect("the waiting chat reads its own inbox");
    assert_eq!(chat_inbox.filter.goal, Some(f::acts::TASK));
    assert_ne!(chat_inbox.entries, inbox_handle);
    assert!(fixture.root.client().document(inbox_handle).is_some());
    assert_ne!(fixture.root.pages().chats().unwrap().live, home_chats);

    let row = f::inbox_entry(f::acts::QUESTION, c::InboxGroup::Questions, FIRST, 0);
    inbox(&mut fixture, List::from_boxed(Box::new([row])));
    fixture.up(tasks_frame(chat_watch, List::with_capacity(0), false));
    tasks(&mut fixture, goal_watch, FIRST, Some(true), false);
    let returned = fixture.go(Address::Home { project: FIRST });
    for request in &returned {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Open { .. } } } = request {
            panic!("a watch reopens on return: {request:?}");
        }
    }
    for watch in closes(&returned) {
        assert!(!owned.contains(&watch), "Home watch {watch:?} stays open");
    }
    let pages = fixture.root.pages();
    let client = fixture.root.client();
    assert!(pages.chats().unwrap().live(client).unwrap().is_empty(), "chat delivery while away");
    let goals = pages.launchpad_brief().unwrap().goals(client).unwrap();
    assert!(!goals.more);
    assert_eq!(goals.rows.as_slice(), &[task_line(FIRST, Some(true))]);
    assert_eq!(fixture.root.pages().inbox().unwrap().entries, inbox_handle);
    assert_eq!(
        pages::launchpad::needs(&fixture.root, FIRST),
        Needs::Count { count: 1, cut: false, findings: Counted::default() }
    );
}

fn waiting_chat(fixture: &mut Across) {
    let task = f::acts::TASK;
    let mut document = f::chat::task();
    document.chip.task = task;
    document.project = FIRST;
    document.run_wait = None;
    document.chip.phase = c::Phase::Idle;
    f::chat::phase(&mut document, c::ChipPhase::Active(c::RunStage::Idle));
    document.waits_on =
        c::WaitsOn::Party { whom: c::Whom::Person(f::PARTY), entries: 1, task, kind: c::WaitedFor::Question };
    fixture.up(Up::Watched {
        watch: fixture.watch(Watchable::Jig(c::Subject::Task { task })),
        event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(document))),
    });
}

fn launchpad_watches(fixture: &Across) -> [Token; 7] {
    [
        fixture.status_watch(FIRST),
        inbox_watch(fixture),
        fixture.watch(task_subject(fixture, FIRST, Some(true), false)),
        fixture.watch(task_subject(fixture, FIRST, None, true)),
        roles_watch(fixture),
        fixture.decided_watch(FIRST),
        fixture.watch(forge::findings::watch(FIRST, &fixture.limits.forge).unwrap()),
    ]
}

#[test]
fn changing_project_or_returning_to_start_releases_kept_watches() {
    for (address, project) in
        [(Address::Home { project: SECOND }, Some(SECOND)), (Address::Inbox { filter: Filter::ALL }, None)]
    {
        let mut fixture = Across::new(&[FIRST, SECOND], Address::Accounts);
        offer_goals(&mut fixture);
        fixture.event(Event::Launchpad);
        fixture.go(Address::Home { project: FIRST });
        fixture.event(Event::Brief { shown: true });
        fixture.ack();
        let owned = launchpad_watches(&fixture);
        fixture.go(Address::Chat { task: f::acts::TASK });
        let out = fixture.go(address);
        let closed = closes(&out);
        for watch in owned {
            assert!(closed.contains(&watch), "left {watch:?} at {project:?}");
        }
        assert!(opened_statuses(&out).is_empty());
        assert!(fixture.root.pages().launchpad_brief().is_none());
        let shown = fixture.event(Event::Brief { shown: true });
        assert_eq!(opened_statuses(&shown).as_ref(), project.as_slice());
        if let Some(project) = project {
            assert_eq!(fixture.watches(task_subject(&fixture, project, Some(true), false)), 1);
        }
    }
}

#[test]
fn browser_home_leaves_its_reads_on_entering_chat() {
    let (mut fixture, _) = picker_home(&[FIRST], false);
    let owned = [
        fixture.status_watch(FIRST),
        inbox_watch(&fixture),
        fixture.watch(task_subject(&fixture, FIRST, None, true)),
        roles_watch(&fixture),
        fixture.decided_watch(FIRST),
        fixture.watch(forge::findings::watch(FIRST, &fixture.limits.forge).unwrap()),
    ];
    fixture.ack();
    let out = fixture.go(Address::Chat { task: f::acts::TASK });
    for watch in owned {
        assert!(closes(&out).contains(&watch), "browser Home leaves {watch:?}");
    }
}

fn own_chats(fixture: &mut Across, out: &Queue<Request>) {
    for request in out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down:
                        Down::Read {
                            read,
                            what: Readable::Jig(c::Read::Tasks { query: c::TaskQuery { project: Some(FIRST), .. }, .. }),
                        },
                },
        } = request
        {
            fixture.up(Up::ReadDone {
                read: *read,
                result: Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(Box::new(c::TaskPage {
                    ended_mark: 0,
                    live: List::uncapped(),
                    live_after: None,
                    ended: c::EndedGroup::None,
                })))),
            });
        }
    }
    let watch = fixture.watch(task_subject(fixture, FIRST, None, true));
    tasks(fixture, watch, FIRST, None, false);
}

fn picker_home(projects: &[u32], launchpad: bool) -> (Across, Queue<Request>) {
    let mut fixture = Across::new(projects, Address::Accounts);
    if launchpad {
        fixture.event(Event::Launchpad);
    }
    let out = fixture.go(Address::Home { project: FIRST });
    (fixture, out)
}

fn picker_status(fixture: &mut Across, project: u32, landed: Option<u64>, main: Option<u64>) -> Queue<Request> {
    let mut document = f::status::document(0, 0, None);
    document.project = project;
    document.last_landed = landed;
    document.last_main = main;
    fixture.family(fixture.status_watch(project), wire::project_status(&document))
}

fn ready_home(launchpad: bool) -> (Across, Queue<Request>) {
    let (mut fixture, out) = picker_home(&[FIRST, SECOND, THIRD], launchpad);
    own_chats(&mut fixture, &out);
    assert!(looks(&fixture.frame(&[FIRST, SECOND, THIRD])).is_empty(), "forge unsettled");
    if !launchpad {
        // An ended project ways watch settles the step without completing it.
        let ways = fixture.watch(pages::project_ways::watch(FIRST, &fixture.limits.forge).unwrap());
        fixture.up(Up::Watched { watch: ways, event: c::WatchEvent::Opened });
        fixture.up(Up::WatchEnded { watch: ways, end: c::WatchEnd::SubjectEnded });
    }
    assert!(looks(&fixture.settle()).is_empty(), "root is still To begin");
    let dismissed = List::from_boxed(Box::new([w::PersonFact::ToBegin(w::ToBegin { project: FIRST })]));
    let out = fixture.family(
        fixture.watch(forge::dismissed::watch(&fixture.limits.forge).expect("dismissals subject")),
        wire::dismissals(&w::Dismissals { dismissed }),
    );
    (fixture, out)
}

#[test]
fn browser_home_watches_status_and_looks_without_brief() {
    let (fixture, ready) = ready_home(false);
    assert_eq!(fixture.watches(forge::status::watch(FIRST, &fixture.limits.forge).unwrap()), 1);
    assert_eq!(looks(&ready).as_ref(), [FIRST], "browser Home does not wait for status to look");
    assert!(fixture.root.pages().launchpad_brief().is_none());
}

#[test]
fn launchpad_looks_only_at_the_root_project() {
    let (mut fixture, entered) = picker_home(&[FIRST, SECOND, THIRD], true);
    assert!(looks(&entered).is_empty());
    assert!(looks(&fixture.event(Event::Brief { shown: true })).is_empty());
    assert_eq!(
        looks(&picker_status(&mut fixture, FIRST, None, None)).as_ref(),
        [FIRST],
        "Brief's entry look does not wait on the closed chats page"
    );
    fixture.told(last_key(&fixture), family_answer(w::Outcome::Looked));
    assert!(looks(&fixture.event(Event::Projects { open: true })).is_empty(), "no looks on opening the list");
    for project in [FIRST, SECOND, THIRD] {
        assert_eq!(fixture.watches(forge::status::watch(project, &fixture.limits.forge).unwrap()), 1);
    }
    for project in [SECOND, THIRD] {
        assert!(looks(&picker_status(&mut fixture, project, None, None)).is_empty(), "no looks on delivery");
    }
    assert!(looks(&fixture.settle()).is_empty(), "no second look");
    assert!(looks(&fixture.frame(&[FIRST, SECOND, THIRD])).is_empty(), "no look across projects");
}

#[test]
fn launchpad_looks_only_while_brief_shows_and_keeps_its_sitting() {
    use skein_lib::{Duration, Time};
    const LOOK_INTERVAL: Duration = Duration::from_secs(10 * 60); // Home's recurring look.
    const LANDED_ON_ENTRY: u64 = 3;
    const SEEN_ON_ENTRY: u64 = 1;
    const LANDED_ON_RETURN: u64 = 5;
    const LANDINGS_SINCE_ENTRY: u64 = 4; // Delivered main 5 less the entry's seen_main 1.
    let (mut fixture, ready) = ready_home(true);
    assert!(looks(&ready).is_empty(), "no look at start");
    let opened = fixture.event(Event::Brief { shown: true });
    assert_eq!(opened_statuses(&opened).as_ref(), [FIRST]);
    assert!(looks(&opened).is_empty(), "no look before status");
    let watched = fixture.status_watch(FIRST);
    let mut status = f::status::document(LANDED_ON_ENTRY, SEEN_ON_ENTRY, Some(LANDED_ON_ENTRY));
    status.project = FIRST;
    assert_eq!(looks(&fixture.family(watched, wire::project_status(&status))).as_ref(), [FIRST]);
    fixture.told(last_key(&fixture), family_answer(w::Outcome::Looked));

    let mut env = f::env(&fixture.limits);
    env.now = Time::from_nanos(LOOK_INTERVAL.as_nanos() - 1);
    let mut out = Queue::uncapped();
    crate::fire(&mut fixture.root, &env, &mut out);
    assert!(looks(&out).is_empty(), "no renewal before ten minutes");
    env.now = Time::ZERO.saturating_add(LOOK_INTERVAL);
    out.clear();
    crate::fire(&mut fixture.root, &env, &mut out);
    assert_eq!(looks(&out).as_ref(), [FIRST], "a recurring look at ten minutes");
    fixture.told(last_key(&fixture), family_answer(w::Outcome::Looked));
    assert!(looks(&fixture.event(Event::Brief { shown: false })).is_empty());
    env.now = env.now.saturating_add(LOOK_INTERVAL);
    out.clear();
    crate::fire(&mut fixture.root, &env, &mut out);
    assert!(looks(&out).is_empty(), "no renewal on another tab");
    out.clear();
    crate::step(&mut fixture.root, &env, Event::Brief { shown: true }, &mut out);
    assert!(opened_statuses(&out).is_empty());
    assert_eq!(looks(&out).as_ref(), [FIRST], "one look when shown again");
    fixture.go(Address::Chat { task: f::acts::TASK });
    status.previous = Some(250);
    status.landed = LANDED_ON_RETURN;
    status.main = LANDED_ON_RETURN;
    status.seen = LANDED_ON_RETURN;
    status.seen_main = LANDED_ON_RETURN;
    assert!(looks(&fixture.family(watched, wire::project_status(&status))).is_empty());

    env.now = env.now.saturating_add(LOOK_INTERVAL);
    out.clear();
    crate::fire(&mut fixture.root, &env, &mut out);
    assert!(looks(&out).is_empty(), "the entry's deadline is quiet while away");
    out.clear();
    let place = Place::Address(Address::Home { project: FIRST });
    crate::step(&mut fixture.root, &env, Event::Went { place }, &mut out);
    assert!(looks(&out).is_empty(), "return alone does not count as showing Brief");
    out.clear();
    crate::step(&mut fixture.root, &env, Event::Brief { shown: true }, &mut out);
    assert_eq!(looks(&out).as_ref(), [FIRST], "one look on the report that shows Brief");
    let facts = pages::home::facts(&fixture.root, FIRST, Wall::EPOCH);
    assert_eq!(facts.landed_since(), LANDINGS_SINCE_ENTRY);
    assert_eq!(facts.brief().unwrap().main, LANDED_ON_ENTRY);
    assert_eq!(pages::next_deadline(fixture.root.pages()), Some(env.now.saturating_add(LOOK_INTERVAL)));
}

#[test]
fn project_picker_activity_distinguishes_unread_empty_and_dated() {
    const OLDER: u64 = 10;
    const NEWER: u64 = 20;
    let (mut fixture, _) = picker_home(&[FIRST, SECOND, THIRD], true);
    fixture.event(Event::Projects { open: true });
    assert_eq!(pages::launchpad::activity(&fixture.root, SECOND), None);
    for (landed, main, expected) in [
        (Some(OLDER), Some(NEWER), Some(Wall::from_nanos(NEWER))),
        (Some(NEWER), Some(OLDER), Some(Wall::from_nanos(NEWER))),
        (None, None, None),
    ] {
        picker_status(&mut fixture, SECOND, landed, main);
        assert_eq!(pages::launchpad::activity(&fixture.root, SECOND), Some(expected));
    }
}

#[test]
fn closing_the_project_picker_unwatches_only_other_statuses() {
    let (mut fixture, _) = picker_home(&[FIRST, SECOND, THIRD], true);
    fixture.event(Event::Projects { open: true });
    fixture.ack();
    let expected = [fixture.status_watch(SECOND), fixture.status_watch(THIRD)];
    assert_eq!(closes(&fixture.event(Event::Projects { open: false })).as_ref(), expected);
}

#[test]
fn home_exit_and_return_release_and_remake_picker_reads() {
    let (mut fixture, _) = picker_home(&[FIRST, SECOND, THIRD], true);
    fixture.event(Event::Projects { open: true });
    fixture.ack();
    let others = [fixture.status_watch(SECOND), fixture.status_watch(THIRD)];
    let out = fixture.go(Address::Accounts);
    for watch in others {
        assert!(closes(&out).contains(&watch));
    }
    let out = fixture.go(Address::Home { project: FIRST });
    assert_eq!(opened_statuses(&out).as_ref(), [SECOND, THIRD]);
}

#[test]
fn opening_projects_without_launchpad_reads_no_other_statuses() {
    let (mut fixture, _) = picker_home(&[FIRST, SECOND, THIRD], false);
    assert!(opened_statuses(&fixture.event(Event::Projects { open: true })).is_empty());
}

fn opened_statuses(out: &Queue<Request>) -> Box<[u32]> {
    let mut projects = List::uncapped();
    for request in out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down:
                        Down::Open { subject: Watchable::Family { scope: c::Scope::Project(project), record, .. }, .. },
                },
        } = request
            && let w::Watch::Status(_) = wire::decode_watching(&record.bytes, &w::CEILINGS).unwrap().watch
        {
            projects.push(*project).unwrap();
        }
    }
    projects.into_boxed()
}

#[test]
fn project_picker_bounds_other_statuses_in_membership_order() {
    let mut projects = List::with_capacity(all_home::ACROSS + 2);
    projects.push(FIRST).unwrap();
    for project in (SECOND..=all_home::ACROSS + 2).rev() {
        projects.push(project).unwrap();
    }
    let bound = usize::try_from(all_home::ACROSS).unwrap();
    let projects = projects.as_slice();
    for members in [&projects[..=bound], projects] {
        let (mut fixture, _) = picker_home(members, true);
        let out = fixture.event(Event::Projects { open: true });
        assert_eq!(opened_statuses(&out).as_ref(), &projects[1..=bound]);
    }
}

#[test]
fn launchpad_reads_only_its_projects_decisions_and_findings() {
    let mut fixture = Across::new(&[FIRST, SECOND, THIRD], Address::Accounts);
    fixture.event(Event::Launchpad);
    fixture.go(Address::Home { project: FIRST });
    let watches: [fn(u32, &forge::Limits) -> Option<Watchable>; 2] = [forge::decided::watch, forge::findings::watch];
    for watch in watches {
        for project in [FIRST, SECOND, THIRD] {
            assert_eq!(fixture.watches(watch(project, &fixture.limits.forge).unwrap()), usize::from(project == FIRST));
        }
    }
}

#[test]
fn launchpad_home_counts_and_explains_its_project_needs() {
    use temper_protocol_reaches::{Class, Kind, Reach, Reason};
    let mut fixture = Across::new(&[FIRST, SECOND, THIRD], Address::Accounts);
    fixture.event(Event::Launchpad);
    fixture.go(Address::Home { project: FIRST });
    let task = f::acts::TASK;
    let c::ReadValue::Question(mut question) = f::acts::question() else { panic!("question fixture") };
    question.task.task = task;
    let mut row = f::inbox_entry(f::acts::QUESTION, c::InboxGroup::Questions, FIRST, 0);
    row.card = Some(c::Card::Question(question));
    inbox(&mut fixture, List::from_boxed(Box::new([row])));
    let reach = Reach {
        kind: Kind::Implementation,
        class: Class::Ask,
        reason: Reason::Kind,
        under: 0,
        sets: 0,
        matched: 0,
        dial: temper_protocol_reaches::Dial::AsSet,
        words: None,
    };
    let asked = List::from_boxed(Box::new([w::Asked {
        number: 1,
        task,
        at: 0,
        reach: temper_protocol_reaches::reach_record(&reach),
        answered: None,
        suggestion: None,
    }]));
    fixture.family(
        fixture.decided_watch(FIRST),
        wire::decisions(&w::Decisions { project: FIRST, rows: List::with_capacity(0), asked, cut: false }),
    );
    let root = &fixture.root;
    assert_eq!(
        pages::launchpad::needs(root, FIRST),
        Needs::Count { count: 1, cut: false, findings: Counted::default() }
    );
    let open = root.pages().needs().needs(root.pages().inbox().expect("Home inbox"), root.forge().approvals());
    let [need] = *open else { panic!("one project need") };
    assert_eq!(needs::why(root, need), Some(needs::Why::Reach { project: FIRST, reach }));
}

fn now_reads(out: &Queue<Request>) -> Box<[(u64, Token)]> {
    let mut reads = List::uncapped();
    for request in out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down:
                        Down::Read {
                            read,
                            what:
                                Readable::Jig(c::Read::Notes {
                                    scope: c::NoteScope::Task { project, task },
                                    description,
                                    after,
                                }),
                        },
                },
        } = request
        {
            assert_eq!(*project, FIRST);
            assert_eq!(description.as_ref().expect("description").bytes(), b"now");
            assert_eq!(*after, None);
            reads.push((*task, *read)).expect("fixture reads grow");
        }
    }
    reads.into_boxed()
}
fn now_answer(fixture: &mut Across, read: Token, task: u64, body: &[u8]) -> Queue<Request> {
    let text = c::DocumentText::complete(c::Text::new(body.into(), 128).expect("Now fits"));
    let note = c::Note {
        number: 1,
        revision: c::Revision { value: 1 },
        scope: c::NoteScope::Task { project: FIRST, task },
        description: c::DocumentText::complete(c::Text::new(b"now".as_slice().into(), 3).expect("description")),
        body: text,
        writer: c::NoteAuthor::Task { task, attempt: 1 },
        tasks: List::uncapped(),
        changed: Some(Wall::EPOCH),
        acts: List::uncapped(),
        cut: false,
    };
    fixture.up(Up::ReadDone {
        read,
        result: Readout::Jig(c::ReadResult::Value(c::ReadValue::Notes(Box::new(c::NotePage {
            rows: List::from_boxed(Box::new([note])),
            cut: false,
            before: None,
            after: None,
        })))),
    })
}
fn roles_watch(fixture: &Across) -> Token {
    let query = c::TaskQuery {
        parts: List::with_capacity(0),
        project: Some(FIRST),
        label: Some(3),
        work_roots: false,
        order: c::QueryOrder::Number,
        requester: None,
        root: None,
        parent: None,
        phase: None,
        executor: None,
        tracked: None,
    };
    fixture.watch(Watchable::Jig(c::Subject::Tasks { query, window: pages::team::ROLES }))
}

#[test]
fn launchpad_reads_roles_nows_one_at_a_time_even_away() {
    use pages::team;
    for enabled in [false, true] {
        let mut fixture = Across::new(&[FIRST], Address::Accounts);
        if enabled {
            fixture.event(Event::Launchpad);
        }
        fixture.go(Address::Home { project: FIRST });
        let watch = roles_watch(&fixture);
        let mut first = task_line(FIRST, None);
        first.chip.task = 40;
        first.label = 3;
        first.ended_at = None;
        let mut second = first.clone();
        second.chip.task = 41;
        let rows = List::from_boxed(Box::new([first, second]));
        let out = fixture.up(Up::Watched {
            watch,
            event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(c::Tasks {
                live_tail: None,
                ended_mark: 0,
                rows: rows.clone(),
                more: false,
            }))),
        });
        assert_eq!(now_reads(&out).len(), usize::from(enabled));
        if enabled {
            let reads = now_reads(&out);
            let (task, read) = *reads.first().expect("first Now");
            assert_eq!(task, 40);
            let out = now_answer(&mut fixture, read, task, b"First role's Now\nMore");
            let reads = now_reads(&out);
            assert_eq!(reads.len(), 1, "only the second Now starts");
            let (task, read) = *reads.first().expect("second Now");
            assert_eq!(task, 41);
            let out = now_answer(&mut fixture, read, task, b"Second role's Now");
            assert!(now_reads(&out).is_empty());
            let shown = team::shown_at(&fixture.root, FIRST, Wall::EPOCH);
            let facts = shown.facts().expect("roles don't wait for people");
            assert_eq!(facts.roles.len(), 2);
            assert_eq!(facts.roles.get(0).expect("first").now.as_deref(), Some(b"First role's Now".as_slice()));
            assert_eq!(facts.roles.get(1).expect("second").now.as_deref(), Some(b"Second role's Now".as_slice()));
            for (_, subject) in &fixture.opened {
                if let Watchable::Jig(c::Subject::Task { .. }) = subject {
                    panic!("Team-only card watch stays closed");
                }
            }
            let out = fixture.up(Up::Watched {
                watch,
                event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(c::Tasks {
                    live_tail: None,
                    ended_mark: 0,
                    rows,
                    more: false,
                }))),
            });
            let reads = now_reads(&out);
            let (task, pending) = *reads.first().expect("refresh Now");
            fixture.go(Address::Work { project: FIRST, filter: crate::WorkFilter::All });
            let out = now_answer(&mut fixture, pending, task, b"Late Now");
            let [(task, read)] = *now_reads(&out) else { panic!("the second role's Now opens while away") };
            now_answer(&mut fixture, read, task, b"New second Now");
            let returned = fixture.go(Address::Home { project: FIRST });
            assert!(now_reads(&returned).is_empty());
            let shown = team::shown_at(&fixture.root, FIRST, Wall::EPOCH);
            let roles = &shown.facts().unwrap().roles;
            assert_eq!(roles.get(0).unwrap().now.as_deref(), Some(b"Late Now".as_slice()));
            assert_eq!(roles.get(1).unwrap().now.as_deref(), Some(b"New second Now".as_slice()));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StartRead {
    Inbox,
    Card,
    Approvals,
    Chats,
    AskingTask,
    Roles,
    Project,
    Now,
    Findings,
    Ways,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StartCase {
    Hold(StartRead),
    Empty,
    Nothing,
    EndedWatch,
    FailedRead(StartRead, c::ReadNone),
    NoTaskValue,
    NotLaunchpad,
    LeaveHome,
}

struct StartFixture {
    across: Across,
    held: Option<StartRead>,
    pending: Option<Up>,
}
impl StartFixture {
    fn answer(&mut self, kind: StartRead, event: Up) -> Queue<Request> {
        if self.held == Some(kind) {
            assert!(self.pending.replace(event).is_none(), "one read held back");
            Queue::uncapped()
        } else {
            self.across.up(event)
        }
    }
    fn deliver_project(&mut self, initial: &Queue<Request>, entered: &Queue<Request>) {
        for request in initial.iter().chain(entered.iter()) {
            let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Read { read, what } } } =
                request
            else {
                continue;
            };
            if let Readable::Jig(c::Read::Project { project: FIRST }) = what {
                let mut project = super::super::team::project(Box::default(), false);
                project.number = FIRST;
                self.answer(StartRead::Project, value(*read, c::ReadValue::Project(Box::new(project))));
            }
        }
    }
    fn deliver_roles(&mut self) {
        let mut rows = List::with_capacity(5);
        if self.held == Some(StartRead::Now) {
            for task in 40..45 {
                let mut role = task_line(FIRST, None);
                role.chip.task = task;
                role.label = 3;
                role.ended_at = None;
                rows.push(role).unwrap();
            }
        }
        let mut reads = self.answer(StartRead::Roles, tasks_frame(roles_watch(&self.across), rows, false));
        if self.held == Some(StartRead::Now) {
            for role in 40..44 {
                let [(task, read)] = *now_reads(&reads) else { panic!("one Now requested at a time") };
                assert_eq!(task, role);
                let event = value(
                    read,
                    c::ReadValue::Notes(Box::new(c::NotePage {
                        cut: false,
                        rows: List::with_capacity(0),
                        before: None,
                        after: None,
                    })),
                );
                reads = if role == 43 { self.answer(StartRead::Now, event) } else { self.across.up(event) };
            }
        }
    }
    fn deliver_needs(&mut self) {
        const LISTED: u64 = 5;
        let mut rows = List::with_capacity(u32::try_from(LISTED + 1).unwrap());
        match self.held {
            Some(StartRead::Card) => {
                let mut row =
                    f::inbox_entry(c::ObjectKey::Proposal(f::acts::PROPOSAL), c::InboxGroup::Proposals, FIRST, 0);
                row.card = Some(c::Card::LeftOff);
                rows.push(row).unwrap();
            }
            Some(StartRead::AskingTask) => {
                for task in 1..=LISTED + 1 {
                    let mut row = f::inbox_entry(
                        c::ObjectKey::Question { task, message: f::acts::MESSAGE },
                        c::InboxGroup::Questions,
                        FIRST,
                        task,
                    );
                    let c::ReadValue::Question(mut question) = f::acts::question() else { panic!("question fixture") };
                    question.task.task = task;
                    question.since = Wall::from_nanos(task);
                    row.card = Some(c::Card::Question(question));
                    rows.push(row).unwrap();
                }
            }
            _ => {}
        }
        let count = rows.len();
        let document = crate::tests::documents::inbox(rows, count, c::Count { value: 0, limited: false }, 0, false);
        let out = self.answer(
            StartRead::Inbox,
            Up::Watched {
                watch: inbox_watch(&self.across),
                event: c::WatchEvent::Delivered(c::Delivery::Inbox(Box::new(document))),
            },
        );
        for request in &out {
            let Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: Down::Read { read, what: Readable::Jig(what) } },
            } = request
            else {
                continue;
            };
            if let c::Read::Proposal { proposal } = what {
                assert_eq!(*proposal, f::acts::PROPOSAL);
                self.answer(
                    StartRead::Card,
                    value(*read, f::acts::proposal(c::ActKind::Accept, c::Admission::Allowed)),
                );
            } else if let c::Read::Task { task } = what {
                assert!(*task <= LISTED, "no asking-task read for the sixth card");
                let mut document = f::chat::task();
                document.chip.task = *task;
                self.answer(
                    if *task == LISTED { StartRead::AskingTask } else { StartRead::Inbox },
                    value(*read, c::ReadValue::Task(Box::new(document))),
                );
            }
        }
    }
    fn deliver_watches(&mut self) {
        let limits = self.across.limits.forge;
        let watch = self.across.watch(forge::approvals::watch(&limits).unwrap());
        let approvals = w::Approvals { rows: List::with_capacity(0), more: 0, follows: List::with_capacity(0) };
        self.answer(StartRead::Approvals, family_frame(watch, wire::approvals(&approvals)));
        let watch = self.across.watch(task_subject(&self.across, FIRST, None, true));
        let more = self.held == Some(StartRead::Chats);
        let rows = if more { List::from_boxed(Box::new([task_line(FIRST, None)])) } else { List::with_capacity(0) };
        self.answer(StartRead::Chats, tasks_frame(watch, rows, more));
        let watch = self.across.watch(Watchable::Jig(c::Subject::Settings));
        self.answer(
            StartRead::Ways,
            Up::Watched {
                watch,
                event: c::WatchEvent::Delivered(c::Delivery::Settings(Box::new(c::SettingsDocument {
                    newest: 0,
                    settings: List::uncapped(),
                    held: List::uncapped(),
                    pending: List::uncapped(),
                }))),
            },
        );
        let watch = self.across.watch(forge::findings::watch(FIRST, &limits).unwrap());
        let findings = w::Findings {
            project: FIRST,
            rows: List::with_capacity(0),
            areas: List::with_capacity(0),
            triager: None,
            holder: w::Holder::Party(w::HolderParty { number: f::PARTY }),
            cut: false,
            areas_from: None,
        };
        self.answer(StartRead::Findings, family_frame(watch, wire::findings(&findings)));
    }
}
fn family_frame(watch: Token, bytes: Box<[u8]>) -> Up {
    Up::FamilyDelivered {
        watch,
        record: jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
        digest: [0; 32],
    }
}
fn tasks_frame(watch: Token, rows: List<c::TaskLine>, more: bool) -> Up {
    Up::Watched {
        watch,
        event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(c::Tasks {
            live_tail: more.then_some([1; 32]),
            ended_mark: 0,
            rows,
            more,
        }))),
    }
}
fn value(read: Token, value: c::ReadValue) -> Up {
    Up::ReadDone { read, result: Readout::Jig(c::ReadResult::Value(value)) }
}
fn no_value(event: Up, why: c::ReadNone) -> Up {
    let Up::ReadDone { read, .. } = event else { panic!("a jig read") };
    Up::ReadDone { read, result: Readout::Jig(c::ReadResult::None(why)) }
}

#[test]
fn launchpad_start_waits_for_each_answer() {
    use StartCase::{Empty, EndedWatch, FailedRead, Hold, LeaveHome, NoTaskValue, NotLaunchpad, Nothing};
    use StartRead::{Approvals, AskingTask, Card, Chats, Findings, Inbox, Now, Project, Roles, Ways};
    use pages::launchpad::answered;

    for (case, expected) in [
        (Hold(Inbox), true),
        (Hold(Approvals), true),
        (Hold(Chats), true),
        (Hold(Ways), true),
        (Hold(AskingTask), true),
        (NoTaskValue, true),
        (Hold(Roles), true),
        (Hold(Project), true),
        (Hold(Now), true),
        (Hold(Findings), true),
        (Nothing, false),
        (Empty, true),
        (EndedWatch, false),
        (FailedRead(Card, c::ReadNone::Refused), false),
        (FailedRead(AskingTask, c::ReadNone::Busy), false),
        (Hold(Card), true),
        (NotLaunchpad, false),
        (LeaveHome, false),
    ] {
        let held = match case {
            Hold(read) | FailedRead(read, _) => Some(read),
            EndedWatch => Some(Approvals),
            NoTaskValue => Some(AskingTask),
            Empty | Nothing | NotLaunchpad | LeaveHome => None,
        };
        let mut f = StartFixture { across: Across::waiting(Address::Accounts), held, pending: None };
        f.across.up(Up::FamilyServed { family: wire::FORGE, served: true });
        let initial = f.across.frame(&[FIRST, SECOND]);
        offer_goals(&mut f.across);
        if case != NotLaunchpad {
            f.across.event(Event::Launchpad);
        }
        let entered = f.across.go(Address::Home { project: FIRST });
        if case != Nothing && case != NotLaunchpad {
            assert!(opened_statuses(&entered).is_empty());
            assert!(looks(&entered).is_empty());
            assert_eq!(f.across.watches(task_subject(&f.across, FIRST, Some(true), false)), 0);
            f.across.ack();
            f.deliver_project(&initial, &entered);
            f.deliver_watches();
            f.deliver_roles();
            f.deliver_needs();
        }
        if held.is_some() {
            assert!(!answered(&f.across.root, FIRST), "{case:?} hasn't answered yet");
            let event = f.pending.take().expect("the selected read was requested");
            let result = match case {
                EndedWatch => {
                    let Up::FamilyDelivered { watch, .. } = event else { panic!("a family watch") };
                    Up::WatchEnded { watch, end: c::WatchEnd::NotAllowed }
                }
                NoTaskValue => no_value(event, c::ReadNone::Unknown),
                FailedRead(_, why) => no_value(event, why),
                Hold(_) | Empty | Nothing | NotLaunchpad | LeaveHome => event,
            };
            f.across.up(result);
        }
        if case == LeaveHome {
            assert!(answered(&f.across.root, FIRST));
            assert!(!answered(&f.across.root, SECOND), "not that project's Home");
            f.across.go(Address::Accounts);
        }
        assert_eq!(answered(&f.across.root, FIRST), expected, "{case:?}");
        if case == LeaveHome {
            f.across.go(Address::Home { project: FIRST });
            assert!(answered(&f.across.root, FIRST), "the start reads are still answered");
        }
    }
}
