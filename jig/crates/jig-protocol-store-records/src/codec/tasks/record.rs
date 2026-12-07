//! Durable task values translated exhaustively (protocol/store/records.md, 1).
use super::Context;
use super::{efforts, phase, state, value};
use crate::generated::tasks as mapped;
use crate::tasks_v13 as wire;
use alloc::boxed::Box;
use jig_domain_core_vocabulary::tasks::{self as domain, MessageKind};
use skein_lib::{List, Wall, usize_of};

mod parts;
use parts::Layout;

fn optional_grace(source: Option<&domain::Grace>) -> Option<wire::Grace> {
    match source {
        Some(source) => Some(mapped::grace_to_record(source)),
        None => None,
    }
}
fn read_optional_grace(source: Option<wire::Grace>) -> Option<domain::Grace> {
    match source {
        Some(source) => Some(mapped::grace_to_domain(source)),
        None => None,
    }
}

fn optional_retry_notice(source: Option<&domain::RetryNotice>) -> Option<wire::RetryNotice> {
    match source {
        Some(source) => Some(mapped::retry_notice_to_record(source)),
        None => None,
    }
}
fn read_optional_retry_notice(source: Option<wire::RetryNotice>) -> Option<domain::RetryNotice> {
    match source {
        Some(source) => Some(mapped::retry_notice_to_domain(source)),
        None => None,
    }
}

fn optional_proposal(
    source: Option<&domain::Proposal>,
    context: &mut Context<'_>,
) -> Result<Option<wire::Proposal>, wire::Problem> {
    match source {
        Some(source) => Ok(Some(mapped::proposal_to_record(source, context)?)),
        None => Ok(None),
    }
}
fn read_optional_proposal(
    source: Option<wire::Proposal>,
    context: &mut Context<'_>,
) -> Result<Option<Box<domain::Proposal>>, wire::Problem> {
    match source {
        Some(source) => Ok(Some(Box::new(mapped::proposal_to_domain(source, context)?))),
        None => Ok(None),
    }
}

fn optional_person_answer(source: Option<&domain::PersonAnswer>) -> Option<wire::PersonAnswer> {
    match source {
        Some(source) => Some(mapped::person_answer_to_record(source)),
        None => None,
    }
}
fn read_optional_person_answer(source: Option<wire::PersonAnswer>) -> Option<domain::PersonAnswer> {
    match source {
        Some(source) => Some(mapped::person_answer_to_domain(source)),
        None => None,
    }
}

fn optional_person_wait(source: Option<&domain::PersonWait>) -> Option<wire::PersonWait> {
    match source {
        Some(source) => Some(mapped::person_wait_to_record(source)),
        None => None,
    }
}
fn read_optional_person_wait(source: Option<wire::PersonWait>) -> Option<domain::PersonWait> {
    match source {
        Some(source) => Some(mapped::person_wait_to_domain(source)),
        None => None,
    }
}

fn optional_recurring(
    source: Option<&domain::RecurringState>,
    context: &mut Context<'_>,
) -> Result<Option<wire::RecurringState>, wire::Problem> {
    match source {
        Some(source) => Ok(Some(mapped::recurring_state_to_record(source, context)?)),
        None => Ok(None),
    }
}
fn read_optional_recurring(
    source: Option<wire::RecurringState>,
    context: &mut Context<'_>,
) -> Result<Option<Box<domain::RecurringState>>, wire::Problem> {
    match source {
        Some(source) => Ok(Some(Box::new(mapped::recurring_state_to_domain(source, context)?))),
        None => Ok(None),
    }
}

fn optional_invalid(source: Option<domain::InvalidResult>) -> Option<wire::InvalidResult> {
    match source {
        Some(value) => Some(mapped::invalid_result_to_record(&value)),
        None => None,
    }
}
fn read_optional_invalid(source: Option<wire::InvalidResult>) -> Option<domain::InvalidResult> {
    match source {
        Some(value) => Some(mapped::invalid_result_to_domain(value)),
        None => None,
    }
}

fn write_connector_holdings(
    source: &[domain::ConnectorHolding],
    most: u32,
    path: wire::Path,
) -> Result<List<wire::ConnectorHolding>, wire::Problem> {
    let mut holdings = List::with_capacity(most);
    for member in source {
        if holdings.push(mapped::connector_holding_to_record(member)).is_err() {
            return Err(problem(path));
        }
    }
    Ok(holdings)
}

fn read_connector_holdings(source: List<wire::ConnectorHolding>) -> Box<[domain::ConnectorHolding]> {
    let mut holdings = List::with_capacity(source.len());
    for member in source.into_boxed() {
        holdings.push(mapped::connector_holding_to_domain(member)).expect("same number of holdings");
    }
    holdings.into_boxed()
}

fn question_lines(
    source: &[domain::QuestionLine],
    limits: &wire::Limits,
) -> Result<List<wire::QuestionLine>, wire::Problem> {
    let mut members = List::with_capacity(limits.task_history_question_lines);
    for member in source {
        let member = mapped::question_line_to_record(member);
        if members.push(member).is_err() {
            return Err(problem(wire::paths::TASK_HISTORY_QUESTION_LINES));
        }
    }
    Ok(members)
}
fn read_question_lines(source: List<wire::QuestionLine>) -> Box<[domain::QuestionLine]> {
    let mut members = List::with_capacity(source.len());
    for member in source.into_boxed() {
        members.push(mapped::question_line_to_domain(member)).expect("same number of members");
    }
    members.into_boxed()
}

fn proposal_rows(
    source: &[domain::ProposalRow],
    limits: &wire::Limits,
) -> Result<List<wire::ProposalRow>, wire::Problem> {
    let mut members = List::with_capacity(limits.task_history_proposal_rows);
    for member in source {
        let member = mapped::proposal_row_to_record(member);
        if members.push(member).is_err() {
            return Err(problem(wire::paths::TASK_HISTORY_PROPOSAL_ROWS));
        }
    }
    Ok(members)
}
fn read_proposal_rows(source: List<wire::ProposalRow>) -> Box<[domain::ProposalRow]> {
    let mut members = List::with_capacity(source.len());
    for member in source.into_boxed() {
        members.push(mapped::proposal_row_to_domain(member)).expect("same number of members");
    }
    members.into_boxed()
}

