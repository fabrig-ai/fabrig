use jig_domain_contract as contract;
use skein_lib::{Token, Wall};
use temper_engine_domain_forge as top;
use temper_engine_domain_forge_change as change;
use temper_engine_domain_forge_issues as issues;
use temper_engine_forge_world::changes::{
    branch_name, change_row, change_step, change_step_merge_job, change_step_task, change_step_with_release,
    reviewed_change,
};
use temper_engine_forge_world::{REPO, World, translate};

#[test]
fn goal_landing_above_compare_limits_lands_up_to_date() {
    // Names fit even where files, contents and histories exceeded the whole comparison.
    let (commits, files, content, rows, bytes, fits) = (17, 33, 2049, 32, 2660, true);
    for restart in [false, true] {
        let mut world = World::with_goal_room(277, rows, bytes);
        prepare_goal_history(&mut world, commits, files, content);
        let base = world.branch(b"main");
        let goal = world.branch(b"temper/g");
        assert_eq!(world.comparison_fits(base, goal), fits, "independent bound");
        let head = translate::commit(goal);
        queue_goal_landing(&mut world, head);
        if restart {
            world.restart();
        }
        let landed = finish_goal_landing(&mut world, head, 1);
        assert_eq!(
            landed,
            Some(translate::commit(world.branch(b"main"))),
            "goal must land with up-to-date required; commits={commits}, files={files}, content={content}, restart={restart}"
        );
        assert_ne!(world.branch(b"main"), base);
        let skein_fake_forge_domain::api::Answer::File(landed) =
            world.inspect(&skein_fake_forge_domain::api::Read::File {
                commit: world.branch(b"main"),
                path: b"f000".as_slice().into(),
            })
        else {
            panic!("landed file")
        };
        assert_eq!(landed.as_ref(), vec![b'x'; content]);
    }
}

fn prepare_goal_history(world: &mut World, commits: u32, files: u32, content: usize) {
    world.adopt();
    world.produce_on(b"temper/g", b"main");
    let tree: Box<[_]> = (0..files)
        .map(|i| skein_fake_forge_domain::api::File {
            path: format!("f{i:03}").into_bytes().into(),
            content: vec![b'x'; content].into(),
        })
        .collect();
    for _ in 1..commits {
        world.push_tree_with_landing_file(b"temper/g", tree.clone());
    }
}

fn finish_goal_landing(
    world: &mut World,
    head: skein_forge::api::Commit,
    first: u64,
) -> Option<skein_forge::api::Commit> {
    let verdict = Box::new([change::GateReport { revision: 0, number: 9, head, status: change::Status::Passed }]);
    for entry in first..first + 12 {
        if let change::Decision::Finish { merge } = change_step(world, entry, change::Status::Passed, verdict.clone()) {
            return Some(merge);
        }
    }
    None
}

#[test]
fn goal_landing_updates_a_moved_base_with_a_fresh_ancestry_range() {
    let mut world = World::with_goal_room(278, 16, 4096);
    prepare_goal_history(&mut world, 17, 1, 1);
    let old_head = translate::commit(world.branch(b"temper/g"));
    queue_goal_landing(&mut world, old_head);
    world.push_file(b"main", b"base", b"moved");
    let base = translate::commit(world.branch(b"main"));
    assert!(world.comparison_fits(world.branch(b"main"), world.branch(b"temper/g")));
    let gates =
        Box::new([change::GateReport { revision: 0, number: 9, head: old_head, status: change::Status::Passed }]);
    assert_eq!(
        change_step(&mut world, 1, change::Status::Passed, gates),
        change::Decision::Effect(change::Effect::Update { base, head: old_head })
    );
    let head = translate::commit(world.branch(b"temper/g"));
    assert_ne!(head, old_head);
    world.restart();
    assert_eq!(finish_goal_landing(&mut world, old_head, 2), Some(translate::commit(world.branch(b"main"))));
    let calls = world.take_calls();
    for before in [old_head, head] {
        assert!(calls.contains(&skein_forge::api::Op::Read(skein_forge::api::Read::Commits {
            before,
            after: base,
            page: 1
        })));
    }
    assert_eq!(world.writes(), 2, "one update, one merge");
}

