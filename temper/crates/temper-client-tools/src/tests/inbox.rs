//! The owner inbox joins only the displayed questions and unattended offers.
use super::fixtures as f;
use jig_client::{Family, Watchable, contract as c};
use skein_lib::{List, Wall, bytes::find};
use temper_client_protocol_wire::{
    self as wire,
    v1::{self as w, Record},
};

const CHAT: u64 = 41;
const ATTENDED: u64 = 44;
const OTHER_CHAT: u64 = 45;
const ASKER: u64 = 812;
const QUESTION: u64 = 4;
const PROJECT: u32 = 2;

fn record(bytes: Box<[u8]>) -> Family {
    Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes }
}

fn subject(scope: c::Scope, watch: w::Watch) -> Watchable {
    Watchable::Family {
        scope,
        window: c::Window { rows: 0, after: None },
        record: record(wire::watching(&w::Watching { watch })),
    }
}

fn offers_subject() -> Watchable {
    subject(c::Scope::Own, w::Watch::Offers)
}

fn decided_subject(project: u32) -> Watchable {
    subject(c::Scope::Project(project), w::Watch::Decided(w::DecidedSubject { project }))
}

fn offer(chat: u64, number: u32, title: &[u8], attended: bool) -> w::StandingOfferRow {
    w::StandingOfferRow {
        chat,
        number,
        way: Some(b"hand-it-over".as_slice().into()),
        title: title.into(),
        prompt: Some(b"Start the work?".as_slice().into()),
        attended,
    }
}

fn offer_record(rows: List<w::StandingOfferRow>, cut: bool) -> Family {
    record(w::Offers { rows, cut }.encode(&w::CEILINGS).expect("bounded offers"))
}

fn asked(number: u32, task: u64, asker: u64, question: u64, suggestion: Option<w::Suggestion>) -> w::Asked {
    w::Asked {
        number,
        task,
        at: 0,
        reach: w::Reach {
            kind: w::ReachKind::Implementation,
            class: w::ReachClass::Ask,
            reason: w::ReachReason::Kind,
            under: 0,
            sets: 0,
            matched: 0,
            dial: w::ReachDial::AsSet,
            words: Box::default(),
        },
        answered: Some(w::Answered { asker, question, head: None }),
        suggestion,
    }
}

fn suggestion(why: &[u8]) -> w::Suggestion {
    w::Suggestion {
        options: List::from_boxed(Box::new([b"yes".as_slice().into(), b"no".as_slice().into()])),
        took: 1,
        why: why.into(),
    }
}

fn decisions(project: u32, asked: List<w::Asked>) -> Family {
    record(wire::decisions(&w::Decisions { project, rows: List::with_capacity(0), asked, cut: false }))
}

fn entry(project: u32, task: u64, message: u64) -> c::InboxEntry {
    super::documents::entry(c::ObjectKey::Question { task, message }, project, message, Wall::EPOCH, None)
}

fn first_page(root: &mut f::Harness, call: u32, rows: List<c::InboxEntry>) {
    let mut watch = f::inbox_window(0, 1, false);
    watch.cached_needs = rows.len();
    watch.needs = rows.clone();
    let page = c::InboxPage { rows, after: None, before: None, cut: false, selection: None };
    root.serve(call, c::ReadResult::Value(c::ReadValue::Inbox(Box::new(page))));
    root.serve(call, f::inbox_rows(c::InboxReadGroup::Updates, 1, false));
    for row in &watch.needs {
        let c::InboxObject::Question { message } = row.object else { panic!("a question need") };
        let task = row.task.number();
        assert_eq!(root.reads[&call].1, c::Read::Question { task, message });
        let mut chip = f::waiting_goal().chip;
        chip.task = task;
        let words = c::Text::new(b"Read on the replica?".as_slice().into(), 64).expect("question words");
        root.serve(
            call,
            c::ReadResult::Value(c::ReadValue::Question(Box::new(c::Question {
                task: chip,
                message,
                from: Some(c::Requester::Task(task)),
                words: c::DocumentText::complete(words),
                since: Wall::EPOCH,
                acts: List::with_capacity(0),
                ending: None,
            }))),
        );
    }
    root.deliver_subject(&f::inbox_watch(), c::Delivery::Inbox(Box::new(watch)));
}

