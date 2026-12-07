use super::fixtures as f;
use jig_client::{Ask, Event, Family, Up, Watchable, contract as c};
use skein_lib::{List, RequestKey};
use temper_client_protocol_wire::{
    self as wire,
    v1::{self as w, Record},
};

const CHAT_ROW: u32 = 1;
const ORDINARY_ROW: u32 = 2;
const OVERTURNED_ROW: u32 = 3;
const ASKED_ROW: u32 = 4;
const QUESTION: u64 = 17;
const GOAL: u64 = 53;
const HEAD: &[u8] = b"0123456789abcdef0123456789abcdef01234567";
const QUESTION_WORDS: &[u8] = b"Use a socket?";
const TOOK: &[u8] = b"Use a socket";
const ORDINARY_WORDS: &[u8] = b"I overturn your decision. Use a socket? You took Use a socket. Cancel task 53 if it is still live; its findings come back to you, and their next repair asks me.";
const CHAT_WORDS: &[u8] = b"I overturn your decision. Use a socket? You took Use a socket. Ask me again with message, as a question, and wait for my answer.";
const LIST: &[&str] = &["decided", "list", "--project", "shop"];
const OVERTURN_CHAT: &[&str] = &["decided", "overturn", "--project", "1", "1"];
const OVERTURN_ORDINARY: &[&str] = &["decided", "overturn", "--project", "shop", "2"];
const RETRY_NAME: &str = "new-direction";
pub(super) const KEYED: &[&str] = &["decided", "overturn", "--project", "1", "1", "--key", RETRY_NAME];

fn subject() -> Watchable {
    Watchable::Family {
        scope: c::Scope::Project(f::PROJECT),
        window: c::Window { rows: 0, after: None },
        record: Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: wire::watching(&w::Watching { watch: w::Watch::Decided(w::DecidedSubject { project: f::PROJECT }) }),
        },
    }
}

fn head() -> w::Answered {
    w::Answered { asker: f::OTHER_TASK, question: QUESTION, head: Some(HEAD.into()) }
}

fn reach(class: w::ReachClass) -> w::Reach {
    w::Reach {
        kind: w::ReachKind::Implementation,
        class,
        reason: w::ReachReason::Kind,
        under: 0,
        sets: 0,
        matched: 0,
        dial: w::ReachDial::AsSet,
        words: Box::default(),
    }
}

fn row(number: u32) -> w::Decision {
    w::Decision {
        number,
        task: f::TASK,
        at: f::DECIDED_AT.as_nanos(),
        question: QUESTION_WORDS.into(),
        took: TOOK.into(),
        why: b"fewer parts".as_slice().into(),
        overturned: false,
        reach: reach(w::ReachClass::Decide),
        facts: None,
        goal: Some(GOAL),
        goal_title: None,
        answered: None,
    }
}

fn document() -> w::Decisions {
    let mut chat = row(CHAT_ROW);
    chat.reach.dial = w::ReachDial::HandsOff;
    chat.answered = Some(head());
    chat.goal = None;
    chat.facts = Some(w::DecidedTask {
        title: b"The chat".as_slice().into(),
        milestone: None,
        ended: Some(w::DecidedEnd { at: f::DECIDED_AT.as_nanos(), done: true }),
    });
    let mut overturned = row(OVERTURNED_ROW);
    overturned.overturned = true;
    w::Decisions {
        project: f::PROJECT,
        rows: List::from_boxed(Box::new([chat, row(ORDINARY_ROW), overturned])),
        asked: List::from_boxed(Box::new([w::Asked {
            number: ASKED_ROW,
            task: f::TASK,
            at: f::DECIDED_AT.as_nanos(),
            reach: w::Reach { dial: w::ReachDial::HandsOn, ..reach(w::ReachClass::Ask) },
            answered: Some(head()),
        }])),
        cut: true,
    }
}

fn deliver(root: &mut f::Harness, call: u32, document: &w::Decisions) {
    let watch = root.watch_token(&subject());
    let previous = root.serving.replace(call);
    root.client(Event::Up {
        up: Up::FamilyDelivered {
            watch,
            digest: [0; 32],
            record: Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: document.encode(&w::CEILINGS).unwrap(),
            },
        },
    });
    root.serving = previous;
}

fn listed(flags: &[&str]) -> crate::jig::Printed {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit(f::extended(LIST, flags).as_slice());
    deliver(&mut root, call, &document());
    root.answer(call).expect("decided list printed")
}

#[test]
fn decided_list_marks_chat_answers_but_prints_no_choice_for_asks() {
    let answer = listed(&[]);
    assert_eq!(answer.status, 0);
    assert_eq!(answer.stdout.as_ref(), "row 1, task 41, 1970-01-01T14:02Z: Use a socket? · took: Use a socket\n  from your chat: task 42's question 17, at 0123456789ab\nrow 2, task 41, 1970-01-01T14:02Z: Use a socket? · took: Use a socket\nrow 3, task 41, 1970-01-01T14:02Z: Use a socket? · took: Use a socket · overturned\nrow 4, task 41, 1970-01-01T14:02Z: ask: implementation\nmore rows not shown\n".as_bytes());
}

