//! First-run facts (temper/docs/design/client/pages/README.md).
use super::{
    accounts::{self, PasteState, SignInState, Way},
    connect_model,
};
use crate::forge::{
    self,
    forges::{self, State as Forges},
};
use crate::{Limits, pages::Root};
use alloc::boxed::Box;
use jig_client::{Latest, State};
use jig_domain_contract::ops::party;
use skein_lib::{Env, Time};
use temper_client_protocol_wire::RESERVED_NAMES;
#[derive(Debug)]
pub struct Welcome {
    pub decided: bool,
}
impl Welcome {
    pub(crate) const fn new() -> Self {
        Self { decided: false }
    }
}
/// What the welcome's Model step draws (client/pages/README.md, Model).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelStep {
    /// A model usable, at any way or none.
    Usable,
    /// No way: the plans' cards.
    Choose,
    /// Claude Code holds the terminal, or its source's check is under way.
    TerminalLogin,
    /// A sign-in's way, not yet asked or ended with no model.
    SignIn {
        way: Way,
    },
    /// A sign-in asked, its tab not gone yet.
    Away {
        way: Way,
    },
    /// A paste accepted.
    Finishing {
        way: Way,
    },
    Key {
        way: Way,
    },
    Program {
        way: Way,
    },
}
/// None until the page and `me` are in.
#[must_use]
pub fn model_step(root: &dyn Root) -> Option<ModelStep> {
    let page = root.pages().connect_model()?;
    accounts::current_me(root.client())?;
    match page.login_state(root.client()) {
        connect_model::LoginState::Waiting { .. } => return Some(ModelStep::TerminalLogin),
        connect_model::LoginState::Idle
        | connect_model::LoginState::Usable { .. }
        | connect_model::LoginState::SignedInHeld
        | connect_model::LoginState::NotFinished
        | connect_model::LoginState::Refused { .. } => {}
    }
    if model_usable(root) == Some(true) {
        return Some(ModelStep::Usable);
    }
    let Some(way) = connect_model::way(root.pages(), root.client()) else {
        return Some(ModelStep::Choose);
    };
    Some(match way {
        Way::Key { .. } => ModelStep::Key { way },
        Way::Program { .. } => ModelStep::Program { way },
        Way::SignIn { .. } => {
            if page.request.paste_state(root.client()) == PasteState::Finishing {
                ModelStep::Finishing { way }
            } else {
                match page.request.sign_in_state(root.client()) {
                    SignInState::Started { .. } | SignInState::Signing { .. } => ModelStep::Away { way },
                    SignInState::Unknown | SignInState::Ended { .. } => ModelStep::SignIn { way },
                }
            }
        }
    })
}
/// A step's facts: the address is current, and only another done step is ticked (3.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StepMark {
    pub current: bool,
    pub ticked: bool,
}
/// Welcome, Forge, Model, Ready, in order (client/pages/README.md, Its steps).
#[must_use]
pub fn step_marks(at: crate::Step, forge_kept: bool, model_usable: bool) -> [StepMark; 4] {
    let current: u8 = match at {
        crate::Step::Welcome | crate::Step::WelcomeAsked => 0,
        crate::Step::Forge { .. } => 1,
        crate::Step::Model { .. } => 2,
        crate::Step::Ready => 3,
    };
    [
        StepMark { current: current == 0, ticked: current != 0 },
        StepMark { current: current == 1, ticked: forge_kept && current != 1 },
        StepMark { current: current == 2, ticked: model_usable && current != 2 },
        StepMark { current: current == 3, ticked: false },
    ]
}
/// A real forge is kept, even under way or cut short: what `decision` calls kept.
#[must_use]
pub fn forge_kept(root: &dyn Root) -> bool {
    let rows = match root.forges() {
        Forges::Rows(rows) => rows,
        Forges::Unknown | Forges::Ended => return false,
    };
    for row in rows {
        if row.mode != forges::Mode::Fake {
            return true;
        }
    }
    false
}
/// Where "Go on setting up" and Forge's and Model's "Continue" go: Ready with a usable model, else Model.
#[must_use]
pub fn go_on(root: &dyn Root) -> crate::Step {
    if model_counts(root) == Some(true) { crate::Step::Ready } else { crate::Step::Model { way: None } }
}
/// The store's first-run state (temper/docs/design/client/pages/README.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstRun {
    Empty,
    Unfinished { step: crate::Step },
    Whole,
}
/// None while the session's deployment, playground, forge or account facts are missing.
#[must_use]
pub fn decision(root: &dyn Root) -> Option<FirstRun> {
    root.forge().deployment()?;
    let me = accounts::current_me(root.client())?;
    if root.forge().playground_read_waiting() {
        return None;
    }
    let model = model_counts(root)?;
    let rows = match root.forges() {
        Forges::Unknown => return None,
        Forges::Ended => None,
        Forges::Rows(rows) => Some(rows),
    };
    if me.deployment_role != Some(jig_client::contract::HeldRole::Owner) {
        // The forges are not theirs to set up: the model alone decides.
        return Some(if model { FirstRun::Whole } else { FirstRun::Empty });
    }
    let mut kept = false;
    let mut connected = false;
    if let Some(rows) = rows {
        for row in rows {
            if row.mode != forges::Mode::Fake {
                kept = true;
                connected |= forge_connected(row);
            }
        }
    }
    Some(if connected && model && !me.projects.is_empty() {
        FirstRun::Whole
    } else if !kept && !model {
        FirstRun::Empty
    } else if !connected {
        FirstRun::Unfinished { step: crate::Step::Forge { forge: None } }
    } else if !model {
        FirstRun::Unfinished { step: crate::Step::Model { way: None } }
    } else {
        FirstRun::Unfinished { step: crate::Step::Ready }
    })
}
/// The person signed in by the printed link: the forges document says so,
/// or the welcome's decision is past its first step, or `me` names a
/// project (temper/docs/design/client/tui/box.md).
#[must_use]
pub fn signed_in(root: &dyn Root) -> bool {
    if root.forge().linked() == Some(true) {
        return true;
    }
    match decision(root) {
        Some(FirstRun::Unfinished { .. } | FirstRun::Whole) => return true,
        Some(FirstRun::Empty) | None => {}
    }
    match accounts::current_me(root.client()) {
        Some(me) => !me.projects.is_empty(),
        None => false,
    }
}
/// A real connected forge, including GitHub's accepted installation (3.5).
#[must_use]
pub fn forge_connected(row: &forges::Row) -> bool {
    let connected = match row.connection {
        forges::Connection::Connected { .. } => true,
        forges::Connection::NotConnected
        | forges::Connection::NotSetUp
        | forges::Connection::SettingUp { .. }
        | forges::Connection::SetUpFailed { .. }
        | forges::Connection::Connecting
        | forges::Connection::Stopped { .. } => false,
    };
    row.mode != forges::Mode::Fake && connected && (row.kind != forges::Kind::GitHub || forges::accepted(row))
}
/// Ready's Create needs a connected real forge and a usable model, not the
/// first-run routing decision (temper/docs/design/client/pages/welcome.md, 1).
#[must_use]
pub fn ready(root: &dyn Root) -> bool {
    if model_counts(root) != Some(true) {
        return false;
    }
    if let Forges::Rows(rows) = root.forges() {
        for row in rows {
            if forge_connected(row) {
                return true;
            }
        }
    }
    false
}
/// The first-home target shown by Ready and carried into Home (client/pages/welcome.md, 1.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct First {
    pub forge: u16,
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    pub source: FirstSource,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstSource {
    Made,
    Selected { installation: u64, repository: u64 },
}

