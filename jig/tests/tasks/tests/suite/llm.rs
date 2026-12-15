//! An agent task's LLM choice: kept with the task, moved by Amend, given to a delegate, and
//! refused naming the model and why (domain/tasks/README.md, sections 3 and 4 and domain/tasks/changes.md; domain/authority-checks.md,
//! section 1.1).
use jig_domain_tasks::{
    self as tasks, Amendment, Authority, CharterModels, Domain, Event, Executor, LlmChoice, LlmFault, LlmLater,
    ModelEffort, Models, Party, PersonAddress, Problem, Refusal,
};
use jig_tasks_world::{LIMITS, PERSON, PERSON_REPORT_LIMITS, Reply, World, authority, domain, task, task_for};

const LLM_REQUESTER: Party = Party::Person(1);

fn effort(model: u8, effort: Option<u8>) -> ModelEffort {
    ModelEffort { model, effort, speed: None }
}

fn speed(model: ModelEffort, name: &[u8]) -> ModelEffort {
    ModelEffort { speed: Some(skein_lib::Name::from_checked(name).expect("fixture speed")), ..model }
}

fn choice(main: ModelEffort, subagents: &[ModelEffort]) -> LlmChoice {
    LlmChoice { later: None, account: None, main: Some(main), subagents: Some(subagents.into()) }
}

fn later(main: ModelEffort, subagents: &[ModelEffort]) -> LlmChoice {
    LlmChoice {
        later: Some(LlmLater { main: Some(main), subagents: Some(subagents.into()) }),
        ..choice(effort(0, Some(0)), &[])
    }
}

fn allowing(models: u64) -> Authority {
    Authority { models: Models::Named(models), ..authority() }
}

fn chosen(number: u64, models: u64, llm: LlmChoice) -> jig_domain_tasks::New {
    chosen_for(number, models, llm, Executor::Agent { charter: 1 })
}

fn chosen_for(number: u64, models: u64, llm: LlmChoice, executor: Executor) -> tasks::New {
    let mut new = task_for(number, &[], executor);
    new.authority = allowing(models);
    new.llm = Some(llm);
    new
}

fn amend(world: &mut World, task: u64, authority: Option<Authority>, llm: Option<LlmChoice>) -> Reply {
    let reply_to = world.to();
    let message = world.record(task).last_message + 1;
    world.send(Event::Amend {
        reads_project: false,
        operation: tasks::Amend {
            funder: None,
            task,
            message,
            stop_run: false,
            amendment: Box::new(Amendment {
                wake_mark: None,
                cadence: None,
                name: None,
                tracked: None,
                addressed: None,
                instructions: None,
                release: None,
                spec: None,
                wake: None,
                dependencies: None,
                authority,
                llm,
                reason: b"another model".as_slice().into(),
            }),
        },
        places: Box::new([]),
        reply_to,
        by: LLM_REQUESTER,
    });
    world.replies.last_key_value().expect("amendment answered").1.clone()
}

fn refused(reply: &Reply, model: u8, why: LlmFault) {
    assert!(
        matches!(reply, Reply::Refused(Problem { why: Refusal::Llm { model: m, why: w }, .. }) if *m == model && *w == why),
        "expected {model} {why:?}, got {reply:?}"
    );
}

