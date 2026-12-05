//! The start's ordered, signed-in admissions (temper/docs/design/protocol/setup/playground.md, 2).
use super::{Signer, Start, arrival, key, person};
use alloc::boxed::Box;
use forge::playground_story::{Act, Arrival, Story};
use jig_domain_core_vocabulary::people;
use skein_lib::{List, Map, Token, Wall, bytes};
use temper_engine_domain_boundary::{Application, StartChat};
use temper_engine_domain_forge as forge;

#[derive(Hash, Debug)]
pub struct History {
    attempt: ArrivalAttempt,
    next: usize,
    stage: Stage,
    observation: arrival::Observation,
}

#[derive(Hash, Debug)]
#[expect(clippy::partial_pub_fields, reason = "the routing identity is public; only history binds receipts")]
pub struct ArrivalAttempt {
    pub request: Token,
    pub project: u32,
    pub party: u64,
    pub sign_in: u64,
    pub forge: u16,
    tasks: Map<Box<[u8]>, u64>,
}

impl ArrivalAttempt {
    /// A named receipt belonging to this start, never resolved by a title search.
    #[must_use]
    pub fn task(&self, name: &[u8]) -> Option<u64> {
        self.tasks.get(name).copied()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Stage {
    Ways,
    Acknowledging,
    Baseline,
    Baselining,
    Ready,
    Acting,
    SetTriager(u64),
    SettingTriager(u64),
    Arrival,
}

#[derive(Debug)]
pub enum Action {
    Wait,
    Continue,
    Complete,
    Refuse,
    Ways,
    Baseline,
    SetTriager(u64),
    Create { shape: person::Shape, words: Box<[u8]> },
    Admit(Application),
}

impl History {
    #[must_use]
    pub fn new(start: &Start) -> Self {
        Self {
            attempt: ArrivalAttempt {
                request: start.request,
                project: start.project.expect("adopted in the playground project"),
                party: start.signer.party,
                sign_in: start.signer.sign_in,
                forge: start.forge,
                tasks: Map::uncapped(),
            },
            next: 0,
            stage: Stage::Ways,
            observation: arrival::Observation::new(),
        }
    }

    #[must_use]
    pub const fn attempt(&self) -> &ArrivalAttempt {
        &self.attempt
    }

    #[must_use]
    pub fn arriving(&self) -> Option<&ArrivalAttempt> {
        if self.stage == Stage::Arrival { Some(&self.attempt) } else { None }
    }

    pub fn observe(
        &mut self,
        forge: &forge::Domain,
        now: Wall,
        limits: &forge::Limits,
        commit: u64,
    ) -> arrival::Advance {
        self.observation.advance(&self.attempt, forge, now, limits, commit)
    }

    pub fn ready(&mut self, commit: u64) {
        self.observation.ready(commit);
    }

    #[must_use]
    pub fn failure(&self, story: &Story) -> forge::StartFailure {
        let act = match self.stage {
            Stage::Ways | Stage::Acknowledging => b"keep-ways".as_slice(),
            Stage::Baseline | Stage::Baselining => b"brief-baseline".as_slice(),
            Stage::Ready | Stage::Acting | Stage::SetTriager(_) | Stage::SettingTriager(_) | Stage::Arrival => {
                name(story.prelude.get(self.next).expect("refused act"))
            }
        };
        let act = bytes::copy_of(act.get(..act.len().min(256)).expect("bounded act name"));
        forge::StartFailure::Prelude { act }
    }

    pub fn advance(&mut self, forge: &forge::Domain) -> Action {
        match self.stage {
            Stage::Ways => Action::Ways,
            Stage::Baseline => Action::Baseline,
            Stage::Ready => self.advance_act(forge),
            Stage::SetTriager(task) => Action::SetTriager(task),
            Stage::Acknowledging | Stage::Baselining | Stage::Acting | Stage::SettingTriager(_) | Stage::Arrival => {
                Action::Wait
            }
        }
    }

    fn advance_act(&mut self, forge: &forge::Domain) -> Action {
        let project = self.attempt.project;
        let story = &forge.playground_config().expect("active playground has a story").story;
        let Some(act) = story.prelude.get(self.next) else {
            if marks(&story.arrival) {
                self.stage = Stage::Arrival;
                return Action::Wait;
            }
            return Action::Complete;
        };
        match act {
            Act::Await { landed } => {
                let Some(home) = arrival::story_home(forge, project, self.attempt.forge) else { return Action::Wait };
                if !arrival::landed(forge, &self.attempt, home, landed) {
                    return Action::Wait;
                }
                // No admission or reply to bind; the next drain advances the following act.
                self.next = self.next.checked_add(1).expect("one step per act");
                Action::Continue
            }
            Act::Chat { words, ask_temper: true, .. } => {
                Action::Create { shape: person::Shape::Ask, words: words.clone() }
            }
            Act::Chat { words, ask_temper: false, .. } => Action::Admit(Application::StartChat(Box::new(StartChat {
                project,
                words: words.clone(),
                budget: None,
                deadline: None,
                llm: None,
                after: Box::new([]),
            }))),
            Act::Triager { words, .. } => Action::Create { shape: person::Shape::Triager, words: words.clone() },
            Act::Accept { chat, way, .. } => {
                let Some(task) = self.attempt.task(chat) else { return Action::Refuse };
                let Some(copy) = forge.copy(task) else { return Action::Wait };
                let Some(offer) = standing(copy, way) else { return Action::Wait };
                Action::Admit(Application::AcceptOffer(forge::AcceptOffer {
                    project,
                    task,
                    offer,
                    budget: forge::OpenBudget::AsAllowed,
                }))
            }
            Act::Work { way, words, after, .. } => {
                let mut call = temper_engine_domain_ways::work::creation(project, words.clone());
                call.way = Some(way.clone());
                let mut dependencies = List::uncapped();
                for name in after {
                    let Some(task) = self.attempt.task(name) else { return Action::Refuse };
                    dependencies.push(task).expect("one dependency per name");
                }
                call.after = dependencies.into_boxed();
                Action::Admit(Application::StartWork(Box::new(call)))
            }
        }
    }

    pub fn sign(&mut self, stage: Stage, original: [u8; 16]) -> Signer {
        self.stage = stage;
        let index = u64::try_from(self.next).expect("act index").to_be_bytes();
        let purpose = match stage {
            Stage::Acknowledging => b"prelude-ways".as_slice(),
            Stage::Baselining => b"prelude-brief-baseline",
            Stage::Arrival => b"prelude-brief-refresh",
            Stage::Acting => b"prelude-act\0",
            Stage::SettingTriager(_) => b"prelude-triager\0",
            Stage::Ways | Stage::Baseline | Stage::Ready | Stage::SetTriager(_) => unreachable!("an admission's stage"),
        };
        let key = key(original, &bytes::concat(&[purpose, &index]));
        Signer { sign_in: self.attempt.sign_in, party: self.attempt.party, key }
    }

    /// False means the reply refused the prelude. Refresh itself is not a mark.
    #[must_use]
    pub fn application(&mut self, story: &Story, answer: Option<forge::Answered>) -> bool {
        if self.stage == Stage::Acknowledging
            && let Some(forge::Answered::Dismiss(forge::DismissAnswer::Dismissed)) = answer
        {
            self.stage = if story.arrival.brief { Stage::Baseline } else { Stage::Ready };
            return true;
        }
        if self.stage == Stage::Baselining
            && let Some(forge::Answered::Looked(forge::LookedAnswer::Looked)) = answer
        {
            self.stage = Stage::Ready;
            return true;
        }
        if self.stage == Stage::Arrival {
            // Refresh is an ordinary request; only its committed status report can satisfy the mark.
            return true;
        }
        if self.stage == Stage::Acting {
            let act = story.prelude.get(self.next).expect("sent act");
            if let Some(forge::Answered::Work(forge::WorkOutcome::Started { task, .. })) = &answer {
                match act {
                    Act::Chat { ask_temper: false, .. } | Act::Work { .. } => return self.bind(act, *task, &[]),
                    Act::Chat { ask_temper: true, .. }
                    | Act::Accept { .. }
                    | Act::Triager { .. }
                    | Act::Await { .. } => {}
                }
            }
            if let Act::Accept { goals, .. } = act {
                if let Some(forge::Answered::Adopt(forge::ApplicationOutcome::OfferLanding { task })) = &answer
                    && goals.is_empty()
                {
                    return self.bind(act, *task, &[]);
                }
                if let Some(forge::Answered::Adopt(forge::ApplicationOutcome::OfferStarted {
                    task, goals: made, ..
                })) = &answer
                    && goals.len() == made.len()
                {
                    return self.bind(act, *task, made);
                }
            }
        }
        false
    }

    #[must_use]
    pub fn person(&mut self, story: &Story, outcome: Option<people::Outcome>) -> bool {
        let act = story.prelude.get(self.next);
        if let Some(people::Outcome::Created { first, .. }) = &outcome
            && self.stage == Stage::Acting
            && let Some(act) = act
        {
            match act {
                Act::Chat { ask_temper: true, .. } => return self.bind(act, *first, &[]),
                Act::Triager { .. } => {
                    self.stage = Stage::SetTriager(*first);
                    return true;
                }
                Act::Chat { ask_temper: false, .. } | Act::Accept { .. } | Act::Work { .. } | Act::Await { .. } => {}
            }
        }
        if let Some(people::Outcome::SettingsChanged { .. }) = outcome
            && let Some(act) = act
        {
            match self.stage {
                Stage::SettingTriager(task) => match act {
                    Act::Triager { .. } => return self.bind(act, task, &[]),
                    Act::Chat { .. } | Act::Accept { .. } | Act::Work { .. } | Act::Await { .. } => {}
                },
                Stage::Ways
                | Stage::Acknowledging
                | Stage::Baseline
                | Stage::Baselining
                | Stage::Ready
                | Stage::Acting
                | Stage::SetTriager(_)
                | Stage::Arrival => {}
            }
        }
        false
    }

    fn bind(&mut self, act: &Act, task: u64, made: &[u64]) -> bool {
        let goals: &[Box<[u8]>] = match act {
            Act::Accept { goals, .. } => goals,
            Act::Chat { .. } | Act::Work { .. } | Act::Triager { .. } | Act::Await { .. } => &[],
        };
        assert_eq!(goals.len(), made.len(), "validated receipt count");
        if !self.bind_task(name(act), task) {
            return false;
        }
        for (goal, &task) in goals.iter().zip(made) {
            if !self.bind_task(goal, task) {
                return false;
            }
        }
        self.next = self.next.checked_add(1).expect("one step per act");
        self.stage = Stage::Ready;
        true
    }

    fn bind_task(&mut self, name: &[u8], task: u64) -> bool {
        if self.attempt.task(name).is_some() {
            return false;
        }
        self.attempt.tasks.insert(bytes::copy_of(name), task).expect("one task per story name");
        true
    }
}

fn name(act: &Act) -> &[u8] {
    match act {
        Act::Chat { name, .. } | Act::Accept { name, .. } | Act::Work { name, .. } | Act::Triager { name, .. } => name,
        Act::Await { .. } => b"await",
    }
}

fn marks(arrival: &Arrival) -> bool {
    !arrival.landed.is_empty()
        || arrival.question.is_some()
        || arrival.triager.is_some()
        || arrival.checking.is_some()
        || arrival.landing.is_some()
        || arrival.brief
}

fn standing(copy: &forge::CopyRecord, way: &[u8]) -> Option<u32> {
    // Landing offers may also be the legacy single offer. Pick the latest
    // standing exit of the named way, not the latest offer across all ways.
    let mut latest = None;
    if let Some(offer) = &copy.offer {
        latest = standing_number(offer, way);
    }
    for entry in &copy.offers {
        latest = latest.max(standing_number(&entry.offer, way));
    }
    latest
}

fn standing_number(offer: &forge::CopyOffer, way: &[u8]) -> Option<u32> {
    if offer.state == forge::CopyOfferState::Standing && offer.way.as_deref() == Some(way) {
        Some(offer.number)
    } else {
        None
    }
}
