//! Settings restore precedes live work; stored defaults survive until its holders are known (domain/engine/settings-store.md, 1, and domain/engine/settings.md, 8).
use crate::engine::application;
use crate::engine::{Peer, Request};
use crate::start::delegation::Deployment;
use crate::{
    Core, CoreKey, CoreRecord, HeldLimit, Limits, Output, Write,
    settings::{
        CharterVersion, Decider, Default, Edit, Failure, Fault, Head, Item, Key, Record, Revision, Setting, VersionKey,
    },
};
use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_contract as contract;
use jig_domain_core_vocabulary::documents::summary::{AGENT_RUN_NAMES, AgentRunNames};
use jig_domain_fleet as fleet;
use jig_domain_people::settings::{NAME_BYTES, is_name};
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Map, Queue, Set, usize_of};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum DefaultsPosition {
    Given,
    Stored,
}

#[derive(Hash, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "restore tracks independent row families and its one catalogue notification"
)]
pub(crate) struct Restore {
    pending: Map<Setting, bool>,
    // Stored defaults until settings_restored swaps them with the supplied
    // defaults. Tasks restore against the stored overlay, before a release.
    defaults: Map<Setting, Default>,
    held: bool,
    extent: bool,
    ready: bool,
    catalogue_told: bool,
    release: Option<u32>,
    position: DefaultsPosition,
    pub(crate) applications: super::application::Starting,
}
impl Restore {
    pub(crate) fn new(limits: &Limits) -> Self {
        let count = super::capacity(limits).expect("settings bound");
        Self {
            pending: Map::with_capacity(count.checked_mul(2).expect("default union")),
            defaults: Map::with_capacity(count),
            held: false,
            extent: false,
            ready: false,
            catalogue_told: false,
            release: None,
            position: DefaultsPosition::Given,
            applications: super::application::Starting::new(limits.connectors),
        }
    }
}
impl Core {
    pub(crate) fn application_first_start(&self) -> bool {
        !self.settings.kinds.is_empty() && !self.settings.restore.held
    }

    pub(crate) fn restore_setting(&mut self, record: Record, limits: &Limits) -> bool {
        if self.settings.restore.ready {
            return false;
        }
        match record {
            Record::Default { setting, default } => self.restore_default(setting, default, limits),
            Record::Application { setting, state } => super::application::restore(self, setting, state),
            Record::Changed { setting, changed } => {
                {
                    assert!(
                        !self.settings.current.changes.contains_key(&setting),
                        "duplicate {:?}",
                        crate::Key::Core(CoreKey::Settings(Key::Changed(setting)))
                    );
                }
                if let Err(failure) = super::check::admits_change(&self.settings.current, setting, limits) {
                    self.refuse_restore(crate::start::Failure::Settings { failure, changed: true });
                    return false;
                }
                if let Some(value) = &changed.value
                    && let Err(failure) = super::check::restore_fit(setting, value, limits)
                {
                    self.refuse_restore(crate::start::Failure::Settings { failure, changed: true });
                    return false;
                }
                self.settings.current.changes.insert(setting, changed).is_ok()
            }
            Record::Revision { history, revision } => self.restore_head(history, revision, limits),
            Record::Extent { oldest, keys } => {
                {
                    assert!(
                        !self.settings.restore.extent,
                        "duplicate {:?}",
                        crate::Key::Core(CoreKey::Settings(Key::Extent))
                    );
                }
                self.settings.current.oldest = oldest;
                self.settings.current.keys = keys;
                self.settings.restore.extent = true;
                true
            }
            Record::ProjectCharters(set) => self.restore_project_charters(limits, set),
            Record::Charter { charter, revision, value } => self.restore_charter(charter, revision, value, limits),
            Record::Proposal { proposer, proposal, value } => {
                self.restore_settings_proposal(proposer, proposal, value, limits)
            }
        }
    }

    fn restore_settings_proposal(
        &mut self,
        proposer: jig_domain_people::Proposer,
        proposal: u32,
        value: super::Proposal,
        limits: &Limits,
    ) -> bool {
        {
            assert!(
                !self.settings.proposals.contains_key(&(proposer, proposal)),
                "duplicate {:?}",
                crate::Key::Core(CoreKey::Settings(Key::Proposal { proposer, proposal }))
            );
            if value.items.len() > usize_of(tasks::SETTINGS_ITEMS)
                || self.settings.proposals.len() >= self.settings.proposals.capacity()
            {
                self.refuse_restore(crate::start::Failure::Settings {
                    failure: Failure { setting: Setting::Rules, fault: Fault::Count, detail: None },
                    changed: true,
                });
                return false;
            }
            for item in &value.items {
                if let Edit::Set(value) = &item.edit
                    && let Err(failure) = super::check::restore_fit(item.setting, value, limits)
                {
                    self.refuse_restore(crate::start::Failure::Settings { failure, changed: true });
                    return false;
                }
            }
        }
        self.settings.proposals.insert((proposer, proposal), value).is_ok()
    }

