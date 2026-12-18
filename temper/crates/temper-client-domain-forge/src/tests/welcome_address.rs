//! The welcome's printed address: what it reads of a query and what it prints back (client/web/addresses.md, 1).
use crate::address::{Address, Place, Step, parse, print};

fn welcome(step: Step) -> Address {
    Address::Welcome { step }
}

#[test]
fn unknown_and_unrelated_fields_drop_from_the_welcome() {
    for (path, step, printed) in [
        ("/welcome?at=done", Step::Welcome, "/welcome"),
        ("/welcome?at=", Step::Welcome, "/welcome"),
        ("/welcome?at=Welcome", Step::Welcome, "/welcome"),
        ("/welcome?at=FORGE", Step::Welcome, "/welcome"),
        ("/welcome?project=1&kind=question", Step::Welcome, "/welcome"),
        ("/welcome?other=ready&at=model&goal=9", Step::Model { way: None }, "/welcome?at=model"),
        ("/welcome?at&at=ready&&x=1", Step::Ready, "/welcome?at=ready"),
        ("/welcome?at=model=ready", Step::Welcome, "/welcome"),
    ] {
        assert_eq!(parse(path.as_bytes()), Place::Address(welcome(step)), "{path}");
        assert_eq!(print(&welcome(step), None).expect("a fixed page path").as_ref(), printed.as_bytes(), "{path}");
    }
}

#[test]
fn a_repeated_step_keeps_the_first_that_reads() {
    for (path, step) in [
        ("/welcome?at=forge&at=model", Step::Forge { forge: None }),
        ("/welcome?at=model&at=ready", Step::Model { way: None }),
        ("/welcome?at=ready&at=done", Step::Ready),
        ("/welcome?at=done&at=forge", Step::Forge { forge: None }),
        ("/welcome?at=&at=ready", Step::Ready),
    ] {
        assert_eq!(parse(path.as_bytes()), Place::Address(welcome(step)), "{path}");
    }
}
