//! Kept tabs on Home in either mode (temper/docs/design/client/pages/home.md, 1.1).
use super::*;
use jig_client_test_records as records;
use skein_lib::Duration;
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
    hidden_project(b"/playground-widget", false, |tree, shown| {
        let count = if shown { b"Needs you 1".as_slice() } else { b"Needs you".as_slice() };
        let links =
            tree.nodes().iter().filter(|node| node.role == skein_ui::Role::Link && node.name.as_deref() == Some(count));
        assert_eq!(links.count(), 1, "Home's rail counts the new question after drawing");
        assert!(!contains(&main_text(tree), NEED), "the question itself stays on Needs you");
    });
}

#[test]
fn hidden_dashboard_draws_the_changed_goal_and_its_needs_state_once_when_shown() {
    hidden_project(b"/playground-widget?view=dashboard", true, |tree, shown| {
        let title = if shown { AFTER } else { BEFORE };
        let row = tree
            .nodes()
            .iter()
            .enumerate()
            .filter(|(_, node)| node.styles.as_slice().contains(&view::look::FLIGHT_LINE))
            .map(|(index, _)| node_text(tree, index))
            .find(|text| contains(text, title))
            .expect("the goal's Dashboard line");
        assert_eq!(contains(&row, b"needs you"), shown, "Dashboard shows the new wait after drawing");
    });
}

#[test]
fn web_visibility_resumes_the_keyed_home_look_without_redrawing() {
    let (mut host, opened) = opened_project(b"/playground-widget", false);
    // Settle Home's last opening fact while the browser is hidden.
    quiet(&mut host, Report::Visibility(Hidden));
    quiet(&mut host, opened.forges);
    assert_eq!(root::pages::next_deadline(host.root.pages()), None);

    let entry = host.report(Report::Visibility(Shown));
    let entry_key = answer_look(&mut host, &entry, f::Outcome::Looked);
    build(&mut host);
    let before = host.tree().nodes().to_vec();
    let interval = Duration::from_secs(600);
    assert_eq!(root::pages::next_deadline(host.root.pages()), Some(Time::ZERO.saturating_add(interval)));

    for (second, outcome) in
        [(1, f::Outcome::Looked), (2, f::Outcome::ForgeRefused(f::ForgeRefused { reason: f::ForgeReason::HomeHeld }))]
    {
        let now = Time::ZERO.saturating_add(Duration::from_secs(second));
        host.clocks(now, Wall::EPOCH);
        quiet(&mut host, Report::Visibility(Hidden));
        assert_eq!(root::pages::next_deadline(host.root.pages()), None);
        let resumed = host.report(Report::Visibility(Shown));
        assert_eq!(root::pages::next_deadline(host.root.pages()), Some(now.saturating_add(interval)));
        assert_ne!(answer_look(&mut host, &resumed, outcome), entry_key);
        assert!(!host.needs_draw(), "looking again does not dirty the view");
        assert_eq!(build(&mut host), Vec::<Patch>::new());
        assert_eq!(host.tree().nodes(), before);
    }
}

#[track_caller]
fn answer_look(host: &mut Host, saving: &Duties, outcome: f::Outcome) -> [u8; 16] {
    assert!(matches!(saving.asked.as_slice(), [Asked::Save { .. }]), "one look to save");
    assert_eq!(saving.writes, 1, "one client write");
    assert_eq!(host.root.client().link().state, jig_client::Link::Live);
    let sent = host.report(Report::Carried { reports: Vec::new(), writes: saving.writes });
    let [Asked::Exchange { id, call, .. }] = sent.asked.as_slice() else { panic!("one keyed exchange: {sent:?}") };
    assert_eq!(call.path.as_ref(), b"/jig/v1/request");
    let keyed = w::Keyed::decode(&w::CEILINGS, &mut Reader::new(&call.body)).expect("keyed request");
    assert_eq!(keyed.owner, w::Owner::Family(w::Family { number: wire::FORGE }));
    let wrapped = w::FamilyRequest::decode(&w::CEILINGS, &mut Reader::new(&keyed.request)).expect("family request");
    let asked = wire::decode_requesting(&wrapped.record, &f::CEILINGS).expect("forge request");
    assert_eq!(asked.request, f::Request::Looked(f::Looked { project: PLAYGROUND_PROJECT, act: f::LookAct::Look }));
    let answer = w::KeyedAnswer::FinalAnswer(w::Owned {
        owner: keyed.owner,
        version: wire::CLIENT_VERSION,
        record: wire::answer(&f::Answer { outcome }),
    });
    let answered = host.report(Report::Heard(Heard::Answered {
        exchange: *id,
        status: 200,
        body: answer.encode(&w::CEILINGS).expect("look answer"),
        headers: Vec::new(),
    }));
    assert!(matches!(answered.asked.as_slice(), [Asked::Erase { .. }]));
    quiet(host, Report::Carried { reports: Vec::new(), writes: answered.writes });
    keyed.key
}