    fn restore_default(&mut self, setting: Setting, default: Default, limits: &Limits) -> bool {
        {
            assert!(
                !self.settings.restore.defaults.contains_key(&setting),
                "duplicate {:?}",
                crate::Key::Core(CoreKey::Settings(Key::Default(setting)))
            );
        }
        match self.settings.current.defaults.get_mut(&setting) {
            Some(given) if given.value == default.value => given.revision = default.revision,
            Some(_) => {
                if self.settings.restore.pending.insert(setting, true).is_err() {
                    return false;
                }
            }
            None => {
                if self.settings.restore.pending.insert(setting, false).is_err() {
                    return false;
                }
            }
        }
        if let Err(failure) = super::check::restore_fit(setting, &default.value, limits) {
            let _refused = self.refuse_settings(failure);
            return false;
        }
        let mut counts = [0_u32; 3];
        for (&stored, _) in &self.settings.restore.defaults {
            if super::check::count(stored, &mut counts, limits).is_err() {
                return false;
            }
        }
        if let Err(failure) = super::check::count(setting, &mut counts, limits) {
            let _refused = self.refuse_settings(failure);
            return false;
        }
        if self.settings.restore.defaults.insert(setting, default).is_err() {
            let _refused = self.refuse_settings(Failure { setting, fault: Fault::Count, detail: None });
            return false;
        }
        true
    }

    fn restore_head(&mut self, _history: bool, revision: Revision, limits: &Limits) -> bool {
        let number = revision.head.number;
        if self.settings.restore.held {
            let duplicate = number == self.settings.current.newest() || self.settings.held.heads.contains_key(&number);
            assert!(!duplicate, "duplicate {:?}", crate::Key::Core(CoreKey::Settings(Key::Held(number))));
            let held = self.settings.held.heads.len().checked_add(1).expect("held row count");
            if held > limits.settings.revisions {
                self.refuse_held(HeldLimit::Revisions, held, limits.settings.revisions);
                return false;
            }
            if number > self.settings.current.newest() {
                let previous = core::mem::replace(&mut self.settings.current.head, revision.head);
                self.settings.held.heads.insert(previous.number, previous).expect("restored head bound");
            } else {
                self.settings.held.heads.insert(number, revision.head).expect("restored head bound");
            }
        } else {
            self.settings.current.head = revision.head;
            self.settings.restore.held = true;
        }
        true
    }

    fn restore_charter(&mut self, charter: u32, revision: u32, value: CharterVersion, limits: &Limits) -> bool {
        let key = VersionKey { charter, revision };
        {
            assert!(
                !self.settings.held.versions.contains_key(&key),
                "duplicate {:?}",
                crate::Key::Core(CoreKey::Settings(Key::Charter { charter, revision }))
            );
        }
        let held = self.settings.held.versions.len().checked_add(1).expect("version row count");
        if held > limits.settings.versions {
            self.refuse_held(HeldLimit::Versions, held, limits.settings.versions);
            return false;
        }
        if let Some(value) = &value.charter {
            let stored = super::Value::Charter(value.clone());
            if let Err(failure) = super::check::restore_fit(Setting::Charter(charter), &stored, limits) {
                let _refused = self.refuse_settings(failure);
                return false;
            }
        }
        if let Some(overlay) = &value.overlay {
            let stored = super::Value::Overlay(overlay.clone());
            if let Err(failure) = super::check::restore_fit(Setting::Charter(charter), &stored, limits) {
                let _refused = self.refuse_settings(failure);
                return false;
            }
            if value.charter.is_none() {
                let _refused = self.refuse_settings(Failure {
                    setting: Setting::Charter(charter),
                    fault: Fault::Shape,
                    detail: None,
                });
                return false;
            }
        }
        self.settings.held.versions.insert(key, value).is_ok()
    }

    pub fn settings_restored(&mut self, env: &Env<Limits>) -> bool {
        self.start_input();
        self.start_settings_finish(env, &mut Queue::uncapped()).is_none()
    }

