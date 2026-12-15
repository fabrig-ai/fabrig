//! Overlay settings on the client wire (client/domain/contract/reads.md, 1).
use super::{
    change::models_from_record, charter_document, charter_document_from_record, model, model_from_record, models,
};
use crate::generated::client as mapped;
use crate::translate::{convert, count, w};
use jig_domain_core_vocabulary::settings::Overlay;
use skein_lib::List;

// The current wire carries neither of the optional phase fields.
pub(crate) fn overlay_to_record(value: &Overlay) -> Result<w::Overlay, w::Problem> {
    let mut parts = List::with_capacity(count(value.parts.len())?);
    for part in &value.parts {
        parts.push(mapped::charter_part_to_record(part)).expect("part count");
    }
    let documents = match &value.documents {
        Some(values) => {
            let mut documents = List::with_capacity(count(values.len())?);
            for document in values {
                documents.push(charter_document(document)?).expect("document count");
            }
            Some(documents)
        }
        None => None,
    };
    Ok(w::Overlay {
        rest: value.rest,
        model: match &value.model {
            Some(value) => Some(model(value)?),
            None => None,
        },
        alternatives: match &value.alternatives {
            Some(values) => Some(models(values)?),
            None => None,
        },
        inspect: value.inspect,
        modify: value.modify,
        shell: value.shell,
        agents: value.agents,
        tools: match &value.tools {
            Some(value) => Some(convert::tools_to_record(value)),
            None => None,
        },
        hosts: match &value.hosts {
            Some(value) => Some(mapped::setting_hosts_to_record(value)),
            None => None,
        },
        waiting: value.waiting,
        resume: value.resume,
        turns: value.turns,
        time: value.time,
        reserve_turns: value.reserve_turns,
        reserve_time: value.reserve_time,
        call_timeout: value.call_timeout,
        spend: value.spend,
        documents,
        instructions: value.instructions.clone(),
        parts,
    })
}

pub(crate) fn overlay_to_domain(value: w::Overlay) -> Overlay {
    let mut parts = List::with_capacity(value.parts.len());
    for part in value.parts.into_boxed() {
        parts.push(mapped::charter_part_to_domain(part)).expect("part count");
    }
    let documents = match value.documents {
        Some(values) => {
            let mut documents = List::with_capacity(values.len());
            for document in values.into_boxed() {
                documents.push(charter_document_from_record(document)).expect("document count");
            }
            Some(documents.into_boxed())
        }
        None => None,
    };
    Overlay {
        rest: value.rest,
        model: match value.model {
            Some(value) => Some(model_from_record(value)),
            None => None,
        },
        alternatives: match value.alternatives {
            Some(values) => Some(models_from_record(values)),
            None => None,
        },
        inspect: value.inspect,
        modify: value.modify,
        shell: value.shell,
        agents: value.agents,
        tools: match value.tools {
            Some(value) => Some(convert::tools_to_domain(value)),
            None => None,
        },
        hosts: match value.hosts {
            Some(value) => Some(mapped::setting_hosts_to_domain(value)),
            None => None,
        },
        waiting: value.waiting,
        resume: value.resume,
        turns: value.turns,
        time: value.time,
        reserve_turns: value.reserve_turns,
        reserve_time: value.reserve_time,
        call_timeout: value.call_timeout,
        spend: value.spend,
        documents,
        instructions: value.instructions,
        parts: parts.into_boxed(),
        subagents: None,
        later: None,
    }
}
