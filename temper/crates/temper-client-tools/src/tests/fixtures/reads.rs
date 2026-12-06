//! Shared first-page reads and exact turn fixtures for the root harness.
use super::*;
use jig_client_protocol_wire::Record as _;
/// A task's tree and run each close on their first delivery.
pub(crate) const RELATED_WATCHES: u32 = 2;
pub(crate) use temper_fixtures::tool_documents::PAGE_ROWS;
/// One byte past the part bound exercises an exact continuation offset.
pub(crate) const LONG_PART: u32 = crate::limits::PART + 1;
/// One byte past the client's document bound. A reported size, not an allocation.
pub(crate) const TOO_LARGE: u64 = 16_777_217;
/// One byte past the wire's carried turn bound for a single read.
pub(crate) const TURN_TOO_LARGE: u64 = 8_388_609;
/// Too large for an engine activity page, but can be read on its own.
const PAGE_TURN_TOO_LARGE: u64 = 1_048_577;
pub(crate) use temper_fixtures::tool_documents::ATTEMPT;
pub(crate) use temper_fixtures::tool_documents::TURN_BLOCKS;
pub(crate) const TASKS_CALL: &[&str] = &["task", "list", "--project", "1"];
pub(crate) const ENDED_CALL: &[&str] =
    &[TASKS_CALL[0], TASKS_CALL[1], TASKS_CALL[2], "shop", "--ended", "--after", "1122"];
pub(crate) const TURN_CALL: &[&str] = &["task", "turn", TASK_CALL[2], "3.7"];
pub(crate) const ACTIVITY_CALL: &[&str] = &["task", "activity", TASK_CALL[2]];
pub(crate) const CHAT_CALL: &[&str] = &["chat", "show", TASK_CALL[2]];
pub(crate) use temper_fixtures::tool_documents::{CONVERSATION_WORDS, KEPT_TURNS, kept_conversation};
pub(crate) fn settings_conversation(payloads: bool) -> c::ReadResult {
    documents::settings_conversation(payloads, crate::limits::PART)
}
pub(crate) const RUN_CALL: &[&str] = &["task", "run", TASK_CALL[2]];
pub(crate) const INBOX_CALL: &[&str] = &["inbox"];
pub(crate) const COMPOSITE_CALL: &[&str] =
    &[TASK_CALL[0], TASK_CALL[1], TASK_CALL[2], "--tree", "--activity", ONE_ROW, "--run"];
pub(crate) use temper_fixtures::tool_documents::{
    cursor, no_provisional, text, turn_blocks, turn_text, turn_too_large,
};
pub(crate) fn task_line() -> c::TaskLine {
    documents::task_line(goal(TASK, waiting_on_me()), LONG_WORDS)
}
pub(crate) fn task_page_with_cursor() -> c::ReadResult {
    documents::task_page_with_cursor(task_line(), waiting_goal())
}
pub(crate) fn activity_too_large() -> c::ReadResult {
    documents::activity_too_large(PAGE_TURN_TOO_LARGE)
}
impl Harness {
    pub fn deliver_subject(&mut self, wanted: &client::Watchable, delivery: c::Delivery) {
        if *wanted == client::Watchable::Jig(c::Subject::Me) {
            self.deliver(delivery);
            return;
        }
        let mut tokens = List::with_capacity(OUTPUTS);
        for (token, subject) in &self.watches {
            if subject == wanted {
                tokens.push(*token).expect("bounded watches");
            }
        }
        for token in tokens.into_boxed() {
            self.client(client::Event::Up {
                up: client::Up::Watched { watch: token, event: c::WatchEvent::Delivered(delivery.clone()) },
            });
        }
    }
    pub fn deliver_run(&mut self, delivery: c::Delivery) {
        self.deliver_subject(&client::Watchable::Jig(c::Subject::Run { task: TASK, turn: None, offset: 0 }), delivery);
    }

    pub fn deliver_chat_run(&mut self, call: u32) {
        // The watch delivery can issue the request read once activity is ready.
        self.serving = Some(call);
        self.deliver_run(no_provisional());
        self.serving = None;
    }

    pub fn omit_chat_request(&mut self, call: u32) {
        self.serve(call, c::ReadResult::None(c::ReadNone::Unknown));
    }
}

