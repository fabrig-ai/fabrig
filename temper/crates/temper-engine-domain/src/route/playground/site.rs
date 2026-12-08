//! Read the facts for a playground's laying site (temper/docs/design/protocol/setup/playground-laying.md, 5.2).
use super::{Domain, Env, Limits};
use jig_domain_core::engine::application::{Facts, Read};
use temper_engine_domain_boundary::Site;
use temper_engine_domain_settings::playground::site;

pub(super) fn read(domain: &mut Domain, env: &Env<Limits>) -> Option<Site> {
    let start = domain.playground_calls.start()?;
    let (project, person, forge, account) = (start.project?, start.signer.party, start.forge, start.account?);
    let Facts::ProjectFunding(funding) =
        super::super::application::facts(domain, env, Read::ProjectFunding { project, person })
    else {
        unreachable!("project funding answers its own read")
    };
    let funding = funding?;
    let Facts::DirectAccountSource(transcript_source) =
        super::super::application::facts(domain, env, Read::DirectAccountSource { account, project })
    else {
        unreachable!("account source answers its own read")
    };
    let facts = site::Facts {
        forge,
        account,
        project,
        person,
        connector: domain.config.forge_connector,
        revision: domain.settings_revision(),
        funding: *funding,
        transcript_endpoint: domain.playground_endpoint?,
        transcript_source,
        limits: env.limits.tasks,
    };
    site::build(facts, &domain.forge, &domain.work_settings, domain.models())
}