#[test]
fn a_first_change_behind_its_base_takes_it_or_goes_to_its_merge_job() {
    use skein_forge::api::{Error, Op, Read};
    let mut failures = Vec::new();
    for (name, moves, ancestry, conflict) in [
        ("one_page", 1, None, false),
        ("past_a_page", 17, None, false),
        ("too_large", 1, Some(Err(Error::TooLarge(skein_forge::api::Excess::unnamed()))), false),
        ("one_page_in_conflict", 1, None, true),
        ("past_a_page_in_conflict", 17, None, true),
        ("too_large_in_conflict", 1, Some(Err(Error::TooLarge(skein_forge::api::Excess::unnamed()))), true),
    ] {
        let mut world = World::with_goal_room(280, 16, 4096);
        prepare_goal_history(&mut world, 2, 1, 1);
        let old_head = world.branch(b"temper/g");
        let head = translate::commit(old_head);
        queue_goal_landing(&mut world, head);
        for moved in 1..=moves {
            let path = if conflict && moved == moves { b"f000".as_slice() } else { b"base".as_slice() };
            world.push_file(b"main", path, b"moved");
        }
        let tip = world.branch(b"main");
        let base = translate::commit(tip);
        if moves > 16 {
            let skein_fake_forge_domain::api::Answer::Commits { commits } =
                world.inspect(&skein_fake_forge_domain::api::Read::Commits { before: old_head, after: tip })
            else {
                panic!("{name}: ancestry range")
            };
            assert!(commits.len() > 16, "{name}: range exceeds the world's page");
        }
        world.take_calls();
        world.script_ancestry(ancestry);
        let gates = Box::new([change::GateReport { revision: 0, number: 9, head, status: change::Status::Passed }]);
        let decision = change_step_merge_job(&mut world, 1, change::Status::Passed, gates);
        world.script_ancestry(None);
        assert!(world.take_calls().contains(&Op::Read(Read::Commits { before: head, after: base, page: 1 })), "{name}");
        if decision != change::Decision::Effect(change::Effect::Update { base, head }) {
            failures.push(format!("{name}: expected Update, got {decision:?}"));
            continue;
        }
        if conflict {
            assert_eq!(translate::commit(world.branch(b"temper/g")), head, "{name}: conflict leaves head unmoved");
            assert_eq!(
                change_step_merge_job(&mut world, 2, change::Status::Passed, Box::new([])),
                change::Decision::Delegate(change::Delegate::Merge { base, from: Some(head) }),
                "{name}"
            );
            world.event(top::Event::Delegated {
                task: 51,
                child: 52,
                kind: change::Delegate::Merge { base, from: Some(head) },
                close_at: None,
                recipe: None,
            });
            assert_eq!(
                change_step_merge_job(&mut world, 3, change::Status::Passed, Box::new([])),
                change::Decision::Delegate(change::Delegate::Resolve { base }),
                "{name}: completed merge job leaves the head unmoved"
            );
        } else {
            assert_ne!(translate::commit(world.branch(b"temper/g")), head, "{name}: updated head");
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn an_updating_first_keeps_its_turn_then_wakes_the_next_to_land() {
    let (mut world, head) = reviewed_change(true, change::Freshness::Clean);
    world.event(top::Event::Priority { task: 51, priority: 9 });
    world.push_file(b"main", b"base", b"base moved");
    let gates = Box::new([change::GateReport { revision: 0, number: 9, head, status: change::Status::Passed }]);
    let (decision, update) = uncommitted_queue_step(&mut world, 51, 1, gates.clone());
    assert!(matches!(decision, change::Decision::Effect(change::Effect::Update { .. })));
    assert!(queue_change(&world, 51).change.owns_turn);

    world.produce_file(b"temper/52", b"second", b"second change");
    world.status(b"temper/52", skein_fake_forge_domain::api::Check::Passed);
    let pull = world.open_pull(b"temper/52", b"main");
    let second_head = translate::commit(world.branch(b"temper/52"));
    let mut second = change_row();
    second.task = 52;
    second.change.task = 52;
    second.priority = 1;
    second.branch = b"temper/52".as_slice().into();
    second.pull = Some(pull);
    second.change.last_head = Some(second_head);
    second.change.ready_since = Some(world.wall());
    second.change.state = change::State::Queued { head: second_head, ready_since: world.wall() };
    world.event(top::Event::Change { row: second });
    assert_second_waits(&mut world, 2);
    assert_eq!(world.writes(), 0, "the update is still uncommitted");

    world.event(top::Event::Committed { entry: update.unwrap() });
    world.run_for(1);
    let updated = translate::commit(world.branch(b"temper/51"));
    assert_ne!(updated, head);
    world.status(b"temper/51", skein_fake_forge_domain::api::Check::Pending);
    assert!(matches!(change_step(&mut world, 3, change::Status::Passed, gates.clone()), change::Decision::Wait { .. }));
    assert!(queue_change(&world, 51).change.owns_turn, "CI at the updated head keeps the turn");
    assert_second_waits(&mut world, 4);
    world.status(b"temper/51", skein_fake_forge_domain::api::Check::Passed);
    assert_eq!(change_step(&mut world, 5, change::Status::Passed, gates.clone()), change::Decision::Ready);
    assert_second_waits(&mut world, 6);
    let (decision, merge) = uncommitted_queue_step(&mut world, 51, 7, gates);
    assert!(matches!(decision, change::Decision::Effect(change::Effect::Merge { head, .. }) if head == updated));
    assert_second_waits(&mut world, 8);

    world.take_seen();
    world.event(top::Event::Committed { entry: merge.unwrap() });
    world.run_for(1);
    assert!(
        world.seen().iter().any(|event| matches!(event, top::Request::WakeProcedure { task: 52 })),
        "the merge itself wakes the next, without another step of either change"
    );
    assert!(!queue_change(&world, 51).change.owns_turn);
    // The world's task scheduler consumes that wake, not a timer or a forge hint.
    assert!(matches!(
        change_step_task(&mut world, 52, 9, change::Status::Passed, Box::new([]), false, false),
        change::Decision::Effect(change::Effect::Update { .. })
    ));
    assert!(queue_change(&world, 52).change.owns_turn);
    world.status(b"temper/52", skein_fake_forge_domain::api::Check::Passed);
    let mut finished = false;
    for entry in 10..18 {
        if matches!(
            change_step_task(&mut world, 52, entry, change::Status::Passed, Box::new([]), false, false),
            change::Decision::Finish { .. }
        ) {
            finished = true;
            break;
        }
    }
    assert!(finished, "the second lands on its own turn");
    assert_eq!(world.writes(), 4, "two updates and two merges; no repeated reviews");
}

fn queue_change(world: &World, task: u64) -> &top::ChangeHot {
    let Some(top::Stored::ChangeHot(row)) = world.stored().get(&top::Key::ChangeHot(task)) else {
        panic!("change {task}")
    };
    row
}

fn assert_second_waits(world: &mut World, entry: u64) {
    assert_eq!(
        change_step_task(world, 52, entry, change::Status::Passed, Box::new([]), false, false),
        change::Decision::Wait { until: None }
    );
    let row = queue_change(world, 52);
    assert!(matches!(row.change.state, change::State::Queued { .. }));
    assert!(!row.change.owns_turn);
}

fn uncommitted_queue_step(
    world: &mut World,
    task: u64,
    entry: u64,
    gates: Box<[change::GateReport]>,
) -> (change::Decision, Option<u64>) {
    world.take_seen();
    world.event(top::Event::StepChange {
        task,
        entry,
        heard: change::Heard {
            delegate_running: false,
            flake: false,
            no_test: false,
            delegate_live: false,
            review_request: None,
            closer_waiting: false,
            start_conflict: None,
            lacking: None,
            spend: None,
            delegate: change::Status::Passed,
            effect: change::EffectResult::None,
            released: false,
            cancelled: false,
        },
        gates,
        queue_repair_active: false,
        kept: false,
        merge_job: false,
        pending: Box::new([]),
    });
    world.run_for(1);
    world
        .seen()
        .iter()
        .find_map(|request| match request {
            top::Request::ChangeDecision { task: decided, decision, entry, .. } if *decided == task => {
                Some((decision.clone(), *entry))
            }
            _ => None,
        })
        .expect("a step decides without committing its effect")
}

#[test]
fn goal_landing_refuses_to_merge_without_complete_ancestry() {
    use skein_forge::api::{Answer, Error};
    for result in
        [Err(Error::Refused), Err(Error::InvalidAnswer), Ok(Answer::Commits { commits: Box::new([]), more: true })]
    {
        let mut world = World::with_goal_room(279, 16, 4096);
        prepare_goal_history(&mut world, 17, 1, 1);
        let base = world.branch(b"main");
        let head = translate::commit(world.branch(b"temper/g"));
        queue_goal_landing(&mut world, head);
        world.script_ancestry(Some(result.clone()));
        let gates = Box::new([change::GateReport { revision: 0, number: 9, head, status: change::Status::Passed }]);
        for entry in 1..3 {
            let decision = change_step(&mut world, entry, change::Status::Passed, gates.clone());
            assert!(matches!(decision, change::Decision::Wait { .. }), "ancestry {result:?}: {decision:?}");
            assert_eq!(world.writes(), 0, "no merge or comparison fallback");
            assert_eq!(world.branch(b"main"), base);
            world.restart();
        }
        world.script_ancestry(None);
        assert_eq!(finish_goal_landing(&mut world, head, 3), Some(translate::commit(world.branch(b"main"))));
    }
}

fn queue_goal_landing(world: &mut World, head: skein_forge::api::Commit) {
    world.status(b"temper/g", skein_fake_forge_domain::api::Check::Passed);
    let pull = world.open_pull(b"temper/g", b"main");
    let mut row = change_row();
    row.branch = b"temper/g".as_slice().into();
    row.pull = Some(pull);
    row.change.last_head = Some(head);
    row.change.owns_turn = true;
    row.change.state = change::State::First { head, ready_since: world.wall() };
    row.change.gates = Box::new([change::Gate {
        number: 9,
        kind: change::GateKind::Agent,
        blocking: true,
        freshness: change::Freshness::Clean,
        eager: false,
    }]);
    world.event(top::Event::Change { row });
}

#[test]
fn a_reused_branch_lands_its_own_pull_after_an_earlier_deployment() {
    const BRANCH: &[u8] = b"temper/1/c3";
    let mut world = World::new(142);
    world.produce_on(BRANCH, b"main");
    world.status(BRANCH, skein_fake_forge_domain::api::Check::Passed);
    let earlier = world.open_pull(BRANCH, b"main");
    let old_merge = world.merge(earlier, BRANCH);
    world.delete_branch(BRANCH);
    world.adopt();
    let mut row = change_row();
    row.branch = BRANCH.into();
    world.event(top::Event::Change { row });
    assert_eq!(
        change_step(&mut world, 1, change::Status::Unknown, Box::new([])),
        change::Decision::Delegate(change::Delegate::Produce)
    );
    world.produce_on(BRANCH, b"main");
    world.push(BRANCH, b"this deployment's change");
    world.status(BRANCH, skein_fake_forge_domain::api::Check::Passed);
    assert_eq!(
        change_step(&mut world, 2, change::Status::Passed, Box::new([])),
        change::Decision::Effect(change::Effect::Open)
    );
    assert_eq!(change_step(&mut world, 3, change::Status::Passed, Box::new([])), change::Decision::Ready);
    let Some(top::Stored::ChangeHot(saved)) = world.stored().get(&top::Key::ChangeHot(51)) else {
        panic!("opening retained")
    };
    let own = saved.pull.expect("own open recorded");
    assert_ne!(own, earlier);
    world.restart();
    world.take_calls();
    let mut landed = None;
    for entry in 4..16 {
        if let change::Decision::Finish { merge } = change_step(&mut world, entry, change::Status::Passed, Box::new([]))
        {
            landed = Some(merge);
            break;
        }
    }
    assert_eq!(landed, Some(translate::commit(world.branch(b"main"))));
    assert_ne!(landed, Some(old_merge));
    let calls = world.take_calls();
    assert!(calls.contains(&skein_forge::api::Op::Read(skein_forge::api::Read::Pull { number: own, ci: false })));
    assert!(!calls.iter().any(|op| matches!(op, skein_forge::api::Op::Read(skein_forge::api::Read::PullFor { .. }))));
}

#[test]
fn a_merge_seen_by_the_base_read_before_the_pull_read_is_not_a_retarget() {
    let mut world = World::new(141);
    world.adopt();
    world.produce(b"temper/51");
    world.status(b"temper/51", skein_fake_forge_domain::api::Check::Passed);
    let pull = world.open_pull(b"temper/51", b"main");
    let head = translate::commit(world.branch(b"temper/51"));
    let mut row = change_row();
    row.pull = Some(pull);
    row.change.state = change::State::Landing { head };
    row.change.last_head = Some(head);
    row.change.since = world.wall();
    row.effect = change::EffectResult::Made;
    world.event(top::Event::Change { row });
    let merge = world.merge_before_pull_read(pull);

    let decision = change_step(&mut world, 100, change::Status::Passed, Box::new([]));
    assert!(matches!(decision, change::Decision::Wait { .. }), "await the merged pull: {decision:?}");
    let Some(top::Stored::ChangeHot(saved)) = world.stored().get(&top::Key::ChangeHot(51)) else {
        panic!("change retained")
    };
    assert_eq!(saved.change.state, change::State::Landing { head });
    let Some(top::Stored::ChangeCold(cold)) = world.stored().get(&top::Key::ChangeCold(51)) else {
        panic!("cold change")
    };
    assert_eq!(cold.base.as_ref(), b"main");

    world.restart();
    assert_eq!(change_step(&mut world, 101, change::Status::Passed, Box::new([])), change::Decision::Finish { merge });
    assert_eq!(world.writes(), 0, "the completed merge is never sent again");
}

#[test]
fn an_existing_repository_is_adopted_after_its_permission_and_collaborators_are_read() {
    let mut world = World::new(3);
    world.adopt();
    let row = world.stored().get(&top::Key::Repository(REPO));
    assert!(row.is_some());
    let mut adopted = false;
    for event in world.seen() {
        if let top::Request::Adopted { result: Ok(value), .. } = event {
            assert_eq!(value.repository.project, 5);
            assert!(!value.collaborators.is_empty());
            adopted = true;
        }
    }
    assert!(adopted);
    assert_eq!(world.writes(), 0);
}

#[test]
fn a_repository_with_another_deployments_branch_prefix_is_refused() {
    let mut world = World::with_branches(4, 222);
    world.preload_branches(220);
    world.produce(b"temper/other");
    world.adopt();
    assert!(
        world.seen().iter().any(|request| matches!(
            request,
            top::Request::Adopted { result: Err(skein_forge::api::Error::Refused), .. }
        ))
    );
    assert!(world.stored().get(&top::Key::Repository(REPO)).is_none());
}

#[test]
fn a_later_adoption_accepts_unrecorded_branches_under_its_prefix() {
    let mut world = World::new(4);
    world.adopt();
    world.produce(b"temper/unrecorded");
    let name = top::Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: top::What::Branch(Box::new([Box::from(&b"temper"[..]), Box::from(&b"unrecorded"[..])])),
    };
    assert!(!world.stored().contains_key(&top::Key::BranchHead(name)));
    drop(world.take_seen());
    world.adopt();
    assert!(world.seen().iter().any(|request| matches!(request, top::Request::Adopted { result: Ok(_), .. })));
    assert!(!world.seen().iter().any(|request| matches!(request, top::Request::Adopted { result: Err(_), .. })));
}

#[test]
fn a_context_repository_cannot_receive_a_write() {
    let mut world = World::new(5);
    world.adopt_as(top::Role::Context);
    world.event(top::Event::Enqueue {
        entry: skein_forge_client::Entry {
            number: 1,
            task: 9,
            repository: REPO,
            effect: skein_forge_client::Effect {
                write: skein_forge::api::Write::CreateIssue {
                    key: Box::from(&b"context"[..]),
                    title: Box::from(&b"No"[..]),
                    body: Box::from(&b"write"[..]),
                },
                condition: skein_forge_client::Condition::None,
            },
            start: None,
            attempt: None,
            failures: 0,
            queued: false,
        },
    });
    world.event(top::Event::Committed { entry: 1 });
    world.run_for(2);
    assert!(world.seen().iter().any(|request| matches!(request, top::Request::Refused { task: 9 })));
    assert_eq!(world.writes(), 0);
}

#[test]
fn a_permission_refusal_rereads_capabilities_and_narrows_later_writes() {
    let mut world = World::new(5);
    world.adopt();
    world.permission(skein_fake_forge_domain::api::Permission::Read);
    let entry = skein_forge_client::Entry {
        number: 1,
        task: 9,
        repository: REPO,
        effect: skein_forge_client::Effect {
            write: skein_forge::api::Write::Status {
                commit: translate::commit(1),
                context: Box::from(&b"build"[..]),
                check: skein_forge::api::Check::Passed,
                description: Box::new([]),
                link: Box::new([]),
            },
            condition: skein_forge_client::Condition::None,
        },
        start: None,
        attempt: None,
        failures: 0,
        queued: false,
    };
    world.event(top::Event::Enqueue { entry: entry.clone() });
    world.event(top::Event::Committed { entry: 1 });
    world.run_for(5);
    assert!(world.seen().iter().any(|request| matches!(
        request,
        top::Request::Outcome { outcome: skein_forge_client::Outcome::Failed(skein_forge::api::Error::Forbidden), .. }
    )));
    let Some(top::Stored::Repository(repository)) = world.stored().get(&top::Key::Repository(REPO)) else {
        panic!("repository");
    };
    assert!(repository.kinds.read);
    assert!(!repository.kinds.issue && !repository.kinds.push && !repository.kinds.land);
    let before = world.calls();
    world.event(top::Event::Enqueue { entry: skein_forge_client::Entry { number: 2, ..entry } });
    world.run_for(1);
    assert_eq!(world.calls(), before, "later writes are refused before any provider call");
    assert!(world.seen().iter().any(|request| matches!(request, top::Request::Refused { task: 9 })));
}

#[test]
fn a_brief_section_refuses_a_head_that_moved_before_its_gather() {
    let mut world = World::new(84);
    world.adopt();
    let mut row = change_row();
    row.pull = Some(17);
    row.change.last_head = Some([1; 32]);
    world.event(top::Event::Change { row });
    world.take_seen();
    let before = world.calls();
    let owner = Token::new(93);
    world.event(top::Event::GatherBrief {
        owner,
        source: top::BriefSource::Reviews {
            item: top::BriefItem { repository: REPO.repository, number: 17 },
            head: top::BriefCommit([2; 32]),
        },
        parts: 1,
        bytes: 128,
        max_job_bytes: 0,
    });
    assert!(world.seen().contains(&top::Request::BriefReady {
        owner,
        read: top::BriefRead::Failed(top::BriefUnread {
            fate: top::BriefFate::Capacity,
            words: Box::from(b"the change's head moved".as_slice())
        })
    }));
    assert_eq!(world.calls(), before, "a stale pinned section does not read the provider");
    let section = Token::new(94);
    world.event(top::Event::GatherBriefHeld {
        section,
        source: top::BriefSource::Reviews {
            item: top::BriefItem { repository: REPO.repository, number: 17 },
            head: top::BriefCommit([2; 32]),
        },
        parts: 1,
        bytes: 128,
        max_job_bytes: 0,
    });
    assert!(world.seen().contains(&top::Request::BriefSized {
        section,
        size: Err(top::BriefUnread {
            fate: top::BriefFate::Capacity,
            words: Box::from(b"the change's head moved".as_slice())
        })
    }));
    assert_eq!(world.calls(), before, "a stale held section does not read the provider");
}

#[test]
fn a_forge_brief_section_stays_with_its_connector_until_taken() {
    let mut world = World::new(85);
    world.adopt();
    world.produce(b"temper/51");
    let pull = world.open_pull(b"temper/51", b"main");
    let head = translate::commit(world.branch(b"temper/51"));
    let mut row = change_row();
    row.pull = Some(pull);
    row.change.last_head = Some(head);
    world.event(top::Event::Change { row });
    assert!(world.stored().get(&top::Key::ChangeHot(51)).is_some(), "change registered: {:?}", world.seen());
    world.take_seen();
    let section = Token::new(94);
    world.event(top::Event::GatherBriefHeld {
        section,
        source: top::BriefSource::Pull {
            item: top::BriefItem { repository: REPO.repository, number: pull },
            head: top::BriefCommit(head),
        },
        parts: 1,
        bytes: 512,
        max_job_bytes: 0,
    });
    assert!(world.seen().is_empty(), "gather startup: {:?}", world.seen());
    world.run_for(5);
    let size = world
        .seen()
        .iter()
        .find_map(|request| {
            if let top::Request::BriefSized { section: found, size } = request {
                if *found == section { size.clone().ok() } else { None }
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("connector kept the gathered words: {:?}", world.seen()));
    assert!(size > 40);
    world.take_seen();
    world.event(top::Event::CutBrief { section, bytes: 40 });
    let cut = world
        .seen()
        .iter()
        .find_map(|request| {
            if let top::Request::BriefSized { section: found, size } = request {
                if *found == section { size.clone().ok() } else { None }
            } else {
                None
            }
        })
        .expect("connector cut its retained words");
    assert!(cut <= 40);
    world.take_seen();
    world.event(top::Event::TakeBrief { section });
    assert!(world.seen().iter().any(|request| matches!(request,
        top::Request::BriefTaken { section: found, bytes: Some(words) }
            if *found == section
                && words.len() == usize::try_from(cut).expect("bounded cut")
                && words.windows(b" bytes cut]".len()).any(|window| window == b" bytes cut]")
    )));
    world.take_seen();
    world.event(top::Event::TakeBrief { section });
    assert_eq!(world.seen(), [top::Request::BriefTaken { section, bytes: None }]);
}

#[test]
fn dropping_a_forge_section_while_it_gathers_releases_its_token() {
    let mut world = World::new(86);
    world.adopt();
    world.produce(b"temper/51");
    let pull = world.open_pull(b"temper/51", b"main");
    let head = translate::commit(world.branch(b"temper/51"));
    let mut row = change_row();
    row.pull = Some(pull);
    row.change.last_head = Some(head);
    world.event(top::Event::Change { row });
    world.take_seen();
    let section = Token::new(95);
    world.event(top::Event::GatherBriefHeld {
        section,
        source: top::BriefSource::Pull {
            item: top::BriefItem { repository: REPO.repository, number: pull },
            head: top::BriefCommit(head),
        },
        parts: 1,
        bytes: 512,
        max_job_bytes: 0,
    });
    world.event(top::Event::DropBrief { section });
    world.run_for(5);
    assert!(
        !world
            .seen()
            .iter()
            .any(|request| matches!(request, top::Request::BriefSized { section: found, .. } if *found == section))
    );
    world.take_seen();
    world.event(top::Event::TakeBrief { section });
    assert_eq!(world.seen(), [top::Request::BriefTaken { section, bytes: None }]);
}

const CHANGE_BRANCH: &[u8] = b"temper/51";

fn repair_push(world: &mut World, repair: u64, content: &[u8]) -> skein_forge::api::Commit {
    world.push_attempt(&branch_name(CHANGE_BRANCH), (repair, 1), CHANGE_BRANCH, b"file", content)
}

#[test]
fn a_review_asking_for_changes_repeats_at_the_repaired_head() {
    let (mut world, head) = reviewed_change(false, change::Freshness::Exact);
    assert_eq!(
        change_step(&mut world, 1, change::Status::Unknown, Box::new([])),
        change::Decision::Delegate(change::Delegate::Gate { number: 9, head })
    );
    assert_eq!(
        change_step(
            &mut world,
            2,
            change::Status::Passed,
            Box::new([change::GateReport { revision: 0, number: 9, head, status: change::Status::Failed }])
        ),
        change::Decision::Delegate(change::Delegate::Repair(change::Repair::Gate(9)))
    );
    let new_head = repair_push(&mut world, 52, b"review repair");
    world.status(b"temper/51", skein_fake_forge_domain::api::Check::Passed);
    assert_eq!(
        change_step(&mut world, 3, change::Status::Passed, Box::new([])),
        change::Decision::Delegate(change::Delegate::Gate { number: 9, head: new_head })
    );
    let verdict =
        Box::new([change::GateReport { revision: 0, number: 9, head: new_head, status: change::Status::Passed }]);
    let mut finished = false;
    for entry in 4..18 {
        if let change::Decision::Finish { .. } = change_step(&mut world, entry, change::Status::Passed, verdict.clone())
        {
            finished = true;
            break;
        }
    }
    assert!(finished);
    assert_eq!(world.writes(), 1);
}

#[test]
fn a_gate_added_while_queued_takes_the_change_out_until_approved() {
    let (mut world, head) = reviewed_change(true, change::Freshness::Exact);
    assert_eq!(
        change_step(&mut world, 1, change::Status::Passed, Box::new([])),
        change::Decision::Delegate(change::Delegate::Gate { number: 9, head })
    );
    assert_eq!(world.writes(), 0);
    let verdict = Box::new([change::GateReport { revision: 0, number: 9, head, status: change::Status::Passed }]);
    let mut finished = false;
    for entry in 2..15 {
        if let change::Decision::Finish { .. } = change_step(&mut world, entry, change::Status::Passed, verdict.clone())
        {
            finished = true;
            break;
        }
    }
    assert!(finished);
    assert_eq!(world.writes(), 1);
}

#[test]
fn a_clean_update_keeps_its_review_and_lands_the_new_head() {
    let (mut world, head) = reviewed_change(true, change::Freshness::Clean);
    world.push_file(b"main", b"other", b"base moved");
    let verdict = Box::new([change::GateReport { revision: 0, number: 9, head, status: change::Status::Passed }]);
    assert!(matches!(
        change_step(&mut world, 1, change::Status::Passed, verdict.clone()),
        change::Decision::Effect(change::Effect::Update { .. })
    ));
    let updated = temper_engine_forge_world::translate::commit(world.branch(b"temper/51"));
    assert_ne!(updated, head);
    let mut finished = false;
    for entry in 2..16 {
        let decided = change_step(&mut world, entry, change::Status::Passed, verdict.clone());
        assert!(!matches!(decided, change::Decision::Delegate(change::Delegate::Gate { .. })));
        if let change::Decision::Finish { .. } = decided {
            finished = true;
            break;
        }
    }
    assert!(finished);
    assert_eq!(world.writes(), 2);
}

#[test]
fn an_exact_head_approval_is_asked_again_after_a_clean_update() {
    let (mut world, head) = reviewed_change(true, change::Freshness::Exact);
    world.push_file(b"main", b"other", b"base moved");
    let verdict = Box::new([change::GateReport { revision: 0, number: 9, head, status: change::Status::Passed }]);
    assert!(matches!(
        change_step(&mut world, 1, change::Status::Passed, verdict.clone()),
        change::Decision::Effect(change::Effect::Update { .. })
    ));
    let updated = temper_engine_forge_world::translate::commit(world.branch(b"temper/51"));
    assert_ne!(updated, head);
    assert_eq!(
        change_step(&mut world, 2, change::Status::Passed, verdict),
        change::Decision::Delegate(change::Delegate::Gate { number: 9, head: updated })
    );
    assert_eq!(world.writes(), 1);
}

#[test]
fn a_conflicting_update_is_resolved_from_a_merge_in_progress() {
    let (mut world, head) = reviewed_change(true, change::Freshness::Clean);
    world.push(b"main", b"conflicting base");
    let verdict = Box::new([change::GateReport { revision: 0, number: 9, head, status: change::Status::Passed }]);
    assert!(matches!(
        change_step(&mut world, 1, change::Status::Passed, verdict),
        change::Decision::Effect(change::Effect::Update { .. })
    ));
    let base = temper_engine_forge_world::translate::commit(world.branch(b"main"));
    assert_eq!(
        change_step(&mut world, 2, change::Status::Passed, Box::new([])),
        change::Decision::Delegate(change::Delegate::Resolve { base })
    );
    assert_eq!(world.writes(), 1);
    let resolved = world.resolve_attempt(&branch_name(CHANGE_BRANCH), (52, 1), CHANGE_BRANCH, b"resolved content");
    world.status(b"temper/51", skein_fake_forge_domain::api::Check::Passed);
    assert_eq!(
        change_step(&mut world, 3, change::Status::Passed, Box::new([])),
        change::Decision::Delegate(change::Delegate::Gate { number: 9, head: resolved })
    );
    let verdict =
        Box::new([change::GateReport { revision: 0, number: 9, head: resolved, status: change::Status::Passed }]);
    let mut finished = false;
    for entry in 4..18 {
        if let change::Decision::Finish { .. } = change_step(&mut world, entry, change::Status::Passed, verdict.clone())
        {
            finished = true;
            break;
        }
    }
    assert!(finished);
    assert_eq!(world.writes(), 2);
}

#[test]
fn a_clean_update_with_broken_ci_is_repaired_as_a_semantic_conflict() {
    let (mut world, head) = reviewed_change(true, change::Freshness::Clean);
    world.push_file(b"main", b"other", b"base moved");
    let verdict = Box::new([change::GateReport { revision: 0, number: 9, head, status: change::Status::Passed }]);
    assert!(matches!(
        change_step(&mut world, 1, change::Status::Passed, verdict.clone()),
        change::Decision::Effect(change::Effect::Update { .. })
    ));
    world.status(b"temper/51", skein_fake_forge_domain::api::Check::Failed);
    assert_eq!(
        change_step(&mut world, 2, change::Status::Passed, verdict),
        change::Decision::Delegate(change::Delegate::Repair(change::Repair::Semantic))
    );
    assert_eq!(world.writes(), 1);
    let repaired = repair_push(&mut world, 52, b"semantic repair");
    world.status(b"temper/51", skein_fake_forge_domain::api::Check::Passed);
    assert_eq!(
        change_step(&mut world, 3, change::Status::Passed, Box::new([])),
        change::Decision::Delegate(change::Delegate::Gate { number: 9, head: repaired })
    );
}

#[test]
fn a_pull_closed_by_someone_else_is_held_then_reopened_on_release() {
    let (mut world, head) = reviewed_change(false, change::Freshness::Exact);
    let pull = match world.stored().get(&top::Key::ChangeHot(51)) {
        Some(top::Stored::ChangeHot(row)) => row.pull.expect("fixture pull"),
        Some(_) | None => panic!("fixture change"),
    };
    let name = top::Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: top::What::Branch(Box::new([Box::from(&b"temper"[..]), Box::from(&b"51"[..])])),
    };
    world.event(top::Event::Hold { entry: 0, task: 51, resource: name.clone(), from: None });
    world.close(pull);
    assert_eq!(
        change_step(&mut world, 1, change::Status::Passed, Box::new([])),
        change::Decision::Hold(change::Cause::PullClosed)
    );
    // The kept pull supplies durable drift evidence on the branch hold.
    let watched = top::Name { forge: REPO.forge, repository: REPO.repository, what: top::What::Pull(pull) };
    world.event(top::Event::Names { task: 51, resources: Box::new([name.clone(), watched]) });
    world.run_for(1);
    assert_eq!(world.writes(), 0);
    let Some(top::Stored::Hold(hold)) = world.stored().get(&top::Key::Hold(name)) else { panic!("held change") };
    assert_eq!(hold.drift.as_ref().expect("closed pull details").change, top::DriftChange::PullClosed { number: pull });
    assert!(hold.drift.as_ref().expect("drift timestamp").at > Wall::EPOCH);
    world.event(top::Event::ReleaseChange { task: 51, release: None });
    assert_eq!(
        change_step_with_release(&mut world, 2, change::Status::Passed, Box::new([]), true),
        change::Decision::Effect(change::Effect::Reopen)
    );
    assert_eq!(world.writes(), 1);
    assert_eq!(
        change_step(&mut world, 3, change::Status::Passed, Box::new([])),
        change::Decision::Delegate(change::Delegate::Gate { number: 9, head })
    );
}

#[test]
fn a_broken_landing_branch_pauses_the_queue_for_one_repair() {
    let (mut world, head) = reviewed_change(true, change::Freshness::Clean);
    world.status(b"main", skein_fake_forge_domain::api::Check::Failed);
    let report = Box::new([change::GateReport { revision: 0, number: 9, head, status: change::Status::Passed }]);
    assert_eq!(change_step(&mut world, 1, change::Status::Passed, report.clone()), change::Decision::QueueRepair);
    assert_eq!(world.writes(), 0);
    world.take_seen();
    world.event(top::Event::StepChange {
        merge_job: false,
        task: 51,
        entry: 2,
        heard: change::Heard {
            delegate_running: false,
            flake: false,
            no_test: false,
            delegate_live: false,
            review_request: None,
            closer_waiting: false,
            start_conflict: None,
            lacking: None,
            spend: None,
            delegate: change::Status::Passed,
            effect: change::EffectResult::None,
            released: false,
            cancelled: false,
        },
        gates: report,
        queue_repair_active: true,
        pending: Box::new([]),
        kept: false,
    });
    world.run_for(1);
    assert!(world.seen().iter().any(|event| matches!(
        event,
        top::Request::ChangeDecision { task: 51, decision: change::Decision::Wait { .. }, .. }
    )));
    assert_eq!(world.writes(), 0);
}

#[test]
fn an_aged_low_priority_change_takes_its_turn_ahead_of_later_work() {
    let mut world = World::new(83);
    world.adopt();
    world.produce(b"temper/51");
    world.produce_file(b"temper/52", b"other", b"second change");
    world.status(b"temper/51", skein_fake_forge_domain::api::Check::Passed);
    world.status(b"temper/52", skein_fake_forge_domain::api::Check::Passed);
    let pull51 = world.open_pull(b"temper/51", b"main");
    let pull52 = world.open_pull(b"temper/52", b"main");
    let head51 = temper_engine_forge_world::translate::commit(world.branch(b"temper/51"));
    let head52 = temper_engine_forge_world::translate::commit(world.branch(b"temper/52"));
    let mut low = change_row();
    low.pull = Some(pull51);
    low.priority = 10;
    low.change.state = change::State::Queued { head: head51, ready_since: Wall::EPOCH };
    low.change.last_head = Some(head51);
    world.event(top::Event::Change { row: low });
    let mut high = change_row();
    high.task = 52;
    high.change.task = 52;
    high.branch = Box::from(&b"temper/52"[..]);
    high.pull = Some(pull52);
    high.priority = 0;
    high.change.state = change::State::Queued { head: head52, ready_since: Wall::from_nanos(100_000_000_000) };
    high.change.last_head = Some(head52);
    high.change.gates = Box::new([change::Gate {
        number: 7,
        kind: change::GateKind::Agent,
        blocking: true,
        freshness: change::Freshness::Clean,
        eager: false,
    }]);
    world.event(top::Event::Change { row: high });
    let review =
        Box::new([change::GateReport { revision: 0, number: 7, head: head52, status: change::Status::Passed }]);
    assert_eq!(
        change_step_task(&mut world, 52, 1, change::Status::Passed, review.clone(), false, false),
        change::Decision::Wait { until: None }
    );
    assert_eq!(world.writes(), 0);
    assert!(matches!(
        change_step(&mut world, 2, change::Status::Passed, Box::new([])),
        change::Decision::Effect(change::Effect::Merge { .. })
    ));
    assert_eq!(world.writes(), 1);
    assert!(matches!(
        change_step_task(&mut world, 52, 3, change::Status::Passed, review.clone(), false, false),
        change::Decision::Effect(change::Effect::Update { .. })
    ));
    let new_head = temper_engine_forge_world::translate::commit(world.branch(b"temper/52"));
    assert_ne!(new_head, head52);
    let mut finished = false;
    for entry in 4..16 {
        let decided = change_step_task(&mut world, 52, entry, change::Status::Passed, review.clone(), false, false);
        assert!(!matches!(decided, change::Decision::Delegate(change::Delegate::Gate { .. })));
        if let change::Decision::Finish { .. } = decided {
            finished = true;
            break;
        }
    }
    assert!(finished);
    assert_eq!(world.writes(), 3);
}

#[test]
fn a_kept_change_leaves_the_queue_and_comes_back_at_its_place() {
    let mut world = World::new(84);
    world.adopt();
    let earliest = Wall::EPOCH;
    for (task, branch, path, ready_since) in [
        (51, &b"temper/51"[..], &b"first"[..], earliest),
        (52, &b"temper/52"[..], &b"second"[..], Wall::from_nanos(1_000_000_000)),
        (53, &b"temper/53"[..], &b"third"[..], Wall::from_nanos(2_000_000_000)),
    ] {
        world.produce_file(branch, path, b"change");
        world.status(branch, skein_fake_forge_domain::api::Check::Passed);
        let pull = world.open_pull(branch, b"main");
        let head = translate::commit(world.branch(branch));
        let mut row = change_row();
        row.task = task;
        row.change.task = task;
        row.branch = Box::from(branch);
        row.pull = Some(pull);
        row.change.last_head = Some(head);
        row.change.ready_since = Some(ready_since);
        row.change.owns_turn = task == 51;
        row.change.state = if task == 51 {
            change::State::First { head, ready_since }
        } else {
            change::State::Queued { head, ready_since }
        };
        world.event(top::Event::Change { row });
    }
    world.take_seen();
    world.event(top::Event::StepChange {
        merge_job: false,
        task: 51,
        entry: 1,
        heard: change::Heard {
            delegate_running: false,
            flake: false,
            no_test: false,
            delegate_live: false,
            review_request: None,
            closer_waiting: false,
            start_conflict: None,
            lacking: None,
            spend: None,
            delegate: change::Status::Passed,
            effect: change::EffectResult::None,
            released: false,
            cancelled: false,
        },
        gates: Box::new([]),
        queue_repair_active: false,
        pending: Box::new([]),
        kept: true,
    });
    world.run_for(1);
    assert!(world.seen().iter().any(|event| matches!(
        event,
        top::Request::ChangeDecision { task: 51, decision: change::Decision::Wait { until: None }, .. }
    )));
    assert!(world.seen().iter().any(|event| matches!(event, top::Request::WakeProcedure { task: 52 })));
    assert_eq!(world.writes(), 0);
    let Some(top::Stored::ChangeHot(kept)) = world.stored().get(&top::Key::ChangeHot(51)) else { panic!("kept row") };
    assert!(matches!(kept.change.state, change::State::Gating { .. }));
    assert_eq!(kept.change.ready_since, Some(earliest));
    assert!(!kept.change.owns_turn);
    assert!(matches!(
        change_step_task(&mut world, 52, 2, change::Status::Passed, Box::new([]), false, false),
        change::Decision::Effect(change::Effect::Merge { .. })
    ));
    assert_eq!(world.writes(), 1);
    assert_eq!(change_step(&mut world, 3, change::Status::Passed, Box::new([])), change::Decision::Ready);
    let Some(top::Stored::ChangeHot(back)) = world.stored().get(&top::Key::ChangeHot(51)) else { panic!("ready row") };
    assert!(matches!(back.change.state, change::State::Queued { ready_since, .. } if ready_since == earliest));
    assert_eq!(
        change_step_task(&mut world, 53, 4, change::Status::Passed, Box::new([]), false, false),
        change::Decision::Wait { until: None }
    );
    for task in [51, 53] {
        let mut merged = false;
        let mut finished = false;
        for offset in 0..8 {
            let decision = change_step_task(
                &mut world,
                task,
                task * 100 + offset,
                change::Status::Passed,
                Box::new([]),
                false,
                false,
            );
            assert!(!matches!(decision, change::Decision::Delegate(_)));
            if matches!(decision, change::Decision::Effect(change::Effect::Merge { .. })) {
                merged = true;
            }
            if matches!(decision, change::Decision::Finish { .. }) {
                finished = true;
                break;
            }
        }
        assert!(merged && finished, "change {task} lands in order");
    }
    assert_eq!(world.writes(), 5); // three merges and two clean updates
}

#[test]
fn a_failed_ci_head_is_repaired_then_checked_again() {
    let mut world = World::new(13);
    world.adopt();
    world.event(top::Event::Change { row: change_row() });
    assert_eq!(
        change_step(&mut world, 1, change::Status::Unknown, Box::new([])),
        change::Decision::Delegate(change::Delegate::Produce)
    );
    world.produce(b"temper/51");
    assert_eq!(
        change_step(&mut world, 2, change::Status::Passed, Box::new([])),
        change::Decision::Effect(change::Effect::Open)
    );
    world.status(b"temper/51", skein_fake_forge_domain::api::Check::Failed);
    assert_eq!(
        change_step(&mut world, 3, change::Status::Passed, Box::new([])),
        change::Decision::Delegate(change::Delegate::Repair(change::Repair::Ci))
    );
    let before = world.writes();
    repair_push(&mut world, 53, b"repaired");
    world.status(b"temper/51", skein_fake_forge_domain::api::Check::Passed);
    let mut finished = false;
    for entry in 4..20 {
        if let change::Decision::Finish { .. } = change_step(&mut world, entry, change::Status::Passed, Box::new([])) {
            finished = true;
            break;
        }
    }
    assert!(finished);
    assert_eq!(world.writes(), before + 1); // only the merge is a connector write
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table follows runner and workflow faults through retries, holds, repair and landing"
)]
fn runner_reruns_keep_gates_and_only_a_workflow_red_asks_repair() {
    use skein_fake_forge_domain::api::{self as raw, Failing};
    use skein_forge::api;
    for (fault, passes, repairs, lost) in [
        (Failing::Setup, 500, false, false),
        (Failing::NoStep, 0, false, false),
        (Failing::Workflow, 0, true, false),
        (Failing::Setup, 500, false, true),
    ] {
        // With the home reads in this world, seed 48 draws a failure followed by a pass at 500.
        let mut world = World::runner_failure(48, passes, fault);
        world.adopt();
        world.produce(b"temper/51");
        world.run_for(1);
        let pull = world.open_pull(b"temper/51", b"main");
        let head = translate::commit(world.branch(b"temper/51"));
        let mut row = change_row();
        row.pull = Some(pull);
        row.change.last_head = Some(head);
        row.change.state = change::State::Gating { head, asked: Box::new([9, 10]) };
        row.change.owns_turn = false;
        let verdict = change::GateReport { revision: 0, number: 9, head, status: change::Status::Passed };
        if !repairs {
            row.change.gates = Box::new([
                change::Gate {
                    number: 9,
                    kind: change::GateKind::Agent,
                    blocking: true,
                    freshness: change::Freshness::Exact,
                    eager: true,
                },
                change::Gate {
                    number: 10,
                    kind: change::GateKind::Check,
                    blocking: true,
                    freshness: change::Freshness::Exact,
                    eager: true,
                },
            ]);
            row.verdicts = Box::new([verdict]);
            row.delegate = Some((52, change::Delegate::Gate { number: 10, head }));
            row.delegate_status = change::Status::Unknown;
        }
        world.event(top::Event::Change { row });
        if lost {
            world.lose_rerun_answer();
        }
        let first = change_step(&mut world, 1, change::Status::Pending, Box::new([]));
        let reruns = u32::from(fault != Failing::Workflow);
        if reruns > 0 {
            assert_eq!(
                first,
                change::Decision::Effect(change::Effect::Rerun { head }),
                "{fault:?}, lost {lost}: {:?}",
                world.inspect(&raw::Read::Checks { commit: world.branch(b"temper/51") })
            );
            assert_eq!(world.change(51).change.repairs, 0);
            assert!(!world.change(51).change.owns_turn);
            assert_eq!(world.change(51).change.last_head, Some(head));
            if !repairs {
                assert_eq!(world.change(51).verdicts.as_ref(), &[verdict]);
                assert_eq!(world.change(51).delegate, Some((52, change::Delegate::Gate { number: 10, head })));
            }
            world.run_for(5);
            if lost {
                assert!(world.seen().iter().any(|request| matches!(request,
                    top::Request::Outcome { outcome: skein_forge_client::Outcome::Made { found: true, .. }, account: Some(words), .. }
                    if words.starts_with(b"ran job "))), "lost re-run found by its later attempt");
            }
        } else {
            assert_eq!(first, change::Decision::Delegate(change::Delegate::Repair(change::Repair::Ci)));
        }
        assert_eq!(world.writes(), reruns);
        if fault == Failing::NoStep {
            assert_eq!(
                change_step(&mut world, 2, change::Status::Passed, Box::new([])),
                change::Decision::Hold(change::Cause::Runner)
            );
            let Some(top::RunnerCi::Held { words }) = &world.change(51).runner_ci else { panic!("runner hold") };
            assert!(String::from_utf8_lossy(words).contains("no step failed, run again 1 time"));
            world.status(b"temper/51", raw::Check::Passed);
            assert_eq!(change_step(&mut world, 3, change::Status::Passed, Box::new([])), change::Decision::EndHold);
        }
        if repairs {
            let brief = world.ci_brief(51, head);
            assert!(!String::from_utf8_lossy(&brief).contains("the runner's:"));
            repair_push(&mut world, 53, b"repaired");
            world.run_for(1);
            world.status(b"temper/51", raw::Check::Passed);
        } else {
            world.event(top::Event::DelegateResult {
                review_verdict: false,
                ended_at: None,
                task: 51,
                child: 52,
                status: change::Status::Passed,
                failed: false,
                lost: false,
                cancelled: false,
                no_change: false,
                flake: false,
                no_test: false,
                words: Box::new([]),
            });
        }
        world.status(b"main", raw::Check::Passed);
        let gates: Box<[change::GateReport]> = if repairs {
            Box::new([])
        } else {
            Box::new([verdict, change::GateReport { revision: 0, number: 10, head, status: change::Status::Passed }])
        };
        let mut landed = false;
        for entry in 4..20 {
            let decision = change_step(&mut world, entry, change::Status::Passed, gates.clone());
            assert!(!matches!(decision, change::Decision::Delegate(_)), "{fault:?}: {decision:?}");
            if matches!(decision, change::Decision::Finish { .. }) {
                landed = true;
                break;
            }
        }
        assert!(
            landed,
            "{fault:?}, lost {lost}: {:?}; {:?}",
            world.change(51).change.state,
            world.inspect(&raw::Read::Checks { commit: world.branch(b"temper/51") })
        );
        assert_eq!(world.change(51).change.repairs, u32::from(repairs));
        let calls = world.take_calls();
        assert_eq!(
            calls.iter().filter(|op| matches!(op, api::Op::Write(api::Write::Rerun { .. }))).count(),
            usize::try_from(reruns).unwrap()
        );
    }
}

fn failed_ci_repair_world() -> World {
    let mut world = World::new(196);
    world.adopt();
    world.produce(b"temper/51");
    let pull = world.open_pull(b"temper/51", b"main");
    world.status(b"temper/51", skein_fake_forge_domain::api::Check::Failed);
    let head = translate::commit(world.branch(b"temper/51"));
    let mut row = change_row();
    row.pull = Some(pull);
    row.change.last_head = Some(head);
    row.change.state = change::State::Checking { head };
    world.event(top::Event::Change { row });
    assert_eq!(
        change_step(&mut world, 1, change::Status::Unknown, Box::new([])),
        change::Decision::Delegate(change::Delegate::Repair(change::Repair::Ci))
    );
    world.event(top::Event::Delegated {
        task: 51,
        child: 52,
        kind: change::Delegate::Repair(change::Repair::Ci),
        close_at: None,
        recipe: None,
    });
    world.event(top::Event::DelegateResult {
        review_verdict: false,
        ended_at: None,
        task: 51,
        child: 52,
        status: change::Status::Failed,
        failed: true,
        lost: false,
        cancelled: false,
        no_change: false,
        flake: false,
        no_test: false,
        words: b"repair failed permanently".as_slice().into(),
    });
    assert_eq!(
        change_step(&mut world, 2, change::Status::Unknown, Box::new([])),
        change::Decision::Hold(change::Cause::Failed)
    );
    let Some(top::Stored::ChangeHot(saved)) = world.stored().get(&top::Key::ChangeHot(51)) else {
        panic!("retained change")
    };
    assert_eq!(saved.change.repairs, 1);
    assert_eq!(saved.delegate_status, change::Status::Failed);
    world
}

#[test]
fn a_released_failed_ci_repair_replaces_its_persisted_result_across_restart() {
    let mut world = failed_ci_repair_world();
    world.restart();
    assert_eq!(
        change_step_with_release(&mut world, 3, change::Status::Unknown, Box::new([]), true),
        change::Decision::Delegate(change::Delegate::Repair(change::Repair::Ci))
    );
    let Some(top::Stored::ChangeHot(saved)) = world.stored().get(&top::Key::ChangeHot(51)) else {
        panic!("retained change")
    };
    assert_eq!(saved.change.repairs, 2, "failure keeps the spent repair and counts its replacement");
    world.event(top::Event::Delegated {
        task: 51,
        child: 53,
        kind: change::Delegate::Repair(change::Repair::Ci),
        close_at: None,
        recipe: None,
    });
    world.run_for(1);
    world.restart();
    world.event(top::Event::DelegateResult {
        review_verdict: false,
        ended_at: None,
        task: 51,
        child: 52,
        status: change::Status::Failed,
        failed: true,
        lost: false,
        cancelled: false,
        no_change: false,
        flake: false,
        no_test: false,
        words: Box::new([]),
    });
    assert!(matches!(change_step(&mut world, 4, change::Status::Pending, Box::new([])), change::Decision::Wait { .. }));
    let Some(top::Stored::ChangeHot(saved)) = world.stored().get(&top::Key::ChangeHot(51)) else {
        panic!("retained change")
    };
    assert_eq!(saved.delegate, Some((53, change::Delegate::Repair(change::Repair::Ci))));
    assert_eq!(saved.delegate_status, change::Status::Unknown);
    assert_eq!(saved.change.repairs, 2);
    repair_push(&mut world, 53, b"repaired");
    world.status(b"temper/51", skein_fake_forge_domain::api::Check::Passed);
    world.event(top::Event::DelegateResult {
        review_verdict: false,
        ended_at: None,
        task: 51,
        child: 53,
        status: change::Status::Passed,
        failed: false,
        lost: false,
        cancelled: false,
        no_change: false,
        flake: false,
        no_test: false,
        words: b"repaired".as_slice().into(),
    });
    world.run_for(1);
    world.restart();
    assert_eq!(change_step(&mut world, 5, change::Status::Unknown, Box::new([])), change::Decision::Ready);
}

#[test]
#[expect(clippy::too_many_lines, reason = "the full change story names each connector output explicitly")]
fn a_change_produced_opened_checked_queued_and_landed() {
    let mut world = World::new(11);
    world.adopt();
    world.take_seen();
    world.event(top::Event::Change { row: change_row() });
    world.event(top::Event::StepChange {
        merge_job: false,
        task: 51,
        entry: 2,
        heard: change::Heard {
            delegate_running: false,
            flake: false,
            no_test: false,
            delegate_live: false,
            review_request: None,
            closer_waiting: false,
            start_conflict: None,
            lacking: None,
            spend: None,
            delegate: change::Status::Unknown,
            effect: change::EffectResult::None,
            released: false,
            cancelled: false,
        },
        gates: Box::new([]),
        queue_repair_active: false,
        pending: Box::new([]),
        kept: false,
    });
    world.run_for(1);
    assert!(world.seen().iter().any(|request| matches!(
        request,
        top::Request::ChangeDecision { task: 51, decision: change::Decision::Delegate(change::Delegate::Produce), .. }
    )));
    world.produce(b"temper/51");
    world.take_seen();
    world.event(top::Event::StepChange {
        merge_job: false,
        task: 51,
        entry: 3,
        heard: change::Heard {
            delegate_running: false,
            flake: false,
            no_test: false,
            delegate_live: false,
            review_request: None,
            closer_waiting: false,
            start_conflict: None,
            lacking: None,
            spend: None,
            delegate: change::Status::Passed,
            effect: change::EffectResult::None,
            released: false,
            cancelled: false,
        },
        gates: Box::new([]),
        queue_repair_active: false,
        pending: Box::new([]),
        kept: false,
    });
    world.run_for(1);
    assert!(world.seen().iter().any(|request| matches!(
        request,
        top::Request::ChangeDecision {
            task: 51,
            decision: change::Decision::Effect(change::Effect::Open),
            entry: Some(3),
            ..
        }
    )));
    assert_eq!(world.writes(), 0);
    world.event(top::Event::Committed { entry: 3 });
    world.run_for(2);
    assert_eq!(world.writes(), 1);
    let mut finished = false;
    for entry in 4..24 {
        world.take_seen();
        world.event(top::Event::StepChange {
            merge_job: false,
            task: 51,
            entry,
            heard: change::Heard {
                delegate_running: false,
                flake: false,
                no_test: false,
                delegate_live: false,
                review_request: None,
                closer_waiting: false,
                start_conflict: None,
                lacking: None,
                spend: None,
                delegate: change::Status::Passed,
                effect: change::EffectResult::None,
                released: false,
                cancelled: false,
            },
            gates: Box::new([]),
            queue_repair_active: false,
            pending: Box::new([]),
            kept: false,
        });
        world.run_for(1);
        let replies = world.take_seen();
        for reply in replies {
            match reply {
                top::Request::ChangeDecision { decision: change::Decision::Effect(_), entry: Some(number), .. } => {
                    world.event(top::Event::Committed { entry: number });
                    world.run_for(1);
                }
                top::Request::ChangeDecision { decision: change::Decision::Finish { .. }, .. } => finished = true,
                top::Request::ChangeDecision { decision: change::Decision::Delegate(_), .. } => {
                    panic!("unexpected delegate")
                }
                top::Request::Bound { .. }
                | top::Request::PlaygroundActs { .. }
                | top::Request::ResetAct { .. }
                | top::Request::ForgeKept(_)
                | top::Request::ForgeGone { .. }
                | top::Request::ChoosePlace { .. }
                | top::Request::BoxGroup { .. }
                | top::Request::BoxRemove { .. }
                | top::Request::Connect { .. }
                | top::Request::Replace { .. }
                | top::Request::Manifest { .. }
                | top::Request::AdoptAccess { .. }
                | top::Request::WelcomeRepository { .. }
                | top::Request::Reachable { .. }
                | top::Request::LinkStart { .. }
                | top::Request::LinkFinish { .. }
                | top::Request::Install { .. }
                | top::Request::Accept { .. }
                | top::Request::CarriedUnused { .. }
                | top::Request::EraseCarried { .. }
                | top::Request::SetUp { .. }
                | top::Request::LandingNews { .. }
                | top::Request::WorkLanded { .. }
                | top::Request::CopyChangeEnded { .. }
                | top::Request::AskDropped { .. }
                | top::Request::LandingReady { .. }
                | top::Request::JudgeChange { .. }
                | top::Request::LandingDecision { .. }
                | top::Request::ChangeDecision { .. }
                | top::Request::ReplayJudgement { .. }
                | top::Request::ChangeRelayStalled { .. }
                | top::Request::RelayRefusal { .. }
                | top::Request::Reviewed { .. }
                | top::Request::OwnerApproval { .. }
                | top::Request::RuleApproval { .. }
                | top::Request::WithdrawOwnerAsk { .. }
                | top::Request::Resource { .. }
                | top::Request::Adopted { .. }
                | top::Request::Save { .. }
                | top::Request::SaveTemperRevision { .. }
                | top::Request::MarkedForges
                | top::Request::Waits { .. }
                | top::Request::CopyJudgementErased { .. }
                | top::Request::FollowStalled { .. }
                | top::Request::PartMarked { .. }
                | top::Request::Marked { .. }
                | top::Request::Erase { .. }
                | top::Request::Taken { .. }
                | top::Request::Refused { .. }
                | top::Request::ResourceRefused { .. }
                | top::Request::HeadRefused { .. }
                | top::Request::FullTableFact { .. }
                | top::Request::UnreadableAreas { .. }
                | top::Request::CatchUpLanding { .. }
                | top::Request::CatchUpMade { .. }
                | top::Request::LostReadFailed { .. }
                | top::Request::MakeFailed { .. }
                | top::Request::Outcome { .. }
                | top::Request::ContinueRelease { .. }
                | top::Request::ContinueGoalBranch { .. }
                | top::Request::Up(_)
                | top::Request::Retained { .. }
                | top::Request::ReleaseFailed { .. }
                | top::Request::ProjectionEffect { .. }
                | top::Request::StepDependents { .. }
                | top::Request::CloserChecked { .. }
                | top::Request::WakeProcedure { .. }
                | top::Request::ProjectAfter { .. }
                | top::Request::GoalUntopic { .. }
                | top::Request::ProjectionFailed { .. }
                | top::Request::News { .. }
                | top::Request::Drift { .. }
                | top::Request::Read { .. }
                | top::Request::BriefClient { .. }
                | top::Request::BriefReady { .. }
                | top::Request::BriefReadRefused { .. }
                | top::Request::BriefSized { .. }
                | top::Request::BriefTaken { .. }
                | top::Request::ApplicationPart { .. }
                | top::Request::ApplicationDone { .. }
                | top::Request::OfferAccepted { .. }
                | top::Request::CiRepairHead { .. }
                | top::Request::ApplicationAgain { .. }
                | top::Request::FollowAnswer { .. }
                | top::Request::Settled { .. }
                | top::Request::StatusRun { .. }
                | top::Request::FollowRun { .. }
                | top::Request::CancelFollow { .. }
                | top::Request::TierRun { .. }
                | top::Request::WarmJob(_)
                | top::Request::MarkedBases
                | top::Request::TierDecision { .. }
                | top::Request::FileRedFinding { .. }
                | top::Request::FileVerdict { .. }
                | top::Request::ReturnFinding(_)
                | top::Request::RecheckAcceptance { .. }
                | top::Request::AskFinding { .. }
                | top::Request::SettleFindingHolding { .. }
                | top::Request::HoldingBackstop { .. }
                | top::Request::FailRepair { .. }
                | top::Request::MakingCopied { .. }
                | top::Request::MakingAct { .. }
                | top::Request::LinkDisagreed { .. }
                | top::Request::ConversionAskDropped { .. }
                | top::Request::LandingUnmade { .. }
                | top::Request::LandingRead(_)
                | top::Request::StartupWarning { .. }
                | top::Request::HoldDropped { .. }
                | top::Request::LinkNoted { .. }
                | top::Request::PersonLinkNoted { .. }
                | top::Request::Decided { .. }
                | top::Request::LoadHistory { .. }
                | top::Request::HistoryPage { .. }
                | top::Request::Call { .. } => {}
            }
        }
        if finished {
            break;
        }
    }
    assert!(finished, "change should land");
    assert_eq!(world.writes(), 2);
}

#[test]
fn a_goal_issue_is_created_only_after_its_outbox_commit() {
    let mut world = World::new(7);
    world.adopt();
    let view = issues::GoalView {
        phase: issues::Phase::Waiting,
        goal: 42,
        repository: u64::from(REPO.repository),
        title: Box::from("Goal"),
        goal_text: Box::from("Plan"),
        plan: Box::new([]),
        milestones: Box::new([]),
        finished: None,
    };
    world.event(top::Event::Project { entry: 1, repository: REPO, view });
    world.run_for(1);
    assert_eq!(world.writes(), 0);
    world.event(top::Event::Committed { entry: 1 });
    world.run_for(2);
    assert_eq!(world.writes(), 1);
    let mut made = false;
    for event in world.seen() {
        if let top::Request::Up(contract::Up::Projections(contract::projections::Up::Outbox {
            entry: 1,
            outcome: contract::effects::OutboxOutcome::Made,
        })) = event
        {
            made = true;
        }
    }
    assert!(made);
    assert!(world.stored().get(&top::Key::Entry(1)).is_none());
    match world.stored().get(&top::Key::Issue(42)) {
        Some(top::Stored::Issue(row)) => {
            assert!(row.number.is_some());
            assert_eq!(row.pending, None);
        }
        Some(_) | None => panic!("committed issue projection"),
    }
}

#[test]
fn a_goals_issue_is_revised_and_closed_as_the_goal_finishes() {
    let mut world = World::new(71);
    world.adopt();
    let mut view = issues::GoalView {
        phase: issues::Phase::Waiting,
        goal: 42,
        repository: u64::from(REPO.repository),
        title: Box::from("Goal"),
        goal_text: Box::from("Plan"),
        plan: Box::new([]),
        milestones: Box::new([]),
        finished: None,
    };
    world.event(top::Event::Project { entry: 1, repository: REPO, view: view.clone() });
    world.event(top::Event::Committed { entry: 1 });
    world.run_for(2);
    view.goal_text = Box::from("Revised plan");
    world.run_for(6);
    world.event(top::Event::Project { entry: 2, repository: REPO, view: view.clone() });
    world.event(top::Event::Committed { entry: 2 });
    world.run_for(2);
    assert_eq!(world.writes(), 2);
    view.finished = Some(Box::from("Accepted"));
    let mut closed = false;
    for entry in 3..10 {
        world.run_for(6);
        world.event(top::Event::Project { entry, repository: REPO, view: view.clone() });
        if world.stored().get(&top::Key::Entry(entry)).is_some() {
            world.event(top::Event::Committed { entry });
            world.run_for(2);
        }
        if let Some(top::Stored::Issue(row)) = world.stored().get(&top::Key::Issue(42))
            && row.state.closed
        {
            closed = true;
            break;
        }
    }
    assert!(closed);
    assert!(world.writes() >= 3);
}

#[test]
fn a_created_issue_with_its_answer_lost_is_found_after_restart() {
    let mut world = World::new(23);
    world.adopt();
    world.slow_calls(skein_lib::Duration::from_secs(1));
    let view = issues::GoalView {
        phase: issues::Phase::Waiting,
        goal: 77,
        repository: u64::from(REPO.repository),
        title: Box::from("Goal"),
        goal_text: Box::from("Plan"),
        plan: Box::new([]),
        milestones: Box::new([]),
        finished: None,
    };
    world.event(top::Event::Project { entry: 1, repository: REPO, view });
    world.event(top::Event::Committed { entry: 1 });
    world.run_for(1);
    assert_eq!(world.writes(), 1);
    world.restart();
    world.run_for(20);
    assert_eq!(world.writes(), 1);
    assert!(world.stored().get(&top::Key::Entry(1)).is_none());
    match world.stored().get(&top::Key::Issue(77)) {
        Some(top::Stored::Issue(row)) => assert!(row.number.is_some()),
        Some(_) | None => panic!("recovered issue"),
    }
}

fn wait_for_creation(world: &mut World) {
    for _ in 0..30 {
        world.run_for(1);
        if world.writes() == 1 {
            return;
        }
    }
    panic!("creation was not sent");
}

#[test]
fn a_goal_branch_with_its_creations_answer_lost_is_found_after_restart_once() {
    let mut world = World::new(324);
    world.adopt();
    world.slow_calls(skein_lib::Duration::from_secs(5));
    let name = top::Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: top::What::Branch(Box::new([
            b"temper".as_slice().into(),
            b"77".as_slice().into(),
            b"g77".as_slice().into(),
        ])),
    };
    world.event(top::Event::Hold { entry: 1, task: 77, resource: name.clone(), from: None });
    world.run_for(11);
    world.event(top::Event::Committed { entry: 1 });
    wait_for_creation(&mut world);
    world.restart();
    world.run_for(40);
    assert_eq!(world.writes(), 1);
    assert_eq!(world.branch(b"temper/77/g77"), world.branch(b"main"));
    assert_eq!(world.stored().get(&top::Key::Entry(1)), None);
    assert!(world.seen().iter().all(|request| !matches!(
        request,
        top::Request::MakeFailed { .. } | top::Request::Outcome { outcome: skein_forge_client::Outcome::Held, .. }
    )));
    assert!(matches!(
        world.stored().get(&top::Key::Hold(name)),
        Some(top::Stored::Hold(top::Hold { writer: None, .. }))
    ));
}

#[test]
fn a_pull_opened_with_its_answer_lost_is_found_by_its_branches_after_restart_once() {
    let mut world = World::new(325);
    world.adopt();
    let name = branch_name(CHANGE_BRANCH);
    world.event(top::Event::Hold { entry: 0, task: 51, resource: name.clone(), from: None });
    let head = world.push_new_attempt(&name, (52, 1), CHANGE_BRANCH);
    world.event(top::Event::Finished { task: 52, attempt: 1, lost: false });
    world.run_for(1);
    world.slow_calls(skein_lib::Duration::from_secs(5));
    let mut row = change_row();
    row.change.state = change::State::Opening { requested: true };
    row.change.last_head = Some(head);
    row.pending = Some(1);
    row.effect = change::EffectResult::Pending;
    world.event(top::Event::Change { row });
    world.event(top::Event::Enqueue {
        entry: skein_forge_client::Entry {
            number: 1,
            task: 51,
            repository: REPO,
            effect: skein_forge_client::Effect {
                write: skein_forge::api::Write::OpenPull {
                    head: b"temper/51".as_slice().into(),
                    base: b"main".as_slice().into(),
                    title: b"Small fix".as_slice().into(),
                    body: b"Fix".as_slice().into(),
                },
                condition: skein_forge_client::Condition::None,
            },
            start: None,
            attempt: None,
            failures: 0,
            queued: false,
        },
    });
    world.event(top::Event::Committed { entry: 1 });
    wait_for_creation(&mut world);
    world.restart();
    world.run_for(40);
    assert_eq!(world.writes(), 1);
    assert_eq!(world.stored().get(&top::Key::Entry(1)), None);
    assert!(world.seen().contains(&top::Request::Outcome {
        entry: 1,
        task: 51,
        account: None,
        outcome: skein_forge_client::Outcome::Made { made: skein_forge_client::Made::Created(1), found: true },
    }));
    assert!(
        matches!(world.stored().get(&top::Key::ChangeHot(51)), Some(top::Stored::ChangeHot(row)) if row.effect == change::EffectResult::Made && row.pending.is_none())
    );
    assert!(world.take_calls().contains(&skein_forge::api::Op::Read(skein_forge::api::Read::PullFor {
        head: b"temper/51".as_slice().into(),
        base: b"main".as_slice().into(),
    })));
}

#[test]
fn a_restored_write_runs_while_the_fresh_repository_read_keeps_failing() {
    let mut world = World::new(124);
    world.adopt();
    world.event(top::Event::Names {
        task: 51,
        resources: Box::new([top::Name {
            forge: REPO.forge,
            repository: REPO.repository,
            what: top::What::Branch(Box::new([Box::from(&b"main"[..])])),
        }]),
    });
    world.run_for(1);
    world.event(top::Event::Enqueue {
        entry: skein_forge_client::Entry {
            number: 1,
            task: 51,
            repository: REPO,
            effect: skein_forge_client::Effect {
                write: skein_forge::api::Write::CreateIssue {
                    key: Box::from(&b"restart-read"[..]),
                    title: Box::from(&b"Restart read"[..]),
                    body: Box::from(&b"after fresh repository state"[..]),
                },
                condition: skein_forge_client::Condition::None,
            },
            start: None,
            attempt: None,
            failures: 0,
            queued: false,
        },
    });
    assert!(world.stored().contains_key(&top::Key::Entry(1)));
    world.take_seen();
    world.slow_calls(skein_lib::Duration::from_secs(5));
    world.script_branch_error(b"main", Some(skein_forge::api::Error::Unavailable));
    world.restart();
    world.run_for(2);
    assert_eq!(world.writes(), 0, "the restored write still owes its own clock read");
    assert!(world.seen().contains(&top::Request::Up(contract::Up::Lifecycle(contract::lifecycle::Up::Done {
        stage: top::RestartStage::Restored
    }))));
    assert!(!world.seen().contains(&top::Request::Up(contract::Up::Lifecycle(contract::lifecycle::Up::Done {
        stage: top::RestartStage::ReadAfresh
    }))));
    world.run_for(20);
    assert_eq!(world.writes(), 1);
    assert!(!world.seen().contains(&top::Request::Up(contract::Up::Lifecycle(contract::lifecycle::Up::Done {
        stage: top::RestartStage::ReadAfresh
    }))));
    assert!(world.seen().contains(&top::Request::Up(contract::Up::Lifecycle(contract::lifecycle::Up::Done {
        stage: top::RestartStage::Settled
    }))));
    let stages: Vec<_> = world
        .seen()
        .iter()
        .filter_map(|request| {
            if let top::Request::Up(contract::Up::Lifecycle(contract::lifecycle::Up::Done { stage })) = request {
                Some(*stage)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(stages, [top::RestartStage::Restored, top::RestartStage::Settled]);
}

#[test]
fn a_merge_with_its_answer_lost_is_found_after_restart_without_merging_twice() {
    let mut world = World::new(89);
    world.adopt();
    world.produce(CHANGE_BRANCH);
    let pull = world.open_pull(CHANGE_BRANCH, b"main");
    let head = translate::commit(world.branch(CHANGE_BRANCH));
    let mut row = change_row();
    row.pull = Some(pull);
    row.change.last_head = Some(head);
    row.change.state = change::State::Landing { head };
    row.pending = Some(1);
    world.event(top::Event::Change { row });
    world.slow_calls(skein_lib::Duration::from_secs(5));
    world.event(top::Event::Enqueue {
        entry: skein_forge_client::Entry {
            number: 1,
            task: 51,
            repository: REPO,
            effect: skein_forge_client::Effect {
                write: skein_forge::api::Write::Merge { number: pull, head, how: skein_forge::api::MergeHow::Style },
                condition: skein_forge_client::Condition::Merge { base: Box::from(&b"main"[..]) },
            },
            start: None,
            attempt: None,
            failures: 0,
            queued: false,
        },
    });
    world.event(top::Event::Committed { entry: 1 });
    world.run_for(11);
    assert_eq!(world.writes(), 1);
    assert!(world.stored().get(&top::Key::Entry(1)).is_some());
    let landed = world.branch(b"main");
    world.restart();
    world.run_for(30);
    assert_eq!(world.writes(), 1);
    assert_eq!(world.branch(b"main"), landed);
    assert!(world.stored().get(&top::Key::Entry(1)).is_none());
}

#[test]
fn a_merge_decided_for_an_old_head_cannot_land_the_new_head() {
    let mut world = World::new(90);
    world.adopt();
    world.produce(b"temper/51");
    let pull = world.open_pull(b"temper/51", b"main");
    let old_head = temper_engine_forge_world::translate::commit(world.branch(b"temper/51"));
    let landing = world.branch(b"main");
    world.push(b"temper/51", b"later work");
    world.event(top::Event::Enqueue {
        entry: skein_forge_client::Entry {
            number: 1,
            task: 51,
            repository: REPO,
            effect: skein_forge_client::Effect {
                write: skein_forge::api::Write::Merge {
                    number: pull,
                    head: old_head,
                    how: skein_forge::api::MergeHow::Style,
                },
                condition: skein_forge_client::Condition::Merge { base: Box::from(&b"main"[..]) },
            },
            start: None,
            attempt: None,
            failures: 0,
            queued: false,
        },
    });
    world.event(top::Event::Committed { entry: 1 });
    world.run_for(10);
    assert_eq!(world.branch(b"main"), landing);
    assert_eq!(world.writes(), 0);
}

#[test]
fn a_reported_worker_push_is_not_taken_for_outside_drift() {
    let mut world = World::new(91);
    world.adopt();
    let name = top::Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: top::What::Branch(Box::new([Box::from(&b"temper"[..]), Box::from(&b"51"[..])])),
    };
    world.event(top::Event::Names { task: 51, resources: Box::new([name.clone()]) });
    world.event(top::Event::Hold { entry: 0, task: 51, resource: name.clone(), from: None });
    world.event(top::Event::Claim {
        designs: Box::new([]),
        task: 51,
        attempt: 1,
        writes: Box::new([name.clone()]),
        holders: Box::new([]),
    });
    world.produce(b"temper/51");
    let pushed = temper_engine_forge_world::translate::commit(world.branch(b"temper/51"));
    world.event(top::Event::Answered { task: 51, attempt: 1, pushed: Box::new([(name, pushed, true)]) });
    world.run_for(1);
    world.take_seen();
    world.event(top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: REPO,
            change: skein_forge::api::Change::Branch(Box::from(&b"temper/51"[..])),
            key: None,
        },
    });
    world.run_for(5);
    assert!(!world.seen().iter().any(|event| matches!(event, top::Request::Drift { task: 51, .. })));
}

#[test]
fn closing_a_landed_change_deletes_its_branch_before_releasing_the_task() {
    let mut world = World::new(92);
    world.adopt();
    world.produce(b"temper/51");
    let name = top::Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: top::What::Branch(Box::new([Box::from(&b"temper"[..]), Box::from(&b"51"[..])])),
    };
    world.event(top::Event::Hold { entry: 0, task: 51, resource: name.clone(), from: None });
    world.take_seen();
    world.event(top::Event::Release { task: 51, root: 51, ending: top::ReleaseEnding::Done, reason: None, entry: 10 });
    assert!(world.stored().contains_key(&top::Key::Release(51)));
    assert!(world.stored().contains_key(&top::Key::Entry(10)));
    assert!(!world.seen().iter().any(|request| matches!(
        request,
        top::Request::Up(contract::Up::Effects(contract::effects::Up::Released { task: 51 }))
    )));
    world.event(top::Event::Committed { entry: 10 });
    world.run_for(5);
    assert!(world.seen().iter().any(|request| matches!(request, top::Request::ContinueRelease { task: 51 })));
    world.event(top::Event::ContinueRelease { task: 51, entry: 11 });
    assert!(world.seen().iter().any(|request| matches!(
        request,
        top::Request::Up(contract::Up::Effects(contract::effects::Up::Released { task: 51 }))
    )));
    assert!(!world.stored().contains_key(&top::Key::Hold(name)));
    assert!(!world.stored().contains_key(&top::Key::Release(51)));
    assert_eq!(world.writes(), 1);
}

