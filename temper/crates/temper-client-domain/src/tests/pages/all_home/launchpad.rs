use super::{
    super::work::{history_page, history_reads, next_history},
    *,
};
use crate::ChatsFilter;
use jig_client::{Readable, shapes};
use temper_client_protocol_wire::v1::Record;
use temper_fixtures::client_documents::{offered_ways, way_root};

const CHAT_LABEL: u32 = 7;
const GOAL_LABEL: u32 = 9;

fn offer_goal_template(fixture: &mut Across) {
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
fn work_subjects(fixture: &Across, project: u32) -> [Watchable; 3] {
    [
        Watchable::Jig(c::Subject::Tasks {
            query: c::TaskQuery {
                project: Some(project),
                requester: None,
                root: None,
                parent: None,
                label: None,
                phase: None,
                executor: None,
                tracked: None,
                work_roots: true,
                order: c::QueryOrder::Number,
                parts: List::from_boxed(Box::new([
                    temper_client_domain_forge::parts::asks(wire::WORK_PART),
                    temper_client_domain_forge::parts::asks(wire::CHANGE_PART),
                ])),
            },
            window: fixture.limits.client.domain.rows,
        }),
        pages::project_ways::watch(project, &fixture.limits.forge).unwrap(),
        forge::changes::watch(project, &fixture.limits.forge).unwrap(),
    ]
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
fn task_line(project: u32) -> c::TaskLine {
    let mut line = super::super::chats::chat_line();
    line.project = project;
    line.label = CHAT_LABEL;
    line
}

const WAITING_CHAT: u64 = 20;
const OTHER_WAITING_CHAT: u64 = 21;
const QUIET_CHAT: u64 = 22;
const BUSY_CHAT: u64 = 23;
const DELEGATE: u64 = 30;
const ONE_DELEGATE: u32 = 1;
const SEVERAL_DELEGATES: u32 = 3;
const AT: Wall = Wall::from_nanos(0);
const DELEGATE_WINDOW: u32 = 1; // Only the first live delegate is read.

fn chat_with_delegates(task: u64, count: u32, at: Wall) -> c::TaskLine {
    let mut row = task_line(FIRST);
    row.chip.task = task;
    row.chip.details.details.live_delegates = count;
    row.last_activity = at;
    row
}

fn delegate_subject(chat: u64) -> Watchable {
    delegate_subject_for(FIRST, chat)
}

fn delegate_subject_for(project: u32, chat: u64) -> Watchable {
    Watchable::Jig(c::Subject::Tasks {
        query: c::TaskQuery {
            project: Some(project),
            requester: Some(c::Requester::Task(chat)),
            root: None,
            parent: None,
            label: None,
            phase: None,
            executor: None,
            tracked: None,
            work_roots: false,
            order: c::QueryOrder::Activity,
            parts: List::with_capacity(0),
        },
        window: DELEGATE_WINDOW,
    })
}

fn delegate_opens(out: &Queue<Request>) -> Box<[Watchable]> {
    let mut opened = List::uncapped();
    for request in out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: Down::Open { subject: subject @ Watchable::Jig(c::Subject::Tasks { query, .. }), .. },
                },
        } = request
            && let Some(c::Requester::Task(_)) = query.requester
        {
            opened.push(subject.clone()).unwrap();
        }
    }
    opened.into_boxed()
}

#[test]
fn home_and_launchpad_watch_only_chats_with_one_live_delegate() {
    let expected_watches = [WAITING_CHAT, OTHER_WAITING_CHAT].map(delegate_subject);
    for enabled in [true, false] {
        let (mut fixture, _) = picker_home(&[FIRST], enabled);
        let watch = fixture.watch(task_subject(&fixture, FIRST, None, true));
        let rows = List::from_boxed(Box::new([
            chat_with_delegates(QUIET_CHAT, 0, AT),
            chat_with_delegates(WAITING_CHAT, ONE_DELEGATE, AT),
            chat_with_delegates(BUSY_CHAT, SEVERAL_DELEGATES, AT),
            chat_with_delegates(OTHER_WAITING_CHAT, ONE_DELEGATE, AT),
        ]));
        let out = fixture.up(tasks_frame(watch, rows, false));
        assert_eq!(delegate_opens(&out).as_ref(), expected_watches, "launchpad={enabled}");
    }
}

fn watch_lone_delegate() -> (Across, Token, Token) {
    let (mut fixture, _) = picker_home(&[FIRST], true);
    let chats = fixture.watch(task_subject(&fixture, FIRST, None, true));
    let row = chat_with_delegates(WAITING_CHAT, ONE_DELEGATE, AT);
    fixture.up(tasks_frame(chats, List::from_boxed(Box::new([row])), false));
    let watch = fixture.watch(delegate_subject(WAITING_CHAT));
    fixture.up(Up::Watched { watch, event: c::WatchEvent::Opened });
    (fixture, chats, watch)
}

#[test]
fn launchpad_releases_a_watch_when_the_count_changes() {
    let (mut fixture, chats, watch) = watch_lone_delegate();
    let row = chat_with_delegates(WAITING_CHAT, SEVERAL_DELEGATES, AT);
    let out = fixture.up(tasks_frame(chats, List::from_boxed(Box::new([row])), false));
    assert!(closes(&out).contains(&watch));
}

#[test]
fn launchpad_releases_a_watch_when_the_chat_disappears() {
    let (mut fixture, chats, watch) = watch_lone_delegate();
    let out = fixture.up(tasks_frame(chats, List::with_capacity(0), false));
    assert!(closes(&out).contains(&watch));
}

#[test]
fn leaving_the_launchpad_releases_its_lone_delegate_watch() {
    let (mut fixture, _, watch) = watch_lone_delegate();
    let out = fixture.go(Address::Chat { task: WAITING_CHAT });
    assert!(closes(&out).contains(&watch));
}

#[test]
fn launchpad_watches_newest_chats_up_to_the_read_bound() {
    const READS: u32 = 2; // Hold two watches; the third candidate must not open.
    let mut fixture = Across::new(&[FIRST], Address::Accounts);
    fixture.limits.client.domain.reads = READS;
    fixture.event(Event::Launchpad);
    fixture.go(Address::Home { project: FIRST });
    let watch = fixture.watch(task_subject(&fixture, FIRST, None, true));
    let older = Wall::from_nanos(1);
    let newest = Wall::from_nanos(2);
    let rows = List::from_boxed(Box::new([
        chat_with_delegates(OTHER_WAITING_CHAT, ONE_DELEGATE, older),
        chat_with_delegates(BUSY_CHAT, ONE_DELEGATE, newest),
        chat_with_delegates(WAITING_CHAT, ONE_DELEGATE, older),
    ]));
    let out = fixture.up(tasks_frame(watch, rows, false));
    assert_eq!(delegate_opens(&out).as_ref(), [BUSY_CHAT, WAITING_CHAT].map(delegate_subject));
}

