//! A registry and job upgrade at the build's levels (temper/docs/design/draft/archive/store-floor.md, 4.4),
//! including registration of job specs and output records (jig/docs/design/protocol/store/job-specs.md, 5;
//! jig/docs/design/protocol/store/output.md, 7).
pub mod check;
pub(crate) mod maps;
pub mod rehearsal;
pub mod story;
use jig_protocol_store::core_v6::Record as _;
use jig_protocol_store::{KeptMap, Owner, OwnerSets, codec, keys};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Bound::Included,
    path::Path,
};

/// Pending production jobs upgrade the second build without moving any owner's level.
pub(super) const JOB: &str = "deleted-repository-forge-rows";
const ENDED_WORK: &str = "ended-work-by-project";
const ENDED_TRACKED: &str = "ended-tracked-by-project";
pub(super) const JOBS: [&str; 10] = [
    "escalation-deciders",
    ENDED_WORK,
    ENDED_TRACKED,
    "test-ids-landing",
    "test-ids-receipt",
    "test-ids-tier",
    "test-ids-verification",
    JOB,
    "landed-drafts",
    "away-dial",
];
pub(super) fn job_owner(name: &str) -> Owner {
    if matches!(name, "escalation-deciders" | ENDED_WORK | ENDED_TRACKED) { Owner::Jig } else { Owner::Application }
}
pub(super) const CURRENT_SETS: OwnerSets = temper_engine_service::store::OWNER_SETS;

thread_local! { static FIRST_SETS: OwnerSets = first_build(); }

pub(super) fn first_sets() -> OwnerSets {
    FIRST_SETS.with(|sets| *sets)
}

fn first_build() -> OwnerSets {
    OwnerSets {
        sets: Box::leak(
            CURRENT_SETS
                .sets
                .iter()
                .map(|set| {
                    let set = jig_protocol_store::OwnerSet {
                        jobs: Box::leak(
                            set.jobs
                                .iter()
                                .copied()
                                .filter(|job| !JOBS.contains(&job.name))
                                .collect::<Vec<_>>()
                                .into_boxed_slice(),
                        ),
                        ..*set
                    };
                    if set.owner != Owner::Application {
                        return set;
                    }
                    jig_protocol_store::OwnerSet {
                        families: Box::leak(
                            set.families
                                .iter()
                                .map(|family| {
                                    if family.name != "temper-store" {
                                        return *family;
                                    }
                                    // The stories write no receipts. Only their unused root has an
                                    // earlier layout; production supplies the field's default.
                                    let current = family.current.replacen(
                                        "record ReceiptRow { report: ReceiptReport = unset ",
                                        "record ReceiptRow { ",
                                        1,
                                    );
                                    assert_ne!(current, family.current, "receipt report field removed");
                                    jig_protocol_store::KeptFamily {
                                        current: Box::leak(current.into_boxed_str()),
                                        ..*family
                                    }
                                })
                                .collect::<Vec<_>>()
                                .into_boxed_slice(),
                        ),
                        ..set
                    }
                })
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        ),
    }
}

