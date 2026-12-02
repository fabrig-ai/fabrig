//! Start refusals for a write job's change.
use super::super::{Work, forge, tasks};
use super::change_start_fixture;
use alloc::boxed::Box;
use jig_domain_contract::{Up, resources};
use jig_domain_link::{JobBound, JobKind};
use skein_lib::{Duration, List};
use temper_protocol_worker_wire::{
    encode_written_parameter,
    v1::{WriteFile, WriteRequest},
};

fn refusals(encoded: &[u8], other: Option<tasks::Parameter>, delegate: bool, expected: &[u8]) {
    let (mut domain, env, mut context) = change_start_fixture();
    domain.config.write_kind = Some(JobBound {
        kind: JobKind(forge::WRITE_KIND),
        spec: 131_072,
        result: 512,
        deadline: Duration::from_secs(600),
    });
    let mut parameters = List::uncapped();
    let [repository, _] = context.spec.parameters.as_ref() else {
        panic!("the fixture names its repository and branch")
    };
    parameters.push(repository.clone()).expect("room for repository");
    parameters
        .push(tasks::Parameter::Bytes { name: forge::routing::WRITTEN_FILES, value: encoded.into() })
        .expect("room for parameter 24");
    if let Some(other) = other {
        parameters.push(other).expect("room for a conflicting parameter");
    }
    context.spec.parameters = parameters.into_boxed();
    context.authority.delegation.kinds =
        if delegate { Box::new([tasks::AuthorityExecutor::Job(forge::WRITE_KIND)]) } else { Box::new([]) };
    domain.forge.keep_procedure_context(context.clone());
    assert!(!super::super::start_change(&mut domain, &env, &context));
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
    assert!(words.starts_with(expected), "start refusal: {words:?}");
}

fn encoded(paths: &[&[u8]]) -> Box<[u8]> {
    let mut files = List::uncapped();
    for path in paths {
        files.push(WriteFile { path: (*path).into(), text: Box::new([]) }).expect("room for a requested file");
    }
    encode_written_parameter(&WriteRequest { message: b"A write".as_slice().into(), files })
}

#[test]
fn malformed_written_parameters_are_refused_at_the_change_start() {
    const MALFORMED: &[u8] = b"malformed written files parameter 24.";
    for value in [b"not base64!".as_slice(), b"bm90IGEgcmVxdWVzdA==", &encoded(&[]), &encoded(&[b".temper/ci.toml"])] {
        refusals(value, None, true, MALFORMED);
    }
    let request = encoded(&[b".temper/ways.toml"]);
    for (name, value) in [
        (3, b"temper/change".as_slice()),
        (16, &[b'1'; 40]),
        (17, br#"{"version":1,"goal":7}"#),
        (18, b"7:1111111111111111111111111111111111111111"),
        (19, b"feature"),
        (22, b"temper/7/g7"),
    ] {
        refusals(&request, Some(tasks::Parameter::Bytes { name, value: value.into() }), true, MALFORMED);
    }
    refusals(&request, Some(tasks::Parameter::Number { name: 11, value: 1 }), true, MALFORMED);
}

#[test]
fn a_written_change_start_requires_delegation_to_kind_seven() {
    refusals(
        &encoded(&[b".temper/ways.toml"]),
        None,
        false,
        b"change's write: its authority does not delegate to job kind 7.",
    );
}
