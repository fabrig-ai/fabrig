//! Equal and changed deliveries on open pages (temper/docs/design/client/pages/work.md, 1, While open).
use super::*;
use temper_client_protocol_wire::{self as wire, v1 as f};
use temper_client_view_kit::engine::{owned, streamed};

fn projects(case: impl Fn(&Address, bool, &mut Project, &mut Page)) {
    for (address, dashboard) in [
        (home::address(), false),
        (home::address(), true),
        (Address::Goals { project: PROJECT, filter: GoalsFilter::All }, false),
        (Address::Goals { project: PROJECT, filter: GoalsFilter::Needs }, false),
        (Address::Changes { project: PROJECT }, false),
    ] {
        for bounded in [false, true] {
            let mut project =
                if address == home::address() && !dashboard { home::project(bounded) } else { Project::new(bounded) };
            project.full_rail = true;
            let mut page = if address == home::address() {
                home::cold(&project, List::with_capacity(0), false).1
            } else {
                drive_work(address.clone(), &project, List::with_capacity(0)).1
            };
            if dashboard {
                home::open_dashboard(&mut page);
                quiet(&mut page, "opening Dashboard in Home");
                page.draw();
            }
            case(&address, dashboard, &mut project, &mut page);
        }
    }
}

fn watches(page: &Page) -> impl Iterator<Item = &w::Open> {
    page.engine.batches[0].members.as_slice().iter().filter_map(|member| match member {
        w::Member::Open(open) => Some(open),
        _ => None,
    })
}

fn subject(open: &w::Open) -> Option<w::Subject> {
    (open.subject.owner == w::Owner::Jig)
        .then(|| w::Subject::decode(&w::CEILINGS, &mut Reader::new(&open.subject.record)).unwrap())
}

fn family_watch(open: &w::Open) -> Option<f::Watch> {
    if open.subject.owner == w::Owner::Jig {
        return None;
    }
    let owned = w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(&open.subject.record)).unwrap();
    Some(wire::decode_watching(&owned.record, &f::CEILINGS).unwrap().watch)
}

fn is_changes(open: &w::Open) -> bool {
    if let Some(f::Watch::Changes(_)) = family_watch(open) {
        return true;
    }
    false
}

fn is_status(open: &w::Open) -> bool {
    if let Some(f::Watch::Status(_)) = family_watch(open) {
        return true;
    }
    false
}

fn inbox(page: &Page, project: Option<u32>) -> Option<w::Open> {
    watches(page)
        .find(|open| if let Some(w::Subject::Inbox(inbox)) = subject(open) { inbox.project == project } else { false })
        .cloned()
}

fn deliver(page: &mut Page, project: &Project, open: &w::Open) {
    page.receive([streamed(&w::StreamEvent::Delivery(w::Delivery {
        watch: open.watch,
        document: project.answer(&open.subject, true),
        digest: [0; 32],
    }))]);
}

fn quiet(page: &mut Page, context: impl core::fmt::Debug) {
    let sent = page.take();
    assert_eq!(page_requests(&sent), 0, "{context:?}: {sent:?}");
    assert!(sent.is_empty(), "no new keyed requests either: {sent:?}");
}

#[test]
fn equal_deliveries_on_open_pages_send_nothing() {
    projects(|address, _, project, page| {
        let before = kit::text(page.view.tree());
        let rail = inbox(page, None).expect("the rail inbox is held");
        let opens = watches(page).cloned().collect::<Vec<_>>();
        assert!(opens.contains(&rail));
        assert!(opens.iter().any(is_changes), "the page receives equal changes deliveries");
        if let Address::Home { .. } = address {
            assert!(opens.iter().any(is_status), "the page receives equal status deliveries");
        } else {
            assert!(!opens.iter().any(is_status), "Goals and Changes do not open status");
        }
        for open in opens {
            let context = (address, subject(&open), family_watch(&open));
            deliver(page, project, &open);
            quiet(page, &context);
            page.draw();
            assert_eq!(kit::text(page.view.tree()), before, "equal watch values keep the drawing: {context:?}");
        }
        let document = w::DeliveryValue::Me(page.engine.me.clone()).encode(&w::CEILINGS).unwrap();
        page.receive([streamed(&w::StreamEvent::Delivery(w::Delivery {
            watch: 0,
            document: owned(document, None),
            digest: [0; 32],
        }))]);
        quiet(page, (address, "me"));
        page.draw();
        assert_eq!(kit::text(page.view.tree()), before);
    });
}

fn exchange_at_most_one(page: &mut Page, project: &Project) -> u32 {
    let sent = page.take();
    let count = page_requests(&sent);
    assert!(count <= 1, "at most one exchange after a changed delivery: {sent:?}");
    assert_eq!(usize::try_from(count).unwrap(), sent.len());
    if count > 0 {
        page.wave(&sent, project);
    }
    quiet(page, "no follow-up exchange");
    count
}

