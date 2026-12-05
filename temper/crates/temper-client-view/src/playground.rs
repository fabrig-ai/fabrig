//! The web's playground tag and guide (temper/docs/design/client/pages/welcome.md, 2).
use crate::{
    forge::bindings::{Bindings, Meaning},
    look,
    words::{Shell, Word, Words},
};
use alloc::boxed::Box;
use skein_ui::{Builder, Role, Run, Shortcut, State, phrases::Hole};
use temper_client_domain::{Address, Domain, PlaygroundAct, forge::PlaygroundTour};

fn tagged(root: &Domain, w: &Words) -> bool {
    if w.shell != Shell::Browser || root.client().link().state != jig_client::Link::Live {
        return false;
    }
    if let Address::AllHome = root.pages().address() {
        return false;
    }
    if let Some(playground) = root.forge().playground() {
        return playground.project.is_some()
            && playground.project == root.pages().project()
            && (root.forge().playground_running() || root.forge().leaving());
    }
    false
}

pub(crate) fn tag(b: &mut Builder, root: &Domain, w: &Words, bindings: &mut Bindings) {
    if !tagged(root, w) {
        return;
    }
    b.open(Role::Region);
    b.name(&w.say(Word::Playground, &[]));
    b.style(look::PLAYGROUND_TAG);
    if root.forge().leaving() {
        crate::cards::text(b, Role::Status, &w.say(Word::PlaygroundLeaving, &[]));
    } else {
        let name = match root.playground_tour() {
            Some(tour) => w.say(
                Word::PlaygroundProgress,
                &[
                    Hole::Name(tour.title.clone()),
                    Hole::Number(u64::from(tour.reached.as_ref().expect("featured tour is reached").step)),
                    Hole::Number(u64::try_from(tour.steps.len()).expect("step count fits")),
                ],
            ),
            None => w.say(Word::PlaygroundTag, &[]),
        };
        b.open(Role::Button);
        b.name(&name);
        b.bind(bindings.insert(Meaning::Playground(PlaygroundAct::OpenGuide)));
        b.close();
    }
    b.close();
}

pub(crate) fn guide(b: &mut Builder, root: &Domain, w: &Words, bindings: &mut Bindings) {
    if !tagged(root, w) || !root.playground_guide_open() {
        return;
    }
    let playground = root.forge().playground().expect("the guide has a playground");
    let tour = root.playground_tour();
    let title = match tour {
        Some(tour) => tour.title.clone(),
        None => w.say(Word::PlaygroundGuide, &[]),
    };
    let close = bindings.insert(Meaning::Playground(PlaygroundAct::CloseGuide));
    b.open(Role::Dialog);
    b.name(&title);
    b.style(look::PLAYGROUND_GUIDE);
    b.state(State::FoldsAway);
    if tour.is_some() {
        b.style(look::PLAYGROUND_TOUR);
    }
    // Native modal focus starts at the first control. Native cancel resolves
    // Escape within this dialog, including backdrop dismissal (FoldsAway).
    b.open(Role::Button);
    b.name(&w.say(Word::PlaygroundCloseGuide, &[]));
    b.bind(close);
    b.reassign_shortcut(Shortcut::ESCAPE);
    b.style(look::PLAYGROUND_CLOSE);
    b.text(Run::Plain, "×".as_bytes());
    b.close();
    crate::cards::text(b, Role::Heading { level: 2 }, &title);
    if let Some(tour) = tour {
        let reached = usize::from(tour.reached.as_ref().expect("featured tour is reached").step);
        steps(b, tour, reached, w);
        b.open(Role::Slot);
        b.style(look::PLAYGROUND_FOOT);
        if reached == tour.steps.len() {
            button(b, &w.say(Word::PlaygroundLookAround, &[]), close);
            for other in &playground.tours {
                if !other.started && other.name != tour.name {
                    start(b, other, w, bindings);
                }
            }
        } else {
            button(b, &w.say(Word::PlaygroundGotIt, &[]), close);
        }
        b.close();
    } else {
        crate::cards::text(b, Role::Paragraph, &w.say(Word::PlaygroundIntro, &[]));
        tours(b, &playground.tours, w, bindings);
        crate::cards::text(
            b,
            Role::Paragraph,
            &w.say(Word::PlaygroundTerminal, &[Hole::Name(Box::from(b"temper".as_slice()))]),
        );
    }
    if root.playground_tour_failed() {
        crate::cards::text(b, Role::Status, &w.say(Word::PlaygroundTourRefused, &[]));
    }
    b.open(Role::Slot);
    b.style(look::PLAYGROUND_FOOT);
    button(b, &w.say(Word::PlaygroundStartOver, &[]), bindings.insert(Meaning::Playground(PlaygroundAct::StartOver)));
    button(b, &w.say(Word::BannerSetUp, &[]), bindings.insert(Meaning::EndPlayground));
    b.close();
    b.close();
}

fn tours(b: &mut Builder, tours: &[PlaygroundTour], w: &Words, bindings: &mut Bindings) {
    if tours.is_empty() {
        return;
    }
    b.open(Role::List);
    b.name(&w.say(Word::PlaygroundTours, &[]));
    b.style(look::PLAYGROUND_LIST);
    for tour in tours {
        b.open(Role::Item);
        crate::cards::text(b, Role::Heading { level: 3 }, &tour.title);
        crate::cards::text(b, Role::Paragraph, &tour.length);
        if !tour.started {
            start(b, tour, w, bindings);
        }
        b.close();
    }
    b.close();
}

fn steps(b: &mut Builder, tour: &PlaygroundTour, reached: usize, w: &Words) {
    b.open(Role::List);
    b.name(&w.say(Word::Steps, &[]));
    b.style(look::PLAYGROUND_LIST);
    for (index, step) in tour.steps.iter().enumerate() {
        let number = index.checked_add(1).expect("step count fits");
        b.open(Role::Item);
        if number < reached {
            b.state(State::Completed);
        } else if number == reached {
            b.state(State::Current);
        }
        crate::cards::text(b, Role::Heading { level: 3 }, &step.title);
        if number == reached {
            crate::cards::text(b, Role::Paragraph, &step.words);
        }
        b.close();
    }
    b.close();
}

fn start(b: &mut Builder, tour: &PlaygroundTour, w: &Words, bindings: &mut Bindings) {
    button(
        b,
        &w.say(Word::PlaygroundStart, &[Hole::Name(tour.title.clone())]),
        bindings.insert(Meaning::Playground(PlaygroundAct::StartTour { name: tour.name.clone() })),
    );
}

fn button(b: &mut Builder, name: &[u8], binding: skein_ui::Binding) {
    b.open(Role::Button);
    b.name(name);
    b.bind(binding);
    b.close();
}
