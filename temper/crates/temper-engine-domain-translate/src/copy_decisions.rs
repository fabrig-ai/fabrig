//! Admit a copy chat's question decision and interpret its retained reply
//! (temper/docs/design/domain/copies/following.md, 4–5).
use jig_domain_contract::requests::Answering;
use jig_domain_core::{CallKey, CallPart, CardRefusal, CoreRecord, Record, Request, engine::store::Write};
use jig_domain_core_vocabulary::tasks;
use skein_lib::Queue;
use temper_engine_domain_forge::{self as forge, DecidedFeedback as Feedback};
use temper_protocol_reaches::Reach;

/// Check the exact open question and confirm that it comes from work this copy started.
pub fn chat_question<'a>(
    forge: &forge::Domain,
    chat: &tasks::RunContext,
    answering: &'a Answering,
) -> Result<(u64, &'a tasks::RunContext, forge::DecisionAnswer), forge::DecidedFeedback> {
    let question = answering.question;
    let (party, asker) = answerable_chat_question(forge, chat, question, answering.asker.as_deref())?;
    let head = forge.question_head(asker.task);
    Ok((party, asker, forge::DecisionAnswer { asker: asker.task, question, head }))
}

/// The eligibility shared by `answers` and the brief. Jig supplies an asker only for an open question.
pub fn answerable_chat_question<'a>(
    forge: &forge::Domain,
    chat: &tasks::RunContext,
    question: u64,
    asker: Option<&'a tasks::RunContext>,
) -> Result<(u64, &'a tasks::RunContext), Feedback> {
    let copy = forge.copy(chat.task).ok_or(Feedback::NotCopy)?;
    let tasks::Party::Person(party) = chat.requester else { return Err(Feedback::NotCopy) };
    if forge::copy_closed(&chat.phase, chat.in_grace) {
        return Err(Feedback::NotOpen(question));
    }
    let asker = asker.ok_or(Feedback::NotOpen(question))?;
    if !of_work(copy, asker) {
        return Err(Feedback::NotWork(question));
    }
    if forge.judged_question(chat.task, question) {
        return Err(Feedback::AlreadyJudged(question));
    }
    Ok((party, asker))
}

fn of_work(copy: &forge::CopyRecord, asker: &tasks::RunContext) -> bool {
    if copy.started(asker.task) {
        return true;
    }
    for ancestor in &asker.lineage {
        if copy.started(ancestor.task) {
            return true;
        }
    }
    false
}

/// The answer feedback paired with jig's retained part, if this call wrote one.
#[must_use]
pub fn answer_feedback(outputs: &Queue<Request>, key: CallKey, asker: u64, question: u64) -> Option<Feedback> {
    let part = written_part(outputs, key)?;
    let feedback = if let CallPart::Sent { .. } = part {
        Feedback::Answered { asker, question }
    } else if let CallPart::MessageRefused(problem) = part
        && let tasks::Refusal::QuestionAnswered { .. } = problem.why
    {
        Feedback::Meanwhile(question)
    } else {
        Feedback::NotSent(question)
    };
    Some(feedback)
}

/// The card feedback and, on success, the row the root must save with it.
#[must_use]
pub fn card_feedback(
    outputs: &Queue<Request>,
    key: CallKey,
    reach: Reach,
) -> Option<(Feedback, Option<forge::ChatCard>)> {
    let part = written_part(outputs, key)?;
    if let CallPart::Carded { asker, question, task } = part {
        let row = forge::ChatCard { chat: key.task, card: *task, asker: *asker, question: *question, reach };
        Some((Feedback::Carded { question: *question, task: *task }, Some(row)))
    } else if let CallPart::CardRefused { question, why } = part {
        Some((Feedback::Uncarded { question: *question, why: card_why(*why) }, None))
    } else {
        None
    }
}

fn card_why(why: CardRefusal) -> forge::CardWhy {
    use forge::CardWhy;
    match why {
        CardRefusal::NoPerson => CardWhy::NoPerson,
        CardRefusal::Closing => CardWhy::Closing,
        CardRefusal::Held => CardWhy::Held,
        CardRefusal::NotOpen => CardWhy::NotOpen,
        CardRefusal::NotHeld => CardWhy::NotHeld,
        CardRefusal::Linked { .. } => CardWhy::Linked,
        CardRefusal::Room => CardWhy::Room,
    }
}

fn written_part(outputs: &Queue<Request>, key: CallKey) -> Option<&CallPart> {
    for output in outputs {
        if let Request::Write(Write::Save(Record::Core(CoreRecord::Call(row)))) = output
            && row.key == key
        {
            return Some(&row.part);
        }
    }
    None
}
