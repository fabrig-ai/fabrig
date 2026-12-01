//! Decide whose question a copy chat may answer (temper/docs/design/domain/copies/following.md, 4).
use jig_domain_contract::requests::Answering;
use jig_domain_core_vocabulary::tasks;
use temper_engine_domain_forge as forge;

/// Check the exact open question and confirm that it comes from work this copy started.
pub fn chat_question<'a>(
    forge: &forge::Domain,
    chat: &tasks::RunContext,
    answering: &'a Answering,
) -> Result<(u64, &'a tasks::RunContext, forge::DecisionAnswer), forge::DecidedFeedback> {
    use forge::DecidedFeedback as Feedback;
    let copy = forge.copy(chat.task).ok_or(Feedback::NotCopy)?;
    let tasks::Party::Person(party) = chat.requester else { return Err(Feedback::NotCopy) };
    let question = answering.question;
    if forge::copy_closed(&chat.phase, chat.in_grace) {
        return Err(Feedback::NotOpen(question));
    }
    let asker = answering.asker.as_deref().ok_or(Feedback::NotOpen(question))?;
    if !of_work(copy, asker) {
        return Err(Feedback::NotWork(question));
    }
    if forge.judged_question(chat.project, chat.task, question) {
        return Err(Feedback::AlreadyJudged(question));
    }
    let head = forge.question_head(asker.task);
    Ok((party, asker, forge::DecisionAnswer { asker: asker.task, question, head }))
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
