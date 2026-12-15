//! Changes follow their landing branch's rules (temper/docs/design/domain/forge/change/README.md, 2, and temper/docs/design/domain/forge/change/gates.md, 2).
use super::*;
use temper_engine_domain_forge_change as change_step;

const CHANNEL: Token = Token::new(7);
const STEPS: u32 = 200;

pub(crate) fn change_row(world: &World, task: u64) -> forge_top::ChangeRow {
    world.store.change(task).expect("durable change")
}

fn pushed_change(conflict: bool) -> (World, u64, u64, u64) {
    pushed_change_with_resolutions(conflict, None)
}

fn pushed_change_with_resolutions(conflict: bool, resolutions: Option<u32>) -> (World, u64, u64, u64) {
    let world = World::configured_limits(
        true,
        true,
        true,
        1000,
        Gate::default(),
        None,
        StoryLimits { resolutions, ..StoryLimits::default() },
    )
    .with_landing_deployment(Box::new([engine::LandingRule {
        sets: Box::new([]),
        connector: 0,
        kind: 4,
        enforce: true,
        pattern: authority::Pattern {
            segments: Box::new([b"forge".as_slice().into()]),
            last: authority::Last::Open(Box::new([])),
        },
        ci: false,
        up_to_date: false,
        pull_request: true,
        gates: Box::new([]),
        approvals: Box::new([]),
    }]));
    pushed_change_in(world, conflict, b"main")
}

pub(crate) fn pushed_change_in(world: World, conflict: bool, landing: &[u8]) -> (World, u64, u64, u64) {
    pushed_path_change_in(world, conflict, landing, &[(b"file", b"producer")])
}

/// A conflict on the branch that the coordinator's way holds.
pub(crate) fn pushed_change_into_owner(world: World) -> (World, u64, u64, u64) {
    pushed_path_change_in_way(world, None, &[(b"file", b"producer")], Some(b"file"), None)
}

pub(super) fn pushed_path_change_in(
    world: World,
    conflict: bool,
    landing: &[u8],
    edits: &[(&[u8], &[u8])],
) -> (World, u64, u64, u64) {
    let path: &[u8] = if conflict { b"file" } else { b"other" };
    pushed_path_change_with_base_edit(world, landing, edits, Some(path))
}

pub(super) fn pushed_path_change_with_base_edit(
    world: World,
    landing: &[u8],
    edits: &[(&[u8], &[u8])],
    base_edit: Option<&[u8]>,
) -> (World, u64, u64, u64) {
    pushed_path_change_as(world, landing, edits, base_edit, None)
}

pub(super) fn pushed_path_change_as(
    world: World,
    landing: &[u8],
    edits: &[(&[u8], &[u8])],
    base_edit: Option<&[u8]>,
    pull_author: Option<u64>,
) -> (World, u64, u64, u64) {
    pushed_path_change_in_way(world, Some(landing), edits, base_edit, pull_author)
}

fn pushed_path_change_in_way(
    world: World,
    landing: Option<&[u8]>,
    edits: &[(&[u8], &[u8])],
    base_edit: Option<&[u8]>,
    pull_author: Option<u64>,
) -> (World, u64, u64, u64) {
    use temper_engine_domain_world::forge_routes::{ChangeOwner, change_method, start_change_owner};
    let kind = if landing == Some(b"main") { ChangeOwner::Untracked } else { ChangeOwner::BranchChanges };
    let bound = world.env.limits.tasks.result_bytes;
    let mut world = change_method(world, kind, false, bound);
    world.send(protocol::hello_slots(CHANNEL, 2, Box::new([])));
    let owner = start_change_owner(&mut world, 92, &[b'x'; 128], tasks::TemplateBudget::AsAllowed { cap: Some(100) });
    let engine::CallAnswer::Delegated(made) = change_tool::change(&mut world, &owner, 93, None, b"Small fix") else {
        panic!("change delegated")
    };
    let task = made[0].task;
    let producer = super::reviews::next_assignment(&mut world, 1);
    let landing = match landing {
        Some(branch) => branch,
        None => owner.workspace.repositories[0].push.as_deref().expect("coordinator's branch"),
    };
    let start = goal_branch::branch_tip(&mut world, landing);
    let (mut world, task, head, base, result) =
        pushed_path_result(world, task, &producer, Some(&owner), start, landing, edits, base_edit, pull_author);
    world.send(result);
    (world, task, head, base)
}

