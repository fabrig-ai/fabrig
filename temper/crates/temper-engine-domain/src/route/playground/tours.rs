//! Kept tours for the running playground (temper/docs/design/client/forge/family.md, 7.1).
use super::{Decision, Delivery, Domain, Env, Limits, Work, core, emit, forge};
use crate::ForgeReadAnswer;
use crate::route::page_reads;
use alloc::boxed::Box;
use core::reads::{Answer, Read, Reader, Why};
use forge::playground_story::{TourFocus, TourProgress, TourReached, TourStart, TourWhen};
use skein_lib::{List, Map, Queue, ReplyTo, Token};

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
    reached: Option<TourReached>,
}

#[derive(Debug, Hash)]
pub(crate) struct Tours {
    instance: Option<Instance>,
    armed: List<Armed>,
    chats: Map<Token, u32>,
    reads: Map<Token, ReadFlight>,
    revision: u32,
}

impl Tours {
    pub(crate) fn new(reads: u32) -> Self {
        Self {
            instance: None,
            armed: List::uncapped(),
            chats: Map::uncapped(),
            reads: Map::with_capacity(reads),
            revision: 0,
        }
    }

    pub(crate) const fn revision(&self) -> u32 {
        self.revision
    }

    pub(crate) fn idle(&self) -> bool {
        self.chats.is_empty() && self.reads.is_empty()
    }
}

fn publish(domain: &mut Domain) {
    domain.tours.revision = domain.tours.revision.checked_add(1).expect("playground revision space");
    domain.mark_forges();
}

pub(in crate::route) fn retire(domain: &mut Domain) {
    if domain.tours.instance.take().is_some() {
        domain.tours.armed.clear();
        domain.tours.chats = Map::uncapped();
        publish(domain);
    }
}

pub(crate) fn bound_chat(domain: &Domain, name: &[u8]) -> Option<u64> {
    let active = running(domain.forge.playground())?;
    if domain.tours.instance != Some(active) {
        return None;
    }
    let tour = named(domain, name)?;
    for armed in &domain.tours.armed {
        if armed.tour == tour {
            return armed.chat;
        }
    }
    None
}

fn named(domain: &Domain, name: &[u8]) -> Option<u32> {
    let config = domain.forge.playground_config()?;
    for (index, row) in config.story.tours.iter().enumerate() {
        if row.name.as_ref() == name {
            return Some(u32::try_from(index).expect("bounded screenplay tours"));
        }
    }
    None
}

pub(in crate::route) fn arm(domain: &mut Domain, project: u32, person: u64, name: &[u8]) -> TourStart {
    let Some(instance) = running(domain.forge.playground()) else { return TourStart::Refused };
    if instance.project != project {
        return TourStart::Refused;
    }
    let Some(tour) = named(domain, name) else { return TourStart::Refused };
    if domain.tours.instance != Some(instance) {
        retire(domain);
        domain.tours.instance = Some(instance);
    }
    for row in &domain.tours.armed {
        if row.tour == tour {
            return TourStart::Refused;
        }
    }
    domain.tours.armed.push(Armed { tour, person, chat: None, reached: None }).expect("one arm per tour");
    publish(domain);
    TourStart::Started
}

/// The ordinary chat admission supplies exact request bytes, not a title or a later message.
pub(in crate::route) fn candidate(domain: &Domain, project: u32, person: u64, words: &[u8]) -> Option<u32> {
    let instance = running(domain.forge.playground())?;
    if instance.project != project || domain.tours.instance != Some(instance) {
        return None;
    }
    let story = &domain.forge.playground_config()?.story;
    for (index, row) in domain.tours.armed.as_slice().iter().enumerate() {
        let tour = story.tours.get(usize::try_from(row.tour).expect("tour ordinal"))?;
        if row.person == person && row.chat.is_none() && tour.request.as_ref() == words {
            return Some(u32::try_from(index).expect("bounded armed tours"));
        }
    }
    None
}

