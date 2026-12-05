//! Fill the ordinary Ask temper and standing role templates, and keep the project's triager setting
//! (temper/docs/design/protocol/setup/playground.md, 2).
use super::{Domain, Env, Limits, Stage, Work, forge, people, refuse, signer};
use alloc::boxed::Box;
use jig_domain_contract::{
    ops::{Act, Actor, Batch, Op, party::TemplateExecutor},
    recipes::{TemplateBudget, TemplateDeadline},
    requests::ApplicationScope,
};
use jig_domain_core::{
    self as core,
    engine::{application, party},
    settings, tasks,
};
use skein_lib::{bytes, sha256};
use temper_client_protocol_wire::v1 as w;
use w::Record;

#[derive(Clone, Copy)]
pub(super) enum Shape {
    Ask,
    Triager,
}

pub(super) fn create(domain: &mut Domain, env: &Env<Limits>, shape: Shape, words: Box<[u8]>) {
    let Some(member) = member(domain, env, shape, words) else {
        refuse(domain);
        return;
    };
    let (reply, sign_in, key, project) = signer(domain, Stage::Acting);
    let act = Act::one(
        Actor::Party { reply, sign_in, key },
        ApplicationScope::Project(project),
        Op::Create { batch: Batch::People(Box::new([member])) },
    );
    domain.work.push(Work::Engine(core::Event::Party(party::In::Act {
        act: Box::new(act),
        carrying: None,
        models: Box::new([]),
    })));
}

fn member(domain: &mut Domain, env: &Env<Limits>, shape: Shape, words: Box<[u8]>) -> Option<people::Member> {
    const ASK_TEMPLATE: u32 = 5;
    const ROLE_TEMPLATE: u32 = 7;
    const TRIAGER_CHARTER: u32 = 14;
    // The stock standing Triager's weekly budget (protocol/configuration/stock-settings.md, 1).
    const TRIAGER_BUDGET: u64 = 25_000;

    let history = domain.playground_history.as_ref()?;
    let (project, party) = (history.attempt.project, history.attempt.party);
    let application::Facts::CreatingAuthority(offer) =
        super::super::super::application::facts(domain, env, application::Read::CreatingAuthority { project, party })
    else {
        unreachable!("creating offer answers its own read")
    };
    let mut authority = core::task_authority(offer?.as_ref());
    let (number, chosen, given) = match shape {
        Shape::Ask => (ASK_TEMPLATE, None, None),
        Shape::Triager => (ROLE_TEMPLATE, Some(TRIAGER_CHARTER), Some(TRIAGER_BUDGET)),
    };
    let mut found = None;
    for template in domain.work_settings.project_templates(project) {
        if template.number == number {
            found = Some(template);
            break;
        }
    }
    let template = found?;
    if template.shallower == 0 {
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
    let models = people::Models::from_parts(authority.models.bits(), authority.models.is_all());
    let delegate = core::Delegate {
        charter: None,
        recipe: None,
        recipes: None,
        executor: tasks::Executor::Agent { charter },
        charter_scope: tasks::CharterScope::Project,
        spec: tasks::Spec { words, parameters: Box::new([]), inputs: Box::new([]), asks: false, job: None },
        contract: template.contract,
        authority,
        budget,
        deadline,
        wake: None,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        tracked: template.tracked,
        label: template.label,
        flags: template.flags,
        llm: template.llm,
    };
    let mut member = temper_engine_domain_ways::work::party(delegate, template.resources).ok()?;
    member.authority.models = Some(models);
    Some(member)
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

pub(super) fn set_triager(domain: &mut Domain, project: u32, task: u64) {
    use forge::settings::{AreaOwner, Kind, ProjectTriager, SizedValue, Value};
    let kind = Kind::ProjectTriager.number();
    let number = 1;
    let record = w::ProjectTriager { owner: w::AreaOwner::Task(w::AreaTask { number: task }) };
    let raw = record.encode(&w::CEILINGS).expect("a task reference fits the setting record");
    let size = u32::try_from(raw.len()).expect("setting size fits u32");
    let kinds = Box::new([crate::KindValue {
        kind,
        scope: project,
        number,
        value: SizedValue { size, value: Value::ProjectTriager(ProjectTriager { owner: AreaOwner::Task(task) }) },
    }]);
    let against = domain.settings_revision();
    let digest = sha256::digest(&raw);
    let items: Box<[settings::Item]> = Box::new([settings::Item {
        setting: settings::Setting::Application { kind, scope: project, number },
        edit: settings::Edit::Set(settings::Value::Application(raw)),
    }]);
    let projects = settings::application::projects(&items);
    let change = Box::new(settings::Change { against, items, running: settings::Running::Stays });
    let (reply, sign_in, key, _) = signer(domain, Stage::SettingTriager(task));
    let act = Act::one(
        Actor::Party { reply, sign_in, key },
        ApplicationScope::Deployment,
        Op::ChangeSettings { against, digest, projects },
    );
    domain.work.push(Work::JudgedAct {
        input: Box::new(core::Event::Party(party::In::Act {
            act: Box::new(act),
            carrying: Some(core::Carrying::Settings(change)),
            models: Box::new([]),
        })),
        kinds,
    });
}