pub(super) fn pushed_path_change_after_adoption(
    world: World,
    landing: &[u8],
    edits: &[(&[u8], &[u8])],
    base_edit: Option<&[u8]>,
) -> (World, u64, u64, u64) {
    pushed_path_change_as_after_adoption(world, landing, edits, base_edit, None)
}

fn pushed_path_change_as_after_adoption(
    world: World,
    landing: &[u8],
    edits: &[(&[u8], &[u8])],
    base_edit: Option<&[u8]>,
    pull_author: Option<u64>,
) -> (World, u64, u64, u64) {
    let (mut world, task, head, base, result) =
        pushed_path_change_before_result(world, landing, edits, base_edit, pull_author);
    world.send(result);
    approve_way_review(&mut world, task);
    (world, task, head, base)
}

/// The producer has pushed, but the root has not heard its result yet.
pub(super) fn pushed_path_change_before_result(
    world: World,
    landing: &[u8],
    edits: &[(&[u8], &[u8])],
    base_edit: Option<&[u8]>,
    pull_author: Option<u64>,
) -> (World, u64, u64, u64, engine::Event) {
    pushed_path_change_with_key(world, 92, landing, edits, base_edit, pull_author)
}

pub(super) fn pushed_path_change_with_key(
    mut world: World,
    key: u8,
    landing: &[u8],
    edits: &[(&[u8], &[u8])],
    base_edit: Option<&[u8]>,
    pull_author: Option<u64>,
) -> (World, u64, u64, u64, engine::Event) {
    use temper_engine_domain_world::starting;
    assert_eq!(landing, b"main", "the way lands into the adopted base");
    let start = world.main_tip();
    let mut hello = super::landing::hello_prepare(2);
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello: worker, .. }, .. }) =
        &mut hello
    else {
        panic!("scripted worker hello")
    };
    worker.bounds.message_bytes = world.env.limits.tasks.message_bytes;
    world.send(hello);
    // A methodless home uses stock; installing a fixture method in it would
    // mask the methodless and first-method cases these stories exercise.
    let mut call = starting::call(Some(b"change"));
    call.repository =
        Some(forge_top::DraftRepository { owner: b"org".as_slice().into(), name: b"repo".as_slice().into() });
    call.words = b"Small fix".as_slice().into();
    call.values.budget = Some(tasks::TemplateBudget::AsAllowed { cap: None });
    call.values.ci = Some(false);
    call.values.up_to_date = Some(false);
    let task = starting::task(&mut world, key, call, b"change");
    let producer = super::questions::next_producer(&mut world, task);
    pushed_path_result(world, task, &producer, None, start, landing, edits, base_edit, pull_author)
}

/// The stock way adds an agent review to the story's otherwise light floor.
pub(super) fn approve_way_review(world: &mut World, task: u64) {
    approve_review(world, task, None);
}

pub(super) fn approve_review_gate(world: &mut World, task: u64, number: u64) {
    approve_review(world, task, Some(number));
}

fn approve_review(world: &mut World, task: u64, expected: Option<u64>) {
    for _ in 0..STEPS {
        if let Some((reviewer, change_step::Delegate::Gate { number, head })) = change_row(world, task).delegate {
            if let Some(expected) = expected {
                assert_eq!(number, expected, "review gate for T{task}");
            }
            let run = temper_engine_domain_world::starting::assigned(world, reviewer);
            reviews::finish_review(
                world,
                &run,
                tasks::TaskResult::Verdict {
                    raised: Box::new([]),
                    code: 1,
                    fields: Box::new([]),
                    words: b"Approved".as_slice().into(),
                },
            );
            if expected.is_some() {
                super::ways::until(world, "the chosen gate's recorded approval", |w| {
                    let row = change_row(w, task);
                    row.verdicts
                        .iter()
                        .any(|r| {
                            r.number == number
                                && r.head == head
                                && r.revision == row.spec_revision
                                && r.status == change_step::Status::Passed
                        })
                        .then_some(())
                });
            }
            return;
        }
        world.tick();
    }
    panic!("stock review for {task} not reached: {:?}", change_row(world, task).change);
}

