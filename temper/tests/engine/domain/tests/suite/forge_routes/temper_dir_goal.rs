//! The goal half of the landing check over the fake forge (domain/forge/goal-plan.md, 5).
use super::goal_branch::{branch_tip, forge_hold};
use super::light_rules::{change_row, pushed_path_change_with_base_edit};
use super::prepared_landing::{self as prepared, goal, goal_after, head_worker, landed, made, next_job, restart};
use super::*;
use skein_forge::api::Read;
use temper_engine_domain_forge_change::{self as change, State};

const STEPS: u32 = 1000;
const PRIVATE: &[u8] = b".goal/private.md";
const SHARED: &[u8] = b".goal/shared.md";

fn push_main(world: &mut World, path: &[u8], content: &[u8]) -> u64 {
    let previous = branch_tip(world, b"main");
    let head = world.worker_commit(previous, path, content);
    assert_eq!(
        world.external(
            1,
            raw::Op::Git(raw::Git::Push { branch: b"main".as_slice().into(), commit: head, expected: Some(previous) })
        ),
        raw::Answer::Pushed(raw::Pushed::Pushed)
    );
    head
}

fn file(world: &mut World, commit: u64, path: &[u8]) -> raw::Answer {
    world.external(1, raw::Op::Read(raw::Read::File { commit, path: path.into() }))
}

fn contents(world: &mut World, commit: u64, path: &[u8], expected: &[u8]) {
    assert!(matches!(file(world, commit, path), raw::Answer::File(bytes) if bytes.as_ref() == expected));
}

fn without_private_plan(world: &mut World, commit: u64) {
    let raw::Answer::Tree(files) = world.external(1, raw::Op::Read(raw::Read::Tree { commit })) else {
        panic!("landed tree")
    };
    assert!(!files.iter().any(|file| file.path.as_ref() == PRIVATE));
}

fn goal_reads(world: &World) -> Vec<skein_forge::api::Commit> {
    world
        .forge_reads
        .as_ref()
        .expect("recorded forge reads")
        .iter()
        .filter_map(|(_, read)| match read {
            Read::File { head, path, .. } if path.as_ref() == b".goal" => Some(*head),
            _ => None,
        })
        .collect()
}

fn whole_landing(world: &mut World, goal: &engine::Assignment, branch: &[u8], project_plan: bool) -> u64 {
    let answer = if project_plan {
        goal_landing::mine(world, goal, 93, br#"{"words":"Land the goal whole","branch":"mine"}"#)
            .expect("project's held branch")
    } else {
        // The check covers held-branch landings admitted before the route
        // made every new branch:mine landing of a goal-owned plan prepared.
        let mut delegate = prepared::head_delegate(world, goal, branch);
        let mut parameters = delegate.spec.parameters.into_vec();
        parameters.retain(|parameter| {
            !matches!(parameter, tasks::Parameter::Bytes { name: forge_top::routing::PREPARED_SOURCE, .. })
        });
        parameters.push(tasks::Parameter::Bytes { name: 3, value: branch.into() });
        parameters.push(tasks::Parameter::Number { name: 11, value: 1 });
        delegate.spec.parameters = parameters.into_boxed_slice();
        world.scripted_call(goal, 93, engine::Tool::Delegate { batch: Box::new([delegate]) })
    };
    let engine::CallAnswer::Delegated(tasks) = answer else { panic!("whole landing refused: {answer:?}") };
    tasks[0].task
}

fn short(at: u64) -> String {
    std::str::from_utf8(&forge_top::commit_text(&translate::commit(at))[..12]).expect("commit hex").to_owned()
}

#[test]
fn a_goal_owned_plan_ends_a_whole_landing_but_a_project_plan_lands() {
    for project_plan in [false, true] {
        let (mut world, goal, branch) =
            goal_after(false, false, (!project_plan).then_some(forge_top::DotGoal::Goal), |world| {
                if project_plan {
                    push_main(world, SHARED, b"project plan");
                }
            });
        let ownership = if project_plan { forge_top::DotGoal::Documents } else { forge_top::DotGoal::Goal };
        assert_eq!(forge_hold(&world, &branch).expect("goal branch hold").dot_goal, ownership);
        let base = branch_tip(&mut world, b"main");
        let tip = world.run_push_edit(&goal, &branch, PRIVATE, b"proposed plan", 1);
        world.forge_reads = Some(Vec::new());
        let task = whole_landing(&mut world, &goal, &branch, project_plan);
        if project_plan {
            landed(&mut world, task);
            let main = branch_tip(&mut world, b"main");
            contents(&mut world, main, PRIVATE, b"proposed plan");
            assert_eq!(goal_reads(&world), Vec::<skein_forge::api::Commit>::new());
        } else {
            for _ in 0..STEPS {
                if goal_landing::ended(&world, task).is_some() {
                    break;
                }
                world.tick();
            }
            let result = &goal_landing::ended(&world, task).expect("change ends without landing").phase;
            let words = format!(
                "the goal's branch at {} holds .goal/, which a landing of the branch itself would land: its landing is made again, by a prepared head.",
                short(tip)
            );
            assert!(
                matches!(result, tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::NoChange { words: found })) if found.as_ref() == words.as_bytes())
            );
            assert_eq!(world.merges, 0);
            assert_eq!(change_row(&world, task).change.repairs, 0);
            assert_eq!(branch_tip(&mut world, b"main"), base);
            contents(&mut world, tip, PRIVATE, b"proposed plan");
            assert_eq!(goal_reads(&world), [translate::commit(tip), translate::commit(base)]);
        }
        world.close();
    }
}