/// Every non-reserved record belongs to exactly one family. Report all bad keys,
/// including both family names when ranges overlap.
pub fn golden_ranges(directory: &Path) {
    let mut disk = crate::golden::files::load_kept(directory);
    let maps = maps::Maps::read(&mut disk);
    let reserved = [
        (keys::encode_own(&keys::Own::Format, 64).expect("format key"), "format"),
        (keys::encode_own(&keys::Own::Wires, 64).expect("wires key"), "wires"),
        (keys::encode_own(&keys::Own::Floor, 64).expect("floor key"), "floor"),
        (keys::installation(64).expect("installation key"), "installation"),
    ];
    let mut seen = BTreeSet::new();
    let mut bad = Vec::new();
    for (map, rows) in [(KeptMap::Store, &maps.store), (KeptMap::Secrets, &maps.secrets)] {
        for (key, value) in rows {
            let mut families = Vec::new();
            for set in temper_engine_service::store::OWNER_SETS.sets {
                let relative = if set.owner == Owner::Application {
                    key.strip_prefix(match map {
                        KeptMap::Store => &[keys::APPLICATION][..],
                        KeptMap::Secrets => &[2, 0][..],
                    })
                } else {
                    Some(key.as_slice())
                };
                let Some(relative) = relative else { continue };
                for family in set.families.iter().filter(|family| family.map == map) {
                    for range in family.keys {
                        if range.from <= relative && relative < range.to {
                            families.push(family.name);
                        }
                    }
                }
            }
            let own = (map == KeptMap::Store)
                .then(|| reserved.iter().find(|(reserved, _)| reserved.as_ref() == key.as_slice()))
                .flatten();
            let component = (map == KeptMap::Store).then(|| keys::decode_own(key)).flatten();
            if map == KeptMap::Store && key.as_slice() == [0, 3] {
                assert!(families.is_empty(), "reserved unread key {key:02x?} in {families:?}");
            } else if map == KeptMap::Store && key.starts_with(&[0, 9]) {
                assert!(families.is_empty(), "reserved log extent {key:02x?} in {families:?}");
                assert_eq!(key.len(), 10, "extent's log number");
                let _: [u8; 8] = value.as_slice().try_into().expect("extent's length");
                seen.insert("log extent");
            } else if let Some(
                place @ (keys::Own::History { .. } | keys::Own::TurnLog { .. } | keys::Own::LogAttempt { .. }),
            ) = component
            {
                let expected: &[&str] =
                    if matches!(place, keys::Own::History { .. }) { &["jig-store-component"] } else { &[] };
                assert_eq!(families, expected, "log place {key:02x?}");
                let name = log_place(&place, value);
                seen.insert(name);
            } else if let Some(keys::Own::Layout { .. } | keys::Own::Text(_) | keys::Own::Job { .. }) = component {
                assert_eq!(families, ["jig-store-registry"], "component registry key {key:02x?}");
                let name = registry(component.as_ref().expect("registry key"), value);
                seen.insert(name);
            } else if let Some((_, name)) = own {
                seen.insert(*name);
                assert!(families.is_empty(), "reserved {name} key {key:02x?} in {families:?}");
                match *name {
                    "format" => {
                        codec::component::Format::decode(value).expect("format at its own key");
                    }
                    "floor" => {
                        let floor = jig_protocol_store::component_v3::Floor::decode(
                            &jig_protocol_store::component_v3::CEILINGS,
                            &mut skein_lib::Reader::new(value),
                        )
                        .expect("floor at its own key");
                        assert_eq!(floor.number, 1);
                    }
                    "wires" => {
                        jig_protocol_store::component_v3::Wires::decode(
                            &jig_protocol_store::component_v3::CEILINGS,
                            &mut skein_lib::Reader::new(value),
                        )
                        .expect("wires at their own key");
                    }
                    "installation" => {
                        codec::accounts::Installation::decode(value).expect("installation at its own key");
                    }
                    _ => unreachable!("listed reserved row"),
                }
            } else if families.len() != 1 {
                bad.push(format!("{map:?} {key:02x?}: {families:?}"));
            }
        }
    }
    assert_eq!(
        seen,
        reserved
            .iter()
            .map(|(_, name)| *name)
            .chain(["registry layout", "registry text", "done job", "log extent", "history", "turn log", "log attempt"])
            .collect(),
        "all component-owned rows present"
    );
    assert!(bad.is_empty(), "keys in none or multiple ranges:\n{}", bad.join("\n"));
    eprintln!("golden ranges: {} store keys, {} secrets keys", maps.store.len(), maps.secrets.len());
}

fn log_place(component: &keys::Own, value: &[u8]) -> &'static str {
    match component {
        keys::Own::History { .. } => {
            codec::component::HistoryLog::decode(value).expect("history place");
            "history"
        }
        keys::Own::TurnLog { .. } => {
            codec::component::TurnLog::decode(value).expect("turns place");
            "turn log"
        }
        keys::Own::LogAttempt { .. } => {
            codec::component::LogAttempt::decode(value).expect("attempt place");
            "log attempt"
        }
        _ => unreachable!("log place"),
    }
}

fn registry(component: &keys::Own, value: &[u8]) -> &'static str {
    let reader = &mut skein_lib::Reader::new(value);
    match component {
        keys::Own::Layout { .. } => {
            jig_protocol_store::registry_v1::Layout::decode(&jig_protocol_store::registry_v1::CEILINGS, reader)
                .expect("registry layout");
            "registry layout"
        }
        keys::Own::Text(_) => {
            jig_protocol_store::registry_v1::Text::decode(&jig_protocol_store::registry_v1::CEILINGS, reader)
                .expect("registry text");
            "registry text"
        }
        keys::Own::Job { .. } => {
            jig_protocol_store::registry_v1::Job::decode(&jig_protocol_store::registry_v1::CEILINGS, reader)
                .expect("done job");
            "done job"
        }
        _ => unreachable!("registry key"),
    }
}

