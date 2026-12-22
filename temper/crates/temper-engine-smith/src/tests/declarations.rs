//! Declared forms and role shares.
#![expect(clippy::disallowed_macros, reason = "schema projection diagnostics carry the nested path")]
#![expect(clippy::disallowed_methods, reason = "step tests read schema names as UTF-8 diagnostics")]

use super::{ASK_PROPOSE_SETTINGS, PLAN_CHANGE, PLAN_CHANGE_WHOLE, SPECS, Spec};
use crate::json::{self, Value};
use skein_lib::{Duration, List};

const ROLE_START_MEMBERS: [&[u8]; 4] = [b"way", b"ci", b"up_to_date", b"approvals"];

fn declarations() -> Box<[Spec]> {
    let mut specs = List::uncapped();
    for spec in SPECS {
        specs.push(spec).expect("room for the tool declaration");
    }
    for spec in [PLAN_CHANGE, ASK_PROPOSE_SETTINGS] {
        specs.push(spec).expect("room for the tool declaration");
    }
    specs.into_boxed()
}

fn bytes(spec: &Spec) -> usize {
    let schema =
        if spec.name == b"goal" { spec.schema.len().max(super::GOAL_NON_STANDING.len()) } else { spec.schema.len() };
    spec.name.len().checked_add(spec.description.len()).unwrap().checked_add(schema).unwrap()
}

#[test]
fn every_declaration_is_within_its_bound() {
    for spec in declarations() {
        let name = core::str::from_utf8(spec.name).unwrap();
        assert!(bytes(&spec) <= 1024, "{name}: {} bytes, bound 1024", bytes(&spec));
    }
}

#[test]
fn model_read_offer_depends_on_more_and_excludes_asking() {
    use jig_domain_tasks::Tools;
    const DESCRIPTION: &[u8] = b"Models a sub-agent may run on beyond the offer's named ones; from=next.";
    // The UTF-8 bytes of the name, description and declared input form.
    const OFFER: Option<(usize, smith_domain_run::HostEffect, &[u8])> =
        Some((241, smith_domain_run::HostEffect::Read, DESCRIPTION));
    let families = jig_domain_core::ToolFamilies::JIG;
    for (charter, authority, more, expected) in [
        (Tools(0), Tools(0), true, OFFER),
        (Tools(families.read.0), Tools(0), true, OFFER),
        (Tools(families.read.0), Tools(families.read.0), false, None),
        (Tools(families.ask.0), Tools(families.ask.0), true, None),
    ] {
        let tools = super::tools_for(Duration::from_secs(1), charter, authority, crate::calls::WorkTools::None, more);
        let read = tools.iter().find(|tool| tool.name.as_ref() == b"read_models");
        assert_eq!(
            read.map(|tool| (
                tool.name.len() + tool.description.len() + tool.schema.len(),
                tool.effect,
                tool.description.as_ref()
            )),
            expected
        );
    }
}

#[test]
fn ways_read_requires_read_in_charter_and_authority_and_excludes_asking() {
    use jig_domain_tasks::Tools;
    const DESCRIPTION: &[u8] = b"How work runs: what=ways now, copy judges your copy's saved head, take gives a stock way's or charter's files it lacks; from=next.";
    const SCHEMA: &[u8] = br#"{"type":"object","properties":{"what":{"enum":["ways","copy","take"]},"name":{"type":"string"},"from":{"type":"integer"}},"required":["what"]}"#;
    let families = jig_domain_core::ToolFamilies::JIG;
    let read = families.read.0;
    for (charter, authority, expected) in [
        (read, read, Some((smith_domain_run::HostEffect::Read, DESCRIPTION, SCHEMA))),
        (read, 0, None),
        (0, read, None),
        (families.ask.0, families.ask.0 | read, None),
    ] {
        let tools = super::tools_for(
            Duration::from_secs(1),
            Tools(charter),
            Tools(authority),
            crate::calls::WorkTools::None,
            false,
        );
        let tool = tools.iter().find(|tool| tool.name.as_ref() == b"read_ways");
        assert_eq!(tool.map(|tool| (tool.effect, tool.description.as_ref(), tool.schema.as_ref())), expected);
    }
}

