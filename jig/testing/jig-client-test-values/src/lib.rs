//! Fixed-rule client values (skein/docs/design/data/codec/golden.md, 1).
use skein_codegen::FixedValue;
use std::sync::OnceLock;

/// The client schema's fixed-rule values, sorted by name and built once.
#[must_use]
pub fn client() -> &'static [FixedValue] {
    static SORTED: OnceLock<Vec<FixedValue>> = OnceLock::new();
    SORTED.get_or_init(|| {
        let mut values = skein_codegen::values(jig_client_protocol_wire::CLIENT_SCHEMA).fixed.clone();
        values.sort_by(|left, right| left.name.cmp(&right.name));
        values
    })
}

/// The bytes of a named client value. Panics if the name is unknown.
#[must_use]
pub fn fixed_value(name: &str) -> &'static [u8] {
    &client().iter().find(|value| value.name == name).expect("named client value").bytes
}
