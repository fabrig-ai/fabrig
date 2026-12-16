//! Pure borrowed durable-row heap measurement for root journal/load admission
//! (domain/tasks/README.md, section 2; domain/engine/decisions.md, sections 1.3 and 1.6).
//! Measures existing ownership without allocating or cloning; shape admission
//! remains with tasks and authority decisions remain with root policy checks.
use crate::{
    Authority, Contract, End, Ending, Holding, Last, Parameter, PersonProposalState, Phase, Proposal, ProposalAction,
    ProposalState, ResultFollowups, Spec, Stored, TaskRecord, TaskResult, Was,
};
use alloc::boxed::Box;
use core::mem::{size_of, size_of_val};

fn decision_llm_bytes(choice: &crate::DecidedLlm) -> Option<u64> {
    let mut total = bytes(size_of::<crate::DecidedLlm>())?
        .checked_add(decision_models_bytes(choice.main.as_ref(), choice.subagents.as_deref().unwrap_or_default())?)?;
    if let Some(later) = &choice.later {
        total = total
            .checked_add(decision_models_bytes(later.main.as_ref(), later.subagents.as_deref().unwrap_or_default())?)?;
    }
    Some(total)
}

fn decision_models_bytes(main: Option<&crate::DecidedModel>, subagents: &[crate::DecidedModel]) -> Option<u64> {
    let mut total = bytes(size_of_val(subagents))?;
    if let Some(main) = main {
        total = total.checked_add(bytes(main.model.len())?)?;
    }
    for subagent in subagents {
        total = total.checked_add(bytes(subagent.model.len())?)?;
    }
    Some(total)
}

fn activity_bytes(line: &crate::Line) -> Option<u64> {
    match line {
        crate::Line::Words { words, kind, .. } => bytes(words.len())?.checked_add(kind_bytes(kind)?),
        crate::Line::Heard(word) | crate::Line::Notified { word, .. } => word_bytes(word),
        crate::Line::Stood { words, .. } => bytes(words.len()),
        crate::Line::NowWritten { line, .. } => bytes(line.len()),
        crate::Line::Kept { pending, .. } => bytes(size_of_val(&**pending)),
        crate::Line::RunEnded { cut, .. } => Some(jig_domain_contract::ops::cut_bytes(cut)),
        crate::Line::Decided { llm, .. } => match llm {
            Some(choice) => decision_llm_bytes(choice),
            None => Some(0),
        },
        crate::Line::TalkOpened { .. }
        | crate::Line::TalkEnded { .. }
        | crate::Line::SessionEnded { .. }
        | crate::Line::Milestone { .. }
        | crate::Line::RunBegan { .. }
        | crate::Line::Turn { .. } => Some(0),
    }
}