pub(crate) fn read_answer(argv: &[&str], value: c::ReadResult) -> crate::jig::Printed {
    let (mut root, call) = read_call(argv);
    root.serve(call, value);
    root.answer(call).expect("terminal read answer")
}
pub(crate) fn composite() -> (Harness, u32) {
    composite_call(COMPOSITE_CALL)
}
pub(crate) fn composite_call(argv: &[&str]) -> (Harness, u32) {
    let (mut root, call) = read_call(argv);
    root.serve(call, task_result(goal(TASK, waiting_on_me())));
    root.serve(call, activity_too_large());
    root.deliver_subject(
        &client::Watchable::Jig(c::Subject::Tree { task: TASK, window: crate::limits::ROWS }),
        c::Delivery::Tree(Box::new(composite_tree())),
    );
    root.deliver_run(no_provisional());
    (root, call)
}
/// A follow-up begins at the exact part bound, where the remaining byte starts.
const PART_OFFSET: &str = "65536";
pub(crate) const TURN_PART_CALL: &[&str] = &[TURN_CALL[0], TURN_CALL[1], TURN_CALL[2], TURN_CALL[3], "--part", "1"];
pub(crate) const TURN_OUTCOME_CALL: &[&str] =
    &[TURN_CALL[0], TURN_CALL[1], TURN_CALL[2], TURN_CALL[3], "--part", "2", "--from", "2"];
pub(crate) const TURN_NEXT_CALL: &[&str] =
    &[TURN_CALL[0], TURN_CALL[1], TURN_CALL[2], TURN_CALL[3], "--part", "1", "--from", PART_OFFSET];
pub(crate) const WRONG_INBOX_GROUP: &[&str] = &[INBOX_CALL[0], "--kind", "questions", "--after", "011122"];

pub(crate) use temper_fixtures::tool_documents::CALL_RESULT_BLOCKS;
/// At the part bound there is no continuation; below it would not exercise equality.
pub(crate) const PART_SIZE: u32 = crate::limits::PART;
pub(crate) const NEEDS_NEXT_CALL: &[&str] = &[INBOX_CALL[0], "--after", "001122"];
pub(crate) use temper_fixtures::tool_documents::{inbox_page, inbox_rows};
pub(crate) fn inbox_answer(needs: u32, updates: u32, more: bool) -> crate::jig::Printed {
    let (mut root, call) = read_call(INBOX_CALL);
    root.serve(call, inbox_rows(c::InboxReadGroup::Needs, needs, false));
    root.serve(call, inbox_rows(c::InboxReadGroup::Updates, updates, more));
    root.deliver_subject(&inbox_watch(), c::Delivery::Inbox(Box::new(inbox_window(needs, updates, more))));
    root.answer(call).expect("inbox answered once")
}
/// A full needs page leaves no room for the single update; a smaller page fits.
pub(crate) const FULL_NEEDS: u32 = crate::limits::ROWS;
pub(crate) const UPDATES_START_CALL: &[&str] = &[INBOX_CALL[0], "--after", "01"];
pub(crate) const LIMITED_ACTIVITY_CALL: &[&str] =
    &[ACTIVITY_CALL[0], ACTIVITY_CALL[1], ACTIVITY_CALL[2], "--before", "1122", "--limit", ONE_ROW];
pub(crate) const LIMITED_TASK_CALL: &[&str] = &[TASK_CALL[0], TASK_CALL[1], TASK_CALL[2], "--activity", ONE_ROW];
pub(crate) use temper_fixtures::tool_documents::turn_call;
pub(crate) fn activity_words() -> c::ReadResult {
    documents::activity_words(LONG_WORDS)
}
pub(crate) const TURN_JSON_CALL: &[&str] = &[TURN_CALL[0], TURN_CALL[1], TURN_CALL[2], TURN_CALL[3], "--json"];

pub(crate) use temper_fixtures::tool_documents::provisional;
pub(crate) fn ended_page() -> c::ReadResult {
    documents::ended_page(task_line())
}
pub(crate) fn empty_ended_page(more: bool) -> c::ReadResult {
    c::ReadResult::Value(c::ReadValue::Tasks(Box::new(c::TaskPage {
        ended_mark: 0,
        live: List::with_capacity(0),
        live_after: None,
        ended: c::EndedGroup::Rows {
            rows: List::with_capacity(0),
            after: if more { Some(cursor()) } else { None },
            cut: more,
        },
    })))
}

/// A single request needs one queue entry; zero would lose its call attribution.
pub(crate) const SINGLE_READ: u32 = 1;
/// The task plus its activity need two entries; one would lose the second read.
pub(crate) const COMPOSITE_READS: u32 = 2;
/// One displayed row omits the older row in `LIMITED_ROWS`; zero is invalid argv.
const ONE_ROW: &str = "1";
pub(crate) const TASK_LABELS: &[(&str, u32)] =
    &[("chat", jig_client::shapes::CHAT), ("goal", jig_client::shapes::GOAL)];
