//! Person tasks for approval at a change's head (temper/docs/design/domain/forge/temper-dir.md, 5.1–5.2, and temper/docs/design/domain/forge/change/direct.md, 5).
use super::{CHANGE_CODE, Domain, Env, Limits, forge, tasks};
use alloc::boxed::Box;
use jig_domain_contract::{Ask, Connector, Up, procedures, settings::PartyKind};
use jig_domain_core::{Event, Request};
use skein_forge::api::{Commit, Repository};
use skein_lib::{Decimal, List, Queue, ReplyTo, Token, Wall, bytes::concat};

const OWNER_STATE: &[u8] = b"t-owner1\0";
const RULE_STATE: &[u8] = b"t-approv1\0";

#[derive(Clone, Copy, Debug)]
enum Kind {
    Owner,
    Rule(forge::ApprovalKey),
}

impl Kind {
    const fn role(self) -> u32 {
        match self {
            Self::Owner => 0,
            Self::Rule(key) => key.role,
        }
    }

    fn state(self, project: u32, repository: Repository, change: u64, head: Commit) -> Box<[u8]> {
        match self {
            Self::Owner => concat(&[&identity(OWNER_STATE, project, repository, change), &head]),
            Self::Rule(key) => concat(&[
                &identity(RULE_STATE, project, repository, change),
                &key.scope.to_be_bytes(),
                &key.rule.to_be_bytes(),
                &key.role.to_be_bytes(),
                &head,
            ]),
        }
    }
}

