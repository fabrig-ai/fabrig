//! Task facts joined onto `decided` (temper/docs/design/client/forge/records.md, 6).
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core_vocabulary::tasks;
use temper_engine_domain_forge as forge;

/// Reuse an earlier row's deciding-task read, even when it yielded no facts.
#[must_use]
pub fn reuse_facts(rows: &mut [forge::DecisionView], index: usize, task: u64) -> bool {
    let mut loaded = None;
    for prior in rows.iter().take(index) {
        if prior.task == task {
            loaded = Some(prior.facts.clone());
            break;
        }
    }
    let Some(facts) = loaded else { return false };
    rows.get_mut(index).expect("the current row").facts = facts;
    true
}

/// Reuse a goal's deciding-task read first, then an earlier row's goal read.
/// A read that yielded no title still counts as a read.
#[must_use]
pub fn reuse_goal_title(rows: &mut [forge::DecisionView], index: usize, goal: u64) -> bool {
    for named in rows.iter() {
        if named.task == goal {
            let mut title = None;
            if let Some(facts) = &named.facts {
                title = Some(facts.title.clone());
            }
            rows.get_mut(index).expect("the current row").goal_title = title;
            return true;
        }
    }
    for prior in rows.iter().take(index) {
        if prior.goal == Some(goal) {
            let title = prior.goal_title.clone();
            rows.get_mut(index).expect("the current row").goal_title = title;
            return true;
        }
    }
    false
}

#[must_use]
pub fn take(
    project: u32,
    task: u64,
    answer: core::reads::Answer,
    facts: Option<&core::reads::ApplicationFacts>,
) -> Option<forge::DecidedTask> {
    use core::{
        documents::Document,
        reads::{Answer, ApplicationFacts, EndedValue},
    };
    let (row, ended) = if let Answer::Document(document) = answer {
        let Document::Task(row) = *document else { return None };
        (row, None)
    } else if let Answer::Ended(ended) = answer {
        let EndedValue::Task { document, result } = ended.value else { return None };
        let done = match result.ending {
            jig_domain_contract::parts::Ending::Done(_) => true,
            jig_domain_contract::parts::Ending::Failed(_) | jig_domain_contract::parts::Ending::Cancelled { .. } => {
                false
            }
        };
        (document, Some(forge::DecidedEnd { at: ended.at?, done }))
    } else {
        return None;
    };
    if row.project != project || row.chip.number != task {
        return None;
    }
    let mut milestone = None;
    if let Some(ApplicationFacts::Task(facts)) = facts {
        for parent in &facts.requester_chain {
            if tasks::gathering::executor(parent.executor) {
                milestone = Some(forge::ChangeFrom { task: parent.number, title: title(&parent.title.bytes) });
            }
        }
    }
    Some(forge::DecidedTask { title: title(&row.chip.title.bytes), milestone, ended })
}

fn title(words: &[u8]) -> Box<[u8]> {
    skein_lib::bytes::copy_of(skein_lib::bytes::utf8_prefix(words, 256))
}