#[test]
fn launchpad_reads_the_first_live_delegate_from_its_watch() {
    let (mut fixture, _, watch) = watch_lone_delegate();
    let mut delegate = task_line(FIRST);
    delegate.chip.task = DELEGATE;
    delegate.requester = c::Requester::Task(WAITING_CHAT);
    fixture.up(tasks_frame(watch, List::from_boxed(Box::new([delegate.clone()])), false));
    assert_eq!(fixture.root.pages().lone_delegate(fixture.root.client(), WAITING_CHAT), Some(&delegate));
}

fn answer_delegate(fixture: &mut Across, project: u32, chat: u64) -> (Token, c::TaskLine) {
    let watch = fixture.watch(delegate_subject_for(project, chat));
    fixture.up(Up::Watched { watch, event: c::WatchEvent::Opened });
    let mut delegate = task_line(project);
    delegate.chip.task = DELEGATE;
    delegate.requester = c::Requester::Task(chat);
    fixture.up(tasks_frame(watch, List::from_boxed(Box::new([delegate.clone()])), false));
    (watch, delegate)
}

fn lone_delegate(fixture: &Across, chat: u64) -> Option<&c::TaskLine> {
    fixture.root.pages().lone_delegate(fixture.root.client(), chat)
}

#[test]
fn home_reads_only_the_displayed_prefix_and_replaces_a_displaced_delegate() {
    const FIFTH_CHAT: u64 = 24;
    const SIXTH_CHAT: u64 = 25;
    let (mut fixture, _) = ready_home(false);
    let chats = fixture.watch(task_subject(&fixture, FIRST, None, true));
    let rows = [
        chat_with_delegates(WAITING_CHAT, ONE_DELEGATE, AT),
        chat_with_delegates(OTHER_WAITING_CHAT, ONE_DELEGATE, AT),
        chat_with_delegates(QUIET_CHAT, 0, AT),
        chat_with_delegates(BUSY_CHAT, SEVERAL_DELEGATES, AT),
        chat_with_delegates(FIFTH_CHAT, ONE_DELEGATE, AT),
        chat_with_delegates(SIXTH_CHAT, ONE_DELEGATE, AT),
    ];
    let out = fixture.up(tasks_frame(chats, List::from_boxed(rows.as_slice().into()), false));
    assert_eq!(delegate_opens(&out).as_ref(), [WAITING_CHAT, OTHER_WAITING_CHAT, FIFTH_CHAT].map(delegate_subject));
    assert!(lone_delegate(&fixture, WAITING_CHAT).is_none(), "its read has not answered");
    let (watch, delegate) = answer_delegate(&mut fixture, FIRST, WAITING_CHAT);
    assert_eq!(lone_delegate(&fixture, WAITING_CHAT), Some(&delegate));

    let out = fixture.up(tasks_frame(chats, List::from_boxed(rows.get(1..).unwrap().into()), false));
    assert!(closes(&out).contains(&watch));
    assert!(lone_delegate(&fixture, WAITING_CHAT).is_none());
    assert_eq!(delegate_opens(&out).as_ref(), [delegate_subject(SIXTH_CHAT)]);
    let (watch, _) = answer_delegate(&mut fixture, FIRST, SIXTH_CHAT);
    let out = fixture.go(Address::Chat { task: SIXTH_CHAT });
    assert!(closes(&out).contains(&watch));
    assert!(lone_delegate(&fixture, SIXTH_CHAT).is_none());
}

#[test]
fn home_releases_delegate_reads_when_to_begin_shows_and_reopens_when_skipped() {
    let (mut fixture, _) = ready_home(false);
    let chats = fixture.watch(task_subject(&fixture, FIRST, None, true));
    let rows = List::from_boxed(Box::new([chat_with_delegates(WAITING_CHAT, ONE_DELEGATE, AT)]));
    let out = fixture.up(tasks_frame(chats, rows, false));
    assert_eq!(delegate_opens(&out).as_ref(), [delegate_subject(WAITING_CHAT)]);
    let (watch, _) = answer_delegate(&mut fixture, FIRST, WAITING_CHAT);

    let dismissed = fixture.watch(forge::dismissed::watch(&fixture.limits.forge).unwrap());
    let out = fixture.family(dismissed, wire::dismissals(&w::Dismissals { dismissed: List::with_capacity(0) }));
    assert!(pages::home::facts(&fixture.root, FIRST, AT).to_begin());
    assert!(closes(&out).contains(&watch));
    assert!(delegate_opens(&out).is_empty());
    assert!(lone_delegate(&fixture, WAITING_CHAT).is_none());
    let out = fixture.act(Act::SkipToBegin);
    assert_eq!(delegate_opens(&out).as_ref(), [delegate_subject(WAITING_CHAT)]);
}

#[test]
fn home_releases_delegate_reads_while_its_project_has_goals() {
    let mut fixture = Across::new(&[FIRST], Address::Accounts);
    offer_goal_template(&mut fixture);
    fixture.go(Address::Home { project: FIRST });
    let chats = fixture.watch(task_subject(&fixture, FIRST, None, true));
    let rows = List::from_boxed(Box::new([chat_with_delegates(WAITING_CHAT, ONE_DELEGATE, AT)]));
    let out = fixture.up(tasks_frame(chats, rows.clone(), false));
    assert_eq!(delegate_opens(&out).as_ref(), [delegate_subject(WAITING_CHAT)]);
    let (watch, _) = answer_delegate(&mut fixture, FIRST, WAITING_CHAT);
    let me = fixture.root.pages().me(fixture.root.client()).unwrap();
    let goals = fixture.watch(Watchable::Jig(c::Subject::Tasks {
        query: pages::goals::query(me, FIRST).unwrap(),
        window: fixture.limits.client.domain.rows,
    }));
    let mut line = super::super::goals::line(60, AT);
    line.project = FIRST;
    line.label = GOAL_LABEL;
    let out = fixture.up(tasks_frame(goals, List::from_boxed(Box::new([line])), false));
    assert!(fixture.root.has_goals(FIRST));
    assert!(closes(&out).contains(&watch));
    assert!(lone_delegate(&fixture, WAITING_CHAT).is_none());

    let out = fixture.up(tasks_frame(chats, rows, false));
    assert!(delegate_opens(&out).is_empty());
    let out = fixture.up(tasks_frame(goals, List::with_capacity(0), false));
    assert!(!fixture.root.has_goals(FIRST));
    assert_eq!(delegate_opens(&out).as_ref(), [delegate_subject(WAITING_CHAT)]);
}

