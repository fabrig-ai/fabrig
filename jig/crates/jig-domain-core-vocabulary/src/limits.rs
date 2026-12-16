//! Limit validity and per-value policy and settings carriers for the core
//! (`domain/engine/decisions.md`, section 1.6, and `domain/engine/briefs.md`, section 2, and `domain/engine/settings.md`, section 9; programming-model.md, 6.3).

use alloc::boxed::Box;
use core::mem::size_of;
use jig_domain_accounts as accounts;
use jig_domain_authority as authority;
use jig_domain_brief as brief;
use jig_domain_fleet as fleet;
use jig_domain_link::{Membership, Problem};
use jig_domain_notes as notes;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_domain_views as views;
use skein_lib::{List, length::len_u64};

use crate::Limits;

/// Maximum bytes in a charter document's path (domain/engine/settings.md, 9).
pub const DOCUMENT_PATH_BYTES: u32 = 256;
/// Maximum bytes in a charter document's heading (domain/engine/settings.md, 9).
pub const DOCUMENT_HEADING_BYTES: u32 = 80;
/// The most sections the core plans of its own (domain/engine/briefs.md, section 1, and domain/engine/settings.md, section 9).
pub const CORE_SECTIONS: u32 = 8;
pub use jig_domain_contract::parts::DOCUMENT_PRIORITY;

/// Whether a brief's sections hold the core's own most and a charter's documents
/// (domain/engine/settings.md, 9).
#[must_use]
pub fn brief_holds_documents(sections: u32, charter_documents: u32) -> bool {
    match CORE_SECTIONS.checked_add(charter_documents) {
        Some(needed) => sections >= needed,
        None => false,
    }
}

/// The bytes a charter owns beyond its struct: its policy's, as `policy_owned_bytes`,
/// its parts' as `parts_owned_bytes`, and its documents' structs, name segments, paths
/// and headings (jig/docs/design/domain/tasks/messages.md, 6; domain/engine/settings.md, 9).
#[must_use]
pub fn charter_owned_bytes(charter: &crate::Charter) -> Option<u64> {
    let mut bytes = policy_owned_bytes(&charter.policy)?
        .checked_add(parts_owned_bytes(&charter.parts)?)?
        .checked_add(sizeof(charter.documents.len())?.checked_mul(sizeof(size_of::<crate::Document>())?)?)?;
    for document in &charter.documents {
        bytes = bytes
            .checked_add(sizeof(document.name.segments.len())?.checked_mul(sizeof(size_of::<Box<[u8]>>())?)?)?
            .checked_add(sizeof(document.path.len())?)?;
        for segment in &document.name.segments {
            bytes = bytes.checked_add(sizeof(segment.len())?)?;
        }
        if let Some(heading) = &document.heading {
            bytes = bytes.checked_add(sizeof(heading.len())?)?;
        }
    }
    Some(bytes)
}

/// Deep owned allocations of an overlay, excluding its struct (domain/engine/overlays.md, 7).
#[must_use]
pub fn overlay_owned_bytes(overlay: &crate::settings::Overlay) -> Option<u64> {
    let mut bytes = len_u64(overlay.instructions.len()).checked_add(parts_owned_bytes(&overlay.parts)?)?;
    if let Some(model) = &overlay.model {
        bytes = bytes.checked_add(model_owned_bytes(model)?)?;
    }
    if let Some(models) = &overlay.alternatives {
        bytes = bytes.checked_add(sizeof(models.len())?.checked_mul(sizeof(size_of::<crate::Model>())?)?)?;
        for model in models {
            bytes = bytes.checked_add(model_owned_bytes(model)?)?;
        }
    }
    if let Some(Some(models)) = &overlay.subagents {
        bytes = bytes.checked_add(models_owned_bytes(models)?)?;
    }
    if let Some(Some(later)) = &overlay.later {
        bytes = bytes.checked_add(sizeof(size_of::<crate::CharterLater>())?)?;
        bytes = bytes.checked_add(model_owned_bytes(&later.model)?)?;
        bytes = bytes.checked_add(models_owned_bytes(&later.alternatives)?)?;
        if let Some(models) = &later.subagents {
            bytes = bytes.checked_add(models_owned_bytes(models)?)?;
        }
    }
    if let Some(documents) = &overlay.documents {
        bytes = bytes.checked_add(sizeof(documents.len())?.checked_mul(sizeof(size_of::<crate::Document>())?)?)?;
        for document in documents {
            bytes = bytes
                .checked_add(sizeof(document.name.segments.len())?.checked_mul(sizeof(size_of::<Box<[u8]>>())?)?)?
                .checked_add(sizeof(document.path.len())?)?;
            for segment in &document.name.segments {
                bytes = bytes.checked_add(sizeof(segment.len())?)?;
            }
            if let Some(heading) = &document.heading {
                bytes = bytes.checked_add(sizeof(heading.len())?)?;
            }
        }
    }
    Some(bytes)
}