#[test]
fn a_failed_childs_branch_is_kept_for_its_root_then_deleted_when_the_root_closes() {
    let mut world = World::new(124);
    world.adopt();
    world.produce(b"temper/51");
    let name = top::Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: top::What::Branch(Box::new([Box::from(&b"temper"[..]), Box::from(&b"51"[..])])),
    };
    world.event(top::Event::Hold { entry: 0, task: 51, resource: name.clone(), from: None });
    world.take_seen();
    world.event(top::Event::SettleEffects { task: 51, root: 50, ending: top::ReleaseEnding::Failed });
    world.event(top::Event::Release {
        task: 51,
        root: 50,
        ending: top::ReleaseEnding::Failed,
        reason: None,
        entry: 10,
    });
    assert!(world.seen().iter().any(|request| matches!(request,
        top::Request::Retained { task: 51, root: 50, resource } if *resource == name
    )));
    assert!(matches!(world.stored().get(&top::Key::Hold(name.clone())),
        Some(top::Stored::Hold(hold)) if hold.task == 50
    ));
    assert_eq!(world.writes(), 0);
    world.event(top::Event::SettleEffects { task: 50, root: 50, ending: top::ReleaseEnding::Done });
    world.event(top::Event::Release { task: 50, root: 50, ending: top::ReleaseEnding::Done, reason: None, entry: 11 });
    assert!(world.stored().contains_key(&top::Key::Entry(11)));
    world.event(top::Event::Committed { entry: 11 });
    world.run_for(5);
    world.event(top::Event::ContinueRelease { task: 50, entry: 12 });
    assert!(!world.stored().contains_key(&top::Key::Hold(name)));
    assert_eq!(world.writes(), 1);
}