#[test]
fn chats_reconciles_delegate_reads_on_filter_moves_and_when_left() {
    let mut fixture = Across::new(&[FIRST], Address::Chats { filter: ChatsFilter::All });
    let chats = fixture.watch(task_subject(&fixture, FIRST, None, true));
    let mut ended = chat_with_delegates(BUSY_CHAT, ONE_DELEGATE, AT);
    ended.ended_at = Some(AT);
    let rows = List::from_boxed(Box::new([chat_with_delegates(WAITING_CHAT, ONE_DELEGATE, AT), ended]));
    let out = fixture.up(tasks_frame(chats, rows, false));
    assert_eq!(delegate_opens(&out).as_ref(), [delegate_subject(WAITING_CHAT)]);
    let (watch, delegate) = answer_delegate(&mut fixture, FIRST, WAITING_CHAT);
    let out = fixture.go(Address::Chats { filter: ChatsFilter::Live });
    assert!(delegate_opens(&out).is_empty());
    assert!(!closes(&out).contains(&watch));
    assert_eq!(lone_delegate(&fixture, WAITING_CHAT), Some(&delegate));
    let out = fixture.go(Address::Chats { filter: ChatsFilter::Closed });
    assert!(delegate_opens(&out).is_empty());
    assert!(closes(&out).contains(&watch));
    assert!(lone_delegate(&fixture, WAITING_CHAT).is_none());
    let out = fixture.go(Address::Chats { filter: ChatsFilter::All });
    assert_eq!(delegate_opens(&out).as_ref(), [delegate_subject(WAITING_CHAT)]);
    let (reopened, _) = answer_delegate(&mut fixture, FIRST, WAITING_CHAT);
    assert_ne!(watch, reopened);
    let out = fixture.go(Address::NewChat);
    assert!(closes(&out).contains(&reopened));
    assert!(lone_delegate(&fixture, WAITING_CHAT).is_none());
}

#[test]
fn chats_releases_the_old_projects_delegate_reads_in_place() {
    let mut fixture = Across::new(&[FIRST, SECOND], Address::Chats { filter: ChatsFilter::Live });
    let chats = fixture.watch(task_subject(&fixture, FIRST, None, true));
    let mut row = chat_with_delegates(WAITING_CHAT, ONE_DELEGATE, AT);
    fixture.up(tasks_frame(chats, List::from_boxed(Box::new([row.clone()])), false));
    let (watch, _) = answer_delegate(&mut fixture, FIRST, WAITING_CHAT);
    let out = fixture.act(Act::Project { project: SECOND });
    assert!(closes(&out).contains(&watch));
    assert!(delegate_opens(&out).is_empty());
    assert!(lone_delegate(&fixture, WAITING_CHAT).is_none());
    assert_eq!(fixture.root.pages().address(), &(Address::Chats { filter: ChatsFilter::Live }));
    let chats = fixture.watch(task_subject(&fixture, SECOND, None, true));
    // Use the same task number to detect any read accidentally carried across projects.
    row.project = SECOND;
    let out = fixture.up(tasks_frame(chats, List::from_boxed(Box::new([row])), false));
    assert_eq!(delegate_opens(&out).as_ref(), [delegate_subject_for(SECOND, WAITING_CHAT)]);
    assert!(lone_delegate(&fixture, WAITING_CHAT).is_none());
    let (_, delegate) = answer_delegate(&mut fixture, SECOND, WAITING_CHAT);
    assert_eq!(lone_delegate(&fixture, WAITING_CHAT), Some(&delegate));
}

#[test]
fn home_and_chats_release_delegate_reads_on_count_and_row_changes() {
    for address in [Address::Home { project: FIRST }, Address::Chats { filter: ChatsFilter::All }] {
        let mut fixture = Across::new(&[FIRST], address);
        let chats = fixture.watch(task_subject(&fixture, FIRST, None, true));
        let mut rows = List::from_boxed(Box::new([
            chat_with_delegates(WAITING_CHAT, ONE_DELEGATE, AT),
            chat_with_delegates(OTHER_WAITING_CHAT, ONE_DELEGATE, AT),
            chat_with_delegates(BUSY_CHAT, ONE_DELEGATE, AT),
        ]));
        fixture.up(tasks_frame(chats, rows.clone(), false));
        let (count_changed, _) = answer_delegate(&mut fixture, FIRST, WAITING_CHAT);
        let (row_left, _) = answer_delegate(&mut fixture, FIRST, OTHER_WAITING_CHAT);
        let (kept, delegate) = answer_delegate(&mut fixture, FIRST, BUSY_CHAT);
        rows.get_mut(0).unwrap().chip.details.details.live_delegates = SEVERAL_DELEGATES;
        let remaining = [rows.get(0).unwrap().clone(), rows.get(2).unwrap().clone()];
        let out = fixture.up(tasks_frame(chats, List::from_boxed(Box::new(remaining)), false));
        let closed = closes(&out);
        assert!(closed.contains(&count_changed), "the chat's count changed");
        assert!(closed.contains(&row_left), "the chat left the list");
        assert!(!closed.contains(&kept), "the other watch stays open");
        assert!(delegate_opens(&out).is_empty());
        assert!(lone_delegate(&fixture, WAITING_CHAT).is_none());
        assert!(lone_delegate(&fixture, OTHER_WAITING_CHAT).is_none());
        assert_eq!(lone_delegate(&fixture, BUSY_CHAT), Some(&delegate));
    }
}

#[test]
fn home_and_chats_watch_in_row_order_up_to_the_read_bound() {
    const READS: u32 = 2;
    let newer = Wall::from_nanos(1);
    for address in [Address::Home { project: FIRST }, Address::Chats { filter: ChatsFilter::All }] {
        let mut fixture = Across::new(&[FIRST], Address::Accounts);
        fixture.limits.client.domain.reads = READS;
        fixture.go(address);
        let chats = fixture.watch(task_subject(&fixture, FIRST, None, true));
        let rows = List::from_boxed(Box::new([
            chat_with_delegates(BUSY_CHAT, ONE_DELEGATE, newer),
            chat_with_delegates(WAITING_CHAT, ONE_DELEGATE, AT),
            chat_with_delegates(OTHER_WAITING_CHAT, ONE_DELEGATE, AT),
        ]));
        let out = fixture.up(tasks_frame(chats, rows, false));
        assert_eq!(delegate_opens(&out).as_ref(), [BUSY_CHAT, WAITING_CHAT].map(delegate_subject));
        let (_, delegate) = answer_delegate(&mut fixture, FIRST, WAITING_CHAT);
        assert_eq!(lone_delegate(&fixture, WAITING_CHAT), Some(&delegate));
        assert!(lone_delegate(&fixture, OTHER_WAITING_CHAT).is_none());
    }
}

