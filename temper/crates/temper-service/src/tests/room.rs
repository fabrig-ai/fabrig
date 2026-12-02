//! Defaults are checked before a service starts
//! (temper/docs/design/domain/agent/tools.md).
use super::fixtures;
use crate::{startup, stock};
use alloc::boxed::Box;
use jig_protocol_config as config;

const CHARTER: u32 = 11;
const SHORT: u64 = 2_047;
const ENOUGH: u64 = 2_048;
#[path = "fabrig_charters.rs"]
mod fabrig_charters;
#[path = "wake_pins.rs"]
mod wake_pins;

fn agent() -> crate::settings::Agent {
    let bytes = serde_json::to_string_pretty(&temper_agent_fixtures::stock(true))
        .expect("stock agent JSON")
        .replace("$llm", "127.0.0.1:8370")
        .replace("\"$programs\"", r#"{"claude_code":{"path":"/fixture/claude","directory":"/fixture/programs"}}"#)
        .replace("api.anthropic.com:443", "127.0.0.1:8373")
        .replace("\"server_name\": \"api.anthropic.com\",", "")
        .replace("api.openai.com:443", "127.0.0.1:8372")
        .replace("\"server_name\": \"api.openai.com\",", "")
        .replace("\"transport\": \"tls\"", "\"transport\": \"plaintext\"");
    let parsed = smith_agent_shell::config::parse(bytes.as_bytes()).unwrap();
    let mut agent = fixtures::startup_agent();
    agent.run_limits = parsed.service.limits.domain.run;
    agent
}

fn start(room: u64, part: Option<usize>) -> Result<crate::Service, startup::Problems> {
    let mut agent = agent();
    // This fixture host bound leaves the other stock charters at least 2,048 bytes.
    agent.run_limits.host_part = 64_000;
    // Rendered framing reaches its boundary while the fixed owned and encoded parts still leave the brief's floor.
    agent.run_limits.schema_costs.finish = agent.run_limits.schema_costs.finish.checked_add(13_560).unwrap();
    // The long instructions need the charter carriers, independently of the host-part bound.
    let mut document = super::stock::limited(&fixtures::document(), b"core.run_bytes", 65_536);
    document.own.root.journal.run_bytes = 65_536;
    let engine = fixtures::parse_engine_over(&fixtures::value(&document, b"engine"), &document.jig);
    let host = temper_engine_smith::room::host_part(
        Some(&agent.run_limits),
        65_536,
        &crate::settings::charter_endpoints(&engine),
        &engine.limits.core.brief_core_budgets,
    );
    let mut defaults = stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    defaults.providers = config::llm::provider_values(&engine.llm);
    let limits = jig_domain_core::Limits { run_bytes: document.own.root.journal.run_bytes, ..engine.limits.core };
    for charter in &mut defaults.charters {
        if charter.number == 5 {
            // Finish's object wrapper (smith/docs/design/protocol/llm.md, 3) costs 95 bytes; this fixture lowers the host bound, and charter 5 is not under test.
            let resolved = jig_domain_core::settings::charters::resolved(charter, &defaults.models, &limits).unwrap();
            let shortfall = ENOUGH.saturating_sub(host.room(&resolved));
            if shortfall > 0 {
                let keep = charter.policy.instructions.len().checked_sub(usize::try_from(shortfall).unwrap()).unwrap();
                charter.policy.instructions = charter.policy.instructions.get(..keep).unwrap().into();
            }
        }
        if charter.number == CHARTER {
            charter.policy.instructions = Box::new([]);
            // Smith adds two line-ending bytes after these non-newline instructions.
            let resolved = jig_domain_core::settings::charters::resolved(charter, &defaults.models, &limits).unwrap();
            let instructions = host.room(&resolved).checked_sub(room).unwrap().checked_sub(2).unwrap();
            let mut bytes = skein_lib::List::with_capacity(u32::try_from(instructions).unwrap());
            for _ in 0..instructions {
                bytes.push(b'x').unwrap();
            }
            charter.policy.instructions = bytes.into_boxed();
            if let Some(bytes) = part {
                let mut instructions = skein_lib::List::with_capacity(u32::try_from(bytes).unwrap());
                for _ in 0..bytes {
                    instructions.push(b'x').unwrap();
                }
                charter.parts = Box::new([jig_domain_core::CharterPart {
                    on: jig_domain_tasks::Reasons::FIRST,
                    instructions: instructions.into_boxed(),
                }]);
            }
        }
    }
    let files = fixtures::files();
    let seeds = fixtures::seeds();
    let checked = startup::checked_start_with_limits(
        &document,
        &config::Directories::working(),
        &files,
        Some(&agent),
        &seeds,
        fixtures::forge_runtime(),
        None,
        &stock::Given::Own { jig: defaults, forge: Box::default(), ways: stock::ways() },
        None,
        &document.jig,
        &document.own,
    )?;
    startup::from_checked(
        checked,
        &files,
        Some(&agent),
        &seeds,
        None,
        Some(fixtures::worker_runtime()),
        None,
        None,
        Box::new([]),
    )
}

#[test]
fn defaults_leaving_2047_bytes_refuse_the_start() {
    let Err(found) = start(SHORT, None) else { panic!("a short charter refuses the start") };
    assert_eq!(
        startup::lines(&found).as_ref(),
        b"charter 11: charter 11 on a first wake leaves its brief 2,047 bytes of its host part's 64,000; it needs at least 2,048\n",
    );
}

const FLOOR_WORDS: &[u8] = b"charter 4: charter 4 on a first wake is 51,977 bytes owned before its brief, leaving its brief 13,559 of the 13,560 its floor needs; trim its text, parts or tool families\n";

fn start_with_rest(rest: bool, extra_bytes: u64) -> Result<startup::CheckedStart, startup::Problems> {
    use temper_engine_domain::room::Wake;

    let mut document = super::stock::limited(&fixtures::engine_alone_document(), b"core.run_bytes", 65_536);
    document.own.root.journal.run_bytes = 65_536;
    let engine = fixtures::parse_engine_over(&fixtures::value(&document, b"engine"), &document.jig);
    let host = crate::settings::host_part(&engine, None);
    let main = engine.llm.models.first().unwrap().clone();
    let mut alternative = main.clone();
    alternative.number = 2;
    alternative.model.name = b"room-alternative".as_slice().into();
    let mut defaults = stock::with_models(Box::new([main.clone(), alternative]), engine.limits.core.tasks.result_bytes);
    defaults.providers = config::llm::provider_values(&engine.llm);
    for charter in &mut defaults.charters {
        if charter.number == 4 {
            charter.policy.instructions = Box::new([]);
            charter.policy.model = main.model.clone();
            charter.policy.alternatives = Box::new([]);
            charter.policy.agents = true;
            charter.rest = true;
            let named = host.on_wake(charter, Wake::First.reasons()).owned;
            // Price one named model and the fixed offer, not the catalogue-only alternative.
            let fixed = host.allowance.checked_sub(host.floor.owned).unwrap().checked_add(extra_bytes).unwrap();
            let text_bytes = fixed.checked_sub(named).unwrap();
            charter.rest = rest;
            charter.policy.instructions = skein_lib::bytes::zeroed(usize::try_from(text_bytes).unwrap());
            charter.policy.instructions.fill(b'x');
        }
    }
    alone_start(&document, defaults)
}

#[test]
fn a_default_with_rest_starts_at_its_named_part_and_offer_figure() {
    start_with_rest(true, 0).expect("the named part and offer leave room at the floor");
    let Err(problems) = start_with_rest(true, 1) else { panic!("one more byte leaves too little room") };
    assert_eq!(startup::lines(&problems).as_ref(), FLOOR_WORDS);
}

#[test]
fn the_same_default_without_rest_starts() {
    start_with_rest(false, 0).expect("the named model leaves room for the brief");
}

#[test]
fn defaults_leaving_2048_bytes_start() {
    start(ENOUGH, None).expect("the least brief room starts");
}

#[test]
fn default_parts_are_counted_before_start() {
    let Err(found) = start(4_000, Some(3_000)) else { panic!("the default's part takes its brief room") };
    assert_eq!(
        startup::lines(&found).as_ref(),
        b"charter 11: charter 11 on a first wake leaves its brief 998 bytes of its host part's 64,000; it needs at least 2,048\n"
    );
    start(4_000, None).expect("without the part the default fits");
}

#[test]
#[expect(
    clippy::print_stderr,
    clippy::disallowed_macros,
    reason = "the check reports each stock charter's room for the implementation report"
)]
fn stock_charters_leave_at_least_2048_bytes() {
    let generated = super::stock::generated();
    {
        let document = generated;
        let engine = super::stock::engine(&document);
        let host = temper_engine_smith::room::host_part(
            Some(&agent().run_limits),
            65_536,
            &crate::settings::charter_endpoints(&engine),
            &engine.limits.core.brief_core_budgets,
        );
        let mut problems = startup::Problems::empty();
        let limits = jig_domain_core::Limits { run_bytes: document.own.root.journal.run_bytes, ..engine.limits.core };
        startup::checks::room(&engine, limits.run_bytes, host, &mut problems);
        assert!(problems.is_empty(), "{:?}", startup::lines(&problems));
        for charter in &engine.charters {
            let resolved = jig_domain_core::settings::charters::for_room(charter, &engine.llm.models, &limits);
            let room = host.room(&resolved);
            std::eprintln!("stock charter {}: stock, room {room}, bound {}", charter.number, host.bound.unwrap());
            assert!(room >= ENOUGH);
            if charter.number == 5 {
                let mut without = resolved.clone();
                without.parts = Box::new([]);
                std::eprintln!("charter 5 before parts: {}, after: {room}", host.room(&without));
                assert!(room < host.room(&without));
            }
        }
    }
}

