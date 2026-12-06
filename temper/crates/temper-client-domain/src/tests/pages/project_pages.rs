mod tasks;

use super::fixtures;
use crate::{
    Address, ChatsFilter, GoalsFilter,
    address::{Filter, Kind},
    pages::{self, Act, Event, Pages, Request, switcher},
};
use jig_client::{Handle, Readable, Told, Watchable, contract as c};
use skein_lib::{List, Queue, Token};

const OTHER: u32 = 2;
const UNKNOWN: u32 = 3;
// The owner's project and OTHER are the fixture's two membership rows.
const PROJECT_ROWS: u32 = 2;

struct Fixture {
    root: crate::Domain,
    pages: Pages,
    watch: Token,
    out: Queue<Request>,
}

fn fixture() -> Fixture {
    let limits = fixtures::limits();
    let mut root = crate::unlinked(&limits, fixtures::SEED);
    let watch = fixtures::start(&mut root, List::with_capacity(0));
    Fixture { root, pages: Pages::new(), watch, out: Queue::uncapped() }
}

fn event(f: &mut Fixture, event: Event) {
    pages::step(&mut f.pages, &fixtures::env(&fixtures::limits()), f.root.client(), event, &mut f.out);
}

fn deliver(f: &mut Fixture, me: c::Me) {
    crate::step(
        &mut f.root,
        &fixtures::env(&fixtures::limits()),
        crate::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Watched {
                    watch: f.watch,
                    event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me))),
                },
            },
        },
        &mut Queue::uncapped(),
    );
    event(f, Event::Told { told: Told::Changed { handle: pages::me_handle() } });
}

fn two_projects() -> c::Me {
    let mut me = fixtures::chats::me();
    let owner = me.projects.get(0).expect("first project").clone();
    let mut other = owner.clone();
    other.project = OTHER;
    other.name = fixtures::project(OTHER, b"other").name;
    me.projects = List::with_capacity(PROJECT_ROWS);
    me.projects.push(owner).expect("first");
    me.projects.push(other).expect("second");
    me
}

fn project_reads(out: &mut Queue<Request>, wanted: u32) -> List<Handle> {
    let mut reads = List::uncapped();
    while let Some(request) = out.pop() {
        if let Request::Client(jig_client::Event::Read { handle, read: Readable::Jig(c::Read::Project { project }) }) =
            request
            && project == wanted
        {
            reads.push(handle).expect("uncapped reads");
        }
    }
    reads
}

#[test]
fn home_and_settings_keep_one_read_while_listed_and_leave_when_unlisted() {
    for address in [Address::Home { project: OTHER }, Address::Settings { project: OTHER }] {
        for before_me in [false, true] {
            let mut f = fixture();
            if !before_me {
                deliver(&mut f, two_projects());
            }
            event(&mut f, Event::Went { address: address.clone() });
            let mut reads = project_reads(&mut f.out, OTHER);
            if before_me {
                assert!(reads.is_empty(), "the rail waits for the hello's me");
                deliver(&mut f, two_projects());
                reads = project_reads(&mut f.out, OTHER);
            }
            assert_eq!(reads.len(), 1);
            let handle = *reads.get(0).expect("one project read");
            deliver(&mut f, two_projects());
            assert!(project_reads(&mut f.out, OTHER).is_empty(), "no second read while pending");
            deliver(&mut f, fixtures::chats::me());
            assert_eq!(f.pages.address(), &Address::Home { project: fixtures::PROJECT });
            event(
                &mut f,
                Event::Told {
                    told: Told::Page { handle, page: jig_client::Readout::Jig(c::ReadResult::None(c::ReadNone::Gone)) },
                },
            );
            event(&mut f, Event::Went { address: address.clone() });
            deliver(&mut f, fixtures::chats::me());
            assert!(project_reads(&mut f.out, OTHER).is_empty(), "no read for an unlisted project");
            deliver(&mut f, two_projects());
            assert!(project_reads(&mut f.out, OTHER).is_empty(), "restoring membership does not reopen the page");
            event(&mut f, Event::Went { address: address.clone() });
            assert_eq!(project_reads(&mut f.out, OTHER).len(), 1, "a new visit reads again");
        }
    }
}

