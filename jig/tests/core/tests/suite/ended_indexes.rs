//! The ended indexes commit with the task they name (protocol/store/loads.md, 4).

use crate::read_support::world;
use jig_domain_core as core;
use jig_domain_tasks as tasks;
use jig_test_domain as root;

const REQUESTER: u64 = 1;

fn ended_rows(world: &jig_core_world::world::World) -> Vec<tasks::Key> {
    world
        .store
        .rows
        .keys()
        .filter_map(|key| match key {
            root::Key::Core(core::Key::Tasks(key @ tasks::Key::EndedByParty { .. })) => Some(*key),
            root::Key::Core(_) | root::Key::Connector { .. } => None,
        })
        .collect()
}

#[test]
fn an_ended_chat_is_indexed_by_its_requesting_party_and_label() {
    let templates = jig_test_profile::fixtures::templates();
    let label = templates.iter().find(|template| template.number == 1).expect("fixture template").label;
    let mut world = world(820);
    let task = world.assigned.as_ref().expect("chat").task;
    crate::parking::finish_and_close(&mut world, 0, b"done", 59);
    let root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(row))) =
        &world.store.rows[&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(task)))]
    else {
        panic!("ended chat")
    };
    let ended_at = tasks::Newest::of(row.ended_at.expect("ended").as_nanos());
    assert_eq!(ended_rows(&world), [tasks::Key::EndedByParty { party: REQUESTER, label, ended_at, task }]);
}

#[test]
fn an_ended_delegate_of_a_task_saves_no_party_row() {
    let mut world = world(821);
    world.delegate();
    world.observed(13);
    let delegate = world.procedure.expect("ended delegate");
    assert!(world.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(delegate)))));
    assert_eq!(ended_rows(&world), []);
    crate::parking::finish_and_close(&mut world, 0, b"done", 59);
    let root_task = world.assigned.as_ref().expect("root task").task;
    assert_eq!(ended_rows(&world).len(), 1);
    assert!(
        ended_rows(&world).iter().any(|key| matches!(key, tasks::Key::EndedByParty { task, .. } if *task == root_task))
    );
}

#[test]
fn an_ended_goal_is_indexed_by_its_project_and_label() {
    let templates = jig_test_profile::fixtures::templates();
    let label = templates.iter().find(|template| template.number == 2).expect("fixture template").label;
    let mut world = world(824);
    crate::parking::finish_and_close(&mut world, 0, b"done", 59);
    crate::read_support::request(&mut world, 100, jig_core_world::stories::offers::goal(100));
    let task = world.assigned.as_ref().expect("goal").task;
    world.end(
        tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: b"done".as_slice().into() },
            cancel_delegates: false,
        },
        0,
    );
    let root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(row))) =
        &world.store.rows[&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(task)))]
    else {
        panic!("ended goal")
    };
    let ended_at = tasks::Newest::of(row.ended_at.expect("ended").as_nanos());
    let keys: Vec<_> = world
        .store
        .rows
        .keys()
        .filter_map(|key| match key {
            root::Key::Core(core::Key::Tasks(key @ tasks::Key::EndedByProject { .. })) => Some(*key),
            root::Key::Core(_) | root::Key::Connector { .. } => None,
        })
        .collect();
    assert_eq!(keys, [tasks::Key::EndedByProject { project: 1, label, ended_at, task }]);
    assert!(ended_rows(&world).contains(&tasks::Key::EndedByParty { party: REQUESTER, label, ended_at, task }));
}

const TRACKED_PROJECT: u32 = 7;

fn tracking_world(seed: u64, rows: u32) -> jig_core_world::world::World {
    use jig_core_world::world::{Setup, World};
    use jig_domain_contract::{ops::Op, requests::ApplicationScope};
    use jig_domain_people as people;
    use skein_lib::{Time, Wall};

    let (mut configuration, mut limits) = jig_core_world::fixtures::two_projects(seed);
    configuration.core.seed_projects[1].number = TRACKED_PROJECT;
    configuration.core.owners[1].project = TRACKED_PROJECT;
    limits.engine.documents.rows = rows;
    let initial =
        people::PartyIntent::one(ApplicationScope::Own, Op::Seen { seen: people::Seen::Results { through: 0 } });
    let mut world = World::new(Setup {
        seed,
        configuration: Some(configuration),
        limits,
        initial: Some(initial),
        clock: Some((Time::ZERO, Wall::EPOCH)),
        require_assignment: false,
        ..Setup::default()
    });
    world.reads = Some(jig_core_world::reads::Parties::new(world.store.applied));
    world
}