pub(crate) fn extended<'a>(base: &[&'a str], extra: &[&'a str]) -> List<&'a str> {
    let mut argv = List::with_capacity(WORDS);
    for word in base {
        argv.push(*word).expect("base fixture argv");
    }
    for word in extra {
        argv.push(*word).expect("extended fixture argv");
    }
    argv
}

pub(crate) use temper_fixtures::tool_documents::maximally_escaped_json_text;
pub(crate) fn composite_tree() -> c::Tree {
    documents::composite_tree(goal(TASK, c::WaitsOn::Nothing))
}

/// Four nine-segment paths fill the source budget of a JSON result.
const DOCUMENT_RESOURCES: u32 = 4;
pub(crate) const RESULT_SOURCE_BYTES: u32 = 1_048_576;
pub(crate) fn document_at_result_source_bound() -> c::Task {
    use jig_client_protocol_wire as w;
    let client = crate::limits::client().client;
    let link = jig_client_protocol_link::Limits::new(client.domain, client.exchanges).expect("shipped link limits");
    let mut parts = jig_client_test_records::task_record();
    parts.instructions = Some(w::DocumentText { bytes: maximally_escaped_json_text(client.domain.text), cut: false });
    parts.resources = resource_pieces(&link, 0);
    let empty = parts;
    let payload = RESULT_SOURCE_BYTES
        .checked_sub(empty.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
        .expect("room after framing");
    let mut parts = empty;
    parts.resources = resource_pieces(&link, payload);
    let record = parts;
    assert_eq!(
        record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"),
        RESULT_SOURCE_BYTES,
        "whole encoded document at the result's source bound"
    );
    jig_client_protocol_link::translate::documents::task(record, &link).expect("document admitted by shipped limits")
}
fn resource_pieces(link: &jig_client_protocol_link::Limits, payload: u32) -> Box<[u8]> {
    use jig_client_protocol_wire as w;
    let mut rows = List::with_capacity(DOCUMENT_RESOURCES);
    let mut left = payload;
    let mut size = 0_u32;
    for _ in 0..DOCUMENT_RESOURCES {
        let mut path = List::with_capacity(link.client().segments);
        for _ in 0..link.client().segments {
            let bytes = left.min(link.client().text);
            path.push(maximally_escaped_json_text(bytes)).expect("bounded path");
            left = left.checked_sub(bytes).expect("within payload");
        }
        let key = w::PartKey::Path(w::PartKeyPath { value: path });
        let part = w::Part { connector: 4, kind: w::PartKind::Resource, key };
        let row = w::ResourceLine { part, kind: 1, taken: false, holder: None, writer: None, writer_lost: false };
        size = size
            .checked_add(4)
            .expect("piece prefix")
            .checked_add(row.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
            .expect("bounded pieces");
        rows.push(row).expect("bounded resources");
    }
    assert_eq!(left, 0, "paths contain the whole payload");
    let mut out = skein_lib::Writer::new(usize::try_from(size).expect("pieces fit"));
    for row in &rows {
        out.put(&row.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture").to_be_bytes())
            .expect("piece prefix");
        row.write(&jig_client_protocol_wire::CEILINGS, &mut out).expect("measured row");
    }
    out.finish()
}

pub(crate) use temper_fixtures::tool_documents::held_task;

/// The shared proposal identity used by the command fixtures.
pub(crate) const PROPOSAL_CALL: &[&str] = &["proposal", "show", "p73/7"];

pub(crate) fn answered_question() -> c::ReadResult {
    documents::answered_question(act_text(b""))
}

impl Harness {
    pub(crate) fn deliver_family(&mut self, call: u32, subject: &client::Watchable, record: client::Family) {
        let watch = self.watch_token(subject);
        self.serving = Some(call);
        self.client(client::Event::Up { up: client::Up::FamilyDelivered { watch, digest: [0; 32], record } });
        self.serving = None;
    }

    pub(super) fn empty_inbox_supplements(&mut self, call: u32) {
        use temper_client_protocol_wire::{
            self as wire,
            v1::{self as w, Record},
        };
        for _ in 0..=self.limits.tools.rows {
            let mut answer = None;
            for (token, subject) in &self.watches {
                let client::Watchable::Family { record, .. } = subject else { continue };
                if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
                    continue;
                }
                let Some(watching) = wire::decode_watching(&record.bytes, &w::CEILINGS) else { continue };
                let bytes = if watching.watch == w::Watch::Offers {
                    w::Offers { rows: List::with_capacity(0), cut: false }.encode(&w::CEILINGS).expect("empty offers")
                } else if let w::Watch::Decided(subject) = watching.watch {
                    wire::decisions(&w::Decisions {
                        project: subject.project,
                        rows: List::with_capacity(0),
                        asked: List::with_capacity(0),
                        cut: false,
                    })
                } else {
                    continue;
                };
                answer = Some((*token, client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes }));
                break;
            }
            let Some((watch, record)) = answer else { return };
            self.serving = Some(call);
            self.client(client::Event::Up { up: client::Up::FamilyDelivered { watch, digest: [0; 32], record } });
            self.serving = None;
        }
    }
}