    pub(crate) fn finish_restored_settings(&mut self, env: &Env<Limits>, out: &mut Queue<Output>) -> bool {
        if self.settings.restore.ready || self.lifecycle.restore_failure().is_some() {
            return self.lifecycle.restore_failure().is_none();
        }
        if let Err(failure) = check_agent_run_names(&self.settings.configured().agent_run_names) {
            self.refuse_restore(failure);
            return false;
        }
        // Only defaults still present can be judged or recorded as additions by this release.
        self.omit_held_model_names();
        if let Err(failure) = self.restored_charter_room(&env.limits) {
            self.refuse_restore(crate::start::Failure::CharterRoom(failure));
            return false;
        }
        if self.counters.deployment().commits == 0 && !self.settings.restore.held {
            // A first start judges held hellos against the seeded settings too (domain/engine/fleet.md).
            self.tell_settings(env, out);
            return true;
        }
        for (&(proposer, proposal), value) in &self.settings.proposals {
            if let Some(key) = value.key
                && key >= self.settings.current.keys
            {
                self.refuse_restore(crate::start::Failure::Link {
                    record: crate::Key::Core(CoreKey::Settings(Key::Proposal { proposer, proposal })),
                    linked: crate::start::Linked::SettingsProposal { proposer, proposal: u64::from(proposal) },
                });
                return false;
            }
        }
        for (&setting, _) in &self.settings.current.defaults {
            if !self.settings.restore.defaults.contains_key(&setting) {
                assert!(self.settings.restore.pending.insert(setting, true).is_ok(), "bounded added default");
            }
        }
        if self.refuse_numbers() || self.refuse_taken() {
            return false;
        }
        if let Err(failure) = super::workers::check_defaults(
            &self.settings.current,
            self.config.workers_in_process(),
            self.config.own_worker(),
        ) {
            let _request = self.refuse_settings(failure);
            return false;
        }
        if let Err(failure) =
            super::check(&self.settings.current, &self.settings.configured, self.config.connectors(), &env.limits)
        {
            let _request = self.refuse_settings(failure);
            return false;
        }
        let mut changed = false;
        for (&setting, _) in &self.settings.restore.pending {
            changed |= !self.settings.current.changed(setting) || self.settings.current.overlay(setting).is_some();
        }
        if changed {
            let previous = self.settings.current.newest();
            if previous.checked_add(1).is_none() {
                let _request =
                    self.refuse_settings(Failure { setting: Setting::Rules, fault: Fault::Count, detail: None });
                return false;
            }
            // The new head and defaults take effect only after tasks have
            // restored against the stored settings and established their holders.
            self.settings.restore.release = Some(previous);
        }
        if !self.settings.restore.defaults.is_empty() {
            core::mem::swap(&mut self.settings.current.defaults, &mut self.settings.restore.defaults);
            self.settings.restore.position = DefaultsPosition::Stored;
        }
        if self.settings.restore.position == DefaultsPosition::Given {
            self.settings.unnamed = jig_domain_core_vocabulary::settings::names::restore(&mut self.settings.current);
        }
        self.settings.restore.ready = true;
        // Bind positional choices without saved names against the stored defaults
        // plus stored changes, before Link installs the release.
        self.settings.refresh_models();
        super::charters::rebuild(&mut self.settings.current, &env.limits);
        self.tell_settings(env, out);
        true
    }
    fn omit_held_model_names(&mut self) {
        let mut omitted = List::uncapped();
        for (&setting, given) in &self.settings.current.defaults {
            let Some(given) = given.value.as_model() else { continue };
            if self.settings.restore.defaults.contains_key(&setting) {
                continue;
            }
            for (_, changed) in &self.settings.current.changes {
                if let Some(value) = &changed.value
                    && let Some(held) = value.as_model()
                    && held.model.name == given.model.name
                {
                    omitted.push(setting).expect("one omission per supplied model");
                    break;
                }
            }
        }
        for &setting in &omitted {
            let default = self.settings.current.defaults.remove(&setting).expect("omitted supplied model");
            let previous = self.settings.current.left_out.insert(setting, default).expect("stock model count");
            assert!(previous.is_none(), "one omission per stock model number");
        }
    }

    fn refuse_numbers(&mut self) -> bool {
        let settings = super::check::numbers(&self.settings.current);
        if settings.is_empty() {
            return false;
        }
        self.start_input();
        self.refuse_restore(crate::start::Failure::Numbers { settings });
        true
    }