fn end_project_member(
    world: &mut jig_core_world::world::World,
    request: u8,
    label: u32,
    tracked: bool,
    listed: bool,
) -> u64 {
    use jig_domain_contract::{
        ops::{Batch, Op},
        requests::ApplicationScope,
    };
    use jig_domain_people as people;

    let mut member = jig_test_profile::fixtures::people_member(b"indexed task", 100);
    member.tracked = tracked.then_some(1);
    member.label = label;
    member.flags.listed = listed;
    crate::read_support::request(
        world,
        request,
        people::PartyIntent::one(
            ApplicationScope::Project(TRACKED_PROJECT),
            Op::Create { batch: Batch::People(Box::new([member])) },
        ),
    );
    let task = world.task();
    jig_core_world::fixtures::finish_chat(world, 0, b"ended");
    task
}

#[test]
fn ended_tracking_ignores_labels_and_listing() {
    use jig_client_test_records::{CHAT, GOAL};
    use skein_lib::Wall;

    const FIRST: u64 = 41;
    const GOAL_END: Wall = Wall::from_nanos(10);
    const UNTRACKED_END: Wall = Wall::from_nanos(20);
    const MILESTONE_END: Wall = Wall::from_nanos(30);
    let mut world = tracking_world(826, 4);
    world.seed_task_high_water(FIRST - 1);
    world.set_clock(world.clocks().0, GOAL_END);
    let first = end_project_member(&mut world, 61, GOAL, true, true);
    world.set_clock(world.clocks().0, UNTRACKED_END);
    let untracked = end_project_member(&mut world, 62, GOAL, false, true);
    world.set_clock(world.clocks().0, MILESTONE_END);
    let latest = end_project_member(&mut world, 63, CHAT, true, false);
    assert_eq!([first, untracked, latest], [FIRST, FIRST + 1, FIRST + 2]);
    let indexed: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|row| {
            if let root::Record::Core(core::Record::Tasks(tasks::Stored::EndedTrackedByProject(row))) = row {
                Some(*row)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        indexed,
        [
            tasks::EndedTrackedByProject { project: TRACKED_PROJECT, ended_at: MILESTONE_END, task: latest },
            tasks::EndedTrackedByProject { project: TRACKED_PROJECT, ended_at: GOAL_END, task: first },
        ]
    );
}

pub(super) fn tracked_query(project: u32) -> core::documents::TaskQuery {
    core::documents::TaskQuery {
        project: Some(project),
        requester: None,
        phase: Some(core::documents::PhaseClass::Ended),
        tracked: Some(true),
        ..jig_test_profile::fixtures::own_tasks()
    }
}

#[test]
fn a_projects_tracked_page_leaves_out_newer_listed_tasks() {
    use jig_client_test_records::{CHAT, GOAL};
    use skein_lib::Duration;

    const ROWS: u8 = 4;
    let mut world = tracking_world(827, u32::from(ROWS));
    let old = end_project_member(&mut world, 61, GOAL, true, true);
    world.advance(Duration::from_secs(1));
    let other = end_project_member(&mut world, 62, CHAT, true, false);
    world.advance(Duration::from_secs(1));
    let new = end_project_member(&mut world, 63, GOAL, true, true);
    for i in 0..=3 * ROWS {
        world.advance(Duration::from_secs(1));
        end_project_member(&mut world, 64 + i, if i % 2 == 0 { GOAL } else { CHAT }, false, true);
    }
    let query = tracked_query(TRACKED_PROJECT);
    let page = query_page(&mut world, query.clone(), None);
    assert_eq!(page_numbers(&page), [new, other, old]);
    assert_eq!(page.next, None);
    assert!(!page.cut);
    let goals = query_page(&mut world, core::documents::TaskQuery { label: Some(GOAL), ..query }, None);
    assert_eq!(page_numbers(&goals), [new, old]);
    assert_eq!(goals.next, None);
    assert!(!goals.cut);
}

#[test]
fn a_projects_tracked_pages_resume_once_per_task() {
    use jig_client_test_records::{CHAT, GOAL};
    use skein_lib::Duration;

    let mut world = tracking_world(828, 1);
    let first = end_project_member(&mut world, 61, GOAL, true, true);
    let second = end_project_member(&mut world, 62, CHAT, true, false);
    world.advance(Duration::from_secs(1));
    let latest = end_project_member(&mut world, 63, GOAL, true, true);
    let query = tracked_query(TRACKED_PROJECT);
    let mut from = None;
    for task in [latest, first, second] {
        let page = query_page(&mut world, query.clone(), from.take());
        assert_eq!(page_numbers(&page), [task]);
        assert!(!page.cut);
        if task != second {
            assert!(matches!(
                &page.next,
                Some(core::reads::Cursor::Store { after: Some(core::reads::Position::Owner(core::Key::Tasks(
                    tasks::Key::EndedTrackedByProject { project: TRACKED_PROJECT, task: position, .. }
                ))), .. }) if *position == task
            ));
        }
        from = page.next;
    }
    assert_eq!(from, None);
}

#[test]
fn listed_and_tracked_ended_pages_refuse_each_others_positions() {
    use core::reads::{Answer, Cursor, Position, Read, Why};
    use jig_client_test_records::GOAL;
    use skein_lib::Duration;

    let mut world = tracking_world(829, 1);
    end_project_member(&mut world, 61, GOAL, true, true);
    world.advance(Duration::from_secs(1));
    let listed_task = end_project_member(&mut world, 62, GOAL, false, true);
    world.advance(Duration::from_secs(1));
    let tracked_task = end_project_member(&mut world, 63, GOAL, true, false);
    let tracked = tracked_query(TRACKED_PROJECT);
    let listed = core::documents::TaskQuery { tracked: None, ..tracked.clone() };
    let tracked_first = query_page(&mut world, tracked.clone(), None);
    let listed_first = query_page(&mut world, listed.clone(), None);
    for (query, foreign, task) in [(tracked, listed_first, tracked_task), (listed, tracked_first, listed_task)] {
        let Some(Cursor::Store { after: Some(Position::Owner(core::Key::Tasks(key))), .. }) = foreign.next else {
            panic!("a foreign ended index position")
        };
        let loads = world.reads.as_ref().expect("read peer").loads.len();
        // Keep the new scope: it is the foreign key, not the query, that must be refused.
        jig_core_world::reads::ask(
            &mut world,
            901,
            Read::Tasks { query: query.clone(), live: None, ended: Some(ended_cursor(&query, key)) },
        );
        assert_eq!(jig_core_world::reads::latest(&world), &Answer::None(Why::Unknown), "{key:?}");
        assert_eq!(world.reads.as_ref().expect("read peer").loads.len(), loads);
        let fresh = query_page(&mut world, query, None);
        assert_eq!(page_numbers(&fresh), [task]);
    }
}

#[test]
fn an_ended_chat_saves_no_project_row() {
    let mut world = world(825);
    world.end(
        tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: b"done".as_slice().into() },
            cancel_delegates: false,
        },
        0,
    );
    assert_eq!(
        world
            .store
            .rows
            .keys()
            .filter(|key| matches!(key, root::Key::Core(core::Key::Tasks(tasks::Key::EndedByProject { .. }))))
            .count(),
        0
    );
}

