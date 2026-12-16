//! Next-run drafts take their models and account preferences from the offer (client/pages/README.md).
use super::{Pages, Request, accounts, terminal::OpenList};
use crate::Address;
use crate::owner::Owner;
use alloc::boxed::Box;
use jig_client::{Client, Key, Outcome, Told, contract as c};
use skein_lib::{List, Queue};

/// Catalogue ceilings enforced by the received client wire.
pub const MODELS: u32 = jig_client_protocol_wire::CEILINGS.me_project_models;
pub const MODEL_ACCOUNTS: u32 = jig_client_protocol_wire::CEILINGS.me_model_accounts;
pub const EFFORTS: u32 = jig_client_protocol_wire::CEILINGS.me_model_efforts;

/// The search admits at most this many UTF-8 bytes.
pub const FIND: u32 = 256;

/// The provider's usual speed, kept and sent by this name (jig/docs/design/domain/tasks/README.md, 3).
pub const STANDARD: &[u8] = b"standard";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    Template {
        project: u32,
        template: u32,
        executor: c::TemplateExecutor,
        model_index: Option<u8>,
    },
    /// The Ask template for an Ask temper chat, otherwise CHAT.
    Task {
        project: u32,
        task: u64,
        template: u32,
        revision: c::Revision,
        model_index: Option<u8>,
    },
}
impl Context {
    // The row fits the Task variant's existing alignment space: no extra draft bytes.
    // None resolves a supplied choice by name until a person picks a row.
    // A byte index covers the wire catalogue ceiling (64 rows).
    fn model_index(self) -> Option<u32> {
        let index = match self {
            Self::Template { model_index, .. } | Self::Task { model_index, .. } => model_index,
        };
        Some(u32::from(index?))
    }
    fn select(&mut self, index: Option<u8>) {
        match self {
            Self::Template { model_index, .. } | Self::Task { model_index, .. } => *model_index = index,
        }
    }
    fn unselected(context: Option<Self>) -> Option<Self> {
        match context {
            Some(mut context) => {
                context.select(None);
                Some(context)
            }
            None => None,
        }
    }
}
#[derive(Debug)]
#[expect(clippy::partial_pub_fields, reason = "the model scope is refreshed from chat facts, not edited by views")]
pub struct Draft {
    pub context: Option<Context>,
    model_scope: ModelScope,
    pub original: Option<c::LlmChoice>,
    pub requested: Option<c::LlmChoice>,
    /// An explicit model or effort selection, even when it matches the default.
    pub picked: bool,
    pub pending: Option<Key>,
    pub outcome: Option<Outcome>,
    /// The menu is on All models.
    pub all: bool,
    /// Find a model, at most FIND bytes.
    pub find: Box<[u8]>,
}
impl Default for Draft {
    fn default() -> Self {
        Self {
            context: None,
            model_scope: ModelScope::Any,
            original: None,
            requested: None,
            picked: false,
            pending: None,
            outcome: None,
            all: false,
            find: Box::default(),
        }
    }
}
/// A press in the picker. `Speed`'s none is standard, and `Some(i)` the selected model's `speeds[i]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Model { index: u32, account: Option<u32> },
    Effort { index: u32 },
    Speed { index: Option<u32> },
    All,
    Back,
    Find { words: Box<[u8]> },
}
#[must_use]
pub fn offer(me: &c::Me, project: u32) -> Option<&List<c::MeModel>> {
    for row in &me.projects {
        if row.project == project {
            return Some(&row.models);
        }
    }
    None
}
/// A chat that has run (temper/docs/design/client/pages/chat/composer.md, 1).
#[derive(Clone, Copy, Debug)]
enum ModelScope {
    Any,
    Provider { provider: Option<u32>, account: Option<u32> },
    Unavailable,
}
impl ModelScope {
    fn chat(me: &c::Me, task: &c::Task, has_run: bool) -> Self {
        if !has_run && task.kept_account.is_none() {
            return Self::Any;
        }
        let choice = match &task.llm {
            Some(choice) if choice.main.is_some() => Some(choice),
            Some(_) | None => None,
        };
        let account = task.kept_account.or(match choice {
            Some(choice) => choice.account,
            None => None,
        });
        if choice.is_none() && account.is_none() {
            return Self::Any;
        }
        let Some(models) = offer(me, task.project) else { return Self::Unavailable };
        let mut named = None;
        let mut pays = None;
        for model in models {
            let on_account = match account {
                Some(account) => model.accounts.as_slice().contains(&account),
                None => false,
            };
            if let Some(choice) = choice
                && let Some(main) = &choice.main
                && model.name == main.model
            {
                if on_account {
                    return Self::Provider { provider: model.provider, account };
                }
                named = named.or(Some(model));
            }
            if on_account {
                pays = pays.or(Some(model));
            }
        }
        match named.or(pays) {
            Some(model) => Self::Provider { provider: model.provider, account },
            None => Self::Unavailable,
        }
    }
}

