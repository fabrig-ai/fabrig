//! temper's parts on jig's channel (protocol/channel.md, sections 3 to 6 and 8).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;

/// The current family schema text (skein/docs/design/data/codec/golden.md, section 1).
#[expect(clippy::disallowed_macros, reason = "the owner embeds its current schema text once")]
pub const SCHEMA: &str = include_str!("../schema/worker-wire-v1.schema");

#[rustfmt::skip]
mod generated {
    #[path = "worker_wire.rs"]
    pub mod v1;
}

pub use generated::v1;

use alloc::boxed::Box;
use skein_lib::Secret;
use v1::Record;

/// The result limit supplied by the layout when a peer lacks `JobSpec.result` (protocol/wires.md, 8).
pub const DEFAULT_JOB_RESULT_BYTES: u32 = 512;
/// The result a close job can return (domain/worker/jobs.md, 2).
pub const CLOSE_RESULT_BYTES: u32 = 8_192;
/// Finish's whole job envelope and typed answer (temper/docs/design/domain/worker/jobs.md, 1).
pub const FINISH_SPEC_BYTES: u32 = 4_096;
pub const FINISH_RESULT_BYTES: u32 = 8_192;
/// Land's whole job envelope and typed answer (temper/docs/design/domain/worker/jobs.md, kind 10).
pub const LAND_SPEC_BYTES: u32 = 16_384;
pub const LAND_RESULT_BYTES: u32 = 8_192;
pub const LAND_DEADLINE_SECONDS: u64 = 600;

/// The kind-10 request inside a commandless job envelope.
#[must_use]
pub fn decode_land_request(spec: &v1::JobSpec, limits: &v1::Limits) -> Option<v1::LandRequest> {
    if !spec.command.is_empty() {
        return None;
    }
    v1::LandRequest::decode(limits, &mut skein_lib::Reader::new(&spec.request)).ok()
}

/// The write job's whole spec envelope (temper/docs/design/domain/worker/jobs.md, 2).
pub const WRITE_SPEC_BYTES: u32 = 131_072;
/// The trial job's whole spec and typed result (temper/docs/design/domain/worker/jobs.md, 2).
pub const TRIAL_SPEC_BYTES: u32 = 65_536;
pub const TRIAL_RESULT_BYTES: u32 = 4_096;
/// The warm job's whole spec and typed result (temper/docs/design/domain/worker/jobs.md, kind 11).
pub const WARM_SPEC_BYTES: u32 = 4_096;
pub const WARM_RESULT_BYTES: u32 = 512;

/// The commandless envelope of a trial job; its pinned checkout travels in Items.
#[must_use]
pub fn trial_spec(request: &v1::TrialRequest, limits: &v1::Limits) -> Option<Box<[u8]>> {
    commandless_spec(request.encode(limits).ok()?, limits, TRIAL_SPEC_BYTES, TRIAL_RESULT_BYTES)
}

/// The commandless envelope of a warm job; the base's repository travels in Items.
#[must_use]
pub fn warm_spec(request: &v1::WarmRequest, limits: &v1::Limits) -> Option<Box<[u8]>> {
    commandless_spec(request.encode(limits).ok()?, limits, WARM_SPEC_BYTES, WARM_RESULT_BYTES)
}

fn commandless_spec(request: Box<[u8]>, limits: &v1::Limits, spec: u32, result: u32) -> Option<Box<[u8]>> {
    let bytes =
        v1::JobSpec { command: Box::new([]), request, refusal: false, result, outdated: false }.encode(limits).ok()?;
    if skein_lib::len_u64(bytes.len()) > u64::from(spec) {
        return None;
    }
    Some(bytes)
}

/// Decode exactly one bounded trial result.
#[must_use]
pub fn trial_result(bytes: &[u8], limits: &v1::Limits) -> Option<v1::TrialResult> {
    if skein_lib::len_u64(bytes.len()) > u64::from(TRIAL_RESULT_BYTES) {
        return None;
    }
    let mut reader = skein_lib::Reader::new(bytes);
    let record = v1::TrialResult::decode(limits, &mut reader).ok()?;
    if !reader.is_empty() {
        return None;
    }
    Some(record)
}

/// Domain bounds shared by both sides of the channel (protocol/channel.md,
/// section 8).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bounds {
    pub repositories: u32,
    pub name_bytes: u32,
    pub remote_bytes: u32,
    pub conflicts: u32,
    pub path_bytes: u32,
    pub token_bytes: u32,
    pub entries: u32,
    pub entry_token_bytes: u32,
    pub text_bytes: u32,
    pub reds: u32,
    pub red_key_bytes: u32,
}

