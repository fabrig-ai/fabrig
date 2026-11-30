//! Kept tabs on Home and Work (temper/docs/design/client/pages/work.md, 1, Shown again).
use super::*;
use jig_client_test_records as records;
use skein_ui_web::hidden::Report::{Hidden, Shown};
use temper_client_protocol_wire::{self as wire, v1 as f};
use temper_client_view_kit::{main_text, node_text};

const GOAL: u64 = 7;
const QUESTION: u64 = 23;
const BEFORE: &[u8] = b"Pack the first box";
const AFTER: &[u8] = b"Label the first box";
const NEED: &[u8] = b"Which label should we use?";

#[test]
fn hidden_home_draws_the_changed_goal_and_new_question_once_when_shown() {
    hidden_project(b"/projects/7", |tree, shown| {
        assert_eq!(contains(&main_text(tree), NEED), shown, "Home shows the new question after drawing");
    });
}

#[test]
fn hidden_work_draws_the_changed_goal_and_its_needs_state_once_when_shown() {
    hidden_project(b"/projects/7/work", |tree, shown| {
        let title = if shown { AFTER } else { BEFORE };
        let card = tree
            .nodes()
            .iter()
            .enumerate()
            .filter(|(_, node)| node.styles.as_slice().contains(&view::look::WORK_CARD))
            .map(|(index, _)| node_text(tree, index))
            .find(|text| contains(text, title))
            .expect("the goal's Work card");
        assert_eq!(contains(&card, b"Waits on you: one question."), shown, "Work shows the new wait after drawing");
    });
}

fn hidden_project(path: &[u8], assert_need: impl Fn(&skein_ui::Tree, bool)) {
    let (mut host, goal, inbox) = opened_project(path);
    let before = host.tree().nodes().to_vec();
    let main = main_text(host.tree());
    assert!(contains(&main, BEFORE) && !contains(&main, AFTER));
    assert_need(host.tree(), false);
    let goals = host.root.pages().goals().expect("page has goals");
    assert!(goals.needs_known() && !goals.needs_person(GOAL));
    assert!(host.draws_turn(), "the open page is shown");
    assert!(!host.needs_draw(), "its first drawing is current");

    quiet(&mut host, Report::Visibility(Hidden));
    assert!(!host.draws_turn(), "the turn taking Hidden does not draw");
    assert_eq!(host.tree().nodes(), before);

    quiet(&mut host, jig_delivery(goal, &tasks(Some(AFTER)), 2));
    let goals = host.root.pages().goals().expect("page has goals");
    let live = goals.live(host.root.client()).expect("live goal watch");
    assert!(matches!(live.rows.as_slice(), [row] if row.chip.title.bytes() == AFTER), "the goal update was taken");
    assert!(!host.draws_turn(), "a goal delivery does not draw while hidden");
    assert_eq!(host.tree().nodes(), before);

    quiet(&mut host, jig_delivery(inbox, &needs(true), 2));
    assert!(host.root.pages().goals().expect("page has goals").needs_person(GOAL), "the new need was taken");
    assert!(!host.draws_turn(), "a need delivery does not draw while hidden");
    assert_eq!(host.tree().nodes(), before);

    quiet(&mut host, Report::Visibility(Shown));
    assert!(host.draws_turn(), "Shown draws in this turn");
    assert!(!build(&mut host).is_empty(), "the one drawing patches the tree");
    assert!(!host.needs_draw(), "the drawing caught up in one build");
    let main = main_text(host.tree());
    assert!(contains(&main, AFTER) && !contains(&main, BEFORE));
    assert_need(host.tree(), true);
}

fn contains(text: &[u8], words: &[u8]) -> bool {
    skein_lib::bytes::find(text, words).is_some()
}

fn quiet(host: &mut Host, report: Report) {
    let duties = host.report(report);
    assert!(duties.asked.is_empty(), "no transport duty on the kept stream: {duties:?}");
}

