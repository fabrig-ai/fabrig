//! Independent check of immediately used delivered offers (client/domain/contract/documents.md, 3).
//! This observer receives only boundary events, durable commit numbers and
//! documents/replies. It never reads a domain or calls an admission judge.
mod facts;
use jig_domain_contract::ops::{MessageKind, Op, Proposed};
use jig_domain_core::{
    self as core,
    acts::{Act, Admission, Offered},
    documents::{Document, Subject, Task},
};
use jig_domain_people as people;
use jig_test_domain as root;
use skein_lib::List;
use std::collections::{BTreeMap, VecDeque};

#[derive(Debug)]
struct Received {
    party: u64,
    subject: Subject,
    at: u64,
    offers: List<Offered>,
    frame: Option<core::documents::Frame>,
    task: Option<Task>,
}
#[derive(Debug, Default)]
pub struct Referee {
    made: u64,
    people: BTreeMap<u64, u64>,
    watches: BTreeMap<u64, (u64, Subject)>,
    documents: BTreeMap<u64, Received>,
    pending: BTreeMap<u64, Admission>,
    reading: VecDeque<(u64, Option<Subject>)>,
    next_read: u64,
    pub checked: u32,
}
impl Referee {
    pub fn register(&mut self, sign_in: u64, person: u64, made: u64) {
        self.people.insert(sign_in, person);
        self.made = made;
    }
    /// A changed decision wall makes previously delivered span offers stale.
    pub fn clock_changed(&mut self) {
        self.documents.clear();
    }
    pub fn committed(&mut self, made: u64) {
        self.made = made;
    }
    pub fn inbound(&mut self, event: &mut root::Event) {
        if let root::Event::Engine(core::Event::Party(core::engine::party::In::Watch {
            watcher, sign_in, subject, ..
        })) = event
            && let Some(party) = self.people.get(sign_in)
        {
            self.watches.insert(watcher.raw(), (*party, crate::watches::named_subject(subject, *party)));
        }
        if let root::Event::Engine(core::Event::Party(core::engine::party::In::Read {
            reader: core::reads::Reader::Party { sign_in, .. },
            read,
        })) = event
            && let Some(party) = self.people.get(sign_in)
        {
            self.reading.push_back((
                *party,
                if let core::reads::Read::Frame = read {
                    Some(Subject::Frame { party: *party })
                } else {
                    read_subject(read)
                },
            ));
        }
        if let root::Event::Engine(core::Event::Party(core::engine::party::In::Act { act, carrying: None, .. })) = event
            && !act.compound
            && let jig_domain_contract::ops::Actor::Party { reply: reply_to, sign_in, .. } = &mut act.by
            && let [op] = act.ops.as_slice()
        {
            let Some(party) = self.people.get(sign_in) else { return };
            let project = match act.scope {
                people::ApplicationScope::Project(project) => project,
                people::ApplicationScope::Own | people::ApplicationScope::Deployment => people::DEPLOYMENT,
            };
            if let Op::Create { .. } | Op::Propose { proposed: Proposed::Batch(_), .. } = op {
                for received in self.documents.values() {
                    if received.at != self.made || received.party != *party {
                        continue;
                    }
                    let Some(frame) = &received.frame else { continue };
                    for role in &frame.projects {
                        if role.project != project {
                            continue;
                        }
                        if let Some(creating) = &role.creating {
                            let offer =
                                Admission::Bounded { within: creating.within.clone(), beyond: creating.beyond.clone() };
                            if let Some(expected) = facts::predict(&offer, op, None) {
                                self.pending.insert(jig_conformance::core::destination(reply_to), expected);
                            }
                        }
                    }
                }
                return;
            }
            let Some((act, subject)) = request(project, op) else {
                return;
            };
            for received in self.documents.values() {
                if received.at != self.made || received.party != *party || !fits(&received.subject, &subject) {
                    continue;
                }
                if let Some(offer) = received.offers.iter().find(|value| value.act == act)
                    && let Some(expected) = facts::predict(&offer.admission, op, received.task.as_ref())
                {
                    self.pending.insert(jig_conformance::core::destination(reply_to), expected);
                }
            }
        }
    }
    fn remember(&mut self, number: u64, party: u64, subject: Subject, document: &Document) {
        let (offers, frame) = if let Document::Frame(frame) = document {
            (List::with_capacity(0), Some(frame.clone()))
        } else {
            let Some(offers) = offers(document) else { return };
            (offers.clone(), None)
        };
        let task = match document {
            Document::Terminal { .. } | Document::Accounts(_) => {
                unreachable!("Parties open no accounts watch; the accounts story uses the client peer")
            }
            Document::Task(value) => Some(*value.clone()),
            Document::Escalation(value) => Some(*value.task.clone()),
            Document::Frame(_)
            | Document::Chips(_)
            | Document::Run(_)
            | Document::Tree(_)
            | Document::Lines(_)
            | Document::Summary(_)
            | Document::Proposal(_)
            | Document::Words(_)
            | Document::Question(_)
            | Document::PersonTask(_)
            | Document::Result(_)
            | Document::Project(_)
            | Document::Note(_)
            | Document::Inbox(_)
            | Document::Settings(_)
            | Document::Deployment(_) => None,
        };
        self.documents.insert(number, Received { party, subject, at: self.made, offers, frame, task });
    }
    pub fn delivered(&mut self, value: &mut root::Delivery) {
        match value {
            root::Delivery::Party(core::engine::party::Out::Delivery { watcher, document }) => {
                if let Some((party, subject)) = self.watches.get(&watcher.raw()).cloned() {
                    self.remember(watcher.raw(), party, subject, document);
                }
            }
            root::Delivery::Party(core::engine::party::Out::Read { answer, .. }) => {
                if let Some((party, Some(subject))) = self.reading.pop_front()
                    && let core::reads::Answer::Document(document) = answer
                {
                    self.next_read += 1;
                    self.remember(u64::MAX - self.next_read, party, subject, document);
                }
            }
            root::Delivery::Party(core::engine::party::Out::Reply { to, reply }) => {
                if let Some(expected) = self.pending.remove(&jig_conformance::core::destination(to)) {
                    check(&expected, reply).expect("delivered offer matches admission");
                    self.checked += 1;
                }
            }
            root::Delivery::ApplicationDocument { .. }
            | root::Delivery::ApplicationRead { .. }
            | root::Delivery::Application { .. }
            | root::Delivery::Projection { .. }
            | root::Delivery::Message { .. }
            | root::Delivery::Party(_)
            | root::Delivery::AssignedJob { .. }
            | root::Delivery::Link { .. }
            | root::Delivery::ProjectMade { .. }
            | root::Delivery::EngineApplication(_)
            | root::Delivery::Host { .. }
            | root::Delivery::CallBusy { .. }
            | root::Delivery::CallAnswer { .. }
            | root::Delivery::Assigned { .. }
            | root::Delivery::Assemble(_)
            | root::Delivery::Hosting(_)
            | root::Delivery::System { .. }
            | root::Delivery::LostRead { .. }
            | root::Delivery::Store(_)
            | root::Delivery::Connector(..)
            | root::Delivery::Resume(_)
            | root::Delivery::ConnectorLoad { .. }
            | root::Delivery::Procedure { .. } => {}
        }
    }
}
/// The negative fake and the world's real transport use this exact rule.
/// # Errors
/// An immediate semantic answer contradicts its delivered admission.
pub fn check(expected: &Admission, actual: &people::Reply) -> Result<(), &'static str> {
    let answer = match actual {
        people::Reply::Outcome(value) => value,
        people::Reply::Refused(why) => {
            return if *expected == Admission::Refused(why.clone()) { Ok(()) } else { Err("offered act was refused") };
        }
        people::Reply::Signer(_)
        | people::Reply::Full { .. }
        | people::Reply::Again(_)
        | people::Reply::SignedOut
        | people::Reply::Renewed { .. }
        | people::Reply::SignedIn { .. } => {
            return Err("offer received no semantic admission");
        }
    };
    let matches = match expected {
        Admission::Refused(why) => *answer == people::Outcome::refused(why.clone()),
        Admission::Proposed { .. } => {
            matches!(answer, people::Outcome::Proposed { .. })
        }
        Admission::Allowed => !matches!(
            answer,
            people::Outcome::Refused(_)
                | people::Outcome::Again(_)
                | people::Outcome::SignedOut
                | people::Outcome::Proposed { .. }
        ),
        Admission::Bounded { .. } => false,
    };
    if matches { Ok(()) } else { Err("delivered offer contradicts admission") }
}
fn offers(value: &Document) -> Option<&List<Offered>> {
    Some(match value {
        Document::Terminal { .. } | Document::Accounts(_) => {
            unreachable!("Parties open no accounts watch; the accounts story uses the client peer")
        }
        Document::Task(v) => &v.acts,
        Document::Proposal(v) => &v.acts,
        Document::Escalation(v) => &v.acts,
        Document::Question(v) => &v.acts,
        Document::PersonTask(v) => &v.acts,
        Document::Result(v) => &v.acts,
        Document::Project(v) => &v.acts,
        Document::Note(v) => &v.acts,
        Document::Frame(_)
        | Document::Chips(_)
        | Document::Run(_)
        | Document::Tree(_)
        | Document::Lines(_)
        | Document::Summary(_)
        | Document::Inbox(_)
        | Document::Settings(_)
        | Document::Words(_)
        | Document::Deployment(_) => return None,
    })
}

