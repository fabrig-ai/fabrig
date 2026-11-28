use super::{change_start_fixture, restore_forge};
use crate::route::forge_route::{change_delegate, start_change};
use jig_domain_tasks::{CharterRef, CharterScope, Parameter, Party};
use skein_lib::List;
use temper_engine_domain_forge::WAY_CHANGE;
use temper_engine_domain_forge::change_way::{WayCharter, way_gate_number};
use temper_engine_domain_forge_change::{Delegate, Route};

const CHANGE_TEXT: &[u8] = br#"
into = "base"
questions = "up"
[producer]
charter = "implementer"
scope = "project"
[landing]
ci = true
up_to_date = true
approvals = [{ role = "owner", people = 1, freshness = "clean" }]
[[gates]]
from = "way"
name = "review"
charter = "lens"
scope = "project"
[[gates]]
from = "defaults"
name = "review"
charter = "docs-review"
scope = "project"
path_only = true
[[rules]]
patterns = ["docs/**"]
ci = true
up_to_date = false
approvals = []
gates = ["review"]
"#;

fn parameter(text: &[u8]) -> Parameter {
    Parameter::Bytes { name: WAY_CHANGE, value: text.into() }
}

fn parameters(existing: &[Parameter], more: Box<[Parameter]>) -> Box<[Parameter]> {
    let mut result = List::uncapped();
    for prior in existing {
        result.push(prior.clone()).unwrap();
    }
    for item in more {
        result.push(item).unwrap();
    }
    result.into_boxed()
}

#[test]
fn a_way_change_records_its_criteria_and_routes_its_own_charters() {
    let (mut domain, mut env, mut context) = change_start_fixture();
    env.limits.tasks.parameters = 5;
    env.limits.tasks.spec_bytes = 4096;
    context.spec.parameters = parameters(&context.spec.parameters, Box::new([parameter(CHANGE_TEXT)]));
    context.requester = Party::Task(1);
    assert!(start_change(&mut domain, &env, &context));
    let row = domain.forge.change(context.task).unwrap();
    let policy = row.way_policy.as_ref().expect("the change task records parameter 21");
    assert!(policy.landing.ci && policy.landing.up_to_date);
    assert_eq!(policy.landing.approvals.len(), 1);
    assert_eq!(policy.landing.approvals[0].role, 0);
    assert_eq!(row.questions.route, Route::Up);
    assert_eq!(policy.producer, Some(WayCharter::Project(b"implementer".as_slice().into())));
    assert_eq!(policy.rules[0].patterns[0].as_ref(), b"docs/**");
    assert_eq!(policy.rules[0].gates[0].as_ref(), b"review");
    assert!(policy.gates[1].defaults && policy.gates[1].path_only);
    let (cold, hot) = row.clone().split();
    assert_eq!(cold.way_policy, row.way_policy);
    assert_eq!(temper_engine_domain_forge::ChangeRow::join(cold, hot), *row);
    let mut opened = row.clone();
    opened.pull = Some(7);
    opened.change.last_head = Some([1; 32]);
    restore_forge(&mut domain, &env, temper_engine_domain_forge::Stored::Change(Box::new(opened)));

    for (kind, charter) in [
        (Delegate::Produce, b"implementer".as_slice()),
        (Delegate::Gate { number: way_gate_number(0), head: [1; 32] }, b"lens".as_slice()),
        (Delegate::Gate { number: way_gate_number(1), head: [1; 32] }, b"docs-review".as_slice()),
    ] {
        let Some(child) = change_delegate(&domain, &env, context.task, kind, None) else {
            panic!("agent delegate {kind:?}");
        };
        assert_eq!(child.charter_scope, CharterScope::Project);
        assert_eq!(child.charter, Some(CharterRef::Project(charter.into())));
    }
}

#[test]
fn a_way_change_refuses_bad_text_and_conflicts_with_legacy_parameters() {
    let conflicting: [Box<[Parameter]>; 3] = [
        Box::new([parameter(b"questions = false")]),
        Box::new([Parameter::Number { name: 11, value: 1 }, parameter(CHANGE_TEXT)]),
        Box::new([Parameter::Number { name: WAY_CHANGE, value: 1 }]),
    ];
    for case in conflicting {
        let (mut domain, env, mut context) = change_start_fixture();
        context.spec.parameters = parameters(&context.spec.parameters, case);
        assert!(!start_change(&mut domain, &env, &context));
        assert!(domain.forge.change(context.task).is_none());
        assert!(domain.work.is_empty(), "a malformed specification changes nothing");
    }
}

#[test]
fn a_way_change_keeps_the_producerless_llm_parameter() {
    let (mut domain, env, mut context) = change_start_fixture();
    context.requester = Party::Task(1);
    context.spec.parameters = parameters(
        &context.spec.parameters,
        Box::new([parameter(CHANGE_TEXT), Parameter::Bytes { name: 11, value: b";0;2".as_slice().into() }]),
    );
    assert!(start_change(&mut domain, &env, &context), "LLM-only 11 is compatible with 21");
    let row = domain.forge.change(context.task).unwrap();
    assert_eq!(row.producing_llm.as_ref().unwrap().main.model, 0);
    assert_eq!(row.review_llm.as_ref().unwrap().main.model, 2);
    assert_eq!(row.way_policy.as_ref().unwrap().producer, Some(WayCharter::Project(b"implementer".as_slice().into())));
    assert_eq!(row.questions.route, Route::Up);
}

#[test]
fn a_way_change_refuses_a_producer_in_parameter_11() {
    let (mut domain, env, mut context) = change_start_fixture();
    context.spec.parameters = parameters(
        &context.spec.parameters,
        Box::new([parameter(CHANGE_TEXT), Parameter::Bytes { name: 11, value: b"1;0;2".as_slice().into() }]),
    );
    assert!(!start_change(&mut domain, &env, &context), "21 alone names the producer");
    assert!(domain.forge.change(context.task).is_none());
}

#[test]
fn a_way_change_refuses_a_questions_route_in_parameter_14() {
    let (mut domain, env, mut context) = change_start_fixture();
    context.spec.parameters = parameters(
        &context.spec.parameters,
        Box::new([parameter(CHANGE_TEXT), Parameter::Number { name: 14, value: 2 }]),
    );
    assert!(!start_change(&mut domain, &env, &context), "21 alone names the questions route");
    assert!(domain.forge.change(context.task).is_none());
}