#[test]
fn changed_list_rows_draw_with_at_most_one_exchange() {
    projects(|address, dashboard, project, page| {
        let fresh = "The replacement row";
        let open = if let Address::Changes { .. } = address {
            project.changes.queues.get_mut(0).unwrap().changes.get_mut(0).unwrap().title = fresh.as_bytes().into();
            watches(page).find(|open| is_changes(open)).unwrap().clone()
        } else {
            project.goals[0].chip.title = kit::task::document_words(fresh.as_bytes());
            project.ended[0].chip.title = kit::task::document_words(b"A revised ended goal");
            // A live delivery also moves its ended mark. It may ask for the ended group once.
            project.ended_mark = 1;
            watches(page)
                .find(|open| {
                    if let Some(w::Subject::Tasks(tasks)) = subject(open) {
                        if dashboard || *address == home::address() {
                            tasks.query.work_roots
                        } else {
                            tasks.query.label == Some(fixture::GOALS)
                        }
                    } else {
                        false
                    }
                })
                .unwrap()
                .clone()
        };
        deliver(page, project, &open);
        let cost = exchange_at_most_one(page, project);
        page.draw();
        if *address == home::address() && !dashboard {
            home::assert_progress_piece(page.view.tree(), fresh.as_bytes());
        } else {
            let main = kit::main_text(page.view.tree());
            contains(&main, fresh);
            if let Address::Goals { filter: GoalsFilter::All, .. } = address {
                assert_eq!(cost, 1);
                contains(&main, "A revised ended goal");
            }
        }
    });
}

fn goal_needs(tree: &skein_ui::Tree, address: &Address, dashboard: bool, shown: bool) {
    let (title, style) = if dashboard {
        (b"Live milestone 0".as_slice(), temper_client_view::look::FLIGHT_LINE)
    } else {
        (b"Live goal 1".as_slice(), temper_client_view::look::GOALS_ROW)
    };
    let row = tree
        .nodes()
        .iter()
        .enumerate()
        .filter(|(_, node)| node.styles.as_slice().contains(&style))
        .map(|(index, _)| kit::node_text(tree, index))
        .find(|text| skein_lib::bytes::find(text, title).is_some());
    if let Address::Goals { filter: GoalsFilter::Needs, .. } = address {
        assert_eq!(row.is_some(), shown, "filter follows the project's selection");
    } else {
        let row = row.expect("the goal stays in the list");
        assert_eq!(skein_lib::bytes::find(&row, b"needs you").is_some(), shown, "goal needs state");
    }
}

#[test]
fn added_and_replaced_needs_come_from_the_project_watch() {
    projects(|address, dashboard, project, page| {
        let rail = inbox(page, None).expect("the rail inbox is held");
        let feed = inbox(page, Some(PROJECT));
        let before = kit::main_text(page.view.tree());
        let window = usize::try_from(fixture::limits().client.domain.rows).unwrap();
        let added = u64::try_from(window).unwrap() + 1;
        let replacement = added + 1;
        let goal = if dashboard { project.milestones[0].chip.task } else { 101 };
        assert!(project.needs.iter().all(|(_, selected)| *selected != goal));
        project.needs.insert(0, (added, goal));
        if project.needs.len() > window {
            project.needs.pop();
            project.extra_needs += 1;
        }
        if let Address::Changes { .. } = address {
            assert!(feed.is_none(), "Changes holds no project needs watch");
            let full = project.answer(&rail.subject, true);
            // Let the new card reach Changes through the party-wide rail instead.
            project.full_rail = false;
            assert_ne!(project.answer(&rail.subject, true), full);
            deliver(page, project, &rail);
            quiet(page, (address, "a need arrives in the rail"));
            page.draw();
            assert_eq!(kit::main_text(page.view.tree()), before);
            return;
        }
        let feed = feed.expect("Home and Goals hold the project needs watch");
        deliver(page, project, &feed);
        assert_eq!(exchange_at_most_one(page, project), 0, "an added card and its selection are already delivered");
        page.draw();
        let rail_value = project.answer(&rail.subject, true);
        project.needs[0] = (replacement, 100);
        // The older needs in other projects already fill the entire rail window.
        assert_eq!(project.answer(&rail.subject, true), rail_value);
        match address {
            // Home Progress holds the shared selection even without a needs view in main.
            Address::Home { .. } if !dashboard => {
                assert!(page.root.pages().goals().unwrap().needs_person(goal));
            }
            _ => goal_needs(page.view.tree(), address, dashboard, true),
        }
        deliver(page, project, &feed);
        quiet(page, (address, "need replaced past the rail window"));
        page.draw();
        match address {
            Address::Home { .. } if !dashboard => {
                let goals = page.root.pages().goals().unwrap();
                assert!(goals.needs_person(100));
                assert!(!goals.needs_person(goal));
            }
            _ => goal_needs(page.view.tree(), address, dashboard, false),
        }
    });
}
