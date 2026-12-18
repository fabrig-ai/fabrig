//! Changes follow their landing branch's rules (temper/docs/design/domain/forge/change/README.md, 2, and temper/docs/design/domain/forge/change/gates.md, 2).
use super::*;
use temper_engine_domain_forge_change as change_step;

const CHANNEL: Token = Token::new(7);
const STEPS: u32 = 200;

pub(crate) fn change_row(world: &World, task: u64) -> forge_top::ChangeRow {
    world.store.change(task).expect("durable change")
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
