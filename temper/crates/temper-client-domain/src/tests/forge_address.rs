use crate::{Address, Choice, Place, Step, address};

fn flow(choice: Option<Choice>) -> Address {
    Address::ConnectForge { forge: choice }
}

#[test]
fn forge_queries_canonicalize_good_bad_and_repeated_values() {
    let ok = |number| Some(Choice::Forge(number));
    let elsewhere = Some(Choice::Elsewhere);
    for (path, welcome, choice, canonical) in [
        ("/forges/connect", "/welcome?at=forge", None, "/forges/connect"),
        ("/forges/connect?forge=1", "/welcome?at=forge&forge=1", ok(1), "/forges/connect?forge=1"),
        ("/forges/connect?forge=65535", "/welcome?at=forge&forge=65535", ok(u16::MAX), "/forges/connect?forge=65535"),
        (
            "/forges/connect?forge=elsewhere",
            "/welcome?at=forge&forge=elsewhere",
            elsewhere,
            "/forges/connect?forge=elsewhere",
        ),
        ("/forges/connect?forge=1&forge=2", "/welcome?at=forge&forge=1&forge=2", ok(1), "/forges/connect?forge=1"),
        (
            "/forges/connect?forge=elsewhere&forge=1",
            "/welcome?at=forge&forge=elsewhere&forge=1",
            elsewhere,
            "/forges/connect?forge=elsewhere",
        ),
        ("/forges/connect?forge=01", "/welcome?at=forge&forge=01", None, "/forges/connect"),
        ("/forges/connect?forge=65536", "/welcome?at=forge&forge=65536", None, "/forges/connect"),
        ("/forges/connect?forge=-1", "/welcome?at=forge&forge=-1", None, "/forges/connect"),
        ("/forges/connect?forge=garbage", "/welcome?at=forge&forge=garbage", None, "/forges/connect"),
        ("/forges/connect?forge=", "/welcome?at=forge&forge=", None, "/forges/connect"),
        ("/forges/connect?forge=1=2", "/welcome?at=forge&forge=1=2", None, "/forges/connect"),
        (
            "/forges/connect?x=1&forge=3&at=ready",
            "/welcome?at=forge&x=1&forge=3&at=ready",
            ok(3),
            "/forges/connect?forge=3",
        ),
    ] {
        assert_eq!(address::parse(path.as_bytes()), Place::Address(flow(choice)), "{path}");
        let printed = address::print(&flow(choice), None).expect("fixed page path");
        assert_eq!(printed.as_ref(), canonical.as_bytes(), "{path}");
        let step = Step::Forge { forge: choice };
        assert_eq!(address::parse(welcome.as_bytes()), Place::Address(Address::Welcome { step }), "{welcome}");
    }
}

#[test]
fn malformed_first_forge_does_not_shadow_a_readable_repeat() {
    let owned = Some(Choice::Forge(1));
    for (path, expected) in [
        ("/forges/connect?forge=garbage&forge=1", flow(owned)),
        ("/forges/connect?forge=&forge=1", flow(owned)),
        ("/welcome?at=forge&forge=garbage&forge=1", Address::Welcome { step: Step::Forge { forge: owned } }),
        ("/welcome?at=forge&forge=&forge=1", Address::Welcome { step: Step::Forge { forge: owned } }),
    ] {
        assert_eq!(address::parse(path.as_bytes()), Place::Address(expected), "{path}");
    }
}