#[expect(clippy::too_many_arguments, reason = "the fixture separates the two tips, edits and optional competing pull")]
fn pushed_path_result(
    mut world: World,
    task: u64,
    producer: &engine::Assignment,
    owner: Option<&engine::Assignment>,
    start: u64,
    landing: &[u8],
    edits: &[(&[u8], &[u8])],
    base_edit: Option<&[u8]>,
    pull_author: Option<u64>,
) -> (World, u64, u64, u64, engine::Event) {
    assert_eq!(live_task(&world, producer.task).requester, tasks::Party::Task(task));
    let branch = change_row(&world, task).branch.clone();
    assert_eq!(change_row(&world, task).base.as_ref(), landing, "change follows its landing recipe");
    let mut head = start;
    for (path, content) in edits {
        head = world.worker_commit(head, path, content);
    }
    world.run_push(producer, &branch, head, 2);
    let base = if let Some(path) = base_edit {
        if let Some(owner) = owner.filter(|_| landing != b"main") {
            let base = world.worker_commit(start, path, b"base moved");
            world.run_push(owner, landing, base, 2);
            base
        } else {
            fake::advance(&mut world.fake, &world.fake_env, b"org/repo", landing, path, b"base moved", 1)
                .expect("main advanced after the producer pushed")
        }
    } else {
        start
    };
    assert_eq!(
        world.external(
            1,
            raw::Op::Write(raw::Write::Status {
                commit: head,
                context: b"build".as_slice().into(),
                state: raw::Check::Pending,
                description: Box::new([]),
                link: Box::new([]),
            })
        ),
        raw::Answer::Done
    );
    if let Some(author) = pull_author {
        assert!(matches!(
            world.external(
                author,
                raw::Op::Write(raw::Write::OpenPull {
                    opens_empty: false,
                    title: b"Small fix".as_slice().into(),
                    body: Box::new([]),
                    head: branch,
                    base: landing.into(),
                })
            ),
            raw::Answer::Created(_)
        ));
    }
    let event = world.protocol.answer(
        CHANNEL,
        producer.task,
        producer.attempt,
        5,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                raised: Box::new([]),
                title: tasks::ChangeTitle::new(b"Small fix".as_slice().into()),
                connector: 0,
                kind: 2,
                resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                words: b"pushed".as_slice().into(),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    (world, task, head, base, event)
}

fn assert_no_update_or_delegate(world: &World, task: u64) {
    let row = change_row(world, task);
    assert_eq!((row.change.updates, row.change.repairs, row.change.resolutions), (0, 0, 0));
    assert!(!world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::Update { .. })));
    let delegates = world
        .store
        .rows
        .values()
        .filter(|record| {
            matches!(record,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row)))
        if row.requester == tasks::Party::Task(task))
        })
        .count();
    assert_eq!(delegates, 1, "only the producer, with no repair or resolution delegate");
}

fn assert_pending_and_stale(world: &mut World, head: u64, base: u64) -> raw::Pull {
    let raw::Answer::Comparison { contains_base, .. } =
        world.external(1, raw::Op::Read(raw::Read::Compare { base, head, page: 1, limit: 10 }))
    else {
        panic!("fake compares the producer's head with the advanced base")
    };
    assert!(!contains_base, "the producer's head never took main's new tip");
    let raw::Answer::Pull(pull) = world.external(1, raw::Op::Read(raw::Read::Pull { number: 1 })) else {
        panic!("fake pull")
    };
    assert_eq!(pull.commit, head, "the pull keeps exactly the producer's head");
    assert!(
        pull.statuses.iter().any(|status| status.context.as_ref() == b"build" && status.state == raw::Check::Pending)
    );
    pull
}