/// Whether a model takes this speed: none and `standard` always, another where it declares it.
fn takes_speed(model: &c::MeModel, speed: Option<&c::Text>) -> bool {
    let Some(speed) = speed else { return true };
    if speed.bytes() == STANDARD {
        return true;
    }
    for offered in &model.speeds {
        if offered.name == *speed {
            return true;
        }
    }
    false
}
/// The speed a pressed model keeps: one it declares, and `standard` where it declares any
/// (temper/docs/design/client/pages/chat/composer.md, 1, *The menu*).
fn kept_speed(model: &c::MeModel, speed: Option<&c::Text>) -> Option<c::Text> {
    let speed = speed?;
    if model.speeds.is_empty() || !takes_speed(model, Some(speed)) {
        return None;
    }
    Some(speed.clone())
}
impl Draft {
    pub(crate) fn reset(&mut self, context: Option<Context>, original: Option<&c::LlmChoice>) {
        let original = whole_choice(original);
        let context = Context::unselected(context);
        let same_menu = match (self.context, context) {
            (
                Some(Context::Template { project: a, template: b, .. }),
                Some(Context::Template { project: x, template: y, .. }),
            ) => a == x && b == y,
            (Some(Context::Task { project: a, task: b, .. }), Some(Context::Task { project: x, task: y, .. })) => {
                a == x && b == y
            }
            (Some(Context::Template { .. }), Some(Context::Task { .. }))
            | (Some(Context::Task { .. }), Some(Context::Template { .. }))
            | (None, None | Some(Context::Template { .. } | Context::Task { .. }))
            | (Some(Context::Template { .. } | Context::Task { .. }), None) => false,
        };
        if !same_menu {
            self.all = false;
            self.find = Box::default();
        }
        if self.replaced_by(context, original) {
            self.context = context;
            self.original = original.cloned();
            self.restore();
        }
    }
    fn restore(&mut self) {
        self.context = Context::unselected(self.context);
        self.requested = self.original.clone();
        self.picked = false;
        self.outcome = None;
    }
    fn replaced_by(&self, context: Option<Context>, original: Option<&c::LlmChoice>) -> bool {
        Context::unselected(self.context) != context || self.original.as_ref() != original
    }
    /// Whether this offer row under this account heading is selectable. The index is in `offer`.
    #[must_use]
    pub fn allows_model(&self, me: &c::Me, index: u32, account: Option<u32>) -> bool {
        let Some(project) = self.project() else { return false };
        let Some(models) = offer(me, project) else { return false };
        let Some(model) = models.get(index) else { return false };
        let offered = match account {
            Some(account) => model.accounts.as_slice().contains(&account),
            None => model.accounts.is_empty(),
        };
        offered
            && match self.model_scope {
                ModelScope::Any => true,
                ModelScope::Provider { provider, account: bound } => {
                    model.provider == provider && (bound.is_none() || bound == account)
                }
                ModelScope::Unavailable => false,
            }
    }
    /// A restricted model list does not offer links for other providers.
    #[must_use]
    pub const fn models_limited(&self) -> bool {
        match self.model_scope {
            ModelScope::Any => false,
            ModelScope::Provider { .. } | ModelScope::Unavailable => true,
        }
    }
    /// The account a model press must name explicitly when the chat runs on it.
    #[must_use]
    pub const fn model_account(&self) -> Option<u32> {
        match self.model_scope {
            ModelScope::Provider { account, .. } => account,
            ModelScope::Any | ModelScope::Unavailable => None,
        }
    }
    #[must_use]
    pub fn project(&self) -> Option<u32> {
        match self.context? {
            Context::Template { project, .. } | Context::Task { project, .. } => Some(project),
        }
    }
    #[must_use]
    pub fn chosen<'a>(&'a self, me: &'a c::Me) -> Option<&'a c::LlmChoice> {
        self.requested.as_ref().or(self.resolved(me))
    }
    /// Pin the shown main and account on creation. Keep only named sub-agents and later runs.
    pub(crate) fn start_choice(
        &self,
        me: &c::Me,
        project: u32,
        template: u32,
        accounts: Option<&c::Accounts>,
    ) -> Option<c::LlmChoice> {
        let same_template = match self.context {
            Some(Context::Template { project: shown_project, template: shown_template, .. }) => {
                shown_project == project && shown_template == template
            }
            Some(Context::Task { .. }) | None => false,
        };
        // Home previews a copy chat; Ask uses its own template unless a person picked a row there.
        let from_draft = same_template || (self.project() == Some(project) && self.picked);
        let shown = if from_draft { self.chosen(me) } else { template_preview(me, project, template) }?;
        let drafted = if from_draft && self.requested != self.original { self.requested.as_ref() } else { None };
        let named = drafted.or(configured_choice(me, project, template));
        let mut choice = choice_for_main(shown.account, shown.main.clone(), named);
        let main = choice.main.as_mut()?;
        if let Some(models) = offer(me, project) {
            let index = if from_draft { self.selected(me) } else { model_index(models, &main.model) };
            if let Some(index) = index
                && let Some(model) = models.get(index)
            {
                choice.account = choice.account.or(default_account(model, accounts));
                if main.effort.is_none() {
                    main.effort.clone_from(&model.effort);
                }
            }
        }
        Some(choice)
    }
    fn resolved<'a>(&self, me: &'a c::Me) -> Option<&'a c::LlmChoice> {
        let template = match self.context? {
            Context::Template { template, .. } | Context::Task { template, .. } => template,
        };
        whole_choice(jig_client::shapes::resolved_default(me, self.project()?, template))
    }
    /// The template preview's row, including its account heading.
    #[must_use]
    pub fn is_default_row(&self, me: &c::Me, index: u32, account: Option<u32>, accounts: Option<&c::Accounts>) -> bool {
        let Some(choice) = self.resolved(me) else { return false };
        let Some(main) = &choice.main else { return false };
        let Some(project) = self.project() else { return false };
        let Some(models) = offer(me, project) else { return false };
        let Some(model) = models.get(index) else { return false };
        model.name == main.model
            && model_index(models, &main.model) == Some(index)
            && account == choice.account.or(default_account(model, accounts))
    }
    #[must_use]
    #[expect(
        clippy::disallowed_methods,
        reason = "Unicode case matching reads the validated text as str; it does not validate protocol text"
    )]
    pub fn finds(&self, model: &c::MeModel) -> bool {
        let Ok(words) = core::str::from_utf8(&self.find) else { return false };
        let words = words.to_lowercase();
        if core::str::from_utf8(model.name.bytes()).expect("model name is text").to_lowercase().contains(&words) {
            return true;
        }
        match &model.shown {
            Some(shown) => {
                core::str::from_utf8(shown.bytes()).expect("shown name is text").to_lowercase().contains(&words)
            }
            None => false,
        }
    }
    /// Exactly one offered row supplies the draft's effort controls and validation.
    #[must_use]
    pub fn selected(&self, me: &c::Me) -> Option<u32> {
        let main = self.chosen(me)?.main.as_ref()?;
        let models = offer(me, self.project()?)?;
        if let Some(index) = self.context?.model_index() {
            let model = models.get(index)?;
            return if model.name == main.model { Some(index) } else { None };
        }
        model_index(models, &main.model)
    }
    #[must_use]
    pub fn valid(&self, me: &c::Me) -> bool {
        if self.requested == self.original {
            return true;
        }
        let Some(choice) = &self.requested else { return true };
        let Some(main) = &choice.main else { return true };
        let Some(index) = self.selected(me) else { return false };
        let Some(project) = self.project() else { return false };
        let Some(models) = offer(me, project) else { return false };
        let Some(model) = models.get(index) else { return false };
        let effort = if model.efforts.is_empty() {
            main.effort.is_none()
        } else if let Some(effort) = &main.effort {
            model.efforts.as_slice().contains(effort)
        } else {
            false
        };
        effort && takes_speed(model, main.speed.as_ref())
    }
    pub(crate) fn edit(&mut self, me: &c::Me, accounts: Option<&c::Accounts>, act: Act) -> bool {
        if self.pending.is_some() {
            return false;
        }
        let Some(project) = self.project() else { return false };
        let Some(models) = offer(me, project) else { return false };
        match act {
            Act::Model { index, account } => {
                let Some(model) = models.get(index) else { return false };
                let default = default_account(model, accounts);
                let row_account = if self.model_account().is_none() { account.or(default) } else { account };
                if !self.allows_model(me, index, row_account) {
                    return false;
                }
                let original_row = match &self.original {
                    Some(choice) => match &choice.main {
                        Some(main) => main.model == model.name && choice.account.or(default) == row_account,
                        None => true,
                    },
                    None => true,
                };
                if original_row && self.is_default_row(me, index, row_account, accounts) {
                    self.context = Context::unselected(self.context);
                    self.requested = self.original.clone();
                    self.picked = true;
                    self.outcome = None;
                    return true;
                }
                let speed = match self.chosen(me) {
                    Some(choice) => match &choice.main {
                        Some(main) => kept_speed(model, main.speed.as_ref()),
                        None => None,
                    },
                    None => None,
                };
                let Some(context) = &mut self.context else { return false };
                let Ok(index) = u8::try_from(index) else { return false };
                context.select(Some(index));
                self.picked = true;
                let main = c::ModelEffort { model: model.name.clone(), effort: model.effort.clone(), speed };
                if let Some(choice) = &mut self.requested {
                    choice.account = account;
                    choice.main = Some(main);
                } else {
                    self.requested = Some(match *context {
                        Context::Template { project, template, .. } => {
                            choice_for_main(account, Some(main), configured_choice(me, project, template))
                        }
                        Context::Task { .. } => c::LlmChoice {
                            later: None,
                            account,
                            main: Some(main),
                            subagents: Some(List::with_capacity(0)),
                        },
                    });
                }
            }
            Act::Speed { index } => {
                let Some(selected) = self.selected(me) else { return false };
                let Some(model) = models.get(selected) else { return false };
                if model.speeds.is_empty() {
                    return false;
                }
                let speed = match index {
                    Some(index) => {
                        let Some(speed) = model.speeds.get(index) else { return false };
                        speed.name.clone()
                    }
                    None => {
                        let Ok(standard) = c::Text::new(Box::from(STANDARD), u32::MAX) else { return false };
                        standard
                    }
                };
                let Some(main) = self.main_for_edit(me) else { return false };
                main.speed = Some(speed);
                self.picked = true;
            }
            Act::Effort { index } => {
                let Some(selected) = self.selected(me) else { return false };
                let Some(model) = models.get(selected) else { return false };
                let Some(effort) = model.efforts.get(index) else { return false };
                let Some(main) = self.main_for_edit(me) else { return false };
                main.effort = Some(effort.clone());
                self.picked = true;
            }
            Act::All => self.all = true,
            Act::Back => self.all = false,
            Act::Find { words } => {
                if words.len() <= usize::try_from(FIND).expect("find bound fits") && skein_lib::bytes::is_utf8(&words) {
                    self.find = words;
                }
            }
        }
        true
    }
    fn main_for_edit(&mut self, me: &c::Me) -> Option<&mut c::ModelEffort> {
        if self.requested.is_none() {
            let shown = self.chosen(me)?;
            // Editing a shown main does not name the charter's other members.
            let named = match self.context {
                Some(Context::Template { project, template, .. }) => configured_choice(me, project, template),
                Some(Context::Task { .. }) | None => Some(shown),
            };
            self.requested = Some(choice_for_main(shown.account, shown.main.clone(), named));
        }
        self.requested.as_mut()?.main.as_mut()
    }
    fn pick_terminal_model(
        &mut self,
        me: &c::Me,
        accounts: Option<&c::Accounts>,
        index: u32,
        account: Option<u32>,
    ) -> bool {
        if self.pending.is_some() {
            return false;
        }
        if let Some((selected, model)) = self.selected_offer(me)
            && selected == index
            && let Some(chosen) = self.chosen(me)
        {
            let default = default_account(model, accounts);
            let row = if self.model_account().is_none() { account.or(default) } else { account };
            if row == self.model_account().or(chosen.account).or(default) && self.allows_model(me, index, row) {
                self.picked = true;
                return true;
            }
        }
        self.edit(me, accounts, Act::Model { index, account })
    }
    fn selected_offer<'a>(&self, me: &'a c::Me) -> Option<(u32, &'a c::MeModel)> {
        let index = self.selected(me)?;
        let model = offer(me, self.project()?)?.get(index)?;
        Some((index, model))
    }
    fn can_offer_efforts(&self, me: &c::Me, accounts: Option<&c::Accounts>) -> bool {
        let Some((index, model)) = self.selected_offer(me) else { return false };
        let Some(chosen) = self.chosen(me) else { return false };
        let account = chosen.account.or(default_account(model, accounts));
        let account = if self.requested == self.original { self.model_account().or(account) } else { account };
        !model.efforts.is_empty() && self.allows_model(me, index, account)
    }
    pub(crate) fn amend(&mut self, me: &c::Me, task: &c::Task, serial: &mut u64, out: &mut Queue<Request>) {
        let Some(Context::Task { project, task: number, revision, .. }) = self.context else { return };
        if self.pending.is_some() || self.requested == self.original || !self.valid(me) || number != task.chip.task {
            return;
        }
        let admission = jig_client::facts::offer(task.acts.as_slice(), c::ActKind::Amend);
        let change = Box::new(c::Amendment {
            cadence: None,
            name: None,
            addressed: None,
            spec: None,
            wake: None,
            dependencies: None,
            authority: None,
            instructions: None,
            tracked: None,
            llm: self.requested.clone(),
        });
        let Ok(reason) = c::Text::new(Box::from(*b"Change next run"), u32::MAX) else { return };
        let ask = match admission {
            Some(c::Admission::Allowed | c::Admission::Bounded { .. }) => {
                c::Ask::Amend { project, task: number, revision: Some(revision), change, reason }
            }
            Some(c::Admission::Proposed { .. }) => c::Ask::Propose {
                project,
                action: c::ProposeAction::Amendment { task: number, revision, change },
                reason,
            },
            Some(c::Admission::Refused(_)) | None => return,
        };
        *serial = serial.checked_add(1).expect("page keys fit");
        let key = Key { asker: Owner::Pages.asker(), number: *serial };
        self.pending = Some(key);
        self.outcome = None;
        out.push(Request::Client(jig_client::Event::Send {
            key,
            name: None,
            request: jig_client::Ask::Jig(Box::new(ask)),
        }));
    }
    pub(crate) fn told(&mut self, told: &Told) -> bool {
        if let Told::Answered { key, outcome } = told
            && self.pending == Some(*key)
        {
            self.pending = None;
            if !keeps_requested(outcome) {
                self.requested = self.original.clone();
                self.context = Context::unselected(self.context);
            }
            self.outcome = Some(outcome.clone());
            return true;
        }
        false
    }
}
fn model_index(models: &List<c::MeModel>, name: &c::Text) -> Option<u32> {
    for (model, index) in models.iter().zip(0u32..) {
        if model.name == *name {
            return Some(index);
        }
    }
    None
}

