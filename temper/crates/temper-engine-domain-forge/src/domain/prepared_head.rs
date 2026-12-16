//! A prepared landing, before ordinary change policy sees its head
//! (temper/docs/design/domain/forge/goal-plan.md, 4).
use super::{Domain, Env, Limits, PendingStep, Request, StepStage, change, change_reads, writes};
use crate::{Actor, ChangeRow, Seen};
use alloc::boxed::Box;
use skein_forge::api::{Answer, Commit, Error, Read};
use skein_lib::{Queue, Token};

pub(super) fn begin(d: &mut Domain, env: &Env<Limits>, owner: Token, pending: PendingStep, out: &mut Queue<Request>) {
    let row = d.changes.get(&pending.task).expect("prepared landing").clone();
    if pending.woken || pending.behind.is_some() {
        super::finish_step(d, env, pending, out);
        return;
    }
    if let Some(drift) = pending.drift {
        let words = branch_words(b"its prepared branch", row.change.last_head, pending.branch);
        hold(d, env, row, drift.why, words, out);
        return;
    }
    if row.pending.is_some() {
        wait(d, pending.task, out);
        return;
    }
    if let Some((_, change::Delegate::Head { before })) = row.delegate {
        if pending.heard.delegate_live {
            wait(d, pending.task, out);
            return;
        }
        match row.delegate_status {
            change::Status::Failed => {
                let words = failure(&row, b"its head job (kind 6) failed");
                hold(d, env, row, change::Cause::Failed, words, out);
            }
            change::Status::Pending | change::Status::Unknown => wait(d, pending.task, out),
            change::Status::Passed => {
                let Some(after) = pending.branch else {
                    hold(
                        d,
                        env,
                        row,
                        change::Cause::BranchMissing,
                        Box::from(b"its prepared branch is missing".as_slice()),
                        out,
                    );
                    return;
                };
                // A first job must replace S with a commit whose parent is S.
                if after == before {
                    if row.change.last_head == Some(before) && row.source_head != Some(before) {
                        accept(d, env, row, after, out);
                    } else {
                        unexpected(d, env, row, before, after, out);
                    }
                } else {
                    read(
                        d,
                        env,
                        owner,
                        pending,
                        StepStage::PreparedParents(1),
                        Read::Commits { before, after, page: 1 },
                        out,
                    );
                }
            }
        }
        return;
    }
    let source = row.source.as_deref().expect("prepared source");
    if let Some((_, true)) = super::branch_hold(d, row.repository, source) {
        wait(d, pending.task, out);
        return;
    }
    read(d, env, owner, pending, StepStage::PreparedSource, Read::Branch { branch: source.into() }, out);
}

pub(super) fn answered(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    pending: PendingStep,
    result: Result<Answer, Error>,
    out: &mut Queue<Request>,
) {
    if pending.woken || pending.heard.cancelled {
        super::finish_step(d, env, pending, out);
        return;
    }
    match pending.stage {
        StepStage::PreparedSource => source(d, env, owner, pending, result, out),
        StepStage::PreparedPaths => paths(d, env, pending, result, out),
        StepStage::PreparedParents(page) => parents(d, env, owner, pending, page, result, out),
        StepStage::PreparedContains => contained(d, env, owner, pending, result, out),
        StepStage::Taking
        | StepStage::Branch
        | StepStage::Base
        | StepStage::CloseLanding
        | StepStage::Pull
        | StepStage::Ci
        | StepStage::ExecutionRun(_)
        | StepStage::StallChecks
        | StepStage::StallJobs
        | StepStage::BaseCi
        | StepStage::Run(_)
        | StepStage::Compare
        | StepStage::ContainsHead
        | StepStage::CatchUp
        | StepStage::Reviews(_)
        | StepStage::FollowCheck(_)
        | StepStage::ReviewBase
        | StepStage::WalkBase
        | StepStage::PanelCompare(_)
        | StepStage::Paths
        | StepStage::TemperProbe
        | StepStage::LandUpstream
        | StepStage::LandParents
        | StepStage::TemperDir => unreachable!("a prepared-head read"),
    }
}