fn query_page(
    world: &mut jig_core_world::world::World,
    query: core::documents::TaskQuery,
    from: Option<core::reads::Cursor>,
) -> core::reads::Page {
    jig_core_world::reads::ask(world, 900, core::reads::Read::Tasks { query, live: None, ended: from });
    task_page(jig_core_world::reads::latest(world))
}

fn task_page(answer: &core::reads::Answer) -> core::reads::Page {
    let core::reads::Answer::Tasks(page) = answer else { panic!("query page: {answer:?}") };
    match &page.ended {
        core::reads::EndedGroup::Rows { rows, next, cut } => {
            let mut values = skein_lib::List::with_capacity(rows.len());
            for row in rows {
                values.push(core::reads::PageRow::Line(Box::new(row.clone()))).expect("one value per bounded line");
            }
            core::reads::Page { rows: values, before: None, next: next.clone(), cut: *cut, inbox_selection: None }
        }
        core::reads::EndedGroup::None => {
            let mut rows = skein_lib::List::with_capacity(page.live.len());
            for row in &page.live {
                rows.push(core::reads::PageRow::Line(Box::new(row.clone()))).expect("one value per bounded line");
            }
            core::reads::Page { rows, before: None, next: page.live_next.clone(), cut: false, inbox_selection: None }
        }
    }
}