#[test]
fn listed_home_and_settings_share_the_teams_read_and_membership_refresh() {
    for address in [Address::Home { project: OTHER }, Address::Settings { project: OTHER }] {
        let mut f = fixture();
        deliver(&mut f, two_projects());
        event(&mut f, Event::Went { address: address.clone() });
        let reads = project_reads(&mut f.out, OTHER);
        assert_eq!(reads.len(), 1, "only Team's rail read");
        let handle = *reads.get(0).expect("Team read");
        event(
            &mut f,
            Event::Told {
                told: Told::Page { handle, page: jig_client::Readout::Jig(c::ReadResult::None(c::ReadNone::Unknown)) },
            },
        );
        event(&mut f, Event::Went { address: address.clone() });
        assert!(project_reads(&mut f.out, OTHER).is_empty());
        let mut me = two_projects();
        if let Address::Home { .. } = address {
            // temper/docs/design/client/pages/home.md, 1, Its budget, applies work.md, 1, While open.
            deliver(&mut f, me.clone());
            assert!(project_reads(&mut f.out, OTHER).is_empty(), "equal me keeps Home's rail read");
            let project = me.projects.get_mut(1).expect("second project");
            assert_eq!(project.project, OTHER);
            project.members = project.members.checked_add(1).expect("membership mark advances");
        }
        deliver(&mut f, me);
        assert_eq!(project_reads(&mut f.out, OTHER).len(), 1, "listed projects retain Team's refresh");
    }
}

#[test]
fn named_project_addresses_wait_for_the_first_me() {
    use crate::address::ProjectPage;
    for listed in [true, false] {
        for page in [ProjectPage::Home, ProjectPage::Settings, ProjectPage::Repositories, ProjectPage::Ask] {
            let expected = if listed {
                page.clone().at(OTHER).expect("ordinary project page")
            } else {
                Address::Home { project: fixtures::PROJECT }
            };
            let mut f = fixture();
            event(&mut f, Event::Named { name: b"Other".as_slice().into(), page, returning: false });
            assert!(f.pages.root_pending());
            assert_eq!(f.pages.project(), None);
            assert!(project_reads(&mut f.out, OTHER).is_empty());
            deliver(&mut f, if listed { two_projects() } else { fixtures::chats::me() });
            assert!(!f.pages.root_pending());
            assert_eq!(f.pages.address(), &expected);
            assert_eq!(f.pages.project(), expected.project());
            let mut replace = false;
            for request in &f.out {
                if let Request::Replace { address } = request {
                    replace |= address == &expected;
                }
            }
            assert!(replace, "replace the path with the resolved address");
            if !listed {
                deliver(&mut f, two_projects());
                assert_eq!(f.pages.address(), &expected, "a missing path does not reopen on a later me");
            }
        }
    }
}

#[test]
fn going_to_project_pages_opens_the_named_project() {
    for address in [
        Address::Home { project: OTHER },
        Address::Settings { project: OTHER },
        Address::Repositories { project: OTHER },
        Address::Ask { project: OTHER },
    ] {
        let mut f = fixture();
        deliver(&mut f, two_projects());
        event(&mut f, Event::Went { address });
        assert_eq!(f.pages.project(), Some(OTHER));
    }
}

#[test]
fn unlisted_project_addresses_keep_the_open_project() {
    for address in [
        Address::Home { project: UNKNOWN },
        Address::Settings { project: UNKNOWN },
        Address::Repositories { project: UNKNOWN },
        Address::Ask { project: UNKNOWN },
    ] {
        let mut f = fixture();
        deliver(&mut f, two_projects());
        event(&mut f, Event::Act { act: Act::Project { project: OTHER } });
        event(&mut f, Event::Went { address });
        deliver(&mut f, two_projects());
        assert_eq!(f.pages.project(), Some(OTHER));
    }
}

