//! A delivered head moves on despite an answered question and a sibling's landing
//! (temper/docs/design/domain/forge/change/README.md, 2).
use super::goal_questions::{ask_up, finish_story, independent, land, next_producer, resumed};
use super::questions::row;
use super::stall_hold::{assert_stalled, jump, preparing, waiting};
use super::*;
use temper_engine_domain_forge_change::State;

const STEPS: u32 = 1000; // A read, durable hold and escalation through the root.

fn push_for_delivery(world: &mut World, task: u64, producer: &engine::Assignment) -> engine::Parts {
    let branch = row(world, task).branch.clone();
    let base = row(world, task).base.clone();
    let tip = world.fake.branch(b"org/repo", &base).expect("base branch");
    let head = world.worker_commit(tip, b"file", b"fixed");
    world.run_push(producer, &branch, head, 1);
    // These stories stall the change's gather, not the ending writer's read.
    // Reporting the push frees its writer in the terminal's own commit.
    engine::Parts {
        copy: None,
        pushed: Box::new([forge_top::Pushed {
            tag: producer.workspace.repositories[0].tag,
            commit: translate::commit(head),
            checked: true,
        }]),
        ..engine::Parts::none()
    }
}

fn held_reads(ci: bool) -> (World, u64) {
    let (mut world, _, task, producer) = preparing(false);
    if ci {
        waiting(&mut world, task, &producer, true);
        let _unanswered = super::ci_poll::hold_reviews(&mut world);
        assert!(matches!(row(&world, task).change.state, State::Checking { .. }));
        return (world, task);
    }
    let parts = push_for_delivery(&mut world, task, &producer);
    world.hold_reads_at_any_step = true;
    world.held_reads = Some(Vec::new());
    super::ci_poll::finish_with_parts(&mut world, &producer, parts);
    for _ in 0..STEPS {
        world.tick();
        if world.held_reads.as_ref().is_some_and(|reads| !reads.is_empty())
            && world.store.rows.contains_key(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(producer.task))))
            && world.store.pending.is_empty()
        {
            break;
        }
    }
    assert!(world.held_reads.as_ref().is_some_and(|reads| !reads.is_empty()));
    assert!(matches!(row(&world, task).change.state, State::Producing { .. } | State::Checking { .. }));
    (world, task)
}

fn stalled_words(world: &World, task: u64, step: &str, what: &str) {
    assert_stalled(world, task);
    let tasks::Phase::Held { source: Some(source), .. } = &live_task(world, task).phase else { panic!("hold source") };
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("stall account") };
    let minutes = world.env.limits.forge.change_policy.stall.as_nanos() / 60_000_000_000;
    assert_eq!(
        String::from_utf8_lossy(words),
        format!("no progress at {step} for {minutes} minutes: waiting for {what}")
    );
}

#[test]
fn an_unanswered_producing_gather_holds_its_row_and_task() {
    let (mut world, task) = held_reads(false);
    let bound = world.env.limits.forge.change_policy.stall;
    jump(&mut world, bound.saturating_add(Duration::from_secs(1)));
    stalled_words(&world, task, "producing", "the forge to answer its reads");
}

