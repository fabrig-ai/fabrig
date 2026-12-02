//! Dashboard's tiles (temper/docs/design/client/pages/home.md, 1.1, Its tiles).
use super::{Bindings, Word, Words, go, look};
use skein_ui::{Builder, Role};
use temper_client_domain::{Address, WorkFilter, address::Filter};

pub(super) fn draw(b: &mut Builder, w: &Words, bindings: &mut Bindings, project: u32) {
    b.open(Role::Slot);
    b.style(look::HOME_TILES);
    for (word, address) in [
        (Word::HomeInFlight, Address::Work { project, filter: WorkFilter::All }),
        (Word::HomeBlocked, Address::Inbox { filter: Filter { project: Some(project), kind: None, goal: None } }),
        (Word::HomeLandingQueue, Address::Changes { project }),
        (Word::HomeLandedToday, Address::Changes { project }),
    ] {
        go(b, bindings, &w.say(word, &[]), address, None);
    }
    b.close();
}
