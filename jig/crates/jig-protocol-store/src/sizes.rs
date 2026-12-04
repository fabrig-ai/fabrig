//! Checked store admission bounds (protocol/store/records.md, 4, and protocol/store/commits.md, 1, and protocol/store/README.md, 8).
use crate::tasks_v13::Record as _;
use crate::{accounts_v2, codec, component_v3, core_v6, notes_v1, openings_v3, people_v17, settings_v3, tasks_v13};
use jig_domain_core_vocabulary as core;

/// Decoded byte allowance for a two-row restart page (protocol/store/loads.md, 2).
/// Application rows count untagged keys and values; jig rows and joined
/// census owners count their encoded values, each within this row bound.
#[must_use]
pub fn restore_bytes(limits: &crate::Limits) -> Option<u64> {
    u64::from(limits.store.key).checked_add(u64::from(limits.store.value))?.checked_mul(2)
}

/// Largest current full turn frame for the admitted transcript byte bound,
/// including metadata and either framing (protocol/store/logs.md, 5; transcripts.md, 1 and 6).
/// Reject an out-of-codec bound or arithmetic overflow; never clamp it.
#[must_use]
pub fn frame(domain: &core::Limits, transcript_bytes: u32) -> Option<u32> {
    let mut limits = codec::limits(domain)?.core;
    if transcript_bytes > limits.turn_record_transcript {
        return None;
    }
    limits.turn_record_transcript = transcript_bytes;
    let body = u32::try_from(core_v6::TurnRecord::encoded_bound(&limits)?).ok()?;
    body.checked_add(17) // skein-kv's uncompressed payload-log framing (skein's data/kv.md, 6.1)
}

/// Settings history with replaced values, framing and the model-name table,
/// or a whole project charter set (protocol/store/records.md, 4;
/// jig/docs/design/domain/engine/project-charters.md, 6 and 8).
#[must_use]
pub fn settings_value(domain: &core::Limits) -> Option<u32> {
    let history =
        core::settings::revision_bound(domain)?.checked_add(16)?.checked_add(
            u64::from(jig_domain_core_vocabulary::tasks::MODELS)
                .checked_mul(u64::from(core::MODEL_NAME_BYTES).checked_add(4)?.checked_add(4)?.checked_add(
                    u64::from(core::EFFORTS).checked_mul(u64::from(core::EFFORT_BYTES).checked_add(4)?)?,
                )?)?
                .checked_add(4)?,
        )?;
    u32::try_from(history.max(project_charter_value(domain)?)).ok()
}

fn project_charter_value(domain: &core::Limits) -> Option<u64> {
    // Instructions and all part text share one run-bytes allowance. Add the
    // wire framing separately rather than charging the text once per part.
    let name_bytes = u64::from(jig_domain_core_vocabulary::people::settings::NAME_BYTES).checked_mul(2)?;
    let parts = u64::from(domain.tasks.charter_parts).checked_mul(settings_v3::CharterPart::ENCODED_AT_ZERO)?;
    let charter = settings_v3::ProjectCharter::ENCODED_AT_ZERO
        .checked_add(name_bytes)?
        .checked_add(parts)?
        .checked_add(u64::from(domain.run_bytes))?;
    settings_v3::ProjectCharters::ENCODED_AT_ZERO
        .checked_add(u64::from(core::settings::project_charters::SOURCE_BYTES))?
        .checked_add(u64::from(domain.tasks.charters).checked_mul(charter)?)
}

/// Largest whole manifest: 88 fixed bytes, plus a length and two counts
/// beside each family's name (protocol/store/README.md, 2, and protocol/store/opening-owners.md, 1, and protocol/store/README.md, 8).
pub const MANIFEST_BYTES: u32 = {
    let family = 20_u32.checked_add(component_v3::CEILINGS.count_family).expect("manifest family fits u32");
    let counts = component_v3::CEILINGS.manifest_counts.checked_mul(family).expect("manifest counts fit u32");
    88_u32.checked_add(counts).expect("manifest fits u32")
};

/// The application's largest encodings, before the component's key tag.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Application {
    pub version: u32,
    pub key: u32,
    pub value: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sizes {
    pub key: u32,
    pub value: u32,
    pub ops: u32,
    pub commit: u32,
}

/// What the KV limits take from checked sizes (protocol/store/records.md, 4).
/// The page's bytes and the snapshot ceiling are the owner's.
#[must_use]
pub fn fill(kv: &mut skein_kv::Limits, sizes: &Sizes) -> Option<()> {
    kv.key = sizes.key;
    kv.value = sizes.value;
    kv.ops = sizes.ops;
    kv.commit = sizes.commit;
    kv.queued_bytes = u64::from(sizes.commit).checked_mul(u64::from(kv.queued))?;
    kv.segment = u64::from(sizes.commit).checked_mul(2)?;
    kv.chunk = skein_kv::chunk_bytes(sizes.key, sizes.value)?;
    Some(())
}

/// The store's commit edge (protocol/store/records.md, 4): commits it queues at
/// once and writes in one commit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Commits {
    pub in_flight: u32,
    pub writes: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SizeRefusal {
    Key { needs: u32, has: u32 },
    Value { needs: u32, has: u32 },
    Ops { needs: u32, has: u32 },
    Commit { needs: u32, has: u32 },
    Page { needs: u32, has: u32 },
    Queue { needs: u32, has: u32 },
    QueuedBytes { needs: u64, has: u64 },
    Whole { needs: u32, has: u32 },
    Ceiling,
}

