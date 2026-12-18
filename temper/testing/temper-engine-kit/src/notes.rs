//! Notes and the proposals a run's tasks and standing roles make: a run writes and recalls notes by its tools, a
//! person corrects or deletes them where their scope lets them, and a person rejects the proposal of a run and
//! the run is told why.
use crate::agents::live;
use crate::palette::HOME;
use crate::{D, Person};
use jig_domain_contract::ops::{NotePlace, Op};
use jig_domain_core::reads::{Answer, PageRow, Read};
use jig_domain_notes as notes;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use temper_engine_domain::Tool;

/// A note of a goal's scope, as its page shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Note {
    /// The note's name: its number.
    pub name: u64,
    /// The goal whose scope it is in.
    pub goal: u64,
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
    /// The notes of the goal's scope, as its page shows them.
    pub fn goal_notes(&mut self, goal: u64) -> Vec<Note> {
        let read =
            Read::ScopedNotes { scope: notes::Scope::Goal { project: HOME, goal }, description: None, from: None };
        let Answer::Page(page) = self.world.party_read(read) else { panic!("the goal's notes are no page") };
        page.rows
            .iter()
            .filter_map(|row| match row {
                PageRow::Note(note) => Some(Note {
                    name: note.number,
                    goal,
                    description: note.description.bytes.clone(),
                    body: note.body.bytes.clone(),
                    revision: note.revision,
                }),
                _ => None,
            })
            .collect()
    }

    /// The person corrects the note in these words, as its page does, naming the revision they saw.
    /// The refusal's words come back where the note has moved or the person may not.
    pub fn correct_note(&mut self, person: Person, note: &Note, description: &str, body: &str) -> Result<(), String> {
        let change = people::NoteChange::Correct {
            description: description.as_bytes().into(),
            body: body.as_bytes().into(),
            references: Box::new([]),
            recalled: note.revision,
        };
        self.edit_note(person, note.name, change, people::NoteScope::Goal { goal: note.goal })
    }

    /// The person deletes the note as its page does, naming the revision they saw and the scope they act in: a
    /// note of another scope has moved from what they saw, and the refusal's words come back.
    pub fn delete_note(&mut self, person: Person, note: &Note, scope: people::NoteScope) -> Result<(), String> {
        self.edit_note(person, note.name, people::NoteChange::Delete { recalled: note.revision }, scope)
    }

    fn edit_note(
        &mut self,
        person: Person,
        name: u64,
        change: people::NoteChange,
        scope: people::NoteScope,
    ) -> Result<(), String> {
        let op = Op::EditNote { name, change: Box::new(change), place: Box::new(NotePlace::People(scope)) };
        match self.try_act_as(person, Some(HOME), op)? {
            people::Outcome::NoteEdited { .. } => Ok(()),
            other => Err(format!("the note was not edited: {other:?}")),
        }
    }

    /// The owner rejects the proposal `proposal` of the task `task`, in these words: the proposal is no longer
    /// pending.
    pub fn reject_proposal(&mut self, task: u64, proposal: u64, reason: &str) {
        let decision = people::ProposalDecision::Reject { reason: reason.as_bytes().into() };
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
