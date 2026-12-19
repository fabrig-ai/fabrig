//! `push add`, `push list` and `push remove`: what ctl sends, prints and refuses, with no engine.
use super::fixtures as f;
use jig_client as client;
use skein_lib::{List, Secret};
use temper_client_domain_forge::forge;
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};

// RFC 8291 Appendix A's user-agent public key and authentication secret.
const FILE: &[u8] = br#"{"endpoint":"http://push.test:4000/push/alice-phone","keys":{"p256dh":"BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4","auth":"BTBZMqHH6r4Tts7J_aSIgg"},"expirationTime":null,"ignored":1234567890123456789012345678901234567890}"#;
const ENDPOINT: &[u8] = b"http://push.test:4000/push/alice-phone";
const DEFAULT_LABEL: &[u8] = b"temper ctl";
// The wire's label bound: one past it is not a subscription.
const LABEL_BOUND: usize = 60;
const ADD: &[&str] = &["push", "add", "subscription.json"];
const ADD_JSON: &[&str] = &["push", "add", "subscription.json", "--json"];
const ADD_LABELLED: &[&str] = &["push", "add", "subscription.json", "--label", "phone"];
const ADD_LABELLED_JSON: &[&str] = &["push", "add", "subscription.json", "--label", "phone", "--json"];
const NOT_A_SUBSCRIPTION: &[u8] = b"Not a push subscription's JSON.\n";

fn sent_device(root: &f::Harness, call: u32) -> w::AddDevice {
    let client::Ask::Family { record, .. } = root.adoption_bytes(call) else { panic!("family") };
    let limits = forge::wire_limits(&root.limits.domain.forge).expect("forge limits");
    let w::Request::AddDevice(device) = wire::decode_requesting(&record.bytes, &limits).unwrap().request else {
        panic!("add device")
    };
    device
}
fn add(words: &[&str], file: &[u8]) -> (f::Harness, u32) {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit_value(words, Some(Secret::new(file.into())));
    (root, call)
}
fn refused(why: w::DeviceRefusal) -> w::Outcome {
    w::Outcome::DeviceRefused(w::DeviceRefused { reason: why })
}

