//! The deployment store’s routes over jig’s file-driver host (protocol/store.md, 3, and protocol/store-versions.md, 1, and protocol/store-restart.md, 1;
//! jig's protocol/store/README.md, 8).
mod ranges;
pub mod route;
mod task;
mod unreadable;
mod window;
use alloc::boxed::Box;
use jig_protocol_store as protocol;
use protocol::host::{check_read_page, max_whole};
use skein_lib::{List, Token};
use temper_engine_domain as root;
use temper_engine_domain_forge as forge;
pub use unreadable::UnreadableRow;
/// The worker wire versions and host tools' contract version kept at start
/// (protocol/wires.md, 10; jig's protocol/store/records.md, 3).
pub const WIRES: [protocol::Wire; 6] = [
    protocol::Wire {
        name: jig_protocol_worker_wire::wire::FAMILY,
        version: wire_version(jig_protocol_worker_wire::wire::VERSION),
    },
    protocol::Wire {
        name: smith_channel::pieces::wire::FAMILY,
        version: wire_version(smith_channel::pieces::wire::VERSION),
    },
    protocol::Wire { name: smith_charter::wire::FAMILY, version: wire_version(smith_charter::wire::VERSION) },
    protocol::Wire { name: smith_transcript::wire::FAMILY, version: wire_version(smith_transcript::wire::VERSION) },
    protocol::Wire {
        name: temper_protocol_worker_wire::wire::FAMILY,
        version: wire_version(temper_protocol_worker_wire::wire::VERSION),
    },
    protocol::Wire {
        name: temper_engine_smith::wire::FAMILY,
        version: wire_version(temper_engine_smith::wire::VERSION),
    },
];

/// One entry in the engine's wires table (protocol/wires.md, 10).
#[derive(Debug, PartialEq, Eq)]
pub struct Wire {
    pub name: &'static str,
    pub layout: [u8; 32],
}

/// The engine's worker wire names and layouts in statement order.
#[must_use]
pub fn wires() -> List<Wire> {
    let jig = jig_protocol_worker_wire::spoken(&[]);
    let temper = temper_protocol_worker_wire::spoken(&[]);
    let mut wires = List::with_capacity(jig.len().checked_add(1).expect("one more wire"));
    for wire in &jig {
        wires.push(Wire { name: wire.name, layout: wire.layout }).expect("one slot per wire");
    }
    wires.push(Wire { name: temper.name, layout: temper.layout }).expect("worker wire slot");
    wires
}

/// Owners kept by every engine shape, upstream first (protocol/floor.md, 3).
pub const OWNER_SETS: protocol::OwnerSets = protocol::OwnerSets {
    sets: &[protocol::SKEIN_SET, protocol::SMITH_SET, jig_protocol_accounts::JIG_SET, temper_protocol_store::OWNER_SET],
};

/// Prepare the binary's owner texts, then its worker wires, in first-seen order (protocol/floor.md, 3).
#[must_use]
pub fn prepare_schemas() -> Box<[skein_codec::schema::Schema]> {
    let mut texts = List::uncapped();
    for set in OWNER_SETS.sets {
        for family in set.families {
            texts.push(family.current).expect("the binary's texts fit a u32 count");
        }
    }
    for text in jig_protocol_worker_wire::TEXTS {
        texts.push(text).expect("the binary's texts fit a u32 count");
    }
    texts.push(temper_protocol_worker_wire::wire::TEXT).expect("the binary's texts fit a u32 count");
    skein_codec::schema::prepare(texts.as_slice())
}

// Widen each version while the static wire row is evaluated.
const fn wire_version(version: u16) -> u32 {
    let [low, high] = version.to_le_bytes();
    u32::from_le_bytes([low, high, 0, 0])
}
/// Submission slots the component reserves for store-driver handoff.
pub const KERNEL_HANDOFF_ENTRIES: u32 = protocol::host::KERNEL_HANDOFF_ENTRIES;
/// Admit the core, journal and temper families, then copy checked sizes to KV.
#[must_use]
pub fn limits(root: &root::Limits, forge: &forge::Limits, profile: &protocol::Limits) -> Option<protocol::Checked> {
    limits_reusing(root, forge, profile, None)
}