fn identity(kind: &[u8], project: u32, repository: Repository, change: u64) -> Box<[u8]> {
    concat(&[
        kind,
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
) -> Option<(Kind, forge::OwnerAsk)> {
    let row = domain.forge.change(parent.task)?;
    let project = domain.forge.repository(row.repository)?.project;
    if parent.project != project || !open(&child.phase) {
        return None;
    }
    let tasks::Executor::Person(tasks::PersonAddress::Role(address_role)) = child.executor else { return None };
    let tasks::Contract::Approval { state, part: about } = &child.contract else { return None };
    if *about != part(domain, parent.task) {
        return None;
    }
    let (kind, head) =
        if let Some(head) = state.strip_prefix(identity(OWNER_STATE, project, row.repository, parent.task).as_ref()) {
            (Kind::Owner, head)
        } else if row.direct {
            let prefix = identity(RULE_STATE, project, row.repository, parent.task);
            let (scope, suffix) = state.strip_prefix(prefix.as_ref())?.split_first_chunk::<4>()?;
            let (number, suffix) = suffix.split_first_chunk::<4>()?;
            let (role, head) = suffix.split_first_chunk::<4>()?;
            let key = forge::ApprovalKey {
                scope: u32::from_be_bytes(*scope),
                rule: u32::from_be_bytes(*number),
                role: u32::from_be_bytes(*role),
            };
            (Kind::Rule(key), head)
        } else {
            return None;
        };
    if kind.role() != address_role {
        return None;
    }
    Some((
        kind,
        forge::OwnerAsk { task: child.task, revision: child.revisions.person, head: head.try_into().ok()?, since },
    ))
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
    if row.frozen() || (!row.direct && row.owner_ask.is_some()) {
        return;
    }
    let head = row.change.last_head;
    let direct = row.direct;
    let Some(parent) = domain.forge.procedure_context(change) else { return };
    let mut found = List::uncapped();
    for child in &parent.delegates {
        if let Some((kind, ask)) = read_ask(domain, parent, child, env.wall) {
            found.push((kind, ask)).expect("bounded delegates");
        }
    }
    for (kind, ask) in found.into_boxed() {
        if Some(ask.head) == head {
            link(domain, env, change, kind, ask, out);
        } else {
            let reason = if !direct {
                Box::from(b"its change has a new head".as_slice())
            } else if let Some(head) = head {
                concat(&[b"its change has a new head, ", &short(head)])
            } else {
                Box::from(b"its change no longer has that head".as_slice())
            };
            cancel(domain, env, change, ask.task, &reason);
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

fn short(head: Commit) -> [u8; 12] {
    let mut short = [0; 12];
    for (chars, byte) in short.as_chunks_mut::<2>().0.iter_mut().zip(&head) {
        *chars = [skein_lib::bytes::hex_digit(*byte >> 4), skein_lib::bytes::hex_digit(*byte)];
    }
    short
}

fn owner_words(row: &forge::ChangeRow, head: Commit, what: &[u8]) -> Option<Box<[u8]>> {
    let where_ = if row.direct {
        concat(&[b", on ", &row.branch])
    } else {
        concat(&[b", pull request #", Decimal::of(row.pull?).as_bytes()])
    };
    Some(concat(&[
        b"Approve this change's landing as an owner?\n\n\"",
        &row.title,
        b"\" touches ",
        what,
        b". Its head is ",
        &short(head),
        &where_,
        b".",
    ]))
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
    if row.frozen() || row.change.last_head != Some(head) || (!row.direct && row.pull.is_none()) {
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
        let Some(words) = owner_words(row, head, what) else { return };
        if !make(domain, env, decision, task, Kind::Owner, words, out) {
            return;
        }
    }
    super::change_decision(domain, env, task, super::forge_change::Decision::Wait { until: Some(until) });
}

pub(super) fn rule(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut super::Decision,
    task: u64,
    asked: (Commit, forge::ApprovalKey, u32),
    out: &mut Queue<forge::Request>,
) {
    let Some(context) = domain.forge.procedure_context(task) else { return };
    if context.executor != (tasks::Executor::Procedure { connector: domain.config.forge_connector, code: CHANGE_CODE })
    {
        return;
    }
    recover(domain, env, task, out);
    let (head, key, people) = asked;
    let Some(row) = domain.forge.change(task) else { return };
    if !row.direct || row.frozen() || row.change.last_head != Some(head) {
        return;
    }
    if let Some(approvals) = &row.direct_approvals
        && approvals.asking(key)
    {
        return;
    }
    let role = forge::role_name(key.role);
    let words = concat(&[
        b"Approve this change's landing as ",
        &role,
        b"?\n\n\"",
        &row.title,
        b"\" asks for ",
        Decimal::of(u64::from(people)).as_bytes(),
        b" approvals by people holding ",
        &role,
        b". Its head is ",
        &short(head),
        b", on ",
        &row.branch,
        b".",
    ]);
    make(domain, env, decision, task, Kind::Rule(key), words, out);
}

/// The seed, making and link are all continuations of this root decision. The
/// procedure's ordinary wait goes on only after jig has assigned the revision.
fn make(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut super::Decision,
    change: u64,
    kind: Kind,
    words: Box<[u8]>,
    out: &mut Queue<forge::Request>,
) -> bool {
    const REQUEST: Token = Token::new(0);
    let Some(row) = domain.forge.change(change) else { return false };
    let Some(repository) = domain.forge.repository(row.repository) else { return false };
    let Some(head) = row.change.last_head else { return false };
    let state = kind.state(repository.project, row.repository, change, head);
    let words = forge::text::fit(&words, skein_lib::usize_of(env.limits.tasks.spec_bytes), "…".as_bytes());
    let connector = Connector(domain.config.forge_connector);
    let up = Up::Procedures(procedures::Up::MakePersonApproval(Box::new(procedures::PersonApproval {
        request: REQUEST,
        task: change,
        address: tasks::PersonAddress::Role(kind.role()),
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
    let Some((kind, ask)) = read_ask(domain, parent, child, env.wall) else { return false };
    link(domain, env, change, kind, ask, out);
    true
}

fn link(
    domain: &mut Domain,
    env: &Env<Limits>,
    change: u64,
    kind: Kind,
    ask: forge::OwnerAsk,
    out: &mut Queue<forge::Request>,
) {
    let event = match kind {
        Kind::Owner => forge::Event::OwnerAskLinked { change, ask },
        Kind::Rule(key) => forge::Event::RuleApprovalLinked { change, key, ask },
    };
    // Keep reports in generation order: the linked ask replaces the wait that named only the owner role.
    forge::step(&mut domain.forge, &super::super::environment_forge(env), event, out);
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