#[test]
fn inbox_joins_chat_suggestions_and_unattended_offers_before_updates() {
    for json in [false, true] {
        let mut root = f::signed_in(f::PARTY);
        let args = f::extended(f::INBOX_CALL, if json { &["--json"] } else { &[] });
        let call = root.submit(args.as_slice());
        first_page(
            &mut root,
            call,
            List::from_boxed(Box::new([
                entry(PROJECT, ASKER, QUESTION),
                entry(PROJECT, ASKER, QUESTION + 1),
                entry(PROJECT + 1, ASKER + 1, QUESTION),
            ])),
        );
        assert!(!root.answers.contains_key(&call));
        root.deliver_family(
            call,
            &offers_subject(),
            offer_record(
                List::from_boxed(Box::new([
                    offer(CHAT, 3, b"Leader reads", false),
                    offer(ATTENDED, 1, b"Attended offer", true),
                ])),
                true,
            ),
        );
        root.deliver_family(
            call,
            &decided_subject(PROJECT),
            decisions(
                PROJECT,
                List::from_boxed(Box::new([
                    // Neither half of the identity is enough; the project must match too.
                    asked(5, ATTENDED, ASKER + 1, QUESTION, Some(suggestion(b"different asker"))),
                    asked(6, ATTENDED, ASKER, QUESTION + 2, Some(suggestion(b"different message"))),
                    asked(7, CHAT, ASKER, QUESTION, Some(suggestion(b"keep reads on the leader"))),
                    asked(8, CHAT, ASKER, QUESTION + 1, None),
                ])),
            ),
        );
        root.deliver_family(call, &decided_subject(PROJECT + 1), decisions(PROJECT + 1, List::with_capacity(0)));
        let Some(answer) = root.answers.remove(&call) else {
            panic!("one decided watch per project, not per question")
        };
        assert_eq!(answer.status, 0);
        assert!(answer.stderr.is_empty());
        if json {
            assert!(f::has(
                &answer,
                b"\"suggestion\":{\"chat\":41,\"took\":\"no\",\"why\":\"keep reads on the leader\"}"
            ));
            assert!(f::has(&answer, b"\"suggestion\":null"));
            assert!(f::has(&answer, b"\"offers\":[{\"chat\":41,\"number\":3,\"way\":\"hand-it-over\",\"title\":\"Leader reads\",\"prompt\":\"Start the work?\",\"attended\":false}]"));
        } else {
            assert!(f::has(&answer, b"Read on the replica?\nanswer: temper ctl DIR task answer 812 4 TEXT\n  chat 41 suggests: no (keep reads on the leader)\n"));
            let offers_at = find(&answer.stdout, b"standing offers:\nchat 41, offer 3, way: hand-it-over, attended: no: Leader reads\nStart the work?\n  accept: temper ctl task accept 41 3 --budget AMOUNT\nmore offers: temper ctl offer list\n").expect("offers and cut hint");
            let update_at = find(&answer.stdout, b"result").expect("update");
            assert!(offers_at < update_at);
        }
        assert!(!f::has(&answer, b"Attended offer"));
        assert!(!f::has(&answer, b"different"));
        assert!(root.closed.as_slice().contains(&offers_subject()));
        assert!(root.closed.as_slice().contains(&decided_subject(PROJECT)));
        assert!(root.closed.as_slice().contains(&decided_subject(PROJECT + 1)));
        assert!(root.watches.is_empty());
        assert!(root.sends.is_empty());
    }
}

