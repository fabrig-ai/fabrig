//! The browser timeline projects the story's order and the latest visible reach
//! (temper/docs/design/client/forge/family.md, 7.1).
use super::{Frame, card_text, icon, taken};
use crate::{
    look,
    words::{Times, Word, Words},
};
use alloc::boxed::Box;
use core::cmp::Ordering;
use skein_lib::Wall;
use skein_ui::{Builder, Role, Run, State, Style, phrases::Hole};
use temper_client_domain::{
    Address, Domain, PlaygroundAct, PlaygroundStepFailure,
    address::{Filter, InboxDetail, NeedKey, TaskNeed},
    forge::{PlaygroundTour, TourFocus, TourLook, TourPlace, TourStep, TourWhen},
    pages::{Act, chat::Accepted},
};
use temper_client_view_parts::forge::bindings::Meaning;

pub(super) struct At<'a> {
    pub(super) tour: &'a PlaygroundTour,
    index: usize,
    kind: Kind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Send,
    Waiting,
    Accept,
    Answer,
    Live,
    Finished,
}

impl<'a> At<'a> {
    pub(super) fn of(tour: &'a PlaygroundTour) -> Option<Self> {
        let Some(reach) = &tour.reached else {
            let first = tour.steps.first()?;
            let kind = if first.when == TourWhen::Request { Kind::Send } else { Kind::Waiting };
            return Some(Self { tour, index: 0, kind });
        };
        let index = usize::from(reach.step.checked_sub(1)?);
        let step = tour.steps.get(index)?;
        // Request observed but its next transition hasn't held yet. Waiting and
        // standing are the same authored offer step, not two timeline entries.
        if step.when == TourWhen::Request {
            let next = index.checked_add(1)?;
            if let Some(step) = tour.steps.get(next)
                && step.when == TourWhen::Offer
            {
                return Some(Self { tour, index: next, kind: Kind::Waiting });
            }
        }
        let kind = match step.when {
            TourWhen::Request => Kind::Waiting,
            TourWhen::Offer => Kind::Accept,
            TourWhen::Question => Kind::Answer,
            TourWhen::Accepted
            | TourWhen::ConcurrentGoals
            | TourWhen::CiFailed
            | TourWhen::CiPassedAgain
            | TourWhen::QuestionAnswered => Kind::Live,
            TourWhen::Landed | TourWhen::MilestoneEnded => Kind::Finished,
        };
        Some(Self { tour, index, kind })
    }

    pub(super) fn count(&self, w: &Words) -> Box<[u8]> {
        if self.kind == Kind::Finished {
            return w.say(Word::PlaygroundDone, &[]);
        }
        w.say(
            Word::PlaygroundCount,
            &[
                Hole::Number(
                    u64::try_from(self.index.checked_add(1).expect("step index fits")).expect("step count fits"),
                ),
                Hole::Number(u64::try_from(self.tour.steps.len()).expect("step count fits")),
            ],
        )
    }

    pub(super) fn title(&self) -> &[u8] {
        title(self.tour.steps.get(self.index).expect("the displayed step exists"))
    }

    pub(super) fn mini(&self) -> Option<Style> {
        match self.kind {
            Kind::Send | Kind::Accept | Kind::Answer => Some(look::PLAYGROUND_MINI_YOURS),
            Kind::Waiting => Some(look::PLAYGROUND_MINI_WORKING),
            Kind::Live => Some(look::PLAYGROUND_MINI_LIVE),
            Kind::Finished => None,
        }
    }

    pub(super) fn since(&self) -> Option<u64> {
        if self.kind == Kind::Finished { None } else { self.tour.reached.as_ref()?.since }
    }

    fn reach_visible(&self) -> bool {
        if let Some(reached) = &self.tour.reached
            && let Some(TourFocus::Need { .. }) = &reached.focus
        {
            true
        } else {
            false
        }
    }
}

fn title(step: &TourStep) -> &[u8] {
    if let Some(panel) = &step.panel
        && let Some(title) = &panel.title
    {
        title
    } else {
        &step.title
    }
}