pub(in crate::route) fn starting(domain: &mut Domain, request: Token, armed: u32) {
    domain.tours.chats.insert(request, armed).expect("one candidate per admitted chat");
}

pub(in crate::route) fn chat_refused(domain: &mut Domain, request: Token) {
    domain.tours.chats.remove(&request);
}

pub(in crate::route) fn chat_done(domain: &mut Domain, request: Token, token: Token) {
    let Some(armed) = domain.tours.chats.remove(&request) else { return };
    let Some(instance) = running(domain.forge.playground()) else { return };
    if domain.tours.instance != Some(instance) {
        return;
    }
    let Some(forge::ApplicationOutcome::Work(forge::WorkOutcome::Started { task, .. })) =
        domain.forge.application_outcome(token)
    else {
        return;
    };
    let row = domain.tours.armed.get_mut(armed).expect("the candidate's arm");
    if row.chat.is_none() {
        row.chat = Some(*task);
        reach(domain, armed, TourWhen::Request, None);
    }
}

/// One step at a time in story order. Later transitions use the bound chat and the story's way.
fn reach(domain: &mut Domain, armed: u32, when: TourWhen, focus: Option<TourFocus>) {
    let row = domain.tours.armed.get_mut(armed).expect("bound tour");
    let Some(config) = domain.forge.playground_config() else { return };
    let tour = config.story.tours.get(usize::try_from(row.tour).expect("tour ordinal")).expect("armed tour exists");
    let previous = match &row.reached {
        Some(reached) => reached.step,
        None => 0,
    };
    let Some(next) = tour.steps.get(usize::from(previous)) else { return };
    if next.when == when {
        row.reached = Some(TourReached {
            step: previous.checked_add(1).expect("bounded tour steps"),
            revision: domain.tours.revision.checked_add(1).expect("playground revision space"),
            focus,
        });
        publish(domain);
    }
}

/// A read keeps a snapshot while checking its targets with ordinary task reads.
#[derive(Debug, Hash)]
pub(in crate::route) struct ReadFlight {
    reply: ReplyTo,
    sign_in: u64,
    person: u64,
    row: forge::Playground,
    tours: Box<[TourProgress]>,
    checking: (u32, u64),
    remaining: Queue<(u32, u64)>,
}

fn snapshot(domain: &Domain, row: &forge::Playground) -> Box<[TourProgress]> {
    let Some(config) = domain.forge.playground_config() else { return Box::new([]) };
    let count = u32::try_from(config.story.tours.len()).expect("bounded screenplay tours");
    let mut tours = List::with_capacity(count);
    let active = running(Some(row));
    for index in 0..count {
        let mut progress = TourProgress::default();
        if active.is_some() && domain.tours.instance == active {
            for armed in &domain.tours.armed {
                if armed.tour == index {
                    progress.started = true;
                    progress.reached.clone_from(&armed.reached);
                    break;
                }
            }
        }
        tours.push(progress).expect("one progress value per story tour");
    }
    tours.into_boxed()
}

pub(in crate::route) fn read(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    sign_in: u64,
) {
    let frame = match page_reads::frame(domain, env, decision, sign_in) {
        Ok(frame) => frame,
        Err(why) => return refused(env, decision, reply, why),
    };
    let Some(row) = domain.forge.playground().copied() else {
        return deliver(env, decision, reply, None, Box::new([]));
    };
    let mut tours = snapshot(domain, &row);
    let mut remaining = Queue::uncapped();
    for (index, tour) in tours.iter_mut().enumerate() {
        let Some(reached) = &mut tour.reached else { continue };
        let number = u32::try_from(index).expect("bounded tours");
        // Needs you identities belong to the question's recipient, the tour's person.
        if let Some(TourFocus::Need { .. }) = &reached.focus
            && !owned(&domain.tours.armed, number, frame.party)
        {
            reached.focus = None;
        }
        if let Some(focus) = &reached.focus {
            match focus {
                TourFocus::Offer { chat, .. } => remaining.push((number, *chat)),
                TourFocus::ChatWork { task } | TourFocus::Need { task, .. } | TourFocus::FailedCheck { task } => {
                    remaining.push((number, *task));
                }
                TourFocus::Work { tasks } => {
                    for &task in tasks {
                        remaining.push((number, task));
                    }
                }
            }
        }
    }
    let Some(checking) = remaining.pop() else {
        return deliver(env, decision, reply, Some(row), tours);
    };
    issue(domain, env, decision, ReadFlight { reply, sign_in, person: frame.party, row, tours, checking, remaining });
}

