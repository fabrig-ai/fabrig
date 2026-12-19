//! The box's limits carry a report at the result bound whole: the bound is the deployment's, so each place the report
//! is held on its way to its requester holds that many bytes.
use crate::limits;
use temper_service_core::derived;

#[test]
fn every_place_a_report_at_the_result_bound_is_held_holds_its_bytes() {
    let stock = limits::stock();
    let (jig, own) = limits::base(stock.live_goals, stock.tool_payload, derived::STOCK).expect("stock box limits");
    let root = limits::engine(&jig, &own).expect("coherent box limits");
    let result = root.tasks.result_bytes;
    assert!(result > 0, "the box's result bound");
    for (place, room) in [
        ("a requester's message", root.tasks.message_bytes),
        ("a requester's inbox", root.tasks.inbox_bytes),
        ("the journal's result", root.journal.result_bytes),
        ("a forge operation", root.forge.client.op_bytes),
        ("a person's words", root.people.words),
    ] {
        assert!(room >= result, "{place} holds {room} bytes, a result {result}");
    }
}