pub use jig_domain_contract::settings::parts_owned_bytes;

// A held authority policy is priced by its people snapshot's `policy_bytes`, which counts the
// people mirrors' sizes; each mirror is at least as large as the authority type it copies.
const _: () = assert!(
    size_of::<authority::Role>() <= size_of::<people::PolicyRole>(),
    "people's PolicyRole prices authority's Role"
);
const _: () = assert!(
    size_of::<authority::Authority>() <= size_of::<people::Authority>(),
    "people's Authority prices authority's Authority"
);
const _: () =
    assert!(size_of::<authority::Grant>() <= size_of::<people::Grant>(), "people's Grant prices authority's Grant");
const _: () = assert!(
    size_of::<authority::ResourceScope>() <= size_of::<people::ResourceScope>(),
    "people's ResourceScope prices authority's ResourceScope"
);
const _: () = assert!(
    size_of::<authority::Executor>() <= size_of::<people::Executor>(),
    "people's Executor prices authority's Executor"
);
const _: () = assert!(
    size_of::<authority::Requirement>() <= size_of::<people::Requirement>(),
    "people's Requirement prices authority's Requirement"
);

/// The bytes a run's policy from `policy`, a charter's, owns whatever its task's LLM choice: its
/// models, and its largest once more for a main model its sub-agents name again, each with its
/// longest declared effort chosen (domain/engine/executors.md, 1).
#[must_use]
pub fn policy_owned_bytes(policy: &crate::RunPolicy) -> Option<u64> {
    PolicyBytes::policy(policy)?.total()
}

/// Count every list of the stored policy, including room for the run's main
/// model when its sub-agents name it again (domain/engine/settings-catalogue.md, 1).
#[derive(Clone, Copy)]
pub(crate) struct PolicyBytes {
    bytes: u64,
    largest: u64,
}

impl PolicyBytes {
    fn new(instructions: &[u8]) -> Option<Self> {
        // The stored policy bound prices the first phase's fixed fields,
        // and prices each optional phase member only where it has a value.
        let fixed = sizeof(size_of::<crate::RunPolicy>())?
            .checked_sub(sizeof(size_of::<Option<Box<[crate::Model]>>>())?)?
            .checked_sub(sizeof(size_of::<Option<Box<crate::CharterLater>>>())?)?;
        Some(Self { bytes: fixed.checked_add(len_u64(instructions.len()))?, largest: 0 })
    }

    pub(crate) fn policy(policy: &crate::RunPolicy) -> Option<Self> {
        let mut size = Self::new(&policy.instructions)?;
        size.bytes = size.bytes.checked_add(sizeof(size_of::<crate::Model>())?)?;
        size = size.with_model(&policy.model, false)?;
        size = size.with_list(&policy.alternatives)?;
        if let Some(models) = &policy.subagents {
            size = size.with_subagents(models)?;
        }
        if let Some(later) = &policy.later {
            size = size.with_later(later)?;
        }
        Some(size)
    }

    fn with_subagents(mut self, models: &[crate::Model]) -> Option<Self> {
        self.bytes = self.bytes.checked_add(sizeof(size_of::<Box<[crate::Model]>>())?)?;
        self.with_list(models)
    }

