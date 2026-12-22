//! Limit settings resolve within a stock store.
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "ordinary focused tests edit configuration JSON and inspect diagnostic strings"
)]
use crate::{settings, startup};
use jig_domain_core::settings::Override;
use jig_protocol_config as config;
use skein_lib::{List, Secret};

pub(super) fn inputs() -> startup::LimitInputs {
    inputs_for(false)
}
pub(super) fn inputs_for(is_box: bool) -> startup::LimitInputs {
    let mut document: serde_json::Value = serde_json::from_slice(&super::stock::generated()).unwrap();
    if !is_box {
        document["workers"] = serde_json::json!([]);
        document["engine"]["hosts"]["listener"] = serde_json::json!([{"socket":"127.0.0.1:0"}]);
    }
    let bytes = serde_json::to_vec(&document).unwrap();
    let agent = is_box.then(|| {
        let mut declaration = super::fixtures::agent().declaration();
        declaration.programs = Box::new([b"claude_code".as_slice().into()]);
        let stock = temper_service_core::derived::STOCK;
        declaration.turn_body = stock.turn;
        declaration.tool_payload = stock.payload;
        declaration.bounds.message_bytes = temper_service_core::derived::message(stock.payload).unwrap();
        declaration.bounds.inbox = stock.inbox;
        declaration.bounds.unacknowledged = stock.unacknowledged;
        declaration
    });
    let seeds = settings::Seeds {
        deployment: [1; 16],
        installation: [2; 16],
        seed: 3,
        crypto: Secret::new(Box::new([4; 32])),
        first_link: settings::FirstLink::Drawn,
        link_secret: None,
        local_secret: None,
    };
    startup::LimitInputs::new(
        &bytes,
        &config::Directories::working(),
        &super::stock::files(),
        agent.as_ref(),
        &seeds,
        &crate::stock::Given::Stock,
        is_box,
        None,
    )
}
fn item(name: &[u8], value: u64) -> Override {
    Override { name: name.into(), value, reason: b"measured room".as_slice().into() }
}

#[test]
fn settings_follow_scaled_derivation_and_keep_the_stock_store() {
    let inputs = inputs();
    let stock = startup::resolve_limits(&inputs, &[], &[]).unwrap();
    let resolved = startup::resolve_limits(
        &inputs,
        &[item(b"tasks.tasks", 1024)],
        &[item(b"forge.client.entries", 16), item(b"forge.entries", 16), item(b"live_goals", 20)],
    )
    .unwrap();
    let reader = startup::store_limits(&inputs.document, &inputs.directories).unwrap();
    assert_eq!(reader.store.store, stock.store.store, "an offline reader opens the engine's envelope");
    assert_eq!(reader.store.secrets, stock.store.secrets);
    assert_eq!(reader.store.commits, stock.store.commits);
    assert_eq!(stock.temper.live_goals, 40);
    assert_eq!(stock.jig.core.tasks.tasks, 768);
    assert_eq!(resolved.temper.live_goals, 20);
    assert_eq!(resolved.jig.core.tasks.tasks, 1024);
    assert_eq!(resolved.jig.core.tasks.project_tasks, 384);
    assert_eq!(resolved.jig.core.people.inbox_tasks, 2048);
    assert_eq!(resolved.temper.forge.tasks, 128);
    assert_eq!(resolved.temper.forge.holds, 96);
    assert_eq!(resolved.temper.forge.entries, 16);
    assert_eq!(resolved.temper.forge.client.entries, 16);
    assert_eq!(resolved.store.store, stock.store.store);
    assert_eq!(resolved.store.secrets, stock.store.secrets);
    assert_eq!(resolved.store.commits, stock.store.commits);
    let hundred = startup::resolve_limits(&inputs, &[], &[item(b"live_goals", 100)]).unwrap();
    assert_eq!(hundred.store.store, stock.store.store);
    assert_eq!(hundred.store.secrets, stock.store.secrets);
    assert_eq!(hundred.store.commits, stock.store.commits);
    let root = &hundred.root;
    let sizes = jig_protocol_store::sizes::check_commits(
        &temper_engine_domain::core_limits(root),
        &temper_protocol_store::application(&root.forge, root.tasks.spec_bytes).unwrap(),
        &hundred.store.commits,
        &hundred.store.store,
        hundred.store.orphan_erases,
    )
    .unwrap();
    assert_eq!(stock.store.store.value, sizes.value, "the largest map value at 100 sizes the store");
}
#[test]
fn assignment_charter_room_uses_the_local_agent_or_the_worker_floor() {
    let remote = startup::resolve_limits(&inputs(), &[], &[]).unwrap();
    assert!(remote.jig.hub.charter_bytes > 65_536);
    assert_eq!(remote.root.assignment.charter_bytes, 65_536);
    assert_eq!(remote.root.host_reply_bytes, None);

    let mut inputs = inputs_for(true);
    let agent = inputs.agent.as_mut().unwrap();
    agent.charter_bytes = 98_304;
    agent.run_limits.run_bytes = agent.charter_bytes;
    let local_reply = agent.host_reply_text;
    let local = startup::resolve_limits(&inputs, &[], &[]).unwrap();
    assert!(local.jig.hub.charter_bytes > 98_304);
    assert_eq!(local.root.assignment.charter_bytes, 98_304);
    assert_eq!(local.root.host_reply_bytes, Some(local_reply));
    assert_eq!(local.root.assignment.reply_bytes, local.jig.core.call_answer_bytes);
    assert_ne!(local.root.assignment.reply_bytes, local_reply);
}

