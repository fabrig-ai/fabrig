//! The welcome's printed address: a raw spelling is replaced, never pushed (client/web/addresses.md, 1).
use super::*;
use view::sign_in::Ways;

fn started(path: &[u8]) -> Host {
    let mut host = Host::new(limits::client(), 11, Time::ZERO, Wall::EPOCH, 0, Ways::NONE);
    host.start(path, Vec::new(), None);
    host
}

#[test]
fn noncanonical_address_is_replaced_without_a_history_entry() {
    for (path, canonical) in [
        (b"/welcome?at=done".as_slice(), Some(b"/welcome".as_slice())),
        (b"/welcome?at=&x=1", Some(b"/welcome")),
        (b"/welcome?other=ready&at=model", Some(b"/welcome?at=model")),
        (b"/welcome", None),
        (b"/welcome?at=model", None),
    ] {
        let mut host = started(path);
        assert_eq!(host.report(Report::Start).show, canonical.map(|path| (path.into(), true)), "{path:?}");
        assert!(matches!(host.root.pages().address(), Address::Welcome { .. }), "{path:?}");
    }
}

#[test]
fn back_to_a_raw_welcome_entry_is_replaced_not_pushed() {
    let mut host = started(b"/welcome");
    host.report(Report::Start);
    for (path, canonical) in [(b"/welcome?at=done".as_slice(), Some(b"/welcome".as_slice())), (b"/welcome", None)] {
        let returned = host.report(Report::Place { path: path.into() });
        assert_eq!(returned.show, canonical.map(|path| (path.into(), true)), "{path:?}");
    }
}