fn owned(armed: &List<Armed>, tour: u32, person: u64) -> bool {
    for row in armed {
        if row.tour == tour {
            return row.person == person;
        }
    }
    false
}

fn issue(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, read: ReadFlight) {
    let token = domain.fresh_part();
    let reader = Reader::Application { reply: ReplyTo::new(token), party: read.person };
    let task = read.checking.1;
    match domain.tours.reads.insert(token, read) {
        Ok(_) => domain.work.push(Work::Engine(core::Event::Party(core::engine::party::In::Read {
            reader,
            read: Read::Task { task },
        }))),
        Err((_, read)) => refused(env, decision, read.reply, Why::Busy),
    }
}

pub(in crate::route) fn take_read(domain: &mut Domain, token: Token) -> Option<ReadFlight> {
    domain.tours.reads.remove(&token)
}

pub(in crate::route) fn read_answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    mut read: ReadFlight,
    answer: &Answer,
) {
    if domain.forge.playground() != Some(&read.row) {
        // A reset cannot complete a read carrying identities from the retired instance.
        let row = domain.forge.playground().copied();
        let mut tours = match &row {
            Some(row) => snapshot(domain, row),
            None => Box::new([]),
        };
        for tour in &mut tours {
            if let Some(reached) = &mut tour.reached {
                reached.focus = None;
            }
        }
        return deliver(env, decision, read.reply, row, tours);
    }
    let (index, task) = read.checking;
    let visible = match temper_engine_domain_views::task_lineage::task_document(answer) {
        Some(row) => Some(row.project) == read.row.project,
        None => false,
    };
    if !visible
        && let Some(tour) = read.tours.get_mut(usize::try_from(index).expect("tour ordinal"))
        && let Some(reached) = &mut tour.reached
    {
        redact(reached, task);
    }
    if let Some(checking) = read.remaining.pop() {
        read.checking = checking;
        issue(domain, env, decision, read);
    } else {
        match page_reads::frame(domain, env, decision, read.sign_in) {
            Ok(frame) if frame.party == read.person => deliver(env, decision, read.reply, Some(read.row), read.tours),
            Ok(_) => refused(env, decision, read.reply, Why::Unknown),
            Err(why) => refused(env, decision, read.reply, why),
        }
    }
}

fn redact(reached: &mut TourReached, task: u64) {
    if let Some(TourFocus::Work { tasks }) = &mut reached.focus {
        let mut visible = List::with_capacity(u32::try_from(tasks.len()).expect("bounded work focus"));
        for &number in tasks.as_ref() {
            if number != task {
                visible.push(number).expect("at most the previous targets");
            }
        }
        if !visible.is_empty() {
            *tasks = visible.into_boxed();
            return;
        }
    }
    reached.focus = None;
}

fn deliver(
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    row: Option<forge::Playground>,
    tours: Box<[TourProgress]>,
) {
    emit(decision, &env.limits, Delivery::ForgeRead { reply, answer: ForgeReadAnswer::Playground { row, tours } });
}

fn refused(env: &Env<Limits>, decision: &mut Decision, reply: ReplyTo, why: Why) {
    emit(decision, &env.limits, Delivery::Read { reply, answer: Answer::None(why) });
}
