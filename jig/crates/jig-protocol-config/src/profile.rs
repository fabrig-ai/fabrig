//! Consistent stock limits, in each owner's types (protocol/limits.md).
mod standard;
use jig_domain_core_vocabulary as core;
use jig_domain_host as host;
use skein_lib::Duration;
/// The channel components' own numbers (protocol/channel/README.md, 10).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Link {
    pub chunk: u32,
    pub output_chunk_bytes: u32,
    pub name: u32,
    pub secret: u32,
    pub names: u32,
    pub opening: u32,
    pub handshake: Duration,
    pub hello: Duration,
    pub ping: Duration,
    pub silence: Duration,
    pub stall: Duration,
    pub backoff: Duration,
    pub ceiling: Duration,
    pub proved: Duration,
    pub busy: Duration,
    pub facts: u32,
}
/// The journal's sizes (`domain/root.md` 4, 10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JournalSizes {
    /// Commits in flight at once: the store's `sizes::Commits::in_flight` and the watermark's first term.
    pub commits: u32,
    /// Unique writes in one commit: the store's commit edge, `sizes::Commits::writes`.
    pub writes: u32,
    /// Outputs the journal's door holds (`Journal::now`): the watermark's second term.
    pub door: u32,
    /// Held outputs the journal releases in one call (`Journal::uncapped`).
    pub release: u32,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Limits {
    pub core: core::Limits,
    pub store: jig_protocol_store::Limits,
    pub hub: host::Limits,
    pub link: Link,
    pub token: u32,
    pub driver: skein_oauth_accounts::Limits,
    pub io: skein_io::Limits,
    pub journal: JournalSizes,
    pub routes: u32,
    pub clients: jig_protocol_engine_clients::Limits,
    pub clients_http: jig_protocol_engine_clients_http::Limits,
}
impl Limits {
    /// A job's output room as counted by the channel caps (protocol/channel/output.md, 4).
    #[must_use]
    pub fn link_output_room(&self) -> Option<u32> {
        u32::try_from(self.hub.output_room_bytes).ok()
    }
}

/// Jig's one stock of consistent limits (protocol/limits.md, the stock).
#[must_use]
pub fn stock() -> Limits {
    standard::limits()
}

/// The default for a person's words follows the effective message bound up to the wire ceiling.
#[must_use]
pub const fn default_people_words(message_bytes: u32) -> u32 {
    let ceiling = jig_client_protocol_wire::CEILINGS.message_words;
    if message_bytes < ceiling { message_bytes } else { ceiling }
}

/// A document retains every name the engine can admit.
pub(crate) const fn name_segments(
    tasks: &jig_domain_core_vocabulary::tasks::Limits,
    authority: &jig_domain_core_vocabulary::authority::Limits,
) -> u32 {
    let task =
        if tasks.hold_segments > tasks.authority_segments { tasks.hold_segments } else { tasks.authority_segments };
    if authority.segments > task { authority.segments } else { task }
}

/// Every admitted authority list fits independently of short document lists.
pub(crate) const fn authority_grants(
    tasks: &jig_domain_core_vocabulary::tasks::Limits,
    authority: &jig_domain_core_vocabulary::authority::Limits,
) -> u32 {
    if tasks.authority_grants > authority.grants { tasks.authority_grants } else { authority.grants }
}
pub(crate) const fn authority_executors(
    tasks: &jig_domain_core_vocabulary::tasks::Limits,
    authority: &jig_domain_core_vocabulary::authority::Limits,
) -> u32 {
    if tasks.executor_kinds > authority.executors { tasks.executor_kinds } else { authority.executors }
}

/// All retained sources, pending account sign-ins and the configured zero slot.
#[must_use]
pub const fn driver_places(accounts: &jig_domain_core_vocabulary::accounts::Limits) -> Option<u32> {
    let Some(sources) = accounts.accounts.checked_mul(accounts.sources) else { return None };
    let Some(pending) = sources.checked_add(accounts.sign_ins) else { return None };
    pending.checked_add(1)
}
