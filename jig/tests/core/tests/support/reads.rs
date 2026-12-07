//! Fixtures for durable document and owner-page reads.
use jig_core_world::fixtures::party_ask;
use jig_core_world::reads::Parties;
use jig_core_world::reads::ask;
use jig_core_world::reads::latest;
use jig_core_world::world::Setup;
use jig_core_world::world::World;
use jig_domain_core::{self as core, documents, reads};
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use skein_lib::Duration;
pub const REQUEST_BASE: u64 = 30_000;

#[must_use]
pub fn world(seed: u64) -> World {
    read_world(seed, None, 2, None, false, 1, false)
}

#[must_use]
pub fn world_with_asking_run(seed: u64, load_slots: u32) -> World {
    read_world(seed, None, 2, None, false, load_slots, true)
}

/// A read fixture with a chosen bounded live page size.
#[must_use]
pub fn world_with_rows(seed: u64, rows: u32) -> World {
    read_world(seed, None, rows, None, false, 1, false)
}

/// A conversation whose retention releases its durable owner after both marks.
#[must_use]
pub fn forgettable_world(seed: u64) -> World {
    let world = read_world(seed, None, 2, Some(forgettable_conversation()), false, 1, false);
    assert!(world.assigned.is_some(), "initial conversation assigned: {:?}", world.people_answers);
    world
}

use jig_test_profile::fixtures::forgettable_conversation;

// Eight KiB admits a task owner and fixed evidence; a payload one byte larger cannot fit.
pub const TURN_READ_BYTES: u32 = 8192;
// The transcript admits the payload independently of the complete single-row read bound.
pub const LARGE_TURN_BYTES: u32 = TURN_READ_BYTES + 1;
/// The ordinary read world, admitting one transcript larger than its single-read budget.
#[must_use]
pub fn world_with_large_turn(seed: u64) -> World {
    read_world(seed, None, 2, None, true, 1, false)
}

fn read_world(
    seed: u64,
    reply_bound: Option<u32>,
    rows: u32,
    initial: Option<jig_domain_people::PartyIntent>,
    large_turn: bool,
    load_slots: u32,
    asking: bool,
) -> World {
    let (mut configuration, mut limits) = jig_core_world::world::fixture(seed, false);
    if asking {
        let ask = core::ToolFamilies::JIG.ask.0;
        configuration.core.defaults.rules.ceiling.tools.0 |= ask;
        for seed in &mut configuration.core.seed_projects {
            seed.policy.policy.ceiling.tools.0 |= ask;
            for role in &mut seed.policy.policy.roles {
                role.authority.tools.0 |= ask;
            }
        }
    }
    if let Some(bound) = reply_bound {
        limits.engine.tasks.inbox_messages = bound;
        limits.engine.tasks.run_inbox = bound;
        limits.engine.people.inbox_entries = bound;
    }
    if large_turn {
        limits.engine.load_bytes = u64::from(TURN_READ_BYTES);
        limits.engine.run_bytes = LARGE_TURN_BYTES;
    }
    limits.engine.documents.rows = rows;
    if reply_bound.is_none() {
        limits.engine.people.inbox_entries = 1;
    }
    limits.engine.load_slots = load_slots;
    limits.engine.tasks.resource_reports = 4;
    limits.engine.people.requests = 8;
    limits.engine.views.watchers = 1;
    limits.engine.views.watchers_per_party = 1;
    limits.engine.views.subjects_per_change = 1;
    let room = limits.engine.routes;
    let connectors = jig_test_connector::OUTPUTS_BOUND * 2;
    limits.journal.commits = 2;
    limits.watermark = root::default_watermark(&limits.journal);
    limits.journal.writes = room + connectors;
    let mut world = match initial {
        Some(initial) => World::new(Setup {
            seed,
            configuration: Some(configuration),
            limits,
            require_assignment: false,
            initial: Some(initial),
            ..Setup::default()
        }),
        None => World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() }),
    };
    world.reads = Some(Parties::new(world.store.applied));
    world
}

pub fn request(world: &mut World, number: u8, ask: jig_domain_people::PartyIntent) {
    let event = party_ask(REQUEST_BASE, world.sign_in.expect("signed in"), number, ask);
    world.send(event);
}