fn replies(source: &[domain::ReplyHint], limits: &wire::Limits) -> Result<List<wire::ReplyHint>, wire::Problem> {
    let mut members = List::with_capacity(limits.task_run_replies);
    for member in source {
        let member = mapped::reply_hint_to_record(member);
        if members.push(member).is_err() {
            return Err(problem(wire::paths::TASK_RUN_REPLIES));
        }
    }
    Ok(members)
}
fn read_replies(source: List<wire::ReplyHint>) -> Box<[domain::ReplyHint]> {
    let mut members = List::with_capacity(source.len());
    for member in source.into_boxed() {
        members.push(mapped::reply_hint_to_domain(member)).expect("same number of members");
    }
    members.into_boxed()
}

fn holdings(source: &[domain::Holding], limits: &wire::Limits) -> Result<List<wire::Holding>, wire::Problem> {
    let mut members = List::with_capacity(limits.task_interests_holdings);
    for member in source {
        let member = mapped::holding_to_record(member, &mut Context::new(limits, None))?;
        if members.push(member).is_err() {
            return Err(problem(wire::paths::TASK_INTERESTS_HOLDINGS));
        }
    }
    Ok(members)
}
fn read_holdings(source: List<wire::Holding>, limits: &wire::Limits) -> Result<Box<[domain::Holding]>, wire::Problem> {
    let mut members = List::with_capacity(source.len());
    for member in source.into_boxed() {
        members
            .push(mapped::holding_to_domain(member, &mut Context::new(limits, None))?)
            .expect("same number of members");
    }
    Ok(members.into_boxed())
}

fn subscriptions(
    source: &[domain::Subscription],
    limits: &wire::Limits,
) -> Result<List<wire::Subscription>, wire::Problem> {
    let mut members = List::with_capacity(limits.task_interests_subscriptions);
    for member in source {
        let member = mapped::subscription_to_record(member);
        if members.push(member).is_err() {
            return Err(problem(wire::paths::TASK_INTERESTS_SUBSCRIPTIONS));
        }
    }
    Ok(members)
}
fn read_subscriptions(source: List<wire::Subscription>) -> Box<[domain::Subscription]> {
    let mut members = List::with_capacity(source.len());
    for member in source.into_boxed() {
        members.push(mapped::subscription_to_domain(member)).expect("same number of members");
    }
    members.into_boxed()
}

struct StoredInbox {
    items: List<wire::InboxItem>,
    answers: List<wire::Word>,
    results: List<wire::Word>,
}

// Credits, waiting messages and unrecorded messages still share the admitted inbox slots.
fn inbox(
    source: &[domain::Word],
    unrecorded: &[domain::KeptMessage],
    credits: &[domain::QuestionCredit],
    limits: &wire::Limits,
) -> Result<StoredInbox, wire::Problem> {
    let count = source.len().saturating_add(credits.len()).saturating_add(unrecorded.len());
    if count > usize_of(limits.task_interests_inbox) {
        return Err(problem(wire::paths::TASK_INTERESTS_INBOX));
    }
    let context = &mut Context::new(limits, None);
    let mut items = List::with_capacity(limits.task_interests_inbox);
    let mut answers = List::with_capacity(limits.task_interests_unrecorded_answers);
    let mut results = List::with_capacity(limits.task_interests_unrecorded_results);
    for credit in credits {
        items
            .push(wire::InboxItem::Credit(Box::new(mapped::question_credit_to_record(credit))))
            .expect("counted inbox slots");
    }
    for word in source {
        items.push(wire::InboxItem::Word(super::word_to_record(word, context)?)).expect("counted inbox slots");
    }
    for message in unrecorded {
        let mut stored = super::word_to_record(&message.word, context)?;
        if message.state != domain::HoldingState::EMPTY {
            stored.holding = Some(super::holding_state_to_record(&message.state));
        }
        match message.word.kind {
            MessageKind::Result(domain::ResultKind::Failed) => {
                if results.push(stored).is_err() {
                    return Err(problem(wire::paths::TASK_INTERESTS_UNRECORDED_RESULTS));
                }
            }
            MessageKind::Answer { .. } => {
                if answers.push(stored).is_err() {
                    return Err(problem(wire::paths::TASK_INTERESTS_UNRECORDED_ANSWERS));
                }
            }
            MessageKind::Escalation { .. }
            | MessageKind::Proposal { .. }
            | MessageKind::PersonStalled { .. }
            | MessageKind::ProposalDecision { .. }
            | MessageKind::SettingsDecision { .. }
            | MessageKind::Words
            | MessageKind::EffectNotMade { .. }
            | MessageKind::Amendment { .. }
            | MessageKind::FinishRequested { .. }
            | MessageKind::Question
            | MessageKind::Notice { .. }
            | MessageKind::Timer { .. }
            | MessageKind::Cadence { .. }
            | MessageKind::News { .. }
            | MessageKind::Result(_)
            | MessageKind::Met { .. }
            | MessageKind::QuestionEnded { .. }
            | MessageKind::QuestionAnswered { .. }
            | MessageKind::PassedQuestion { .. }
            | MessageKind::PassedAnswer { .. }
            | MessageKind::QuestionOwed
            | MessageKind::NothingAwaited
            | MessageKind::DeferralMet { .. }
            | MessageKind::QuestionReminder { .. } => {
                items.push(wire::InboxItem::Unrecorded(stored)).expect("counted inbox slots");
            }
            MessageKind::Holding | MessageKind::HoldingReminder | MessageKind::HoldingMet => {
                return Err(wire::paths::WORD_KIND.problem(skein_codec::Reason::Tag));
            }
        }
    }
    Ok(StoredInbox { items, answers, results })
}
struct Inbox {
    words: Box<[domain::Word]>,
    unrecorded: Box<[domain::KeptMessage]>,
    credits: Box<[domain::QuestionCredit]>,
}

fn read_inbox(
    source: List<wire::InboxItem>,
    answers: List<wire::Word>,
    results: List<wire::Word>,
    limits: &wire::Limits,
) -> Result<Inbox, wire::Problem> {
    let count = source.len().saturating_add(answers.len()).saturating_add(results.len());
    if count > limits.task_interests_inbox {
        return Err(problem(wire::paths::TASK_INTERESTS_INBOX));
    }
    let context = &mut Context::new(limits, None);
    let mut words = List::with_capacity(source.len());
    let mut credits = List::with_capacity(source.len());
    let mut kept = skein_lib::Map::with_capacity(count);
    for member in source.into_boxed() {
        match member {
            wire::InboxItem::Word(word) => {
                words.push(super::word_to_domain(word, context)?).expect("same number of items");
            }
            wire::InboxItem::Unrecorded(word) => read_kept(&mut kept, word, context)?,
            wire::InboxItem::Credit(credit) => {
                credits.push(mapped::question_credit_to_domain(*credit)).expect("same number of items");
            }
        }
    }
    for messages in [answers, results] {
        for word in messages.into_boxed() {
            read_kept(&mut kept, word, context)?;
        }
    }
    let mut unrecorded = List::with_capacity(kept.len());
    for _ in 0..kept.len() {
        let (&number, _) = kept.first().expect("counted messages");
        let message = kept.remove(&number).expect("first message exists");
        unrecorded.push(message).expect("counted inbox slots");
    }
    Ok(Inbox { words: words.into_boxed(), unrecorded: unrecorded.into_boxed(), credits: credits.into_boxed() })
}

