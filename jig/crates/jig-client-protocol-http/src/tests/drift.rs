//! The HTTP mapping owns its translation's drift check (jig/docs/design/contracts.md, 2).

use alloc::collections::BTreeSet;
use jig_client_protocol_wire::CLIENT_SCHEMA;
use skein_codegen::drift::{check_text, entries};
use skein_scratch::paths;
use std::fs;

const AGAIN: &str = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p jig-client-protocol-http --lib -E 'test(=tests::drift::generated_code_has_no_drift)'";

#[test]
#[expect(clippy::disallowed_methods, reason = "reads SKEIN_CODEGEN_WRITE, the codegen rewrite switch")]
fn generated_code_has_no_drift() {
    let package = paths::package();
    let maps = fs::read_to_string(package.join("schema/client.maps")).expect("read schema/client.maps");
    let schema = skein_codegen::parse(CLIENT_SCHEMA).expect("parse the client wire schema");
    let translation = skein_codegen::translate(&schema, &maps).expect("translate the client wire");
    let directory = package.join("src/generated");
    let file = directory.join("client.rs");
    let write = std::env::var_os("SKEIN_CODEGEN_WRITE").is_some_and(|value| value == "1");

    check_text(&file, &translation, write, AGAIN);
    assert_eq!(entries(&directory), BTreeSet::from([file]));
}