#[must_use]
pub fn conversation(world: &mut World, task: u64, first: u64) -> Vec<tasks::ActivityLine> {
    let mut before = None;
    let mut lines = Vec::new();
    for page in 0..32 {
        ask(world, first + page, reads::Read::Activity { task, before: before.take() });
        let reads::Answer::Page(value) = latest(world) else { panic!("activity page") };
        assert!(value.rows.len() <= 2);
        for row in &value.rows {
            let reads::PageRow::Activity { line, turn: supplied } = row else { panic!("original activity") };
            if let tasks::Line::Turn { attempt, turn, .. } = line.line {
                let Some(reads::PageTurn::Carried(record)) = supplied else { panic!("page carries the turn") };
                assert_eq!((record.task, record.attempt, record.turn), (task, attempt, turn));
            }
            lines.push(line.clone());
        }
        before.clone_from(&value.next);
        if before.is_none() {
            return lines;
        }
    }
    panic!("bounded conversation ended");
}

/// A temporal cache prefix must remain a prefix even when a later turn has an earlier wall time.
pub fn a_backward_wall_correction_keeps_reply_paging_whole_after_restart() {
    let mut world = read_world(766, Some(2), 2, None, false, 1, false);
    let task = world.assigned.as_ref().expect("chat").task;
    world.advance(Duration::from_secs(2));
    world.turn(1, 1, None, b"before correction one");
    world.turn(2, 2, None, b"before correction two");
    world.correct_wall_backwards(Duration::from_secs(1));
    for turn in 3..=5 {
        world.turn(turn, u64::from(turn), None, b"after correction");
    }
    let activity = conversation(&mut world, task, 210);
    let mut expected = activity
        .iter()
        .filter_map(|line| match line.line {
            tasks::Line::Turn { reply, .. } => Some((line.at, reply, line.position)),
            tasks::Line::Words { .. }
            | tasks::Line::Heard(_)
            | tasks::Line::Notified { .. }
            | tasks::Line::RunBegan { .. }
            | tasks::Line::RunEnded { .. }
            | tasks::Line::Decided { .. }
            | tasks::Line::NowWritten { .. }
            | tasks::Line::Stood { .. }
            | tasks::Line::TalkOpened { .. }
            | tasks::Line::TalkEnded { .. }
            | tasks::Line::SessionEnded { .. }
            | tasks::Line::Kept { .. }
            | tasks::Line::Milestone { .. } => None,
        })
        .collect::<Vec<_>>();
    expected.sort_unstable_by(|a, b| b.cmp(a));
    assert_eq!(expected.iter().map(|row| row.1).collect::<Vec<_>>(), [2, 1, 5, 4, 3]);
    world.restart(766, false);
    let mut found = Vec::new();
    let mut from = None;
    for page in 0..8 {
        ask(
            &mut world,
            250 + page,
            reads::Read::Inbox {
                group: reads::Group::Updates,
                filter: reads::Filter { project: Some(1), goal: None },
                from: from.take(),
            },
        );
        let reads::Answer::Page(value) = latest(&world) else { panic!("reply inbox page") };
        assert!(value.rows.len() <= 2);
        for row in &value.rows {
            let reads::PageRow::Inbox(entry) = row else { panic!("reply row") };
            let documents::InboxObject::Reply { message } = entry.object else { panic!("reply ordinal") };
            let conversation = entry.reply.as_ref().expect("whole committed conversation");
            assert_eq!(
                conversation.conversation.expect("read position").unread,
                documents::Count::AtLeast(2),
                "unread count respects the retained bound"
            );
            assert_eq!(conversation.conversation.expect("read position").seen, 0);
            found.push((entry.at.expect("reply wall time"), message, entry.activity.expect("immutable load position")));
        }
        from.clone_from(&value.next);
        if from.is_none() {
            break;
        }
    }
    assert_eq!(found, expected, "cold live and stored pages return every reply exactly once in wall order");
    world.close();
}

