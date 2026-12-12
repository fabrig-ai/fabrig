//! The rail's rules and domain facts (temper/docs/design/client/view-navigation.md, 1).
use super::{
    fixtures as f,
    welcome::{deliver, event, up},
};
use crate::{
    Address, Domain, Event, Place, Request,
    address::{Filter, Kind},
    pages::{
        needs::Count,
        rail::{self, Facts, New, Parts, Tabs},
    },
};
use jig_client::{Down, Readable, Readout, Up, Watchable, contract as c};
use skein_lib::{List, Queue, Token};
use temper_client_protocol_wire as wire;

const OTHER: u32 = 2;
// The fixture lists the open project and OTHER.
const PROJECTS: u32 = 2;
// One delivered need; the count's cut is independent of its value.
const NEEDS: u32 = 1;
const BASE: Facts = Facts {
    projects: 0,
    needs: 0,
    needs_cut: false,
    members: None,
    standing_roles: None,
    asking: false,
    beginning: false,
    across: false,
};
const ORDINARY: Parts = Parts {
    all_projects: false,
    needs_you: true,
    work: true,
    count: 0,
    cut: false,
    team: false,
    ask: false,
    how: true,
    new: New::Change,
};
const ORDINARY_TABS: Tabs = Tabs { needs: true, chats: true, count: 0, cut: false, ask: false, deployment: false };

#[test]
fn parts_follow_each_rails_rule_and_to_begin_cut() {
    for (name, facts, expected, expected_tabs) in [
        ("no facts", BASE, ORDINARY, ORDINARY_TABS),
        (
            "across projects",
            Facts { across: true, ..BASE },
            Parts { work: false, ..ORDINARY },
            Tabs { chats: false, ..ORDINARY_TABS },
        ),
        ("one project", Facts { projects: 1, ..BASE }, ORDINARY, ORDINARY_TABS),
        ("two projects", Facts { projects: PROJECTS, ..BASE }, Parts { all_projects: true, ..ORDINARY }, ORDINARY_TABS),
        (
            "needs count",
            Facts { needs: NEEDS, ..BASE },
            Parts { count: NEEDS, ..ORDINARY },
            Tabs { count: NEEDS, ..ORDINARY_TABS },
        ),
        (
            "zero cut",
            Facts { needs_cut: true, ..BASE },
            Parts { cut: true, ..ORDINARY },
            Tabs { cut: true, ..ORDINARY_TABS },
        ),
        (
            "count floor",
            Facts { needs: NEEDS, needs_cut: true, ..BASE },
            Parts { count: NEEDS, cut: true, ..ORDINARY },
            Tabs { count: NEEDS, cut: true, ..ORDINARY_TABS },
        ),
        ("no members or roles", Facts { members: Some(0), standing_roles: Some(0), ..BASE }, ORDINARY, ORDINARY_TABS),
        ("one member", Facts { members: Some(1), ..BASE }, ORDINARY, ORDINARY_TABS),
        ("second member", Facts { members: Some(2), ..BASE }, Parts { team: true, ..ORDINARY }, ORDINARY_TABS),
        ("standing role", Facts { standing_roles: Some(1), ..BASE }, Parts { team: true, ..ORDINARY }, ORDINARY_TABS),
        (
            "both team facts",
            Facts { members: Some(2), standing_roles: Some(1), ..BASE },
            Parts { team: true, ..ORDINARY },
            ORDINARY_TABS,
        ),
        (
            "asking",
            Facts { asking: true, ..BASE },
            Parts { ask: true, ..ORDINARY },
            Tabs { ask: true, ..ORDINARY_TABS },
        ),
        (
            "to begin",
            Facts { beginning: true, ..BASE },
            Parts { needs_you: false, work: false, how: true, new: New::Chat, ..ORDINARY },
            Tabs { needs: false, chats: false, deployment: true, ..ORDINARY_TABS },
        ),
        (
            "to begin with every fact",
            Facts {
                projects: PROJECTS,
                needs: NEEDS,
                needs_cut: true,
                members: Some(2),
                standing_roles: Some(1),
                asking: true,
                beginning: true,
                across: false,
            },
            Parts {
                all_projects: true,
                needs_you: false,
                work: false,
                count: NEEDS,
                cut: true,
                team: false,
                ask: true,
                how: true,
                new: New::Chat,
            },
            Tabs { needs: false, chats: false, count: NEEDS, cut: true, ask: true, deployment: true },
        ),
    ] {
        let parts = rail::parts(&facts);
        assert_eq!(parts, expected, "{name}");
        assert_eq!(rail::tabs(&parts), expected_tabs, "{name}: phone tabs");
    }
}