/// Pure borrowed measurement for root journal/load byte admission: counts existing boxed records,
/// slice backing arrays and nested bytes, excluding the inline `Stored` slot. `Ledger` own no heap.
/// Returns `None` on sum overflow; allocates/copies nothing and admits neither shape nor authority.
/// Root separately counts inline slots and queues.
#[must_use]
pub fn stored_bytes(record: &Stored) -> Option<u64> {
    match record {
        Stored::Summary(row) => summary_bytes(row),
        Stored::PlacedHold(hold) => bytes(size_of::<crate::PlacedHold>())?
            .checked_add(bytes(hold.reason.len())?)?
            .checked_add(bytes(size_of_val(&*hold.exempt))?),
        Stored::Activity(row) => activity_bytes(&row.line),
        Stored::Timeline(row) => crate::timeline::owned(row),
        Stored::Hold(row) => held_bytes(&row.held.was, row.held.source.as_deref()),
        Stored::PersonProposal(row) | Stored::DecidedProposal(row) => {
            let action = match &row.action {
                crate::PersonAction::Settings { items, .. } => bytes(size_of_val(&**items))?,
                crate::PersonAction::Batch(batch) => batch_bytes(batch)?,
                crate::PersonAction::Amend { amendment, .. } => {
                    amendment_bytes(amendment)?.checked_add(bytes(size_of::<crate::Amendment>())?)?
                }
            };
            let mut total = bytes(size_of::<crate::PersonProposal>())?
                .checked_add(bytes(row.reason.len())?)?
                .checked_add(action)?;
            match &row.state {
                PersonProposalState::Rejected { reason, .. } => {
                    total = total.checked_add(bytes(reason.len())?)?;
                }
                PersonProposalState::Pending { .. }
                | PersonProposalState::Accepted { .. }
                | PersonProposalState::SettingsAccepted { .. }
                | PersonProposalState::Withdrawn { .. } => {}
            }
            Some(total)
        }
        Stored::History(row) => {
            let mut total = bytes(row.reason.len())?;
            if let Some(proposal) = &row.proposal {
                total = total.checked_add(proposal_bytes(proposal)?)?;
            }
            if let Some(amendment) = &row.amendment {
                total = total
                    .checked_add(bytes(size_of::<crate::AmendmentHistory>())?)?
                    .checked_add(settings_bytes(&amendment.before)?)?
                    .checked_add(settings_bytes(&amendment.after)?)?;
            }
            Some(total)
        }
        Stored::Live(task) | Stored::Ended(task) => task_bytes(task),
        Stored::Work(row) => bytes(size_of::<crate::WorkRecord>())?
            .checked_add(bytes(row.start.len())?)?
            .checked_add(recipes_bytes(Some(&row.recipes))?),
        Stored::LiveCold { spec, contract, authority, instructions, .. } => {
            let mut total = bytes(size_of::<Spec>())?
                .checked_add(spec_bytes(spec)?)?
                .checked_add(contract_bytes(contract)?)?
                .checked_add(authority_bytes(authority)?)?;
            if let Some(instructions) = instructions {
                total = total.checked_add(bytes(instructions.len())?)?;
            }
            Some(total)
        }
        Stored::Attempt(row) => run_sources_bytes(row.sources.as_ref()),
        Stored::Retention(_)
        | Stored::Result(_)
        | Stored::EndedByParty(_)
        | Stored::EndedByProject(_)
        | Stored::EndedWorkByProject(_)
        | Stored::EndedTrackedByProject(_)
        | Stored::EndedDelegate(_)
        | Stored::Delegate(_)
        | Stored::Update(_)
        | Stored::Stub(_)
        | Stored::Ledger(_)
        | Stored::ClosedLedger(_) => Some(0),
        Stored::Writer(slot) => {
            let mut total = bytes(size_of_val(&*slot.resource.path))?;
            for segment in &slot.resource.path {
                total = total.checked_add(bytes(segment.len())?)?;
            }
            Some(total)
        }
        Stored::Pool(row) => {
            let mut total = bytes(size_of_val(&*row.pool.path))?;
            for segment in &row.pool.path {
                total = total.checked_add(bytes(segment.len())?)?;
            }
            Some(total)
        }
    }
}

/// Borrowed heap bytes retained by one fenced terminal proof.
#[must_use]
pub fn terminal_bytes(end: &End) -> Option<u64> {
    match end {
        End::Finished { result, .. } => result_bytes(result),
        End::FinishedWithFollowups { result, followups } => {
            let result = result_bytes(result)?;
            let followups = match followups {
                ResultFollowups::Delegates(batch) => batch_bytes(batch)?,
                ResultFollowups::Proposal(proposal) => proposal_bytes(proposal)?,
            };
            result.checked_add(followups)
        }
        End::FailedWithReason { reason, .. } | End::RefusedWithReason { reason } => bytes(reason.len()),
        End::Exceeded(_) | End::Parked | End::Failed(_) | End::Refused | End::Suspended(_) | End::Recheck => Some(0),
    }
}