fn read_kept(
    kept: &mut skein_lib::Map<u64, domain::KeptMessage>,
    mut word: wire::Word,
    context: &mut Context<'_>,
) -> Result<(), wire::Problem> {
    let state = match word.holding.take() {
        Some(state) => super::holding_state_to_domain(state),
        None => domain::HoldingState::EMPTY,
    };
    let word = super::word_to_domain(word, context)?;
    let number = word.number;
    if kept.insert(number, domain::KeptMessage { word, state }).expect("counted inbox slots").is_some() {
        return Err(wire::paths::WORD_NUMBER.problem(skein_codec::Reason::Bound));
    }
    Ok(())
}

fn saved(source: &[domain::SavedResource], limits: &wire::Limits) -> Result<List<wire::SavedResource>, wire::Problem> {
    let mut members = List::with_capacity(limits.task_interests_saved);
    for member in source {
        let member = state::saved_resource(member, limits)?;
        if members.push(member).is_err() {
            return Err(problem(wire::paths::TASK_INTERESTS_SAVED));
        }
    }
    Ok(members)
}
fn read_saved(
    source: List<wire::SavedResource>,
    limits: &wire::Limits,
) -> Result<Box<[domain::SavedResource]>, wire::Problem> {
    let mut members = List::with_capacity(source.len());
    for member in source.into_boxed() {
        members.push(state::read_saved_resource(member, limits)?).expect("same number of members");
    }
    Ok(members.into_boxed())
}

// Non-hosted tasks have no run. Keep their flat row's offered-reasons
// placeholder fixed, independent of which reasons hosted runs can offer.
fn absent_hosted_run() -> domain::HostedRun {
    domain::HostedRun { offered: domain::Reasons(0x3fff), ..domain::HostedRun::initial() }
}

/// Translate every retained task field.
// The live and ended tags without a talk keep this payload.
fn before_talk(source: &domain::TaskRecord, context: &mut Context<'_>) -> Result<wire::BeforeTalk, wire::Problem> {
    let limits = context.limits;
    let absent = absent_hosted_run();
    let hosted = source.run().unwrap_or(&absent);
    Ok(wire::BeforeTalk {
        activation_open: hosted.activation_open,
        session: match source.session() {
            Some(session) => Some(mapped::session_to_record(&session)),
            None => None,
        },
        cadence: match source.cadence() {
            Some(cadence) => Some(mapped::cadence_state_to_record(&cadence)),
            None => None,
        },
        closer: source.closer,
        generated_closer: source.is_closer(),
        ordinary_endings: super::summary::encode_endings(source.ordinary_endings),
        asked_requester: source.asked_requester,
        words_woken: source.words_woken(),
        held_since: value::wall(source.held_since),
        history: task_history(source, hosted, limits)?,
        run: task_run(source, hosted, context)?,
        definition: task_definition(source, context)?,
        started_from: phase::references(
            source.started_from(),
            limits.before_talk_started_from,
            wire::paths::BEFORE_TALK_STARTED_FROM,
        )?,
        interests: task_interests(source, hosted, limits)?,
        outcome: task_outcome(source, hosted, context)?,
    })
}

fn write_scope(scope: Option<&domain::CharterRef>) -> (Option<Box<[u8]>>, Option<wire::CharterComposed>) {
    match scope {
        Some(domain::CharterRef::Project(name)) => (Some(name.clone()), None),
        Some(domain::CharterRef::Composed { way, recipe }) => {
            (None, Some(wire::CharterComposed { way: way.clone(), recipe: recipe.clone() }))
        }
        None => (None, None),
    }
}

fn read_scope(
    scope: Option<Box<[u8]>>,
    composed: Option<wire::CharterComposed>,
    layout: Layout,
) -> Result<Option<domain::CharterRef>, wire::Problem> {
    match (scope, composed) {
        (Some(name), None) => Ok(Some(domain::CharterRef::Project(name))),
        (None, Some(wire::CharterComposed { way, recipe })) => Ok(Some(domain::CharterRef::Composed { way, recipe })),
        (None, None) => Ok(None),
        (Some(_), Some(_)) => {
            Err(problem(layout.path(wire::paths::TASK_HISTORY_SCOPE, wire::paths::HOT_HISTORY_SCOPE)))
        }
    }
}

fn task_history(
    source: &domain::TaskRecord,
    hosted: &domain::HostedRun,
    limits: &wire::Limits,
) -> Result<wire::TaskHistory, wire::Problem> {
    let (scope, composed_scope) = write_scope(source.scope());
    Ok(wire::TaskHistory {
        last_activity: source.last_activity.as_nanos(),
        ended_below: mapped::endings_to_record(&source.ended_below),
        ended_delegates: mapped::endings_to_record(&source.ended_delegates),
        question_lines: question_lines(&source.question_lines, limits)?,
        hold: source.hold,
        placed: source.placed,
        proposal_rows: proposal_rows(&source.proposal_rows, limits)?,
        instructions: match source.instructions() {
            Some(words) => Some(Box::from(words)),
            None => None,
        },
        refused: refused(source.refused(), limits)?,
        grace: optional_grace(source.grace.as_ref()),
        settings: mapped::settings_revision_to_record(&source.settings),
        charters: source.charters,
        scope,
        composed_scope,
        revisions: mapped::revisions_to_record(&source.revisions),
        created_at: source.created_at.as_nanos(),
        changed: source.changed.as_nanos(),
        phase_since: source.phase_since.as_nanos(),
        run_since: value::wall(hosted.run_since),
        retry_notice: optional_retry_notice(hosted.retry_notice.as_ref()),
        ended_at: value::wall(source.ended_at),
        revision: source.revision,
        timeline: write_timeline(source.timeline.as_ref())?,
    })
}

const fn news_wait(wait: Option<domain::NewsWait>) -> Option<wire::NewsWait> {
    match wait {
        Some(wait) => Some(wire::NewsWait { since: wait.since.as_nanos(), quiet_wakes: wait.quiet_wakes }),
        None => None,
    }
}