fn read(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut pending: PendingStep,
    stage: StepStage,
    read: Read,
    out: &mut Queue<Request>,
) {
    let repository = d.changes.get(&pending.task).expect("live change").repository;
    pending.stage = stage;
    d.steps.insert(owner, pending).expect("one gather per change");
    super::gather_read(d, env, owner, repository, read, out);
}

fn source(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut pending: PendingStep,
    result: Result<Answer, Error>,
    out: &mut Queue<Request>,
) {
    let mut row = d.changes.get(&pending.task).expect("prepared landing").clone();
    let name = crate::branch_name(row.repository, row.source.as_deref().expect("prepared source"));
    // A writer can take the slot while the read is in flight.
    if let Some(hold) = d.holds.get(&name)
        && hold.writer.is_some()
    {
        wait(d, row.task, out);
        return;
    }
    let observed = match result {
        Ok(Answer::Commit(commit)) => Some(commit),
        Err(Error::Missing) => None,
        Ok(_) | Err(_) => return retry(d, env, &pending, out),
    };
    let expected = row.source_head.or(d.branch_head(&name));
    let seen = d.observe(&name, observed, source_actor(d, &row, observed), env.wall, out);
    let explained = match seen {
        Seen::Current => observed == expected || writes::record_head(d, &name) == observed,
        Seen::Explained { .. } => true,
        Seen::Drift { .. } => false,
        Seen::Behind { .. } | Seen::Owed => return retry(d, env, &pending, out),
    };
    let Some(source) = observed else {
        hold(d, env, row, change::Cause::BranchMissing, branch_words(b"its source branch", expected, None), out);
        return;
    };
    if !explained {
        if row.change.released != Some(change::Cause::BranchMoved) {
            hold(d, env, row, change::Cause::BranchMoved, branch_words(b"its source branch", expected, observed), out);
            return;
        }
        writes::accept_head(d, &name, source, out);
        writes::kept::sync_heads(d, env, out);
        invalidate_capped_reviews(d, env, &mut row, out);
    }
    pending.source_tip = Some(source);
    if row.change.last_head.is_none() && pending.branch.is_none() {
        if row.effect == change::EffectResult::Failed && row.change.released.is_none() {
            hold(d, env, row, change::Cause::Failed, Box::new([]), out);
        } else {
            let prior = row.change.clone();
            super::read_session::forget(d, pending.task, out);
            super::emit_change_effect(
                d,
                env,
                &mut row,
                &pending,
                prior,
                change::Effect::CreateBranch { head: source },
                out,
            );
        }
        return;
    }
    if needs_head(&row.change.state) {
        reprepare(d, env, &pending, out);
        return;
    }
    if let change::State::Updating { base, .. } = row.change.state
        && let Some((_, change::Delegate::Merge { from, .. })) = row.delegate
        && row.effect == change::EffectResult::None
    {
        match row.delegate_status {
            change::Status::Passed if from == Some(source) => {
                read(
                    d,
                    env,
                    owner,
                    pending,
                    StepStage::PreparedContains,
                    Read::Commits { before: source, after: base, page: 1 },
                    out,
                );
            }
            change::Status::Passed => reprepare(d, env, &pending, out),
            change::Status::Failed => {
                let words = failure(&row, b"its source merge job failed");
                hold(d, env, row, change::Cause::Failed, words, out);
            }
            change::Status::Unknown | change::Status::Pending => wait(d, row.task, out),
        }
        return;
    }
    if super::capped_reviews::awaits_final_repair(&row) {
        final_repair(d, env, owner, row, pending, out);
        return;
    }
    if let Some(before) = row.source_head
        && before != source
    {
        if row.delegate_status == change::Status::Passed && source_delegate(&row) {
            reprepare(d, env, &pending, out);
        } else {
            read(d, env, owner, pending, StepStage::PreparedPaths, Read::Compare { before, after: source }, out);
        }
        return;
    }
    super::prepared_checks(d, env, owner, pending, out);
}

