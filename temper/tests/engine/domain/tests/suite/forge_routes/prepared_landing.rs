//! The engine boundary for a prepared landing, with a scripted head worker.
use super::goal_branch::{branch_tip, goal_request};
use super::light_rules::change_row;
use super::*;
use jig_domain_core::test_access;
use skein_forge::api::{Error, Read};
use temper_engine_domain_forge_change as change;
use temper_protocol_worker_wire::v1::{self, Record as WorkerRecord};

const CHANNEL: Token = Token::new(7);
const STEPS: u32 = 1000;

pub(super) fn goal(turn: bool, update: bool) -> (World, engine::Assignment, Box<[u8]>) {
    goal_after(turn, update, Some(forge_top::DotGoal::Goal), |_| {})
}

pub(super) fn goal_after(
    turn: bool,
    update: bool,
    ownership: Option<forge_top::DotGoal>,
    before_goal: impl FnOnce(&mut World),
) -> (World, engine::Assignment, Box<[u8]>) {
    let rules = Box::new([engine::LandingRule {
        sets: Box::new([]),
        connector: 0,
        kind: 4,
        enforce: true,
        pattern: authority::Pattern {
            segments: Box::new([b"forge".as_slice().into()]),
            last: authority::Last::Open(Box::new([])),
        },
        ci: false,
        up_to_date: update,
        gates: Box::new([]),
        approvals: Box::new([]),
    }]);
    let mut world = World::configured_limits(
        true,
        true,
        true,
        STEPS,
        Gate::default(),
        None,
        StoryLimits {
            result_bytes: Some(512),
            create_branches: true,
            turn,
            merge_kind: update,
            merge_authority: update,
            landing_deployment: Some(rules),
            head_job: true,
            merge_command: update.then_some(b".temper/merge"),
            ..StoryLimits::default()
        },
    );
    world.adopt();
    before_goal(&mut world);
    world.send(protocol::hello_slots(CHANNEL, 2, Box::new([])));
    let request = goal_request(&world, true);
    let run = match ownership {
        Some(ownership) => super::goal_branch::assigned_goal_with_ownership(&mut world, request, ownership),
        None => assigned_chat(&mut world, 92, request),
    };
    let branch = format!("temper/{}/g{}", run.task, run.task).into_bytes().into_boxed_slice();
    world.until(Until::Ready);
    (world, run, branch)
}

pub(super) fn made(
    world: &mut World,
    goal: &engine::Assignment,
    source: &[u8],
    extra: Option<tasks::Parameter>,
) -> u64 {
    let mut delegate = head_delegate(world, goal, source);
    if let Some(extra) = extra {
        let mut parameters = delegate.spec.parameters.into_vec();
        parameters.push(extra);
        delegate.spec.parameters = parameters.into_boxed_slice();
    }
    let answer = world.scripted_call(goal, 93, engine::Tool::Delegate { batch: Box::new([delegate]) });
    let engine::CallAnswer::Delegated(made) = answer else { panic!("prepared landing admitted: {answer:?}") };
    made[0].task
}

pub(super) fn head_delegate(world: &World, goal: &engine::Assignment, source: &[u8]) -> engine::Delegate {
    let terms = test_access::core(world.root.test_engine()).tasks.delegation(goal.task).expect("goal can delegate");
    let origin = engine::ChangeOrigin::plain(terms.authority, terms.tasks_left);
    let change = engine::ChangeCall::words(b"Land the goal".as_slice().into(), None);
    let key = Key::Forge(forge_top::Key::Repository(forge_world::REPO));
    let Some(Record::Forge { row }) = world.store.rows.get(&key) else { panic!("adopted repository") };
    let forge_top::Stored::Repository(repository) = row.as_ref() else { panic!("repository row") };
    engine::prepared_change(
        &world.root,
        &world.env,
        &origin,
        &change,
        repository,
        repository.landing.clone(),
        source.into(),
        40,
    )
    .expect("the goal's prepared delegate")
}

