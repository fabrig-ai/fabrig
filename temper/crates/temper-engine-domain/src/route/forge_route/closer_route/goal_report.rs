//! The closer's goal-scope report read (temper/docs/design/domain/forge/branches-closer.md, 1).
use crate::boundary::{Read, Work};
use crate::{Decision, Delivery, Domain, Key, Limits, Record, Request, loads};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::notes;
use skein_lib::{Env, Id, Queue, Token};
use temper_engine_domain_forge_closer as c;

use temper_engine_domain_procedures::goal_report as reports;
pub(crate) use temper_engine_domain_procedures::goal_report::{At, Flight};
pub(super) fn observed(domain: &mut Domain, env: &Env<Limits>, task: u64, at: At) -> Option<c::ReportRead> {
    reports::observed(&mut domain.closer_reports, &mut domain.forge, env, task, at)
}

pub(super) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    task: u64,
    scope: notes::Scope,
    at: At,
) {
    let range = reports::index_range(&scope, None);
    let flight = Flight::new(task, scope);
    let waiter = match domain.archive_reads.insert(Some(Read::CloserReport(Box::new(flight)))) {
        Ok(id) => {
            crate::domain::emit(decision, &env.limits, Delivery::Load { waiter: id.token(), range, after: None });
            Some(id.token())
        }
        Err(_read) => {
            domain.work.push(Work::CloserReportReady { task });
            None
        }
    };
    domain.closer_reports.begin(task, at, waiter);
}

pub(super) fn submitted(domain: &mut Domain, task: u64) {
    if domain.closer_reports.waiting(task) {
        return;
    }
    forget(domain, task);
}

pub(crate) fn forget(domain: &mut Domain, task: u64) {
    if let Some(waiter) = domain.closer_reports.forget(task) {
        crate::archive::retire_read(domain, waiter);
    }
}

pub(crate) fn failed(domain: &mut Domain, waiter: Token) {
    let Some(Read::CloserReport(flight)) = crate::archive::take_read(domain, waiter) else { return };
    finish(domain, waiter, flight.task(), Err(()));
}

pub(crate) fn loaded(
    domain: &mut Domain,
    waiter: Token,
    rows: Box<[Record]>,
    next: Option<Key>,
    cut: Option<loads::Cut>,
    out: &mut Queue<Request>,
) {
    if cut.is_some() {
        failed(domain, waiter);
        return;
    }
    let Some(Read::CloserReport(mut flight)) = crate::archive::take_read(domain, waiter) else { return };
    let result = flight.accept(rows, next, &domain.limits.notes);
    match result {
        Ok(Some(range)) => {
            *domain.archive_reads.get_mut(Id::from_token(waiter)).expect("report read slot") =
                Some(Read::CloserReport(flight));
            crate::store_route::request_load(domain, waiter, range, None, out);
        }
        Ok(None) => {
            let task = flight.task();
            finish(domain, waiter, task, Ok(flight.into_fields()));
        }
        Err(()) => finish(domain, waiter, flight.task(), Err(())),
    }
}

fn finish(domain: &mut Domain, waiter: Token, task: u64, answer: Result<c::ReportFields, ()>) {
    domain.archive_reads.retire(Id::from_token(waiter));
    if domain.closer_reports.finish(waiter, task, answer) {
        domain.work.push(Work::CloserReportReady { task });
    }
}