/// Bytes one batch's task records and owned fields hold in all, including recurring templates
/// (domain/tasks/README.md, sections 4 and 6). Returns `None` on overflow.
#[must_use]
pub fn batch_bytes(batch: &[crate::New]) -> Option<u64> {
    let mut total = bytes(size_of_val(batch))?;
    for member in batch {
        total = total
            .checked_add(spec_bytes(&member.spec)?)?
            .checked_add(authority_bytes(&member.authority)?)?
            .checked_add(contract_bytes(&member.contract)?)?
            .checked_add(bytes(size_of_val(&*member.dependencies))?)?
            .checked_add(holdings_bytes(&member.holdings)?)?
            .checked_add(llm_bytes(member.llm.as_ref())?)?
            .checked_add(charter_ref_bytes(member.charter.as_ref())?)?
            .checked_add(bytes(member.recipe.as_deref().unwrap_or_default().len())?)?
            .checked_add(bytes(size_of_val(member.symbols.as_ref()))?)?
            .checked_add(recipes_bytes(member.recipes.as_deref())?)?;
        if let Some(template) = &member.recurring {
            total = total
                .checked_add(bytes(size_of::<crate::RecurringTemplate>())?)?
                .checked_add(batch_bytes(&template.batch)?)?;
        }
    }
    Some(total)
}

/// The sub-agents' array an LLM choice owns.
fn llm_bytes(llm: Option<&crate::LlmChoice>) -> Option<u64> {
    match llm {
        Some(choice) => {
            let first = bytes(size_of_val(choice.subagents.as_deref().unwrap_or_default()))?;
            match &choice.later {
                Some(later) => first.checked_add(bytes(size_of_val(later.subagents.as_deref().unwrap_or_default()))?),
                None => Some(first),
            }
        }
        None => Some(0),
    }
}

fn charter_ref_bytes(reference: Option<&crate::CharterRef>) -> Option<u64> {
    match reference {
        Some(reference) => reference.owned_bytes(),
        None => Some(0),
    }
}

fn bytes(length: usize) -> Option<u64> {
    u64::try_from(length).ok()
}

fn holdings_bytes(holdings: &[Holding]) -> Option<u64> {
    let mut total = bytes(size_of_val(holdings))?;
    for holding in holdings {
        let path = match holding {
            Holding::Write { resource, idle_bound, .. } => {
                if let Some(bound) = idle_bound {
                    total = total.checked_add(bytes(bound.words.len())?)?;
                }
                &resource.path
            }
            Holding::Slot { pool, .. } => &pool.path,
        };
        total = total.checked_add(bytes(size_of_val(&**path))?)?;
        for segment in path {
            total = total.checked_add(bytes(segment.len())?)?;
        }
    }
    Some(total)
}

fn spec_bytes(spec: &Spec) -> Option<u64> {
    let mut total = bytes(spec.words.len())?
        .checked_add(bytes(size_of_val(&*spec.parameters))?)?
        .checked_add(bytes(size_of_val(&*spec.inputs))?)?;
    if let Some(job) = &spec.job {
        total = total.checked_add(bytes(size_of::<crate::JobSpec>())?)?.checked_add(bytes(job.bytes.len())?)?;
    }
    for parameter in &spec.parameters {
        match parameter {
            Parameter::Bytes { value, .. } => total = total.checked_add(bytes(value.len())?)?,
            Parameter::Number { .. } | Parameter::Resource { .. } => {}
        }
    }
    Some(total)
}