#[test]
fn a_change_under_rules_asking_neither_merges_at_its_head() {
    let (mut world, task, head, base) = pushed_change(false);
    for _ in 0..STEPS {
        world.tick();
        if matches!(change_row(&world, task).change.state, change_step::State::Landed { .. }) {
            break;
        }
    }
    assert!(matches!(change_row(&world, task).change.state, change_step::State::Landed { .. }));
    assert_eq!(world.merges, 1);
    assert!(world.writes.iter().any(|write| matches!(write,
        skein_forge::api::Write::Merge { head: merged, .. } if *merged == translate::commit(head))));
    assert_no_update_or_delegate(&world, task);
    let pull = assert_pending_and_stale(&mut world, head, base);
    assert!(pull.merged.is_some());
    world.close();
}

/// temper/docs/design/domain/forge/change/repairs.md: a conflict under rules asking no update delegates resolution at the observed base.
#[test]
fn a_conflict_under_rules_asking_neither_delegates_resolution() {
    let (mut world, task, head, base) = pushed_change(true);
    // A persistent conflict is decided after the shipped mergeability window,
    // with the world's twenty-second durable round trip left for resolution.
    let deadline =
        world.env.now.saturating_add(world.env.limits.forge.client.settle).saturating_add(Duration::from_secs(20));
    while world.env.now <= deadline {
        world.tick();
        if matches!(change_row(&world, task).delegate, Some((_, change_step::Delegate::Resolve { .. }))) {
            break;
        }
    }
    let resolution = super::delegates::fixtures::next_delegate(&mut world);
    let row = change_row(&world, task);
    let expected_base = translate::commit(base);
    assert_eq!(row.change.state, change_step::State::Resolving { requested: true, base: expected_base });
    assert_eq!(row.delegate, Some((resolution.task, change_step::Delegate::Resolve { base: expected_base })));
    assert_eq!(live_task(&world, resolution.task).requester, tasks::Party::Task(task));
    assert_eq!((row.change.updates, row.change.repairs, row.change.resolutions), (0, 0, 1));
    assert!(!world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::Update { .. })));
    assert_eq!(world.merges, 0);
    let pull = assert_pending_and_stale(&mut world, head, base);
    assert!(!pull.checking, "the forge has settled mergeability");
    assert!(!pull.mergeable);
    assert!(pull.merged.is_none());
    world.close();
}

/// temper/docs/design/domain/forge/change/repairs.md: a conflict past the resolution bound holds under every rule.
#[test]
fn a_conflict_under_rules_asking_neither_says_why_it_holds() {
    let (mut world, task, head, base) = pushed_change_with_resolutions(true, Some(0));
    // A persistent conflict is decided after the shipped mergeability window,
    // with the world's twenty-second durable round trip left for resolution.
    let deadline =
        world.env.now.saturating_add(world.env.limits.forge.client.settle).saturating_add(Duration::from_secs(20));
    while world.env.now <= deadline {
        world.tick();
        if matches!(live_task(&world, task).phase, tasks::Phase::Held { .. }) {
            break;
        }
    }
    assert!(
        matches!(live_task(&world, task).phase, tasks::Phase::Held { why: tasks::Hold::Procedure, .. }),
        "phase: {:?}; change: {:?}",
        live_task(&world, task).phase,
        change_row(&world, task)
    );
    assert!(matches!(
        change_row(&world, task).change.state,
        change_step::State::Held { hold: change_step::Hold { cause: change_step::Cause::Resolutions, .. }, .. }
    ));
    let tasks::Phase::Held { source, .. } = &live_task(&world, task).phase else { panic!("resolution hold") };
    let tasks::HoldSource::Account { words, .. } = source.as_ref().expect("resolution bound account").as_ref() else {
        panic!("resolution hold account")
    };
    assert!(contains(words, b"its conflict resolution allowance is spent"));
    assert!(contains(words, b"0 of 0 taken"));
    assert!(contains(words, format!("task release {task} --hold").as_bytes()));
    assert!(!contains(words, b"landing rule"), "no landing-rule exception");
    assert_no_update_or_delegate(&world, task);
    assert_eq!(world.merges, 0);
    let pull = assert_pending_and_stale(&mut world, head, base);
    assert!(!pull.checking, "the forge has settled mergeability");
    assert!(!pull.mergeable);
    assert!(pull.merged.is_none());
    world.close();
}