#[test]
fn a_choice_is_kept_through_a_restart_amended_and_given_to_a_delegate() {
    let mut world = World::new(71, LIMITS);
    let first = LlmChoice {
        later: Some(LlmLater { main: Some(effort(2, Some(0))), subagents: Some(Box::new([effort(1, None)])) }),
        ..choice(effort(0, Some(1)), &[effort(1, None), effort(2, Some(0))])
    };
    assert_eq!(world.make(LLM_REQUESTER, vec![chosen(1, 0b111, first.clone())]), Reply::Made(vec![1]));
    assert_eq!(world.record(1).agent().expect("agent task").llm, Some(first));
    world.restart();

    let second = choice(effort(2, Some(0)), &[]);
    assert!(!matches!(amend(&mut world, 1, None, Some(second.clone())), Reply::Refused(_)));
    assert_eq!(world.record(1).agent().expect("agent task").llm, Some(second.clone()));
    assert_eq!(
        world.record(1).agent().expect("agent task").llm.as_ref().unwrap().later,
        None,
        "an amendment replaces the whole choice"
    );
    assert!(!matches!(amend(&mut world, 1, None, None), Reply::Refused(_)), "no choice leaves it unchanged");
    assert_eq!(world.record(1).agent().expect("agent task").llm, Some(second.clone()));

    let mut child = chosen(2, 0b010, choice(effort(1, None), &[]));
    child.funder = jig_domain_tasks::Funder::Task(1);
    assert_eq!(world.make(Party::Task(1), vec![child]), Reply::Made(vec![2]));
    assert_eq!(world.record(2).agent().expect("agent task").llm, Some(choice(effort(1, None), &[])));
    world.restart();
    assert_eq!(world.record(1).agent().expect("agent task").llm, Some(second));
}

#[test]
#[expect(clippy::too_many_lines, reason = "all the LLM refusal cases run the same batch and direct checks")]
fn a_choice_is_refused_naming_its_first_failing_model_and_why() {
    let procedure = Executor::Procedure { connector: 1, code: 1 };
    let person = Executor::Person(PersonAddress::Person(PERSON));
    let cases = [
        (Executor::Agent { charter: 1 }, 0b1111, choice(effort(9, None), &[]), 9, LlmFault::Unconfigured),
        (Executor::Agent { charter: 1 }, 0b1111, choice(effort(0, Some(2)), &[]), 0, LlmFault::Effort),
        (Executor::Agent { charter: 1 }, 0b1111, choice(effort(0, None), &[]), 0, LlmFault::Effort),
        (
            Executor::Agent { charter: 1 },
            0b1111,
            choice(effort(0, Some(0)), &[effort(1, Some(0))]),
            1,
            LlmFault::Effort,
        ),
        (Executor::Agent { charter: 1 }, 0b1111, choice(effort(1, None), &[effort(3, None)]), 3, LlmFault::Charter),
        (Executor::Agent { charter: 1 }, 0b1111, choice(effort(3, None), &[]), 3, LlmFault::Charter),
        (
            Executor::Agent { charter: 1 },
            0b0001,
            choice(effort(0, Some(0)), &[effort(1, None)]),
            1,
            LlmFault::Authority,
        ),
        (
            Executor::Agent { charter: 1 },
            0b1111,
            choice(effort(0, Some(0)), &[effort(1, None), effort(1, None)]),
            1,
            LlmFault::Repeated,
        ),
        (Executor::Agent { charter: 1 }, 0b1111, later(effort(9, None), &[]), 9, LlmFault::Unconfigured),
        (Executor::Agent { charter: 1 }, 0b1111, later(effort(0, Some(2)), &[]), 0, LlmFault::Effort),
        (Executor::Agent { charter: 1 }, 0b1111, later(effort(3, None), &[]), 3, LlmFault::Charter),
        (Executor::Agent { charter: 1 }, 0b0001, later(effort(1, None), &[]), 1, LlmFault::Authority),
        (
            Executor::Agent { charter: 1 },
            0b1111,
            later(effort(1, None), &[effort(2, Some(0)), effort(2, Some(0))]),
            2,
            LlmFault::Repeated,
        ),
        (Executor::Agent { charter: 1 }, 0b1111, later(effort(1, None), &[effort(9, None)]), 9, LlmFault::Unconfigured),
        (Executor::Agent { charter: 1 }, 0b1111, later(effort(1, None), &[effort(0, Some(2))]), 0, LlmFault::Effort),
        (Executor::Agent { charter: 1 }, 0b1111, later(effort(1, None), &[effort(3, None)]), 3, LlmFault::Charter),
        (Executor::Agent { charter: 1 }, 0b0001, later(effort(0, Some(0)), &[effort(1, None)]), 1, LlmFault::Authority),
        (
            Executor::Agent { charter: 2 },
            0b1111,
            LlmChoice {
                later: Some(LlmLater { main: Some(effort(3, None)), subagents: Some(Box::new([])) }),
                ..choice(effort(3, None), &[])
            },
            3,
            LlmFault::Charter,
        ),
        (
            Executor::Agent { charter: 1 },
            0b1111,
            choice(speed(effort(0, Some(0)), b"unknown"), &[]),
            0,
            LlmFault::Speed,
        ),
        (
            Executor::Agent { charter: 1 },
            0b1111,
            choice(speed(effort(0, Some(0)), b"priority"), &[]),
            0,
            LlmFault::Speed,
        ),
        (
            Executor::Agent { charter: 1 },
            0b1111,
            choice(effort(0, Some(0)), &[speed(effort(1, None), b"fast")]),
            1,
            LlmFault::Speed,
        ),
        (Executor::Agent { charter: 1 }, 0b1111, later(speed(effort(1, None), b"fast"), &[]), 1, LlmFault::Speed),
        (
            Executor::Agent { charter: 1 },
            0b1111,
            later(effort(1, None), &[speed(effort(2, Some(0)), b"fast")]),
            2,
            LlmFault::Speed,
        ),
        (procedure, 0b1111, choice(effort(1, None), &[]), 1, LlmFault::Procedure),
        (person, 0b1111, choice(effort(1, None), &[]), 1, LlmFault::Procedure),
    ];
    let mut charters = jig_tasks_world::charters();
    charters[0].speeds =
        Box::new([tasks::DeclaredSpeed { model: 0, name: skein_lib::Name::from_checked(b"fast").unwrap() }]);
    charters[1].resumes = true;
    let domain = Domain::new(
        &LIMITS,
        tasks::Kept { revisions: 4, versions: 8 },
        72,
        1,
        charters.clone(),
        jig_tasks_world::catalogue(),
    );
    for (executor, models, llm, model, why) in cases {
        let mut world = World::new(72, PERSON_REPORT_LIMITS);
        world.send(Event::Charters { newest: 1, charters: charters.clone(), catalogue: jig_tasks_world::catalogue() });
        let before = world.records.clone();
        if let Executor::Agent { charter } = executor {
            assert_eq!(domain.check_llm(charter, Models::Named(models), &llm), Err(Refusal::Llm { model, why }));
        }
        let new = chosen_for(1, models, llm, executor);
        refused(&world.make(LLM_REQUESTER, vec![new]), model, why);
        assert_eq!(world.records, before, "{why:?} writes nothing");
    }
}

