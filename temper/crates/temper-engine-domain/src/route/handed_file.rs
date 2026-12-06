//! Reserve and retire a visible task's file piece load (temper/docs/design/domain/copies/files.md, 5.1).
use super::{Decision, Delivery, Domain, Env, Limits, emit};
use crate::Record;
use crate::boundary::{Read, delivery_output};
use alloc::boxed::Box;
pub(crate) use handed_file::Flight;
use skein_lib::{Id, Token};
use temper_engine_domain_reporting::handed_file::{self, Start};

pub(super) fn start(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, read: Flight) {
    match handed_file::start(&domain.forge, read) {
        Start::Ready(answer) => emit(decision, &env.limits, answer),
        Start::Load(range) => {
            if domain.loads.has_room() {
                match domain.archive_reads.insert(Some(Read::HandedFile(read))) {
                    Ok(id) => emit(decision, &env.limits, Delivery::Load { waiter: id.token(), range, after: None }),
                    Err(_) => emit(decision, &env.limits, read.busy()),
                }
            } else {
                emit(decision, &env.limits, read.busy());
            }
        }
    }
}

fn take(domain: &mut Domain, waiter: Token) -> Option<Flight> {
    let Some(Read::HandedFile(read)) = crate::archive::take_read(domain, waiter) else { return None };
    domain.archive_reads.retire(Id::from_token(waiter));
    Some(read)
}

pub(crate) fn failed(domain: &mut Domain, waiter: Token) {
    if let Some(read) = take(domain, waiter) {
        let _sent = crate::domain::now(domain, delivery_output(read.busy()));
    }
}

pub(crate) fn loaded(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    waiter: Token,
    rows: Option<Box<[Record]>>,
) {
    let Some(read) = take(domain, waiter) else { return };
    emit(decision, &env.limits, handed_file::loaded(&domain.forge, read, rows));
}