#[test]
fn a_busy_client_retries_then_holds_at_producing() {
    let (mut world, _, task, producer) = preparing(false);
    world.advance_ticks(50);
    let parts = push_for_delivery(&mut world, task, &producer);
    world.busy_reads = true;
    // Unanswered independent reads occupy the client's bounded slots. Every
    // read of the change's step is then refused Busy at client admission.
    for owner in 0..world.env.limits.forge.client.pending {
        world.send(engine::Event::Forge(Box::new(forge_top::Event::Client(skein_forge_client::Event::Read {
            owner: Token::new(8000 + u64::from(owner)),
            repository: forge_world::REPO,
            read: skein_forge::api::Read::Settings,
        }))));
    }
    for _ in 0..STEPS {
        world.tick();
        if world
            .held_reads
            .as_ref()
            .is_some_and(|reads| reads.len() == skein_lib::usize_of(world.env.limits.forge.client.calls))
        {
            break;
        }
    }
    assert_eq!(
        world.held_reads.as_ref().expect("occupied read slots").len(),
        skein_lib::usize_of(world.env.limits.forge.client.calls)
    );
    let before = live_task(&world, task).attempt;
    super::ci_poll::finish_with_parts(&mut world, &producer, parts);
    world.advance_ticks(100);
    assert!(matches!(row(&world, task).change.state, State::Producing { .. }));
    assert_eq!(live_task(&world, task).attempt, before, "read retries cannot park the offered procedure step");
    let bound = world.env.limits.forge.change_policy.stall;
    let past = world.env.now.saturating_add(bound.saturating_add(Duration::from_secs(1)));
    while world.env.now <= past {
        world.tick();
    }
    stalled_words(&world, task, "producing", "the forge to answer its reads");
}

#[test]
fn an_unanswered_checking_gather_names_its_ci_head() {
    let (mut world, task) = held_reads(true);
    let State::Checking { head } = row(&world, task).change.state else { panic!("checking") };
    let printed = forge_top::commit_text(&head);
    let short = core::str::from_utf8(printed.get(..12).expect("short head")).expect("hex head");
    let what = format!("CI at {short}");
    let bound = world.env.limits.forge.change_policy.stall;
    jump(&mut world, bound.saturating_add(Duration::from_secs(1)));
    stalled_words(&world, task, "checking", &what);
}

#[test]
fn an_answered_producer_opens_its_head_after_a_sibling_moves_the_goal_branch() {
    let mut story = independent();
    let (question, up) = ask_up(&mut story.world, &story.producer, story.a);
    story.world.goal_answer(&story.goal, 105, story.a, up, b"Keep the design.");
    let producer = resumed(&mut story.world, &story.producer, story.a, question, b"Keep the design.");
    let sibling = next_producer(&mut story.world, story.b);
    let tip = land(&mut story.world, story.goal.task, story.b, &sibling, story.main, b"B", b"Done: B.");
    assert_ne!(tip, story.main);
    // A's pushed head starts from the old base, not B's landed head.
    land(&mut story.world, story.goal.task, story.a, &producer, story.main, b"A", b"Done: A.");
    assert_eq!(story.world.merges, 2);
    assert!(
        story.world.writes.iter().any(|write| matches!(write,
        skein_forge::api::Write::OpenPull { title, .. } if title.as_ref() == b"A")),
        "opens the answered producer's head: {:?}",
        story.world.writes
    );
    finish_story(&mut story);
}

fn ended_producer(world: &World, task: u64) -> Box<tasks::TaskRecord> {
    world
        .store
        .rows
        .values()
        .find_map(|record| match record {
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))
                if row.requester == tasks::Party::Task(task) =>
            {
                Some(row.clone())
            }
            _ => None,
        })
        .expect("producer's stored end")
}

fn party(world: &mut World, number: u8, ask: jig_domain_people::PartyIntent) {
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = ask;
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(number))),
                    sign_in: world.signed_in.expect("owner"),
                    key: [number; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
}

fn seed_projection(world: &mut World, projection: forge_top::ChangeRow) {
    let mut saves = Vec::new();
    for record in world.store.rows.values() {
        if let Record::Forge { row } = record
            && let forge_top::Stored::Hold(hold) = row.as_ref()
            && hold.task == projection.task
        {
            let mut hold = hold.clone();
            hold.writer = None;
            saves.push(Record::Forge { row: Box::new(forge_top::Stored::Hold(hold)) });
        }
    }
    saves.push(Record::Forge { row: Box::new(forge_top::Stored::Change(Box::new(projection))) });
    world.store.seed(saves.into_boxed_slice(), Box::new([]));
    world.held_reads = None;
    world.restart_same();
    world.until(Until::Ready);
}