pub(super) fn tint(tour: &PlaygroundTour) -> Style {
    if tour.name.as_ref() == b"milestone" { look::PLAYGROUND_TOUR_MILESTONE } else { look::PLAYGROUND_TOUR_PAIR }
}

impl Frame<'_> {
    pub(super) fn timeline(&mut self, b: &mut Builder, at: &At<'_>) {
        let w = self.words;
        let tour = at.tour;
        b.open(Role::Region);
        b.name(&tour.title);
        b.style(look::PLAYGROUND_TOUR);
        b.style(tint(tour));
        b.open(Role::Slot);
        b.style(look::PLAYGROUND_TOUR_HEAD);
        icon(b, look::PLAYGROUND_TOUR_ICON);
        crate::cards::text(b, Role::Heading { level: 2 }, &tour.title);
        card_text(b, look::PLAYGROUND_TOUR_COUNT, &at.count(w));
        b.close();
        b.open(Role::List);
        b.name(&w.say(Word::Steps, &[]));
        b.ordered(1);
        b.style(look::PLAYGROUND_STEPS);
        for (index, step) in tour.steps.iter().enumerate() {
            self.row(b, at, step, index);
        }
        b.close();
        b.close();
        if at.kind == Kind::Finished {
            self.next(b, tour);
        }
    }

    fn row(&mut self, b: &mut Builder, at: &At<'_>, step: &TourStep, index: usize) {
        b.open(Role::Item);
        match index.cmp(&at.index) {
            Ordering::Less => {
                b.state(State::Completed);
                b.style(look::PLAYGROUND_DONE);
            }
            Ordering::Equal => {
                b.state(State::Current);
                b.style(match at.kind {
                    Kind::Send | Kind::Accept | Kind::Answer => look::PLAYGROUND_YOURS,
                    Kind::Waiting => look::PLAYGROUND_WORKING,
                    Kind::Live => look::PLAYGROUND_LIVE,
                    Kind::Finished => look::PLAYGROUND_FINISHED,
                });
                if at.kind == Kind::Finished {
                    b.state(State::Completed);
                }
            }
            Ordering::Greater => b.style(look::PLAYGROUND_AHEAD),
        }
        icon(b, look::PLAYGROUND_NODE);
        b.open(Role::Slot);
        b.style(look::PLAYGROUND_STEP);
        b.open(Role::Heading { level: 3 });
        b.name(title(step));
        if (index < at.index || (index == at.index && at.kind == Kind::Finished))
            && let Some(address) = passed(at.tour, step.when, self.project)
        {
            self.link(b, &address, title(step), Some(look::PLAYGROUND_WAS));
        } else {
            b.text(Run::Plain, title(step));
        }
        if index == at.index
            && at.kind == Kind::Live
            && let Some(reach) = &at.tour.reached
            && let Some(since) = reach.since
        {
            b.open(Role::Time);
            b.style(look::PLAYGROUND_ELAPSED);
            let words = elapsed(self.times, self.words, since);
            b.text(Run::Plain, &words);
            b.close();
        }
        b.close();
        if index == at.index {
            self.current(b, at, step);
        }
        b.close();
        b.close();
    }

    #[expect(clippy::manual_map, reason = "the subset reads the reached revision without a closure")]
    fn current(&mut self, b: &mut Builder, at: &At<'_>, step: &TourStep) {
        let w = self.words;
        let (words, looks) = if let Some(panel) = &step.panel {
            if at.kind == Kind::Waiting {
                (panel.waiting.as_deref().unwrap_or(&panel.words), panel.waiting_look.as_ref())
            } else {
                (panel.words.as_ref(), panel.look.as_ref())
            }
        } else {
            (step.words.as_ref(), [].as_slice())
        };
        crate::cards::text(b, Role::Paragraph, words);
        let act = match at.kind {
            Kind::Send => {
                crate::cards::text(b, Role::Quote, &at.tour.request);
                Some(Word::PlaygroundSend)
            }
            Kind::Accept => Some(Word::PlaygroundAccept),
            Kind::Answer => {
                if at.reach_visible()
                    && let Some(panel) = &step.panel
                    && let Some(quote) = &panel.quote
                {
                    crate::cards::text(b, Role::Quote, quote);
                }
                Some(Word::PlaygroundAnswer)
            }
            Kind::Waiting | Kind::Live | Kind::Finished => None,
        };
        let question_here = at.kind == Kind::Answer && self.root.playground_question_here();
        if let Some(act) = act
            && !question_here
        {
            b.open(Role::Button);
            b.name(&w.say(act, &[]));
            b.style(look::PLAYGROUND_GO);
            if self.root.playground_step_can_take() {
                let revision = if let Some(reach) = &at.tour.reached { Some(reach.revision) } else { None };
                b.bind(
                    self.forge.insert(Meaning::Playground(PlaygroundAct::TakeTourStep {
                        name: at.tour.name.clone(),
                        revision,
                    })),
                );
            } else {
                b.state(State::Disabled);
                if self.root.playground_step_pending() {
                    b.state(State::Busy);
                }
            }
            b.close();
            if let Some(why) = refusal(self.root, w) {
                crate::cards::text(b, Role::Status, &why);
            }
        }
        if at.kind != Kind::Answer || at.reach_visible() {
            self.where_to_look(b, at.tour, looks, question_here);
        }
    }

    fn link(&mut self, b: &mut Builder, address: &Address, name: &[u8], style: Option<Style>) {
        crate::link(b, name, self.pages.insert(Act::Go { address: address.clone() }));
        if let Some(style) = style {
            b.style(style);
        }
        b.text(Run::Plain, name);
        b.close();
    }

    fn where_to_look(&mut self, b: &mut Builder, tour: &PlaygroundTour, looks: &[TourLook], question_here: bool) {
        let w = self.words;
        let here = self.root.pages().address();
        let mut opened = false;
        for place in looks {
            if let Some((address, fallback)) = self.destination(tour, place.at)
                && &address != here
            {
                if !opened {
                    opened = true;
                    b.open(Role::Group);
                    b.name(&w.say(Word::PlaygroundWhere, &[]));
                    b.style(look::PLAYGROUND_GOES);
                }
                let fallback = w.say(fallback, &[]);
                self.link(b, &address, place.label.as_deref().unwrap_or(&fallback), Some(look::PLAYGROUND_GO));
            }
        }
        if opened {
            b.close();
        }
        opened = false;
        if question_here {
            quiet_list(b, w);
            opened = true;
            quiet(b, w, Some(Word::PlaygroundHerePage), &w.say(Word::PlaygroundChooseAnswer, &[]));
        }
        for place in looks {
            let heading = match place.at {
                TourPlace::Terminal => None,
                TourPlace::Chat => Some(Word::PlaygroundHereChat),
                TourPlace::Home | TourPlace::Work => Some(Word::PlaygroundHerePage),
            };
            if heading.is_some() {
                let Some((address, _)) = self.destination(tour, place.at) else { continue };
                if &address != here {
                    continue;
                }
            }
            if !opened {
                quiet_list(b, w);
                opened = true;
            }
            quiet(b, w, heading, &place.words);
        }
        if opened {
            b.close();
        }
    }

    fn destination(&self, tour: &PlaygroundTour, at: TourPlace) -> Option<(Address, Word)> {
        match at {
            TourPlace::Chat => Some((chat(tour)?, Word::PlaygroundChat)),
            TourPlace::Work => Some((work(tour)?, Word::RailWork)),
            TourPlace::Home => Some((Address::Home { project: self.project }, Word::RailHome)),
            TourPlace::Terminal => None,
        }
    }

    fn next(&mut self, b: &mut Builder, tour: &PlaygroundTour) {
        let playground = self.root.forge().playground().expect("the timeline has a playground");
        for other in &playground.tours {
            if taken(other) || other.name == tour.name {
                continue;
            }
            b.open(Role::Slot);
            b.style(look::PLAYGROUND_NEXT);
            crate::cards::text(b, Role::Paragraph, &self.words.say(Word::PlaygroundNext, &[]));
            b.open(Role::List);
            b.name(&self.words.say(Word::PlaygroundNext, &[]));
            b.style(look::PLAYGROUND_PANEL_TOURS);
            self.tour_card(b, other, look::PLAYGROUND_TOUR_ICON);
            b.close();
            b.close();
            break;
        }
    }
}

