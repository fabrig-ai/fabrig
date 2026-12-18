//! What a person's asking chats keep about them: the lines a run keeps with its `remember` call, the lines the
//! person's page lists, and the section of the brief that reads them back to the person's next asking chat.
use crate::{D, Person};
use jig_domain_contract::ops::{NotePlace, Op};
use jig_domain_core::brief;
use jig_domain_core::reads::{Answer, PageRow, Read};
use jig_domain_notes as notes;
use jig_domain_people as people;
use temper_engine_domain as engine;
use temper_engine_domain::{RememberAction, Tool};

/// A line kept about a person, as their page lists it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Kept {
    /// The line's words.
    pub words: Box<[u8]>,
    /// The line's name: its number.
    pub name: u64,
    /// The revision a person must name to correct or delete it.
    pub revision: u32,
}

/// A run's tool call keeping this line about its person.
#[must_use]
pub fn remember(words: &str) -> Tool {
    Tool::Remember { action: RememberAction::Add { text: words.as_bytes().into() } }
}

/// A run's tool call changing the person's line `line` (counted from 1) to these words.
#[must_use]
pub fn remember_change(line: u32, words: &str) -> Tool {
    Tool::Remember { action: RememberAction::Change { line, text: words.as_bytes().into() } }
}

impl D {
    /// The lines kept about `of`, as `reader` lists them: none where the reader may not read them.
    pub fn kept_lines(&mut self, reader: Person, of: Person) -> Vec<Kept> {
        let read = Read::ScopedNotes { scope: notes::Scope::Party { party: of.party }, description: None, from: None };
        let owner = self.world.signed_in.replace(reader.sign_in);
        let answer = self.world.party_read(read);
        self.world.signed_in = owner;
        let Answer::Page(page) = answer else { return Vec::new() };
        let rows = page.rows.iter();
        rows.filter_map(|row| match row {
            PageRow::Note(note) => {
                Some(Kept { words: note.description.bytes.clone(), name: note.number, revision: note.revision })
            }
            _ => None,
        })
        .collect()
    }

    /// `by` deletes the line kept about `of`, naming the revision they saw. The refusal's words come back where
    /// they may not.
    pub fn delete_kept_line(&mut self, by: Person, of: Person, line: &Kept) -> Result<(), String> {
        self.edit_kept_line(by, of, line, people::NoteChange::Delete { recalled: line.revision })
    }

    /// `by` corrects the line kept about `of` to these words, naming the revision they saw. The refusal's words
    /// come back where they may not.
    pub fn correct_kept_line(&mut self, by: Person, of: Person, line: &Kept, words: &str) -> Result<(), String> {
        let change = people::NoteChange::Correct {
            description: words.as_bytes().into(),
            body: Box::new([]),
            references: Box::new([]),
            recalled: line.revision,
        };
        self.edit_kept_line(by, of, line, change)
    }

    fn edit_kept_line(
        &mut self,
        by: Person,
        of: Person,
        line: &Kept,
        change: people::NoteChange,
    ) -> Result<(), String> {
        // A person's own lines are acted on in scope 0, as their page does.
        let place = NotePlace::People(people::NoteScope::Party { party: of.party });
        let op = Op::EditNote { name: line.name, change: Box::new(change), place: Box::new(place) };
        match self.try_act_as(by, Some(0), op)? {
            people::Outcome::NoteEdited { .. } => Ok(()),
            other => Err(format!("the line was not edited: {other:?}")),
        }
    }

    /// What the newest run of the task read of its brief's "Kept about this person", none where its brief
    /// holds no such section.
    #[must_use]
    pub fn preferences(&self, task: u64) -> Option<String> {
        let mut runs = self.world.assigned[..self.agents.runs].iter().filter(|run| run.task == task);
        let kind = engine::BriefKind::Core(brief::Core::Preferences);
        let section = runs.next_back()?.sections.iter().find(|section| section.kind == kind)?;
        let engine::BriefBody::Text(text) = &section.body else { return None };
        Some(String::from_utf8_lossy(text).into_owned())
    }
}