/// Pick the first eligible setup-made repository, without changing the manual picker's offers.
#[must_use]
pub fn first(forges: &Forges) -> Option<First> {
    let Forges::Rows(rows) = forges else { return None };
    for row in rows {
        let Some(made) = made(row) else { continue };
        if unadopted(row, &made.org, &made.repository) {
            return Some(First {
                forge: row.number,
                owner: made.org.clone(),
                name: made.repository.clone(),
                source: FirstSource::Made,
            });
        }
    }
    None
}

/// Check the exact submitted target, not whichever repository would be offered now.
#[must_use]
pub fn eligible(first: &First, forges: &Forges) -> bool {
    let Forges::Rows(rows) = forges else { return false };
    match first.source {
        FirstSource::Made => {
            for row in rows {
                if row.number == first.forge
                    && let Some(made) = made(row)
                {
                    return made.org == first.owner
                        && made.repository == first.name
                        && unadopted(row, &first.owner, &first.name);
                }
            }
            false
        }
        // Home's repeat act is for setup-made Forgejo repositories only.
        FirstSource::Selected { .. } => false,
    }
}

/// The exact live observing subject for a Welcome read. A revision distinguishes
/// repository-grant observations that do not alter the account or eligibility.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Observation {
    party: u64,
    forge: u16,
    installation: u64,
    account: u64,
    revision: u64,
}