#[test]
fn launchpad_is_opt_in_and_applies_on_the_next_home_entry() {
    for enabled in [false, true] {
        let mut fixture = Across::new(&[FIRST, SECOND, THIRD], Address::Accounts);
        offer_goal_template(&mut fixture);
        assert!(fixture.root.pages().launchpad_status_tab().is_none(), "before Home");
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
        assert_eq!(
            fixture.watches(task_subject(&fixture, FIRST, Some(true), false)),
            0,
            "no goals-only Status tab watch"
        );
        for (_, subject) in &fixture.opened {
            if let Watchable::Jig(c::Subject::Tasks { query: c::TaskQuery { project: None, .. }, .. }) = subject {
                panic!("no across-project task queries");
            }
        }
        assert!(fixture.root.pages().launchpad_status_tab().is_none());
        assert!(pages::launchpad::work(&fixture.root, FIRST).is_none());
        if enabled {
            for subject in work_subjects(&fixture, FIRST) {
                assert_eq!(fixture.watches(subject), 0, "no work watch before the Status tab shows");
            }
        } else {
            fixture.event(Event::Launchpad);
            fixture.event(Event::StatusTab { shown: true });
            assert!(fixture.root.pages().launchpad_status_tab().is_none(), "event waits for entry");
            fixture.go(Address::Accounts);
            fixture.go(Address::Home { project: FIRST });
            let opened = fixture.event(Event::StatusTab { shown: true });
            assert!(fixture.root.pages().launchpad_status_tab().is_some(), "flag kept for next entry");
            assert_eq!(opened_statuses(&opened).as_ref(), [FIRST]);
        }
    }
}

#[test]
fn status_tab_and_chats_stay_live_and_separate_from_the_chat() {
    const PIECE: u64 = 20;
    let mut fixture = Across::new(&[FIRST, SECOND, THIRD], Address::Accounts);
    offer_goal_template(&mut fixture);
    fixture.event(Event::Launchpad);
    let entered = fixture.go(Address::Home { project: FIRST });
    let opened = fixture.event(Event::StatusTab { shown: true });
    assert_eq!(opened_statuses(&opened).as_ref(), [FIRST]);
    fixture.event(Event::StatusTab { shown: false });
    fixture.event(Event::StatusTab { shown: true });
    for subject in work_subjects(&fixture, FIRST) {
        assert_eq!(fixture.watches(subject), 1, "one watch from the first showing of the Status tab");
    }
    let chats = task_subject(&fixture, FIRST, None, true);
    let chat_watch = fixture.watch(chats);
    let [roots, ways, changes] = work_subjects(&fixture, FIRST).map(|subject| fixture.watch(subject));
    assert_eq!(fixture.watches(task_subject(&fixture, FIRST, Some(true), false)), 0);
    let inbox_handle = fixture.root.pages().inbox().expect("Home inbox").entries;
    let home_chats = fixture.root.pages().chats().unwrap().live;
    fixture
        .event(Event::LookKept { look: pages::terminal::Look { terminal: true, ..pages::terminal::Look::default() } });
    let owned = launchpad_watches(&fixture);
    fixture.up(tasks_frame(chat_watch, List::from_boxed(Box::new([task_line(FIRST)])), false));
    assert!(pages::launchpad::work(&fixture.root, FIRST).is_none(), "work still unknown");
    fixture.ack();
    let out = fixture.go(Address::Chat { task: f::acts::TASK });
    let closed = closes(&out);
    for watch in &closed {
        assert!(!owned.contains(watch), "Home watch {watch:?} stays open");
    }
    let mut kept = 0_u32;
    for request in entered.iter().chain(opened.iter()) {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, .. } } } =
            request
            && !closed.contains(watch)
        {
            kept = kept.checked_add(1).unwrap();
        }
    }
    assert!(kept <= fixture.limits.launchpad, "{kept} kept launchpad watches");
    assert!(fixture.root.pages().home().is_none());
    assert!(fixture.root.pages().launchpad_status_tab().is_none());
    waiting_chat(&mut fixture);
    let chat_inbox = fixture.root.pages().inbox().expect("the waiting chat reads its own inbox");
    assert_eq!(chat_inbox.filter.goal, Some(f::acts::TASK));
    assert_ne!(chat_inbox.entries, inbox_handle);
    assert!(fixture.root.client().document(inbox_handle).is_some());
    assert_ne!(fixture.root.pages().chats().unwrap().live, home_chats);

    let row = f::inbox_entry(f::acts::QUESTION, c::InboxGroup::Questions, FIRST, 0);
    inbox(&mut fixture, List::from_boxed(Box::new([row])));
    fixture.up(tasks_frame(chat_watch, List::with_capacity(0), false));
    let mut milestone = work_row(PIECE, b"milestone");
    milestone.project = FIRST;
    milestone.requester = c::Requester::Person(f::PARTY);
    fixture.up(tasks_frame(roots, List::from_boxed(Box::new([milestone.clone()])), false));
    work_ways(&mut fixture, ways);
    work_changes(&mut fixture, changes, None);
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
    assert_eq!(pages.launchpad_status_tab().unwrap().line(client, PIECE), Some(&milestone));
    let pieces = pages::launchpad::work(&fixture.root, FIRST).expect("the Status tab's work delivered while away");
    assert_eq!(pieces.len(), 1);
    for piece in &pieces {
        assert_eq!(piece.task, PIECE);
    }
    assert_eq!(fixture.root.pages().inbox().unwrap().entries, inbox_handle);
    assert_eq!(pages::launchpad::needs(&fixture.root, FIRST), Needs::Count { count: 1, cut: false });
}

fn work_status_tab() -> (Across, [Token; 3]) {
    let (mut fixture, _) = picker_home(&[FIRST, SECOND], true);
    fixture.event(Event::StatusTab { shown: true });
    let watches = work_subjects(&fixture, FIRST).map(|subject| fixture.watch(subject));
    fixture.ack();
    (fixture, watches)
}

fn work_row(task: u64, way: &[u8]) -> c::TaskLine {
    let mut row = super::super::goals::line(task, Wall::EPOCH);
    way_root(&mut row, way);
    row.chip.title = f::chat::document_text(way);
    row
}

fn work_part(source_chat: Option<Box<[u8]>>, attention: Option<w::Attention>) -> List<c::RowPart> {
    let part = w::WorkPart {
        attention,
        reds_owed: 0,
        closing: w::GoalClosing::None,
        live_tasks: None,
        waiting_tasks: 0,
        source_chat,
    };
    List::from_boxed(Box::new([c::RowPart::Value(jig_client::Family {
        family: wire::FORGE,
        version: wire::CLIENT_VERSION,
        bytes: part.encode(&w::CEILINGS).unwrap(),
    })]))
}

fn work_ways(fixture: &mut Across, watch: Token) {
    let ways = offered_ways(FIRST, &[b"goal", b"milestone", b"change"]);
    fixture.family(watch, wire::ways_panel(&ways));
}

