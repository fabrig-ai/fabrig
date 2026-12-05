use jig_conformance::Cut;
use jig_ops_fake_production as production;
use jig_ops_world::conformance::night;

#[test]
fn the_night_scales_staging_under_an_observed_requirement_without_an_agent() {
    let world = night(17, Cut::None);
    assert_eq!(world.peers.assignments.len(), 0);
    assert_eq!(
        world
            .systems
            .production
            .observed()
            .iter()
            .filter(|effect| matches!(effect, production::ObservedEffect::Scale { applied: true, from: 3, to: 1, .. }))
            .count(),
        1,
        "{}",
        world.trace.join("\n")
    );
}

#[test]
fn the_nights_scale_entry_survives_the_commits_around_its_admission() {
    let baseline = night(17, Cut::None);
    let entry = baseline
        .systems
        .entries()
        .iter()
        .filter_map(|(commit, kind)| (*kind == 2).then_some(*commit))
        .min()
        .expect("scale entry");
    for commit in [entry - 1, entry, entry + 1] {
        let world = night(17, Cut::AfterCommit(commit));
        assert_eq!(world.outcome().crashes, vec![commit]);
        assert_eq!(world.peers.assignments.len(), 0);
        assert_eq!(
            world
                .systems
                .production
                .observed()
                .iter()
                .filter(|effect| matches!(
                    effect,
                    production::ObservedEffect::Scale { applied: true, from: 3, to: 1, .. }
                ))
                .count(),
            1,
            "cut {commit}: {}",
            world.trace.join("\n")
        );
    }
}

#[test]
fn the_alert_storm_reaches_triage_and_the_person_accepts_the_production_restart() {
    let world = jig_ops_world::conformance::alert(17, Cut::None);
    assert_alert(&world);
}

pub(super) fn assert_alert(world: &jig_conformance::Harness<jig_ops_world::conformance::Ops>) {
    assert!(!world.outcome().stopped, "crashes {:?}: {}", world.outcome().crashes, world.trace.join("\n"));
    assert!(world.systems.outside.results.contains(&5), "on-call read the incident report");
    let ended = |number| {
        world
            .store
            .rows
            .get(&jig_ops_domain::Key::Core(jig_domain_core::Key::Tasks(jig_domain_tasks::Key::Ended(number))))
    };
    for task in [3, 4, 5, 6] {
        assert!(ended(task).is_some(), "task {task} missing: {}", world.trace.join("\n"));
    }
    for (number, requester) in [(3, 2), (4, 2), (5, 2), (6, 5)] {
        let Some(jig_ops_domain::Record::Core(jig_domain_core::Record::Tasks(jig_domain_tasks::Stored::Ended(row)))) =
            ended(number)
        else {
            panic!("ended task {number}")
        };
        assert_eq!(row.requester, jig_domain_tasks::Party::Task(requester), "W -> T1,T2,I -> R");
        if number == 3 || number == 4 {
            assert_eq!(row.authority.delegation.tasks, 0, "triage has no delegate authority");
            assert_eq!(row.authority.delegation.depth, 0);
            assert!(row.delegates.is_empty());
            let jig_domain_tasks::Contract::Verdict { choices } = &row.contract else {
                panic!("triage's closed verdict")
            };
            assert_eq!(choices.len(), 2);
            for choice in choices {
                assert_eq!(choice.followups, 0);
            }
        }
    }
    let (_, incident, association) = world.systems.outside.lead_commits.first().expect("durable lead association");
    assert_eq!(incident.lead, Some(5));
    assert_eq!(incident.alerts.as_ref(), &[12]);
    assert_eq!(association.task, 2);
    assert_eq!(association.child, Some(5));
    assert_eq!(association.kind, jig_ops_domain_observability::DelegationKind::Lead { incident: 12 });
    assert_eq!(world.peers.assignments.iter().filter(|(task, _)| *task == 3).count(), 1, "one triage for the storm");
    assert_eq!(
        world
            .systems
            .production
            .observed()
            .iter()
            .filter(|effect| matches!(effect, production::ObservedEffect::Restart { applied: true, operation: 77, .. }))
            .count(),
        1,
        "{}",
        world.trace.join("\n")
    );
}

fn protocol_chat() -> jig_ops_world::direct::Driver {
    let mut driver = jig_ops_world::direct::Driver::started_with_store(176);
    driver.chat();
    driver
}

#[test]
fn a_run_whose_result_does_not_decode_fails_its_attempt_as_invalid() {
    use jig_domain_core as core;
    use jig_domain_host as host;
    use jig_domain_tasks as tasks;
    use jig_ops_domain as root;
    let mut driver = protocol_chat();
    driver.send_agent(host::FromAgent::Finished {
        stopped: jig_domain_link::RunStop::empty(),
        owner: driver.owner,
        turns: 0,
        spent: 0,
        read: None,
        finish: host::Finish::Ended { outcome: b"not a smith result".as_slice().into() },
    });
    driver.send_agent(host::FromAgent::Gone { owner: driver.owner, detail: Box::new([]) });
    driver.settle();
    let terminal = driver
        .transactions
        .iter()
        .flat_map(|(_, writes)| writes)
        .find_map(|write| match write {
            root::Write::Save(root::Record::Core(core::Record::Core(core::CoreRecord::Terminal(terminal)))) => {
                Some(terminal)
            }
            _ => None,
        })
        .expect("durable failed attempt");
    assert_eq!(terminal.end, tasks::End::Failed(tasks::Class::Invalid));
    driver.check_store();
}

