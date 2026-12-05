//! Synthetic Responses request and refusal fixtures (smith/docs/design/protocol/llm.md, 6).

use skein_lib::{Duration, Time, bytes};
use smith_domain::{GrantName, llm, session::Deadlines};
use smith_protocol_llm::Observation;
use smith_protocol_llm_world::pool_peer::Peer;

pub(super) const OWNER: u64 = 1;
pub(super) const SOCKET: u64 = 100;
pub(super) const WHOLE: u64 = 50;
const PROGRESS: Duration = Duration::from_secs(60);
pub(super) const GRANT: GrantName = GrantName { account: 0, generation: 1 };
pub(super) const SUMMARY: &str = "reasoning.summary";
pub(super) const PRIVATE_DETAIL: &str = "synthetic provider detail must not be logged";
pub(super) const OBSERVE: Option<Observation> = Some(Observation { first: true, messages: 0 });

pub(super) fn prompt() -> llm::Prompt {
    llm::Prompt { effort: Some(b"low".as_slice().into()), ..Peer::prompt() }
}

pub(super) fn start(peer: &mut Peer, owner: u64) {
    peer.start_with_grant(owner, prompt(), deadlines(WHOLE), OBSERVE, GRANT);
}

pub(super) fn deadlines(whole: u64) -> Deadlines {
    Deadlines { head: PROGRESS, idle: PROGRESS, whole: Time::ZERO.saturating_add(Duration::from_secs(whole)) }
}

pub(super) fn refusal(param: &str, detail: &str, close: bool) -> Vec<u8> {
    let body = format!(
        r#"{{"error":{{"message":"{detail}","type":"invalid_request_error","param":"{param}","code":"unsupported_parameter"}}}}"#
    );
    let connection = if close { "Connection: close\r\n" } else { "" };
    format!("HTTP/1.1 400 Bad Request\r\n{connection}Content-Length: {}\r\n\r\n{body}", body.len()).into_bytes()
}

pub(super) fn stream_error() -> Vec<u8> {
    let body = format!(
        "data: {}\n\n",
        format_args!(
            r#"{{"type":"error","message":"{PRIVATE_DETAIL}","param":"{SUMMARY}","code":"unsupported_parameter"}}"#
        )
    );
    format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\r\n{body}", body.len())
        .into_bytes()
}

pub(super) struct Request {
    pub head: String,
    pub body: Vec<u8>,
}

impl Request {
    pub fn summary(&self) -> serde_json::Value {
        serde_json::from_slice::<serde_json::Value>(&self.body).expect("one complete request body")["reasoning"]["summary"]
            .clone()
    }
}

pub(super) fn request(peer: &mut Peer) -> Request {
    let sent = std::mem::take(&mut peer.sent);
    let end = bytes::find(&sent, b"\r\n\r\n").expect("the peer received an HTTP request head");
    let (head, body) = sent.split_at(end + 4);
    let head = String::from_utf8_lossy(head).into_owned();
    let length = head
        .lines()
        .find_map(|line| {
            line.to_ascii_lowercase().strip_prefix("content-length: ").and_then(|value| value.parse::<usize>().ok())
        })
        .expect("a request declares its body length");
    assert_eq!(body.len(), length, "no second request is hidden in the upload");
    Request { head, body: body.to_vec() }
}