fn fits(received: &Subject, request: &Subject) -> bool {
    received == request
}
fn request(project: u32, op: &Op) -> Option<(Act, Subject)> {
    Some(match op {
        Op::Talk { task, .. } => (Act::Talk, Subject::Task { task: *task }),
        Op::Leave { task, .. } => (Act::Leave, Subject::Task { task: *task }),
        Op::Message { task, kind: MessageKind::Words, .. } => (Act::Message, Subject::Task { task: *task }),
        Op::Message { task, kind: MessageKind::Answer { question }, .. } => {
            (Act::Answer, Subject::Question { task: *task, message: *question })
        }
        Op::TakePerson { task, .. } => (Act::Take, Subject::PersonTask { task: *task }),
        Op::HandBackPerson { task, .. } => (Act::HandBack, Subject::PersonTask { task: *task }),
        Op::AnswerPerson { task, .. } => (Act::Answer, Subject::PersonTask { task: *task }),
        Op::DecideProposal { proposer, proposal, decision, .. } => (
            match decision {
                people::ProposalDecision::Accept => Act::Accept,
                people::ProposalDecision::Reject { .. } => Act::Reject,
                people::ProposalDecision::Pass => Act::PassUp,
            },
            Subject::Proposal { proposer: *proposer, number: *proposal },
        ),
        Op::DecideEscalation { task, decision, .. } => (
            match decision {
                people::EscalationDecision::Release => Act::Release,
                people::EscalationDecision::Reject { .. } => Act::LeaveHeld,
                people::EscalationDecision::Pass => Act::PassUp,
            },
            Subject::Escalation { task: *task },
        ),
        Op::Release { task, .. } => (Act::Release, Subject::Task { task: *task }),
        Op::Amend { task, .. } => (Act::Amend, Subject::Task { task: *task }),
        Op::Stop { task, .. } => (Act::Stop, Subject::Task { task: *task }),
        Op::Conclude { task, .. } | Op::Cancel { task, .. } => (Act::Cancel, Subject::Task { task: *task }),
        Op::Move { task, .. } => (Act::Move, Subject::Task { task: *task }),
        Op::Seen { seen: people::Seen::Conversation { task, .. } } => (Act::Seen, Subject::Task { task: *task }),
        Op::EditNote { name, change, .. } => (
            match &**change {
                people::NoteChange::Correct { .. } => Act::EditNote,
                people::NoteChange::Delete { .. } => Act::DeleteNote,
            },
            Subject::Note { note: *name },
        ),
        Op::Adopt { .. } => (Act::Adopt, Subject::Project { project }),
        Op::Rename { .. } => (Act::Rename, Subject::Project { project }),
        Op::ChangePolicy { .. } => (Act::ChangePolicy, Subject::Project { project }),
        Op::SetRoles { .. } => (Act::SetRoles, Subject::Project { project }),
        Op::MakeService { .. } => (Act::MakeService, Subject::Project { project }),
        Op::SetPool { .. } => (Act::SetPool, Subject::Project { project }),
        _ => return None,
    })
}