#[test]
fn decided_list_json_keeps_the_forge_record_fields() {
    let answer = listed(f::JSON_FLAG);
    assert_eq!(answer.status, 0);
    let printed: serde_json::Value = serde_json::from_slice(&answer.stdout).expect("decisions JSON");
    let expected: serde_json::Value = serde_json::from_str(concat!(
        r#"{"project":1,"cut":true,"rows":[{"number":1,"task":41,"at":50520000000000,"reach":{ "kind":"implementation","class":"decide","reason":"kind","under":0,"sets":0,"matched":0,"dial":"hands-off"},"answered":{"asker":42,"question":17,"head":"0123456789abcdef0123456789abcdef01234567"},"question":"Use a socket?","took":"Use a socket","why":"fewer parts","overturned":false,"facts":{"title":"The chat","milestone":null,"ended":{"at":50520000000000,"done":true}},"goal":null},"#,
        r#"{"number":2,"task":41,"at":50520000000000,"reach":{"kind":"implementation","class":"decide","reason":"kind","under":0,"sets":0,"matched":0,"dial":"as-set"},"answered":null,"question":"Use a socket?","took":"Use a socket","why":"fewer parts","overturned":false,"facts":null,"goal":53},"#,
        r#"{"number":3,"task":41,"at":50520000000000,"reach":{"kind":"implementation","class":"decide","reason":"kind","under":0,"sets":0,"matched":0,"dial":"as-set"},"answered":null,"question":"Use a socket?","took":"Use a socket","why":"fewer parts","overturned":true,"facts":null,"goal":53}],"#,
        r#""asked":[{"number":4,"task":41,"at":50520000000000,"reach":{"kind":"implementation","class":"ask","reason":"kind","under":0,"sets":0,"matched":0,"dial":"hands-on"},"answered":{"asker":42,"question":17,"head":"0123456789abcdef0123456789abcdef01234567"}}]}"#,
    )).expect("fixture JSON");
    assert_eq!(printed, expected);
}

#[test]
fn decided_list_refuses_an_unknown_project_name() {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit(&["decided", "list", "--project", "missing"]);
    let answer = root.answer(call).expect("unknown project answered");
    assert_eq!(answer.status, 1);
    assert_eq!(answer.stderr.as_ref(), b"unknown project\n");
}

fn staged(root: &mut f::Harness, argv: &[&str]) -> u32 {
    let call = root.submit(argv);
    deliver(root, call, &document());
    call
}

fn prepared(root: &mut f::Harness, argv: &[&str], task: u64) -> u32 {
    let call = staged(root, argv);
    root.serve(call, f::task_result(f::goal(task, c::WaitsOn::Nothing)));
    call
}

fn sent_message(root: &mut f::Harness, call: u32, task: u64) {
    root.done(call, c::Outcome::Document(c::DocumentOutcome::Said { task, message: QUESTION }));
}

#[test]
fn overturn_tells_the_asker_of_an_ended_chat() {
    let mut root = f::signed_in(f::PARTY);
    let call = staged(&mut root, OVERTURN_CHAT);
    assert_eq!(root.reads[&call].1, c::Read::Task { task: f::OTHER_TASK });
    root.serve(call, f::task_result(f::goal(f::OTHER_TASK, c::WaitsOn::Nothing)));
    let Ask::Family { scope, record } = root.adoption_bytes(call) else { panic!("the overturn comes first") };
    assert_eq!(*scope, c::Scope::Project(f::PROJECT));
    assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
    assert_eq!(
        wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request,
        w::Request::Overturn(w::Overturn { project: f::PROJECT, number: CHAT_ROW })
    );
    assert!(root.answer(call).is_none());
    root.adoption_answer(call, w::Outcome::Overturned);
    assert_eq!(
        f::act_ask(&root, call),
        &c::Ask::Message {
            project: f::PROJECT,
            task: f::OTHER_TASK,
            words: c::Text::new(CHAT_WORDS.into(), f::LONG_WORDS).unwrap(),
        }
    );
    sent_message(&mut root, call, f::OTHER_TASK);
    let answer = root.answer(call).expect("overturn printed");
    assert_eq!(answer.status, 0);
    assert_eq!(answer.stdout.as_ref(), b"overturned: row 1, told task 42\n");
}

#[test]
fn overturn_tells_the_live_chat() {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit(OVERTURN_CHAT);
    let mut live = document();
    live.rows.get_mut(0).unwrap().facts.as_mut().unwrap().ended = None;
    deliver(&mut root, call, &live);
    assert_eq!(root.reads[&call].1, c::Read::Task { task: f::TASK });
    root.serve(call, f::task_result(f::goal(f::TASK, c::WaitsOn::Nothing)));
    root.adoption_answer(call, w::Outcome::Overturned);
    assert_eq!(f::act_ask(&root, call), &c::Ask::Message {
        project: f::PROJECT,
        task: f::TASK,
        words: c::Text::new(b"I overturn your decision. Use a socket? You took Use a socket. Tell task 42, which asked it as question 17, in your own words.".as_slice().into(), f::LONG_WORDS).unwrap(),
    });
    sent_message(&mut root, call, f::TASK);
    assert_eq!(root.answer(call).unwrap().stdout.as_ref(), b"overturned: row 1, told task 41\n");
}

