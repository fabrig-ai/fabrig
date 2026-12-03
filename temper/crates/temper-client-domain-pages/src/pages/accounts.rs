//! Borrowed account facts and row-bound operations (temper/docs/design/client/pages/README.md and temper/docs/design/client/root.md, 1.6).
use super::Request;
use crate::owner::Owner;
use jig_client::{Client, Handle, Latest, State, contract as c};
use skein_lib::Queue;
mod acts;
pub mod paste;
pub mod request;
pub mod terminal_login;
pub use paste::{Paste, PasteState};
mod ways;
pub use acts::{Act, Broken, Operation, Pending};
pub use ways::{Way, ways};
/// The carried-value bound (client/root.md, 1.6); the engine catalogue is staged.
pub const KEY_BYTES: usize = 4096;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub holder: c::AskAccountHolder,
    pub account: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignInState {
    Unknown,
    Started { source: u32 },
    Signing { source: u32 },
    Ended { source: u32 },
}

/// A fixed global handle outside the increasing page namespace; zero belongs to `me`.
#[must_use]
pub fn handle() -> Handle {
    Handle { asker: Owner::Pages.asker(), number: u64::MAX }
}

#[must_use]
pub fn too_large(client: &Client) -> Option<jig_client::TooLarge> {
    client.document(handle())?.too_large
}

/// Missing, behind and ended watches are unknown, rather than false availability.
#[must_use]
pub fn document(client: &Client) -> Option<&c::Accounts> {
    current_me(client)?;
    let doc = client.document(handle())?;
    if doc.state != State::Live {
        return None;
    }
    if let Latest::Jig(c::Delivery::Accounts(accounts)) = doc.latest? { Some(accounts) } else { None }
}

/// A page-local confirmation, never kept across a reload (client/pages/README.md, Ready's place).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Added {
    pub provider: u32,
    pub kind: crate::WayKind,
}

#[derive(Debug)]
pub struct Accounts {
    pub added: Option<Added>,
    /// The standalone connection’s Ready place keeps its automatic trial alive.
    pub added_from_connect: bool,
    /// The row request whose successful end has already supplied its line.
    pub announced: Option<jig_client::Key>,
    pub deployment: Option<Handle>,
    pub key_for: Option<(Row, Option<u32>)>,
    pub request_row: Option<Row>,
    pub request: request::Request,
    pub members: Option<super::members::Members>,
}

impl Default for Accounts {
    fn default() -> Self {
        Self::new()
    }
}

impl Accounts {
    #[must_use]
    pub fn new() -> Self {
        Self {
            added: None,
            added_from_connect: false,
            announced: None,
            deployment: None,
            key_for: None,
            request_row: None,
            request: request::Request::default(),
            members: None,
        }
    }

    pub(crate) fn configure(&mut self, owner: bool, next: &mut u64, out: &mut Queue<Request>) {
        let deployment_key = match self.key_for {
            Some((row, _)) => row.holder == c::AskAccountHolder::Deployment,
            None => false,
        };
        if !owner && self.deployment.is_some() && deployment_key {
            self.request.clear_key();
            self.request.confirm = None;
            self.key_for = None;
        }
        if owner && self.deployment.is_none() {
            let handle = Handle { asker: Owner::Pages.asker(), number: *next };
            *next = next.checked_add(1).expect("page handles fit");
            self.deployment = Some(handle);
            out.push(Request::Client(jig_client::Event::Watch {
                handle,
                subject: jig_client::Watchable::Jig(c::Subject::Deployment),
            }));
        } else if !owner && let Some(handle) = self.deployment.take() {
            out.push(Request::Client(jig_client::Event::Unwatch { handle }));
        }
    }

    pub(crate) fn configure_members(&mut self, open: bool, client: &Client, next: &mut u64, out: &mut Queue<Request>) {
        let mut needed = false;
        if open {
            if let Some(doc) = document(client) {
                for account in &doc.accounts {
                    needed |= uses_people(account.uses.as_ref());
                }
            }
            if let Some(doc) = self.deployment(client) {
                for account in &doc.accounts {
                    needed |= uses_people(account.uses.as_ref());
                }
            }
        }
        if !needed {
            self.members = None;
            return;
        }
        if self.members.is_none() {
            self.members = Some(super::members::Members::new());
        }
        if let Some(members) = &mut self.members {
            members.configure(current_me(client), next, out);
        }
    }

    /// Members' name, then login; an unread person has no known name (client/pages/accounts-words.md, 1).
    #[must_use]
    pub fn party_name(&self, party: u64) -> Option<&[u8]> {
        self.members.as_ref()?.party_name(party)
    }

