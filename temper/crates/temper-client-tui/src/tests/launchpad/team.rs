use super::*;

pub(in crate::tests) struct Fixture<'a> {
    pub roles: Option<&'a [&'a [u8]]>,
    pub areas: bool,
    pub you: bool,
}
fn text(bytes: &[u8]) -> c::DocumentText {
    c::DocumentText::complete(c::Text::new(bytes.into(), f::limits().client.domain.text).unwrap())
}
pub(in crate::tests) fn roles(names: &[&[u8]]) -> c::Tasks {
    let mut rows = List::uncapped();
    for (index, name) in names.iter().enumerate() {
        let mut row = line(40_u64.checked_add(u64::try_from(index).unwrap()).unwrap(), name, 0, false);
        row.label = 3;
        rows.push(row).unwrap();
    }
    c::Tasks { live_tail: None, ended_mark: 0, rows, more: false }
}
pub(in crate::tests) fn project() -> c::Project {
    c::Project {
        acts: List::uncapped(),
        number: PROJECT,
        name: text(b"Hello"),
        resources: List::uncapped(),
        policy: c::ProjectPolicy {
            templates: List::uncapped(),
            ceiling: c::AuthorityDocument::complete(c::Authority {
                models: None,
                tools: 0,
                grants: List::uncapped(),
                delegation: c::Delegation { kinds: List::uncapped(), tasks: 0, depth: 0 },
                spend: 0,
                deadline: None,
                notes: 0,
                note_resources: List::uncapped(),
            }),
            period_spend: 0,
            escalation_role: None,
            projections: List::uncapped(),
            roles: List::uncapped(),
            requirements: List::uncapped(),
            permissions: None,
            permissions_cut: false,
            cut: false,
        },
        members: List::from_boxed(Box::new([c::ProjectMember {
            party: PARTY,
            kind: c::PartyKind::Person,
            role: c::HeldRole::Owner,
            login: text(b"reader"),
            name: text(b"Reader"),
        }])),
        current_period: None,
        pools: List::uncapped(),
        configured_period: 0,
        configured_pools: List::uncapped(),
        configured_pools_cut: false,
        spend: List::uncapped(),
        recurring: List::uncapped(),
        cut: false,
    }
}
pub(in crate::tests) fn now(scope: c::NoteScope) -> c::NotePage {
    c::NotePage {
        rows: List::from_boxed(Box::new([c::Note {
            number: 1,
            revision: c::Revision { value: 1 },
            scope,
            description: text(b"now"),
            body: text(b"NOW LINE\nNot this line"),
            writer: c::NoteAuthor::Task { task: 40, attempt: 1 },
            tasks: List::uncapped(),
            changed: None,
            acts: List::uncapped(),
            cut: false,
        }])),
        before: None,
        after: None,
        cut: false,
    }
}
pub(in crate::tests) fn findings(fixture: &Fixture<'_>) -> w::Findings {
    let task = |number| w::Holder::Task(w::HolderTask { number });
    let mut areas = List::with_capacity(2);
    for (name, holder, enabled) in [
        (b"tests".as_slice(), task(40), fixture.areas),
        (b"core", w::Holder::Party(w::HolderParty { number: PARTY }), fixture.you),
    ] {
        if enabled {
            areas
                .push(w::AreaRow {
                    name: name.into(),
                    words: name.into(),
                    owner: Some(w::AreaOwner::Task(w::AreaTask { number: 40 })),
                    holder: Some(holder),
                })
                .unwrap();
        }
    }
    w::Findings {
        reds_owed: 0,
        project: PROJECT,
        rows: List::with_capacity(0),
        areas,
        triager: fixture.areas.then_some(w::AreaOwner::Task(w::AreaTask { number: 41 })),
        holder: task(41),
        cut: false,
        areas_from: None,
        roles_from: None,
    }
}
pub(in crate::tests) fn root(fixture: Fixture<'_>) -> Domain {
    watched_home(fixture, &[]).0
}

fn watched_home(fixture: Fixture<'_>, chats: &[c::TaskLine]) -> (Domain, skein_lib::Token) {
    let (root, watches) = read_home(
        Some(&status(false, &BRIEF_POINTS)),
        chats,
        &[],
        &entries(),
        None,
        Address::Home { project: PROJECT },
        me(false),
        Some(fixture),
        None,
    );
    (root, watches.roles.expect("the project's roles watch"))
}

fn deliver_roles(root: &mut Domain, watch: skein_lib::Token, names: &[&[u8]]) {
    let up = Up::Watched { watch, event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(roles(names)))) };
    f::client(root, jig_client::Event::Up { up });
}

fn tab_line(view: &crate::View) -> Box<[u8]> {
    let tree = view.tree();
    for node in tree.nodes() {
        if node.region == Some(look::TABS) {
            let line = &tree.nodes()[f::index(tree, node.id).checked_add(1).unwrap()];
            return f::text(tree, line);
        }
    }
    panic!("the tab row is drawn");
}