#[test]
fn switching_projects_keeps_home_settings_ask_or_chats() {
    for (address, shown) in [
        (Address::Home { project: fixtures::PROJECT }, Some(Address::Home { project: OTHER })),
        (Address::AllHome, Some(Address::Home { project: OTHER })),
        (
            Address::Inbox { filter: Filter::ALL },
            Some(Address::Inbox { filter: Filter { project: Some(OTHER), kind: None, goal: None } }),
        ),
        (
            Address::Inbox {
                filter: Filter { project: Some(fixtures::PROJECT), kind: Some(Kind::Question), goal: Some(7) },
            },
            Some(Address::Inbox { filter: Filter { project: Some(OTHER), kind: Some(Kind::Question), goal: None } }),
        ),
        (
            Address::Inbox { filter: Filter { project: None, kind: Some(Kind::Question), goal: None } },
            Some(Address::Inbox { filter: Filter { project: Some(OTHER), kind: Some(Kind::Question), goal: None } }),
        ),
        (
            Address::Inbox { filter: Filter { project: Some(OTHER), kind: None, goal: Some(7) } },
            Some(Address::Inbox { filter: Filter { project: Some(OTHER), kind: None, goal: Some(7) } }),
        ),
        (Address::WorkOverview { project: fixtures::PROJECT }, Some(Address::WorkOverview { project: OTHER })),
        (Address::Changes { project: fixtures::PROJECT }, Some(Address::Changes { project: OTHER })),
        (Address::Settings { project: fixtures::PROJECT }, Some(Address::Settings { project: OTHER })),
        (Address::Ask { project: fixtures::PROJECT }, Some(Address::Ask { project: OTHER })),
        (Address::Role { project: fixtures::PROJECT, charter: 4 }, Some(Address::Settings { project: OTHER })),
        (Address::Rule { project: fixtures::PROJECT, kind: 2, number: 1 }, Some(Address::Settings { project: OTHER })),
        (Address::Chats { filter: ChatsFilter::All }, None),
        (Address::NewChat, None),
    ] {
        let mut f = fixture();
        deliver(&mut f, two_projects());
        event(&mut f, Event::Went { address: address.clone() });
        while f.out.pop().is_some() {}
        event(&mut f, Event::Act { act: Act::Project { project: OTHER } });
        assert_eq!(f.pages.project(), Some(OTHER));
        assert_eq!(f.pages.address(), &address);
        let mut requested = None;
        while let Some(request) = f.out.pop() {
            match request {
                Request::Show { address } => requested = Some(address),
                Request::Push(_)
                | Request::Screen { .. }
                | Request::KeepLook { .. }
                | Request::Pick { .. }
                | Request::Save { .. }
                | Request::Client(_)
                | Request::Replace { .. }
                | Request::OpenTab { .. } => {}
            }
        }
        assert_eq!(requested, shown);
    }
}

#[test]
fn project_pages_keep_the_switchers_rename_form() {
    for address in [
        Address::Home { project: fixtures::PROJECT },
        Address::Changes { project: fixtures::PROJECT },
        Address::Settings { project: fixtures::PROJECT },
        Address::Repositories { project: fixtures::PROJECT },
        Address::Ask { project: fixtures::PROJECT },
    ] {
        let mut f = fixture();
        deliver(&mut f, two_projects());
        event(&mut f, Event::Act { act: Act::Switcher(switcher::Act::Rename) });
        event(
            &mut f,
            Event::Act { act: Act::Switcher(switcher::Act::RenameWords { words: b"Changed".as_slice().into() }) },
        );
        event(&mut f, Event::Went { address });
        assert_eq!(f.pages.switcher().renaming(), Some(fixtures::PROJECT));
        assert_eq!(f.pages.switcher().rename_words(), b"Changed");
    }
}

#[test]
fn choosing_a_project_keeps_the_repositories_tab() {
    let mut f = fixture();
    deliver(&mut f, two_projects());
    event(&mut f, Event::Went { address: Address::Repositories { project: fixtures::PROJECT } });
    while f.out.pop().is_some() {}
    event(&mut f, Event::Act { act: Act::Project { project: OTHER } });
    assert_eq!(f.pages.project(), Some(OTHER));
    assert_eq!(f.out.pop(), Some(Request::Show { address: Address::Repositories { project: OTHER } }));
}

#[test]
fn choosing_a_project_stays_on_forges_and_accounts() {
    for address in [Address::Forges, Address::Accounts] {
        let mut f = fixture();
        deliver(&mut f, two_projects());
        event(&mut f, Event::Went { address: address.clone() });
        while f.out.pop().is_some() {}
        event(&mut f, Event::Act { act: Act::Project { project: OTHER } });
        assert_eq!(f.pages.project(), Some(OTHER));
        assert_eq!(f.pages.address(), &address);
        assert!(f.out.is_empty());
    }
}