fn configured_choice(me: &c::Me, project: u32, template: u32) -> Option<&c::LlmChoice> {
    jig_client::shapes::template(me, project, template)?.llm.as_ref()
}

fn choice_for_main(account: Option<u32>, main: Option<c::ModelEffort>, named: Option<&c::LlmChoice>) -> c::LlmChoice {
    let (subagents, later) = match named {
        Some(choice) => (choice.subagents.clone(), choice.later.clone()),
        None => (None, None),
    };
    c::LlmChoice { account, main, subagents, later }
}

fn whole_choice(choice: Option<&c::LlmChoice>) -> Option<&c::LlmChoice> {
    let choice = choice?;
    choice.main.as_ref()?;
    choice.subagents.as_ref()?;
    if let Some(later) = &choice.later {
        later.main.as_ref()?;
        later.subagents.as_ref()?;
    }
    Some(choice)
}

/// The configured choice, or the template's resolved default in `me`.
#[must_use]
pub fn template_preview(me: &c::Me, project: u32, template: u32) -> Option<&c::LlmChoice> {
    whole_choice(jig_client::shapes::template(me, project, template)?.llm.as_ref())
        .or(whole_choice(jig_client::shapes::resolved_default(me, project, template)))
}

/// The first offered account with a usable source, or the first offered account.
#[must_use]
pub fn default_account(model: &c::MeModel, accounts: Option<&c::Accounts>) -> Option<u32> {
    if let Some(accounts) = accounts
        && model.accounts.len() > 1
    {
        for number in &model.accounts {
            for row in &accounts.accounts {
                if row.number == *number {
                    for source in &row.sources {
                        if source.usable {
                            return Some(*number);
                        }
                    }
                    break;
                }
            }
        }
    }
    model.accounts.get(0).copied()
}

