//! An agent's card reads the reader's offer in the charter's order
//! (temper/docs/design/domain/forge/change/branch-path.md).
use super::{ProjectFacts, ways};
use alloc::boxed::Box;
use jig_domain_core::{
    documents::Offered,
    reads::{CharterFacts, ModelFacts},
};
use skein_lib::List;

/// Read the charter and offer for an agent on this project's path.
#[must_use]
#[expect(clippy::manual_map, reason = "keep the model effort decision explicit in step code")]
pub fn agent(facts: &ProjectFacts, number: u32, in_copy: bool) -> Option<ways::Agent> {
    let charter = charter(facts, number)?;
    let order = order(&facts.models, charter);
    let (selected, usable) = select(order.as_slice(), facts.offer.as_slice());
    let selected = match selected {
        Some(index) => Some(model(&facts.models, index).expect("selected configured model")),
        None => None,
    };
    let (model, name) = match selected {
        Some(row) => (Some(&row.model), Some(row.shown.as_ref().unwrap_or(&row.model.name).clone())),
        None => (None, None),
    };
    let mut effort = match model {
        Some(model) => match model.default_effort() {
            Some(effort) => Some(Box::from(effort)),
            None => None,
        },
        None => None,
    };
    if let Some(model) = model {
        for named in core::iter::once(&charter.model).chain(charter.alternatives.iter()) {
            if named.name == model.name {
                if let Some(chosen) = &named.effort
                    && model.efforts.contains(chosen)
                {
                    effort = Some(chosen.clone());
                }
                break;
            }
        }
    }
    Some(ways::Agent {
        charter: number,
        model: name,
        effort,
        usable,
        can: can_words(charter, in_copy),
        asked: ways::first_sentence(&charter.instructions.bytes, ways::asked_room()),
    })
}

/// The charter of template 1 only when it holds temper's copy resource.
#[must_use]
pub fn chat_charter(facts: &ProjectFacts, connector: u16) -> Option<u32> {
    use jig_domain_core_vocabulary::people::TemplateExecutor;
    const CHAT: u32 = 1;
    for template in &facts.templates {
        if template.number == CHAT {
            for symbol in &template.resources {
                if symbol.connector == connector && symbol.symbol == crate::COPY_SYMBOL {
                    return match template.executor {
                        TemplateExecutor::Charter(number) => Some(number),
                        TemplateExecutor::Chosen => None,
                    };
                }
            }
        }
    }
    None
}

pub(super) fn can_words(charter: &CharterFacts, in_copy: bool) -> Box<[u8]> {
    let workspace = &charter.workspace;
    let settings = workspace.tools.0 & jig_domain_core::ToolFamilies::JIG.settings != 0;
    if in_copy {
        ways::chat_can(workspace.inspect, workspace.modify, workspace.shell, charter.agents, settings)
    } else {
        ways::can(workspace.inspect, workspace.modify, workspace.shell, charter.agents, settings)
    }
}

#[expect(clippy::manual_find, reason = "step code scans the charter facts without callbacks")]
pub(super) fn charter(facts: &ProjectFacts, number: u32) -> Option<&CharterFacts> {
    for charter in &facts.charters {
        if charter.number == number {
            return Some(charter);
        }
    }
    None
}

#[expect(clippy::manual_find, reason = "step code scans the named models without callbacks")]
fn model(models: &List<ModelFacts>, index: u8) -> Option<&ModelFacts> {
    for row in models {
        if row.index == index {
            return Some(row);
        }
    }
    None
}

fn order(models: &List<ModelFacts>, charter: &CharterFacts) -> List<u8> {
    let mut order = List::with_capacity(jig_domain_core_vocabulary::tasks::MODELS);
    for named in core::iter::once(&charter.model).chain(charter.alternatives.iter()) {
        for row in models {
            if row.model.name == named.name && !row.withdrawn && !order.as_slice().contains(&row.index) {
                order.push(row.index).expect("unique configured models");
            }
        }
    }
    if charter.rest {
        for row in models {
            if !row.withdrawn && !order.as_slice().contains(&row.index) {
                order.push(row.index).expect("unique configured models");
            }
        }
    }
    order
}

/// Choose the first held model, or the first offered fallback.
#[must_use]
pub fn select(order: &[u8], offer: &[Offered]) -> (Option<u8>, bool) {
    for &model in order {
        for held in offer {
            if model == held.model {
                return (Some(model), true);
            }
        }
    }
    (order.first().copied(), false)
}
