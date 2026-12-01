//! The accounts component links its vocabulary, store, configuration and skein's drivers.

use super::Inventory;
use crate::accounts::breaches;
use std::path::Path;

pub fn the_accounts_part_links_only_its_vocabulary_store_configuration_and_skein(input: &Inventory<'_>) {
    let source = input
        .files
        .text(Path::new("jig/crates/jig-protocol-accounts/Cargo.toml"))
        .expect("accounts manifest is readable");
    let failures = breaches(source);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
