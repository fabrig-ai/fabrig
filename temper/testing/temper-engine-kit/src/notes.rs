//! Notes and the proposals a run's tasks and standing roles make: a run writes and recalls notes by its tools, a
//! person lists, corrects or deletes them where their scope lets them (the notes of a goal, the lines kept about a
//! person), and a person rejects the proposal of a run and the run is told why.
use crate::agents::live;
use crate::palette::HOME;
use crate::{D, Decision, Person};
use jig_domain_contract::ops::{NotePlace, Op};
use jig_domain_core::reads::{Answer, PageRow, Read};
use jig_domain_notes as notes;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use temper_engine_domain::Tool;

/// Whose notes: the scope they are kept in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Whose {
    /// The notes of a goal's scope, which a chat keeps in its own.
    Goal(u64),
    /// The lines an asking chat keeps about a person, whose words are the notes' descriptions.
    Person(Person),
}

/// A note, as the page of its scope shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Note {
    /// The note's name: its number.
    pub name: u64,
    /// The scope it is in.
    pub whose: Whose,
    pub description: Box<[u8]>,
    pub body: Box<[u8]>,
    /// The revision a person must name to correct or delete it.
    pub revision: u32,
}

/// What a run is told of the proposal it made once a person decided it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Told {
    /// Whether the proposal was accepted.
    pub accepted: bool,
    /// The words the decision gave.
    pub words: Box<[u8]>,
}

/// A run's tool call writing a new note in the scope of its own task `goal`, which holds the notes a chat keeps.
#[must_use]
pub fn write_note(goal: u64, description: &str, body: &str) -> Tool {
    Tool::Note {
        entry: notes::New {
            name: 0,
            scope: notes::Scope::Goal { project: HOME, goal },
            description: description.as_bytes().into(),
            body: body.as_bytes().into(),
            references: skein_lib::List::with_capacity(1),
            author: notes::Author::Task { task: 0, attempt: 0 },
        },
        recalled: None,
        headline: None,
        records: Box::new([]),
    }
}

/// A run's tool call recalling the note of this name.
#[must_use]
pub fn recall_note(name: u64) -> Tool {
    Tool::Recall { by: notes::Recall::Name { name }, page: 0 }
}

impl D {
    /// The notes of the scope, as `reader` lists them: none where the reader may not read them.
    pub fn notes(&mut self, reader: Person, whose: Whose) -> Vec<Note> {
        let scope = match whose {
            Whose::Goal(goal) => notes::Scope::Goal { project: HOME, goal },
            Whose::Person(of) => notes::Scope::Party { party: of.party },
        };
        let read = Read::ScopedNotes { scope, description: None, from: None };
        let owner = self.world.signed_in.replace(reader.sign_in);
        let answer = self.world.party_read(read);
        self.world.signed_in = owner;
        let Answer::Page(page) = answer else { return Vec::new() };
        page.rows
            .iter()
            .filter_map(|row| match row {
                PageRow::Note(note) => Some(Note {
                    name: note.number,
                    whose,
                    description: note.description.bytes.clone(),
                    body: note.body.bytes.clone(),
                    revision: note.revision,
                }),
                _ => None,
            })
            .collect()
    }

    /// `by` corrects the note in these words, as its page does, naming the revision they saw. The refusal's words
    /// come back where the note has moved or they may not.
    pub fn correct_note(&mut self, by: Person, note: &Note, description: &str, body: &str) -> Result<(), String> {
        let change = people::NoteChange::Correct {
            description: description.as_bytes().into(),
            body: body.as_bytes().into(),
            references: Box::new([]),
            recalled: note.revision,
        };
        self.edit_note(by, note, change)
    }

    /// `by` deletes the note, naming the revision they saw. The refusal's words come back where the note has moved
    /// or they may not.
    pub fn delete_note(&mut self, by: Person, note: &Note) -> Result<(), String> {
        self.edit_note(by, note, people::NoteChange::Delete { recalled: note.revision })
    }

    fn edit_note(&mut self, by: Person, note: &Note, change: people::NoteChange) -> Result<(), String> {
        // A goal's notes are acted on in the home, a person's own lines in scope 0, as their pages do.
        let (scope, project) = match note.whose {
            Whose::Goal(goal) => (people::NoteScope::Goal { goal }, HOME),
            Whose::Person(of) => (people::NoteScope::Party { party: of.party }, 0),
        };
        let op = Op::EditNote { name: note.name, change: Box::new(change), place: Box::new(NotePlace::People(scope)) };
        match self.try_act_as(by, Some(project), op)? {
            people::Outcome::NoteEdited { .. } => Ok(()),
            other => Err(format!("the note was not edited: {other:?}")),
        }
    }

    /// The owner decides the proposal `proposal` of the task `task`, at the task's project, and the run is told. An
    /// accept leaves running work as it is: `Decision::Accept`'s `moves` is not read here.
    pub fn decide_proposal(&mut self, task: u64, proposal: u64, decision: Decision) {
        let decision = match decision {
            Decision::Accept { .. } => people::ProposalDecision::Accept,
            Decision::Reject(reason) => people::ProposalDecision::Reject { reason: reason.as_bytes().into() },
        };
        let op = Op::DecideProposal { proposer: people::Proposer::Task(task), proposal, decision, running: None };
        self.act_on(task, op);
        self.run_until_quiet();
    }

    /// What the task's runs were told of its proposal `proposal` once it was decided, none where they were told
    /// nothing.
    #[must_use]
    pub fn told_of_proposal(&self, task: u64, proposal: u64) -> Option<Told> {
        let heard = |word: &tasks::Word| match word.kind {
            tasks::MessageKind::ProposalDecision { proposal: found, accepted } if found == proposal => {
                Some(Told { accepted, words: word.words.clone() })
            }
            _ => None,
        };
        let waiting = live(&self.world, task).inbox.iter().find_map(heard);
        waiting.or_else(|| {
            let runs = self.world.assigned.iter().filter(|run| run.task == task);
            runs.flat_map(|run| run.messages.iter()).find_map(heard)
        })
    }
}