#[expect(clippy::too_many_lines, reason = "one release race through durable recovery")]
fn release_with_result_in_record(placed: bool) {
    let (mut world, task) = held_reads(false);
    let ended = ended_producer(&world, task);
    let mut projection = row(&world, task).clone();
    projection.delegate = Some((ended.number, temper_engine_domain_forge_change::Delegate::Produce));
    projection.delegate_status = temper_engine_domain_forge_change::Status::Unknown;
    projection.title = Box::new([]);
    projection.report = Box::new([]);
    if placed {
        party(
            &mut world,
            170,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Stop { task, reason: Box::from(b"Parking the task".as_slice()) },
            ),
        );
    } else {
        let bound = world.env.limits.forge.change_policy.stall;
        jump(&mut world, bound.saturating_add(Duration::from_secs(1)));
        assert_stalled(&world, task);
        projection.change.state = row(&world, task).change.state.clone();
    }
    for _ in 0..STEPS {
        world.tick();
        if matches!(live_task(&world, task).phase, tasks::Phase::Held { .. }) && world.store.pending.is_empty() {
            break;
        }
    }
    assert!(matches!(live_task(&world, task).phase, tasks::Phase::Held { .. }));
    seed_projection(&mut world, projection);
    assert_eq!(matches!(row(&world, task).change.state, State::Held { .. }), !placed);
    world.held_reads = None;
    let branch = row(&world, task).branch.clone();
    let head = translate::commit(super::goal_branch::branch_tip(&mut world, &branch));
    // A held read offered before the release may still be outstanding.
    world.send(engine::Event::Forge(Box::new(forge_top::Event::StepChange {
        task,
        entry: 9000,
        merge_job: false,
        kept: false,
        pending: Box::new([]),
        gates: Box::new([]),
        queue_repair_active: false,
        heard: temper_engine_domain_forge_change::Heard {
            review_request: None,
            closer_waiting: false,
            start_conflict: None,
            lacking: None,
            spend: None,
            delegate: temper_engine_domain_forge_change::Status::Unknown,
            delegate_running: false,
            flake: false,
            no_test: false,
            delegate_live: false,
            effect: temper_engine_domain_forge_change::EffectResult::None,
            released: false,
            cancelled: false,
        },
    })));
    let mut old = None;
    for _ in 0..STEPS {
        if let Some(index) = world.events.iter().position(|event| {
            matches!(event,
            engine::Event::Forge(event) if matches!(event.as_ref(), forge_top::Event::Client(
                skein_forge_client::Event::Answered { result: Ok(skein_forge::api::Answer::Commit(commit)), .. }
            ) if *commit == head))
        }) {
            old = world.events.remove(index);
            break;
        }
        world.tick();
    }
    let old = old.expect("the old gather's branch answer is outstanding");
    // Only newly requested reads may answer before the release opens its pull.
    world.forge_reads = Some(Vec::new());
    let revision = live_task(&world, task).revisions.hold;
    let released_at = world.env.wall;
    party(
        &mut world,
        171,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Release { task, revision, again: None },
        ),
    );
    for _ in 0..STEPS {
        world.tick();
        if row(&world, task).pull.is_some() && world.store.pending.is_empty() {
            break;
        }
    }
    let after = row(&world, task).clone();
    assert!(
        after.pull.is_some(),
        "release at {released_at:?}, since {:?}, state {:?}, reads {:?}",
        after.change.since,
        after.change.state,
        world.forge_reads
    );
    assert_eq!(after.title.as_ref(), b"Change");
    assert_eq!(after.report.as_ref(), b"pushed");
    let reads = world.forge_reads.as_ref().expect("fresh reads");
    assert!(
        reads
            .iter()
            .any(|(_, read)| matches!(read, skein_forge::api::Read::Branch { branch } if *branch == after.branch))
    );
    assert!(
        reads
            .iter()
            .any(|(_, read)| matches!(read, skein_forge::api::Read::Branch { branch } if *branch == after.base))
    );
    assert!(
        reads.iter().any(|(_, read)| matches!(
            read,
            skein_forge::api::Read::PullFor { .. } | skein_forge::api::Read::Pull { .. }
        ))
    );
    world.send(old);
    world.advance_ticks(100);
    assert_eq!(row(&world, task).title, after.title, "late answers cannot replace the result");
    assert_eq!(row(&world, task).pull, after.pull, "late answers cannot open another pull");
    assert!(!matches!(row(&world, task).change.state, State::Held { .. }));
}