pub(super) fn head_worker(world: &mut World, turn: bool, update: bool) {
    let hosting = world
        .assigned
        .iter()
        .map(|run| protocol::hosting(run.task, run.attempt, jig_domain_link::Phase::Active))
        .collect();
    world.send(protocol::lost(CHANNEL));
    let mut event = protocol::hello_slots(CHANNEL, 2, hosting);
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut event
    else {
        panic!("head hello")
    };
    let head = temper_engine_service_vocabulary::limits::head_bound();
    hello.jobs = if turn {
        let mut prepare = protocol::merge_bound();
        prepare.kind = jig_domain_link::JobKind(1);
        prepare.deadline = Duration::from_secs(600);
        Box::new([prepare, head])
    } else if update {
        Box::new([protocol::merge_bound(), head])
    } else {
        Box::new([head])
    };
    world.send(event);
}

pub(super) fn next_job(world: &mut World) -> host::JobAssignment {
    for _ in 0..STEPS {
        if !world.jobs.is_empty() {
            return world.jobs.remove(0);
        }
        world.tick();
    }
    panic!("job not assigned: {:?}", world.call_errors)
}

pub(super) fn ended(world: &mut World, job: &host::JobAssignment) {
    let finish = world.protocol.answer_job(
        CHANNEL,
        job.run.raw(),
        job.attempt.raw(),
        host::JobEnding::Finished { result: Box::new([]), work: host::Work { left: None, saved: None } },
    );
    world.send(finish);
}

pub(super) fn initial_head(world: &mut World, job: &host::JobAssignment, own: &[u8], tip: u64) -> u64 {
    assert_eq!(job.kind.0, temper_engine_domain_forge::HEAD_KIND);
    let head = fake::commit_tree(&mut world.fake, &world.fake_env.limits, Some(tip), None, Box::new([]), b"prepared")
        .expect("prepared tree");
    world.job_push(CHANNEL, job, own, head, 1);
    head
}

fn wait_delegated(world: &mut World, task: u64) -> (u64, change::Delegate) {
    for _ in 0..STEPS {
        if let Some(delegate) = change_row(world, task).delegate {
            return delegate;
        }
        world.tick();
    }
    panic!("head not delegated: {:?}", change_row(world, task).change.state)
}

pub(super) fn landed(world: &mut World, task: u64) -> forge_top::ChangeRow {
    for _ in 0..STEPS {
        let row = change_row(world, task);
        if matches!(row.change.state, change::State::Landed { .. } | change::State::Cleared { .. }) {
            return row;
        }
        world.tick();
    }
    panic!("prepared change not landed: {:?}", change_row(world, task).change.state)
}

#[test]
fn a_prepared_goal_waits_for_kind_5_then_lands_only_its_prepared_head() {
    let (mut world, goal, source) = goal(false, false);
    let previous = branch_tip(&mut world, &source);
    let tip = world.worker_commit(previous, b".goal/plan", b"own plan");
    world.run_push(&goal, &source, tip, 1);
    let base = branch_tip(&mut world, b"main");
    world.forge_reads = Some(Vec::new());
    let task = made(&mut world, &goal, &source, None);
    let (_, kind) = wait_delegated(&mut world, task);
    assert_eq!(kind, change::Delegate::Head { before: translate::commit(tip) });
    let row = change_row(&world, task);
    let own = row.branch;
    assert_eq!((row.pull, row.change.last_head), (None, None));
    assert_eq!((row.source_head, row.prepared_base), (Some(translate::commit(tip)), Some(translate::commit(base))));
    assert_eq!(branch_tip(&mut world, &own), tip);
    assert!(world.jobs.is_empty(), "an older worker gets no head job");
    head_worker(&mut world, false, false);
    let job = next_job(&mut world);
    let spec = v1::JobSpec::decode(&v1::CEILINGS, &mut skein_lib::Reader::new(&job.spec)).unwrap();
    let source_hex = forge_top::commit_text(&translate::commit(tip));
    let base_hex = forge_top::commit_text(&translate::commit(base));
    let request = format!(
        "{{\"version\": 1, \"goal\": {}, \"source\": \"{}\", \"base\": \"{}\"}}",
        goal.task,
        std::str::from_utf8(&source_hex).unwrap(),
        std::str::from_utf8(&base_hex).unwrap()
    );
    assert_eq!(spec.request.as_ref(), request.as_bytes());
    let head = initial_head(&mut world, &job, &own, tip);
    ended(&mut world, &job);
    let row = landed(&mut world, task);
    let number = row.pull.expect("pull only after preparation");
    assert_eq!((row.result.head, row.source_head), (Some(translate::commit(head)), Some(translate::commit(tip))));
    let raw::Answer::Pull(pull) = world.external(1, raw::Op::Read(raw::Read::Pull { number })) else {
        panic!("prepared pull")
    };
    assert_eq!((pull.head.as_ref(), pull.base.as_ref(), pull.commit), (own.as_ref(), b"main".as_slice(), head));
    assert!(pull.merged.is_some());
    assert_eq!(world.merges, 1);
    let reads = world.forge_reads.as_ref().unwrap();
    assert!(reads.iter().any(|(_, read)| *read == Read::Checks { commit: translate::commit(head) }));
    assert!(!reads.iter().any(|(_, read)| *read == Read::Checks { commit: translate::commit(tip) }));
    assert_eq!(branch_tip(&mut world, &source), tip);
    world.close();
}

