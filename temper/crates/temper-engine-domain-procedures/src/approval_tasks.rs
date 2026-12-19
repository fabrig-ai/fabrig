//! Person tasks for approval at a change's head.
use alloc::boxed::Box;
use jig_domain_contract::{
    Ask, Connector, Up, effects,
    ops::Role,
    procedures,
    settings::{PartyKind, Roster},
};
use jig_domain_core::{self as core, Request};
use jig_domain_core_vocabulary::tasks;
use skein_forge::api::{Commit, Repository};
use skein_lib::{Decimal, Env, List, Queue, ReplyTo, Token, Wall, bytes::concat};
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::{Limits, environment_core};
use temper_engine_domain_translate::CHANGE_CODE;

const OWNER_STATE: &[u8] = b"t-owner1\0";
const RULE_STATE: &[u8] = b"t-approv1\0";

#[derive(Clone, Copy, Debug)]
pub enum Kind {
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

fn part(connector: u16, change: u64) -> tasks::Part {
    tasks::Part { connector, kind: tasks::PartKind::Procedure, key: tasks::PartKey::Number(change) }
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
    forge: &forge::Domain,
    connector: u16,
    parent: &tasks::RunContext,
    child: &tasks::DelegateState,
    since: Wall,
) -> Option<(Kind, forge::OwnerAsk)> {
    let row = forge.change(parent.task)?;
    let project = forge.repository(row.repository)?.project;
    if parent.project != project || !open(&child.phase) {
        return None;
    }
    let tasks::Executor::Person(tasks::PersonAddress::Role(address_role)) = child.executor else { return None };
    let tasks::Contract::Approval { state, part: about } = &child.contract else { return None };
    if *about != part(connector, parent.task) {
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

#[derive(Debug)]
pub enum Recovery {
    Link { kind: Kind, ask: forge::OwnerAsk },
    Cancel { task: u64, reason: Box<[u8]> },
}

/// Recovery uses the contract, not the delegate's title, role offer or position in the tree.
#[must_use]
pub fn recovery(forge: &forge::Domain, connector: u16, change: u64, now: Wall) -> List<Recovery> {
    let mut found = List::uncapped();
    let Some(row) = forge.change(change) else { return found };
    if row.frozen() || (!row.direct && row.owner_ask.is_some()) {
        return found;
    }
    let head = row.change.last_head;
    let direct = row.direct;
    let Some(parent) = forge.procedure_context(change) else { return found };
    for child in &parent.delegates {
        if let Some((kind, ask)) = read_ask(forge, connector, parent, child, now) {
            if Some(ask.head) == head {
                found.push(Recovery::Link { kind, ask }).expect("bounded delegates");
            } else {
                let reason = if !direct {
                    Box::from(b"its change has a new head".as_slice())
                } else if let Some(head) = head {
                    concat(&[b"its change has a new head, ", &short(head)])
                } else {
                    Box::from(b"its change no longer has that head".as_slice())
                };
                found.push(Recovery::Cancel { task: ask.task, reason }).expect("bounded delegates");
            }
        }
    }
    found
}

#[must_use]
pub fn is_change(forge: &forge::Domain, connector: u16, task: u64) -> bool {
    let Some(context) = forge.procedure_context(task) else { return false };
    context.executor == (tasks::Executor::Procedure { connector, code: CHANGE_CODE })
}

#[must_use]
pub fn owner_project(forge: &forge::Domain, task: u64, head: Commit) -> Option<u32> {
    let row = forge.change(task)?;
    let repository = forge.repository(row.repository)?;
    if row.frozen() || row.change.last_head != Some(head) || (!row.direct && row.pull.is_none()) {
        return None;
    }
    Some(repository.project)
}

#[must_use]
pub fn has_owner(roster: Option<&Roster>) -> bool {
    let Some(roster) = roster else { return false };
    for member in &roster.members {
        if member.role == Role::Owner && member.kind == PartyKind::Person {
            return true;
        }
    }
    false
}

#[must_use]
pub fn unavailable(task: u64, project: u32, name: Option<&[u8]>, what: &[u8]) -> forge::Event {
    let number = Decimal::of(u64::from(project));
    let name = match name {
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
    forge::Event::OwnerAskUnavailable { task, words }
}

fn short(head: Commit) -> [u8; 12] {
    let mut short = [0; 12];
    for (chars, byte) in short.as_chunks_mut::<2>().0.iter_mut().zip(&head) {
        *chars = [skein_lib::bytes::hex_digit(*byte >> 4), skein_lib::bytes::hex_digit(*byte)];
    }
    short
}

#[must_use]
pub fn owner_words(row: &forge::ChangeRow, head: Commit, what: &[u8]) -> Option<Box<[u8]>> {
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

#[must_use]
pub fn rule_words(row: &forge::ChangeRow, asked: (Commit, forge::ApprovalKey, u32)) -> Option<Box<[u8]>> {
    let (head, key, people) = asked;
    if !row.direct || row.frozen() || row.change.last_head != Some(head) {
        return None;
    }
    if let Some(approvals) = &row.direct_approvals
        && approvals.asking(key)
    {
        return None;
    }
    let role = forge::role_name(key.role);
    Some(concat(&[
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
    ]))
}

const REQUEST: Token = Token::new(0);

#[must_use]
pub fn request(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    change: u64,
    kind: Kind,
    words: Box<[u8]>,
) -> Option<Up> {
    let row = forge.change(change)?;
    let repository = forge.repository(row.repository)?;
    let head = row.change.last_head?;
    let state = kind.state(repository.project, row.repository, change, head);
    let words = forge::text::fit(&words, skein_lib::usize_of(env.limits.tasks.spec_bytes), "…".as_bytes());
    Some(Up::Procedures(procedures::Up::MakePersonApproval(Box::new(procedures::PersonApproval {
        request: REQUEST,
        task: change,
        address: tasks::PersonAddress::Role(kind.role()),
        words,
        state,
        part: part(connector, change),
    }))))
}

/// Separate the approval terminal from the requests the root still has to route.
#[must_use]
pub fn made(
    connector: Connector,
    mut outputs: Queue<Request>,
) -> (Option<Result<u64, procedures::PersonQuestionRefused>>, Queue<Request>) {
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
    (result, routed)
}

#[must_use]
pub fn made_link(forge: &forge::Domain, connector: u16, change: u64, child: u64, now: Wall) -> Option<forge::Event> {
    let parent = forge.procedure_context(change).expect("Jig told the procedure of its made delegate");
    let child = delegate(parent, child).expect("the made approval is in its requester context");
    let (kind, ask) = read_ask(forge, connector, parent, child, now)?;
    Some(linked(change, kind, ask))
}

#[must_use]
pub fn linked(change: u64, kind: Kind, ask: forge::OwnerAsk) -> forge::Event {
    match kind {
        Kind::Owner => forge::Event::OwnerAskLinked { change, ask },
        Kind::Rule(key) => forge::Event::RuleApprovalLinked { change, key, ask },
    }
}

#[must_use]
pub fn cancel(
    forge: &forge::Domain,
    env: &Env<Limits>,
    change: u64,
    task: u64,
    reason: &[u8],
) -> Option<procedures::Up> {
    let parent = forge.procedure_context(change)?;
    let child = delegate(parent, task)?;
    if !open(&child.phase) {
        return None;
    }
    let by = tasks::Party::Task(change);
    let reason = forge::text::fit(reason, skein_lib::usize_of(env.limits.tasks.result_bytes), b"");
    Some(procedures::Up::Control {
        reply: ReplyTo::new(Token::new(u64::MAX)),
        by,
        control: procedures::Control::Cancel(tasks::Cancel { task, reason, grace: None, message: None }),
    })
}

#[must_use]
pub fn address(forge: &forge::Domain, task: u64) -> Option<(u32, u64, Option<forge::ApprovalKey>)> {
    for (_, row) in forge.changes() {
        if let Some(ask) = row.owner_ask
            && ask.task == task
        {
            return Some((forge.repository(row.repository)?.project, row.task, None));
        }
        if let Some(approvals) = &row.direct_approvals
            && let Some(entry) = approvals.asked(task)
        {
            return Some((forge.repository(row.repository)?.project, row.task, Some(entry.key)));
        }
    }
    None
}

#[must_use]
pub fn eligible(roster: &Roster, party: u64, key: Option<forge::ApprovalKey>) -> bool {
    let role = if let Some(key) = key { key.role } else { Role::Owner.number() };
    for member in &roster.members {
        if member.number == party && member.kind == PartyKind::Person && member.role.number() == role {
            return true;
        }
    }
    false
}

#[must_use]
pub fn already_approved(forge: &forge::Domain, change: u64, key: Option<forge::ApprovalKey>, party: u64) -> bool {
    if let Some(key) = key
        && let Some(row) = forge.change(change)
        && let Some(head) = row.change.last_head
        && let Some(approvals) = &row.direct_approvals
    {
        return approvals.approved(key, head, party);
    }
    false
}

#[must_use]
pub fn ended(forge: &forge::Domain, record: &core::Record) -> Option<forge::Event> {
    let core::Record::Tasks(tasks::Stored::Ended(task)) = record else { return None };
    let tasks::Party::Task(change) = task.requester else { return None };
    let row = forge.change(change)?;
    let ask = if let Some(ask) = row.owner_ask
        && ask.task == task.number
    {
        ask
    } else if let Some(approvals) = &row.direct_approvals
        && let Some(entry) = approvals.asked(task.number)
    {
        entry.ask
    } else {
        return None;
    };
    if row.change.last_head != Some(ask.head) {
        return None;
    }
    let tasks::Phase::Ended(end) = &task.phase else { return None };
    let end = match end {
        tasks::Ending::Done(result) => {
            let tasks::TaskResult::Approved { .. } = result else { return None };
            let answer = task.person_answer()?;
            forge::OwnerAskEnd::Approved { by: answer.by, at: answer.at }
        }
        tasks::Ending::Failed { reason } => {
            task.person_answer()?;
            forge::OwnerAskEnd::Declined { words: reason.clone() }
        }
        tasks::Ending::Cancelled { .. } => forge::OwnerAskEnd::Cancelled,
    };
    Some(forge::Event::OwnerAskEnded { change, task: task.number, end })
}

pub fn project_roster(
    engine: &mut jig_domain_core::Engine,
    env: &Env<Limits>,
    connector: Connector,
    project: u32,
) -> Option<Roster> {
    const REQUEST: Token = Token::new(0);
    let up = Up::Effects(effects::Up::ProjectRoster { request: REQUEST, project });
    let mut output = Queue::uncapped();
    core::step(engine, &environment_core(env), core::Event::Connector(connector, up), &mut output);
    let Some(Request::Ask(source, Ask::Effects(effects::Ask::ProjectRoster { request: REQUEST, facts }))) =
        output.pop()
    else {
        unreachable!("a roster answers its own request");
    };
    assert_eq!(source, connector, "roster request's connector");
    assert!(output.is_empty(), "the roster exchange advances no work");
    facts
}

#[cfg(test)]
mod words_tests {
    use super::*;
    use temper_engine_step_kit::change_row::change_row;

    const HEAD: Commit = [0xab; 32];
    const KEY: forge::ApprovalKey = forge::ApprovalKey { scope: 5, rule: 2, role: 1 };

    fn direct_row() -> forge::ChangeRow {
        let mut row = change_row(Some(7));
        row.direct = true;
        row.title = b"Add a file".as_slice().into();
        row.branch = b"temper/1/c2".as_slice().into();
        row.change.last_head = Some(HEAD);
        row
    }

    /// A direct change's ask names its head and branch, where a pull request's names the pull; a rule's ask also
    /// names the role and how many approvals it asks, and is made once for the rule at the head.
    #[test]
    fn an_ask_names_its_head_where_it_lands_and_what_it_asks() {
        let row = direct_row();
        let words = owner_words(&row, HEAD, b".temper/ci.toml").expect("a direct ask");
        assert_eq!(
            String::from_utf8_lossy(&words),
            "Approve this change's landing as an owner?\n\n\"Add a file\" touches .temper/ci.toml. Its head is abababababab, on temper/1/c2."
        );
        let asked = rule_words(&row, (HEAD, KEY, 2)).expect("a rule's ask");
        assert_eq!(
            String::from_utf8_lossy(&asked),
            "Approve this change's landing as maintainer?\n\n\"Add a file\" asks for 2 approvals by people holding maintainer. Its head is abababababab, on temper/1/c2."
        );
        let mut pulled = direct_row();
        pulled.direct = false;
        pulled.pull = Some(42);
        let words = owner_words(&pulled, HEAD, b"x").expect("a pull's ask");
        assert!(String::from_utf8_lossy(&words).ends_with("Its head is abababababab, pull request #42."));
        let mut moved = direct_row();
        moved.change.last_head = Some([1; 32]);
        assert_eq!(rule_words(&moved, (HEAD, KEY, 2)), None, "an ask for a head the change has left");
        let mut asking = direct_row();
        asking.direct_approvals = Some(Box::new(forge::DirectApprovals {
            head: HEAD,
            asks: Box::new([forge::RuleApprovalAsk {
                key: KEY,
                ask: forge::OwnerAsk { task: 9, revision: 0, head: HEAD, since: Wall::EPOCH },
            }]),
            ..forge::DirectApprovals::default()
        }));
        assert_eq!(rule_words(&asking, (HEAD, KEY, 2)), None, "the rule is already asking at the head");
    }
}
