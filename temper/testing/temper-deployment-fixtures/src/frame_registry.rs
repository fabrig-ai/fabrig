//! The frame registry in loaded golden copies (temper/docs/design/protocol/floor.md, 5).
use crate::log;
use jig_protocol_store::{keys, registry_v1 as registry};
use skein_codec::Record as _;
use skein_kv::Op;
use skein_lib::Reader;

/// The map writes of the frame registry commit, including its deployment header.
pub(crate) fn frame_registry_commit(store: &log::Map, number: u64) -> [Op; 3] {
    let ops = [("jig-store-core", "TurnRecord", 9, 6), ("smith-transcript", "Turn", 0, 7)].map(
        |(family, root, number, id)| {
            let key = keys::encode_own(&keys::Own::Layout { family: family.into(), number, id }, 64)
                .expect("frame layout key");
            assert!(!store.contains_key(key.as_ref()), "the kept copy predates the frame registry");
            let header = format!("family {family} {id}\n");
            let mut kept = store.iter().filter_map(|(key, value)| {
                let Some(keys::Own::Text(digest)) = keys::decode_own(key) else { return None };
                let text =
                    registry::Text::decode(&registry::CEILINGS, &mut Reader::new(value)).expect("kept registry text");
                text.text.starts_with(header.as_bytes()).then_some((digest, text.text))
            });
            let (text, bytes) = kept.next().unwrap_or_else(|| panic!("kept schema for {family} {id}"));
            assert!(kept.next().is_none(), "one kept schema for {family} {id}");
            let schema = skein_codec::schema::parse(&bytes).expect("kept schema");
            // The turn inside TurnRecord has its own layout, not a held text in this row.
            let layout = schema
                .layout(schema.root(root.as_bytes(), None).expect("frame root"), &[])
                .expect("frame layout")
                .digest();
            let row = registry::Layout {
                root: root.as_bytes().into(),
                variant: None,
                layout,
                text,
                held: skein_lib::List::with_capacity(0),
            };
            Op::Put { key, value: row.encode(&registry::CEILINGS).expect("frame registry row") }
        },
    );
    let [core, smith] = ops;
    [core, smith, log::deployment(store, number)]
}