#[test]
fn inbox_offers_only_uses_the_project_and_exact_chat_filters() {
    for root_only in [false, true] {
        let mut root = f::signed_in(f::PARTY);
        let args = f::extended(
            &["inbox", "--kind", "offers", "--project", "shop"],
            if root_only { &["--root", "41"] } else { &[] },
        );
        let call = root.submit(args.as_slice());
        assert!(root.reads.is_empty(), "offers only reads no jig inbox page");
        root.deliver_family(
            call,
            &offers_subject(),
            offer_record(
                List::from_boxed(Box::new([
                    offer(CHAT, 4, b"Offer four", false),
                    offer(ATTENDED, 1, b"Attended offer", true),
                    offer(OTHER_CHAT, 1, b"Elsewhere", false),
                    offer(CHAT, 3, b"Offer three", false),
                ])),
                false,
            ),
        );
        assert_eq!(root.reads[&call].1, c::Read::Task { task: CHAT });
        root.serve(call, f::task_result(f::waiting_goal()));
        if !root_only {
            assert_eq!(root.reads[&call].1, c::Read::Task { task: OTHER_CHAT });
            let mut other = f::waiting_goal();
            other.chip.task = OTHER_CHAT;
            other.project = PROJECT;
            root.serve(call, f::task_result(other));
        }
        let answer = root.answers.remove(&call).expect("offers only printed after one read per candidate chat");
        assert_eq!(answer.status, 0);
        assert!(answer.stderr.is_empty());
        assert_eq!(answer.stdout.as_ref(), b"standing offers:\nchat 41, offer 4, way: hand-it-over, attended: no: Offer four\nStart the work?\n  accept: temper ctl task accept 41 4 --budget AMOUNT\nchat 41, offer 3, way: hand-it-over, attended: no: Offer three\nStart the work?\n  accept: temper ctl task accept 41 3 --budget AMOUNT\n");
        assert!(root.watches.is_empty());
    }
}

#[test]
fn inbox_omits_offers_on_continuations_and_other_kinds() {
    for (flags, group) in [
        (&["--after", "01"][..], Some(c::InboxReadGroup::Updates)),
        (&["--kind", "questions"][..], Some(c::InboxReadGroup::Needs)),
        (&["--kind", "offers", "--after", "01"][..], None),
    ] {
        let mut root = f::signed_in(f::PARTY);
        let args = f::extended(f::INBOX_CALL, flags);
        let call = root.submit(args.as_slice());
        if let Some(group) = group {
            root.serve(call, f::inbox_rows(group, 0, false));
        }
        let answer = root.answers.remove(&call).expect("no offer watch necessary");
        assert_eq!(answer.status, 0);
        assert!(!f::has(&answer, b"standing offers:"));
        assert!(root.watches.is_empty());
        assert!(!root.closed.as_slice().contains(&offers_subject()));
    }
}

#[test]
fn inbox_reports_failed_supplements_without_losing_its_base_answer() {
    for json in [false, true] {
        let args = f::extended(f::INBOX_CALL, if json { &["--json"] } else { &[] });
        let mut plain = f::signed_in(f::PARTY);
        let plain_call = plain.submit(args.as_slice());
        first_page(&mut plain, plain_call, List::from_boxed(Box::new([entry(PROJECT, ASKER, QUESTION)])));
        let plain = plain.answer(plain_call).expect("plain inbox");
        assert_eq!(plain.status, 0);
        assert!(plain.stderr.is_empty());

        let mut root = f::signed_in(f::PARTY);
        let call = root.submit(args.as_slice());
        first_page(&mut root, call, List::from_boxed(Box::new([entry(PROJECT, ASKER, QUESTION)])));
        root.end(call, &offers_subject(), c::WatchEnd::NotAllowed);
        root.deliver_family(call, &decided_subject(PROJECT), decisions(PROJECT + 1, List::with_capacity(0)));
        let answer = root.answers.remove(&call).expect("refused and wrong-project supplements are optional");
        assert_eq!(answer.status, plain.status);
        assert_eq!(answer.stdout, plain.stdout);
        assert!(find(&answer.stderr, b"could not read offers").is_some());
        assert!(find(&answer.stderr, b"could not read decided for project 2").is_some());
        assert!(root.watches.is_empty());
    }
}
