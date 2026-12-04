//! The two map requests of a settled close (jig/docs/design/protocol/store/README.md, 8).
use crate::{Below, Event, Limits, Request, Store, checkpoints::taking, directory};
use skein_io::file;
use skein_lib::{Env, Queue, Token};

const OWNER: Token = Token::new(u64::MAX - 2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Snapshots {
    store_pending: bool,
    secrets_pending: bool,
}

pub(super) enum Input {
    Ask,
    Fire,
    File(file::Event),
}

impl Snapshots {
    pub(super) fn new() -> Self {
        Self { store_pending: true, secrets_pending: true }
    }
    pub(super) fn ready(self, component: &Store) -> bool {
        self.store_pending && skein_kv::is_ready(&component.stores.store, &component.limits.store)
            || self.secrets_pending && skein_kv::is_ready(&component.stores.secrets, &component.limits.secrets)
    }
    /// True while another snapshot answer is needed. A refusal or failure skips the wait.
    pub(super) fn step(
        &mut self,
        component: &mut Store,
        env: &Env<Limits>,
        secret: bool,
        input: Input,
        below: &mut Below,
    ) -> bool {
        let kv_env = directory::env(component, env, secret);
        let (pending, map, files) = if secret {
            (&mut self.secrets_pending, &mut component.stores.secrets, &mut below.secrets)
        } else {
            (&mut self.store_pending, &mut component.stores.store, &mut below.store)
        };
        if !*pending {
            return true;
        }
        let mut above = Queue::uncapped();
        match input {
            Input::Ask => skein_kv::down(map, &kv_env, skein_kv::Request::Snapshot { owner: OWNER }, &mut above, files),
            Input::Fire => {
                if skein_kv::is_ready(map, &kv_env.limits) {
                    skein_kv::fire(map, &kv_env, &mut above, files);
                }
            }
            Input::File(event) => skein_kv::up(map, &kv_env, event, &mut above, files),
        }
        for event in &above {
            match event {
                skein_kv::Event::Snapshotted { owner } if *owner == OWNER => *pending = false,
                skein_kv::Event::Refused { owner, .. } | skein_kv::Event::Failed { owner, .. } if *owner == OWNER => {
                    return false;
                }
                skein_kv::Event::Held { owner, .. } if *owner == taking::OWNER => {
                    // A hold pending when we canceled can still be granted by a map's terminal.
                    taking::release(component, !secret, secret, below);
                }
                skein_kv::Event::Opened { .. }
                | skein_kv::Event::Committed { .. }
                | skein_kv::Event::Refused { .. }
                | skein_kv::Event::Failed { .. }
                | skein_kv::Event::Got { .. }
                | skein_kv::Event::Loaded { .. }
                | skein_kv::Event::LogRead { .. }
                | skein_kv::Event::LogUnread { .. }
                | skein_kv::Event::Held { .. }
                | skein_kv::Event::Released { .. }
                | skein_kv::Event::Snapshotted { .. }
                | skein_kv::Event::Closed { .. }
                | skein_kv::Event::OpenFailed { .. }
                | skein_kv::Event::Recovered { .. }
                | skein_kv::Event::RecoveryFailed { .. } => {}
            }
        }
        self.store_pending || self.secrets_pending
    }
}

pub(super) fn refuse(request: Request, above: &mut Queue<Event>) {
    match request {
        Request::Checkpoint { owner, .. }
        | Request::HoldCheckpoint { owner, .. }
        | Request::RemoveCheckpoint { owner, .. } => {
            above.push(Event::CheckpointRefused { owner, why: crate::CheckpointRefusal::Unavailable });
        }
        Request::Close { .. }
        | Request::Open { .. }
        | Request::Switch { .. }
        | Request::Rehearse { .. }
        | Request::Back { .. }
        | Request::Job { .. }
        | Request::Commit { .. }
        | Request::Restore { .. }
        | Request::Load { .. }
        | Request::Read { .. }
        | Request::Get { .. }
        | Request::Secrets { .. }
        | Request::Transcript { .. }
        | Request::Output { .. } => {}
    }
}