    /// New defaults cannot take numbers held by stored own values (domain/engine/settings-store.md, 1).
    fn refuse_taken(&mut self) -> bool {
        if self.settings.restore.defaults.is_empty() {
            return false;
        }
        let mut settings = List::with_capacity(self.settings.current.changes.len());
        for (&setting, change) in &self.settings.current.changes {
            match setting {
                Setting::Charter(_) | Setting::Template(_) | Setting::Policy(_) | Setting::Model(_) => {}
                Setting::Rules
                | Setting::Limits
                | Setting::Provider(_)
                | Setting::Worker(_)
                | Setting::Application { .. }
                | Setting::ProjectPolicy { .. } => continue,
            }
            if change.value.is_some()
                && self.settings.current.defaults.contains_key(&setting)
                && !self.settings.restore.defaults.contains_key(&setting)
            {
                settings.push(setting).expect("one per held change");
            }
        }
        if settings.is_empty() {
            return false;
        }
        self.start_input();
        self.refuse_restore(crate::start::Failure::Taken { settings: settings.into_boxed() });
        true
    }

    /// Stored own values kept at stock numbers (domain/engine/settings-store.md, 1).
    #[must_use]
    pub fn settings_kept(&self) -> Box<[Setting]> {
        super::check::kept(&self.settings.current)
    }

    /// Stored own items offered without the names now reserved by defaults.
    #[must_use]
    pub fn settings_unnamed(&self) -> &[Setting] {
        self.settings.unnamed()
    }

    /// The typed refusal is retained even when a later completion repeats it.
    pub fn refuse_settings(&mut self, failure: Failure) -> crate::start::Failure {
        self.start_input();
        let changed = super::application::changed(&self.settings.current, failure.setting);
        let request = crate::start::Failure::Settings { failure, changed };
        self.refuse_restore(request.clone());
        request
    }

    fn refuse_held(&mut self, which: HeldLimit, held: u32, limit: u32) {
        self.refuse_restore(crate::start::Failure::HeldPastLimit { which, held, limit });
    }

    pub(crate) fn refuse_restore(&mut self, request: crate::start::Failure) {
        self.lifecycle.keep_restore_failure(request);
        self.start_collect_failure();
    }

    pub(crate) fn catalogue_told(&self) -> bool {
        self.settings.restore.catalogue_told
    }

    pub(crate) fn tell_catalogue(&self, out: &mut Queue<Output>) {
        out.push(Output::Port(Request::Now(Peer::Application(application::Out::Catalogue {
            models: super::catalogue::entries(&self.settings.current),
        }))));
    }
    fn tell_start_catalogue(&mut self, out: &mut Queue<Output>) {
        if !self.settings.restore.catalogue_told && self.lifecycle.restore_failure().is_none() {
            self.tell_catalogue(out);
            self.settings.restore.catalogue_told = true;
        }
    }

    pub(crate) fn tell_providers(&self, out: &mut Queue<Output>) {
        let mut providers = List::with_capacity(super::PROVIDERS);
        for number in 1..=super::PROVIDERS {
            if let Some(value) = self.settings.current.value(Setting::Provider(number))
                && let Some(value) = value.as_provider()
                && !value.withdrawn
            {
                providers.push(value.clone()).expect("provider number bound");
            }
        }
        out.push(Output::Port(Request::Now(Peer::Application(application::Out::Providers(providers.into_boxed())))));
    }
    pub(crate) fn tell_workers(&mut self, limits: &Limits, out: &mut Queue<Output>) {
        let mut workers = List::with_capacity(limits.fleet.configured_workers);
        let mut admitted = List::with_capacity(limits.fleet.configured_workers);
        for &setting in &self.settings.current.offered() {
            if let Some(worker) = super::workers::worker(self.settings.current.value(setting)) {
                workers.push(worker.clone()).expect("checked worker settings");
                if !worker.withdrawn {
                    admitted.push(worker.clone()).expect("checked worker settings");
                }
            }
        }
        self.fleet
            .configure_workers(crate::limits::problems(workers.as_slice(), limits).expect("checked worker settings"));
        out.push(Output::Port(Request::Now(Peer::Application(application::Out::Workers(admitted.into_boxed())))));
    }