#[test]
#[expect(
    clippy::print_stderr,
    clippy::disallowed_macros,
    clippy::use_debug,
    reason = "report each resolved stock charter's figures for the implementation report"
)]
fn stock_charters_pass_the_fixed_check_on_every_wake() {
    use temper_engine_domain::room::WAKES;
    let document = super::stock::generated();
    let engine = super::stock::initial_engine();
    let agent = agent();
    let host = temper_engine_smith::room::host_part(
        Some(&agent.run_limits),
        65_536,
        &crate::settings::charter_endpoints(engine),
        &engine.limits.core.brief_core_budgets,
    );
    std::eprintln!(
        "allowance {}; floors owned {}, encoded {}; host bound {}",
        host.allowance,
        host.floor.owned,
        host.floor.encoded,
        host.bound.unwrap()
    );
    assert!(host.floor.owned > 13_312);
    assert!(host.floor.encoded > 13_312);
    let mut fits = true;
    let limits = jig_domain_core::Limits { run_bytes: document.own.root.journal.run_bytes, ..engine.limits.core };
    for charter in &engine.charters {
        let resolved = jig_domain_core::settings::charters::for_room(charter, &engine.llm.models, &limits);
        for wake in WAKES {
            let cost = host.on_wake(&resolved, wake.reasons());
            std::eprintln!(
                "charter {} {wake:?}: owned {}, encoded {}, rendered {}",
                charter.number,
                cost.owned,
                cost.encoded,
                cost.rendered
            );
            fits &= cost.owned <= host.allowance - host.floor.owned
                && cost.encoded <= host.allowance - host.floor.encoded
                && cost.rendered <= host.bound.unwrap() - ENOUGH;
        }
        let result = host.check(&resolved);
        std::eprintln!("charter {}: {result:?}", charter.number);
        fits &= result.is_ok();
    }
    assert!(fits, "every resolved stock charter must fit on both wakes");
}

