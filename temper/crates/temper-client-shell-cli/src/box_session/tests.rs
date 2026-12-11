use super::*;
use crate::tests::fixtures::{
    Frame, TOKEN_BYTES,
    box_session::{At, BoxFiles, Change, LINK_SECRET, ME, MINT, Script},
    kept_chat,
};
use jig_client::contract::{HeldRole, PartyKind};
use jig_client_protocol_wire as w;
use skein_lib::Wall;

fn budget() -> Time {
    Time::ZERO.saturating_add(crate::limits::DEADLINE)
}

fn owner(lease: &Lease, script: &mut Script<'_>, expected: Option<u64>) -> Result<Box<Me>, Error> {
    let bearer = Secret::new(TOKEN_BYTES.into());
    read_owner(lease, script, Probe::owner(lease.address(), budget(), &bearer, expected))
}

fn assert_private(script: &Script<'_>) {
    let frame = &script.frame;
    assert_eq!(frame.token_reads, 0, "probe has no native token file");
    assert!(!frame.opened(b"store"), "probe has no native request store");
    assert_eq!(frame.file_mutations, 0);
    assert!(frame.stdout().is_empty() && frame.stderr().is_empty());
    assert_eq!(frame.act_keys(), &[] as &[[u8; 16]]);
}

fn safe(error: &Error) -> String {
    let words = error.to_string();
    for secret in [TOKEN_BYTES, LINK_SECRET.as_slice()] {
        let clear = std::str::from_utf8(secret).expect("synthetic secret");
        let alphabet = skein_lib::base64::Alphabet::Url;
        let size = skein_lib::base64::encoded_len(alphabet, u32::try_from(secret.len()).expect("fixture size"))
            .expect("encoded size");
        let mut encoded = skein_lib::Writer::new(skein_lib::length::usize_of(size));
        skein_lib::base64::encode(alphabet, secret, &mut encoded).expect("fixture base64");
        let encoded = encoded.finish();
        let encoded = std::str::from_utf8(&encoded).expect("base64 is ASCII");
        assert!(!words.contains(clear) && !words.contains(encoded), "secret in error diagnostic");
    }
    words
}

#[test]
fn owner_check_requires_a_live_matching_person_owner() {
    let (_files, _publication, lease) = BoxFiles::live();
    let mut script = Script::new(Frame::act(&[b"help"]));
    let me = owner(&lease, &mut script, Some(7)).expect("live typed owner");
    assert_eq!((me.party.number, me.party.kind, me.deployment_role), (7, PartyKind::Person, Some(HeldRole::Owner)));
    assert_private(&script);
    assert_eq!(script.routes(), &[ME]);

    for (expected, kind, role, why) in [
        (8, w::PartyKind::Person, Some(w::HeldRole::Owner), "different party"),
        (7, w::PartyKind::Service, Some(w::HeldRole::Owner), "person with deployment owner access"),
        (7, w::PartyKind::Person, None, "person with deployment owner access"),
        (7, w::PartyKind::Person, Some(w::HeldRole::Maintainer), "person with deployment owner access"),
    ] {
        let mut script = Script::new(Frame::act(&[b"help"]));
        script.owner(kind, role);
        assert!(safe(&owner(&lease, &mut script, Some(expected)).expect_err("refused owner")).contains(why));
        assert_private(&script);
    }

    let mut script = Script::new(Frame::act(&[b"help"]));
    script.unopened_me();
    let error = owner(&lease, &mut script, None).expect_err("an unsolicited me is not a live document");
    assert!(matches!(error, Error::Other(_)));
    assert_private(&script);
}

#[test]
fn only_the_engines_definite_signed_out_answer_allows_renewal() {
    let (_files, _publication, lease) = BoxFiles::live();
    let mut script = Script::new(Frame::act(&[b"help"]));
    script.frame.refuse_token = true;
    assert_eq!(owner(&lease, &mut script, Some(7)), Err(Error::SignedOut));
    assert_private(&script);

    for (case, expected) in [(0, "unreachable"), (1, "incompatible"), (2, "busy")] {
        let mut script = Script::new(Frame::act(&[b"help"]));
        if case == 0 {
            script.frame.refuse_connections = true;
        } else if case == 1 {
            script.mismatch_layout();
        } else {
            script.frame.streams_full = Some((w::StreamBound::Component, 2));
        }
        let error = owner(&lease, &mut script, Some(7)).expect_err("owner check could not finish");
        assert!(matches!(error, Error::Other(_)));
        assert!(safe(&error).contains(expected), "{error}");
        if case == 2 {
            assert_eq!(script.now().now, budget());
        }
        assert_private(&script);
    }
}

