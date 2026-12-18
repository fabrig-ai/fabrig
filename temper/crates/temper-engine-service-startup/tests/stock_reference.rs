//! The stock coding charter and its reference configuration (tools/repository-step/design.md, 3).
#![cfg(test)]

use jig_protocol_config as config;
use temper_engine_service_stock::stock;

#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "the test selects the charter and formats its run figures to compare with the committed reference row"
)]
#[test]
fn reference_coding_run_matches_stock() {
    let init = temper_config_shell::init_document(false);
    let limits = config::DocumentLimits { bytes: 1_048_576, tokens: 16_384, depth: 32 };
    let document = config::document(&init, &limits).expect("parse the init document");
    let engine_at = config::read::Object::new(&document, 0)
        .expect("init document is an object")
        .member(&document, b"engine")
        .expect("init engine member");
    let engine = temper_engine_service_startup::startup::engine(&document, engine_at, &config::Directories::working())
        .expect("read the stock init engine");
    let stock = stock::with_models(engine.llm.models, engine.limits.core.tasks.result_bytes);
    let coding = &stock.charters.iter().find(|charter| charter.number == 2).expect("coding charter 2").policy;
    let row = include_str!("stock_reference.txt")
        .lines()
        .find(|line| !line.starts_with('#'))
        .expect("reference coding-charter row");
    let run = format!(
        "retain the stock run: {} turns and {} s, with a reserve of {} turn and {} s",
        coding.turns,
        coding.time.as_nanos() / 1_000_000_000,
        coding.reserve_turns,
        coding.reserve_time.as_nanos() / 1_000_000_000,
    );
    assert!(row.replace(',', "").contains(&run.replace(',', "")), "coding charter must {run}; reference row: {row}");
}
