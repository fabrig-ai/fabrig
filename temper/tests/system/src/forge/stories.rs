//! Smith runs whose forge changes land through the root and the fake forge.
use super::*;
use crate::world as smith_world;
use skein_fake_llm_domain::api::{Finish, Line, Script, Turn};
use smith_agent_world::{Job, World as Agent};
use smith_domain_run as run;
use temper_engine_smith::ChangeResource;

fn repair_script() -> Script {
    Script {
        pace: None,
        cue: b"Repair the failed CI".as_slice().into(),
        turns: Box::new([
            Turn {
                lines: Box::new([Line::Call {
                    name: b"read".as_slice().into(),
                    arguments: br#"{"path":"src/lib.rs"}"#.as_slice().into(),
                }]),
                finish: Finish::ToolCalls,
                tokens: 20,
            },
            Turn {
                lines: Box::new([Line::Call {
                    name: b"edit".as_slice().into(),
                    // smith's edit takes an ordered list.
                    arguments: br#"{"path":"src/lib.rs","edits":[{"old":"42","new":"43"}]}"#.as_slice().into(),
                }]),
                finish: Finish::ToolCalls,
                tokens: 20,
            },
            Turn {
                lines: Box::new([Line::Call {
                    name: b"finish".as_slice().into(),
                    arguments:
                        br#"{"title":"Repair the failed check","body":"The answer is 43 now."}"#.as_slice().into(),
                }]),
                finish: Finish::ToolCalls,
                tokens: 20,
            },
        ]),
    }
}

fn start_change_world(passes: u32) -> (World, engine::Assignment) {
    start_change_world_for(passes, b"@coding Small fix")
}

fn start_change_world_for(passes: u32, words: &[u8]) -> (World, engine::Assignment) {
    let mut world = World::configured_policy(true, true, false, passes, None);
    world.adopt();
    for _ in 0..200 {
        if world.root.project_temper_revision(1).is_some() {
            break;
        }
        world.tick();
    }
    world.send(smith_world::hello(2));
    world.send(engine::Event::Party(engine::PartyInput::Application {
        scope: jig_domain_people::ApplicationScope::Project(1),
        reply_to: ReplyTo::new(Token::new(92)),
        sign_in: world.signed_in.expect("owner session"),
        key: [92; 16],
        digest: [92; 32],
        carried: None,
        request: engine::Application::StartWork(Box::new(engine::StartWork {
            project: 1,
            way: Some(b"change".as_slice().into()),
            words: words.into(),
            repository: None,
            into: None,
            from: None,
            after: Box::default(),
            llm: None,
            values: engine::ways::WorkValues {
                budget: Some(tasks::TemplateBudget::Amount(60)),
                ..engine::ways::WorkValues::EMPTY
            },
        })),
    }));
    world.until(Until::Assigned);
    let producer = world.assigned[0].clone();
    (world, producer)
}

fn run_smith(
    world: &mut World,
    assignment: &engine::Assignment,
    mut agent: Agent,
    change: Option<ChangeResource>,
) -> Agent {
    agent.enable_parent_host_calls();
    loop {
        if agent.drive(1000) {
            break;
        }
        let pending: Vec<_> = agent.pending_host_calls().into_iter().cloned().collect();
        assert!(!pending.is_empty(), "Smith either settles or yields a host call");
        for submission in pending {
            let temper_engine_smith::Decoded::Call(body) =
                temper_engine_smith::call(submission.name, &submission.tool, &submission.input).unwrap_or_else(
                    |problem| {
                        panic!(
                            "declared Smith tool input: {problem:?} tool={} input={}",
                            String::from_utf8_lossy(&submission.tool),
                            String::from_utf8_lossy(submission.input.bytes())
                        )
                    },
                )
            else {
                panic!("script tool answered at decode")
            };
            let before = world.answers.len();
            let call = world.protocol.call(
                smith_world::CHANNEL,
                assignment.task,
                assignment.attempt,
                submission.relay.owner.raw(),
                body,
            );
            world.send(call);
            for _ in 0..200 {
                world.tick();
                if world.answers.len() > before {
                    break;
                }
            }
            let answer = world.answers.get(before).expect("root committed host answer");
            agent
                .return_host_reply(submission.relay, run::HostReply::Answered(temper_engine_smith::answer(answer)))
                .expect("one pending Smith relay");
        }
    }
    for (number, read, spent) in agent.turn_metadata() {
        let record = &agent.turns()[usize::try_from(*number - 1).expect("positive turn")];
        let turn = smith_world::turn(assignment, *number, *read, *spent, record);
        let (run, attempt) = (Token::new(assignment.task), Token::new(assignment.attempt));
        world.send(protocol::up(
            smith_world::CHANNEL,
            host::LinkUp::Turn { run, attempt, turn },
            engine::Parts::none(),
        ));
        for _ in 0..8 {
            world.tick();
        }
    }
    let terminal =
        temper_engine_smith::result(smith_world::copy_answer(agent.answer()), change).expect("typed Smith result");
    let answer = world.protocol.answer(
        smith_world::CHANNEL,
        assignment.task,
        assignment.attempt,
        terminal.cumulative,
        terminal.end,
        engine::Parts::none(),
    );
    world.send(answer);
    world.until(Until::Ready);
    agent
}