#[test]
fn a_direct_change_lands_dot_goal_as_ordinary_content() {
    let mut world = World::configured(true, true);
    world.forge_reads = Some(Vec::new());
    let (mut world, task, _, _) = pushed_path_change_with_base_edit(world, b"main", &[(PRIVATE, b"ordinary")], None);
    landed(&mut world, task);
    let main = branch_tip(&mut world, b"main");
    contents(&mut world, main, PRIVATE, b"ordinary");
    assert_eq!(goal_reads(&world), Vec::<skein_forge::api::Commit>::new());
    world.close();
}

fn head_with_plan(
    world: &mut World,
    job: &host::JobAssignment,
    own: &[u8],
    before: u64,
    merging: Option<u64>,
    shared: &[u8],
) -> u64 {
    assert_eq!(job.kind.0, temper_engine_domain_forge::HEAD_KIND);
    let files = Box::new([raw::File { path: SHARED.into(), content: shared.into() }]);
    let head = fake::commit_tree(&mut world.fake, &world.fake_env.limits, Some(before), merging, files, b"prepared")
        .expect("prepared tree");
    world.job_push(Token::new(7), job, own, head, 1);
    prepared::ended(world, job);
    head
}

#[test]
fn a_prepared_goal_base_hold_and_its_release_survive_restart_and_a_later_tip() {
    let (mut world, goal, source) = goal(false, false);
    let tip = world.run_push_edit(&goal, &source, PRIVATE, b"private plan", 1);
    let base = push_main(&mut world, SHARED, b"initial base plan");
    let task = made(&mut world, &goal, &source, None);
    head_worker(&mut world, false, false);
    let job = next_job(&mut world);
    let own = change_row(&world, task).branch;
    let head = head_with_plan(&mut world, &job, &own, tip, None, b"initial base plan");
    for _ in 0..STEPS {
        if matches!(live_task(&world, task).phase, tasks::Phase::Held { .. }) && world.store.pending.is_empty() {
            break;
        }
        world.tick();
    }
    let words = format!(
        "the base's tip at {} holds .goal/, which goal {}'s branch did not start from: the goal's plan stays on its branch, and its landing keeps the base's .goal/. Release it to land so.",
        short(base),
        goal.task
    );
    let stopped = change_row(&world, task);
    assert!(
        matches!(stopped.change.state, State::Held { hold, .. } if hold.cause == change::Cause::GoalBase && hold.words.as_ref() == words.as_bytes())
    );
    let tasks::Phase::Held { source: Some(account), .. } = &live_task(&world, task).phase else { panic!("task held") };
    assert!(
        matches!(account.as_ref(), tasks::HoldSource::Account { words: found, .. } if found.as_ref() == words.as_bytes())
    );
    assert!(!stopped.goal_base_released);
    assert_eq!(world.merges, 0);

    let next_base = push_main(&mut world, SHARED, b"current base plan");
    let revision = live_task(&world, task).revisions.hold;
    let released = world.scripted_call(&goal, 94, engine::Tool::Release { target: task, revision, again: None });
    assert!(matches!(released, engine::CallAnswer::Revised { .. }), "{released:?}");
    for _ in 0..STEPS {
        if change_row(&world, task).goal_base_released && world.store.pending.is_empty() {
            break;
        }
        world.tick();
    }
    assert!(change_row(&world, task).goal_base_released);
    world.forge_reads = Some(Vec::new());
    restart(&mut world);
    head_worker(&mut world, false, false);
    let again = next_job(&mut world);
    assert_eq!(change_row(&world, task).prepared_base, Some(translate::commit(next_base)));
    let final_head = head_with_plan(&mut world, &again, &own, head, Some(tip), b"current base plan");
    let row = landed(&mut world, task);
    assert!(row.goal_base_released);
    assert_eq!(row.result.head, Some(translate::commit(final_head)));
    let probes = goal_reads(&world);
    assert!(probes.contains(&translate::commit(final_head)));
    assert!(probes.contains(&translate::commit(next_base)));
    assert_eq!(row.change.repairs, 0);
    let main = branch_tip(&mut world, b"main");
    contents(&mut world, main, SHARED, b"current base plan");
    without_private_plan(&mut world, main);
    // The landed result can precede the plan readback. Take the world's restart cut after both settle.
    let key = Key::Forge(forge_top::Key::KeptDocuments { work: goal.task });
    let plan_kept = |world: &World| {
        matches!(world.store.rows.get(&key), Some(Record::Forge { row })
            if matches!(row.as_ref(), forge_top::Stored::KeptDocuments(forge_top::KeptDocuments { state: forge_top::KeptState::Kept { .. }, .. })))
    };
    for _ in 0..STEPS {
        if plan_kept(&world) {
            break;
        }
        world.tick();
    }
    assert!(plan_kept(&world));
    // Observe the source without competing with the recovering engine for a forge call slot.
    assert_eq!(
        world.fake.inspect(&world.fake_env.limits, b"org/repo", &raw::Read::File { commit: tip, path: PRIVATE.into() }),
        Ok(raw::Answer::File(b"private plan".as_slice().into())),
    );
    world.close();
}