    fn with_later(mut self, later: &crate::CharterLater) -> Option<Self> {
        self.bytes = self
            .bytes
            .checked_add(sizeof(size_of::<Box<crate::CharterLater>>())?)?
            .checked_add(sizeof(size_of::<crate::CharterLater>())?)?;
        self.with_model(&later.model, false)?
            .with_list(&later.alternatives)?
            .with_list(later.subagents.as_deref().unwrap_or(&[]))
    }

    fn with_list(mut self, models: &[crate::Model]) -> Option<Self> {
        for model in models {
            self = self.with_model(model, true)?;
        }
        Some(self)
    }

    pub(crate) fn with_model(self, model: &crate::Model, in_list: bool) -> Option<Self> {
        let owned = model_owned_bytes(model)?;
        let mut bytes = self.bytes.checked_add(owned)?;
        if in_list {
            bytes = bytes.checked_add(sizeof(size_of::<crate::Model>())?)?;
        }
        Some(Self { bytes, largest: self.largest.max(owned) })
    }

    pub(crate) fn total(self) -> Option<u64> {
        self.bytes.checked_add(self.largest)
    }
}

/// Stored overlay policy and parts, bounded as a charter's (domain/engine/overlays.md, 7).
#[must_use]
pub fn overlay_policy_bytes(overlay: &crate::settings::Overlay) -> Option<u64> {
    let mut size = PolicyBytes::new(&overlay.instructions)?;
    if let Some(model) = &overlay.model {
        size = size.with_model(model, true)?;
    }
    size = size.with_list(overlay.alternatives.as_deref().unwrap_or(&[]))?;
    if let Some(Some(models)) = &overlay.subagents {
        size = size.with_subagents(models)?;
    }
    if let Some(Some(later)) = &overlay.later {
        size = size.with_later(later)?;
    }
    size.total()?.checked_add(parts_owned_bytes(&overlay.parts)?)
}

fn models_owned_bytes(models: &[crate::Model]) -> Option<u64> {
    let mut bytes = len_u64(models.len()).checked_mul(sizeof(size_of::<crate::Model>())?)?;
    for model in models {
        bytes = bytes.checked_add(model_owned_bytes(model)?)?;
    }
    Some(bytes)
}

/// A model's owned bytes, including its declared speeds and its chosen effort, at most its longest.
pub(crate) fn model_owned_bytes(model: &crate::Model) -> Option<u64> {
    let mut longest = 0_u64;
    let mut bytes = len_u64(model.name.len())
        .checked_add(len_u64(model.efforts.len()).checked_mul(sizeof(size_of::<Box<[u8]>>())?)?)?;
    for effort in &model.efforts {
        let length = len_u64(effort.len());
        bytes = bytes.checked_add(length)?;
        longest = longest.max(length);
    }
    if let Some(effort) = &model.effort {
        longest = longest.max(len_u64(effort.len()));
    }
    if let Some(program) = &model.program {
        bytes = bytes.checked_add(len_u64(program.len()))?;
    }
    bytes = bytes.checked_add(len_u64(model.speeds.len()).checked_mul(sizeof(size_of::<crate::Speed>())?)?)?;
    for speed in &model.speeds {
        bytes = bytes.checked_add(len_u64(speed.name.len()))?;
        bytes = bytes.checked_add(len_u64(speed.also.len()).checked_mul(sizeof(size_of::<Box<[u8]>>())?)?)?;
        for name in &speed.also {
            bytes = bytes.checked_add(len_u64(name.len()))?;
        }
    }
    if let Some(speed) = &model.speed {
        bytes = bytes.checked_add(len_u64(speed.len()))?;
    }
    bytes.checked_add(longest)
}

fn bytes(count: u32, each: u64) -> Option<u64> {
    u64::from(count).checked_mul(each)
}

fn sizeof(value: usize) -> Option<u64> {
    u64::try_from(value).ok()
}