fn work_changes(fixture: &mut Across, watch: Token, landing: Option<u64>) {
    let mut queues = List::uncapped();
    if let Some(task) = landing {
        queues
            .push(w::ChangesQueue {
                batch: List::with_capacity(0),
                waiting: 0,
                home: false,
                way: w::Way::Queue,
                in_flight: None,
                repository: b"owner/repo".as_slice().into(),
                branch: b"main".as_slice().into(),
                red: false,
                changes: List::from_boxed(Box::new([w::ChangesQueued {
                    goal: None,
                    chat: None,
                    milestone: None,
                    task,
                    title: b"Queued land".as_slice().into(),
                    ready_since: 0,
                    checks_since: None,
                }])),
            })
            .unwrap();
    }
    let panel = w::ChangesPanel { queues, ..temper_fixtures::client_documents::empty_changes(FIRST) };
    fixture.family(watch, wire::changes_panel(&panel));
}

#[test]
fn status_tab_places_only_the_persons_work_in_flight() {
    use pages::launchpad::work;
    use pages::work::WorkState;

    const LAND: u64 = 100;
    const GOAL: u64 = 101;
    const MILESTONE: u64 = 102;
    const HELD: u64 = 103;
    const WAITING: u64 = 104;
    const ANOTHER_PARTY: u64 = 105;
    const ANOTHER_CHAT: u64 = 106;
    const CONVERSATION: u64 = 107;
    const CHAT: u64 = 90;
    const CHAT_TITLE: &[u8] = b"milestone and goal from diff";
    let (mut fixture, [roots, ways, changes]) = work_status_tab();
    let mut milestone = work_row(MILESTONE, b"milestone");
    milestone.requester = c::Requester::Task(CHAT);
    milestone.parts = work_part(Some(CHAT_TITLE.into()), None);
    milestone.delegates_total = 3;
    milestone.delegates_done = 2;
    let mut held = work_row(HELD, b"change");
    held.parts =
        work_part(None, Some(w::Attention::ForgeHeld(w::AttentionForgeHeld { since: 1, hold: w::Hold::Repairs })));
    let mut other_party = work_row(ANOTHER_PARTY, b"goal");
    other_party.requester = c::Requester::Person(f::PARTY + 1);
    let mut other_chat = work_row(ANOTHER_CHAT, b"goal");
    other_chat.requester = c::Requester::Task(CHAT);
    let mut chat = work_row(CONVERSATION, b"chat");
    chat.flags.conversation = true;
    let rows = List::from_boxed(Box::new([
        work_row(LAND, b"land"),
        work_row(GOAL, b"goal"),
        milestone.clone(),
        held,
        work_row(WAITING, b"goal"),
        other_party,
        other_chat,
        chat,
    ]));
    fixture.up(tasks_frame(roots, rows, false));
    assert!(work(&fixture.root, FIRST).is_none(), "ways still opening");
    work_ways(&mut fixture, ways);
    assert!(work(&fixture.root, FIRST).is_none(), "changes still opening");
    work_changes(&mut fixture, changes, Some(LAND));
    assert!(work(&fixture.root, FIRST).is_none(), "project needs still opening");
    let entry = f::inbox_entry(c::ObjectKey::PersonTask(WAITING), c::InboxGroup::Questions, FIRST, 0);
    inbox(&mut fixture, List::from_boxed(Box::new([entry])));

    let pieces = work(&fixture.root, FIRST).unwrap();
    let mut rows = List::with_capacity(pieces.len());
    for piece in &pieces {
        rows.push((
            piece.task,
            piece.way.as_ref(),
            piece.place,
            piece.title.as_ref(),
            piece.state,
            piece.source_chat.as_deref(),
        ))
        .unwrap();
    }
    assert_eq!(
        rows.as_slice(),
        [
            (WAITING, b"goal".as_slice(), 1, b"goal".as_slice(), WorkState::NeedsYou, None),
            (HELD, b"change", 3, b"change", WorkState::Stuck, None),
            (MILESTONE, b"milestone", 2, b"milestone", WorkState::Moving, Some(CHAT_TITLE)),
            (GOAL, b"goal", 1, b"goal", WorkState::Moving, None),
            (LAND, b"land", 0, b"land", WorkState::Landing, None),
        ]
    );
    assert!(work(&fixture.root, SECOND).is_none(), "the Status tab is for Home's project only");
    let tab = fixture.root.pages().launchpad_status_tab().unwrap();
    assert_eq!(tab.line(fixture.root.client(), MILESTONE), Some(&milestone));
    assert!(tab.line(fixture.root.client(), CHAT).is_none(), "not on the roots list");
    assert!(tab.line(fixture.root.client(), CONVERSATION).is_none(), "a chat is not a piece");
}

const ENDED_MARK: u64 = 10;
const NEW_ENDS: u64 = 11;
const NEWEST_END: u64 = 130;
const OLDER_END: u64 = 129;
const FRESH_END: u64 = 131;

fn history_cursor() -> c::Cursor {
    c::Cursor::new(Box::from(b"older work".as_slice()), 32).unwrap()
}

fn ended_work(project: u32, task: u64, at: u64) -> c::TaskLine {
    let mut row = work_row(task, b"change");
    row.project = project;
    row.requester = c::Requester::Person(f::PARTY + 1);
    row.chip.phase = c::Phase::Done;
    row.chip.details.phase = c::ChipPhase::Ended;
    row.ended_at = Some(Wall::from_nanos(at));
    row.chip.details.details.ended_at = row.ended_at;
    row
}

fn ended_mark(watch: Token, mark: u64) -> Up {
    Up::Watched {
        watch,
        event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(c::Tasks {
            ended_mark: mark,
            live_tail: None,
            rows: List::with_capacity(0),
            more: false,
        }))),
    }
}

fn history_tasks(fixture: &Across, project: u32) -> Box<[u64]> {
    let history = pages::launchpad::history(&fixture.root, project).expect("settled Status history");
    let mut tasks = List::with_capacity(history.pieces.len());
    for piece in &history.pieces {
        tasks.push(piece.task).unwrap();
    }
    tasks.into_boxed()
}