/// Admit the application and reuse a matching stock store's codec bounds.
#[must_use]
pub fn limits_reusing(
    root: &root::Limits,
    forge: &forge::Limits,
    profile: &protocol::Limits,
    opening: Option<&protocol::Checked>,
) -> Option<protocol::Checked> {
    let (limits, _) = admitted_layout(root, forge, profile, None).ok()?;
    protocol::check_reusing(&limits, opening)
}

/// Admit the store and return the same application sizes used for its commit bounds.
#[must_use]
pub fn limits_with_application(
    root: &root::Limits,
    forge: &forge::Limits,
    profile: &protocol::Limits,
) -> Option<(protocol::Checked, protocol::sizes::Application)> {
    let (limits, application) = admitted_layout(root, forge, profile, None).ok()?;
    Some((protocol::check(&limits)?, application))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    Map(protocol::sizes::SizeRefusal),
    ReadRoom { read: u64, needs: u64 },
    Transcript { bytes: u32, ceiling: u32 },
    Page { transcript: u32, frame: u32, page: u32, ceiling: u32 },
}

/// Keep the cause for startup before any comparison needs the store's bounds.
pub fn admit(
    root: &root::Limits,
    forge: &forge::Limits,
    profile: &protocol::Limits,
    turn: Option<u32>,
) -> Result<protocol::Checked, Refusal> {
    let (limits, _) = admitted_layout(root, forge, profile, turn)?;
    protocol::check(&limits).ok_or(Refusal::Map(protocol::sizes::SizeRefusal::Ceiling))
}

fn admitted_layout(
    root: &root::Limits,
    forge: &forge::Limits,
    profile: &protocol::Limits,
    turn: Option<u32>,
) -> Result<(protocol::Limits, protocol::sizes::Application), Refusal> {
    let (limits, application) = layout_with_application(root, forge, profile)?;
    let needs = read_room(&limits, turn).ok_or(Refusal::Map(protocol::sizes::SizeRefusal::Ceiling))?;
    let decoded = decoded_read_room(turn).ok_or(Refusal::Map(protocol::sizes::SizeRefusal::Ceiling))?;
    // The chunk or resume buffer can already cover a page. Only a decoded
    // row must fit the configured read itself; either refusal names one room.
    let page_fits = check_read_page(&limits).is_some();
    if !page_fits || root.loads.read_bytes < decoded {
        let needs = if page_fits { decoded } else { needs };
        return Err(Refusal::ReadRoom { read: root.loads.read_bytes, needs });
    }
    match protocol::sizes::whole(max_whole(&limits)) {
        Ok(()) => {}
        Err(why) => return Err(Refusal::Map(why)),
    }
    Ok((limits, application))
}

/// The room named by either read refusal: the drivers' encoded page or the
/// agent's decoded turn with its read row (protocol/configuration/limits.md).
/// Without agent metadata only the page requirement is known.
#[must_use]
pub fn read_room(limits: &protocol::Limits, turn: Option<u32>) -> Option<u64> {
    Some(u64::from(limits.store.page.bytes).max(decoded_read_room(turn)?))
}

fn decoded_read_room(turn: Option<u32>) -> Option<u64> {
    match turn {
        Some(turn) => u64::from(turn)
            .checked_add(u64::try_from(size_of::<jig_domain_core::reads::Row>()).ok()?)?
            .checked_add(u64::try_from(size_of::<jig_domain_core::Record>()).ok()?),
        None => Some(0),
    }
}

/// Size the records before agent metadata is read. Read admission follows once
/// the page and, where available, the agent's decoded read-row room are known.
pub fn layout(
    root: &root::Limits,
    forge: &forge::Limits,
    profile: &protocol::Limits,
) -> Result<protocol::Limits, Refusal> {
    let (limits, _) = layout_with_application(root, forge, profile)?;
    Ok(limits)
}

