use crate::{Segment, What, tests::fixtures};
use jig_domain_people::{Symbol, TemplateBudget, TemplateDeadline, TemplateExecutor};
use jig_domain_tasks::{Contract, Flags, LlmChoice, ModelEffort, Retention};
use skein_lib::Duration;
const CHAT: u32 = 1;
const GOAL: u32 = 2;

fn with_resources(resources: &[u8]) -> Box<[u8]> {
    let template = fixtures::with(br#""name": "goal", "resources": RESOURCES"#, b"RESOURCES", resources);
    let bytes =
        fixtures::with(fixtures::ENGINE_SMALL, br#""profile": "standard""#, br#""overrides":{"tasks.holdings":4}"#);
    fixtures::with(&bytes, br#""name": "goal""#, &template)
}

fn resource_path() -> crate::Path {
    fixtures::path(&[b"templates"]).child(Segment::Index(1)).member(b"resources")
}

#[test]
fn a_template_naming_resources_parses_them_in_order() {
    let bytes = with_resources(
        br#"[{"connector": 65535, "symbol": 65535}, {"connector": 0, "symbol": 0},
            {"connector": 0, "symbol": 65535}, {"connector": 65535, "symbol": 0}]"#,
    );
    let engine = fixtures::engine(&bytes).expect("four resources fit the fixture's four holdings");
    assert_eq!(engine.limits.core.tasks.holdings, 4);
    assert_eq!(
        engine.templates[1].resources.as_ref(),
        &[
            Symbol { connector: u16::MAX, symbol: u16::MAX },
            Symbol { connector: 0, symbol: 0 },
            Symbol { connector: 0, symbol: u16::MAX },
            Symbol { connector: u16::MAX, symbol: 0 },
        ],
    );
}

#[test]
fn a_template_resource_naming_an_unknown_member_is_refused() {
    let bytes = with_resources(br#"[{"connector": 1, "symbol": 1, "unknown": 0}]"#);
    let problems = fixtures::engine(&bytes).expect_err("unknown resource member");
    assert_eq!(problems.problems.len(), 1);
    assert_eq!(
        problems.problems.get(0),
        Some(&crate::Problem { path: resource_path().child(Segment::Index(0)), what: What::Form }),
    );
}

#[test]
fn a_template_resource_named_twice_is_refused() {
    let bytes = with_resources(br#"[{"connector": 1, "symbol": 1}, {"connector": 1, "symbol": 1}]"#);
    let problems = fixtures::engine(&bytes).expect_err("duplicate resource pair");
    assert_eq!(problems.problems.len(), 1);
    assert_eq!(
        problems.problems.get(0),
        Some(&crate::Problem { path: resource_path().child(Segment::Index(1)), what: What::Unique }),
    );
}

#[test]
fn a_template_with_more_resources_than_holdings_is_refused() {
    let bytes = with_resources(
        br#"[{"connector": 1, "symbol": 1}, {"connector": 1, "symbol": 2},
            {"connector": 1, "symbol": 3}, {"connector": 1, "symbol": 4}, {"connector": 1, "symbol": 5}]"#,
    );
    let problems = fixtures::engine(&bytes).expect_err("five resources exceed the fixture's four holdings");
    assert_eq!(problems.problems.len(), 1);
    assert_eq!(problems.problems.get(0), Some(&crate::Problem { path: resource_path(), what: What::Bound }),);
}

#[test]
fn empty_template_resources_name_no_symbols() {
    let engine = fixtures::engine(&with_resources(b"[]")).expect("empty resources");
    assert!(engine.templates[1].resources.is_empty());
}

#[test]
fn malformed_template_resources_are_refused_at_the_item() {
    for resource in [
        b"[{}]".as_slice(),
        br#"[{"connector": 1}]"#,
        br#"[{"symbol": 1}]"#,
        br#"[{"connector": 65536, "symbol": 1}]"#,
        br#"[{"connector": 1, "symbol": 65536}]"#,
        br#"[{"connector": -1, "symbol": 1}]"#,
        br#"[{"connector": 1, "symbol": 1.5}]"#,
        br#"[{"connector": "1", "symbol": 1}]"#,
        br#"[{"connector": 1, "symbol": null}]"#,
        b"[null]",
        b"[1]",
        b"[[]]",
    ] {
        let problems = fixtures::engine(&with_resources(resource)).expect_err("invalid resource form");
        assert_eq!(problems.problems.len(), 1, "{resource:?}");
        assert_eq!(
            problems.problems.get(0),
            Some(&crate::Problem { path: resource_path().child(Segment::Index(0)), what: What::Form }),
            "{resource:?}",
        );
    }
}

#[test]
fn a_template_reads_shown_or_the_earlier_name() {
    let modern =
        fixtures::with(fixtures::ENGINE_SMALL, br#""name": "goal""#, br#""shown": "goal", "name": "lean-goal""#);
    let named = fixtures::engine(&modern).expect("named template");
    assert_eq!(named.templates[1].shown.as_ref(), b"goal");
    assert_eq!(named.templates[1].name.as_deref(), Some(b"lean-goal".as_slice()));
    let earlier = fixtures::engine(fixtures::ENGINE_SMALL).expect("earlier template");
    assert_eq!(earlier.templates[1].shown.as_ref(), b"goal");
    assert_eq!(earlier.templates[1].name, None);
    let malformed = fixtures::with(&modern, b"lean-goal", b"Lean-goal");
    let problems = fixtures::engine(&malformed).expect_err("malformed template name");
    assert_eq!(
        problems.problems.as_slice(),
        &[crate::Problem {
            path: fixtures::path(&[b"templates"]).child(Segment::Index(1)).member(b"name"),
            what: What::Form,
        }]
    );
}

#[test]
fn the_chat_and_goal_templates_parse_with_their_defaults() {
    let engine = fixtures::engine(fixtures::ENGINE_SMALL).expect("templates");
    assert_eq!(
        engine.templates.as_ref(),
        &[
            jig_domain_core_vocabulary::Template {
                cadence: None,
                name: None,
                resources: Box::new([]),
                number: CHAT,
                shown: Box::from(b"chat".as_slice()),
                executor: TemplateExecutor::Charter(CHAT),
                contract: Contract::Report { words: 512 },
                shallower: 1,
                budget: TemplateBudget::AsAllowed { cap: None },
                deadline: TemplateDeadline::None,
                tracked: None,
                flags: Flags {
                    ended_by: jig_domain_tasks::EndedBy::Result,
                    conversation: true,
                    listed: false,
                    retention: Retention::Kept
                },
                label: 1,
                grace: Some(Duration::from_secs(5)),
                llm: None,
            },
            jig_domain_core_vocabulary::Template {
                cadence: None,
                name: None,
                resources: Box::new([]),
                number: GOAL,
                shown: Box::from(b"goal".as_slice()),
                executor: TemplateExecutor::Chosen,
                contract: Contract::Report { words: 512 },
                shallower: 1,
                budget: TemplateBudget::Given,
                deadline: TemplateDeadline::Given,
                tracked: Some(1),
                flags: Flags {
                    ended_by: jig_domain_tasks::EndedBy::Result,
                    conversation: false,
                    listed: true,
                    retention: Retention::Kept
                },
                label: 2,
                grace: None,
                llm: None,
            },
        ]
    );
}
#[test]
fn chosen_requester_templates_parse_as_gatherings_or_conversations_and_accept_policy_overrides() {
    for conversation in [false, true] {
        let document = fixtures::with(
            fixtures::ENGINE_SMALL,
            br#""executor": "chosen""#,
            br#""executor": "chosen", "ended_by": "requester""#,
        );
        let document = fixtures::with(
            &document,
            br#""conversation": false"#,
            if conversation { br#""conversation": true"# } else { br#""conversation": false"# },
        );
        let document = fixtures::with(
            &document,
            br#""templates": []"#,
            br#""templates": [{"template": 2, "executor": "chosen", "budget": null, "deadline": null, "priority": null}]"#,
        );
        let engine = fixtures::engine(&document).expect("chosen requester shape and effective override");
        assert_eq!(engine.templates[1].executor, TemplateExecutor::Chosen);
        assert_eq!(engine.templates[1].flags.ended_by, jig_domain_tasks::EndedBy::Requester);
        assert_eq!(engine.templates[1].flags.conversation, conversation);
    }
}

#[test]
fn a_nonconversation_charter_template_cannot_end_by_requester() {
    fixtures::refuses(
        br#""executor": "chosen""#,
        br#""executor": {"charter": 1}, "ended_by": "requester""#,
        fixtures::path(&[b"templates"]).child(Segment::Index(1)).member(b"ended_by"),
        What::Form,
    );
}

#[test]
fn a_template_grace_past_the_tasks_limit_refuses_the_start() {
    fixtures::refuses(
        br#""grace_ms": 5000"#,
        br#""grace_ms": 600001"#,
        fixtures::path(&[b"templates"]).child(Segment::Index(0)).member(b"grace_ms"),
        What::Grace { template: CHAT },
    );
}
#[test]
fn a_template_numbered_twice_is_refused() {
    fixtures::refuses(
        br#""number": 2, "name": "goal""#,
        br#""number": 1, "name": "goal""#,
        fixtures::path(&[b"templates"]).child(Segment::Index(1)).member(b"number"),
        What::Unique,
    );
}
#[test]
fn a_template_naming_an_unknown_charter_is_refused() {
    fixtures::refuses(
        br#""executor": {"charter": 1}"#,
        br#""executor": {"charter": 9}"#,
        fixtures::path(&[b"templates"]).child(Segment::Index(0)).member(b"executor"),
        What::Refers,
    );
}
#[test]
fn an_approval_contract_in_a_template_is_refused() {
    fixtures::refuses(
        br#""contract": {"report": {"words": 512}}"#,
        br#""contract": {"approval": {}}"#,
        fixtures::path(&[b"templates"]).child(Segment::Index(0)).member(b"contract"),
        What::Form,
    );
}
#[test]
fn a_seeded_override_naming_no_template_refuses_the_start() {
    let document = fixtures::with(
        fixtures::ENGINE_SMALL,
        br#""templates": []"#,
        br#""templates": [{"template": 99, "executor": null, "budget": null, "deadline": null, "priority": 5}]"#,
    );
    let problems = fixtures::engine(&document).expect_err("unknown template");
    assert_eq!(problems.problems.get(0).expect("one refusal").what, What::Refers);
    assert_eq!(
        problems.problems.get(0).expect("one refusal").path,
        fixtures::path(&[b"projects"])
            .child(Segment::Index(0))
            .member(b"policy")
            .member(b"templates")
            .child(Segment::Index(0))
            .member(b"template")
    );
}
#[test]
fn a_seeded_policy_overriding_a_template_twice_refuses_the_start() {
    fixtures::refuses(
        br#""templates": []"#,
        br#""templates": [{"template": 2, "executor": null, "budget": null, "deadline": null, "priority": 5},
            {"template": 2, "executor": null, "budget": null, "deadline": null, "priority": 7}]"#,
        fixtures::path(&[b"projects"])
            .child(Segment::Index(0))
            .member(b"policy")
            .member(b"templates")
            .child(Segment::Index(1))
            .member(b"template"),
        What::Unique,
    );
}

#[test]
fn a_seeded_override_reaches_the_cores_config() {
    const GOAL: u32 = 2;
    let document = fixtures::with(
        fixtures::ENGINE_SMALL,
        br#""templates": []"#,
        br#""templates": [{"template": 2, "executor": null, "budget": null, "deadline": null, "priority": 5}]"#,
    );
    let engine = fixtures::engine(&document).expect("seeded override");
    let config = crate::core(&engine, [0; 16], 7);
    assert_eq!(
        Some(&config.seed_projects[0].policy.templates),
        Some(&Box::from([jig_domain_people::TemplateOverride {
            template: GOAL,
            executor: None,
            budget: None,
            deadline: None,
            priority: Some(5),
        }]))
    );
}

/// The small engine whose model "small" takes two efforts, beside a model "large" that takes
/// none; charter 1 allows "large" too when `alternatives` names it.
fn with_models(alternatives: &[u8], llm: &[u8]) -> Box<[u8]> {
    let efforts = fixtures::with(
        fixtures::ENGINE_SMALL,
        br#""output": 1024,"#,
        br#""output": 1024, "efforts": ["low", "high"],"#,
    );
    let large = fixtures::with(
        &efforts,
        b"\"unit\": 1000}\n}]",
        br#""unit": 1000}
}, {"name": "large", "endpoint": "fake", "window": 8192, "output": 1024,
"prices": {"input": 1, "cached": 1, "output": 1, "unit": 1000}}]"#,
    );
    let large = fixtures::with(&large, br#""models":["small"]"#, br#""models":["small","large"]"#);
    let charter = fixtures::with(&large, br#""alternatives": []"#, alternatives);
    fixtures::with(&charter, br#""grace_ms": 5000, "llm": null"#, llm)
}
fn chat_llm() -> crate::Path {
    fixtures::path(&[b"templates"]).child(Segment::Index(0)).member(b"llm")
}
fn refuses_choice(alternatives: &[u8], llm: &[u8], path: crate::Path, what: What) {
    let problems = fixtures::engine(&with_models(alternatives, llm)).expect_err("refused choice");
    assert_eq!(problems.problems.get(0), Some(&crate::Problem { path, what }));
}
fn with_template_speed(llm: &[u8]) -> Box<[u8]> {
    let document = with_models(br#""alternatives": ["large"]"#, llm);
    fixtures::with(
        &document,
        br#""efforts": ["low", "high"],"#,
        br#""efforts": ["low", "high"],
           "speeds": [{"name":"fast","also":["priority"],"prices":{"input":2,"cached":2,"output":2}}],"#,
    )
}

#[test]
fn a_templates_llm_choice_reads_declared_standard_and_omitted_speeds() {
    let document = with_template_speed(
        br#""grace_ms": 5000, "llm": {"main": {"model": "small", "effort": "high", "speed": "fast"},
            "sub_agents": [{"model": "large", "effort": null, "speed": "standard"}],
            "later":{"main":{"model":"large","effort":null},"sub_agents":[{"model":"small","effort":"low","speed":"fast"}]}}"#,
    );
    let engine = fixtures::engine(&document).expect("template speeds");
    let choice = engine.templates[0].llm.as_ref().expect("template choice");
    let later = choice.later.as_ref().expect("later choice");
    assert_eq!(choice.main.unwrap().speed.unwrap().as_bytes(), b"fast");
    assert_eq!(choice.subagents.as_deref().unwrap()[0].speed.unwrap().as_bytes(), jig_domain_tasks::STANDARD_SPEED);
    assert_eq!(later.main.unwrap().speed, None);
    assert_eq!(later.subagents.as_deref().unwrap()[0].speed.unwrap().as_bytes(), b"fast");
}

#[test]
fn undeclared_template_speeds_are_refused_at_their_member_paths() {
    let llm = chat_llm();
    for (choice, member) in [
        (
            br#""grace_ms":5000,"llm":{"main":{"model":"small","effort":"low","speed":"priority"},"sub_agents":[]}"#.as_slice(),
            llm.member(b"main"),
        ),
        (
            br#""grace_ms":5000,"llm":{"main":{"model":"small","effort":"low"},"sub_agents":[{"model":"large","effort":null,"speed":"fast"}]}"#,
            llm.member(b"sub_agents").child(Segment::Index(0)),
        ),
        (
            br#""grace_ms":5000,"llm":{"main":{"model":"small","effort":"low"},"sub_agents":[],
               "later":{"main":{"model":"small","effort":"low","speed":"ultrafast"},"sub_agents":[]}}"#,
            llm.member(b"later").member(b"main"),
        ),
        (
            br#""grace_ms":5000,"llm":{"main":{"model":"small","effort":"low"},"sub_agents":[],
               "later":{"main":{"model":"small","effort":"low"},"sub_agents":[{"model":"small","effort":"low","speed":"default"}]}}"#,
            llm.member(b"later").member(b"sub_agents").child(Segment::Index(0)),
        ),
    ] {
        let problems = fixtures::engine(&with_template_speed(choice)).expect_err("undeclared speed");
        assert_eq!(problems.problems.get(0), Some(&crate::Problem { path: member.member(b"speed"), what: What::Refers }));
    }
}

#[test]
fn a_templates_llm_choice_names_configured_models_and_their_efforts() {
    let document = with_models(
        br#""alternatives": ["large"]"#,
        br#""grace_ms": 5000, "llm": {"main": {"model": "small", "effort": "high"},
            "sub_agents": [{"model": "large", "effort": null}],
            "later":{"main":{"model":"large","effort":null},"sub_agents":[{"model":"small","effort":"low"}]}}"#,
    );
    let engine = fixtures::engine(&document).expect("template choice");
    let chat = engine.templates.first().expect("chat");
    assert_eq!(
        chat.llm,
        Some(LlmChoice {
            later: Some(jig_domain_tasks::LlmLater {
                main: Some(ModelEffort { model: 1, effort: None, speed: None }),
                subagents: Some(Box::new([ModelEffort { model: 0, effort: Some(0), speed: None }]))
            }),
            account: None,
            main: Some(ModelEffort { model: 0, effort: Some(1), speed: None }),
            subagents: Some(Box::from([ModelEffort { model: 1, effort: None, speed: None }])),
        })
    );
}
fn a_template_without_an_llm_member_is_refused() {
    refuses_choice(br#""alternatives": []"#, br#""grace_ms": 5000"#, chat_llm(), What::Missing);
}
fn a_choice_that_is_not_an_object_is_refused() {
    refuses_choice(br#""alternatives": []"#, br#""grace_ms": 5000, "llm": "default""#, chat_llm(), What::Kind);
}
fn a_choice_naming_an_unconfigured_model_is_refused() {
    refuses_choice(
        br#""alternatives": []"#,
        br#""grace_ms": 5000, "llm": {"main": {"model": "huge", "effort": null}, "sub_agents": []}"#,
        chat_llm().member(b"main").member(b"model"),
        What::Refers,
    );
}
fn an_effort_its_model_does_not_take_is_refused() {
    refuses_choice(
        br#""alternatives": []"#,
        br#""grace_ms": 5000, "llm": {"main": {"model": "small", "effort": "medium"}, "sub_agents": []}"#,
        chat_llm().member(b"main").member(b"effort"),
        What::Refers,
    );
}
fn no_effort_for_a_model_that_declares_some_is_refused() {
    refuses_choice(
        br#""alternatives": []"#,
        br#""grace_ms": 5000, "llm": {"main": {"model": "small", "effort": null}, "sub_agents": []}"#,
        chat_llm().member(b"main").member(b"effort"),
        What::Refers,
    );
}
fn an_effort_for_a_model_that_declares_none_is_refused() {
    refuses_choice(
        br#""alternatives": ["large"]"#,
        br#""grace_ms": 5000, "llm": {"main": {"model": "small", "effort": "low"},
            "sub_agents": [{"model": "large", "effort": "low"}]}"#,
        chat_llm().member(b"sub_agents").child(Segment::Index(0)).member(b"effort"),
        What::Refers,
    );
}
fn an_effort_longer_than_smiths_bound_is_refused() {
    refuses_choice(
        br#""alternatives": []"#,
        br#""grace_ms": 5000, "llm": {"main": {"model": "small",
            "effort": "an-effort-named-past-thirty-two-bytes"}, "sub_agents": []}"#,
        chat_llm().member(b"main").member(b"effort"),
        What::Bound,
    );
}
fn a_model_outside_the_templates_charter_is_refused() {
    refuses_choice(
        br#""alternatives": []"#,
        br#""grace_ms": 5000, "llm": {"main": {"model": "small", "effort": "low"},
            "sub_agents": [{"model": "large", "effort": null}]}"#,
        chat_llm().member(b"sub_agents").child(Segment::Index(0)).member(b"model"),
        What::Refers,
    );
}
fn a_sub_agent_model_named_twice_is_refused() {
    refuses_choice(
        br#""alternatives": ["large"]"#,
        br#""grace_ms": 5000, "llm": {"main": {"model": "small", "effort": "low"},
            "sub_agents": [{"model": "large", "effort": null}, {"model": "large", "effort": null}]}"#,
        chat_llm().member(b"sub_agents").child(Segment::Index(1)).member(b"model"),
        What::Unique,
    );
}
fn sub_agents_that_are_not_a_list_are_refused() {
    refuses_choice(
        br#""alternatives": []"#,
        br#""grace_ms": 5000, "llm": {"main": {"model": "small", "effort": "low"}, "sub_agents": {}}"#,
        chat_llm().member(b"sub_agents"),
        What::Kind,
    );
}
#[test]
fn a_templates_llm_choice_problems_name_the_invalid_fields() {
    table([
        (
            "a_later_choice_naming_an_unconfigured_model_is_refused",
            a_later_choice_naming_an_unconfigured_model_is_refused,
        ),
        ("a_template_without_an_llm_member_is_refused", a_template_without_an_llm_member_is_refused),
        ("a_choice_that_is_not_an_object_is_refused", a_choice_that_is_not_an_object_is_refused),
        ("a_choice_naming_an_unconfigured_model_is_refused", a_choice_naming_an_unconfigured_model_is_refused),
        ("an_effort_its_model_does_not_take_is_refused", an_effort_its_model_does_not_take_is_refused),
        ("no_effort_for_a_model_that_declares_some_is_refused", no_effort_for_a_model_that_declares_some_is_refused),
        ("an_effort_for_a_model_that_declares_none_is_refused", an_effort_for_a_model_that_declares_none_is_refused),
        ("an_effort_longer_than_smiths_bound_is_refused", an_effort_longer_than_smiths_bound_is_refused),
        ("a_model_outside_the_templates_charter_is_refused", a_model_outside_the_templates_charter_is_refused),
        ("a_sub_agent_model_named_twice_is_refused", a_sub_agent_model_named_twice_is_refused),
        ("sub_agents_that_are_not_a_list_are_refused", sub_agents_that_are_not_a_list_are_refused),
    ]);
}

