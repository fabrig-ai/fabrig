//! Party visibility and attempt fencing for sent chat files (temper/docs/design/domain/copies/files.md, 3).
use super::{Decision, Delivery, Domain, Env, Limits, Work, forge, forge_route};
use crate::wire::{Answer, Asking, NO_LIVE_FILE_ATTEMPT};
use alloc::boxed::Box;
use jig_domain_contract::{
    ops::{Active, Party, Phase, Was},
    requests::PartyKind,
};
use jig_domain_core::{
    engine::application::{Facts, Read},
    reads::{self, Why},
};
use jig_domain_core_vocabulary::people::{Again, ApplicationScope};
use skein_lib::{Duration, Queue, Token};
use temper_engine_domain_views::{documents::scoped_project, task_lineage::task_document};

#[derive(Debug, Hash)]
pub(crate) struct Pending {
    request: Token,
    token: Token,
    retention: Duration,
    person: Option<u64>,
    upload: forge::FileUpload,
}

pub(super) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: super::work::Admission,
    party: u64,
    kind: PartyKind,
    upload: forge::FileUpload,
) {
    if domain.file_uploads.len() == domain.file_uploads.capacity() {
        super::applications::finished(domain, admission.request, Err(Again::Busy));
        return;
    }
    let read = domain.fresh_part();
    let task = upload.task();
    let person = if kind == PartyKind::Person { Some(party) } else { None };
    let pending =
        Pending { request: admission.request, token: admission.token, retention: admission.retention, person, upload };
    // Like task show, this can read a retained ended task. No unfiltered connector
    // context is exposed to the caller, even through the refusal's words.
    if let Some((answer, _)) = super::page_reads::read(domain, env, decision, read, party, reads::Read::Task { task }) {
        visible(domain, env, decision, pending, &answer);
    } else {
        domain.file_uploads.insert(read, pending).expect("bounded file admission reads");
    }
}

pub(super) fn visible(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    pending: Pending,
    answer: &reads::Answer,
) {
    let Pending { request, token, retention, person, upload } = pending;
    if let Err(why) = scoped_project(answer, ApplicationScope::Deployment) {
        if why == Why::Busy {
            super::applications::finished(domain, request, Err(Again::Busy));
        } else {
            let mut out = Queue::uncapped();
            domain.forge.file_task_unread(
                &crate::translate::environment_forge(env),
                request,
                token,
                retention,
                &mut out,
            );
            forge_route::outputs(domain, env, decision, &mut out);
        }
        return;
    }
    let chat = chat(domain, env, upload.task(), answer);
    domain.work.push(Work::Forge(forge::Event::FileUpload { request, token, retention, person, upload, chat }));
}

fn chat(domain: &mut Domain, env: &Env<Limits>, task: u64, answer: &reads::Answer) -> Option<forge::FileChat> {
    domain.forge.copy(task)?;
    let row = task_document(answer)?;
    if !row.flags.conversation {
        return None;
    }
    let Party::Person(requester) = row.requester else { return None };
    let default = forge::routing::RECEIVED_DIRECTORY;
    let Facts::TaskContext(Some(context)) = super::application::facts(domain, env, Read::TaskContext { task }) else {
        return Some(forge::FileChat { requester, closed: true, during_turn: false, received: default.into() });
    };
    let closed = context.in_grace
        || match &context.phase {
            Phase::Closing(_) | Phase::Ended(_) | Phase::Held { was: Was::Closing(_), .. } => true,
            Phase::Waiting | Phase::Active(_) | Phase::Held { was: Was::Waiting | Was::Active(_), .. } => false,
        };
    // Jig's phase leaves the attempt at its answer, even when no copy save was attempted.
    let during_turn = match &context.phase {
        Phase::Active(Active::Claimed { .. } | Active::Running { .. })
        | Phase::Held { was: Was::Active(Active::Claimed { .. } | Active::Running { .. }), .. } => true,
        Phase::Active(_) | Phase::Held { .. } | Phase::Waiting | Phase::Closing(_) | Phase::Ended(_) => false,
    };
    let received = match temper_engine_domain_procedures::workspace::received_directory(
        &domain.forge,
        env,
        domain.config.forge_connector,
        &context,
    ) {
        Some(name) => name,
        None => default.into(),
    };
    Some(forge::FileChat { requester, closed, during_turn, received })
}

fn unadmitted(words: &[u8]) -> Answer {
    Answer::Unadmitted { words: words.into() }
}

pub(super) fn waiting_piece(domain: &Domain, asking: Asking, number: u64, offset: u32) -> Answer {
    let task = asking.run.raw();
    let Some(assigned) = forge_route::push_admission::sent_files(domain, task, asking.attempt.raw()) else {
        return unadmitted(NO_LIVE_FILE_ATTEMPT);
    };
    match domain.forge.waiting_piece(task, number, offset, assigned.contains(&number)) {
        forge::WaitingPiece::Piece(bytes) => Answer::Piece { bytes },
        forge::WaitingPiece::NotWaiting => Answer::NotWaiting,
        forge::WaitingPiece::Unadmitted => unadmitted(b"no waiting piece at this offset in this attempt's files"),
    }
}

pub(super) fn received(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    asking: Asking,
    numbers: &[u64],
) {
    let task = asking.run.raw();
    let attempt = asking.attempt.raw();
    let mut out = Queue::uncapped();
    let answer = if forge_route::push_admission::sent_files(domain, task, attempt).is_some() {
        domain.forge.received_files(task, attempt, numbers, &mut out);
        Answer::Kept
    } else {
        unadmitted(NO_LIVE_FILE_ATTEMPT)
    };
    let delivery = Delivery::Host(Box::new(crate::HostDelivery::Asked { asking, answer, refused_at_fence: false }));
    if out.is_empty() {
        let _sent = crate::domain::now(domain, crate::boundary::delivery_output(delivery));
    } else {
        forge_route::outputs(domain, env, decision, &mut out);
        super::emit(decision, &env.limits, delivery);
    }
}
