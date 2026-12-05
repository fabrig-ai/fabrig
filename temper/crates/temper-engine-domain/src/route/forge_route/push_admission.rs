//! Admit a fenced attempt's pushes from its assigned workspace, and return
//! the answer after the record commits (temper/docs/design/domain/forge/writes.md, 2).
use super::super::work;
use super::documents;
use super::{Decision, Delivery, Domain, Env, ForgeWorkspace, Limits, List, Queue, branch_what, emit, forge};
use crate::wire::{Answer, Asking, goals};
use alloc::boxed::Box;
use skein_forge::api::{Commit, Repository};
use skein_lib::bytes;
use temper_engine_domain_translate::offered_goals::milestone_goals;
use temper_engine_domain_ways::work::offers::{Catalog, select_delivery_exit};
use temper_engine_domain_ways::work::{Refusal, tool_refusal_words};
use temper_protocol_ways::{Executor, Way, judgement::find};

#[derive(Hash, Debug)]
pub(crate) struct Claim {
    attempt: u64,
    destinations: Box<[Destination]>,
    documents: Option<forge::Name>,
    documents_directory: Option<Box<[u8]>>,
    copy: bool,
}

#[derive(Hash, Debug)]
struct Destination {
    tag: u64,
    repository: Repository,
    branch: Box<[u8]>,
    create_only: bool,
}

/// Keep only the destinations given to this attempt, not a second workspace.
/// Landing preparation names each prefix explicitly; a writable Base start
/// also lets checkout create that base if it is absent.
#[expect(clippy::manual_map, reason = "step code matches the optional assignment without closures")]
pub(crate) fn keep(domain: &mut Domain, task: u64, attempt: u64, workspace: &ForgeWorkspace, save: bool) {
    let mut destinations = List::uncapped();
    let mut copy = false;
    for item in &workspace.repositories {
        copy |= item.copy.is_some();
        if item.prefixes.is_empty() && item.push.is_none() {
            continue;
        }
        if item.prefixes.is_empty() {
            let push = item.push.as_ref().expect("writable item");
            add(&mut destinations, item, push, false);
            if let Some(copy) = &item.copy {
                add(&mut destinations, item, &copy.offer, false);
            }
            if let crate::ForgeStart::Base(base) = &item.start {
                add(&mut destinations, item, base, true);
            }
        } else {
            for branch in &item.prefixes {
                add(&mut destinations, item, branch, false);
            }
        }
        if save && let Some(branch) = &item.save {
            add(&mut destinations, item, branch, false);
        }
    }
    let documents = match &workspace.documents {
        Some(item) if item.writable => Some(
            documents::full_name(
                item.provider,
                item.destination.as_deref().unwrap_or(&item.reference),
                domain.limits.forge.name_bytes,
            )
            .expect("the assignment's full ref is bounded"),
        ),
        Some(_) | None => None,
    };
    if !destinations.is_empty() || documents.is_some() {
        let documents_directory = match &workspace.documents {
            Some(item) => Some(item.name.clone()),
            None => None,
        };
        domain
            .push_claims
            .insert(
                task,
                Claim { attempt, destinations: destinations.into_boxed(), documents, documents_directory, copy },
            )
            .expect("one workspace per live task");
    }
}

fn add(destinations: &mut List<Destination>, item: &crate::ForgeRepository, branch: &[u8], create_only: bool) {
    destinations
        .push(Destination { tag: item.tag, repository: item.provider, branch: branch.into(), create_only })
        .expect("destinations bounded by the assigned items");
}