#[test]
fn prior_effects_settle_before_cleanup_can_delete_a_held_resource() {
    let mut world = World::new(121);
    world.adopt();
    world.produce(b"temper/51");
    let name = top::Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: top::What::Branch(Box::new([Box::from(&b"temper"[..]), Box::from(&b"51"[..])])),
    };
    world.event(top::Event::Hold { entry: 0, task: 51, resource: name.clone(), from: None });
    world.event(top::Event::Enqueue {
        entry: skein_forge_client::Entry {
            number: 9,
            task: 51,
            repository: REPO,
            effect: skein_forge_client::Effect {
                write: skein_forge::api::Write::CreateIssue {
                    key: Box::from(&b"prior"[..]),
                    title: Box::from(&b"Prior effect"[..]),
                    body: Box::from(&b"settles first"[..]),
                },
                condition: skein_forge_client::Condition::None,
            },
            start: None,
            attempt: None,
            failures: 0,
            queued: false,
        },
    });
    world.take_seen();
    world.event(top::Event::SettleEffects { task: 51, root: 51, ending: top::ReleaseEnding::Done });
    assert!(!world.seen().iter().any(|request| matches!(
        request,
        top::Request::Up(contract::Up::Effects(contract::effects::Up::Closed { task: 51 }))
    )));
    assert!(world.stored().contains_key(&top::Key::Hold(name.clone())));
    world.event(top::Event::Committed { entry: 9 });
    world.run_for(5);
    world.event(top::Event::ContinueRelease { task: 51, entry: 10 });
    assert!(world.seen().iter().any(|request| matches!(
        request,
        top::Request::Up(contract::Up::Effects(contract::effects::Up::Closed { task: 51 }))
    )));
    assert!(world.stored().contains_key(&top::Key::Hold(name.clone())));
    assert!(!world.stored().contains_key(&top::Key::Entry(10)));
    world.event(top::Event::Release { task: 51, root: 51, ending: top::ReleaseEnding::Done, reason: None, entry: 11 });
    assert!(matches!(
        world.stored().get(&top::Key::Entry(11)),
        Some(top::Stored::Entry {
            entry: skein_forge_client::Entry {
                effect: skein_forge_client::Effect { write: skein_forge::api::Write::DeleteBranch { .. }, .. },
                ..
            },
            held: false,
        })
    ));
}

