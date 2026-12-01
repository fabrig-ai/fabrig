//! Root handoffs for the status read child.

use super::{Domain, Env, Limits};

use jig_domain_core::reads::{Answer, ApplicationFacts};

use jig_domain_core_vocabulary::notes;

use skein_lib::{List, Token};

use alloc::boxed::Box;

use temper_engine_domain_procedures::status;

pub(super) fn start(
    domain: &mut Domain,
    project: u32,
    party: u64,
    words: Box<[u8]>,
    findings: Box<[u8]>,
    signers: Box<[u64]>,
) {
    status::start(
        &mut domain.status_reading,
        &mut domain.work,
        &mut domain.parts_names,
        project,
        party,
        words,
        findings,
        signers,
    );
}

pub(crate) fn answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    reply: Token,
    answer: Answer,
    facts: Option<Box<ApplicationFacts>>,
) {
    if let Some(ready) = status::answered(
        &mut domain.status_reading,
        &mut domain.work,
        &mut domain.parts_names,
        env,
        reply,
        answer,
        facts,
    ) {
        super::start_task(domain, env, ready.project, ready.party, ready.words);
    }
}

pub(crate) fn indexed(domain: &mut Domain, env: &Env<Limits>, owner: Token, lines: List<notes::Line>, more: u32) {
    if let Some(ready) = status::indexed(&mut domain.status_reading, &mut domain.work, env, owner, lines, more) {
        super::start_task(domain, env, ready.project, ready.party, ready.words);
    }
}

pub(crate) fn recalled(domain: &mut Domain, env: &Env<Limits>, owner: Token, entries: List<notes::Entry>) {
    if let Some(ready) = status::recalled(&mut domain.status_reading, &mut domain.work, env, owner, entries) {
        super::start_task(domain, env, ready.project, ready.party, ready.words);
    }
}

pub(crate) fn refused(domain: &mut Domain, env: &Env<Limits>, owner: Token) {
    if let Some(ready) = status::refused(&mut domain.status_reading, &mut domain.work, env, owner) {
        super::start_task(domain, env, ready.project, ready.party, ready.words);
    }
}