#[test]
fn choosing_a_project_keeps_the_builders_tab_or_team() {
    const OPEN: u32 = 3;
    const CHOSEN: u32 = 4;
    let mut me = two_projects();
    me.projects.get_mut(0).expect("open project").project = OPEN;
    me.projects.get_mut(1).expect("chosen project").project = CHOSEN;
    for (address, expected) in [
        (Address::Builders { project: OPEN }, Address::Builders { project: CHOSEN }),
        (Address::Team { project: OPEN, role: None }, Address::Team { project: CHOSEN, role: None }),
    ] {
        let mut f = fixture();
        deliver(&mut f, me.clone());
        event(&mut f, Event::Went { address });
        while f.out.pop().is_some() {}
        event(&mut f, Event::Act { act: Act::Project { project: CHOSEN } });
        assert_eq!(f.pages.project(), Some(CHOSEN));
        assert_eq!(f.out.pop(), Some(Request::Show { address: expected }));
    }
}

fn goals_addresses(project: u32) -> [Address; 2] {
    [Address::Goals { project, filter: GoalsFilter::All }, Address::Goals { project, filter: GoalsFilter::Needs }]
}

fn work_me() -> c::Me {
    let mut me = two_projects();
    for project in me.projects.iter_mut() {
        let chat = project.templates.get(0).expect("chat template").clone();
        let mut goal = chat.clone();
        goal.number = jig_client::shapes::GOAL;
        goal.tracked = Some(1);
        project.templates = List::from_boxed(Box::from([chat, goal]));
    }
    me
}

fn requests(f: &mut Fixture) -> List<Request> {
    let mut requests = List::uncapped();
    while let Some(request) = f.out.pop() {
        requests.push(request).expect("uncapped requests");
    }
    requests
}

struct WorkReads {
    goal_handles: [Handle; 3],
    chat_handles: [Handle; 3],
    change: Handle,
    chat_query: c::TaskQuery,
}

fn page_watch(opened: &List<Request>, wanted: &Watchable) -> Option<Handle> {
    let mut watch = None;
    for request in opened {
        if let Request::Client(jig_client::Event::Watch { handle, subject }) = request
            && subject == wanted
        {
            assert!(watch.replace(*handle).is_none(), "one watch for {wanted:?}");
        }
    }
    watch
}

