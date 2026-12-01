//! Capability refusals invalidate the adopted facts before another decision
//! can use them (jig/docs/design/domain/connectors.md, 12). Its reads wait
//! for room in the read line (temper/docs/design/domain/forge/keeping-up.md, 3).
use crate::domain::{
    self,
    read_line::{self, Waiter},
};
use crate::{Domain, Kinds, Limits, Protection, Request, Role, Stored};
use alloc::boxed::Box;
use skein_forge::api;
use skein_lib::{Env, Queue, Token};

#[derive(Hash, Debug)]
enum Stage {
    Permission,
    Settings { permission: api::Permission },
    Protection { permission: api::Permission, settings: api::Settings, branch: Box<[u8]> },
    Released,
}
#[derive(Hash, Debug)]
pub(crate) struct Pending {
    repository: api::Repository,
    stage: Stage,
}

pub(crate) fn refresh(d: &mut Domain, env: &Env<Limits>, repository: api::Repository, out: &mut Queue<Request>) {
    let Some(row) = d.repositories.get_mut(&repository) else { return };
    row.kinds = kinds(api::Permission::None, row.role, &row.settings);
    out.push(Request::Save { read_afresh: None, release: None, record: Stored::Repository(row.as_ref().clone()) });
    let mut released = None;
    for (owner, pending) in &d.capabilities {
        if let Stage::Released = pending.stage {
            released = Some(*owner);
        } else if pending.repository == repository {
            return;
        }
    }
    if d.capabilities.len() >= env.limits.repositories {
        // A released repository cannot reserve a refresh slot for a live one.
        let Some(owner) = released else { return };
        d.capabilities.remove(&owner);
        d.read_line.leave(Waiter::Capabilities(owner));
    }
    let Some(sequence) = d.sequence.checked_add(1) else { return };
    if sequence >= 1_u64 << 60_u32 {
        return;
    }
    d.sequence = sequence;
    let owner = Token::new(sequence | (1_u64 << 60_u32));
    d.capabilities.insert(owner, Pending { repository, stage: Stage::Permission }).expect("one refresh per repository");
    ask(d, env, owner, out);
}

pub(crate) fn ask(d: &mut Domain, env: &Env<Limits>, owner: Token, out: &mut Queue<Request>) {
    let Some(pending) = d.capabilities.get(&owner) else { return };
    let repository = pending.repository;
    if !d.repositories.contains_key(&repository) {
        d.capabilities.remove(&owner);
        return;
    }
    let read = match &pending.stage {
        Stage::Permission => {
            let Some(user) = d.writers.get(&repository.forge).copied() else {
                d.capabilities.remove(&owner);
                return;
            };
            api::Read::Permission { user }
        }
        Stage::Settings { .. } => api::Read::Settings,
        Stage::Protection { branch, .. } => api::Read::Protection { branch: branch.clone() },
        Stage::Released => {
            d.capabilities.remove(&owner);
            return;
        }
    };
    domain::child(d, env, skein_forge_client::Event::Read { owner, repository, read }, out);
}

pub(crate) fn answered(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    result: Result<api::Answer, api::Error>,
    out: &mut Queue<Request>,
) {
    if result == Err(api::Error::Busy) && !d.stopping {
        read_line::join(d, Waiter::Capabilities(owner), env.now, out);
        return;
    }
    let Some(mut pending) = d.capabilities.remove(&owner) else { return };
    let repository = pending.repository;
    pending.stage = match pending.stage {
        Stage::Permission => {
            let Ok(api::Answer::Permission(permission)) = result else { return };
            Stage::Settings { permission: permission.permission }
        }
        Stage::Settings { permission } => {
            let Ok(api::Answer::Settings(settings)) = result else { return };
            let Some(row) = d.repositories.get(&repository) else { return };
            Stage::Protection { permission, settings, branch: row.landing.clone() }
        }
        Stage::Protection { permission, settings, .. } => {
            let protection = match result {
                Ok(api::Answer::Protection(Some(rule))) => Protection::Rule(rule),
                Ok(api::Answer::Protection(None)) => Protection::Absent,
                Err(api::Error::Forbidden) => Protection::Unknown,
                Ok(_) | Err(_) => return,
            };
            let Some(row) = d.repositories.get_mut(&repository) else { return };
            row.kinds = kinds(permission, row.role, &settings);
            row.settings = settings;
            row.protection = protection;
            out.push(Request::Save {
                read_afresh: None,
                release: None,
                record: Stored::Repository(row.as_ref().clone()),
            });
            crate::workflows::read(d, env, repository, None, out);
            return;
        }
        Stage::Released => return,
    };
    d.capabilities.insert(owner, pending).expect("refresh advances in its reserved slot");
    ask(d, env, owner, out);
}

pub(crate) fn release_repository(d: &mut Domain, repository: api::Repository) {
    let mut found = None;
    for (owner, pending) in &d.capabilities {
        if let Stage::Released = pending.stage {
            continue;
        }
        if pending.repository == repository {
            found = Some(*owner);
            break;
        }
    }
    let Some(owner) = found else { return };
    if d.read_line.retry_at(Waiter::Capabilities(owner)).is_some() {
        // Leave the place for the line to reach, but never read through a new adoption.
        d.capabilities.get_mut(&owner).expect("found refresh").stage = Stage::Released;
    } else {
        d.capabilities.remove(&owner);
    }
}

fn kinds(permission: api::Permission, role: Role, settings: &api::Settings) -> Kinds {
    let read = permission != api::Permission::None;
    let write = match permission {
        api::Permission::Write | api::Permission::Admin => role != Role::Context,
        api::Permission::None | api::Permission::Read => false,
    };
    Kinds {
        read,
        push: write,
        open: write,
        land: write && (settings.merge || settings.squash || settings.rebase),
        review: write,
        status: write,
        comment: write,
        issue: write,
        branch: write,
    }
}
