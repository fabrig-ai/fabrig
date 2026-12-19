//! A change keeps the forge's charters from the step that makes it, and a change whose charter the deployment no
//! longer offers holds saying so instead of starting a delegate.
use super::super::{Work, forge, forge_change, tasks};
use super::{
    admitting_delegate, change_start_fixture, offer_fixture_procedure, restore_forge_with_engine_waits, task_change_row,
};
use alloc::boxed::Box;
use forge::settings::{SizedValue, Value};
use jig_domain_contract::{Up, procedures, resources as resource_port};

const PRODUCER: u32 = 1;
const REVIEW: u32 = 2;

fn select(domain: &mut super::super::Domain, producer: u32, review: u32) {
    let stock = |number, charter| forge::settings::Stock {
        kind: 3,
        scope: 0,
        number,
        value: SizedValue { size: 4, value: Value::Charter(charter) },
    };
    domain.forge.give_settings_defaults(Box::new([stock(PRODUCER, producer), stock(REVIEW, review)]));
}

#[test]
fn a_change_reads_the_forges_review_charter_when_it_is_made_and_keeps_it() {
    for (selected, expected) in [(None, 4), (Some(2), 2)] {
        let (mut domain, env, context) = change_start_fixture();
        if let Some(charter) = selected {
            select(&mut domain, PRODUCER, charter);
        }
        assert!(super::super::start_change(&mut domain, &env, &context));
        let made = domain.forge.change(context.task).expect("the change").review_charter;
        assert_eq!(made, expected, "selected {selected:?}");
        // The deployment selects the producer charter's role anew; the change made before keeps its own.
        select(&mut domain, PRODUCER, 1);
        assert_eq!(domain.forge.charters().review, 1);
        assert_eq!(domain.forge.change(context.task).expect("the change").review_charter, made, "kept");
    }
}

#[test]
fn a_change_whose_producer_charter_is_no_longer_offered_holds_saying_so_and_starts_no_delegate() {
    const UNOFFERED: u32 = 9;
    let (mut domain, env, task) =
        crate::tests::live_task(None, tasks::Executor::Procedure { connector: 0, code: super::super::CHANGE_CODE });
    let mut row = task_change_row(task, Some(7));
    row.producing_charter = UNOFFERED;
    row.review_charter = 4;
    domain.forge.restore_begin(env.wall);
    restore_forge_with_engine_waits(&mut domain, &env, forge::Stored::Change(Box::new(row)));
    offer_fixture_procedure(&mut domain, task);
    let (connector, _, step) = domain.forge.offered_step(task).expect("due change");
    let context = domain.forge.procedure_context(task).unwrap().clone();
    domain.forge_delegating.insert((task, step), admitting_delegate(forge_change::Delegate::Produce)).unwrap();
    let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
    let refused = jig_domain_contract::ops::Refused {
        at: None,
        why: jig_domain_contract::ops::Why::Denied {
            answer: jig_domain_authority::Answer::Refuse,
            findings: Box::new([jig_domain_authority::Finding::Executor {
                source: jig_domain_authority::Source::Deployment,
                executor: None,
            }]),
        },
    };
    super::super::super::asks::ask(
        &mut domain,
        &env,
        &mut decision,
        connector,
        jig_domain_contract::Ask::Procedures(procedures::Ask::StepRefused {
            context: Some(Box::new(context)),
            task,
            step,
            why: refused,
        }),
    );
    let Some(Work::Connector(_, Up::Resources(resource_port::Up::Hold { task: held, source: Some(source), .. }))) =
        domain.work.pop()
    else {
        panic!("an unoffered charter holds the change")
    };
    assert_eq!(held, task);
    let tasks::HoldSource::Account { words, .. } = *source else { panic!("the forge's account") };
    assert_eq!(
        words.as_ref(),
        b"the change's producer charter 9 is no longer offered; cancel the change or make it again".as_slice()
    );
}
