use super::*;
use crate::viewport::{self, Effect, Entry};
use skein_ui_web::history::History;

const LIST: &[u8] = b"/projects/3/tasks?kind=job&state=closing&order=kind";
const DETAIL: &[u8] = b"/projects/3/tasks/19?kind=job&state=closing&order=kind";
const NEXT_DETAIL: &[u8] = b"/projects/3/tasks/20?kind=job&state=closing&order=kind";
const LEGACY_DETAIL: &[u8] = b"/projects/3/tasks?task=19&order=kind&state=closing&x=1&kind=job";
const FULL: &[u8] = b"/tasks/19";
const OTHER_PROJECT: &[u8] = b"/projects/4/tasks";
const VISIBLE: (f64, f64) = (4.0, 320.0);
const RECORDED: (f64, f64) = (10.0, 120.0);

type Position = (f64, f64);

struct World {
    host: Host,
    page: Page<'static>,
    history: History,
}

struct Draw {
    entry: Option<Entry>,
    checkpoint: Option<Position>,
    scroll: Option<Position>,
    effects: &'static [Effect],
}

impl World {
    fn at(path: &[u8]) -> Self {
        let host = fixture_at(path);
        let page = page(&host.bounds.tree, Primary::Control);
        let mut world = Self { host, page, history: History::default() };
        world.patch();
        world
    }

    fn patch(&mut self) {
        self.host.draw(&mut self.page, &mut Vec::new());
    }

    fn go(&mut self, to: &[u8]) -> Draw {
        let Place::Address(address) = parse(to) else { panic!("a page's address") };
        self.host.event(Event::Act { action: root::Action::Pages(root::pages::Act::Go { address }) });
        self.report(Report::Start)
    }

    fn pop(&mut self, to: &[u8]) -> Draw {
        let path = self.history.gone_to(to, RECORDED);
        self.report(Report::Place { path })
    }

    fn report(&mut self, report: Report) -> Draw {
        let duties = self.host.report(report);
        let entry = viewport::entry(duties.show, duties.viewport);
        let checkpoint = match &entry {
            Some(Entry::Show { keep: true, .. } | Entry::Checkpoint) => Some(self.history.keep(VISIBLE)),
            Some(Entry::Show { keep: false, .. }) | None => None,
        };
        self.patch();
        let effects = duties.viewport.unwrap_or(Viewport::Restore).after_patches();
        let mut scroll = None;
        for effect in effects {
            match effect {
                Effect::Top => scroll = Some((0.0, 0.0)),
                Effect::Restore => scroll = self.history.take_scroll().or(scroll),
                Effect::Heading { .. } | Effect::CancelHeading => {}
            }
        }
        Draw { entry, checkpoint, scroll, effects }
    }
}

#[test]
fn a_tasks_list_move_keeps_the_viewport_and_back_restores_the_list_entry() {
    const PICKED: &[u8] = b"/projects/3/tasks?kind=job&state=closing&order=recent";
    let mut world = World::at(LIST);
    let Draw { entry, checkpoint, scroll, effects } = world.go(PICKED);
    assert_eq!(print(world.host.root.pages().address()).as_ref(), PICKED);
    assert_eq!(entry, Some(Entry::Show { path: PICKED.into(), replace: false, keep: true }));
    assert_eq!((checkpoint, scroll), (Some(VISIBLE), None));
    assert_eq!(effects, &[Effect::CancelHeading]);

    let Draw { entry, checkpoint, scroll, .. } = world.pop(LIST);
    assert_eq!(print(world.host.root.pages().address()).as_ref(), LIST);
    assert_eq!(entry, None);
    assert_eq!((checkpoint, scroll), (None, Some(RECORDED)));
}

#[test]
fn tasks_detail_links_start_distinct_entries_at_the_top() {
    // The second row starts directly at the detail: there is no entry to go back to.
    for (from, to) in [(LIST, DETAIL), (DETAIL, LIST), (DETAIL, NEXT_DETAIL)] {
        let mut world = World::at(from);
        let Draw { entry, checkpoint, scroll, effects } = world.go(to);
        assert_eq!(print(world.host.root.pages().address()).as_ref(), to);
        assert_eq!(entry, Some(Entry::Show { path: to.into(), replace: false, keep: false }));
        assert_eq!(checkpoint, None);
        assert_eq!(scroll, Some((0.0, 0.0)));
        assert!(effects.contains(&Effect::Heading { new_page: true }));
    }
}

#[test]
fn tasks_detail_history_restores_the_list_and_detail_entries() {
    let mut world = World::at(DETAIL);
    for to in [LIST, DETAIL] {
        let Draw { entry, checkpoint, scroll, effects } = world.pop(to);
        assert_eq!(print(world.host.root.pages().address()).as_ref(), to);
        assert_eq!(entry, None);
        assert_eq!(checkpoint, None);
        assert_eq!(scroll, Some(RECORDED));
        assert!(effects.contains(&Effect::Restore));
    }
    assert_eq!(world.report(Report::Start).scroll, None, "no restore leaks to the next draw");
}

#[test]
fn a_page_link_after_a_tasks_pop_starts_at_the_top() {
    for to in [FULL, OTHER_PROJECT] {
        let mut world = World::at(LIST);
        world.pop(DETAIL);
        let Draw { entry, checkpoint, scroll, effects } = world.go(to);
        assert_eq!(entry, Some(Entry::Show { path: to.into(), replace: false, keep: false }));
        assert_eq!(checkpoint, None);
        assert_eq!(scroll, Some((0.0, 0.0)));
        assert!(effects.contains(&Effect::Heading { new_page: true }));
    }
}

#[test]
fn a_page_traversal_outside_the_census_restores_its_entry() {
    for to in [FULL, OTHER_PROJECT] {
        let mut world = World::at(LIST);
        world.go(DETAIL);
        let Draw { entry, checkpoint, scroll, .. } = world.pop(to);
        assert_eq!(entry, None);
        assert_eq!(checkpoint, None);
        assert_eq!(scroll, Some(RECORDED));
    }
}

#[test]
fn a_pop_canonicalizes_legacy_tasks_and_restores_its_entry() {
    let mut world = World::at(LIST);
    let Draw { entry, checkpoint, scroll, effects } = world.pop(LEGACY_DETAIL);
    assert_eq!(print(world.host.root.pages().address()).as_ref(), DETAIL);
    assert_eq!(entry, Some(Entry::Show { path: DETAIL.into(), replace: true, keep: false }));
    assert_eq!((checkpoint, scroll), (None, Some(RECORDED)));
    assert!(effects.contains(&Effect::Restore));
}

#[test]
fn a_page_return_canonicalizes_the_legacy_detail_address() {
    let mut world = World::at(LIST);
    let path = world.history.shown(LEGACY_DETAIL, true).expect("kept page returns");
    let Draw { entry, checkpoint, scroll, effects } = world.report(Report::Returned { path });
    assert_eq!(entry, Some(Entry::Show { path: DETAIL.into(), replace: true, keep: false }));
    assert_eq!((checkpoint, scroll), (None, None));
    assert_eq!(effects, &[Effect::Heading { new_page: false }, Effect::Restore]);
}