/// Derive every schema limit from its domain bound, refusing past a ceiling.
#[must_use]
pub fn limits(bounds: &Bounds) -> Option<v1::Limits> {
    let report_keys = bounds.reds.saturating_add(v1::CEILINGS.reds_watch);
    let limits = v1::Limits {
        repository_name: bounds.name_bytes,
        merge_branch: bounds.name_bytes,
        replay_branch: bounds.name_bytes,
        target_branch: bounds.name_bytes,
        merged_branch: bounds.name_bytes,
        merged_heads: v1::CEILINGS.merged_heads,
        branch_branch: bounds.name_bytes,
        writable_push: bounds.name_bytes,
        prefixes_branches: v1::CEILINGS.prefixes_branches,
        prefixes_branches_item: bounds.name_bytes,
        writable_landing_some: bounds.name_bytes,
        repository_save_some: bounds.name_bytes,
        repository_remote: bounds.remote_bytes,
        repository_git_some: v1::CEILINGS.repository_git_some,
        items_repositories: bounds.repositories,
        files_item_received: v1::CEILINGS.files_item_received,
        files_item_to_hand: v1::CEILINGS.files_item_to_hand,
        files_item_waiting: v1::CEILINGS.files_item_waiting,
        waiting_file_name: v1::CEILINGS.waiting_file_name,
        documents_item_name: v1::CEILINGS.documents_item_name,
        documents_item_remote: bounds.remote_bytes,
        documents_item_git_some: v1::CEILINGS.documents_item_git_some,
        documents_item_reference: bounds.name_bytes,
        documents_item_destination_some: bounds.name_bytes,
        job_spec_command: v1::CEILINGS.job_spec_command,
        job_spec_request: v1::CEILINGS.job_spec_request,
        write_file_path: v1::CEILINGS.write_file_path,
        write_file_text: v1::CEILINGS.write_file_text,
        write_request_message: v1::CEILINGS.write_request_message,
        write_request_files: v1::CEILINGS.write_request_files,
        trial_request_source: v1::CEILINGS.trial_request_source,
        trial_request_ids: v1::CEILINGS.trial_request_ids,
        trial_request_ids_item: v1::CEILINGS.trial_request_ids_item,
        trial_failed_log: v1::CEILINGS.trial_failed_log,
        trial_unrun_words: v1::CEILINGS.trial_unrun_words,
        guide_repository: v1::CEILINGS.guide_repository,
        guide_commit: v1::CEILINGS.guide_commit,
        guide_path: v1::CEILINGS.guide_path,
        left_landed: bounds.repositories,
        left_replayed: bounds.repositories,
        guides_guides: bounds.repositories,
        saved_repositories: bounds.repositories,
        saved_unhanded: v1::CEILINGS.saved_unhanded,
        unhanded_name: v1::CEILINGS.unhanded_name,
        files_files: bounds.conflicts,
        files_files_item: bounds.path_bytes,
        diagnostic_output: v1::CEILINGS.diagnostic_output,
        token_token: bounds.token_bytes,
        entries_entries: bounds.entries,
        entry_token: bounds.entry_token_bytes,
        entry_account_login: bounds.text_bytes,
        identity_login: bounds.text_bytes,
        identity_name: bounds.text_bytes,
        identity_email: bounds.text_bytes,
        flake_key: v1::CEILINGS.flake_key,
        flake_log: v1::CEILINGS.flake_log,
        check_results_tree: v1::CEILINGS.check_results_tree,
        check_results_base_some: v1::CEILINGS.check_results_base_some,
        check_results_passed: report_keys.min(v1::CEILINGS.check_results_passed),
        check_results_failed: report_keys.min(v1::CEILINGS.check_results_failed),
        check_results_flakes: v1::CEILINGS.check_results_flakes,
        reds_reds: bounds.reds,
        red_key: bounds.red_key_bytes,
        red_head: v1::CEILINGS.red_head,
        admit_branch: bounds.name_bytes,
        admit_claims_lines: v1::CEILINGS.admit_claims_lines,
        admit_claims_reverts: v1::CEILINGS.admit_claims_reverts,
        claim_line_test_some: v1::CEILINGS.claim_line_test_some,
        check_offer_way_branch: bounds.name_bytes,
        check_offer_way_way_some: v1::CEILINGS.check_offer_way_way_some,
        admit_publication_branch: bounds.name_bytes,
        edited_document_name: v1::CEILINGS.edited_document_name,
        documents_change_files: v1::CEILINGS.documents_change_files,
        documents_change_patch: v1::CEILINGS.documents_change_patch,
        offer_facts_title: v1::CEILINGS.offer_facts_title,
        offer_facts_body: v1::CEILINGS.offer_facts_body,
        offer_facts_way_some: v1::CEILINGS.offer_facts_way_some,
        offer_facts_hook_some: v1::CEILINGS.offer_facts_hook_some,
        goal_name: v1::CEILINGS.goal_name,
        goal_title: v1::CEILINGS.goal_title,
        goal_after: v1::CEILINGS.goal_after,
        goal_after_item: v1::CEILINGS.goal_after_item,
        goal_words: v1::CEILINGS.goal_words,
        goals_goals: v1::CEILINGS.goals_goals,
        goals_fault_why: v1::CEILINGS.goals_fault_why,
        unadmitted_words: v1::CEILINGS.unadmitted_words,
        offered_way_some: v1::CEILINGS.offered_way_some,
        received_numbers: v1::CEILINGS.received_numbers,
        hand_piece_name: v1::CEILINGS.hand_piece_name,
        hand_piece_bytes: v1::CEILINGS.hand_piece_bytes,
        piece_bytes: v1::CEILINGS.piece_bytes,
        ..v1::CEILINGS
    };
    match v1::check_limits(&limits) {
        Ok(()) => Some(limits),
        Err(_) => None,
    }
}