fn query_ended(
    world: &mut jig_core_world::world::World,
    query: &core::documents::TaskQuery,
) -> Vec<core::documents::TaskLine> {
    let mut from =
        Some(core::reads::Cursor::Store { scope: core::reads::Scope::Tasks { query: query.clone() }, after: None });
    let mut lines = Vec::new();
    for _ in 0..8 {
        let page = query_page(world, query.clone(), from.take());
        for row in page.rows.into_boxed() {
            let core::reads::PageRow::Line(line) = row else { panic!("task line") };
            lines.push(*line);
        }
        from = page.next;
        if from.is_none() {
            return lines;
        }
    }
    panic!("bounded ended group");
}

fn chats(world: &mut jig_core_world::world::World) -> Vec<u64> {
    let mut numbers = Vec::new();
    for index in 0..3 {
        if index != 0 {
            crate::read_support::request(
                world,
                80 + index,
                jig_core_world::fixtures::chat(world, 1, b"indexed chat".as_slice().into()),
            );
        }
        numbers.push(world.assigned.as_ref().expect("chat").task);
        world.turn(1, 1, None, b"unread indexed reply");
        world.advance(skein_lib::Duration::from_secs(1));
        crate::parking::finish_and_close(world, 1, b"indexed result", 59 + index);
    }
    numbers.reverse();
    numbers
}

#[test]
fn a_partys_ended_chats_page_newest_first_after_a_restart() {
    let mut world = world(830);
    let expected = chats(&mut world);
    world.restart(830, false);
    let lines = query_ended(&mut world, &jig_test_profile::fixtures::own_tasks());
    assert_eq!(lines.iter().map(|line| line.chip.number).collect::<Vec<_>>(), expected);
    for line in lines {
        assert_eq!(
            line.conversation,
            Some(core::documents::ConversationRead { seen: 0, unread: core::documents::Count::Known(1) })
        );
    }
}

#[test]
fn a_projects_ended_goals_page_from_the_project_index() {
    let mut world = world(831);
    crate::parking::finish_and_close(&mut world, 0, b"chat complete", 59);
    crate::read_support::request(&mut world, 100, jig_core_world::stories::offers::goal(100));
    let goal = world.assigned.as_ref().expect("goal").task;
    jig_core_world::fixtures::finish_chat(&mut world, 0, b"goal complete");
    let query =
        core::documents::TaskQuery { project: Some(1), requester: None, ..jig_test_profile::fixtures::own_tasks() };
    assert_eq!(query_ended(&mut world, &query).iter().map(|line| line.chip.number).collect::<Vec<_>>(), [goal]);
}

#[test]
fn a_parents_ended_delegates_page_by_task() {
    let mut world = world(832);
    let parent = world.assigned.as_ref().expect("parent").task;
    world.delegate();
    world.observed(13);
    let child = world.procedure.expect("ended delegate");
    let query = core::documents::TaskQuery {
        project: Some(1),
        requester: None,
        parent: Some(parent),
        ..jig_test_profile::fixtures::own_tasks()
    };
    assert_eq!(query_ended(&mut world, &query).iter().map(|line| line.chip.number).collect::<Vec<_>>(), [child]);
}

