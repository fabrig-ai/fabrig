//! Terminal roots beside the browser reading root (client/testing.md, joint-world stories).
use super::{PARTY, chat_page, chats_page, phrasebooks, view_bounds, world_with};
use crate::{
    app::{Root, Temper, View},
    front::Joint,
};
use jig_client_kit::harness::{ClientId, World};
use temper_client_domain::Limits;

#[must_use]
pub fn limits() -> Limits {
    temper_client_shell_terminal::limits::native().client
}

/// The real loop's `open_reading`: native bounds with a 2,048-byte window.
#[must_use]
pub fn reading_limits() -> Limits {
    let mut limits = limits();
    limits.client.domain.text = 256;
    limits.client.domain.long_text = 1024;
    limits.client.domain.turn_text = 1024;
    limits.window_bytes = Some(super::READING_BYTES);
    limits
}

#[must_use]
pub fn world(seed: u64) -> World<Temper, Joint> {
    world_with(seed, Joint::with_whole_turns(seed, &limits()))
}

#[must_use]
pub fn reading_world(seed: u64) -> World<Temper, Joint> {
    world_with(seed, Joint::with_reading_pages(seed, &reading_limits()))
}

#[must_use]
pub fn copy_chats_world(seed: u64) -> World<Temper, Joint> {
    world_with(seed, Joint::copy_chats(seed, limits(), false))
}

pub fn chats_client(world: &mut World<Temper, Joint>) -> ClientId {
    let limits = limits();
    world.front().next_client_limits(limits);
    world.client_with(PARTY, chats_page(), limits, root)
}

pub fn client(world: &mut World<Temper, Joint>, task: u64) -> ClientId {
    let limits = limits();
    world.front().next_client_limits(limits);
    world.client_with(PARTY, chat_page(task), limits, root)
}

pub fn reading_client(world: &mut World<Temper, Joint>, task: u64) -> ClientId {
    let limits = reading_limits();
    world.front().next_client_limits(limits);
    world.client_with(PARTY, chat_page(task), limits, reading_root)
}

/// The full-screen view of the same linked terminal client, on the joint clock.
pub struct Screen {
    tui: temper_client_tui::Tui,
    view: temper_client_tui::View,
    frame: skein_ui_screen::Frame,
}

// The wide chat frame in temper/docs/design/client/tui/pages/chat.md, 1.
const SCREEN: skein_ui_screen::Size = skein_ui_screen::Size { columns: 150, rows: 39 };

impl Screen {
    #[must_use]
    pub fn chat() -> Self {
        let limits = temper_client_shell_tui::limits::tui();
        let words = temper_client_tui::words::Words::english(phrasebooks(&limits.native.client), &limits.native.client)
            .expect("TUI words fit");
        let origin = temper_client_tui::Origin::Http("127.0.0.1:8367".parse().expect("fixture origin"));
        let mut tui = temper_client_tui::Tui::new(&origin);
        tui.step(temper_client_tui::Told::Size { columns: SCREEN.columns });
        Self {
            tui,
            view: temper_client_tui::View::new(&limits.view, words),
            frame: skein_ui_screen::Frame::new(SCREEN),
        }
    }

    pub fn printed(&mut self, world: &World<Temper, Joint>, person: ClientId) -> String {
        let wall = skein_lib::Wall::from_nanos(world.now().as_nanos());
        temper_client_tui::build(
            &mut self.view,
            &self.tui,
            world.root(person).person(),
            wall,
            &mut skein_lib::Queue::uncapped(),
        );
        skein_ui_screen::render(
            self.view.tree(),
            &temper_client_tui::theme(temper_client_tui::Scheme::Dark, None),
            SCREEN,
            &mut skein_ui_screen::Focus::default(),
            &mut self.frame,
        );
        String::from_utf8(self.frame.text().into_vec()).expect("printed screen UTF-8")
    }
}

fn root(seed: u64) -> (Root, View) {
    root_with(seed, limits())
}

fn reading_root(seed: u64) -> (Root, View) {
    root_with(seed, reading_limits())
}

fn root_with(seed: u64, limits: Limits) -> (Root, View) {
    let words = phrasebooks(&limits);
    let bounds = view_bounds(&limits, &words);
    (
        Root::Person(Box::new(temper_client_domain::unlinked(&limits, seed))),
        View::Person(Box::new(temper_client_view::View::new(&bounds, &limits, words, super::FORGE))),
    )
}