#[test]
fn only_standing_runs_are_offered_role_start_members() {
    for plan in [false, true] {
        for standing in [false, true] {
            for spec in SPECS {
                if spec.name != b"goal" && spec.name != b"change" {
                    continue;
                }
                let tool = crate::calls::declaration(spec, Duration::from_secs(1), plan, standing);
                let schema = json::parse(&tool.schema).unwrap();
                for member in ROLE_START_MEMBERS {
                    if plan && tool.name.as_ref() == b"change" {
                        let more = schema.required(b"description").unwrap().text(b"description").unwrap();
                        assert_eq!(skein_lib::bytes::find(&more, member).is_some(), standing);
                    } else {
                        assert_eq!(has_member(&schema, &[member]), standing);
                    }
                }
            }
        }
    }
}

#[test]
fn kept_subscriptions_are_never_offered_to_runs() {
    use jig_domain_tasks::Tools;
    let subscribe = Tools(jig_domain_core::ToolFamilies::JIG.subscribe.0);
    for charter in [Tools(0), subscribe, temper_engine_domain::RunPolicy::EVERY_FAMILY] {
        for authority in [Tools(0), subscribe, temper_engine_domain::RunPolicy::EVERY_FAMILY] {
            for work in [super::WorkTools::None, super::WorkTools::Standing, super::WorkTools::Recipe] {
                let tools = super::tools_for(Duration::from_secs(1), charter, authority, work, true);
                for tool in &tools {
                    assert!(
                        ![b"subscribe".as_slice(), b"unsubscribe", b"subscribe_forge"].contains(&tool.name.as_ref())
                    );
                }
            }
        }
    }
}

#[test]
#[expect(clippy::print_stderr, reason = "report the stock roles' declared UTF-8 byte totals")]
fn stock_roles_offers_are_exact_and_within_their_bounds() {
    use jig_domain_tasks::Tools;
    const RECIPE_GOAL_TOOLS: u32 = 21; // The goal's tools plus start.
    let stock = crate::tests::room::stock_defaults();
    let authority = Tools(stock.policies.get(&1).unwrap().policy.ceiling.tools.0);
    assert_eq!(authority, Tools(3_975));
    // Change producers retain their holder's families except settings; questions up keeps message
    // (temper-engine-domain's route/forge_route.rs, change_delegate).
    let producer = Tools(authority.0 & !jig_domain_core::ToolFamilies::JIG.settings);
    let goal = [
        "delegate",
        "finding",
        "red",
        "follow",
        "mark_read",
        "message",
        "introduce",
        "decided",
        "amend",
        "cancel",
        "release",
        "measure",
        "note",
        "recall",
        "read_task",
        "read_docs",
        "read_forge",
        "read_issues",
        "read_ci",
        "read_ways",
    ];
    let mut recipe_goal = List::with_capacity(RECIPE_GOAL_TOOLS);
    recipe_goal.push("start").unwrap();
    for name in goal {
        recipe_goal.push(name).unwrap();
    }
    assert_eq!(recipe_goal.len(), RECIPE_GOAL_TOOLS);
    let coder = [
        "mark_read",
        "message",
        "introduce",
        "read_task",
        "read_docs",
        "read_forge",
        "read_issues",
        "read_ci",
        "read_ways",
    ];
    let reviewer = ["read_task", "read_docs", "read_forge", "read_issues", "read_ci", "read_ways"];
    for (number, families, authority, names, bound, work) in [
        (5, Tools(991), authority, goal.as_slice(), 14_336, crate::calls::WorkTools::None),
        (5, Tools(991), authority, recipe_goal.as_slice(), 14_336, crate::calls::WorkTools::Recipe),
        (2, Tools(514), producer, coder.as_slice(), 4_096, crate::calls::WorkTools::None),
        (4, Tools(512), authority, reviewer.as_slice(), usize::MAX, crate::calls::WorkTools::None),
    ] {
        let charter = stock.charters.iter().find(|charter| charter.number == number).unwrap();
        assert_eq!(charter.policy.tools, families);
        let tools = super::tools_for(Duration::from_secs(1), charter.policy.tools, authority, work, false);
        assert_eq!(tools.len(), names.len(), "charter {number}: tool count");
        for name in names {
            let mut present = false;
            for tool in &tools {
                present |= tool.name.as_ref() == name.as_bytes();
            }
            assert!(present, "charter {number}: missing {name}");
        }
        let mut sum = 0;
        for tool in &tools {
            let name = core::str::from_utf8(&tool.name).unwrap();
            assert!(names.contains(&name), "charter {number}: unexpected {name}");
            sum += tool.name.len() + tool.description.len() + tool.schema.len();
        }
        std::eprintln!("stock role {number}: {} tools, {sum} bytes", tools.len());
        assert!(sum <= bound, "charter {number}: {sum} bytes, bound {bound}");
    }
}

