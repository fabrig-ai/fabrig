//! A stored field outside its executor's part must be at its written value (jig/docs/design/domain/tasks/record.md, 3).
use super::{domain, mapped, wire};
use wire::paths;

#[derive(Clone, Copy)]
pub(super) enum Layout {
    Ended,
    Hot,
}

impl Layout {
    pub(super) fn path(self, ended: wire::Path, hot: wire::Path) -> wire::Path {
        match self {
            Self::Ended => ended,
            Self::Hot => hot,
        }
    }
}

fn at_default(valid: bool, path: wire::Path) -> Result<(), wire::Problem> {
    if valid { Ok(()) } else { Err(path.problem(skein_codec::Reason::Malformed)) }
}

pub(super) fn check(source: &wire::BeforeTalk, layout: Layout) -> Result<(), wire::Problem> {
    let executor = &source.definition.executor;
    if !matches_person(executor) {
        let definition = &source.definition;
        at_default(
            definition.taken_by.is_none(),
            layout.path(paths::TASK_DEFINITION_TAKEN_BY, paths::HOT_DEFINITION_TAKEN_BY),
        )?;
        at_default(
            definition.person_answer.is_none(),
            layout.path(paths::TASK_DEFINITION_PERSON_ANSWER, paths::HOT_DEFINITION_PERSON_ANSWER),
        )?;
        at_default(
            definition.person_wait.is_none(),
            layout.path(paths::TASK_DEFINITION_PERSON_WAIT, paths::HOT_DEFINITION_PERSON_WAIT),
        )?;
    }
    if !matches_procedure(executor) {
        at_default(
            source.definition.recurring.is_none(),
            layout.path(paths::TASK_DEFINITION_RECURRING, paths::HOT_DEFINITION_RECURRING),
        )?;
        at_default(
            source.started_from.is_empty(),
            layout.path(paths::BEFORE_TALK_STARTED_FROM, paths::LIVE_HOT_STARTED_FROM),
        )?;
        at_default(source.outcome.room_wait.is_none(), paths::TASK_OUTCOME_ROOM_WAIT)?;
    }
    match executor {
        wire::Executor::Agent(_) => Ok(()),
        wire::Executor::Job(_) => check_agent(source, layout),
        wire::Executor::Person(_) | wire::Executor::Procedure(_) => {
            check_hosted(source, layout)?;
            check_agent(source, layout)
        }
    }
}

fn matches_person(executor: &wire::Executor) -> bool {
    match executor {
        wire::Executor::Person(_) => true,
        wire::Executor::Agent(_) | wire::Executor::Job(_) | wire::Executor::Procedure(_) => false,
    }
}

fn matches_procedure(executor: &wire::Executor) -> bool {
    match executor {
        wire::Executor::Procedure(_) => true,
        wire::Executor::Agent(_) | wire::Executor::Job(_) | wire::Executor::Person(_) => false,
    }
}

fn matches_agent(executor: &wire::Executor) -> bool {
    match executor {
        wire::Executor::Agent(_) => true,
        wire::Executor::Job(_) | wire::Executor::Person(_) | wire::Executor::Procedure(_) => false,
    }
}

fn check_hosted(source: &wire::BeforeTalk, layout: Layout) -> Result<(), wire::Problem> {
    let run = &source.run;
    let history = &source.history;
    let outcome = &source.outcome;
    let initial = domain::HostedRun::initial();
    at_default(
        source.activation_open == initial.activation_open,
        layout.path(paths::BEFORE_TALK_ACTIVATION_OPEN, paths::LIVE_HOT_ACTIVATION_OPEN),
    )?;
    at_default(run.reasons == initial.reasons.0, paths::TASK_RUN_REASONS)?;
    at_default(run.offered == initial.offered.0, paths::TASK_RUN_OFFERED)?;
    at_default(history.run_since.is_none(), layout.path(paths::TASK_HISTORY_RUN_SINCE, paths::HOT_HISTORY_RUN_SINCE))?;
    at_default(
        history.retry_notice.is_none(),
        layout.path(paths::TASK_HISTORY_RETRY_NOTICE, paths::HOT_HISTORY_RETRY_NOTICE),
    )?;
    at_default(run.narrowing == initial.narrowing, paths::TASK_RUN_NARROWING)?;
    at_default(outcome.last_answer.is_none(), paths::TASK_OUTCOME_LAST_ANSWER)?;
    at_default(outcome.tries == mapped::tries_to_record(&initial.tries), paths::TASK_OUTCOME_TRIES)?;
    at_default(outcome.invalid_result.is_none(), paths::TASK_OUTCOME_INVALID_RESULT)?;
    at_default(outcome.refusals == initial.refusals, paths::TASK_OUTCOME_REFUSALS)?;
    at_default(source.interests.saved.is_empty(), paths::TASK_INTERESTS_SAVED)?;
    at_default(run.open_attempt.is_none(), paths::TASK_RUN_OPEN_ATTEMPT)?;
    at_default(run.suspension.is_none(), paths::TASK_RUN_SUSPENSION)?;
    at_default(run.suspended == initial.suspended, paths::TASK_RUN_SUSPENDED)?;
    at_default(run.restarted == initial.restarted, paths::TASK_RUN_RESTARTED)
}