#[test]
fn status_tab_pages_project_history_and_refreshes_it_while_away() {
    use pages::launchpad::history;

    let (mut fixture, entry) = picker_home(&[FIRST, SECOND], true);
    assert!(history_reads(&entry).is_empty());
    assert!(history(&fixture.root, FIRST).is_none());
    let opened = fixture.event(Event::StatusTab { shown: true });
    let first = next_history(&opened, FIRST, None);
    let [roots, ways, _] = work_subjects(&fixture, FIRST).map(|subject| fixture.watch(subject));
    assert!(history(&fixture.root, FIRST).is_none());
    fixture.up(ended_mark(roots, ENDED_MARK));
    work_ways(&mut fixture, ways);

    let cursor = history_cursor();
    let newest = ended_work(FIRST, NEWEST_END, 2);
    fixture.up(value(first, history_page(ENDED_MARK, &[newest], Some(cursor.clone()))));
    let page = history(&fixture.root, FIRST).unwrap();
    let [piece] = page.pieces.as_slice() else { panic!("one project-wide piece") };
    assert_eq!((piece.task, piece.way.as_deref(), piece.place), (NEWEST_END, Some(b"change".as_slice()), 3));
    assert!(page.more && !page.reading);
    assert!(history(&fixture.root, SECOND).is_none());

    let more = Act::MoreEndedWork { project: FIRST };
    fixture.event(Event::StatusTab { shown: false });
    assert!(history_reads(&fixture.act(more.clone())).is_empty(), "the act is for visible Status only");
    assert!(history_reads(&fixture.event(Event::StatusTab { shown: true })).is_empty());
    let older = next_history(&fixture.act(more.clone()), FIRST, Some(cursor));
    assert!(history_reads(&fixture.act(more.clone())).is_empty(), "one read pending");
    fixture.up(value(older, history_page(ENDED_MARK, &[ended_work(FIRST, OLDER_END, 1)], None)));
    assert_eq!(history_tasks(&fixture, FIRST).as_ref(), [NEWEST_END, OLDER_END]);
    assert!(history_reads(&fixture.act(more)).is_empty(), "no continuation remains");

    fixture.go(Address::Chat { task: f::acts::TASK });
    assert!(history(&fixture.root, FIRST).is_none(), "no foreground history in the chat");
    let latest = next_history(&fixture.up(ended_mark(roots, NEW_ENDS)), FIRST, None);
    fixture.up(value(latest, history_page(NEW_ENDS, &[ended_work(FIRST, FRESH_END, 3)], None)));
    let returned = fixture.go(Address::Home { project: FIRST });
    assert!(history_reads(&returned).is_empty());
    assert!(history_reads(&fixture.event(Event::StatusTab { shown: true })).is_empty());
    assert_eq!(
        history_tasks(&fixture, FIRST).as_ref(),
        [FRESH_END],
        "the refresh replaced the whole prefix while away"
    );
}

#[test]
fn status_tab_closes_history_on_project_or_reader_change() {
    for (reader, away) in [(false, true), (true, false), (true, true)] {
        let (mut fixture, _) = picker_home(&[FIRST, SECOND], true);
        let old = next_history(&fixture.event(Event::StatusTab { shown: true }), FIRST, None);
        let watched = work_subjects(&fixture, FIRST).map(|subject| fixture.watch(subject));
        fixture.ack();
        let [roots, ways, _] = watched;
        fixture.up(ended_mark(roots, ENDED_MARK));
        work_ways(&mut fixture, ways);
        fixture.up(value(old, history_page(ENDED_MARK, &[ended_work(FIRST, NEWEST_END, 2)], Some(history_cursor()))));
        assert_eq!(history_tasks(&fixture, FIRST).as_ref(), [NEWEST_END]);
        let pending = next_history(&fixture.act(Act::MoreEndedWork { project: FIRST }), FIRST, Some(history_cursor()));
        if away {
            fixture.go(Address::Chat { task: f::acts::TASK });
        }
        let (project, changed) = if reader {
            let mut me = fixture.root.pages().me(fixture.root.client()).unwrap().clone();
            me.party.number = me.party.number.checked_add(1).unwrap();
            (FIRST, fixture.frame_me(me))
        } else {
            (SECOND, fixture.go(Address::Home { project: SECOND }))
        };
        let closed = closes(&changed);
        for watch in watched {
            assert!(closed.contains(&watch), "old Status watch {watch:?} closed (reader changed: {reader})");
        }
        assert!(pages::launchpad::history(&fixture.root, project).is_none());
        let first = if reader && !away {
            next_history(&changed, project, None)
        } else {
            assert!(history_reads(&changed).is_empty(), "wait until Status shows for the new reader or project");
            if reader {
                assert!(history_reads(&fixture.go(Address::Home { project })).is_empty());
            }
            next_history(&fixture.event(Event::StatusTab { shown: true }), project, None)
        };
        let [roots, ways, _] = work_subjects(&fixture, project).map(|subject| fixture.watch(subject));
        fixture.up(ended_mark(roots, ENDED_MARK));
        fixture.family(ways, wire::ways_panel(&offered_ways(project, &[b"change"])));
        // Even a late row that names the new project cannot enter the new read.
        fixture.up(value(pending, history_page(ENDED_MARK, &[ended_work(project, OLDER_END, 1)], None)));
        assert!(pages::launchpad::history(&fixture.root, project).is_none());
        fixture.up(value(first, history_page(ENDED_MARK, &[ended_work(project, FRESH_END, 3)], None)));
        assert_eq!(history_tasks(&fixture, project).as_ref(), [FRESH_END]);
    }
}

#[test]
fn status_tab_reports_the_first_refused_read() {
    let (mut fixture, [roots, ways, changes]) = work_status_tab();
    inbox(&mut fixture, List::with_capacity(0));
    assert!(pages::launchpad::work(&fixture.root, FIRST).is_none());
    for (watch, refused) in [
        (changes, c::TooLarge { field: "ChangesPanel", bound: 1024 }),
        (ways, c::TooLarge { field: "WaysPanel", bound: 2048 }),
        (roots, c::TooLarge { field: "Tasks", bound: 4096 }),
    ] {
        fixture.up(Up::Watched { watch, event: c::WatchEvent::TooLarge { refused, digest: Some([1; 32]) } });
        let tab = fixture.root.pages().launchpad_status_tab().unwrap();
        assert_eq!(tab.too_large(fixture.root.client()), Some(refused));
    }
    assert!(pages::launchpad::work(&fixture.root, FIRST).unwrap().is_empty(), "refused reads settle the list");
}

fn live_cursor(out: &Queue<Request>, work_roots: bool, phase: c::PhaseClass, after: Option<&c::Cursor>) -> Token {
    let mut found = None;
    for request in out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: Down::Read { read, what: Readable::Jig(c::Read::Tasks { query, live, ended }) },
                },
        } = request
            && query.work_roots == work_roots
        {
            assert_eq!(query.project, Some(FIRST));
            assert_eq!(query.phase, Some(phase));
            assert_eq!(live.as_ref(), after);
            assert!(ended.is_none());
            assert!(found.replace(*read).is_none(), "one cursor read at a time");
        }
    }
    found.expect("the kept list continues its traversal")
}

fn live_page(read: Token, live: List<c::TaskLine>, live_after: Option<c::Cursor>) -> Up {
    value(
        read,
        c::ReadValue::Tasks(Box::new(c::TaskPage { ended_mark: 0, live, live_after, ended: c::EndedGroup::None })),
    )
}