fn authority_bytes(authority: &Authority) -> Option<u64> {
    let mut total = bytes(size_of_val(&*authority.grants))?
        .checked_add(bytes(size_of_val(&*authority.note_resources))?)?
        .checked_add(bytes(size_of_val(&*authority.delegation.kinds))?)?;
    for grant in &authority.grants {
        total = total.checked_add(bytes(size_of_val(&*grant.pattern.segments))?)?;
        for segment in &grant.pattern.segments {
            total = total.checked_add(bytes(segment.len())?)?;
        }
        match &grant.pattern.last {
            Last::Exact(word) | Last::Open(word) => total = total.checked_add(bytes(word.len())?)?,
        }
    }
    for scope in &authority.note_resources {
        total = total.checked_add(bytes(size_of_val(&*scope.pattern.segments))?)?;
        for segment in &scope.pattern.segments {
            total = total.checked_add(bytes(segment.len())?)?;
        }
        match &scope.pattern.last {
            Last::Exact(word) | Last::Open(word) => total = total.checked_add(bytes(word.len())?)?,
        }
    }
    Some(total)
}

fn contract_bytes(contract: &Contract) -> Option<u64> {
    match contract {
        Contract::Approval { state, part } => {
            let mut total = bytes(state.len())?;
            match &part.key {
                crate::PartKey::Number(_) => {}
                crate::PartKey::Path(segments) => {
                    total = total.checked_add(skein_lib::List::<Box<[u8]>>::price(segments.capacity())?)?;
                    for segment in segments {
                        total = total.checked_add(bytes(segment.len())?)?;
                    }
                }
            }
            Some(total)
        }
        Contract::Verdict { choices } | Contract::Change { choices, .. } => {
            let mut total = bytes(size_of_val(&**choices))?;
            for choice in choices {
                total = total.checked_add(bytes(size_of_val(&*choice.fields))?)?;
                for field in &choice.fields {
                    total = total.checked_add(bytes(field.name.len())?)?;
                }
            }
            Some(total)
        }
        Contract::Job { .. } | Contract::Report { .. } => Some(0),
    }
}

fn kind_bytes(kind: &crate::MessageKind) -> Option<u64> {
    match kind.result() {
        Some(crate::ResultKind::Verdict { fields, .. }) => {
            bytes(crate::verdict::fields_bytes(fields)?)?.checked_add(bytes(size_of_val(&**fields))?)
        }
        Some(crate::ResultKind::Approved { state, .. }) => bytes(state.len()),
        Some(
            crate::ResultKind::Report { .. }
            | crate::ResultKind::Job
            | crate::ResultKind::NoChange { .. }
            | crate::ResultKind::Change { .. }
            | crate::ResultKind::Failed
            | crate::ResultKind::Cancelled,
        )
        | None => Some(0),
    }
}

fn word_bytes(word: &crate::Word) -> Option<u64> {
    let payload = bytes(crate::word_payload_bytes(word)?)?.checked_add(bytes(word.raised().len())?)?;
    match word.kind.result() {
        Some(crate::ResultKind::Verdict { fields, .. }) => payload.checked_add(bytes(size_of_val(&**fields))?),
        Some(
            crate::ResultKind::Approved { .. }
            | crate::ResultKind::Report { .. }
            | crate::ResultKind::Job
            | crate::ResultKind::NoChange { .. }
            | crate::ResultKind::Change { .. }
            | crate::ResultKind::Failed
            | crate::ResultKind::Cancelled,
        )
        | None => Some(payload),
    }
}

fn result_bytes(result: &TaskResult) -> Option<u64> {
    let words = match result {
        TaskResult::Job { bytes: value } => bytes(value.len()),
        TaskResult::Report { words, .. } | TaskResult::NoChange { words, .. } => bytes(words.len()),
        TaskResult::Change { title, words, .. } => bytes(size_of::<crate::ChangeTitle>())?
            .checked_add(bytes(title.words.len())?)?
            .checked_add(bytes(words.len())?),
        TaskResult::Verdict { fields, words, .. } => bytes(words.len())?
            .checked_add(bytes(crate::verdict::fields_bytes(fields)?)?)?
            .checked_add(bytes(size_of_val(&**fields))?),
        TaskResult::Approved { state, words } => bytes(state.len())?.checked_add(match words {
            Some(words) => bytes(words.len())?,
            None => 0,
        }),
        TaskResult::Failure { reason } => bytes(reason.len()),
    }?;
    words.checked_add(bytes(result.raised().len())?)
}

