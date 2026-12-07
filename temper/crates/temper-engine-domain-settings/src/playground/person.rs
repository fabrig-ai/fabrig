//! Fit the playground's Ask temper and Triager to the ordinary project templates
//! (temper/docs/design/protocol/setup/playground.md, 2).
use alloc::boxed::Box;
use jig_domain_contract::{
    ops::party::TemplateExecutor,
    recipes::{TemplateBudget, TemplateDeadline},
};
use jig_domain_core::{self as core, people, tasks};
use jig_domain_core_vocabulary::Template;
use skein_lib::bytes;
use temper_engine_domain_boundary::KindValue;
use temper_engine_domain_forge as forge;

#[derive(Clone, Copy, Debug)]
pub enum Shape {
    Ask,
    Triager,
}

pub const ROLE_TEMPLATE: u32 = 7;
pub const TRIAGER_CHARTER: u32 = 14;

impl Shape {
    const fn template(self) -> u32 {
        match self {
            Self::Ask => 5,
            Self::Triager => ROLE_TEMPLATE,
        }
    }
}

/// The deployment template and authority, as used to lay the task.
pub(super) fn template_delegate(
    mut authority: tasks::Authority,
    template: &Template,
    shape: Shape,
    words: Box<[u8]>,
) -> Option<core::Delegate> {
    // The stock standing Triager's weekly budget (protocol/configuration/stock-settings.md, 1).
    const TRIAGER_BUDGET: u64 = 25_000;
    let (chosen, given) = match shape {
        Shape::Ask => (None, None),
        Shape::Triager => (Some(TRIAGER_CHARTER), Some(TRIAGER_BUDGET)),
    };
    if template.number != shape.template() || template.shallower == 0 {
        return None;
    }
    let words = match shape {
        Shape::Ask if template.flags.conversation => words,
        Shape::Triager if template.flags.ended_by == tasks::EndedBy::Standing => triager_words(words)?,
        Shape::Ask | Shape::Triager => return None,
    };
    let charter = match template.executor {
        TemplateExecutor::Charter(charter) => {
            if chosen.is_some() && chosen != Some(charter) {
                return None;
            }
            charter
        }
        TemplateExecutor::Chosen => chosen?,
    };
    authority.delegation.depth = authority.delegation.depth.saturating_sub(template.shallower.saturating_sub(1));
    authority.budget.deadline = None;
    let deadline = match template.deadline {
        TemplateDeadline::None | TemplateDeadline::Given => tasks::Deadline::Named,
        TemplateDeadline::Span(span) => tasks::Deadline::Span(span),
    };
    let (budget, spend) = match template.budget {
        TemplateBudget::Given => (people::Budget::Named, given?),
        TemplateBudget::Amount(spend) => (people::Budget::Named, spend),
        TemplateBudget::AsAllowed { cap } => (people::Budget::AsAllowed { cap }, 0),
    };
    authority.budget.spend = spend;
    Some(core::Delegate {
        wake_mark: false,
        charter: None,
        recipe: None,
        recipes: None,
        executor: tasks::Executor::Agent { charter },
        charter_scope: tasks::CharterScope::Project,
        spec: tasks::Spec { words, parameters: Box::new([]), inputs: Box::new([]), asks: false, job: None },
        contract: template.contract.clone(),
        authority,
        budget,
        deadline,
        wake: None,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        tracked: template.tracked,
        label: template.label,
        flags: template.flags,
        llm: template.llm.clone(),
    })
}

fn triager_words(words: Box<[u8]>) -> Option<Box<[u8]>> {
    let Some(grant) = temper_protocol_ways::read_grant(&words).ok()? else {
        return Some(bytes::concat(&[&words, b"\n\nWays: change\n"]));
    };
    for way in &grant.ways {
        if way.as_ref() == b"change" {
            return Some(words);
        }
    }
    None
}

pub(super) fn triager_setting(project: u32, task: u64) -> (KindValue, Box<[u8]>) {
    use forge::settings::{AreaOwner, Kind, ProjectTriager, SizedValue, Value};
    use temper_client_protocol_wire::v1 as w;
    use w::Record;

    let row = w::ProjectTriager { owner: w::AreaOwner::Task(w::AreaTask { number: task }) };
    let raw = row.encode(&w::CEILINGS).expect("a task reference fits the setting record");
    let size = u32::try_from(raw.len()).expect("setting size fits u32");
    let value = KindValue {
        kind: Kind::ProjectTriager.number(),
        scope: project,
        number: 1,
        value: SizedValue { size, value: Value::ProjectTriager(ProjectTriager { owner: AreaOwner::Task(task) }) },
    };
    (value, raw)
}
