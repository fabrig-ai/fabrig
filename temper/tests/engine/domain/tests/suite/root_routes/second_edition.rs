//! The director, P and its implementers (temper/docs/design/testing/tiers.md, 1.2).
use super::*;
use jig_domain_link::EndpointBound;

struct Cast {
    director: engine::Assignment,
    p: engine::Assignment,
    implementers: [engine::Assignment; 2],
}

fn opening() -> (Driver, Cast) {
    // Four simultaneously running members, with distinct coordinator/implementer charters.
    const CAST_WRITES: u32 = 6_200;
    const WAY: &[u8] = br"
headline = 'Own Themes'
start = 'director'
[tasks.director]
executor = { agent = 'fixture' }
delegates = { project = {} }
[tasks.project]
executor = { agent = 'fixture' }
tracked = true
priority = 2
delegates = { implementer = {} }
[tasks.implementer]
executor = { agent = 'implementer' }
";
    let (mut configuration, mut bounds) = batch_settings(4, 2, 500, false, false, false);
    owner_way_settings(&mut configuration, &mut bounds);
    bounds.tasks.charters = 2;
    bounds.tasks.executor_kinds = 2;
    bounds.authority.executors = 2;
    bounds.documents.executors = 2;
    bounds.journal.writes = CAST_WRITES;
    // Two delegations, release and proposal, then the resumed owner's question.
    bounds.call_records = 5;
    for config in &mut configuration {
        let mut coordinator = config.core.defaults.charters[0].clone();
        coordinator.policy.model.name = b"claude".as_slice().into();
        coordinator.policy.instructions = b"Coordinate the work your requester entrusted to you.".as_slice().into();
        let mut implementer = coordinator.clone();
        implementer.number = 2;
        implementer.name = Some(b"implementer".as_slice().into());
        implementer.policy.model.name = b"gpt".as_slice().into();
        config.core.settings.models = Box::new([coordinator.policy.model.clone(), implementer.policy.model.clone()]);

        config.core.defaults.charters = Box::new([coordinator, implementer]);
        let kinds: Box<[_]> = Box::new([authority::Executor::Charter(1), authority::Executor::Charter(2)]);
        config.core.defaults.rules.ceiling.delegation.kinds.clone_from(&kinds);
        let policy = &mut config.core.seed_projects[0].policy.policy;
        policy.ceiling.delegation.kinds.clone_from(&kinds);
        policy.roles[0].authority.delegation.kinds = kinds;
    }
    let mut driver = Driver::configured(Store::with_limits(&bounds), configuration, &bounds);
    let mut event = hello_with(Token::new(7), 4, Duration::from_secs(1), Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut event
    else {
        unreachable!("worker hello")
    };
    hello.bounds.endpoints = Box::new([EndpointBound { endpoint: 1, window: 1024, output: 1024 }]);
    driver.send(event);
    driver.settle();
    driver.sign_in();
    driver.settle();
    driver.adopt_way_home(
        11,
        &[
            (b".temper/ways.toml", b"offer = ['themes']\n"),
            (b".temper/ways/themes.toml", WAY),
            (
                b".temper/charters/fixture.md",
                b"+++\nsettings = 'fixture'\n+++\nCoordinate the work your requester entrusted to you.\n",
            ),
            (b".temper/charters/implementer.md", b"+++\nsettings = 'implementer'\n+++\nImplement the assigned part.\n"),
        ],
        &[],
    );
    let mut work = temper_engine_domain_world::starting::call(Some(b"themes"));
    work.words = QUESTION.into();
    work.values.budget = Some(tasks::TemplateBudget::AsAllowed { cap: None });
    let task = driver.start_work(12, work);
    let director = assigned_task(&driver, task);
    let mut p = report_delegate(b"P: own Themes", Box::new([]));
    p.tracked = Some(2);
    p.authority.budget.spend = 40;
    p.authority.delegation =
        tasks::Delegation { kinds: Box::new([tasks::AuthorityExecutor::Charter(2)]), tasks: 2, depth: 1 };
    let p = driver.recipe_member(director.task, b"project", p);
    let p = call_batch(&mut driver, &director, 930, Box::new([p]))[0];
    let p = assigned_task(&driver, p);
    let batch = [b"P/i1: first part of Themes".as_slice(), b"P/i2: second part of Themes"].map(|words| {
        let mut implementer = report_delegate(words, Box::new([]));
        implementer.executor = tasks::Executor::Agent { charter: 2 };
        driver.recipe_member(p.task, b"implementer", implementer)
    });
    let children = call_batch(&mut driver, &p, 931, Box::new(batch));
    let implementers = [assigned_task(&driver, children[0]), assigned_task(&driver, children[1])];
    (driver, Cast { director, p, implementers })
}

#[test]
fn the_director_p_and_both_implementers_start_assigned_without_holds_or_findings() {
    let (driver, cast) = opening();
    let person = signed_in(&driver, 101).0;
    assert_eq!(live(&driver, cast.director.task).requester, tasks::Party::Person(person));
    assert_eq!(live(&driver, cast.p.task).requester, tasks::Party::Task(cast.director.task));
    assert_eq!(live(&driver, cast.p.task).tracked, Some(2));
    assert_eq!(live(&driver, cast.p.task).authority.delegation.tasks, 2);
    assert_eq!(cast.director.run.policy.model.name.as_ref(), b"claude");
    assert_eq!(cast.p.run.policy.model.name.as_ref(), b"claude");
    for run in &cast.implementers {
        let row = live(&driver, run.task);
        assert_eq!(row.requester, tasks::Party::Task(cast.p.task));
        assert_eq!(row.authority.delegation.depth, 0);
        assert_eq!(row.authority.delegation.tasks, 0);
        assert_eq!(row.executor(), tasks::Executor::Agent { charter: 2 });
        assert_eq!(run.run.policy.model.name.as_ref(), b"gpt");
    }
    for run in [&cast.director, &cast.p, &cast.implementers[0], &cast.implementers[1]] {
        let row = live(&driver, run.task);
        assert_eq!(row.root, cast.director.task);
        assert!(
            matches!(row.phase, tasks::Phase::Active(tasks::Active::Running { attempt }) if attempt == run.attempt)
        );
        assert_eq!(row.hold, 0);
        assert!(row.proposal.is_none());
        assert!(matches!(row.escalation, tasks::Escalation::Unheld { revision: 0 }));
    }
    assert!(
        !driver.store.rows.values().any(|row| matches!(row, Record::Forge { row } if matches!(row.as_ref(), temper_engine_domain_forge::Stored::Finding(_)))),
        "the opening creates no forge finding"
    );
}

fn person_ask(driver: &mut Driver, key: u8, ask: jig_domain_people::PartyIntent) {
    driver.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = ask;
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: driver.session(),
                    key: [key; 16],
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
    driver.settle();
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the subtree's stop, acceptance and resumed journal share one causal sequence"
)]
fn the_persons_stop_requires_its_owners_acceptance_and_resumes_the_subtrees_transcripts() {
    let (mut driver, cast) = opening();
    let runs = [&cast.p, &cast.implementers[0], &cast.implementers[1]];
    for run in runs {
        driver.send(protocol::turn(Token::new(7), run.task, run.attempt, 1, 1, None, &run.task.to_be_bytes()));
        driver.settle();
    }
    person_ask(
        &mut driver,
        80,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Stop { task: cast.p.task, reason: Box::from(b"Parking the task".as_slice()) },
        ),
    );
    assert!(replied(&driver, &people::Outcome::Stopped { task: cast.p.task }));
    let hold = live(&driver, cast.p.task).placed.expect("person's subtree hold");
    for run in runs {
        assert_eq!(live(&driver, run.task).placed, Some(hold));
        assert!(matches!(live(&driver, run.task).phase,
            tasks::Phase::Held { why: tasks::Hold::Placed { hold: found }, .. } if found == hold));
        assert!(cancelled(&driver).contains(&(run.task, run.attempt)));
        driver.answer(Token::new(7), run.task, run.attempt, 1, tasks::End::Parked, engine::Parts::none());
        driver.settle();
    }
    let history = |driver: &Driver, task| -> Vec<tasks::ActivityLine> {
        driver
            .store
            .rows
            .values()
            .filter_map(|record| match record {
                Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Activity(row))) if row.task == task => {
                    Some(row.clone())
                }
                _ => None,
            })
            .collect()
    };
    let stopped: Vec<_> = runs.iter().map(|run| history(&driver, run.task)).collect();
    assert_eq!(live(&driver, cast.director.task).placed, None);
    assert!(!cancelled(&driver).contains(&(cast.director.task, cast.director.attempt)));
    assert!(live(&driver, cast.p.task).questions.is_empty(), "no delegate question before resuming");
    let revision = live(&driver, cast.p.task).revisions.hold;
    tool_call(&mut driver, &cast.director, 932, engine::Tool::Release { target: cast.p.task, revision, again: None });
    let person = signed_in(&driver, 101).0;
    assert_eq!(
        driver.answered(932),
        Some(&engine::CallAnswer::HoldOwner {
            task: cast.p.task,
            hold,
            revision,
            owner: people::HoldOwner::Party { person },
        })
    );
    tool_call(
        &mut driver,
        &cast.director,
        933,
        engine::Tool::Propose {
            action: engine::ProposedAction::Release { task: cast.p.task, hold, revision },
            reason: b"Use every free slot".as_slice().into(),
            as_holder: false,
        },
    );
    let proposal = proposal_of(&driver, 933);
    assert!(proposal_waits_at(&driver, cast.director.task, tasks::ProposalHolder::Person(person)));
    for run in runs {
        assert_eq!(live(&driver, run.task).attempt, run.attempt, "Stop starts no new attempt");
        assert_eq!(
            driver
                .delivered
                .iter()
                .filter(|item| matches!(item,
            Delivery::Assigned { assignment, .. } if assignment.task == run.task))
                .count(),
            1
        );
    }
    person_ask(
        &mut driver,
        81,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::DecideProposal {
                proposer: people::Proposer::Task(cast.director.task),
                proposal,
                decision: people::ProposalDecision::Accept,
                running: None,
            },
        ),
    );
    assert!(driver.delivered.iter().any(|item| matches!(item,
        Delivery::WebReply { reply: people::Reply::Outcome(people::Outcome::ProposalDecided {
            proposal: found, choice: people::ProposalChoice::Accepted, .. }), .. } if *found == proposal)));
    for (run, before) in runs.into_iter().zip(stopped) {
        let after = history(&driver, run.task);
        assert!(after.starts_with(&before), "the stopped journal is an unchanged prefix");
        let release = after
            .iter()
            .find(|row| {
                matches!(row.line, tasks::Line::Decided { .. })
                    && row.position > before.last().expect("stopped history").position
            })
            .expect("release decision")
            .position;
        let attempts: Vec<_> = after
            .iter()
            .filter_map(|row| match row.line {
                tasks::Line::RunBegan { attempt, .. } => Some((row.position, attempt)),
                _ => None,
            })
            .collect();
        assert_eq!(attempts.len(), 2, "every original and resumed attempt is retained");
        assert_eq!(attempts[0].1, run.attempt);
        assert!(attempts[1].0 > release, "no attempt starts before Release");
        let resumed = driver
            .delivered
            .iter()
            .rev()
            .find_map(|item| {
                if let Delivery::Assigned { assignment, .. } = item
                    && assignment.task == run.task
                {
                    Some(assignment)
                } else {
                    None
                }
            })
            .expect("subtree resumes");
        assert!(resumed.attempt > run.attempt);
        assert_eq!(resumed.transcript.as_ref(), [Box::<[u8]>::from(run.task.to_be_bytes())]);
        assert_eq!(live(&driver, run.task).placed, None);
        assert!(matches!(live(&driver, run.task).phase,
            tasks::Phase::Active(tasks::Active::Running { attempt }) if attempt == resumed.attempt));
    }
    resumed_question(&mut driver, &cast);
}

