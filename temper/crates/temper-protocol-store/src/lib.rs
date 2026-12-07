//! Temper's ordered families under jig's application tag (protocol/store.md).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
use skein_codec::Record;
extern crate alloc;

pub mod converters;

/// Generated store translations (skein/docs/design/data/codec/maps.md, 4).
#[rustfmt::skip]
pub mod generated {
    pub mod store;
}
mod lowering;
mod owner_set;
pub use owner_set::{OWNER_SET, introduced_branch_writes};

use alloc::boxed::Box;
pub mod jobs;
pub mod keys;
pub use keys::KEYSPACES;
pub mod records;
pub use temper_protocol_store_codec::v25;
#[cfg(test)]
mod tests;

/// One version for every durable family (protocol/store-versions.md, section 1).
pub const STORE_VERSION: u32 = {
    let [high, low] = v25::VERSION.to_be_bytes();
    u32::from_be_bytes([0, 0, high, low])
};

/// The least of the five tier landings ceilings (protocol/store-versions.md, section 1).
#[must_use]
pub fn tier_landings_ceiling() -> u32 {
    v25::CEILINGS
        .tier_row_pending
        .min(v25::CEILINGS.tier_run_landings)
        .min(v25::CEILINGS.tier_finding_blamed)
        .min(v25::CEILINGS.tier_probe_waiting)
        .min(v25::CEILINGS.tier_posting_landings)
}

/// The least failing-test and flake id ceiling (protocol/store-versions.md, section 1).
#[must_use]
pub fn test_id_ceiling() -> u32 {
    v25::CEILINGS.failing_test_test_id.min(v25::CEILINGS.tier_flake_test)
}

/// The most `forge.changes` the tier rows hold at two landings per change plus one.
#[must_use]
pub fn forge_changes_bound() -> Option<u32> {
    tier_landings_ceiling().checked_sub(1)?.checked_div(2)
}

/// Largest encodings under the forge's and task spec's bounds, before jig's key tag.
#[must_use]
pub fn application(
    limits: &temper_engine_domain_forge_vocabulary::Limits,
    change_words: u32,
) -> Option<jig_protocol_store::sizes::Application> {
    let bounds = bounds(limits, change_words)?;
    Some(jig_protocol_store::sizes::Application {
        version: STORE_VERSION,
        key: keys::largest(limits)?,
        value: u32::try_from(v25::Row::encoded_bound(bounds.limits())?).ok()?,
    })
}

/// A malformed row, which the routing reports before stopping the engine.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Undecodable {
    Malformed,
    Lowered(jig_protocol_store::codec::Lowered),
    /// The setting's identity survives refusal of a retired stored value.
    Setting(temper_engine_domain_forge_vocabulary::settings::SettingKey),
}

/// Schema limits checked once alongside the forge's key bounds.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Bounds {
    // Keep schema limits out of the store's by-value construction frames.
    limits: Box<v25::Limits>,
    forge: temper_engine_domain_forge_vocabulary::Limits,
    change_words: u32,
    stock: Option<Box<lowering::Stock>>,
}
impl Bounds {
    /// Raise the runtime codec bounds, retaining the opening stock and format.
    pub fn raise(&mut self, forge: &temper_engine_domain_forge_vocabulary::Limits) {
        // Operation-start caps do not size the codec.
        let forge = forge.with_live_from(&self.forge);
        let mut raised = self.forge;
        assert!(
            forge.tasks >= raised.tasks
                && forge.holds >= raised.holds
                && forge.entries >= raised.entries
                && forge.client.entries >= raised.client.entries,
            "runtime codec bounds only rise"
        );
        raised.tasks = forge.tasks;
        raised.holds = forge.holds;
        raised.entries = forge.entries;
        raised.client.entries = forge.client.entries;
        assert_eq!(raised, forge, "other codec bounds wait for the next start");
        let next = bounds(&forge, self.change_words).expect("accepted limits fit compile-time codec ceilings");
        self.limits = next.limits;
        self.forge = forge;
    }
    /// Retain the opening stock to classify a refused runtime row, without
    /// changing either the configured decoder or the durable format.
    #[must_use]
    pub fn with_stock(mut self, stock: &Self) -> Self {
        self.stock = Some(Box::new(lowering::Stock { forge: stock.forge, change_words: stock.change_words }));
        self
    }
    /// The generated decoder's limits.
    #[must_use]
    pub const fn limits(&self) -> &v25::Limits {
        &self.limits
    }
    /// The domain limits for names and key decoding.
    #[must_use]
    pub const fn forge(&self) -> &temper_engine_domain_forge_vocabulary::Limits {
        &self.forge
    }
}