#[test]
fn a_filter_past_the_prefix_comes_back_cut_and_goes_on() {
    let mut world = world(833);
    let chats = chats(&mut world);
    let query = core::documents::TaskQuery { root: chats.last().copied(), ..jig_test_profile::fixtures::own_tasks() };
    let scope = core::reads::Scope::Tasks { query: query.clone() };
    world.reads.as_mut().expect("parties").hold_loads = true;
    jig_core_world::reads::ask(
        &mut world,
        900,
        core::reads::Read::Tasks { query: query.clone(), live: None, ended: None },
    );
    let parties = world.reads.as_mut().expect("parties");
    let (load, mut range) = parties.loads.pop().expect("the ended read");
    parties.hold_loads = false;
    // The store hits its byte bound at the first matching owner, after two skipped keys.
    range.bytes = 1;
    world.store.ask(jig_test_store::StoreOut::Engine(core::engine::store::Out::Load {
        load,
        range: core::engine::store::Range::Read(Box::new(range)),
    }));
    world.drain();
    let page = task_page(jig_core_world::reads::latest(&world));
    assert!(page.rows.is_empty());
    assert!(page.cut);
    let Some(core::reads::Cursor::Store { scope: continued, after: Some(position) }) = page.next else {
        panic!("examined continuation")
    };
    assert_eq!(continued, scope);
    let core::reads::Position::Owner(core::Key::Tasks(tasks::Key::EndedByParty { task, .. })) = position else {
        panic!("party index")
    };
    assert_eq!(task, chats[1]);
    let last = query_page(&mut world, query, Some(core::reads::Cursor::Store { scope, after: Some(position) }));
    assert_eq!(page_numbers(&last), [chats[2]]);
    assert_eq!(last.next, None);
    assert!(!last.cut);
}

#[test]
fn a_partys_ended_tasks_in_one_project_fill_the_first_page() {
    use crate::person_reads::{end_project_task, projects_with_rows};

    let (mut world, signed) = projects_with_rows(869, Some(1));
    let oldest = end_project_task(&mut world, signed, 1, 110, false);
    let latest = end_project_task(&mut world, signed, 1, 111, false);
    end_project_task(&mut world, signed, 2, 112, false);
    let query = core::documents::TaskQuery { project: Some(1), ..jig_test_profile::fixtures::own_tasks() };
    let first = party_ended_page(&mut world, signed, &query, None);
    assert_eq!(page_numbers(&first), [latest]);
    assert!(!first.cut);
    assert!(matches!(
        first.next,
        Some(core::reads::Cursor::Store { after: Some(core::reads::Position::Owner(core::Key::Tasks(
            tasks::Key::EndedByParty { task, .. }
        ))), .. }) if task == latest
    ));
    let last = party_ended_page(&mut world, signed, &query, first.next);
    assert_eq!(page_numbers(&last), [oldest]);
    assert_eq!(last.next, None);
}

pub(super) fn party_ended_page(
    world: &mut jig_core_world::world::World,
    signed: u64,
    query: &core::documents::TaskQuery,
    ended: Option<core::reads::Cursor>,
) -> core::reads::Page {
    task_page(&crate::settings_support::read(
        world,
        signed,
        core::reads::Read::Tasks { query: query.clone(), live: None, ended },
    ))
}

#[test]
fn a_query_naming_no_index_says_it_has_no_ended_part() {
    let mut world = world(834);
    let query = core::documents::TaskQuery {
        phase: Some(core::documents::PhaseClass::Working),
        ..jig_test_profile::fixtures::own_tasks()
    };
    let page = query_page(&mut world, query.clone(), None);
    assert_eq!(page.rows.len(), 1);
    assert_eq!(page.next, None);
    let unindexed = core::documents::TaskQuery { requester: None, phase: None, ..query };
    assert_eq!(core::reads::ended::ended_part(&unindexed), core::reads::ended::EndedPart::None);
}

pub(super) fn work_query() -> core::documents::TaskQuery {
    core::documents::TaskQuery {
        project: Some(1),
        requester: None,
        work_roots: true,
        ..jig_test_profile::fixtures::own_tasks()
    }
}