pub(crate) fn forget(domain: &mut Domain, task: u64, attempt: u64) {
    if let Some(claim) = domain.push_claims.get(&task)
        && claim.attempt == attempt
    {
        drop(domain.push_claims.remove(&task));
    }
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
    workspace: Option<&jig_domain_contract::parts::Preparation>,
) {
    let task = asking.run.raw();
    let attempt = asking.attempt.raw();
    let sender = forge::Sender::Attempt { task, attempt };
    let documents = documents_destination(domain, task, attempt);
    if let Some(name) = &documents
        && domain.forge.documents_push_waiting(name, sender)
    {
        answer_ask(decision, env, asking, unadmitted(b"its documents' save hasn't said how it ended"));
        return;
    }
    if let Some(change) = change {
        let answer = if copy.offer.is_some() || copy.rewind {
            unadmitted(b"a documents push cannot write a copy or an offer")
        } else {
            admit_documents(
                domain,
                env,
                decision,
                documents,
                asking,
                tag,
                branch,
                expected,
                documents_parent,
                commit,
                change,
            )
        };
        answer_ask(decision, env, asking, answer);
        return;
    }
    if documents_parent.is_some() {
        answer_ask(decision, env, asking, unadmitted(b"only a documents push can carry a documents parent"));
        return;
    }
    let answer = if let Some(name) = named(domain, &env.limits, task, attempt, tag, branch, expected.is_none()) {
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
        let answer = match domain.forge.admit_worker_push(
            &env.with(env.limits.forge),
            &name,
            expected,
            commit,
            sender,
            copy,
            &mut out,
        ) {
            Ok(Some(offer)) => Answer::Offered { number: offer.number, way: offer.way, standing: offer.standing },
            Ok(None) => Answer::Admitted,
            Err(words) => Answer::Unadmitted { words },
        };
        super::outputs(domain, env, decision, &mut out);
        answer
    } else {
        let words = bytes::concat(&[b"this attempt may not push to ", branch]);
        let words = forge::text::fit(&words, skein_lib::usize_of(forge::EFFECT_ACCOUNT_BYTES), b"...");
        Answer::Unadmitted { words }
    };
    answer_ask(decision, env, asking, answer);
}

#[expect(clippy::too_many_arguments, reason = "the attempt and the push's proposed lease are fenced together")]
fn admit_documents(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    destination: Option<forge::Name>,
    asking: Asking,
    tag: u64,
    reference: &[u8],
    expected: Option<Commit>,
    documents_parent: Option<Commit>,
    commit: Commit,
    change: forge::DocumentsChange,
) -> Answer {
    let task = asking.run.raw();
    let attempt = asking.attempt.raw();
    let Some(name) = destination else {
        return unadmitted(b"this task's attempt has no writable documents assignment");
    };
    if tag != forge::tag(name.forge, name.repository)
        || branch_what(reference, env.limits.forge.name_bytes).as_ref() != Some(&name.what)
    {
        return unadmitted(b"this documents reference is not assigned to the task's attempt");
    }
    let mut out = Queue::uncapped();
    let sender = forge::Sender::Attempt { task, attempt };
    let answer = match domain.forge.admit_documents_push(
        &env.limits.forge,
        &name,
        expected,
        documents_parent,
        commit,
        sender,
        change,
        &mut out,
    ) {
        Ok(()) => Answer::Admitted,
        Err(words) => Answer::Unadmitted { words },
    };
    super::outputs(domain, env, decision, &mut out);
    answer
}

pub(crate) fn documents_destination(domain: &Domain, task: u64, attempt: u64) -> Option<forge::Name> {
    match domain.push_claims.get(&task) {
        Some(claim) if claim.attempt == attempt => claim.documents.clone(),
        Some(_) => None,
        None => documents::reattached(
            &domain.forge,
            domain.claimed_run(task, attempt)?.project,
            task,
            domain.limits.forge.name_bytes,
            attempt,
        ),
    }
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
    let answer = if let Some(name) = documents_destination(domain, task, attempt) {
        match domain.forge.tell_documents_push(
            env.wall,
            &name,
            forge::Sender::Attempt { task, attempt },
            outcome,
            phase,
            &mut out,
        ) {
            Ok(()) => Answer::Kept,
            Err(words) => unadmitted(words),
        }
    } else {
        unadmitted(b"no documents push awaits its end")
    };
    if out.is_empty() {
        let delivery = Delivery::Host(Box::new(crate::HostDelivery::Asked { refused_at_fence: false, asking, answer }));
        let _sent = crate::domain::now(domain, crate::boundary::delivery_output(delivery));
    } else {
        super::outputs(domain, env, decision, &mut out);
        answer_ask(decision, env, asking, answer);
    }
}

fn unadmitted(words: &[u8]) -> Answer {
    Answer::Unadmitted { words: words.into() }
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
    unadmitted(b"this attempt has no such offer ref")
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
        milestone_goals(&way, &facts.title, &directory, goals, budget)?
    } else {
        Box::default()
    };
    let Some(base) = domain.forge.copy_offer_base(task, asking.attempt.raw()) else {
        return Err(b"the copy isn't ready".as_slice().into());
    };
    match work::capture_exit(domain, env, decision, project, person, catalogue.origin(), way, goals, commit == base) {
        Ok(exit) => Ok(exit.offer),
        Err(why) => Err(tool_refusal_words(why)),
    }
}

