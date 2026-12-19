//! Make the forge's whole document from its records and the watcher's reads.
use super::{Decision, Delivery, Domain, Env, Limits, Queue, Token, core, emit};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::people::ApplicationScope;
use jig_domain_core_vocabulary::views;
use temper_engine_domain_forge::{self as forge, Document};

mod approvals;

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
    rosters: &[jig_domain_contract::settings::Roster],
    signers: &[jig_domain_contract::parts::Signer],
) {
    if connector == domain.config.forge_connector
        && let Some(task) = forge::copy_task(subject.raw())
    {
        let scope = if scope == ApplicationScope::Own { ApplicationScope::Deployment } else { scope };
        return super::copy_read::start(
            domain,
            env,
            decision,
            Some(party),
            scope,
            task,
            super::copy_read::Destination::Panel { watcher, connector, subject },
        );
    }
    if connector == domain.config.forge_connector
        && subject == Token::new(forge::OFFERS_SUBJECT)
        && scope == ApplicationScope::Own
    {
        return super::copy_read::offers(domain, env, decision, party, watcher, connector, subject);
    }
    if connector == domain.config.forge_connector && subject == Token::new(forge::CHATS_SUBJECT) {
        use super::copy_read::chats;
        let to = chats::To::Watch { watcher, connector, subject };
        let project = match scope {
            ApplicationScope::Own => None,
            ApplicationScope::Project(project) => Some(project),
            ApplicationScope::Deployment => {
                return completed(domain, env, decision, watcher, connector, subject, Err(views::End::NotAllowed));
            }
        };
        let Some(frame) = super::page_reads::frame_for(domain, env, decision, party) else {
            return completed(domain, env, decision, watcher, connector, subject, Err(views::End::NotAllowed));
        };
        return chats::start(domain, env, decision, frame, project, to);
    }
    let mut ways = match scope {
        ApplicationScope::Project(project)
            if connector == domain.config.forge_connector && subject == Token::new(crate::ways::subject(project)) =>
        {
            let document = super::ways::read_document(domain, env, decision, project, party);
            if document.is_some() {
                domain.ways_drawn.insert(project).expect("one subject per project");
            }
            document
        }
        ApplicationScope::Project(_) | ApplicationScope::Own | ApplicationScope::Deployment => None,
    };
    let mut approvals = if connector == domain.config.forge_connector
        && scope == ApplicationScope::Own
        && subject == Token::new(crate::APPROVALS_SUBJECT)
    {
        Some(approvals::document(domain, env, decision, party, rosters, signers))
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
    let mut bases = connector == domain.config.forge_connector
        && scope == ApplicationScope::Deployment
        && subject == Token::new(crate::BASES_SUBJECT);
    let mut panel = panel(domain, env, connector, scope, subject.raw(), party, rosters);
    if let Some(Document::Changes(view)) = &mut panel {
        crate::changes_from::fill(domain, env, decision, party, view);
    }
    if let Some(Document::Decisions(view)) = panel {
        return crate::decided::start(domain, env, decision, party, watcher, connector, subject, view);
    }
    let outcome =
        if bases || panel.is_some() || forges.is_some() || trials.is_some() || approvals.is_some() || ways.is_some() {
            views::Made::Ready
        } else {
            views::Made::Gone { why: views::End::Gone }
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
                if bases {
                    bases = false;
                    Delivery::Bases { watcher, rows: base_rows(domain) }
                } else if let Some(document) = ways.take() {
                    Delivery::Ways { watcher, document: Box::new(document) }
                } else if let Some(document) = approvals.take() {
                    Delivery::Approvals { watcher, document: Box::new(document) }
                } else {
                    match trials.take() {
                        Some(rows) => Delivery::Trials { watcher, rows },
                        None => match forges.take() {
                            Some(forges) => {
                                Delivery::Forges { watcher, forges, playground_revision: domain.playground_revision() }
                            }
                            None => match panel.take().expect("one whole ready document") {
                                Document::Change(panel) => Delivery::Panel { watcher, panel: Box::new(panel) },
                                document @ (Document::Landing(_)
                                | Document::Landings(_)
                                | Document::Devices(_)
                                | Document::Offers(_)
                                | Document::Chats(_)
                                | Document::Follows(_)
                                | Document::Dials(_)
                                | Document::Decisions(_)
                                | Document::Findings(_)
                                | Document::Status(_)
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
        !bases && panel.is_none() && forges.is_none() && trials.is_none() && approvals.is_none() && ways.is_none(),
        "every ready document was taken where it was made"
    );
}

/// Complete a connector document after its party reads finish.
pub(crate) fn completed(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    watcher: Token,
    connector: u16,
    subject: Token,
    result: Result<Document, views::End>,
) {
    let (outcome, mut document) = match result {
        Ok(document) => (views::Made::Ready, Some(document)),
        Err(why) => (views::Made::Gone { why }, None),
    };
    let mut out = crate::engine::step(
        &mut domain.engine,
        env,
        core::Event::Connector(
            jig_domain_contract::Connector(connector),
            jig_domain_contract::Up::Parts(jig_domain_contract::parts::Up::Made { watcher, outcome }),
        ),
    );
    while let Some(request) = out.pop() {
        if let core::Request::Held(core::engine::Peer::Party(core::engine::party::Out::ApplicationDelivery {
            watcher,
            connector: owner,
            subject: named,
        })) = request
        {
            assert!(owner == connector && named == subject, "document keeps its subject");
            let document = document.take().expect("one whole document");
            emit(decision, &env.limits, Delivery::ForgeDocument { watcher, document: Box::new(document) });
        } else {
            let mut route = Queue::with_capacity(1);
            route.push(request);
            super::route_engine_requests(domain, env, decision, route);
        }
    }
}

fn panel(
    domain: &Domain,
    env: &Env<Limits>,
    connector: u16,
    scope: ApplicationScope,
    subject: u64,
    party: u64,
    rosters: &[jig_domain_contract::settings::Roster],
) -> Option<Document> {
    if connector != domain.config.forge_connector {
        return None;
    }
    if let ApplicationScope::Project(project) = scope
        && let Some(filter) = forge::findings::findings_filter(subject, project)
    {
        let mut roster = None;
        for candidate in rosters {
            if candidate.scope == project {
                roster = Some(candidate);
                break;
            }
        }
        return Some(Document::Findings(super::findings::document(domain, project, party, filter, roster)));
    }
    domain.forge.document(subject, scope, party, env.wall, &env.limits.forge)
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
                    Some(task) => domain.trial_waits.get(&task).copied(),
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

/// The warm entries as the deployment's worker bases serve them, by worker, then by repository.
fn base_rows(domain: &Domain) -> Box<[crate::BaseRow]> {
    let warm = domain.forge.warm_rows();
    let mut rows = skein_lib::List::with_capacity(warm.len());
    for row in warm.into_boxed() {
        let Some(adoption) = domain.forge.repository(row.repository) else { continue };
        rows.push(crate::BaseRow {
            worker: row.worker,
            repository: skein_lib::bytes::concat(&[&adoption.owner, b"/", &adoption.name]),
            head: row.base,
            failure: row.failure,
        })
        .expect("one row per warm entry");
    }
    rows.into_boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jig_domain_core::documents::TaskRunWait;
    use skein_lib::Wall;
    use temper_engine_domain_trials as trials;

    #[test]
    fn each_person_reads_their_own_trials_newest_first_with_a_wait_only_while_running() {
        // Room for three rows, which the fixture's one account does not give.
        let (mut domain, env) = crate::tests::resume_fixture::root();
        let mut wide = env.limits;
        wide.accounts.accounts = 3;
        let limits = crate::limits::trial_limits(&wide);
        assert_eq!(limits.rows, 3);
        domain.trials = trials::Trials::new(&limits);
        domain.trial_waits = skein_lib::Map::with_capacity(limits.rows);
        let mut out = Queue::uncapped();
        // Account, person, wall second and task: the person's two trials, then another's.
        for (account, person, began, task) in [(1, 5, 10, 31), (2, 5, 20, 32), (3, 6, 15, 33)] {
            let env = Env { now: env.now, wall: Wall::from_nanos(began * 1_000_000_000), limits: env.limits };
            let event = trials::Event::Try { account, person, again: false };
            trials::step(&mut domain.trials, &env.with(limits), event, &mut out);
            let made = trials::Event::Made { account, task };
            trials::step(&mut domain.trials, &env.with(limits), made, &mut out);
            domain.trial_waits.insert(task, TaskRunWait::Host).expect("room for a wait");
        }
        let accounts = |person| {
            let mut accounts = skein_lib::List::with_capacity(3);
            for row in &trial_rows(&domain, &wide, person) {
                accounts.push(row.account).expect("at most the three rows");
            }
            accounts
        };
        assert_eq!(accounts(5).as_slice(), [2, 1], "the later trial first");
        assert_eq!(accounts(6).as_slice(), [3], "the family's own scope hides the other person's rows");
        assert_eq!(accounts(7).len(), 0);
        let waits = |domain: &Domain| {
            let mut waits = skein_lib::List::with_capacity(3);
            for row in &trial_rows(domain, &wide, 5) {
                waits.push(row.run_wait).expect("at most the three rows");
            }
            waits
        };
        assert_eq!(waits(&domain).as_slice(), [Some(TaskRunWait::Host), Some(TaskRunWait::Host)]);
        trials::step(&mut domain.trials, &env.with(limits), trials::Event::Turn { task: 32 }, &mut out);
        assert_eq!(waits(&domain).as_slice(), [None, Some(TaskRunWait::Host)], "an ended row carries no wait");
    }
    #[test]
    fn the_bases_subject_serves_each_workers_bases_by_worker_and_drops_a_withdrawn_worker() {
        use crate::tests::{owned_repository, resume_fixture};
        const HEAD: [u8; 32] = [0xab; 32];
        let repository = owned_repository(1);
        let provider = repository.provider;
        let records = [crate::Record::Forge { row: Box::new(forge::Stored::Repository(repository)) }];
        let (mut domain, env) =
            resume_fixture::root_with_records(resume_fixture::config(7), &resume_fixture::limits(), &records);
        let row =
            |worker, head, failure| crate::BaseRow { worker, repository: b"org/repo".as_slice().into(), head, failure };
        let mut out = Queue::uncapped();
        domain.forge.warm_worker_admitted(2, true, &[], &mut out);
        domain.forge.warm_worker_admitted(1, true, &[(provider, HEAD)], &mut out);
        assert_eq!(
            base_rows(&domain).as_ref(),
            [row(1, Some(HEAD), None)],
            "an entry with no base and no failure is none"
        );
        // A worker's failed try is its row, beside no base.
        assert!(domain.forge.warm_restored(2, provider, HEAD));
        let words: Box<[u8]> = b"hook `.temper/hooks/warm`: exited 3".as_slice().into();
        domain.forge.warm_report(2, provider, HEAD, env.now, forge::WarmReport::Retry(words.clone()), &mut out);
        let failed = forge::WarmFailure { head: HEAD, at: env.now, words };
        assert_eq!(base_rows(&domain).as_ref(), [row(1, Some(HEAD), None), row(2, None, Some(failed))]);
        // A lost link keeps its rows; a withdrawn worker's leave the next delivery.
        domain.forge.warm_worker_lost(1);
        assert_eq!(base_rows(&domain).len(), 2);
        domain.forge.warm_worker_withdrawn(1, &mut out);
        let left = base_rows(&domain);
        let [only] = left.as_ref() else { panic!("one worker's rows are left: {left:?}") };
        assert_eq!(only.worker, 2);
    }
}
