//! Settings values, revisions and bounds (jig/docs/design/domain/engine/settings.md).
pub mod application;
pub mod catalogue;
pub mod change;
pub mod charter_room;
pub mod charters;
pub use charters::Document;
pub mod check;
pub mod fleet_needs;
pub mod models;
pub mod names;
pub mod overlays;
mod overrides;
pub use overrides::{OVERRIDE_NAME_BYTES, OVERRIDE_REASON_BYTES, OVERRIDES, Override, OverrideFault, check_overrides};
pub mod preview;
pub mod project_charters;
pub use project_charters::{ComposedCharter, ProjectCharter, ProjectCharters, ProjectChartersFault};
pub mod providers;
pub mod revisions;
pub mod templates;
pub mod workers;
use crate::{Charter, ConfiguredPolicy, Template};
use alloc::boxed::Box;
pub use application::{Kind, KindScope};
pub use catalogue::{CatalogueModel, ModelSource};
pub use change::change_shape;
pub use check::check_change;
use jig_domain_authority as authority;
use jig_domain_people as people;
pub use models::{model_bit, moves, remap};
pub use overlays::{Overlay, overlaid};
pub use providers::{
    ENDPOINTS, Endpoint, EndpointAddress, Header, PROVIDERS, Provider, ProviderSetting, Registration, Transport,
};
pub use revisions::history_copy;
use skein_lib::{List, Map, Wall};
pub use workers::WorkerSetting;

pub use people::{NUMBERS, Running, STOCK_NUMBERS, Setting, SettingFault as Fault};
/// A party's setting value (jig/docs/design/domain/engine/settings.md, 1, jig/docs/design/domain/engine/settings-application.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Value {
    Charter(Box<Charter>),
    Overlay(Box<Overlay>),
    Template(Box<Template>),
    Policy(Box<ConfiguredPolicy>),
    Rules(Box<authority::Rules>),
    Limits(Box<[Override]>),
    Model(Box<CatalogueModel>),
    Worker(Box<WorkerSetting>),
    Provider(Box<ProviderSetting>),
    Application(Box<[u8]>),
}
impl Value {
    #[must_use]
    pub fn name(&self) -> Option<&[u8]> {
        match self {
            Self::Charter(value) => value.name.as_deref(),
            Self::Template(value) => value.name.as_deref(),
            Self::Policy(value) => value.name.as_deref(),
            Self::Overlay(_)
            | Self::Rules(_)
            | Self::Limits(_)
            | Self::Model(_)
            | Self::Worker(_)
            | Self::Provider(_)
            | Self::Application(_) => None,
        }
    }

    pub fn set_name(&mut self, name: Option<&[u8]>) {
        if self.name() == name {
            return;
        }
        let name = match name {
            Some(name) => Some(skein_lib::bytes::copy_of(name)),
            None => None,
        };
        match self {
            Self::Charter(value) => value.name = name,
            Self::Template(value) => value.name = name,
            Self::Policy(value) => value.name = name,
            Self::Overlay(_)
            | Self::Rules(_)
            | Self::Limits(_)
            | Self::Model(_)
            | Self::Worker(_)
            | Self::Provider(_)
            | Self::Application(_) => {}
        }
    }