#[test]
fn a_subscription_is_sent_with_its_label_and_the_added_device_is_named() {
    for (words, label, expected) in [
        (ADD, DEFAULT_LABEL, b"device 1: added\n".as_slice()),
        (ADD_JSON, DEFAULT_LABEL, br#"{"number":1,"outcome":"added"}"#.as_slice()),
        (ADD_LABELLED, b"phone", b"device 1: added\n"),
        (ADD_LABELLED_JSON, b"phone", br#"{"number":1,"outcome":"added"}"#),
    ] {
        let (mut root, call) = add(words, FILE);
        let device = sent_device(&root, call);
        assert_eq!((device.endpoint.as_ref(), device.label.as_ref()), (ENDPOINT, label));
        assert_eq!(device.auth.len(), 16);
        root.adoption_answer(call, w::Outcome::DeviceAdded(w::DeviceAdded { number: 1 }));
        let printed = root.answer(call).expect("added answer");
        assert_eq!(printed.status, 0);
        assert_eq!(printed.stdout.as_ref(), expected);
        assert!(printed.stderr.is_empty());
    }
}

#[test]
fn a_file_that_is_not_a_subscription_is_refused_before_anything_is_sent() {
    for file in [
        br#"{"not":"a subscription"}"#.as_slice(),
        b"",
        b"not json",
        br#"{"endpoint":"","keys":{"p256dh":"AA","auth":"AA"}}"#,
        br#"{"endpoint":"http://push.test:4000/x","keys":{"p256dh":"AA","auth":"AA"}}"#,
    ] {
        let (mut root, call) = add(ADD, file);
        let printed = root.answer(call).expect("local refusal");
        assert_eq!((printed.status, printed.stderr.as_ref()), (2, NOT_A_SUBSCRIPTION), "{file:?}");
        assert!(printed.stdout.is_empty());
        assert!(root.nothing_sent(), "no application for invalid JSON");
    }
}

#[test]
fn a_label_is_one_to_sixty_bytes_and_one_past_is_usage() {
    let at_bound = "l".repeat(LABEL_BOUND);
    let past = "l".repeat(LABEL_BOUND + 1);
    f::parse(&["push", "add", "subscription.json", "--label", &at_bound]).expect("the bound holds");
    f::parse(&["push", "add", "subscription.json", "--label", &past]).expect_err("one past the bound is usage");
}

#[test]
fn each_refusal_to_add_a_device_says_its_words_with_exit_two() {
    for (why, plain, json) in [
        (w::DeviceRefusal::Person, "Only a person is pushed to.\n", r#"{"error":"Only a person is pushed to."}"#),
        (w::DeviceRefusal::Off, "This deployment doesn't push.\n", r#"{"error":"This deployment doesn't push."}"#),
        (
            w::DeviceRefusal::Service,
            "That push service isn't one this deployment sends to.\n",
            r#"{"error":"That push service isn't one this deployment sends to."}"#,
        ),
        (
            w::DeviceRefusal::Malformed,
            "That subscription's keys aren't a push subscription's.\n",
            r#"{"error":"That subscription's keys aren't a push subscription's."}"#,
        ),
        (
            w::DeviceRefusal::TooMany,
            "You have 8 devices already: remove one first.\n",
            r#"{"error":"You have 8 devices already: remove one first."}"#,
        ),
    ] {
        for (words, expected) in [(ADD, plain), (ADD_JSON, json)] {
            let (mut root, call) = add(words, FILE);
            root.adoption_answer(call, refused(why.clone()));
            let printed = root.answer(call).expect("refusal");
            assert_eq!(printed.status, 2);
            assert!(printed.stdout.is_empty());
            assert_eq!(printed.stderr.as_ref(), expected.as_bytes());
        }
    }
}

#[test]
fn a_device_is_removed_by_number_or_named_missing() {
    for (answer, status, stdout, stderr) in [
        (w::Outcome::DeviceRemoved, 0, "device 1: removed\n", ""),
        (refused(w::DeviceRefusal::Unknown), 2, "", "No device 1.\n"),
    ] {
        let mut root = f::signed_in(f::PARTY);
        let call = root.submit(&["push", "remove", "1"]);
        root.adoption_answer(call, answer);
        let printed = root.answer(call).expect("remove answer");
        assert_eq!(printed.status, status);
        assert_eq!((printed.stdout.as_ref(), printed.stderr.as_ref()), (stdout.as_bytes(), stderr.as_bytes()));
    }
}

fn device(number: u32, label: &[u8], endpoint: &[u8]) -> w::DeviceRow {
    w::DeviceRow { number, label: label.into(), at: 5, endpoint: endpoint.into() }
}
fn listing(rows: &[w::DeviceRow], json: bool) -> crate::jig::Printed {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit(if json { &["push", "list", "--json"][..] } else { &["push", "list"][..] });
    let mut held = List::with_capacity(u32::try_from(rows.len()).unwrap());
    for row in rows {
        held.push(row.clone()).unwrap();
    }
    let limits = forge::wire_limits(&root.limits.domain.forge).expect("forge limits");
    let bytes = w::Devices { rows: held }.encode(&limits).expect("devices document");
    let (watch, _) = root.watches.iter().next().expect("the devices watch is open");
    let watch = *watch;
    root.client(client::Event::Up {
        up: client::Up::FamilyDelivered {
            watch,
            record: client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
            digest: [0; 32],
        },
    });
    root.answer(call).expect("devices answer")
}

#[test]
fn the_list_names_each_device_by_its_origin_and_never_its_endpoint() {
    let rows = [device(1, DEFAULT_LABEL, ENDPOINT), device(2, b"tablet", b"not a URL")];
    let plain = listing(&rows, false);
    assert_eq!(plain.status, 0);
    assert_eq!(
        plain.stdout.as_ref(),
        b"device 1: temper ctl 5 http://push.test:4000\ndevice 2: tablet 5 \n".as_slice()
    );
    let json = listing(&rows, true);
    assert_eq!(
        json.stdout.as_ref(),
        br#"{"devices":[{"number":1,"label":"temper ctl","at":5,"service":"http://push.test:4000"},{"number":2,"label":"tablet","at":5,"service":null}]}"#.as_slice()
    );
    for printed in [&plain, &json] {
        assert!(skein_lib::bytes::find(&printed.stdout, b"alice-phone").is_none());
    }
}

#[test]
fn a_list_without_devices_prints_nothing_or_an_empty_array() {
    let plain = listing(&[], false);
    assert_eq!((plain.status, plain.stdout.as_ref()), (0, b"".as_slice()));
    let json = listing(&[], true);
    assert_eq!((json.status, json.stdout.as_ref()), (0, br#"{"devices":[]}"#.as_slice()));
}