type Case = (&'static str, fn());

fn with_executor_override(llm: &[u8], executor: &[u8]) -> Box<[u8]> {
    let document = with_models(br#""alternatives": []"#, llm);
    let document = fixtures::with(&document, br#""executor": {"charter": 1}"#, br#""executor": "chosen""#);
    let overrides = fixtures::with(
        br#""templates": [{"template": 1, "executor": EXECUTOR, "budget": null, "deadline": null, "priority": null}]"#,
        b"EXECUTOR",
        executor,
    );
    fixtures::with(&document, br#""templates": []"#, &overrides)
}

#[test]
fn a_seeded_executor_override_cannot_invalidate_the_retained_llm_choice() {
    for (name, llm, executor) in [
        (
            "main outside charter",
            br#""grace_ms": 5000, "llm": {"main": {"model": "large", "effort": null}, "sub_agents": []}"#.as_slice(),
            br#"{"charter": 1}"#.as_slice(),
        ),
        (
            "sub-agent outside charter",
            br#""grace_ms": 5000, "llm": {"main": {"model": "small", "effort": "high"}, "sub_agents": [{"model": "large", "effort": null}]}"#,
            br#"{"charter": 1}"#,
        ),
        ("unknown charter without choice", br#""grace_ms": 5000, "llm": null"#, br#"{"charter": 99}"#),
    ] {
        let problems = fixtures::engine(&with_executor_override(llm, executor)).expect_err(name);
        assert_eq!(
            problems.problems.get(0),
            Some(&crate::Problem {
                path: fixtures::path(&[b"projects"]).child(Segment::Index(0)).member(b"policy")
                    .member(b"templates").child(Segment::Index(0)).member(b"executor"),
                what: What::Refers,
            }),
            "{name}",
        );
    }
}

#[test]
fn a_seeded_executor_override_keeps_a_compatible_choice() {
    let document = with_executor_override(
        br#""grace_ms": 5000, "llm": {"main": {"model": "small", "effort": "high"}, "sub_agents": []}"#,
        br#"{"charter": 1}"#,
    );
    let engine = fixtures::engine(&document).expect("compatible override");
    let config = crate::core(&engine, [0; 16], 7);
    let merged = jig_domain_core_vocabulary::settings::templates::merged(
        &config.defaults.templates,
        &config.seed_projects[0].policy.templates,
    );
    assert_eq!(merged.first().expect("chat").executor, TemplateExecutor::Charter(CHAT));
    assert_eq!(
        merged.first().expect("chat").llm,
        Some(LlmChoice {
            later: None,
            account: None,
            main: Some(ModelEffort { model: 0, effort: Some(1), speed: None }),
            subagents: Some(Box::new([]))
        })
    );
}

fn table<const N: usize>(cases: [Case; N]) {
    skein_rows::check(cases, |case| case());
}

#[test]
fn configuration_templates_refuse_an_account_at_its_exact_path() {
    refuses_choice(
        br#""alternatives": []"#,
        br#""grace_ms":5000,"llm":{"main":{"model":"small","effort":"low"},"sub_agents":[],"account":1}"#,
        chat_llm().member(b"account"),
        What::Unknown,
    );
}

#[test]
fn requester_ending_is_explicit_and_requires_an_agent_conversation() {
    let bytes = fixtures::with(
        fixtures::ENGINE_SMALL,
        br#""conversation": true"#,
        br#""conversation": true, "ended_by": "requester""#,
    );
    let engine = fixtures::engine(&bytes).unwrap();
    assert_eq!(engine.templates[0].flags.ended_by, jig_domain_tasks::EndedBy::Requester);
    let bad = fixtures::with(&bytes, br#""conversation": true"#, br#""conversation": false"#);
    fixtures::engine(&bad).expect_err("a named charter needs a conversation for requester ending");
}

#[test]
fn a_misspelled_requester_ending_refuses_the_template_at_ended_by() {
    let bytes = fixtures::with(
        fixtures::ENGINE_SMALL,
        br#""conversation": true"#,
        br#""conversation": true, "ended_by": "requestor""#,
    );
    let problems = fixtures::engine(&bytes).expect_err("no engine or template is produced");
    assert_eq!(problems.problems.len(), 1);
    assert_eq!(problems.past, 0);
    assert_eq!(
        problems.problems.get(0),
        Some(&crate::Problem {
            path: fixtures::path(&[b"templates"]).child(Segment::Index(0)).member(b"ended_by"),
            what: What::Form,
        }),
    );
}

fn a_later_choice_naming_an_unconfigured_model_is_refused() {
    refuses_choice(
        br#""alternatives": []"#,
        br#""grace_ms":5000,"llm":{"main":{"model":"small","effort":"low"},"sub_agents":[],
        "later":{"main":{"model":"absent","effort":null},"sub_agents":[]}}"#,
        chat_llm().member(b"later").member(b"main").member(b"model"),
        What::Refers,
    );
}

fn closer_template(ended_by: &[u8], conversation: bool) -> Box<[u8]> {
    let bytes = fixtures::with(
        fixtures::ENGINE_SMALL,
        br#""conversation": true"#,
        if conversation {
            br#""conversation": true, "ended_by": CLOSER"#
        } else {
            br#""conversation": false, "ended_by": CLOSER"#
        },
    );
    fixtures::with(&bytes, b"CLOSER", ended_by)
}
#[test]
fn a_template_names_its_closer() {
    let bytes = closer_template(br#"{"closer":{"connector":1,"code":6}}"#, false);
    let engine = fixtures::engine(&bytes).expect("agent closer admitted");
    assert_eq!(
        engine.templates[0].flags.ended_by,
        jig_domain_tasks::EndedBy::Closer(jig_domain_tasks::Closer { connector: 1, code: 6 })
    );
}
#[test]
fn a_closer_on_a_conversation_template_is_refused() {
    let bytes = closer_template(br#"{"closer":{"connector":1,"code":6}}"#, true);
    assert_closer_form(&bytes);
}
fn assert_closer_form(bytes: &[u8]) {
    let problems = fixtures::engine(bytes).expect_err("invalid closer");
    assert_eq!(
        problems.problems.as_slice(),
        &[crate::Problem {
            path: fixtures::path(&[b"templates"]).child(Segment::Index(0)).member(b"ended_by"),
            what: What::Form,
        }]
    );
}
#[test]
fn a_malformed_closer_is_refused() {
    for ended_by in [
        br#"{"closer":{"connector":1}}"#.as_slice(),
        br#"{"closer":{"code":6}}"#,
        br#"{"closer":{"connector":1,"code":6,"extra":0}}"#,
        br#"{"closer":{"connector":1,"code":4294967296}}"#,
        br#"{"closer":{"connector":65536,"code":6}}"#,
    ] {
        assert_closer_form(&closer_template(ended_by, false));
    }
}

#[test]
fn standing_templates_require_untracked_agents_without_conversations() {
    let bytes = closer_template(br#""standing""#, false);
    let engine = fixtures::engine(&bytes).expect("untracked standing agent template");
    assert_eq!(engine.templates[0].flags.ended_by, jig_domain_tasks::EndedBy::Standing);
    assert_eq!(engine.templates[0].tracked, None);
    let chosen = fixtures::with(&bytes, br#""executor": {"charter": 1}"#, br#""executor": "chosen""#);
    let engine = fixtures::engine(&chosen).expect("chosen standing agent template");
    assert_eq!(engine.templates[0].executor, TemplateExecutor::Chosen);
    for (from, to) in [
        (br#""conversation": false"#.as_slice(), br#""conversation": true"#.as_slice()),
        (br#""tracked": null"#, br#""tracked": {"priority": 1}"#),
    ] {
        assert_closer_form(&fixtures::with(&bytes, from, to));
    }
}

const CADENCE_JSON: &[u8] = br#"{"anchor_ms":1796623200000,"period_ms":604800000}"#;
const CADENCE: jig_domain_tasks::Cadence = jig_domain_tasks::Cadence {
    anchor: skein_lib::Wall::from_nanos(1_796_623_200_000_000_000),
    period: Duration::from_secs(604_800),
};

fn with_cadence(ending: &[u8], cadence: &[u8]) -> Box<[u8]> {
    let bytes = closer_template(ending, false);
    let bytes = fixtures::with(&bytes, br#""name": "chat""#, br#""name": "chat", "cadence": CADENCE"#);
    fixtures::with(&bytes, b"CADENCE", cadence)
}

fn render_cadence(value: Option<jig_domain_tasks::Cadence>) -> Box<[u8]> {
    use skein_json::writer::{Encoder, Limits};
    // Two members, even when both hold the longest u64 spelling.
    let limits = Limits { depth: 2, length: 68 };
    let mut measured = Encoder::measure(&limits);
    crate::forms::write_cadence(value, &mut measured);
    let mut writer = Encoder::write(measured.measured().unwrap(), &limits);
    crate::forms::write_cadence(value, &mut writer);
    writer.finish()
}

#[test]
fn a_standing_template_cadence_reads_and_writes_in_milliseconds() {
    let bytes = with_cadence(br#""standing""#, CADENCE_JSON);
    let engine = fixtures::engine(&bytes).expect("standing template cadence");
    let cadence = engine.templates[0].cadence;
    assert_eq!(cadence, Some(CADENCE));
    assert_eq!(render_cadence(cadence).as_ref(), CADENCE_JSON);
}

#[test]
fn a_null_or_omitted_template_cadence_reads_none() {
    let standing = br#""standing""#;
    for bytes in [closer_template(standing, false), with_cadence(standing, b"null")] {
        let engine = fixtures::engine(&bytes).expect("optional cadence");
        assert_eq!(engine.templates[0].cadence, None);
    }
}

#[test]
fn a_malformed_template_cadence_names_its_member_and_template() {
    for (ending, cadence) in [
        (br#""result""#.as_slice(), CADENCE_JSON),
        (br#""standing""#, br#"{"anchor_ms":0,"period_ms":3599999}"#),
        (br#""standing""#, br#"{"anchor_ms":0,"period_ms":31622400001}"#),
    ] {
        let Err(problems) = fixtures::engine(&with_cadence(ending, cadence)) else {
            panic!("expected malformed cadence");
        };
        assert_eq!(
            problems.problems.as_slice(),
            &[crate::Problem {
                path: fixtures::path(&[b"templates"]).child(Segment::Index(0)).member(b"cadence"),
                what: What::Cadence { template: CHAT },
            }],
        );
    }
}

#[test]
fn template_choices_preserve_left_members_and_explicit_empty_lists() {
    use jig_domain_tasks::{LlmChoice, LlmLater, ModelEffort};
    let config = with_models(
        br#""alternatives": ["large"]"#,
        br#""grace_ms":5000,"llm":{"sub_agents":[],"later":{"main":{"model":"large","effort":null}}}"#,
    );
    assert_eq!(
        fixtures::engine(&config).unwrap().templates[0].llm,
        Some(LlmChoice {
            account: None,
            main: None,
            subagents: Some(Box::default()),
            later: Some(LlmLater { main: Some(ModelEffort { model: 1, effort: None, speed: None }), subagents: None }),
        })
    );
    let config = with_models(
        br#""alternatives": []"#,
        br#""grace_ms":5000,"llm":{"main":{"model":"small","effort":"low"},"later":{"sub_agents":[]}}"#,
    );
    assert_eq!(
        fixtures::engine(&config).unwrap().templates[0].llm,
        Some(LlmChoice {
            account: None,
            main: Some(ModelEffort { model: 0, effort: Some(0), speed: None }),
            subagents: None,
            later: Some(LlmLater { main: None, subagents: Some(Box::default()) }),
        })
    );
}

#[test]
fn template_choices_drop_groups_leaving_every_member() {
    for json in [br#""grace_ms":5000,"llm":{}"#.as_slice(), br#""grace_ms":5000,"llm":{"later":{}}"#] {
        assert_eq!(fixtures::engine(&with_models(br#""alternatives": []"#, json)).unwrap().templates[0].llm, None);
    }
    let config = with_models(br#""alternatives": []"#, br#""grace_ms":5000,"llm":{"sub_agents":[],"later":{}}"#);
    let engine = fixtures::engine(&config).unwrap();
    let choice = engine.templates[0].llm.as_ref().unwrap();
    assert_eq!(choice.subagents.as_deref(), Some([].as_slice()));
    assert_eq!(choice.later, None);
}