fn layout_with_application(
    root: &root::Limits,
    forge: &forge::Limits,
    profile: &protocol::Limits,
) -> Result<(protocol::Limits, protocol::sizes::Application), Refusal> {
    let arithmetic = Refusal::Map(protocol::sizes::SizeRefusal::Ceiling);
    let core = root::core_limits(root);
    let mut kv = settings_room(&core, profile.store).ok_or(arithmetic)?;
    let page_ceiling = kv.page.bytes;
    let transcript = root.loads.transcript_bytes;
    let ceiling = protocol::core_v6::CEILINGS.turn_record_transcript;
    if transcript > ceiling {
        return Err(Refusal::Transcript { bytes: transcript, ceiling });
    }
    let application = temper_protocol_store::application(forge, root.tasks.spec_bytes).ok_or(arithmetic)?;
    let sizes = match protocol::sizes::check_commits(
        &core,
        &application,
        &protocol::sizes::Commits { in_flight: root.journal.commits, writes: root.journal.writes },
        &kv,
        profile.orphan_erases,
    ) {
        Ok(sizes) => sizes,
        Err(why) => return Err(Refusal::Map(why)),
    };
    protocol::sizes::fill(&mut kv, &sizes).ok_or(arithmetic)?;
    kv.page.bytes = page_bytes(&core, transcript, sizes.key, sizes.value).ok_or(arithmetic)?;
    kv.record = kv.record.min(kv.page.bytes);
    if kv.page.bytes > page_ceiling {
        let frame = protocol::sizes::frame(&core, transcript).ok_or(arithmetic)?;
        return Err(Refusal::Page { transcript, frame, page: kv.page.bytes, ceiling: page_ceiling });
    }
    let limits = protocol::Limits {
        core,
        store: kv,
        secrets: kv,
        held: profile.held,
        commits: protocol::sizes::Commits { in_flight: root.journal.commits, writes: root.journal.writes },
        joins: profile.joins,
        queue: kv.queued,
        files: profile.files,
        reads: core.load_slots.checked_add(core.tasks.tasks).ok_or(arithmetic)?,
        fetch: profile.fetch,
        checkpoints: profile.checkpoints,
        orphan_erases: profile.orphan_erases,
    };
    Ok((limits, application))
}

// Settings carry a whole revision, including replaced values and model names.
// Their room follows the effective capacities (protocol/store-versions.md, 1).
fn settings_room(core: &jig_domain_core::Limits, mut kv: skein_kv::Limits) -> Option<skein_kv::Limits> {
    let value = protocol::sizes::settings_value(core)?;
    if value > kv.value {
        kv.value = value;
        kv.page.bytes = kv.page.bytes.max(kv.key.checked_add(value)?);
    }
    Some(kv)
}

// protocol/store-versions.md, 1; jig owns current full-frame sizing.
fn page_bytes(core: &jig_domain_core::Limits, transcript: u32, key: u32, value: u32) -> Option<u32> {
    Some(key.checked_add(value)?.max(protocol::sizes::frame(core, transcript)?))
}

const MASK: u64 = (1_u64 << 60) - 1;
#[must_use]
pub fn owns(token: Token) -> bool {
    crate::tokens::STORE.contains(&(token.raw() & !MASK))
}

#[cfg(test)]
mod sizing_tests {
    use super::{max_whole, page_bytes, protocol};
    use protocol::{checkpoints::CHUNK, host::max_read};

    #[test]
    fn the_display_table_lists_spoken_names_and_layouts_in_order() {
        let jig = jig_protocol_worker_wire::spoken(&[]);
        let application =
            temper_protocol_worker_wire::application(&temper_protocol_worker_wire::v1::CEILINGS, &[]).unwrap();
        let table = super::wires();
        let mut entries = table.iter();
        for spoken in jig.iter().chain(&application.spoken) {
            let entry = entries.next().expect("a display entry for each worker wire");
            assert_eq!((entry.name, entry.layout), (spoken.name, spoken.layout));
        }
        assert_eq!(entries.next(), None, "only worker wires are displayed");
    }

