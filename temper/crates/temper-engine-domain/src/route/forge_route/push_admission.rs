//! Admit a fenced attempt's pushes from its assigned workspace, and return
//! the answer after the record commits.
use super::super::work;
use super::{Decision, Delivery, Domain, Env, ForgeWorkspace, Limits, Queue, emit, forge, forge_change};
use crate::wire::{AdmitClaims, Answer, Asking, goals};
use alloc::boxed::Box;
use skein_forge::api::Commit;
use skein_lib::bytes;
use temper_engine_domain_procedures::workspace_claims::{Attempt, pushes};
use temper_engine_domain_translate::offered_goals::milestone_goals;
use temper_engine_domain_ways::work::offers::{Catalog, select_delivery_exit};
use temper_engine_domain_ways::work::{Refusal, tool_refusal_words};
use temper_protocol_ways::{Executor, Way, judgement::find};

pub(crate) fn keep(domain: &mut Domain, task: u64, attempt: u64, workspace: &ForgeWorkspace, save: bool) {
    domain.push_claims.keep(task, attempt, workspace, save, domain.limits.forge.name_bytes);
}

pub(crate) fn forget(domain: &mut Domain, task: u64, attempt: u64) {
    domain.push_claims.forget(task, attempt);
}

#[expect(clippy::too_many_arguments, reason = "a fenced ask carries the worker's lease and proposed commit")]
pub(crate) fn ask(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    asking: Asking,
    context: &jig_domain_contract::ops::RunContext,
    tag: u64,
    branch: &[u8],
    expected: Option<Commit>,
    commit: Commit,
    mut copy: forge::CopyPush,
    goals: goals::Delivery,
    change: Option<forge::DocumentsChange>,
    documents_parent: Option<Commit>,
    claims: Option<Box<AdmitClaims>>,
    (merge_base, finish_hook): (Option<Commit>, bool),
    workspace: Option<&jig_domain_contract::parts::Preparation>,
) {
    if context.executor == (jig_domain_contract::ops::Executor::Job { kind: forge::LAND_KIND })
        && let Some(spec) = &context.spec.job
        && let Some(request) = forge::jobs::land_request(&spec.bytes)
        && let forge::jobs::Land::Commit(target) = request.land
        && (branch != request.branch.as_ref() || expected != Some(request.tip) || commit != target.commit)
    {
        answer_ask(decision, env, asking, pushes::unadmitted(b"this is not the turn's proved push and lease"));
        return;
    }
    let task = asking.run.raw();
    let attempt = asking.attempt.raw();
    let sender = forge::Sender::Attempt { task, attempt };
    let documents = documents_destination(domain, task, attempt);
    if let Some(name) = &documents
        && domain.forge.documents_push_waiting(name, sender)
    {
        answer_ask(decision, env, asking, pushes::unadmitted(b"its documents' save hasn't said how it ended"));
        return;
    }
    if let Some(change) = change {
        let answer = if copy.offer.is_some() || copy.rewind {
            pushes::unadmitted(b"a documents push cannot write a copy or an offer")
        } else {
            admit_documents(
                domain,
                env,
                decision,
                documents,
                sender,
                pushes::DocumentsPush { tag, reference: branch, expected, documents_parent, commit, change },
            )
        };
        answer_ask(decision, env, asking, answer);
        return;
    }
    if documents_parent.is_some() {
        answer_ask(decision, env, asking, pushes::unadmitted(b"only a documents push can carry a documents parent"));
        return;
    }
    let answer = if let Some(name) = named(domain, &env.limits, task, attempt, tag, branch, expected.is_none()) {
        let row = temper_engine_domain_reporting::reds::change_for_run(&domain.forge, context);
        let delivery = if claims.is_some()
            && let Some(base) = merge_base
        {
            delivered(row, task, &name, branch, &copy, forge::writes::DeliveryFacts { merge_base: base, finish_hook })
        } else {
            None
        };
        let checked = if let Some(claims) = claims
            && let Some(row) = row
            && let Some(repository) = domain.forge.repository_tag(context.project, tag)
        {
            match domain.forge.check_change_claims(context.project, row, repository.provider, *claims) {
                Ok(claims) => Some(claims),
                Err(words) => {
                    answer_ask(decision, env, asking, Answer::Unadmitted { words });
                    return;
                }
            }
        } else {
            None
        };
        if let Some(facts) = &copy.offer
            && domain.forge.is_copy_offer(&name)
        {
            match offer_exit(domain, env, decision, context, asking, facts, goals, workspace, commit) {
                Ok(exit) => copy.exit = Some(Box::new(exit)),
                Err(words) => {
                    answer_ask(decision, env, asking, offer_refused(&words));
                    return;
                }
            }
        }
        let mut out = Queue::uncapped();
        let answer = pushes::admit(
            &mut domain.forge,
            &env.with(env.limits.forge),
            &name,
            sender,
            expected,
            commit,
            copy,
            delivery,
            &mut out,
        );
        if answer == Answer::Admitted
            && let Some(checked) = checked
        {
            domain.forge.keep_change_claims(checked, &mut out);
        }
        super::outputs(domain, env, decision, &mut out);
        answer
    } else {
        let words = bytes::concat(&[b"this attempt may not push to ", branch]);
        let words = forge::text::fit(&words, skein_lib::usize_of(forge::EFFECT_ACCOUNT_BYTES), b"...");
        Answer::Unadmitted { words }
    };
    answer_ask(decision, env, asking, answer);
}