pub(crate) fn refresh(pages: &mut Pages, client: &Client) {
    pages.choice.model_scope = ModelScope::Any;
    let Some(me) = accounts::current_me(client) else {
        reset(&mut pages.choice, &mut pages.listing, None, None);
        return;
    };
    let task = if let Some(chat) = &pages.chat {
        chat.task(client)
    } else if let Some(task) = &pages.task {
        task.document(client)
    } else {
        None
    };
    if let Some(task) = task {
        if let Some(chat) = &pages.chat {
            pages.choice.model_scope = ModelScope::chat(me, task, chat.has_run());
        }
        reset(
            &mut pages.choice,
            &mut pages.listing,
            Some(Context::Task {
                project: task.project,
                task: task.chip.task,
                template: if super::chats::asking(me, task.project, &task.chip.executor) {
                    super::chats::ASKING_TEMPLATE
                } else {
                    jig_client::shapes::CHAT
                },
                revision: task.spec_revision,
                model_index: None,
            }),
            task.llm.as_ref(),
        );
    } else if pages.chats.is_some() {
        let template = if let Address::Ask { .. } = pages.address() {
            super::chats::ASKING_TEMPLATE
        } else {
            jig_client::shapes::CHAT
        };
        refresh_template(pages, me, template);
    } else {
        reset(&mut pages.choice, &mut pages.listing, None, None);
    }
    if pages.listing == Some(OpenList::ModelEffort) && !pages.choice.can_offer_efforts(me, accounts::document(client)) {
        pages.listing = None;
        pages.choice.restore();
    }
}
fn reset(
    choice: &mut Draft,
    listing: &mut Option<OpenList>,
    context: Option<Context>,
    original: Option<&c::LlmChoice>,
) {
    if *listing == Some(OpenList::ModelEffort) && choice.replaced_by(context, original) {
        *listing = None;
    }
    choice.reset(context, original);
}
fn refresh_template(pages: &mut Pages, me: &c::Me, number: u32) {
    if let Some(project) = pages.project
        && let Some(template) = jig_client::shapes::template(me, project, number)
    {
        reset(
            &mut pages.choice,
            &mut pages.listing,
            Some(Context::Template { project, template: number, executor: template.executor, model_index: None }),
            template.llm.as_ref(),
        );
    } else {
        reset(&mut pages.choice, &mut pages.listing, None, None);
    }
}
pub(crate) fn act(pages: &mut Pages, client: &Client, act: Act, out: &mut Queue<Request>) {
    let Some(me) = accounts::current_me(client) else { return };
    let sends = match &act {
        Act::Model { .. } | Act::Effort { .. } | Act::Speed { .. } => true,
        Act::All | Act::Back | Act::Find { .. } => false,
    };
    if pages.choice.edit(me, accounts::document(client), act) && sends {
        amend(pages, client, me, out);
    }
}