#[test]
fn a_replaced_lease_blocks_connect_and_post_connect_memory_sends() {
    for (at, connects) in [(At::Socket, 0), (At::Connect(1), 1)] {
        let (files, _publication, lease) = BoxFiles::live();
        let mut script = Script::new(Frame::act(&[b"help"]));
        script.change_at(at, Change::Replace(&files));
        let error = owner(&lease, &mut script, Some(7)).expect_err("the invocation stays pinned");
        assert!(safe(&error).contains("publication is no longer live"));
        assert_eq!((script.connections, script.sends, script.frame.requests()), (connects, 0, 0));
        assert_private(&script);
    }
}

#[test]
fn a_replaced_lease_blocks_native_recovery_after_connect_before_send() {
    let (files, _publication, lease) = BoxFiles::live();
    let mut script = Script::new(Frame::act_with(kept_chat()));
    // The native shell's first connection receives me; the second is for
    // replay of the kept act, and completes Connect with no Send yet.
    script.change_at(At::Connect(2), Change::Replace(&files));
    let mut host = script.take_host();
    let error = guard::drive(&lease, &mut script, guard::Work::Call(&mut host)).expect_err("native replay blocked");
    assert!(error.contains("publication is no longer live"));
    assert_eq!((script.connections, script.sends), (2, 1));
    assert_eq!(script.routes(), &[ME]);
    assert_eq!(script.frame.act_keys(), &[] as &[[u8; 16]]);
    assert!(host.root.kept() > 0, "an unconfirmed act remains kept");
    assert!(host.is_empty());
}

#[test]
fn exchange_refuses_a_private_link_that_does_not_match_the_pinned_listener() {
    let (files, _publication, lease) = BoxFiles::live();
    let url = |address: SocketAddr| {
        jig_client_protocol_http::link_url(
            &transport::mapping(),
            address.to_string().as_bytes(),
            &Secret::new(Box::new(LINK_SECRET)),
        )
    };
    let address = lease.address();
    let different_port = url(SocketAddr::new(address.ip(), address.port() + 1));
    let different_ip = url(([127, 0, 0, 2], address.port()).into());
    let printed = url(address);
    let tls = [b"https://".as_slice(), printed.strip_prefix(b"http://").expect("fixture URL")].concat();
    let bad_secret = format!("http://{address}/sign-in?secret=SYNTHETIC-NOT-A-LINK");
    for (row, bytes) in [
        ("other port", different_port.as_ref()),
        ("other loopback IP", different_ip.as_ref()),
        ("public scheme", tls.as_slice()),
        ("malformed secret", bad_secret.as_bytes()),
    ] {
        files.keep_url(bytes);
        assert!(lease.check().is_ok(), "{row}: the publication is still live");
        let mut script = Script::new(Frame::act(&[b"help"]));
        let error = exchange(&lease, budget(), None, &mut script).expect_err(row);
        assert_eq!(safe(&error), "the selected Box has no usable private local link", "{row}");
        assert_eq!((script.connections, script.sends, script.frame.requests()), (0, 0, 0), "{row}");
        assert_private(&script);
    }
}