pub fn task_carrier(limits: &Limits) -> Option<u64> {
    let task = &limits.tasks;
    let names = bytes(
        task.holdings,
        sizeof(size_of::<tasks::Holding>())?
            .checked_add(bytes(task.hold_segments, sizeof(size_of::<Box<[u8]>>())?)?)?
            .checked_add(u64::from(task.hold_bytes))?,
    )?;
    let authority = bytes(
        task.authority_grants,
        sizeof(size_of::<tasks::Grant>())?
            .checked_add(bytes(task.authority_segments.checked_mul(2)?, sizeof(size_of::<Box<[u8]>>())?)?)?,
    )?
    .checked_add(u64::from(task.authority_bytes))?
    .checked_add(bytes(task.executor_kinds, sizeof(size_of::<tasks::AuthorityExecutor>())?)?)?
    .checked_add(bytes(task.authority_grants, sizeof(size_of::<tasks::ResourceScope>())?)?)?;
    sizeof(size_of::<tasks::New>())?
        .checked_add(u64::from(task.spec_bytes))?
        .checked_add(u64::from(task.message_bytes))?
        .checked_add(bytes(task.parameters, sizeof(size_of::<tasks::Parameter>())?)?)?
        .checked_add(bytes(task.inputs, sizeof(size_of::<u64>())?)?)?
        .checked_add(bytes(task.dependencies, sizeof(size_of::<u64>())?)?)?
        .checked_add(bytes(task.contract_choices, sizeof(size_of::<tasks::Verdict>())?)?)?
        .checked_add(bytes(
            task.contract_choices,
            u64::from(tasks::VERDICT_FIELDS.min(task.result_bytes))
                .checked_mul(sizeof(size_of::<tasks::FieldRule>())?)?
                .checked_add(u64::from(task.result_bytes))?,
        )?)?
        .checked_add(u64::from(task.result_bytes))?
        .checked_add(List::<Box<[u8]>>::price(task.hold_segments)?)?
        .checked_add(u64::from(task.hold_bytes))?
        .checked_add(names)?
        .checked_add(authority)?
        .checked_add(bytes(tasks::MODELS.checked_mul(2)?, sizeof(size_of::<tasks::ModelEffort>())?)?)
}

fn context_carrier(limits: &Limits) -> Option<u64> {
    use jig_domain_contract::ops::{DelegateLine, WORK_ROOT_TITLE_BYTES, WorkRootContext};
    let task = &limits.tasks;
    let gathered = task.tree_tasks.min(task.delegates.saturating_mul(task.delegates));
    task_carrier(limits)?
        .checked_add(sizeof(size_of::<tasks::RunContext>())?)?
        .checked_add(bytes(
            task.depth.checked_add(1)?,
            sizeof(size_of::<WorkRootContext>())?.checked_add(u64::from(WORK_ROOT_TITLE_BYTES))?,
        )?)?
        .checked_add(bytes(tasks::SAVED_EFFORTS, sizeof(size_of::<tasks::SavedEffort>())?)?)?
        .checked_add(bytes(task.dependencies, sizeof(size_of::<tasks::Added>())?.checked_add(8)?)?)?
        .checked_add(bytes(task.inbox_messages, sizeof(size_of::<tasks::Word>())?)?)?
        .checked_add(u64::from(task.inbox_bytes))?
        .checked_add(bytes(task.inbox_messages, u64::from(task.result_bytes))?)?
        .checked_add(u64::from(task.inbox_bytes).checked_mul(sizeof(size_of::<tasks::ResultField>())?)?)?
        .checked_add(bytes(task.delegates, sizeof(size_of::<tasks::DelegateState>())?)?)?
        .checked_add(bytes(gathered, sizeof(size_of::<DelegateLine>())?)?)?
        .checked_add(bytes(task.saved_resources, sizeof(size_of::<tasks::SavedResource>())?)?)?
        .checked_add(u64::from(task.result_bytes))
}

pub fn problems(workers: &[crate::settings::WorkerSetting], limits: &Limits) -> Result<Membership, Problem> {
    let mut members = List::with_capacity(limits.fleet.configured_workers);
    for worker in workers {
        if members
            .push(jig_domain_link::Member {
                number: worker.number,
                name: worker.name.clone(),
                places: worker.places,
                withdrawn: worker.withdrawn,
            })
            .is_err()
        {
            return Err(Problem::Workers { limit: limits.fleet.configured_workers });
        }
    }
    Membership::new(members.into_boxed(), limits.fleet.configured_workers, limits.fleet.worker_name_bytes)
}