/// Largest application parts as jig's worker wire sizes take them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Largest {
    pub items: u32,
    pub left: u32,
    pub saved: u32,
    pub resource: u32,
    pub grant: u32,
    pub ask: u32,
    pub answer: u32,
}

/// The generated worst cases, refused if a size does not fit a u32.
#[must_use]
pub fn largest(limits: &v1::Limits) -> Option<Largest> {
    Some(Largest {
        items: narrow(v1::Items::encoded_bound(limits)?)?,
        left: left_bound(limits)?,
        saved: narrow(v1::Saved::encoded_bound(limits)?)?,
        resource: narrow(v1::Preparation::encoded_bound(limits)?)?,
        grant: narrow(v1::Identity::encoded_bound(limits)?)?,
        // The worker sends at the schema ceilings. The engine must admit that
        // envelope on jig's channel before applying its own report decode bounds
        // (protocol/channel.md, 8; domain/forge/reds.md, 5.6).
        ask: narrow(v1::Ask::encoded_bound(&v1::CEILINGS)?)?,
        answer: narrow(v1::Answer::encoded_bound(limits)?)?,
    })
}

/// A replay report keeps whole paths up to the outer wire's frozen room.
pub const LEFT_BYTES: u32 = jig_protocol_worker_wire::v22::CEILINGS.work_left_some;

#[must_use]
pub fn left_bound(limits: &v1::Limits) -> Option<u32> {
    narrow(v1::Left::encoded_bound(limits)?.min(u64::from(LEFT_BYTES)))
}

fn narrow(bytes: u64) -> Option<u32> {
    u32::try_from(bytes).ok()
}

/// Encode Items into exactly its measured room.
#[must_use]
pub fn items(value: &v1::Items) -> Box<[u8]> {
    value.encode(&v1::CEILINGS).expect("application value within ceilings")
}

/// Encode Left into exactly its measured room.
#[must_use]
pub fn left(value: &v1::Left) -> Box<[u8]> {
    value.encode(&v1::CEILINGS).expect("application value within ceilings")
}

/// Encode a guide report into exactly its measured room.
#[must_use]
pub fn guides(value: &v1::Guides) -> Box<[u8]> {
    value.encode(&v1::CEILINGS).expect("application value within ceilings")
}

/// Encode Saved into exactly its measured room.
#[must_use]
pub fn saved(value: &v1::Saved) -> Box<[u8]> {
    value.encode(&v1::CEILINGS).expect("application value within ceilings")
}

/// Encode Preparation into exactly its measured room.
#[must_use]
pub fn preparation(value: &v1::Preparation) -> Box<[u8]> {
    value.encode(&v1::CEILINGS).expect("application value within ceilings")
}

/// Encode an Ask into exactly its measured room.
#[must_use]
pub fn ask(value: &v1::Ask) -> Box<[u8]> {
    value.encode(&v1::CEILINGS).expect("application value within ceilings")
}

/// Encode an Answer into exactly its measured room.
#[must_use]
pub fn answer(value: &v1::Answer) -> Box<[u8]> {
    value.encode(&v1::CEILINGS).expect("application value within ceilings")
}

/// Commit lengths admitted by the application (domain/forge/reds.md, 5.4 and 5.6).
#[must_use]
pub fn red_head(head: &[u8]) -> bool {
    head.len() == 20 || head.len() == 32
}

/// Encode an identity directly into a secret (protocol/channel.md, section 6).
#[must_use]
pub fn identity(value: &v1::Identity) -> Secret {
    Secret::new(value.encode(&v1::CEILINGS).expect("identity within ceilings"))
}

/// Encode the write job's request, also stored verbatim as the change parameter.
#[must_use]
pub fn encode_write_request(value: &v1::WriteRequest) -> Box<[u8]> {
    value.encode(&v1::CEILINGS).expect("write request within schema ceilings")
}