/// Current task and transcript layouts register new rows and retire unused replaced rows.
/// Existing history must remain byte-for-byte unchanged.
fn suspension_layouts(before: &maps::Maps, after: &maps::Maps) -> BTreeSet<Vec<u8>> {
    use jig_protocol_store::registry_v1 as wire;
    use skein_lib::Reader;
    let families: Vec<_> = CURRENT_SETS.sets.iter().flat_map(|set| set.families).collect();
    let held: Vec<_> = families.iter().map(|family| current_schema(family)).collect();
    let mut changed = BTreeSet::new();
    let mut replaced = BTreeSet::new();
    for (key, value) in &after.store {
        if before.store.contains_key(key) {
            continue;
        }
        match keys::decode_own(key) {
            Some(keys::Own::Layout { family: name, number, .. })
                if name.as_ref() == "jig-store-core" || name.as_ref() == "jig-store-tasks" =>
            {
                let family = families.iter().find(|family| family.name == name.as_ref()).expect("affected family");
                if family.output.is_some_and(|output| output.number == number) {
                    continue; // Checked separately as an unkeyed type.
                }
                let ty = family.types.iter().find(|ty| ty.number == number).expect("registered value type");
                let schema = current_schema(family);
                let root = schema.root(ty.root.as_bytes(), ty.variant.map(str::as_bytes)).expect("registered root");
                let layout = wire::Layout::decode(&wire::CEILINGS, &mut Reader::new(value)).expect("new layout");
                assert_eq!(layout.root.as_ref(), ty.root.as_bytes());
                assert_eq!(layout.variant.as_deref(), ty.variant.map(str::as_bytes));
                assert_eq!(layout.layout, schema.layout(root, &held).expect("current fingerprint").digest());
                let text_key = keys::encode_own(&keys::Own::Text(layout.text), 1024).expect("layout text key");
                let text = wire::Text::decode(
                    &wire::CEILINGS,
                    &mut Reader::new(after.store.get(text_key.as_ref()).expect("layout text")),
                )
                .expect("new text");
                assert_eq!(text.text.as_ref(), family.current.as_bytes());
                replaced.insert((name, number));
                changed.insert(key.clone());
                if !before.store.contains_key(text_key.as_ref()) {
                    changed.insert(text_key.into_vec());
                }
                for digest in &layout.held {
                    let key = keys::encode_own(&keys::Own::Text(*digest), 1024).expect("held text key");
                    let text = wire::Text::decode(
                        &wire::CEILINGS,
                        &mut Reader::new(after.store.get(key.as_ref()).expect("held text")),
                    )
                    .expect("held schema text");
                    assert!(
                        families.iter().any(|family| family.current.as_bytes() == text.text.as_ref()),
                        "a held text is a current family's schema"
                    );
                    if !before.store.contains_key(key.as_ref()) {
                        changed.insert(key.into_vec());
                    }
                }
            }
            _ => {}
        }
    }
    for (key, value) in &before.store {
        if after.store.contains_key(key) {
            continue;
        }
        if let Some(keys::Own::Layout { family, number, .. }) = keys::decode_own(key)
            && replaced.contains(&(family, number))
        {
            let retired = wire::Layout::decode(&wire::CEILINGS, &mut Reader::new(value)).expect("retired layout");
            let text_key = keys::encode_own(&keys::Own::Text(retired.text), 1024).expect("retired text key");
            assert!(after.store.contains_key(text_key.as_ref()), "retired layout's text is retained");
            changed.insert(key.clone());
        }
    }
    changed
}

