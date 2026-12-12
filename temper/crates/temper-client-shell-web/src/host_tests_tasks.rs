//! Tasks list, addressed detail, and native document scrolling at the shell's Page boundary.
use super::*;
use jig_client::{Down, UnlinkedRequest, Up, Watchable};
use skein_ui_web::page::Event as Native;

const PATH: &[u8] = b"/playground-widget/tasks?kind=alpha&state=running";
const NEXT: &[u8] = b"/playground-widget/tasks/20?kind=alpha&state=running";
const SELECTED: &[u8] = b"/playground-widget/tasks/19?kind=alpha&state=running";
const STATE_ONLY: &[u8] = b"/playground-widget/tasks?state=running";
const UNFILTERED: &[u8] = b"/playground-widget/tasks";
const ROW: &[u8] = b"Task 19, untitled";

fn deliver(host: &mut Host, watch: Token, value: c::Delivery) {
    host.client(jig_client::Event::Up { up: Up::Watched { watch, event: c::WatchEvent::Delivered(value) } });
}

fn window(host: &mut Host, watch: Token, rows: &[c::TaskLine]) {
    deliver(
        host,
        watch,
        c::Delivery::Tasks(Box::new(c::Tasks {
            live_tail: None,
            rows: List::from_boxed(rows.into()),
            more: false,
            ended_mark: 0,
        })),
    );
}

fn counts(host: &mut Host, watch: Token, idle: u32, stuck: u32) {
    deliver(
        host,
        watch,
        c::Delivery::Summary(c::ProjectSummary {
            names: List::from_boxed(Box::new([c::SummaryName { count: 1, name: b"alpha".as_slice().into(), mark: 1 }])),
            queued: 0,
            idle,
            waiting: 0,
            closing: 0,
            paused: 0,
            stuck,
        }),
    );
}

fn census_handles(host: &Host) -> (Token, Token) {
    let mut list = None;
    let mut summary = None;
    for request in &host.out {
        if let Request::Unlinked {
            request: UnlinkedRequest::Down { down: Down::Open { watch, subject: Watchable::Jig(subject), .. } },
        } = request
        {
            if let c::Subject::Tasks { query, .. } = subject
                && query.project == Some(PLAYGROUND_PROJECT)
                && query.label.is_none()
            {
                list = Some(*watch);
            }
            if let c::Subject::Summary { project: PLAYGROUND_PROJECT } = subject {
                summary = Some(*watch);
            }
        }
    }
    (list.expect("project census watch"), summary.expect("project summary watch"))
}

pub(super) fn tasks_host() -> Host {
    let mut host = fixture();
    let link =
        jig_client_protocol_link::Limits::new(host.env.limits.client.domain, limits::EXCHANGES).expect("link bounds");
    let me =
        jig_client_protocol_link::translate::documents::frame(playground_me(&host.env.limits.client.domain), &link)
            .unwrap();
    deliver(&mut host, Token::new(0), c::Delivery::Me(Box::new(me)));
    host.requests();
    host
}

fn agent_line() -> c::TaskLine {
    let mut row = temper_client_view_kit::chats::line();
    row.project = PLAYGROUND_PROJECT;
    row.label = 0;
    row.requester = c::Requester::Person(7);
    row.chip.task = 19;
    row.chip.title = temper_client_view_kit::goal::text(b"");
    row.chip.executor = c::ChipExecutor::Agent { charter: 1, scope: Some(b"alpha".as_slice().into()), kind: None };
    row.chip.phase = c::Phase::Running;
    row.chip.details.phase = c::ChipPhase::Active(c::RunStage::Running { attempt: 9 });
    row.chip.details.details.project = PLAYGROUND_PROJECT;
    row.chip.details.details.executor = c::Executor::Agent { charter: 1 };
    row
}

fn click(host: &mut Host, page: &mut Page<'_>, node: NodeId) -> Duties {
    let (node, act) = page.act(Native::Click { node, modifier: false }, &mut Vec::new()).expect("bound control");
    host.report(Report::Act { node, act })
}

fn styled(host: &Host, style: skein_ui::Style) -> &skein_ui::Node {
    host.tree().nodes().iter().find(|node| node.styles.as_slice().contains(&style)).expect("styled Tasks node")
}

fn detail_body(host: &Host) -> NodeId {
    let detail = styled(host, temper_client_view::look::TASKS_DETAIL_BODY);
    let key = detail.key.expect("detail body keyed by selection");
    assert_eq!(key.a, u64::from(PLAYGROUND_PROJECT));
    detail.id
}

