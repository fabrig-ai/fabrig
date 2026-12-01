//! Ask a project's owners at the change's head (temper/docs/design/domain/forge/temper-dir.md, 5.1–5.2).
use super::{CHANGE_CODE, Domain, Env, Limits, forge, people, tasks};
use alloc::boxed::Box;
use jig_domain_contract::{Connector, Up, procedures};
use skein_forge::api::{Commit, Repository};
use skein_lib::{Decimal, ReplyTo, Wall, bytes::concat};

const STATE_KIND: &[u8] = b"t-owner1\0";

fn identity(project: u32, repository: Repository, change: u64) -> Box<[u8]> {
    concat(&[
        STATE_KIND,
        &project.to_be_bytes(),
        &repository.forge.to_be_bytes(),
        &repository.repository.to_be_bytes(),
        &change.to_be_bytes(),
    ])
}

fn part(domain: &Domain, change: u64) -> tasks::Part {
    tasks::Part {
        connector: domain.config.forge_connector,
        kind: tasks::PartKind::Procedure,
        key: tasks::PartKey::Number(change),
    }
}

fn read_ask(domain: &Domain, change: u64, child: u64, since: Wall) -> Option<forge::OwnerAsk> {
    let row = domain.forge.change(change)?;
    let project = domain.forge.repository(row.repository)?.project;
    let task = domain.tasks().task(child)?;
    if task.project != project || task.requester != tasks::Party::Task(change) || !open(task) {
        return None;
    }
    let tasks::Executor::Person(_) = task.executor else { return None };
    let tasks::Contract::Approval { state, part: about } = &task.contract else { return None };
    if *about != part(domain, change) {
        return None;
    }
    let head = state.strip_prefix(identity(project, row.repository, change).as_ref())?.try_into().ok()?;
    Some(forge::OwnerAsk { task: child, revision: task.revisions.person, head, since })
}

fn open(task: &tasks::TaskRecord) -> bool {
    match task.phase {
        tasks::Phase::Waiting
        | tasks::Phase::Active(_)
        | tasks::Phase::Held { was: tasks::Was::Waiting | tasks::Was::Active(_), .. } => true,
        tasks::Phase::Closing(_) | tasks::Phase::Ended(_) | tasks::Phase::Held { was: tasks::Was::Closing(_), .. } => {
            false
        }
    }
}

/// Recovery uses the contract, not the delegate's title, role offer or position in the tree.
pub(in crate::route) fn recover(domain: &mut Domain, env: &Env<Limits>, decision: &mut super::Decision, change: u64) {
    let Some(row) = domain.forge.change(change) else { return };
    if row.owner_ask.is_some() || row.frozen() {
        return;
    }
    let head = row.change.last_head;
    let Some(parent) = domain.tasks().task(change) else { return };
    let mut found = None;
    for child in &parent.delegates {
        if let Some(ask) = read_ask(domain, change, *child, env.wall) {
            found = Some(ask);
            break;
        }
    }
    if let Some(ask) = found {
        if Some(ask.head) == head {
            super::super::forge_event(domain, env, decision, forge::Event::OwnerAskLinked { change, ask });
        } else {
            cancel(domain, env, change, ask.task, b"its change has a new head");
        }
    }
}

fn has_person(domain: &Domain, project: u32) -> bool {
    let people = &domain.core().people;
    let Some(members) = people.project_members(project) else { return false };
    for member in members {
        if member.role == people::Role::Owner && people.kind(member.person) == Some(people::Kind::Person) {
            return true;
        }
    }
    false
}

fn words(title: &[u8], head: Commit, pull: u64, what: &[u8]) -> Box<[u8]> {
    let mut short = [0; 12];
    for (chars, byte) in short.as_chunks_mut::<2>().0.iter_mut().zip(&head) {
        *chars = [skein_lib::bytes::hex_digit(*byte >> 4), skein_lib::bytes::hex_digit(*byte)];
    }
    concat(&[
        b"Approve this change's landing as an owner?\n\n\"",
        title,
        b"\" touches ",
        what,
        b". Its head is ",
        &short,
        b", pull request #",
        Decimal::of(pull).as_bytes(),
        b".",
    ])
}

