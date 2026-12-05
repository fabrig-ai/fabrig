//! Pages shown again after letting go of the stream (temper/docs/design/client/pages/work.md, 1, Shown again).
use super::*;
use jig_client::{Event as ClientEvent, Link, Message, Request as WireRequest, Streamed};
use skein_lib::sha256::digest;
use skein_ui::Role;

const TITLE: &[u8] = b"A revised goal while resting";

fn projects(case: impl Fn(bool, Project, Page)) {
    for dashboard in [false, true] {
        for bounded in [false, true] {
            let mut project = if dashboard { Project::new(bounded) } else { home::project(bounded) };
            // Other projects fill the rail window; one project need is outside both windows.
            project.full_rail = true;
            project.extra_needs = project.extra_needs.checked_add(1).unwrap();
            let mut page = home::cold(&project, List::with_capacity(0), false).1;
            if dashboard {
                home::open_dashboard(&mut page);
                assert!(page.take().is_empty(), "Dashboard is in-place and quiet");
                page.draw();
            }
            case(dashboard, project, page);
        }
    }
}

fn live_rail(page: &Page, turn: &str) {
    assert_eq!(page.root.client().link().state, Link::Live, "{turn}");
    let nodes = page.view.tree().nodes();
    let (index, rail) = nodes.iter().enumerate().find(|(_, node)| node.role == Role::Navigation).expect("project rail");
    let end = index.checked_add(usize::try_from(rail.size).unwrap()).unwrap();
    let statuses = nodes.iter().enumerate().take(end).skip(index).filter(|(_, node)| node.role == Role::Status);
    let mut live = false;
    for (index, _) in statuses {
        let text = kit::node_text(page.view.tree(), index);
        assert_ne!(text.as_ref(), b"Offline", "{turn}");
        assert_ne!(text.as_ref(), b"Behind", "{turn}");
        live |= text.as_ref() == b"Live";
    }
    assert!(live, "the rail says Live: {turn}");
}

fn still_drawn(page: &mut Page, before: &[u8], turn: &str) {
    assert!(!page.view.needs_build(&page.root, NOW), "unchanged view invalidated: {turn}");
    page.draw();
    live_rail(page, turn);
    assert_eq!(kit::text(page.view.tree()).as_ref(), before, "{turn}");
}

fn changed_subject(subject: &w::Owned, changed_status: bool) -> bool {
    if subject.owner != w::Owner::Jig {
        use temper_client_protocol_wire::{self as wire, v1 as f};
        let owner = w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(&subject.record)).unwrap();
        if let f::Watch::Status(_) = wire::decode_watching(&owner.record, &f::CEILINGS).unwrap().watch {
            return changed_status;
        }
        return false;
    }
    let subject = w::Subject::decode(&w::CEILINGS, &mut Reader::new(&subject.record)).unwrap();
    if let w::Subject::Tasks(tasks) = subject {
        tasks.query.work_roots || tasks.query.label == Some(fixture::GOALS)
    } else if let w::Subject::Inbox(inbox) = subject {
        inbox.project == Some(PROJECT)
    } else {
        false
    }
}

fn reopened(
    batch: &w::Batch,
    mut held: Vec<(w::Open, [u8; 32])>,
    stream: [u8; 16],
    project: &Project,
    changed: bool,
) -> Vec<w::StreamEvent> {
    let mut firsts = Vec::new();
    let mut deliveries = 0_u32;
    for member in &batch.members {
        let w::Member::Open(open) = member else { panic!("only watch openings on resume: {member:?}") };
        let index = held.iter().position(|(old, _)| old.subject == open.subject).expect("a held watch, once");
        let (old, digest_held) = held.swap_remove(index);
        assert_ne!(open.stream, stream, "the new stream is named");
        assert_ne!(open.watch, old.watch, "each watch is named afresh");
        assert_eq!(
            open.holds,
            Some(w::Digest { bytes: digest_held }),
            "the digest names the last document taken for this watch"
        );
        let first = if changed && changed_subject(&open.subject, project.status.red) {
            deliveries = deliveries.checked_add(1).unwrap();
            let document = project.answer(&open.subject, true);
            let digest = digest(&document.record);
            assert_ne!(digest, digest_held, "this subject's document moved");
            w::StreamEvent::Delivery(w::Delivery { watch: open.watch, document, digest })
        } else {
            w::StreamEvent::Unchanged(w::Unchanged { watch: open.watch })
        };
        firsts.push(first);
    }
    assert!(held.is_empty(), "every frame and page watch reopens");
    assert_eq!(
        deliveries,
        if !changed {
            0
        } else if project.status.red {
            4
        } else {
            3
        }
    );
    firsts
}

