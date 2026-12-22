//! The domain's table and smith's independent run measure.

use super::{assignment, copy_assignment, engine, fixture_charter, run, tasks};
use crate::room::host_part as measure_host_part;
use temper_engine_domain::room::{WAKES, Wake};

const DELEGATE: u64 = jig_domain_core::ToolFamilies::JIG.delegate.0;

fn endpoints() -> smith_protocol_translate::Endpoints {
    let mut entries = skein_lib::List::with_capacity(2);
    entries
        .push(smith_protocol_translate::Endpoint { name: b"short".as_slice().into(), number: 1, dialect: 1 })
        .unwrap();
    entries
        .push(smith_protocol_translate::Endpoint { name: b"longest-endpoint".as_slice().into(), number: 2, dialect: 3 })
        .unwrap();
    smith_protocol_translate::Endpoints::new(entries)
}
fn budgets() -> jig_domain_core::CoreBriefBudgets {
    jig_protocol_config_fixtures::small().core.brief_core_budgets
}

fn host_part(limits: &run::Limits) -> temper_engine_domain::room::HostPart {
    measure_host_part(Some(limits), 65_536, &endpoints(), &budgets())
}

fn non_brief(charter: &run::Charter, limits: &run::Limits) -> u64 {
    limits.host_part.checked_sub(u64::from(run::brief_room(charter, None, limits).unwrap())).unwrap()
}

fn measured_limits() -> run::Limits {
    // Nonzero element costs exercise the receiving profile without a protocol dependency.
    run::Limits {
        schema_costs: run::SchemaCosts {
            finish: 101,
            deliver: 103,
            finish_text: 107,
            deliver_text: 109,
            change: 113,
            report: 127,
            failure: 131,
            form_join: 1,
            verdict_first: 137,
            verdict_next: 139,
            kind_first: 149,
            kind_next: 151,
            field_first: 157,
            text_field_first: 163,
            field_next: 167,
            optional_description: 0,
            required_description: 0,
            required_name: 0,
            required_join: 0,
            escaped: [1; 256],
        },
        ..smith_agent_world::LIMITS.run
    }
}

fn configured(policy: &engine::RunPolicy) -> engine::Charter {
    engine::Charter {
        name: None,
        number: 1,
        rest: false,
        policy: policy.clone(),
        hosts: jig_domain_fleet::Kinds::Workers,
        spend: 1,
        wake: tasks::WakePolicy::DEFAULT,
        documents: Box::new([]),
        parts: Box::new([]),
    }
}

fn largest() -> engine::Assignment {
    let mut assignment = copy_assignment();
    assignment.run.conversation = false;
    assignment.run.authority.tools = engine::RunPolicy::EVERY_FAMILY;
    assignment.run.policy.tools.0 &= !DELEGATE;
    assignment.run.contract = tasks::Contract::Change { connector: 1, kind: 1, words: u32::MAX, choices: Box::new([]) };
    assignment
}

#[test]
fn the_table_is_smiths_measure() {
    for limits in [smith_agent_world::LIMITS.run, measured_limits()] {
        let table = host_part(&limits);
        for families in 0_u8..16 {
            for (tools, exact) in [
                (engine::RunPolicy::EVERY_FAMILY, false),
                (tasks::Tools(512), true),
                (tasks::Tools(3_072), true),
                (tasks::Tools(2_048), true),
            ] {
                let texts: [Box<[u8]>; 2] = [Box::new([]), Box::new([b'x'; 3_000])];
                for instructions in texts {
                    let mut assignment = largest();
                    let policy = &mut assignment.run.policy;
                    policy.inspect = families & 1 != 0;
                    policy.modify = families & 2 != 0;
                    policy.shell = families & 4 != 0;
                    policy.agents = families & 8 != 0;
                    policy.tools = tools;
                    policy.instructions = instructions;
                    let expected = table.non_brief(&configured(policy), Wake::First.reasons());
                    let change = fixture_charter(&assignment);
                    assert!(change.grants.deliver.is_some());
                    let measured = non_brief(&change, &limits);
                    assert!(expected >= measured, "families {families}, tools {tools:?}");
                    if exact {
                        assert_eq!(expected, measured, "families {families}, tools {tools:?}");
                    }
                    assignment.run.contract =
                        tasks::Contract::Report { words: jig_protocol_charter::CONTRACT_TEXT_MAX };
                    assert!(expected >= non_brief(&fixture_charter(&assignment), &limits));
                    assignment.run.ended_by = tasks::EndedBy::Requester;
                    assert!(expected >= non_brief(&fixture_charter(&assignment), &limits));
                    assignment.in_work = true;
                    assert!(expected >= non_brief(&fixture_charter(&assignment), &limits));
                    assignment.in_work = false;
                    assignment.run.ended_by = tasks::EndedBy::Standing;
                    let standing = non_brief(&fixture_charter(&assignment), &limits);
                    assert!(
                        expected >= standing,
                        "standing with families {families}, tools {tools:?}: measured {standing}, table {expected}"
                    );
                }
            }
        }
    }
}