/// Whether the core's limits and edge bounds are representable (programming-model.md, 6.3).
#[must_use]
pub fn valid(limits: &Limits) -> bool {
    checked_valid(limits).is_some()
}

fn checked_valid(limits: &Limits) -> Option<()> {
    let crate::waits::Figures { question, party, news, host, account, step, room, sign_off } = limits.waits;
    if [question, party, news, host, account, step, room, sign_off].contains(&skein_lib::Duration::ZERO) {
        return None;
    }
    if limits.retention.turns == skein_lib::Duration::ZERO
        || limits.retention.records == skein_lib::Duration::ZERO
        || limits.retention.summaries == skein_lib::Duration::ZERO
        || limits.retention.turns > limits.retention.records
        || limits.retention.records > limits.retention.summaries
        || limits.tasks.circle > people::NAMED_TASKS
    {
        return None;
    }
    if limits.people.program_hosts < limits.fleet.configured_workers.checked_add(1)?
        || limits.people.program_host_name_bytes < limits.fleet.worker_name_bytes
        || limits.accounts.program_hosts < limits.fleet.configured_workers.checked_add(1)?
        || limits.people.operations > limits.tasks.tasks
        || limits.accounts.program_names > limits.fleet.program_sources
        || limits.documents.roles < limits.authority.roles
        || limits.settings.revisions == 0
        || limits.settings.versions == 0
        || limits.settings.history == 0
        || limits.settings.proposals == 0
        || limits.routes == 0
        || limits.templates == 0
        || limits.resume_bytes == 0
        || limits.run_bytes == 0
        || limits.call_records == 0
        || limits.call_answer_bytes == 0
        || limits.tasks.inbox_messages < limits.people.inbox_entries
        || limits.people.inbox_tasks < limits.tasks.tasks.checked_mul(2)?
        || limits.people.inbox_recipients < crate::inbox::waiting_capacity(limits)?
        || limits.fleet.grants < limits.accounts.credentials.checked_add(limits.accounts.accounts.min(tasks::MODELS))?
        || limits.authority.accounts < limits.accounts.credentials.max(limits.accounts.accounts.min(tasks::MODELS))
        || limits.notes.scopes < 3_u32.checked_add(limits.authority.grants)?
    {
        return None;
    }
    if !tasks::valid(
        &limits.tasks,
        tasks::Kept { revisions: limits.settings.revisions, versions: limits.settings.versions },
    ) || !people::valid(&limits.people)
        || !fleet::valid(&limits.fleet, limits.settings.versions)
        || !brief::valid(&limits.brief)
        || !accounts::valid(&limits.accounts)
        || !notes::valid(&limits.notes)
        || !views::valid(&limits.views)
        || limits.load_bytes == 0
        || limits.load_slots == 0
    {
        return None;
    }
    limits.settings.revisions.checked_add(1)?;
    limits.settings.versions.checked_add(1)?;
    // Constructor counts must fit independently of the inbox and settings subtotals.
    crate::inbox::question_capacity(limits)?;
    limits.people.people.checked_mul(limits.people.inbox_entries)?.checked_add(1)?;
    limits.settings.versions.checked_add(crate::settings::capacity(limits)?.checked_mul(4)?)?;
    limits.tasks.charters.checked_mul(2)?.checked_add(limits.settings.versions)?;
    crate::documents::inbox_task_capacity(limits, crate::documents::inbox_rows(limits)?)?;
    crate::documents::document_with_context_bound(limits, &[])?;
    crate::settings::current_bound(limits)?;
    crate::settings::revision_bound(limits)?;
    crate::settings::project_charters::memory_bound(limits)?;
    crate::reads::query_bound(limits)?;
    crate::reads::answer_bound(limits, &[])?;
    task_carrier(limits)?;
    context_carrier(limits)?;
    Some(())
}