fn task_run(
    source: &domain::TaskRecord,
    hosted: &domain::HostedRun,
    context: &mut Context<'_>,
) -> Result<wire::TaskRun, wire::Problem> {
    let limits = context.limits;
    Ok(wire::TaskRun {
        milestone: source.milestone,
        activity: source.activity,
        due_reason: value::why(source.due_reason),
        reasons: hosted.reasons.0,
        offered: hosted.offered.0,
        narrowing: hosted.narrowing,
        llm_changed: source.llm_changed(),
        result_position: source.result_position,
        last_reply: source.last_reply(),
        replies: replies(source.replies(), limits)?,
        escalation: state::escalation(&source.escalation),
        proposal: optional_proposal(source.proposal.as_deref(), context)?,
        result_proposal: source.result_proposal(),
        number: source.number,
        project: source.project,
        requester: mapped::party_to_record(&source.requester),
        run_spent: source.run_spent(),
        run_reserved: source.run_reserved(),
        open_attempt: super::lifecycle::open(hosted.open_attempt.as_ref())?,
        suspension: super::lifecycle::suspension(hosted.suspension),
        suspended: hosted.suspended,
        restarted: hosted.restarted,
        news_wait: news_wait(source.news_wait()),
    })
}

fn task_definition(
    source: &domain::TaskRecord,
    context: &mut Context<'_>,
) -> Result<wire::TaskDefinition, wire::Problem> {
    let limits = context.limits;
    Ok(wire::TaskDefinition {
        label: source.label,
        flags: mapped::flags_to_record(&source.flags),
        root: source.root,
        depth: source.depth,
        executor: mapped::executor_to_record(&source.executor()),
        llm: value::llm(source.llm())?,
        effort_names: efforts::encode(source.llm(), source.effort_names(), wire::paths::TASK_DEFINITION_EFFORT_NAMES)?,
        kept_account: source.kept_account(),
        taken_by: source.taken_by(),
        person_answer: optional_person_answer(source.person_answer().as_ref()),
        person_wait: optional_person_wait(source.person_wait().as_ref()),
        recurring: optional_recurring(source.recurring(), context)?,
        tracked: source.tracked,
        name: source.name.clone(),
        spec: value::spec_with(&source.spec, context)?,
        contract: value::contract(&source.contract, limits)?,
        authority: value::authority(&source.authority, limits, context.moved)?,
        numbers: mapped::numbers_to_record(&source.numbers),
        funder: mapped::funder_to_record(&source.funder),
        dependencies: dependencies(&source.dependencies, limits)?,
        waiting_on: waiting_on(&source.waiting_on, limits)?,
        added: added(&source.added, limits)?,
    })
}

fn notice_credits(
    source: &[domain::NoticeCredit],
    limits: &wire::Limits,
) -> Result<List<wire::NoticeCredit>, wire::Problem> {
    let mut members = List::with_capacity(limits.task_interests_notice_credits);
    for credit in source {
        if members.push(mapped::notice_credit_to_record(credit)).is_err() {
            return Err(problem(wire::paths::TASK_INTERESTS_NOTICE_CREDITS));
        }
    }
    Ok(members)
}

fn read_notice_credits(source: List<wire::NoticeCredit>) -> Box<[domain::NoticeCredit]> {
    let mut members = List::with_capacity(source.len());
    for credit in source.into_boxed() {
        members.push(mapped::notice_credit_to_domain(credit)).expect("same number of credits");
    }
    members.into_boxed()
}

fn task_interests(
    source: &domain::TaskRecord,
    hosted: &domain::HostedRun,
    limits: &wire::Limits,
) -> Result<wire::TaskInterests, wire::Problem> {
    let StoredInbox { items, answers, results } = inbox(&source.inbox, source.unrecorded(), &source.questions, limits)?;
    Ok(wire::TaskInterests {
        holdings: holdings(&source.holdings, limits)?,
        holds_taken: source.holds_taken,
        hold_wait_since: value::wall(source.hold_wait_since),
        hold_bound_since: value::wall(source.hold_bound_since),
        delegates: delegates(&source.delegates, limits)?,
        result_followups: result_followups(source.result_followups(), limits)?,
        references: references(&source.references, limits)?,
        subscriptions: subscriptions(&source.subscriptions, limits)?,
        wake: mapped::wake_policy_to_record(&source.wake),
        turn: source.turn(),
        last_message: source.last_message,
        inbox: items,
        saved: saved(&hosted.saved, limits)?,
        ever_turned: wire::TranscriptState { ever_turned: source.ever_turned() },
        made: source.made,
        notice_credits: notice_credits(&source.notice_credits, limits)?,
        unrecorded_answers: answers,
        unrecorded_results: results,
    })
}

fn task_outcome(
    source: &domain::TaskRecord,
    hosted: &domain::HostedRun,
    context: &mut Context<'_>,
) -> Result<wire::TaskOutcome, wire::Problem> {
    Ok(wire::TaskOutcome {
        attempt: source.attempt,
        last_answer: hosted.last_answer,
        tries: mapped::tries_to_record(&hosted.tries),
        invalid_result: optional_invalid(hosted.invalid_result),
        refusals: hosted.refusals,
        phase: mapped::phase_to_record(&source.phase, &mut context.without_model_moves())?,
        room_wait: room_wait(source.room_wait()),
    })
}
/// Read every retained task field.
pub(super) fn read_before_talk(
    source: wire::BeforeTalk,
    context: &mut Context<'_>,
) -> Result<domain::TaskRecord, wire::Problem> {
    read_before_talk_at(source, context, Layout::Ended)
}