fn work_reads(f: &mut Fixture, address: &Address) -> WorkReads {
    let project = fixtures::PROJECT;
    let goals = f.pages.goals().expect("legacy goals list");
    let chats = f.pages.chats().expect("legacy chats list");
    assert_eq!(f.pages.changes().expect("changes on Work").project, project);

    let chat_handles = [chats.live, chats.closed, chats.goals];
    let goal_query = c::TaskQuery {
        parts: List::from_boxed(Box::new([temper_client_domain_forge::parts::asks(
            temper_client_protocol_wire::GOAL_PART,
        )])),
        project: Some(project),
        requester: None,
        root: None,
        parent: None,
        label: Some(7),
        phase: None,
        executor: None,
        tracked: Some(true),
        work_roots: false,
        order: c::QueryOrder::Priority,
    };
    let chat_query = c::TaskQuery {
        parts: List::from_boxed(Box::new([
            temper_client_domain_forge::parts::asks(temper_client_protocol_wire::CHAT_PART),
            temper_client_domain_forge::parts::asks(temper_client_protocol_wire::CHANGE_PART),
        ])),
        requester: Some(c::Requester::Person(fixtures::PARTY)),
        tracked: None,
        order: c::QueryOrder::Activity,
        ..goal_query.clone()
    };
    let mut expected = List::uncapped();
    for (handle, query) in [(goals.live, goal_query.clone()), (chats.live, chat_query.clone())] {
        expected
            .push(Request::Client(jig_client::Event::Watch {
                handle,
                subject: Watchable::Jig(c::Subject::Tasks { query, window: fixtures::limits().client.domain.rows }),
            }))
            .expect("watch");
    }
    for (handle, query) in [(goals.ended, goal_query), (chats.closed, chat_query.clone())] {
        expected
            .push(Request::Client(jig_client::Event::Read {
                handle,
                read: Readable::Jig(c::Read::Tasks {
                    query: c::TaskQuery { phase: Some(c::PhaseClass::Ended), order: c::QueryOrder::Ended, ..query },
                    live: None,
                    ended: None,
                }),
            }))
            .expect("ended read");
    }
    let goal_lists = [goals.live, goals.ended];
    let opened = requests(f);
    let mut needs = None;
    for request in &opened {
        match request {
            Request::Client(jig_client::Event::Read {
                read: Readable::Jig(c::Read::Notes { .. } | c::Read::Inbox { .. }),
                ..
            }) => panic!("list rows read no notes or inbox page"),
            Request::Client(jig_client::Event::Watch {
                handle,
                subject: Watchable::Jig(c::Subject::Inbox { project: Some(number), parts, window }),
                ..
            }) => {
                assert_eq!((*number, *window), (project, fixtures::limits().client.domain.rows));
                assert_eq!(
                    parts.as_slice(),
                    &[temper_client_domain_forge::parts::asks(temper_client_protocol_wire::NEED_PART)]
                );
                assert!(needs.replace(*handle).is_none(), "one project's needs watch");
            }
            Request::Push(_)
            | Request::Screen { .. }
            | Request::KeepLook { .. }
            | Request::Pick { .. }
            | Request::Save { .. }
            | Request::OpenTab { .. }
            | Request::Client(_)
            | Request::Show { .. }
            | Request::Replace { .. } => {}
        }
    }
    let goal_handles = [goal_lists[0], goal_lists[1], needs.expect("project watch")];
    for request in &expected {
        assert!(opened.as_slice().contains(request), "{address:?}: missing {request:?}, got {opened:?}");
    }
    let subject = crate::forge::changes::watch(project, &fixtures::limits().forge).expect("changes watch");
    let change = page_watch(&opened, &subject).expect("changes watch opened");
    let mut handles = alloc::collections::BTreeSet::new();
    for handle in goal_handles.into_iter().chain(chat_handles).chain([change]) {
        assert!(handles.insert(handle.number), "independent page handles");
    }
    WorkReads { goal_handles, chat_handles, change, chat_query }
}

fn piece_subjects(project: u32) -> [Watchable; 5] {
    use temper_client_protocol_wire::{CHANGE_PART, NEED_PART, WORK_PART};
    let limits = fixtures::limits();
    let window = limits.client.domain.rows;
    [
        Watchable::Jig(c::Subject::Tasks {
            query: c::TaskQuery {
                project: Some(project),
                work_roots: true,
                order: c::QueryOrder::Number,
                parts: List::from_boxed(Box::new([
                    temper_client_domain_forge::parts::asks(WORK_PART),
                    temper_client_domain_forge::parts::asks(CHANGE_PART),
                ])),
                requester: None,
                root: None,
                parent: None,
                label: None,
                phase: None,
                executor: None,
                tracked: None,
            },
            window,
        }),
        pages::project_ways::watch(project, &limits.forge).expect("ways"),
        Watchable::Jig(c::Subject::Inbox {
            window,
            project: Some(project),
            parts: List::from_boxed(Box::new([temper_client_domain_forge::parts::asks(NEED_PART)])),
        }),
        crate::forge::changes::watch(project, &limits.forge).expect("changes"),
        crate::forge::status::watch(project, &limits.forge).expect("status"),
    ]
}

fn released(requests: &List<Request>, handle: Handle) -> bool {
    requests.as_slice().contains(&Request::Client(jig_client::Event::Unwatch { handle }))
}

fn piece_move(f: &mut Fixture, address: Address) -> List<Request> {
    event(f, Event::Went { address });
    requests(f)
}

