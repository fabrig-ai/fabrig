//! The host's last commit after the root has drained (temper/docs/design/protocol/setup/playground-laying.md, 5.2;
//! jig/docs/design/protocol/store/commits.md, 1).
use crate::{CommitStop, Laid, Lay, LayRefusal, Note, engine::Engine, stop};
use alloc::boxed::Box;
use jig_domain_core::{CoreKey, CoreRecord, Key, Record as JigRecord};
use jig_protocol_config::Path;
use jig_protocol_store::{CommitCheck, CommitFailure, Get, Request, Row};
use skein_lib::{List, Token, Wall};
use temper_engine_domain::{Record, StoreRequest, Write};
use temper_engine_domain_boundary::Site;

// The header get belongs to the stopped service, not to the root's read table.
const HEADER: Token = Token::new(u64::MAX - 3);

pub(crate) enum Laying {
    Draining { site: Box<Site>, now: Wall },
    Reading { site: Box<Site>, now: Wall },
    Offered(Box<Lay>),
    Taken { previous: u64 },
    Committing { number: u64 },
    Done,
}

pub(crate) fn request(engine: &mut Engine, site: Box<Site>) {
    if engine.drain.is_none() {
        stop::begin(engine, Some(Laying::Draining { site, now: engine.env.wall }));
    }
}

/// The drain calls this only when no root or child work remains at the store.
pub(crate) fn settled(engine: &mut Engine) -> bool {
    let state = &mut engine.drain.as_mut().expect("draining").laying;
    match state.take() {
        None => true,
        Some(Laying::Draining { site, now }) => {
            *state = Some(Laying::Reading { site, now });
            engine.store.ask(Request::Get { owner: HEADER, key: Get::Jig(Key::Core(CoreKey::Deployment)) });
            false
        }
        Some(Laying::Done) => {
            *state = Some(Laying::Done);
            true
        }
        waiting @ Some(
            Laying::Reading { .. } | Laying::Offered(_) | Laying::Taken { .. } | Laying::Committing { .. },
        ) => {
            *state = waiting;
            false
        }
    }
}

pub(crate) fn finished(engine: &Engine) -> bool {
    let Some(drain) = &engine.drain else { return false };
    match &drain.laying {
        Some(Laying::Done) => true,
        None
        | Some(
            Laying::Draining { .. }
            | Laying::Reading { .. }
            | Laying::Offered(_)
            | Laying::Taken { .. }
            | Laying::Committing { .. },
        ) => false,
    }
}

impl Engine {
    /// Take the host's laying request once, with the durable deployment header.
    pub fn take_lay(&mut self) -> Option<Lay> {
        let state = &mut self.drain.as_mut()?.laying;
        let Some(Laying::Offered(lay)) = state else { return None };
        let previous = lay.deployment.commits;
        let Some(Laying::Offered(lay)) = state.replace(Laying::Taken { previous }) else {
            unreachable!("offered laying")
        };
        Some(*lay)
    }

    /// Answer the request taken by the host. A refusal leaves the store as it was.
    pub fn lay(&mut self, answer: Result<Laid, LayRefusal>) {
        let Some(drain) = &mut self.drain else { return };
        let Some(Laying::Taken { previous }) = drain.laying else { return };
        drain.laying = Some(Laying::Done);
        match answer {
            Ok(laid) => submit(self, previous, laid),
            Err(why) => self.notes.try_push(Note::LayRefused { why }).expect("laying note room"),
        }
    }
}

fn submit(engine: &mut Engine, previous: u64, mut laid: Laid) {
    let number = previous.saturating_add(1);
    if previous == u64::MAX || previous != engine.domain.commit_position() {
        refused(engine, number, CommitStop::Store(CommitFailure::Check(CommitCheck::Number)));
        return;
    }
    laid.deployment.commits = number;
    let mut writes = List::allocated(u32::try_from(laid.rows.len().saturating_add(1)).expect("laying rows fit"));
    for row in laid.rows {
        writes.push(Write::Save(row)).expect("one write per row");
    }
    writes
        .push(Write::Save(Record::Core(JigRecord::Core(CoreRecord::Deployment(laid.deployment)))))
        .expect("one header write");
    match engine.store.down(StoreRequest::Commit { number, writes: writes.into_boxed() }) {
        Ok(()) => engine.drain.as_mut().expect("draining").laying = Some(Laying::Committing { number }),
        Err(crate::store::route::Refusal::Commit { why, .. }) => refused(engine, number, CommitStop::Route(why)),
        Err(crate::store::route::Refusal::Load(_)) => unreachable!("commit routing has only commit refusals"),
    }
}

fn refused(engine: &mut Engine, number: u64, why: CommitStop) {
    engine.notes.try_push(Note::LayCommitRefused { number, why }).expect("laying note room");
}

pub(crate) fn owns_header(owner: Token) -> bool {
    owner == HEADER
}

pub(crate) fn header(engine: &mut Engine, row: Option<Row>) {
    let state = &mut engine.drain.as_mut().expect("header read belongs to the drain").laying;
    let Some(Laying::Reading { site, now }) = state.replace(Laying::Done) else {
        unreachable!("one answer to the laying header read");
    };
    if let Some(Row::Jig(JigRecord::Core(CoreRecord::Deployment(deployment)))) = row {
        *state = Some(Laying::Offered(Box::new(Lay { deployment, site, now })));
    } else {
        header_refused(engine);
    }
}

pub(crate) fn committing(engine: &Engine, number: u64) -> bool {
    let Some(drain) = &engine.drain else { return false };
    let Some(Laying::Committing { number: expected }) = drain.laying else { return false };
    number == expected
}

pub(crate) fn committed(engine: &mut Engine, number: u64, result: Result<(), CommitFailure>) {
    engine.drain.as_mut().expect("the final commit belongs to the drain").laying = Some(Laying::Done);
    if let Err(why) = result {
        refused(engine, number, CommitStop::Store(why));
    }
}

fn header_refused(engine: &mut Engine) {
    let why = LayRefusal { path: Path::root().member(b"deployment"), words: b"could not read the durable header" };
    engine.notes.try_push(Note::LayRefused { why }).expect("laying note room");
}