/// The unused receipt layout is replaced and the live change's no-test layout added; each pending job ends once.
fn registry_upgrade(before: &maps::Maps, after: &maps::Maps) -> BTreeSet<Vec<u8>> {
    use jig_protocol_store::registry_v1 as wire;
    use skein_lib::Reader;
    assert_eq!(before.format(), after.format(), "registry and job upgrades move no levels or versions");
    let family = temper_protocol_store::OWNER_SET
        .families
        .iter()
        .find(|family| family.name == "temper-store")
        .expect("temper family");
    let ty = family.types.iter().find(|ty| ty.variant == Some("receipt")).expect("receipt type");
    for maps in [before, after] {
        assert!(
            !maps.store.keys().any(|key| key
                .strip_prefix(&[keys::APPLICATION])
                .is_some_and(|key| ty.keys.iter().any(|range| range.from <= key && key < range.to))),
            "the stories write no receipt value"
        );
    }
    let layout = |maps: &maps::Maps| {
        let rows = maps.store.iter().filter(|(key, _)| matches!(keys::decode_own(key), Some(keys::Own::Layout {family: ref name, number, ..}) if name.as_ref() == family.name && number == ty.number)).collect::<Vec<_>>();
        let [(key, value)] = rows.as_slice() else { panic!("one receipt layout: {rows:?}") };
        ((*key).clone(), wire::Layout::decode(&wire::CEILINGS, &mut Reader::new(value)).expect("receipt layout"))
    };
    let (old_key, old) = layout(before);
    let (new_key, new) = layout(after);
    let schema = current_schema(family);
    let root = schema.root(ty.root.as_bytes(), ty.variant.map(str::as_bytes)).expect("receipt root");
    assert_eq!(new.layout, schema.layout(root, &[]).expect("receipt fingerprint").digest());
    assert_ne!(old.layout, new.layout, "second build registers a new layout");
    assert!(!after.store.contains_key(&old_key), "unused earlier layout retired");
    assert!(!before.store.contains_key(&new_key), "production layout not yet registered");
    let text_key = keys::encode_own(&keys::Own::Text(new.text), 1024).expect("text key");
    let text =
        wire::Text::decode(&wire::CEILINGS, &mut Reader::new(after.store.get(text_key.as_ref()).expect("new text")))
            .expect("registry text");
    assert_eq!(text.text.as_ref(), family.current.as_bytes());
    assert!(!before.store.contains_key(text_key.as_ref()), "second build brings production text");
    let mut changed = BTreeSet::from([old_key, new_key, text_key.into_vec()]);
    changed.extend(suspension_layouts(before, after));
    let hot = family.types.iter().find(|ty| ty.variant == Some("change_hot")).expect("change hot type");
    let root = schema.root(hot.root.as_bytes(), hot.variant.map(str::as_bytes)).expect("change hot root");
    let digest = schema.layout(root, &[]).expect("change hot fingerprint").digest();
    let already = before.store.iter().any(|(key, value)| {
        matches!(keys::decode_own(key), Some(keys::Own::Layout { family: ref name, number, .. })
            if name.as_ref() == family.name && number == hot.number)
            && wire::Layout::decode(&wire::CEILINGS, &mut Reader::new(value)).expect("old change hot layout").layout
                == digest
    });
    let mut added = 0;
    for (key, value) in &after.store {
        if matches!(keys::decode_own(key), Some(keys::Own::Layout { family: ref name, number, .. })
            if name.as_ref() == family.name && number == hot.number)
            && !before.store.contains_key(key)
        {
            let layout = wire::Layout::decode(&wire::CEILINGS, &mut Reader::new(value)).expect("change hot layout");
            assert_eq!(layout.layout, digest);
            assert_eq!(layout.text, new.text, "both new layouts name the production text");
            changed.insert(key.clone());
            added += 1;
        }
    }
    assert_eq!(added, u32::from(!already), "add the no-test layout only where it is not already registered");
    for name in JOBS {
        let job_key =
            keys::encode_own(&keys::Own::Job { owner: job_owner(name), name: name.into() }, 1024).expect("job key");
        assert!(!before.store.contains_key(job_key.as_ref()), "first build leaves {name} pending");
        let job = wire::Job::decode(
            &wire::CEILINGS,
            &mut Reader::new(after.store.get(job_key.as_ref()).expect("job done row")),
        )
        .expect("done job");
        assert!(job.ended > 0, "job end committed");
        changed.insert(job_key.into_vec());
    }
    changed.extend(current_registry_layouts(before, after, new.text));
    let worker = temper_protocol_store::OWNER_SET
        .families
        .iter()
        .find(|family| family.name == temper_protocol_worker_wire::wire::FAMILY)
        .expect("worker spec family");
    let spec = worker.job_spec.expect("kept job spec root");
    changed.extend(unkeyed_registration(before, after, worker, spec.number, spec.root));
    let core = jig_protocol_accounts::JIG_SET
        .families
        .iter()
        .find(|family| family.name == "jig-store-core")
        .expect("core family");
    let output = core.output.expect("kept output root");
    changed.extend(unkeyed_registration(before, after, core, output.number, output.root));
    changed.extend(transcript_registration(before, after));
    changed.extend(registry_orders(before, after, &changed));
    changed
}

