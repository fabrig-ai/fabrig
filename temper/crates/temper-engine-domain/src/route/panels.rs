//! Make the forge's whole document in the decision that asked (domain/routing.md, 1).
use super::{Decision, Delivery, Domain, Env, Limits, Queue, Token, core, emit};
use alloc::boxed::Box;
use jig_domain_people::ApplicationScope;
use jig_domain_views as views;
use temper_engine_domain_forge::{self as forge, Document};

#[expect(clippy::too_many_arguments, reason = "the core document ask carries the watcher and its party")]
#[expect(clippy::too_many_lines, reason = "one exhaustive document handoff includes core-derived findings")]
pub(crate) fn document(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    connector: u16,
    watcher: Token,
    scope: ApplicationScope,
    subject: Token,
    party: u64,
) {
    let mut ways = match scope {
        ApplicationScope::Project(project)
            if connector == domain.config.forge_connector
                && subject == Token::new(crate::ways::subject(project))
                && domain.engine.core().people.role(party, project).is_some() =>
        {
            Some(super::ways::document(domain, project, party))
        }
        ApplicationScope::Project(_) | ApplicationScope::Own | ApplicationScope::Deployment => None,
    };
    let mut approvals = if connector == domain.config.forge_connector
        && scope == ApplicationScope::Own
        && subject == Token::new(crate::APPROVALS_SUBJECT)
    {
        Some(temper_engine_domain_views::approvals::document(
            domain.core(),
            &domain.forge,
            &env.limits.forge,
            env.wall,
            party,
            env.limits.journal.result_bytes.max(env.limits.journal.transcript_bytes),
        ))
    } else {
        None
    };
    let mut trials = if connector == domain.config.forge_connector
        && scope == ApplicationScope::Own
        && subject == Token::new(crate::TRIALS_SUBJECT)
    {
        Some(trial_rows(domain, &env.limits, party))
    } else {
        None
    };
    let mut forges = if connector == domain.config.forge_connector
        && scope == ApplicationScope::Deployment
        && subject == Token::new(0)
    {
        Some(domain.forge.forges())
    } else {
        None
    };
    let (mut panel, why) = match panel(domain, env, connector, scope, subject.raw(), party) {
        Ok(panel) => (panel, views::End::Gone),
        Err(why) => (None, why),
    };
    if let Some(Document::Changes(view)) = &mut panel {
        crate::changes_from::fill(domain, env, decision, view);
    }
    if let Some(Document::Decisions(view)) = &mut panel {
        crate::decided::fill(domain, env, decision, view);
    }
    let outcome = if panel.is_some() || forges.is_some() || trials.is_some() || approvals.is_some() || ways.is_some() {
        views::Made::Ready
    } else {
        views::Made::Gone { why }
    };
    let mut requests = crate::engine::step(
        &mut domain.engine,
        env,
        jig_domain_core::Event::Connector(
            jig_domain_contract::Connector(connector),
            jig_domain_contract::Up::Parts(jig_domain_contract::parts::Up::Made { watcher, outcome }),
        ),
    );
    for _ in 0..requests.len() {
        let request = requests.pop().expect("document completion output");
        if let jig_domain_core::Request::Held(core::engine::Peer::Party(
            core::engine::party::Out::ApplicationDelivery { watcher: due, connector: owner, subject: named },
        )) = &request
        {
            assert!(*owner == connector && *named == subject, "document keeps its subject");
            let watcher = *due;
            emit(
                decision,
                &env.limits,
                if let Some(document) = ways.take() {
                    Delivery::Ways { watcher, document: Box::new(document) }
                } else if let Some(document) = approvals.take() {
                    Delivery::Approvals { watcher, document: Box::new(document) }
                } else {
                    match trials.take() {
                        Some(rows) => Delivery::Trials { watcher, rows },
                        None => match forges.take() {
                            Some(forges) => Delivery::Forges { watcher, forges },
                            None => match panel.take().expect("one whole ready document") {
                                Document::Change(panel) => Delivery::Panel { watcher, panel: Box::new(panel) },
                                document @ (Document::Landing(_)
                                | Document::Landings(_)
                                | Document::Devices(_)
                                | Document::Offers(_)
                                | Document::Follows(_)
                                | Document::Aways(_)
                                | Document::Decisions(_)
                                | Document::Findings(_)
                                | Document::Status(_)
                                | Document::Drafts(_)
                                | Document::Copy(_)
                                | Document::Changes(_)
                                | Document::Dismissals(_)) => {
                                    Delivery::ForgeDocument { watcher, document: Box::new(document) }
                                }
                            },
                        },
                    }
                },
            );
        } else {
            let mut forward = Queue::with_capacity(1);
            forward.push(request);
            super::route_engine_requests(domain, env, decision, forward);
        }
    }
    assert!(
        panel.is_none() && forges.is_none() && trials.is_none() && approvals.is_none() && ways.is_none(),
        "every ready document was taken where it was made"
    );
}

fn panel(
    domain: &Domain,
    env: &Env<Limits>,
    connector: u16,
    scope: ApplicationScope,
    subject: u64,
    party: u64,
) -> Result<Option<Document>, views::End> {
    if connector != domain.config.forge_connector {
        return Ok(None);
    }
    if subject == forge::OFFERS_SUBJECT && scope == ApplicationScope::Own {
        return Ok(Some(Document::Offers(super::copy_read::offers(domain, env.wall, party))));
    }
    if let Some(task) = forge::copy_task(subject) {
        // Deployment copy watches use the party's own scope; the holder supplies the project.
        let scope = if scope == ApplicationScope::Own { ApplicationScope::Deployment } else { scope };
        let copy = super::copy_read::document(domain, env, scope, task, party)?;
        return Ok(Some(Document::Copy(copy)));
    }
    if let ApplicationScope::Project(project) = scope
        && domain.engine.core().people.role(party, project).is_some()
        && let Some(filter) = forge::findings::findings_filter(subject, project)
    {
        return Ok(Some(Document::Findings(super::findings::document(domain, project, party, filter))));
    }
    Ok(domain.forge.document(subject, scope, party, env.wall, &env.limits.forge))
}

fn trial_rows(domain: &Domain, limits: &Limits, person: u64) -> Box<[crate::TrialRow]> {
    let mut ordered = skein_lib::Map::with_capacity(crate::limits::trial_limits(limits).rows);
    for row in domain.trials.rows(person) {
        let key = (u64::MAX.saturating_sub(row.began.as_nanos()), row.account);
        ordered.insert(key, row).expect("one row per account");
    }
    let mut rows = skein_lib::List::with_capacity(ordered.len());
    for (_, row) in &ordered {
        rows.push(crate::TrialRow {
            account: row.account,
            task: row.task,
            run_wait: if row.state == temper_engine_domain_trials::State::Running {
                match row.task {
                    Some(task) => domain.trial_waits.get(&task).copied().flatten(),
                    None => None,
                }
            } else {
                None
            },
            took: row.took,
            step: row.step,
            state: row.state,
        })
        .expect("bounded trials document");
    }
    rows.into_boxed()
}
