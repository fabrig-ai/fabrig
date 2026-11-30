//! Standing roles' Nows in status words (domain/forge/attention.md, 3; domain/agent/standing.md, 8).
use super::{Domain, Env, Limits, Work, forge};
use alloc::boxed::Box;
use jig_domain_core::{
    documents::{PhaseLine, QueryOrder, TaskQuery},
    engine::{self, application},
    reads::{Answer, ApplicationFacts, Cursor, Read, Reader},
};
use jig_domain_core_vocabulary::notes;
use skein_lib::{Decimal, List, ReplyTo, Token};

const MOST: u32 = 8;
const NOW_BYTES: usize = 1024;

#[derive(PartialEq, Eq, Hash, Debug)]
struct Role {
    task: u64,
    questions: u32,
}

/// One status run reads its roles in order: the notes child serves one read at a time.
#[derive(PartialEq, Eq, Hash, Debug)]
pub(crate) struct Reading {
    project: u32,
    party: u64,
    words: List<u8>,
    findings: Box<[u8]>,
    signers: Box<[u64]>,
    roles: List<Role>,
    at: u32,
    name: Option<u64>,
    heading: bool,
}

pub(super) fn start(
    domain: &mut Domain,
    project: u32,
    party: u64,
    words: Box<[u8]>,
    findings: Box<[u8]>,
    signers: Box<[u64]>,
) {
    let mut prefix = List::uncapped();
    super::super::append(&mut prefix, &words);
    let read = Reading {
        project,
        party,
        words: prefix,
        findings,
        signers,
        roles: List::with_capacity(MOST),
        at: 0,
        name: None,
        heading: false,
    };
    if read.signers.is_empty() {
        read_roles(domain, read, None);
    } else {
        let project = read.project;
        ask(domain, read, Read::Project { project });
    }
}

fn ask(domain: &mut Domain, state: Reading, read: Read) {
    let token = domain.fresh_part();
    let reader = Reader::Application { reply: ReplyTo::new(token), party: state.party };
    assert!(domain.status_reading.insert(token, state) == Ok(None), "one pending status read");
    domain.work.push(Work::Engine(engine::Event::Party(engine::party::In::Read { reader, read })));
}

fn read_roles(domain: &mut Domain, read: Reading, live: Option<Cursor>) {
    // The Tasks read has separate live and ended groups. Only its live group supplies roles.
    let query = TaskQuery {
        project: Some(read.project),
        requester: None,
        root: None,
        parent: None,
        label: Some(3),
        phase: None,
        executor: None,
        tracked: None,
        order: QueryOrder::Number,
        parts: List::with_capacity(0),
    };
    ask(domain, read, Read::Tasks { query, live, ended: None });
}

pub(crate) fn answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    reply: Token,
    answer: Answer,
    facts: Option<Box<ApplicationFacts>>,
) {
    let Some(mut read) = domain.status_reading.remove(&reply) else { return };
    if !read.signers.is_empty() {
        if let Some(ApplicationFacts::Project(project)) = facts.as_deref() {
            append_signers(&mut read.words, &read.signers, &project.members);
        }
        read.signers = Box::new([]);
        read_roles(domain, read, None);
        return;
    }
    if let Answer::Tasks(page) = answer
        && let Some(ApplicationFacts::Tasks(rows)) = facts.as_deref()
    {
        for (line, row) in page.live.iter().zip(rows.iter()) {
            if read.roles.room() == 0 {
                break;
            }
            if let PhaseLine::Closing(_) | PhaseLine::Ended = line.chip.phase {
                continue;
            }
            let mut questions = 0_u32;
            for delegate in &row.delegates {
                if delegate.ended_at.is_none()
                    && let super::tasks::Executor::Person(_) = delegate.executor
                {
                    questions = questions.checked_add(1).expect("bounded live delegates");
                }
            }
            read.roles.push(Role { task: row.task, questions }).expect("at most eight roles");
        }
        if read.roles.room() != 0
            && let Some(live) = page.live_next
        {
            read_roles(domain, read, Some(live));
            return;
        }
    }
    super::super::append(&mut read.words, &read.findings);
    if read.roles.is_empty() {
        super::start_task(domain, env, read.project, read.party, read.words);
        return;
    }
    let Some(serial) = domain.next_status_owner.checked_add(1) else {
        super::start_task(domain, env, read.project, read.party, read.words);
        return;
    };
    domain.next_status_owner = serial;
    // Slot u32::MAX is outside any slab: a root owner cannot take a core note flight.
    let owner = Token::new(u64::MAX.saturating_sub(u64::from(serial)));
    next(domain, env, owner, read);
}