fn ending_bytes(ending: &Ending) -> Option<u64> {
    match ending {
        Ending::Done(result) => result_bytes(result),
        Ending::Failed { reason } => bytes(reason.len()),
        Ending::Cancelled { reason, result, .. } => {
            let reason = bytes(reason.len())?;
            match result {
                Some(result) => reason.checked_add(result_bytes(result)?),
                None => Some(reason),
            }
        }
    }
}

/// Largest deep phase footprint admitted by stored task fits and accounting
/// (jig/docs/design/domain/engine/restart.md). Includes a cancellation's partial
/// result and a held closing phase's source, but excludes the inline phase slot.
#[must_use]
pub fn phase_bound(limits: &crate::Limits) -> Option<u64> {
    let words = u64::from(limits.result_bytes);
    let change = words.checked_mul(2)?.checked_add(bytes(size_of::<crate::ChangeTitle>())?)?;
    let verdict = words.checked_add(
        u64::from(limits.result_bytes.min(crate::VERDICT_FIELDS))
            .checked_mul(bytes(size_of::<crate::ResultField>())?)?,
    )?;
    let ending = words.checked_add(words)?.checked_add(change.max(verdict))?;
    let resource = u64::from(limits.hold_bytes)
        .checked_add(u64::from(limits.hold_segments).checked_mul(bytes(size_of::<Box<[u8]>>())?)?)?;
    let circle = u64::from(limits.circle).checked_mul(bytes(size_of::<u64>())?)?;
    let source = u64::from(crate::REASON_BYTES).max(u64::from(crate::HOLD_ACCOUNT_BYTES)).max(resource).max(circle);
    ending.checked_add(bytes(size_of::<crate::HoldSource>())?)?.checked_add(source)
}

/// Deep owned bytes of a task phase, excluding its inline slot.
#[must_use]
pub fn phase_bytes(phase: &Phase) -> Option<u64> {
    match phase {
        Phase::Closing(closing) => ending_bytes(&closing.ending),
        Phase::Ended(ending) => ending_bytes(ending),
        Phase::Held { was, source, .. } => held_bytes(was, source.as_deref()),
        Phase::Waiting | Phase::Active(_) => Some(0),
    }
}

fn held_bytes(was: &Was, source: Option<&crate::HoldSource>) -> Option<u64> {
    let mut total = match was {
        Was::Closing(closing) => ending_bytes(&closing.ending)?,
        Was::Waiting | Was::Active(_) => 0,
    };
    if let Some(source) = source {
        total = total.checked_add(bytes(size_of::<crate::HoldSource>())?)?;
        match source {
            crate::HoldSource::Resource(name) => {
                total = total.checked_add(bytes(size_of_val(&*name.path))?)?;
                for segment in &name.path {
                    total = total.checked_add(bytes(segment.len())?)?;
                }
            }
            crate::HoldSource::Effect { .. } => {}
            crate::HoldSource::Preparation { words }
            | crate::HoldSource::Account { words, .. }
            | crate::HoldSource::Wait { words } => {
                total = total.checked_add(bytes(words.len())?)?;
            }
            crate::HoldSource::Circle(circle) => {
                total = total.checked_add(bytes(size_of_val(&*circle.tasks))?)?;
            }
        }
    }
    Some(total)
}