fn two_projects() -> c::Me {
    let mut me = f::chats::me();
    let mut owner = me.projects.get(0).expect("fixture project").clone();
    let mut other = owner.clone();
    other.project = OTHER;
    owner.templates.get_mut(0).expect("fixture template").number = crate::pages::chats::ASKING_TEMPLATE;
    me.projects = List::with_capacity(PROJECTS);
    me.projects.push(owner).expect("owner");
    me.projects.push(other).expect("other");
    me
}

fn inbox_watch(out: &Queue<Request>, project: Option<u32>, foreground: bool) -> Token {
    for request in out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down:
                        Down::Open {
                            watch, subject: Watchable::Jig(c::Subject::Inbox { project: scope, parts, .. }), ..
                        },
                },
        } = request
            && *scope == project
            && foreground != parts.is_empty()
        {
            return *watch;
        }
    }
    panic!("inbox watch for {project:?}, foreground: {foreground}");
}

fn inbox_document(rows: List<c::InboxEntry>, total: u32, cut: bool) -> c::Inbox {
    crate::tests::documents::inbox(rows, total, c::Count { value: 0, limited: false }, 0, cut)
}

fn standing_domain(inbox: c::Inbox) -> (Domain, Token) {
    let mut root = crate::unlinked(&f::limits(), f::SEED);
    let watch = f::start(&mut root, List::with_capacity(0));
    up(&mut root, Up::FamilyServed { family: wire::FORGE, served: true });
    let out = deliver(&mut root, watch, c::Delivery::Me(Box::new(two_projects())));
    let watch = inbox_watch(&out, None, false);
    deliver(&mut root, watch, c::Delivery::Inbox(Box::new(inbox)));
    (root, watch)
}

fn go(root: &mut Domain, address: Address) -> Queue<Request> {
    event(root, Event::Went { place: Place::Address(address) })
}

fn project_domain(second: Option<c::PartyKind>) -> Domain {
    let rows = List::from_boxed(Box::new([f::inbox_entry(f::acts::QUESTION, c::InboxGroup::Questions, f::PROJECT, 0)]));
    let (mut root, _) = standing_domain(inbox_document(rows, NEEDS, true));
    let out = go(&mut root, Address::Settings { project: f::PROJECT });
    if let Some(kind) = second {
        for request in &out {
            if let Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down: Down::Read { read, what: Readable::Jig(c::Read::Project { project }) },
                    },
            } = request
            {
                assert_eq!(*project, f::PROJECT);
                let mut document = super::team::project(
                    Box::new([
                        super::team::member(1, c::PartyKind::Person, b"Owner", c::HeldRole::Owner),
                        super::team::member(2, kind, b"Other", c::HeldRole::Member),
                    ]),
                    false,
                );
                document.number = f::PROJECT;
                up(
                    &mut root,
                    Up::ReadDone {
                        read: *read,
                        result: Readout::Jig(c::ReadResult::Value(c::ReadValue::Project(Box::new(document)))),
                    },
                );
            }
        }
    }
    root
}

#[test]
fn facts_gather_the_open_projects_domain_values() {
    let project_root = project_domain(None);
    let people = project_domain(Some(c::PartyKind::Person));
    let service = project_domain(Some(c::PartyKind::Service));
    let mut across_root = project_domain(None);
    event(&mut across_root, Event::Went { place: Place::Address(Address::AllHome) });
    let unread = crate::unlinked(&f::limits(), f::SEED);
    for (name, root, project, expected) in [
        (
            "project",
            &project_root,
            f::PROJECT,
            Facts { projects: PROJECTS, needs: NEEDS, needs_cut: true, asking: true, ..BASE },
        ),
        (
            "two people",
            &people,
            f::PROJECT,
            Facts { projects: PROJECTS, needs: NEEDS, needs_cut: true, members: Some(2), asking: true, ..BASE },
        ),
        (
            "person and service",
            &service,
            f::PROJECT,
            Facts { projects: PROJECTS, needs: NEEDS, needs_cut: true, members: Some(1), asking: true, ..BASE },
        ),
        ("other project", &project_root, OTHER, Facts { projects: PROJECTS, needs_cut: true, ..BASE }),
        (
            "across",
            &across_root,
            OTHER,
            Facts { projects: PROJECTS, needs: NEEDS, needs_cut: true, across: true, ..BASE },
        ),
        ("unread", &unread, f::PROJECT, Facts { across: true, ..BASE }),
    ] {
        assert_eq!(rail::facts(root, project, f::NOW), expected, "{name}");
    }
}