    pub(crate) fn tell_settings(&mut self, env: &Env<Limits>, out: &mut Queue<Output>) {
        self.tell_workers(&env.limits, out);
        self.tell_providers(out);
        self.tell_replaced_settings(env, true, true);
    }
    pub(crate) fn tell_replaced_settings(&mut self, env: &Env<Limits>, rules: bool, charters: bool) {
        if rules {
            self.tell_rules();
        }
        let versions = charters || self.tasks.newest() != self.settings.current.newest();
        if versions {
            let models = super::charters::held_models(self, &env.limits);
            let mut charters: List<tasks::CharterModels> =
                List::with_capacity(u32::try_from(models.len()).expect("charter model count"));
            for model in models {
                let mut present = false;
                for previous in &charters {
                    present |= previous.number == model.number && previous.revision == model.revision;
                }
                // Current takes precedence over a held copy of the same version,
                // as charter_at does when selecting the version for a task.
                if !present {
                    charters.push(model).expect("charter model count");
                }
            }
            let charters = charters.into_boxed();
            let mut tasks_out = Queue::uncapped();
            crate::routing::step::step_tasks(
                self,
                env,
                tasks::Event::Charters {
                    newest: self.settings.current.newest(),
                    charters,
                    catalogue: super::charters::catalogue(&self.settings.configured),
                },
                &mut tasks_out,
            );
            assert!(tasks_out.is_empty(), "charter table replacement emits nothing");
        }
        if !versions && !rules {
            return;
        }
        let needs = super::fleet_needs::current(self, &env.limits);
        if !self.start_opened()
            && let Err(past) = fleet::needs_fit(&env.limits.fleet, self.hosting.versions, &needs)
        {
            self.refuse_restore(crate::start::Failure::NeedsPastLimit { held: past.held, limit: past.limit });
            return;
        }
        let mut work = Queue::uncapped();
        let mut fleet_out = crate::routing::children::route_fleet(self, env, &mut work, fleet::Event::Needs(needs));
        assert!(work.is_empty(), "restored needs start no task work");
        for _ in 0..fleet_out.len() {
            assert!(!self.start_opened(), "only the start can release held hellos");
            self.lifecycle.script_mut().hold(fleet_out.pop().expect("held hello outputs"));
        }
    }

    pub(crate) fn tell_rules(&mut self) {
        let mut facts = Queue::uncapped();
        crate::routing::step::step_authority(
            self,
            authority::Event::Rules(Box::new(self.settings.current.rules().clone())),
            &mut facts,
        );
        assert!(facts.is_empty(), "rules replacement has no policy lifecycle fact");
    }

    fn restored_items(&self) -> List<Item> {
        let count = self.settings.restore.pending.len();
        let mut items = List::with_capacity(count);
        for (&setting, &present) in &self.settings.restore.pending {
            if self.settings.current.changed(setting) && self.settings.current.overlay(setting).is_none() {
                continue;
            }
            let edit = if self.settings.current.overlay(setting).is_some() {
                Edit::Set(self.settings.current.value(setting).expect("stored overlay").clone())
            } else if present {
                Edit::Set(self.settings.restore.defaults.get(&setting).expect("given default").value.clone())
            } else {
                Edit::Removed
            };
            items.push(Item { setting, edit }).expect("release item count");
        }
        items
    }