fn quiet_list(b: &mut Builder, w: &Words) {
    b.open(Role::List);
    b.name(&w.say(Word::PlaygroundHereAndTerminal, &[]));
    b.style(look::PLAYGROUND_LOOK);
}

fn quiet(b: &mut Builder, w: &Words, here: Option<Word>, detail: &[u8]) {
    b.open(Role::Item);
    if here.is_none() {
        b.style(look::PLAYGROUND_TERM);
    }
    b.open(Role::Slot);
    if let Some(here) = here {
        card_text(b, look::PLAYGROUND_HERE, &w.say(here, &[]));
    } else {
        b.text(Run::Code, &w.say(Word::Brand, &[]));
    }
    w.text(b, Word::PlaygroundLookDetail, &[Hole::Name(detail.into())]);
    b.close();
    b.close();
}

fn chat(tour: &PlaygroundTour) -> Option<Address> {
    Some(Address::Chat { task: tour.chat? })
}

fn work(tour: &PlaygroundTour) -> Option<Address> {
    Some(Address::Work { task: tour.work? })
}

fn passed(tour: &PlaygroundTour, when: TourWhen, project: u32) -> Option<Address> {
    match when {
        TourWhen::Request | TourWhen::Offer => chat(tour),
        TourWhen::Accepted
        | TourWhen::ConcurrentGoals
        | TourWhen::CiFailed
        | TourWhen::CiPassedAgain
        | TourWhen::QuestionAnswered
        | TourWhen::Landed
        | TourWhen::MilestoneEnded => work(tour),
        TourWhen::Question => {
            let question = tour.answered_question?;
            let filter = Filter { project: Some(project), ..Filter::ALL };
            let (task, at) = if let Some(card) = question.card {
                (card, TaskNeed::PersonTask)
            } else {
                (question.task, TaskNeed::Question(question.message))
            };
            Some(Address::InboxDetail { filter, detail: InboxDetail::Need(NeedKey::Task { task, at: Some(at) }) })
        }
    }
}