fn finish_review(world: &mut World) {
    for _ in 0..200 {
        if let Some(reviewer) = world.assigned.iter().find(|row| row.charter == 4).cloned() {
            let script = Script {
                pace: None,
                cue: Box::default(),
                turns: Box::new([model_call(b"finish", br#"{"verdict":"1","body":"The checked head is sound."}"#)]),
            };
            let agent = smith_world::scripted_agent_for(&reviewer, script);
            let agent = run_smith(world, &reviewer, agent, None);
            assert!(matches!(agent.answer(), run::Answer::Accepted { .. }));
            return;
        }
        world.tick();
    }
    panic!("the change way's reviewer was not assigned");
}

#[test]
fn a_change_way_creates_the_smith_producer() {
    let (_, producer) = start_change_world(1000);
    let mut agent = smith_world::agent_for(&producer, None, Job::Coding);
    agent.run(1000);
    assert!(
        matches!(agent.answer(), run::Answer::Accepted { outcome: run::outcome::Declared::Change(_), .. }),
        "{:?}",
        agent.answer()
    );
}

#[test]
fn a_small_fix_started_in_a_change_way_lands_through_the_fake_forge() {
    let (mut world, producer) = start_change_world(1000);
    let branch = producer.workspace.repositories[0].push.clone().expect("writable change branch");
    world.run_create_branch(&producer, &branch, 1);
    let agent = smith_world::agent_for(&producer, None, Job::Coding);
    let pushed = world.run_push_edit(&producer, &branch, b"fixed");
    assert!(pushed > 1);
    let producer_agent = run_smith(
        &mut world,
        &producer,
        agent,
        Some(ChangeResource {
            connector: 0,
            kind: 2,
            resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
        }),
    );
    assert!(matches!(
        producer_agent.answer(),
        run::Answer::Accepted { outcome: run::outcome::Declared::Change(_), .. }
    ));
    finish_review(&mut world);
    for _ in 0..200 {
        world.tick();
        if world.store.rows.values().any(|stored| {
            matches!(stored,
                Record::Forge { row, .. } if matches!(row.as_ref(), forge_top::Stored::ChangeHot(change)
                    if matches!(change.change.state, temper_engine_domain_forge_change::State::Landed { .. }))
            )
        }) {
            break;
        }
    }
    assert!(world.store.rows.values().any(|stored| matches!(stored,
        Record::Forge { row, .. } if matches!(row.as_ref(), forge_top::Stored::ChangeHot(change)
            if matches!(change.change.state, temper_engine_domain_forge_change::State::Landed { .. }))
    )));
}

#[test]
#[expect(clippy::too_many_lines, reason = "the scenario follows the Smith repair and forge landing sequence")]
fn a_smith_change_with_failed_ci_is_repaired_reviewed_and_landed() {
    let (mut world, producer) = start_change_world(0);
    let branch = producer.workspace.repositories[0].push.clone().expect("writable change branch");
    world.external(
        1,
        raw::Op::Write(raw::Write::Status {
            commit: 1,
            context: b"build".as_slice().into(),
            state: raw::Check::Passed,
            description: Box::new([]),
            link: Box::new([]),
        }),
    );
    world.run_create_branch(&producer, &branch, 1);
    let failed_head = world.run_push_edit(&producer, &branch, b"first");
    world.external(
        1,
        raw::Op::Write(raw::Write::Status {
            commit: failed_head,
            context: b"build".as_slice().into(),
            state: raw::Check::Failed,
            description: Box::new([]),
            link: Box::new([]),
        }),
    );
    let producer_agent = run_smith(
        &mut world,
        &producer,
        smith_world::agent_for(&producer, None, Job::Coding),
        Some(ChangeResource {
            connector: 0,
            kind: 2,
            resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
        }),
    );
    assert!(matches!(
        producer_agent.answer(),
        run::Answer::Accepted { outcome: run::outcome::Declared::Change(_), .. }
    ));
    for _ in 0..200 {
        world.tick();
        if world.assigned.len() >= 2 {
            break;
        }
    }
    let repair = world.assigned.get(1).expect("failed CI assigned a repair").clone();
    let failed_step = b"Failed step: 1 Run build\nEnd of its log:\n[log bytes cut]\n";
    assert!(
        repair.sections.iter().any(|section| section.kind == engine::BriefKind::Forge(engine::ForgeBriefKind::Ci)
            && matches!(&section.body, engine::BriefBody::Text(words)
            if words.windows(failed_step.len()).any(|part| part == failed_step)
                && words.windows(b"failing check build 3\n".len()).any(|part| part == b"failing check build 3\n"))),
        "CI sections: {:?}",
        repair.sections
    );
    let repaired_head = world.run_push_edit(&repair, &branch, b"repaired");
    for _ in 0..5 {
        world.tick();
    }
    world.external(
        1,
        raw::Op::Write(raw::Write::Status {
            commit: repaired_head,
            context: b"build".as_slice().into(),
            state: raw::Check::Passed,
            description: Box::new([]),
            link: Box::new([]),
        }),
    );
    let pull = world
        .store
        .rows
        .values()
        .find_map(|stored| match stored {
            Record::Forge { row, .. } => match row.as_ref() {
                forge_top::Stored::ChangeHot(change) => change.pull,
                _ => None,
            },
            Record::Core(_) => None,
        })
        .expect("opened pull request");
    assert!(matches!(
        world.external(
            2,
            raw::Op::Write(raw::Write::Review {
                number: pull,
                verdict: Some(raw::Verdict::Approve),
                body: b"Reviewed repaired head".as_slice().into(),
            })
        ),
        raw::Answer::Reviewed(_)
    ));
    let repair_agent = run_smith(
        &mut world,
        &repair,
        smith_world::scripted_coding_agent_for(&repair, repair_script()),
        Some(ChangeResource {
            connector: 0,
            kind: 2,
            resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
        }),
    );
    assert!(
        matches!(repair_agent.answer(), run::Answer::Accepted { outcome: run::outcome::Declared::Change(_), .. }),
        "{:?}",
        repair_agent.answer()
    );
    finish_review(&mut world);
    for _ in 0..200 {
        world.tick();
        if world.store.rows.values().any(|stored| {
            matches!(stored,
                Record::Forge { row, .. } if matches!(row.as_ref(), forge_top::Stored::ChangeHot(change)
                    if matches!(change.change.state, temper_engine_domain_forge_change::State::Landed { .. }))
            )
        }) {
            break;
        }
    }
    assert!(world.store.rows.values().any(|stored| matches!(stored,
        Record::Forge { row, .. } if matches!(row.as_ref(), forge_top::Stored::ChangeHot(change)
            if matches!(change.change.state, temper_engine_domain_forge_change::State::Landed { .. })
                && change.change.repairs == 1)
    )));
}

fn model_call(name: &[u8], arguments: &[u8]) -> Turn {
    Turn {
        lines: Box::new([Line::Call { name: name.into(), arguments: arguments.into() }]),
        finish: Finish::ToolCalls,
        tokens: 20,
    }
}

fn dark_theme_script() -> Script {
    Script {
        pace: None,
        cue: b"Add a dark theme to widget".as_slice().into(),
        turns: Box::new([
            model_call(b"read", br#"{"path":"src/lib.rs"}"#),
            model_call(b"finish", br#"{"verdict":"no_change","body":"No widget UI exists: this repository has only a library function; no files changed."}"#),
        ]),
    }
}

#[test]
fn a_dark_theme_request_without_a_widget_ends_with_no_change() {
    let (mut world, producer) = start_change_world_for(1000, b"Add a dark theme to widget");
    let agent = smith_world::scripted_coding_agent_for(&producer, dark_theme_script());
    let producer_agent = run_smith(&mut world, &producer, agent, None);
    assert!(
        matches!(producer_agent.answer(), run::Answer::Accepted {
        outcome: run::outcome::Declared::Verdict(verdict), ..
    } if verdict.name.as_ref() == b"no_change"),
        "{:?}",
        producer_agent.answer()
    );
    for _ in 0..200 {
        world.tick();
    }
    assert!(world.store.rows.values().any(|row| matches!(row,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(task)))
        if matches!(&task.phase, tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::NoChange { words , .. }))
            if words.starts_with(b"No widget UI exists")))));
    assert!(!world.store.rows.values().any(|row| matches!(row,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(task)))
        if matches!(task.escalation, tasks::Escalation::Waiting { .. }))));
    assert!(world.store.rows.values().any(|stored| matches!(stored,
        Record::Forge { row } if matches!(row.as_ref(), forge_top::Stored::ChangeHot(change)
            if change.pull.is_none() && change.change.last_head.is_none()
                && matches!(change.change.state, temper_engine_domain_forge_change::State::NoChange { .. })))));
}