fn invalidate_capped_reviews(d: &mut Domain, env: &Env<Limits>, row: &mut ChangeRow, out: &mut Queue<Request>) {
    if !row.change.capped_reviews.is_empty() {
        super::capped_reviews::invalidate(row);
        row.history = d.changes.get(&row.task).expect("retained change").history;
        keep(d, env, row.clone(), out);
    }
}

fn final_repair(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut row: ChangeRow,
    pending: PendingStep,
    out: &mut Queue<Request>,
) {
    let source = pending.source_tip.expect("fresh repair source");
    if let Some(gate) = super::capped_reviews::verified_push(d, env, &row, pending.final_repair, source) {
        let Some(prepared) = preparation(&row, &pending) else {
            wait(d, row.task, out);
            return;
        };
        for review in &mut row.change.capped_reviews {
            if review.number == gate {
                review.evidence = change::ReviewEvidence::Prepared { revision: row.spec_revision, source };
            }
        }
        prepare(d, env, row, prepared, out);
    } else {
        super::prepared_checks(d, env, owner, pending, out);
    }
}

fn source_actor(d: &Domain, row: &ChangeRow, observed: Option<Commit>) -> Actor {
    if let Some(settle) = d.settling.get(&row.task)
        && let Some(push) = settle.source_push
        && observed == Some(push.head)
        && let Some(writer) = d.writers.get(&row.repository.forge)
    {
        if *writer == push.actor { Actor::Writer } else { Actor::Other }
    } else {
        Actor::Unknown
    }
}

/// A merge at the still-accepted head belongs to its source, not to a newer request.
pub(super) fn source_at_accepted_head(row: &ChangeRow) -> Option<Commit> {
    if row.change.last_head.is_some() && needs_head(&row.change.state) { row.delegate_head } else { row.source_head }
}

fn needs_head(state: &change::State) -> bool {
    if let change::State::Producing { .. } = state {
        true
    } else if let change::State::Held { was, .. } = state {
        needs_head(was)
    } else {
        false
    }
}

fn source_delegate(row: &ChangeRow) -> bool {
    match row.delegate {
        Some((_, change::Delegate::Repair(_) | change::Delegate::Resolve { .. } | change::Delegate::Merge { .. })) => {
            true
        }
        Some(_) | None => false,
    }
}

fn paths(
    d: &mut Domain,
    env: &Env<Limits>,
    pending: PendingStep,
    result: Result<Answer, Error>,
    out: &mut Queue<Request>,
) {
    let mut row = d.changes.get(&pending.task).expect("prepared landing").clone();
    if let Ok(Answer::Compare { before, after, files, changed, .. }) = result
        && row.source_head == Some(before)
        && pending.source_tip == Some(after)
        && changed == skein_lib::len_u64(files.len())
        && plan_only(&files)
        && row.change.released.is_none()
    {
        row.source_head = Some(after);
        keep(d, env, row, out);
        wait(d, pending.task, out);
    } else {
        reprepare(d, env, &pending, out);
    }
}

fn plan_only(files: &[Box<[u8]>]) -> bool {
    for path in files {
        if !path.starts_with(b".goal/") {
            return false;
        }
    }
    true
}

fn contained(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    pending: PendingStep,
    result: Result<Answer, Error>,
    out: &mut Queue<Request>,
) {
    match super::ancestry_status(result) {
        change::Status::Passed => reprepare(d, env, &pending, out),
        change::Status::Failed => {
            let mut row = d.changes.get(&pending.task).expect("prepared landing").clone();
            // The existing resolution step takes over without repeating its hook.
            row.effect = change::EffectResult::Conflict;
            keep(d, env, row, out);
            super::prepared_checks(d, env, owner, pending, out);
        }
        change::Status::Unknown | change::Status::Pending => retry(d, env, &pending, out),
    }
}