#[test]
fn more_charges_smiths_line_and_declaration_once() {
    let limits = measured_limits();
    let table = host_part(&limits);
    let remote = measure_host_part(None, table.allowance, &endpoints(), &budgets());
    assert_eq!(remote.more, temper_engine_domain::room::Cost { rendered: 0, ..table.more });
    for (rest, agents) in [(false, true), (true, false), (true, true)] {
        let mut assignment = largest();
        assignment.run.policy.agents = agents;
        let source = engine::Charter { rest, ..configured(&assignment.run.policy) };
        let mut plain = source.clone();
        plain.rest = false;
        let wake = Wake::First.reasons();
        let before = fixture_charter(&assignment);
        assignment.run.carried_models = engine::CarriedModels::Named { omitted: 0, more: rest && agents };
        let after = fixture_charter(&assignment);
        assert_eq!(table.non_brief(&source, wake), non_brief(&after, &limits));
        let delta = if rest && agents { table.more } else { temper_engine_domain::room::Cost::ZERO };
        let cost = table.on_wake(&source, wake);
        assert_eq!(cost, table.on_wake(&plain, wake).plus(delta));
        assert_eq!(delta.rendered, non_brief(&after, &limits) - non_brief(&before, &limits));
        assert_eq!(delta.owned, after.owned_bytes().unwrap() - before.owned_bytes().unwrap());
        assert_eq!(delta.encoded, encoded(&after, &endpoints()) - encoded(&before, &endpoints()));
    }
}

#[test]
fn a_charter_naming_settings_pays_for_its_tools() {
    let limits = measured_limits();
    let table = host_part(&limits);
    let mut assignment = largest();
    assignment.run.policy.tools = tasks::Tools(512);
    let without = table.non_brief(&configured(&assignment.run.policy), Wake::First.reasons());
    let without_smith = non_brief(&fixture_charter(&assignment), &limits);
    assignment.run.policy.tools = tasks::Tools(1_536);
    let with = table.non_brief(&configured(&assignment.run.policy), Wake::First.reasons());
    let with_smith = non_brief(&fixture_charter(&assignment), &limits);
    assert!(table.families[10].rendered > 0);
    assert_eq!(with - without, table.families[10].rendered);
    assert_eq!(with_smith - without_smith, table.families[10].rendered);
    assert_eq!(with, with_smith);
    assignment.run.authority.tools = tasks::Tools(512);
    assert!(with >= non_brief(&fixture_charter(&assignment), &limits));
}