fn check_agent(source: &wire::BeforeTalk, layout: Layout) -> Result<(), wire::Problem> {
    let run = &source.run;
    let interests = &source.interests;
    let history = &source.history;
    let definition = &source.definition;
    at_default(history.scope.is_none(), layout.path(paths::TASK_HISTORY_SCOPE, paths::HOT_HISTORY_SCOPE))?;
    at_default(
        history.composed_scope.is_none(),
        layout.path(paths::TASK_HISTORY_COMPOSED_SCOPE, paths::HOT_HISTORY_COMPOSED_SCOPE),
    )?;
    at_default(
        history.instructions.is_none(),
        layout.path(paths::TASK_HISTORY_INSTRUCTIONS, paths::LIVE_COLD_INSTRUCTIONS),
    )?;
    at_default(definition.llm.is_none(), layout.path(paths::TASK_DEFINITION_LLM, paths::HOT_DEFINITION_LLM))?;
    at_default(
        definition.effort_names.is_none(),
        layout.path(paths::TASK_DEFINITION_EFFORT_NAMES, paths::HOT_DEFINITION_EFFORT_NAMES),
    )?;
    at_default(
        definition.kept_account.is_none(),
        layout.path(paths::TASK_DEFINITION_KEPT_ACCOUNT, paths::HOT_DEFINITION_KEPT_ACCOUNT),
    )?;
    at_default(!run.llm_changed, paths::TASK_RUN_LLM_CHANGED)?;
    at_default(run.run_spent == 0, paths::TASK_RUN_RUN_SPENT)?;
    at_default(run.run_reserved == 0, paths::TASK_RUN_RUN_RESERVED)?;
    at_default(source.session.is_none(), layout.path(paths::BEFORE_TALK_SESSION, paths::LIVE_HOT_SESSION))?;
    at_default(
        source.history.refused.is_empty(),
        layout.path(paths::TASK_HISTORY_REFUSED, paths::HOT_HISTORY_REFUSED),
    )?;
    at_default(run.news_wait.is_none(), paths::TASK_RUN_NEWS_WAIT)?;
    at_default(run.last_reply == 0, paths::TASK_RUN_LAST_REPLY)?;
    at_default(run.replies.is_empty(), paths::TASK_RUN_REPLIES)?;
    at_default(!run.result_proposal, paths::TASK_RUN_RESULT_PROPOSAL)?;
    at_default(interests.result_followups.is_empty(), paths::TASK_INTERESTS_RESULT_FOLLOWUPS)?;
    at_default(interests.turn == 0, paths::TASK_INTERESTS_TURN)?;
    at_default(interests.unrecorded_answers.is_empty(), paths::TASK_INTERESTS_UNRECORDED_ANSWERS)?;
    at_default(interests.unrecorded_results.is_empty(), paths::TASK_INTERESTS_UNRECORDED_RESULTS)?;
    for item in &interests.inbox {
        if let wire::InboxItem::Unrecorded(_) = item {
            return Err(paths::TASK_INTERESTS_INBOX.problem(skein_codec::Reason::Malformed));
        }
    }
    at_default(!interests.ever_turned.ever_turned, paths::TASK_INTERESTS_EVER_TURNED)?;
    at_default(source.cadence.is_none(), layout.path(paths::BEFORE_TALK_CADENCE, paths::LIVE_HOT_CADENCE))?;
    at_default(source.words_woken == 0, layout.path(paths::BEFORE_TALK_WORDS_WOKEN, paths::LIVE_HOT_WORDS_WOKEN))
}

pub(super) fn check_outer(source: &wire::TaskRecord, layout: Layout) -> Result<(), wire::Problem> {
    let executor = &source.record.definition.executor;
    if !matches_procedure(executor) {
        at_default(source.concluded.is_none(), layout.path(paths::TASK_RECORD_CONCLUDED, paths::LIVE_HOT_CONCLUDED))?;
    }
    if !matches_agent(executor) {
        at_default(source.talk.is_none(), layout.path(paths::TASK_RECORD_TALK, paths::LIVE_HOT_TALK))?;
        at_default(
            source.connector_holdings.is_empty(),
            layout.path(paths::TASK_RECORD_CONNECTOR_HOLDINGS, paths::LIVE_HOT_CONNECTOR_HOLDINGS),
        )?;
    }
    Ok(())
}

pub(super) fn check_parked_result(executor: &wire::Executor, present: bool) -> Result<(), wire::Problem> {
    at_default(!present || matches_agent(executor), paths::LIVE_HOT_PARKED_RESULT)
}
