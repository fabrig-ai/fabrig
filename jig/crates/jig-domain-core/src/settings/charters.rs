//! Configured charters and readiness (domain/engine/executors.md, 1 and domain/engine/fleet.md).

pub use jig_domain_core_vocabulary::settings::charters::*;

use alloc::boxed::Box;
use jig_domain_fleet as fleet;
use jig_domain_tasks as tasks;
use skein_lib::{List, Map, Name, Time, Wall};

use super::{CatalogueModel, Current, Default, Edit, Item, Setting};
use crate::{Core, Limits, Settings};

pub(crate) fn left_out(charter: &Charter, models: &[CatalogueModel], limits: &Limits) -> u32 {
    resolution(charter, models, limits).1
}

pub(crate) fn rebuild(current: &mut Current, limits: &Limits) {
    let models = super::catalogue::entries(current);
    current.resolved = Map::with_capacity(limits.tasks.charters);
    current.named_orders = Map::with_capacity(limits.tasks.charters);
    for number in current.offered_charters() {
        let charter = current.made_charter(number, false, &[]).expect("offered charter");
        let (resolved, _, named) = with_named_orders(&charter, &models, limits);
        if let Some(resolved) = resolved {
            current.resolved.insert(number, resolved).expect("checked charter count");
            current.named_orders.insert(number, named).expect("checked charter count");
        }
    }
}

/// Names alone are enough for held-version preflight; implicit changes retain the set value.
pub(crate) fn version_items(
    current: &Current,
    items: &[Item],
    given: Option<&Map<Setting, Default>>,
    limits: &Limits,
) -> Box<[Item]> {
    let models = super::catalogue::overlay(current, false, items);
    let mut result = List::with_capacity(
        u32::try_from(items.len())
            .expect("bounded items")
            .checked_add(limits.tasks.charters)
            .expect("implicit charter items"),
    );
    for item in items {
        result.push(item.clone()).expect("given items");
    }
    for number in current.offered_charters() {
        let setting = Setting::Charter(number);
        if super::check::edit(items, setting).is_some() {
            continue;
        }
        let value = current.value(setting).expect("offered value");
        let charter = match given {
            Some(given) if current.inherits_capabilities(number) => current.released_charter(number, given),
            Some(_) | None => current.made_charter(number, false, items),
        };
        let (after, named) = match charter {
            Some(charter) => {
                let (resolved, _, named) = with_named_orders(&charter, &models, limits);
                (resolved, Some(named))
            }
            None => (None, None),
        };
        let before = current.resolved_charter(number).expect("offered resolution");
        if after.as_ref() != Some(before)
            || named.as_ref() != current.named_orders.get(&number)
            || reindexed(current, items, before)
        {
            result.push(Item { setting, edit: Edit::Set(value.clone()) }).expect("implicit charter items");
        }
    }
    result.into_boxed()
}