fn resumed_question(driver: &mut Driver, cast: &Cast) {
    const QUESTION: &[u8] = b"What is the scope of my part?";
    let resumed = |task| {
        driver
            .delivered
            .iter()
            .rev()
            .find_map(|item| match item {
                Delivery::Assigned { assignment, .. } if assignment.task == task => Some(assignment.clone()),
                _ => None,
            })
            .expect("resumed assignment")
    };
    let p = resumed(cast.p.task);
    driver.call(
        Token::new(7),
        p.task,
        p.attempt,
        934,
        engine::Call {
            completion: 2,
            position: 0,
            tool: engine::Tool::Message {
                target: cast.director.task,
                form: engine::MessageForm::Question,
                words: QUESTION.into(),
            },
        },
    );
    driver.settle();
    let Some(engine::CallAnswer::Sent { message, deferred: false, .. }) = driver.answered(934) else {
        panic!("numbered question: {:?}", driver.answered(934))
    };
    assert!(live(driver, cast.director.task).inbox.iter().any(|question| question.number == *message
        && question.from == tasks::Party::Task(p.task)
        && question.kind == tasks::MessageKind::Question
        && question.words.as_ref() == QUESTION));
    let delivered = messages_to(driver, &cast.director);
    assert_eq!(delivered.iter().filter(|(number, _)| number == message).count(), 1);
    assert!(
        delivered
            .iter()
            .any(|(number, words)| number == message && words.windows(QUESTION.len()).any(|part| part == QUESTION))
    );
}