#[test]
fn cancelling_withdraws_a_prior_effect_that_never_went_out() {
    let mut world = World::new(122);
    world.adopt();
    world.event(top::Event::Enqueue {
        entry: skein_forge_client::Entry {
            number: 9,
            task: 51,
            repository: REPO,
            effect: skein_forge_client::Effect {
                write: skein_forge::api::Write::CreateIssue {
                    key: Box::from(&b"unsent"[..]),
                    title: Box::from(&b"Unsent"[..]),
                    body: Box::from(&b"no effect"[..]),
                },
                condition: skein_forge_client::Condition::None,
            },
            start: None,
            attempt: None,
            failures: 0,
            queued: false,
        },
    });
    world.take_seen();
    world.event(top::Event::SettleEffects { task: 51, root: 51, ending: top::ReleaseEnding::Cancelled });
    assert!(!world.stored().contains_key(&top::Key::Entry(9)));
    assert!(world.seen().iter().any(|request| matches!(
        request,
        top::Request::Outcome { entry: 9, outcome: skein_forge_client::Outcome::Withdrawn, .. }
    )));
    assert!(world.seen().iter().any(|request| matches!(
        request,
        top::Request::Up(contract::Up::Effects(contract::effects::Up::Closed { task: 51 }))
    )));
    assert_eq!(world.writes(), 0);
}

#[test]
fn cancellation_during_release_retargets_the_durable_cleanup() {
    let mut world = World::new(123);
    world.adopt();
    world.produce(b"temper/51");
    let name = top::Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: top::What::Branch(Box::new([Box::from(&b"temper"[..]), Box::from(&b"51"[..])])),
    };
    world.event(top::Event::Hold { entry: 0, task: 51, resource: name, from: None });
    world.event(top::Event::SettleEffects { task: 51, root: 51, ending: top::ReleaseEnding::Done });
    world.event(top::Event::Release { task: 51, root: 51, ending: top::ReleaseEnding::Done, reason: None, entry: 11 });
    assert!(world.stored().contains_key(&top::Key::Entry(11)));
    world.take_seen();
    world.event(top::Event::SettleEffects { task: 51, root: 51, ending: top::ReleaseEnding::Cancelled });
    world.event(top::Event::Release {
        task: 51,
        root: 51,
        ending: top::ReleaseEnding::Cancelled,
        reason: None,
        entry: 12,
    });
    assert!(
        matches!(world.stored().get(&top::Key::Release(51)), Some(top::Stored::Release(row)) if row.ending == top::ReleaseEnding::Cancelled)
    );
    assert!(!world.seen().iter().any(|request| matches!(request, top::Request::ReleaseFailed { task: 51, .. })));
}

// Branch watches use the world's forty-second slow interval, plus time to answer.
const LANDING_POLL_BOUND: u64 = 41;

fn landing_subscription(task: u64, branch: &[u8]) -> top::Subscriber {
    top::Subscriber {
        named: false,
        task,
        number: 1,
        topic: top::Topic::Landings { repository: REPO, branch: branch.into() },
        own_change: None,
        goal_tasks: None,
        paths: Box::new([]),
    }
}