#[test]
fn status_tab_completes_the_kept_roots_list_while_away() {
    use pages::launchpad::work;
    use skein_lib::Duration;

    const FIRST_ROOT: u64 = 101;
    const PAST_WINDOW: u64 = 102;
    const PACE: Duration = Duration::from_secs(2);
    let (mut fixture, [roots, ways, changes]) = work_status_tab();
    inbox(&mut fixture, List::with_capacity(0));
    let line = work_row(FIRST_ROOT, b"goal");
    fixture.go(Address::Chat { task: f::acts::TASK });
    assert!(work(&fixture.root, FIRST).is_none(), "no foreground Status tab in the chat");
    work_ways(&mut fixture, ways);
    work_changes(&mut fixture, changes, None);
    let out = fixture.up(tasks_frame(roots, List::from_boxed(Box::new([line.clone()])), true));
    let working = live_cursor(&out, true, c::PhaseClass::Working, None);
    fixture.up(Up::ReadDone { read: working, result: Readout::Jig(c::ReadResult::None(c::ReadNone::Busy)) });
    let until = fixture.now.saturating_add(PACE);
    assert_eq!(pages::next_deadline(fixture.root.pages()), Some(until), "the kept retry still arms a deadline");

    fixture.now = until;
    let env = skein_lib::Env { now: fixture.now, ..f::env(&fixture.limits) };
    let mut out = Queue::uncapped();
    crate::fire(&mut fixture.root, &env, &mut out);
    let working = live_cursor(&out, true, c::PhaseClass::Working, None);
    let after = c::Cursor::new(b"beyond the watch".as_slice().into(), 32).unwrap();
    let out = fixture.up(live_page(working, List::from_boxed(Box::new([line])), Some(after.clone())));
    let continued = live_cursor(&out, true, c::PhaseClass::Working, Some(&after));
    let extra = work_row(PAST_WINDOW, b"milestone");
    let mut out = fixture.up(live_page(continued, List::from_boxed(Box::new([extra.clone()])), None));
    for phase in [c::PhaseClass::Waiting, c::PhaseClass::Held, c::PhaseClass::Closing] {
        let read = live_cursor(&out, true, phase, None);
        out = fixture.up(live_page(read, List::with_capacity(0), None));
    }
    let returned = fixture.go(Address::Home { project: FIRST });
    for request in &returned {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down:
                        Down::Open { .. }
                        | Down::Read {
                            what: Readable::Jig(c::Read::Tasks { query: c::TaskQuery { work_roots: true, .. }, .. }),
                            ..
                        },
                },
        } = request
        {
            panic!("return uses the reads completed while away: {request:?}");
        }
    }
    let pieces = work(&fixture.root, FIRST).unwrap();
    let mut tasks = List::with_capacity(pieces.len());
    for piece in &pieces {
        tasks.push(piece.task).unwrap();
    }
    assert_eq!(tasks.as_slice(), [PAST_WINDOW, FIRST_ROOT]);
    let tab = fixture.root.pages().launchpad_status_tab().unwrap();
    assert_eq!(tab.line(fixture.root.client(), PAST_WINDOW), Some(&extra));
}

#[test]
fn a_chat_run_watch_leaves_the_kept_chats_walk_intact() {
    const CHAT: u64 = f::acts::TASK;
    let (mut fixture, _) = picker_home(&[FIRST], true);
    let watch = fixture.watch(task_subject(&fixture, FIRST, None, true));
    let mut row = task_line(FIRST);
    row.chip.task = CHAT;
    fixture.up(tasks_frame(watch, List::from_boxed(Box::new([row.clone()])), false));
    fixture.go(Address::Chat { task: CHAT });
    waiting_chat(&mut fixture);

    let mut running = f::chat::task();
    running.chip.task = CHAT;
    running.project = FIRST;
    running.waits_on = c::WaitsOn::Nothing;
    row.chip.phase = running.chip.phase;
    row.chip.details.phase = running.chip.details.phase.clone();
    row.waits_on = running.waits_on.clone();
    fixture.up(tasks_frame(watch, List::from_boxed(Box::new([row.clone()])), true));
    let (handle, working) = fire_kept_chats(&mut fixture);

    fixture.up(Up::Watched {
        watch: fixture.watch(Watchable::Jig(c::Subject::Task { task: CHAT })),
        event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(running))),
    });
    let run = fixture.root.pages().chat().unwrap().run.expect("the live chat watches the run");
    assert_ne!(run, handle, "the run watch must not replace the traversal read");
    assert!(fixture.root.client().document(run).is_some(), "the client admitted the watch");
    let mut out = fixture.up(live_page(working, List::from_boxed(Box::new([row.clone()])), None));
    for phase in [c::PhaseClass::Waiting, c::PhaseClass::Held, c::PhaseClass::Closing] {
        let read = live_cursor(&out, false, phase, None);
        out = fixture.up(live_page(read, List::with_capacity(0), None));
    }
    fixture.go(Address::Home { project: FIRST });
    assert_eq!(fixture.root.pages().chats().unwrap().live(fixture.root.client()).unwrap().as_slice(), [row]);
}