    #[must_use]
    pub fn as_limits(&self) -> Option<&[Override]> {
        match self {
            Self::Limits(value) => Some(value),
            Self::Charter(_)
            | Self::Overlay(_)
            | Self::Template(_)
            | Self::Policy(_)
            | Self::Rules(_)
            | Self::Model(_)
            | Self::Worker(_)
            | Self::Provider(_)
            | Self::Application(_) => None,
        }
    }
    #[must_use]
    pub fn as_provider(&self) -> Option<&ProviderSetting> {
        match self {
            Self::Provider(value) => Some(value),
            Self::Limits(_)
            | Self::Charter(_)
            | Self::Overlay(_)
            | Self::Template(_)
            | Self::Policy(_)
            | Self::Rules(_)
            | Self::Model(_)
            | Self::Worker(_)
            | Self::Application(_) => None,
        }
    }
    #[must_use]
    pub fn as_worker(&self) -> Option<&WorkerSetting> {
        match self {
            Self::Worker(value) => Some(value),
            Self::Limits(_)
            | Self::Charter(_)
            | Self::Overlay(_)
            | Self::Template(_)
            | Self::Policy(_)
            | Self::Rules(_)
            | Self::Model(_)
            | Self::Provider(_)
            | Self::Application(_) => None,
        }
    }
    #[must_use]
    pub fn as_model(&self) -> Option<&CatalogueModel> {
        match self {
            Self::Model(value) => Some(value),
            Self::Charter(_)
            | Self::Overlay(_)
            | Self::Template(_)
            | Self::Policy(_)
            | Self::Rules(_)
            | Self::Limits(_)
            | Self::Worker(_)
            | Self::Provider(_)
            | Self::Application(_) => None,
        }
    }
    #[must_use]
    pub fn as_charter(&self) -> Option<&Charter> {
        match self {
            Self::Charter(value) => Some(value),
            Self::Overlay(_)
            | Self::Template(_)
            | Self::Policy(_)
            | Self::Rules(_)
            | Self::Limits(_)
            | Self::Model(_)
            | Self::Worker(_)
            | Self::Provider(_)
            | Self::Application(_) => None,
        }
    }
    #[must_use]
    pub fn as_template(&self) -> Option<&Template> {
        match self {
            Self::Template(value) => Some(value),
            Self::Overlay(_)
            | Self::Charter(_)
            | Self::Policy(_)
            | Self::Rules(_)
            | Self::Limits(_)
            | Self::Model(_)
            | Self::Worker(_)
            | Self::Provider(_)
            | Self::Application(_) => None,
        }
    }
    #[must_use]
    pub fn as_policy(&self) -> Option<&ConfiguredPolicy> {
        match self {
            Self::Policy(value) => Some(value),
            Self::Charter(_)
            | Self::Overlay(_)
            | Self::Template(_)
            | Self::Rules(_)
            | Self::Limits(_)
            | Self::Model(_)
            | Self::Worker(_)
            | Self::Provider(_)
            | Self::Application(_) => None,
        }
    }
    #[must_use]
    pub fn as_rules(&self) -> Option<&authority::Rules> {
        match self {
            Self::Rules(value) => Some(value),
            Self::Charter(_)
            | Self::Overlay(_)
            | Self::Template(_)
            | Self::Policy(_)
            | Self::Model(_)
            | Self::Limits(_)
            | Self::Worker(_)
            | Self::Provider(_)
            | Self::Application(_) => None,
        }
    }
}
#[derive(Debug)]
pub struct Defaults {
    /// Executors brought at startup to changed rules and configured policies, live project policies,
    /// and live tasks. This list is not part of the stored settings.
    pub brought: Box<[authority::Executor]>,
    pub charters: Box<[Charter]>,
    pub templates: Box<[Template]>,
    pub policies: Map<u32, ConfiguredPolicy>,
    pub rules: authority::Rules,
    pub limits: Box<[Override]>,
    pub models: Box<[CatalogueModel]>,
    pub workers: Box<[WorkerSetting]>,
    pub providers: Box<[ProviderSetting]>,
}
impl Clone for Defaults {
    fn clone(&self) -> Self {
        let mut policies = Map::with_capacity(self.policies.capacity());
        for (key, value) in &self.policies {
            policies.insert(*key, value.clone()).expect("configuration policies fit their original capacity");
        }
        Self {
            brought: self.brought.clone(),
            charters: self.charters.clone(),
            templates: self.templates.clone(),
            policies,
            rules: self.rules.clone(),
            limits: self.limits.clone(),
            models: self.models.clone(),
            workers: self.workers.clone(),
            providers: self.providers.clone(),
        }
    }
}
/// What a start brought of `Defaults::brought`, and where it could not
/// (jig/docs/design/domain/engine/settings-store.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Brought {
    /// Executors some holder gained, in `Defaults::brought`'s order.
    pub executors: Box<[authority::Executor]>,
    /// Settings that gained one, ascending as `Setting` orders.
    pub gained: Box<[Setting]>,
    /// Live tasks that gained one.
    pub tasks: u32,
    /// Each list left lacking one it was to gain, ascending by `Lacking`.
    pub left: Box<[Left]>,
}

// The start report's shared contract defines a default empty result.
impl core::default::Default for Brought {
    fn default() -> Self {
        Self { executors: Box::new([]), gained: Box::new([]), tasks: 0, left: Box::new([]) }
    }
}