#[test]
fn an_exchange_must_verify_its_bearer_and_party_before_returning() {
    let (files, _publication, lease) = BoxFiles::live();
    let mut script = Script::new(Frame::act(&[b"help"]));
    script.frame.again_links = 1;
    script.frame.busy_links = 1;
    let signed = exchange(&lease, budget(), Some(7), &mut script).expect("definite retry then verified exchange");
    assert_eq!(signed.me.party.number, 7);
    assert!(signed.bearer.expose() == TOKEN_BYTES, "fixture bearer");
    assert_eq!(script.frame.link_bearers, [None, None, None]);
    assert_eq!(script.routes(), &[MINT, MINT, MINT, ME]);
    assert_private(&script);

    let mut script = Script::new(Frame::act(&[b"help"]));
    script.exchange_party(8);
    let error = exchange(&lease, budget(), None, &mut script).expect_err("me differs from exchange party");
    assert!(safe(&error).contains("different party"));
    assert_eq!(script.routes(), &[MINT, ME]);
    assert_private(&script);

    let mut script = Script::new(Frame::act(&[b"help"]));
    script.frame.refuse_token = true;
    let error = exchange(&lease, budget(), Some(7), &mut script).expect_err("new bearer was signed out");
    assert!(matches!(error, Error::Other(_)));
    assert!(safe(&error).contains("new sign-in was not verified"));
    assert_eq!(script.routes(), &[MINT, ME]);
    assert_private(&script);

    let mut script = Script::new(Frame::act(&[b"help"]));
    script.frame.again_links = 1;
    script.withhold_me();
    let deadline = Time::ZERO.saturating_add(Duration::from_millis(150));
    let error = exchange(&lease, deadline, Some(7), &mut script).expect_err("verification shares the mint's budget");
    assert!(safe(&error).contains("before the deadline"));
    assert_eq!(script.now().now, deadline);
    assert_eq!(script.routes(), &[MINT, MINT, ME]);
    assert_private(&script);

    let mut script = Script::new(Frame::act(&[b"help"]));
    script.change_at(At::MintClosed, Change::Replace(&files));
    let error = exchange(&lease, budget(), Some(7), &mut script).expect_err("no installation with a superseded lease");
    assert!(safe(&error).contains("publication is no longer live"));
    assert_eq!(script.routes(), &[MINT]);
    assert_eq!(script.connections, 1);
    assert_private(&script);
}

#[test]
fn only_a_used_or_expired_link_can_rotate_under_the_original_lease() {
    for answer in [w::SignInAnswer::LinkUsed, w::SignInAnswer::LinkExpired] {
        let (files, _publication, lease) = BoxFiles::live();
        let mut script = Script::new(Frame::act(&[b"help"]));
        script.frame.link_refusal = Some(answer);
        script.change_at(At::IdleWait, Change::Rotate(&files));
        exchange(&lease, budget(), Some(7), &mut script).expect("a fresh link under the same lease");
        assert!(script.frame.link_posts[0] != script.frame.link_posts[1], "rotation uses a fresh link");
        assert_eq!(script.routes(), &[MINT, MINT, ME]);
        assert_private(&script);
    }

    for answer in [w::SignInAnswer::LinkUsed, w::SignInAnswer::LinkUnknown] {
        let (files, _publication, lease) = BoxFiles::live();
        let mut script = Script::new(Frame::act(&[b"help"]));
        let expected =
            if answer == w::SignInAnswer::LinkUsed { "publication is no longer live" } else { "did not recognize" };
        script.frame.link_refusal = Some(answer);
        script.change_at(At::IdleWait, Change::Replace(&files));
        let error = exchange(&lease, budget(), Some(7), &mut script).expect_err("no second exchange");
        assert!(safe(&error).contains(expected));
        assert_eq!(script.routes(), &[MINT]);
        assert_private(&script);
    }
}

#[test]
fn a_full_box_reports_availability_and_never_evicts() {
    let (_files, _publication, lease) = BoxFiles::live();
    let mut script = Script::new(Frame::act(&[b"help"]));
    script.frame.full_link = Some((3, Wall::from_nanos(10_000_000_000), Wall::from_nanos(12_000_000_000)));
    let error = exchange(&lease, budget(), None, &mut script).expect_err("box at capacity");
    assert_eq!(
        safe(&error),
        "all 3 Box sign-in slots are in use; the earliest now expires at 1970-01-01T00:00:10Z unless it is used"
    );
    assert_eq!(script.routes(), &[MINT]);
    assert_private(&script);
}

#[test]
fn an_unanswered_mint_is_not_repeated_and_warns_about_the_slot() {
    let (_files, _publication, lease) = BoxFiles::live();
    let mut script = Script::new(Frame::act(&[b"help"]));
    script.lose_mint();
    let error = exchange(&lease, budget(), None, &mut script).expect_err("no definite answer");
    let later = script.now().now.saturating_add(Duration::from_secs(3));
    script.submit(&mut Queue::with_capacity(0), Wait::Until(later));
    assert_eq!(script.in_flight(), 0);
    assert_eq!(script.routes(), &[MINT]);
    assert!(safe(&error).contains("may already occupy a sign-in slot"));
    assert_private(&script);
}