fn delivered(
    row: Option<&forge::ChangeRow>,
    task: u64,
    name: &forge::Name,
    branch: &[u8],
    copy: &forge::CopyPush,
    facts: forge::writes::DeliveryFacts,
) -> Option<forge::writes::DeliveryFacts> {
    let row = row?;
    if !copy.rewind
        && copy.offer.is_none()
        && let Some((
            child,
            forge_change::Delegate::Produce
            | forge_change::Delegate::Repair(_)
            | forge_change::Delegate::Resolve { .. },
        )) = &row.delegate
        && *child == task
        && row.repository.forge == name.forge
        && row.repository.repository == name.repository
        && row.writing_branch() == branch
    {
        Some(facts)
    } else {
        None
    }
}

fn admit_documents(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    destination: Option<forge::Name>,
    sender: forge::Sender,
    proposal: pushes::DocumentsPush<'_>,
) -> Answer {
    let name = match pushes::documents_name(destination, env.limits.forge.name_bytes, &proposal) {
        Ok(name) => name,
        Err(words) => return pushes::unadmitted(words),
    };
    let mut out = Queue::uncapped();
    let answer = pushes::admit_documents(&mut domain.forge, &env.limits.forge, &name, sender, proposal, &mut out);
    super::outputs(domain, env, decision, &mut out);
    answer
}

pub(crate) fn documents_destination(domain: &Domain, task: u64, attempt: u64) -> Option<forge::Name> {
    let project = match domain.claimed_run(task, attempt) {
        Some(run) => Some(run.project),
        None => None,
    };
    domain.push_claims.documents(&domain.forge, domain.limits.forge.name_bytes, task, attempt, project)
}

pub(crate) fn told_documents(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    asking: Asking,
    outcome: forge::CopyLanding,
    phase: Option<forge::DocumentsSavePhase>,
) {
    let task = asking.run.raw();
    let attempt = asking.attempt.raw();
    let mut out = Queue::uncapped();
    let name = documents_destination(domain, task, attempt);
    let answer = pushes::told_documents(
        &mut domain.forge,
        env.wall,
        name,
        forge::Sender::Attempt { task, attempt },
        outcome,
        phase,
        &mut out,
    );
    if out.is_empty() {
        let delivery = Delivery::Host(Box::new(crate::HostDelivery::Asked { refused_at_fence: false, asking, answer }));
        let _sent = crate::domain::now(domain, crate::boundary::delivery_output(delivery));
    } else {
        super::outputs(domain, env, decision, &mut out);
        answer_ask(decision, env, asking, answer);
    }
}

fn answer_ask(decision: &mut Decision, env: &Env<Limits>, asking: Asking, answer: Answer) {
    emit(
        decision,
        &env.limits,
        Delivery::Host(Box::new(crate::HostDelivery::Asked { refused_at_fence: false, asking, answer })),
    );
}