/// A list a start could not bring every executor to.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Left {
    pub list: Lacking,
    /// The executors it lacks and was to gain, in `Defaults::brought`'s order.
    pub executors: Box<[authority::Executor]>,
    /// Its own bound, or its setting's widened value failed its check and was kept whole.
    pub why: LeftBy,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Lacking {
    /// A rules or policy ceiling.
    Ceiling(Setting),
    /// One of a policy's roles, by number.
    Role { setting: Setting, role: u32 },
    /// A live task's delegation.
    Task(u64),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LeftBy {
    /// `authority.executors` for a setting's list, `tasks.executor_kinds` for a task's.
    Bound,
    Check,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Default {
    pub value: Value,
    pub revision: u32,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Changed {
    pub value: Option<Value>,
    pub revision: u32,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Edit {
    Set(Value),
    Removed,
    Reset,
}
/// What an item replaced (jig/docs/design/domain/engine/settings.md, 10).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Replaced {
    Value(Value),
    Default,
    Removed,
    NotOffered,
}
/// A revision's item and what it replaced (jig/docs/design/domain/engine/settings.md, 10).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RevisionItem {
    pub setting: Setting,
    pub edit: Edit,
    pub replaced: Replaced,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Item {
    pub setting: Setting,
    pub edit: Edit,
}
/// Projects named by a proposal's items (jig/docs/design/domain/engine/settings-proposals.md, 1).
pub const PROPOSAL_PROJECTS: u32 = 32;
#[must_use]
pub fn touched_projects(items: &[Item]) -> List<u32> {
    proposal_projects(items, &[])
}
fn proposal_projects(items: &[Item], applications: &[application::Recorded]) -> List<u32> {
    let mut projects = skein_lib::Set::with_capacity(PROPOSAL_PROJECTS);
    for item in items {
        let project = match item.setting {
            Setting::Application { scope: 0, .. }
            | Setting::Charter(_)
            | Setting::Template(_)
            | Setting::Policy(_)
            | Setting::Provider(_)
            | Setting::Worker(_)
            | Setting::Model(_)
            | Setting::Rules
            | Setting::Limits => continue,
            Setting::Application { scope, .. } => scope,
            Setting::ProjectPolicy { project } => project,
        };
        include_project(&mut projects, project);
    }
    for item in applications {
        if item.scope != 0 {
            include_project(&mut projects, item.scope);
        }
    }
    let mut result = List::with_capacity(PROPOSAL_PROJECTS);
    for project in &projects {
        result.push(*project).expect("bounded touched projects");
    }
    result
}
fn include_project(projects: &mut skein_lib::Set<u32>, project: u32) {
    if let Err(project) = projects.insert(project) {
        let last = *projects.last().expect("full project set");
        if project < last {
            assert!(projects.remove(&last), "greatest project is held");
            projects.insert(project).expect("removed greatest project");
        }
    }
}

#[derive(Hash, Debug, PartialEq, Eq)]
pub struct Change {
    pub against: u32,
    pub items: Box<[Item]>,
    pub running: Running,
}
#[derive(Hash, Debug, PartialEq, Eq)]
pub struct Proposed {
    pub against: u32,
    pub items: Box<[Item]>,
    pub reason: Box<[u8]>,
}
impl Proposed {
    /// Digest the complete typed proposal, independent of the source encoding.
    #[must_use]
    pub fn digest(&self) -> [u8; 32] {
        skein_lib::state_digest(self)
    }

    /// Name this set in a run's operation and carry its value beside it.
    #[must_use]
    pub fn into_act_parts(self) -> (jig_domain_contract::ops::Op, crate::Carrying) {
        use jig_domain_contract::ops::{Op, Proposed};
        let proposed = Proposed::Settings { against: self.against, digest: self.digest() };
        let op = Op::Propose { proposed, reason: self.reason.clone(), as_holder: false };
        (op, crate::Carrying::Proposed(Box::new(self)))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Decider {
    FirstStart,
    Release,
    Party(u64),
    List { provider: u32 },
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Head {
    pub number: u32,
    pub against: u32,
    pub at: Wall,
    pub by: Decider,
    pub proposal: Option<(people::Proposer, u32)>,
    pub moved: bool,
}
/// A stored catalogue's identity; revision indices are relative to these names.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ModelName {
    pub name: Box<[u8]>,
    pub efforts: Box<[Box<[u8]>]>,
}
#[must_use]
pub fn model_names(models: &[crate::Model]) -> Box<[ModelName]> {
    let mut names = List::with_capacity(u32::try_from(models.len()).expect("configured model count"));
    for model in models {
        names.push(ModelName { name: model.name.clone(), efforts: model.efforts.clone() }).expect("model count");
    }
    names.into_boxed()
}
/// A revision and the state each item replaced (jig/docs/design/domain/engine/settings.md, 10).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Revision {
    pub head: Head,
    pub items: Box<[RevisionItem]>,
    pub applications: Box<[application::RevisionRecorded]>,
}
/// A failed setting check, retaining bounded document facts when applicable (domain/engine/settings.md, 9).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Failure {
    pub setting: Setting,
    pub fault: Fault,
    /// The document member and rule, when a charter document fails.
    pub detail: Option<people::SettingDetail>,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Limits {
    pub revisions: u32,
    pub versions: u32,
    pub history: u32,
    pub proposals: u32,
    pub alternatives: u32,
    pub permissions: u32,
}

/// Addresses sort in the same order as the store's tag 8 subfamilies, then tag 9.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Key {
    Default(Setting),
    Changed(Setting),
    Held(u32),
    Charter { charter: u32, revision: u32 },
    Proposal { proposer: people::Proposer, proposal: u32 },
    Extent,
    ProjectCharters { project: u32, revision: u64 },
    History(u32),
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CharterVersion {
    pub overlay: Option<Box<Overlay>>,
    pub charter: Option<Box<Charter>>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Proposal {
    pub key: Option<u64>,
    pub against: u32,
    pub items: Box<[Item]>,
    pub applications: Box<[application::Recorded]>,
}
impl Proposal {
    /// Project scopes survive application values being kept by their connector (17.5–17.6).
    #[must_use]
    pub fn projects(&self) -> List<u32> {
        proposal_projects(&self.items, &self.applications)
    }
}

/// A target charter takes its default model choices, hosts and tools from this source.
/// The target's other defaults and any explicit overrides remain its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CharterCapabilities {
    pub target: u32,
    pub source: u32,
}

impl CharterCapabilities {
    pub(crate) fn inherit(target: &mut Charter, source: &Charter) {
        target.hosts = source.hosts;
        target.policy.model.clone_from(&source.policy.model);
        target.policy.alternatives.clone_from(&source.policy.alternatives);
        target.policy.tools = source.policy.tools;
        target.policy.inspect = source.policy.inspect;
        target.policy.modify = source.policy.modify;
        target.policy.shell = source.policy.shell;
        target.policy.agents = source.policy.agents;
    }
}

/// Defaults and changes own set values; resolved charters cache the catalogue.
/// Revision history stays in the store.
#[derive(Hash, Debug)]
pub struct Current {
    pub fixed_providers: Box<[ProviderSetting]>,
    pub resolved: Map<u32, Charter>,
    pub charter_capabilities: Option<CharterCapabilities>,
    pub defaults: Map<Setting, Default>,
    pub changes: Map<Setting, Changed>,
    pub applications: Map<Setting, application::State>,
    pub head: Head,
    pub oldest: u32,
    pub keys: u64,
}
impl Current {
    #[must_use]
    pub fn new(mut defaults: Defaults, limits: &crate::Limits, kinds: &[Kind]) -> Self {
        let mut values = Map::with_capacity(capacity(limits).expect("settings count"));
        for provider in defaults.providers {
            let number = provider.provider.number;
            let previous = values
                .insert(Setting::Provider(number), Default { value: Value::Provider(Box::new(provider)), revision: 1 })
                .expect("default provider bound");
            assert!(previous.is_none(), "unique default provider");
        }
        for worker in defaults.workers {
            let previous = values
                .insert(Setting::Worker(worker.number), Default { value: Value::Worker(Box::new(worker)), revision: 1 })
                .expect("default worker bound");
            assert!(previous.is_none(), "unique default worker");
        }
        for model in defaults.models {
            let previous = values
                .insert(Setting::Model(model.number), Default { value: Value::Model(Box::new(model)), revision: 1 })
                .expect("default model bound");
            assert!(previous.is_none(), "unique default model");
        }
        for charter in defaults.charters {
            let previous = values
                .insert(
                    Setting::Charter(charter.number),
                    Default { value: Value::Charter(Box::new(charter)), revision: 1 },
                )
                .expect("default charter bound");
            assert!(previous.is_none(), "unique default charter");
        }
        for template in defaults.templates {
            let previous = values
                .insert(
                    Setting::Template(template.number),
                    Default { value: Value::Template(Box::new(template)), revision: 1 },
                )
                .expect("default template bound");
            assert!(previous.is_none(), "unique default template");
        }
        for _ in 0..defaults.policies.len() {
            let number = *defaults.policies.first().expect("default policy count").0;
            let policy = defaults.policies.remove(&number).expect("default policy");
            values
                .insert(Setting::Policy(number), Default { value: Value::Policy(Box::new(policy)), revision: 1 })
                .expect("default policy bound");
        }
        values
            .insert(Setting::Rules, Default { value: Value::Rules(Box::new(defaults.rules)), revision: 1 })
            .expect("rules slot");
        values
            .insert(Setting::Limits, Default { value: Value::Limits(defaults.limits), revision: 1 })
            .expect("limits slot");
        Self {
            defaults: values,
            fixed_providers: Box::new([]),
            resolved: Map::with_capacity(limits.tasks.charters),
            charter_capabilities: None,
            applications: Map::with_capacity(application::capacity(kinds, limits).expect("application settings count")),
            changes: Map::with_capacity(capacity(limits).expect("settings count")),
            head: Head {
                number: 1,
                against: 0,
                at: Wall::EPOCH,
                by: Decider::FirstStart,
                proposal: None,
                moved: false,
            },
            oldest: 0,
            keys: 1,
        }
    }
    #[must_use]
    pub fn value(&self, setting: Setting) -> Option<&Value> {
        match self.changes.get(&setting) {
            Some(change) => change.value.as_ref(),
            None => match self.defaults.get(&setting) {
                Some(default) => Some(&default.value),
                None => None,
            },
        }
    }
    /// The current value and the origin it follows, including explicit removal.
    #[must_use]
    pub fn lookup(&self, setting: Setting) -> (Option<&Value>, Option<(bool, u32)>) {
        match self.changes.get(&setting) {
            Some(change) => (change.value.as_ref(), Some((true, change.revision))),
            None => match self.defaults.get(&setting) {
                Some(default) => (Some(&default.value), Some((false, default.revision))),
                None => (None, None),
            },
        }
    }
    /// The state before an edit (jig/docs/design/domain/engine/settings.md, 10).
    #[must_use]
    pub fn replaced(&self, setting: Setting) -> Replaced {
        match self.lookup(setting) {
            (Some(value), Some((true, _))) => Replaced::Value(value.clone()),
            (None, Some((true, _))) => Replaced::Removed,
            (_, Some((false, _))) => Replaced::Default,
            (_, None) => Replaced::NotOffered,
        }
    }
    #[must_use]
    pub fn default_value(&self, setting: Setting) -> Option<&Value> {
        match self.defaults.get(&setting) {
            Some(default) => Some(&default.value),
            None => None,
        }
    }
    #[must_use]
    pub fn charter(&self, number: u32) -> Option<&Charter> {
        if self.inherits_capabilities(number) || self.overlay(Setting::Charter(number)).is_some() {
            self.resolved.get(&number)
        } else {
            self.value(Setting::Charter(number))?.as_charter()
        }
    }
    #[must_use]
    pub fn inherits_capabilities(&self, number: u32) -> bool {
        match self.charter_capabilities {
            Some(link) => link.target == number,
            None => false,
        }
    }
    /// Assemble the charter in the settings set being judged, before catalogue resolution.
    #[must_use]
    pub fn made_charter(&self, number: u32, defaults: bool, items: &[Item]) -> Option<Charter> {
        self.charter_from(number, defaults, items, &self.defaults)
    }
    /// The charter a release will assemble once its supplied defaults replace the stored ones.
    #[must_use]
    pub fn released_charter(&self, number: u32, given: &Map<Setting, Default>) -> Option<Charter> {
        self.charter_from(number, false, &[], given)
    }
    fn charter_from(
        &self,
        number: u32,
        defaults: bool,
        items: &[Item],
        supplied: &Map<Setting, Default>,
    ) -> Option<Charter> {
        let setting = Setting::Charter(number);
        let (value, explicit) = self.charter_value(setting, defaults, items, supplied)?;
        let mut charter = match value {
            Value::Charter(charter) if explicit => return Some(charter.as_ref().clone()),
            Value::Charter(charter) => charter.as_ref().clone(),
            Value::Overlay(_) => supplied.get(&setting)?.value.as_charter()?.clone(),
            Value::Template(_)
            | Value::Policy(_)
            | Value::Rules(_)
            | Value::Model(_)
            | Value::Limits(_)
            | Value::Provider(_)
            | Value::Worker(_)
            | Value::Application(_) => return None,
        };
        if let Some(link) = self.charter_capabilities
            && number == link.target
            && link.source != number
            && let Some((source, _)) = self.charter_value(Setting::Charter(link.source), defaults, items, supplied)
        {
            if let Some(source) = source.as_charter() {
                CharterCapabilities::inherit(&mut charter, source);
            } else if let Value::Overlay(overlay) = source
                && let Some(base) = supplied.get(&Setting::Charter(link.source))
                && let Some(base) = base.value.as_charter()
            {
                CharterCapabilities::inherit(&mut charter, &overlaid(base, overlay));
            }
        }
        if let Value::Overlay(overlay) = value {
            charter = overlaid(&charter, overlay);
        }
        Some(charter)
    }
    fn charter_value<'a>(
        &'a self,
        setting: Setting,
        defaults: bool,
        items: &'a [Item],
        supplied: &'a Map<Setting, Default>,
    ) -> Option<(&'a Value, bool)> {
        match check::edit(items, setting) {
            Some(Edit::Set(value)) => return Some((value, true)),
            Some(Edit::Removed) => return None,
            None if !defaults => {
                if let Some(change) = self.changes.get(&setting) {
                    return Some((change.value.as_ref()?, true));
                }
            }
            Some(Edit::Reset) | None => {}
        }
        Some((&supplied.get(&setting)?.value, false))
    }
    #[must_use]
    pub fn overlay(&self, setting: Setting) -> Option<&Overlay> {
        match self.value(setting) {
            Some(Value::Overlay(overlay)) => Some(overlay),
            Some(
                Value::Charter(_)
                | Value::Template(_)
                | Value::Policy(_)
                | Value::Rules(_)
                | Value::Provider(_)
                | Value::Limits(_)
                | Value::Worker(_)
                | Value::Model(_)
                | Value::Application(_),
            )
            | None => None,
        }
    }
    #[must_use]
    pub fn resolved_charter(&self, number: u32) -> Option<&Charter> {
        match self.resolved.get(&number) {
            Some(charter) => Some(charter),
            None => self.charter(number),
        }
    }
    #[must_use]
    pub fn template(&self, number: u32) -> Option<&Template> {
        self.value(Setting::Template(number))?.as_template()
    }
    #[must_use]
    pub fn policy(&self, number: u32) -> Option<&ConfiguredPolicy> {
        self.value(Setting::Policy(number))?.as_policy()
    }
    #[must_use]
    pub fn rules(&self) -> &authority::Rules {
        match self.value(Setting::Rules) {
            Some(Value::Rules(value)) => value,
            Some(
                Value::Charter(_)
                | Value::Overlay(_)
                | Value::Template(_)
                | Value::Policy(_)
                | Value::Provider(_)
                | Value::Worker(_)
                | Value::Model(_)
                | Value::Limits(_)
                | Value::Application(_),
            )
            | None => {
                unreachable!("checked settings always offer rules")
            }
        }
    }
    #[must_use]
    pub const fn newest(&self) -> u32 {
        self.head.number
    }
    #[must_use]
    pub const fn newest_head(&self) -> &Head {
        &self.head
    }
    #[must_use]
    pub const fn oldest(&self) -> u32 {
        self.oldest
    }
    #[must_use]
    pub fn changed(&self, setting: Setting) -> bool {
        self.changes.get(&setting).is_some()
    }
    /// Ordered setting names; this scratch holds no values.
    #[must_use]
    pub fn offered(&self) -> List<Setting> {
        offered(&self.defaults, &self.changes)
    }
    #[must_use]
    pub fn offered_charters(&self) -> Box<[u32]> {
        let names = self.offered();
        let mut numbers = List::with_capacity(names.len());
        for &setting in &names {
            match setting {
                Setting::Charter(number) => numbers.push(number).expect("offered charter count"),
                Setting::Template(_)
                | Setting::Policy(_)
                | Setting::Provider(_)
                | Setting::Worker(_)
                | Setting::Model(_)
                | Setting::Rules
                | Setting::Limits
                | Setting::ProjectPolicy { .. }
                | Setting::Application { .. } => {}
            }
        }
        numbers.into_boxed()
    }
    #[must_use]
    pub fn offered_templates(&self) -> Box<[u32]> {
        let names = self.offered();
        let mut numbers = List::with_capacity(names.len());
        for &setting in &names {
            match setting {
                Setting::Template(number) => numbers.push(number).expect("offered template count"),
                Setting::Charter(_)
                | Setting::Policy(_)
                | Setting::Provider(_)
                | Setting::Worker(_)
                | Setting::Model(_)
                | Setting::Rules
                | Setting::Limits
                | Setting::ProjectPolicy { .. }
                | Setting::Application { .. } => {}
            }
        }
        numbers.into_boxed()
    }
}
#[must_use]
pub fn capacity(limits: &crate::Limits) -> Option<u32> {
    limits
        .tasks
        .charters
        .checked_add(limits.templates)?
        .checked_add(limits.authority.projects)?
        .checked_add(2)?
        .checked_add(jig_domain_tasks::MODELS)?
        .checked_add(limits.fleet.configured_workers)?
        .checked_add(PROVIDERS)
}
fn offered(defaults: &Map<Setting, Default>, changes: &Map<Setting, Changed>) -> List<Setting> {
    let mut names =
        Map::with_capacity(defaults.capacity().checked_add(changes.capacity()).expect("settings scratch count"));
    for (&setting, _) in defaults {
        names.insert(setting, ()).expect("default names");
    }
    for (&setting, _) in changes {
        names.insert(setting, ()).expect("change names");
    }
    let mut result = List::with_capacity(names.len());
    for (&setting, ()) in &names {
        if match changes.get(&setting) {
            Some(change) => change.value.is_some(),
            None => defaults.get(&setting).is_some(),
        } {
            result.push(setting).expect("offered names");
        }
    }
    result
}

/// Settings' six record shapes, shared by the core and its store codec.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Record {
    Default { setting: Setting, default: Default },
    Changed { setting: Setting, changed: Changed },
    Application { setting: Setting, state: application::State },
    Revision { history: bool, revision: Revision },
    Extent { oldest: u32, keys: u64 },
    ProjectCharters(ProjectCharters),
    Charter { charter: u32, revision: u32, value: CharterVersion },
    Proposal { proposer: people::Proposer, proposal: u32, value: Proposal },
}
impl Record {
    #[must_use]
    pub fn key(&self) -> Key {
        match self {
            Self::Default { setting, .. } => Key::Default(*setting),
            Self::Changed { setting, .. } | Self::Application { setting, .. } => Key::Changed(*setting),
            Self::Revision { history, revision } => {
                if *history {
                    Key::History(revision.head.number)
                } else {
                    Key::Held(revision.head.number)
                }
            }
            Self::Extent { .. } => Key::Extent,
            Self::ProjectCharters(set) => Key::ProjectCharters { project: set.project, revision: set.revision },
            Self::Charter { charter, revision, .. } => Key::Charter { charter: *charter, revision: *revision },
            Self::Proposal { proposer, proposal, .. } => Key::Proposal { proposer: *proposer, proposal: *proposal },
        }
    }
}

/// One whole set of settings at the bounds the check enforces. Templates
/// have no task creation payload or work metadata.
#[must_use]
pub fn set_bound(limits: &crate::Limits) -> Option<u64> {
    let segment = u64::from(limits.authority.segment_bytes).checked_add(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?;
    let document = u64::try_from(size_of::<Document>())
        .ok()?
        .checked_add(u64::from(limits.authority.segments).checked_mul(segment)?)?
        .checked_add(u64::from(crate::DOCUMENT_PATH_BYTES))?
        .checked_add(u64::from(crate::DOCUMENT_HEADING_BYTES))?;
    let charters = u64::from(limits.tasks.charters).checked_mul(
        u64::from(limits.run_bytes)
            .checked_add(u64::try_from(size_of::<Charter>()).ok()?)?
            .checked_add(u64::from(limits.tasks.charter_documents).checked_mul(document)?)?,
    )?;
    let templates = templates::list_bound(limits)?;
    // A change or proposal may carry one live project's policy beside all policy settings.
    let policies = u64::from(limits.authority.projects.checked_add(1)?)
        .checked_mul(limits.policy_bytes.checked_add(u64::try_from(size_of::<ConfiguredPolicy>()).ok()?)?)?;
    charters
        .checked_add(templates)?
        .checked_add(policies)?
        .checked_add(
            u64::from(OVERRIDES).checked_mul(
                u64::try_from(size_of::<Override>())
                    .ok()?
                    .checked_add(u64::from(OVERRIDE_NAME_BYTES))?
                    .checked_add(u64::from(OVERRIDE_REASON_BYTES))?,
            )?,
        )?
        .checked_add(authority::rules_bound(&limits.authority)?)?
        .checked_add(u64::try_from(size_of::<authority::Rules>()).ok()?)?
        .checked_add(providers::set_bound()?)?
        .checked_add(u64::from(jig_domain_tasks::MODELS).checked_mul(catalogue::bound()?)?)?
        .checked_add(u64::from(limits.fleet.configured_workers).checked_mul(
            u64::try_from(size_of::<WorkerSetting>()).ok()?.checked_add(u64::from(limits.fleet.worker_name_bytes))?,
        )?)
}
/// Current settings own two set overlays and one resolved charter set (domain/engine/settings.md, 8).
#[must_use]
pub fn current_bound(limits: &crate::Limits) -> Option<u64> {
    let resolved = Map::<u32, Charter>::price(limits.tasks.charters)?.checked_add(
        u64::from(limits.tasks.charters).checked_mul(
            u64::from(limits.run_bytes).checked_add(
                u64::from(limits.tasks.charter_documents).checked_mul(
                    u64::try_from(size_of::<Document>())
                        .ok()?
                        .checked_add(
                            u64::from(limits.authority.segments).checked_mul(
                                u64::from(limits.authority.segment_bytes)
                                    .checked_add(u64::try_from(size_of::<Box<[u8]>>()).ok()?)?,
                            )?,
                        )?
                        .checked_add(u64::from(crate::DOCUMENT_PATH_BYTES))?
                        .checked_add(u64::from(crate::DOCUMENT_HEADING_BYTES))?,
                )?,
            )?,
        )?,
    )?;
    set_bound(limits)?.checked_mul(2)?.checked_add(resolved)
}

/// One record's items and a whole set of replaced values, priced independently of the held heads
/// (jig/docs/design/domain/engine/settings.md, 10).
#[must_use]
pub fn revision_bound(limits: &crate::Limits) -> Option<u64> {
    set_bound(limits)?
        .checked_mul(2)?
        .checked_add(List::<RevisionItem>::price(capacity(limits)?.checked_mul(2)?.checked_add(1)?)?)?
        .checked_add(u64::try_from(size_of::<Head>()).ok()?)
}

/// The first start or a revision's largest write set, including its deployment
/// header, one steady-state history erase, a list's account record, and room
/// for startup's delegation saves and project charter erasures (domain/engine/settings-store.md, 1;
/// domain/engine/settings-catalogue.md, 2; domain/engine/project-charters.md, 3 and 8).
#[must_use]
pub fn writes_bound(limits: &crate::Limits) -> Option<u32> {
    let count = capacity(limits)?;
    let first = count
        .checked_add(limits.people.initial_owners)?
        .checked_add(limits.authority.projects.checked_mul(2)?)?
        .checked_add(4)?;
    first
        .max(count.checked_mul(4)?.checked_add(8)?.checked_add(limits.settings.versions.checked_mul(2)?)?)
        .checked_add(withdrawal_writes(limits)?)?
        // Link does not move running work. Its 2 * tasks live/cold rows fit
        // inside move_writes' 3 * tasks, without using release cleanup's room.
        .checked_add(move_writes(limits)?)?
        .checked_add(brought_settings_writes(limits)?)?
        .checked_add(limits.authority.projects)?
        .checked_add(limits.people.holdings.checked_mul(2)?.checked_add(2)?)?
        .checked_add(1)
}

/// One rules row and one changed configured policy and live policy per project slot.
fn brought_settings_writes(limits: &crate::Limits) -> Option<u32> {
    limits.authority.projects.checked_mul(2)?.checked_add(1)
}

/// Room reserved at Link: changed settings and both the live and cold rows per task.
#[must_use]
pub fn brought_writes(limits: &crate::Limits) -> Option<u32> {
    brought_settings_writes(limits)?.checked_add(limits.tasks.tasks.checked_mul(2)?)
}

/// A party withdrawal takes five writes. A task withdrawal takes two activity
/// rows, its terminal history, up to three live rows (decision, inbox, wake),
/// and the retained set's erase: seven. Settings carry no task stubs.
#[must_use]
pub fn withdrawal_writes(limits: &crate::Limits) -> Option<u32> {
    limits.settings.proposals.checked_mul(7)
}
#[must_use]
pub fn proposal_heads(items: &[Item]) -> Box<[jig_domain_tasks::SettingHead]> {
    let mut heads = List::with_capacity(u32::try_from(items.len()).expect("bounded settings items"));
    for item in items {
        heads
            .push(jig_domain_tasks::SettingHead {
                setting: match item.setting {
                    Setting::Charter(n) => jig_domain_tasks::Setting::Charter(n),
                    Setting::Template(n) => jig_domain_tasks::Setting::Template(n),
                    Setting::Policy(n) => jig_domain_tasks::Setting::Policy(n),
                    Setting::Rules => jig_domain_tasks::Setting::Rules,
                    Setting::Limits => jig_domain_tasks::Setting::Limits,
                    Setting::Model(n) => jig_domain_tasks::Setting::Model(n),
                    Setting::Worker(n) => jig_domain_tasks::Setting::Worker(n),
                    Setting::Provider(n) => jig_domain_tasks::Setting::Provider(n),
                    Setting::Application { .. } | Setting::ProjectPolicy { .. } => continue,
                },
                edit: match item.edit {
                    Edit::Set(_) => jig_domain_tasks::SettingEdit::Set,
                    Edit::Removed => jig_domain_tasks::SettingEdit::Removed,
                    Edit::Reset => jig_domain_tasks::SettingEdit::Reset,
                },
            })
            .expect("bounded heads");
    }
    heads.into_boxed()
}

/// One decision copies/erases each old head, drops each version, saves one
/// extent, and can release one project charter set per live task.
#[must_use]
pub fn release_writes(limits: &crate::Limits) -> Option<u32> {
    limits
        .settings
        .revisions
        .checked_mul(2)?
        .checked_add(limits.settings.versions)?
        .checked_add(1)?
        .checked_add(limits.tasks.tasks)
}

/// Each moved live record and at most two projection rows, plus release cleanup.
#[must_use]
pub fn move_writes(limits: &crate::Limits) -> Option<u32> {
    limits.tasks.tasks.checked_mul(3)?.checked_add(release_writes(limits)?)
}

/// A project's own policy is never retained among current settings (domain/engine/settings.md, 2).
#[must_use]
pub fn is_project_policy(setting: Setting) -> bool {
    match setting {
        Setting::ProjectPolicy { .. } => true,
        Setting::Charter(_)
        | Setting::Template(_)
        | Setting::Policy(_)
        | Setting::Provider(_)
        | Setting::Worker(_)
        | Setting::Model(_)
        | Setting::Rules
        | Setting::Limits
        | Setting::Application { .. } => false,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn settings_number_constants_bound_stock_and_deployment() {
        let numbers: u32 = crate::settings::NUMBERS;
        let stock_numbers: u32 = crate::settings::STOCK_NUMBERS;
        assert_eq!(numbers, 64);
        assert_eq!(stock_numbers, 32);
        assert!(stock_numbers < numbers);
    }
}