fn parents(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    pending: PendingStep,
    page: u32,
    result: Result<Answer, Error>,
    out: &mut Queue<Request>,
) {
    let row = d.changes.get(&pending.task).expect("prepared landing").clone();
    let Some((_, change::Delegate::Head { before })) = row.delegate else { unreachable!("head job") };
    let after = pending.branch.expect("prepared branch tip");
    let source = row.source_head.expect("job's source");
    match result {
        Ok(Answer::Commits { commits, more }) => {
            for commit in &commits {
                if commit.id != after {
                    continue;
                }
                if valid_parents(before, source, &commit.parents) {
                    accept(d, env, row, after, out);
                } else {
                    unexpected(d, env, row, before, after, out);
                }
                return;
            }
            if more
                && !commits.is_empty()
                && let Some(page) = page.checked_add(1)
            {
                read(
                    d,
                    env,
                    owner,
                    pending,
                    StepStage::PreparedParents(page),
                    Read::Commits { before, after, page },
                    out,
                );
            } else {
                unexpected(d, env, row, before, after, out);
            }
        }
        Ok(_) | Err(_) => retry(d, env, &pending, out),
    }
}

fn valid_parents(before: Commit, source: Commit, parents: &[Commit]) -> bool {
    if before == source { parents == [source] } else { parents == [before, source] }
}

fn unexpected(
    d: &mut Domain,
    env: &Env<Limits>,
    row: ChangeRow,
    before: Commit,
    after: Commit,
    out: &mut Queue<Request>,
) {
    let words = skein_lib::bytes::concat(&[
        b"its head job did not leave a prepared head: started at ",
        &short(&before),
        b", found ",
        &short(&after),
    ]);
    hold(d, env, row, change::Cause::BranchMoved, words, out);
}

fn short(commit: &Commit) -> Box<[u8]> {
    Box::from(crate::commit_text(commit).get(..12).expect("short commit"))
}

fn branch_words(branch: &[u8], expected: Option<Commit>, found: Option<Commit>) -> Box<[u8]> {
    let expected = match expected {
        Some(commit) => short(&commit),
        None => Box::from(b"unknown".as_slice()),
    };
    match found {
        Some(found) => {
            skein_lib::bytes::concat(&[branch, b" moved: expected ", &expected, b", found ", &short(&found)])
        }
        None => skein_lib::bytes::concat(&[branch, b" is missing: expected ", &expected]),
    }
}

/// Ask for a head at the source and base read in this gather. The goal-plan
/// check uses this when the base's root entry needs preserving.
pub(super) fn reprepare(d: &mut Domain, env: &Env<Limits>, pending: &PendingStep, out: &mut Queue<Request>) {
    let row = d.changes.get(&pending.task).expect("prepared landing").clone();
    if pending.heard.delegate_live || row.pending.is_some() || pending.kept {
        wait(d, pending.task, out);
    } else if let Some(prepared) = preparation(&row, pending) {
        prepare(d, env, row, prepared, out);
    } else {
        retry(d, env, pending, out);
    }
}

fn preparation(row: &ChangeRow, pending: &PendingStep) -> Option<(Commit, Commit, Commit)> {
    if pending.heard.delegate_live || row.pending.is_some() || pending.kept {
        return None;
    }
    Some((pending.branch?, pending.source_tip?, pending.base_read?))
}

fn prepare(
    d: &mut Domain,
    env: &Env<Limits>,
    mut row: ChangeRow,
    (before, source, base): (Commit, Commit, Commit),
    out: &mut Queue<Request>,
) {
    let task = row.task;
    let prior = row.change.clone();
    row.delegate_head = source_at_accepted_head(&row);
    row.source_head = Some(source);
    row.prepared_base = Some(base);
    row.change.owns_turn = false;
    row.change.since = env.wall;
    row.change.released = None;
    row.change.state = change::State::Producing { requested: true };
    row.delegate = None;
    row.delegate_status = change::Status::Unknown;
    row.effect = change::EffectResult::None;
    invalidate(d, env, &mut row, &prior, out);
    keep(d, env, row, out);
    decide(d, task, change::Decision::Delegate(change::Delegate::Head { before }), out);
}

