use crate::limits::{self, Applies, NAMES, Unit};

#[test]
fn the_source_figures_have_their_stock_units_and_lines() {
    let stock = limits::stock();
    for (name, unit, value) in [
        ("live_goals", Unit::Count, 40),
        ("tool_payload", Unit::Bytes, 63_740),
        ("transcript_memory", Unit::Bytes, 1_073_741_824),
    ] {
        let row = limits::find(name.as_bytes()).unwrap();
        assert_eq!(row.unit, unit);
        assert_eq!((row.value)(&stock), value, "{name}");
        assert_ne!(row.line, "");
        let mut raised = stock;
        limits::apply(&mut raised, name.as_bytes(), value * 2).unwrap();
        assert_eq!((row.value)(&raised), value * 2);
    }
}

#[test]
fn forge_caps_have_their_stock_units_and_values() {
    // Stock caps.
    let stock = limits::stock();
    for (name, unit, value) in [
        ("forge.hook_timeout_max_ms", Unit::Milliseconds, 3_600_000),
        ("forge.live_copies_per_person", Unit::Count, 16),
        ("forge.role_budget", Unit::SpendUnits, 10_000),
    ] {
        let row = limits::find(name.as_bytes()).unwrap();
        assert_eq!((row.unit, (row.value)(&stock)), (unit, value), "{name}");
    }
}

#[test]
fn role_budget_override_starts_at_one_and_takes_effect_live() {
    let stock = limits::stock();
    let mut next = stock;
    let name = b"forge.role_budget";
    assert_eq!(limits::apply(&mut next, name, 0), Err(limits::Refused::Range));
    assert_eq!(next.forge.role_budget, stock.forge.role_budget);
    for cap in [1, 25_075] {
        limits::apply(&mut next, name, cap).expect("positive spend units");
        assert_eq!(next.forge.role_budget, cap);
        let live = stock.forge.with_live_from(&next.forge);
        let bounds = temper_engine_domain_forge::settings::Bounds::from_forge(&live);
        assert_eq!(bounds.role_budget, cap);
    }
    assert!(temper_service_core::limits::engine_only_live(name));
}

fn temper_names(applies: Applies) -> Box<[&'static str]> {
    let mut names = skein_lib::List::with_capacity(u32::try_from(NAMES.len()).unwrap());
    for row in &NAMES {
        if row.applies == applies {
            names.push(row.name).unwrap();
        }
    }
    let mut names = names.into_boxed();
    names.sort_unstable();
    names
}

#[test]
fn only_the_live_limits_take_a_raise_at_once() {
    assert_eq!(
        temper_names(Applies::AtOnce).as_ref(),
        ["forge.client.entries", "forge.entries", "forge.holds", "forge.tasks", "transcript_memory"]
    );
}

#[test]
fn live_rows_match_the_design_for_temper_and_jig() {
    // Fourteen temper rows and ten jig rows.
    assert_eq!(
        temper_names(Applies::Live).as_ref(),
        [
            "checkout.local_timeout_ms",
            "checkout.message_bytes",
            "checkout.preparations",
            "checkout.reds_read_ms",
            "checkout.remote_timeout_ms",
            "checkout.rerun_processes",
            "forge.hook_timeout_max_ms",
            "forge.live_copies_per_person",
            "forge.role_budget",
            "git_component.read_bytes",
            "git_component.stderr_bytes",
            "git_component.stdout_bytes",
            "git_component.sweep_bytes",
            "git_component.sweep_entries",
        ]
    );
    let rows = &jig_protocol_config::names::NAMES;
    let mut jig = skein_lib::List::with_capacity(u32::try_from(rows.len()).unwrap());
    for row in rows {
        if row.applies == Applies::Live {
            jig.push(row.name).unwrap();
        }
    }
    let mut jig = jig.into_boxed();
    jig.sort_unstable();
    assert_eq!(
        jig.as_ref(),
        [
            "hub.accounts",
            "hub.event_bytes",
            "hub.turn_queue_bytes",
            "link.backoff_ms",
            "link.busy_ms",
            "link.ceiling_ms",
            "link.handshake_ms",
            "link.hello_ms",
            "link.proved_ms",
            "link.stall_ms",
        ]
    );
}

