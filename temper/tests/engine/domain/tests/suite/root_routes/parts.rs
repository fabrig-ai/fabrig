//! Parts are made by the real root, from the durable note index and entries.
use super::*;
use crate::forge_routes::{goal_branch, goal_closes, live_task, milestones};
use jig_domain_core::{documents as d, reads};
use skein_lib::{List, Reader};
use temper_client_protocol_wire::v1::Record as CodecRecord;
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_engine_domain_boundary::{delivery_output, released_delivery};
use temper_engine_domain_world::forge_routes::{Gate, StoryLimits, Until, World};

#[path = "parts/attention.rs"]
pub(crate) mod attention;
#[path = "parts/need.rs"]
mod need;

fn fixture() -> (Driver, engine::Assignment) {
    fixture_with(chat)
}

fn fixture_with(create: fn(&mut Driver, u8)) -> (Driver, engine::Assignment) {
    let mut configs = [note_config(), note_config()];
    for config in &mut configs {
        config.core.parts = temper_engine_domain_forge::parts::kinds(0);
    }
    let mut bounds = limits();
    bounds.notes.description_bytes = 128;
    bounds.notes.entries_per_scope = 8;
    bounds.call_records = 8;
    let mut driver = Driver::configured(Store::new(), configs, &bounds);
    hello(&mut driver);
    driver.settle();
    driver.sign_in();
    driver.settle();
    create(&mut driver, 12);
    driver.settle();
    let run = assigned(&driver);
    (driver, run)
}
pub(super) fn query(kind: u32) -> d::TaskQuery {
    let mut query = jig_test_profile::fixtures::own_tasks();
    query.project = Some(1);
    query.parts = List::with_capacity(1);
    query.parts.push(d::PartAsk { owner: wire::FORGE, kind, version: wire::CLIENT_VERSION }).expect("part fixture");
    query
}
pub(super) fn read(driver: &mut Driver, query: d::TaskQuery) -> Box<reads::TaskPage> {
    driver.send(engine::Event::Party(engine::PartyInput::Read {
        reply_to: ReplyTo::new(Token::new(800)),
        sign_in: driver.session(),
        read: Box::new(reads::Read::Tasks { query, live: None, ended: None }),
    }));
    driver.settle();
    driver
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| {
            if let Delivery::Read { answer: reads::Answer::Tasks(page), .. } = delivery {
                Some(page.clone())
            } else {
                None
            }
        })
        .expect("task query answered")
}
pub(super) fn bytes(line: &d::TaskLine) -> &[u8] {
    let Some(d::RowPart::Made(bytes)) = line.parts.get(0) else { panic!("made part: {:?}", line.parts) };
    bytes
}
pub(crate) fn goal(line: &d::TaskLine) -> w::GoalPart {
    w::GoalPart::decode(&w::CEILINGS, &mut Reader::new(bytes(line))).expect("part fixture")
}
fn document(line: &d::TaskLine) -> Option<Box<[u8]>> {
    w::ChatPart::decode(&w::CEILINGS, &mut Reader::new(bytes(line))).expect("part fixture").document.clone()
}
pub(super) fn note(driver: &mut Driver, run: &engine::Assignment, call: u64, name: u64, description: &[u8]) -> u64 {
    let recalled = if name == 0 { None } else { Some(stored_note(driver, name).revision) };
    tool_call(
        driver,
        run,
        call,
        engine::Tool::Note {
            entry: notes::New {
                name,
                scope: notes::Scope::Goal { project: 1, goal: run.task },
                description: description.into(),
                body: b"body".as_slice().into(),
                references: List::with_capacity(0),
                author: notes::Author::Task { task: 0, attempt: 0 },
            },
            recalled,
            headline: None,
            records: Box::new([]),
        },
    );
    let Some(engine::CallAnswer::NoteWritten { name, .. }) = driver.answered(call) else {
        panic!(
            "note {call}: {:?}; phase={:?}; events={:?}; tail={:?}",
            driver.answered(call),
            driver.task(run.task).map(|row| &row.phase),
            driver.events,
            driver.delivered.iter().rev().take(5).collect::<Vec<_>>()
        )
    };
    *name
}
fn watch(driver: &mut Driver, kind: u32) {
    driver.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher: Token::new(801),
        sign_in: driver.session(),
        subject: d::Watched::Query { query: query(kind) },
        window: d::Window { rows: 2, after: None },
    }));
    driver.settle();
}
fn delivered(driver: &mut Driver) {
    driver.send(engine::Event::Party(engine::PartyInput::Delivered { watcher: Token::new(801) }));
    driver.settle();
}
fn watched(driver: &Driver) -> &d::TaskLine {
    driver
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| {
            if let Delivery::Document { document, .. } = delivery
                && let d::Document::Lines(lines) = document.as_ref()
            {
                lines.lines.get(0)
            } else {
                None
            }
        })
        .expect("query redelivered")
}
#[test]
fn goal_parts_choose_the_newest_report_and_invalidate_the_kept_entry() {
    let (mut driver, run) = fixture();
    let page = read(&mut driver, query(wire::GOAL_PART));
    assert!(goal(page.live.get(0).expect("part fixture")).report.is_none());
    note(&mut driver, &run, 710, 0, b"report: Landing slices");
    driver.env.wall = Wall::from_nanos(driver.env.wall.as_nanos() + 1);
    let name = note(&mut driver, &run, 711, 0, b"report: Two of three landed");
    let changed = stored_note(&driver, name).changed;
    watch(&mut driver, wire::GOAL_PART);
    let part = goal(watched(&driver));
    assert_eq!(part.report.as_ref().expect("part fixture").headline.as_ref(), b"Two of three landed");
    assert_eq!(part.report.as_ref().expect("part fixture").at, changed.as_nanos());
    assert_eq!(part.milestone, None);
    let loads = driver.loads.len();
    read(&mut driver, query(wire::GOAL_PART));
    assert_eq!(driver.loads.len(), loads, "kept notes avoid all loads");
    delivered(&mut driver);
    note(&mut driver, &run, 712, 0, b"report: All landed");
    assert_eq!(goal(watched(&driver)).report.as_ref().expect("part fixture").headline.as_ref(), b"All landed");
    assert!(driver.loads.len() > loads, "a saved scope note invalidates the entry");
}
pub(crate) fn goal_query(world: &World, task: u64) -> d::TaskQuery {
    let record = live_task(world, task);
    let mut query = query(wire::GOAL_PART);
    query.requester = Some(record.requester);
    query.label = Some(record.label);
    query.tracked = Some(true);
    query
}

