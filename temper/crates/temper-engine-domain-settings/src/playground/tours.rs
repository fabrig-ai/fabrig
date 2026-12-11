//! The tour ledger and its owned reads (temper/docs/design/client/forge/family.md, 7.1).
mod progress;
mod reading;

use alloc::boxed::Box;
use forge::playground_story::{TourProgress, TourQuestion, TourReached, TourStart, TourWhen};
use progress::NeedRead;
pub use progress::Observation;
pub use reading::{ReadFlight, Reading, checked, denied};
use skein_forge::api::Commit;
use skein_lib::{List, Map, Token, Wall};
use temper_engine_domain_forge as forge;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Instance {
    project: u32,
    forge: u16,
}

fn running(row: Option<&forge::Playground>) -> Option<Instance> {
    let row = row?;
    if row.state != forge::PlaygroundState::Running {
        return None;
    }
    Some(Instance { project: row.project?, forge: row.forge })
}

#[derive(Debug, Hash)]
struct Armed {
    tour: u32,
    person: u64,
    chat: Option<u64>,
    offer: Option<u32>,
    work: Option<Accepted>,
    red: Option<Red>,
    needs_at: Option<u64>,
    question: Option<Question>,
    reached: Option<TourReached>,
}

#[derive(Debug, Hash)]
struct Question {
    target: TourQuestion,
    answered: bool,
}

#[derive(Debug, Hash)]
struct Accepted {
    task: u64,
    goals: Box<[u64]>,
}

#[derive(Debug, Hash)]
struct Red {
    goal: u64,
    task: u64,
    failed_head: Commit,
    repaired_head: Option<Commit>,
}

#[derive(Debug, Hash)]
pub struct Ledger {
    instance: Option<Instance>,
    armed: List<Armed>,
    chats: Map<Token, u32>,
    need: Option<NeedRead>,
    revision: u32,
}

impl Ledger {
    #[must_use]
    #[expect(clippy::new_without_default, reason = "the root constructs its one ledger explicitly")]
    pub fn new() -> Self {
        Self { instance: None, armed: List::uncapped(), chats: Map::uncapped(), need: None, revision: 0 }
    }

    #[must_use]
    pub const fn revision(&self) -> u32 {
        self.revision
    }

    #[must_use]
    pub fn idle(&self) -> bool {
        self.chats.is_empty() && self.need.is_none()
    }
    fn publish(&mut self) {
        self.revision = self.revision.checked_add(1).expect("playground revision space");
    }

    pub fn retire(&mut self) {
        if self.instance.take().is_some() {
            self.armed.clear();
            self.chats = Map::uncapped();
            self.publish();
        }
    }

    #[must_use]
    pub fn bound_chat(&self, forge: &forge::Domain, name: &[u8]) -> Option<u64> {
        let active = running(forge.playground())?;
        if self.instance != Some(active) {
            return None;
        }
        let tour = named(forge, name)?;
        for armed in &self.armed {
            if armed.tour == tour {
                return armed.chat;
            }
        }
        None
    }

    pub fn arm(&mut self, forge: &forge::Domain, project: u32, person: u64, name: &[u8]) -> TourStart {
        let Some(instance) = running(forge.playground()) else { return TourStart::Refused };
        if instance.project != project {
            return TourStart::Refused;
        }
        let Some(tour) = named(forge, name) else { return TourStart::Refused };
        if self.instance != Some(instance) {
            self.retire();
            self.instance = Some(instance);
        }
        for row in &self.armed {
            if row.tour == tour {
                return TourStart::Refused;
            }
        }
        self.armed
            .push(Armed {
                tour,
                person,
                chat: None,
                offer: None,
                work: None,
                red: None,
                needs_at: None,
                question: None,
                reached: None,
            })
            .expect("one arm per tour");
        self.publish();
        TourStart::Started
    }

    /// The ordinary chat admission supplies exact request bytes, not a title or a later message.
    #[must_use]
    pub fn candidate(&self, forge: &forge::Domain, project: u32, person: u64, words: &[u8]) -> Option<u32> {
        let instance = running(forge.playground())?;
        if instance.project != project || self.instance != Some(instance) {
            return None;
        }
        let story = &forge.playground_config()?.story;
        for (index, row) in self.armed.as_slice().iter().enumerate() {
            let tour = story.tours.get(usize::try_from(row.tour).expect("tour ordinal"))?;
            if row.person == person && row.chat.is_none() && tour.request.as_ref() == words {
                return Some(u32::try_from(index).expect("bounded armed tours"));
            }
        }
        None
    }

    pub fn starting(&mut self, request: Token, armed: u32) {
        self.chats.insert(request, armed).expect("one candidate per admitted chat");
    }

    pub fn chat_refused(&mut self, request: Token) {
        self.chats.remove(&request);
    }

    pub fn chat_done(&mut self, forge: &forge::Domain, request: Token, token: Token, wall: Wall) {
        let Some(armed) = self.chats.remove(&request) else { return };
        let Some(instance) = running(forge.playground()) else { return };
        if self.instance != Some(instance) {
            return;
        }
        let Some(forge::ApplicationOutcome::Work(forge::WorkOutcome::Started { task, .. })) =
            forge.application_outcome(token)
        else {
            return;
        };
        let row = self.armed.get_mut(armed).expect("the candidate's arm");
        if row.chat.is_none() {
            row.chat = Some(*task);
            self.reach(forge, armed, TourWhen::Request, None, wall);
        }
    }

    fn snapshot(&self, forge: &forge::Domain, row: &forge::Playground) -> Box<[TourProgress]> {
        let Some(config) = forge.playground_config() else { return Box::new([]) };
        let count = u32::try_from(config.story.tours.len()).expect("bounded screenplay tours");
        let mut tours = List::with_capacity(count);
        let active = running(Some(row));
        for index in 0..count {
            let mut progress = TourProgress::default();
            if active.is_some() && self.instance == active {
                for armed in &self.armed {
                    if armed.tour == index {
                        progress.started = true;
                        progress.reached.clone_from(&armed.reached);
                        progress.chat = armed.chat;
                        if let Some(question) = &armed.question
                            && question.answered
                        {
                            progress.answered_question = Some(question.target);
                        }
                        if let Some(work) = &armed.work {
                            progress.work = Some(work.task);
                        }
                        break;
                    }
                }
            }
            tours.push(progress).expect("one progress value per story tour");
        }
        tours.into_boxed()
    }
}

fn named(forge: &forge::Domain, name: &[u8]) -> Option<u32> {
    let config = forge.playground_config()?;
    for (index, row) in config.story.tours.iter().enumerate() {
        if row.name.as_ref() == name {
            return Some(u32::try_from(index).expect("bounded screenplay tours"));
        }
    }
    None
}
