//! Independent framing and response checks (skein/docs/design/net/mcp.md, 2, 7, 8 and 10).

use serde::Deserialize;
use serde_json::{Value, value::RawValue};
use skein_lib::{Queue, Rng};
use skein_mcp::{Line, Splitter};

use super::peer::{ANSWER_BYTES, BATCH, DEPTH, ID_BYTES, LINE_BYTES, pick};

pub(super) fn split(stream: &[u8], rng: &mut Rng, mut read: impl FnMut(Line)) {
    // Compare with whole-buffer framing, including an oversized unfinished
    // line, which must be reported even without its LF.
    let mut expected = stream.split_inclusive(|&byte| byte == b'\n').filter_map(|line| {
        let without_lf = line.strip_suffix(b"\n");
        let bytes = without_lf.unwrap_or(line);
        if bytes.len() > LINE_BYTES as usize { Some(None) } else { without_lf.map(Some) }
    });
    let mut splitter = Splitter::new(LINE_BYTES);
    let mut out = Queue::uncapped();
    let mut rest = stream;
    while !rest.is_empty() {
        let (chunk, tail) = rest.split_at(1 + pick(rng, rest.len().min(97)));
        rest = tail;
        splitter.split(chunk, &mut out);
        while let Some(line) = out.pop() {
            match (&line, expected.next()) {
                (Line::Message(bytes), Some(Some(want))) => assert_eq!(&**bytes, want),
                (Line::Oversized, Some(None)) => {}
                (got, want) => panic!("splitter returned {got:?}, expected {want:?}"),
            }
            read(line);
        }
    }
    assert!(expected.next().is_none(), "splitter lost a line");
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Id {
    String(String),
    Integer(i64),
}

impl Id {
    fn read(raw: &RawValue) -> Option<Self> {
        let raw = raw.get();
        if raw.starts_with('"') {
            let id: String = serde_json::from_str(raw).ok()?;
            (serde_json::to_string(&id).ok()?.len() <= ID_BYTES as usize).then_some(Self::String(id))
        } else if raw.len() <= ID_BYTES as usize {
            // The bound keeps every admitted integer within i64. Parsing the
            // spelling distinguishes 0 and -0 from an exponent or fraction.
            raw.parse().ok().map(Self::Integer)
        } else {
            None
        }
    }

    pub(super) fn json(&self) -> Value {
        match self {
            Self::String(id) => Value::from(id.as_str()),
            Self::Integer(id) => Value::from(*id),
        }
    }
}

#[derive(Deserialize)]
struct Envelope<'a> {
    #[serde(borrow)]
    id: Option<&'a RawValue>,
}

