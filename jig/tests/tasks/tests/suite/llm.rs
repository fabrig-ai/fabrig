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

const A1: u8 = 0;
const A2: u8 = 1;
const B1: u8 = 2;
const B2: u8 = 3;
const FIRST_ONLY: u64 = 1 << A1;
const LATER_ONLY: u64 = 1 << B1;
const BOTH: u64 = FIRST_ONLY | LATER_ONLY;

fn blank_choice() -> LlmChoice {
    LlmChoice { account: None, main: None, subagents: None, later: None }
}

fn with_phases(world: &mut World, newest: u32, later: Option<[u8; 2]>, resumes: bool) {
    let catalogue = jig_tasks_world::catalogue();
    let mut charter = jig_tasks_world::charters()[0].clone();
    charter.revision = newest;
    charter.models = Some(Box::new([A1, A2]));
    charter.later = later.map(Box::<[u8]>::from);
    charter.extra = Box::new([B1, B2]);
    charter.efforts = catalogue.iter().map(|row| row.efforts.clone()).collect();
    charter.resumes = resumes;
    let charters = if newest == 1 {
        Box::<[_]>::from([charter])
    } else {
        Box::<[_]>::from([jig_tasks_world::charters()[0].clone(), charter])
    };
    world.send(Event::Charters { newest, charters, catalogue });
}

#[test]
fn batch_and_amendment_check_the_phases_left_to_the_charter() {
    let main = effort(A1, Some(0));
    let subagent = LlmChoice { subagents: Some(Box::new([main])), ..blank_choice() };
    let later_main = |chosen| Some(LlmLater { main: Some(chosen), subagents: None });
    let later_first = LlmChoice { later: later_main(main), ..blank_choice() };
    let cases = [
        (FIRST_ONLY, None, Some(B1)),
        (FIRST_ONLY, Some(LlmChoice { main: Some(main), ..blank_choice() }), None),
        (FIRST_ONLY, Some(subagent.clone()), Some(B1)),
        (FIRST_ONLY, Some(later_first.clone()), None),
        (FIRST_ONLY, Some(LlmChoice { main: Some(main), ..later_first }), None),
        (LATER_ONLY, None, Some(A1)),
        (LATER_ONLY, Some(LlmChoice { later: later_main(effort(B1, Some(0))), ..blank_choice() }), Some(A1)),
    ];
    for (models, choice, denied) in cases {
        let mut world = World::new(77, LIMITS);
        with_phases(&mut world, 1, Some([B1, B2]), false);
        let allowed_main = if models == FIRST_ONLY { main } else { effort(B1, Some(0)) };
        let original = LlmChoice { main: Some(allowed_main), ..blank_choice() };
        assert_eq!(world.make(LLM_REQUESTER, vec![chosen(1, models, original.clone())]), Reply::Made(vec![1]));
        let new = tasks::New { llm: choice.clone(), authority: allowing(models), ..task(2, &[]) };
        let made = world.make(LLM_REQUESTER, vec![new]);
        let amended = amend(&mut world, 1, None, Some(choice.clone().unwrap_or_else(blank_choice)));
        if let Some(model) = denied {
            refused(&made, model, LlmFault::Authority);
            refused(&amended, model, LlmFault::Authority);
            assert_eq!(world.record(1).llm(), Some(&original));
        } else {
            assert_eq!(made, Reply::Made(vec![2]));
            assert_eq!(amended, Reply::Done);
            assert_eq!(world.record(1).llm(), choice.as_ref());
            assert_eq!(world.record(2).llm(), choice.as_ref());
        }
    }

    let mut world = World::new(78, LIMITS);
    with_phases(&mut world, 1, None, false);
    assert_eq!(world.make(LLM_REQUESTER, vec![chosen(1, FIRST_ONLY, subagent.clone())]), Reply::Made(vec![1]));
    assert_eq!(amend(&mut world, 1, None, Some(blank_choice())), Reply::Done);
    assert_eq!(amend(&mut world, 1, None, Some(subagent)), Reply::Done);
}