#[expect(clippy::too_many_lines, reason = "one durable record reconstructs the common fields and its executor part")]
fn read_before_talk_at(
    source: wire::BeforeTalk,
    context: &mut Context<'_>,
    layout: Layout,
) -> Result<domain::TaskRecord, wire::Problem> {
    let limits = context.limits;
    parts::check(&source, layout)?;
    let wire::BeforeTalk {
        activation_open,
        session,
        cadence,
        closer,
        generated_closer,
        ordinary_endings,
        history,
        run,
        definition,
        started_from,
        interests,
        outcome,
        asked_requester,
        words_woken,
        held_since,
    } = source;

    let Inbox { words: inbox, unrecorded, credits: questions } =
        read_inbox(interests.inbox, interests.unrecorded_answers, interests.unrecorded_results, limits)?;
    let mut part = domain::ExecutorPart::new(mapped::executor_to_domain(definition.executor));
    if let domain::ExecutorPart::Agent(agent) = &mut part {
        agent.scope = read_scope(history.scope, history.composed_scope, layout)?;
        agent.instructions = history.instructions;
        agent.llm = value::read_llm(definition.llm)?;
        let path = layout.path(wire::paths::TASK_DEFINITION_EFFORT_NAMES, wire::paths::HOT_DEFINITION_EFFORT_NAMES);
        agent.effort_names = efforts::decode(agent.llm.as_ref(), definition.effort_names, path)?;
        agent.kept_account = definition.kept_account;
        agent.llm_changed = run.llm_changed;
        agent.run_spent = run.run_spent;
        agent.run_reserved = run.run_reserved;
        agent.session = match session {
            Some(session) => Some(mapped::session_to_domain(session)?),
            None => None,
        };
        agent.cadence = match cadence {
            Some(cadence) => Some(mapped::cadence_state_to_domain(cadence)),
            None => None,
        };
        agent.words_woken = words_woken;
        agent.unrecorded = unrecorded;
        agent.refused = phase::read_references(history.refused);
        agent.news_wait = match run.news_wait {
            Some(wait) => Some(domain::NewsWait { since: Wall::from_nanos(wait.since), quiet_wakes: wait.quiet_wakes }),
            None => None,
        };
        agent.last_reply = run.last_reply;
        agent.replies = read_replies(run.replies);
        agent.result_proposal = run.result_proposal;
        agent.result_followups = phase::read_references(interests.result_followups);
        agent.turn = interests.turn;
        agent.ever_turned = interests.ever_turned.ever_turned;
    }
    match &mut part {
        domain::ExecutorPart::Person(person) => {
            person.taken_by = definition.taken_by;
            person.person_answer = read_optional_person_answer(definition.person_answer);
            person.person_wait = read_optional_person_wait(definition.person_wait);
        }
        domain::ExecutorPart::Procedure(procedure) => {
            procedure.recurring = read_optional_recurring(definition.recurring, context)?;
            procedure.started_from = phase::read_references(started_from);
            procedure.room_wait = read_room_wait(outcome.room_wait);
        }
        domain::ExecutorPart::Agent(domain::AgentPart { run: hosted, .. })
        | domain::ExecutorPart::Job(domain::JobPart { run: hosted, kind: _ }) => {
            let reasons = match super::reasons_to_domain(run.reasons) {
                Ok(value) => value,
                Err(reason) => return Err(wire::paths::TASK_RUN_REASONS.problem(reason)),
            };
            let offered = match super::reasons_to_domain(run.offered) {
                Ok(value) => value,
                Err(reason) => return Err(wire::paths::TASK_RUN_OFFERED.problem(reason)),
            };

            *hosted = domain::HostedRun {
                activation_open,
                offered,
                reasons,
                run_since: value::read_wall(history.run_since),
                retry_notice: read_optional_retry_notice(history.retry_notice),
                open_attempt: super::lifecycle::read_open(run.open_attempt)?,
                suspension: super::lifecycle::read_suspension(run.suspension),
                suspended: run.suspended,
                restarted: run.restarted,
                narrowing: run.narrowing,
                saved: read_saved(interests.saved, limits)?,
                last_answer: outcome.last_answer,
                tries: mapped::tries_to_domain(outcome.tries),
                invalid_result: read_optional_invalid(outcome.invalid_result),
                refusals: outcome.refusals,
            };
        }
    }
    Ok(domain::TaskRecord {
        work: 0,
        recipe: None,
        kept_recipes: None,
        recipe_counts: Box::new([]),
        application_delegate: false,
        wake_mark: false,
        card: None,
        closer,
        purpose: domain::TaskPurpose::from_closer_marker(generated_closer),
        ordinary_endings: super::summary::decode_endings(ordinary_endings),
        timeline: read_timeline(history.timeline),
        asked_requester,
        label: definition.label,
        flags: mapped::flags_to_domain(definition.flags),
        last_activity: Wall::from_nanos(history.last_activity),
        ended_below: mapped::endings_to_domain(history.ended_below),
        ended_delegates: mapped::endings_to_domain(history.ended_delegates),
        question_lines: read_question_lines(history.question_lines),
        hold: history.hold,
        placed: history.placed,
        proposal_rows: read_proposal_rows(history.proposal_rows),
        grace: read_optional_grace(history.grace),
        settings: mapped::settings_revision_to_domain(history.settings),
        charters: history.charters,
        revisions: mapped::revisions_to_domain(history.revisions),
        created_at: Wall::from_nanos(history.created_at),
        changed: Wall::from_nanos(history.changed),
        phase_since: Wall::from_nanos(history.phase_since),
        held_since: value::read_wall(held_since),
        ended_at: value::read_wall(history.ended_at),
        revision: history.revision,
        milestone: run.milestone,
        activity: run.activity,
        due_reason: value::read_why(run.due_reason),
        result_position: run.result_position,
        escalation: state::read_escalation(run.escalation),
        proposal: read_optional_proposal(run.proposal, context)?,
        number: run.number,
        project: run.project,
        requester: mapped::party_to_domain(run.requester),
        root: definition.root,
        depth: definition.depth,
        part,
        tracked: definition.tracked,
        name: definition.name,
        spec: value::read_spec_with(definition.spec, context)?,
        contract: value::read_contract(definition.contract, limits)?,
        authority: value::read_authority(definition.authority, limits)?,
        numbers: mapped::numbers_to_domain(definition.numbers),
        funder: mapped::funder_to_domain(definition.funder),
        dependencies: phase::read_references(definition.dependencies),
        waiting_on: phase::read_references(definition.waiting_on),
        added: read_added(definition.added),
        holdings: read_holdings(interests.holdings, limits)?,
        holds_taken: interests.holds_taken,
        hold_wait_since: value::read_wall(interests.hold_wait_since),
        hold_bound_since: value::read_wall(interests.hold_bound_since),
        delegates: phase::read_references(interests.delegates),
        references: phase::read_references(interests.references),
        questions,
        notice_credits: read_notice_credits(interests.notice_credits),
        subscriptions: read_subscriptions(interests.subscriptions),
        wake: mapped::wake_policy_to_domain(interests.wake),
        last_message: interests.last_message,
        inbox,
        made: interests.made,
        attempt: outcome.attempt,
        phase: mapped::phase_to_domain(outcome.phase, context)?,
    })
}
fn problem(path: wire::Path) -> wire::Problem {
    wire::Problem { path, reason: skein_codec::Reason::Bound }
}

fn refused(source: &[u64], limits: &wire::Limits) -> Result<List<wire::Number>, wire::Problem> {
    phase::references(source, limits.task_history_refused, wire::paths::TASK_HISTORY_REFUSED)
}

fn dependencies(source: &[u64], limits: &wire::Limits) -> Result<List<wire::Number>, wire::Problem> {
    phase::references(source, limits.task_definition_dependencies, wire::paths::TASK_DEFINITION_DEPENDENCIES)
}