fn hidden_project(path: &[u8], dashboard: bool, assert_need: impl Fn(&skein_ui::Tree, bool)) {
    let (mut host, OpenedProject { goal, inbox, .. }) = opened_project(path, dashboard);
    let before = host.tree().nodes().to_vec();
    let main = main_text(host.tree());
    assert!(contains(&main, BEFORE) && !contains(&main, AFTER));
    assert_need(host.tree(), false);
    assert_project_row(&host, dashboard, BEFORE, false);
    assert!(host.draws_turn(), "the open page is shown");
    assert!(!host.needs_draw(), "its first drawing is current");

    quiet(&mut host, Report::Visibility(Hidden));
    assert!(!host.draws_turn(), "the turn taking Hidden does not draw");
    assert_eq!(host.tree().nodes(), before);

    quiet(&mut host, jig_delivery(goal, &tasks(Some(AFTER), dashboard), 2));
    assert_project_row(&host, dashboard, AFTER, false);
    assert!(!host.draws_turn(), "a goal delivery does not draw while hidden");
    assert_eq!(host.tree().nodes(), before);

    quiet(&mut host, jig_delivery(inbox, &needs(true), 2));
    assert_project_row(&host, dashboard, AFTER, true);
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

fn assert_project_row(host: &Host, dashboard: bool, title: &[u8], needed: bool) {
    if dashboard {
        use root::pages::work::{WorkState, flight};
        assert_eq!(host.root.pages().address(), &Address::Home { project: PLAYGROUND_PROJECT });
        let list = flight(&host.root, PLAYGROUND_PROJECT).expect("settled Dashboard flight");
        assert!(list.usable);
        let [row] = list.pieces.as_slice() else { panic!("one way root") };
        assert_eq!((row.task, row.title.as_ref(), row.state == WorkState::NeedsYou), (GOAL, title, needed));
    } else {
        let goals = host.root.pages().goals().expect("Home has goals");
        let live = goals.live(host.root.client()).expect("live goal list");
        assert!(matches!(live.as_slice(), [row] if row.chip.title.bytes() == title));
        assert!(goals.needs_known());
        assert_eq!(goals.needs_person(GOAL), needed);
    }
}

fn contains(text: &[u8], words: &[u8]) -> bool {
    skein_lib::bytes::find(text, words).is_some()
}

fn quiet(host: &mut Host, report: Report) {
    let duties = host.report(report);
    assert!(duties.asked.is_empty(), "no transport duty on the kept stream: {duties:?}");
}

struct OpenedProject {
    goal: u64,
    inbox: u64,
    forges: Report,
}

fn opened_project(path: &[u8], dashboard: bool) -> (Host, OpenedProject) {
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
    quiet(&mut host, Report::Carried { reports: Vec::new(), writes: opened.writes });
    let opened = answer_startup(&mut host, id, batch, dashboard);
    assert!(host.root.forge().playground_running());
    assert!(!build(&mut host).is_empty(), "draw the open page");
    (host, opened)
}

fn answer_startup(host: &mut Host, exchange: u32, batch: w::Batch, dashboard: bool) -> OpenedProject {
    quiet(host, Report::Heard(Heard::Begun { exchange, status: 200 }));
    let mut goal = None;
    let mut inbox = None;
    let mut forges = None;
    let mut deliveries = Vec::new();
    for (place, member) in batch.members.into_boxed().into_iter().enumerate() {
        let reply = match member {
            w::Member::Open(open) => {
                if let Some(report) = initial_document(open, dashboard, &mut goal, &mut inbox, &mut forges) {
                    deliveries.push(report);
                }
                w::OpenAnswer::Admitted.encode(&w::CEILINGS)
            }
            w::Member::Read(read) => project_read(read).encode(&w::CEILINGS),
            w::Member::Close(_) => panic!("fresh page opens its watches"),
        }
        .expect("startup batch reply");
        quiet(host, Report::Heard(batch_part(exchange, place, reply)));
    }
    quiet(host, Report::Heard(Heard::Done { exchange }));
    for delivery in deliveries {
        quiet(host, delivery);
    }
    OpenedProject {
        goal: goal.expect("Home’s work roots or goals watch"),
        inbox: inbox.expect("project needs watch"),
        forges: forges.expect("forges watch"),
    }
}

fn project_read(read: w::Owned) -> w::ReadAnswer {
    if read.owner == w::Owner::Jig
        && let w::Read::Tasks(_) = w::Read::decode(&w::CEILINGS, &mut Reader::new(&read.record)).expect("jig read")
    {
        let page = w::ReadValue::Tasks(w::TaskPage {
            live: Box::new([]),
            live_after: None,
            ended: w::EndedGroup::Rows(w::EndedRows { rows: Box::new([]), after: None, cut: false }),
            ended_mark: 0,
        });
        return w::ReadAnswer::Value(w::Owned { record: page.encode(&w::CEILINGS).expect("ended tasks"), ..read });
    }
    playground_read(read)
}

#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "the fixture supplies only watches needed for the drawing under test"
)]
fn initial_document(
    open: w::Open,
    dashboard: bool,
    goal: &mut Option<u64>,
    inbox: &mut Option<u64>,
    forges: &mut Option<Report>,
) -> Option<Report> {
    let watch = open.watch;
    let subject = &open.subject.record;
    match &open.subject.owner {
        w::Owner::Jig => match w::Subject::decode(&w::CEILINGS, &mut Reader::new(subject)).expect("jig watch") {
            w::Subject::Tasks(tasks_subject) => {
                let query = tasks_subject.query;
                let root = query.project == Some(PLAYGROUND_PROJECT) && query.work_roots;
                let listed = query.project == Some(PLAYGROUND_PROJECT)
                    && query.parts.iter().any(|part| part.kind == wire::GOAL_PART);
                if (dashboard && root) || (!dashboard && listed) {
                    assert!(goal.replace(watch).is_none());
                }
                Some(jig_delivery(watch, &tasks((root || listed).then_some(BEFORE), root), 1))
            }
            w::Subject::Inbox(subject) if subject.project == Some(PLAYGROUND_PROJECT) => {
                assert!(inbox.replace(watch).is_none());
                Some(jig_delivery(watch, &needs(false), 1))
            }
            w::Subject::Settings => Some(jig_delivery(
                watch,
                &w::DeliveryValue::Settings(w::SettingsDocument {
                    newest: 0,
                    settings: List::with_capacity(0),
                    held: List::with_capacity(0),
                    pending: List::with_capacity(0),
                }),
                1,
            )),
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
                    landed_signoffs: None,
                    attending: List::with_capacity(0),
                    attending_more: 0,
                }),
                // Home waits for this answer before drawing a question from the project inbox.
                f::Watch::Decided(_) => wire::decisions(&f::Decisions {
                    project: PLAYGROUND_PROJECT,
                    rows: List::with_capacity(0),
                    asked: List::with_capacity(0),
                    cut: false,
                }),
                f::Watch::Forges => {
                    let record = wire::forges(&f::Forges {
                        playground_revision: 0,
                        forges: List::with_capacity(0),
                        full: List::with_capacity(0),
                        linked: true,
                    });
                    *forges = Some(delivery(watch, w::Owned { record, ..open.subject }, 1));
                    return None;
                }
                f::Watch::Status(_) => wire::project_status(&status(PLAYGROUND_PROJECT)),
                f::Watch::Ways(subject) => {
                    assert_eq!(subject.project, PLAYGROUND_PROJECT);
                    let mut panel = if dashboard {
                        temper_fixtures::client_documents::offered_ways(subject.project, &[b"goal"])
                    } else {
                        temper_client_view_kit::home::starter_ways(false)
                    };
                    panel.project = subject.project;
                    wire::ways_panel(&panel)
                }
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

pub(super) fn status(project: u32) -> f::ProjectStatus {
    f::ProjectStatus {
        project,
        landed: 1,
        main: 1,
        last_landed: None,
        last_main: None,
        read: None,
        read_main: 0,
        writing: false,
        recent_main: List::with_capacity(0),
        writing_since: None,
        brief_deferred: false,
        brief: Some(f::StatusBrief {
            points: List::from_boxed(Box::new([b"The first box is ready to pack.".as_slice().into()])),
            purposes: List::from_boxed(Box::new([f::StatusPurpose {
                name: b"Get the boxes ready".as_slice().into(),
                pieces: List::from_boxed(Box::new([GOAL])),
            }])),
            at: 0,
            landed: 1,
            main: 1,
            tones: List::with_capacity(0),
        }),
        previous: None,
        seen: 0,
        seen_main: 0,
        queued: 0,
        red: false,
        branch: b"main".as_slice().into(),
        unpaid: false,
    }
}

fn tasks(title: Option<&[u8]>, root: bool) -> w::DeliveryValue {
    let mut rows = Vec::new();
    if let Some(title) = title {
        let mut row = records::task_line_record_with_chip(playground_chip(GOAL, title));
        row.project = PLAYGROUND_PROJECT;
        row.label = jig_client::shapes::GOAL;
        row.tracked = Some(1);
        row.parts = if root {
            row.work = GOAL;
            row.flags.conversation = false;
            row.recipes = Some(w::WorkRecipes {
                name: b"goal".as_slice().into(),
                shown: b"goal".as_slice().into(),
                source: b"fixture.way".as_slice().into(),
                revision: 1,
            });
            let work = w::RowPart::Value(w::Owned {
                owner: w::Owner::Family(w::Family { number: wire::FORGE }),
                version: wire::CLIENT_VERSION,
                record: f::Record::encode(
                    &f::WorkPart {
                        source_chat: None,
                        closing: f::GoalClosing::None,
                        attention: None,
                        live_tasks: None,
                        waiting_tasks: 0,
                        reds_owed: 0,
                    },
                    &f::CEILINGS,
                )
                .expect("Work part"),
            });
            List::from_boxed(Box::new([work, w::RowPart::Nothing]))
        } else {
            List::from_boxed(Box::new([w::RowPart::Unknown]))
        };
        wire_piece(&mut rows, &row.encode(&w::CEILINGS).expect("goal row"));
    }
    w::DeliveryValue::Tasks(w::Tasks { live_tail: None, ended_mark: 0, rows: rows.into_boxed_slice(), more: false })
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
