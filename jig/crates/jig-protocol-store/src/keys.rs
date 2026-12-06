//! Ordered keys and owner tags (protocol/store/keys.md, sections 1.1 and 1.2).
use alloc::boxed::Box;
use jig_domain_core_vocabulary as domain;
use skein_kv::{KeyReader, KeyWriter};
mod accounts;
mod core;
mod notes;
mod own;
mod people;
mod settings;
pub(crate) use settings::{changed_model, model_changes, worker_changes};
mod tasks;
pub(crate) use own::OUTPUT_PLACES;
pub use own::Own;
pub const COMPONENT: u8 = 0;
pub const JIG: u8 = 1;
pub const APPLICATION: u8 = 2;
/// Owner tags and their census prefix lengths (protocol/store/keys.md, 1.2, and protocol/store/growth.md, 1.3).
pub(crate) const TAGS: &[(u8, u8)] = &[(COMPONENT, 2), (JIG, 3), (APPLICATION, 2)];

/// Names beside the key writers, one per family prefix (6.3).
pub const KEYSPACES: &[(&[u8], &str)] = &[
    (&[0, 0], "component.format"),
    (&[0, 1], "component.transcripts"),
    (&[0, 2], "component.attempts"),
    (&[0, 4], "component.wires"),
    (&[0, 5], "component.openings"),
    (&[0, 6], "component.registry-layouts"),
    (&[0, 7], "component.registry-texts"),
    (&[0, 8], "component.jobs"),
    (&[0, 9], "component.logs"),
    (&[0, 10], "component.histories"),
    (&[0, 11], "component.turn-logs"),
    (&[0, 12], "component.log-attempts"),
    (&[0, 13], "component.floor"),
    (&[0, 14], "component.registry-orders"),
    (&[0, OUTPUT_PLACES], "component.output-places"),
    (&[1, 0, 0], "core.deployment"),
    (&[1, 0, 1], "core.projections"),
    (&[1, 0, 2], "core.run-proofs"),
    (&[1, 0, 3], "core.calls"),
    (&[1, 0, 4], "core.turns"),
    (&[1, 0, 5], "core.terminals"),
    (&[1, 0, 6], "core.proposal-decisions"),
    (&[1, 0, 7], "core.escalation-decisions"),
    (&[1, 0, 8], "core.settings"),
    (&[1, 0, 9], "core.settings-history"),
    (&[1, 0, 10], "core.parts"),
    (&[1, 1, 0], "tasks.live"),
    (&[1, 1, 1], "tasks.stubs"),
    (&[1, 1, 2], "tasks.ledgers"),
    (&[1, 1, 3], "tasks.writers"),
    (&[1, 1, 4], "tasks.pools"),
    (&[1, 1, 5], "tasks.person-proposals"),
    (&[1, 1, 6], "tasks.ended"),
    (&[1, 1, 7], "tasks.closed-ledgers"),
    (&[1, 1, 8], "tasks.decided-proposals"),
    (&[1, 1, 9], "tasks.history"),
    (&[1, 1, 10], "tasks.milestones"),
    (&[1, 1, 11], "tasks.activity"),
    (&[1, 1, 12], "tasks.updates"),
    (&[1, 1, 13], "tasks.results"),
    (&[1, 1, 17], "tasks.ended-delegates"),
    (&[1, 1, 18], "tasks.delegates"),
    (&[1, 1, 19], "tasks.ended-by-party"),
    (&[1, 1, 20], "tasks.ended-by-project"),
    (&[1, 1, 21], "tasks.placed-holds"),
    (&[1, 1, 22], "tasks.attempts"),
    (&[1, 1, 23], "tasks.holds"),
    (&[1, 1, 24], "tasks.live-cold"),
    (&[1, 1, 30], "tasks.summaries"),
    (&[1, 1, 31], "tasks.retention"),
    (&[1, 1, 33], "tasks.ended-work-by-project"),
    (&[1, 1, 34], "tasks.timeline"),
    (&[1, 1, 35], "tasks.timeline-index"),
    (&[1, 1, 36], "tasks.timeline-seal"),
    (&[1, 2, 0], "people.people"),
    (&[1, 2, 1], "people.read-results"),
    (&[1, 2, 2], "people.read-conversations"),
    (&[1, 2, 3], "people.sign-ins"),
    (&[1, 2, 4], "people.roles"),
    (&[1, 2, 5], "people.policies"),
    (&[1, 2, 6], "people.answers"),
    (&[1, 2, 7], "people.ended-reads"),
    (&[1, 2, 8], "people.acted"),
    (&[1, 2, 9], "people.deletions"),
    (&[1, 2, 10], "people.public"),
    (&[1, 2, 11], "people.deleted"),
    (&[1, 3, 0], "notes.entries"),
    (&[1, 3, 1], "notes.lines"),
    (&[1, 4, 0], "accounts.next"),
    (&[1, 4, 1], "accounts.accounts"),
    (&[1, 4, 2], "accounts.sources"),
    (&[1, 4, 3], "component.installation"),
    (&[1, 4, 4], "accounts.issued"),
    (&[1, 4, 5], "accounts.facts"),
];

