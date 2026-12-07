//! The web's playground tag and guide (temper/docs/design/client/pages/welcome.md, 2).
use crate::{
    forge::bindings::{Bindings, Meaning},
    look,
    words::{Shell, Word, Words},
};
use alloc::boxed::Box;
use skein_ui::{Builder, Role, Run, Shortcut, State, Style, phrases::Hole};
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
    // The dialog takes opening focus, so Tab reaches Close first. Native
    // cancel resolves Escape and backdrop dismissal (FoldsAway).
    b.open(Role::Button);
    b.name(&w.say(Word::PlaygroundCloseGuide, &[]));
    b.bind(close);
    b.reassign_shortcut(Shortcut::ESCAPE);
    b.style(look::PLAYGROUND_CLOSE);
    b.close();
    if let Some(tour) = tour {
        crate::cards::text(b, Role::Heading { level: 2 }, &title);
        let reached = usize::from(tour.reached.as_ref().expect("featured tour is reached").step);
        steps(b, tour, reached, w);
        b.open(Role::Slot);
        b.style(look::PLAYGROUND_FOOT);
        if reached == tour.steps.len() {
            button(b, &w.say(Word::PlaygroundLookAround, &[]), close);
            for other in &playground.tours {
                if !other.started && other.name != tour.name {
                    open_start(b, other, w, bindings);
                    b.close();
                }
            }
        } else {
            button(b, &w.say(Word::PlaygroundGotIt, &[]), close);
        }
        b.close();
    } else {
        arrival_head(b, &title, w);
        tours(b, &playground.tours, w, bindings);
    }
    if root.playground_tour_failed() {
        crate::cards::text(b, Role::Status, &w.say(Word::PlaygroundTourRefused, &[]));
    }
    if tour.is_none() {
        terminal(b, w);
    }
    b.open(Role::Slot);
    b.style(look::PLAYGROUND_FOOT);
    b.open(Role::Button);
    b.name(&w.say(Word::PlaygroundStartOver, &[]));
    b.bind(bindings.insert(Meaning::Playground(PlaygroundAct::StartOver)));
    if tour.is_none() {
        b.style(look::PLAYGROUND_QUIET);
    }
    b.close();
    button(b, &w.say(Word::BannerSetUp, &[]), bindings.insert(Meaning::EndPlayground));
    b.close();
    b.close();
}

fn arrival_head(b: &mut Builder, title: &[u8], w: &Words) {
    b.open(Role::Slot);
    b.style(look::PLAYGROUND_HEAD);
    b.open(Role::Text);
    b.style(look::PLAYGROUND_MARK);
    b.close();
    crate::cards::text(b, Role::Heading { level: 2 }, title);
    crate::cards::text(b, Role::Paragraph, &w.say(Word::PlaygroundIntro, &[]));
    b.close();
}

fn tours(b: &mut Builder, tours: &[PlaygroundTour], w: &Words, bindings: &mut Bindings) {
    if tours.is_empty() {
        return;
    }
    b.open(Role::Paragraph);
    b.style(look::PLAYGROUND_LABEL);
    b.text(Run::Plain, &w.say(Word::PlaygroundTakeATour, &[]));
    b.close();
    b.open(Role::List);
    b.name(&w.say(Word::PlaygroundTours, &[]));
    b.style(look::PLAYGROUND_TOURS);
    for tour in tours {
        b.open(Role::Item);
        if tour.started {
            b.open(Role::Slot);
        } else {
            open_start(b, tour, w, bindings);
        }
        b.style(if tour.name.as_ref() == b"milestone" {
            look::PLAYGROUND_CARD_MILESTONE
        } else {
            look::PLAYGROUND_CARD_PAIR
        });
        if tour.started {
            b.style(look::PLAYGROUND_CARD_STARTED);
        }
        b.open(Role::Text);
        b.style(look::PLAYGROUND_CARD_ICON);
        b.close();
        card_text(b, look::PLAYGROUND_CARD_TITLE, &tour.title);
        card_text(b, look::PLAYGROUND_CARD_LENGTH, &tour.length);
        b.close();
        b.close();
    }
    b.close();
}

fn card_text(b: &mut Builder, style: Style, words: &[u8]) {
    b.open(Role::Text);
    b.style(style);
    b.run(Run::Plain, words);
    b.close();
}

fn terminal(b: &mut Builder, w: &Words) {
    let said =
        w.saying(Word::PlaygroundTerminal, &[Hole::Reference { number: 0, name: Box::from(b"temper".as_slice()) }]);
    let [command] = said.references.as_ref() else { unreachable!("terminal line names one command") };
    let start = skein_lib::usize_of(command.start);
    let end = skein_lib::usize_of(command.end);
    b.open(Role::Paragraph);
    b.name(&said.text);
    b.style(look::PLAYGROUND_TERMINAL);
    b.open(Role::Text);
    b.run(Run::Plain, said.text.get(..start).expect("words before the command"));
    b.run(Run::Code, said.text.get(start..end).expect("command in the line"));
    b.run(Run::Plain, said.text.get(end..).expect("words after the command"));
    b.close();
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

fn open_start(b: &mut Builder, tour: &PlaygroundTour, w: &Words, bindings: &mut Bindings) {
    b.open(Role::Button);
    b.name(&w.say(Word::PlaygroundStart, &[Hole::Name(tour.title.clone())]));
    b.bind(bindings.insert(Meaning::Playground(PlaygroundAct::SelectTour { name: tour.name.clone() })));
}

fn button(b: &mut Builder, name: &[u8], binding: skein_ui::Binding) {
    b.open(Role::Button);
    b.name(name);
    b.bind(binding);
    b.close();
}