fn has(offered: &[smith_domain_run::HostTool], name: &[u8]) -> bool {
    let mut found = false;
    for tool in offered {
        found |= tool.name.as_ref() == name;
    }
    found
}

#[test]
fn a_charter_is_offered_the_settings_tools_only_when_it_holds_the_settings_family() {
    use jig_domain_core::ToolFamilies;
    use jig_domain_tasks::Tools;
    let families = ToolFamilies::JIG;
    let stock = crate::tests::room::stock_defaults();
    let authority = Tools(stock.policies.get(&1).unwrap().policy.ceiling.tools.0);
    assert_ne!(authority.0 & families.settings, 0, "the stock's owners may change the settings");
    let offered = |charter: Tools| {
        super::tools_for(Duration::from_secs(1), charter, authority, crate::calls::WorkTools::None, false)
    };
    let settings = [b"settings".as_slice(), b"propose_settings"];
    let asking = offered(Tools(families.ask.0 | families.settings));
    for name in [b"see".as_slice(), b"document", b"remember", b"propose_settings"] {
        assert!(has(&asking, name), "the asking charter is offered {name:?}");
    }
    for (name, charter) in [("chat", None), ("ask-temper", Some(Tools(families.ask.0)))] {
        let tools = match charter {
            Some(tools) => tools,
            None => {
                let chat = stock.charters.iter().find(|charter| charter.name.as_deref() == Some(name.as_bytes()));
                chat.expect("the stock chat charter").policy.tools
            }
        };
        let tools = offered(tools);
        assert!(!tools.is_empty(), "{name} is offered its other tools");
        for name in settings {
            assert!(!has(&tools, name), "no charter without the family: {name:?}");
        }
    }
}

#[test]
fn every_declared_form_projects_its_whole_form() {
    for spec in declarations() {
        let name = core::str::from_utf8(spec.name).unwrap();
        let whole = json::parse(spec.whole()).unwrap();
        root_projection(spec.schema, &whole, name, &[]);
        if spec.name == b"note" {
            let declared = json::parse(spec.schema).unwrap();
            for schema in [&declared, &whole] {
                let headline = schema.required(b"properties").unwrap().required(b"headline").unwrap();
                assert_eq!(headline.required(b"type").unwrap().text(b"type").unwrap().as_ref(), b"string");
                assert_eq!(headline.required(b"maxLength").unwrap().small(b"maxLength"), Ok(80));
                assert!(
                    schema.required(b"required").unwrap().array(b"required").unwrap().iter().all(|member| member
                        .text(b"required")
                        .unwrap()
                        .as_ref()
                        != b"headline")
                );
            }
        }
        if spec.name == b"goal" {
            let tool = super::declaration(spec, Duration::from_secs(1), false, false);
            root_projection(&tool.schema, &whole, "non-standing goal", &ROLE_START_MEMBERS);
        }
    }
}

fn root_projection(schema: &[u8], whole: &Value, name: &str, not_offered: &[&[u8]]) {
    let declared = json::parse(schema).unwrap();
    projection(&declared, whole, name, not_offered);
    if let Some(required) = whole.field(b"required").unwrap() {
        for member in required.array(b"required").unwrap() {
            let member = member.text(b"required").unwrap();
            assert!(
                field(declared.required(b"properties").unwrap(), &member).is_some(),
                "{name}: required root member {member:?}"
            );
        }
    }
}

