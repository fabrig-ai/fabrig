//! Plan and continue host reads by address (temper/docs/design/domain/agent/ask-temper.md, 1).
use crate::calls::{Access, Flight, FlightRender, PersonFlight, SeeFlight, SeeReading};
use alloc::boxed::Box;
use jig_domain_core::{
    ProposalRead, SettingsRead,
    reads::{Answer, ApplicationFacts, Read, Standing},
};
use jig_domain_core_vocabulary::tasks::Party;
use skein_forge::api::{Read as ForgeRead, Repository};
use skein_lib::{List, ReplyTo, Token};
use temper_engine_domain_boundary::{HostDelivery, SeeGroup, SeePage};
use temper_engine_domain_forge as forge;
use temper_engine_domain_procedures::change::{named_repository, read_repositories};
use temper_engine_domain_see::{
    Address, SeeAnswer, SeeNotRead, SeeProposal, address, forge as answers,
    person::{self, Gathered, Part, Step},
};
use temper_engine_domain_store::{CallAnswer, CallKey};

/// The first read or delivery of an admitted `see` call.
#[expect(clippy::large_enum_variant, reason = "the transient plan moves the core read directly into its request")]
#[derive(Debug)]
pub enum Start {
    Ways { line: Box<[u8]>, project: u32, party: u64 },
    Core { standing: Standing, read: Read },
    Forge { repository: Repository, read: ForgeRead },
    Answer { line: Box<[u8]>, answer: SeeAnswer },
}

/// Prepare the flight before the root issues the read.
#[must_use]
pub fn start(
    forge: &forge::Domain,
    connector: u16,
    flight: &mut Flight,
    line: Box<[u8]>,
    from: u32,
    page: Option<SeePage>,
) -> Start {
    let project = flight.project.expect("caller project");
    let caller = flight.requester.expect("caller requester");
    let address = address(&line, project);
    if flight.see_access == Access::ProjectTasks && !person::task_address(&address) {
        return Start::Answer { line, answer: SeeAnswer::Unknown };
    }
    if let Some(page) = &page
        && !address.lists(page.group)
    {
        return Start::Answer { line, answer: SeeAnswer::Unknown };
    }
    let settings = match address {
        Address::Ways => {
            return match caller {
                Party::Person(party) => Start::Ways { line, project, party },
                Party::Task(_) | Party::Deployment { .. } => Start::Answer { line, answer: SeeAnswer::Unknown },
            };
        }
        Address::Inventory => SettingsRead::Inventory,
        Address::Setting(setting) => SettingsRead::Setting { setting, revision: 0 },
        Address::Revisions => SettingsRead::Revisions { before: None },
        Address::Revision { number } => SettingsRead::Revision { number },
        Address::Landing => {
            return Start::Answer { line, answer: SeeAnswer::Landing(Box::new(answers::landing(forge, project))) };
        }
        Address::Gates { repository } => {
            let answer = match named_repository(forge, project, Some(&repository)) {
                Ok(adopted) => SeeAnswer::Gates(Box::new(answers::gates(forge, project, &adopted))),
                Err(_) => refused_repository(forge, project, repository),
            };
            return Start::Answer { line, answer };
        }
        Address::File { repository, branch, .. } => {
            let Ok(adopted) = named_repository(forge, project, Some(&repository)) else {
                return Start::Answer { line, answer: refused_repository(forge, project, repository) };
            };
            let branch = branch.unwrap_or(adopted.settings.default_branch);
            flight.render = rendering(line, from, None, SeeReading::Head);
            return Start::Forge { repository: adopted.provider, read: ForgeRead::Branch { branch } };
        }
        Address::Proposal { proposer, number } => {
            flight.render = rendering(line, from, None, SeeReading::Proposal);
            let read = Read::Proposal { proposer, proposal: number };
            return Start::Core { standing: Standing::Itself, read };
        }
        Address::Page { name } => return Start::Answer { line, answer: SeeAnswer::Page { name } },
        Address::Search { words } => return Start::Answer { line, answer: SeeAnswer::Search { words } },
        address @ (Address::Me
        | Address::Project
        | Address::Goals { .. }
        | Address::Tasks
        | Address::Task { .. }
        | Address::Tree { .. }
        | Address::Activity { .. }
        | Address::Turn { .. }
        | Address::Change { .. }
        | Address::Changes
        | Address::Inbox) => {
            let gathered = Gathered::new(connector);
            let Step::Read(mut read) = person::next(&address, project, &gathered, page_group(page.as_ref())) else {
                unreachable!("first person read")
            };
            if let Some(page) = &page
                && !person::resume(&mut read, page)
            {
                return Start::Answer { line, answer: SeeAnswer::Unknown };
            }
            flight.render =
                rendering(line, from, page, SeeReading::Person(Box::new(PersonFlight { gathered, naming: None })));
            return Start::Core { standing: Standing::Requester, read };
        }
        Address::Unknown => return Start::Answer { line, answer: SeeAnswer::Unknown },
    };
    let (requested, asked) = match &settings {
        SettingsRead::Revision { number } => (Some(u64::from(*number)), None),
        SettingsRead::Setting { setting, revision } => (None, Some((*setting, *revision))),
        SettingsRead::Inventory | SettingsRead::Revisions { .. } => (None, None),
    };
    flight.render = FlightRender::Settings {
        see: Some(Box::new(SeeFlight { line, page: None, reading: SeeReading::Settings })),
        from,
        requested,
        asked,
    };
    Start::Core { standing: Standing::Itself, read: settings.into_read() }
}