fn landing_news(world: &World, task: u64) -> Vec<(top::Class, skein_forge::api::Commit, skein_forge::api::Commit)> {
    world
        .seen()
        .iter()
        .filter_map(|request| match request {
            top::Request::News { task: owner, class, news: top::News::Landing { before, after, .. }, .. }
                if *owner == task =>
            {
                Some((*class, *before, *after))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_landings_subscription_watches_main_without_named_resources() {
    for restart in [false, true] {
        let mut world = World::new(348);
        world.adopt();
        world.run_for(3);
        world.event(top::Event::Subscribe { subscription: landing_subscription(51, b"main") });
        world.run_for(3);
        if restart {
            world.restart();
            world.run_for(3);
        }
        let before = translate::commit(world.branch(b"main"));
        world.take_seen();
        world.push_as(b"main", b"file", b"person's landing", 2);
        let after = translate::commit(world.branch(b"main"));
        world.run_for(LANDING_POLL_BOUND);
        assert_eq!(landing_news(&world, 51), [(top::Class::Kept, before, after)], "one landing, restart={restart}");
    }
}

#[test]
fn landing_subscribers_share_a_watch_until_the_final_unsubscribe() {
    let mut world = World::without_landing_file(349);
    world.adopt();
    for task in [51, 52] {
        world.event(top::Event::Subscribe { subscription: landing_subscription(task, b"main") });
    }
    world.run_for(3);
    let before = translate::commit(world.branch(b"main"));
    world.push_as(b"main", b"file", b"first landing", 2);
    let after = translate::commit(world.branch(b"main"));
    world.run_for(LANDING_POLL_BOUND);
    for task in [51, 52] {
        assert_eq!(landing_news(&world, task), [(top::Class::Kept, before, after)]);
    }
    let topic = landing_subscription(51, b"main").topic;
    world.event(top::Event::Unsubscribe { task: 51, topic: topic.clone() });
    // Task-name changes must retain the remaining subscription's watch too.
    world.event(top::Event::Names {
        task: 60,
        resources: Box::new([top::Name {
            forge: REPO.forge,
            repository: REPO.repository,
            what: top::What::Repository,
        }]),
    });
    world.event(top::Event::Unnamed { task: 60 });
    world.run_for(3);
    world.take_seen();
    world.push_as(b"main", b"file", b"second landing", 2);
    let next = translate::commit(world.branch(b"main"));
    world.run_for(LANDING_POLL_BOUND);
    assert_eq!(landing_news(&world, 51), []);
    assert_eq!(landing_news(&world, 52), [(top::Class::Kept, after, next)]);
    world.event(top::Event::Unsubscribe { task: 52, topic });
    world.run_for(3);
    let calls = world.calls();
    world.run_for(LANDING_POLL_BOUND);
    assert_eq!(world.calls(), calls, "the last subscriber leaves no poll behind");
}

#[test]
fn landing_subscriptions_admit_shared_watches_and_refuse_a_full_union() {
    use temper_engine_forge_world::LIMITS;
    let mut world = World::new(350);
    world.adopt();
    // Leave one of the client's resource slots for main; none of these names watches it.
    let names: Vec<_> = (1..LIMITS.client.resources)
        .map(|number| top::Name {
            forge: REPO.forge,
            repository: REPO.repository,
            what: top::What::Branch(Box::new([format!("other-{number}").into_bytes().into()])),
        })
        .collect();
    for (owner, names) in names.chunks(usize::try_from(LIMITS.resources_per_task).expect("fixture count")).enumerate() {
        world.event(top::Event::Names {
            task: 60 + u64::try_from(owner).expect("fixture owner"),
            resources: names.into(),
        });
    }
    for task in [51, 52] {
        world.event(top::Event::Subscribe { subscription: landing_subscription(task, b"main") });
    }
    world.run_for(3);
    for task in [51, 52] {
        assert!(
            world
                .stored()
                .contains_key(&top::Key::Subscription { task, topic: landing_subscription(task, b"main").topic })
        );
    }
    world.take_seen();
    let subscription = landing_subscription(53, b"overflow");
    let key = top::Key::Subscription { task: 53, topic: subscription.topic.clone() };
    world.event(top::Event::Subscribe { subscription });
    assert!(world.seen().iter().any(|request| matches!(request, top::Request::ResourceRefused {
        task: 53, cause: top::RefusalCause::Limit { member: "forge.client.resources", configured, needed }, ..
    } if *configured == u64::from(LIMITS.client.resources) && *needed == u64::from(LIMITS.client.resources) + 1)));
    assert!(!world.stored().contains_key(&key), "a refused watch must retain no subscription");
}

const OUTAGE_CHANGE: u64 = 51;
const OUTAGE_BRANCH: &[u8] = b"temper/51";
const OUTAGE_SPAN: skein_lib::Duration = skein_lib::Duration::from_secs(180);

fn pending_ci_change() -> (World, skein_forge::api::Commit) {
    let mut world = World::new(292);
    world.adopt();
    world.produce(OUTAGE_BRANCH);
    let pull = world.open_pull(OUTAGE_BRANCH, b"main");
    world.status(OUTAGE_BRANCH, skein_fake_forge_domain::api::Check::Pending);
    let head = translate::commit(world.branch(OUTAGE_BRANCH));
    let mut row = change_row();
    row.pull = Some(pull);
    row.change.state = change::State::Checking { head };
    row.change.last_head = Some(head);
    row.change.since = world.wall();
    world.event(top::Event::Change { row });
    world.event(top::Event::Subscribe {
        subscription: top::Subscriber {
            named: false,
            task: OUTAGE_CHANGE,
            number: 1,
            topic: top::Topic::Ci { repository: REPO, head },
            own_change: None,
            goal_tasks: None,
            paths: Box::new([]),
        },
    });
    world.run_for(1);
    world.take_seen();
    (world, head)
}

fn request_pending_ci_step(world: &mut World, entry: u64) {
    world.event(top::Event::StepChange {
        merge_job: false,
        task: OUTAGE_CHANGE,
        entry,
        heard: change::Heard {
            review_request: None,
            closer_waiting: false,
            start_conflict: None,
            lacking: None,
            spend: None,
            delegate: change::Status::Passed,
            delegate_running: false,
            flake: false,
            no_test: false,
            delegate_live: false,
            effect: change::EffectResult::None,
            released: false,
            cancelled: false,
        },
        gates: Box::new([]),
        queue_repair_active: false,
        pending: Box::new([]),
        kept: false,
    });
}

#[test]
fn a_change_rides_a_long_forge_outage_and_reads_ci_posted_without_a_delivery() {
    use skein_fake_forge_domain::api::Check;
    let (mut world, head) = pending_ci_change();
    let from = world.wall();
    assert!(OUTAGE_SPAN > temper_engine_forge_world::LIMITS.change_policy.stall);
    assert!(OUTAGE_SPAN > temper_engine_forge_world::LIMITS.client.lifetime);
    let until = Wall::from_nanos(from.as_nanos() + OUTAGE_SPAN.as_nanos());
    world.unavailable(from, until);
    request_pending_ci_step(&mut world, 1);
    world.run_for(90);
    assert!(matches!(world.change(OUTAGE_CHANGE).change.state, change::State::Checking { .. }));
    world.status(OUTAGE_BRANCH, Check::Passed); // no hook or Hint reaches the connector
    world.run_to(until);
    assert!(matches!(world.change(OUTAGE_CHANGE).change.state, change::State::Checking { .. }));
    world.run_for(60);
    let recovered = world.take_seen();
    assert!(recovered.iter().any(|r| matches!(r, top::Request::News { news: top::News::Ci { head: seen, status: skein_forge::api::Ci::Passed }, .. } if *seen == head)), "forge back refreshes the subscription: {recovered:?}");
    assert!(
        !recovered.iter().any(|r| matches!(
            r,
            top::Request::ResourceRefused { .. }
                | top::Request::LostReadFailed { .. }
                | top::Request::ChangeDecision {
                    decision: change::Decision::Hold(_) | change::Decision::Delegate(change::Delegate::Repair(_)),
                    ..
                }
        )),
        "an outage is not a failure: {recovered:?}"
    );
    let mut landed = None;
    for entry in 2..20 {
        let decision = change_step(&mut world, entry, change::Status::Passed, Box::new([]));
        assert!(
            !matches!(decision, change::Decision::Hold(_) | change::Decision::Delegate(change::Delegate::Repair(_))),
            "{decision:?}"
        );
        if let change::Decision::Finish { merge } = decision {
            landed = Some(merge);
            break;
        }
    }
    assert_eq!(landed, Some(translate::commit(world.branch(b"main"))));
    assert_eq!(world.writes(), 1, "one merge, no duplicate effect");
    assert_eq!(world.change(OUTAGE_CHANGE).change.repairs, 0);
    assert!(world.hints().is_empty(), "no delivery supplied the green status");
}

#[test]
fn an_outage_moves_a_checking_changes_reported_stall() {
    use jig_domain_core::{AtBound, Bound, ReportedBound, Thing, Unbounded, WaitKind, WaitObject, reported_wait};
    use skein_lib::{Duration, List, Time};
    use temper_client_protocol_wire::waits::{CHANGE_CHECKING, THING_FORGE};
    use temper_engine_forge_world::LIMITS;

    const FIRST_READ: Duration = Duration::from_secs(8);
    const BEFORE_OUTAGE: u64 = 5;
    const SLOW_READ: Duration = Duration::from_secs(40);

    let (mut world, _) = pending_ci_change();
    // Count part of the gather's stall before the forge stops answering.
    world.slow_calls(FIRST_READ);
    request_pending_ci_step(&mut world, 1);
    world.run_for(BEFORE_OUTAGE);
    let [prior] = world.wait_report(OUTAGE_CHANGE) else { panic!("one checking wait before outage") };
    let origin = prior.since;
    let ReportedBound::At { at: before, then: AtBound::Hold } = prior.bound else {
        panic!("checking is bounded by a hold: {prior:?}");
    };
    let from = world.wall();
    let until = Wall::from_nanos(from.as_nanos() + OUTAGE_SPAN.as_nanos());
    assert!(origin < from && from < before && before < until, "outage interrupts a counting stall");
    world.unavailable(from, until);
    let things = List::from_boxed(Box::new([Thing { what: THING_FORGE, number: u64::from(REPO.forge), owner: None }]));
    for at in [before, until] {
        world.run_to(at);
        let started = world.outage_since().expect("forge recorded the outage");
        assert!(started > origin);
        let [report] = world.wait_report(OUTAGE_CHANGE) else { panic!("one checking wait during outage") };
        let record = reported_wait(OUTAGE_CHANGE, report, report.since, LIMITS.waits, None);
        assert_eq!(record.kind, WaitKind::Step);
        assert_eq!(record.object, WaitObject::Procedure { step: CHANGE_CHECKING, things: things.clone() });
        assert_eq!(record.since, started.max(origin));
        assert_eq!(record.bound, Bound::None(Unbounded::Outage));
        world.check().expect("whole at the outage's quiet point");
    }
    let started = world.outage_since().expect("still waiting for the forge's answer");
    // The forge answers again, but the gather still has reads to finish.
    world.slow_calls(SLOW_READ);
    let horizon = Time::from_nanos(until.as_nanos() + LIMITS.client.poll_max.as_nanos() + SLOW_READ.as_nanos());
    while world.outage_since().is_some() {
        assert!(world.step_until(horizon), "forge answers before the horizon");
    }
    let answered = world.wall();
    world.run_to(answered);
    let moved = Wall::from_nanos(before.as_nanos() + (answered.as_nanos() - started.as_nanos()));
    let [report] = world.wait_report(OUTAGE_CHANGE) else { panic!("one checking wait after the answer") };
    assert_eq!(report.since, origin);
    assert_eq!(
        report.bound,
        ReportedBound::At { at: moved, then: AtBound::Hold },
        "origin {origin:?}, old bound {before:?}, outage {started:?} to {answered:?}: {report:?}"
    );
    world.run_to(moved);
    let change::State::Held { hold, .. } = &world.change(OUTAGE_CHANGE).change.state else {
        panic!("checking holds at its moved bound: {:?}", world.change(OUTAGE_CHANGE).change.state);
    };
    assert_eq!((hold.cause, hold.since), (change::Cause::Stalled, moved));
    assert!(world.wait_report(OUTAGE_CHANGE).is_empty(), "the hold clears the report");
}

#[test]
fn a_ci_subscription_reads_its_head_and_restarts_without_repeating_old_news() {
    let mut world = World::new(94);
    world.adopt();
    world.produce(b"temper/51");
    world.status(b"temper/51", skein_fake_forge_domain::api::Check::Passed);
    let head = temper_engine_forge_world::translate::commit(world.branch(b"temper/51"));
    let topic = top::Topic::Ci { repository: REPO, head };
    world.event(top::Event::Subscribe {
        subscription: top::Subscriber {
            named: false,
            task: 51,
            number: 1,
            topic,
            own_change: None,
            goal_tasks: None,
            paths: Box::new([]),
        },
    });
    world.run_for(2);
    assert!(world.seen().iter().any(|request| matches!(request, top::Request::News { task: 51, news: top::News::Ci { head: seen, .. }, .. } if *seen == head)));
    world.take_seen();
    world.restart();
    world.run_for(2);
    assert!(
        !world
            .seen()
            .iter()
            .any(|request| matches!(request, top::Request::News { task: 51, news: top::News::Ci { .. }, .. }))
    );
    world.status(b"temper/51", skein_fake_forge_domain::api::Check::Failed);
    world.event(top::Event::Hint {
        hint: skein_forge::api::Hint { repository: REPO, change: skein_forge::api::Change::Commit(head), key: None },
    });
    world.run_for(2);
    assert!(world.seen().iter().any(|request| matches!(
        request,
        top::Request::News { task: 51, news: top::News::Ci { status: skein_forge::api::Ci::Failed, .. }, .. }
    )));
    assert!(matches!(
        world.stored().get(&top::Key::Ci { repository: REPO, head }),
        Some(top::Stored::Ci(top::CiState { status: skein_forge::api::Ci::Failed, .. }))
    ));
}

const CANCEL_REASON: &[u8] = b"The new direction defers this work.";
const RELEASE_TASK: u64 = 51;

fn release_reason_key() -> Box<[u8]> {
    top::purpose::EffectPurpose::Release { task: RELEASE_TASK, resource: Box::from(b"reason".as_slice()) }
        .key(b"world", temper_engine_forge_world::LIMITS.client.op_bytes)
        .expect("reason key fits")
}

/// A cancelled change owns one pull and its pushed branch.
fn cancelled_pull(world: &mut World) -> u64 {
    world.adopt();
    world.produce(b"temper/51");
    let pull = world.open_pull(b"temper/51", b"main");
    let mut row = change_row();
    row.pull = Some(pull);
    world.event(top::Event::Change { row });
    let name = top::Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: top::What::Branch(Box::new([Box::from(&b"temper"[..]), Box::from(&b"51"[..])])),
    };
    world.event(top::Event::Hold { entry: 0, task: RELEASE_TASK, resource: name, from: None });
    world.take_seen();
    world.observations();
    pull
}

fn cancel_pull(world: &mut World, reason: &[u8]) {
    world.event(top::Event::Release {
        task: RELEASE_TASK,
        root: RELEASE_TASK,
        ending: top::ReleaseEnding::Cancelled,
        reason: Some(Box::from(reason)),
        entry: 10,
    });
    world.event(top::Event::Committed { entry: 10 });
}

fn finish_cancel(world: &mut World) {
    // The reason's terminal allows the close, then the branch deletion.
    for entry in [11, 12] {
        world.event(top::Event::ContinueRelease { task: RELEASE_TASK, entry });
        world.event(top::Event::Committed { entry });
        world.run_for(5);
    }
    world.event(top::Event::ContinueRelease { task: RELEASE_TASK, entry: 13 });
    assert!(world.seen().iter().any(|request| matches!(
        request,
        top::Request::Up(contract::Up::Effects(contract::effects::Up::Released { task: RELEASE_TASK }))
    )));
}

#[test]
fn cancelling_a_change_comments_its_reason_then_closes_its_pull_and_deletes_its_branch() {
    use skein_forge::api::{Op, Write};
    let mut world = World::new(93);
    let pull = cancelled_pull(&mut world);
    world.take_calls();
    cancel_pull(&mut world, CANCEL_REASON);
    world.run_for(5);
    finish_cancel(&mut world);
    let writes: Vec<_> = world
        .take_calls()
        .into_iter()
        .filter_map(|op| match op {
            Op::Write(write) => Some(write),
            Op::Read(_) => None,
        })
        .collect();
    let key = release_reason_key();
    assert_eq!(
        writes,
        vec![
            Write::Post { number: pull, key, body: Box::from(CANCEL_REASON) },
            Write::Close { number: pull },
            Write::DeleteBranch { branch: Box::from(b"temper/51".as_slice()) },
        ]
    );
    assert!(!world.seen().iter().any(|request| matches!(
        request,
        top::Request::ChangeDecision { decision: change::Decision::Hold(_), .. }
            | top::Request::Drift { task: RELEASE_TASK, .. }
    )));
    assert_eq!(world.writes(), 3);
}

#[test]
fn a_restart_after_the_reason_is_posted_posts_it_once() {
    use skein_fake_forge_domain::Observation;
    let mut world = World::new(93);
    let pull = cancelled_pull(&mut world);
    cancel_pull(&mut world, CANCEL_REASON);
    world.run_until_posted();
    assert!(matches!(world.stored().get(&top::Key::Release(RELEASE_TASK)),
        Some(top::Stored::Release(row)) if row.comment.as_deref() == Some(CANCEL_REASON) && row.pending.is_some()));
    world.restart();
    world.run_for(60);
    finish_cancel(&mut world);
    let comments: Vec<_> = world
        .observations()
        .into_iter()
        .filter_map(
            |record| if let Observation::Commented { number, body, .. } = record { Some((number, body)) } else { None },
        )
        .collect();
    assert_eq!(comments.len(), 1);
    assert_eq!(comments[0].0, pull);
    // The independent forge retains the protocol's embedded identity marker.
    let key = release_reason_key();
    assert_eq!(comments[0].1, temper_engine_forge_world::translate::keyed(&key, CANCEL_REASON));
    assert_eq!(world.writes(), 3);
}

#[test]
fn a_permanently_failed_reason_post_still_closes_and_releases() {
    let mut world = World::new(93);
    cancelled_pull(&mut world);
    world.permission(skein_fake_forge_domain::api::Permission::Read);
    cancel_pull(&mut world, CANCEL_REASON);
    world.run_for(5);
    assert!(matches!(world.stored().get(&top::Key::Release(RELEASE_TASK)),
        Some(top::Stored::Release(row)) if row.comment.is_none() && !row.failed && row.close_pull.is_some()));
    world.permission(skein_fake_forge_domain::api::Permission::Write);
    finish_cancel(&mut world);
}

#[test]
fn cancelling_an_unproduced_change_leaves_only_the_two_existing_pulls() {
    use skein_fake_forge_domain::Observation;
    let mut world = World::new(93);
    world.adopt();
    for branch in [b"temper/x3".as_slice(), b"temper/a1"] {
        world.produce(branch);
        world.open_pull(branch, b"main");
    }
    world.event(top::Event::Release {
        task: RELEASE_TASK,
        root: RELEASE_TASK,
        ending: top::ReleaseEnding::Cancelled,
        reason: Some(Box::from(CANCEL_REASON)),
        entry: 10,
    });
    world.run_for(5);
    let pulls: Vec<_> = world
        .observations()
        .into_iter()
        .filter_map(|record| if let Observation::Opened { number, .. } = record { Some(number) } else { None })
        .collect();
    assert_eq!(pulls, [1, 2], "cancelling a plan without a pull opens none");
    assert!(world.seen().iter().any(|request| matches!(
        request,
        top::Request::Up(contract::Up::Effects(contract::effects::Up::Released { task: RELEASE_TASK }))
    )));
}

#[test]
fn releases_without_a_cancelled_pull_post_no_reason() {
    for ending in [top::ReleaseEnding::Cancelled, top::ReleaseEnding::Done, top::ReleaseEnding::Failed] {
        let mut world = World::new(93);
        world.adopt();
        if ending != top::ReleaseEnding::Cancelled {
            world.produce(b"temper/51");
            let pull = world.open_pull(b"temper/51", b"main");
            let mut row = change_row();
            row.pull = Some(pull);
            world.event(top::Event::Change { row });
        }
        world.take_calls();
        world.event(top::Event::Release {
            task: RELEASE_TASK,
            root: RELEASE_TASK,
            ending,
            reason: Some(Box::from(CANCEL_REASON)),
            entry: 10,
        });
        world.run_for(5);
        assert!(
            !world
                .take_calls()
                .iter()
                .any(|op| matches!(op, skein_forge::api::Op::Write(skein_forge::api::Write::Post { .. })))
        );
        assert!(world.seen().iter().any(|request| matches!(
            request,
            top::Request::Up(contract::Up::Effects(contract::effects::Up::Released { task: RELEASE_TASK }))
        )));
    }
}

/// A change watches its branch and its pull (domain/forge/keeping-up.md 1): the Closed
/// its own cancellation wrote is no drift (8.6), before or after its outcome.
fn watched_change(world: &mut World) -> (u64, top::Name) {
    world.adopt();
    world.produce(b"temper/51");
    let pull = world.open_pull(b"temper/51", b"main");
    let mut row = change_row();
    row.pull = Some(pull);
    world.event(top::Event::Change { row });
    let name = top::Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: top::What::Branch(Box::new([Box::from(&b"temper"[..]), Box::from(&b"51"[..])])),
    };
    let watched = top::Name { forge: REPO.forge, repository: REPO.repository, what: top::What::Pull(pull) };
    world.event(top::Event::Names { task: 51, resources: Box::new([name.clone(), watched]) });
    world.event(top::Event::Hold { entry: 0, task: 51, resource: name.clone(), from: None });
    world.run_for(60);
    world.take_seen();
    (pull, name)
}

#[test]
fn a_cancelled_change_watching_its_pull_deletes_its_branch_past_its_own_close() {
    let mut world = World::new(94);
    let (pull, _) = watched_change(&mut world);
    world.event(top::Event::Release {
        task: 51,
        root: 51,
        ending: top::ReleaseEnding::Cancelled,
        reason: None,
        entry: 10,
    });
    world.event(top::Event::Committed { entry: 10 });
    // Past the Close's outcome, the pull's keep reads it Closed.
    world.run_for(60);
    let Some(top::Stored::ChangeHot(row)) = world.stored().get(&top::Key::ChangeHot(51)) else { panic!("change kept") };
    assert_eq!(row.pull, Some(pull));
    assert!(!world.seen().iter().any(|request| matches!(request, top::Request::Drift { task: 51, .. })));
    world.event(top::Event::ContinueRelease { task: 51, entry: 11 });
    assert!(matches!(
        world.stored().get(&top::Key::Entry(11)),
        Some(top::Stored::Entry {
            entry: skein_forge_client::Entry {
                effect: skein_forge_client::Effect { write: skein_forge::api::Write::DeleteBranch { .. }, .. },
                ..
            },
            held: false,
        })
    ));
    world.event(top::Event::Committed { entry: 11 });
    world.run_for(5);
    world.event(top::Event::ContinueRelease { task: 51, entry: 12 });
    assert!(world.seen().iter().any(|request| matches!(
        request,
        top::Request::Up(contract::Up::Effects(contract::effects::Up::Released { task: 51 }))
    )));
    assert!(!world.seen().iter().any(|request| matches!(request, top::Request::Drift { task: 51, .. })));
    assert_eq!(world.writes(), 2);
}

#[test]
fn another_partys_close_during_a_cancel_is_taken_as_the_cancels_own() {
    let mut world = World::new(96);
    let (pull, _) = watched_change(&mut world);
    world.event(top::Event::Release {
        task: 51,
        root: 51,
        ending: top::ReleaseEnding::Cancelled,
        reason: None,
        entry: 10,
    });
    // The change is ending: a close before temper's own needs no hold.
    world.close(pull);
    world.run_for(60);
    world.event(top::Event::Committed { entry: 10 });
    world.run_for(60);
    assert!(!world.seen().iter().any(|request| matches!(request, top::Request::Drift { task: 51, .. })));
    world.event(top::Event::ContinueRelease { task: 51, entry: 11 });
    world.event(top::Event::Committed { entry: 11 });
    world.run_for(5);
    world.event(top::Event::ContinueRelease { task: 51, entry: 12 });
    assert!(world.seen().iter().any(|request| matches!(
        request,
        top::Request::Up(contract::Up::Effects(contract::effects::Up::Released { task: 51 }))
    )));
}

#[test]
fn a_live_change_watching_its_pull_reports_another_partys_close_as_drift() {
    let mut world = World::new(95);
    let (pull, name) = watched_change(&mut world);
    world.close(pull);
    world.run_for(60);
    assert!(world.seen().iter().any(|request| matches!(request,
        top::Request::Drift { task: 51, resource } if resource == &name)));
    let Some(top::Stored::Hold(hold)) = world.stored().get(&top::Key::Hold(name)) else { panic!("held change") };
    assert_eq!(hold.drift.as_ref().expect("closed pull details").change, top::DriftChange::PullClosed { number: pull });
    assert_eq!(world.writes(), 0);
}

fn wakes(world: &World) -> usize {
    world.seen().iter().filter(|request| matches!(request, top::Request::WakeProcedure { task: 51 })).count()
}

#[test]
fn a_watched_pulls_unchanged_polls_wake_its_change_no_more() {
    let mut world = World::new(97);
    watched_change(&mut world);
    let calls = world.calls();
    world.run_for(600);
    // The keep keeps polling, but the gather has nothing new to read (8.3).
    assert!(world.calls() > calls, "the pull is polled");
    assert_eq!(wakes(&world), 0);
}

#[test]
fn a_watched_pulls_ci_at_the_same_head_wakes_its_change() {
    let mut world = World::new(98);
    watched_change(&mut world);
    let head = world.branch(b"temper/51");
    // The fixture's head already passes: a failure is the change in CI.
    world.status(b"temper/51", skein_fake_forge_domain::api::Check::Failed);
    world.run_for(600);
    assert_eq!(world.branch(b"temper/51"), head);
    assert!(wakes(&world) >= 1, "CI without a delivery wakes: {:?}", world.seen());
}

#[test]
fn a_watched_pulls_mergeable_turning_true_at_the_same_head_wakes_its_change() {
    let mut world = World::new(99);
    let (pull, _) = watched_change(&mut world);
    let head = world.branch(b"temper/51");
    world.check_pull(pull, skein_lib::Duration::from_secs(120));
    world.run_for(60);
    world.take_seen();
    // The forge finishes checking: mergeable alone changes.
    world.run_for(120);
    assert_eq!(world.branch(b"temper/51"), head);
    assert!(wakes(&world) >= 1, "mergeable without a delivery wakes: {:?}", world.seen());
}

#[test]
#[expect(clippy::too_many_lines, reason = "one story follows the held branch across a move and its reread")]
fn an_external_move_of_a_held_branch_is_reported_as_drift() {
    let mut world = World::new(31);
    world.adopt();
    let name = top::Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: top::What::Branch(Box::new([Box::from(&b"temper"[..]), Box::from(&b"51"[..])])),
    };
    world.event(top::Event::Change { row: change_row() });
    world.event(top::Event::Names { task: 51, resources: Box::new([name.clone()]) });
    world.event(top::Event::Hold { entry: 0, task: 51, resource: name.clone(), from: None });
    world.run_for(1);
    world.event(top::Event::Claim {
        designs: Box::new([]),
        task: 51,
        attempt: 1,
        writes: Box::new([name.clone()]),
        holders: Box::new([]),
    });
    let pushed = world.push_new_attempt(&name, (51, 1), CHANGE_BRANCH);
    world.event(top::Event::Finished { task: 51, attempt: 1, lost: false });
    world.event(top::Event::Answered { task: 51, attempt: 1, pushed: Box::new([(name.clone(), pushed, true)]) });
    world.run_for(1);
    world.take_seen();
    world.push(b"temper/51", b"outside");
    world.event(top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: REPO,
            change: skein_forge::api::Change::Branch(Box::from(&b"temper/51"[..])),
            key: None,
        },
    });
    world.run_for(5);
    assert!(world.seen().iter().any(|event| matches!(event,
        top::Request::Drift { task: 51, resource } if resource == &name)));
    let Some(top::Stored::Hold(hold)) = world.stored().get(&top::Key::Hold(name.clone())) else {
        panic!("affected hold");
    };
    assert!(
        matches!(hold.drift.as_ref(), Some(top::Drift { at, change: top::DriftChange::Branch { expected, observed: Some(_) } }) if *expected == pushed && *at > Wall::EPOCH)
    );
    world.take_seen();
    world.event(top::Event::StepChange {
        merge_job: false,
        task: 51,
        entry: 10,
        heard: change::Heard {
            delegate_running: false,
            flake: false,
            no_test: false,
            delegate_live: false,
            review_request: None,
            closer_waiting: false,
            start_conflict: None,
            lacking: None,
            spend: None,
            delegate: change::Status::Passed,
            effect: change::EffectResult::None,
            released: false,
            cancelled: false,
        },
        gates: Box::new([]),
        queue_repair_active: false,
        pending: Box::new([]),
        kept: false,
    });
    world.run_for(1);
    assert!(world.seen().iter().any(|event| matches!(
        event,
        top::Request::ChangeDecision { task: 51, decision: change::Decision::Hold(change::Cause::BranchMoved), .. }
    )));
    world.event(top::Event::ReleaseChange { task: 51, release: None });
    world.take_seen();
    world.event(top::Event::StepChange {
        merge_job: false,
        task: 51,
        entry: 11,
        heard: change::Heard {
            delegate_running: false,
            flake: false,
            no_test: false,
            delegate_live: false,
            review_request: None,
            closer_waiting: false,
            start_conflict: None,
            lacking: None,
            spend: None,
            delegate: change::Status::Passed,
            effect: change::EffectResult::None,
            released: true,
            cancelled: false,
        },
        gates: Box::new([]),
        queue_repair_active: false,
        pending: Box::new([]),
        kept: false,
    });
    world.run_for(1);
    assert!(!world.seen().iter().any(|event| matches!(
        event,
        top::Request::ChangeDecision { task: 51, decision: change::Decision::Hold(change::Cause::BranchMoved), .. }
    )));
}