// Two of the open project's three rows fit in the standing watch, alongside one of OTHER's.
const HOME_TOTAL: u32 = 3;
const STANDING_TOTAL: u32 = 2;
const OTHER_TOTAL: u32 = 1;
const STANDING: Count = Count { count: STANDING_TOTAL, cut: true };
const HOME: Count = Count { count: HOME_TOTAL, cut: false };

fn open_rows(project: u32, total: u32) -> List<c::InboxEntry> {
    let mut rows = List::with_capacity(total);
    for number in 0..total {
        let at = u64::from(number);
        rows.push(f::inbox_entry(c::ObjectKey::Escalation(at), c::InboxGroup::Escalations, project, at)).unwrap();
    }
    rows
}

fn cut_standing() -> (Domain, Token) {
    let mut rows = open_rows(f::PROJECT, HOME_TOTAL);
    *rows.get_mut(STANDING_TOTAL).unwrap() =
        f::inbox_entry(c::ObjectKey::PersonTask(7), c::InboxGroup::PersonTasks, OTHER, u64::from(STANDING_TOTAL));
    standing_domain(inbox_document(rows, HOME_TOTAL + OTHER_TOTAL, true))
}

fn enter_home(root: &mut Domain) -> Token {
    inbox_watch(&go(root, Address::Home { project: f::PROJECT }), Some(f::PROJECT), true)
}

fn deliver_home(root: &mut Domain, watch: Token) {
    let inbox = inbox_document(open_rows(f::PROJECT, STANDING_TOTAL), HOME_TOTAL, true);
    deliver(root, watch, c::Delivery::Inbox(Box::new(inbox)));
}

fn rail_count(root: &Domain) -> Count {
    let facts = rail::facts(root, f::PROJECT, f::NOW);
    Count { count: facts.needs, cut: facts.needs_cut }
}

#[test]
fn projects_without_a_page_use_the_cut_standing_watch() {
    let (mut root, _) = cut_standing();
    let watch = enter_home(&mut root);
    deliver_home(&mut root, watch);
    assert_eq!(rail::count(&root, OTHER), Count { count: OTHER_TOTAL, cut: true });
    go(&mut root, Address::Settings { project: OTHER });
    assert_eq!(rail::count(&root, f::PROJECT), STANDING);
}

#[test]
fn home_refines_only_its_projects_count_for_the_rail() {
    let (mut root, _) = cut_standing();
    let watch = enter_home(&mut root);
    deliver_home(&mut root, watch);
    assert_eq!(rail::count(&root, f::PROJECT), HOME);
    assert_eq!(rail_count(&root), HOME);
}

fn refuse_inbox(root: &mut Domain, watch: Token) {
    up(
        root,
        Up::Watched {
            watch,
            event: c::WatchEvent::TooLarge {
                refused: jig_client::TooLarge { field: "Inbox.needs", bound: u64::from(STANDING_TOTAL) },
                digest: None,
            },
        },
    );
}

#[test]
fn a_refused_inbox_watch_suppresses_the_project_count() {
    for refuse_standing in [false, true] {
        let (mut root, standing) = cut_standing();
        let home = enter_home(&mut root);
        deliver_home(&mut root, home);
        refuse_inbox(&mut root, if refuse_standing { standing } else { home });
        assert_eq!(rail::count(&root, f::PROJECT), Count::default(), "standing refused: {refuse_standing}");
    }
}

fn answered_inbox(filter: Filter, cut: bool) -> Domain {
    let (mut root, _) = cut_standing();
    let watch = inbox_watch(&go(&mut root, Address::Inbox { filter }), None, true);
    let out = deliver(&mut root, watch, c::Delivery::Inbox(Box::new(inbox_document(List::with_capacity(0), 0, false))));
    for request in &out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: Down::Read { read, what: Readable::Jig(c::Read::Inbox { group, .. }) },
                },
        } = request
        {
            let needs = *group == c::InboxReadGroup::Needs;
            let cards = up(
                &mut root,
                Up::ReadDone {
                    read: *read,
                    result: Readout::Jig(c::ReadResult::Value(c::ReadValue::Inbox(Box::new(c::InboxPage {
                        rows: if needs { open_rows(f::PROJECT, HOME_TOTAL) } else { List::with_capacity(0) },
                        cut: needs && cut,
                        after: None,
                        before: None,
                        selection: None,
                    })))),
                },
            );
            finish_card_reads(&mut root, &cards);
        }
    }
    root
}