#[must_use]
pub fn observing(root: &dyn Root, shown: Option<&forges::Row>) -> Option<Observation> {
    if root.client().link_state() != jig_client::Link::Live
        || root.client().document(forges::handle())?.state != State::Live
    {
        return None;
    }
    let crate::Address::Welcome { .. } = root.pages().address() else { return None };
    let me = super::first_home::live_me(root.client())?;
    if me.deployment_role != Some(jig_client::contract::HeldRole::Owner) {
        return None;
    }
    observation(shown?, me.party.number)
}

fn observation(row: &forges::Row, party: u64) -> Option<Observation> {
    if row.kind != forges::Kind::GitHub
        || !forge_connected(row)
        || row.ended.is_some()
        || row.installation_revision == 0
    {
        return None;
    }
    let [installation] = row.installations.as_ref() else { return None };
    let account = installation.account.as_ref()?;
    if installation.suspended
        || installation.stray
        || installation.id == 0
        || account.id == 0
        || account.login.is_empty()
    {
        return None;
    }
    Some(Observation {
        party,
        forge: row.number,
        installation: installation.id,
        account: account.id,
        revision: row.installation_revision,
    })
}

#[derive(Debug)]
enum Evidence {
    Unasked,
    Asking { key: jig_client::Key, until: Option<Time> },
    Answered(Option<First>),
}

