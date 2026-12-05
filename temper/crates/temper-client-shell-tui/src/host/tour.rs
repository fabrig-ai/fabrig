//! The native tour command and its box (temper/docs/design/client/tui/box.md, 6).
use super::{Address, BoxKey, Event, Host, Link, Told, root, tui};
use root::{Action, LaunchpadTourReply, PlaygroundAct};
use tui::Notice;

/// The whole command name, not a prefix of another word.
pub(super) fn name(words: &[u8]) -> Option<&[u8]> {
    let tail = core::str::from_utf8(words.strip_prefix(b"/tour")?).ok()?;
    if tail.is_empty() || tail.starts_with(char::is_whitespace) { Some(tail.trim().as_bytes()) } else { None }
}

impl Host {
    fn tour_screen(&self) -> Option<u32> {
        let project = self.shown_launchpad()?;
        if self.root.client().link().state == Link::Live
            && !self.view.keys_shown()
            && !self.state().quitting()
            && tui::page_drawn(&self.root, self.state())
            && self.root.playground_project() == Some(project)
        {
            Some(project)
        } else {
            None
        }
    }

    pub(super) fn start_tour(&mut self, name: &[u8]) {
        self.tell(Told::Send);
        self.composer_words(Box::default());
        self.tell(Told::Cleared);
        if name.is_empty() {
            self.notice(Notice::TourMissing);
        } else if self.tour_screen().is_none() {
            self.notice(Notice::TourUnavailable);
        } else if let Some(tour) =
            self.root.forge().playground().and_then(|row| row.tours.iter().find(|t| t.name.as_ref() == name))
        {
            if tour.started {
                self.notice(Notice::TourStarted);
            } else if self.root.launchpad_tour_pending() {
                self.notice(Notice::TourPending);
            } else {
                self.step(Event::Act { action: Action::Playground(PlaygroundAct::StartTour { name: name.into() }) });
                self.pending_tour = self.root.launchpad_tour_pending();
                if !self.pending_tour {
                    self.notice(Notice::TourRefused);
                }
            }
        } else {
            self.notice(Notice::TourUnknown);
        }
    }

    pub(super) fn tour_on_entry(&self, entering: Option<BoxKey>) -> Option<u32> {
        let project = self.tour_draft?;
        if entering != Some(BoxKey::Launchpad)
            || self.root.pages().address() == &(Address::Home { project })
                && self.root.playground_project() == Some(project)
        {
            Some(project)
        } else {
            None
        }
    }

    pub(super) fn tour_progress(&mut self) {
        if let Some(project) = self.tour_draft {
            if self.root.playground_project() != Some(project) {
                if self.box_key() == Some(BoxKey::Launchpad) {
                    self.composer_words(Box::default());
                    self.tell(Told::ReplacedBox);
                } else {
                    drop(self.state.as_mut().expect("started TUI").take_words(BoxKey::Launchpad));
                }
                self.tour_draft = None;
            } else if self.box_key() == Some(BoxKey::Launchpad) && self.words().is_empty() {
                self.tour_draft = None;
            }
        }

        let reply = self.root.take_launchpad_tour_reply();
        if !self.pending_tour {
            return;
        }
        let Some(project) = self.tour_screen().filter(|_| !self.closed && !self.stopping) else {
            self.pending_tour = false;
            return;
        };
        match reply {
            Some(LaunchpadTourReply::Draft { words })
                if self.words().is_empty() && self.root.pages().chat_name().is_none() =>
            {
                self.composer_words(words);
                self.tell(Told::ReplacedBox);
                self.tour_draft = Some(project);
            }
            Some(LaunchpadTourReply::Draft { .. }) | None => {}
            Some(LaunchpadTourReply::Refused) => self.notice(Notice::TourRefused),
        }
        if !self.root.launchpad_tour_pending() {
            self.pending_tour = false;
        }
    }
}