/// The accounts child's tag under jig's, after the core's own and the tasks',
/// people's and notes' children (4.2).
pub const ACCOUNTS: u8 = 4;
/// The installation's identifier's key (4.4): the accounts' one row without a
/// key of its own, after the tags of the domain's accounts keys (the counter,
/// an account, a source: 0 to 2).
#[must_use]
pub fn installation(limit: u32) -> Option<Box<[u8]>> {
    let mut writer = KeyWriter::new(limit);
    writer.tag(JIG);
    writer.tag(ACCOUNTS);
    writer.tag(3);
    writer.finish()
}
#[must_use]
pub fn encode_own(key: &Own, limit: u32) -> Option<Box<[u8]>> {
    let mut writer = KeyWriter::new(limit);
    writer.tag(COMPONENT);
    own::write(&mut writer, key);
    writer.finish()
}
#[must_use]
pub fn decode_own(bytes: &[u8]) -> Option<Own> {
    let mut reader = KeyReader::new(bytes);
    if reader.tag()? != COMPONENT {
        return None;
    }
    let key = own::read(&mut reader)?;
    if !reader.is_empty() {
        return None;
    }
    Some(key)
}
/// Registry order key (protocol/store/layouts.md, 3), at its own tag.
#[must_use]
pub fn order(family: &str, number: u16, limit: u32) -> Option<Box<[u8]>> {
    let mut writer = KeyWriter::new(limit);
    writer.tag(COMPONENT);
    writer.tag(14);
    own::write_type(&mut writer, family, number);
    writer.finish()
}

#[must_use]
pub fn decode_order(bytes: &[u8]) -> Option<(Box<str>, u16)> {
    let mut reader = KeyReader::new(bytes.strip_prefix(&[COMPONENT, 14])?);
    let ty = own::read_type(&mut reader)?;
    if !reader.is_empty() {
        return None;
    }
    Some(ty)
}

#[must_use]
pub fn encode(key: &domain::Key, limit: u32) -> Option<Box<[u8]>> {
    let mut writer = KeyWriter::new(limit);
    writer.tag(JIG);
    match key {
        domain::Key::Core(key) => {
            writer.tag(0);
            core::write(&mut writer, key);
        }
        domain::Key::People(key) => {
            writer.tag(2);
            people::write(&mut writer, key);
        }
        domain::Key::Tasks(key) => {
            writer.tag(1);
            tasks::write(&mut writer, key);
        }
        domain::Key::Notes(key) => {
            writer.tag(3);
            notes::write(&mut writer, key);
        }
        domain::Key::Accounts(key) => {
            writer.tag(ACCOUNTS);
            accounts::write(&mut writer, key);
        }
    }
    writer.finish()
}
#[must_use]
pub fn decode(bytes: &[u8]) -> Option<domain::Key> {
    let mut reader = KeyReader::new(bytes);
    if reader.tag()? != JIG {
        return None;
    }
    let key = match reader.tag()? {
        0 => domain::Key::Core(core::read(&mut reader)?),
        1 => domain::Key::Tasks(tasks::read(&mut reader)?),
        2 => domain::Key::People(people::read(&mut reader)?),
        3 => domain::Key::Notes(notes::read(&mut reader, bytes.len())?),
        ACCOUNTS => domain::Key::Accounts(accounts::read(&mut reader)?),
        _ => return None,
    };
    if !reader.is_empty() {
        return None;
    }
    Some(key)
}
#[must_use]
pub fn application(key: &[u8], limit: u32) -> Option<Box<[u8]>> {
    let mut writer = KeyWriter::new(limit);
    writer.tag(APPLICATION);
    for &byte in key {
        writer.tag(byte);
    }
    writer.finish()
}
#[must_use]
pub fn of_application(bytes: &[u8]) -> Option<&[u8]> {
    let (&tag, key) = bytes.split_first()?;
    if tag != APPLICATION {
        return None;
    }
    Some(key)
}

/// Log-held ranges, including milestones which no writer puts (protocol/store/logs.md, 2).
pub(crate) const LOGGED: &[crate::KeyRange] = &[
    crate::KeyRange { from: &[1, 0, 5], to: &[1, 0, 6] },
    crate::KeyRange { from: &[1, 0, 6, 0], to: &[1, 0, 6, 1] },
    crate::KeyRange { from: &[1, 0, 7], to: &[1, 0, 8] },
    crate::KeyRange { from: &[1, 1, 6], to: &[1, 1, 7] },
    crate::KeyRange { from: &[1, 1, 9], to: &[1, 1, 12] },
    crate::KeyRange { from: &[1, 1, 22], to: &[1, 1, 24] },
];

/// The task whose history log holds this key (protocol/store/logs.md, 2).
#[must_use]
pub fn logged(key: &[u8]) -> Option<u64> {
    let (task, tail) = logged_prefix(key)?;
    let ended = key.starts_with(&[JIG, 1, 6]);
    if tail.len() != if ended { 0 } else { 8 } {
        return None;
    }
    Some(task)
}

/// An interval can start at a family's task prefix, before any row's suffix.
pub(crate) fn logged_prefix(key: &[u8]) -> Option<(u64, &[u8])> {
    let ([JIG, 0, 5 | 7, rest @ ..] | [JIG, 1, 6 | 9 | 10 | 11 | 22 | 23, rest @ ..] | [JIG, 0, 6, 0, rest @ ..]) = key
    else {
        return None;
    };
    let (task, tail) = rest.split_first_chunk::<8>()?;
    Some((u64::from_be_bytes(*task), tail))
}