    pub(crate) fn leave(&mut self, out: &mut Queue<Request>) {
        self.members = None;
        self.added = None;
        self.added_from_connect = false;
        self.request.clear_key();
        self.request.confirm = None;
        self.key_for = None;
        if let Some(handle) = self.deployment.take() {
            out.push(Request::Client(jig_client::Event::Unwatch { handle }));
        }
    }

    #[must_use]
    pub fn deployment_too_large(&self, client: &Client) -> Option<jig_client::TooLarge> {
        if current_me(client)?.deployment_role != Some(c::HeldRole::Owner) {
            return None;
        }
        client.document(self.deployment?)?.too_large
    }

    #[must_use]
    pub fn deployment<'a>(&self, client: &'a Client) -> Option<&'a c::Deployment> {
        if current_me(client)?.deployment_role != Some(c::HeldRole::Owner) {
            return None;
        }
        let doc = client.document(self.deployment?)?;
        if doc.state != State::Live {
            return None;
        }
        if let Latest::Jig(c::Delivery::Deployment(deployment)) = doc.latest? { Some(deployment) } else { None }
    }
}

fn uses_people(uses: Option<&skein_lib::List<c::AccountUse>>) -> bool {
    if let Some(uses) = uses {
        for use_ in uses {
            if let c::AccountUse::Party(_) = use_ {
                return true;
            }
        }
    }
    false
}

/// Current identity only; old owner facts cannot keep a deployment watch open.
#[must_use]
pub fn current_me(client: &Client) -> Option<&c::Me> {
    let doc = client.document(super::me_handle())?;
    if doc.state != State::Live {
        return None;
    }
    if let Latest::Jig(c::Delivery::Me(me)) = doc.latest? { Some(me) } else { None }
}

/// Only this request's successful end supplies a line; declined usage stays in its panel.
pub(crate) fn signed_in(request: &request::Request, client: &Client, chosen: Option<u32>) -> Option<Added> {
    let SignInState::Ended { source } = request.sign_in_state(client) else { return None };
    let last = document(client)?.last_end.as_ref()?;
    if last.source != source {
        return None;
    }
    let account = match last.end {
        c::AccountEnd::Made { account, declined: false } | c::AccountEnd::Renewed { account, declined: false } => {
            account
        }
        c::AccountEnd::Made { declined: true, .. }
        | c::AccountEnd::Renewed { declined: true, .. }
        | c::AccountEnd::Refused { .. }
        | c::AccountEnd::Failed { .. } => return None,
    };
    if let Some(pending) = &request.pending
        && let c::Ask::SignIn { provider, .. } = &pending.ask
    {
        return Some(Added { provider: *provider, kind: crate::WayKind::SignIn });
    }
    if let Some(provider) = chosen {
        return Some(Added { provider, kind: crate::WayKind::SignIn });
    }
    for row in &document(client)?.accounts {
        if row.number == account {
            return Some(Added { provider: row.provider?, kind: crate::WayKind::SignIn });
        }
    }
    None
}

/// The named program's host check (temper/docs/design/domain/trial.md, 6.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramSignIn {
    Waiting,
    SignedIn { usable: bool },
    NotSignedIn,
}

#[must_use]
pub fn program_sign_in(doc: &c::Accounts, source: u32) -> ProgramSignIn {
    for account in &doc.accounts {
        for row in &account.sources {
            if row.number == source && row.kind == c::AccountKind::Program {
                return program_observation(doc, row);
            }
        }
    }
    if doc.settled && !doc.cut && doc.program_hosts.is_empty() {
        ProgramSignIn::NotSignedIn
    } else {
        ProgramSignIn::Waiting
    }
}

fn program_observation(doc: &c::Accounts, source: &c::AccountSource) -> ProgramSignIn {
    let mut signed_in = false;
    for host in &doc.program_hosts {
        if !host.connected {
            continue;
        }
        if host.awaiting_logins || source.name.is_none() {
            return ProgramSignIn::Waiting;
        }
        for login in &host.programs {
            if source.name.as_deref() != Some(login.name.as_ref()) {
                continue;
            }
            match &login.state {
                None => return ProgramSignIn::Waiting,
                Some(c::ProgramState::Usable) => signed_in = true,
                Some(
                    c::ProgramState::NotSignedIn
                    | c::ProgramState::SignedInOtherwise { .. }
                    | c::ProgramState::Failed { .. },
                ) => {}
            }
        }
    }
    // The host sees the login even when the source's hold prevents runs.
    if source.usable || (signed_in && doc.settled) {
        ProgramSignIn::SignedIn { usable: source.usable }
    } else if doc.settled && !doc.cut {
        ProgramSignIn::NotSignedIn
    } else {
        ProgramSignIn::Waiting
    }
}