const WAITING_FILES: &[u8] = b"forge.chat_waiting_files";
const KEPT_FILES: &[u8] = b"forge.chat_kept_files";
const HAND_FILES: &[u8] = b"forge.chat_hand_files";
const FILE_BYTES: &[u8] = b"forge.chat_file_bytes";
const WAITING_BYTES: &[u8] = b"forge.chat_waiting_bytes";
const HAND_BYTES: &[u8] = b"forge.chat_hand_bytes";
const KEPT_BYTES: &[u8] = b"forge.chat_kept_bytes";
// The two wire ceilings and the stock file size.
const WAITING_CEILING: u64 = 16;
const KEPT_CEILING: u64 = 64;
const FILE_SIZE: u64 = 1_048_576;
const TURN_FILES: u64 = 8; // A turn that fills the stock retention count.

fn chat_limit_profile() -> (jig_protocol_config::Limits, temper_engine_service_startup::limits::Limits) {
    use temper_engine_service_startup::limits;
    let stock = limits::stock();
    let (jig, mut own) =
        limits::base(stock.live_goals, stock.tool_payload, temper_service_core::derived::STOCK).unwrap();
    for (name, value) in [
        (WAITING_FILES, WAITING_CEILING),
        (HAND_FILES, TURN_FILES),
        (WAITING_BYTES, FILE_SIZE),
        (HAND_BYTES, FILE_SIZE),
        (KEPT_BYTES, FILE_SIZE),
    ] {
        limits::apply(&mut own, name, value).unwrap();
    }
    (jig, own)
}

#[test]
fn startup_accepts_chat_file_limits_at_their_bounds() {
    use temper_engine_service_startup::limits;
    let (mut jig, mut own) = chat_limit_profile();
    for name in [KEPT_FILES, HAND_FILES] {
        limits::apply(&mut own, name, KEPT_CEILING).unwrap();
    }
    temper_engine_service_startup::startup::engine_limits(&mut jig, &own, None).expect("wire counts and budgets fit");
}

#[test]
fn startup_names_the_chat_file_limits_that_conflict() {
    use temper_engine_service_startup::{
        limits,
        startup::{self, What},
    };
    let (jig, own) = chat_limit_profile();
    let range = What::Override(limits::Refused::Range);
    for (change, value, refused, why) in [
        (WAITING_FILES, WAITING_CEILING + 1, WAITING_FILES, range),
        (KEPT_FILES, KEPT_CEILING + 1, KEPT_FILES, range),
        (HAND_FILES, TURN_FILES + 1, HAND_FILES, What::Against { other: KEPT_FILES }),
        (HAND_BYTES, FILE_SIZE + 1, HAND_BYTES, What::Against { other: KEPT_BYTES }),
        (WAITING_BYTES, FILE_SIZE - 1, FILE_BYTES, What::Against { other: WAITING_BYTES }),
        (HAND_BYTES, FILE_SIZE - 1, FILE_BYTES, What::Against { other: HAND_BYTES }),
        (KEPT_BYTES, FILE_SIZE - 1, FILE_BYTES, What::Against { other: KEPT_BYTES }),
    ] {
        let (mut jig, mut own) = (jig, own);
        limits::apply(&mut own, change, value).unwrap();
        let found = startup::engine_limits(&mut jig, &own, None).expect_err("startup refuses the conflicting bound");
        let path = temper_service_core::startup::own(refused);
        let mut named = false;
        for problem in &found.problems {
            if problem.path == path && problem.what == why {
                named = true;
            }
        }
        assert!(named, "{found:?}");
    }
}

#[test]
fn jig_and_temper_names_are_disjoint() {
    for name in &NAMES {
        assert!(jig_protocol_config::names::find(name.name.as_bytes()).is_none(), "{}", name.name);
    }
}

#[test]
fn configured_document_rows_reach_the_engines_limits() {
    for rows in [1, 2] {
        let (mut jig, own) =
            limits::base(40, temper_service_core::derived::STOCK.payload, temper_service_core::derived::STOCK).unwrap();
        jig.core.documents.rows = rows;
        let engine = limits::engine(&jig, &own).expect("configured root bounds");
        assert_eq!(engine.documents, jig.core.documents, "rows {rows}");
        assert_eq!(temper_engine_domain::core_limits(&engine).documents.rows, rows, "rows {rows}");
    }
}