pub(crate) fn read_goal(world: &mut World, task: u64) -> w::GoalPart {
    let query = goal_query(world, task);
    let answer = world.party_read(reads::Read::Tasks { query, live: None, ended: None });
    let reads::Answer::Tasks(page) = answer else { panic!("goal query: {answer:?}") };
    let row = page.live.iter().find(|row| row.chip.number == task).expect("goal's own line");
    goal(row)
}

#[test]
fn a_goal_part_names_its_branch_under_a_milestone() {
    let mut world = milestones::world();
    let main = goal_branch::branch_tip(&mut world, b"main");
    let milestone = milestones::branch_milestone(&mut world, b"Gather the work");
    let run = milestones::goal_with_budget(&mut world, 181, milestone, true, b"Land the work whole", 300);
    assert_ne!(milestone, run.task);
    let branch = format!("temper/{milestone}/g{}", run.task);
    assert_eq!(goal_branch::branch_tip(&mut world, branch.as_bytes()), main);
    let part = read_goal(&mut world, run.task);
    assert_eq!(part.milestone, Some(milestone));
    assert!(part.own_branch);
    milestones::conclude_with_goal(&mut world, milestone, &run);
    world.close();
}

#[test]
fn a_goal_part_names_its_branch_under_a_multi_segment_prefix() {
    let mut world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        goal_branch::with_goals(StoryLimits::default()),
    );
    goal_branch::seed_method(&mut world);
    let main = goal_branch::branch_tip(&mut world, b"main");
    // A second slash would require nine authority segments, past the store's eight.
    world.adopt_with_prefix(b"team/temper-");
    world.send(protocol::hello_slots(Token::new(7), 2, Box::new([])));
    let run = goal_branch::assign_goal(&mut world, 92, goal_branch::goal_request(goal_branch::DEFAULT_WORDS));
    world.until(Until::Ready);
    let branch = format!("team/temper-{0}/g{0}", run.task);
    assert_eq!(goal_branch::branch_tip(&mut world, branch.as_bytes()), main);
    assert!(read_goal(&mut world, run.task).own_branch);
    world.close();
}

#[test]
fn a_task_by_task_goals_part_has_no_goal_branch() {
    let (mut world, run, _) = goal_closes::goal_world(2);
    assert!(!read_goal(&mut world, run.task).own_branch);
    world.close();
}