#[test]
fn tasks_native_row_opens_a_page_without_reopening_the_census() {
    let mut host = tasks_host();
    host.went(PATH);
    let (list, summary) = census_handles(&host);
    host.requests();
    let mut row = agent_line();
    counts(&mut host, summary, 1, 0);
    window(&mut host, list, core::slice::from_ref(&row));

    let mut page = page(&host.bounds.tree, Primary::Control);
    let mut ops = Vec::new();
    page.apply(&build(&mut host), &mut ops);
    let row_id = node(&host, Role::Link, ROW);
    assert_eq!(host.href(row_id).as_deref(), Some(SELECTED));
    let duty = click(&mut host, &mut page, row_id);
    assert_eq!(duty.show, Some((SELECTED.into(), false)));
    assert_eq!(duty.viewport, Some(Viewport::Top));
    page.apply(&build(&mut host), &mut ops);
    let selected = detail_body(&host);
    assert!(page.html().contains("temper-tasks-detail"));
    assert!(!page.html().contains("<dialog"));
    assert!(!page.html().contains("temper-tasks-row"));
    assert_eq!(host.path(host.root.pages().address()).unwrap().as_ref(), SELECTED);

    let duty = host.report(Report::Place { path: NEXT.into() });
    assert_eq!(duty.viewport, Some(Viewport::Restore));
    page.apply(&build(&mut host), &mut ops);
    assert_ne!(detail_body(&host), selected, "changing the selection replaces the keyed detail body");
    let duty = host.report(Report::Place { path: PATH.into() });
    assert_eq!(duty.viewport, Some(Viewport::Restore));
    page.apply(&build(&mut host), &mut ops);
    assert_eq!(host.path(host.root.pages().address()).unwrap().as_ref(), PATH);
    let row_id = node(&host, Role::Link, ROW);
    for (name, path) in [(b"alpha 1".as_slice(), STATE_ONLY), (b"idle 1", UNFILTERED)] {
        let control = node(&host, Role::Button, name);
        let duty = click(&mut host, &mut page, control);
        assert_eq!(duty.show, Some((path.into(), false)));
        assert_eq!(duty.viewport, Some(Viewport::Keep));
        assert_eq!(host.path(host.root.pages().address()).unwrap().as_ref(), path);
        page.apply(&build(&mut host), &mut ops);
        assert_eq!(node(&host, Role::Link, ROW), row_id);
    }

    // Both original transport handles still deliver. A released handle cannot fill the list.
    row.chip.details.details.observation = Some(c::ChipObservation {
        channel: Token::new(9),
        work: c::ChipWork::Writing,
        since: Wall::EPOCH,
        reported_at: Wall::EPOCH,
        started: None,
    });
    window(&mut host, list, &[row]);
    counts(&mut host, summary, 2, 0);
    page.apply(&build(&mut host), &mut ops);
    assert_eq!(node(&host, Role::Link, ROW), row_id);
    assert!(page.html().contains("writing"));
    node(&host, Role::Heading { level: 1 }, b"1 running, 2 not running.");
}

#[test]
fn tasks_reset_links_move_to_their_canonical_filter_entries() {
    const NO_MATCH: &[u8] = b"/playground-widget/tasks?kind=alpha&state=waiting";
    const STUCK: &[u8] = b"/playground-widget/tasks?state=stuck";
    let mut host = tasks_host();
    host.went(NO_MATCH);
    let (list, summary) = census_handles(&host);
    let mut held = agent_line();
    held.chip.task = 20;
    let phase = c::ChipPhase::Held { reason: c::HoldCategory::Stalled, revision: 1 };
    held.chip.phase = phase.compact();
    held.chip.details.phase = phase;
    window(&mut host, list, &[agent_line(), held]);
    counts(&mut host, summary, 0, 1);

    let mut page = page(&host.bounds.tree, Primary::Control);
    let mut ops = Vec::new();
    for (from, label, to) in [(NO_MATCH, b"Show all".as_slice(), UNFILTERED), (PATH, b"One is stuck.", STUCK)] {
        host.report(Report::Place { path: from.into() });
        page.apply(&build(&mut host), &mut ops);
        let reset = node(&host, Role::Button, label);
        let duty = click(&mut host, &mut page, reset);
        assert_eq!(duty.show, Some((to.into(), false)));
        assert_eq!(duty.viewport, Some(Viewport::Keep));
        assert_eq!(host.path(host.root.pages().address()).unwrap().as_ref(), to);
    }
}

pub(super) fn detail_watch(host: &Host) -> Token {
    host.out
        .iter()
        .find_map(|request| {
            if let Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Open { watch, subject: Watchable::Jig(c::Subject::Task { task: 19 }), .. },
                    },
            } = request
            {
                Some(*watch)
            } else {
                None
            }
        })
        .expect("selected document watch")
}

pub(super) fn agent_document(activity: u64) -> c::Task {
    let line = agent_line();
    let mut task = temper_client_view_kit::task::document();
    task.project = line.project;
    task.chip = line.chip;
    task.requester = line.requester;
    task.activity = activity;
    task
}

#[test]
fn tasks_transcript_leaves_page_keys_and_scrolling_native() {
    use skein_ui_web::page::Op;
    let mut host = tasks_host();
    host.went(SELECTED);
    let watch = detail_watch(&host);
    deliver(&mut host, watch, c::Delivery::Task(Box::new(agent_document(0))));
    let mut page = page(&host.bounds.tree, Primary::Control);
    let mut ops = Vec::new();
    page.apply(&build(&mut host), &mut ops);
    let transcript = styled(&host, temper_client_view::look::TASKS_TRANSCRIPT_SCROLL);
    assert!(page.html().contains("aria-label=\"Transcript turns\""));
    let mut keys = Vec::new();
    assert_eq!(
        page.act(Native::Scrolled { node: transcript.id, top: 800, height: 1000, viewport: 200 }, &mut keys),
        None
    );
    for key in [b"PageUp".as_slice(), b"PageDown", b"End", b"Home", b"ArrowUp", b"ArrowDown"] {
        assert_eq!(
            page.act(
                Native::Key {
                    key: key.into(),
                    code: key.into(),
                    control: false,
                    meta: false,
                    alt: false,
                    shift: false,
                    in_field: false,
                    composing: false,
                },
                &mut keys
            ),
            None
        );
    }
    let latest = node(&host, Role::Button, "Latest ↓".as_bytes());
    assert_eq!(page.act(Native::Click { node: latest, modifier: false }, &mut keys), None);
    assert!(keys.is_empty(), "native keyboard scroll and Latest need neither a log command nor a read: {keys:?}");
    assert!(!ops.iter().any(|op| matches!(op, Op::ScrollEnd { .. } | Op::ScrollScreen { .. } | Op::Measure { .. })));
    assert_eq!(transcript.role, Role::Region);
}
