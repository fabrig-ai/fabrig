//! Tour words at the launchpad and in a conversation (temper/docs/design/client/tui/box.md, 6).
use super::{launchpad::window::wrapped, text};
use crate::{
    look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use skein_lib::{List, bytes::concat};
use skein_ui::{Builder, Role, phrases::Hole};
use temper_client_domain::{
    Domain,
    forge::{Playground, TourPoint, TourStep, TourWhen, words::lossy},
};

pub(super) fn banner(playground: &Playground, words: &Words) -> Box<[u8]> {
    if playground.tours.is_empty() {
        return words.say(Word::PlaygroundBanner, &[]);
    }
    let mut commands = Box::<[u8]>::default();
    for tour in &playground.tours {
        let gap: &[u8] = if commands.is_empty() { b"" } else { b", " };
        commands = concat(&[&commands, gap, b"/tour ", &lossy(&tour.name)]);
    }
    words.say(Word::PlaygroundTours, &[Hole::Name(lossy(&playground.name)), Hole::Name(commands)])
}

#[derive(Debug)]
pub(super) struct Note {
    heading: Box<[u8]>,
    words: Box<[u8]>,
    direction: Option<Box<[u8]>>,
}

impl Note {
    pub(super) fn rows(&self, width: usize) -> usize {
        let mut rows = wrapped(&self.heading, width).saturating_add(wrapped(&self.words, width));
        if let Some(direction) = &self.direction {
            rows = rows.saturating_add(wrapped(direction, width));
        }
        rows
    }

    pub(super) fn append_to(self, lines: &mut List<Box<[u8]>>) {
        lines.push(self.heading).expect("tour note heading fits");
        lines.push(self.words).expect("tour note words fit");
        if let Some(direction) = self.direction {
            lines.push(direction).expect("tour note direction fits");
        }
    }

    pub(super) fn draw(&self, b: &mut Builder) {
        text(b, Role::Paragraph, &self.heading, Some(look::NOTE));
        text(b, Role::Paragraph, &self.words, Some(look::NOTE));
        if let Some(direction) = &self.direction {
            text(b, Role::Paragraph, direction, Some(look::NOTE));
        }
    }
}

pub(super) fn note(root: &Domain, project: u32, words: &Words) -> Option<Note> {
    if root.pages().project() != Some(project) {
        return None;
    }
    let tour = root.playground_tour()?;
    let number = tour.reached.as_ref()?.step;
    let step = tour.steps.get(usize::from(number.checked_sub(1)?))?;
    let position = words.say(
        Word::TourPosition,
        &[Hole::Number(u64::from(number)), Hole::Number(u64::try_from(tour.steps.len()).expect("step count fits"))],
    );
    let heading = concat(&[&tour.title, &position, &step.title]);
    let (body, direction) = match step.when {
        // These directions differ from the shared screenplay on the terminal.
        TourWhen::Question => (words.say(Word::TourQuestion, &[]), None),
        TourWhen::ConcurrentGoals => (words.say(Word::TourConcurrent, &[]), None),
        TourWhen::Request
        | TourWhen::Offer
        | TourWhen::Accepted
        | TourWhen::CiFailed
        | TourWhen::CiPassedAgain
        | TourWhen::Landed
        | TourWhen::MilestoneEnded => (step.words.clone(), direction(step, words)),
    };
    Some(Note { heading, words: body, direction })
}

fn direction(step: &TourStep, words: &Words) -> Option<Box<[u8]>> {
    let word = match step.points_at {
        Some(TourPoint::Offer) => Word::TourOffer,
        Some(TourPoint::ChatWork) => Word::TourChat,
        Some(TourPoint::Work) => Word::TourWork,
        Some(TourPoint::FailedCheck) => Word::TourCheck,
        Some(TourPoint::Need) => Word::TourQuestion,
        None if step.when == TourWhen::Request => Word::TourSend,
        None => return None,
    };
    Some(words.say(word, &[]))
}