#[test]
fn batch_and_amendment_keep_normal_choices_and_record_a_clear() {
    let mut world = World::new(79, LIMITS);
    let empty_later = Some(LlmLater { main: None, subagents: None });
    let empty = LlmChoice { later: empty_later.clone(), ..blank_choice() };
    let no_subagents = LlmChoice { subagents: Some(Box::new([])), ..blank_choice() };
    let with_empty_later = LlmChoice { later: empty_later, ..no_subagents.clone() };
    let account = LlmChoice { account: Some(42), ..blank_choice() };
    assert_eq!(
        world.make(
            LLM_REQUESTER,
            vec![chosen(1, FIRST_ONLY, empty.clone()), chosen(2, FIRST_ONLY, with_empty_later.clone())]
        ),
        Reply::Made(vec![1, 2]),
    );
    assert_eq!(world.record(1).llm(), None);
    assert_eq!(world.record(1).effort_names(), None);
    assert_eq!(world.record(2).llm(), Some(&no_subagents));
    assert_eq!(amend(&mut world, 1, None, Some(with_empty_later)), Reply::Done);
    assert_eq!(world.record(1).llm(), Some(&no_subagents));
    assert_eq!(amend(&mut world, 1, None, Some(account.clone())), Reply::Done);
    assert_eq!(world.record(1).llm(), Some(&account));
    assert_eq!(amend(&mut world, 1, None, None), Reply::Done);
    assert_eq!(world.record(1).llm(), Some(&account));
    assert_eq!(amend(&mut world, 1, None, Some(empty)), Reply::Done);
    assert_eq!(world.record(1).llm(), None);
    assert_eq!(world.record(1).effort_names(), None);
    let revision = world.record(1).revision;
    let cleared = tasks::DecidedLlm { account: None, main: None, subagents: None, later: None };
    assert!(world.records.values().any(|row| matches!(
        row,
        tasks::Stored::Activity(row) if row.task == 1 && row.line == tasks::Line::Decided {
            revision, proposal: None, llm: Some(Box::new(cleared.clone())),
        }
    )));
    world.restart();
    assert_eq!(world.record(1).llm(), None);
    assert_eq!(world.record(2).llm(), Some(&no_subagents));
}

#[test]
fn whole_choice_refusals_name_the_first_named_model_or_the_charter_default() {
    let mut world = World::new(80, LIMITS);
    with_phases(&mut world, 1, None, true);
    let named = LlmChoice {
        later: Some(LlmLater { main: None, subagents: Some(Box::new([effort(B1, Some(0))])) }),
        ..blank_choice()
    };
    refused(&world.make(LLM_REQUESTER, vec![chosen(1, BOTH, named.clone())]), B1, LlmFault::Charter);
    let procedure = Executor::Procedure { connector: 1, code: 1 };
    refused(&world.make(LLM_REQUESTER, vec![chosen_for(1, BOTH, named, procedure)]), B1, LlmFault::Procedure);
    let no_model = LlmChoice { later: Some(LlmLater { main: None, subagents: Some(Box::new([])) }), ..blank_choice() };
    refused(&world.make(LLM_REQUESTER, vec![chosen(1, BOTH, no_model.clone())]), A1, LlmFault::Charter);
    assert_eq!(world.make(LLM_REQUESTER, vec![chosen_for(1, BOTH, no_model, procedure)]), Reply::Made(vec![1]));
    assert_eq!(world.record(1).llm(), None);
    let empty_later = LlmChoice { later: Some(LlmLater { main: None, subagents: None }), ..blank_choice() };
    assert_eq!(world.make(LLM_REQUESTER, vec![chosen(2, FIRST_ONLY, empty_later)]), Reply::Made(vec![2]));
    assert_eq!(world.record(2).llm(), None);
}

#[test]
fn a_revision_move_checks_the_later_main_left_to_the_new_charter() {
    let mut world = World::new(81, LIMITS);
    let left = LlmChoice { subagents: Some(Box::new([])), ..blank_choice() };
    assert_eq!(
        world.make(LLM_REQUESTER, vec![chosen(1, FIRST_ONLY, left.clone()), chosen(2, BOTH, left.clone())]),
        Reply::Made(vec![1, 2]),
    );
    with_phases(&mut world, 2, Some([B1, B2]), false);
    world.send(Event::MoveToNewest { from: None });
    assert_eq!(world.record(1).settings.task, 1);
    assert_eq!(world.record(2).settings.task, 2);
    assert_eq!(world.record(1).llm(), Some(&left));
    assert_eq!(world.record(2).llm(), Some(&left));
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
