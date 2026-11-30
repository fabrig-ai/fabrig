//! Task facts joined onto `decided` (temper/docs/design/client/forge/records.md, 6).
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core_vocabulary::tasks;
use temper_engine_domain_forge as forge;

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
