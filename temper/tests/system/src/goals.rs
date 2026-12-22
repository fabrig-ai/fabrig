//! A proposed person goal crosses its approval, task, and Smith planning cuts.

use crate::world;
use jig_domain_authority as authority;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_fake_llm_domain::api::{Finish, Line, Script, Turn};
use skein_lib::{Duration, Queue, ReplyTo, Token};
use smith_domain_run as run;
use temper_engine_domain as engine;
use temper_engine_domain::{Delivery, Key, Record};
use temper_engine_domain_world::{direct::Driver, observed_run::ObservedRun, store::Store, walking};

#[cfg(test)]
mod report;

// Writes for the system goal world's approval, planning and five-task route.
const GOAL_WRITES: u32 = 4_735;

const PLAN: &[u8] = br#"{"words":"@report Complete the goal's first task","recipe":"report"}"#;

fn plan_script() -> Script {
    let call = |name: &[u8], arguments: &[u8]| Turn {
        lines: Box::new([Line::Call { name: name.into(), arguments: arguments.into() }]),
        finish: Finish::ToolCalls,
        tokens: 20,
    };
    Script {
        pace: None,
        cue: b"@goalplan".as_slice().into(),
        turns: Box::new([
            call(b"start", PLAN),
            call(b"wait", b"{}"),
            Turn {
                lines: Box::new([Line::Text { text: b"Waiting for the first task.".as_slice().into() }]),
                finish: Finish::Stop,
                tokens: 20,
            },
            call(b"finish", br#"{"report":"The goal's first task is complete."}"#),
        ]),
    }
}

fn configured() -> Driver {
    let mut limits = walking::limits();
    limits.tasks.spec_bytes = 512;
    limits.tasks.parameters = 2;
    limits.fleet.slots = 5;
    limits.fleet.attempts = 8;
    limits.fleet.calls = 4;
    limits.fleet.turns = 16;
    limits.authority.roles = 3;
    limits.authority.batch = 3;
    limits.tasks.tasks = 5;
    limits.tasks.project_tasks = 5;
    limits.tasks.tree_tasks = 5;
    limits.tasks.delegates = 3;
    limits.tasks.depth = 2;
    limits.tasks.batch = 3;
    limits.tasks.inbox_messages = 7;
    limits.tasks.inbox_bytes = 1024;
    limits.people.people = 4;
    limits.people.sign_ins = 4;
    limits.people.holdings = 4;
    limits.people.requests = 8;
    limits.people.pending = 4;
    // The core's inbox census and waiting entries cover every live task.
    limits.people.inbox_tasks = 10;
    limits.people.inbox_recipients = 21;
    limits.call_records = 4;
    limits.brief.briefs = 5;
    limits.brief.sections = 8;
    limits.forge.brief_sections = 80;
    limits.brief.brief_bytes = 1024;
    limits.journal.writes = 4096;
    limits.journal.deliveries = 512;
    limits.journal.held = 1536;
    limits.journal.transcript_bytes = 32768;
    limits.journal.result_bytes = 1024;
    let config = std::array::from_fn(|_| {
        let mut config = world::config(903);
        world::reporting_config(&mut config);
        let mut rules = config.core.defaults.rules.clone();
        // Leave the standing goal and chat room to fund their planned delegates.
        rules.maximum_run_spend = 10;
        rules.ceiling.tools = authority::Tools(3);
        rules.ceiling.delegation.depth = 2;
        rules.ceiling.delegation.tasks = 4;
        let mut domain = authority::Domain::new(rules, limits.authority).expect("larger authority");
        let mut policy = config.core.seed_projects[0].policy.policy.clone();
        policy.ceiling.tools = authority::Tools(3);
        policy.ceiling.delegation.depth = 2;
        policy.ceiling.delegation.tasks = 4;
        let mut owner = policy.roles[0].clone();
        owner.authority.tools = authority::Tools(3);
        owner.authority.delegation.depth = 2;
        owner.authority.delegation.tasks = 4;
        let mut maintainer = owner.clone();
        maintainer.number = 1;
        let mut member = owner.clone();
        member.number = 2;
        member.authority.budget.spend = 100;
        member.period_spend = 500;
        member.decides = authority::Proposals(0);
        policy.roles = Box::new([owner, maintainer, member]);
        let mut out = Queue::uncapped();
        authority::step(&mut domain, authority::Event::Policy { project: 1, policy }, &mut out);
        assert_eq!(out.pop(), Some(authority::PolicyFact::Added { project: 1 }));
        config.core.seed_projects[0].policy.policy = domain.policy(1).expect("configured seed policy").clone();
        config.core.defaults.rules = domain.rules().clone();
        config
    });
    // Keep room for the goal world's complete decision.
    limits.journal.writes = GOAL_WRITES;
    let mut driver = Driver::configured(Store::new(), config, &limits);
    driver.settle();
    driver
}

#[test]
fn a_smith_goal_is_started_planned_and_done() {
    let mut driver = configured();
    driver.send(world::hello(5));
    driver.settle();
    driver.sign_in();
    driver.settle();
    let goal = world::start_reporting(&mut driver, 34, b"@goalplan Ship the goal", false);
    let mut planner = world::scripted_waiting_agent_for(&goal, None, plan_script());
    world::run_assignment(&mut driver, &goal, &mut planner);
    assert!(matches!(planner.answer(), run::Answer::Parked { .. }), "{:?}", planner.answer());
    let child = driver
        .delivered
        .iter()
        .find_map(|delivery| match delivery {
            Delivery::Assigned { assignment, fitted, .. } if assignment.task != goal.task => {
                Some(ObservedRun::from_delivery(assignment, fitted))
            }
            _ => None,
        })
        .expect("plan assigned its first task");
    let script = Script {
        pace: None,
        cue: b"@report".as_slice().into(),
        turns: Box::new([crate::composed::call(b"finish", br#"{"report":"First task complete."}"#)]),
    };
    let mut worker = world::scripted_agent_for(&child, script);
    world::run_assignment(&mut driver, &child, &mut worker);
    assert!(matches!(worker.answer(), run::Answer::Accepted { outcome: run::outcome::Declared::Report(_), .. }));
    let resumed = driver
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| match delivery {
            Delivery::Assigned { assignment, fitted, .. }
                if assignment.task == goal.task && assignment.attempt > goal.attempt =>
            {
                Some(ObservedRun::from_delivery(assignment, fitted))
            }
            _ => None,
        })
        .expect("child result woke goal planner");
    let transcript = world::transcript(&planner);
    assert_eq!(resumed.transcript.len(), transcript.turns.len());
    let mut planner = world::scripted_waiting_agent_for(&resumed, Some(transcript), plan_script());
    world::run_assignment(&mut driver, &resumed, &mut planner);
    assert!(
        matches!(planner.answer(), run::Answer::Accepted { outcome: run::outcome::Declared::Report(_), .. }),
        "{:?}",
        planner.answer()
    );
    assert!(
        matches!(driver.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(goal.task)))),
        Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) if matches!(row.phase, tasks::Phase::Ended(tasks::Ending::Done(_)))),
        "goal live={:?} ended={:?} child={:?}",
        driver.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(goal.task)))),
        driver.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(goal.task)))),
        driver.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(child.task))))
    );
}

