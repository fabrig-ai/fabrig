use super::{Keys, Next, Store};
use jig_domain_accounts::{FromComponent, FullTable, KeyFailure, TableFull};
use skein_lib::Secret;

// Both key tables use the driver's accounts limit (protocol/llm.md, 5.1).
const ACCOUNTS: u32 = 1;
const KEY_BYTES: u32 = 1;
const SOURCE: u32 = 7;
const OTHER: u32 = 8;
const CARRIED: u64 = 1 << 63;

fn assert_full(next: Next, source: u32, table: FullTable) {
    let Next::Child(event) = next else { panic!("expected a refusal, got {next:?}") };
    assert_eq!(
        event,
        FromComponent::KeepFailed { account: source, why: KeyFailure::Full(TableFull { table, figure: ACCOUNTS }) }
    );
}

#[test]
fn a_new_source_past_the_bound_names_key_sources() {
    let mut keys = Keys::new(ACCOUNTS, KEY_BYTES);
    let _admitted = keys.keep(SOURCE, CARRIED, false);
    assert_full(keys.keep(OTHER, CARRIED + 1, false), OTHER, FullTable::KeySources);
}

#[test]
fn a_replacement_past_the_bound_names_pending_adoptions() {
    let mut keys = Keys::new(ACCOUNTS, KEY_BYTES);
    let mut values = crate::table::Table::new(ACCOUNTS, KEY_BYTES);
    keys.restore(SOURCE, Some(Secret::new(Box::new([1]))), &mut values).expect("source restored within the bound");
    let Next::Store { exchange, request: Store::Get { .. } } = keys.keep(SOURCE, CARRIED, true) else {
        panic!("replacement admitted")
    };
    let _adopting = keys.read(exchange, Some(Secret::new(Box::new([2]))));
    // The existing source needs no new source row, but the first exchange still holds the adoption row.
    assert_full(keys.keep(SOURCE, CARRIED + 1, true), SOURCE, FullTable::KeyAdoptions);
}