#[test]
fn policy_text_is_counted_as_smith_renders_it() {
    let limits = measured_limits();
    let table = host_part(&limits);
    for instructions in [b"".as_slice(), b"x", b"x\n", b"x\n\n", "λ\n".as_bytes()] {
        for agents in [false, true] {
            for alternatives in 0..=3 {
                let mut assignment = largest();
                assignment.run.policy.instructions = instructions.into();
                assignment.run.policy.agents = agents;
                let model = assignment.run.policy.model.clone();
                let mut models = skein_lib::List::with_capacity(alternatives);
                let mut sources = skein_lib::List::with_capacity(alternatives + 1);
                sources.push(Some(1)).unwrap();
                for name in [b"one".as_slice(), "λ-model".as_bytes(), b"third model"]
                    .into_iter()
                    .take(usize::try_from(alternatives).unwrap())
                {
                    let mut alternative = model.clone();
                    alternative.name = name.into();
                    models.push(alternative).unwrap();
                    sources.push(Some(1)).unwrap();
                }
                assignment.run.policy.alternatives = models.into_boxed();
                assignment.run.sources = sources.into_boxed();
                assert_eq!(
                    table.non_brief(&configured(&assignment.run.policy), Wake::First.reasons()),
                    non_brief(&fixture_charter(&assignment), &limits)
                );
            }
        }
    }
}

#[test]
fn all_parts_are_counted_as_smith_renders_them() {
    let limits = measured_limits();
    let table = host_part(&limits);
    for (instructions, first, last) in [
        (b"".as_slice(), b"".as_slice(), b"".as_slice()),
        (b"base", b"one", b"two"),
        (b"base\n", b"one\n", b"two\n"),
        (b"base", "λ".as_bytes(), b""),
    ] {
        let mut assignment = largest();
        assignment.run.policy.instructions = instructions.into();
        let mut source = configured(&assignment.run.policy);
        // Distinct reasons still count together: admission covers the maximal selection.
        source.parts = Box::new([
            jig_domain_core::CharterPart { on: tasks::Reasons::FIRST, instructions: first.into() },
            jig_domain_core::CharterPart { on: tasks::Reasons::WORDS, instructions: last.into() },
        ]);
        let mut joined = skein_lib::Writer::new(instructions.len() + first.len() + last.len() + 4);
        for text in [instructions, b"\n\n", first, b"\n\n", last] {
            joined.put(text).unwrap();
        }
        assignment.run.policy.instructions = joined.finish();
        assert_eq!(table.non_brief(&source, Wake::First.reasons()), non_brief(&fixture_charter(&assignment), &limits));
    }
}

#[test]
fn a_small_receiving_bound_does_not_change_the_measured_costs() {
    let limits = measured_limits();
    let table = host_part(&limits);
    let small = host_part(&run::Limits { host_part: 1, ..limits });
    assert_eq!(small, temper_engine_domain::room::HostPart { bound: Some(1), ..table });
    assert_eq!(small.room(&configured(&assignment().run.policy)), 0);
}

fn stock_charters() -> Box<[engine::Charter]> {
    stock_defaults().charters
}

pub(crate) fn stock_defaults() -> jig_domain_core::settings::Defaults {
    use jig_protocol_config as config;
    let mut document: serde_json::Value = serde_json::from_slice(&temper_config_shell::init_document(false)).unwrap();
    // jig's unfixed parser takes the members that temper fixes outside its documents.
    let fixed: serde_json::Value = serde_json::from_str(
        r#"{
        "clients":{"heartbeat_ms":10000,"link":true},
        "deployment":{"directory":"state","seed":7},
        "providers":[{"number":1,"kind":"link"},{"number":2,"kind":"deployment"}],
        "connectors":[1],"projects":[]
    }"#,
    )
    .unwrap();
    for (name, value) in fixed.as_object().unwrap() {
        document["engine"][name] = value.clone();
    }
    let engine_bytes = serde_json::to_vec(&document["engine"]).unwrap();
    let document =
        config::document(&engine_bytes, &config::DocumentLimits { bytes: 1_048_576, tokens: 16_384, depth: 32 })
            .unwrap();
    let engine = config::engine(
        &document,
        0,
        &config::Directories::working(),
        config::Defaults::PassedProviders,
        &config::Fixed::NONE,
    )
    .unwrap();
    temper_engine_service_stock::stock::defaults(&engine.llm, engine.limits.core.tasks.result_bytes)
}