/// A fenced read before the worker starts the documents and copy writes.
/// It neither admits a write nor reserves an offer number.
pub(crate) fn check_offer_way(
    domain: &Domain,
    context: &jig_domain_contract::ops::RunContext,
    attempt: u64,
    tag: u64,
    branch: &[u8],
    wanted: Option<&[u8]>,
) -> Answer {
    if let Some(name) = named(domain, &domain.limits, context.task, attempt, tag, branch, false)
        && domain.forge.is_copy_offer(&name)
    {
        return match delivery_exit(domain, context.project, wanted) {
            Ok(_) => Answer::Admitted,
            Err(words) => offer_refused(&words),
        };
    }
    pushes::unadmitted(b"this attempt has no such offer ref")
}

fn offer_refused(words: &[u8]) -> Answer {
    Answer::Unadmitted { words: forge::text::fit(words, skein_lib::usize_of(forge::EFFECT_ACCOUNT_BYTES), b"...") }
}

fn delivery_exit<'a>(domain: &'a Domain, project: u32, wanted: Option<&[u8]>) -> Result<(Catalog<'a>, Way), Box<[u8]>> {
    let catalog = match work::catalog(domain, project) {
        Ok(catalog) => catalog,
        Err(Refusal::Unread) => return Err(b"this project's `.temper/` has not been read yet".as_slice().into()),
        Err(why) => return Err(tool_refusal_words(why)),
    };
    match select_delivery_exit(&catalog, wanted) {
        Ok(way) => Ok((catalog, way)),
        Err(why) => Err(tool_refusal_words(why)),
    }
}

#[expect(clippy::too_many_arguments, reason = "the offer takes the admitted ask and its workspace facts")]
fn offer_exit(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    context: &jig_domain_contract::ops::RunContext,
    asking: Asking,
    facts: &forge::OfferFacts,
    goals: goals::Delivery,
    workspace: Option<&jig_domain_contract::parts::Preparation>,
    commit: Commit,
) -> Result<forge::OfferExit, Box<[u8]>> {
    let task = context.task;
    let project = context.project;
    let (catalogue, way) = delivery_exit(domain, project, facts.way.as_deref())?;
    let Some(person) = super::super::decided::person(domain.config.forge_connector, context) else {
        return Err(b"this chat has no person requester".as_slice().into());
    };
    let start = find(&way.tasks, &way.start).expect("an exit names its start");
    let goals = if start.executor == Executor::Gathering {
        let directory = documents_directory(domain, env, task, asking.attempt.raw(), workspace);
        let name = start.gathers.as_deref().expect("a gathering names its goal recipe");
        let budget = find(&way.tasks, name).expect("a judged gathering names a recipe in its way").budget;
        milestone_goals(&way, &facts.title, &directory, goals, budget, domain.deployment().budgets)?
    } else {
        Box::default()
    };
    let Some(base) = domain.forge.copy_offer_base(task, asking.attempt.raw()) else {
        return Err(b"the copy isn't ready".as_slice().into());
    };
    match work::capture_exit(
        domain,
        env,
        decision,
        project,
        person,
        catalogue.origin(),
        way,
        goals,
        commit == base,
        facts.wake,
    ) {
        Ok(exit) => Ok(exit.offer),
        Err(why) => Err(tool_refusal_words(why)),
    }
}

fn documents_directory(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    attempt: u64,
    workspace: Option<&jig_domain_contract::parts::Preparation>,
) -> Box<[u8]> {
    if let Some(directory) = domain.push_claims.documents_directory(task, attempt) {
        return directory;
    }
    // A surviving attempt's documents directory is named by the same repository order.
    if let Some(preparation) = workspace
        && let Some(run) = super::run_workspace(domain, env, preparation)
        && let Some(item) = run.run.workspace.documents
    {
        return item.name;
    }
    default_directory()
}

fn default_directory() -> Box<[u8]> {
    forge::routing::documents_directory(1)
}