fn id(raw: &str) -> Option<Id> {
    // Deserialize the field directly: a generic JSON map would lose
    // duplicate keys, including an id repeated with a different escape.
    Id::read(serde_json::from_str::<Envelope<'_>>(raw).ok()?.id?)
}

fn depth(value: &Value) -> u32 {
    match value {
        Value::Array(values) => 1 + values.iter().map(depth).max().unwrap_or(0),
        Value::Object(fields) => 1 + fields.values().map(depth).max().unwrap_or(0),
        _ => 0,
    }
}

#[derive(Debug, Default)]
pub(super) struct Member {
    pub(super) id: Option<Id>,
    pub(super) is_call: bool,
    notification: bool,
}

impl Member {
    fn read(raw: &str, value: &Value) -> Self {
        if !value.is_object() {
            return Self::default();
        }
        Self {
            id: id(raw),
            is_call: value["method"] == "tools/call",
            notification: value.get("id").is_none() && value["jsonrpc"] == "2.0" && value["method"].is_string(),
        }
    }
}

#[derive(Debug)]
pub(super) enum Input {
    Single(Member),
    Batch(Vec<Member>),
}

impl Input {
    pub(super) fn read(line: &Line) -> Self {
        if let Line::Message(bytes) = line
            && bytes.len() <= LINE_BYTES as usize
            && let Ok(value) = serde_json::from_slice::<Value>(bytes)
            && depth(&value) <= DEPTH
        {
            if let Some(members) = value.as_array() {
                let raw: Vec<&RawValue> = serde_json::from_slice(bytes).expect("valid JSON array");
                return Self::Batch(
                    raw.iter().zip(members).map(|(raw, value)| Member::read(raw.get(), value)).collect(),
                );
            }
            let raw = std::str::from_utf8(bytes).expect("valid JSON is UTF-8");
            return Self::Single(Member::read(raw, &value));
        }
        Self::Single(Member::default())
    }

    pub(super) fn members(&self) -> &[Member] {
        match self {
            Self::Single(member) => std::slice::from_ref(member),
            Self::Batch(members) => members,
        }
    }

    pub(super) fn accepted_batch(&self, batching: bool) -> bool {
        matches!(self, Self::Batch(members) if batching && (1..=BATCH as usize).contains(&members.len()))
    }

    pub(super) fn check(&self, reply: &Reply, batching: bool, cancelled: Option<usize>) {
        match reply {
            Reply::Single(response) => {
                let expected = match self {
                    Self::Single(member) => {
                        assert!(!member.notification, "a notification must not get a reply: {response:?}");
                        member.id.as_ref()
                    }
                    Self::Batch(_) => None, // A whole-array refusal, with or without batch support.
                };
                assert_eq!(response.id.as_ref(), expected, "response to {self:?}: {response:?}");
            }
            Reply::Batch(responses) => {
                assert!(self.accepted_batch(batching), "array response to {self:?}");
                // Replies may omit members (notifications and cancelled calls),
                // but cannot borrow an id from a different line or reorder ids.
                let mut expected = self
                    .members()
                    .iter()
                    .enumerate()
                    .filter(|(index, member)| Some(*index) != cancelled && !member.notification);
                for response in responses {
                    assert!(
                        expected.any(|(_, member)| member.id == response.id),
                        "response to {self:?} has no remaining member with its id: {response:?}"
                    );
                }
            }
        }
    }
}

#[derive(Debug)]
pub(super) struct Response {
    pub(super) id: Option<Id>,
    pub(super) body: Value,
}

impl Response {
    fn read(raw: &str) -> Self {
        assert!(raw.len() < ANSWER_BYTES as usize, "individual response passed its bound");
        let value: Value = serde_json::from_str(raw).expect("one JSON response");
        let object = value.as_object().expect("response is an object");
        assert_eq!(object.get("jsonrpc").and_then(Value::as_str), Some("2.0"));
        let id = id(raw);
        assert_eq!(object.contains_key("id"), id.is_some(), "invalid response id in {raw}");
        match (object.get("result"), object.get("error")) {
            (Some(result), None) => assert!(result.is_object() && id.is_some(), "invalid result in {raw}"),
            (None, Some(error)) => {
                assert!(error["code"].is_i64() && error["message"].is_string(), "invalid error in {raw}");
            }
            _ => panic!("expected either result or error in {raw}"),
        }
        Self { id, body: value }
    }
}

#[derive(Debug)]
pub(super) enum Reply {
    Single(Response),
    Batch(Vec<Response>),
}

impl Reply {
    pub(super) fn read(bytes: &[u8]) -> Self {
        let json = bytes.strip_suffix(b"\n").expect("Write ends in LF");
        assert!(!json.contains(&b'\n'), "Write contains an embedded LF: {bytes:?}");
        let raw: &RawValue = serde_json::from_slice(json).expect("Write is exactly one JSON value");
        if raw.get().starts_with('[') {
            assert!(bytes.len() <= (BATCH * ANSWER_BYTES + 2) as usize, "batch Write passed its bound");
            let members: Vec<&RawValue> = serde_json::from_str(raw.get()).expect("JSON response array");
            assert!((1..=BATCH as usize).contains(&members.len()), "invalid response count");
            Self::Batch(members.iter().map(|member| Response::read(member.get())).collect())
        } else {
            assert!(bytes.len() <= ANSWER_BYTES as usize, "Write passed its bound");
            Self::Single(Response::read(raw.get()))
        }
    }

    pub(super) fn single(self) -> Response {
        match self {
            Self::Single(response) => response,
            Self::Batch(responses) => panic!("expected one response, got {responses:?}"),
        }
    }

    pub(super) fn responses(&self) -> &[Response] {
        match self {
            Self::Single(response) => std::slice::from_ref(response),
            Self::Batch(responses) => responses,
        }
    }
}
