//! Select once before committing the make (temper/docs/design/domain/forge/change/opened.md, 4).
use super::{
    ChangeRow, Domain, Env, Limits, PendingStep, Request, change, change_reads, emit, finish_step, save_change,
    wait_for_forge,
};
use alloc::boxed::Box;
use skein_forge::api::{Answer, Error};
use skein_lib::{List, Queue};

// The checking delegate is a fence before the branch make, including after restore.
pub(super) fn finish_gate(d: &mut Domain, env: &Env<Limits>, task: u64, out: &mut Queue<Request>) -> bool {
    let Some(row) = d.changes.get_mut(&task) else { return false };
    let Some(crate::ChangeSource { finish: Some(_), .. }) = &row.opened_source else { return false };
    if row.change.state != (change::State::Taking { requested: false }) {
        return false;
    }
    let decision = match row.delegate {
        None => change::Decision::Delegate(change::Delegate::Finish),
        Some((_, change::Delegate::Finish)) => match row.delegate_status {
            change::Status::Passed => return false,
            change::Status::Unknown | change::Status::Pending => change::Decision::Wait { until: None },
            change::Status::Failed => {
                row.change.state = change::State::Held {
                    was: Box::new(row.change.state.clone()),
                    hold: change::Hold::new(change::Cause::Failed, env.wall),
                };
                let saved = row.clone();
                save_change(d, out, saved);
                change::Decision::Hold(change::Cause::Failed)
            }
        },
        Some((
            _,
            change::Delegate::Produce
            | change::Delegate::Close
            | change::Delegate::Head { .. }
            | change::Delegate::Land { .. }
            | change::Delegate::Merge { .. }
            | change::Delegate::Repair(_)
            | change::Delegate::Resolve { .. }
            | change::Delegate::Gate { .. },
        )) => {
            unreachable!("only the finish check can precede taking a handed change")
        }
    };
    emit(
        out,
        Request::ChangeDecision { task, decision, entry: None, evidence: None, close_at: None, close_refusal: None },
    );
    true
}

pub(super) fn finish_result(
    d: &mut Domain,
    task: u64,
    child: u64,
    status: change::Status,
    words: &[u8],
    out: &mut Queue<Request>,
) -> bool {
    let Some(row) = d.changes.get_mut(&task) else { return false };
    if row.delegate != Some((child, change::Delegate::Finish)) {
        return false;
    }
    if row.change.state != (change::State::Taking { requested: false })
        || row.ending.is_some()
        || row.delegate_status == change::Status::Passed
    {
        return true;
    }
    row.delegate_status = status;
    match status {
        change::Status::Passed => match crate::jobs::finished(words) {
            crate::jobs::Finish::Passed(None) => {}
            crate::jobs::Finish::Refused(line) => row.ending = Some(crate::Ending::Failed { line }),
            crate::jobs::Finish::Passed(Some(_)) | crate::jobs::Finish::Stale | crate::jobs::Finish::Invalid => {
                row.delegate_status = change::Status::Failed;
                row.producer_failure = Some(Box::from(b"finish check returned an invalid answer".as_slice()));
            }
        },
        change::Status::Failed => {
            let reason = if words.is_empty() { b"worker failed" } else { words };
            row.producer_failure =
                Some(crate::text::fit(&skein_lib::bytes::concat(&[b"finish check: ", reason]), 512, b"..."));
        }
        change::Status::Unknown | change::Status::Pending => {}
    }
    let saved = row.clone();
    if let Some(crate::Ending::Failed { line }) = &saved.ending
        && let Some(holder) = super::handed_holder(d, &saved)
    {
        super::copy_repair::news(
            d,
            holder,
            crate::Class::Kept,
            &skein_lib::bytes::concat(&[b"Finish job refused: ", line]),
            out,
        );
    }
    save_change(d, out, saved);
    emit(out, Request::WakeProcedure { task });
    true
}