#[test]
fn chat_parts_keep_the_first_non_work_note_and_follow_its_edits() {
    let (mut driver, run) = fixture();
    assert_eq!(document(read(&mut driver, query(wire::CHAT_PART)).live.get(0).expect("part fixture")), None);
    note(&mut driver, &run, 720, 0, b"work: scratch");
    let first = note(&mut driver, &run, 721, 0, b"The chat document");
    note(&mut driver, &run, 722, 0, b"Later document");
    watch(&mut driver, wire::CHAT_PART);
    assert_eq!(document(watched(&driver)).as_deref(), Some(b"The chat document".as_slice()));
    delivered(&mut driver);
    note(&mut driver, &run, 723, 0, b"work: later scratch");
    assert_eq!(document(watched(&driver)).as_deref(), Some(b"The chat document".as_slice()));
    delivered(&mut driver);
    note(&mut driver, &run, 724, first, b"Edited document");
    assert_eq!(document(watched(&driver)).as_deref(), Some(b"Edited document".as_slice()));
}
#[test]
fn a_non_milestone_has_nothing_for_a_milestone_part() {
    let (mut driver, run) = fixture();
    let page = read(&mut driver, query(wire::MILESTONE_PART));
    let row = page.live.iter().find(|row| row.chip.number == run.task).expect("the live chat's row");
    assert_eq!(row.parts.as_slice(), [d::RowPart::Nothing]);
}

#[test]
fn milestone_encoding_keeps_a_sixteen_goal_prefix_within_its_bytes() {
    let (mut driver, _) = fixture();
    let page = read(&mut driver, query(wire::GOAL_PART));
    let mut line = page.live.get(0).expect("part fixture").clone();
    line.parts = List::with_capacity(0);
    let totals = temper_engine_domain_forge::MilestoneTotals {
        task: 99,
        done: 0,
        failed: 0,
        closed: 0,
        live: 17,
        ended: None,
        last_landing: None,
        spent: 0,
        reds: 0,
    };
    let goals = vec![(line.clone(), None); 17];
    let encoded = temper_engine_service_vocabulary::family::parts::milestone(None, &totals, &goals, None, None, None)
        .expect("part fixture");
    let part = w::MilestonePart::decode(&w::CEILINGS, &mut Reader::new(&encoded)).expect("part fixture");
    assert_eq!((part.goals.len(), part.more), (16, 1));
    line.chip.title.bytes = vec![b'x'; 8000].into_boxed_slice();
    let goals = vec![(line, None); 17];
    let encoded = temper_engine_service_vocabulary::family::parts::milestone(None, &totals, &goals, None, None, None)
        .expect("part fixture");
    let part = w::MilestonePart::decode(&w::CEILINGS, &mut Reader::new(&encoded)).expect("part fixture");
    assert!(encoded.len() <= usize::try_from(wire::MILESTONE_PART_BYTES).expect("part fixture"));
    assert!(!part.goals.is_empty() && part.goals.len() < 16);
    assert_eq!(part.goals.len() + part.more, 17);
}

fn open_part_watch(driver: &mut Driver, watcher: Token, kind: u32) {
    driver.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher,
        sign_in: driver.session(),
        subject: d::Watched::Query { query: query(kind) },
        window: d::Window { rows: 1, after: None },
    }));
}

fn withhold(driver: &mut Driver, accepts: impl Fn(&engine::Event) -> bool) -> engine::Event {
    const PART_STEPS: u32 = 30; // A watch takes a query, its part ask and the first load.
    for _ in 0..PART_STEPS {
        if let Some(at) = driver.events.iter().position(&accepts) {
            return driver.events.remove(at).expect("withheld part event");
        }
        driver.advance(true);
    }
    panic!("no part event by {PART_STEPS} steps");
}

fn is_load_terminal(event: &engine::Event) -> bool {
    matches!(event, engine::Event::Store(engine::StoreInput::Loaded { .. }))
}

fn unload(event: &engine::Event) -> engine::Event {
    let engine::Event::Store(engine::StoreInput::Loaded { owner, .. }) = event else { panic!("load terminal") };
    engine::Event::Store(engine::StoreInput::Unloaded { owner: *owner })
}

fn parts_at(driver: &Driver, named: Token) -> Vec<&d::RowPart> {
    driver
        .delivered
        .iter()
        .filter_map(|delivery| {
            if let Delivery::Document { watcher, document } = delivery
                && *watcher == named
                && let d::Document::Lines(lines) = document.as_ref()
            {
                Some(lines.lines.get(0).expect("watched task").parts.get(0).expect("watched part"))
            } else {
                None
            }
        })
        .collect()
}

fn step_before_reclaim(driver: &mut Driver, event: engine::Event) {
    engine::step(&mut driver.root, &driver.env, event);
    engine::release(&mut driver.root, &driver.env, &mut driver.out);
    driver.collect();
}