fn opened_project(path: &[u8]) -> (Host, u64, u64) {
    let bounds = limits::client_for(true);
    let hello = playground_hello(&bounds.client.domain);
    let mut host = Host::new(bounds, 11, Time::ZERO, Wall::EPOCH, 0, view::sign_in::Ways::NONE);
    host.start(path, Vec::new(), None);
    let start = host.report(Report::Start);
    assert!(matches!(start.asked.as_slice(), [Asked::OpenStream { .. }]));
    quiet(&mut host, Report::Heard(Heard::StreamOpened));
    let mut pieces = hello.chunks(usize::try_from(limits::PIECE).expect("stream chunk size"));
    let last = pieces.next_back().expect("hello has bytes");
    for bytes in pieces {
        quiet(&mut host, Report::Heard(Heard::Piece { bytes: bytes.into() }));
    }
    let opened = host.report(Report::Heard(Heard::Piece { bytes: last.into() }));
    let (id, batch) = opened
        .asked
        .iter()
        .find_map(|asked| {
            let Asked::Exchange { id, call, .. } = asked else { return None };
            (call.path.as_ref() == b"/jig/v1/batch")
                .then(|| (*id, w::Batch::decode(&w::CEILINGS, &mut Reader::new(&call.body)).expect("startup batch")))
        })
        .expect("the hello sends the page's startup batch");
    let (goal, inbox) = answer_startup(&mut host, id, batch);
    assert!(host.root.forge().playground_running());
    assert!(!build(&mut host).is_empty(), "draw the open page");
    (host, goal, inbox)
}

fn answer_startup(host: &mut Host, exchange: u32, batch: w::Batch) -> (u64, u64) {
    quiet(host, Report::Heard(Heard::Begun { exchange, status: 200 }));
    let mut goal = None;
    let mut inbox = None;
    let mut deliveries = Vec::new();
    for (place, member) in batch.members.into_boxed().into_iter().enumerate() {
        let reply = match member {
            w::Member::Open(open) => {
                if let Some(report) = initial_document(open, &mut goal, &mut inbox) {
                    deliveries.push(report);
                }
                w::OpenAnswer::Admitted.encode(&w::CEILINGS)
            }
            w::Member::Read(read) => playground_read(read).encode(&w::CEILINGS),
            w::Member::Close(_) => panic!("fresh page opens its watches"),
        }
        .expect("startup batch reply");
        quiet(host, Report::Heard(batch_part(exchange, place, reply)));
    }
    quiet(host, Report::Heard(Heard::Done { exchange }));
    for delivery in deliveries {
        quiet(host, delivery);
    }
    (goal.expect("project goals watch"), inbox.expect("project needs watch"))
}

#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "the fixture supplies only watches needed for the drawing under test"
)]
fn initial_document(open: w::Open, goal: &mut Option<u64>, inbox: &mut Option<u64>) -> Option<Report> {
    let watch = open.watch;
    let subject = &open.subject.record;
    match &open.subject.owner {
        w::Owner::Jig => match w::Subject::decode(&w::CEILINGS, &mut Reader::new(subject)).expect("jig watch") {
            w::Subject::Tasks(tasks_subject) => {
                let is_goal = tasks_subject.query.project == Some(PLAYGROUND_PROJECT)
                    && tasks_subject.query.parts.iter().any(|part| part.kind == wire::GOAL_PART);
                if is_goal {
                    assert!(goal.replace(watch).is_none());
                }
                Some(jig_delivery(watch, &tasks(is_goal.then_some(BEFORE)), 1))
            }
            w::Subject::Inbox(subject) if subject.project == Some(PLAYGROUND_PROJECT) => {
                assert!(inbox.replace(watch).is_none());
                Some(jig_delivery(watch, &needs(false), 1))
            }
            _ => None,
        },
        w::Owner::Family(family) => {
            assert_eq!(family.number, wire::FORGE);
            let envelope = w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(subject)).expect("family scope");
            let subject = wire::decode_watching(&envelope.record, &f::CEILINGS).expect("forge watch");
            let record = match subject.watch {
                f::Watch::Changes(_) => wire::changes_panel(&f::ChangesPanel {
                    project: PLAYGROUND_PROJECT,
                    landing: b"main".as_slice().into(),
                    catching_up: None,
                    queues: List::with_capacity(0),
                    more: 0,
                    landed: List::with_capacity(0),
                    landed_more: 0,
                    landed_default: List::with_capacity(0),
                    landed_default_more: 0,
                    attending: List::with_capacity(0),
                    attending_more: 0,
                }),
                f::Watch::Drafts(_) => {
                    wire::drafts_panel(&f::DraftsPanel { project: PLAYGROUND_PROJECT, drafts: List::with_capacity(0) })
                }
                // Home waits for this answer before drawing a question from the project inbox.
                f::Watch::Decided(_) => wire::decisions(&f::Decisions {
                    project: PLAYGROUND_PROJECT,
                    rows: List::with_capacity(0),
                    asked: List::with_capacity(0),
                    cut: false,
                }),
                f::Watch::Dismissed => wire::dismissals(&f::Dismissals {
                    dismissed: List::from_boxed(Box::new([f::PersonFact::ToBegin(f::ToBegin {
                        project: PLAYGROUND_PROJECT,
                    })])),
                }),
                _ => return None,
            };
            Some(delivery(watch, w::Owned { record, ..open.subject }, 1))
        }
    }
}