/// Not restored: a kept discovery request is not a current observation.
#[derive(Debug)]
pub struct Discovery {
    subject: Option<Observation>,
    evidence: Evidence,
}
impl Discovery {
    pub(super) const fn new() -> Self {
        Self { subject: None, evidence: Evidence::Unasked }
    }
    pub(super) fn observe(&mut self, subject: Option<Observation>) -> bool {
        if self.subject == subject {
            return false;
        }
        self.subject = subject;
        self.evidence = Evidence::Unasked;
        true
    }
    pub(super) fn ask(&self) -> Option<temper_client_protocol_wire::v1::WelcomeRepository> {
        let Evidence::Unasked = self.evidence else { return None };
        let subject = self.subject?;
        Some(temper_client_protocol_wire::v1::WelcomeRepository {
            forge: subject.forge,
            installation: subject.installation,
        })
    }
    pub(super) fn asked(&mut self, key: jig_client::Key, until: Time) {
        self.evidence = Evidence::Asking { key, until: Some(until) };
    }
    pub(super) const fn deadline(&self) -> Option<Time> {
        match self.evidence {
            Evidence::Asking { until, .. } => until,
            Evidence::Unasked | Evidence::Answered(_) => None,
        }
    }
    pub(super) fn expire(&mut self, now: Time) -> bool {
        if let Evidence::Asking { key, until: Some(until) } = self.evidence
            && now >= until
        {
            // End the form's wait, not the read. Its answer can still arrive.
            self.evidence = Evidence::Asking { key, until: None };
            return true;
        }
        false
    }
    pub(super) fn pressed(&mut self) {
        if let Evidence::Asking { until: None, .. } = self.evidence {
            self.evidence = Evidence::Answered(None);
        }
    }
    pub(super) fn answered(
        &mut self,
        key: jig_client::Key,
        outcome: &jig_client::Outcome,
        form: &DefaultProject,
        env: &Env<Limits>,
    ) -> bool {
        let Evidence::Asking { key: asked, until } = self.evidence else { return false };
        if asked != key {
            return false;
        }
        let late = match until {
            Some(until) => env.now >= until,
            None => true,
        };
        let proof =
            if form.busy() || (late && form.written.is_some()) { None } else { self.proof(outcome, env.limits.forge) };
        self.evidence = Evidence::Answered(proof);
        true
    }
    pub(super) fn account_login<'a>(&self, row: &'a forges::Row) -> Option<&'a [u8]> {
        let subject = self.subject?;
        if observation(row, subject.party) != Some(subject) {
            return None;
        }
        let [installation] = row.installations.as_ref() else { return None };
        Some(&installation.account.as_ref()?.login)
    }
    fn proof(&self, outcome: &jig_client::Outcome, limits: forge::Limits) -> Option<First> {
        use temper_client_protocol_wire::v1 as w;
        let subject = self.subject?;
        let w::Outcome::WelcomeRepository(answer) = forge::family::outcome(outcome, limits)? else { return None };
        if answer.forge != subject.forge || answer.installation != subject.installation {
            return None;
        }
        let row = answer.row?;
        if row.owner.id != subject.account || row.id == 0 || row.name.is_empty() || row.owner.login.is_empty() {
            return None;
        }
        Some(First {
            forge: subject.forge,
            owner: row.owner.login,
            name: row.name,
            source: FirstSource::Selected { installation: subject.installation, repository: row.id },
        })
    }
    #[must_use]
    pub fn offer(&self, row: &forges::Row) -> Option<&First> {
        let Evidence::Answered(Some(first)) = &self.evidence else { return None };
        if !self.account_login(row)?.eq_ignore_ascii_case(&first.owner) || !unadopted(row, &first.owner, &first.name) {
            return None;
        }
        Some(first)
    }
    pub(super) fn eligible(&self, first: &First, forges: &Forges) -> bool {
        let Forges::Rows(rows) = forges else { return false };
        for row in rows {
            if row.number == first.forge {
                return self.offer(row) == Some(first);
            }
        }
        false
    }
}

fn made(row: &forges::Row) -> Option<&forges::First> {
    if row.kind != forges::Kind::Forgejo || row.mode == forges::Mode::Fake || row.ended.is_some() {
        return None;
    }
    let forges::Connection::Connected { .. } = row.connection else { return None };
    let made = row.first.as_ref()?;
    let forges::FirstState::Made { id } = made.state else { return None };
    if id == 0 || made.playground {
        return None;
    }
    Some(made)
}

fn unadopted(row: &forges::Row, owner: &[u8], name: &[u8]) -> bool {
    for held in &row.repositories {
        if held.owner.eq_ignore_ascii_case(owner) && held.name.eq_ignore_ascii_case(name) {
            return false;
        }
    }
    true
}
/// The offered name (temper/docs/design/client/pages/welcome.md, 1).
#[expect(clippy::disallowed_methods, reason = "the byte cut must be checked as text before jig judges its shape")]
#[must_use]
pub fn offered(first: Option<&First>, copies: Option<&forge::making::Copies>) -> Box<[u8]> {
    let copy;
    let name = match first {
        Some(first) => first.name.as_ref(),
        None => {
            let Some(copies) = copies else { return OFFERED_NAME.into() };
            let Some(address) = copies.addresses.first() else { return OFFERED_NAME.into() };
            let Some((_, name)) = forge::making::target(address) else { return OFFERED_NAME.into() };
            copy = name;
            copy.as_ref()
        }
    };
    let trimmed = trim_name_ends(name);
    let cut = trimmed.get(..party::NAME_BYTES).unwrap_or(trimmed);
    let name = trim_name_ends(cut);
    if let Ok(text) = core::str::from_utf8(name)
        && party::name_rule(text, RESERVED_NAMES).is_none()
    {
        return name.into();
    }
    OFFERED_NAME.into()
}

