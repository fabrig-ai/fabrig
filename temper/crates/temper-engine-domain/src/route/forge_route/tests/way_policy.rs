use super::{adopted, change_start_fixture, change_start_in, choice, restore_forge};
use crate::route::forge_route::{change_delegate, start_change};
use jig_domain_tasks::{CharterRef, CharterScope, Executor, Models, Parameter, Party};
use skein_lib::List;
use temper_engine_domain_forge::WAY_CHANGE;
use temper_engine_domain_forge::change_way::{WayCharter, way_gate_number};
use temper_engine_domain_forge_change::{Delegate, Repair, Route};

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
        let Some(child) = change_delegate(&domain, &env, context.task, kind.clone(), None) else {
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
    assert_eq!(row.producing_llm.as_ref().unwrap().main.unwrap().model, 0);
    assert_eq!(row.review_llm.as_ref().unwrap().main.unwrap().model, 2);
    assert_eq!(row.way_policy.as_ref().unwrap().producer, Some(WayCharter::Project(b"implementer".as_slice().into())));
    assert_eq!(row.questions.route, Route::Up);
}

const MODEL_TEXT: &str = r#"
into = "base"
questions = "none"
rules = []
[producer]
charter = "builder"
scope = "deployment"
model = "PRODUCER"
effort = "high"
[landing]
ci = false
up_to_date = false
approvals = []
[[gates]]
from = "way"
name = "lens"
charter = "builder"
scope = "deployment"
model = "scripted"
effort = "low"
[[gates]]
from = "way"
name = "shared-review"
charter = "reviewer"
scope = "deployment"
model = "scripted"
effort = "high"
"#;

const FLOOR: u32 = 1;
const CHECK: u32 = 2;

fn model_fixture() -> (super::super::Domain, skein_lib::Env<super::super::Limits>, Box<jig_domain_tasks::RunContext>) {
    let mut config = crate::tests::resume_fixture::config(7);
    let builder = &mut config.core.defaults.charters[0];
    builder.name = Some(b"builder".as_slice().into());
    builder.policy.model.efforts = Box::new([b"low".as_slice().into(), b"high".as_slice().into()]);
    config.core.settings.models = Box::new([builder.policy.model.clone()]);
    let mut reviewer = builder.clone();
    reviewer.name = Some(b"reviewer".as_slice().into());
    reviewer.number = 4;
    config.kinds_stock = crate::landing_stock(
        &[crate::LandingRule {
            connector: 0,
            kind: 4,
            pattern: jig_domain_authority::Pattern {
                segments: Box::new([b"branch".as_slice().into()]),
                last: jig_domain_authority::Last::Exact(b"main".as_slice().into()),
            },
            enforce: true,
            ci: false,
            up_to_date: false,
            pull_request: true,
            gates: Box::new([crate::Gate { number: FLOOR, blocking: true, freshness: crate::Freshness::Exact }]),
            approvals: Box::new([]),
            sets: Box::new([]),
        }],
        &skein_lib::Map::with_capacity(0),
        builder.number,
        reviewer.number,
    );
    config.core.defaults.charters = Box::new([builder.clone(), reviewer]);
    let mut limits = crate::tests::resume_fixture::limits();
    limits.tasks.charters = 4;
    limits.forge.change_policy.gates = 4;
    let (mut domain, mut env) = crate::tests::resume_fixture::root_with_config_and_limits(config, &limits);
    env.limits.tasks.parameters = 5;
    env.limits.tasks.spec_bytes = 4096;
    let task = crate::tests::make_task(
        &mut domain,
        &env,
        None,
        Executor::Procedure { connector: 0, code: super::super::CHANGE_CODE },
        Party::Deployment { project: 1 },
    );
    let (mut domain, env, context) = change_start_in(domain, env, task);
    // The fixture starts without a settings connector's revision notice.
    let facts = crate::tests::settings_facts(&domain);
    domain.work_settings.revision(&facts);
    domain.give_deployment_charters(&facts.current.charters, &facts.current.catalogue);
    let mut repository = adopted(1);
    repository.project = context.project;
    repository.ci = false;
    repository.checks = Box::new([CHECK]);
    restore_forge(&mut domain, &env, temper_engine_domain_forge::Stored::Repository(repository));
    (domain, env, context)
}

#[test]
#[expect(clippy::disallowed_methods, reason = "ordinary test maps expected effort indexes to choices")]
fn a_way_change_keeps_recipe_models_unless_the_role_is_named() {
    const HEAD: [u8; 32] = [1; 32];
    for (model, authority, roles, producer, gate, review) in [
        ("scripted", Models::ALL, b";;".as_slice(), Some(1), Some(0), None),
        ("scripted", Models::ALL, b";0.0;0.1".as_slice(), Some(0), Some(0), Some(1)),
        ("not-offered", Models::ALL, b";;".as_slice(), None, Some(0), None),
        ("scripted", Models::NONE, b";;".as_slice(), None, None, None),
    ] {
        let (mut domain, env, mut context) = model_fixture();
        context.authority.models = authority;
        let text = MODEL_TEXT.replace("PRODUCER", model);
        context.spec.parameters = parameters(
            &context.spec.parameters,
            Box::new([parameter(text.as_bytes()), Parameter::Bytes { name: 11, value: roles.into() }]),
        );
        assert!(start_change(&mut domain, &env, &context));
        let choice = |effort: u8| choice(0, Some(effort));
        let row = domain.forge.change(context.task).unwrap();
        let policy = row.way_policy.as_ref().unwrap();
        let producer = producer.map(choice);
        let review = review.map(choice);
        let gate = gate.map(choice);
        assert_eq!(row.producing_llm, producer);
        assert_eq!(row.review_llm, review);
        assert_eq!(policy.gates[0].llm, gate);
        let way_review = if gate.is_some() { Some(choice(1)) } else { None };
        assert_eq!(policy.gates[1].llm, way_review);
        assert_eq!(policy.gates[1].charter, WayCharter::Deployment(row.review_charter));
        assert_eq!(policy.shared_gate(row.review_charter), if way_review.is_none() { Some(1) } else { None });

        let mut opened = row.clone();
        opened.pull = Some(7);
        opened.change.last_head = Some(HEAD);
        // A shared review uses the floor's gate number, not the way's.
        let own_review = Delegate::Gate { number: way_gate_number(1), head: HEAD };
        restore_forge(&mut domain, &env, temper_engine_domain_forge::Stored::Change(Box::new(opened)));
        for (kind, expected) in [
            (Delegate::Produce, producer.clone()),
            (Delegate::Repair(Repair::Ci), producer.clone()),
            (Delegate::Resolve { base: HEAD }, producer.clone()),
            (Delegate::Gate { number: u64::from(CHECK), head: HEAD }, producer),
            (Delegate::Gate { number: u64::from(FLOOR), head: HEAD }, review.clone()),
            (Delegate::Gate { number: way_gate_number(0), head: HEAD }, review.clone().or(gate)),
        ] {
            let child = change_delegate(&domain, &env, context.task, kind.clone(), None).unwrap();
            assert_eq!(child.llm, expected, "{model} {kind:?}");
        }
        let child = change_delegate(&domain, &env, context.task, own_review, None);
        if let Some(way_review) = way_review {
            assert_eq!(child.unwrap().llm, review.or(Some(way_review)));
        } else {
            assert!(child.is_none(), "the floor review also counts for the way");
        }
    }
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