fn alone_start(
    document: &fixtures::Start,
    defaults: jig_domain_core::settings::Defaults,
) -> Result<startup::CheckedStart, startup::Problems> {
    startup::checked_start_with_limits(
        document,
        &config::Directories::working(),
        &fixtures::files(),
        None,
        &fixtures::seeds(),
        fixtures::forge_runtime(),
        None,
        &stock::Given::Own { jig: defaults, forge: Box::new([]), ways: stock::ways() },
        Some(b"/usr/bin/git"),
        &document.jig,
        &document.own,
    )
}

#[test]
fn a_start_without_an_agent_measures_and_refuses_an_unfit_default() {
    let document = fixtures::engine_alone_document();
    let document = super::stock::limited(&document, b"core.run_bytes", 65_536);
    let document = fixtures::with(&document, b"application.limits.overrides", br#"{"root.journal.run_bytes":65536}"#);
    let engine = fixtures::parse_engine_over(&fixtures::value(&document, b"engine"), &document.jig);
    let defaults = stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let start =
        alone_start(&document, stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes))
            .expect("fitting defaults start without an agent");
    let measured = start.engine.host_part;
    assert_eq!(measured.bound, None);
    assert_eq!(measured.allowance, crate::assignment::charter_bound(engine.limits.hub.charter_bytes, None));
    assert!(measured.fixed.owned > 0);
    assert!(measured.always.encoded > 0);
    let mut defaults = defaults;
    let mut expected = None;
    for charter in &mut defaults.charters {
        if charter.number == 4 {
            let mut instructions = skein_lib::bytes::zeroed(usize::try_from(measured.allowance).unwrap());
            instructions.fill(b'x');
            charter.policy.instructions = instructions;
            let limits =
                jig_domain_core::Limits { run_bytes: document.own.root.journal.run_bytes, ..engine.limits.core };
            let resolved = jig_domain_core::settings::charters::resolved(charter, &defaults.models, &limits).unwrap();
            expected = Some(measured.check_fixed(&resolved).unwrap_err().words());
        }
    }
    let expected = expected.unwrap();
    let mut line = skein_lib::Writer::new(b"charter 4: ".len() + expected.len() + 1);
    for text in [b"charter 4: ".as_slice(), &expected, b"\n"] {
        line.put(text).unwrap();
    }
    let Err(problems) = alone_start(&document, defaults) else { panic!("unfit default must stop startup") };
    assert_eq!(startup::lines(&problems).as_ref(), line.finish().as_ref());
}

