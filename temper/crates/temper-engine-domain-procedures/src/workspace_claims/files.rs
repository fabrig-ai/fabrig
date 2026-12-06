//! Chat file visibility and work belonging to an assigned copy turn (domain/copies/files.md, 3.4 and 4.1).
use super::{Attempt, Claims};
use jig_domain_contract::ops::{Active, Party, Phase, RunContext, Was};
use jig_domain_core::reads;
use skein_lib::{Env, Queue};
use temper_engine_domain_boundary::wire::{Answer, NO_LIVE_FILE_ATTEMPT};
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_views::task_lineage::task_document;

#[must_use]
pub fn requester(forge: &forge::Domain, task: u64, answer: &reads::Answer) -> Option<u64> {
    forge.copy(task)?;
    let row = task_document(answer)?;
    if !row.flags.conversation {
        return None;
    }
    match row.requester {
        Party::Person(requester) => Some(requester),
        Party::Task(_) | Party::Deployment { .. } => None,
    }
}

#[must_use]
pub fn chat(
    forge: &forge::Domain,
    env: &Env<Limits>,
    connector: u16,
    requester: u64,
    context: Option<&RunContext>,
) -> forge::FileChat {
    let default = forge::routing::RECEIVED_DIRECTORY;
    let Some(context) = context else {
        return forge::FileChat { requester, closed: true, during_turn: false, received: default.into() };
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
    let received = match crate::workspace::received_directory(forge, env, connector, context) {
        Some(name) => name,
        None => default.into(),
    };
    forge::FileChat { requester, closed, during_turn, received }
}

fn unadmitted(words: &[u8]) -> Answer {
    Answer::Unadmitted { words: words.into() }
}

#[must_use]
pub fn waiting_piece(claims: &Claims, forge: &forge::Domain, attempt: Attempt, number: u64, offset: u32) -> Answer {
    let Some(assigned) = claims.files(forge, attempt.task, attempt.attempt) else {
        return unadmitted(NO_LIVE_FILE_ATTEMPT);
    };
    match forge.waiting_piece(attempt.task, number, offset, assigned.contains(&number)) {
        forge::WaitingPiece::Piece(bytes) => Answer::Piece { bytes },
        forge::WaitingPiece::NotWaiting => Answer::NotWaiting,
        forge::WaitingPiece::Unadmitted => unadmitted(b"no waiting piece at this offset in this attempt's files"),
    }
}

#[must_use]
pub fn received(
    claims: &Claims,
    forge: &mut forge::Domain,
    Attempt { task, attempt }: Attempt,
    numbers: &[u64],
    out: &mut Queue<forge::Request>,
) -> Answer {
    if claims.files(forge, task, attempt).is_some() {
        forge.received_files(task, attempt, numbers, out);
        Answer::Kept
    } else {
        unadmitted(NO_LIVE_FILE_ATTEMPT)
    }
}

#[must_use]
pub fn hand(
    forge: &mut forge::Domain,
    env: &Env<forge::Limits>,
    Attempt { task, attempt }: Attempt,
    context: &RunContext,
    assigned: bool,
    piece: forge::HandPiece,
    out: &mut Queue<forge::Request>,
) -> Answer {
    if forge::copy_closed(&context.phase, context.in_grace) {
        Answer::Unadmitted { words: forge::hand_closed_words(task) }
    } else if !assigned {
        Answer::Unadmitted { words: forge::HAND_ATTEMPT_WORDS.into() }
    } else {
        match forge.hand_piece(env, task, attempt, piece, out) {
            Ok(None) => Answer::Kept,
            Ok(Some(number)) => Answer::Handed { number },
            Err(words) => Answer::Unadmitted { words },
        }
    }
}