/// The first declaration of an unkeyed type registers its layout at the family's version.
fn unkeyed_registration(
    before: &maps::Maps,
    after: &maps::Maps,
    family: &jig_protocol_store::KeptFamily,
    number: u16,
    root_name: &str,
) -> BTreeSet<Vec<u8>> {
    use jig_protocol_store::registry_v1 as wire;
    use skein_lib::Reader;

    let schema = current_schema(family);
    let mut rows = type_layouts(after, family.name, number);
    let (key, value) = rows.next().unwrap_or_else(|| panic!("{root_name} layout registered"));
    assert!(rows.next().is_none(), "one {root_name} layout");
    assert_eq!(
        keys::decode_own(key),
        Some(keys::Own::Layout { family: family.name.into(), number, id: schema.version() }),
        "first {root_name} layout uses the family's version"
    );
    let layout = wire::Layout::decode(&wire::CEILINGS, &mut Reader::new(value)).expect("unkeyed layout");
    assert_eq!(layout.root.as_ref(), root_name.as_bytes());
    assert!(layout.variant.is_none() && layout.held.is_empty(), "{root_name} has no variant or held text");
    let root = schema.root(root_name.as_bytes(), None).expect("unkeyed root");
    assert_eq!(layout.layout, schema.layout(root, &[]).expect("unkeyed fingerprint").digest());

    let text_key = keys::encode_own(&keys::Own::Text(layout.text), 1024).expect("unkeyed text key").into_vec();
    let text_row = after.store.get(&text_key).expect("unkeyed text");
    let text = wire::Text::decode(&wire::CEILINGS, &mut Reader::new(text_row)).expect("registered unkeyed text");
    let mut hash = skein_lib::sha256::Sha256::new();
    hash.update(&text.text);
    assert_eq!(layout.text, hash.finish(), "{root_name} text matches its key");

    let mut changed = BTreeSet::new();
    match before.store.get(key) {
        None => {
            assert_eq!(text.text.as_ref(), schema.text(), "a new {root_name} layout names the binary's text");
            changed.insert(key.clone());
        }
        Some(old) => {
            // Layouts are per root. Adding an unrelated root such as PublishWaysResult
            // changes the family text, not JobSpec's fingerprint (jig/docs/design/protocol/store/layouts.md, 5.2).
            assert_eq!(old, value, "an already registered {root_name} layout is unchanged");
            assert_eq!(before.store.get(&text_key), Some(text_row), "its registered text is unchanged");
            let kept = skein_codec::schema::parse(&text.text).expect("kept unkeyed schema");
            let root = kept.root(root_name.as_bytes(), None).expect("kept unkeyed root");
            assert_eq!(kept.layout(root, &[]).expect("kept unkeyed fingerprint").digest(), layout.layout);
        }
    }
    if !before.store.contains_key(&text_key) {
        changed.insert(text_key);
    }
    changed
}

/// Transcript layouts and their texts are retained, even without map keys
/// (jig/docs/design/protocol/store/layouts.md, 1, 3 and 5.2–5.4).
fn transcript_registration(before: &maps::Maps, after: &maps::Maps) -> BTreeSet<Vec<u8>> {
    use jig_protocol_store::registry_v1 as wire;
    use skein_lib::Reader;

    let family = &jig_protocol_store::SMITH_SET.families[0];
    let frames = family.frames.expect("transcript frame root");
    let schema = current_schema(family);
    let root = schema.root(frames.root.as_bytes(), None).expect("transcript root");
    let digest = schema.layout(root, &[]).expect("transcript fingerprint").digest();
    let mut latest = None;
    let mut registered = false;
    for (key, bytes) in type_layouts(before, family.name, frames.number) {
        assert_eq!(after.store.get(key), Some(bytes), "earlier transcript layout rows are retained unchanged");
        let layout = wire::Layout::decode(&wire::CEILINGS, &mut Reader::new(bytes)).expect("earlier transcript layout");
        let text_key = keys::encode_own(&keys::Own::Text(layout.text), 1024).expect("earlier transcript text key");
        let text = before.store.get(text_key.as_ref()).expect("earlier transcript text");
        assert_eq!(after.store.get(text_key.as_ref()), Some(text), "earlier transcript texts are retained unchanged");
        registered |= layout.layout == digest;
        let Some(keys::Own::Layout { id, .. }) = keys::decode_own(key) else { unreachable!("layout key") };
        latest = Some(id);
    }
    let latest = latest.expect("the source already has a transcript layout");
    let mut added = type_layouts(after, family.name, frames.number).filter(|(key, _)| !before.store.contains_key(*key));
    if registered {
        assert!(added.next().is_none(), "do not register the same transcript layout twice");
        return BTreeSet::new();
    }

    let (key, bytes) = added.next().expect("register the production transcript layout");
    assert!(added.next().is_none(), "only one transcript layout is added");
    assert_eq!(
        keys::decode_own(key),
        Some(keys::Own::Layout { family: family.name.into(), number: frames.number, id: latest + 1 }),
        "the new transcript layout takes the next id, not a new family version"
    );
    let layout = wire::Layout::decode(&wire::CEILINGS, &mut Reader::new(bytes)).expect("new transcript layout");
    assert_eq!(layout.root.as_ref(), frames.root.as_bytes());
    assert!(layout.variant.is_none() && layout.held.is_empty(), "the transcript root has no variant or held text");
    assert_eq!(layout.layout, digest, "only the production transcript fingerprint is added");

    let mut hash = skein_lib::sha256::Sha256::new();
    hash.update(schema.text());
    assert_eq!(layout.text, hash.finish(), "the new layout names the binary's transcript text");
    let text_key = keys::encode_own(&keys::Own::Text(layout.text), 1024).expect("new transcript text key").into_vec();
    let text = wire::Text::decode(&wire::CEILINGS, &mut Reader::new(after.store.get(&text_key).expect("new text")))
        .expect("new transcript text");
    assert_eq!(text.text.as_ref(), schema.text());

    let mut changed = BTreeSet::from([key.clone()]);
    if !before.store.contains_key(&text_key) {
        changed.insert(text_key);
    }
    changed
}