pub(super) fn terminal_model(
    pages: &mut Pages,
    client: &Client,
    index: u32,
    account: Option<u32>,
    out: &mut Queue<Request>,
) {
    let Some(me) = accounts::current_me(client) else { return };
    let accounts = accounts::document(client);
    if pages.choice.pick_terminal_model(me, accounts, index, account) {
        if pages.choice.can_offer_efforts(me, accounts) {
            pages.listing = Some(OpenList::ModelEffort);
        } else {
            amend(pages, client, me, out);
        }
    }
}

pub(super) fn finish_model(pages: &mut Pages, client: &Client, out: &mut Queue<Request>) {
    if let Some(me) = accounts::current_me(client) {
        amend(pages, client, me, out);
    }
}

fn amend(pages: &mut Pages, client: &Client, me: &c::Me, out: &mut Queue<Request>) {
    let task = if let Some(chat) = &pages.chat {
        chat.task(client)
    } else if let Some(task) = &pages.task {
        task.document(client)
    } else {
        None
    };
    if let Some(task) = task {
        pages.choice.amend(me, task, &mut pages.serial, out);
    }
}

fn keeps_requested(outcome: &Outcome) -> bool {
    match outcome {
        Outcome::Answered(jig_client::Answered::Jig(c::Answer::Done(value))) => match value {
            c::Outcome::Document(value) => match value {
                c::DocumentOutcome::Proposed { .. } => false,
                c::DocumentOutcome::Lifted { .. }
                | c::DocumentOutcome::AccountFinishing { .. }
                | c::DocumentOutcome::Created { .. }
                | c::DocumentOutcome::Compound { .. }
                | c::DocumentOutcome::MarkedSeen { .. }
                | c::DocumentOutcome::NoteEdited { .. }
                | c::DocumentOutcome::ServiceMade { .. }
                | c::DocumentOutcome::Adopted { .. }
                | c::DocumentOutcome::Left { .. }
                | c::DocumentOutcome::Stopped { .. }
                | c::DocumentOutcome::Cancelled { .. }
                | c::DocumentOutcome::Released { .. }
                | c::DocumentOutcome::PersonTaken { .. }
                | c::DocumentOutcome::PersonHandedBack { .. }
                | c::DocumentOutcome::PersonAnswered { .. }
                | c::DocumentOutcome::Moved { .. }
                | c::DocumentOutcome::ProposalDecided { .. }
                | c::DocumentOutcome::Said { .. }
                | c::DocumentOutcome::QuestionAnswered { .. }
                | c::DocumentOutcome::Amended { .. }
                | c::DocumentOutcome::Withdrawn { .. }
                | c::DocumentOutcome::RolesSet { .. }
                | c::DocumentOutcome::PolicyChanged { .. }
                | c::DocumentOutcome::Renamed { .. }
                | c::DocumentOutcome::ProjectRemoved { .. }
                | c::DocumentOutcome::ProjectMade { .. }
                | c::DocumentOutcome::PoolSet { .. }
                | c::DocumentOutcome::EscalationDecided { .. }
                | c::DocumentOutcome::AccountKeyKept { .. }
                | c::DocumentOutcome::AccountLoginAsked { .. }
                | c::DocumentOutcome::AccountProgramDeclared { .. }
                | c::DocumentOutcome::AccountMovedIn { .. }
                | c::DocumentOutcome::AccountRemoved { .. }
                | c::DocumentOutcome::AccountSignInStarted { .. }
                | c::DocumentOutcome::AccountSignedOut { .. }
                | c::DocumentOutcome::VisibilitySet { .. }
                | c::DocumentOutcome::Concluded { .. }
                | c::DocumentOutcome::AccountChanged => true,
            },
            c::Outcome::Restored { .. }
            | c::Outcome::WorkerPauseAsked { .. }
            | c::Outcome::Account(_)
            | c::Outcome::SettingsChanged(_)
            | c::Outcome::MovedToNewest(_)
            | c::Outcome::BudgetsSet(_)
            | c::Outcome::Made { .. } => true,
        },
        Outcome::Answered(jig_client::Answered::Jig(c::Answer::Refused { .. }) | jig_client::Answered::Family(_))
        | Outcome::NotKept
        | Outcome::Unknown
        | Outcome::Limit
        | Outcome::Unconfirmed
        | Outcome::Held
        | Outcome::Unsent
        | Outcome::Full { .. }
        | Outcome::Lost => false,
    }
}