fn waiting_on(source: &[u64], limits: &wire::Limits) -> Result<List<wire::Number>, wire::Problem> {
    phase::references(source, limits.task_definition_waiting_on, wire::paths::TASK_DEFINITION_WAITING_ON)
}

fn delegates(source: &[u64], limits: &wire::Limits) -> Result<List<wire::Number>, wire::Problem> {
    phase::references(source, limits.task_interests_delegates, wire::paths::TASK_INTERESTS_DELEGATES)
}

fn result_followups(source: &[u64], limits: &wire::Limits) -> Result<List<wire::Number>, wire::Problem> {
    phase::references(source, limits.task_interests_result_followups, wire::paths::TASK_INTERESTS_RESULT_FOLLOWUPS)
}

fn references(source: &[u64], limits: &wire::Limits) -> Result<List<wire::Number>, wire::Problem> {
    phase::references(source, limits.task_interests_references, wire::paths::TASK_INTERESTS_REFERENCES)
}

fn added(source: &[domain::Added], limits: &wire::Limits) -> Result<List<wire::Added>, wire::Problem> {
    let mut rows = List::with_capacity(limits.task_definition_added);
    for row in source {
        let row = mapped::added_to_record(row);
        if rows.push(row).is_err() {
            return Err(problem(wire::paths::TASK_DEFINITION_ADDED));
        }
    }
    Ok(rows)
}
fn read_added(source: List<wire::Added>) -> Box<[domain::Added]> {
    let mut rows = List::with_capacity(source.len());
    for row in source.into_boxed() {
        let row = mapped::added_to_domain(row);
        rows.push(row).expect("same number of additions");
    }
    rows.into_boxed()
}

fn room_wait(source: Option<domain::RoomWait>) -> Option<wire::RoomWait> {
    match source {
        Some(value) => Some(mapped::room_wait_to_record(&value)),
        None => None,
    }
}

fn read_room_wait(source: Option<wire::RoomWait>) -> Option<domain::RoomWait> {
    match source {
        Some(value) => Some(mapped::room_wait_to_domain(value)),
        None => None,
    }
}

fn card_link(source: Option<&domain::CardLink>) -> Option<wire::CardLink> {
    match source {
        Some(link) => Some(mapped::card_link_to_record(link)),
        None => None,
    }
}

pub fn task_record(
    source: &domain::TaskRecord,
    limits: &wire::Limits,
    moved: Option<&[u64; 64]>,
) -> Result<wire::TaskRecord, wire::Problem> {
    task_record_with(source, &mut Context::new(limits, moved))
}

pub(super) fn task_record_with(
    source: &domain::TaskRecord,
    context: &mut Context<'_>,
) -> Result<wire::TaskRecord, wire::Problem> {
    let limits = context.limits;
    let talk = match source.talk() {
        Some(talk) => Some(mapped::talk_to_record(&talk)),
        None => None,
    };
    Ok(wire::TaskRecord {
        record: before_talk(source, context)?,
        talk,
        concluded: concluded(source.concluded()),
        work: work_stamp(source, limits)?,
        application_delegate: source.application_delegate,
        wake_mark: source.wake_mark,
        card: card_link(source.card.as_ref()),
        connector_holdings: write_connector_holdings(
            source.connector_holdings(),
            limits.task_record_connector_holdings,
            wire::paths::TASK_RECORD_CONNECTOR_HOLDINGS,
        )?,
    })
}

pub(super) fn read_task_record(
    source: wire::TaskRecord,
    context: &mut Context<'_>,
) -> Result<domain::TaskRecord, wire::Problem> {
    read_task_record_at(source, context, Layout::Ended)
}

fn read_task_record_at(
    source: wire::TaskRecord,
    context: &mut Context<'_>,
    layout: Layout,
) -> Result<domain::TaskRecord, wire::Problem> {
    parts::check_outer(&source, layout)?;
    let mut record = read_before_talk_at(source.record, context, layout)?;
    restore_work(&mut record, source.work);
    if let Some(procedure) = record.procedure_mut() {
        procedure.concluded = read_concluded(source.concluded);
    }
    record.application_delegate = source.application_delegate;
    record.wake_mark = source.wake_mark;
    record.card = match source.card {
        Some(link) => Some(mapped::card_link_to_domain(link)),
        None => None,
    };
    if let Some(agent) = record.agent_mut() {
        agent.connector_holdings = read_connector_holdings(source.connector_holdings);
        agent.talk = match source.talk {
            Some(talk) => Some(mapped::talk_to_domain(talk)),
            None => None,
        };
    }
    Ok(record)
}

// Live parts (jig/docs/design/protocol/store/parts.md, 2).
pub(super) fn live_cold(
    spec: &domain::Spec,
    contract: &domain::Contract,
    authority: &domain::Authority,
    instructions: Option<&[u8]>,
    context: &mut Context<'_>,
) -> Result<wire::LiveCold, wire::Problem> {
    let limits = context.limits;
    Ok(wire::LiveCold {
        spec: value::spec_with(spec, context)?,
        contract: value::contract(contract, limits)?,
        authority: value::authority(authority, limits, context.moved)?,
        instructions: match instructions {
            Some(bytes) => Some(Box::from(bytes)),
            None => None,
        },
    })
}