fn accept(d: &mut Domain, env: &Env<Limits>, mut row: ChangeRow, head: Commit, out: &mut Queue<Request>) {
    let task = row.task;
    let changed = row.change.last_head != Some(head);
    let prior = row.change.clone();
    row.delegate = None;
    row.delegate_status = change::Status::Unknown;
    row.drift = None;
    if changed {
        row.change = change::prepared_head(row.change, head, env.wall, row.pull.is_some(), row.direct);
        row.checks = Some(super::head_checks::delivered(head, None));
        row.regate = None;
        row.ci_recheck = None;
        row.runner_ci = None;
        invalidate(d, env, &mut row, &prior, out);
    } else {
        row.change.state =
            change::prepared_head(row.change.clone(), head, env.wall, row.pull.is_some(), row.direct).state;
    }
    for review in &mut row.change.capped_reviews {
        if let change::ReviewEvidence::Prepared { revision, source } = review.evidence
            && row.spec_revision == revision
            && row.source_head == Some(source)
            && changed
        {
            review.evidence = change::ReviewEvidence::Finished { revision };
        }
    }
    keep(d, env, row, out);
    decide(d, task, change::Decision::Wait { until: Some(env.wall) }, out);
}

fn invalidate(
    d: &mut Domain,
    env: &Env<Limits>,
    row: &mut ChangeRow,
    prior: &change::Change,
    out: &mut Queue<Request>,
) {
    crate::readiness::unavailable(d, env, row, crate::history::Unready::HeadMoved, out);
    crate::landing::change_advanced(d, row, prior, out);
    super::wake_after_turn(d, row, prior.owns_turn);
}

fn hold(
    d: &mut Domain,
    env: &Env<Limits>,
    mut row: ChangeRow,
    cause: change::Cause,
    words: Box<[u8]>,
    out: &mut Queue<Request>,
) {
    let task = row.task;
    let prior = row.change.clone();
    let mut hold = change::Hold::new(cause, env.wall);
    hold.words = words;
    row.change.state = change::State::Held { hold, was: Box::new(prior.state.clone()) };
    row.change.owns_turn = false;
    row.change.released = None;
    invalidate(d, env, &mut row, &prior, out);
    keep(d, env, row, out);
    decide(d, task, change::Decision::Hold(cause), out);
}

fn keep(d: &mut Domain, env: &Env<Limits>, row: ChangeRow, out: &mut Queue<Request>) {
    let before = match d.changes.get(&row.task) {
        Some(previous) => crate::panel::ready(previous),
        None => None,
    };
    d.changes.insert(row.task, row.clone()).expect("retained change");
    super::save_queue_change(d, env, before, row.clone(), out);
    crate::topics::refresh(d, env, row.task, out);
}

fn retry(d: &mut Domain, env: &Env<Limits>, pending: &PendingStep, out: &mut Queue<Request>) {
    super::wait_for_forge(d, env, pending, Some(change_reads::retry_at(env)), out);
}

fn wait(d: &mut Domain, task: u64, out: &mut Queue<Request>) {
    decide(d, task, change::Decision::Wait { until: None }, out);
}

fn decide(d: &mut Domain, task: u64, decision: change::Decision, out: &mut Queue<Request>) {
    super::read_session::forget(d, task, out);
    super::emit(
        out,
        Request::ChangeDecision { task, decision, entry: None, evidence: None, close_at: None, close_refusal: None },
    );
}

fn failure(row: &ChangeRow, fallback: &[u8]) -> Box<[u8]> {
    match &row.producer_failure {
        Some(words) => words.clone(),
        None => Box::from(fallback),
    }
}

pub(super) fn merge_failure() -> Box<[u8]> {
    Box::from(b"its update needs the merge job (kind 3) on the source branch".as_slice())
}