fn refusal(root: &Domain, w: &Words) -> Option<Box<[u8]>> {
    if let Some(why) = root.playground_step_refusal() {
        return Some(temper_client_domain::forge::words::lossy(why));
    }
    match root.playground_step_failure()? {
        PlaygroundStepFailure::CopyStart(why) => {
            Some(temper_client_view_parts::shared::copy_start_feedback(why, w).words())
        }
        PlaygroundStepFailure::Accept(Accepted::CoreRefused(bytes)) => {
            if let Some(why) =
                temper_client_view_parts::shared::core_refusal_words(bytes, root.client().domain_limits(), w)
            {
                Some(why)
            } else {
                Some(w.say(Word::PlaygroundTourRefused, &[]))
            }
        }
        PlaygroundStepFailure::Unconfirmed => Some(w.say(Word::PlaygroundStepUnconfirmed, &[])),
        PlaygroundStepFailure::Tour | PlaygroundStepFailure::Accept(_) => Some(w.say(Word::PlaygroundTourRefused, &[])),
    }
}

pub(super) fn elapsed(times: &mut Times, w: &Words, since: u64) -> Box<[u8]> {
    const SECOND: u64 = 1_000_000_000;
    let now = times.now.as_nanos();
    let elapsed = now.saturating_sub(since);
    if let Some(next) = now.max(since).checked_add(SECOND.saturating_sub(elapsed.rem_euclid(SECOND))) {
        times.next = [times.next, Some(Wall::from_nanos(next))].into_iter().flatten().min();
    }
    w.say(Word::PlaygroundSeconds, &[Hole::Number(elapsed.div_euclid(SECOND))])
}