#[test]
fn freed_coalesces_busy_parts_until_the_refusing_pool_has_room() {
    const PROBES: [Token; 2] = [Token::new(500), Token::new(501)];
    const HOLDERS: u64 = 510;
    let busy = d::RowPart::Failed(d::PartFailure::Busy);
    for fill_archive in [false, true] {
        let (mut driver, run) = fixture();
        let mut held = Vec::new();
        for slot in 0..u64::from(driver.env.limits.loads.loads) {
            let named = Token::new(HOLDERS + slot);
            if fill_archive {
                open_part_watch(&mut driver, named, wire::CHAT_PART);
                // The archive slot is already reserved, but this continuation has not taken a load slot.
                held.push(withhold(&mut driver, |event| {
                    matches!(event, engine::Event::Released(value)
                        if matches!(released_delivery(value), Delivery::Load { .. }))
                }));
            } else {
                // An unowned store load occupies a load slot but has no archive read to return to.
                let engine::Request::ToChild(load) = delivery_output(Delivery::Load {
                    waiter: named,
                    range: engine::Range::Core(engine::CoreRange::TaskResult { task: run.task }),
                    after: None,
                }) else {
                    panic!("load continuation")
                };
                driver.send(engine::Event::Released(load));
                held.push(unload(&withhold(&mut driver, is_load_terminal)));
            }
        }
        for named in PROBES {
            open_part_watch(&mut driver, named, wire::CHAT_PART);
        }
        driver.pump();
        for named in PROBES {
            assert_eq!(parts_at(&driver, named), [&busy]);
            driver.send(engine::Event::Party(engine::PartyInput::Delivered { watcher: named }));
        }
        driver.pump();
        for named in PROBES {
            assert_eq!(parts_at(&driver, named), [&busy], "no new delivery while the pool remains full");
        }
        for event in held {
            step_before_reclaim(&mut driver, event);
            if fill_archive {
                let at = driver.events.iter().position(is_load_terminal).expect("archive load issued");
                let terminal = unload(&driver.events.remove(at).expect("archive load terminal"));
                step_before_reclaim(&mut driver, terminal);
            }
        }
        step_before_reclaim(&mut driver, engine::Event::Resume);
        for named in PROBES {
            assert_eq!(parts_at(&driver, named), [&busy], "retired slots are not room until reclaim");
        }
        driver.root.reclaim();
        driver.pump();
        for named in PROBES {
            driver.send(engine::Event::Party(engine::PartyInput::Delivered { watcher: named }));
        }
        driver.settle();
        for named in PROBES {
            assert!(
                matches!(parts_at(&driver, named).as_slice(), [first, d::RowPart::Made(_)] if **first == busy),
                "one retry after room is reclaimed: {:?}",
                parts_at(&driver, named)
            );
        }
    }
}

#[test]
fn part_loads_answer_busy_or_unreadable_without_losing_the_query() {
    let (mut driver, _) = fixture();
    let mut terminals = Vec::new();
    for number in 0..=driver.env.limits.loads.loads {
        driver.send(engine::Event::Party(engine::PartyInput::Watch {
            watcher: Token::new(820 + u64::from(number)),
            sign_in: driver.session(),
            subject: d::Watched::Query { query: query(wire::GOAL_PART) },
            window: d::Window { rows: 1, after: None },
        }));
        for _ in 0..30 {
            if let Some(at) = driver
                .events
                .iter()
                .position(|event| matches!(event, engine::Event::Store(engine::StoreInput::Loaded { .. })))
            {
                let engine::Event::Store(engine::StoreInput::Loaded { owner, .. }) =
                    driver.events.remove(at).expect("part fixture")
                else {
                    unreachable!()
                };
                terminals.push(engine::Event::Store(engine::StoreInput::Unloaded { owner }));
                break;
            }
            driver.advance(true);
        }
    }
    driver.events.extend(terminals);
    driver.settle();
    let failures: Vec<_> = driver
        .delivered
        .iter()
        .filter_map(|delivery| {
            if let Delivery::Document { document, .. } = delivery
                && let d::Document::Lines(lines) = document.as_ref()
            {
                Some(lines.lines.get(0).expect("part fixture").parts.get(0).expect("part fixture"))
            } else {
                None
            }
        })
        .collect();
    assert!(failures.contains(&&d::RowPart::Failed(d::PartFailure::Busy)), "{failures:?}");
    assert!(failures.contains(&&d::RowPart::Failed(d::PartFailure::Unreadable)), "{failures:?}");
}
