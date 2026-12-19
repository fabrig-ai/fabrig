//! A close change: its start is admitted or refused in words, and its job reserves nothing of the change's.
use super::super::{Work, forge, tasks};
use super::change_start_fixture;
use alloc::boxed::Box;
use jig_domain_contract::{Up, resources};
use jig_domain_link::{JobBound, JobKind};
use skein_lib::{Duration, List};

const REQUEST: &[u8] = br#"{"version":1,"goal":7,"changes":[{"task":9,"landed":true}]}"#;

/// What a close change's start came to: its refusal words, or the request its row kept.
#[derive(Debug, PartialEq, Eq)]
enum Start {
    Refused(Box<[u8]>),
    Kept(Box<[u8]>),
}

fn started(declared: bool, delegate: bool, request: &[u8], other: Option<tasks::Parameter>) -> Start {
    let (mut domain, env, mut context) = change_start_fixture();
    domain.config.close_kind = declared.then_some(JobBound {
        kind: JobKind(forge::CLOSE_KIND),
        spec: 16_384,
        result: 512,
        deadline: Duration::from_secs(86_400),
    });
    let mut parameters = List::uncapped();
    let [repository, _] = context.spec.parameters.as_ref() else {
        panic!("the fixture names its repository and branch")
    };
    parameters.push(repository.clone()).expect("room for repository");
    parameters.push(tasks::Parameter::Bytes { name: 2, value: b"goal".as_slice().into() }).expect("room for the base");
    parameters.push(tasks::Parameter::Bytes { name: 17, value: request.into() }).expect("room for parameter 17");
    if let Some(other) = other {
        parameters.push(other).expect("room for another parameter");
    }
    context.spec.parameters = parameters.into_boxed();
    context.authority.delegation.kinds =
        if delegate { Box::new([tasks::AuthorityExecutor::Job(forge::CLOSE_KIND)]) } else { Box::new([]) };
    domain.forge.keep_procedure_context(context.clone());
    if super::super::start_change(&mut domain, &env, &context) {
        let row = domain.forge.change(context.task).expect("an admitted close change has its row");
        return Start::Kept(row.close.clone().expect("the row keeps the close request"));
    }
    assert!(domain.forge.change(context.task).is_none());
    assert!(domain.work.is_empty());
    super::super::start_refused(&mut domain, context.task);
    let Some(Work::Connector(_, Up::Resources(resources::Up::Hold { task, why: tasks::Hold::Procedure, source, .. }))) =
        domain.work.pop()
    else {
        panic!("start holds the change")
    };
    let Some(tasks::HoldSource::Account { words, .. }) = source.as_deref() else { panic!("start refusal account") };
    assert_eq!(task, context.task);
    Start::Refused(words.clone())
}

fn bytes(name: u32, value: &[u8]) -> tasks::Parameter {
    tasks::Parameter::Bytes { name, value: value.into() }
}

#[test]
fn a_close_requests_start_is_admitted_or_refused_in_words() {
    const MALFORMED: &[u8] = b"malformed close request parameter 17.";
    let commit = forge::commit_text(&[1; 32]);
    for (declared, delegate, request, other, expected, case) in [
        (
            true,
            false,
            REQUEST,
            None,
            b"change's close: its authority does not delegate to job kind 4.".as_slice(),
            "no authority for the close job",
        ),
        (false, true, REQUEST, None, b"change's close: job kind 4 is not declared.", "no close job declared"),
        (true, true, b"not a close request", None, MALFORMED, "not a close request"),
        (true, true, REQUEST, Some(bytes(16, &commit)), MALFORMED, "a catch-up commit beside the request"),
        (true, true, REQUEST, Some(bytes(3, b"temper/handed")), MALFORMED, "a branch beside the request"),
        (
            true,
            true,
            REQUEST,
            Some(tasks::Parameter::Number { name: 11, value: 1 }),
            MALFORMED,
            "a handed branch beside the request",
        ),
    ] {
        let Start::Refused(words) = started(declared, delegate, request, other) else {
            panic!("{case}: the start was admitted")
        };
        assert!(words.starts_with(expected), "{case}: {words:?}");
    }
}

#[test]
fn a_close_change_ignores_legacy_hook_parameter_twenty() {
    for legacy in [None, Some(bytes(20, forge::jobs::CLOSE_HOOK)), Some(bytes(20, b"/ignored"))] {
        assert_eq!(started(true, true, REQUEST, legacy), Start::Kept(REQUEST.into()));
    }
}

#[test]
fn a_close_job_reserves_none_of_its_changes_spend_and_delegates_nothing() {
    let (_, _, mut context) = super::change_choice_world();
    context.authority.budget.spend = 40;
    context.authority.delegation.kinds = Box::new([tasks::AuthorityExecutor::Job(forge::CLOSE_KIND)]);
    context.authority.delegation.tasks = 6;
    context.authority.delegation.depth = 2;
    let job = temper_engine_domain_translate::change_delegate::close_authority(&context);
    assert_eq!(job.budget.spend, 0);
    assert!(job.delegation.kinds.is_empty());
    assert_eq!((job.delegation.tasks, job.delegation.depth), (0, 0));
    assert_eq!(context.authority.budget.spend, 40, "the change keeps its own");
}
