//! Start refusals for a change handed a documents snapshot.
use super::super::{Work, forge, tasks};
use super::change_start_fixture;
use jig_domain_contract::{Up, resources};

const COMMIT: &[u8] = b"1111111111111111111111111111111111111111";

/// A change whose parameter 23 is `parameter` is not started, and is held saying so.
#[expect(clippy::disallowed_types, clippy::disallowed_methods, reason = "the start refusal is built and shown as text")]
fn refused(parameter: tasks::Parameter) {
    let (mut domain, env, mut context) = change_start_fixture();
    let mut parameters = context.spec.parameters.to_vec();
    parameters.push(parameter);
    context.spec.parameters = parameters.into_boxed_slice();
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
    assert!(
        words.starts_with(b"malformed handed documents parameter 23: expected TASK:COMMIT"),
        "start refusal: {}",
        String::from_utf8_lossy(words)
    );
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test builds its words and rows from owned text")]
fn a_malformed_handed_documents_parameter_is_refused_at_the_change_start() {
    let pinned = |task: &[u8], commit: &[u8]| [task, b":", commit].concat();
    for value in [
        b"10:1a2b3c4d5e6f".to_vec(),
        pinned(b"0", COMMIT),
        pinned(b"", COMMIT),
        pinned(b"x", COMMIT),
        pinned(b"7", b""),
        [b"7".as_slice(), COMMIT].concat(),
    ] {
        refused(tasks::Parameter::Bytes { name: forge::routing::HANDED_DOCUMENTS, value: value.into() });
    }
    refused(tasks::Parameter::Number { name: forge::routing::HANDED_DOCUMENTS, value: 7 });
}