#[test]
fn overturn_tells_an_ordinary_decision_task() {
    let mut root = f::signed_in(f::PARTY);
    let argv = f::extended(OVERTURN_ORDINARY, f::JSON_FLAG);
    let call = prepared(&mut root, argv.as_slice(), f::TASK);
    root.adoption_answer(call, w::Outcome::Overturned);
    assert_eq!(
        f::act_ask(&root, call),
        &c::Ask::Message {
            project: f::PROJECT,
            task: f::TASK,
            words: c::Text::new(ORDINARY_WORDS.into(), f::LONG_WORDS).unwrap(),
        }
    );
    sent_message(&mut root, call, f::TASK);
    let answer = root.answer(call).expect("overturn JSON printed");
    assert_eq!(answer.status, 0);
    assert_eq!(answer.stdout.as_ref(), br#"{"number":2,"task":41}"#);
}

#[test]
fn overturn_refuses_missing_asked_and_overturned_rows_before_any_send() {
    let mut root = f::signed_in(f::PARTY);
    for (number, words) in [
        ("5", "row 5 is not in your Decided for you\n"),
        ("4", "row 4 was asked, not decided\n"),
        ("3", "row 3 is overturned already\n"),
    ] {
        let call = staged(&mut root, &["decided", "overturn", "--project", "1", number]);
        let answer = root.answer(call).expect("row refused before reading its target");
        assert_eq!(answer.status, 2);
        assert_eq!(answer.stderr.as_ref(), words.as_bytes());
        assert!(!root.reads.contains_key(&call));
        assert!(root.nothing_sent());
    }
}

#[test]
fn overturn_refuses_an_ended_asker_before_any_send() {
    let mut root = f::signed_in(f::PARTY);
    for &phase in f::ENDED_PHASES {
        let call = staged(&mut root, OVERTURN_CHAT);
        let mut target = f::ended_task(phase);
        target.chip.task = f::OTHER_TASK;
        root.serve(call, f::task_result(target));
        let answer = root.answer(call).expect("ended target refused");
        assert_eq!(answer.status, 2);
        assert_eq!(answer.stderr.as_ref(), b"task 42 has ended; a new goal can undo it\n");
        assert!(root.nothing_sent());
    }
}

#[test]
fn overturn_does_not_send_a_message_after_forge_refusal() {
    for (reason, words) in [(w::OverturnRefusal::Unknown, "unknown\n"), (w::OverturnRefusal::Already, "overturned\n")] {
        let mut root = f::signed_in(f::PARTY);
        let call = prepared(&mut root, OVERTURN_CHAT, f::OTHER_TASK);
        let name = root.sent_name(call);
        root.adoption_answer(call, w::Outcome::OverturnRefused(w::OverturnRefused { reason }));
        let answer = root.answer(call).expect("forge refusal printed");
        assert_eq!(answer.status, 2);
        assert_eq!(answer.stderr.as_ref(), words.as_bytes());
        assert_eq!(root.sent_name(call), name);
    }
}

#[test]
fn overturn_reports_the_row_stays_marked_after_message_refusal() {
    let mut root = f::signed_in(f::PARTY);
    let call = prepared(&mut root, OVERTURN_CHAT, f::OTHER_TASK);
    root.adoption_answer(call, w::Outcome::Overturned);
    root.answered(call, c::Answer::Refused { refusal: c::Refusal::NotOffered, at: None });
    let answer = root.answer(call).expect("message refusal printed");
    assert_eq!(answer.status, 2);
    assert_eq!(answer.stderr.as_ref(), b"overturned: row 1; task 42 was not told: This act is not offered\n");
}

fn named_requests(seed: u64) -> [(RequestKey, Ask); 2] {
    let mut root = f::started_with(List::with_capacity(f::EMPTY), seed, false);
    root.deliver(c::Delivery::Me(Box::new(f::me(f::PARTY))));
    let call = prepared(&mut root, KEYED, f::OTHER_TASK);
    let first = (root.sent_name(call).expect("overturn name"), root.adoption_bytes(call).clone());
    root.adoption_answer(call, w::Outcome::Overturned);
    let second = (root.sent_name(call).expect("message name"), root.adoption_bytes(call).clone());
    sent_message(&mut root, call, f::OTHER_TASK);
    [first, second]
}

#[test]
fn overturn_reuses_both_request_names_across_a_same_key_retry() {
    let first = named_requests(f::SEED);
    let retry = named_requests(f::OTHER_SEED);
    assert_eq!(first, retry);
    assert_eq!(first[0].0, f::named(RETRY_NAME));
    assert_ne!(first[1].0, first[0].0);
}
