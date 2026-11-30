//! The accounts component links its vocabulary, store, configuration and skein's drivers.

use crate::accounts::breaches;
use std::{fs, path::Path};

pub fn the_accounts_part_links_only_its_vocabulary_store_configuration_and_skein(root: &Path) {
    let source = fs::read_to_string(root.join("jig/crates/jig-protocol-accounts/Cargo.toml"))
        .expect("accounts manifest is readable");
    let failures = breaches(&source);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
