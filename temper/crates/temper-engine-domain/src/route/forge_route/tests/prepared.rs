//! The prepared landing builder and its commandless job spec.
use super::super::{ChangeOrigin, forge, forge_change as change, tasks};
use super::{SHA1, SHA256, change_start_fixture, restore_forge, task_change_row, turn_project};
use alloc::boxed::Box;
use forge::settings::{SizedValue, Stock, Value};
use jig_domain_core::test_access;
use jig_domain_link::{JobBound, JobKind};
use skein_lib::Duration;
use temper_protocol_worker_wire::v1::{self, Record};

const HEAD_BOUND: JobBound =
    JobBound { kind: JobKind(forge::HEAD_KIND), spec: 4096, result: 512, deadline: Duration::from_secs(600) };
const SOURCE: &[u8] = b"temper/7/g7";

#[test]
fn prepared_change_uses_parameter_21_and_head_job_pins() {
    let (mut domain, mut env, context) = change_start_fixture();
    env.limits.tasks.parameters = 12;
    let task = context.task;
    let repository = super::adopted(1).provider;
    let mut row = task_change_row(task, None);
    row.repository = repository;
    row.goal = Some(7);
    row.source = Some(SOURCE.into());
    row.source_head = Some(SHA1);
    row.prepared_base = Some(SHA256);
    row.change.state = change::State::Producing { requested: true };
    restore_forge(&mut domain, &env, forge::Stored::Change(Box::new(row)));
    turn_project(&mut domain);
    domain.forge.give_settings_defaults(Box::new([
        Stock { kind: 3, scope: 0, number: 1, value: SizedValue { size: 4, value: Value::Charter(1) } },
        Stock { kind: 3, scope: 0, number: 2, value: SizedValue { size: 4, value: Value::Charter(1) } },
    ]));
    domain.config.head_kind = Some(HEAD_BOUND);
    let terms = test_access::core(&domain.engine).tasks.delegation(task).unwrap();
    let origin = ChangeOrigin { authority: terms.authority, tasks_left: 10, source: None };
    let change = crate::ChangeCall::words(b"Land the goal\nIts summary".as_slice().into(), None);
    let adopted = domain.forge.repository(repository).unwrap();
    let delegate = super::super::prepared_change(
        &domain,
        &env,
        &origin,
        &change,
        adopted,
        b"main".as_slice().into(),
        SOURCE.into(),
        20_000,
    );
    let delegate = match delegate {
        Ok(delegate) => delegate,
        Err(why) => panic!("a prepared delegate fits: {:?}", super::super::task_refusal(why)),
    };
    assert!(delegate.spec.parameters.contains(&tasks::Parameter::Bytes {
        name: temper_engine_domain_forge::routing::PREPARED_SOURCE,
        value: SOURCE.into()
    }));
    assert!(!delegate.spec.parameters.contains(&tasks::Parameter::Number { name: 11, value: 1 }));
    assert_eq!(
        temper_engine_domain_forge::routing::initial_change_title(&delegate.spec.parameters).as_ref(),
        b"Land the goal"
    );
    let offer = super::super::change_delegate(&domain, &env, task, change::Delegate::Head { before: SHA1 }, None)
        .expect("head job fits");
    assert_eq!(offer.executor, tasks::Executor::Job { kind: forge::HEAD_KIND });
    assert_eq!(offer.contract, tasks::Contract::Job { bytes: 512 });
    let job = offer.spec.job.unwrap();
    assert_eq!(job.deadline, HEAD_BOUND.deadline);
    let spec = v1::JobSpec::decode(&v1::CEILINGS, &mut skein_lib::Reader::new(&job.bytes)).unwrap();
    let [(_, source), (_, base)] = super::COMMITS else { panic!("two pinned commits") };
    let expected = skein_lib::bytes::concat(&[
        b"{\"version\": 1, \"goal\": 7, \"source\": \"",
        source,
        b"\", \"base\": \"",
        base,
        b"\"}",
    ]);
    assert_eq!(spec.request, expected);
    assert!(spec.command.is_empty());
}