fn end_work(
    world: &mut jig_core_world::world::World,
    revision: u8,
    at: skein_lib::Wall,
    listed: bool,
    label: u32,
) -> tasks::EndedWorkByProject {
    use jig_domain_contract::ops::{Batch, Op};
    use jig_domain_people::Outcome;

    world.set_clock(world.clocks().0, at);
    let mut member = jig_test_profile::fixtures::conversation_member(false);
    member.label = label;
    member.flags.listed = listed;
    member.flags.conversation = !listed;
    let recipe = crate::application_delegates::party_recipe(b"start", &member);
    crate::application_delegates::party_work(&mut member, b"indexed-work", Box::new([recipe]));
    let outcome = crate::application_delegates::party_part(
        world,
        81 + revision,
        u64::from(revision),
        Op::Create { batch: Batch::People(Box::new([member])) },
    );
    let Outcome::Created { first: task, .. } = outcome else { panic!("work creation: {outcome:?}") };
    assert_eq!(world.task(), task);
    if listed {
        jig_core_world::fixtures::finish_chat(world, 0, b"work ended");
    } else {
        crate::parking::finish_and_close(world, 0, b"work ended", 101 + revision);
    }
    let index = tasks::EndedWorkByProject { project: 1, ended_at: at, task };
    assert_eq!(
        world.store.rows.get(&crate::retention::key(index.key())),
        Some(&root::Record::Core(core::Record::Tasks(tasks::Stored::EndedWorkByProject(index))))
    );
    let listed_key = tasks::EndedByProject { project: 1, label, ended_at: at, task }.key();
    assert_eq!(world.store.rows.contains_key(&crate::retention::key(listed_key)), listed);
    index
}

#[test]
fn a_projects_ended_work_pages_across_labels_in_end_order() {
    use jig_client_test_records::{CHAT, GOAL};
    use skein_lib::{Duration, Wall};

    let mut world = crate::read_support::world_with_rows(835, 1);
    crate::parking::finish_and_close(&mut world, 0, b"ordinary chat ended", 59);
    let at = world.clocks().1.as_nanos();
    let tie = Wall::from_nanos(at + Duration::from_secs(20).as_nanos());
    let later = Wall::from_nanos(at + Duration::from_secs(30).as_nanos());
    let first = end_work(&mut world, 0, tie, false, CHAT);
    let second = end_work(&mut world, 1, tie, true, CHAT);
    let newest = end_work(&mut world, 2, later, true, GOAL);
    assert!(first.task < second.task && second.task < newest.task);
    let numbers = |lines: Vec<core::documents::TaskLine>| lines.iter().map(|line| line.chip.number).collect::<Vec<_>>();
    assert_eq!(numbers(query_ended(&mut world, &work_query())), [newest.task, first.task, second.task]);

    let query = core::documents::TaskQuery { label: Some(CHAT), ..work_query() };
    let first_match = query_page(&mut world, query.clone(), None);
    assert!(!first_match.cut);
    assert_eq!(page_numbers(&first_match), [first.task]);
    assert_eq!(first_match.next, Some(ended_cursor(&query, first.key())));
    let last = query_page(&mut world, query, first_match.next);
    assert_eq!(page_numbers(&last), [second.task]);
    assert!(!last.cut);
    assert_eq!(last.next, None);
}

fn ended_cursor(query: &core::documents::TaskQuery, key: tasks::Key) -> core::reads::Cursor {
    core::reads::Cursor::Store {
        scope: core::reads::Scope::Tasks { query: query.clone() },
        after: Some(core::reads::Position::Owner(core::Key::Tasks(key))),
    }
}

pub(super) fn page_numbers(page: &core::reads::Page) -> Vec<u64> {
    page.rows
        .iter()
        .map(|row| {
            let core::reads::PageRow::Line(line) = row else { panic!("ended task line") };
            line.chip.number
        })
        .collect()
}