fn named(
    domain: &Domain,
    limits: &Limits,
    task: u64,
    attempt: u64,
    tag: u64,
    branch: &[u8],
    create: bool,
) -> Option<forge::Name> {
    domain.push_claims.named(&domain.forge, limits.forge.name_bytes, Attempt { task, attempt }, tag, branch, create)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::guides::{ATTEMPT, CHANNEL, claimed_in};
    use crate::{Event, Record, Request, StoreInput, StoreRequest, WorkerInput, WorkerRequest, Write};
    use skein_forge::api::Repository;
    use skein_lib::Token;
    use temper_engine_domain_translate::branch_what;

    fn test_workspace(provider: Repository, tag: u64, branch: &[u8]) -> ForgeWorkspace {
        ForgeWorkspace {
            repositories: Box::new([crate::ForgeRepository {
                copy: None,
                expected: None,
                prefixes: Box::new([]),
                delivers: false,
                save: None,
                tag,
                provider,
                name: b"repo".as_slice().into(),
                host: b"forge.example".as_slice().into(),
                owner: b"org".as_slice().into(),
                start: crate::ForgeStart::Base(b"main".as_slice().into()),
                push: Some(branch.into()),
                landing: None,
                delivered: None,
                pin: None,
                identity: 1,
            }]),
            ..ForgeWorkspace::default()
        }
    }

    #[test]
    fn the_documents_directory_skips_repository_names() {
        let provider = Repository { forge: 1, repository: 2 };
        let workspace = test_workspace(provider, 3, b"temper/7/g7");
        let [repository] = workspace.repositories.as_ref() else { panic!("one repository") };
        let mut first = repository.clone();
        first.name = b"documents".as_slice().into();
        let mut second = repository.clone();
        second.name = b"documents-2".as_slice().into();
        for (repositories, name) in [
            (&[][..], b"documents".as_slice()),
            (core::slice::from_ref(&first), b"documents-2".as_slice()),
            ([second, first.clone()].as_slice(), b"documents-3".as_slice()),
        ] {
            assert_eq!(
                forge::routing::documents_directory(
                    temper_engine_domain_procedures::workspace::documents::directory_index(repositories)
                )
                .as_ref(),
                name
            );
        }
    }

    #[test]
    fn only_a_gathering_checks_the_delivered_goals() {
        use crate::route::ways::tests::way_view_fixture;
        use temper_engine_step_kit::goal_hold;

        const HAND: &[u8] = b"land";
        const GATHER: &[u8] = b"milestone";
        const WHY: &[u8] = b"way `milestone` makes its goals from documents/goals.md, which you haven't written";
        let (mut domain, mut env) = way_view_fixture(Some(&[]));
        env.limits.tasks.spec_bytes = 16_384;
        let context = goal_hold::holder(Box::new([]));
        let base = [5; 32];
        let copy = forge::CopyRecord::new(context.task, forge::tag(1, 1), base);
        forge::step(
            &mut domain.forge,
            &env.with(env.limits.forge),
            forge::Event::Restore { record: forge::Stored::Copy(Box::new(copy)) },
            &mut Queue::uncapped(),
        );
        let asking =
            Asking { channel: CHANNEL, run: Token::new(context.task), attempt: Token::new(ATTEMPT), number: 1 };
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        let bad = goals::Delivery::Fault(goals::GoalsFault { line: 2, why: b"an unknown goal".as_slice().into() });
        for (way, delivered, refusal) in
            [(GATHER, goals::Delivery::None, Some(WHY)), (HAND, goals::Delivery::None, None), (HAND, bad, None)]
        {
            let facts = forge::OfferFacts {
                wake: false,
                finish: forge::FinishHook::None,
                hook: None,
                title: b"Checked edit".as_slice().into(),
                body: Box::default(),
                way: Some(way.into()),
            };
            let exit = offer_exit(&mut domain, &env, &mut decision, &context, asking, &facts, delivered, None, base);
            if let Some(words) = refusal {
                assert_eq!(exit.unwrap_err().as_ref(), words);
            } else {
                let exit = exit.expect("a handed change takes no goals");
                assert_eq!(exit.way.as_ref(), HAND);
                assert!(exit.goals.is_empty());
            }
        }
        crate::tests::accept_step(&mut domain, &env, decision);
    }

    #[test]
    fn a_push_is_admitted_only_after_its_record_commits() {
        let (mut domain, env, task) = claimed_in(jig_domain_link::Phase::Active);
        let branch = b"temper/7";
        let provider = Repository { forge: 1, repository: 2 };
        let asking = Asking { channel: CHANNEL, run: Token::new(task), attempt: Token::new(ATTEMPT), number: 1 };
        let tag = 3;
        let workspace = test_workspace(provider, tag, branch);
        keep(&mut domain, task, ATTEMPT, &workspace, false);
        let expected = Some([6; 32]);
        let commit = [7; 32];
        crate::step(
            &mut domain,
            &env,
            Event::Worker(WorkerInput::Ask {
                asking,
                decoded: Some(Box::new(crate::wire::Ask::Admit {
                    goals: goals::Delivery::NotRead,
                    documents_parent: None,
                    merge_base: None,
                    finish_hook: false,
                    claims: None,
                    documents: None,
                    tag,
                    branch: branch.as_slice().into(),
                    expected,
                    commit,
                    copy: Box::default(),
                })),
            }),
        );
        let mut out = Queue::uncapped();
        crate::release(&mut domain, &env, &mut out);
        let Some(Request::Store(StoreRequest::Commit { number, writes })) = out.pop() else {
            panic!("save before answer")
        };
        let name = forge::Name {
            forge: provider.forge,
            repository: provider.repository,
            what: branch_what(branch, env.limits.forge.name_bytes).unwrap(),
        };
        let mut saved = false;
        for write in &writes {
            if let Write::Save(Record::Forge { row }) = write
                && let forge::Stored::Writes(row) = row.as_ref()
            {
                assert_eq!(row.name, name);
                assert_eq!(
                    row.entries.as_ref(),
                    &[forge::Written {
                        delivery: None,
                        copy: None,
                        order: 1,
                        sender: forge::Sender::Attempt { task, attempt: ATTEMPT },
                        state: forge::WriteState::Admitted,
                        operation: forge::writes::Operation::Push { before: expected, after: commit },
                    }]
                );
                saved = true;
            }
        }
        assert!(saved, "the commit records this attempt's lease");
        crate::release(&mut domain, &env, &mut out);
        assert!(out.is_empty(), "the push must wait for the store's commit");
        crate::step(&mut domain, &env, Event::Store(StoreInput::Committed { number, fill: 0 }));
        crate::release(&mut domain, &env, &mut out);
        crate::release(&mut domain, &env, &mut out);
        assert_eq!(
            out.pop(),
            Some(Request::Worker(WorkerRequest::Deliver(Delivery::Host(Box::new(crate::HostDelivery::Asked {
                refused_at_fence: false,
                asking,
                answer: Answer::Admitted
            },)))))
        );
    }

    #[test]
    fn an_attempt_may_push_only_to_the_branch_its_workspace_names() {
        let provider = Repository { forge: 1, repository: 2 };
        let own = b"temper/7/s7";
        for (tag, asked) in [(3, b"temper/7/g7".as_slice()), (3, b"someone-elses-branch"), (4, own.as_slice())] {
            let (mut domain, env, task) = claimed_in(jig_domain_link::Phase::Active);
            let asking = Asking { channel: CHANNEL, run: Token::new(task), attempt: Token::new(ATTEMPT), number: 1 };
            keep(&mut domain, task, ATTEMPT, &test_workspace(provider, 3, own), false);
            crate::step(
                &mut domain,
                &env,
                Event::Worker(WorkerInput::Ask {
                    asking,
                    decoded: Some(Box::new(crate::wire::Ask::Admit {
                        goals: goals::Delivery::NotRead,
                        documents_parent: None,
                        merge_base: None,
                        finish_hook: false,
                        claims: None,
                        documents: None,
                        tag,
                        branch: asked.into(),
                        expected: Some([6; 32]),
                        commit: [7; 32],
                        copy: Box::default(),
                    })),
                }),
            );
            let mut out = Queue::uncapped();
            crate::release(&mut domain, &env, &mut out);
            // The refusal waits, as an admission does, for the store to commit the turn's account.
            if let Some(Request::Store(StoreRequest::Commit { number, .. })) = out.pop() {
                crate::step(&mut domain, &env, Event::Store(StoreInput::Committed { number, fill: 0 }));
                crate::release(&mut domain, &env, &mut out);
                crate::release(&mut domain, &env, &mut out);
            }
            let words = bytes::concat(&[b"this attempt may not push to ", asked]);
            assert_eq!(
                out.pop(),
                Some(Request::Worker(WorkerRequest::Deliver(Delivery::Host(Box::new(crate::HostDelivery::Asked {
                    refused_at_fence: false,
                    asking,
                    answer: Answer::Unadmitted { words }
                })))))
            );
        }
    }
}