/// A validated new layout may append its fingerprint, not change the remembered prefix.
fn registry_orders(before: &maps::Maps, after: &maps::Maps, layouts: &BTreeSet<Vec<u8>>) -> BTreeSet<Vec<u8>> {
    use jig_protocol_store::registry_v1 as wire;
    use skein_lib::Reader;

    let mut added = BTreeMap::<_, Vec<_>>::new();
    for key in layouts {
        if let Some(keys::Own::Layout { family, number, .. }) = keys::decode_own(key)
            && !before.store.contains_key(key)
            && let Some(bytes) = after.store.get(key)
        {
            let layout = wire::Layout::decode(&wire::CEILINGS, &mut Reader::new(bytes)).expect("added layout");
            added.entry((family, number)).or_default().push(layout.layout);
        }
    }
    let mut changed = BTreeSet::new();
    for ((family, number), digests) in added {
        let key = keys::order(&family, number, 1024).expect("order key");
        let order = |maps: &maps::Maps| {
            maps.store
                .get(key.as_ref())
                .map(|bytes| wire::Order::decode(&wire::CEILINGS, &mut Reader::new(bytes)).expect("order row"))
        };
        let old = order(before);
        let old = if let Some(row) = &old {
            row.layouts.as_slice()
        } else {
            assert!(
                matches!(
                    (family.as_ref(), number),
                    ("jig-store-core", 10)
                        | ("jig-store-tasks", 25..=27) // EndedWorkByProject, Timeline, EndedTrackedByProject.
                        | ("jig-store-settings", 7)
                        | ("temper-store", 54 | 56..=59 | 62..=66)
                        | ("temper-worker-wire", 0)
                ),
                "only a new type has no order: {family} {number}"
            );
            &[]
        };
        let mut expected = old.to_vec();
        for digest in digests {
            if !expected.contains(&digest) {
                expected.push(digest);
            }
        }
        assert_eq!(
            order(after).expect("type order").layouts.as_slice(),
            expected,
            "layout order of {family} type {number}"
        );
        if old != expected {
            changed.insert(key.into_vec());
        }
    }
    changed
}