    #[test]
    fn the_kept_table_lists_frozen_versions_then_the_contract() {
        use temper_engine_smith::wire as contract;

        let jig = jig_protocol_worker_wire::spoken(&[]);
        let temper = temper_protocol_worker_wire::spoken(&[]);
        let mut kept = super::WIRES.iter();
        for spoken in jig.iter().chain([&temper]) {
            let entry = kept.next().expect("a kept version for each worker wire");
            assert_eq!((entry.name, entry.version), (spoken.name, u32::from(spoken.version)));
        }
        let entry = kept.next().expect("the host tools' contract follows the worker wires");
        assert_eq!((entry.name, entry.version), (contract::FAMILY, u32::from(contract::VERSION)));
        assert!(kept.next().is_none());
    }

    #[test]
    fn deployment_stock_keeps_the_snapshot_ceiling_for_both_maps() {
        // configuration/limit-settings.md, 3: the stock deployment cap, not a record bound.
        const CEILING: u64 = 16_777_216;
        let (jig, own) = crate::limits::store_base(None, temper_service_core::derived::STOCK).expect("stock base");
        let root = crate::limits::engine(&jig, &own).expect("stock engine limits");
        let limits = super::layout(&root, &root.forge, &jig.store).expect("stock store layout");
        assert_eq!((limits.store.snapshot_after, limits.secrets.snapshot_after), (CEILING, CEILING));
    }

    #[test]
    fn admission_carries_the_laid_out_limits_and_codec_view() {
        let (root, _, stock) = crate::tests::fixtures::store_limits();
        let mut custom = stock;
        custom.checkpoints.keep = 3;
        custom.store.page.rows = 32;
        for profile in [stock, custom] {
            let layout = super::layout(&root, &root.forge, &profile).unwrap();
            let checked = super::admit(&root, &root.forge, &profile, None).unwrap();
            assert_eq!(checked.limits(), &layout);
            assert_eq!(Some(*checked.codec()), layout.codec_view());
        }
    }

    #[test]
    fn admission_refuses_unrepresentable_store_limits_before_construction() {
        let (root, _, mut profile) = crate::tests::fixtures::store_limits();
        profile.files = 0;
        let layout = super::layout(&root, &root.forge, &profile).unwrap();
        assert!(super::check_read_page(&layout).is_some());
        protocol::sizes::whole(max_whole(&layout)).expect("manifest fits");
        assert_eq!(
            super::admit(&root, &root.forge, &profile, None),
            Err(super::Refusal::Map(protocol::sizes::SizeRefusal::Ceiling))
        );
        assert!(super::limits(&root, &root.forge, &profile).is_none());
    }

    #[test]
    fn checkpoint_retention_reaches_the_component() {
        let (application, _, mut profile) = crate::tests::fixtures::store_limits();
        profile.checkpoints.keep = 3;
        let limits = super::layout(&application, &application.forge, &profile).unwrap();
        assert_eq!(limits.checkpoints.keep, 3);
    }

    #[test]
    fn drivers_read_a_whole_page_in_every_admitted_store() {
        let (application, _, profile) = crate::tests::fixtures::store_limits();
        let checked = super::limits(&application, &application.forge, &profile).unwrap();
        let limits = checked.limits();
        assert!(max_read(limits) >= limits.store.page.bytes);
    }