#[expect(clippy::too_many_lines, reason = "exhaustive placement of every task field before encoding its hot part")]
pub(super) fn live_hot(source: &domain::TaskRecord, context: &mut Context<'_>) -> Result<wire::LiveHot, wire::Problem> {
    let limits = context.limits;
    let domain::TaskRecord {
        wake_mark,
        work: _,
        recipe: _,
        kept_recipes: _,
        recipe_counts: _,
        application_delegate,
        card,
        closer,
        purpose,
        ordinary_endings,
        timeline,
        placed,
        settings,
        charters,
        label,
        flags,
        last_activity,
        ended_below,
        ended_delegates,
        question_lines,
        hold,
        proposal_rows,
        grace,
        revisions,
        created_at,
        changed,
        phase_since,
        held_since,
        ended_at,
        revision,
        milestone: _,
        activity: _,
        due_reason: _,
        result_position: _,
        escalation: _,
        proposal: _,
        number: _,
        project: _,
        requester: _,
        root,
        depth,
        part: _,
        tracked,
        name,
        spec: _,
        contract: _,
        authority: _,
        numbers,
        funder,
        dependencies,
        added,
        waiting_on,
        holdings,
        holds_taken,
        hold_wait_since,
        hold_bound_since,
        delegates,
        references,
        questions,
        notice_credits,
        subscriptions,
        wake,
        last_message,
        inbox,
        made,
        attempt,
        phase,
        asked_requester,
    } = source;
    let absent = absent_hosted_run();
    let hosted = source.run().unwrap_or(&absent);
    let (scope, composed_scope) = write_scope(source.scope());
    let history = wire::HotHistory {
        last_activity: last_activity.as_nanos(),
        ended_below: mapped::endings_to_record(ended_below),
        ended_delegates: mapped::endings_to_record(ended_delegates),
        question_lines: hot_question_lines(question_lines, limits)?,
        hold: *hold,
        placed: *placed,
        proposal_rows: hot_proposal_rows(proposal_rows, limits)?,
        refused: phase::references(source.refused(), limits.hot_history_refused, wire::paths::HOT_HISTORY_REFUSED)?,
        grace: optional_grace(grace.as_ref()),
        settings: mapped::settings_revision_to_record(settings),
        charters: *charters,
        scope,
        composed_scope,
        revisions: mapped::revisions_to_record(revisions),
        created_at: created_at.as_nanos(),
        changed: changed.as_nanos(),
        phase_since: phase_since.as_nanos(),
        run_since: value::wall(hosted.run_since),
        retry_notice: optional_retry_notice(hosted.retry_notice.as_ref()),
        ended_at: value::wall(*ended_at),
        revision: *revision,
        timeline: write_timeline(timeline.as_ref())?,
    };
    let run = task_run(source, hosted, context)?;
    let definition = wire::HotDefinition {
        label: *label,
        flags: mapped::flags_to_record(flags),
        root: *root,
        depth: *depth,
        executor: mapped::executor_to_record(&source.executor()),
        llm: value::llm(source.llm())?,
        effort_names: efforts::encode(source.llm(), source.effort_names(), wire::paths::HOT_DEFINITION_EFFORT_NAMES)?,
        kept_account: source.kept_account(),
        taken_by: source.taken_by(),
        person_answer: optional_person_answer(source.person_answer().as_ref()),
        person_wait: optional_person_wait(source.person_wait().as_ref()),
        recurring: optional_recurring(source.recurring(), context)?,
        tracked: *tracked,
        name: name.clone(),
        numbers: mapped::numbers_to_record(numbers),
        funder: mapped::funder_to_record(funder),
        dependencies: phase::references(
            dependencies,
            limits.hot_definition_dependencies,
            wire::paths::HOT_DEFINITION_DEPENDENCIES,
        )?,
        waiting_on: phase::references(
            waiting_on,
            limits.hot_definition_waiting_on,
            wire::paths::HOT_DEFINITION_WAITING_ON,
        )?,
        added: hot_added(added, limits)?,
    };
    let StoredInbox { items, answers, results } = self::inbox(inbox, source.unrecorded(), questions, limits)?;
    let interests = wire::TaskInterests {
        holdings: self::holdings(holdings, limits)?,
        holds_taken: *holds_taken,
        hold_wait_since: value::wall(*hold_wait_since),
        hold_bound_since: value::wall(*hold_bound_since),
        delegates: self::delegates(delegates, limits)?,
        result_followups: result_followups(source.result_followups(), limits)?,
        references: self::references(references, limits)?,
        subscriptions: self::subscriptions(subscriptions, limits)?,
        wake: mapped::wake_policy_to_record(wake),
        turn: source.turn(),
        last_message: *last_message,
        inbox: items,
        saved: saved(&hosted.saved, limits)?,
        ever_turned: wire::TranscriptState { ever_turned: source.ever_turned() },
        made: *made,
        notice_credits: self::notice_credits(notice_credits, limits)?,
        unrecorded_answers: answers,
        unrecorded_results: results,
    };
    let outcome = wire::TaskOutcome {
        attempt: *attempt,
        last_answer: hosted.last_answer,
        tries: mapped::tries_to_record(&hosted.tries),
        invalid_result: optional_invalid(hosted.invalid_result),
        refusals: hosted.refusals,
        phase: mapped::phase_to_record(phase, &mut context.without_model_moves())?,
        room_wait: room_wait(source.room_wait()),
    };
    Ok(wire::LiveHot {
        work: work_stamp(source, limits)?,
        concluded: concluded(source.concluded()),
        application_delegate: *application_delegate,
        wake_mark: *wake_mark,
        card: card_link(card.as_ref()),
        connector_holdings: write_connector_holdings(
            source.connector_holdings(),
            limits.live_hot_connector_holdings,
            wire::paths::LIVE_HOT_CONNECTOR_HOLDINGS,
        )?,
        talk: match source.talk() {
            Some(talk) => Some(mapped::talk_to_record(&talk)),
            None => None,
        },
        activation_open: hosted.activation_open,
        session: match source.session() {
            Some(session) => Some(mapped::session_to_record(&session)),
            None => None,
        },
        cadence: match source.cadence() {
            Some(cadence) => Some(mapped::cadence_state_to_record(&cadence)),
            None => None,
        },
        closer: *closer,
        generated_closer: purpose.is_closer(),
        ordinary_endings: super::summary::encode_endings(*ordinary_endings),
        parked_result: match source.parked_result() {
            Some(result) => Some(super::task_result_to_record(result, context)?),
            None => None,
        },
        asked_requester: *asked_requester,
        words_woken: source.words_woken(),
        held_since: value::wall(*held_since),
        history,
        run,
        definition,
        started_from: phase::references(
            source.started_from(),
            limits.live_hot_started_from,
            wire::paths::LIVE_HOT_STARTED_FROM,
        )?,
        interests,
        outcome,
    })
}

fn hot_question_lines(
    source: &[domain::QuestionLine],
    limits: &wire::Limits,
) -> Result<List<wire::QuestionLine>, wire::Problem> {
    let mut members = List::with_capacity(limits.hot_history_question_lines);
    for member in source {
        let member = mapped::question_line_to_record(member);
        if members.push(member).is_err() {
            return Err(problem(wire::paths::HOT_HISTORY_QUESTION_LINES));
        }
    }
    Ok(members)
}
fn hot_proposal_rows(
    source: &[domain::ProposalRow],
    limits: &wire::Limits,
) -> Result<List<wire::ProposalRow>, wire::Problem> {
    let mut members = List::with_capacity(limits.hot_history_proposal_rows);
    for member in source {
        let member = mapped::proposal_row_to_record(member);
        if members.push(member).is_err() {
            return Err(problem(wire::paths::HOT_HISTORY_PROPOSAL_ROWS));
        }
    }
    Ok(members)
}
fn hot_added(source: &[domain::Added], limits: &wire::Limits) -> Result<List<wire::Added>, wire::Problem> {
    let mut rows = List::with_capacity(limits.hot_definition_added);
    for row in source {
        let row = mapped::added_to_record(row);
        if rows.push(row).is_err() {
            return Err(problem(wire::paths::HOT_DEFINITION_ADDED));
        }
    }
    Ok(rows)
}