#[test]
fn a_released_opening_move_on_a_requesters_branch_opens_before_ci() {
    const BRANCH: &[u8] = b"temper/1/g1";
    let mut world = World::new(293);
    world.adopt();
    world.landing_ci(b"main", true);
    world.produce_on(BRANCH, b"main");
    let prior = translate::commit(world.branch(BRANCH));
    let name = top::Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: top::What::Branch(Box::new([
            Box::from(b"temper".as_slice()),
            Box::from(b"1".as_slice()),
            Box::from(b"g1".as_slice()),
        ])),
    };
    world.event(top::Event::Hold { entry: 0, task: 1, resource: name, from: None });
    world.run_for(1);
    let mut row = change_row();
    row.branch = BRANCH.into();
    row.change.state = change::State::Opening { requested: false };
    row.change.last_head = Some(prior);
    row.change.since = world.wall();
    world.event(top::Event::Change { row });
    world.push(BRANCH, b"moved before opening");
    let head = translate::commit(world.branch(BRANCH));
    assert_ne!(head, prior);
    assert_eq!(
        change_step(&mut world, 1, change::Status::Passed, Box::new([])),
        change::Decision::Hold(change::Cause::BranchMoved)
    );
    let change::State::Held { was, hold } = &world.change(51).change.state else { panic!("held at opening") };
    assert_eq!(**was, change::State::Opening { requested: false });
    assert_eq!(hold.cause, change::Cause::BranchMoved);
    assert_eq!(world.change(51).pull, None);
    world.status(BRANCH, skein_fake_forge_domain::api::Check::Pending);
    world.event(top::Event::ReleaseChange { task: 51, release: None });
    world.take_calls();
    assert_eq!(
        change_step_with_release(&mut world, 2, change::Status::Passed, Box::new([]), true),
        change::Decision::Effect(change::Effect::Open)
    );
    assert_eq!(world.change(51).change.last_head, Some(head));
    assert_eq!(world.change(51).change.state, change::State::Opening { requested: true });
    assert!(
        world.take_calls().iter().any(|op| matches!(op,
            skein_forge::api::Op::Write(skein_forge::api::Write::OpenPull { head, base, .. })
                if head.as_ref() == BRANCH && base.as_ref() == b"main"
        )),
        "the create-pull request reaches the forge before checking"
    );
    let checking = change_step(&mut world, 3, change::Status::Passed, Box::new([]));
    assert!(matches!(checking, change::Decision::Wait { .. }), "CI pending: {checking:?}");
    assert!(world.change(51).pull.is_some());
    assert_eq!(world.change(51).change.state, change::State::Checking { head });
    world.status(BRANCH, skein_fake_forge_domain::api::Check::Passed);
    let mut landed = None;
    for entry in 4..16 {
        if let change::Decision::Finish { merge } = change_step(&mut world, entry, change::Status::Passed, Box::new([]))
        {
            landed = Some(merge);
            break;
        }
    }
    assert_eq!(landed, Some(translate::commit(world.branch(b"main"))));
    assert_eq!(world.writes(), 2, "one pull opened, one merge");
}

#[test]
fn idle_forge_call_cost_does_not_follow_old_issue_history() {
    let issue = top::Name { forge: REPO.forge, repository: REPO.repository, what: top::What::Issue(1) };
    let mut small = World::without_landing_file(47);
    small.preload_history(2);
    small.adopt();
    small.event(top::Event::Names {
        task: 1,
        resources: Box::new([
            top::Name {
                forge: REPO.forge,
                repository: REPO.repository,
                what: top::What::Branch(Box::new([Box::from(&b"main"[..])])),
            },
            issue.clone(),
        ]),
    });
    small.run_for(60);
    let before = small.calls();
    small.run_for(60);
    let small_cost = small.calls() - before;

    let mut large = World::without_landing_file(47);
    large.preload_history(20);
    large.adopt();
    large.event(top::Event::Names {
        task: 1,
        resources: Box::new([
            top::Name {
                forge: REPO.forge,
                repository: REPO.repository,
                what: top::What::Branch(Box::new([Box::from(&b"main"[..])])),
            },
            issue,
        ]),
    });
    large.run_for(60);
    let before = large.calls();
    large.run_for(60);
    assert_eq!(large.calls() - before, small_cost);
}

#[test]
fn a_landing_wakes_overlapping_work_and_keeps_unrelated_news() {
    let mut world = World::new(53);
    world.adopt();
    let topic = top::Topic::Landings { repository: REPO, branch: Box::from(&b"main"[..]) };
    let name = top::Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: top::What::Branch(Box::new([Box::from(&b"main"[..])])),
    };
    world.event(top::Event::Names { task: 1, resources: Box::new([name]) });
    world.event(top::Event::Subscribe {
        subscription: top::Subscriber {
            named: false,
            task: 1,
            number: 1,
            topic: topic.clone(),
            own_change: None,
            goal_tasks: None,
            paths: Box::new([Box::from(&b"file"[..])]),
        },
    });
    world.event(top::Event::Subscribe {
        subscription: top::Subscriber {
            named: false,
            task: 2,
            number: 2,
            topic,
            own_change: None,
            goal_tasks: None,
            paths: Box::new([Box::from(&b"elsewhere"[..])]),
        },
    });
    world.run_for(1);
    world.take_seen();
    world.push(b"main", b"landed");
    world.event(top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: REPO,
            change: skein_forge::api::Change::Branch(Box::from(&b"main"[..])),
            key: None,
        },
    });
    world.run_for(5);
    assert!(world.seen().iter().any(|request| matches!(
        request,
        top::Request::News { task: 1, news: top::News::Landing { .. }, class: top::Class::Wakes, .. }
    )));
    assert!(world.seen().iter().any(|request| matches!(
        request,
        top::Request::News { task: 2, news: top::News::Landing { .. }, class: top::Class::Kept, .. }
    )));
    for (task, class) in [(1, top::Class::Wakes), (2, top::Class::Kept)] {
        assert_eq!(
            world
                .seen()
                .iter()
                .filter(|request| matches!(request,
            top::Request::News { task: found, news: top::News::Landing { .. }, class: found_class, .. }
                if *found == task && *found_class == class))
                .count(),
            1
        );
    }
    world.take_seen();
    for _ in 0..2 {
        world.event(top::Event::Hint {
            hint: skein_forge::api::Hint {
                repository: REPO,
                change: skein_forge::api::Change::Branch(Box::from(&b"main"[..])),
                key: None,
            },
        });
    }
    world.run_for(5);
    assert!(!world.seen().iter().any(|request| matches!(request, top::Request::News { .. })));
}

#[test]
fn new_projection_feeds_retain_unwritten_milestones_across_a_pending_write_and_restart() {
    let mut world = World::new(81);
    world.adopt();
    let view = issues::GoalView {
        phase: issues::Phase::Waiting,
        goal: 42,
        repository: u64::from(REPO.repository),
        title: Box::from("Goal"),
        goal_text: Box::from("Plan"),
        plan: Box::new([]),
        milestones: Box::new([issues::Milestone {
            key: issues::MilestoneKey::Lifecycle { task: 43, position: 1 },
            text: Box::from("First child ended"),
        }]),
        finished: None,
    };
    world.event(top::Event::Project { entry: 1, repository: REPO, view: view.clone() });
    let next = issues::GoalView {
        milestones: Box::new([issues::Milestone {
            key: issues::MilestoneKey::TaskRevision { task: 44, revision: 1 },
            text: Box::from("Second child amended"),
        }]),
        ..view
    };
    world.event(top::Event::Project { entry: 2, repository: REPO, view: next });
    world.restart();
    world.run_for(3);
    for entry in 3..8 {
        world.event(top::Event::ProjectDesired { entry, goal: 42 });
        if world.stored().get(&top::Key::Entry(entry)).is_some() {
            world.event(top::Event::Committed { entry });
            world.run_for(3);
        }
    }
    let Some(top::Stored::Issue(row)) = world.stored().get(&top::Key::Issue(42)) else { panic!("projection kept") };
    assert_eq!(row.state.milestones.len(), 2);
    assert_eq!(world.writes(), 3, "one issue and each immutable milestone once");
    let empty = issues::GoalView {
        phase: issues::Phase::Waiting,
        goal: 42,
        repository: u64::from(REPO.repository),
        title: Box::from("Goal"),
        goal_text: Box::from("Plan"),
        plan: Box::new([]),
        milestones: Box::new([]),
        finished: None,
    };
    world.event(top::Event::Project { entry: 9, repository: REPO, view: empty });
    assert_eq!(world.writes(), 3);
    assert!(!world.seen().iter().any(|event| matches!(event, top::Request::ProjectionFailed { .. })));
}

