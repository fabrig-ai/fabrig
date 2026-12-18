//! Token state and account lookup (protocol/services.md, 4.2).
use crate::settings;
use alloc::boxed::Box;
use skein_lib::{Duration, List, Map, Secret, Wall};
use temper_protocol_worker_wire::v1;

/// One installation's git token, supplied by the component; never stored, never in a root.
#[derive(PartialEq, Eq, Debug)]
pub struct Entry {
    pub account: u64,
    pub login: Box<[u8]>,
    pub token: Secret,
    pub expires: Wall,
}
/// A kept identity and announcement state, updated by the component's token events.
#[derive(Debug)]
pub struct Forge {
    pub number: u32,
    pub login: Box<[u8]>,
    pub author: settings::Author,
    pub entries: Map<u64, Entry>,
    pub announced: bool,
    pub made: List<(Box<[u8]>, u64)>,
}
/// The held entries in installation order and the earliest expiry among them.
#[derive(Debug)]
pub struct Fold {
    pub entries: List<v1::Entry>,
    pub expires: Option<Wall>,
}
impl Fold {
    /// How long the value made from these entries stays valid at `now`: until the earliest
    /// expiry, without bound when no entry is held.
    #[must_use]
    pub fn valid(&self, now: Wall) -> Duration {
        match self.expires {
            Some(expires) => Duration::from_nanos(expires.as_nanos().saturating_sub(now.as_nanos())),
            None => Duration::from_nanos(u64::MAX),
        }
    }
}
impl Forge {
    /// The entries in installation order and their earliest expiry.
    #[must_use]
    pub fn fold(&self) -> Fold {
        let mut entries = List::with_capacity(self.entries.len());
        let mut expires: Option<Wall> = None;
        for (_, entry) in &self.entries {
            entries
                .push(v1::Entry {
                    account: entry.account,
                    account_login: entry.login.clone(),
                    token: entry.token.clone(),
                })
                .expect("bounded entries");
            expires = Some(match expires {
                Some(previous) => entry.expires.min(previous),
                None => entry.expires,
            });
        }
        Fold { entries, expires }
    }
    /// Fold the entries for a new generation and keep their owners for account lookup.
    pub fn announce(&mut self) -> Fold {
        self.made.truncate(0);
        for (_, entry) in &self.entries {
            self.made.push((entry.login.clone(), entry.account)).expect("bounded entries");
        }
        self.fold()
    }
}
/// Token state shared with the component, bounded by the deployment forge limit.
#[derive(Debug)]
pub struct Tokens {
    /// Kept identities and token state updated by the component's events.
    pub forges: Map<u16, Forge>,
}
impl Tokens {
    #[must_use]
    pub fn empty() -> Self {
        Self { forges: Map::with_capacity(0) }
    }
    /// Reserve token state from the checked deployment settings.
    #[must_use]
    pub fn new(settings: &settings::Engine) -> Self {
        Self { forges: Map::with_capacity(settings.limits.forge.forges) }
    }
    /// Whether a kept identity matches a record being installed.
    #[must_use]
    pub fn same_identity(&self, identity: &settings::Identity) -> bool {
        match self.forges.get(&identity.forge) {
            Some(held) => {
                held.number == identity.number && held.login == identity.login && held.author == identity.author
            }
            None => false,
        }
    }
    /// Remove the forge and return its identity number to the component.
    pub fn forget(&mut self, forge: u16) -> Option<u32> {
        match self.forges.remove(&forge) {
            Some(state) => Some(state.number),
            None => None,
        }
    }
    /// Keep an installation's token; whether it makes a new generation (an unchanged entry makes none).
    pub fn token(&mut self, forge: u16, installation: u64, entry: Entry) -> bool {
        let Some(state) = self.forges.get_mut(&forge) else { return false };
        if state.entries.get(&installation) == Some(&entry) {
            return false;
        }
        state.entries.insert(installation, entry).expect("component bounds installations");
        state.announced
    }
    /// Drop an installation's token; whether it makes a new generation.
    pub fn removed(&mut self, forge: u16, installation: u64) -> bool {
        let Some(state) = self.forges.get_mut(&forge) else { return false };
        state.entries.remove(&installation).is_some() && state.announced
    }
    /// Prune installations no longer in the ascending `accepted` set; whether it makes a new generation.
    pub fn accepted(&mut self, forge: u16, accepted: &[u64]) -> bool {
        let Some(state) = self.forges.get_mut(&forge) else { return false };
        let mut removed = List::with_capacity(state.entries.len());
        for (installation, _) in &state.entries {
            if accepted.binary_search(installation).is_err() {
                removed.push(*installation).expect("bounded entries");
            }
        }
        for installation in &removed {
            state.entries.remove(installation);
        }
        !removed.is_empty() && state.announced
    }
    /// Mark the forge connected; whether this is the first, which announces everything held.
    pub fn connected(&mut self, forge: u16) -> bool {
        let Some(state) = self.forges.get_mut(&forge) else { return false };
        !core::mem::replace(&mut state.announced, true)
    }
    /// Install identity state before the component supplies its tokens.
    pub fn keep(&mut self, identity: &settings::Identity, installations: u32) {
        self.forges
            .insert(
                identity.forge,
                Forge {
                    number: identity.number,
                    login: identity.login.clone(),
                    author: identity.author.clone(),
                    entries: Map::with_capacity(installations),
                    announced: false,
                    made: List::with_capacity(installations),
                },
            )
            .expect("kept forge capacity");
    }
}
/// Match the owner's ASCII login against the last value made.
#[must_use]
pub fn account(tokens: &Tokens, forge: u16, owner: &[u8]) -> Option<u64> {
    let state = tokens.forges.get(&forge)?;
    for (login, account) in &state.made {
        if login.eq_ignore_ascii_case(owner) {
            return Some(*account);
        }
    }
    None
}