#[expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
fn page_group(page: Option<&SeePage>) -> Option<SeeGroup> {
    if let Some(page) = page { Some(page.group) } else { None }
}

fn rendering(line: Box<[u8]>, from: u32, page: Option<SeePage>, reading: SeeReading) -> FlightRender {
    FlightRender::Settings {
        see: Some(Box::new(SeeFlight { line, page, reading })),
        from,
        requested: None,
        asked: None,
    }
}

fn refused_repository(forge: &forge::Domain, project: u32, named: Box<[u8]>) -> SeeAnswer {
    SeeAnswer::Call {
        tool: b"read_file",
        answer: Box::new(CallAnswer::ReadRepositoryRefused {
            named: Some(named),
            repositories: read_repositories(forge, project),
        }),
    }
}

/// A branch answer can pin a file read, otherwise answer the caller.
#[derive(Debug)]
pub enum ForgeStep {
    Read { key: CallKey, repository: Repository, read: ForgeRead },
    Deliver(Box<HostDelivery>),
}

#[must_use]
pub fn forge_answer(
    forge: &forge::Domain,
    flight: &mut Flight,
    to: ReplyTo,
    answer: CallAnswer,
    max_bytes: u32,
) -> ForgeStep {
    let (see, from) = context(&mut flight.render);
    let (head, tool) = match see.reading {
        SeeReading::Head => (answers::read_head(&answer), b"read_branch".as_slice()),
        SeeReading::File => (None, b"read_file".as_slice()),
        SeeReading::Settings | SeeReading::Proposal | SeeReading::Person(_) => {
            unreachable!("forge answer to a forge read")
        }
    };
    if let Some(head) = head {
        let key = flight.key.expect("decoded forge call");
        let project = flight.project.expect("see caller project");
        let (repository, path) = match address(&see.line, project) {
            Address::File { repository, path, .. } => (repository, path),
            Address::Ways
            | Address::Inventory
            | Address::Setting(_)
            | Address::Landing
            | Address::Gates { .. }
            | Address::Revisions
            | Address::Revision { .. }
            | Address::Proposal { .. }
            | Address::Page { .. }
            | Address::Search { .. }
            | Address::Me
            | Address::Project
            | Address::Goals { .. }
            | Address::Tasks
            | Address::Task { .. }
            | Address::Tree { .. }
            | Address::Activity { .. }
            | Address::Turn { .. }
            | Address::Change { .. }
            | Address::Changes
            | Address::Inbox
            | Address::Unknown => unreachable!("file flight keeps its address"),
        };
        match named_repository(forge, project, Some(&repository)) {
            Ok(adopted) => {
                see.reading = SeeReading::File;
                ForgeStep::Read { key, repository: adopted.provider, read: ForgeRead::File { head, path, max_bytes } }
            }
            Err(_) => {
                let answer = refused_repository(forge, project, repository);
                ForgeStep::Deliver(delivery(to, see.line.clone(), from, see.page.clone(), answer))
            }
        }
    } else {
        ForgeStep::Deliver(delivery(
            to,
            see.line.clone(),
            from,
            see.page.clone(),
            SeeAnswer::Call { tool, answer: Box::new(answer) },
        ))
    }
}

#[must_use]
pub fn proposal_answer(flight: &Flight, to: ReplyTo, answer: ProposalRead) -> Box<HostDelivery> {
    let FlightRender::Settings { see: Some(see), from, .. } = &flight.render else {
        unreachable!("see proposal context")
    };
    let proposal = match answer {
        ProposalRead::Waiting(proposal) => SeeProposal::Waiting(proposal),
        ProposalRead::Decided(proposal) => SeeProposal::Decided(proposal),
        ProposalRead::Unknown => SeeProposal::Unknown,
    };
    delivery(to, see.line.clone(), *from, see.page.clone(), SeeAnswer::Proposal(Box::new(proposal)))
}