fn proposal_bytes(proposal: &Proposal) -> Option<u64> {
    let mut total = bytes(size_of::<Proposal>())?.checked_add(bytes(proposal.reason.len())?)?;
    match &proposal.state {
        ProposalState::Rejected { reason, .. } => {
            total = total.checked_add(bytes(reason.len())?)?;
        }
        ProposalState::Pending { .. } | ProposalState::Accepted { .. } | ProposalState::Withdrawn => {}
    }
    match &proposal.action {
        ProposalAction::Settings { items, projects, .. } => {
            total = total
                .checked_add(bytes(size_of_val(items.as_ref()))?)?
                .checked_add(bytes(size_of_val(projects.as_ref()))?)?;
        }
        ProposalAction::Batch(batch) => {
            total = total.checked_add(batch_bytes(batch)?)?;
        }
        ProposalAction::Amend { amendment, .. } => {
            total = total.checked_add(amendment_bytes(amendment)?)?;
        }
        ProposalAction::Effect { authority, .. }
        | ProposalAction::ProcedureEffect { authority, .. }
        | ProposalAction::Widen { authority, .. } => {
            total = total.checked_add(authority_bytes(authority)?)?;
        }
        ProposalAction::Release { .. } | ProposalAction::ReleasePlaced { .. } => {}
    }
    Some(total)
}

fn run_sources_bytes(sources: Option<&crate::RunSources>) -> Option<u64> {
    let Some(sources) = sources else { return Some(0) };
    let mut total = bytes(sources.build.len())?.checked_add(bytes(sources.source.len())?)?;
    if let Some(guides) = &sources.guides {
        total = total.checked_add(bytes(size_of_val(&**guides))?)?;
        for guide in guides {
            total = total
                .checked_add(bytes(guide.workspace.len())?)?
                .checked_add(bytes(guide.commit.len())?)?
                .checked_add(bytes(guide.path.len())?)?;
        }
    }
    Some(total)
}

