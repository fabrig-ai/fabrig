//! Fit the playground's Ask temper and Triager to the ordinary project templates
//! (temper/docs/design/protocol/setup/playground.md, 2).
use super::party_act;
use alloc::boxed::Box;
use jig_domain_contract::{
    ops::{Act, Actor, Batch, Op, party::TemplateExecutor},
    recipes::{TemplateBudget, TemplateDeadline},
    requests::ApplicationScope,
};
use jig_domain_core::{self as core, engine::party, people, settings, tasks};
use jig_domain_core_vocabulary::Template;
use skein_lib::{ReplyTo, bytes, sha256};
use temper_engine_domain_boundary::{KindValue, routing::Work};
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

#[must_use]
pub fn member(
    authority: tasks::Authority,
    templates: Box<[Template]>,
    shape: Shape,
    words: Box<[u8]>,
) -> Option<people::Member> {
    for template in templates {
        if template.number == shape.template() {
            let delegate = template_delegate(authority, &template, shape, words)?;
            let models =
                people::Models::from_parts(delegate.authority.models.bits(), delegate.authority.models.is_all());
            let mut member = temper_engine_domain_ways::work::party(delegate, template.resources).ok()?;
            member.authority.models = Some(models);
            return Some(member);
        }
    }
    None
}

/// The deployment template and authority, interpreted the same way for play and lay.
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

#[must_use]
pub fn create(reply: ReplyTo, sign_in: u64, key: [u8; 16], project: u32, member: people::Member) -> Work {
    let op = Op::Create { batch: Batch::People(Box::new([member])) };
    party_act(sign_in, key, reply, ApplicationScope::Project(project), op, None)
}

#[must_use]
pub fn set_triager(reply: ReplyTo, sign_in: u64, key: [u8; 16], project: u32, task: u64, against: u32) -> Work {
    let (setting, raw) = triager_setting(project, task);
    let KindValue { kind, scope, number, .. } = setting;
    let kinds = Box::new([setting]);
    let digest = sha256::digest(&raw);
    let items: Box<[settings::Item]> = Box::new([settings::Item {
        setting: settings::Setting::Application { kind, scope, number },
        edit: settings::Edit::Set(settings::Value::Application(raw)),
    }]);
    let projects = settings::application::projects(&items);
    let change = Box::new(settings::Change { against, items, running: settings::Running::Stays });
    let act = Act::one(
        Actor::Party { reply, sign_in, key },
        ApplicationScope::Deployment,
        Op::ChangeSettings { against, digest, projects },
    );
    Work::JudgedAct {
        input: Box::new(core::Event::Party(party::In::Act {
            act: Box::new(act),
            carrying: Some(core::Carrying::Settings(change)),
            models: Box::new([]),
        })),
        kinds,
    }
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