#[test]
fn goals_classify_landings_from_their_subtree_heads_and_planned_paths_after_restart() {
    let mut world = World::new(82);
    world.adopt();
    world.produce_file(b"temper/51", b"file", b"own change");
    let pull = world.open_pull(b"temper/51", b"main");
    let head = translate::commit(world.branch(b"temper/51"));
    let mut row = change_row();
    row.pull = Some(pull);
    row.change.last_head = Some(head);
    world.event(top::Event::Change { row });
    let topic = top::Topic::Landings { repository: REPO, branch: Box::from(&b"main"[..]) };
    let name = top::Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: top::What::Branch(Box::new([Box::from(&b"main"[..])])),
    };
    world.event(top::Event::Names { task: 42, resources: Box::new([name]) });
    for (task, own, paths) in [(42, 51, Vec::new()), (43, 53, vec![Box::from(&b"elsewhere"[..])]), (44, 54, Vec::new())]
    {
        world.event(top::Event::Subscribe {
            subscription: top::Subscriber {
                named: false,
                task,
                number: task,
                topic: topic.clone(),
                own_change: None,
                goal_tasks: Some(Box::new([own])),
                paths: paths.into_boxed_slice(),
            },
        });
    }
    world.run_for(3);
    world.restart();
    world.run_for(3);
    world.take_seen();
    world.push(b"main", b"landing");
    let hint = skein_forge::api::Hint {
        repository: REPO,
        change: skein_forge::api::Change::Branch(Box::from(&b"main"[..])),
        key: None,
    };
    world.event(top::Event::Hint { hint: hint.clone() });
    world.run_for(5);
    for (task, expected) in [(42, top::Class::Wakes), (43, top::Class::Kept), (44, top::Class::Kept)] {
        let news: Vec<_> = world
            .seen()
            .iter()
            .filter_map(|request| {
                if let top::Request::News { task: goal, class, news: top::News::Landing { .. }, .. } = request
                    && *goal == task
                {
                    Some(*class)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(news, [expected], "each goal receives one classified landing");
    }
    world.take_seen();
    world.event(top::Event::Hint { hint: hint.clone() });
    world.run_for(3);
    assert!(
        !world
            .seen()
            .iter()
            .any(|request| matches!(request, top::Request::News { news: top::News::Landing { .. }, .. }))
    );
    world.push(b"main", b"own landing");
    let landed = translate::commit(world.branch(b"main"));
    world.event(top::Event::Restore { record: top::Stored::Landed { commit: landed, task: 51 } });
    world.event(top::Event::Hint { hint });
    world.run_for(5);
    assert!(world.seen().iter().any(|request| matches!(
        request,
        top::Request::News { task: 42, class: top::Class::Kept, news: top::News::Landing { .. }, .. }
    )));
}

#[test]
fn a_restart_drops_goal_ci_topics_and_keeps_tasks_own_ci_subscriptions() {
    let mut world = World::new(83);
    world.adopt();
    world.produce(b"temper/51");
    let head = translate::commit(world.branch(b"temper/51"));
    let topic = top::Topic::Ci { repository: REPO, head };
    for (task, goal_tasks) in [(42, Some(Box::from([51]))), (43, None)] {
        world.event(top::Event::Subscribe {
            subscription: top::Subscriber {
                named: false,
                task,
                number: task,
                topic: topic.clone(),
                own_change: None,
                goal_tasks,
                paths: Box::new([]),
            },
        });
        assert!(world.stored().contains_key(&top::Key::Subscription { task, topic: topic.clone() }));
    }
    world.take_seen();
    world.restart();
    let dropped: Vec<_> = world
        .seen()
        .iter()
        .filter_map(|request| match request {
            top::Request::GoalUntopic { goal, topic: dropped } => Some((*goal, dropped.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(dropped, [(42, topic)], "drop the goal's core CI topic alone, keeping the task's own interest");
}

#[test]
fn an_outside_push_during_a_worker_slot_holds_the_task_with_evidence() {
    let mut world = World::new(130);
    world.adopt();
    let name = top::Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: top::What::Branch(Box::new([Box::from(&b"temper"[..]), Box::from(&b"51"[..])])),
    };
    world.event(top::Event::Names { task: 51, resources: Box::new([name.clone()]) });
    world.event(top::Event::Hold { entry: 0, task: 51, resource: name.clone(), from: None });
    world.run_for(1);
    world.event(top::Event::Claim {
        designs: Box::new([]),
        task: 51,
        attempt: 1,
        writes: Box::new([name.clone()]),
        holders: Box::new([]),
    });
    let before = world.push_new_attempt(&name, (51, 1), CHANGE_BRANCH);
    world.event(top::Event::Finished { task: 51, attempt: 1, lost: false });
    world.event(top::Event::Answered { task: 51, attempt: 1, pushed: Box::new([(name.clone(), before, true)]) });
    world.run_for(1);
    world.event(top::Event::Claim {
        designs: Box::new([]),
        task: 51,
        attempt: 2,
        writes: Box::new([name.clone()]),
        holders: Box::new([]),
    });
    world.push_as(b"temper/51", b"file", b"outside", 2);
    let after = temper_engine_forge_world::translate::commit(world.branch(b"temper/51"));
    world.event(top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: REPO,
            change: skein_forge::api::Change::BranchMoved {
                branch: Box::from(&b"temper/51"[..]),
                head: after,
                actor: 2,
            },
            key: None,
        },
    });
    world.run_for(5);
    let Some(top::Stored::Hold(hold)) = world.stored().get(&top::Key::Hold(name)) else { panic!("affected hold") };
    assert_eq!(
        hold.drift.as_ref().expect("outside push holds task").change,
        top::DriftChange::Branch { expected: before, observed: Some(after) }
    );
    assert!(hold.drift.as_ref().expect("drift").at > Wall::EPOCH);
}

#[test]
fn a_waiting_procedure_stepped_twice_on_unchanged_facts_keeps_its_decision_and_state() {
    let (mut world, head) = reviewed_change(true, change::Freshness::Exact);
    world.produce(b"temper/50");
    let front_head = translate::commit(world.branch(b"temper/50"));
    let mut front = change_row();
    front.branch = Box::from(&b"temper/50"[..]);
    front.task = 50;
    front.change.task = 50;
    front.priority = 0;
    front.change.state = change::State::Queued { head: front_head, ready_since: Wall::EPOCH };
    world.event(top::Event::Change { row: front });
    let gates = Box::new([change::GateReport { revision: 0, number: 9, head, status: change::Status::Passed }]);
    let first = change_step(&mut world, 100, change::Status::Passed, gates.clone());
    let before = world.stored().get(&top::Key::ChangeHot(51)).expect("procedure state").clone();
    let second = change_step(&mut world, 101, change::Status::Passed, gates);
    assert_eq!(first, change::Decision::Wait { until: None });
    assert_eq!(second, first);
    assert_eq!(world.stored().get(&top::Key::ChangeHot(51)), Some(&before));
    assert_eq!(world.writes(), 0);
}

#[test]
fn dropping_a_completed_section_frees_it_and_its_token_can_be_reused() {
    let mut world = World::new(131);
    world.adopt();
    world.produce(b"temper/51");
    let pull = world.open_pull(b"temper/51", b"main");
    let head = translate::commit(world.branch(b"temper/51"));
    let mut row = change_row();
    row.pull = Some(pull);
    row.change.last_head = Some(head);
    world.event(top::Event::Change { row });
    let section = Token::new(96);
    let gather = || top::Event::GatherBriefHeld {
        section,
        source: top::BriefSource::Pull {
            item: top::BriefItem { repository: REPO.repository, number: pull },
            head: top::BriefCommit(head),
        },
        parts: 1,
        bytes: 512,
        max_job_bytes: 0,
    };
    world.take_seen();
    world.event(gather());
    world.run_for(5);
    assert!(world.seen().iter().any(|request| matches!(request,
        top::Request::BriefSized { section: found, size: Ok(_) } if *found == section)));
    world.take_seen();
    world.event(top::Event::DropBrief { section });
    world.event(top::Event::TakeBrief { section });
    assert_eq!(world.seen(), &[top::Request::BriefTaken { section, bytes: None }]);
    world.take_seen();
    world.event(gather());
    world.run_for(5);
    assert!(world.seen().iter().any(|request| matches!(request,
        top::Request::BriefSized { section: found, size: Ok(_) } if *found == section)));
    world.take_seen();
    world.event(top::Event::TakeBrief { section });
    assert!(world.seen().iter().any(|request| matches!(request,
        top::Request::BriefTaken { section: found, bytes: Some(_) } if *found == section)));
    world.take_seen();
    world.event(top::Event::TakeBrief { section });
    assert_eq!(world.seen(), &[top::Request::BriefTaken { section, bytes: None }]);
}

#[test]
fn a_lost_run_confirms_its_unreported_forward_head_by_fresh_reads() {
    let mut world = World::new(132);
    world.adopt();
    let name = top::Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: top::What::Branch(Box::new([Box::from(&b"temper"[..]), Box::from(&b"51"[..])])),
    };
    world.event(top::Event::Names { task: 51, resources: Box::new([name.clone()]) });
    world.event(top::Event::Hold { entry: 0, task: 51, resource: name.clone(), from: None });
    world.event(top::Event::Claim {
        designs: Box::new([]),
        task: 51,
        attempt: 1,
        writes: Box::new([name.clone()]),
        holders: Box::new([]),
    });
    let first = world.push_new_attempt(&name, (51, 1), CHANGE_BRANCH);
    world.event(top::Event::Answered { task: 51, attempt: 1, pushed: Box::new([(name.clone(), first, true)]) });
    world.run_for(1);
    world.event(top::Event::Claim {
        designs: Box::new([]),
        task: 51,
        attempt: 2,
        writes: Box::new([name.clone()]),
        holders: Box::new([]),
    });
    let head = world.push_attempt(&name, (51, 2), CHANGE_BRANCH, b"file", b"unreported work");
    let calls = world.calls();
    world.event(top::Event::Lost { task: 51, attempt: 2 });
    world.run_for(5);
    assert!(world.calls() >= calls + 2, "head read and ancestry comparison");
    let Some(top::Stored::Hold(hold)) = world.stored().get(&top::Key::Hold(name.clone())) else {
        panic!("hold retained")
    };
    assert_eq!(hold.writer, None);
    assert_eq!(hold.drift, None);
    let Some(top::Stored::BranchHead(recorded)) = world.stored().get(&top::Key::BranchHead(name)) else {
        panic!("head confirmed")
    };
    assert_eq!(recorded.commit, head);
    assert!(recorded.owned);
}

#[test]
fn a_lost_claim_before_its_first_push_releases_the_absent_branch_writer() {
    let mut world = World::new(133);
    world.adopt();
    let name = top::Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: top::What::Branch(Box::new([b"temper".as_slice().into(), b"51".as_slice().into()])),
    };
    world.event(top::Event::Names { task: 51, resources: Box::new([name.clone()]) });
    world.event(top::Event::Hold { entry: 0, task: 51, resource: name.clone(), from: None });
    world.event(top::Event::Claim {
        designs: Box::new([]),
        task: 51,
        attempt: 1,
        writes: Box::new([name.clone()]),
        holders: Box::new([]),
    });
    world.take_seen();
    world.event(top::Event::Lost { task: 51, attempt: 1 });
    world.run_for(5);
    let Some(top::Stored::Hold(hold)) = world.stored().get(&top::Key::Hold(name.clone())) else {
        panic!("hold retained")
    };
    assert_eq!(hold.writer, None);
    assert_eq!(hold.drift, None);
    assert!(!world.stored().contains_key(&top::Key::BranchHead(name)));
    assert!(!world.seen().iter().any(|request| matches!(request, top::Request::Drift { .. })));
}

#[test]
fn a_lost_writer_restarts_its_unfinished_fresh_read_before_releasing() {
    let mut world = World::new(137);
    world.adopt();
    let name = top::Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: top::What::Branch(Box::new([b"temper".as_slice().into(), b"53".as_slice().into()])),
    };
    world.event(top::Event::Names { task: 53, resources: Box::new([name.clone()]) });
    world.event(top::Event::Hold { entry: 0, task: 53, resource: name.clone(), from: None });
    world.event(top::Event::Claim {
        designs: Box::new([]),
        task: 53,
        attempt: 1,
        writes: Box::new([name.clone()]),
        holders: Box::new([]),
    });
    world.push_new_attempt(&name, (53, 1), b"temper/53");
    world.slow_calls(skein_lib::Duration::from_secs(5));
    world.event(top::Event::Lost { task: 53, attempt: 1 });
    let Some(top::Stored::Hold(hold)) = world.stored().get(&top::Key::Hold(name.clone())) else {
        panic!("hold retained")
    };
    assert_eq!(hold.writer, Some(top::Writer::Lost { task: 53, attempt: 1 }));
    world.restart();
    world.run_for(12);
    let Some(top::Stored::Hold(hold)) = world.stored().get(&top::Key::Hold(name.clone())) else {
        panic!("hold retained")
    };
    assert_eq!(hold.writer, None);
    let Some(top::Stored::BranchHead(head)) = world.stored().get(&top::Key::BranchHead(name)) else {
        panic!("fresh head retained")
    };
    assert!(head.owned);
}

#[test]
fn a_repository_with_222_branches_and_two_recorded_prefix_branches_is_adopted() {
    let mut world = World::with_branches(4, 222);
    world.adopt();
    for (task, suffix) in [(9, b"one".as_slice()), (10, b"two".as_slice())] {
        let branch = format!("temper/{}", std::str::from_utf8(suffix).expect("ASCII fixture suffix"));
        let name = top::Name {
            forge: REPO.forge,
            repository: REPO.repository,
            what: top::What::Branch(Box::new([Box::from(&b"temper"[..]), Box::from(suffix)])),
        };
        world.event(top::Event::Names { task, resources: Box::new([name.clone()]) });
        world.event(top::Event::Hold { entry: 0, task, resource: name.clone(), from: None });
        world.event(top::Event::Claim {
            designs: Box::new([]),
            task,
            attempt: 1,
            writes: Box::new([name.clone()]),
            holders: Box::new([task]),
        });
        let pushed = world.push_new_attempt(&name, (task, 1), branch.as_bytes());
        world.event(top::Event::Finished { task, attempt: 1, lost: false });
        world.event(top::Event::Answered { task, attempt: 1, pushed: Box::new([(name.clone(), pushed, true)]) });
        world.run_for(1);
        let Some(top::Stored::BranchHead(head)) = world.stored().get(&top::Key::BranchHead(name)) else {
            panic!("writer branch tip retained")
        };
        assert!(head.owned);
    }
    world.preload_branches(219);
    drop(world.take_seen());
    world.adopt();
    assert!(
        world.seen().iter().any(|request| matches!(request, top::Request::Adopted { result: Ok(_), .. })),
        "{:?}",
        world.seen()
    );
    assert!(!world.seen().iter().any(|request| matches!(request, top::Request::Adopted { result: Err(_), .. })));
}

#[test]
fn a_failed_producer_keeps_its_words_through_restart_and_holds_at_producing() {
    const PRODUCER: u64 = 52;
    const REASON: &[u8] = b"the repository has no search UI: it is a CSV command-line program";
    let mut world = World::new(195);
    world.adopt();
    let mut row = change_row();
    row.change.state = change::State::Producing { requested: true };
    row.delegate = Some((PRODUCER, change::Delegate::Produce));
    world.event(top::Event::Change { row });
    world.event(top::Event::DelegateResult {
        review_verdict: false,
        ended_at: None,
        task: 51,
        child: PRODUCER,
        status: change::Status::Failed,
        no_change: false,
        flake: false,
        no_test: false,
        failed: true,
        lost: false,
        cancelled: false,
        words: REASON.into(),
    });
    world.run_for(1);
    world.restart();
    assert_eq!(
        change_step(&mut world, 100, change::Status::Unknown, Box::new([])),
        change::Decision::Hold(change::Cause::Failed)
    );
    let Some(top::Stored::ChangeHot(saved)) = world.stored().get(&top::Key::ChangeHot(51)) else {
        panic!("retained change")
    };
    assert_eq!(saved.producer_failure.as_deref(), Some(REASON));
    assert!(
        matches!(&saved.change.state, change::State::Held { was, hold: change::Hold { cause: change::Cause::Failed, .. } }
        if matches!(was.as_ref(), change::State::Producing { .. }))
    );
    assert_eq!(world.writes(), 0, "no pull request or other write for an inapplicable change");
}

// Removal retires every live watch (temper/docs/design/domain/forge/adoption-connection.md, 1).
#[test]
fn a_removed_forge_reads_nothing_after() {
    let mut world = World::writerless(204);
    assert!(world.give_writer(skein_forge_client::Writer { forge: 1, author: 1 }));
    world.adopt();
    world.event(top::Event::Restore {
        record: top::Stored::Forge(top::ForgeRecord {
            person: None,
            git_program: None,
            link_client: None,
            number: 1,
            kind: top::Kind::Forgejo,
            mode: top::Mode::Connected,
            state: top::ForgeState::Kept,
            place: top::Place {
                api: top::Address { host: b"forge.example".as_slice().into(), port: 443, tls: None },
                git: b"https://forge.example".as_slice().into(),
                web: None,
            },
            read_only: false,
            bot: top::Bot { login: b"bot".as_slice().into(), name: Box::new([]), email: Box::new([]) },
            asked: false,
            first: None,
        }),
    });
    let name = top::Name { forge: 1, repository: REPO.repository, what: top::What::Issue(1) };
    world.event(top::Event::Names { task: 42, resources: Box::new([name]) });
    world.event(top::Event::Subscribe { subscription: landing_subscription(51, b"main") });
    world.run_for(5);
    world.event(top::Event::Application {
        request: Token::new(200),
        token: Token::new(200),
        retention: skein_lib::Duration::from_secs(60),
        ask: top::Ask::RemoveForge { forge: 1 },
        role: Some(jig_domain_people::Role::Owner),
        carried: None,
    });
    let calls = world.calls();
    world.event(top::Event::Hint {
        hint: skein_forge::api::Hint { repository: REPO, change: skein_forge::api::Change::Item(1), key: None },
    });
    world.run_for(60);
    assert_eq!(world.calls(), calls);
    world.event(top::Event::SecretsErased { forge: 1 });
    world.restart();
    world.run_for(60);
    assert_eq!(world.calls(), calls, "the ended forge stays unread across restart");
}

/// One replay of the pinned requests, their writes, and recovery cuts.
#[expect(clippy::too_many_lines, reason = "the story follows three heads through the same live pull")]
pub(super) fn prepared_head_story(seed: u64) {
    const SOURCE: &[u8] = b"temper/7/g7";
    const BRANCH: &[u8] = b"temper/7/c51";
    const CHANGE: u64 = 51;
    let mut world = World::new(seed);
    world.adopt();
    world.push_new_attempt(&branch_name(SOURCE), (7, 1), SOURCE);
    world.push_attempt(&branch_name(SOURCE), (7, 1), SOURCE, b".goal/plan", b"goal plan");
    let mut row = change_row();
    row.goal = Some(7);
    row.source = Some(SOURCE.into());
    row.branch = BRANCH.into();
    row.change.state = change::State::Producing { requested: false };
    row.change.last_head = None;
    row.change.gates = Box::new([]);
    row.pull = None;
    row.pending = None;
    row.effect = change::EffectResult::None;
    world.event(top::Event::Change { row });
    world.event(top::Event::Hold { entry: 0, task: CHANGE, resource: branch_name(BRANCH), from: None });
    let initial = world.branch(SOURCE);
    assert_eq!(
        change_step(&mut world, 1, change::Status::Unknown, Box::new([])),
        change::Decision::Effect(change::Effect::CreateBranch { head: translate::commit(initial) })
    );
    assert_eq!(world.branch(BRANCH), initial);
    let mut head = initial;
    let mut entry = 2;
    for round in 0..3_u64 {
        if seed & 4 != 0 && round == 1 {
            world.push_file(b"main", b".goal/plan", b"base plan");
        }
        let source = world.branch(SOURCE);
        let base = world.branch(b"main");
        let kind = change::Delegate::Head { before: translate::commit(head) };
        assert_eq!(
            change_step(&mut world, entry, change::Status::Unknown, Box::new([])),
            change::Decision::Delegate(kind.clone())
        );
        let row = world.change(CHANGE);
        assert_eq!(
            (row.source_head, row.prepared_base),
            (Some(translate::commit(source)), Some(translate::commit(base)))
        );
        if round == 0 {
            assert_eq!(row.pull, None);
        }
        let job = 150 + round;
        world.event(top::Event::Delegated { task: CHANGE, child: job, kind, close_at: None, recipe: None });
        if seed.rotate_left(1) & (1 << round) != 0 {
            world.restart();
        }
        if seed & (1 << round) != 0 {
            world.push_attempt(&branch_name(SOURCE), (7, 1), SOURCE, b".goal/plan", b"next plan");
        }
        let prior = head;
        head = world.push_prepared_head(BRANCH, job, source, base);
        assert_eq!(world.parents(head), (Some(prior), (prior != source).then_some(source)));
        assert_eq!(world.commit_file(head, b".goal/plan"), world.commit_file(base, b".goal/plan"));
        assert_eq!(world.commit_file(head, b"src/y"), world.commit_file(source, b"src/y"));
        world.event(top::Event::DelegateResult {
            review_verdict: false,
            task: CHANGE,
            child: job,
            ended_at: None,
            status: change::Status::Passed,
            no_change: false,
            flake: false,
            no_test: false,
            failed: false,
            lost: false,
            cancelled: false,
            words: Box::new([]),
        });
        if seed.rotate_right(2) & (1 << round) != 0 {
            world.restart();
        }
        entry += 1;
        assert!(matches!(
            change_step(&mut world, entry, change::Status::Passed, Box::new([])),
            change::Decision::Wait { .. }
        ));
        assert_eq!(world.change(CHANGE).change.last_head, Some(translate::commit(head)));
        entry += 1;
        if world.branch(SOURCE) != source {
            assert!(matches!(
                change_step(&mut world, entry, change::Status::Passed, Box::new([])),
                change::Decision::Wait { .. }
            ));
            assert_eq!(world.branch(BRANCH), head);
            entry += 1;
        }
        if round == 0 {
            if seed & 8 != 0 {
                world.restart();
            }
            assert_eq!(
                change_step(&mut world, entry, change::Status::Passed, Box::new([])),
                change::Decision::Effect(change::Effect::Open)
            );
            entry += 1;
            assert!(world.change(CHANGE).pull.is_some());
            if seed & 16 != 0 {
                world.restart();
            }
        }
        change_step_task(&mut world, CHANGE, entry, change::Status::Passed, Box::new([]), false, true);
        assert_eq!(world.change(CHANGE).result.head, Some(translate::commit(head)));
        entry += 1;
        if round == 1 && seed & 2 != 0 {
            let child_branch = b"temper/child";
            world.produce_on(child_branch, SOURCE);
            world.push_file(child_branch, b"src/y", b"child content");
            let child = world.branch(child_branch);
            let goal = world.branch(SOURCE);
            world.push_prepared_head(SOURCE, 78, child, goal);
        } else if round < 2 {
            world.push_attempt(
                &branch_name(SOURCE),
                (7, 1),
                SOURCE,
                b"src/y",
                &[u8::try_from(round + 1).expect("scripted round byte")],
            );
        }
    }
    assert_eq!(world.branch(BRANCH), head);
    assert_eq!(world.writes(), 2, "only the initial branch and pull, never an update of the prepared branch");
}