#[test]
fn a_prepared_landing_refuses_parameters_for_another_producer() {
    for extra in [
        tasks::Parameter::Number { name: 11, value: 1 },
        tasks::Parameter::Bytes { name: 16, value: b"0123456789abcdef0123456789abcdef01234567".as_slice().into() },
        tasks::Parameter::Bytes { name: 17, value: br#"{"version":1,"goal":1}"#.as_slice().into() },
        tasks::Parameter::Bytes { name: 18, value: b"commit".as_slice().into() },
        tasks::Parameter::Bytes { name: 19, value: b"docs/change".as_slice().into() },
    ] {
        let (mut world, goal, source) = goal(false, false);
        let task = made(&mut world, &goal, &source, Some(extra));
        world.until(Until::Ready);
        let tasks::Phase::Held { source: Some(account), .. } = &live_task(&world, task).phase else {
            panic!("malformed change held")
        };
        let tasks::HoldSource::Account { words, .. } = account.as_ref() else { panic!("malformed parameter account") };
        assert!(words.starts_with(b"malformed prepared landing parameter 22"), "{}", String::from_utf8_lossy(words));
        assert!(world.jobs.is_empty(), "malformed starts receive no job");
        world.close();
    }
}

#[test]
fn a_prepared_goal_enters_the_turn_at_its_prepared_head_and_lands_at_its_prefix() {
    let (mut world, goal, source) = goal(true, false);
    let tip = branch_tip(&mut world, &source);
    let task = made(&mut world, &goal, &source, None);
    head_worker(&mut world, true, false);
    let job = next_job(&mut world);
    let own = change_row(&world, task).branch;
    let head = initial_head(&mut world, &job, &own, tip);
    world.manual_prepare_jobs();
    ended(&mut world, &job);
    for _ in 0..STEPS {
        if !world.jobs.is_empty() {
            break;
        }
        world.tick();
    }
    let [prepare] = world.jobs.as_slice() else {
        panic!("one turn prepare job: {:?}", change_row(&world, task).change.state)
    };
    assert_eq!(prepare.kind.0, 1);
    let landing = prepare.workspace.expect("landing's workstream").workstream;
    let key = Key::Forge(forge_top::Key::Landing(landing));
    let Some(Record::Forge { row }) = world.store.rows.get(&key) else { panic!("landing stored") };
    let forge_top::Stored::Landing(row) = row.as_ref() else { panic!("landing row") };
    let [member] = row.landing.members.as_ref() else { panic!("one member") };
    assert_eq!((member.change, member.head), (task, Some(translate::commit(head))));
    world.automatic_prepare_jobs();
    let row = landed(&mut world, task);
    let main = branch_tip(&mut world, b"main");
    assert!(
        matches!(row.change.state, change::State::Landed { merge, .. } | change::State::Cleared { merge } if merge == translate::commit(main))
    );
    assert_eq!(row.source_head, Some(translate::commit(tip)));
    world.close();
}

#[test]
fn a_prepared_goals_queue_update_merges_into_the_source_and_prepares_again() {
    let (mut world, goal, source) = goal(false, true);
    let tip = branch_tip(&mut world, &source);
    let base = branch_tip(&mut world, b"main");
    let task = made(&mut world, &goal, &source, None);
    head_worker(&mut world, false, true);
    let first = next_job(&mut world);
    let own = change_row(&world, task).branch;
    let next_base = world.worker_commit(base, b"new", b"base advanced");
    assert_eq!(
        world.external(
            1,
            raw::Op::Git(raw::Git::Push { branch: b"main".as_slice().into(), commit: next_base, expected: Some(base) })
        ),
        raw::Answer::Pushed(raw::Pushed::Pushed)
    );
    let prepared = initial_head(&mut world, &first, &own, tip);
    ended(&mut world, &first);
    let update = next_job(&mut world);
    assert_eq!(update.kind.0, 3);
    let workspace = &world.job_workspaces.get(&update.run.raw()).expect("update job workspace").repositories;
    let [item] = workspace.as_ref() else { panic!("one repository") };
    assert_eq!(item.push.as_deref(), Some(source.as_ref()));
    assert_eq!(item.start, engine::ForgeStart::Merge { branch: source.clone(), base: translate::commit(next_base) });
    assert_eq!(branch_tip(&mut world, &own), prepared);
    let files = Box::new([raw::File { path: b"new".as_slice().into(), content: b"base advanced".as_slice().into() }]);
    let merged =
        fake::merge_commit(&mut world.fake, &world.fake_env.limits, tip, next_base, files.clone(), b"updated source")
            .expect("source merge");
    world.job_push(CHANNEL, &update, &source, merged, 1);
    ended(&mut world, &update);
    let again = next_job(&mut world);
    assert_eq!(again.kind.0, temper_engine_domain_forge::HEAD_KIND);
    let row = change_row(&world, task);
    assert_eq!(
        (row.change.last_head, row.source_head, row.prepared_base),
        (Some(translate::commit(prepared)), Some(translate::commit(merged)), Some(translate::commit(next_base)))
    );
    let final_head =
        fake::merge_commit(&mut world.fake, &world.fake_env.limits, prepared, merged, files, b"prepared again")
            .expect("prepared updated source");
    world.job_push(CHANNEL, &again, &own, final_head, 1);
    ended(&mut world, &again);
    let row = landed(&mut world, task);
    assert_eq!(
        (row.result.head, row.source_head),
        (Some(translate::commit(final_head)), Some(translate::commit(merged)))
    );
    assert_eq!(world.merges, 1);
    // The race above consumes a fresh read without a hint. Now deliver the
    // external push's hook so the live watch has caught up before comparing starts.
    super::goal_branch::hint_goal_branch(&mut world, b"main");
    world.until(Until::Ready);
    world.close();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cut {
    Delegated,
    Delivered,
    Taken,
    Open,
}

pub(super) fn restart(world: &mut World) {
    world.crash_restart(17);
    for _ in 0..STEPS {
        if world.root.ready() && world.events.is_empty() {
            return;
        }
        world.tick();
    }
    panic!("engine did not open after restart");
}

fn delivery_cut(world: &mut World, task: u64, head: u64, cut: Cut) -> Option<u64> {
    for _ in 0..STEPS {
        let row = change_row(world, task);
        match cut {
            Cut::Delegated => unreachable!("already restarted"),
            Cut::Delivered if row.delegate_status == change::Status::Passed => {
                assert_eq!(row.change.last_head, None);
                return None;
            }
            Cut::Taken if row.change.last_head == Some(translate::commit(head)) => {
                assert_eq!(row.pull, None);
                return None;
            }
            Cut::Open if row.pull.is_some() => return row.pull,
            Cut::Delivered | Cut::Taken | Cut::Open => world.tick(),
        }
    }
    panic!("unreached cut {cut:?}");
}

#[test]
fn a_prepared_landing_recovers_without_a_duplicate_job_or_pull() {
    for cut in [Cut::Delegated, Cut::Delivered, Cut::Taken, Cut::Open] {
        let (mut world, goal, source) = goal(false, false);
        let tip = branch_tip(&mut world, &source);
        let task = made(&mut world, &goal, &source, None);
        let delegate = wait_delegated(&mut world, task);
        if cut == Cut::Delegated {
            restart(&mut world);
            assert_eq!(change_row(&world, task).delegate, Some(delegate));
        }
        head_worker(&mut world, false, false);
        let job = next_job(&mut world);
        assert_eq!(job.run.raw(), delegate.0);
        let own = change_row(&world, task).branch;
        let head = initial_head(&mut world, &job, &own, tip);
        if cut == Cut::Delivered {
            world.scripted_forge_reads.push((
                Read::Commits { before: translate::commit(tip), after: translate::commit(head), page: 1 },
                Err(Error::Unavailable),
            ));
        }
        ended(&mut world, &job);
        let prior_pull = if cut == Cut::Delegated {
            None
        } else {
            let pull = delivery_cut(&mut world, task, head, cut);
            world.scripted_forge_reads.clear();
            restart(&mut world);
            head_worker(&mut world, false, false);
            pull
        };
        let row = landed(&mut world, task);
        assert_eq!(
            (row.result.head, row.source_head),
            (Some(translate::commit(head)), Some(translate::commit(tip))),
            "{cut:?}"
        );
        if let Some(number) = prior_pull {
            assert_eq!(row.pull, Some(number));
        }
        assert!(world.jobs.is_empty(), "no replacement head job after {cut:?}");
        assert_eq!(world.merges, 1, "{cut:?}");
        world.close();
    }
}

#[test]
fn a_landed_prepared_goal_keeps_both_plan_files_from_its_source() {
    for turn in [false, true] {
        let (mut world, goal, source) = goal(turn, false);
        let previous = branch_tip(&mut world, &source);
        let with_plan = world.worker_commit(previous, b".goal/plan.md", b"the goal's plan");
        let tip = world.worker_commit(with_plan, b".goal/notes.md", b"the goal's notes");
        world.run_push(&goal, &source, tip, 1);
        let task = made(&mut world, &goal, &source, None);
        head_worker(&mut world, turn, false);
        let job = next_job(&mut world);
        let own = change_row(&world, task).branch;
        initial_head(&mut world, &job, &own, tip);
        ended(&mut world, &job);
        landed(&mut world, task);
        let key = Key::Forge(forge_top::Key::KeptDocuments { work: goal.task });
        for _ in 0..STEPS {
            if let Some(Record::Forge { row }) = world.store.rows.get(&key)
                && let forge_top::Stored::KeptDocuments(plan) = row.as_ref()
                && let forge_top::KeptState::Kept { files, left } = &plan.state
            {
                assert_eq!(
                    (plan.work, plan.repository, plan.commit, *left),
                    (goal.task, forge_world::REPO, translate::commit(tip), 0)
                );
                let [notes, plan] = files.as_ref() else { panic!("two plan files, turn={turn}: {files:?}") };
                assert_eq!(
                    (notes.name.as_ref(), notes.bytes.as_ref()),
                    (b"notes.md".as_slice(), b"the goal's notes".as_slice())
                );
                assert_eq!(
                    (plan.name.as_ref(), plan.bytes.as_ref()),
                    (b"plan.md".as_slice(), b"the goal's plan".as_slice())
                );
                break;
            }
            world.tick();
        }
        assert!(
            matches!(world.store.rows.get(&key), Some(Record::Forge { row })
            if matches!(row.as_ref(), forge_top::Stored::KeptDocuments(forge_top::KeptDocuments { state: forge_top::KeptState::Kept { .. }, .. }))),
            "prepared landing did not keep a plan, turn={turn}"
        );
        world.close();
    }
}