fn append_signers(words: &mut List<u8>, signers: &[u64], members: &List<jig_domain_core::documents::Member>) {
    super::super::append(words, b"People who signed:\n");
    for &person in signers {
        let mut name = b"no longer a member".as_slice();
        for member in members {
            if member.party == person {
                name = if member.name.bytes.is_empty() { &member.login.bytes } else { &member.name.bytes };
                break;
            }
        }
        super::super::append(words, b"- person ");
        super::super::append(words, Decimal::of(person).as_bytes());
        super::super::append(words, b": ");
        super::super::append(words, name);
        super::super::append(words, b"\n");
    }
}

fn next(domain: &mut Domain, env: &Env<Limits>, owner: Token, mut read: Reading) {
    read.name = None;
    let Some(role) = read.roles.get(read.at) else {
        super::start_task(domain, env, read.project, read.party, read.words);
        return;
    };
    let mut scopes = List::with_capacity(1);
    scopes.push(notes::Scope::Goal { project: read.project, goal: role.task }).expect("one role scope");
    assert!(domain.status_reading.insert(owner, read) == Ok(None), "one pending status notes read");
    domain.work.push(Work::Engine(jig_domain_core::Event::Application(application::In::Index {
        owner,
        scopes,
        most: env.limits.notes.lines,
    })));
}

pub(crate) fn indexed(domain: &mut Domain, env: &Env<Limits>, owner: Token, lines: List<notes::Line>, more: u32) {
    let Some(mut read) = domain.status_reading.remove(&owner) else { return };
    let role = read.roles.get(read.at).expect("pending role");
    let scope = notes::Scope::Goal { project: read.project, goal: role.task };
    for line in &lines {
        if line.scope == scope && line.description.as_ref() == b"now" {
            read.name = Some(match read.name {
                Some(prior) => prior.min(line.name),
                None => line.name,
            });
        }
    }
    if let Some(name) = read.name {
        assert!(domain.status_reading.insert(owner, read) == Ok(None), "role recall owns its flight");
        domain.work.push(Work::Engine(jig_domain_core::Event::Application(application::In::Recall {
            owner,
            by: notes::Recall::Name { name },
            page: 0,
        })));
    } else {
        // An incomplete index cannot establish that there is no Now.
        if more == 0 {
            append_role(&mut read, b"no Now yet");
        }
        advance(domain, env, owner, read);
    }
}

pub(crate) fn recalled(domain: &mut Domain, env: &Env<Limits>, owner: Token, entries: List<notes::Entry>) {
    let Some(mut read) = domain.status_reading.remove(&owner) else { return };
    let role = read.roles.get(read.at).expect("pending role");
    let scope = notes::Scope::Goal { project: read.project, goal: role.task };
    for entry in &entries {
        if Some(entry.name) == read.name && entry.scope == scope && entry.description.as_ref() == b"now" {
            let body = forge::text::fit(&entry.body, NOW_BYTES, b"");
            append_role(&mut read, &body);
            break;
        }
    }
    advance(domain, env, owner, read);
}

pub(crate) fn refused(domain: &mut Domain, env: &Env<Limits>, owner: Token) {
    let Some(read) = domain.status_reading.remove(&owner) else { return };
    advance(domain, env, owner, read);
}

fn advance(domain: &mut Domain, env: &Env<Limits>, owner: Token, mut read: Reading) {
    read.at = read.at.checked_add(1).expect("at most eight roles");
    next(domain, env, owner, read);
}

fn append_role(read: &mut Reading, body: &[u8]) {
    if !read.heading {
        super::super::append(&mut read.words, b"Standing roles:\n");
        read.heading = true;
    }
    super::super::append(&mut read.words, b"Role ");
    let role = read.roles.get(read.at).expect("pending role");
    super::super::append(&mut read.words, Decimal::of(role.task).as_bytes());
    if role.questions != 0 {
        super::super::append(&mut read.words, b", ");
        super::super::append(&mut read.words, Decimal::of(u64::from(role.questions)).as_bytes());
        let label =
            if role.questions == 1 { b" question open to a person".as_slice() } else { b" questions open to a person" };
        super::super::append(&mut read.words, label);
    }
    super::super::append(&mut read.words, b":\n");
    super::super::append(&mut read.words, body);
    if !body.ends_with(b"\n") {
        super::super::append(&mut read.words, b"\n");
    }
}