#[test]
#[expect(clippy::manual_map, reason = "the expected tab becomes the event without a closure")]
fn numbered_tabs_follow_the_roles_watch() {
    use crate::{Arrow, Event};
    let (mut root, watch) =
        watched_home(Fixture { roles: None, areas: false, you: false }, &[line(CHAT, b"Newest", 4, false)]);
    let mut tui = on(Tab::Chats);
    pick(&mut tui, Some(Row::Chat { task: CHAT }), true);

    for (names, label, expected, ignores_fifth) in [
        (
            &[][..],
            b"Chats 1   Needs you 2   Status   Config".as_slice(),
            [Some(Tab::Chats), Some(Tab::Needs), Some(Tab::Status), Some(Tab::Config), None],
            true,
        ),
        (
            &[b"Prover".as_slice()][..],
            b"Chats 1   Needs you 2   Team 1   Status   Config".as_slice(),
            [Some(Tab::Chats), Some(Tab::Needs), Some(Tab::Team), Some(Tab::Status), Some(Tab::Config)],
            false,
        ),
    ] {
        deliver_roles(&mut root, watch, names);
        let view = build(&root, &tui);
        let line = tab_line(&view);
        assert_eq!(line.get(..label.len()), Some(label));
        for (index, tab) in expected.into_iter().enumerate() {
            let number = u32::try_from(index + 1).unwrap();
            let event = match tab {
                Some(tab) => Some(Event::Tab { tab }),
                None => None,
            };
            assert_eq!(crate::arrow(&view, Arrow::SelectTab(number)), event);
        }
        assert_eq!(build(&root, &on(Tab::Chats)).ignores_fifth_tab_key(), ignores_fifth);
    }
}

#[test]
fn an_unread_roles_watch_keeps_team_hidden() {
    let root = root(Fixture { roles: None, areas: false, you: true });
    let view = build(&root, &on(Tab::Chats));
    let line = tab_line(&view);
    let expected = b"Chats   Needs you 2   Status   Config".as_slice();
    assert_eq!(line.get(..expected.len()), Some(expected));
}

#[test]
fn losing_the_last_role_opens_status() {
    let (mut root, watch) = watched_home(Fixture { roles: Some(&[b"Prover"]), areas: false, you: false }, &[]);
    let tui = on(Tab::Team);
    let mut view = build(&root, &tui);
    deliver_roles(&mut root, watch, &[]);
    crate::build(&mut view, &tui, &root, NOW, &mut Queue::uncapped());
    assert_eq!(view.tab(), Some(Tab::Status));
}
#[test]
fn the_team_rows_follow_the_reads_and_keep_you_last() {
    let two: &[&[u8]] = &[b"Prover", b"Triager"];
    let five: &[&[u8]] = &[b"Prover", b"Triager", b"Writer", b"Fourth", b"Fifth"];
    for (label, roles, areas, you, expected) in [
        ("only you", Some(&[][..]), false, true, &["You   core   Two questions wait on you."][..]),
        (
            "held",
            Some(two),
            true,
            true,
            &[
                "Prover    tests    NOW LINE",
                "Triager   triage   NOW LINE",
                "You       core     Two questions wait on you.",
            ][..],
        ),
        ("no areas", Some(two), false, false, &["Prover    NOW LINE", "Triager   NOW LINE"][..]),
        (
            "five and you",
            Some(five),
            false,
            true,
            &[
                "Prover           NOW LINE",
                "Triager          NOW LINE",
                "Writer           NOW LINE",
                "Fourth           NOW LINE",
                "Fifth            NOW LINE",
                "You       core   Two questions wait on you.",
            ][..],
        ),
    ] {
        let root = root(Fixture { roles, areas, you });
        let view = build(&root, &on(Tab::Team));
        let mut rows = List::uncapped();
        for node in view.tree().nodes() {
            if node.role == Role::Item {
                rows.push(f::text(view.tree(), node)).unwrap();
            }
        }
        assert_eq!(usize::try_from(rows.len()).unwrap(), expected.len(), "{label}: {rows:?}");
        for (row, expected) in rows.iter().zip(expected) {
            assert_eq!(row.as_ref(), expected.as_bytes(), "{label}");
        }
        assert_eq!(view.tab(), Some(Tab::Team), "{label}");
        let count = u32::try_from(expected.len()).unwrap();
        let part = launchpad::read(&root, &on(Tab::Team), &f::words(), NOW, &mut launchpad::FirstShown::new());
        assert_eq!(part.team_count, count, "{label}");
        assert_eq!(view.rows().len(), count - u32::from(you), "only roles are selectable: {label}");
    }
}
#[test]
fn a_team_row_is_cut_at_a_word() {
    let root = root(Fixture { roles: Some(&[b"Prover", b"Triager"]), areas: true, you: true });
    let mut tui = on(Tab::Team);
    tui.step(Told::Size { columns: 40 });
    let mut part = launchpad::read(&root, &tui, &f::words(), NOW, &mut launchpad::FirstShown::new());
    let launchpad::Entry::Team(row) = part.entries.get_mut(0).unwrap() else { panic!("a role") };
    row.line = b"A long sentence that runs beyond the room".as_slice().into();
    let view = draw(part, 40, 2);
    let mut row = None;
    for node in view.tree().nodes() {
        if node.role == Role::Item && f::text(view.tree(), node).starts_with(b"Prover") {
            row = Some(node);
        }
    }
    assert_eq!(f::text(view.tree(), row.unwrap()).as_ref(), "Prover    tests    A long sentence…".as_bytes());
}

pub(in crate::tests) fn entries() -> List<c::InboxEntry> {
    let mut entries = super::entries();
    for entry in entries.iter_mut() {
        entry.object = c::InboxObject::Question { message: 1 };
        let c::TaskLink::Stored { number, .. } = entry.task else { panic!("stored task") };
        entry.cursor = c::InboxCursor::Inbox { task: number, object: entry.object, at: entry.at };
    }
    entries
}