fn tasks(title: Option<&[u8]>) -> w::DeliveryValue {
    let mut rows = Vec::new();
    if let Some(title) = title {
        let mut row = records::task_line_record_with_chip(playground_chip(GOAL, title));
        row.project = PLAYGROUND_PROJECT;
        row.label = jig_client::shapes::GOAL;
        row.tracked = Some(1);
        row.parts = List::from_boxed(Box::new([w::RowPart::Unknown]));
        wire_piece(&mut rows, &row.encode(&w::CEILINGS).expect("goal row"));
    }
    w::DeliveryValue::Tasks(w::Tasks { ended_mark: 0, rows: rows.into_boxed_slice(), more: false })
}

fn needs(added: bool) -> w::DeliveryValue {
    let mut rows = Vec::new();
    let mut selection = Vec::new();
    if added {
        let cursor = w::InboxCursor::Number(w::InboxCursorNumber { number: QUESTION });
        let row = w::InboxEntry {
            parts: List::from_boxed(Box::new([w::RowPart::Unknown])),
            card: Some(w::Card::Question(Box::new(w::Question {
                task: playground_chip(GOAL, AFTER),
                from: None,
                message: QUESTION,
                words: records::wire_text(NEED),
                since: 0,
                acts: Box::new([]),
                ending: None,
            }))),
            reply: None,
            task: w::TaskLink::Stored(w::TaskLinkStored { number: GOAL, status: None }),
            project: Some(PLAYGROUND_PROJECT),
            object: w::InboxObject::Question(w::InboxObjectQuestion { message: QUESTION }),
            activity: None,
            at: Some(0),
            bound: None,
            unread: None,
            cursor: cursor.clone(),
            projects: List::with_capacity(0),
        };
        wire_piece(&mut rows, &row.encode(&w::CEILINGS).expect("question row"));
        let row = w::InboxSelection { cursor, goals: List::from_boxed(Box::new([GOAL])) };
        wire_piece(&mut selection, &row.encode(&w::CEILINGS).expect("the question belongs to the goal"));
    }
    w::DeliveryValue::Inbox(w::Inbox {
        party: records::frame_record().party.number,
        needs: rows.into_boxed_slice(),
        updates: Box::new([]),
        next: None,
        cached_needs: u32::from(added),
        cached_updates: w::Count { value: 0, limited: false },
        results_seen: 0,
        updates_time_complete: true,
        selection: Some(selection.into_boxed_slice()),
    })
}

fn jig_delivery(watch: u64, value: &w::DeliveryValue, revision: u8) -> Report {
    delivery(watch, owned(value.encode(&w::CEILINGS).expect("watch document")), revision)
}

fn delivery(watch: u64, document: w::Owned, revision: u8) -> Report {
    let event = w::StreamEvent::Delivery(w::Delivery { watch, document, digest: [revision; 32] });
    Report::Heard(Heard::Piece { bytes: stream_bytes(&event) })
}
