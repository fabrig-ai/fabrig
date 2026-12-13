use super::{Limits, Name, api, client, server, status};
use skein_json::{tokenizer, writer};
use skein_lib::Time;

// A non-UTF-8 path whose standard base64 needs padding.
const WORKFLOW: &[u8] = b".github/workflows/\xff.yml";
const REFUSAL: &[u8] = br#"{"error":"workflows","path":"LmdpdGh1Yi93b3JrZmxvd3Mv/y55bWw="}"#;
const BODY_BYTES: u32 = 128; // Room for the refusal and the malformed cases below.
const DEPTH: u32 = 1; // The flat error object.

fn limits() -> Limits {
    // Only the document is read or written by these steps.
    Limits {
        http: skein_http::server::Limits { head: 0, headers: 0, body: 0, read: 0, response: 0, send: 0 },
        documents: skein_forge::limits::Limits {
            json: tokenizer::Limits {
                depth: DEPTH,
                number: 1,
                string: BODY_BYTES,
                chunk: BODY_BYTES,
                length: BODY_BYTES,
            },
            writer: writer::Limits { depth: DEPTH, length: BODY_BYTES },
            string_bytes: u32::try_from(WORKFLOW.len()).unwrap(),
            body_bytes: BODY_BYTES,
            inner: 1,
            target_bytes: 1,
        },
    }
}

fn decode(body: &[u8]) -> (client::Step, bool) {
    let limits = limits();
    let mut decoder = client::decoder(Name::Push, 403, Time::ZERO, &limits);
    let mut feed = tokenizer::Feed::new(body, &limits.documents.json);
    let mut demand = tokenizer::Request::Next;
    loop {
        match client::step(&mut decoder, &limits, &feed.answer(demand)) {
            client::Step::Demand(next) => demand = next,
            step @ (client::Step::Decoded(_) | client::Step::Malformed) => return (step, client::named(&decoder)),
        }
    }
}

#[test]
fn the_workflows_error_names_its_path_in_padded_base64() {
    let error = api::Error::Workflows { path: Box::from(WORKFLOW) };
    assert_eq!(status(&error, Name::Push), 403);
    assert_eq!(server::error(&error, &limits()).unwrap().as_ref(), REFUSAL);
}

#[test]
fn the_git_client_decodes_the_workflows_refusal_path() {
    assert_eq!(
        decode(REFUSAL),
        (client::Step::Decoded(Err(api::Error::Workflows { path: Box::from(WORKFLOW) })), true),
    );
}

#[test]
fn the_git_client_treats_invalid_workflow_paths_as_unnamed() {
    for body in [
        br#"{"error":"workflows"}"#.as_slice(),
        br#"{"error":"workflows","path":"invalid!"}"#,
        br#"{"error":"workflows","path":"LmdpdGh1Yi93b3JrZmxvd3MvY2kueW1s"}"#, // One byte longer than WORKFLOW.
    ] {
        assert_eq!(decode(body), (client::Step::Decoded(Err(api::Error::Forbidden)), false));
    }
}
