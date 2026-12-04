//! Settings edits are encoded at the registered layouts of the loaded store (floor.md, 5).
use crate::log;
use jig_protocol_store::{STORE_FAMILIES, keys, registry_v1};
use skein_codec::{
    Record as _,
    layout::{Mode, Plan, Workspace},
    schema,
};
use skein_lib::{Buffer, Reader};

pub(super) struct Layouts {
    values: Vec<Layout>,
}
struct Layout {
    keys: &'static [jig_protocol_store::KeyRange],
    read: Option<Plan>,
    write: Option<Plan>,
}

impl Layouts {
    pub(super) fn kept(store: &log::Map) -> Self {
        let mut values = Vec::new();
        for (name, numbers) in [
            ("jig-store-settings", &[0, 1, 3][..]), // Default, Changed, Revision.
            ("jig-store-people", &[5][..]),         // Row.policy.
        ] {
            let family = STORE_FAMILIES.iter().find(|family| family.name == name).expect("binary family");
            let binary = schema::parse(family.current.as_bytes()).expect("binary schema");
            for &number in numbers {
                let ty = family.types.iter().find(|ty| ty.number == number).expect("binary value type");
                let bin_root = binary.root(ty.root.as_bytes(), ty.variant.map(str::as_bytes)).expect("binary root");
                let mut layouts = store.iter().filter_map(|(key, value)| {
                    let Some(keys::Own::Layout { family, number: found, .. }) = keys::decode_own(key) else {
                        return None;
                    };
                    (family.as_ref() == name && found == number).then_some(value)
                });
                let row = layouts.next().expect("registered fixture layout");
                assert!(layouts.next().is_none(), "one fixture layout for {name} {}", ty.root);
                let layout = registry_v1::Layout::decode(&registry_v1::CEILINGS, &mut Reader::new(row))
                    .expect("kept registry layout");
                assert!(layout.held.is_empty(), "the edited layouts have no held texts");
                let key = keys::encode_own(&keys::Own::Text(layout.text), 64).expect("schema text key");
                let text = registry_v1::Text::decode(&registry_v1::CEILINGS, &mut Reader::new(&store[&key]))
                    .expect("kept schema text");
                let kept = schema::parse(&text.text).expect("kept schema");
                let kept_root = kept.root(&layout.root, layout.variant.as_deref()).expect("kept root");
                assert_eq!(kept.layout(kept_root, &[]).expect("kept fingerprint").digest(), layout.layout);
                let (read, write) =
                    if binary.layout(bin_root, &[]).expect("binary fingerprint").digest() == layout.layout {
                        (None, None)
                    } else {
                        let read = Plan::derive(&kept, kept_root, &[], &binary, bin_root, &[])
                            .expect("read the fixture layout with the current codec");
                        let write = Plan::between(Mode::Keep, &binary, bin_root, &[], &kept, kept_root, &[])
                            .expect("write the edit without losing meaning at the fixture layout");
                        (Some(read), Some(write))
                    };
                values.push(Layout { keys: ty.keys, read, write });
            }
        }
        Self { values }
    }

    pub(super) fn read(&self, key: &[u8], value: &[u8]) -> Box<[u8]> {
        convert(self.of(key).read.as_ref(), value)
    }

    pub(super) fn write(&self, key: &[u8], value: &[u8]) -> Box<[u8]> {
        convert(self.of(key).write.as_ref(), value)
    }

    fn of(&self, key: &[u8]) -> &Layout {
        self.values
            .iter()
            .find(|layout| layout.keys.iter().any(|range| (range.from..range.to).contains(&key)))
            .expect("layout for an edited row")
    }
}

fn convert(plan: Option<&Plan>, value: &[u8]) -> Box<[u8]> {
    let Some(plan) = plan else { return value.into() };
    let mut work = Workspace::new();
    assert!(work.fit(plan), "fixture conversion workspace");
    // These edits add no large records; converting one value stays within the fixture log's bound.
    let mut out = Buffer::with_capacity(1_048_576);
    plan.convert(value, &mut out, &mut work).expect("value converts at the kept layout");
    out.as_slice().into()
}