fn encoded(charter: &run::Charter, endpoints: &smith_protocol_translate::Endpoints) -> u64 {
    u64::try_from(smith_protocol_translate::encode_charter(charter, &smith_charter::CEILINGS, endpoints).unwrap().len())
        .unwrap()
}

fn judged_policy(stock: &engine::RunPolicy, wake: Wake) -> engine::RunPolicy {
    // The host receives one main and one list of alternatives, with the phase already selected.
    let mut policy = stock.clone();
    if wake == Wake::Later
        && !policy.resume
        && let Some(later) = policy.later.take()
    {
        policy.model = later.model;
        policy.alternatives = later.alternatives;
        if later.subagents.is_some() {
            policy.subagents = later.subagents;
        }
    }
    if let Some(subagents) = policy.subagents.take() {
        let len = policy.alternatives.len().checked_add(subagents.len()).unwrap();
        let mut alternatives = skein_lib::List::with_capacity(u32::try_from(len).unwrap());
        for model in core::mem::replace(&mut policy.alternatives, Box::new([])).into_iter().chain(subagents) {
            alternatives.push(model).unwrap();
        }
        policy.alternatives = alternatives.into_boxed();
    }
    policy.later = None;
    for model in core::iter::once(&mut policy.model).chain(&mut policy.alternatives) {
        model.endpoint = 2;
        model.dialect = 3;
    }
    policy
}

#[test]
fn fixed_costs_are_smiths_owned_and_encoded_measure_on_every_stock_wake() {
    let endpoints = endpoints();
    let limits = measured_limits();
    let table = measure_host_part(Some(&limits), 65_536, &endpoints, &budgets());
    for stock in stock_charters() {
        assert_eq!(table.check(&stock), Ok(()), "charter {}", stock.number);
        for wake in WAKES {
            let reasons = wake.reasons();
            let mut assignment = largest();
            assignment.charter = stock.number;
            assignment.run.policy = judged_policy(&stock.policy, wake);
            let mut length = stock.policy.instructions.len();
            for part in &stock.parts {
                if part.on.meets(reasons) {
                    length = length.checked_add(2).unwrap().checked_add(part.instructions.len()).unwrap();
                }
            }
            let mut instructions = skein_lib::Writer::new(length);
            instructions.put(&stock.policy.instructions).unwrap();
            for part in &stock.parts {
                if part.on.meets(reasons) {
                    instructions.put(b"\n\n").unwrap();
                    instructions.put(&part.instructions).unwrap();
                }
            }
            assignment.run.policy.instructions = instructions.finish();
            assignment.run.sources = vec![Some(1); 1 + assignment.run.policy.alternatives.len()].into_boxed_slice();
            assignment.run.carried_models =
                engine::CarriedModels::Named { omitted: 0, more: stock.rest && stock.policy.agents };
            let mut measured = fixture_charter(&assignment);
            measured.brief.sections = Box::new([]);
            // Measure the frame with its optional check bound present.
            measured.check_timeout = Some(skein_lib::Duration::from_secs(86_400));
            let cost = table.on_wake(&stock, reasons);
            assert!(cost.rendered >= non_brief(&measured, &limits), "charter {} {wake:?}", stock.number);
            if stock.number == engine::room::COPY_CHAT_CHARTER {
                // The table bounds both forms of `decided`, so the copy must fit with at least this much room.
                assert!(u64::from(run::brief_room(&measured, None, &limits).unwrap()) >= engine::room::BRIEF_ROOM);
            }
            let owned = measured.owned_bytes().unwrap();
            assert!(cost.owned >= owned, "charter {} {wake:?}", stock.number);
            let exact = stock.policy.tools.0 & DELEGATE == 0
                && (stock.number != engine::room::COPY_CHAT_CHARTER
                    || stock.policy.tools.0 & jig_domain_core::ToolFamilies::JIG.control.0 == 0);
            if exact {
                assert_eq!(cost.owned, owned, "charter {} {wake:?}", stock.number);
            }
            assert!(cost.encoded >= encoded(&measured, &endpoints), "charter {} {wake:?}", stock.number);
            // Match the table's largest optional framing, retaining the stock's payload bytes.
            for model in core::iter::once(&mut measured.llm).chain(&mut measured.models) {
                model.account = Some(1);
                model.prices.cache_write = Some(1);
                if model.effort.is_none() {
                    model.effort = Some(Box::new([]));
                }
            }
            let encoded = encoded(&measured, &endpoints);
            assert!(cost.encoded >= encoded, "charter {} {wake:?}", stock.number);
            if exact {
                assert_eq!(cost.encoded, encoded, "charter {} {wake:?}", stock.number);
            }
        }
    }
}