/// Description filters walk up to the examined-key bound (jig/docs/design/protocol/store/loads.md, 3).
pub fn scoped_description_search_pages_durable_notes_after_restart() {
    use jig_domain_notes as notes;
    use skein_lib::{List, Wall};
    // The test store's joins limit also bounds the keys examined, apart from the two rows kept.
    const EXAMINED_KEYS: u64 = 128;
    const FIRST_MATCH: u64 = EXAMINED_KEYS + 1;
    const LAST_MATCH: u64 = EXAMINED_KEYS + 3;
    let mut world = world(767);
    let scope = notes::Scope::Goal { project: 1, goal: 99 };
    let misses = (1..=EXAMINED_KEYS).map(|name| (name, scope.clone(), b"no match".as_slice()));
    let mut rows = Vec::new();
    for (name, scope, description) in misses.chain([
        (FIRST_MATCH, scope.clone(), b"slow to warm up".as_slice()),
        (FIRST_MATCH + 1, notes::Scope::Goal { project: 1, goal: 98 }, b"warm another goal".as_slice()),
        (LAST_MATCH, scope.clone(), b"warm cache".as_slice()),
    ]) {
        let line = root::Record::Core(core::Record::Notes(notes::Record::Line(notes::Line {
            scope: scope.clone(),
            name,
            description: description.into(),
            revision: 2,
        })));
        let row = root::Record::Core(core::Record::Notes(notes::Record::Entry(notes::Entry {
            name,
            scope,
            description: description.into(),
            body: b"kept complete body".as_slice().into(),
            references: List::with_capacity(0),
            author: notes::Author::Party { party: 1 },
            revision: 2,
            changed: Wall::from_nanos(name),
        })));
        rows.extend([row, line]);
    }
    world.seed(rows.into_boxed_slice());
    for restart in [false, true] {
        if restart {
            world.restart(767, false);
        }
        let mut from = None;
        let mut found = Vec::new();
        let mut empty = 0;
        for number in 0..8 {
            ask(
                &mut world,
                300 + number + u64::from(restart) * 10,
                reads::Read::ScopedNotes {
                    scope: scope.clone(),
                    description: Some(b"warm".as_slice().into()),
                    from: from.take(),
                },
            );
            let reads::Answer::Page(page) = latest(&world) else { panic!("scoped note page") };
            assert!(page.rows.len() <= 2);
            if number == 0 {
                assert!(page.rows.is_empty(), "the examined-key bound can cut before any match");
                assert!(
                    matches!(
                        &page.next,
                        Some(reads::Cursor::Store {
                            after: Some(reads::Position::Owner(core::Key::Notes(notes::Key::Line {
                                scope: owner,
                                name: EXAMINED_KEYS,
                            }))),
                            ..
                        }) if *owner == scope
                    ),
                    "the empty page continues from the last examined key"
                );
            }
            empty += usize::from(page.rows.is_empty());
            for row in &page.rows {
                let reads::PageRow::Note(note) = row else { panic!("note row") };
                assert_eq!(note.body.bytes.as_ref(), b"kept complete body");
                assert_eq!(note.revision, 2);
                found.push(note.number);
            }
            from.clone_from(&page.next);
            if from.is_none() {
                break;
            }
        }
        assert_eq!(found, [FIRST_MATCH, LAST_MATCH], "scoped matches survive paging and cold restart");
        assert_eq!(empty, 1, "the first examined page has no selected rows but continues");
    }
    world.close();
}

/// The independent party pages mixed live and retained updates under each exact kind.
pub fn result_and_reply_filters_page_their_own_retained_updates() {
    let mut world = world(768);
    let mut tasks = Vec::new();
    for number in 0..3 {
        if number != 0 {
            let next_chat = jig_core_world::fixtures::chat(&world, 1, b"next chat".as_slice().into());
            request(&mut world, 40 + number, next_chat);
        }
        let task = world.assigned.as_ref().expect("chat").task;
        tasks.push(task);
        world.turn(1, 1, None, b"retained reply");
        crate::parking::finish_and_close(&mut world, 1, b"result", 59 + number);
    }
    world.restart(768, false);
    for group in [reads::Group::Results, reads::Group::Replies] {
        let mut from = None;
        let mut found = Vec::new();
        for number in 0..16 {
            ask(
                &mut world,
                400 + number + if group == reads::Group::Replies { 20 } else { 0 },
                reads::Read::Inbox { group, filter: reads::Filter { project: Some(1), goal: None }, from: from.take() },
            );
            let reads::Answer::Page(page) = latest(&world) else { panic!("filtered inbox page") };
            assert!(page.rows.len() <= 2);
            for row in &page.rows {
                let reads::PageRow::Inbox(entry) = row else { panic!("inbox row") };
                match entry.object {
                    documents::InboxObject::Result { .. } => assert_eq!(group, reads::Group::Results),
                    documents::InboxObject::Reply { .. } => assert_eq!(group, reads::Group::Replies),
                    documents::InboxObject::Proposal { .. }
                    | documents::InboxObject::Escalation { .. }
                    | documents::InboxObject::Words { .. }
                    | documents::InboxObject::Question { .. }
                    | documents::InboxObject::PersonTask => panic!("updates only"),
                }
                let number = match &entry.task {
                    documents::TaskLink::Live(chip) | documents::TaskLink::Retained { chip, .. } => chip.number,
                    documents::TaskLink::Stored { number, .. } => *number,
                };
                found.push(number);
            }
            from.clone_from(&page.next);
            if from.is_none() {
                break;
            }
        }
        let mut expected = tasks.clone();
        expected.reverse();
        assert_eq!(found, expected, "each kind contains every retained update exactly once");
    }
    world.close();
}
