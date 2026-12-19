//! A prepared landing's change is refused at its start when it also names another producer's parameters.
use super::super::{Work, forge, tasks};
use super::change_start_fixture;
use jig_domain_contract::{Up, resources};

#[test]
fn a_prepared_change_naming_another_producers_parameter_is_held_at_its_start() {
    const SOURCE: &[u8] = b"temper/7/g7";
    const WORDS: &[u8] = b"malformed prepared landing parameter 22: another source or producer was also given.";
    for extra in [
        tasks::Parameter::Number { name: 11, value: 1 },
        tasks::Parameter::Bytes { name: 3, value: b"temper/change".as_slice().into() },
        tasks::Parameter::Bytes { name: 16, value: b"0123456789abcdef0123456789abcdef01234567".as_slice().into() },
        tasks::Parameter::Bytes { name: 17, value: br#"{"version":1,"goal":1}"#.as_slice().into() },
        tasks::Parameter::Bytes { name: 18, value: b"commit".as_slice().into() },
        tasks::Parameter::Bytes { name: 19, value: b"docs/change".as_slice().into() },
    ] {
        let (mut domain, env, mut context) = change_start_fixture();
        let [repository, _] = context.spec.parameters.as_ref() else {
            panic!("the fixture names its repository and branch")
        };
        context.spec.parameters = Box::new([
            repository.clone(),
            tasks::Parameter::Bytes { name: forge::routing::PREPARED_SOURCE, value: SOURCE.into() },
            extra.clone(),
        ]);
        domain.forge.keep_procedure_context(context.clone());
        assert!(!super::super::start_change(&mut domain, &env, &context), "{extra:?}");
        assert!(domain.forge.change(context.task).is_none());
        super::super::start_refused(&mut domain, context.task);
        let Some(Work::Connector(
            _,
            Up::Resources(resources::Up::Hold { task, why: tasks::Hold::Procedure, source, .. }),
        )) = domain.work.pop()
        else {
            panic!("start holds the change: {extra:?}")
        };
        let Some(tasks::HoldSource::Account { words, .. }) = source.as_deref() else { panic!("start refusal account") };
        assert_eq!(task, context.task);
        assert!(words.starts_with(WORDS), "{extra:?}: {words:?}");
    }
}