#[test]
fn status_charter_room_admission_uses_the_measured_offer() {
    let mut table = measure_host_part(None, 65_536, &endpoints(), &budgets());
    for status in stock_charters() {
        if status.number != 9 {
            continue;
        }
        let cost = table.on_wake(&status, Wake::First.reasons()).plus(table.floor);
        table.allowance = cost.owned.max(cost.encoded);
        assert_eq!(engine::room::check_configured(&table, &status), Ok(()));
        table.allowance = table.allowance.checked_sub(1).unwrap();
        assert!(engine::room::check_configured(&table, &status).is_err());
        return;
    }
    panic!("missing stock status charter");
}

#[test]
fn no_local_agent_keeps_the_owned_and_encoded_costs_and_skips_rendering() {
    let with = measure_host_part(Some(&measured_limits()), 65_536, &endpoints(), &budgets());
    let without = measure_host_part(None, 65_536, &endpoints(), &budgets());
    assert_eq!(without.bound, None);
    for (with, without) in [
        (with.floor, without.floor),
        (with.fixed, without.fixed),
        (with.model, without.model),
        (with.always, without.always),
        (with.asking, without.asking),
        (with.asking_settings, without.asking_settings),
    ]
    .into_iter()
    .chain(with.families.into_iter().zip(without.families))
    {
        assert_eq!((with.owned, with.encoded), (without.owned, without.encoded));
        assert_eq!(without.rendered, 0);
    }
}

#[test]
fn the_floor_is_smiths_measure_of_the_six_profile_sections() {
    let shipped = budgets();
    let varied = jig_domain_core::CoreBriefBudgets {
        task: 7,
        tail: 11,
        dependencies: 13,
        attempts: 17,
        plan: 19,
        notes: 23,
        preferences: 10_000,
        now: 10_000,
        holdings: 10_000,
    };
    for budgets in [shipped, jig_protocol_config::stock().core.brief_core_budgets, varied] {
        for limits in [Some(measured_limits()), None] {
            let endpoints = endpoints();
            let table = measure_host_part(limits.as_ref(), 65_536, &endpoints, &budgets);
            let assignment = largest();
            let mut sections = skein_lib::List::with_capacity(6);
            for (kind, size) in [
                (jig_domain_brief::Core::Task, budgets.task),
                (jig_domain_brief::Core::TranscriptTail, budgets.tail),
                (jig_domain_brief::Core::Results, budgets.dependencies),
                (jig_domain_brief::Core::Attempts, budgets.attempts),
                (jig_domain_brief::Core::Plan, budgets.plan),
                (jig_domain_brief::Core::NotesIndex, budgets.notes),
            ] {
                let mut text = skein_lib::bytes::zeroed(usize::try_from(size).unwrap());
                text.fill(b'x');
                sections
                    .push(engine::BriefSection {
                        kind: engine::BriefKind::Core(kind),
                        body: engine::BriefBody::Text(text),
                    })
                    .unwrap();
            }
            let with = crate::charter(&assignment, sections.into_boxed());
            let without = crate::charter(&assignment, Box::new([]));
            assert_eq!(table.floor.rendered, 0);
            assert_eq!(table.floor.owned, with.owned_bytes().unwrap() - without.owned_bytes().unwrap());
            assert_eq!(table.floor.encoded, encoded(&with, &endpoints) - encoded(&without, &endpoints));
        }
    }
}
