//! A warm job's client and the fake git/disk boundary (temper/docs/design/domain/worker/bases.md, 3–5).

use std::collections::BTreeMap;

use skein_lib::{Time, Token};
use temper_worker_domain_checkout::Event;
use temper_worker_domain_checkout::bases::{self, Copies, Kept, Placed, Step, WarmHook, WarmSpec, Warmed};
use temper_worker_domain_checkout::git::{Commit, Done, Fault, Op, PushDiagnostic};

use super::{Work, World};
use crate::translate;

#[derive(Debug, Default)]
pub(super) struct Updates {
    pub(super) clients: BTreeMap<u64, Update>,
    pub(super) holds: BTreeMap<Token, u64>,
    clone_supported: bool,
}

/// The warm job's two answers and each operation its update asked of git.
#[derive(Debug)]
pub struct Update {
    pub hold: Option<Token>,
    pub warmed: Option<Warmed>,
    pub placed: Option<Placed>,
    pub io: Vec<WarmIo>,
    pub cancels: u32,
    remote: Box<[u8]>,
    head: Commit,
    identity: u32,
    account: Option<u64>,
    git: Option<Box<[u8]>>,
    placing: bool,
    fail_at: Option<Step>,
}

#[derive(Debug)]
pub struct WarmIo {
    pub op: Op,
    pub step: Step,
    pub asked: Time,
    pub ended: Option<Time>,
}

impl World {
    /// A party writes a path on main and returns the new head, through the fake forge.
    pub fn edit_main(&mut self, place: usize, path: &[u8], bytes: &[u8]) -> Commit {
        self.forge.at(self.now);
        let head = self.forge.advance(&self.repositories[place].remote, b"main", path, bytes);
        self.check_moves();
        translate::commit(head)
    }

    /// Put a hook in the next head; the checkout only sees its entry in that tree.
    pub fn add_warm_hook(&mut self, place: usize) -> Commit {
        self.edit_main(place, translate::WARM_HOOK, b"#!/bin/sh\nexit 0\n")
    }

    /// Send a warm job's checkout request on the next iteration.
    pub fn warm(&mut self, spec: WarmSpec) -> u64 {
        let client = self.wire.name();
        let update = Update {
            hold: None,
            warmed: None,
            placed: None,
            io: Vec::new(),
            cancels: 0,
            remote: spec.remote.clone(),
            head: spec.head,
            identity: spec.identity,
            account: spec.account,
            git: spec.git.clone(),
            placing: false,
            fail_at: None,
        };
        assert!(self.updates.clients.insert(client, update).is_none());
        self.send(Event::Warm { client: Token::new(client), spec });
        client
    }

    /// Send a request directly from a scripted warm client.
    pub fn send(&mut self, event: Event) {
        self.stage.push(event);
    }

    pub fn place(&mut self, client: u64, hook: WarmHook) {
        let update = self.updates.clients.get_mut(&client).expect("submitted warm client");
        assert!(matches!(update.warmed, Some(Warmed::Ready { .. })) && !update.placing);
        update.placing = true;
        let hold = update.hold.expect("ready holds a base");
        self.send(Event::Place { hold, hook });
    }

    /// Fail one operation with a bounded diagnostic, after the first move for Place and before writes otherwise.
    pub fn fail_warm_at(&mut self, client: u64, step: Step) {
        let update = self.updates.clients.get_mut(&client).expect("submitted warm client");
        assert!(update.fail_at.replace(step).is_none());
    }

    #[must_use]
    pub fn update(&self, client: u64) -> &Update {
        self.updates.clients.get(&client).expect("submitted warm client")
    }

    #[must_use]
    pub fn bases(&self) -> Box<[Kept]> {
        self.domain.bases()
    }

    /// Where the fake disk keeps a remote's base in place, or its staged update.
    #[must_use]
    pub fn base_path(&self, place: usize, warming: bool) -> Vec<u8> {
        translate::base_path(translate::base_token(self.repository(place)), warming)
    }

    /// Restart on a disk with the given one-byte clone probe result.
    pub fn restart_with_clone_support(&mut self, supported: bool) {
        self.updates.clone_supported = supported;
        self.restart();
    }