#[must_use]
pub fn person_reading(flight: &Flight) -> bool {
    match &flight.render {
        FlightRender::Settings { see: Some(see), .. } => match see.reading {
            SeeReading::Person(_) => true,
            SeeReading::Settings | SeeReading::Head | SeeReading::File | SeeReading::Proposal => false,
        },
        FlightRender::Plain
        | FlightRender::ProjectRead
        | FlightRender::RunRead
        | FlightRender::ForgeRead(_)
        | FlightRender::BranchFile { .. }
        | FlightRender::NamedTests(_)
        | FlightRender::Settings { see: None, .. }
        | FlightRender::Amended(_)
        | FlightRender::Change(_)
        | FlightRender::PersonRoles(_)
        | FlightRender::Document(_)
        | FlightRender::Remember(_) => false,
    }
}

/// The next requester read, supplemental names read, or terminal answer.
#[expect(clippy::large_enum_variant, reason = "the transient step moves the core read directly into its request")]
#[derive(Debug)]
pub enum PersonStep {
    Read { key: CallKey, read: Read },
    Names { party: u64, project: u32 },
    Deliver(Box<HostDelivery>),
}

#[must_use]
pub fn person_answer(flight: &mut Flight, to: ReplyTo, answer: Part) -> PersonStep {
    let key = flight.key.expect("decoded person read");
    let project = flight.project.expect("caller project");
    let party = read_person(flight);
    let access = flight.see_access;
    let no_person = flight.requester.is_some() && party.is_none();
    let (see, from) = context(&mut flight.render);
    let address = address(&see.line, project);
    let SeeReading::Person(person) = &mut see.reading else { unreachable!("see person flight") };
    let first = person.gathered.first.is_none();
    person.gathered.push(&address, answer);
    let group = page_group(see.page.as_ref());
    let next = match access {
        Access::General => person::next(&address, project, &person.gathered, group),
        Access::ProjectTasks => person::next_task(&address, project, &person.gathered, group),
    };
    let why = match next {
        Step::Read(read) => return PersonStep::Read { key, read },
        Step::Deliver(Some(SeeNotRead::Unknown)) if no_person => SeeNotRead::NoPerson,
        Step::Deliver(Some(SeeNotRead::Unknown)) if first && see.page.is_some() => SeeNotRead::PageGone,
        Step::Deliver(Some(why)) => why,
        Step::Deliver(None) => match party {
            Some(party) => return PersonStep::Names { party, project },
            None => SeeNotRead::Unknown,
        },
    };
    PersonStep::Deliver(delivery(to, see.line.clone(), from, see.page.clone(), SeeAnswer::NotRead(why)))
}

pub fn naming(flight: &mut Flight, token: Token) {
    let (see, _) = context(&mut flight.render);
    let SeeReading::Person(person) = &mut see.reading else { unreachable!("person read context") };
    person.naming = Some(token);
}

/// Join the display names read with the parts already gathered.
#[must_use]
pub fn person_named(
    forge: &forge::Domain,
    connector: u16,
    flight: &mut Flight,
    to: ReplyTo,
    answer: Answer,
    facts: Option<Box<ApplicationFacts>>,
) -> Box<HostDelivery> {
    let project = flight.project.expect("caller project");
    let party = read_person(flight).expect("a successful read with a display principal");
    let access = flight.see_access;
    let (see, from) = context(&mut flight.render);
    let SeeReading::Person(person) = &mut see.reading else { unreachable!("person read context") };
    person.naming = None;
    let gathered = core::mem::replace(&mut person.gathered, Gathered::new(connector));
    let name = if let Answer::Document(document) = answer
        && let jig_domain_core::documents::Document::Project(row) = *document
    {
        row.name.bytes
    } else {
        Box::new([])
    };
    let names = if let Some(facts) = facts
        && let ApplicationFacts::Project(facts) = *facts
    {
        person::names(project, name, &facts.members, &facts.charters)
    } else {
        person::names(project, name, &List::with_capacity(0), &List::with_capacity(0))
    };
    let address = address(&see.line, project);
    let group = page_group(see.page.as_ref());
    let answer = match access {
        Access::General => person::answer(names, forge, address, party, project, gathered, group),
        Access::ProjectTasks => person::status_answer(names, forge, address, party, project, gathered, group),
    };
    delivery(to, see.line.clone(), from, see.page.clone(), SeeAnswer::Person(Box::new(answer)))
}

// Display names only: jig independently resolves and checks the reader before this use.
fn read_person(flight: &Flight) -> Option<u64> {
    if let Some(Party::Person(person)) = flight.requester { Some(person) } else { flight.read_payer }
}

fn context(render: &mut FlightRender) -> (&mut SeeFlight, u32) {
    let FlightRender::Settings { see: Some(see), from, .. } = render else { unreachable!("see read context") };
    (see, *from)
}

#[must_use]
pub fn delivery(
    to: ReplyTo,
    line: Box<[u8]>,
    from: u32,
    page: Option<SeePage>,
    answer: SeeAnswer,
) -> Box<HostDelivery> {
    Box::new(HostDelivery::See { to, line, from, page, answer: Box::new(answer) })
}

#[cfg(test)]
mod tests;
