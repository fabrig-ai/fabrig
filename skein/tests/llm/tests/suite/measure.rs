//! Admission measures the same wire and refusals as preparation in both dialects.

use skein_llm::client::{self, Client};
use skein_llm::{Call, Credential, Endpoint};
use skein_llm_world::{World, call, limits, text_response};

fn request(anthropic: bool) -> Call {
    let mut input = call(1);
    input.prompt.instructions = b"quotes: \" and newline:\n and unicode: \xc3\xa9".as_slice().into();
    input.prompt.affinity = Some(skein_llm::Affinity { key: [0x42; 16], thread: 19 });
    if anthropic {
        input.endpoint = Endpoint::anthropic();
        input.credential = Some(Credential::key(b"synthetic-token".as_slice().into()));
    }
    input
}

#[test]
fn measured_head_and_body_equal_the_uploaded_wire() {
    for anthropic in [false, true] {
        let input = request(anthropic);
        let bounds = limits();
        let measured =
            client::measure(&input.prompt, Some(skein_llm_world::credential_of(&input)), &input.endpoint, &bounds)
                .unwrap();
        let mut world = World::new(input, bounds, text_response(false), 47);
        world.request(client::Request::Start);
        for _ in 0..100_000 {
            if !world.tick(true) {
                break;
            }
        }
        world.settle();
        let head = world.sent.windows(4).position(|bytes| bytes == b"\r\n\r\n").unwrap() + 4;
        let sent = world.sent.len() - head;
        let plain = skein_llm_world::identity(&world.sent);
        let plain_head = plain.windows(4).position(|bytes| bytes == b"\r\n\r\n").unwrap() + 4;
        assert_eq!(u32::try_from(plain.len() - plain_head).unwrap(), measured.body, "the rendered body");
        assert_eq!(u32::try_from(head).unwrap(), measured.head);
        assert_eq!(u32::try_from(sent).unwrap(), measured.body);
        assert_eq!(measured.compressed, 0);
        assert_eq!(world.machine.request_bytes(), skein_lib::len_u64(world.sent.len()));
        assert_eq!(
            client::reservation(measured, &bounds).unwrap(),
            u64::from(measured.head)
                + u64::from(measured.body)
                + u64::from(measured.compressed)
                + u64::from(bounds.receiving)
        );
    }
}

fn upload_with_summary(input: Call, summary: bool) -> (client::Measured, Vec<u8>) {
    let bounds = limits();
    let measured =
        client::measure_with_summary(&input.prompt, input.credential.as_ref(), &input.endpoint, &bounds, summary)
            .expect("borrowed measurement");
    let admitted = client::measure_request_with_summary(input, &bounds, false, summary).expect("owned measurement");
    assert_eq!(admitted.measured(), measured);
    let machine = Client::prepare_measured(admitted).expect("prepare with the measured summary option");
    let mut world = World::prepared(machine, bounds, text_response(false), 47);
    world.request(client::Request::Start);
    world.run();
    let head = world.sent.windows(4).position(|bytes| bytes == b"\r\n\r\n").expect("request head") + 4;
    assert_eq!(u32::try_from(head).expect("bounded head"), measured.head);
    let body = world.sent.split_off(head);
    assert_eq!(u32::try_from(body.len()).expect("bounded body"), measured.body);
    (measured, body)
}

#[test]
fn the_measured_summary_option_reaches_the_responses_upload() {
    for (summary, expected) in [
        (true, br#""reasoning":{"effort":"low","summary":"auto"}"#.as_slice()),
        (false, br#""reasoning":{"effort":"low"}"#.as_slice()),
    ] {
        let mut input = request(false);
        input.prompt.reasoning_effort = Some(b"low".as_slice().into());
        let (_, body) = upload_with_summary(input, summary);
        assert!(skein_lib::bytes::find(&body, expected).is_some());
    }
}

#[test]
fn the_summary_option_does_not_change_anthropic_uploads() {
    let [enabled, disabled] = [true, false].map(|summary| {
        let mut input = request(true);
        input.prompt.reasoning_effort = Some(b"low".as_slice().into());
        upload_with_summary(input, summary)
    });
    assert_eq!(enabled, disabled);
}

#[test]
fn measurement_and_preparation_make_the_same_entrance_refusals() {
    for anthropic in [false, true] {
        for case in 0..10 {
            let mut input = request(anthropic);
            let mut bounds = limits();
            match case {
                0 => input.prompt.model = Box::new([]),
                1 => input.credential.as_mut().expect("fixture credential").value = b"bad\r\nvalue".as_slice().into(),
                2 => input.endpoint.target = b"bad target".as_slice().into(),
                3 => bounds.request = 1,
                4 => bounds.http.request = 1,
                5 => bounds.http.headers = 1,
                6 => bounds.output_items = 0,
                7 => bounds.tokens = 0,
                8 => bounds.error_bytes = 0,
                9 => bounds.declared_output_tokens = 0,
                _ => unreachable!(),
            }
            let measured =
                client::measure(&input.prompt, Some(skein_llm_world::credential_of(&input)), &input.endpoint, &bounds);
            let prepared = Client::prepare(input, &bounds);
            assert_eq!(measured.err(), prepared.err(), "dialect {anthropic}, case {case}");
        }
    }
}

#[test]
fn request_payload_limits_increase_the_largest_reservation() {
    let bounds = limits();
    let largest = client::largest_reservation(&bounds).unwrap();
    let mut larger = bounds;
    larger.http.request += 99;
    larger.request += 1234;
    // 99 head and 1234 body bytes: a compressed body and its room together
    // stay within the request bound, so the room adds nothing (llm/wire.md, 1.8).
    assert_eq!(client::largest_reservation(&larger).unwrap() - largest, 1333);
}