#[test]
fn a_configured_hub_allowance_below_a_default_stops_startup() {
    let document = fixtures::engine_alone_document();
    let engine = fixtures::parse_engine_over(&fixtures::value(&document, b"engine"), &document.jig);
    let defaults = stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let host = temper_engine_smith::room::host_part(
        None,
        65_536,
        &crate::settings::charter_endpoints(&engine),
        &engine.limits.core.brief_core_budgets,
    );
    let charter = defaults.charters.first().unwrap();
    let cost = host.on_wake(charter, jig_domain_tasks::Reasons::FIRST).owned;
    let document = super::stock::limited(&document, b"hub.charter_bytes", cost - 1);
    let Err(problems) = alone_start(&document, defaults) else { panic!("hub allowance is checked before startup") };
    let text = startup::lines(&problems);
    assert!(text.starts_with(b"charter 1: charter 1 on a first wake is "), "{text:?}");
    let mut names_allowance = false;
    for part in text.windows(b"past its allowance".len()) {
        names_allowance |= part == b"past its allowance";
    }
    assert!(names_allowance);
}

#[test]
fn a_default_must_leave_its_measured_brief_floor_at_startup() {
    let document = fixtures::engine_alone_document();
    let document = super::stock::limited(&document, b"core.run_bytes", 65_536);
    let document = fixtures::with(&document, b"application.limits.overrides", br#"{"root.journal.run_bytes":65536}"#);
    let engine = fixtures::parse_engine(&fixtures::value(&document, b"engine"));
    let host = crate::settings::host_part(&engine, None);
    for extra in [0, 1] {
        let mut defaults = stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
        defaults.providers = config::llm::provider_values(&engine.llm);
        for charter in &mut defaults.charters {
            if charter.number == 4 {
                charter.policy.instructions = Box::new([]);
                let limits =
                    jig_domain_core::Limits { run_bytes: document.own.root.journal.run_bytes, ..engine.limits.core };
                let resolved =
                    jig_domain_core::settings::charters::resolved(charter, &defaults.models, &limits).unwrap();
                let fixed = host.on_wake(&resolved, jig_domain_tasks::Reasons::FIRST).owned;
                let size = host.allowance - 13_560 - fixed + extra;
                let mut text = skein_lib::bytes::zeroed(usize::try_from(size).unwrap());
                text.fill(b'x');
                charter.policy.instructions = text;
            }
        }
        let start = alone_start(&document, defaults);
        if extra == 0 {
            assert!(start.is_ok(), "the brief floor fits exactly");
        } else {
            let Err(problems) = start else { panic!("a default short of its floor must stop startup") };
            assert_eq!(startup::lines(&problems).as_ref(), FLOOR_WORDS);
        }
    }
}