    pub(super) fn restore_bases(&mut self) {
        let bases = translate::restore_bases(&mut self.disk);
        let copies = if self.updates.clone_supported { Copies::Clone } else { Copies::Bytes };
        self.domain.restore_bases(bases, copies);
    }

    pub(super) fn held_warm(&mut self, client: u64, hold: Token) {
        let update = self.updates.clients.get_mut(&client).expect("submitted warm client");
        assert!(update.hold.replace(hold).is_none() && update.warmed.is_none(), "Held comes once, before Warmed");
        assert!(!self.holds.contains_key(&hold), "a hold has one client");
        assert!(self.updates.holds.insert(hold, client).is_none(), "a hold has one client");
        self.take_permit(hold);
    }

    pub(super) fn warmed(&mut self, client: u64, warmed: Warmed) {
        let update = self.update(client);
        assert!(update.warmed.is_none(), "one Warmed per request");
        let hold = update.hold;
        match &warmed {
            Warmed::Refused { .. } => assert!(hold.is_none() && update.io.is_empty(), "refused before touching disk"),
            Warmed::Ready { base, took, .. } => {
                assert_eq!(*base, translate::base_token(&update.remote), "the hook runs in its store's base");
                check_took(&update.io, took);
            }
            Warmed::NoHook { took, .. } | Warmed::Failed { took, .. } | Warmed::Aborted { took } => {
                check_took(&update.io, took);
            }
        }
        let ready = matches!(warmed, Warmed::Ready { .. });
        if !matches!(warmed, Warmed::Refused { .. }) {
            let hold = hold.expect("admission before Warmed");
            assert!(self.ops.get(hold).is_none());
            self.return_permit(hold, matches!(warmed, Warmed::Aborted { .. }));
            if !ready {
                self.updates.holds.remove(&hold);
            }
        }
        self.updates.clients.get_mut(&client).expect("submitted warm client").warmed = Some(warmed);
    }

    pub(super) fn placed(&mut self, client: u64, placed: Placed) {
        let update = self.updates.clients.get_mut(&client).expect("submitted warm client");
        assert!(update.placing && update.placed.is_none(), "one Placed after the hook answered");
        let Some(Warmed::Ready { took: before, .. }) = &update.warmed else { panic!("a hook only runs after Ready") };
        let took = match &placed {
            Placed::Warmed { head, took } => {
                assert_eq!(*head, update.head);
                took
            }
            Placed::Discarded { took }
            | Placed::Differs { took, .. }
            | Placed::Failed { took, .. }
            | Placed::Aborted { took } => took,
        };
        check_took(&update.io[before.len()..], took);
        let hold = update.hold.expect("placing an admitted update");
        assert!(self.ops.get(hold).is_none());
        assert!(!self.preparing.contains(&hold));
        assert_eq!(self.updates.holds.remove(&hold), Some(client));
        update.placed = Some(placed);
    }

    pub(super) fn start_warm_io(&mut self, owner: Token, client: u64, op: Op, deadline: Time) {
        let update = self.update(client);
        assert!(update.warmed.is_none() || (update.placing && update.placed.is_none()));
        let step = check_op(update, &op);
        assert_eq!(op.is_remote(), matches!(step, Step::Store | Step::Look | Step::CheckOut | Step::Contents));
        if matches!(step, Step::Store | Step::Look | Step::Copy | Step::Make | Step::CheckOut | Step::Contents) {
            assert!(update.warmed.is_none(), "the first steps precede the hook");
            self.start_preparing_io(owner);
        }
        let update = self.updates.clients.get_mut(&client).expect("submitted warm client");
        let fail = update.fail_at == Some(step);
        if fail {
            update.fail_at = None;
        }
        let fault = fail.then(|| match &op {
            Op::Base { at, operation } if let bases::Operation::Place { remote, head, when } = &**operation => {
                Work::WarmMoveFault { base: at.base, remote: remote.clone(), head: *head, when: *when }
            }
            _ => Work::Ending(Done::FailedWithOutput {
                fault: Fault::Broken,
                diagnostic: PushDiagnostic::new(b"scripted warm fault", 0),
            }),
        });
        update.io.push(WarmIo { op: op.clone(), step, asked: self.now, ended: None });
        self.schedule_io(owner, op, deadline, false, None);
        if let Some(fault) = fault {
            self.ops.get_mut(owner).expect("operation in flight").work = fault;
        }
    }