/// Borrowed complete heap footprint of one task record, including its boxed carrier.
#[must_use]
pub fn task_bytes(task: &TaskRecord) -> Option<u64> {
    let mut inbox_bytes = bytes(size_of_val(&*task.inbox))?.checked_add(bytes(size_of_val(task.refused()))?)?;
    inbox_bytes = inbox_bytes.checked_add(bytes(size_of_val(task.unrecorded()))?)?;
    for word in &task.inbox {
        inbox_bytes = inbox_bytes.checked_add(word_bytes(word)?)?;
    }
    for message in task.unrecorded() {
        inbox_bytes = inbox_bytes.checked_add(word_bytes(&message.word)?)?;
        if let Some(deferral) = &message.state.deferral {
            inbox_bytes = inbox_bytes.checked_add(bytes(deferral.words.len())?)?;
        }
    }
    let mut saved_bytes = bytes(size_of_val(task.saved()))?;
    for resource in task.saved() {
        saved_bytes = saved_bytes.checked_add(bytes(size_of_val(&*resource.path))?)?;
        for segment in &resource.path {
            saved_bytes = saved_bytes.checked_add(bytes(segment.len())?)?;
        }
    }
    // The inline record includes Spec::asks and the durable asked_requester latch.
    bytes(size_of::<TaskRecord>())?
        .checked_add(task_work_bytes(task)?)?
        .checked_add(match &task.timeline {
            Some(timeline) => timeline.owned()?,
            None => 0,
        })?
        .checked_add(charter_ref_bytes(task.scope())?)?
        .checked_add(match task.open_attempt() {
            Some(open) => run_sources_bytes(open.sources.as_ref())?,
            None => 0,
        })?
        .checked_add(match task.retry_notice() {
            Some(crate::RetryNotice::Failed { reason, .. } | crate::RetryNotice::Refused { reason, .. }) => {
                match reason {
                    Some(reason) => bytes(reason.len())?,
                    None => 0,
                }
            }
            None => 0,
        })?
        .checked_add(match &task.grace {
            Some(grace) => bytes(grace.reason.len())?,
            None => 0,
        })?
        .checked_add(match &task.recurring() {
            Some(state) => {
                let mut total = bytes(size_of::<crate::RecurringState>())?
                    .checked_add(bytes(size_of_val(&*state.template.batch))?)?
                    .checked_add(bytes(size_of_val(&*state.last_batch))?)?;
                for member in &state.template.batch {
                    total = total
                        .checked_add(spec_bytes(&member.spec)?)?
                        .checked_add(authority_bytes(&member.authority)?)?
                        .checked_add(contract_bytes(&member.contract)?)?
                        .checked_add(bytes(size_of_val(&*member.dependencies))?)?
                        .checked_add(holdings_bytes(&member.holdings)?)?
                        .checked_add(llm_bytes(member.llm.as_ref())?)?;
                }
                total
            }
            None => 0,
        })?
        .checked_add(spec_bytes(&task.spec)?)?
        .checked_add(match task.instructions() {
            Some(instructions) => bytes(instructions.len())?,
            None => 0,
        })?
        .checked_add(llm_bytes(task.llm())?)?
        .checked_add(bytes(size_of_val(task.effort_names().unwrap_or_default()))?)?
        .checked_add(authority_bytes(&task.authority)?)?
        .checked_add(contract_bytes(&task.contract)?)?
        .checked_add(phase_bytes(&task.phase)?)?
        .checked_add(match task.parked_result() {
            Some(result) => result_bytes(result)?,
            None => 0,
        })?
        .checked_add(match &task.escalation {
            crate::Escalation::Rejected { reason, .. } => bytes(reason.len())?,
            crate::Escalation::Unheld { .. }
            | crate::Escalation::Routing { .. }
            | crate::Escalation::Waiting { .. } => 0,
        })?
        .checked_add(match &task.proposal {
            Some(proposal) => proposal_bytes(proposal)?,
            None => 0,
        })?
        .checked_add(bytes(size_of_val(&*task.dependencies))?)?
        .checked_add(bytes(size_of_val(&*task.added))?)?
        .checked_add(holdings_bytes(&task.holdings)?)?
        .checked_add(bytes(size_of_val(&*task.delegates))?)?
        .checked_add(bytes(size_of_val(task.result_followups()))?)?
        .checked_add(bytes(size_of_val(&*task.references))?)?
        .checked_add(bytes(size_of_val(&*task.questions))?)?
        .checked_add(bytes(size_of_val(&*task.subscriptions))?)?
        .checked_add(bytes(size_of_val(&*task.waiting_on))?)?
        .checked_add(bytes(size_of_val(task.replies()))?)?
        .checked_add(bytes(size_of_val(&*task.question_lines))?)?
        .checked_add(bytes(size_of_val(&*task.notice_credits))?)?
        .checked_add(bytes(size_of_val(&*task.proposal_rows))?)?
        .checked_add(inbox_bytes)?
        .checked_add(saved_bytes)
}

fn settings_bytes(value: &crate::Settings) -> Option<u64> {
    spec_bytes(&value.spec)?
        .checked_add(match &value.instructions {
            Some(instructions) => bytes(instructions.len())?,
            None => 0,
        })?
        .checked_add(authority_bytes(&value.authority)?)?
        .checked_add(bytes(size_of_val(&*value.dependencies))?)?
        .checked_add(llm_bytes(value.llm.as_ref())?)?
        .checked_add(bytes(size_of_val(value.effort_names.as_deref().unwrap_or_default()))?)
}

fn amendment_bytes(amendment: &crate::Amendment) -> Option<u64> {
    let mut total = bytes(amendment.reason.len())?;
    if let Some(instructions) = &amendment.instructions {
        total = total.checked_add(bytes(instructions.len())?)?;
    }
    if let Some(spec) = &amendment.spec {
        total = total.checked_add(spec_bytes(spec)?)?;
    }
    if let Some(authority) = &amendment.authority {
        total = total.checked_add(authority_bytes(authority)?)?;
    }
    if let Some(dependencies) = &amendment.dependencies {
        total = total.checked_add(bytes(size_of_val(&**dependencies))?)?;
    }
    total = total.checked_add(llm_bytes(amendment.llm.as_ref())?)?;
    Some(total)
}