#[test]
fn a_foreign_ended_work_position_is_refused_before_a_fresh_first_page() {
    use core::reads::{Answer, Cursor, Position, Read, Why};
    use jig_client_test_records::{CHAT, GOAL};
    let mut world = crate::read_support::world_with_rows(836, 1);
    crate::parking::finish_and_close(&mut world, 0, b"ordinary chat ended", 59);
    let at = world.clocks().1;
    let listed = end_work(&mut world, 0, at, true, GOAL);
    end_work(&mut world, 1, at, true, GOAL);
    world.advance(skein_lib::Duration::from_secs(1));
    let later = world.clocks().1;
    let unlisted = end_work(&mut world, 2, later, false, CHAT);
    let query = work_query();
    // Both listed rows are work roots, so the former selector returned the
    // listed group's first page but held the work query in the cursor scope.
    let listed_query = core::documents::TaskQuery { work_roots: false, ..query.clone() };
    let mut group = query_page(&mut world, listed_query, None);
    let Some(Cursor::Store { after: Some(Position::Owner(core::Key::Tasks(listed_key))), .. }) = &group.next else {
        panic!("listed index position")
    };
    assert_eq!(*listed_key, tasks::EndedByProject { project: 1, label: GOAL, ended_at: at, task: listed.task }.key());
    let keys = [
        *listed_key,
        tasks::EndedWorkByProject { project: 2, ..listed }.key(),
        tasks::EndedByParty { party: REQUESTER, label: GOAL, ended_at: at, task: listed.task }.key(),
    ];
    let loads = world.reads.as_ref().expect("read peer").loads.len();
    for key in keys {
        let read = Read::Tasks { query: query.clone(), live: None, ended: Some(ended_cursor(&query, key)) };
        jig_core_world::reads::ask(&mut world, 901, read);
        assert_eq!(jig_core_world::reads::latest(&world), &Answer::None(Why::Unknown), "{key:?}");
    }
    assert_eq!(world.reads.as_ref().expect("read peer").loads.len(), loads, "refused before a store load");
    assert_eq!(page_numbers(&group), [listed.task], "refusal supplies no continuation rows");
    group = query_page(&mut world, query, None);
    assert_eq!(page_numbers(&group), [unlisted.task], "the fresh read replaces the old group");
    assert_eq!(group.next, Some(ended_cursor(&work_query(), unlisted.key())));
}

// Nine successful endings exceed the standard document page of eight rows.
const DONE_DELEGATES: u32 = 9;
const DOCUMENT_ROWS: u32 = 8;
const FIRST_COMPLETION: u32 = 1;
// The parent plus nine done, one failed, one cancelled and one live delegate.
const COUNTED_TASKS: u32 = 13;
// Retain all twelve delegates' result words while the parent keeps running.
const COUNTED_INBOX_BYTES: u32 = 2048;

fn counts_world(seed: u64) -> jig_core_world::world::World {
    let (mut configuration, mut limits) = jig_core_world::faults::plan_fixture(seed);
    limits.engine.documents.rows = DOCUMENT_ROWS;
    limits.engine.tasks.tree_tasks = COUNTED_TASKS;
    limits.engine.tasks.inbox_messages = COUNTED_TASKS;
    limits.engine.tasks.inbox_bytes = COUNTED_INBOX_BYTES;
    limits.engine.call_records = COUNTED_TASKS;
    configuration.core.defaults.rules.ceiling.delegation.tasks = COUNTED_TASKS;
    let policy = &mut configuration.core.seed_projects[0].policy.policy;
    policy.ceiling.delegation.tasks = COUNTED_TASKS;
    policy.roles[0].authority.delegation.tasks = COUNTED_TASKS;
    let mut world = jig_core_world::world::World::new(jig_core_world::world::Setup {
        seed,
        configuration: Some(configuration),
        limits,
        ..jig_core_world::world::Setup::default()
    });
    world.reads = Some(jig_core_world::reads::Parties::new(world.store.applied));
    world
}

fn count_delegate(world: &mut jig_core_world::world::World, run: (u64, u64), completion: u32) -> u64 {
    let mut member = jig_core_world::fixtures::member(world, tasks::Executor::Agent { charter: 1 }, b"counted");
    member.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    jig_core_world::fixtures::delegate(world, run, completion, member)
}

fn finish_counted(world: &mut jig_core_world::world::World, result: tasks::TaskResult) {
    world.end(tasks::End::Finished { result, cancel_delegates: false }, 0);
}