fn read_subject(read: &core::reads::Read) -> Option<Subject> {
    match read {
        core::reads::Read::Task { task } => Some(Subject::Task { task: *task }),
        core::reads::Read::Project { project } => Some(Subject::Project { project: *project }),
        core::reads::Read::Proposal { proposer, proposal } => {
            Some(Subject::Proposal { proposer: *proposer, number: *proposal })
        }
        core::reads::Read::Escalation { task } => Some(Subject::Escalation { task: *task }),
        core::reads::Read::Question { task, message } => Some(Subject::Question { task: *task, message: *message }),
        core::reads::Read::PersonTask { task } => Some(Subject::PersonTask { task: *task }),
        core::reads::Read::Result { task } => Some(Subject::Result { task: *task }),
        core::reads::Read::RunText { .. }
        | core::reads::Read::RelatedTaskText { .. }
        | core::reads::Read::Models { .. }
        | core::reads::Read::Recall { .. }
        | core::reads::Read::TaskText { .. }
        | core::reads::Read::Frame
        | core::reads::Read::Deployment
        | core::reads::Read::Application { .. }
        | core::reads::Read::Reply { .. }
        | core::reads::Read::Turn { .. }
        | core::reads::Read::EndedDelegates { .. }
        | core::reads::Read::Timeline { .. }
        | core::reads::Read::History { .. }
        | core::reads::Read::Activity { .. }
        | core::reads::Read::ActivityBeside { .. }
        | core::reads::Read::Inbox { .. }
        | core::reads::Read::Tasks { .. }
        | core::reads::Read::Waits { .. }
        | core::reads::Read::Processes { .. }
        | core::reads::Read::Output { .. }
        | core::reads::Read::Notes { .. }
        | core::reads::Read::ScopedNotes { .. }
        | core::reads::Read::Settings
        | core::reads::Read::Setting { .. }
        | core::reads::Read::Revision { .. }
        | core::reads::Read::RevisionMetadata { .. }
        | core::reads::Read::ProjectProposal { .. }
        | core::reads::Read::Revisions { .. }
        | core::reads::Read::Words { .. }
        | core::reads::Read::Spend { .. } => None,
    }
}