fn trim_name_ends(mut name: &[u8]) -> &[u8] {
    for byte in name {
        if byte.is_ascii_alphanumeric() {
            break;
        }
        name = name.split_first().expect("the iterated byte remains").1;
    }
    for byte in name.iter().rev() {
        if byte.is_ascii_alphanumeric() {
            break;
        }
        name = name.split_last().expect("the iterated byte remains").1;
    }
    name
}
/// Ready's first project: its written name, request and last ending,
/// which survive navigation (3.5).
#[expect(
    clippy::partial_pub_fields,
    reason = "the page draws the form while the state machine keeps the submission private"
)]
#[derive(Debug)]
pub struct DefaultProject {
    /// What the person wrote in the field; none until they write.
    pub written: Option<Box<[u8]>>,
    /// Create was pressed with no name written.
    pub unnamed: bool,
    pub making: Option<jig_client::Key>,
    pub ended: Option<Ended>,
    pub project: Option<u32>,
    pub(super) submitted: Option<Submitted>,
    pub(super) until: Option<Time>,
}
#[derive(Debug)]
pub(super) struct Submitted {
    pub party: u64,
    pub name: Box<[u8]>,
    pub target: Target,
}
#[derive(Debug)]
pub(super) enum Target {
    First(First),
    Copies(forge::making::Copies),
    None,
}
impl DefaultProject {
    pub(crate) fn new() -> Self {
        Self { written: None, unnamed: false, making: None, ended: None, project: None, submitted: None, until: None }
    }
    #[must_use]
    pub const fn busy(&self) -> bool {
        self.making.is_some() || self.project.is_some()
    }
    #[must_use]
    pub fn adopting(&self) -> Option<&First> {
        self.until?;
        let Target::First(first) = &self.submitted.as_ref()?.target else { return None };
        Some(first)
    }
    /// The field's value: the submitted name while busy, else the person's draft or offer.
    #[must_use]
    pub fn shown<'a>(&'a self, offered: &'a [u8]) -> &'a [u8] {
        if self.busy()
            && let Some(submitted) = &self.submitted
        {
            return &submitted.name;
        }
        match &self.written {
            Some(written) => written,
            None => offered,
        }
    }
    /// What Create asks for: `shown` without its outer blanks.
    #[must_use]
    pub fn asked<'a>(&'a self, offered: &'a [u8]) -> &'a [u8] {
        self.shown(offered).trim_ascii()
    }
}
/// Ready's adoption, or Home's again (temper/docs/design/client/pages/README.md).
#[expect(clippy::partial_pub_fields, reason = "request correlation and reconciliation stay inside the page domain")]
#[derive(Debug, PartialEq, Eq)]
pub struct Adopting {
    pub project: u32,
    pub first: First,
    /// The request out, if one is.
    pub out: Option<jig_client::Key>,
    pub ended: Option<AdoptionEnded>,
    pub(super) party: u64,
    pub(super) checking: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub enum AdoptionEnded {
    Adopted,
    Refused(forge::Answer),
    Unknown,
}
/// The first project's name until the person writes another (3.5).
pub const OFFERED_NAME: &[u8] = b"my-project";
#[derive(Debug, PartialEq, Eq)]
pub enum Ended {
    Refused(jig_client::contract::Refusal),
    Unknown,
}
/// A real account alone keeps the playground offered (3.5).
#[must_use]
pub fn playground_offered(root: &dyn Root) -> Option<bool> {
    if !root.forge().deployment()?.welcome {
        return Some(false);
    }
    if !root.forge().playground_answered() {
        return None;
    }
    match root.forges() {
        Forges::Unknown => None,
        Forges::Ended => Some(true),
        Forges::Rows(rows) => {
            for row in rows {
                if row.mode != forges::Mode::Fake {
                    return Some(false);
                }
            }
            Some(true)
        }
    }
}

/// The outside screen replaces a project's page only once these facts are known
/// (temper/docs/design/client/pages/welcome.md, 1, With no project yet).
#[must_use]
pub fn no_project(root: &dyn Root) -> bool {
    if let crate::Address::Welcome { .. } = root.pages().address() {
        return false;
    }
    root.pages().me(root.client()).is_some() && root.pages().project().is_none() && root.forge().deployment().is_some()
}

/// The refusal to draw for the Model step, preferring personal accounts to the owner's deployment.
#[must_use]
pub fn model_too_large(root: &dyn Root) -> Option<jig_client::TooLarge> {
    let client = root.client();
    match accounts::too_large(client) {
        Some(refused) => Some(refused),
        None => root.forge().owner_deployment_too_large(client),
    }
}

/// The welcome reads model facts, including an ended watch.
#[must_use]
pub fn model_usable(root: &dyn Root) -> Option<bool> {
    let document = root.client().document(accounts::handle())?;
    let accounts = if document.state == State::Ended {
        None
    } else if let Some(Latest::Jig(jig_client::contract::Delivery::Accounts(accounts))) = document.latest {
        Some(accounts.as_ref())
    } else {
        return None;
    };
    let Some(accounts) = accounts else { return Some(false) };
    let Some(provider) = root.forge().playground_provider() else { return Some(accounts.usable) };
    Some(forge::model::other_model_usable(
        accounts,
        forge::model::owner_deployment(root.forge(), root.client()),
        provider,
    ))
}

/// `model_usable`, or a declaration whose host’s check is out (client/pages/README.md, *The try*).
#[must_use]
pub fn model_counts(root: &dyn Root) -> Option<bool> {
    if let Some(page) = root.pages().connect_model() {
        match page.check {
            connect_model::ProgramCheck::Declaring | connect_model::ProgramCheck::Checking { .. } => return Some(true),
            connect_model::ProgramCheck::Idle | connect_model::ProgramCheck::NotYet => {}
        }
    }
    model_usable(root)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    pub playground: bool,
    pub forge: bool,
    pub model: bool,
    pub step: crate::Step,
}
#[must_use]
pub fn setup(root: &dyn Root) -> Option<Setup> {
    if !root.forge().playground_answered()
        || root.forge().playground_running()
        || match decision(root) {
            Some(FirstRun::Empty | FirstRun::Unfinished { .. }) => false,
            Some(FirstRun::Whole) | None => true,
        }
    {
        return None;
    }
    let owner = accounts::current_me(root.client())?.deployment_role == Some(jig_client::contract::HeldRole::Owner);
    let mut connected = false;
    let mut started = false;
    let mut personal_connected = false;
    for row in &forge::listed::rows(root.forges(), forge::connect::playground(root.forge())) {
        if let forges::Connection::Connected { .. } = row.connection {
            personal_connected = true;
            connected |= !forge::connect::underway(row) && !forge::connect::failed(row);
            started = true;
        }
        started |= forge::connect::underway(row);
    }
    let model = !model_usable(root)?;
    let step = if owner && !started {
        crate::Step::Forge { forge: None }
    } else if model {
        crate::Step::Model { way: None }
    } else {
        crate::Step::Ready
    };
    Some(Setup {
        playground: !personal_connected && root.forge().playground().is_some(),
        forge: owner && !connected,
        model,
        step,
    })
}