fn done_counted(world: &mut jig_core_world::world::World) {
    finish_counted(world, tasks::TaskResult::Report { raised: Box::new([]), words: b"done".as_slice().into() });
}

fn live_count_line(world: &mut jig_core_world::world::World, task: u64) -> core::documents::TaskLine {
    let query =
        core::documents::TaskQuery { project: Some(1), requester: None, ..jig_test_profile::fixtures::own_tasks() };
    jig_core_world::reads::ask(world, 901, core::reads::Read::Tasks { query, live: None, ended: None });
    let core::reads::Answer::Tasks(page) = jig_core_world::reads::latest(world) else { panic!("task page") };
    page.live.iter().find(|line| line.chip.number == task).expect("live task line").clone()
}

#[test]
fn a_line_counts_its_direct_delegates_past_a_page() {
    let mut world = counts_world(835);
    let parent = world.assignments[0];
    for completion in FIRST_COMPLETION..=DONE_DELEGATES {
        count_delegate(&mut world, parent, completion);
        done_counted(&mut world);
    }
    count_delegate(&mut world, parent, DONE_DELEGATES + 1);
    finish_counted(&mut world, tasks::TaskResult::Failure { reason: b"failed".as_slice().into() });
    let cancelled = count_delegate(&mut world, parent, DONE_DELEGATES + 2);
    crate::read_support::request(
        &mut world,
        101,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Cancel {
                task: cancelled,
                reason: b"cancelled".as_slice().into(),
                grace: None,
            },
        ),
    );
    world.end(tasks::End::Parked, 0);
    count_delegate(&mut world, parent, DONE_DELEGATES + 3);
    let line = live_count_line(&mut world, parent.0);
    // Nine done, one failed and one live; the cancelled delegate is excluded.
    assert_eq!((line.delegates_done, line.delegates_total), (9, 11));
}

#[test]
fn a_grandchild_is_not_a_delegates_count() {
    let mut world = counts_world(836);
    let parent = world.assignments[0];
    let member = jig_core_world::fixtures::member(&world, tasks::Executor::Agent { charter: 1 }, b"child");
    let child = jig_core_world::fixtures::delegate(&mut world, parent, FIRST_COMPLETION, member);
    let run = *world.assignments.last().expect("child assigned");
    let mut grandchild = jig_core_world::fixtures::member(&world, tasks::Executor::Agent { charter: 1 }, b"leaf");
    grandchild.authority.budget.spend = 5;
    grandchild.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    jig_core_world::fixtures::delegate(&mut world, run, FIRST_COMPLETION, grandchild);
    done_counted(&mut world);
    let child_line = live_count_line(&mut world, child);
    let parent_line = live_count_line(&mut world, parent.0);
    assert_eq!((child_line.delegates_done, child_line.delegates_total), (1, 1));
    assert_eq!((parent_line.delegates_done, parent_line.delegates_total), (0, 1));
    // End the child as well: its own ending alone reaches the parent's direct count.
    let assignment = world.assigned.as_mut().expect("last assignment");
    assignment.task = run.0;
    assignment.attempt = run.1;
    done_counted(&mut world);
    let line = live_count_line(&mut world, parent.0);
    assert_eq!((line.delegates_done, line.delegates_total), (1, 1));
}

#[test]
fn an_ended_parents_line_keeps_its_counts() {
    let mut world = counts_world(837);
    let parent = world.assignments[0];
    count_delegate(&mut world, parent, FIRST_COMPLETION);
    done_counted(&mut world);
    count_delegate(&mut world, parent, FIRST_COMPLETION + 1);
    finish_counted(&mut world, tasks::TaskResult::Failure { reason: b"failed".as_slice().into() });
    let assignment = world.assigned.as_mut().expect("last assignment");
    assignment.task = parent.0;
    assignment.attempt = parent.1;
    crate::parking::finish_and_close(&mut world, 0, b"done", 59);
    let lines = query_ended(&mut world, &jig_test_profile::fixtures::own_tasks());
    let line = lines.iter().find(|line| line.chip.number == parent.0).expect("ended parent line");
    assert_eq!((line.delegates_done, line.delegates_total), (1, 2));
}
