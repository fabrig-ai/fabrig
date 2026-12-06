//! The words a run reads of a relayed message (domain/hosts/README.md, 7).
use alloc::boxed::Box;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Decimal, Writer};

/// Render one message with its label, verdict code and any decision revision.
#[must_use]
pub fn words(word: &tasks::Word) -> Box<[u8]> {
    if let Some(passed) = word.passed {
        let sender = Decimal::of(source_number(word.from));
        let addressed = Decimal::of(passed.task);
        let label: &[u8] =
            if word.kind == tasks::MessageKind::Question { b"Question from task " } else { b"Words from task " };
        return joined(&[label, sender.as_bytes(), b" (passed from task ", addressed.as_bytes(), b"):\n", &word.words]);
    }
    let (label, number) = match word.kind {
        tasks::MessageKind::Result(tasks::ResultKind::Verdict { code, .. }) => {
            return verdict_words(word, code);
        }
        tasks::MessageKind::Result(_) => (b"Result from task ".as_slice(), source_number(word.from)),
        tasks::MessageKind::SettingsDecision { proposal, outcome } => return settings(proposal, outcome, &word.words),
        tasks::MessageKind::ProposalDecision { proposal, accepted } => {
            (if accepted { b"Proposal accepted ".as_slice() } else { b"Proposal rejected ".as_slice() }, proposal)
        }
        tasks::MessageKind::PersonStalled { task } => (b"Person task past its waiting deadline ".as_slice(), task),
        tasks::MessageKind::EffectNotMade { entry } => (b"Effect not made ".as_slice(), entry),
        tasks::MessageKind::Escalation { task, revision } => {
            return held(b"Escalation: task ", task, revision, &word.words);
        }
        tasks::MessageKind::Notice { target, state, .. } => match state {
            tasks::NoticeState::Held { revision } => return held(b"Task ", target, revision, &word.words),
            tasks::NoticeState::Unreadable => {
                return joined(&[
                    b"The watch on task ",
                    Decimal::of(target).as_bytes(),
                    b" ended because your tree's requester no longer reads it.",
                ]);
            }
            tasks::NoticeState::Done | tasks::NoticeState::Failed | tasks::NoticeState::Cancelled => {
                return word.words.clone();
            }
        },
        tasks::MessageKind::Cadence { turn } => return joined(&[b"Cadence turn: ", &turn.utc_second()]),
        tasks::MessageKind::PassedQuestion { question } => {
            let from = Decimal::of(source_number(word.from));
            let question = Decimal::of(question);
            return skein_lib::bytes::concat(&[
                b"Passed-up question ",
                question.as_bytes(),
                b"; answer with message target=",
                from.as_bytes(),
                b", form=answer, question=",
                question.as_bytes(),
                b":\n",
                &word.words,
            ]);
        }
        tasks::MessageKind::PassedAnswer { question } => (b"Answer to question ".as_slice(), question),
        tasks::MessageKind::QuestionAnswered { question } => {
            (b"Your person answered question in their inbox ".as_slice(), question)
        }
        tasks::MessageKind::QuestionEnded { question } => (b"Question ended unanswered ".as_slice(), question),
        tasks::MessageKind::DeferralMet { .. }
        | tasks::MessageKind::Holding
        | tasks::MessageKind::HoldingReminder
        | tasks::MessageKind::HoldingMet
        | tasks::MessageKind::QuestionReminder { .. }
        | tasks::MessageKind::NothingAwaited
        | tasks::MessageKind::QuestionOwed
        | tasks::MessageKind::Words
        | tasks::MessageKind::Question
        | tasks::MessageKind::Answer { .. }
        | tasks::MessageKind::News { .. }
        | tasks::MessageKind::Timer { .. }
        | tasks::MessageKind::Met { .. }
        | tasks::MessageKind::FinishRequested { .. }
        | tasks::MessageKind::Amendment { .. }
        | tasks::MessageKind::Proposal { .. } => return word.words.clone(),
    };
    numbered_words(label, number, &word.words)
}

fn numbered_words(label: &[u8], number: u64, words: &[u8]) -> Box<[u8]> {
    let number = Decimal::of(number);
    let bytes = label.len().checked_add(number.as_bytes().len()).expect("bounded message label");
    let bytes = bytes.checked_add(2).expect("bounded message separator");
    let bytes = bytes.checked_add(words.len()).expect("bounded message envelope");
    let mut writer = Writer::new(bytes);
    writer.put(label).expect("measured label");
    writer.put(number.as_bytes()).expect("measured source");
    writer.put(b":\n").expect("measured separator");
    writer.put(words).expect("measured words");
    writer.finish()
}

fn source_number(from: tasks::Party) -> u64 {
    match from {
        tasks::Party::Task(task) => task,
        tasks::Party::Person(person) => person,
        tasks::Party::Deployment { .. } => 0,
    }
}

fn verdict_words(word: &tasks::Word, code: u32) -> Box<[u8]> {
    let source = Decimal::of(source_number(word.from));
    let code = Decimal::of(u64::from(code));
    let separator = if word.words.is_empty() { b"".as_slice() } else { b":\n".as_slice() };
    joined(&[b"Result from task ", source.as_bytes(), b":\nverdict ", code.as_bytes(), separator, &word.words])
}

fn joined(parts: &[&[u8]]) -> Box<[u8]> {
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len()).expect("bounded message parts");
    }
    let mut writer = Writer::new(length);
    for part in parts {
        writer.put(part).expect("measured message parts");
    }
    writer.finish()
}

fn held(label: &[u8], task: u64, revision: u64, words: &[u8]) -> Box<[u8]> {
    let task = Decimal::of(task);
    let revision = Decimal::of(revision);
    let parts = [label, task.as_bytes(), b" is held at hold revision ", revision.as_bytes(), b":\n", words];
    joined(&parts)
}

fn settings(proposal: u64, outcome: tasks::SettingsOutcome, words: &[u8]) -> Box<[u8]> {
    let proposal = Decimal::of(proposal);
    let (label, revision) = match outcome {
        tasks::SettingsOutcome::Accepted { revision } => (b" accepted at revision ".as_slice(), Some(revision)),
        tasks::SettingsOutcome::Rejected => (b" rejected".as_slice(), None),
        tasks::SettingsOutcome::Stale { newest } => (b" withdrawn as stale; newest ".as_slice(), Some(newest)),
    };
    let revision = match revision {
        Some(n) => Decimal::of(u64::from(n)),
        None => Decimal::of(0),
    };
    let revision = if outcome == tasks::SettingsOutcome::Rejected { b"".as_slice() } else { revision.as_bytes() };
    let parts = [b"Settings proposal ".as_slice(), proposal.as_bytes(), label, revision, b":\n", words];
    joined(&parts)
}