pub(super) fn step(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut super::Decision,
    task: u64,
    head: Commit,
    what: &[u8],
    until: Wall,
) {
    let Some((connector, code, _)) = domain.tasks().procedure_due(task) else { return };
    if (connector, code) != (domain.config.forge_connector, CHANGE_CODE) {
        return;
    }
    recover(domain, env, decision, task);
    let Some(row) = domain.forge.change(task) else { return };
    let Some(repository) = domain.forge.repository(row.repository) else { return };
    let Some(pull) = row.pull else { return };
    if row.frozen() || row.change.last_head != Some(head) {
        return;
    }
    let project = repository.project;
    if !has_person(domain, project) {
        let number = Decimal::of(u64::from(project));
        let name = match domain.core().project_name(project) {
            Some(name) => name.as_bytes(),
            None => number.as_bytes(),
        };
        let words = concat(&[
            b"no person owns project ",
            name,
            b", so no one can sign this change's landing, which touches ",
            what,
            b"; make a person its owner, then release",
        ]);
        super::super::forge_event(domain, env, decision, forge::Event::OwnerAskUnavailable { task, words });
        return;
    }
    if row.owner_ask.is_none() {
        let words = words(&row.title, head, pull, what);
        let spec = tasks::Spec {
            words: forge::text::fit(&words, skein_lib::usize_of(env.limits.tasks.spec_bytes), "…".as_bytes()),
            job: None,
            asks: false,
            parameters: Box::new([]),
            inputs: Box::new([]),
        };
        let contract = tasks::Contract::Approval {
            state: concat(&[&identity(project, row.repository, task), &head]),
            part: part(domain, task),
        };
        make(domain, env, decision, task, spec, contract);
    }
    super::change_decision(domain, env, task, super::forge_change::Decision::Wait { until: Some(until) });
}

/// The seed, making and link are all continuations of this root decision. The
/// procedure's ordinary wait goes on only after jig has assigned the revision.
fn make(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut super::Decision,
    change: u64,
    spec: tasks::Spec,
    contract: tasks::Contract,
) {
    let Some(context) = domain.engine.task_delegation(change) else { return };
    let Some(seed) =
        super::super::seeds::forge_reply(domain, env, procedures::SeedAsk::ApplicationDelegate { task: change })
    else {
        return;
    };
    let child = seed.number();
    let Ok(make) = seed.person(change, &context, tasks::PersonAddress::Role(0), spec, contract) else { return };
    if domain.engine.check_make(&crate::core_limits(&env.limits), &make).is_err() {
        return;
    }
    let connector = Connector(domain.config.forge_connector);
    let input = jig_domain_core::Event::Connector(connector, Up::Procedures(make));
    let routed = super::step_engine(domain, env, input);
    super::super::route_engine_requests(domain, env, decision, routed);
    if let Some(ask) = read_ask(domain, change, child, env.wall) {
        super::super::forge_event(domain, env, decision, forge::Event::OwnerAskLinked { change, ask });
    }
}

pub(super) fn cancel(domain: &mut Domain, env: &Env<Limits>, change: u64, task: u64, reason: &[u8]) {
    let Some(child) = domain.tasks().task(task) else { return };
    if child.requester != tasks::Party::Task(change) || !open(child) {
        return;
    }
    let by = tasks::Party::Task(change);
    let reason = forge::text::fit(reason, skein_lib::usize_of(env.limits.tasks.result_bytes), b"");
    super::super::forge_procedure(
        domain,
        procedures::Up::Control {
            reply: ReplyTo::new(skein_lib::Token::new(u64::MAX)),
            by,
            control: procedures::Control::Cancel(tasks::Cancel { task, reason, grace: None, message: None }),
        },
    );
}
