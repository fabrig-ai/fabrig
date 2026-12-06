//! Check the forge wall index against the saved generation (temper/docs/design/domain/landing-history.md, 5.4).
use super::{MapReader, Maps, Reader, keys};
use std::collections::BTreeSet;

pub(super) fn wall(
    before: &Maps,
    after: &Maps,
    source: &mut MapReader<'_>,
    target: &mut MapReader<'_>,
) -> BTreeSet<Vec<u8>> {
    use forge::Record as _;
    use temper_engine_domain_forge::Key as ForgeKey;
    use temper_protocol_store::{keys as forge_keys, v25 as forge};
    let read = |reader: &mut MapReader<'_>, key: &[u8]| {
        let bytes = reader.serving(key).expect("converted forge history row");
        forge::Row::decode(&forge::CEILINGS, &mut Reader::new(&bytes)).expect("forge history row").value
    };
    let key = |key| {
        let relative = forge_keys::encode(&key, 64).expect("fixed history index key");
        keys::application(&relative, 65).expect("application prefix")
    };
    let mut checked = BTreeSet::new();
    for source_key in before.store.keys().filter(|key| key.starts_with(&[keys::APPLICATION, forge_keys::HISTORY_EVENT]))
    {
        let forge::Value::HistoryEvent(event) = read(source, source_key) else { panic!("source history event") };
        let forge::HistoryEvent { project, change, number, at, .. } = event;
        let event_key = key(ForgeKey::HistoryEvent { project, number });
        assert_eq!(source_key.as_slice(), event_key.as_ref());
        assert_eq!(before.store.get(event_key.as_ref()), after.store.get(event_key.as_ref()), "events stay unchanged");
        let change_key = key(ForgeKey::HistoryChange { project, change, number });
        let forge::Value::HistoryChange(mut old) = read(source, &change_key) else { panic!("source change index") };
        let forge::Value::HistoryChange(found) = read(target, &change_key) else { panic!("indexed change") };
        assert_eq!((old.project, old.change, old.number), (project, change, number));
        assert!(old.at.is_none_or(|wall| wall == at));
        old.at = Some(at);
        assert_eq!(found, old);
        if before.store.get(change_key.as_ref()) != after.store.get(change_key.as_ref()) {
            checked.insert(change_key.into_vec());
        }
        let wall_key = key(ForgeKey::HistoryWall { project, change, wall_order: !at, number });
        let forge::Value::HistoryWall(wall) = read(target, &wall_key) else { panic!("wall index") };
        assert_eq!((wall.project, wall.change, wall.number, wall.at), (project, change, number, at));
        if before.store.get(wall_key.as_ref()) != after.store.get(wall_key.as_ref()) {
            assert!(!before.store.contains_key(wall_key.as_ref()), "a kept wall index stays unchanged");
            checked.insert(wall_key.into_vec());
        }
    }
    checked
}