#[test]
fn a_delegates_choice_is_refused_outside_its_charters_models_without_writes() {
    let mut world = World::new(75, LIMITS);
    assert_eq!(world.make(LLM_REQUESTER, vec![task(1, &[])]), Reply::Made(vec![1]));
    let before = world.records.clone();
    let mut child = chosen(2, 0b1111, choice(effort(0, Some(0)), &[effort(3, None)]));
    child.funder = jig_domain_tasks::Funder::Task(1);
    refused(&world.make(Party::Task(1), vec![child]), 3, LlmFault::Charter);
    assert_eq!(world.records, before, "the refused delegate writes nothing");
}

#[test]
fn standard_and_none_pass_without_declared_speeds() {
    for main in [effort(1, None), speed(effort(1, None), tasks::STANDARD_SPEED)] {
        let mut world = World::new(76, LIMITS);
        let llm = later(main, &[speed(effort(2, Some(0)), tasks::STANDARD_SPEED)]);
        assert_eq!(domain(&LIMITS, 76).check_llm(1, Models::ALL, &llm), Ok(()));
        assert_eq!(world.make(LLM_REQUESTER, vec![chosen(1, 0b111, llm)]), Reply::Made(vec![1]));
    }
}

#[test]
fn a_choice_checked_alone_fits_or_names_an_unoffered_charter() {
    let domain = domain(&LIMITS, 76);
    let mut fitting = choice(effort(0, Some(1)), &[effort(1, None), effort(2, Some(0))]);
    fitting.account = Some(u32::MAX);
    assert_eq!(domain.check_llm(1, Models::Named(0b111), &fitting), Ok(()));
    assert_eq!(domain.check_llm(9, Models::ALL, &fitting), Err(Refusal::Llm { model: 0, why: LlmFault::Charter }));
}

