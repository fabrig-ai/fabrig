//! Ask a project's owners at the change's head (temper/docs/design/domain/forge/temper-dir.md, 5.1–5.2).
use super::{CHANGE_CODE, Domain, Env, Limits, forge, tasks};
use alloc::boxed::Box;
use jig_domain_contract::{Ask, Connector, Up, procedures, settings::PartyKind};
use jig_domain_core::{Event, Request};
use skein_forge::api::{Commit, Repository};
use skein_lib::{Decimal, Queue, ReplyTo, Token, Wall, bytes::concat};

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

#[expect(clippy::manual_find, reason = "the step walks the bounded delegates without a closure")]
fn delegate(parent: &tasks::RunContext, task: u64) -> Option<&tasks::DelegateState> {
    for child in &parent.delegates {
        if child.task == task {
            return Some(child);
        }
    }
    None
}

fn read_ask(
    domain: &Domain,
    parent: &tasks::RunContext,
    child: &tasks::DelegateState,
    since: Wall,
) -> Option<forge::OwnerAsk> {
    let row = domain.forge.change(parent.task)?;
    let project = domain.forge.repository(row.repository)?.project;
    if parent.project != project || !open(&child.phase) {
        return None;
    }
    let tasks::Executor::Person(_) = child.executor else { return None };
    let tasks::Contract::Approval { state, part: about } = &child.contract else { return None };
    if *about != part(domain, parent.task) {
        return None;
    }
    let head = state.strip_prefix(identity(project, row.repository, parent.task).as_ref())?.try_into().ok()?;
    Some(forge::OwnerAsk { task: child.task, revision: child.revisions.person, head, since })
}

fn open(phase: &tasks::Phase) -> bool {
    match phase {
        tasks::Phase::Waiting
        | tasks::Phase::Active(_)
        | tasks::Phase::Held { was: tasks::Was::Waiting | tasks::Was::Active(_), .. } => true,
        tasks::Phase::Closing(_) | tasks::Phase::Ended(_) | tasks::Phase::Held { was: tasks::Was::Closing(_), .. } => {
            false
        }
    }
}

/// Recovery uses the contract, not the delegate's title, role offer or position in the tree.
pub(in crate::route) fn recover(domain: &mut Domain, env: &Env<Limits>, change: u64, out: &mut Queue<forge::Request>) {
    let Some(row) = domain.forge.change(change) else { return };
    if row.owner_ask.is_some() || row.frozen() {
        return;
    }
    let head = row.change.last_head;
    let Some(parent) = domain.forge.procedure_context(change) else { return };
    let mut found = None;
    for child in &parent.delegates {
        if let Some(ask) = read_ask(domain, parent, child, env.wall) {
            found = Some(ask);
            break;
        }
    }
    if let Some(ask) = found {
        if Some(ask.head) == head {
            link(domain, env, change, ask, out);
        } else {
            cancel(domain, env, change, ask.task, b"its change has a new head");
        }
    }
}

fn has_person(domain: &mut Domain, env: &Env<Limits>, project: u32) -> bool {
    let connector = Connector(domain.config.forge_connector);
    let Some(roster) = super::project_roster(&mut domain.engine, env, connector, project) else { return false };
    for member in &roster.members {
        if member.role == jig_domain_contract::ops::Role::Owner && member.kind == PartyKind::Person {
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

#[expect(clippy::too_many_arguments, reason = "the owner approval request and its routing queues")]
pub(super) fn step(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut super::Decision,
    task: u64,
    head: Commit,
    what: &[u8],
    until: Wall,
    out: &mut Queue<forge::Request>,
) {
    let Some(context) = domain.forge.procedure_context(task) else { return };
    if context.executor != (tasks::Executor::Procedure { connector: domain.config.forge_connector, code: CHANGE_CODE })
    {
        return;
    }
    recover(domain, env, task, out);
    let Some(row) = domain.forge.change(task) else { return };
    let Some(repository) = domain.forge.repository(row.repository) else { return };
    let Some(pull) = row.pull else { return };
    if row.frozen() || row.change.last_head != Some(head) {
        return;
    }
    let project = repository.project;
    if !has_person(domain, env, project) {
        let number = Decimal::of(u64::from(project));
        let name = match domain.work_settings.project_name(project) {
            Some(name) => name,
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
    let row = domain.forge.change(task).expect("the roster exchange changed no work");
    if row.owner_ask.is_none() {
        let words = words(&row.title, head, pull, what);
        let words = forge::text::fit(&words, skein_lib::usize_of(env.limits.tasks.spec_bytes), "…".as_bytes());
        let state = concat(&[&identity(project, row.repository, task), &head]);
        if !make(domain, env, decision, task, words, state, out) {
            return;
        }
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
    words: Box<[u8]>,
    state: Box<[u8]>,
    out: &mut Queue<forge::Request>,
) -> bool {
    const REQUEST: Token = Token::new(0);
    let connector = Connector(domain.config.forge_connector);
    let up = Up::Procedures(procedures::Up::MakePersonApproval(Box::new(procedures::PersonApproval {
        request: REQUEST,
        task: change,
        address: tasks::PersonAddress::Role(0),
        words,
        state,
        part: part(domain, change),
    })));
    let mut outputs = super::step_engine(domain, env, Event::Connector(connector, up));
    let mut routed = Queue::uncapped();
    let mut result = None;
    for _ in 0..outputs.len() {
        let output = outputs.pop().expect("approval make output count");
        if let Request::Ask(source, Ask::Procedures(procedures::Ask::PersonQuestionMade { request: REQUEST, made })) =
            output
        {
            assert_eq!(source, connector, "approval request's connector");
            assert!(result.replace(made).is_none(), "one approval terminal");
        } else {
            routed.push(output);
        }
    }
    super::super::route_engine_requests(domain, env, decision, routed);
    let Ok(child) = result.expect("the procedures port answers an approval make") else { return false };
    let parent = domain.forge.procedure_context(change).expect("Jig told the procedure of its made delegate");
    let child = delegate(parent, child).expect("the made approval is in its requester context");
    let Some(ask) = read_ask(domain, parent, child, env.wall) else { return false };
    link(domain, env, change, ask, out);
    true
}

fn link(domain: &mut Domain, env: &Env<Limits>, change: u64, ask: forge::OwnerAsk, out: &mut Queue<forge::Request>) {
    // Keep reports in generation order: the linked ask replaces the wait that named only the owner role.
    forge::step(
        &mut domain.forge,
        &super::super::environment_forge(env),
        forge::Event::OwnerAskLinked { change, ask },
        out,
    );
}

pub(super) fn cancel(domain: &mut Domain, env: &Env<Limits>, change: u64, task: u64, reason: &[u8]) {
    let Some(parent) = domain.forge.procedure_context(change) else { return };
    let Some(child) = delegate(parent, task) else { return };
    if !open(&child.phase) {
        return;
    }
    let by = tasks::Party::Task(change);
    let reason = forge::text::fit(reason, skein_lib::usize_of(env.limits.tasks.result_bytes), b"");
    super::super::forge_procedure(
        domain,
        procedures::Up::Control {
            reply: ReplyTo::new(Token::new(u64::MAX)),
            by,
            control: procedures::Control::Cancel(tasks::Cancel { task, reason, grace: None, message: None }),
        },
    );
}