/// Decode exactly one write request, rejecting extra bytes.
#[must_use]
pub fn decode_write_request(bytes: &[u8]) -> Option<v1::WriteRequest> {
    let mut reader = skein_lib::Reader::new(bytes);
    let request = v1::WriteRequest::decode(&v1::CEILINGS, &mut reader).ok()?;
    if reader.is_empty() { Some(request) } else { None }
}

/// Encode the standalone publication receipt (temper/docs/design/domain/forge/change/written.md, 4).
#[must_use]
pub fn encode_publish_ways_result(value: &v1::PublishWaysResult) -> Box<[u8]> {
    value.encode(&v1::CEILINGS).expect("fixed publication receipt")
}

/// Decode exactly one standalone publication receipt.
#[must_use]
pub fn decode_publish_ways_result(bytes: &[u8]) -> Option<v1::PublishWaysResult> {
    let mut reader = skein_lib::Reader::new(bytes);
    let value = v1::PublishWaysResult::decode(&v1::CEILINGS, &mut reader).ok()?;
    if reader.is_empty() { Some(value) } else { None }
}

/// Encode a write request as the change's UTF-8 parameter (temper/docs/design/domain/forge/change/written.md, 4.1).
#[must_use]
pub fn encode_written_parameter(value: &v1::WriteRequest) -> Box<[u8]> {
    use skein_lib::{
        Writer,
        base64::{self, Alphabet},
    };
    let bytes = encode_write_request(value);
    let size = u32::try_from(bytes.len()).expect("bounded write request");
    let length = base64::encoded_len(Alphabet::Standard, size).expect("bounded parameter text");
    let mut text = Writer::new(skein_lib::usize_of(length));
    base64::encode(Alphabet::Standard, &bytes, &mut text).expect("measured base64 length");
    text.finish()
}

/// Recover the exact worker request from parameter 24, checking its layout and bound.
#[must_use]
pub fn decode_written_parameter(text: &[u8]) -> Option<Box<[u8]>> {
    use skein_lib::base64::{self, Alphabet};
    let bytes = base64::decode(Alphabet::Standard, text, WRITE_SPEC_BYTES).ok()?;
    let _request = decode_write_request(&bytes)?;
    Some(bytes)
}

/// Check configuration's login and author rules (protocol/channel.md, section 6).
#[must_use]
pub fn valid(identity: &v1::Identity) -> bool {
    for byte in &identity.login {
        if *byte == b':' || byte.is_ascii_control() {
            return false;
        }
    }
    author(&identity.name) && author(&identity.email)
}

fn author(text: &[u8]) -> bool {
    if text.is_empty() {
        return false;
    }
    for byte in text {
        if *byte == 0 || *byte == b'\n' || *byte == b'<' || *byte == b'>' {
            return false;
        }
    }
    true
}

mod application;
pub use application::{application, convert, spoken};

#[cfg(test)]
mod tests;

/// This crate's spoken family and layout (temper/docs/design/protocol/wires.md, 3.1).
pub mod wire {
    /// The family named by the current schema's header.
    pub const FAMILY: &str = "temper-worker-wire";

    /// The version named by the current schema's header.
    pub const VERSION: u16 = crate::v1::VERSION;

    /// The embedded current schema text.
    pub const TEXT: &str = crate::SCHEMA;

    /// The current schema's family fingerprint.
    #[must_use]
    pub fn layout(prepared: &[skein_codec::schema::Schema]) -> [u8; 32] {
        if let Some(schema) = skein_codec::schema::prepared(prepared, TEXT.as_bytes()) {
            return schema.family_fingerprint().digest();
        }
        skein_codec::schema::parse(TEXT.as_bytes())
            .expect("the embedded current schema is valid")
            .family_fingerprint()
            .digest()
    }

    #[cfg(test)]
    mod tests {
        use super::{FAMILY, TEXT, VERSION, layout};

        #[test]
        fn identity_tracks_schema() {
            let schema = skein_codec::schema::parse(TEXT.as_bytes()).expect("current schema");
            assert_eq!(FAMILY.as_bytes(), schema.spelled(schema.family()));
            assert_eq!(VERSION, schema.version());
            assert_eq!(VERSION, 12);
            assert_eq!(layout(&[]), schema.fingerprints().family().digest());
            let prepared = skein_codec::schema::prepare(&[TEXT]);
            assert_eq!(layout(&prepared), schema.fingerprints().family().digest());

            let changed = TEXT.replacen("tag: u64", "tag: u32", 1);
            assert_ne!(changed, TEXT, "the mutation changes a field's type");
            let changed = skein_codec::schema::parse(changed.as_bytes()).expect("changed schema");
            assert_ne!(layout(&[]), changed.fingerprints().family().digest());
        }
    }
}