/// Refuse a file driver's whole-file bound below the manifest's worst case
/// (protocol/store/README.md, 8). The shell uses this bound to make its drivers.
pub fn whole(bound: u32) -> Result<(), SizeRefusal> {
    if bound < MANIFEST_BYTES {
        return Err(SizeRefusal::Whole { needs: MANIFEST_BYTES, has: bound });
    }
    Ok(())
}

/// Whether upgrade planning or execution owns the current step's retained state
/// (protocol/store/opening.md, 2, and protocol/store/README.md, 8). Observers sample both sides of a call
/// so its entry and exit transitions are priced as part of the upgrade too.
#[must_use]
pub fn is_upgrading(store: &crate::Store) -> bool {
    store.directory.upgrade_levels.is_some() || crate::directory::upgrading(store).is_some()
}

pub fn check_commits(
    domain: &core::Limits,
    application: &Application,
    commits: &Commits,
    store: &skein_kv::Limits,
    orphan_erases: u32,
) -> Result<Sizes, SizeRefusal> {
    let limits = codec::limits(domain).ok_or(SizeRefusal::Ceiling)?;
    check_commits_with_codec(domain, &limits, application, *commits, store, orphan_erases)
}

pub(crate) fn check_commits_with_codec(
    domain: &core::Limits,
    limits: &codec::View,
    application: &Application,
    commits: Commits,
    store: &skein_kv::Limits,
    orphan_erases: u32,
) -> Result<Sizes, SizeRefusal> {
    let sizes =
        largest(domain, limits, application, commits, orphan_erases, store.budget).ok_or(SizeRefusal::Ceiling)?;
    if sizes.key > store.key {
        return Err(SizeRefusal::Key { needs: sizes.key, has: store.key });
    }
    if sizes.value > store.value {
        return Err(SizeRefusal::Value { needs: sizes.value, has: store.value });
    }
    if sizes.ops > store.ops {
        return Err(SizeRefusal::Ops { needs: sizes.ops, has: store.ops });
    }
    if sizes.commit > store.commit {
        return Err(SizeRefusal::Commit { needs: sizes.commit, has: store.commit });
    }
    // skein-kv pages count the row's key and value payloads.
    let page = sizes.key.checked_add(sizes.value).ok_or(SizeRefusal::Ceiling)?;
    if page > store.page.bytes {
        return Err(SizeRefusal::Page { needs: page, has: store.page.bytes });
    }
    if commits.in_flight > store.queued {
        return Err(SizeRefusal::Queue { needs: commits.in_flight, has: store.queued });
    }
    let queued = u64::from(commits.in_flight).checked_mul(u64::from(sizes.commit)).ok_or(SizeRefusal::Ceiling)?;
    if queued > store.queued_bytes {
        return Err(SizeRefusal::QueuedBytes { needs: queued, has: store.queued_bytes });
    }
    Ok(sizes)
}

fn largest(
    domain: &core::Limits,
    limits: &codec::View,
    application: &Application,
    commits: Commits,
    orphan_erases: u32,
    budget: u64,
) -> Option<Sizes> {
    // A resources line has 32 fixed bytes, three per empty segment, and at
    // most two per payload byte (escaped zero). Notes bounds both count and sum.
    // The largest fixed key is a tasks update: tags plus five widened numbers.
    let key = domain
        .notes
        .pattern_bytes
        .checked_mul(5)?
        .checked_add(32)?
        .max(44)
        .max(application.key.checked_add(1)?)
        .max(openings_v3::CEILINGS.worker_opening_worker.checked_mul(2)?.checked_add(4)?);
    // Tasks price additions and kept lines at dependencies, circle holds at circle;
    // people prices the same refusal names through codec::limits (protocol/store/records.md, 1).
    // Transcript bodies are frames in files; this sizes map values only.
    let mut map_core = limits.core;
    map_core.turn_record_transcript = 0;
    let tasks = codec::tasks::admitted_limits(&limits.tasks);
    let value = u32::try_from(
        core_v6::Row::encoded_bound(&map_core)?
            .max(tasks_v13::Row::encoded_bound(&tasks)?)
            .max(people_v17::Row::encoded_bound(&limits.people)?)
            .max(notes_v1::Row::encoded_bound(&limits.notes)?)
            .max(openings_v3::encoded_bound(&openings_v3::CEILINGS)?)
            .max(component_v3::encoded_bound(&component_v3::CEILINGS)?)
            .max(accounts_v2::encoded_bound(&accounts_v2::CEILINGS)?)
            .max(u64::from(settings_value(domain)?))
            .max(u64::from(application.value)),
    )
    .ok()?;
    // A turn append can put two places; a transcript drop can erase one place and drop two logs.
    // The first commit also inserts Format, Floor and the installation's identifier.
    // Each put uses skein-kv’s exported operation and frame sizes.
    let ops = crate::commits::most_ops(commits.writes, orphan_erases)?;
    let commit = u32::try_from(
        budget
            .checked_add(u64::from(skein_kv::put_bytes(key, 0)?).checked_mul(u64::from(ops))?)?
            .checked_add(u64::from(skein_kv::FRAME_BYTES))?,
    )
    .ok()?;
    Some(Sizes { key, value, ops, commit })
}