    pub(super) fn note_warm_cancel(&mut self, client: u64) {
        let update = self.updates.clients.get_mut(&client).expect("submitted warm client");
        assert_ne!(update.io.last().map(|io| io.step), Some(Step::Place), "the moves are never cancelled");
        update.cancels += 1;
    }

    pub(super) fn end_warm_io(&mut self, client: u64) {
        let update = self.updates.clients.get_mut(&client).expect("submitted warm client");
        let io = update.io.last_mut().expect("ending asked operation");
        assert!(io.ended.replace(self.now).is_none(), "one terminal per operation");
    }

    pub(super) fn perform_warm(&mut self, op: Op) -> Done {
        self.forge.at(self.now);
        let done = translate::perform_with_capacity(&mut self.forge, &mut self.disk, op, self.faults.capacity);
        assert!(self.check_moves().is_empty(), "warming changes no remote branch");
        match done {
            Done::Base(bases::Done::Checked { files, cut }) => {
                let limits = self.settings.checkout;
                let most = skein_lib::usize_of(limits.conflicts);
                let cap = skein_lib::usize_of(limits.path_bytes);
                let total = files.len();
                let files: Box<[_]> = files.into_iter().take(most).take_while(|file| file.len() <= cap).collect();
                let cut = cut || files.len() != total;
                Done::Base(bases::Done::Checked { files, cut })
            }
            done => done,
        }
    }

    pub(super) fn assert_warm_settled(&self) {
        assert!(self.updates.holds.is_empty(), "no update still holds a base");
        for update in self.updates.clients.values() {
            assert!(
                update.warmed.is_some() && update.placing == update.placed.is_some(),
                "every update heard its answers"
            );
            assert!(update.io.iter().all(|io| io.ended.is_some()));
            assert_eq!(update.fail_at, None, "the scenario reached its fault");
        }
    }
}

fn check_took(io: &[WarmIo], took: &[bases::Took]) {
    assert_eq!(took.len(), io.len(), "one timing per operation since the last answer");
    for (took, io) in took.iter().zip(io) {
        assert_eq!(took.step, io.step);
        assert_eq!(took.time, io.ended.expect("operation ended before answer").saturating_since(io.asked));
    }
}

fn check_op(update: &Update, op: &Op) -> Step {
    let base = translate::base_token(&update.remote);
    match op {
        Op::Store { store, remote, git, identity, account, .. } => {
            assert_eq!(
                (*store, remote, git, *identity, *account),
                (base, &update.remote, &update.git, update.identity, update.account)
            );
            Step::Store
        }
        Op::Base { at, operation } => {
            assert_eq!((at.base, &at.git), (base, &update.git));
            if let Some(identity) = operation.identity_and_account() {
                assert_eq!(identity, (update.identity, update.account));
            }
            match operation.as_ref() {
                bases::Operation::Look { remote, head, .. } | bases::Operation::Place { remote, head, .. } => {
                    assert_eq!((remote, *head), (&update.remote, update.head));
                    if matches!(operation.as_ref(), bases::Operation::Look { .. }) { Step::Look } else { Step::Place }
                }
                bases::Operation::Copy { .. } => Step::Copy,
                bases::Operation::Make { remote } => {
                    assert_eq!(remote, &update.remote);
                    Step::Make
                }
                bases::Operation::CheckOut { head, .. } => {
                    assert_eq!(*head, update.head);
                    Step::CheckOut
                }
                bases::Operation::Contents { head, .. } => {
                    assert_eq!(*head, update.head);
                    Step::Contents
                }
                bases::Operation::Check { head } => {
                    assert_eq!(*head, update.head);
                    Step::Check
                }
                bases::Operation::Pack { .. } => Step::Pack,
                bases::Operation::Discard => Step::Discard,
                bases::Operation::Retire => Step::Retire,
            }
        }
        other => panic!("a warm update uses its own git operations: {other:?}"),
    }
}