fn check_piece_moves(project: u32) {
    let home = Address::Home { project };
    let subjects = piece_subjects(project);
    let mut f = fixture();
    deliver(&mut f, work_me());
    requests(&mut f);
    let opening = piece_move(&mut f, home.clone());
    let mut watches = subjects.each_ref().map(|subject| page_watch(&opening, subject).expect("Home opens watch"));
    let mut distinct = alloc::collections::BTreeSet::new();
    for watch in watches {
        assert!(distinct.insert(watch.number));
    }
    for destination in goals_addresses(project) {
        let moved = piece_move(&mut f, destination.clone());
        for (index, (subject, handle)) in subjects.iter().zip(watches).enumerate() {
            assert_eq!(released(&moved, handle), index != 2 && index != 3, "{destination:?}: {subject:?}");
            assert!(page_watch(&moved, subject).is_none());
        }
        assert!(f.pages.goals().is_some() && f.pages.chats().is_some());
        let moved = piece_move(&mut f, home.clone());
        for (index, subject) in subjects.iter().enumerate() {
            if index == 2 || index == 3 {
                assert!(page_watch(&moved, subject).is_none());
            } else {
                let reopened = page_watch(&moved, subject).expect("Home reopens its own watch");
                assert_ne!(watches[index], reopened);
                watches[index] = reopened;
            }
        }
    }
    check_changes_moves(&mut f, project, &subjects, &mut watches);
    let switched = piece_move(&mut f, Address::Home { project: OTHER });
    assert_eq!(f.pages.changes().unwrap().project, OTHER);
    for (new_subject, old) in piece_subjects(OTHER).iter().zip(watches) {
        assert!(released(&switched, old));
        assert_ne!(page_watch(&switched, new_subject).expect("other project's watch"), old);
    }
    let left = piece_move(&mut f, Address::Team { project: OTHER, role: None });
    for (index, subject) in piece_subjects(OTHER).iter().enumerate() {
        let old = page_watch(&switched, subject).unwrap();
        assert!(released(&left, old));
        let opened = page_watch(&left, subject);
        if index == 3 {
            assert_ne!(opened.expect("Team's own changes watch"), old);
        } else {
            assert_eq!(opened, None, "Team does not reopen {subject:?}");
        }
    }
}

fn check_changes_moves(f: &mut Fixture, project: u32, subjects: &[Watchable; 5], watches: &mut [Handle; 5]) {
    let [roots, ways, needs, changes, status] = *watches;
    let [roots_subject, ways_subject, needs_subject, changes_subject, status_subject] = subjects;
    let goals = f.pages.goals().expect("Home's goals list");
    let chats = f.pages.chats().expect("Home's chats list");
    let legacy = [goals.live, goals.ended, chats.live, chats.closed, chats.goals];
    let moved = piece_move(f, Address::Changes { project });
    for handle in legacy {
        assert!(released(&moved, handle));
    }
    assert!(f.pages.goals().is_none() && f.pages.chats().is_none());
    assert!(released(&moved, needs) && released(&moved, status));
    assert!(page_watch(&moved, needs_subject).is_none() && page_watch(&moved, status_subject).is_none());
    let working = piece_move(f, Address::WorkOverview { project });
    let returned = piece_move(f, Address::Home { project });
    for requests in [&moved, &working, &returned] {
        for (subject, handle) in [(roots_subject, roots), (ways_subject, ways), (changes_subject, changes)] {
            assert!(!released(requests, handle), "kept {subject:?}");
            assert!(page_watch(requests, subject).is_none(), "not reopened: {subject:?}");
        }
    }
    let fresh_needs = page_watch(&working, needs_subject).expect("Work reopens project needs");
    assert_ne!(fresh_needs, needs);
    assert!(!released(&returned, fresh_needs));
    assert!(page_watch(&returned, needs_subject).is_none());
    let fresh_status = page_watch(&returned, status_subject).expect("Home reopens status");
    assert_ne!(fresh_status, status);
    *watches = [roots, ways, fresh_needs, changes, fresh_status];
}

