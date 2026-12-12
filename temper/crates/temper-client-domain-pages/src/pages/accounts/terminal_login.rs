//! The terminal offered for a program's login (temper/docs/design/client/tui/box.md,
//! Lending its terminal; jig/docs/design/domain/terminal-login.md, 4–6).
use crate::pages::Routing;
use crate::{Limits, owner::Owner};
use alloc::boxed::Box;
use jig_client::{Handle, Latest, State, contract as c};
use skein_lib::Env;

/// The offered terminal's login watch (temper/docs/design/client/domain-crates.md, 3.2).
#[derive(Debug)]
pub struct Terminal {
    handle: Option<Handle>,
}
impl Terminal {
    #[must_use]
    #[expect(clippy::new_without_default, reason = "terminal state is constructed explicitly by the root")]
    pub const fn new() -> Self {
        Self { handle: None }
    }
    #[must_use]
    pub fn too_large(&self, client: &jig_client::Client) -> Option<jig_client::TooLarge> {
        client.document(self.handle?)?.too_large
    }
    #[must_use]
    pub fn login<'a>(&self, client: &'a jig_client::Client) -> Option<&'a c::TerminalLogin> {
        let document = client.document(self.handle?)?;
        if document.state != State::Live {
            return None;
        }
        let Latest::Jig(c::Delivery::Terminal(terminal)) = document.latest? else { return None };
        terminal.login.as_ref()
    }
}
pub fn offer(root: &mut dyn Routing, env: &Env<Limits>, terminal: u64) {
    let parts = root.parts();
    if parts.terminal.handle.is_some() {
        return;
    }
    // Allocate from the page sequence rather than borrowing a fixed reader handle.
    super::super::collect_page_handles(parts.pages);
    let handle = super::super::handle(&mut parts.pages.next);
    super::super::share_page_handles(parts.pages);
    parts.terminal.handle = Some(handle);
    root.request(
        env,
        crate::pages::Request::Client(jig_client::Event::Watch {
            handle,
            subject: jig_client::Watchable::Jig(c::Subject::Terminal { terminal }),
        }),
    );
}
pub fn ended(root: &mut dyn Routing, env: &Env<Limits>, number: u32, exit: c::LoginExit) {
    root.pages_mut().serial = root.pages().serial.checked_add(1).expect("page keys fit");
    let key = jig_client::Key { asker: Owner::Pages.asker(), number: root.pages().serial };
    root.request(
        env,
        crate::pages::Request::Client(jig_client::Event::Send {
            key,
            name: None,
            request: jig_client::Ask::Jig(Box::new(c::Ask::AccountChange {
                holder: c::AskAccountHolder::Own,
                change: c::AccountChange::LoginEnded { number, exit },
            })),
        }),
    );
}