/// Join the hot and cold fields, then translate the live record (protocol/store/parts.md, 2).
#[expect(clippy::too_many_lines, reason = "every hot and cold field is named in the whole record join")]
pub(super) fn read_live(
    hot: wire::LiveHot,
    cold: wire::LiveCold,
    context: &mut Context<'_>,
) -> Result<domain::TaskRecord, wire::Problem> {
    let wire::LiveHot {
        wake_mark,
        work,
        concluded,
        application_delegate,
        card,
        connector_holdings,
        activation_open,
        session,
        cadence,
        closer,
        generated_closer,
        ordinary_endings,
        history,
        run,
        definition,
        started_from,
        interests,
        outcome,
        asked_requester,
        words_woken,
        held_since,
        talk,
        parked_result,
    } = hot;
    let wire::LiveCold { spec, contract, authority, instructions } = cold;
    let wire::HotHistory {
        last_activity,
        ended_below,
        ended_delegates,
        question_lines,
        hold,
        placed,
        proposal_rows,
        refused,
        grace,
        settings,
        charters,
        scope,
        composed_scope,
        revisions,
        created_at,
        changed,
        phase_since,
        run_since,
        retry_notice,
        ended_at,
        revision,
        timeline,
    } = history;
    let history = wire::TaskHistory {
        last_activity,
        ended_below,
        ended_delegates,
        question_lines,
        hold,
        placed,
        proposal_rows,
        instructions,
        refused,
        grace,
        settings,
        charters,
        scope,
        composed_scope,
        revisions,
        created_at,
        changed,
        phase_since,
        run_since,
        retry_notice,
        ended_at,
        revision,
        timeline,
    };
    let wire::HotDefinition {
        label,
        flags,
        root,
        depth,
        executor,
        llm,
        effort_names,
        kept_account,
        taken_by,
        person_answer,
        person_wait,
        recurring,
        tracked,
        name,
        numbers,
        funder,
        dependencies,
        waiting_on,
        added,
    } = definition;
    let definition = wire::TaskDefinition {
        label,
        flags,
        root,
        depth,
        executor,
        llm,
        effort_names,
        kept_account,
        taken_by,
        person_answer,
        person_wait,
        recurring,
        tracked,
        name,
        spec,
        contract,
        authority,
        numbers,
        funder,
        dependencies,
        waiting_on,
        added,
    };
    let record = wire::BeforeTalk {
        activation_open,
        session,
        cadence,
        closer,
        generated_closer,
        ordinary_endings,
        history,
        run,
        definition,
        started_from,
        interests,
        outcome,
        asked_requester,
        words_woken,
        held_since,
    };
    parts::check_parked_result(&record.definition.executor, parked_result.is_some())?;
    let mut row = read_task_record_at(
        wire::TaskRecord { record, talk, concluded, work, application_delegate, connector_holdings, card, wake_mark },
        context,
        Layout::Hot,
    )?;
    if let Some(agent) = row.agent_mut()
        && let Some(result) = parked_result
    {
        agent.parked_result = Some(super::task_result_to_domain(result, context)?);
    }
    Ok(row)
}

fn concluded(source: Option<domain::Concluded>) -> Option<wire::Concluded> {
    match source {
        Some(value) => Some(mapped::concluded_to_record(&value)),
        None => None,
    }
}
fn read_concluded(source: Option<wire::Concluded>) -> Option<domain::Concluded> {
    match source {
        Some(value) => Some(mapped::concluded_to_domain(value)),
        None => None,
    }
}

fn work_stamp(source: &domain::TaskRecord, limits: &wire::Limits) -> Result<Option<wire::WorkStamp>, wire::Problem> {
    if source.work == 0 {
        return Ok(None);
    }
    let mut counts = List::with_capacity(limits.work_stamp_counts);
    for count in &source.recipe_counts {
        if counts.push(mapped::recipe_count_to_record(count)).is_err() {
            return Err(wire::Problem { path: wire::paths::WORK_STAMP_COUNTS, reason: skein_codec::Reason::Bound });
        }
    }
    Ok(Some(wire::WorkStamp {
        work: source.work,
        recipe: source.recipe.clone(),
        counts,
        recipes: match source.kept_recipes.as_deref() {
            Some(recipes) => Some(wire::KeptWorkRecipes::Names(Box::new(mapped::work_recipes_to_record(recipes)))),
            None => None,
        },
    }))
}

fn restore_work(row: &mut domain::TaskRecord, stamp: Option<wire::WorkStamp>) {
    if let Some(stamp) = stamp {
        row.work = stamp.work;
        row.recipe = stamp.recipe;
        row.kept_recipes = match stamp.recipes {
            Some(wire::KeptWorkRecipes::Names(recipes)) => Some(Box::new(mapped::work_recipes_to_domain(*recipes))),
            None => None,
        };
        let mut counts = List::with_capacity(stamp.counts.len());
        for count in stamp.counts.into_boxed() {
            counts.push(mapped::recipe_count_to_domain(count)).expect("one count per stored count");
        }
        row.recipe_counts = counts.into_boxed();
    }
}

pub(super) fn encode_recipes(
    source: Option<&domain::Recipes>,
    limits: &wire::Limits,
) -> Result<Option<wire::Recipes>, wire::Problem> {
    match source {
        Some(source) => Ok(Some(mapped::recipes_to_record(source, &mut Context::new(limits, None))?)),
        None => Ok(None),
    }
}

pub(super) fn decode_recipes(
    source: Option<wire::Recipes>,
    limits: &wire::Limits,
) -> Result<Option<Box<domain::Recipes>>, wire::Problem> {
    match source {
        Some(source) => Ok(Some(Box::new(mapped::recipes_to_domain(source, &mut Context::new(limits, None))?))),
        None => Ok(None),
    }
}

fn write_timeline(
    value: Option<&domain::timeline::TimelineProgress>,
) -> Result<Option<wire::TimelineProgress>, wire::Problem> {
    match value {
        Some(value) => Ok(Some(mapped::timeline_progress_to_record(value)?)),
        None => Ok(None),
    }
}
fn read_timeline(value: Option<wire::TimelineProgress>) -> Option<domain::timeline::TimelineProgress> {
    match value {
        Some(value) => Some(mapped::timeline_progress_to_domain(value)),
        None => None,
    }
}
