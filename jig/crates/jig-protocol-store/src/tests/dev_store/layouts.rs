//! Fixtures for running the store registry against a previous layout.
use super::*;

// Encode a row with default metadata for the previous binary. This is a
// fixture producer, not the Keep plan on open that the tests exercise.
pub(super) fn previous_bytes(store: &Store, previous: OwnerSets, row: &Record) -> Box<[u8]> {
    let parse = |text: &str| schema::parse(text.as_bytes()).unwrap();
    let earlier = previous.sets.iter().find(|set| set.name == crate::JIG_STORE_SET.name).unwrap();
    let key = key(row);
    let (current, ty) = crate::STORE_FAMILIES
        .iter()
        .find_map(|family| {
            let ty = family
                .types
                .iter()
                .find(|ty| ty.keys.iter().any(|range| key.as_ref() >= range.from && key.as_ref() < range.to))?;
            Some((family, ty))
        })
        .expect("registered fixture row");
    let older = earlier.families.iter().find(|old| old.name == current.name).unwrap();
    let current_held: Vec<_> = CURRENT.sets.iter().flat_map(|set| set.families).map(|f| parse(f.current)).collect();
    let older_held: Vec<_> = previous.sets.iter().flat_map(|set| set.families).map(|f| parse(f.current)).collect();
    let current = parse(current.current);
    let older = parse(older.current);
    let root = |schema: &schema::Schema| schema.root(ty.root.as_bytes(), ty.variant.map(str::as_bytes)).unwrap();
    let plan = Plan::between(
        Mode::Read,
        &current,
        root(&current),
        &current_held.iter().collect::<Vec<_>>(),
        &older,
        root(&older),
        &older_held.iter().collect::<Vec<_>>(),
    )
    .expect("encode defaults at the older layout");
    let mut work = Workspace::new();
    assert!(work.fit(&plan));
    let bytes = codec::encode(row, &store.codec_limits, &store.names).expect("fixture row fits");
    let mut out = Buffer::with_capacity(PAGE);
    plan.convert(&bytes, &mut out, &mut work).expect("fixture fits earlier layout");
    out.as_slice().into()
}

pub(super) fn commit(disk: &mut Disk, store: &mut Store, number: u64, writes: Box<[crate::Write]>) {
    let events = disk.request(store, fixtures::commit(number, writes));
    let [Event::Committed { number: found, .. }] = events.as_ref() else { panic!("fixture commit: {events:?}") };
    assert_eq!(*found, number);
}

// Register real value types under opaque application keys so an older
// registry's read is not followed by the current build's Jig decoder.
pub(super) fn opaque_sets(source: OwnerSets) -> OwnerSets {
    opaque_selected_sets(source, false)
}

pub(super) fn opaque_selected_sets(source: OwnerSets, project_charters: bool) -> OwnerSets {
    const CORE: &[crate::KeyRange] = &[crate::KeyRange { from: b"c/", to: b"c0" }];
    const TASKS: &[crate::KeyRange] = &[crate::KeyRange { from: b"t/", to: b"t0" }];
    const SETTINGS: &[crate::KeyRange] = &[crate::KeyRange { from: b"s/", to: b"s0" }];
    let families = source
        .sets
        .iter()
        .flat_map(|set| set.families)
        .filter_map(|family| {
            let (root, variant, keys) = match family.name {
                "jig-store-settings" if project_charters => ("ProjectCharters", None, SETTINGS),
                "jig-store-core" if !project_charters => ("Row", Some("call"), CORE),
                "jig-store-tasks" if !project_charters => ("Row", None, TASKS),
                "jig-store-notes" | "smith-transcript" => ("Row", None, &[][..]),
                _ => return None,
            };
            // These fixture types use the real layout roots but are only
            // held in the map, not also in Jig's file and history ranges.
            let types: &[crate::ValueType] = if keys.is_empty() {
                &[]
            } else {
                Box::leak(Box::new([crate::ValueType { number: 128, root, variant, keys }]))
            };
            let keys = keys.iter().map(|key| crate::Keys { from: key.from, to: key.to, root }).collect::<Box<[_]>>();
            Some(crate::KeptFamily {
                keys: Box::leak(keys),
                types,
                frames: None,
                output: None,
                retired: &[],
                ..*family
            })
        })
        .collect::<Box<[_]>>();
    OwnerSets {
        sets: Box::leak(Box::new([crate::OwnerSet {
            owner: crate::Owner::Application,
            name: "holding-layouts",
            families: Box::leak(families),
            level: Some(1),
            jobs: &[],
        }])),
    }
}

pub(super) fn opaque_store(disk: &Disk, sets: OwnerSets) -> Store {
    let mut store = store(disk, sets);
    store.application.version = 0;
    store.application.value = PAGE;
    store
}