fn burst_parent_script() -> Script {
    let child = r#"{"words":"@burst Send one coordinator update","recipe":"report"}"#;
    let delegate = format!(r#"{{"batch":[{child},{child},{child}]}}"#).into_bytes();
    Script {
        pace: None,
        cue: b"@burstplan".as_slice().into(),
        turns: Box::new([
            Turn {
                lines: Box::new([Line::Call {
                    name: b"start".as_slice().into(),
                    arguments: delegate.into_boxed_slice(),
                }]),
                finish: Finish::ToolCalls,
                tokens: 20,
            },
            Turn {
                lines: Box::new([Line::Call { name: b"wait".as_slice().into(), arguments: b"{}".as_slice().into() }]),
                finish: Finish::ToolCalls,
                tokens: 20,
            },
            Turn {
                lines: Box::new([Line::Text { text: b"Waiting for the batch.".as_slice().into() }]),
                finish: Finish::Stop,
                tokens: 20,
            },
            Turn {
                lines: Box::new([Line::Call { name: b"wait".as_slice().into(), arguments: b"{}".as_slice().into() }]),
                finish: Finish::ToolCalls,
                tokens: 20,
            },
            Turn {
                lines: Box::new([Line::Text { text: b"Still waiting for three updates.".as_slice().into() }]),
                finish: Finish::Stop,
                tokens: 20,
            },
            Turn {
                lines: Box::new([Line::Call { name: b"wait".as_slice().into(), arguments: b"{}".as_slice().into() }]),
                finish: Finish::ToolCalls,
                tokens: 20,
            },
            Turn {
                lines: Box::new([Line::Text { text: b"The batch is still being gathered.".as_slice().into() }]),
                finish: Finish::Stop,
                tokens: 20,
            },
        ]),
    }
}

fn burst_child_script(target: u64) -> Script {
    let message = format!(r#"{{"target":{target},"form":"words","words":"one update"}}"#).into_bytes();
    let send = || Turn {
        lines: Box::new([Line::Call {
            name: b"message".as_slice().into(),
            arguments: message.clone().into_boxed_slice(),
        }]),
        finish: Finish::ToolCalls,
        tokens: 20,
    };
    Script {
        pace: None,
        cue: b"@burst".as_slice().into(),
        turns: Box::new([
            send(),
            Turn {
                lines: Box::new([Line::Call {
                    name: b"finish".as_slice().into(),
                    arguments: br#"{"report":"Three updates sent."}"#.as_slice().into(),
                }]),
                finish: Finish::ToolCalls,
                tokens: 20,
            },
        ]),
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the world follows each committed Smith message before and after the wake threshold"
)]
fn a_smith_coordinator_is_woken_once_by_a_burst() {
    let mut driver = configured();
    driver.send(world::hello(5));
    driver.settle();
    driver.sign_in();
    driver.settle();
    let coordinator = world::start_reporting(&mut driver, 41, b"@burstplan Coordinate updates", false).task;
    let first = driver
        .delivered
        .iter()
        .find_map(|delivery| match delivery {
            Delivery::Assigned { assignment, fitted, .. } if assignment.task == coordinator => {
                Some(ObservedRun::from_delivery(assignment, fitted))
            }
            _ => None,
        })
        .expect("coordinator assigned");
    let mut planner = world::scripted_waiting_agent_for(&first, None, burst_parent_script());
    world::run_assignment(&mut driver, &first, &mut planner);
    assert!(matches!(planner.answer(), run::Answer::Parked { .. }));
    driver.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(403)),
                sign_in: driver.session(),
                key: [43; 16],
            },
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Amend {
                task: coordinator,
                revision: driver.task(coordinator).expect("live coordinator").revisions.spec,
                change: jig_domain_contract::ops::Amending::People {
                    amendment: Box::new(people::Amendment {
                        name: None,
                        tracked: None,
                        addressed: None,
                        instructions: None,
                        spec: None,
                        wake: Some(people::WakePolicy {
                            words: people::WakeRule::Batch { count: 3, age: Duration::from_secs(100) },
                            notices: people::WakeRule::Immediate,
                            news: people::WakeRule::Immediate,
                            results: people::ResultsWake::LastOrFailure,
                            questions: true,
                            answers: true,
                            timers: true,
                        }),
                        dependencies: None,
                        authority: None,
                        llm: None,
                        reason: b"Gather three updates".as_slice().into(),
                        cadence: None,
                    }),
                    release: None,
                },
            },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
    assert!(
        matches!(driver.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(coordinator)))),
        Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row))))
            if row.wake.words == tasks::WakeRule::Batch { count: 3, age: Duration::from_secs(100) }),
        "amend replies={:?} task={:?}",
        driver.delivered.iter().rev().take(4).collect::<Vec<_>>(),
        driver.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(coordinator))))
    );
    let amended = driver
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| match delivery {
            Delivery::Assigned { assignment, fitted, .. }
                if assignment.task == coordinator && assignment.attempt > first.attempt =>
            {
                Some(ObservedRun::from_delivery(assignment, fitted))
            }
            _ => None,
        })
        .expect("amendment woke coordinator");
    let transcript = world::transcript(&planner);
    let mut planner = world::scripted_waiting_agent_for(&amended, Some(transcript), burst_parent_script());
    world::run_assignment(&mut driver, &amended, &mut planner);
    assert!(matches!(planner.answer(), run::Answer::Parked { .. }), "{:?}", planner.answer());
    let children: Vec<_> = driver
        .delivered
        .iter()
        .filter_map(|delivery| match delivery {
            Delivery::Assigned { assignment, fitted, .. } if assignment.task != coordinator => {
                Some(ObservedRun::from_delivery(assignment, fitted))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        children.len(),
        3,
        "three Smith children assigned: tasks={:?} calls={:?} deliveries={:?}",
        driver
            .store
            .rows
            .iter()
            .filter(|(key, _)| matches!(key, Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(_)))))
            .collect::<Vec<_>>(),
        driver.protocol.answers,
        driver.delivered.iter().filter(|item| matches!(item, Delivery::Assigned { .. })).collect::<Vec<_>>()
    );
    let mut messengers = Vec::new();
    for (index, child) in children.into_iter().enumerate() {
        let mut messenger = world::scripted_agent_for(&child, burst_child_script(coordinator));
        messenger.enable_parent_host_calls();
        assert!(!messenger.drive(1000), "Smith yields the next host call");
        let pending = messenger.pending_host_calls();
        assert_eq!(pending.len(), 1);
        let submission = pending[0].clone();
        let answer = world::relay(&mut driver, &child, &submission);
        assert!(matches!(answer, temper_engine_domain::CallAnswer::Sent { .. }), "message {}: {answer:?}", index + 1);
        messenger
            .return_host_reply(submission.relay, run::HostReply::Answered(temper_engine_smith::answer(&answer)))
            .expect("one pending Smith relay");
        let wakes = driver.delivered.iter().filter(|delivery| matches!(delivery,
            Delivery::Assigned { assignment, .. } if assignment.task == coordinator && assignment.attempt > first.attempt)).count();
        assert_eq!(wakes, 1 + usize::from(index == 2), "wake count after message {}", index + 1);
        messengers.push((child, messenger));
    }
    for (child, mut messenger) in messengers {
        world::run_assignment(&mut driver, &child, &mut messenger);
        assert!(matches!(messenger.answer(), run::Answer::Accepted { outcome: run::outcome::Declared::Report(_), .. }));
    }
    let wakes = driver
        .delivered
        .iter()
        .filter(|delivery| {
            matches!(delivery,
        Delivery::Assigned { assignment, .. } if assignment.task == coordinator && assignment.attempt > first.attempt)
        })
        .count();
    assert_eq!(wakes, 2);
    assert!(matches!(driver.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(coordinator)))),
        Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) if row.inbox.iter().filter(|entry| entry.kind == tasks::MessageKind::Words).count() == 3));
}