#[test]
fn changes_keeps_its_watch_when_legacy_lists_close() {
    let project = fixtures::PROJECT;
    check_piece_moves(project);
    for address in goals_addresses(project) {
        let mut f = fixture();
        deliver(&mut f, work_me());
        requests(&mut f);
        event(&mut f, Event::Went { address: address.clone() });
        let WorkReads { goal_handles, chat_handles, change, chat_query } = work_reads(&mut f, &address);
        for destination in goals_addresses(project) {
            assert!(piece_move(&mut f, destination.clone()).is_empty(), "the legacy lists stay open");
            assert_eq!(f.pages.goals().unwrap().live, goal_handles[0]);
            assert_eq!(f.pages.chats().unwrap().live, chat_handles[0]);
            assert_eq!(f.pages.changes().unwrap().project, project);
            if let Address::Goals { filter, .. } = destination {
                assert_eq!(f.pages.goals().unwrap().filter, filter);
            }
            assert!(piece_move(&mut f, address.clone()).is_empty(), "the legacy lists stay open");
        }
        event(&mut f, Event::Went { address: Address::Chats { filter: ChatsFilter::All } });
        assert!(f.pages.goals().is_none());
        assert!(f.pages.changes().is_none());
        assert_eq!(f.pages.chats().unwrap().filter, ChatsFilter::All);
        let left = requests(&mut f);
        for handle in goal_handles.into_iter().chain(chat_handles).chain([change]) {
            assert!(
                left.as_slice().contains(&Request::Client(jig_client::Event::Unwatch { handle })),
                "released {handle:?}"
            );
        }
        let chats = f.pages.chats().unwrap();
        assert!(
            left.as_slice().contains(&Request::Client(jig_client::Event::Watch {
                handle: chats.live,
                subject: Watchable::Jig(c::Subject::Tasks {
                    query: chat_query,
                    window: fixtures::limits().client.domain.rows
                }),
            })),
            "Chats reopens its own query"
        );
        event(&mut f, Event::Went { address });
        requests(&mut f);
        let goals = f.pages.goals().unwrap().live;
        event(&mut f, Event::Went { address: Address::Home { project: OTHER } });
        assert_eq!(f.pages.changes().unwrap().project, OTHER);
        assert!(requests(&mut f).as_slice().contains(&Request::Client(jig_client::Event::Unwatch { handle: goals })));
    }
}

fn view_read(out: &mut Queue<Request>) -> Option<(Handle, u32, Box<[u8]>)> {
    use temper_client_protocol_wire::{self as wire, v1 as w};
    let mut found = None;
    while let Some(request) = out.pop() {
        if let Request::Client(jig_client::Event::Read { handle, read: Readable::Family { scope, record, .. } }) =
            request
        {
            let reading = wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap();
            if let w::Read::View(view) = &reading.read {
                assert_eq!(scope, c::Scope::Project(view.project));
                assert!(found.is_none(), "only one view read");
                found = Some((handle, view.project, view.address.clone()));
            }
        }
    }
    found
}