#[test]
fn a_release_abandons_the_old_gather_and_reads_the_producers_record() {
    release_with_result_in_record(false);
}

#[test]
fn a_partys_release_refreshes_an_unheld_change_too() {
    release_with_result_in_record(true);
}

#[test]
fn a_stored_question_of_an_ended_asker_no_longer_exempts_the_stall() {
    let (mut world, _, task, producer) = preparing(false);
    waiting(&mut world, task, &producer, false);
    let ended = ended_producer(&world, task);
    world.drain_cut();
    let mut projection = row(&world, task).clone();
    projection.title = Box::new([]);
    projection.delegate = Some((ended.number, temper_engine_domain_forge_change::Delegate::Produce));
    projection.questions.open = Box::new([temper_engine_domain_forge_change::Open {
        asker: ended.number,
        number: 910,
        line: b"Old question".as_slice().into(),
        words: b"Old question".as_slice().into(),
        stands: temper_engine_domain_forge_change::Stands::Asked,
        person: None,
    }]);
    seed_projection(&mut world, projection);
    let bound = world.env.limits.forge.change_policy.stall;
    let half = Duration::from_nanos(bound.as_nanos() / 2);
    jump(&mut world, half);
    assert!(!matches!(row(&world, task).change.state, State::Held { .. }));
    jump(&mut world, half.saturating_add(Duration::from_secs(1)));
    for _ in 0..STEPS {
        if matches!(row(&world, task).change.state, State::Held { .. }) {
            break;
        }
        world.tick();
    }
    assert_stalled(&world, task);
    assert_eq!(row(&world, task).change.since, ended.ended_at.expect("asker's end"));
}

#[test]
fn a_release_recovering_an_old_end_starts_a_fresh_stall_allowance() {
    let (mut world, _, task, producer) = preparing(false);
    waiting(&mut world, task, &producer, false);
    let ended = ended_producer(&world, task);
    let bound = world.env.limits.forge.change_policy.stall;
    jump(&mut world, bound.saturating_add(Duration::from_secs(1)));
    assert_stalled(&world, task);
    let mut projection = row(&world, task).clone();
    projection.delegate = Some((ended.number, temper_engine_domain_forge_change::Delegate::Produce));
    projection.delegate_status = temper_engine_domain_forge_change::Status::Unknown;
    projection.title = Box::new([]);
    world.drain_cut();
    seed_projection(&mut world, projection);
    let revision = live_task(&world, task).revisions.hold;
    party(
        &mut world,
        172,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Release { task, revision, again: None },
        ),
    );
    world.advance_ticks(100);
    assert!(!matches!(row(&world, task).change.state, State::Held { .. }));
    let released = world
        .store
        .rows
        .values()
        .find_map(|record| match record {
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::History(history)))
                if history.task == task && history.change == tasks::Change::Released =>
            {
                Some(history.at)
            }
            _ => None,
        })
        .expect("committed release");
    assert_eq!(row(&world, task).change.since, released);
    assert!(released > ended.ended_at.expect("earlier producer end"));
    assert_eq!(row(&world, task).title.as_ref(), b"Small fix");
    jump(&mut world, bound);
    assert_stalled(&world, task);
}