const CURRENT_REGISTRY_TYPES: &[(Owner, &str, &str)] = &[
    (Owner::Jig, "jig-store-people", "answer"),
    (Owner::Jig, "jig-store-people", "acted"),
    // Only roots that carry a charter, template or policy have the new setting name.
    (Owner::Jig, "jig-store-settings", "Default"),
    (Owner::Jig, "jig-store-settings", "Changed"),
    (Owner::Jig, "jig-store-settings", "Revision"),
    (Owner::Jig, "jig-store-settings", "CharterVersion"),
    (Owner::Jig, "jig-store-settings", "Proposal"),
    (Owner::Jig, "jig-store-settings", "ProjectCharters"),
    // Charter bindings and sources are optional additions to kept task records.
    (Owner::Jig, "jig-store-tasks", "Row"),
    (Owner::Jig, "jig-store-tasks", "person_proposal"),
    (Owner::Jig, "jig-store-tasks", "decided_proposal"),
    (Owner::Jig, "jig-store-tasks", "history"),
    (Owner::Jig, "jig-store-tasks", "attempt"),
    (Owner::Jig, "jig-store-tasks", "live_cold"),
    (Owner::Application, "temper-store", "call"), // A decided call can answer or suggest.
    (Owner::Application, "temper-store", "application"),
    (Owner::Application, "temper-store", "setting"), // Named area and triager owners.
    (Owner::Application, "temper-store", "hold"),    // Catch-up tip defaults to none.
    (Owner::Application, "temper-store", "landing"),
    (Owner::Application, "temper-store", "history_event"), // A history event can be settled.
    // A forge's client ID defaults to none; people's own links have their own type.
    (Owner::Application, "temper-store", "forge"),
    (Owner::Application, "temper-store", "playground"), // A playground can be laid before it runs.
    (Owner::Application, "temper-store", "person_link"),
    (Owner::Application, "temper-store", "closer"),
    (Owner::Application, "temper-store", "subscription"),
    (Owner::Application, "temper-store", "copy"),
    (Owner::Application, "temper-store", "dial"), // The away-dial job replaces the Away layout.
    (Owner::Application, "temper-store", "decided"), // Answered question defaults to none.
    (Owner::Application, "temper-store", "change_cold"),
    (Owner::Application, "temper-store", "writes"),
    (Owner::Application, "temper-store", "kept_documents"),
    (Owner::Application, "temper-store", "documents"),
    // The delivery-hook hint defaults to false at the earlier layout.
    (Owner::Application, "temper-store", "dot_temper_revision"),
    (Owner::Application, "temper-store", "pending_documents_change"),
    (Owner::Application, "temper-store", "pending_offer_documents"),
    (Owner::Application, "temper-store", "dismissed"), // PersonFact can hold Ways.
    (Owner::Application, "temper-store", "landing_log"), // The recent-main capture defaults to none.
    (Owner::Application, "temper-store", "project_facts"), // Recent main landings default to empty.
    (Owner::Application, "temper-store", "looked"),    // The brief's read mark defaults to absent.
    (Owner::Application, "temper-store", "person_brief"), // The sentence becomes the first point.
    (Owner::Application, "temper-store", "tier"),      // A stalled reason defaults to none.
    (Owner::Application, "temper-store", "finding"),   // A finding's holding defaults to none.
    (Owner::Application, "temper-store", "follow"),    // An entry's notice_owed defaults to false.
    // Chat file records and pieces have their own types at the unchanged family version.
    (Owner::Application, "temper-store", "waiting_file"),
    (Owner::Application, "temper-store", "waiting_piece"),
    (Owner::Application, "temper-store", "handed_file"),
    (Owner::Application, "temper-store", "handed_piece"),
    // Chat cards add a new keyed type, not a new family version.
    (Owner::Application, "temper-store", "chat_card"),
];

struct RegistryType {
    owner: Owner,
    family: &'static jig_protocol_store::KeptFamily,
    ty: &'static jig_protocol_store::ValueType,
    digest: [u8; 32],
}

// These fingerprints depend only on the binary schemas, not on the observed generations.
fn registry_types() -> &'static [RegistryType] {
    static TYPES: std::sync::OnceLock<Box<[RegistryType]>> = std::sync::OnceLock::new();
    TYPES.get_or_init(build_registry_types)
}

fn current_schema(family: &jig_protocol_store::KeptFamily) -> &'static skein_codec::schema::Schema {
    crate::schemas::current_schemas()
        .iter()
        .copied()
        .find(|schema| schema.text() == family.current.as_bytes())
        .expect("current family schema")
}

fn build_registry_types() -> Box<[RegistryType]> {
    let family = CURRENT_SETS
        .sets
        .iter()
        .find(|set| set.owner == Owner::Jig)
        .expect("jig owner")
        .families
        .iter()
        .find(|family| family.name == "jig-store-people")
        .expect("people family");
    let people = current_schema(family);
    CURRENT_REGISTRY_TYPES
        .iter()
        .map(|&(owner, name, root_or_variant)| {
            let family = CURRENT_SETS
                .sets
                .iter()
                .find(|set| set.owner == owner)
                .expect("owner")
                .families
                .iter()
                .find(|family| family.name == name)
                .expect("family");
            let schema = current_schema(family);
            let ty = family
                .types
                .iter()
                .find(|ty| ty.variant.unwrap_or(ty.root) == root_or_variant)
                .unwrap_or_else(|| panic!("retained type {name}/{root_or_variant}"));
            let root = schema.root(ty.root.as_bytes(), ty.variant.map(str::as_bytes)).expect("root");
            let digest = schema.layout(root, &[people]).expect("fingerprint").digest();
            RegistryType { owner, family, ty, digest }
        })
        .collect()
}