fn stream_events(events: &[ClientEvent]) -> impl Iterator<Item = w::StreamEvent> + '_ {
    events.iter().filter_map(|event| {
        let ClientEvent::Streamed { message: Streamed::Record(bytes) } = event else { return None };
        Some(w::StreamEvent::decode(&w::CEILINGS, &mut Reader::new(bytes)).expect("stream event"))
    })
}

fn resume(page: &mut Page, mut project: Project, while_resting: impl FnOnce(&mut Project), changed: bool) {
    let before = kit::text(page.view.tree());
    live_rail(page, "before let go");
    let held: Vec<_> = page.engine.batches[0]
        .members
        .as_slice()
        .iter()
        .filter_map(|member| {
            let w::Member::Open(open) = member else { return None };
            Some((open.clone(), digest(&project.answer(&open.subject, true).record)))
        })
        .collect();
    let stream = held.first().expect("the cold open has watches").0.stream;
    page.receive([ClientEvent::StreamLetGo]);
    still_drawn(page, &before, "while resting");
    assert!(page.take().is_empty(), "letting go sends nothing");
    while_resting(&mut project);

    page.receive([ClientEvent::StreamResume]);
    still_drawn(page, &before, "opening the replacement stream");
    let sent = page.take();
    let stream_requests = page_requests(&sent);
    let [WireRequest::OpenStream { replaces, .. }] = sent.as_slice() else { panic!("stream alone: {sent:?}") };
    assert_eq!(*replaces, Some(stream));
    page.wave(&sent, &project);
    still_drawn(page, &before, "after the replacement hello");

    let sent = page.take();
    let batch_requests = page_requests(&sent);
    let [WireRequest::Exchange { message: Message::Batch(_), .. }] = sent.as_slice() else {
        panic!("exactly one batch after the hello: {sent:?}");
    };
    let events = page.engine.wave(&sent, |subject, watch| project.answer(subject, watch));
    let expected = reopened(page.engine.batches.last().unwrap(), held, stream, &project, changed);
    assert!(stream_events(&events).eq(expected), "only the changed documents come whole; all others are unchanged");
    page.receive(events);
    if changed {
        page.draw();
        live_rail(page, "after changed deliveries");
    } else {
        still_drawn(page, &before, "after unchanged answers");
    }
    assert_eq!(stream_requests.checked_add(batch_requests).unwrap(), BUDGET.requests);
    assert!(page.take().is_empty(), "no reads or other exchanges after the two waves");
}

fn add_need(project: &mut Project, number: u64, goal: u64) {
    project.needs.insert(0, (number, goal));
    let window = usize::try_from(fixture::limits().client.domain.rows).unwrap();
    // One older off-window need was resolved, so the rail's total stays unchanged.
    if project.needs.len() > window {
        // The last row joins the off-window needs in its place.
        project.needs.pop();
    } else {
        project.extra_needs = project.extra_needs.checked_sub(1).unwrap();
    }
}

fn work_need_drawn(tree: &skein_ui::Tree) -> bool {
    tree.nodes()
        .iter()
        .enumerate()
        .filter(|(_, node)| node.styles.as_slice().contains(&temper_client_view::look::FLIGHT_LINE))
        .any(|(index, _)| {
            let row = kit::node_text(tree, index);
            skein_lib::bytes::find(&row, b"Live milestone 0").is_some()
                && skein_lib::bytes::find(&row, b"needs you").is_some()
        })
}

#[test]
fn unchanged_pages_resume_with_one_batch_and_keep_their_drawing() {
    projects(|_, project, mut page| resume(&mut page, project, |_| {}, false));
}

#[test]
fn changed_rows_and_needs_draw_from_the_resume_batch() {
    projects(|dashboard, project, mut page| {
        let home = !dashboard;
        let window = fixture::limits().client.domain.rows;
        let added = u64::from(window) + 1;
        let question = format!("Need question {added}?");
        let before = kit::main_text(page.view.tree());
        assert!(skein_lib::bytes::find(&before, TITLE).is_none());
        assert!(skein_lib::bytes::find(&before, question.as_bytes()).is_none());
        assert!(home || !work_need_drawn(page.view.tree()));
        if home {
            home::assert_progress_piece(page.view.tree(), b"Live goal 0");
            assert!(!page.root.pages().goals().unwrap().needs_person(101));
        }
        resume(
            &mut page,
            project,
            |project| {
                project.goals[usize::from(!home)].chip.title = kit::task::document_words(TITLE);
                let selected = if home { 101 } else { project.milestones[0].chip.task };
                add_need(project, added, selected);
                if !home {
                    project.status.red = true;
                }
            },
            true,
        );
        let main = kit::main_text(page.view.tree());
        contains(&main, TITLE);
        if home {
            home::assert_progress_piece(page.view.tree(), TITLE);
            assert!(page.root.pages().goals().unwrap().needs_person(101));
        } else {
            assert!(work_need_drawn(page.view.tree()), "the gathering root draws its selected need");
            contains(&main, "main red");
        }
    });
}
