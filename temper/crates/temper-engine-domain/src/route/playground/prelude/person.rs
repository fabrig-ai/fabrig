//! Fill the ordinary Ask temper and standing role templates, and keep the project's triager setting
//! (temper/docs/design/protocol/setup/playground.md, 2).
use super::{Domain, Env, Limits, Stage, refuse, signer};
use alloc::boxed::Box;
use jig_domain_core::{self as core, engine::application};
use temper_engine_domain_settings::playground::person::{self, Shape};

pub(super) fn create(domain: &mut Domain, env: &Env<Limits>, shape: Shape, words: Box<[u8]>) {
    let Some(member) = member(domain, env, shape, words) else {
        refuse(domain);
        return;
    };
    let (reply, sign_in, key, project) = signer(domain, Stage::Acting);
    let work = person::create(reply, sign_in, key, project, member);
    domain.work.push(work);
}

fn member(domain: &mut Domain, env: &Env<Limits>, shape: Shape, words: Box<[u8]>) -> Option<core::people::Member> {
    let history = domain.playground_history.as_ref()?;
    let (project, party) = (history.attempt().project, history.attempt().party);
    let application::Facts::CreatingAuthority(offer) =
        super::super::super::application::facts(domain, env, application::Read::CreatingAuthority { project, party })
    else {
        unreachable!("creating offer answers its own read")
    };
    let authority = core::task_authority(offer?.as_ref());
    person::member(authority, domain.work_settings.project_templates(project), shape, words)
}

pub(super) fn set_triager(domain: &mut Domain, project: u32, task: u64) {
    let against = domain.settings_revision();
    let (reply, sign_in, key, _) = signer(domain, Stage::SettingTriager(task));
    let work = person::set_triager(reply, sign_in, key, project, task, against);
    domain.work.push(work);
}