#[test]
fn a_choice_checked_alone_uses_the_newest_charter_including_its_removal() {
    let mut charters = jig_tasks_world::charters().into_vec();
    charters.push(CharterModels {
        resumes: false,
        number: 1,
        revision: 2,
        models: Some(Box::new([1])),
        later: None,
        extra: Box::default(),
        efforts: Box::new([tasks::EffortLevels::empty()]),
        speeds: Box::default(),
    });
    charters.push(CharterModels {
        resumes: false,
        number: 2,
        revision: 2,
        models: None,
        later: None,
        extra: Box::default(),
        efforts: Box::default(),
        speeds: Box::default(),
    });
    let domain = Domain::new(
        &LIMITS,
        jig_domain_tasks::Kept { revisions: 4, versions: 8 },
        77,
        2,
        charters.into_boxed_slice(),
        jig_tasks_world::catalogue(),
    );
    assert_eq!(domain.check_llm(1, Models::ALL, &choice(effort(1, None), &[])), Ok(()));
    assert_eq!(
        domain.check_llm(1, Models::ALL, &choice(effort(0, Some(0)), &[])),
        Err(Refusal::Llm { model: 0, why: LlmFault::Charter })
    );
    assert_eq!(
        domain.check_llm(2, Models::ALL, &choice(effort(3, None), &[])),
        Err(Refusal::Llm { model: 3, why: LlmFault::Charter })
    );
}

#[test]
fn an_amendment_s_choice_and_a_narrowed_authority_are_checked_against_each_other() {
    let mut world = World::new(73, LIMITS);
    let kept = choice(effort(0, Some(0)), &[effort(1, None)]);
    assert_eq!(world.make(LLM_REQUESTER, vec![chosen(1, 0b011, kept.clone())]), Reply::Made(vec![1]));
    refused(&amend(&mut world, 1, None, Some(choice(effort(2, Some(0)), &[]))), 2, LlmFault::Authority);
    refused(&amend(&mut world, 1, Some(allowing(0b001)), None), 1, LlmFault::Authority);
    assert_eq!(world.record(1).agent().expect("agent task").llm, Some(kept));
    assert_eq!(world.record(1).authority.models, Models::Named(0b011));

    let mut procedure = task(2, &[]);
    procedure.executor = Executor::Procedure { connector: 1, code: 1 };
    assert_eq!(world.make(LLM_REQUESTER, vec![procedure]), Reply::Made(vec![2]));
    refused(&amend(&mut world, 2, None, Some(choice(effort(1, None), &[]))), 1, LlmFault::Procedure);
}

#[test]
fn a_charter_s_default_is_its_first_models_within_authority_with_their_first_efforts() {
    let domain = domain(&LIMITS, 74);
    assert_eq!(
        domain.default_llm(1, Models::Named(0b111)),
        Some(choice(effort(0, Some(0)), &[effort(1, None), effort(2, Some(0))]))
    );
    assert_eq!(domain.default_llm(1, Models::Named(0b1110)), Some(choice(effort(1, None), &[effort(2, Some(0))])));
    assert_eq!(domain.default_llm(2, Models::Named(0b1000)), Some(choice(effort(3, None), &[])));
    assert_eq!(domain.default_llm(2, Models::Named(0b0111)), None, "the authority allows none of the charter's");
    assert_eq!(domain.default_llm(9, Models::ALL), None, "the charter is not configured");
}