    #[test]
    fn drivers_hold_the_whole_manifest_when_reads_are_smaller() {
        let (_, _, mut limits) = crate::tests::fixtures::store_limits();
        limits.core.resume_bytes = 16;
        limits.core.load_bytes = 8;
        // Synthetic read fields exercise the helper without constructing a KV store.
        for chunk in [32, CHUNK.checked_sub(1).unwrap()] {
            limits.store.chunk = chunk;
            assert_eq!(max_read(&limits), CHUNK);
            assert!(max_whole(&limits) >= protocol::sizes::MANIFEST_BYTES);
            assert!(max_whole(&limits) >= max_read(&limits));
        }
    }

    #[test]
    fn drivers_take_reads_whole_when_reads_are_larger() {
        let (_, _, mut limits) = crate::tests::fixtures::store_limits();
        // Above both the checkpoint copy chunk and the whole checkpoint record bound.
        let above = CHUNK.checked_mul(2).unwrap();
        for (chunk, resume, load) in [(above, 16, 8), (32, above, 8), (32, 16, u64::from(above))] {
            limits.store.chunk = chunk;
            limits.core.resume_bytes = resume;
            limits.core.load_bytes = load;
            assert_eq!(max_read(&limits), above);
            assert_eq!(max_whole(&limits), max_read(&limits));
        }
    }

    #[test]
    fn an_admitted_store_already_reads_the_whole_manifest() {
        let (application, _, profile) = crate::tests::fixtures::store_limits();
        let checked = super::limits(&application, &application.forge, &profile).unwrap();
        let limits = checked.limits();
        assert!(max_read(limits) >= protocol::sizes::MANIFEST_BYTES);
        assert_eq!(max_whole(limits), max_read(limits));
    }

    // The core refuses sign-ins at the root's fill mark; a store whose map budget is
    // under it refuses every growing commit first, and one whose mark is under the
    // budget refuses sign-ins while the map still has room.
    #[test]
    fn the_standard_store_holds_the_roots_fill_mark() {
        let jig = jig_protocol_config::stock();
        let (application, _, _) = crate::tests::fixtures::store_limits();
        let mark = temper_engine_domain::core_limits(&application).fill_mark;
        assert_eq!(mark, jig.core.fill_mark);
        let checked = super::limits(&application, &application.forge, &jig.store).unwrap();
        let limits = checked.limits();
        assert!(limits.store.budget >= mark);
    }

    #[test]
    fn typed_secret_rows_fit_the_small_profiles_page() {
        // Secrets keys are the two owner bytes followed by a u64 number.
        const KEY_BYTES: u64 = 2 + 8;
        let (application, _, profile) = crate::tests::fixtures::store_limits();
        let checked = super::limits(&application, &application.forge, &profile).unwrap();
        let limits = checked.limits();
        let row = protocol::secrets_v1::encoded_bound(&protocol::secrets_v1::CEILINGS).unwrap();
        assert_eq!(row, 274_504);
        assert!(row <= u64::from(limits.secrets.value));
        assert!(row.checked_add(KEY_BYTES).unwrap() < u64::from(limits.secrets.page.bytes));
    }

    #[test]
    fn page_covers_map_or_full_current_frame() {
        let (_, core, _) = crate::tests::fixtures::store_limits();
        // Versioned TurnRecord: 52 bytes including Some(read), plus payload;
        // payload-log framing adds at most 17. No turn or frame buffer is allocated.
        assert_eq!(page_bytes(&core, 8, 3, 4), Some(77));
        assert_eq!(page_bytes(&core, 8, 80, 4), Some(84));
    }

    #[test]
    fn page_refuses_codec_excess_and_checked_overflow() {
        let (_, core, _) = crate::tests::fixtures::store_limits();
        let ceiling = jig_protocol_store::core_v6::CEILINGS.turn_record_transcript;
        assert_eq!(page_bytes(&core, ceiling, 3, 4), ceiling.checked_add(69));
        assert_eq!(page_bytes(&core, ceiling.checked_add(1).unwrap(), 3, 4), None);
        assert_eq!(page_bytes(&core, u32::MAX, 3, 4), None);
        assert_eq!(page_bytes(&core, 8, u32::MAX, 1), None);
    }
}