/// The file hand belongs to the attempt assigned the holder's own copy, not
/// to a delegate with its own writable repository or a read-only copy.
pub(crate) fn hand_claim(domain: &Domain, task: u64, attempt: u64) -> bool {
    match domain.push_claims.get(&task) {
        Some(claim) => claim.attempt == attempt && claim.copy,
        // Reattached attempts have a live proof and the forge's durable copy turn.
        None => domain.claimed_run(task, attempt).is_some(),
    }
}

pub(crate) fn has_claim(domain: &Domain, task: u64, attempt: u64) -> bool {
    if let Some(claim) = domain.push_claims.get(&task) { claim.attempt == attempt } else { false }
}

pub(super) fn file_numbers(workspace: &ForgeWorkspace) -> Option<Box<[u64]>> {
    let files = workspace.files.as_ref()?;
    let mut numbers = List::with_capacity(u32::try_from(files.waiting.len()).expect("bounded files item"));
    for file in &files.waiting {
        numbers.push(file.number).expect("one number per waiting file");
    }
    Some(numbers.into_boxed())
}

/// The fleet has fenced this ask. A reattached attempt has no local push Claim,
/// but keeps the same files item in the copy's durable claim.
pub(crate) fn sent_files(domain: &Domain, task: u64, attempt: u64) -> Option<&[u64]> {
    if let Some(claim) = domain.push_claims.get(&task)
        && claim.attempt != attempt
    {
        return None;
    }
    domain.forge.copy(task)?.file_assignment(attempt)
}

fn documents_directory(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    attempt: u64,
    workspace: Option<&jig_domain_contract::parts::Preparation>,
) -> Box<[u8]> {
    if let Some(claim) = domain.push_claims.get(&task)
        && claim.attempt == attempt
    {
        return if let Some(directory) = &claim.documents_directory { directory.clone() } else { default_directory() };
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
    if let Some(claim) = domain.push_claims.get(&task) {
        if claim.attempt == attempt {
            for destination in &claim.destinations {
                if destination.tag == tag
                    && destination.branch.as_ref() == branch
                    && (!destination.create_only || create)
                {
                    let Repository { forge, repository } = destination.repository;
                    return Some(forge::Name {
                        forge,
                        repository,
                        what: branch_what(branch, limits.forge.name_bytes)?,
                    });
                }
            }
        }
        return None;
    }
    // A reattached attempt is not assigned again. Its durable connector hold
    // is evidence for this exact destination, not for any other branch in the repository.
    let (forge, repository) = forge::untag(tag)?;
    let name = forge::Name { forge, repository, what: branch_what(branch, limits.forge.name_bytes)? };
    let hold = domain.forge.hold(&name)?;
    if hold.writer == Some(forge::Writer::Run { task, attempt }) {
        return Some(name);
    }
    for writer in &hold.design_writers {
        if writer.task == task && writer.attempt == attempt && !writer.rereading {
            return Some(name);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::guides::{ATTEMPT, CHANNEL, claimed_in};
    use crate::{Event, Record, Request, StoreInput, StoreRequest, WorkerInput, WorkerRequest, Write};
    use skein_lib::Token;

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
    fn an_offer_destination_belongs_only_to_the_assigned_attempt() {
        let (mut domain, env) = crate::tests::resume_fixture::root();
        let tag = 3;
        let task = 7;
        let attempt = 1;
        let offer = b"temper/7/o7";
        let mut workspace = test_workspace(Repository { forge: 1, repository: 2 }, tag, b"temper/7/p7");
        workspace.repositories[0].copy = Some(Box::new(forge::workspace::CopyCheckout {
            copy_head: [1; 32],
            offer: offer.as_slice().into(),
            offer_head: [2; 32],
            due: None,
        }));
        keep(&mut domain, task, attempt, &workspace, true);
        assert!(named(&domain, &env.limits, task, attempt, tag, offer, false).is_some());
        assert!(named(&domain, &env.limits, task, attempt + 1, tag, offer, false).is_none());
        assert!(named(&domain, &env.limits, task + 1, attempt, tag, offer, false).is_none());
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
                    documents: None,
                    tag,
                    branch: branch.as_slice().into(),
                    expected,
                    commit,
                    copy: forge::CopyPush::default(),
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
}