fn finish_card_reads(root: &mut Domain, out: &Queue<Request>) {
    for request in out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: Down::Read { read, what: Readable::Jig(c::Read::Escalation { .. }) },
                },
        } = request
        {
            up(root, Up::ReadDone { read: *read, result: Readout::Jig(c::ReadResult::None(c::ReadNone::Busy)) });
        }
    }
}

#[test]
fn a_known_project_inbox_refines_number_and_cut() {
    let filter = Filter { project: Some(f::PROJECT), ..Filter::ALL };
    for cut in [false, true] {
        let root = answered_inbox(filter, cut);
        assert_eq!(rail::count(&root, f::PROJECT), Count { cut, ..HOME });
    }
}

#[test]
fn a_kind_or_goal_filter_cannot_refine_the_count() {
    let project = Filter { project: Some(f::PROJECT), ..Filter::ALL };
    for filter in [Filter { kind: Some(Kind::Held), ..project }, Filter { goal: Some(7), ..project }] {
        let root = answered_inbox(filter, false);
        assert_eq!(rail::count(&root, f::PROJECT), STANDING, "{filter:?}");
    }
}

#[test]
fn across_means_all_home_or_inbox_without_a_project_filter() {
    let mut root = project_domain(None);
    for (address, expected) in [
        (Address::AllHome, true),
        (Address::Inbox { filter: Filter::ALL }, true),
        (Address::Inbox { filter: Filter { project: Some(f::PROJECT), ..Filter::ALL } }, false),
        (Address::Home { project: f::PROJECT }, false),
    ] {
        event(&mut root, Event::Went { place: Place::Address(address.clone()) });
        assert_eq!(rail::across(&root), expected, "{address:?}");
    }
}

#[test]
fn a_live_standing_role_alone_puts_team_in_the_rail() {
    let mut root = project_domain(Some(c::PartyKind::Service));
    let out = event(&mut root, Event::Went { place: Place::Address(Address::Settings { project: OTHER }) });
    let mut role_watch = None;
    for request in &out {
        match request {
            Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down: Down::Open { watch, subject: Watchable::Jig(c::Subject::Tasks { query, window }), .. },
                    },
            } if query.label == Some(3) && *window == crate::pages::team::ROLES => {
                assert_eq!(query.project, Some(OTHER));
                assert_eq!(query.order, c::QueryOrder::Number);
                assert_eq!(*window, 16);
                role_watch = Some(*watch);
            }
            Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down: Down::Read { read, what: Readable::Jig(c::Read::Project { .. }) },
                    },
            } => {
                let mut project = super::team::project(
                    Box::new([super::team::member(1, c::PartyKind::Person, b"Owner", c::HeldRole::Owner)]),
                    false,
                );
                project.number = OTHER;
                up(
                    &mut root,
                    Up::ReadDone {
                        read: *read,
                        result: Readout::Jig(c::ReadResult::Value(c::ReadValue::Project(Box::new(project)))),
                    },
                );
            }
            Request::Screen { .. }
            | Request::Push(_)
            | Request::KeepLook { .. }
            | Request::Pick { .. }
            | Request::Save { .. }
            | Request::KeepSignIn { .. }
            | Request::Tab { .. }
            | Request::Copy { .. }
            | Request::Client { .. }
            | Request::Unlinked { .. }
            | Request::Show { .. }
            | Request::Leave { .. }
            | Request::SignOut
            | Request::Dropped { .. }
            | Request::Fact { .. } => {}
        }
    }
    let watch = role_watch.expect("standing roles watch on every project page");
    let mut role = super::chats::chat_line();
    role.label = 3;
    role.project = OTHER;
    role.ended_at = None;
    deliver(
        &mut root,
        watch,
        c::Delivery::Tasks(Box::new(c::Tasks {
            live_tail: None,
            ended_mark: 0,
            rows: List::from_boxed(Box::new([role])),
            more: false,
        })),
    );
    let facts = rail::facts(&root, OTHER, f::env(&f::limits()).wall);
    assert_eq!(facts.members, Some(1));
    assert_eq!(facts.standing_roles, Some(1));
    assert!(rail::parts(&facts).team, "one person and a live role show Team");
    deliver(
        &mut root,
        watch,
        c::Delivery::Tasks(Box::new(c::Tasks {
            live_tail: None,
            ended_mark: 0,
            rows: List::with_capacity(0),
            more: false,
        })),
    );
    assert!(!rail::parts(&rail::facts(&root, OTHER, f::env(&f::limits()).wall)).team);
    up(&mut root, Up::WatchEnded { watch, end: c::WatchEnd::Closed });
    assert_eq!(rail::facts(&root, OTHER, f::env(&f::limits()).wall).standing_roles, None);
}