#[test]
fn a_stale_attempts_decoded_answer_is_fenced_and_decides_nothing() {
    use jig_domain_core as core;
    use jig_domain_host as host;
    use jig_domain_tasks as tasks;
    use jig_ops_domain as root;
    use skein_lib::Token;
    let mut driver = protocol_chat();
    let (task, live) = driver.assignment.expect("released assignment on the worker link");
    let attempt = live.raw().checked_sub(1).expect("earlier attempt");
    let answer = driver.host_up(host::LinkUp::Answer {
        run: task,
        attempt: Token::new(attempt),
        answer: host::RunAnswer {
            bound: None,
            cut: Box::new([]),
            read: None,
            refused: Box::new([]),
            turns: 0,
            spent: 0,
            ending: host::Ending::Ended {
                outcome: b"stale result".as_slice().into(),
                work: host::Work { left: None, saved: None },
            },
        },
    });
    let root::Event::Jig(core::Event::Host(_, core::engine::host::In::Ended(ended))) = &answer else {
        panic!("result decoded at arrival");
    };
    assert_eq!(ended.end, Some(tasks::End::Failed(tasks::Class::Invalid)));
    let before = driver.transactions.len();
    driver.send(answer);
    driver.settle();
    assert_eq!(driver.transactions.len(), before, "no live task change or terminal for either attempt");
    driver.check_store();
}

fn connector_call(
    tool: &[u8],
    input: &[u8],
    writes: bool,
) -> jig_conformance::Harness<jig_ops_world::conformance::Ops> {
    use jig_domain_core as core;
    use jig_fake_workers::{Call, Script};
    use jig_ops_world::conformance::{Config, Story, chat, fixture};
    use skein_lib::{ReplyTo, Token};
    let config = Config::new(176, Story::Alert);
    let mut fixture = fixture::<jig_ops_world::conformance::Ops>(&config);
    fixture.workers[0].scripts.push(Box::new([
        Script::Call(Call::Opaque { name: b"call".as_slice().into(), tool: tool.into(), input: input.into(), writes }),
        Script::Wait,
    ]));
    let mut world = jig_conformance::Harness::with_trace(config, fixture, 176, true);
    world.drain().expect("signed in");
    let intent = chat(b"a result reading story");
    world.give(core::Event::Party(core::engine::party::In::Act {
        act: Box::new(jig_domain_contract::ops::Act {
            by: jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(177)),
                sign_in: world.systems.outside.sign_in.expect("signed in"),
                key: [177; 16],
            },
            scope: intent.scope,
            ops: intent.ops,
            compound: intent.compound,
        }),
        carrying: None,
        models: Box::new([]),
    }));
    world
}

fn relay_error(world: &jig_conformance::Harness<jig_ops_world::conformance::Ops>, error: bool) -> bool {
    let answer = format!("answer: Host {{ error: {error},");
    world.trace.iter().any(|line| {
        line.starts_with("output Deliver(Jig(Host(") && line.contains(", Relayed {") && line.contains(&answer)
    })
}

#[test]
fn an_ops_call_that_does_not_decode_is_answered_naming_the_field() {
    let mut world = connector_call(b"effect_restart", br#"{"environment":"production","operation":77}"#, true);
    for _ in 0..128 {
        world.iterate().expect("scripted chat starts");
        if !world.peers.assignments.is_empty() {
            break;
        }
    }
    let commits = world.outcome().commits;
    world.drain().expect("undecodable effect answered");
    assert_eq!(world.outcome().commits, commits, "an undecodable call decides nothing");
    let [(_, _, _, text)] = world.peers.workers[0].call_answers.as_slice() else {
        panic!("one error at the worker");
    };
    assert_eq!(text.as_ref(), b"effect_restart: the field service is missing");
    assert!(relay_error(&world, true), "the connector relayed a tool error");
    assert!(world.systems.outside.entries.is_empty(), "an undecodable effect admits no outbox entry");
}

#[test]
fn an_ops_read_is_decoded_outside_the_root_and_answered() {
    let mut world = connector_call(
        b"read_logs",
        br#"{"environment":"production","service":"checkout","from":0,"through":0,"max_bytes":256,"filter":""}"#,
        false,
    );
    world.drain().expect("decoded read answered");
    let (task, attempt) = world.peers.assignments[0];
    let [(caller, activation, _, text)] = world.peers.workers[0].call_answers.as_slice() else {
        panic!("one answer at the worker");
    };
    assert_eq!((*caller, *activation), (task, attempt));
    assert_eq!(text.as_ref(), b"baseline", "the production log read is answered unchanged");
    assert!(relay_error(&world, false), "the authenticated task admits its connector read");
}