pub(super) fn answered(
    d: &mut Domain,
    env: &Env<Limits>,
    pending: PendingStep,
    result: Result<Answer, Error>,
    out: &mut Queue<Request>,
) {
    let mut row = d.changes.get(&pending.task).expect("taking row").clone();
    let source = row.opened_source.as_ref().expect("taking has a source");
    let head = match result {
        Ok(Answer::Commit(head)) => Some(head),
        Err(Error::Missing) => None,
        Ok(
            Answer::Located { .. }
            | Answer::Items { .. }
            | Answer::Item { .. }
            | Answer::Pull(_)
            | Answer::Reviews { .. }
            | Answer::Statuses { .. }
            | Answer::Remarks { .. }
            | Answer::Branches(_)
            | Answer::PullFiles { .. }
            | Answer::Compare { .. }
            | Answer::Checks(_)
            | Answer::Job { .. }
            | Answer::JobState { .. }
            | Answer::File { .. }
            | Answer::Directory { .. }
            | Answer::Protection(_)
            | Answer::Settings(_)
            | Answer::Collaborators { .. }
            | Answer::Permission(_)
            | Answer::Created(_)
            | Answer::Commented(_)
            | Answer::Reviewed(_)
            | Answer::Merged(_)
            | Answer::Queued
            | Answer::Branch(_)
            | Answer::Runs { .. }
            | Answer::Run(_)
            | Answer::Tree { .. }
            | Answer::Commits { .. }
            | Answer::Done,
        ) => {
            read_error(d, env, row, &pending, Error::InvalidAnswer, out);
            return;
        }
        Err(error) => {
            read_error(d, env, row, &pending, error, out);
            return;
        }
    };
    let mut words = List::uncapped();
    put(&mut words, &source.branch);
    match head {
        Some(head) if source.at.is_none() || source.at == Some(head) => {
            row.kept = Some(head);
            row.effect_account = None;
            d.changes.insert(row.task, row.clone()).expect("known change");
            save_change(d, out, row);
            finish_step(d, env, pending, out);
            return;
        }
        Some(head) => {
            put(&mut words, b" is at ");
            put(&mut words, &crate::commit_text(&head));
            put(&mut words, b", not ");
            put(&mut words, &crate::commit_text(&source.at.expect("mismatch has at")));
            put(&mut words, b": push it and open again");
        }
        None => {
            let repository = d.repository(row.repository).expect("adopted source repository");
            put(&mut words, b" is not in ");
            put(&mut words, &repository.owner);
            put(&mut words, b"/");
            put(&mut words, &repository.name);
        }
    }
    row.ending = Some(crate::Ending::Failed { line: words.into_boxed() });
    d.read_sessions.remove(&row.task);
    d.changes.insert(row.task, row.clone()).expect("known change");
    save_change(d, out, row.clone());
    emit(
        out,
        Request::ChangeDecision {
            task: row.task,
            decision: change::Decision::Failed,
            entry: None,
            evidence: None,
            close_at: None,
            close_refusal: None,
        },
    );
}

fn read_error(
    d: &mut Domain,
    env: &Env<Limits>,
    mut row: ChangeRow,
    pending: &PendingStep,
    error: Error,
    out: &mut Queue<Request>,
) {
    row.effect_account =
        Some(crate::EffectAccount { entry: 0, words: words(&row, &crate::effect_words::error_words(error)) });
    let retry = match error {
        Error::Timeout | Error::Unavailable | Error::InvalidAnswer | Error::Busy | Error::RateLimited { .. } => true,
        Error::Forbidden
        | Error::Protected
        | Error::Missing
        | Error::MissingJob
        | Error::TooLarge(_)
        | Error::Empty
        | Error::Full
        | Error::Exists
        | Error::NothingToMerge
        | Error::Closed
        | Error::Stale
        | Error::BaseMoved { .. }
        | Error::Conflict
        | Error::Refused
        | Error::NotConnected
        | Error::NotInstalled => false,
    };
    if !retry {
        row.change.state = change::State::Held {
            was: Box::new(row.change.state.clone()),
            hold: change::Hold::new(change::Cause::Failed, env.wall),
        };
        d.read_sessions.remove(&row.task);
    }
    d.changes.insert(row.task, row.clone()).expect("known change");
    save_change(d, out, row.clone());
    if retry {
        wait_for_forge(d, env, pending, Some(change_reads::retry_at(env)), out);
    } else {
        emit(
            out,
            Request::ChangeDecision {
                task: row.task,
                decision: change::Decision::Hold(change::Cause::Failed),
                entry: None,
                evidence: None,
                close_at: None,
                close_refusal: None,
            },
        );
    }
}

fn words(row: &ChangeRow, why: &[u8]) -> Box<[u8]> {
    let mut words = List::uncapped();
    put(&mut words, b"taking ");
    put(&mut words, &row.opened_source.as_ref().expect("taking source").branch);
    put(&mut words, b": ");
    put(&mut words, why);
    crate::text::fit(&words.into_boxed(), 512, b"...")
}

pub(super) fn make_account(
    row: &ChangeRow,
    account: Option<crate::EffectAccount>,
    outcome: skein_forge_client::Outcome,
) -> Option<crate::EffectAccount> {
    if !active(&row.change.state) {
        return account;
    }
    let account = account?;
    let why = match outcome {
        skein_forge_client::Outcome::Failed(error) | skein_forge_client::Outcome::Raced { why: error, .. } => {
            crate::effect_words::error_words(error)
        }
        skein_forge_client::Outcome::Made { .. }
        | skein_forge_client::Outcome::Held
        | skein_forge_client::Outcome::Withdrawn
        | skein_forge_client::Outcome::Uncertain
        | skein_forge_client::Outcome::Queued => account.words,
    };
    Some(crate::EffectAccount { entry: account.entry, words: words(row, &why) })
}

fn put(words: &mut List<u8>, text: &[u8]) {
    for byte in text {
        words.push(*byte).expect("bounded taking words");
    }
}

pub(super) fn active(state: &change::State) -> bool {
    if let change::State::Taking { .. } = state {
        true
    } else if let change::State::Held { was, .. } = state {
        active(was)
    } else {
        false
    }
}