#[test]
#[expect(clippy::too_many_lines, reason = "one view-read table covers opening, revisions, refusal and leaving")]
fn role_pages_read_the_named_view_once_and_keep_the_answer() {
    use crate::pages::roles::Read;
    use temper_client_protocol_wire::{self as wire, v1 as w};
    for (address, wanted) in [
        (Address::Settings { project: 3 }, b"roles".as_slice()),
        (Address::Role { project: 3, charter: 4 }, b"charter 4".as_slice()),
        (Address::Rule { project: 3, kind: 2, number: 1 }, b"rule 2/1".as_slice()),
    ] {
        let mut f = fixture();
        let mut watching = Queue::uncapped();
        f.root.client.step_unlinked(
            skein_lib::Time::ZERO,
            skein_lib::Wall::EPOCH,
            jig_client::Event::Watch {
                handle: crate::forge::ways::handle(),
                subject: Watchable::Jig(c::Subject::Settings),
            },
            &mut watching,
        );
        let mut settings = None;
        for request in &watching {
            if let jig_client::UnlinkedRequest::Down {
                down: jig_client::Down::Open { watch, subject: Watchable::Jig(c::Subject::Settings), .. },
            } = request
            {
                settings = Some(*watch);
            }
        }
        let settings = settings.expect("settings watch");
        event(&mut f, Event::Went { address: address.clone() });
        assert!(match f.pages.roles().unwrap().read() {
            Read::Reading => true,
            Read::Drawn(_) | Read::Unreadable => false,
        });
        let (mut handle, project, text) = view_read(&mut f.out).expect("view read");
        assert_eq!(project, 3);
        assert_eq!(text.as_ref(), wanted);
        event(&mut f, Event::Went { address: address.clone() });
        assert_eq!(view_read(&mut f.out), None);
        let card = w::Card {
            line: None,
            name: b"the reviewer".as_slice().into(),
            who: b"an agent".as_slice().into(),
            facts: List::with_capacity(0),
        };
        let view = match address {
            Address::Settings { .. } => w::View::Roles(w::RolesView {
                roles: List::from_boxed(Box::new([w::CharterView { charter: 4, card }])),
            }),
            Address::Role { .. } => w::View::Charter(w::CharterView { charter: 4, card }),
            Address::Rule { .. } => w::View::Rule(w::RuleView { kind: 2, number: 1, card }),
            Address::AllHome
            | Address::Inbox { .. }
            | Address::InboxDetail { .. }
            | Address::Chats { .. }
            | Address::NewChat
            | Address::Told
            | Address::Remembered
            | Address::Members
            | Address::Limits
            | Address::Accounts
            | Address::Forges
            | Address::ConnectForge { .. }
            | Address::ConnectModel { .. }
            | Address::Welcome { .. }
            | Address::Chat { .. }
            | Address::Talk { .. }
            | Address::Task { .. }
            | Address::Work { .. }
            | Address::Home { .. }
            | Address::Goals { .. }
            | Address::Waits { .. }
            | Address::Tasks { .. }
            | Address::WorkOverview { .. }
            | Address::Changes { .. }
            | Address::Team { .. }
            | Address::Repositories { .. }
            | Address::Models { .. }
            | Address::Builders { .. }
            | Address::Ask { .. }
            | Address::Tell { .. }
            | Address::Adopt { .. } => unreachable!("role or rule row"),
        };
        let answer = w::ViewAnswer { view: view.clone() };
        event(
            &mut f,
            Event::Told {
                told: Told::Page {
                    handle,
                    page: jig_client::Readout::Family { family: wire::FORGE, record: Some(wire::view_answer(&answer)) },
                },
            },
        );
        let Read::Drawn(drawn) = f.pages.roles().unwrap().read() else { panic!("drawn view") };
        assert_eq!(drawn, &view);
        for (newest, refresh) in [(1, true), (1, false), (2, true)] {
            f.root.client.step_unlinked(
                skein_lib::Time::ZERO,
                skein_lib::Wall::EPOCH,
                jig_client::Event::Up {
                    up: jig_client::Up::Watched {
                        watch: settings,
                        event: c::WatchEvent::Delivered(c::Delivery::Settings(Box::new(c::SettingsDocument {
                            newest,
                            settings: List::with_capacity(0),
                            held: List::with_capacity(0),
                            pending: List::with_capacity(0),
                        }))),
                    },
                },
                &mut Queue::uncapped(),
            );
            event(&mut f, Event::Told { told: Told::Changed { handle: crate::forge::ways::handle() } });
            let read = view_read(&mut f.out);
            assert_eq!(read.is_some(), refresh, "revision {newest}, {address:?}");
            if let Some((next, scope, words)) = read {
                assert_ne!(next, handle);
                assert_eq!(scope, project);
                assert_eq!(words.as_ref(), wanted);
                handle = next;
                event(
                    &mut f,
                    Event::Told {
                        told: Told::Page {
                            handle,
                            page: jig_client::Readout::Family {
                                family: wire::FORGE,
                                record: Some(wire::view_answer(&answer)),
                            },
                        },
                    },
                );
            }
        }
        event(&mut f, Event::Went { address: Address::Repositories { project: 3 } });
        assert!(f.pages.roles().is_none());
        let mut unwatched = false;
        for request in &f.out {
            unwatched |= *request == Request::Client(jig_client::Event::Unwatch { handle });
        }
        assert!(unwatched);
        event(&mut f, Event::Went { address });
        let (new, _, _) = view_read(&mut f.out).expect("read when reopened");
        assert_ne!(new, handle);
        event(
            &mut f,
            Event::Told {
                told: Told::Page {
                    handle: new,
                    page: jig_client::Readout::Jig(c::ReadResult::None(c::ReadNone::Refused)),
                },
            },
        );
        assert!(match f.pages.roles().unwrap().read() {
            Read::Unreadable => true,
            Read::Drawn(_) | Read::Reading => false,
        });
        event(&mut f, Event::Left);
        assert!(f.pages.roles().is_none());
        assert_eq!(view_read(&mut f.out), None);
    }
}