fn fire_kept_chats(fixture: &mut Across) -> (jig_client::Handle, Token) {
    let env = skein_lib::Env { now: fixture.now, ..f::env(&fixture.limits) };
    let mut child = Queue::uncapped();
    pages::fire(&mut fixture.root.pages, &env, &fixture.root.client, &mut child);
    // Capture the page handle before Jig translates it to an unrelated wire token.
    let mut started = None;
    while let Some(request) = child.pop() {
        if let pages::Request::Client(event) = request {
            let handle = if let jig_client::Event::Read { handle, read: Readable::Jig(c::Read::Tasks { query, .. }) } =
                &event
                && query.phase == Some(c::PhaseClass::Working)
            {
                Some(*handle)
            } else {
                None
            };
            let out = fixture.event(Event::Client { event });
            if let Some(handle) = handle {
                let token = live_cursor(&out, false, c::PhaseClass::Working, None);
                assert!(started.replace((handle, token)).is_none(), "one walk starts at a time");
            }
        }
    }
    started.expect("the kept Chats list fired a page read")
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

fn launchpad_watches(fixture: &Across) -> [Token; 9] {
    let [roots, ways, changes] = work_subjects(fixture, FIRST);
    [
        fixture.status_watch(FIRST),
        inbox_watch(fixture),
        fixture.watch(task_subject(fixture, FIRST, None, true)),
        roles_watch(fixture),
        fixture.decided_watch(FIRST),
        fixture.watch(forge::findings::watch(FIRST, &fixture.limits.forge).unwrap()),
        fixture.watch(roots),
        fixture.watch(ways),
        fixture.watch(changes),
    ]
}

#[test]
fn changing_project_or_returning_to_start_releases_kept_watches() {
    for (address, project) in
        [(Address::Home { project: SECOND }, Some(SECOND)), (Address::Inbox { filter: Filter::ALL }, None)]
    {
        let mut fixture = Across::new(&[FIRST, SECOND], Address::Accounts);
        offer_goal_template(&mut fixture);
        fixture.event(Event::Launchpad);
        fixture.go(Address::Home { project: FIRST });
        fixture.event(Event::StatusTab { shown: true });
        fixture.ack();
        let owned = launchpad_watches(&fixture);
        fixture.go(Address::Chat { task: f::acts::TASK });
        let out = fixture.go(address);
        let closed = closes(&out);
        for watch in owned {
            assert!(closed.contains(&watch), "left {watch:?} at {project:?}");
        }
        assert!(opened_statuses(&out).is_empty());
        assert!(fixture.root.pages().launchpad_status_tab().is_none());
        let shown = fixture.event(Event::StatusTab { shown: true });
        assert_eq!(opened_statuses(&shown).as_ref(), project.as_slice());
        if let Some(project) = project {
            assert_eq!(fixture.watches(task_subject(&fixture, project, Some(true), false)), 0);
            for subject in work_subjects(&fixture, project) {
                assert_eq!(fixture.watches(subject), 1, "the Status tab opens the new project's own work reads");
            }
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
    ];
    fixture.ack();
    let out = fixture.go(Address::Chat { task: f::acts::TASK });
    for watch in owned {
        assert!(closes(&out).contains(&watch), "browser Home leaves {watch:?}");
    }
}

#[test]
fn browser_home_does_not_watch_standalone_findings() {
    let (fixture, _) = picker_home(&[FIRST], false);
    let subject = forge::findings::watch(FIRST, &fixture.limits.forge).unwrap();
    assert_eq!(fixture.watches(subject), 0);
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
    fixture.up(tasks_frame(watch, List::from_boxed(Box::new([task_line(FIRST)])), false));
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
        // A delivered panel with no project-owned ways leaves the step known but unfinished.
        let ways = fixture.watch(pages::project_ways::watch(FIRST, &fixture.limits.forge).unwrap());
        fixture.up(Up::Watched { watch: ways, event: c::WatchEvent::Opened });
        work_ways(&mut fixture, ways);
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
fn status_agent_alone_does_not_finish_to_begin() {
    const STATUS_AGENT: u32 = 23;
    const PROJECT_AREAS: u32 = 14;
    const STATUS_CHANGED: u32 = 1;
    const AREAS_CHANGED: u32 = 2;
    let (mut fixture, entered) = picker_home(&[FIRST], true);
    own_chats(&mut fixture, &entered);
    fixture.settle();
    let forges = fixture.watch(forge::forges::watch(&fixture.limits.forge).unwrap());
    super::super::home::adopted_repository(&mut fixture.root, forges, FIRST);
    let watch = fixture.watch(Watchable::Jig(c::Subject::Settings));
    for (kind, newest, beginning) in [(STATUS_AGENT, STATUS_CHANGED, true), (PROJECT_AREAS, AREAS_CHANGED, false)] {
        fixture.up(Up::Watched {
            watch,
            event: c::WatchEvent::Delivered(c::Delivery::Settings(Box::new(c::SettingsDocument {
                newest,
                settings: List::from_boxed(Box::new([c::SettingLine {
                    name: None,
                    setting: c::Setting::Application { kind, scope: FIRST, number: 1 },
                    shown: None,
                    follows: c::SettingFollows::Change,
                    last: Some(newest),
                    application: None,
                }])),
                held: List::uncapped(),
                pending: List::uncapped(),
            }))),
        });
        assert_eq!(pages::home::beginning(&fixture.root, FIRST, AT), beginning, "kind {kind}");
    }
}

#[test]
fn browser_home_watches_status_and_looks_without_status_tab() {
    let (fixture, ready) = ready_home(false);
    assert_eq!(fixture.watches(forge::status::watch(FIRST, &fixture.limits.forge).unwrap()), 1);
    assert_eq!(looks(&ready).as_ref(), [FIRST], "browser Home does not wait for status to look");
    assert!(fixture.root.pages().launchpad_status_tab().is_none());
}

#[test]
fn launchpad_looks_only_at_the_root_project() {
    let (mut fixture, entered) = picker_home(&[FIRST, SECOND, THIRD], true);
    assert!(looks(&entered).is_empty());
    assert!(looks(&fixture.event(Event::StatusTab { shown: true })).is_empty());
    assert_eq!(
        looks(&picker_status(&mut fixture, FIRST, None, None)).as_ref(),
        [FIRST],
        "the Status tab's entry look does not wait on the closed chats page"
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
fn launchpad_looks_only_while_status_tab_shows_and_keeps_its_sitting() {
    use skein_lib::{Duration, Time};
    const LOOK_INTERVAL: Duration = Duration::from_secs(10 * 60); // Home's recurring look.
    const LANDED_ON_ENTRY: u64 = 3;
    const SEEN_ON_ENTRY: u64 = 1;
    const LANDED_ON_RETURN: u64 = 5;
    const LANDINGS_SINCE_ENTRY: u64 = 4; // Delivered main 5 less the entry's seen_main 1.
    let (mut fixture, ready) = ready_home(true);
    assert!(looks(&ready).is_empty(), "no look at start");
    let opened = fixture.event(Event::StatusTab { shown: true });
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
    assert!(looks(&fixture.event(Event::StatusTab { shown: false })).is_empty());
    env.now = env.now.saturating_add(LOOK_INTERVAL);
    out.clear();
    crate::fire(&mut fixture.root, &env, &mut out);
    assert!(looks(&out).is_empty(), "no renewal on another tab");
    out.clear();
    crate::step(&mut fixture.root, &env, Event::StatusTab { shown: true }, &mut out);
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
    assert!(looks(&out).is_empty(), "return alone does not count as showing the Status tab");
    out.clear();
    crate::step(&mut fixture.root, &env, Event::StatusTab { shown: true }, &mut out);
    assert_eq!(looks(&out).as_ref(), [FIRST], "one look on the report that shows the Status tab");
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
    }]));
    fixture.family(
        fixture.decided_watch(FIRST),
        wire::decisions(&w::Decisions { project: FIRST, rows: List::with_capacity(0), asked, cut: false }),
    );
    let root = &fixture.root;
    assert_eq!(pages::launchpad::needs(root, FIRST), Needs::Count { count: 1, cut: false });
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
        let mut first = task_line(FIRST);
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
            fixture.go(Address::Changes { project: FIRST });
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
                let mut role = task_line(FIRST);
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
        let approvals = w::Approvals {
            rows: List::with_capacity(0),
            more: 0,
            follows: List::with_capacity(0),
            stock: List::with_capacity(0),
            role_files: List::with_capacity(0),
        };
        self.answer(StartRead::Approvals, family_frame(watch, wire::approvals(&approvals)));
        let watch = self.across.watch(task_subject(&self.across, FIRST, None, true));
        let more = self.held == Some(StartRead::Chats);
        let rows = if more { List::from_boxed(Box::new([task_line(FIRST)])) } else { List::with_capacity(0) };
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
            reds_owed: 0,
            project: FIRST,
            rows: List::with_capacity(0),
            areas: List::with_capacity(0),
            triager: None,
            holder: w::Holder::Party(w::HolderParty { number: f::PARTY }),
            cut: false,
            areas_from: None,
            roles_from: None,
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
        offer_goal_template(&mut f.across);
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