#[test]
fn a_goal_turn_checks_its_member_but_keeps_a_plan_from_a_later_base() {
    let (mut world, goal, source) = goal(true, false);
    let base = branch_tip(&mut world, b"main");
    let tip = world.run_push_edit(&goal, &source, PRIVATE, b"private plan", 1);
    world.forge_reads = Some(Vec::new());
    let task = made(&mut world, &goal, &source, None);
    head_worker(&mut world, true, false);
    let job = next_job(&mut world);
    let own = change_row(&world, task).branch;
    let head = prepared::initial_head(&mut world, &job, &own, tip);
    world.manual_prepare_jobs();
    prepared::ended(&mut world, &job);
    for _ in 0..STEPS {
        if !world.jobs.is_empty() {
            break;
        }
        world.tick();
    }
    let [prepare] = world.jobs.as_slice() else {
        panic!("turn not formed: {:?}", change_row(&world, task).change.state)
    };
    assert_eq!(prepare.kind.0, 1);
    assert_eq!(goal_reads(&world), [translate::commit(head), translate::commit(base)]);
    push_main(&mut world, SHARED, b"late base plan");
    world.automatic_prepare_jobs();
    let row = landed(&mut world, task);
    assert!(!row.goal_base_released);
    // The separate plan record can read the source after landing; the
    // candidate check must not probe the candidate or its later base.
    let reads = goal_reads(&world);
    assert_eq!(&reads[..2], &[translate::commit(head), translate::commit(base)]);
    assert!(reads[2..].iter().all(|at| *at == translate::commit(tip)));
    let main = branch_tip(&mut world, b"main");
    contents(&mut world, main, SHARED, b"late base plan");
    without_private_plan(&mut world, main);
    world.close();
}