// The resolved charter stores model records by name, not their positions.
fn reindexed(current: &Current, items: &[Item], charter: &Charter) -> bool {
    if current.left_out.is_empty() {
        return false;
    }
    let preview = super::preview::Preview::new(current);
    for item in items {
        if let Some(ret) = super::returns::for_holder(preview, items, item.setting)
            && ret.own != ret.stock
            && let Some(value) = current.value(ret.own)
            && let Some(model) = value.as_model()
        {
            for list in charter.policy.model_lists() {
                for choice in list {
                    if choice.name == model.model.name {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// Stamp resolutions changed indirectly; their stored charter stays as set.
pub(crate) fn stamp(current: &mut Current, items: &[Item], revision: u32) -> List<crate::Write> {
    let mut writes = List::with_capacity(u32::try_from(items.len()).expect("version items"));
    for item in items {
        match item.setting {
            Setting::Charter(_) => {}
            Setting::Template(_)
            | Setting::Policy(_)
            | Setting::Provider(_)
            | Setting::Worker(_)
            | Setting::Model(_)
            | Setting::Rules
            | Setting::Limits
            | Setting::Application { .. }
            | Setting::ProjectPolicy { .. } => continue,
        }
        let record = if let Some(change) = current.changes.get_mut(&item.setting) {
            change.revision = revision;
            super::Record::Changed { setting: item.setting, changed: change.clone() }
        } else if let Some(default) = current.defaults.get_mut(&item.setting) {
            default.revision = revision;
            super::Record::Default { setting: item.setting, default: default.clone() }
        } else {
            continue;
        };
        writes
            .push(crate::Write::Save(crate::Record::Core(crate::CoreRecord::Settings(record))))
            .expect("one stamp per charter");
    }
    writes
}

const _: () = assert!(fleet::CATALOGUE_MODELS == tasks::MODELS, "fleet evidence prices the model catalogue");
const _: () = assert!(
    fleet::CATALOGUE_NAME_BYTES == crate::MODEL_NAME_BYTES && tasks::MODEL_NAME_BYTES == crate::MODEL_NAME_BYTES,
    "fleet evidence prices model names"
);

pub(crate) fn assert_catalogue(settings: &Settings) {
    assert!(settings.models.len() <= skein_lib::length::usize_of(tasks::MODELS), "model count");
    for (at, model) in settings.models.iter().enumerate() {
        if model.is_hole() {
            continue;
        }
        for earlier in settings.models.iter().take(at) {
            assert!(earlier.name != model.name, "unique configured model names");
        }
        assert!(model.name.len() <= skein_lib::length::usize_of(crate::MODEL_NAME_BYTES), "model name bound");
        if let Some(program) = &model.program {
            assert!(
                !program.is_empty() && program.len() <= skein_lib::length::usize_of(jig_domain_accounts::NAME),
                "program name bound"
            );
        }
        assert!(model.efforts.len() <= skein_lib::length::usize_of(crate::EFFORTS), "effort count");
        for (at, effort) in model.efforts.iter().enumerate() {
            assert!(
                !effort.is_empty() && effort.len() <= skein_lib::length::usize_of(crate::EFFORT_BYTES),
                "effort name bound"
            );
            for earlier in model.efforts.iter().take(at) {
                assert!(earlier != effort, "unique effort names");
            }
        }
        assert!(declares(model), "a model's effort among those it declares");
    }
}

/// Each charter's models as tasks checks an LLM choice against them: its main model, then its
/// alternatives, each once, by its number's position in the catalogue (domain/tasks/README.md, 3).
pub(crate) fn models(current: &Current, settings: &Settings, limits: &Limits) -> Box<[tasks::CharterModels]> {
    let mut charters = List::with_capacity(
        limits
            .tasks
            .charters
            .checked_mul(2)
            .expect("newest charter states")
            .checked_add(limits.settings.versions)
            .expect("charter version bound"),
    );
    append_models(current, settings, &mut charters);
    charters.into_boxed()
}

fn append_models(current: &Current, settings: &Settings, charters: &mut List<tasks::CharterModels>) {
    for number in current.offered_charters() {
        let charter = current.resolved_charter(number).expect("offered charter");
        let (_, origin) = current.lookup(Setting::Charter(number));
        let (_, revision) = origin.expect("offered charter version");
        let value = one_models(charter, revision, settings);
        charters.push(value).expect("configured charter count");
    }
    for (setting, change) in &current.changes {
        if let Setting::Charter(number) = setting
            && change.value.is_none()
        {
            charters
                .push(tasks::CharterModels {
                    resumes: false,
                    number: *number,
                    revision: change.revision,
                    models: None,
                    later: None,
                    extra: Box::default(),
                    efforts: Box::default(),
                    speeds: Box::default(),
                })
                .expect("removed charter version bound");
        }
    }
}

pub(crate) fn one_models(charter: &Charter, revision: u32, settings: &Settings) -> tasks::CharterModels {
    one_models_rows(charter, revision, &settings.models)
}

pub(crate) fn one_models_rows(charter: &Charter, revision: u32, rows: &[crate::Model]) -> tasks::CharterModels {
    let policy = &charter.policy;
    let models = order_positions(rows, policy.order(false));
    let later = if policy.takes_later(false) { Some(order_positions(rows, policy.order(true))) } else { None };
    let lists = policy.model_lists();
    let mut count = 0_usize;
    for list in lists {
        count = count.checked_add(list.len()).expect("bounded charter lists");
    }
    let bound = u32::try_from(count.min(rows.len())).expect("bounded catalogue");
    let mut offered = 0_u64;
    let mut extra = List::with_capacity(bound.saturating_sub(u32::try_from(models.len()).expect("bounded order")));
    let mut efforts = List::with_capacity(bound);
    let mut speeds =
        List::with_capacity(bound.checked_mul(super::catalogue::SPEEDS).expect("bounded declared speed count"));
    for list in lists {
        for model in list {
            let Some(index) = position(rows, model) else { continue };
            let bit = 1_u64.checked_shl(u32::from(index)).expect("catalogue position");
            if offered & bit != 0 {
                continue;
            }
            offered |= bit;
            if !models.contains(&index) {
                extra.push(index).expect("one per model outside the first order");
            }
            efforts.push(tasks::EffortLevels::new(&model.efforts)).expect("one declaration per model");
            declared_speeds(index, model, &mut speeds);
        }
    }
    tasks::CharterModels {
        number: charter.number,
        revision,
        resumes: policy.resume,
        models: Some(models),
        later,
        extra: extra.into_boxed(),
        efforts: efforts.into_boxed(),
        speeds: speeds.into_boxed(),
    }
}

fn order_positions(rows: &[crate::Model], (main, alternatives): (&crate::Model, &[crate::Model])) -> Box<[u8]> {
    let count = alternatives.len().checked_add(1).expect("bounded order");
    let mut order = List::with_capacity(u32::try_from(count).expect("bounded order"));
    for model in core::iter::once(main).chain(alternatives) {
        if let Some(index) = position(rows, model)
            && !order.as_slice().contains(&index)
        {
            order.push(index).expect("one position per model");
        }
    }
    order.into_boxed()
}

fn declared_speeds(index: u8, model: &crate::Model, out: &mut List<tasks::DeclaredSpeed>) {
    for speed in &model.speeds {
        let name = Name::from_checked(&speed.name).expect("checked speed name");
        out.push(tasks::DeclaredSpeed { model: index, name }).expect("bounded declared speed count");
    }
}

/// The model and effort names each catalogue position denotes (domain/tasks/README.md, 3).
pub(crate) fn catalogue(settings: &Settings) -> Box<[tasks::CatalogueModel]> {
    let mut catalogue = List::with_capacity(u32::try_from(settings.models.len()).expect("model count"));
    for model in &settings.models {
        catalogue
            .push(tasks::CatalogueModel { name: model.name.clone(), efforts: tasks::EffortLevels::new(&model.efforts) })
            .expect("model count");
    }
    catalogue.into_boxed()
}

/// Whether `model`'s effort, if any, is one it declares (domain/tasks/README.md, 3).
fn declares(model: &crate::Model) -> bool {
    match &model.effort {
        Some(effort) => model.efforts.contains(effort),
        None => true,
    }
}

pub(crate) fn position(rows: &[crate::Model], model: &crate::Model) -> Option<u8> {
    if model.is_hole() {
        return None;
    }
    for (index, configured) in rows.iter().enumerate() {
        if configured.name == model.name {
            return u8::try_from(index).ok();
        }
    }
    None
}

pub(crate) fn run_charter_revision(row: &tasks::TaskRecord) -> u32 {
    // Preparation can still have the previous attempt's pin.
    if row.phase == tasks::Phase::Active(tasks::Active::Preparing) {
        row.settings.task
    } else {
        row.settings.run.unwrap_or(row.settings.task)
    }
}

impl Core {
    /// The value read by this live agent's run, or its task before preparation.
    pub(crate) fn charter_version(&self, task: u64) -> Option<fleet::Version> {
        let row = self.tasks.task(task).expect("live agent task");
        let charter = match row.executor() {
            tasks::Executor::Agent { charter } => charter,
            tasks::Executor::Job { .. } => return None,
            tasks::Executor::Procedure { .. } | tasks::Executor::Person(_) => unreachable!("agent version"),
        };
        let revision = row.settings.run.unwrap_or(row.settings.task);
        let key = self.settings.held.selected(&self.settings.current, charter, revision).expect("run charter version");
        Some(fleet::Version { charter: key.charter, revision: key.revision })
    }

    /// The newest charter, for work about to be made (domain/engine/settings.md, 3).
    #[must_use]
    pub fn charter(&self, number: u32) -> Option<&Charter> {
        self.settings.current.resolved_charter(number)
    }

    /// The newest offered charter under this name (domain/engine/settings.md, 1).
    #[must_use]
    pub fn charter_named(&self, name: &[u8]) -> Option<u32> {
        for number in 1..=super::NUMBERS {
            if let Some(charter) = self.charter(number)
                && charter.name.as_deref() == Some(name)
            {
                return Some(number);
            }
        }
        None
    }

    /// An admitted live agent task's run revision, or its own when no run lives.
    #[must_use]
    pub fn charter_of(&self, task: u64) -> &Charter {
        let row = self.tasks.task(task).expect("live agent task");
        let revision = run_charter_revision(row);
        let charter = match self.run_executor(row) {
            tasks::Executor::Agent { charter } => self.charter_at(charter, revision),
            tasks::Executor::Procedure { .. } | tasks::Executor::Job { .. } | tasks::Executor::Person(_) => None,
        };
        charter.expect("agent task has configured charter")
    }

    /// The executor of the claim, not the next run's binding.
    pub(crate) fn run_executor(&self, row: &tasks::TaskRecord) -> tasks::Executor {
        let executor = row.executor();
        if let tasks::Executor::Agent { .. } = executor
            && row.settings.run.is_some()
            && row.phase != tasks::Phase::Active(tasks::Active::Preparing)
            && let Some(proof) = self.runs.proof(row.number)
            && proof.attempt == row.attempt
            && let Some(charter) = proof.charter
        {
            tasks::Executor::Agent { charter }
        } else {
            executor
        }
    }

    /// Check the current task at the supplied clocks, without reserving room.
    fn context_ready(&self, task: u64, needs_load: bool, now: Time, wall: Wall) -> bool {
        let Some(row) = self.tasks.task(task) else { return false };
        if row.phase != tasks::Phase::Active(tasks::Active::Due) || self.calls.unsettled_effect(task) {
            return false;
        }
        match row.executor() {
            tasks::Executor::Agent { .. } => self.agent_ready(task, needs_load, now, wall),
            tasks::Executor::Job { kind } => crate::routing::run::jobs::ready(self, task, row, kind, (now, wall)),
            tasks::Executor::Procedure { .. } => true,
            tasks::Executor::Person(_) => false,
        }
    }

    /// Take an eligible procedure first, then prefer a goal-serving task,
    /// lower priority number, earlier Due time and lower task number.
    pub(crate) fn take_due(&mut self, now: Time, wall: Wall) -> Option<Box<tasks::RunContext>> {
        if !self.activations_open() {
            return None;
        }
        let mut taken = None;
        for (&task, &needs_load) in self.preparation.due_tasks() {
            if self.tasks.task(task).is_none() {
                continue;
            }
            let earlier = match taken {
                Some(prior) => self.due_before(task, prior),
                None => true,
            };
            if earlier && self.context_ready(task, needs_load, now, wall) {
                taken = Some(task);
            }
        }
        let task = taken?;
        self.preparation.discard_due(task);
        self.tasks.run_context(task)
    }

    fn activations_open(&self) -> bool {
        self.ready() && self.start_opened() && !self.stopping() && !self.settling()
    }

    fn due_before(&self, left: u64, right: u64) -> bool {
        let l = self.tasks.task(left).expect("due candidate is live");
        let r = self.tasks.task(right).expect("due candidate is live");
        // A procedure's relay belongs to the wake it feeds (domain/engine/preparation.md, 2).
        if let tasks::Executor::Procedure { .. } = l.executor() {
            if let tasks::Executor::Agent { .. } | tasks::Executor::Job { .. } | tasks::Executor::Person(_) =
                r.executor()
            {
                return true;
            }
        } else if let tasks::Executor::Procedure { .. } = r.executor() {
            return false;
        }
        let lp = match self.goal_of(l) {
            Some(goal) => self.tasks.task(goal).expect("live goal").tracked,
            None => None,
        };
        let rp = match self.goal_of(r) {
            Some(goal) => self.tasks.task(goal).expect("live goal").tracked,
            None => None,
        };
        match (lp, rp) {
            (Some(lp), Some(rp)) if lp != rp => return lp < rp,
            (Some(_), None) => return true,
            (None, Some(_)) => return false,
            (Some(_), Some(_)) | (None, None) => {}
        }
        l.phase_since < r.phase_since || (l.phase_since == r.phase_since && left < right)
    }

    /// Whether a due task can start or proceed to a hold at the supplied clocks.
    pub(crate) fn due_ready(&self, now: Time, wall: Wall) -> bool {
        if self.preparation.due_tasks().is_empty() || !self.activations_open() {
            return false;
        }
        for (&task, &needs_load) in self.preparation.due_tasks() {
            if self.context_ready(task, needs_load, now, wall) {
                return true;
            }
        }
        false
    }
}

/// The newest view plus every retained value and erased-removal barrier.
pub(crate) fn held_models(core: &Core, limits: &Limits) -> Box<[tasks::CharterModels]> {
    let mut values = List::with_capacity(
        limits
            .tasks
            .charters
            .checked_mul(2)
            .expect("newest charter states")
            .checked_add(limits.settings.versions)
            .expect("version models"),
    );
    append_models(&core.settings.current, &core.settings.configured, &mut values);
    for (&key, value) in &core.settings.held.versions {
        let models = match &value.charter {
            Some(charter) => one_models(charter, key.revision, &core.settings.configured),
            None => tasks::CharterModels {
                resumes: false,
                number: key.charter,
                revision: key.revision,
                models: None,
                later: None,
                extra: Box::default(),
                efforts: Box::default(),
                speeds: Box::default(),
            },
        };
        values.push(models).expect("held model table");
    }
    values.into_boxed()
}
