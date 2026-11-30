//! Route the document party's reads for Changes provenance (temper/docs/design/client/forge/records.md, 9).
use crate::{Decision, Domain, Limits, route::page_reads};
use skein_lib::{Env, Token};
use temper_engine_domain_forge as forge;
use temper_engine_domain_views::changes_from as view;

pub(crate) fn fill(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    party: u64,
    view: &mut forge::ChangesView,
) {
    let Some(project) = page_reads::project(domain, env, decision, party, view.project) else {
        view::fill(&skein_lib::Map::uncapped(), &[], &skein_lib::List::with_capacity(0), 0, party, view);
        return;
    };
    let subject = Token::new(forge::changes_subject(view.project));
    let rows = page_reads::lineage(domain, env, decision, party, view.project, subject, view::tasks(view));
    view::fill(&rows, &project.templates, &project.members, env.limits.tasks.depth, party, view);
}
