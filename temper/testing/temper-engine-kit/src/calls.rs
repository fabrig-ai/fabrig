//! An agent's host calls and a person's acts that may be refused: the tools a run makes in order through the
//! world's scripted call, kept with their answers, and the one place an act of a signed-in person is sent and
//! its outcome awaited.
use crate::palette::HOME;
use crate::{D, Person, TICKS};
use jig_domain_contract::ops::{Act, Actor, Op};
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_core::reads::{Answer, Read};
use jig_domain_notes as notes;
use jig_domain_people as people;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain::{CallAnswer, Tool};

/// A call a run made, and how it was answered.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Called {
    /// The task whose run made the call.
    pub task: u64,
    pub tool: Tool,
    pub answer: CallAnswer,
}

/// A chat's document as its page shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ChatDocument {
    pub title: Box<[u8]>,
    pub body: Box<[u8]>,
}

impl D {
    /// The calls the runs made by `Act::Call`, in order.
    #[must_use]
    pub fn called(&self) -> &[Called] {
        &self.called
    }

    /// The call a goal's run makes to delegate to its way's recipe `recipe`, in these words.
    #[must_use]
    pub fn delegate_to(recipe: &str, words: &str) -> Tool {
        Tool::Goal {
            work: engine::RoleWork::default(),
            recipe: Some(recipe.as_bytes().into()),
            agree: false,
            advisor: false,
            words: words.as_bytes().into(),
        }
    }

    /// The run makes the calls, one after the other, and parks.
    pub(crate) fn calling(&mut self, run: &engine::Assignment, tools: Vec<Tool>) {
        for tool in tools {
            let number = self.call_number();
            // A read of the deployment has no `CallAnswer`: it is told as facts (`asking.rs`).
            if matches!(tool, Tool::See { .. }) {
                let answer = self.world.scripted_see(run, number, tool);
                self.reads.push(crate::Facts::of(&answer));
                continue;
            }
            let answer = self.world.scripted_call(run, number, tool.clone());
            self.called.push(Called { task: run.task, tool, answer });
        }
        self.park(run);
    }

    /// The person acts in the project's scope, or the deployment's where `project` is none, and waits for the
    /// outcome. The refusal's words come back where they may not.
    pub fn try_act_as(&mut self, person: Person, project: Option<u32>, op: Op) -> Result<people::Outcome, String> {
        let scope = project.map_or(ApplicationScope::Deployment, ApplicationScope::Project);
        let outcome = self.act_in(person.sign_in, scope, op)?;
        self.run_until_quiet();
        Ok(outcome)
    }

    /// The chat's document as its page shows it, none where its run has written none.
    pub fn chat_document(&mut self, chat: u64) -> Option<ChatDocument> {
        let project = self.projects.get(&chat).copied().unwrap_or(HOME);
        let read =
            Read::ScopedNotes { scope: notes::Scope::Goal { project, goal: chat }, description: None, from: None };
        let Answer::Page(page) = self.world.party_read(read) else { panic!("chat {chat}'s notes are no page") };
        page.rows.iter().find_map(|row| match row {
            jig_domain_core::reads::PageRow::Note(note) if !note.description.bytes.starts_with(b"work:") => {
                Some(ChatDocument { title: note.description.bytes.clone(), body: note.body.bytes.clone() })
            }
            _ => None,
        })
    }

    /// An act of the signed-in session in `scope`, sent and its outcome awaited: the outcome, or the refusal's
    /// words. What the act changed is not yet settled.
    pub(crate) fn act_in(&mut self, sign_in: u64, scope: ApplicationScope, op: Op) -> Result<people::Outcome, String> {
        let key = self.next_key();
        let before = self.world.web_replies.len();
        self.world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new(Act::one(
                Actor::Party { reply: ReplyTo::new(Token::new(u64::from(key))), sign_in, key: [key; 16] },
                scope,
                op,
            )),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        for _ in 0..TICKS {
            match self.world.web_replies.get(before) {
                Some(people::Reply::Outcome(people::Outcome::Refused(why))) => return Err(format!("{why:?}")),
                Some(people::Reply::Refused(why)) => return Err(format!("{why:?}")),
                Some(people::Reply::Outcome(outcome)) => return Ok(outcome.clone()),
                Some(reply) => panic!("the act got {reply:?}"),
                None => self.world.tick(),
            }
        }
        panic!("the act got no outcome");
    }
}