/// Make schema bounds from the forge and task spec bytes, refusing any ceiling overflow.
#[must_use]
pub fn bounds(forge: &temper_engine_domain_forge_vocabulary::Limits, change_words: u32) -> Option<Bounds> {
    let limits = v25::Limits {
        closer_selections: forge.tasks,
        closing_acceptance_set: forge.findings_per_project,
        closing_acceptance_left: forge.findings_per_project,
        closing_relay_waiting: u32::try_from(temper_engine_domain_forge_closer::relay::OPEN_STEPS).ok()?,
        closing_question_words: forge.client.op_bytes.max(change_words),
        closing_asked_answer_some: forge.client.op_bytes.max(change_words),
        // A change's notices/accounts fit 512 bytes; `Change ` + u64 + `: ` adds 29.
        closing_message_words: jig_domain_core_vocabulary::tasks::HOLD_ACCOUNT_BYTES.checked_add(29)?,
        effect_account_words: temper_engine_domain_forge_vocabulary::EFFECT_ACCOUNT_BYTES,
        // Explicit titles fit the forge; the body retains the task words.
        milestone_row_name: 256,
        change_cold_title: 256,
        change_cold_body: change_words,
        change_cold_report: forge.client.op_bytes,
        follow_question_words: forge.client.op_bytes.max(change_words),
        follow_question_answer_some: forge.client.op_bytes.max(change_words),
        change_failure_line: change_words,
        held_answer: forge.client.op_bytes,
        answered_answer: forge.client.op_bytes,
        amended_reason: forge.client.op_bytes,
        open_words: forge.client.op_bytes,
        waiting_words: forge.client.op_bytes,
        dispatch_input_name: 255,
        dispatch_input_value: forge.client.op_bytes,
        dispatch_write_workflow: 255,
        dispatch_write_branch: forge.name_bytes,
        adopted_workflows: u32::try_from(temper_engine_domain_forge_vocabulary::WORKFLOWS).ok()?,
        adopted_workflows_item: u32::try_from(temper_engine_domain_forge_vocabulary::WORKFLOW_BYTES).ok()?,
        dispatch_write_inputs: u32::try_from(skein_forge::api::INPUTS).ok()?,
        set_status_description: 140,
        set_status_link: 2048,
        create_issue_key: forge.client.op_bytes,
        create_issue_title: forge.client.op_bytes,
        create_issue_body: forge.client.op_bytes,
        open_pull_title: forge.client.op_bytes,
        open_pull_body: forge.client.op_bytes,
        open_pull_head: forge.client.op_bytes,
        open_pull_base: forge.client.op_bytes,
        release_row_comment_some: forge.client.op_bytes,
        post_key: forge.client.op_bytes,
        post_body: forge.client.op_bytes,
        post_review_key: forge.client.op_bytes,
        post_review_body: forge.client.op_bytes,
        edit_title_some: forge.client.op_bytes,
        edit_body_some: forge.client.op_bytes,
        set_reviewers_reviewers: forge.client.rows.min(forge.client.op_bytes.checked_div(8)?),
        set_status_context: forge.client.op_bytes,
        create_branch_branch: forge.client.op_bytes,
        delete_branch_branch: forge.client.op_bytes,
        merge_condition_base: forge.client.op_bytes,
        segment_name: forge.name_bytes,
        segments_segments: forge.name_bytes.checked_mul(8)?,
        protection_branch: forge.client.answer_bytes,
        protection_contexts: forge.client.answer_bytes.checked_add(forge.client.rows.checked_mul(8)?)?,
        settings_default_branch: forge.client.answer_bytes,
        permission_value_login: forge.name_bytes,
        adopted_host: forge.name_bytes,
        adopted_landing: forge.name_bytes,
        adopted_owner: forge.name_bytes,
        adopted_name: forge.name_bytes,
        adopted_prefix: forge.name_bytes,
        adopted_checks: forge.change_policy.gates,
        adopted_contexts: forge.judge_projects,
        retargeted_before: forge.name_bytes,
        retargeted_after: forge.name_bytes,
        names_resources: forge.resources_per_task,
        hold_design_writers: forge.holds,
        red_key: forge.red_key_bytes,
        red_head: 32,
        red_why: 256,
        landings_topic_branch: forge.name_bytes,
        subscriber_goal_tasks_some: forge.issue_policy.plan_items,
        subscriber_paths: forge.paths_per_subscription,
        subscriber_paths_item: forge.name_bytes,
        ..records::limits(forge)?
    };
    v25::check_limits(&limits).ok()?;
    Some(Bounds { limits: Box::new(limits), forge: *forge, change_words, stock: None })
}

/// Restart families below byte 128, relative to jig's application tag.
#[must_use]
pub fn interval() -> skein_kv::Range {
    skein_kv::Range { start: Box::new([]), end: Some(Box::new([128])) }
}