/// Layout keys for one family and type are ordered by their trailing big-endian ID.
fn type_layouts<'a>(
    maps: &'a maps::Maps,
    family: &str,
    number: u16,
) -> impl Iterator<Item = (&'a Vec<u8>, &'a Vec<u8>)> {
    let bound =
        |id| keys::encode_own(&keys::Own::Layout { family: family.into(), number, id }, 1024).expect("layout key");
    let first = bound(u16::MIN);
    let last = bound(u16::MAX);
    maps.store.range::<[u8], _>((Included(first.as_ref()), Included(last.as_ref()))).filter(move |(key, _)| {
        matches!(keys::decode_own(key), Some(keys::Own::Layout { family: name, number: ty, .. })
            if name.as_ref() == family && ty == number)
    })
}

/// Check the named layout changes, retiring earlier layouts only for unused types.
fn current_registry_layouts(before: &maps::Maps, after: &maps::Maps, temper_text: [u8; 32]) -> BTreeSet<Vec<u8>> {
    use jig_protocol_store::registry_v1 as wire;
    use skein_lib::Reader;
    let mut changed = BTreeSet::new();
    for &RegistryType { owner, family, ty, digest } in registry_types() {
        for (key, value) in type_layouts(before, family.name, ty.number) {
            if !after.store.contains_key(key) {
                let layout = wire::Layout::decode(&wire::CEILINGS, &mut Reader::new(value)).expect("earlier layout");
                assert_ne!(layout.layout, digest, "only an earlier layout is retired");
                assert!(
                    !before.store.keys().any(|key| {
                        let key =
                            if owner == Owner::Application { keys::of_application(key) } else { Some(key.as_slice()) };
                        key.is_some_and(|key| ty.keys.iter().any(|range| range.from <= key && key < range.to))
                    }),
                    "only an unused type's earlier layout is retired"
                );
                changed.insert(key.clone());
            }
        }
        for (key, value) in type_layouts(after, family.name, ty.number) {
            if !before.store.contains_key(key) {
                let layout = wire::Layout::decode(&wire::CEILINGS, &mut Reader::new(value)).expect("added layout");
                assert_eq!(layout.layout, digest, "only the production layout is added");
                if owner == Owner::Application {
                    assert_eq!(layout.text, temper_text, "temper-store layouts name the same text as the receipt");
                }
                let text_key = keys::encode_own(&keys::Own::Text(layout.text), 1024).expect("text key").into_vec();
                let text = wire::Text::decode(
                    &wire::CEILINGS,
                    &mut Reader::new(after.store.get(&text_key).expect("layout text")),
                )
                .expect("registered text");
                assert_eq!(text.text.as_ref(), family.current.as_bytes());
                changed.insert(key.clone());
                if !before.store.contains_key(&text_key) {
                    changed.insert(text_key);
                }
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_lookup_includes_both_ends_of_one_type() {
        const FAMILY: &str = "fixture";
        const OTHER_FAMILY: &str = "fixture-other";
        const TYPE: u16 = 1;
        const OTHER_TYPE: u16 = 2;
        let key = |family: &str, number, id| {
            keys::encode_own(&keys::Own::Layout { family: family.into(), number, id }, 1024)
                .expect("layout key")
                .into_vec()
        };
        let first = key(FAMILY, TYPE, u16::MIN);
        let last = key(FAMILY, TYPE, u16::MAX);
        let mut malformed = first.clone();
        malformed.push(0); // Trailing bytes make this an invalid layout key.
        let store = [
            first.clone(),
            last.clone(),
            key(OTHER_FAMILY, TYPE, u16::MIN),
            key(FAMILY, OTHER_TYPE, u16::MIN),
            malformed,
        ]
        .into_iter()
        .map(|key| (key, Vec::new()))
        .collect();
        let maps = maps::Maps { active: 0, store, secrets: BTreeMap::new() };
        let found: Vec<_> = type_layouts(&maps, FAMILY, TYPE).map(|(key, _)| key).collect();
        assert_eq!(found, [&first, &last]);
    }
}