fn projection(declared: &Value, whole: &Value, path: &str, not_offered: &[&[u8]]) {
    for facet in [b"type".as_slice(), b"enum"] {
        if let Some(value) = declared.field(facet).unwrap() {
            assert_eq!(Some(value), whole.field(facet).unwrap(), "{path}: {facet:?}");
        }
    }
    let properties = match declared.field(b"properties").unwrap() {
        Some(Value::Object(properties)) => properties.as_ref(),
        None => &[],
        _ => panic!("schema properties"),
    };
    if let Some(Value::Object(whole_properties)) = whole.field(b"properties").unwrap() {
        for (name, _) in whole_properties {
            // An unavailable member, unlike an omitted one, need not stay open.
            if !not_offered.contains(&name.as_ref()) && !properties.iter().any(|(key, _)| key == name) {
                assert_ne!(
                    declared.field(b"additionalProperties").unwrap(),
                    Some(&Value::Boolean(false)),
                    "{path}: omitted member must stay open"
                );
            }
        }
    }
    for (name, member) in properties {
        let whole_member = field(whole.required(b"properties").unwrap(), name).unwrap_or_else(|| {
            panic!("{path}: declared member {} absent from whole form", core::str::from_utf8(name).unwrap())
        });
        projection(member, whole_member, &format!("{path}.{}", core::str::from_utf8(name).unwrap()), &[]);
    }
    if let Some(items) = declared.field(b"items").unwrap() {
        projection(items, whole.required(b"items").unwrap(), &format!("{path}[]"), &[]);
    }
    for alternative in [b"oneOf".as_slice(), b"anyOf", b"allOf"] {
        if let Some(variants) = declared.field(alternative).unwrap() {
            let variants = variants.array(alternative).unwrap();
            let whole_variants = whole.required(alternative).unwrap().array(alternative).unwrap();
            assert_eq!(variants.len(), whole_variants.len(), "{path}: alternatives");
            for (variant, whole_variant) in variants.iter().zip(whole_variants) {
                projection(variant, whole_variant, path, &[]);
            }
        }
    }
}