fn recipe_parameters(parameters: &[Parameter]) -> Option<u64> {
    let mut bytes_owned = bytes(size_of_val(parameters))?;
    for parameter in parameters {
        match parameter {
            Parameter::Bytes { value, .. } => bytes_owned = bytes_owned.checked_add(bytes(value.len())?)?,
            Parameter::Number { .. } | Parameter::Resource { .. } => {}
        }
    }
    Some(bytes_owned)
}

/// The boxed summary and the bytes it owns, whether stored alone or joined to an index row.
#[must_use]
pub fn summary_bytes(row: &crate::TaskSummary) -> Option<u64> {
    let words = match &row.result {
        Some(result) => bytes(result.words.len())?,
        None => 0,
    };
    bytes(size_of::<crate::TaskSummary>())?
        .checked_add(bytes(row.first_line.len())?)?
        .checked_add(bytes(row.reason.len())?)?
        .checked_add(words)?
        .checked_add(bytes(row.name.as_deref().unwrap_or_default().len())?)?
        .checked_add(bytes(row.recipe.as_deref().unwrap_or_default().len())?)?
        .checked_add(match &row.kept_recipes {
            Some(kept) => work_recipe_bytes(kept)?,
            None => 0,
        })
}

fn task_work_bytes(task: &TaskRecord) -> Option<u64> {
    let mut total = bytes(task.recipe.as_deref().unwrap_or_default().len())?
        .checked_add(bytes(size_of_val(task.recipe_counts.as_ref()))?)?;
    for count in &task.recipe_counts {
        total = total.checked_add(bytes(count.recipe.len())?)?;
    }
    if let Some(kept) = task.kept_recipes.as_deref() {
        total = total.checked_add(bytes(size_of::<crate::WorkRecipes>())?)?.checked_add(work_recipe_bytes(kept)?)?;
    }
    Some(total)
}

fn work_recipe_bytes(names: &crate::WorkRecipes) -> Option<u64> {
    bytes(names.name.len())?.checked_add(bytes(names.source.len())?)?.checked_add(bytes(names.shown.len())?)
}

fn recipes_bytes(recipes: Option<&crate::Recipes>) -> Option<u64> {
    let Some(recipes) = recipes else { return Some(0) };
    let mut owned = bytes(size_of::<crate::Recipes>())?
        .checked_add(bytes(size_of_val(recipes.recipes.as_ref()))?)?
        .checked_add(bytes(recipes.name.len())?)?
        .checked_add(bytes(recipes.shown.len())?)?
        .checked_add(bytes(recipes.source.len())?)?
        .checked_add(recipe_parameters(&recipes.parameters)?)?;
    if let Some(origin) = &recipes.origin {
        owned = owned.checked_add(bytes(origin.title.len())?)?;
    }
    for recipe in &recipes.recipes {
        owned = owned
            .checked_add(bytes(recipe.name.len())?)?
            .checked_add(bytes(size_of_val(recipe.delegates.as_ref()))?)?
            .checked_add(bytes(recipe.gathers.as_deref().unwrap_or_default().len())?)?
            .checked_add(bytes(size_of_val(recipe.kinds.as_ref()))?)?
            .checked_add(recipe_parameters(&recipe.parameters)?)?
            .checked_add(contract_bytes(&recipe.template.contract)?)?
            .checked_add(llm_bytes(recipe.template.llm.as_ref())?)?
            .checked_add(bytes(size_of_val(recipe.template.resources.as_ref()))?)?;
        if let crate::RecipeExecutor::Agent(crate::RecipeCharter::Project(name)) = &recipe.template.executor {
            owned = owned.checked_add(bytes(name.len())?)?;
        }
        for edge in &recipe.delegates {
            owned = owned.checked_add(bytes(edge.recipe.len())?)?;
        }
    }
    Some(owned)
}