#[test]
fn eighty_goals_fit_the_fixed_store() {
    let resolved = startup::resolve_limits(
        &inputs(),
        &[item(b"tasks.tasks", 1024)],
        &[item(b"forge.entries", 16), item(b"live_goals", 80)],
    )
    .unwrap();
    assert_eq!(resolved.temper.live_goals, 80);
}
#[test]
fn goals_past_the_store_envelope_name_the_setting_and_bound() {
    let Err(found) = startup::resolve_limits(&inputs(), &[], &[item(b"live_goals", 101)]) else {
        panic!("101 live goals must be refused before store sizing");
    };
    assert_eq!(startup::lines(&found).as_ref(), b"live_goals (setting temper-limits): 101, past its bound of 100, the most live goals the store is sized for; put limits-held in the data directory to start at the stock\n");
}
#[test]
fn a_record_past_the_stock_store_names_its_setting_and_the_stock_figure() {
    let inputs = inputs();
    let stock = startup::resolve_limits(&inputs, &[], &[]).unwrap();
    for temper in [&[][..], &[item(b"live_goals", 100)]] {
        let found = startup::resolve_limits(&inputs, &[item(b"tasks.project_goals", 400)], temper).unwrap_err();
        let text = String::from_utf8(startup::lines(&found).into_vec()).unwrap();
        assert!(text.starts_with("tasks.project_goals (setting limits): the store's map value,"), "{text}");
        assert!(text.contains(&format!("past its bound of {} bytes", stock.store.store.value)), "{text}");
    }
}
#[test]
fn removed_names_are_left_out_and_box_worker_names_come_from_the_engine() {
    let inputs = inputs_for(true);
    let resolved = startup::resolve_limits(
        &inputs,
        &[],
        &[
            item(b"forge.gone", 16),
            item(b"checkout.repositories", 8),
            item(b"git_component.stderr_bytes", 1024),
            item(b"forge_component.token_bytes", 256),
        ],
    )
    .unwrap();
    assert_eq!(
        resolved.left_out,
        List::from_boxed(Box::new([startup::LeftOut {
            kind: startup::LimitKind::Temper,
            name: b"forge.gone".as_slice().into()
        }]))
    );
    assert_eq!(resolved.temper.checkout.repositories, 8);
    assert_eq!(resolved.temper.git_component.stderr_bytes, 1024);
    assert_eq!(resolved.temper.forge_component.token_bytes, 256);
}
#[test]
fn a_carrier_below_its_derivation_names_the_supplied_figure() {
    let Err(found) = startup::resolve_limits(
        &inputs(),
        &[item(b"people.words", 512), item(b"tasks.message_bytes", 1024), item(b"tasks.result_bytes", 1024)],
        &[],
    ) else {
        panic!("a carrier below its derivation started");
    };
    assert_eq!(startup::lines(&found).as_ref(), b"tasks.message_bytes (setting limits): 1024 bytes, short of the source's derivation, 106462 bytes; put limits-held in the data directory to start at the stock\ntasks.result_bytes (setting limits): 1024 bytes, short of the source's derivation, 106462 bytes; put limits-held in the data directory to start at the stock\n");
}
#[test]
fn carrier_floors_take_the_larger_agent_or_setting_payload() {
    const STOCK_PAYLOAD: u32 = 106_464;
    const LARGER_PAYLOAD: u32 = 64_000;
    const SMALL_PAYLOAD: u32 = 4_096;
    let mut agent = inputs_for(true).agent.expect("local agent declaration");
    let jig = [item(b"tasks.result_bytes", u64::from(SMALL_PAYLOAD - 2))];
    let temper = [item(b"tool_payload", u64::from(SMALL_PAYLOAD))];
    for (local_payload, expected) in [(None, STOCK_PAYLOAD - 2), (Some(LARGER_PAYLOAD), LARGER_PAYLOAD - 2)] {
        let agent = local_payload.map(|payload| {
            agent.tool_payload = payload;
            &agent
        });
        let floors = startup::carrier_floors(agent, &jig, &temper).expect("carrier floors");
        let (_, _, result) = floors.iter().find(|(_, name, _)| *name == b"tasks.result_bytes").expect("result floor");
        assert_eq!(*result, u64::from(expected));
    }
}
#[test]
fn short_figures_name_the_kind_that_supplied_them() {
    let found = startup::resolve_limits(&inputs(), &[item(b"tasks.tasks", 0)], &[]).unwrap_err();
    let text = String::from_utf8(startup::lines(&found).into_vec()).unwrap();
    assert!(text.starts_with("tasks.tasks (setting limits):"), "{text}");
    assert!(text.ends_with("put limits-held in the data directory to start at the stock\n"), "{text}");
    let found = startup::resolve_limits(&inputs(), &[], &[item(b"forge.entries", 0)]).unwrap_err();
    let text = String::from_utf8(startup::lines(&found).into_vec()).unwrap();
    assert!(text.contains("forge.entries (setting temper-limits):"), "{text}");
}
