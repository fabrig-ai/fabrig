//! The native dialog cancel event and the addressed census at the shell's Page boundary.
use super::*;
use jig_client::{Down, UnlinkedRequest, Up, Watchable};
use skein_ui_web::page::Event as Native;

const PATH: &[u8] = b"/projects/7/tasks?kind=alpha&state=running&order=recent";
const SELECTED: &[u8] = b"/projects/7/tasks/19?kind=alpha&state=running&order=recent";
const STATE_ONLY: &[u8] = b"/projects/7/tasks?state=running&order=recent";
const KIND_ORDER: &[u8] = b"/projects/7/tasks?state=running&order=kind";
const ROW: &[u8] = b"Task 19, untitled";

fn deliver(host: &mut Host, watch: Token, value: c::Delivery) {
    host.client(jig_client::Event::Up { up: Up::Watched { watch, event: c::WatchEvent::Delivered(value) } });
}

fn window(host: &mut Host, watch: Token, row: c::TaskLine) {
    deliver(
        host,
        watch,
        c::Delivery::Tasks(Box::new(c::Tasks {
            live_tail: None,
            rows: List::from_boxed(Box::new([row])),
            more: false,
            ended_mark: 0,
        })),
    );
}

fn counts(host: &mut Host, watch: Token, idle: u32) {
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
            stuck: 0,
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

#[test]
fn tasks_native_cancel_recloses_the_addressed_sheet_without_reopening_the_census() {
    use skein_ui_web::page::Op;
    let mut host = fixture();
    let link =
        jig_client_protocol_link::Limits::new(host.env.limits.client.domain, limits::EXCHANGES).expect("link bounds");
    let me =
        jig_client_protocol_link::translate::documents::frame(playground_me(&host.env.limits.client.domain), &link)
            .unwrap();
    deliver(&mut host, Token::new(0), c::Delivery::Me(Box::new(me)));
    host.requests();
    host.went(PATH);
    let (list, summary) = census_handles(&host);
    host.requests();
    let mut row = temper_client_view_kit::chats::line();
    row.project = PLAYGROUND_PROJECT;
    row.label = 0;
    row.requester = c::Requester::Person(7);
    row.chip.task = 19;
    row.chip.title = temper_client_view_kit::goal::text(b"");
    row.chip.executor = c::ChipExecutor::Agent { charter: 1, scope: Some(b"alpha".as_slice().into()) };
    row.chip.phase = c::Phase::Running;
    row.chip.details.phase = c::ChipPhase::Active(c::RunStage::Running { attempt: 9 });
    row.chip.details.details.project = PLAYGROUND_PROJECT;
    row.chip.details.details.executor = c::Executor::Agent { charter: 1 };
    counts(&mut host, summary, 0);
    window(&mut host, list, row.clone());

    let mut page = page(&host.bounds.tree, Primary::Control);
    let mut ops = Vec::new();
    page.apply(&build(&mut host), &mut ops);
    let row_id = node(&host, Role::Link, ROW);
    assert_eq!(host.href(row_id).as_deref(), Some(SELECTED));
    let (node_id, act) = page.act(Native::Click { node: row_id, modifier: false }, &mut ops).expect("press real row");
    let duty = host.report(Report::Act { node: node_id, act });
    assert_eq!(duty.show.as_ref().map(|(path, replace)| (path.as_ref(), *replace)), Some((SELECTED, false)));
    page.apply(&build(&mut host), &mut ops);
    let dialog = node(&host, Role::Dialog, b"Task 19");
    assert!(page.html().contains("closedby=\"any\""));
    assert_eq!(node(&host, Role::Link, ROW), row_id);
    assert_eq!(print(host.root.pages().address()).as_ref(), SELECTED);

    ops.clear();
    let (node_id, act) =
        page.act(Native::Cancel { dialog }, &mut ops).expect("native Escape cancel reaches the close button");
    assert_eq!(node_id, node(&host, Role::Button, b"Close task sheet"));
    assert!(!ops.iter().any(|op| matches!(op, Op::Remove { .. })));
    let duty = host.report(Report::Act { node: node_id, act });
    assert_eq!(duty.show.as_ref().map(|(path, replace)| (path.as_ref(), *replace)), Some((PATH, false)));
    page.apply(&build(&mut host), &mut ops);
    assert!(!page.html().contains("<dialog"));
    assert_eq!(node(&host, Role::Link, ROW), row_id);
    assert_eq!(print(host.root.pages().address()).as_ref(), PATH);
    for (name, path) in [(b"alpha 1".as_slice(), STATE_ONLY), (b"kind", KIND_ORDER)] {
        let control = node(&host, Role::Button, name);
        let (node_id, act) = page.act(Native::Click { node: control, modifier: false }, &mut ops).expect("use chip");
        let duty = host.report(Report::Act { node: node_id, act });
        assert_eq!(duty.show, Some((path.into(), false)));
        assert_eq!(duty.viewport, Some(Viewport::Keep));
        assert_eq!(print(host.root.pages().address()).as_ref(), path);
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
    window(&mut host, list, row);
    counts(&mut host, summary, 2);
    page.apply(&build(&mut host), &mut ops);
    assert_eq!(node(&host, Role::Link, ROW), row_id);
    assert!(page.html().contains("writing"));
    node(&host, Role::Heading { level: 1 }, b"1 running, 2 not running.");
}