    fn release_restored_heads(&mut self, env: &Env<Limits>, after: &Map<u32, ()>, out: &mut Queue<Output>) {
        for _ in 0..self.settings.held.heads.len() {
            let mut orphan = None;
            for (&revision, _) in &self.settings.held.heads {
                if !after.contains_key(&revision) {
                    orphan = Some(revision);
                    break;
                }
            }
            if let Some(revision) = orphan {
                let _retained = self.archive_revision(env, revision, out);
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn commit_restored_settings(&mut self, env: &Env<Limits>, room: u32) -> Queue<Output> {
        self.write_restored_settings(env, room).0
    }

    fn prepare_application_release(&mut self, out: &mut Queue<Output>) -> bool {
        if self.lifecycle.restore_failure().is_some() {
            return false;
        }
        // Reference checking sees this release's supplied defaults, while tasks
        // and the held-version plan continue to see the stored overlay.
        if self.settings.restore.position == DefaultsPosition::Stored {
            core::mem::swap(&mut self.settings.current.defaults, &mut self.settings.restore.defaults);
        }
        let prepared = super::application::prepare_start(self);
        if self.settings.restore.position == DefaultsPosition::Stored {
            core::mem::swap(&mut self.settings.current.defaults, &mut self.settings.restore.defaults);
        }
        if !prepared {
            return false;
        }
        if !self.settings.restore.held
            || (self.settings.restore.defaults.is_empty() && !super::application::defaults_changed(self))
        {
            drop(super::application::save_start(self, None, out));
            return false;
        }
        true
    }

    #[expect(clippy::too_many_lines, reason = "the startup decision records each release item and its replaced state")]
    pub(crate) fn write_restored_settings(
        &mut self,
        env: &Env<Limits>,
        room: u32,
    ) -> (Queue<Output>, Option<Deployment>) {
        let mut out = Queue::uncapped();
        if !self.prepare_application_release(&mut out) {
            if self.settings.restore.held {
                self.tell_start_catalogue(&mut out);
            }
            return (out, None);
        }
        let oldest_before = self.settings.current.oldest;
        let previous = self.settings.current.newest();
        let release = self.settings.restore.release.is_some() || super::application::defaults_changed(self);
        if release && previous.checked_add(1).is_none() {
            let _refused = self.refuse_settings(Failure { setting: Setting::Rules, fault: Fault::Count, detail: None });
            return (out, None);
        }
        if release && !crate::routing::settings::dispatch::withdrawal_room(self, None) {
            let _refused = self.refuse_settings(Failure { setting: Setting::Rules, fault: Fault::Count, detail: None });
            return (out, None);
        }
        let newest = if release { previous.checked_add(1).expect("release number preflighted") } else { previous };
        let reserve = if release { super::withdrawal_writes(&env.limits).expect("withdrawal room") } else { 0 };
        let items = self.restored_items();
        let mut workers_changed = false;
        let mut providers_changed = false;
        for item in &items {
            match item.setting {
                Setting::Worker(_) => workers_changed = true,
                Setting::Provider(_) => providers_changed = true,
                Setting::Charter(_)
                | Setting::Template(_)
                | Setting::Policy(_)
                | Setting::Rules
                | Setting::Limits
                | Setting::Application { .. }
                | Setting::ProjectPolicy { .. }
                | Setting::Model(_) => {}
            }
        }
        let mut after = Map::with_capacity(env.limits.settings.revisions.checked_add(1).expect("held names"));
        for (&revision, _) in &self.settings.held.heads {
            if self.tasks.holders(revision) > 0 {
                after.insert(revision, ()).expect("restored held names");
            }
        }
        let keep_previous = release && self.tasks.holders(previous) > 0;
        if keep_previous {
            after.insert(previous, ()).expect("previous newest name");
        }
        let given = match self.settings.restore.position {
            DefaultsPosition::Stored => Some(&self.settings.restore.defaults),
            DefaultsPosition::Given => None,
        };
        let version_items =
            super::charters::version_items(&self.settings.current, items.as_slice(), given, &env.limits);
        let plan = self.settings.held.plan_release(&self.settings.current, &version_items, newest, &after, &env.limits);
        if after.len() > env.limits.settings.revisions {
            self.refuse_held(HeldLimit::Revisions, after.len(), env.limits.settings.revisions);
            return (out, None);
        }
        if plan.versions() > env.limits.settings.versions {
            self.refuse_held(HeldLimit::Versions, plan.versions(), env.limits.settings.versions);
            return (out, None);
        }
        // No writes leave a refused start. Archive orphan heads and apply the
        // single preflighted version plan before bounded history pruning.
        self.release_restored_heads(env, &after, &mut out);
        self.settings.held.retain(&self.settings.current, &plan, &mut out);
        drop(plan);
        if keep_previous {
            self.settings
                .held
                .heads
                .insert(previous, self.settings.current.head.clone())
                .expect("release heads preflighted");
        }
        let delegation = if self.settings.restore.position == DefaultsPosition::Stored {
            core::mem::swap(&mut self.settings.current.defaults, &mut self.settings.restore.defaults);
            let delegation = Deployment::released(self, &self.settings.restore.defaults, &env.limits);
            self.settings.unnamed = jig_domain_core_vocabulary::settings::names::restore(&mut self.settings.current);
            Some(delegation)
        } else {
            None
        };
        if release {
            self.settings.current.head = Head {
                number: newest,
                against: previous,
                at: env.wall,
                by: Decider::Release,
                proposal: None,
                moved: false,
            };
        }
        let mut defaults = List::with_capacity(self.settings.restore.pending.len());
        for (&setting, &present) in &self.settings.restore.pending {
            let write = if present {
                let default = self.settings.current.defaults.get_mut(&setting).expect("given default");
                default.revision = newest;
                save(Record::Default { setting, default: default.clone() })
            } else {
                Write::Erase(crate::Key::Core(CoreKey::Settings(Key::Default(setting))))
            };
            defaults.push(write).expect("default differences");
        }
        for item in &items {
            if self.settings.current.overlay(item.setting).is_some() {
                for write in
                    super::charters::stamp(&mut self.settings.current, core::slice::from_ref(item), newest).into_boxed()
                {
                    out.push(Output::Port(Request::Write(write)));
                }
            }
        }
        let mut implicit = List::with_capacity(env.limits.tasks.charters);
        for item in version_items {
            if super::check::edit(items.as_slice(), item.setting).is_none() {
                implicit.push(item).expect("implicit release charter count");
            }
        }
        for write in super::charters::stamp(&mut self.settings.current, implicit.as_slice(), newest).into_boxed() {
            out.push(Output::Port(Request::Write(write)));
        }
        self.settings.refresh_models();
        super::charters::rebuild(&mut self.settings.current, &env.limits);
        self.tell_start_catalogue(&mut out);
        let saved_revision = if release { Some(newest) } else { None };
        let applications = super::application::save_start(self, saved_revision, &mut out);
        let revision = if release {
            let mut recorded = List::with_capacity(items.len());
            for item in items.into_boxed() {
                recorded
                    .push(super::RevisionItem {
                        setting: item.setting,
                        edit: item.edit.clone(),
                        replaced: match &item.edit {
                            Edit::Set(super::Value::Overlay(overlay)) => {
                                super::Replaced::Value(super::Value::Overlay(overlay.clone()))
                            }
                            Edit::Set(_) | Edit::Removed | Edit::Reset => super::Replaced::Default,
                        },
                    })
                    .expect("release revision items");
            }
            Some(Revision { head: self.settings.current.head.clone(), items: recorded.into_boxed(), applications })
        } else {
            None
        };
        let (writes, oldest) = revision_writes_with_hold(
            revision,
            defaults,
            self.settings.current.oldest,
            self.settings.current.keys,
            (newest, env.limits.settings.history),
            room.saturating_sub(reserve).saturating_sub(out.len()),
            keep_previous,
        );
        self.settings.current.oldest = oldest;
        let before = oldest.max(newest.saturating_sub(env.limits.settings.history)).max(1);
        if erased_revision(&writes, before) {
            forget_replaced(self, before, &mut out);
        }
        for write in writes.into_boxed() {
            out.push(Output::Port(Request::Write(write)));
        }
        // Archive-only starts still save their changed history extent.
        self.finish_extent(oldest_before, &mut out);
        if providers_changed {
            self.tell_providers(&mut out);
        }
        if workers_changed {
            self.tell_workers(&env.limits, &mut out);
        }
        self.tell_replaced_settings(env, true, true);
        if release {
            crate::routing::settings::dispatch::withdraw_stale(self, env, &mut out, None);
        }
        self.settings.restore = Restore::new(&env.limits);
        self.settings.restore.ready = true;
        self.settings.restore.catalogue_told = true;
        self.settings.restore.applications = super::application::Starting::Saved;
        (out, delegation)
    }
}
fn save(record: Record) -> Write {
    Write::Save(crate::Record::Core(CoreRecord::Settings(record)))
}

/// A revision's writes and bounded history pruning, shared with changing settings.
/// `room` excludes the deployment header which the journal's root adds.
#[must_use]
pub fn revision_writes(
    revision: Option<Revision>,
    defaults: List<Write>,
    oldest: u32,
    keys: u64,
    newest: u32,
    history: u32,
    room: u32,
) -> (List<Write>, u32) {
    revision_writes_with_hold(revision, defaults, oldest, keys, (newest, history), room, false)
}

pub(crate) fn revision_writes_with_hold(
    revision: Option<Revision>,
    defaults: List<Write>,
    mut oldest: u32,
    keys: u64,
    history: (u32, u32),
    room: u32,
    keep_previous: bool,
) -> (List<Write>, u32) {
    let (newest, history) = history;
    let mut writes = List::with_capacity(room);
    for write in defaults.into_boxed() {
        writes.push(write).expect("settings commit preflight");
    }
    if let Some(revision) = revision {
        let previous = revision.head.against;
        if previous != 0 && !keep_previous {
            if previous >= newest.saturating_sub(history).max(1) {
                writes.push(Write::CopySettingsRevision(previous)).expect("revision archive room");
                if oldest == 0 {
                    oldest = previous;
                }
            }
            writes
                .push(Write::Erase(crate::Key::Core(CoreKey::Settings(Key::Held(previous)))))
                .expect("old held row erase room");
        }
        writes.push(save(Record::Revision { history: false, revision })).expect("new held row room");
    }
    let cutoff = newest.saturating_sub(history).max(1);
    let pruning = oldest != 0 && oldest < cutoff;
    let changed = !writes.is_empty();
    if changed || pruning {
        let begin = oldest;
        for _ in begin..cutoff {
            if oldest == 0 || writes.room() <= 1 {
                break;
            }
            writes
                .push(Write::Erase(crate::Key::Core(CoreKey::Settings(Key::History(oldest)))))
                .expect("prune room reserved");
            oldest = oldest.checked_add(1).expect("bounded old revision");
        }
        writes.push(save(Record::Extent { oldest, keys })).expect("extent room reserved");
    }
    (writes, oldest)
}

fn check_agent_run_names(names: &[AgentRunNames]) -> Result<(), crate::start::Failure> {
    use crate::start::AgentRunNamesFault as Fault;
    if let Some(extra) = names.get(usize_of(AGENT_RUN_NAMES)) {
        return Err(run_names_failure(&extra.charter, Fault::Count { bound: AGENT_RUN_NAMES }));
    }
    let mut keys = Set::with_capacity(u32::try_from(names.len()).expect("run names count checked"));
    for entry in names {
        let key = entry.charter.as_ref();
        if !is_name(key) {
            return Err(run_names_failure(key, Fault::CharterName));
        }
        if !entry.runs.is_valid() {
            return Err(run_names_failure(key, Fault::RunNames));
        }
        if !keys.insert(key).expect("run names count checked") {
            return Err(run_names_failure(key, Fault::Duplicate));
        }
    }
    Ok(())
}

fn run_names_failure(charter: &[u8], fault: crate::start::AgentRunNamesFault) -> crate::start::Failure {
    let prefix = charter.get(..usize_of(NAME_BYTES)).unwrap_or(charter);
    crate::start::Failure::AgentRunNames { charter: prefix.into(), fault }
}

pub(crate) fn first_start(core: &mut Core, env: &Env<Limits>, out: &mut Queue<Output>) -> bool {
    if core.refuse_numbers() {
        return false;
    }
    if let Err(failure) =
        super::check(&core.settings.current, &core.settings.configured, core.config.connectors(), &env.limits)
    {
        let _request = core.refuse_settings(failure);
        return false;
    }
    assert!(super::application::defaults_received(core), "first-start defaults received before seeding");
    if !super::application::prepare_start(core) {
        return false;
    }
    core.settings.restore.ready = true;
    core.settings.restore.held = true;
    core.settings.restore.extent = true;
    core.settings.restore.pending = Map::with_capacity(core.settings.restore.pending.capacity());
    core.settings.restore.release = None;
    core.settings.current.head.at = env.wall;
    core.tell_start_catalogue(out);
    for (&setting, default) in &core.settings.current.defaults {
        out.push(Output::Port(Request::Write(save(Record::Default { setting, default: default.clone() }))));
    }
    let applications = super::application::save_start(core, Some(1), out);
    out.push(Output::Port(Request::Write(save(Record::Revision {
        history: false,
        revision: Revision { head: core.settings.current.head.clone(), items: Box::new([]), applications },
    }))));
    out.push(Output::Port(Request::Write(save(Record::Extent { oldest: 0, keys: core.settings.current.keys }))));
    true
}

/// Erasing history and its connector values belongs to one decision (domain/engine/settings.md, 10).
pub(crate) fn forget_replaced(core: &Core, before: u32, out: &mut Queue<Output>) {
    let mut connectors = Map::with_capacity(u32::try_from(core.settings.kinds.len()).expect("declared kinds"));
    for kind in &core.settings.kinds {
        connectors.insert(kind.connector, ()).expect("kind owners");
    }
    for (&connector, ()) in &connectors {
        out.push(Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Settings(contract::settings::Ask::ForgetReplaced { before: u64::from(before) }),
        )));
    }
}
/// Notify only when a record fell outside retained history, including the old newest.
pub(crate) fn erased_revision(writes: &List<Write>, before: u32) -> bool {
    for write in writes {
        match write {
            Write::Erase(crate::Key::Core(CoreKey::Settings(Key::History(_)))) => return true,
            Write::Erase(crate::Key::Core(CoreKey::Settings(Key::Held(revision)))) if *revision < before => {
                return true;
            }
            Write::Save(_)
            | Write::Erase(_)
            | Write::Wires
            | Write::CopySettingsRevision(_)
            | Write::DropHistory { .. }
            | Write::Output { .. }
            | Write::DropTranscript { .. } => {}
        }
    }
    false
}