#[test]
#[expect(clippy::type_complexity, reason = "each fixture pairs its declaration, omitted member path and whole call")]
fn shortened_forms_still_decode_omitted_members_under_every_contract() {
    let proposal = SPECS.iter().find(|spec| spec.name == b"propose_settings").unwrap();
    let delegate = SPECS.iter().find(|spec| spec.name == b"delegate").unwrap();
    let amend = SPECS.iter().find(|spec| spec.name == b"amend").unwrap();
    let settings = SPECS.iter().find(|spec| spec.name == b"settings").unwrap();
    let change = SPECS.iter().find(|spec| spec.name == b"change").unwrap();
    let cases: &[(&Spec, &[&[u8]], &[u8])] = &[
        (delegate, &[b"batch", b"[]", b"authority", b"budget", b"deadline"], br#"{"batch":[{"executor":{"kind":"agent","charter":1},"spec":{"words":"x"},"contract":{"kind":"report","words":128},"authority":{"tools":1,"grants":[],"delegation":{"kinds":[],"tasks":0,"depth":0},"budget":{"spend":40,"deadline":20000000000},"notes":0}}]}"#),
        (amend, &[b"amendment", b"authority", b"budget", b"deadline"], br#"{"target":3,"revision":1,"amendment":{"reason":"Friday","authority":{"tools":5,"grants":[],"delegation":{"kinds":[],"tasks":0,"depth":0},"budget":{"spend":1000,"deadline":1793404800000000000},"notes":0}}}"#),
        (change, &[b"name"], br#"{"words":"x","name":"fix"}"#),
        (&PLAN_CHANGE, &[b"changes", b"[]", b"branch"], br#"{"changes":[{"words":"x","branch":"mine","producer":2}]}"#),
        (settings, &[b"setting", b"kind"], br#"{"setting":{"kind":"charter","number":2}}"#),
        (proposal, &[b"note"], br#"{"against":2,"reason":"whole","note":{"name":8,"revision":3}}"#),
        (&ASK_PROPOSE_SETTINGS, &[b"items", b"[]", b"setting", b"kind"], br#"{"against":1,"reason":"restore","items":[{"setting":{"kind":"charter","number":1},"edit":"reset"}],"more":true}"#),
    ];
    for &(spec, path, input) in cases {
        assert!(!has_member(&json::parse(spec.schema).unwrap(), path));
        assert!(has_member(&json::parse(spec.whole()).unwrap(), path));
        let input = smith_domain_run::HostInput::attested(input.into()).unwrap();
        let name = smith_domain_run::CallName { activation: 7, completion: 2, position: 1 };
        let crate::Decoded::Call(current) = crate::call(name, spec.name, &input).unwrap() else {
            panic!("whole call decoded")
        };
        for version in 1..=crate::wire::VERSION {
            let crate::Decoded::Call(kept) =
                crate::call_for_contract(version, name, spec.name, &input, &[], &[], &[]).unwrap()
            else {
                panic!("kept call decoded")
            };
            assert_eq!(kept, current, "{:?}: version {version} preserves whole input", spec.name);
        }
    }
}

fn has_member(schema: &Value, path: &[&[u8]]) -> bool {
    let Some((first, rest)) = path.split_first() else { return true };
    let next = if *first == b"[]" {
        schema.field(b"items").unwrap()
    } else {
        schema.field(b"properties").unwrap().and_then(|properties| field(properties, first))
    };
    next.is_some_and(|next| has_member(next, rest))
}

fn field<'a>(value: &'a Value, key: &[u8]) -> Option<&'a Value> {
    let Value::Object(fields) = value else { panic!("schema object") };
    fields.iter().find(|(name, _)| name.as_ref() == key).map(|(_, value)| value)
}

#[test]
fn start_offers_the_callers_members_and_only_with_control_its_plan() {
    use crate::calls::WorkTools;
    use jig_domain_tasks::Tools;
    const ROLE: &[&[u8]] = &[b"way", b"into", b"ci", b"up_to_date", b"approvals", b"priority", b"deadline"];
    const RECIPE: &[&[u8]] = &[b"recipe", b"advisor", b"agree"];
    const PLAN: &[&[u8]] = &[b"name", b"after", b"merge", b"repairs", b"producer", b"llm"];
    let families = jig_domain_core::ToolFamilies::JIG;
    for work in [WorkTools::None, WorkTools::Standing, WorkTools::Recipe] {
        let unified = work != WorkTools::None;
        for (delegate, plan) in [(false, true), (true, false), (true, true)] {
            let bits = if delegate { families.delegate.0 } else { 0 } | if plan { families.control.0 } else { 0 };
            let mut assignment = crate::tests::assignment();
            assignment.run.policy.tools = Tools(1_023);
            assignment.run.authority.tools = Tools(bits);
            assignment.in_work = work == WorkTools::Recipe;
            if work == WorkTools::Standing {
                assignment.run.ended_by = jig_domain_tasks::EndedBy::Standing;
            }
            let tools = crate::tests::fixture_charter(&assignment).grants.host_tools;
            let tool = |name: &[u8]| tools.iter().find(|tool| tool.name.as_ref() == name);
            assert!(tool(b"goal").is_none());
            assert!(tool(b"change").is_none());
            assert_eq!(tool(b"start").is_some(), delegate && unified);
            let Some(start) = tool(b"start") else { continue };
            assert_eq!(
                start.description.as_ref(),
                b"Start a granted way or delegated recipe. Set wake to hear its result regardless of policy."
            );
            assert_eq!(tool(b"delegate").unwrap().description.as_ref(), crate::calls::START_DELEGATE);
            let schema = json::parse(&start.schema).unwrap();
            for (members, offered) in [
                ([b"words".as_slice(), b"repository", b"batch", b"wake"].as_slice(), true),
                (ROLE, work == WorkTools::Standing),
                (RECIPE, work == WorkTools::Recipe),
                (PLAN, plan),
                ([b"branch".as_slice(), b"landing", b"questions"].as_slice(), false),
            ] {
                for member in members {
                    assert_eq!(has_member(&schema, &[member]), offered, "{work:?} {plan}: {member:?}");
                }
            }
            for tool in [start, tools.iter().find(|tool| tool.name.as_ref() == b"delegate").unwrap()] {
                assert!(tool.name.len() + tool.description.len() + tool.schema.len() <= 1024);
                for forbidden in [b"goal".as_slice(), b"milestone", b"call change", b"`change`", b"change tool"] {
                    assert!(skein_lib::bytes::find(&tool.description, forbidden).is_none());
                    assert!(skein_lib::bytes::find(&tool.schema, forbidden).is_none());
                }
            }
        }
    }
}

#[test]
fn current_change_and_start_offers_do_not_name_a_route() {
    for schema in [
        PLAN_CHANGE.schema,
        PLAN_CHANGE_WHOLE,
        crate::start_schema::START.schema,
        crate::start_schema::START.whole.expect("the full start form"),
    ] {
        assert!(skein_lib::bytes::find(schema, br#""questions""#).is_none());
    }
}
