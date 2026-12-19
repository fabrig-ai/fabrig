//! How work runs' live order edit, preview and Save controls.
//! Chat hand-offs to the project's copy.
use super::{Act, Address, Down, List, Queue, Role, Token, Up, c, d, event, f, pages, up, view, w, wire};
use jig_client::{Answered, Ask, Family, Readable, Readout, Retry, UnlinkedRequest};
use skein_lib::{RequestEnvelope, RequestKey};
use w::Record;

const CHANGE: &[u8] = b"change";
const GOAL: &[u8] = b"goal";
const GOAL_CHANGE_PROMPT: &[u8] =
    b"Help me change the goal way in .temper/. Show it to me as it runs now and as you change it.";
const MILESTONE: &[u8] = b"milestone";
const REVIEW: &[u8] = b"Review the change";
const VISIBLE_CHANGE: u64 = 81;
const SAVED_CHANGE: u64 = 37;
const BRANCH: &[u8] = b"ways-3";
const NEXT_BRANCH: &[u8] = b"ways-12";
const PUSHED: &[u8] = b"Pushed to ways-3. acme offers no way that lands code you hand in: land it with temper ctl work start --from ways-3 --way NAME once one is offered, or on your forge";
const NEXT_PUSHED: &[u8] = b"Pushed to ways-12. acme offers no way that lands code you hand in: land it with temper ctl work start --from ways-12 --way NAME once one is offered, or on your forge";
const PREVIEW_FAULT: &[u8] = b".temper/ways/goal.toml:2: the charter is missing";
const WRITE_FAULT: &[u8] = b".temper/: the batch changes no file";

struct World {
    root: d::Domain,
    watch: Token,
    panel: w::WaysPanel,
    limits: d::Limits,
}

#[test]
fn the_catalogue_names_why_stock_runs_under_its_head() {
    use crate::look;
    use f::needs::{STOCK_COMMIT, STOCK_FAULT, STOCK_LINE};
    let mut world = World::open(None);
    world.panel.own_ways = false;
    let refusal = w::FileRefusal { commit: Some(STOCK_COMMIT.into()), words: STOCK_FAULT.into() };
    for (stock, expected) in [(Some(refusal), Some(STOCK_LINE)), (None, None)] {
        world.panel.stock = stock;
        world.publish_panel();
        for browser in [true, false] {
            let view = view(&world.root, browser);
            let tree = view.tree();
            let head = super::styled(tree, look::SETTINGS_SECTION_HEAD);
            super::named(head, Role::Heading { level: 2 }, b"In acme");
            let after = tree.nodes().iter().position(|node| node.id == head[0].id).unwrap() + head.len();
            let line = &tree.nodes()[after];
            let note = if line.role == Role::Paragraph && line.styles.as_slice().contains(&look::CATALOGUE_MUTED) {
                line.name.as_deref()
            } else {
                None
            };
            assert_eq!(note, expected);
        }
    }
}

fn family(bytes: Box<[u8]>) -> Family {
    Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes }
}

fn row(name: &[u8]) -> w::WayRow {
    w::WayRow {
        name: name.into(),
        headline: name.into(),
        line: None,
        exit: None,
        takes: List::with_capacity(0),
        path: None,
        faults: List::with_capacity(0),
    }
}

impl World {
    fn open(written_default: Option<w::WrittenDefault>) -> Self {
        Self::open_under(written_default, &f::domain_limits(), None, Self::stock_offer())
    }

    /// A world whose first panel already offers these ways, so that nothing pins a selection before them.
    fn open_offering(offered: List<w::WayRow>) -> Self {
        Self::open_under(Some(w::WrittenDefault { key: None }), &f::domain_limits(), None, offered)
    }

    fn stock_offer() -> List<w::WayRow> {
        List::from_boxed(Box::new([row(CHANGE), row(MILESTONE), row(GOAL)]))
    }

    fn open_with_home(limits: &d::Limits) -> Self {
        Self::open_under(Some(w::WrittenDefault { key: None }), limits, Some(super::forges(true)), Self::stock_offer())
    }

    fn open_under(
        written_default: Option<w::WrittenDefault>,
        limits: &d::Limits,
        forges: Option<List<w::ForgeRow>>,
        offered: List<w::WayRow>,
    ) -> Self {
        let address = Address::Settings { project: f::PROJECT };
        let (mut root, ..) = f::root_at_with_values(
            Address::Home { project: f::PROJECT },
            limits,
            b"acme",
            None,
            None,
            forges,
            Some(&[]),
            false,
        );
        up(&mut root, Up::FamilyServed { family: wire::FORGE, served: true });
        let out = event(&mut root, d::Event::Went { place: d::Place::Address(address) });
        let wanted = pages::project_ways::watch(f::PROJECT, &limits.forge).unwrap();
        let watch = out
            .iter()
            .find_map(|request| {
                if let d::Request::Unlinked {
                    request: UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } },
                } = request
                    && *subject == wanted
                {
                    Some(*watch)
                } else {
                    None
                }
            })
            .expect("Settings opens the project's WaysPanel watch");
        let panel = w::WaysPanel {
            project: f::PROJECT,
            own: super::path(),
            rules: w::PathRules { rows: List::with_capacity(0), note: Box::default() },
            may_change: true,
            files: List::with_capacity(0),
            offered,
            gallery: List::with_capacity(0),
            writing: None,
            own_ways: true,
            written_default,
            classes: None,
            stock: None,
        };
        let mut world = Self { root, watch, panel, limits: *limits };
        world.publish_panel();
        world
    }

    fn publish_panel(&mut self) {
        up(
            &mut self.root,
            Up::FamilyDelivered { watch: self.watch, record: family(wire::ways_panel(&self.panel)), digest: [0; 32] },
        );
    }

    fn writing(&mut self, task: u64) {
        self.panel.writing = Some(w::WaysWriting { task, title: b"Change how work runs".as_slice().into() });
        self.publish_panel();
    }

    fn select(&mut self, name: &[u8]) {
        let out = self.press_role(Role::Tab, name);
        assert!(out.is_empty(), "selection makes no wire request or navigation");
    }

    fn press(&mut self, name: &[u8]) -> Queue<d::Request> {
        self.press_role(Role::Button, name)
    }

    fn press_role(&mut self, role: Role, name: &[u8]) -> Queue<d::Request> {
        let mut view = view(&self.root, false);
        let id = f::find(view.tree(), role, name).expect("reachable catalogue control");
        let action = crate::act(&mut view, id, Act::Press).expect("catalogue control bound to a page act");
        self.step(d::Event::Act { action })
    }

    fn step(&mut self, event: d::Event) -> Queue<d::Request> {
        let mut out = Queue::uncapped();
        d::step(
            &mut self.root,
            &skein_lib::Env { now: skein_lib::Time::ZERO, wall: f::NOW, limits: self.limits },
            event,
            &mut out,
        );
        out
    }

    fn draft(&mut self, button: &[u8]) -> (Token, w::WaysBatchRead, Box<[u8]>) {
        if let Some(name) = button.strip_prefix(b"Move ").and_then(|words| words.strip_suffix(b" earlier")) {
            self.select(name);
        }
        self.press(button).iter().find_map(|request| {
            if let d::Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Read { read, what: Readable::Family { scope, record, .. } } } } = request
                && let w::Read::WaysBatch(batch) = wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap().read
            {
                assert_eq!((*scope, record.family, record.version), (c::Scope::Project(f::PROJECT), wire::FORGE, wire::CLIENT_VERSION));
                Some((*read, batch, record.bytes.clone()))
            } else { None }
        }).expect("order edit requests a project preview")
    }

    fn preview(&mut self, read: Token, batch: &w::WaysBatchRead, fault: Option<&[u8]>) {
        let mut ways = List::from_boxed(batch.offer.iter().map(|name| row(name)).collect());
        if let Some(words) = fault {
            ways.get_mut(0).expect("first edited row").faults = List::from_boxed(Box::new([words.into()]));
        }
        let exits = List::from_boxed(
            ways.iter()
                .filter_map(|row| {
                    let base = self.panel.offered.iter().find(|base| base.name == row.name)?;
                    Some(w::ChatExit {
                        name: row.name.clone(),
                        kind: base.exit.clone()?,
                        headline: row.headline.clone(),
                        line: row.line.clone(),
                        takes: base.takes.clone(),
                    })
                })
                .collect(),
        );
        let reply = w::WaysBatchAnswer { ways, faults: List::with_capacity(0), past: 0, exits };
        up(
            &mut self.root,
            Up::ReadDone {
                read,
                result: Readout::Family { family: wire::FORGE, record: Some(reply.encode(&w::CEILINGS).unwrap()) },
            },
        );
    }

    fn save(&mut self) -> (Token, RequestKey, Box<[u8]>) {
        let mut out = self.press(REVIEW);
        let mut stored = event(&mut self.root, d::Event::Client { event: jig_client::Event::Stored });
        while let Some(extra) = stored.pop() {
            out.push(extra);
        }
        out.iter()
            .find_map(|request| {
                if let d::Request::Unlinked {
                    request:
                        UnlinkedRequest::Down {
                            down: Down::Send { attempt, key, request: Ask::Family { scope, record }, .. },
                        },
                } = request
                    && let w::Request::WriteWays(_) =
                        wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request
                {
                    assert_eq!(
                        (*scope, record.family, record.version),
                        (c::Scope::Project(f::PROJECT), wire::FORGE, wire::CLIENT_VERSION)
                    );
                    Some((*attempt, *key, record.bytes.clone()))
                } else {
                    None
                }
            })
            .expect("Save submits under a key")
    }

    fn answer(&mut self, attempt: Token, outcome: w::Outcome) {
        up(
            &mut self.root,
            Up::Answer {
                attempt,
                envelope: RequestEnvelope::Final,
                why: None,
                answer: Some(Answered::Family(family(wire::answer(&w::Answer { outcome })))),
            },
        );
    }
}

fn submit(world: &mut World, button: &[u8]) -> (Token, RequestKey) {
    let (read, batch, _) = world.draft(button);
    world.preview(read, &batch, None);
    let (attempt, key, _) = world.save();
    (attempt, key)
}

fn push(branch: &[u8]) -> w::Outcome {
    w::Outcome::WaysPushed(w::WaysPushed { branch: branch.into(), commit: [1; 32] })
}

fn receipt(view: &crate::View, words: &[u8]) {
    let tree = view.tree();
    let id = f::find(tree, Role::Paragraph, words).expect("exact Save receipt as paragraph name");
    let paragraph = tree.find(id).expect("receipt node");
    assert_eq!(f::nodes_text(super::subtree(tree, paragraph)).as_ref(), words);
}

fn no_success(view: &crate::View) {
    assert!(f::find(view.tree(), Role::Link, REVIEW).is_none());
    assert!(
        !view
            .tree()
            .nodes()
            .iter()
            .any(|node| node.name.as_deref().is_some_and(|name| name.starts_with(b"Pushed to ")))
    );
}

#[test]
fn a_save_submits_exactly_the_previewed_order_and_written_default() {
    for key in [Some(MILESTONE), None] {
        let mut world = World::open(Some(w::WrittenDefault { key: key.map(Box::from) }));
        let (read, batch, reading) = world.draft(b"Move goal earlier");
        world.preview(read, &batch, None);
        let (_, _, writing) = world.save();
        let expected = w::WaysBatchRead {
            project: f::PROJECT,
            offer: List::from_boxed(Box::new([CHANGE.into(), GOAL.into(), MILESTONE.into()])),
            default: key.map(Box::from),
            files: List::with_capacity(0),
        };
        let batch_bytes = expected.encode(&w::CEILINGS).unwrap();
        assert_eq!(batch, expected);
        assert!(reading.ends_with(&batch_bytes));
        assert_eq!(
            writing,
            w::Requesting { request: w::Request::WriteWays(w::WriteWays { batch: expected }) }
                .encode(&w::CEILINGS)
                .unwrap()
        );
        assert!(writing.ends_with(&batch_bytes));
    }
}

#[test]
fn an_older_panel_draws_ways_without_allowing_order_edits() {
    let mut world = World::open(None);
    world.select(GOAL);
    let view = view(&world.root, true);
    assert!(f::find(view.tree(), Role::Tab, GOAL).is_some());
    assert!(f::find(view.tree(), Role::Button, b"Move goal earlier").is_none());
    assert!(f::find(view.tree(), Role::Button, REVIEW).is_none());
}

#[test]
fn a_pushed_save_names_its_branch_and_landing_instruction() {
    let mut world = World::open(Some(w::WrittenDefault { key: None }));
    let (attempt, key) = submit(&mut world, b"Move goal earlier");
    world.answer(attempt, push(BRANCH));
    receipt(&view(&world.root, false), PUSHED);

    let (attempt, next_key) = submit(&mut world, b"Move milestone earlier");
    assert_ne!(key, next_key);
    world.answer(attempt, push(NEXT_BRANCH));
    world.writing(VISIBLE_CHANGE);
    let view = view(&world.root, false);
    receipt(&view, NEXT_PUSHED);
    assert!(f::find(view.tree(), Role::Paragraph, PUSHED).is_none());
    let link = f::find(view.tree(), Role::Link, REVIEW).expect("live written change");
    let mut view = view;
    assert_eq!(
        crate::act(&mut view, link, Act::Press),
        Some(d::Action::Pages(pages::Act::Go { address: Address::Task { task: VISIBLE_CHANGE } }))
    );
}

#[test]
fn a_pushed_save_draws_the_whole_wire_branch_twice() {
    let mut world = World::open(Some(w::WrittenDefault { key: None }));
    let (attempt, _) = submit(&mut world, b"Move goal earlier");
    let branch_bytes = usize::try_from(w::CEILINGS.ways_pushed_branch).unwrap();
    let branch = vec![0xff; branch_bytes];
    world.answer(attempt, push(&branch));

    // The display replaces each invalid byte with one '?'; it drops none.
    let shown = vec![b'?'; branch_bytes];
    let words = skein_lib::bytes::concat(&[
        b"Pushed to ",
        &shown,
        b". acme offers no way that lands code you hand in: land it with temper ctl work start --from ",
        &shown,
        b" --way NAME once one is offered, or on your forge",
    ]);
    receipt(&view(&world.root, false), &words);
}

#[test]
fn an_opened_save_links_to_its_admitted_change() {
    let mut world = World::open(Some(w::WrittenDefault { key: None }));
    let (attempt, _) = submit(&mut world, b"Move goal earlier");
    world.answer(attempt, w::Outcome::Opened(w::Opened { task: SAVED_CHANGE }));
    world.writing(VISIBLE_CHANGE);
    let mut view = view(&world.root, false);
    let link = f::find(view.tree(), Role::Link, REVIEW).unwrap();
    assert_eq!(
        crate::act(&mut view, link, Act::Press),
        Some(d::Action::Pages(pages::Act::Go { address: Address::Task { task: SAVED_CHANGE } }))
    );
    assert!(
        !view
            .tree()
            .nodes()
            .iter()
            .any(|node| node.name.as_deref().is_some_and(|name| name.starts_with(b"Pushed to ")))
    );
}

#[test]
fn a_faulted_preview_draws_its_fault_and_withholds_save() {
    let mut world = World::open(Some(w::WrittenDefault { key: None }));
    let (read, batch, _) = world.draft(b"Move goal earlier");
    world.preview(read, &batch, Some(PREVIEW_FAULT));
    let view = view(&world.root, false);
    assert!(f::find(view.tree(), Role::Paragraph, PREVIEW_FAULT).is_some());
    let button = f::find(view.tree(), Role::Button, REVIEW).expect("disabled review");
    assert!(view.tree().find(button).unwrap().states.as_slice().contains(&skein_ui::State::Disabled));
    no_success(&view);
}

#[test]
fn a_pending_save_draws_no_success() {
    let mut world = World::open(Some(w::WrittenDefault { key: None }));
    let (attempt, _) = submit(&mut world, b"Move goal earlier");
    up(&mut world.root, Up::Answer { attempt, envelope: RequestEnvelope::Again, why: Some(Retry::Busy), answer: None });
    world.writing(VISIBLE_CHANGE);
    let pending = view(&world.root, false);
    assert!(f::find(pending.tree(), Role::Paragraph, "Saving ways…".as_bytes()).is_some());
    let link = f::find(pending.tree(), Role::Link, REVIEW).expect("independent watch link");
    assert!(
        !pending
            .tree()
            .nodes()
            .iter()
            .any(|node| node.name.as_deref().is_some_and(|name| name.starts_with(b"Pushed to ")))
    );
    let mut pending = pending;
    assert_eq!(
        crate::act(&mut pending, link, Act::Press),
        Some(d::Action::Pages(pages::Act::Go { address: Address::Task { task: VISIBLE_CHANGE } }))
    );
}

#[test]
fn a_refused_save_draws_its_fault_and_no_success() {
    let mut world = World::open(Some(w::WrittenDefault { key: None }));
    let (attempt, _) = submit(&mut world, b"Move goal earlier");
    world.answer(
        attempt,
        w::Outcome::WaysRefused(w::WaysRefused { faults: List::from_boxed(Box::new([WRITE_FAULT.into()])), past: 2 }),
    );
    let refused = view(&world.root, false);
    assert!(f::find(refused.tree(), Role::Paragraph, WRITE_FAULT).is_some());
    let words = f::words().say(crate::words::Word::WaysMoreFaults, &[skein_ui::phrases::Hole::Number(2)]);
    assert!(f::find(refused.tree(), Role::Paragraph, &words).is_some());
    no_success(&refused);
}

#[test]
fn tabs_keep_their_named_way_across_reordered_and_removed_offers() {
    let mut world = World::open(Some(w::WrittenDefault { key: None }));
    world.panel.offered.get_mut(0).unwrap().headline = b"Land a change".as_slice().into();
    let unselected = world.panel.offered.get_mut(1).unwrap();
    unselected.line = Some(b"An unselected way's line.".as_slice().into());
    unselected.path = Some(super::path());
    world.panel.offered.get_mut(2).unwrap().headline = b"Work toward a goal".as_slice().into();
    world.panel.offered.get_mut(2).unwrap().line = Some(b"Here are the engine's exact words.".as_slice().into());
    world.publish_panel();
    world.select(b"Work toward a goal");
    world.panel.offered = List::from_boxed(Box::new([
        world.panel.offered.get(1).unwrap().clone(),
        world.panel.offered.get(2).unwrap().clone(),
        world.panel.offered.get(0).unwrap().clone(),
    ]));
    world.publish_panel();
    for browser in [true, false] {
        let view = view(&world.root, browser);
        let tree = view.tree();
        let tabs = super::styled(tree, crate::look::CATALOGUE_TABS);
        let selected = super::named(tabs, Role::Tab, b"Work toward a goal");
        assert_eq!(selected.states.as_slice(), &[skein_ui::State::Selected]);
        assert!(selected.styles.as_slice().contains(&crate::look::CATALOGUE_SELECTED));
        let pane = super::styled(tree, crate::look::CATALOGUE_PANE);
        super::named(if browser { pane } else { tabs }, Role::Paragraph, b"Here are the engine's exact words.");
        assert_eq!(f::find(tree, Role::Paragraph, b"An unselected way's line.").is_some(), !browser);
        assert!(!tree.nodes().iter().any(|n| n.styles.as_slice().contains(&crate::look::WAY_RAIL)));
        assert!(!pane.iter().any(|n| n.drawing.is_some()));
        assert_eq!(f::find(tree, Role::Button, b"Move goal earlier").is_some(), !browser);
    }
    world.panel.offered.swap_remove(1).unwrap();
    world.publish_panel();
    let page = view(&world.root, true);
    let tab = super::named(super::styled(page.tree(), crate::look::CATALOGUE_TABS), Role::Tab, MILESTONE);
    assert!(tab.states.as_slice().contains(&skein_ui::State::Selected));
}

#[test]
fn the_long_way_headline_is_whole_in_name_and_hover_text() {
    const HEADLINE: &[u8] = b"Make a change with another pair of eyes, then check it again before landing it where the whole team can read it";
    let mut world = World::open(Some(w::WrittenDefault { key: None }));
    world.panel.offered.get_mut(0).unwrap().headline = HEADLINE.into();
    world.publish_panel();
    let page = view(&world.root, true);
    let tabs = super::styled(page.tree(), crate::look::CATALOGUE_TABS);
    let headline = super::named(tabs, Role::Tab, HEADLINE);
    assert_eq!(headline.hint.as_deref(), Some(HEADLINE));
}

#[test]
fn the_long_way_line_is_whole_in_name_and_in_the_browsers_hover_text() {
    const LINE: &[u8] = b"Design first, then build each goal on its own branch, have it reviewed twice, and land it once its checks pass.";
    let mut world = World::open(Some(w::WrittenDefault { key: None }));
    let first = world.panel.offered.get_mut(0).unwrap();
    first.line = Some(LINE.into());
    let tab = if first.headline.is_empty() { first.name.clone() } else { first.headline.clone() };
    world.publish_panel();
    world.select(&tab);
    for browser in [true, false] {
        let page = view(&world.root, browser);
        let around =
            super::styled(page.tree(), if browser { crate::look::CATALOGUE_PANE } else { crate::look::CATALOGUE_TABS });
        let line = super::named(around, Role::Paragraph, LINE);
        assert!(line.styles.as_slice().contains(&crate::look::CATALOGUE_LINE));
        assert_eq!(line.hint.as_deref(), if browser { Some(LINE) } else { None });
    }
}

fn gallery(name: &[u8], kind: w::GalleryKind, needs: Option<&[u8]>) -> w::GalleryRow {
    w::GalleryRow {
        name: name.into(),
        kind,
        line: b"Gallery words.".as_slice().into(),
        needs: needs.map(Box::<[u8]>::from),
        files: List::with_capacity(0),
        path: None,
    }
}

#[test]
fn catalogue_buttons_draw_their_bound_labels_once() {
    use pages::project_ways::Act as Edit;
    const HOTFIX: &[u8] = b"hotfix";
    let mut world = World::open_with_home(&f::domain_limits());
    world.panel.offered.get_mut(0).unwrap().exit = Some(w::ExitKind::Landing);
    world.panel.gallery = List::from_boxed(Box::new([gallery(HOTFIX, w::GalleryKind::Way, None)]));
    world.publish_panel();
    world.select(GOAL);
    {
        let mut page = view(&world.root, false);
        for (label, act) in [
            (b"Change".as_slice(), Edit::Change { name: GOAL.into(), words: GOAL_CHANGE_PROMPT.into() }),
            (b"Remove", Edit::Remove { name: GOAL.into() }),
            (b"Add", Edit::Add { name: HOTFIX.into() }),
        ] {
            let button = super::named(page.tree().nodes(), Role::Button, label);
            let id = button.id;
            // A named button already draws its name; an extra run also draws in the browser.
            assert_eq!(f::nodes_text(super::subtree(page.tree(), button)).as_ref(), b"", "{label:?}");
            assert_eq!(
                crate::act(&mut page, id, Act::Press),
                Some(d::Action::Pages(pages::Act::WaysEdit { project: f::PROJECT, act }))
            );
        }
        {
            let printed = super::super::home::printed(&page);
            let printed = core::str::from_utf8(&printed).unwrap();
            for label in ["Change", "Remove", "Add", "Move goal earlier"] {
                assert_eq!(printed.lines().filter(|line| line.ends_with(&format!("] {label}"))).count(), 1, "{label}");
            }
        }
    }
}

#[test]
fn the_gallery_lists_its_kinds_and_marks_a_named_addition_pending() {
    let mut world = World::open(Some(w::WrittenDefault { key: None }));
    world.panel.own.repository = Some(b"acme/shop".as_slice().into());
    world.panel.own_ways = false;
    world.panel.gallery = List::from_boxed(Box::new([
        gallery(CHANGE, w::GalleryKind::Way, None),
        gallery(b"hotfix", w::GalleryKind::Way, None),
        gallery(b"fast", w::GalleryKind::Defaults, None),
        gallery(b"review", w::GalleryKind::Floor, None),
        gallery(b"librarian", w::GalleryKind::Grant, None),
        gallery(b"held", w::GalleryKind::Way, Some(b"Needs a model")),
    ]));
    world.publish_panel();
    let page = view(&world.root, false);
    let tree = page.tree();
    super::named(tree.nodes(), Role::Text, b"the 3 that come with temper");
    let gallery = super::styled(tree, crate::look::CATALOGUE_GALLERY);
    let names: Vec<_> = gallery
        .iter()
        .filter(|n| n.styles.as_slice().contains(&crate::look::CATALOGUE_NAME))
        .map(|n| n.name.as_deref().unwrap())
        .collect();
    assert_eq!(names, [b"hotfix".as_slice(), b"fast", b"review", b"librarian", b"held"]);
    for words in [b"sets defaults".as_slice(), b"sets the floor", b"a standing role's grant", b"Needs a model"] {
        super::named(gallery, Role::Text, words);
    }
    assert_eq!(gallery.iter().filter(|node| node.role == Role::Button).count(), 1);
    let clean = super::styled(tree, crate::look::CATALOGUE_FOOT);
    assert!(
        f::nodes_text(clean).starts_with(b"Nothing is written to acme/shop until you add, change or remove a way.")
    );
    let (_, batch, _) = world.draft(b"Add");
    assert_eq!(batch.offer.last().unwrap().as_ref(), b"hotfix");
    let page = view(&world.root, false);
    let gallery = super::styled(page.tree(), crate::look::CATALOGUE_GALLERY);
    super::named(gallery, Role::Text, b"Added");
    assert!(!gallery.iter().any(|node| node.role == Role::Button));
    let foot = super::styled(page.tree(), crate::look::CATALOGUE_FOOT);
    assert!(f::nodes_text(foot).starts_with(b"hotfix added. temper writes it as one change to acme/shop"));
}

#[test]
fn the_removed_way_keeps_its_tab_and_the_last_exit_has_a_named_guard() {
    let mut world = World::open(Some(w::WrittenDefault { key: None }));
    let landing = world.panel.offered.get_mut(0).unwrap();
    landing.exit = Some(w::ExitKind::Landing);
    landing.takes = List::from_boxed(Box::new([w::ExitTake::Diff]));
    world.panel.offered.get_mut(2).unwrap().line = Some(b"Goal line".as_slice().into());
    world.publish_panel();
    let page = view(&world.root, false);
    let remove = super::named(page.tree().nodes(), Role::Button, b"Remove");
    assert!(remove.states.as_slice().contains(&skein_ui::State::Disabled));
    assert_eq!(remove.description.as_deref(), Some(b"A chat needs at least one way to offer".as_slice()));
    world.select(GOAL);
    let (read, batch, _) = world.draft(b"Remove");
    world.preview(read, &batch, None);
    let page = view(&world.root, false);
    let tab = super::named(page.tree().nodes(), Role::Tab, GOAL);
    assert!(tab.states.as_slice().contains(&skein_ui::State::Selected));
    let pill = super::named(super::subtree(page.tree(), tab), Role::Text, b"removed");
    assert!(pill.styles.as_slice().contains(&crate::look::CATALOGUE_PILL));
    let selected_way = super::styled(page.tree(), crate::look::CATALOGUE_PANE);
    assert!(
        super::named(super::styled(page.tree(), crate::look::CATALOGUE_TABS), Role::Paragraph, b"Goal line")
            .styles
            .as_slice()
            .contains(&crate::look::CATALOGUE_REMOVED)
    );
    super::named(selected_way, Role::Button, b"Put back");
}

#[test]
fn change_opens_a_new_chat_without_sending_or_writing() {
    let mut limits = f::domain_limits();
    limits.client.domain.long_text = u32::try_from(GOAL_CHANGE_PROMPT.len()).expect("the prompt fits the composer");
    let mut world = World::open_with_home(&limits);
    world.select(GOAL);
    let mut out = world.press(b"Change");
    assert_eq!(out.pop(), Some(d::Request::Show { address: Address::NewChat, replace: false }));
    assert!(out.is_empty(), "Change only requests navigation");
    let out = world.step(d::Event::Went { place: d::Place::Address(Address::NewChat) });
    assert_unsent(&out);
    let chats = world.root.pages().chats().unwrap();
    assert_eq!(chats.words.as_ref(), GOAL_CHANGE_PROMPT);
    assert!(chats.start.is_none());
}

fn assert_unsent(out: &Queue<d::Request>) {
    for request in out {
        if let d::Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Send { .. } } } = request {
            panic!("Opening NewChat sent a request instead of prefilling the composer");
        }
    }
}

const START_WITH_WORDS: &[u8] = b"Start a chat with these words";

#[test]
fn a_chat_handoff_prefills_the_new_composer_without_sending() {
    use crate::tests::views::{HANDOFF, handoff_root};
    for document in [false, true] {
        let root = handoff_root(document, Some(super::forges(true)));
        assert_handoff(root, None, HANDOFF);
    }
}

#[test]
fn ask_temper_hands_starting_a_prover_to_the_project_chat() {
    const ASKED: &[u8] = b"start a prover";
    const WORDS: &[u8] = b"Help me start a prover. Agree on its brief and budget with me, then write .temper/roles/prover.toml and .temper/charters/prover.md and offer the change to land.";
    let reply =
        [b"Start a chat with these words to work on the role in the project's copy.\n\n```chat\n", WORDS, b"\n```"]
            .concat();
    let root = crate::tests::views::handoff_reply(ASKED, &reply, super::forges(true));
    let task = root.pages().chat().unwrap().task(root.client()).unwrap();
    assert!(task.proposals.is_empty(), "the reply makes no proposal");
    assert_handoff(root, Some(ASKED), WORDS);
}

fn assert_handoff(mut root: d::Domain, asked: Option<&[u8]>, words: &[u8]) {
    let mut limits = f::domain_limits();
    limits.client.domain.long_text = u32::try_from(words.len()).unwrap();
    let mut page = f::browser_page_view(&root);
    let tree = page.tree();
    let quote = super::named(tree.nodes(), Role::Quote, words);
    if let Some(asked) = asked {
        let log = super::named(tree.nodes(), Role::Log, b"Conversation");
        let before_quote = super::subtree(tree, log).split(|node| node.id == quote.id).next().unwrap();
        assert!(skein_lib::bytes::find(&f::nodes_text(before_quote), asked).is_some(), "the person asks first");
    }
    assert_eq!(f::nodes_text(super::subtree(tree, quote)).as_ref(), words);
    let link = super::named(tree.nodes(), Role::Link, START_WITH_WORDS).id;
    let action = crate::act(&mut page, link, Act::Press).expect("the link hands off words");
    let mut out = super::event_in(&mut root, d::Event::Act { action }, &limits);
    assert_eq!(out.pop(), Some(d::Request::Show { address: Address::NewChat, replace: false }));
    assert!(out.is_empty());
    let out = super::event_in(&mut root, d::Event::Went { place: d::Place::Address(Address::NewChat) }, &limits);
    assert_unsent(&out);
    let chats = root.pages().chats().unwrap();
    assert_eq!(root.pages().project(), Some(f::PROJECT));
    assert_eq!(chats.words.as_ref(), words);
    assert!(chats.start.is_none());
}

#[test]
fn a_chat_handoff_without_a_home_only_quotes_the_words() {
    use crate::tests::views::{HANDOFF, handoff_root};
    for document in [false, true] {
        for forges in [None, Some(super::forges(false))] {
            let root = handoff_root(document, forges);
            let page = f::browser_page_view(&root);
            super::named(page.tree().nodes(), Role::Quote, HANDOFF);
            assert!(f::find(page.tree(), Role::Link, START_WITH_WORDS).is_none());
        }
    }
}

#[test]
fn the_keep_refusal_stays_local_and_later_is_offered_without_changes() {
    let mut world = World::open(Some(w::WrittenDefault { key: None }));
    world.panel.own_ways = false;
    world.publish_panel();
    let page = view(&world.root, false);
    super::named(page.tree().nodes(), Role::Button, b"Later");
    super::named(page.tree().nodes(), Role::Button, b"Keep these");
    let mut out = world.press(b"Keep these");
    let mut stored = event(&mut world.root, d::Event::Client { event: jig_client::Event::Stored });
    while let Some(request) = stored.pop() {
        out.push(request);
    }
    let attempt =
        out.iter()
            .find_map(|request| {
                if let d::Request::Unlinked {
                    request:
                        UnlinkedRequest::Down { down: Down::Send { attempt, request: Ask::Family { record, .. }, .. } },
                } = request
                    && let w::Request::Dismiss(_) =
                        wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request
                {
                    Some(*attempt)
                } else {
                    None
                }
            })
            .expect("Keep these asks for its dismissal");
    world.answer(attempt, w::Outcome::Unknown);
    let page = view(&world.root, false);
    super::named(page.tree().nodes(), Role::Paragraph, b"temper couldn't keep that. Try again.");
    super::named(page.tree().nodes(), Role::Button, b"Keep these");
}

#[test]
fn a_fresh_settings_visit_links_to_the_live_written_change_without_a_keyed_receipt() {
    let mut world = World::open(Some(w::WrittenDefault { key: None }));
    world.writing(VISIBLE_CHANGE);
    event(&mut world.root, d::Event::Went { place: d::Place::Address(Address::Ask { project: f::PROJECT }) });
    event(&mut world.root, d::Event::Went { place: d::Place::Address(Address::Settings { project: f::PROJECT }) });
    let mut view = view(&world.root, false);
    super::named(view.tree().nodes(), Role::Paragraph, b"Change how work runs");
    let id = f::find(view.tree(), Role::Link, REVIEW).expect("the ways watch names its live change");
    assert_eq!(
        crate::act(&mut view, id, Act::Press),
        Some(d::Action::Pages(pages::Act::Go { address: Address::Task { task: VISIBLE_CHANGE } }))
    );
}

#[test]
fn a_delivered_watch_without_a_catalogue_says_it_cannot_be_read() {
    let mut world = World::open(None);
    world.panel.offered.clear();
    world.publish_panel();
    for browser in [true, false] {
        let view = view(&world.root, browser);
        super::named(view.tree().nodes(), Role::Heading { level: 2 }, b"In acme");
        super::named(view.tree().nodes(), Role::Paragraph, b"The ways can't be read now.");
        assert!(f::find(view.tree(), Role::Tabs, b"In acme").is_none());
    }
}

#[test]
fn a_matching_preview_projects_its_selected_headline_line_and_path() {
    use w::{Actor, PathStep};

    let mut world = World::open(Some(w::WrittenDefault { key: None }));
    let (read, batch, _) = world.draft(b"Move goal earlier");
    let mut ways = List::from_boxed(batch.offer.iter().map(|name| row(name)).collect());
    let goal = ways.get_mut(1).unwrap();
    goal.headline = b"Preview's goal".as_slice().into();
    goal.line = Some(b"Only the batch's line.".as_slice().into());
    let stops = [
        (Actor::Person, PathStep::Ask, b"you talk".as_slice()),
        (Actor::Agent, PathStep::Plan, b"plan"),
        (Actor::Agent, PathStep::ProduceMany, "build ×n".as_bytes()),
        (Actor::Code, PathStep::Check, b"CI"),
        (Actor::Bar, PathStep::Branch, b"release/next"),
    ];
    goal.path = Some(w::BranchPath {
        repository: None,
        branch: b"release/next".as_slice().into(),
        gathered: Some(w::Gathered { first: 1, end: 4, recipe: b"build-goal".as_slice().into() }),
        stops: List::from_boxed(
            stops
                .iter()
                .cloned()
                .map(|(actor, step, words)| w::Stop {
                    actor,
                    step,
                    words: words.into(),
                    needed: false,
                    over: Box::default(),
                    opens: w::Opens::Nothing,
                    card: w::Card {
                        name: Box::default(),
                        who: Box::default(),
                        line: None,
                        facts: List::with_capacity(0),
                    },
                })
                .collect(),
        ),
    });
    let answer = w::WaysBatchAnswer { ways, exits: List::with_capacity(0), faults: List::with_capacity(0), past: 0 };
    up(
        &mut world.root,
        Up::ReadDone {
            read,
            result: Readout::Family { family: wire::FORGE, record: Some(answer.encode(&w::CEILINGS).unwrap()) },
        },
    );
    {
        let view = view(&world.root, false);
        let tree = view.tree();
        let selected = super::named(super::styled(tree, crate::look::CATALOGUE_TABS), Role::Tab, b"Preview's goal");
        assert!(selected.states.as_slice().contains(&skein_ui::State::Selected));
        let container = crate::look::CATALOGUE_TABS;
        super::named(super::styled(tree, container), Role::Paragraph, b"Only the batch's line.");
        let pane = super::styled(tree, crate::look::CATALOGUE_PANE);
        let figure = pane
            .iter()
            .find(|node| node.styles.as_slice().contains(&crate::look::WAY_RAIL_FIGURE))
            .expect("the rail is in the preview's pane");
        let drawing = figure.drawing.as_ref().expect("preview path draws a rail");
        let mut scene = skein_ui::scene::Scene::new(&view.limits().tree);
        assert!(crate::paths::draw_any(drawing.kind, &drawing.data, 720, 0, &mut scene));
        assert_eq!((scene.width(), scene.height()), (Some(972), Some(186)));
        let band = (0..u32::try_from(scene.marks().len()).expect("scene size"))
            .find(|at| scene.styles(*at).contains(&crate::look::WAY_RAIL_BAND_WORDS))
            .expect("the batch's gathered band reaches the drawing");
        assert_eq!(scene.data(band), "BUILD-GOAL ×n · at once".as_bytes());
        let fallback = super::subtree(tree, figure);
        super::named(fallback, Role::List, b"The way a change goes");
        for (actor, _, words) in &stops {
            if *actor == Actor::Bar {
                assert!(f::nodes_text(fallback).ends_with(words));
            } else {
                super::named(fallback, Role::Disclosure, words);
            }
        }
    }
}

#[test]
fn browser_opens_a_read_only_carousel_without_a_request() {
    let mut world = World::open(Some(w::WrittenDefault { key: None }));
    let mut example = gallery(b"hotfix", w::GalleryKind::Way, None);
    example.path = Some(super::path());
    world.panel.gallery = List::from_boxed(Box::new([
        gallery(CHANGE, w::GalleryKind::Way, None),
        example,
        gallery(b"standing-triage", w::GalleryKind::Grant, None),
    ]));
    world.publish_panel();
    let mut page = view(&world.root, true);
    let tree = page.tree();
    assert!(f::find(tree, Role::Dialog, b"Examples").is_none());
    for removed in [b"Change".as_slice(), b"Remove", b"Keep these", b"Add", b"Describe a way"] {
        assert!(f::find(tree, Role::Button, removed).is_none());
    }
    let card = f::find(tree, Role::Button, b"Examples").expect("one card opens the examples");
    let action = crate::act(&mut page, card, Act::Press).expect("bound examples card");
    assert!(world.step(d::Event::Act { action }).is_empty(), "opening only changes the local view");
    let mut page = view(&world.root, true);
    let tree = page.tree();
    let dialog = super::named(tree.nodes(), Role::Dialog, b"Examples");
    assert!(dialog.states.as_slice().contains(&skein_ui::State::FoldsAway));
    let dialog = super::subtree(tree, dialog);
    let slides: Vec<_> = dialog.iter().filter(|n| n.styles.as_slice().contains(&crate::look::GALLERY_SLIDE)).collect();
    assert_eq!(
        slides.iter().map(|n| n.name.as_deref().unwrap()).collect::<Vec<_>>(),
        [b"hotfix".as_slice(), b"standing-triage"]
    );
    let hotfix = super::subtree(tree, slides[0]);
    super::named(hotfix, Role::List, b"The way a change goes");
    let grant = super::subtree(tree, slides[1]);
    super::named(grant, Role::Text, b"for a standing role");
    assert!(!grant.iter().any(|n| n.role == Role::List));
    assert!(f::find(tree, Role::Button, b"Add").is_none());
    let close = f::find(tree, Role::Button, b"Close").expect("the sheet's close control");
    let action = crate::act(&mut page, close, Act::Press).expect("bound close control");
    assert!(world.step(d::Event::Act { action }).is_empty(), "closing stays local too");
    assert!(f::find(view(&world.root, true).tree(), Role::Dialog, b"Examples").is_none());
}

/// The stops of an offered way, as the engine words them.
fn stops(words: &[(w::Actor, w::PathStep, &str)]) -> w::BranchPath {
    w::BranchPath {
        gathered: None,
        repository: None,
        branch: b"main".as_slice().into(),
        stops: List::from_boxed(
            words
                .iter()
                .map(|(actor, step, words)| w::Stop {
                    actor: actor.clone(),
                    step: step.clone(),
                    words: words.as_bytes().into(),
                    needed: false,
                    over: Box::default(),
                    opens: w::Opens::Nothing,
                    card: w::Card {
                        name: Box::default(),
                        who: Box::default(),
                        line: None,
                        facts: List::with_capacity(0),
                    },
                })
                .collect(),
        ),
    }
}

fn offered(name: &[u8], headline: &[u8], line: &[u8], path: w::BranchPath) -> w::WayRow {
    w::WayRow {
        headline: headline.into(),
        line: Some(line.into()),
        exit: Some(w::ExitKind::Landing),
        path: Some(path),
        ..row(name)
    }
}

fn is_named(nodes: &[skein_ui::Node], role: Role, name: &[u8]) -> bool {
    nodes.iter().any(|node| node.role == role && node.name.as_deref() == Some(name))
}

/// The one rail the selected way draws: its headline, one figure without acts, one item for each stop.
fn assert_rail(tree: &skein_ui::Tree, row: &w::WayRow) {
    let pane = super::styled(tree, crate::look::CATALOGUE_PANE);
    assert_eq!(pane[0].name.as_deref(), Some(row.headline.as_ref()));
    let rails: Vec<_> =
        tree.nodes().iter().filter(|node| node.styles.as_slice().contains(&crate::look::WAY_RAIL_FIGURE)).collect();
    let figure = super::styled(tree, crate::look::WAY_RAIL_FIGURE);
    assert_eq!(rails, [&figure[0]], "only the selected way draws a rail");
    assert!(figure[0].drawing.is_some());
    assert!(figure.iter().all(|node| node.binding.is_none()), "no project acts in the rail");
    let list = super::named(figure, Role::List, b"The way a change goes");
    let list = super::subtree(tree, list);
    let path = row.path.as_ref().expect("the engine draws this way");
    let items: Vec<_> = list.iter().enumerate().filter(|(_, node)| node.role == Role::Item).collect();
    assert_eq!(items.len(), path.stops.as_slice().len());
    for ((at, item), stop) in items.into_iter().zip(&path.stops) {
        let item = list
            .get(at..)
            .and_then(|rest| rest.get(..usize::try_from(item.size).unwrap()))
            .expect("the item's subtree");
        if stop.actor == w::Actor::Bar {
            assert_eq!(f::nodes_text(item).as_ref(), stop.words.as_ref());
        } else {
            let label = item
                .iter()
                .find(|node| node.role == Role::Disclosure)
                .and_then(|node| node.name.as_deref())
                .expect("a stop's disclosure");
            let suffix = label.strip_prefix(stop.words.as_ref()).expect("the engine's words at this stop");
            assert!(suffix.is_empty() || suffix.starts_with(b" ("), "only small words can follow a label");
        }
    }
}

#[test]
fn the_selected_way_draws_one_rail_of_the_engines_stops_and_a_swap_replaces_it() {
    use w::{
        Actor::{Agent, Bar, Code, Person},
        PathStep as S,
    };
    let with_checks = stops(&[
        (Person, S::Ask, "you talk"),
        (Agent, S::Produce, "it makes"),
        (Code, S::Check, "CI"),
        (Person, S::Approve, "you accept"),
        (Code, S::Verify, "slow checks"),
        (Bar, S::Branch, "main"),
    ]);
    let without_checks = stops(&[
        (Person, S::Ask, "you talk"),
        (Agent, S::Produce, "it makes"),
        (Person, S::Approve, "you accept"),
        (Bar, S::Branch, "main"),
    ]);
    let change = stops(&[(Person, S::Ask, "you talk"), (Agent, S::Produce, "it makes"), (Bar, S::Branch, "main")]);
    for (what, land_path, may_change) in [
        ("with checks", with_checks.clone(), true),
        ("without checks", without_checks, true),
        ("for a member", with_checks, false),
    ] {
        let mut world = World::open_offering(List::from_boxed(Box::new([
            offered(b"land", b"Land a change", b"Hand in code and land it.", land_path),
            offered(b"change", b"Change how work runs", b"Talk first, then review.", change.clone()),
        ])));
        world.panel.may_change = may_change;
        world.publish_panel();
        let first = world.panel.offered.get(0).unwrap().clone();
        let next = world.panel.offered.get(1).unwrap().clone();
        // With nothing pressed, the first offered way is the selected one and draws the rail.
        let page = view(&world.root, true);
        assert_rail(page.tree(), &first);
        let tabs = |tree: &skein_ui::Tree, row: &w::WayRow| {
            super::named(tree.nodes(), Role::Tab, &row.headline).states.as_slice().contains(&skein_ui::State::Selected)
        };
        assert!(tabs(page.tree(), &first), "{what}: the first way's tab is selected by default");
        assert!(!tabs(page.tree(), &next), "{what}: the second way's tab is not");
        world.select(&first.headline);
        let page = view(&world.root, true);
        let tree = page.tree();
        assert_rail(tree, &first);
        // No stock way is offered to take, and a member has no act on the ways at all.
        for name in [b"Use this".as_slice(), b"Keep it"] {
            assert!(!is_named(tree.nodes(), Role::Button, name), "{what}: no {}", String::from_utf8_lossy(name));
        }
        assert!(!is_named(tree.nodes(), Role::List, b"Stock ways:"), "{what}");
        assert!(!is_named(tree.nodes(), Role::Menu, b"Stock ways"), "{what}");
        // Selecting the next way swaps the one rail, whole, and no local card of the former rail carries over.
        let before = super::styled(tree, crate::look::WAY_RAIL_FIGURE)[0].drawing.clone();
        let slot = |tree: &skein_ui::Tree| {
            super::styled(tree, crate::look::CATALOGUE_PANE)
                .iter()
                .find(|node| node.role == Role::Slot && node.key.is_some())
                .expect("the selected rail has a keyed slot")
                .key
        };
        let keyed = slot(tree);
        world.select(&next.headline);
        let page = view(&world.root, true);
        let tree = page.tree();
        assert_rail(tree, &next);
        assert_ne!(super::styled(tree, crate::look::WAY_RAIL_FIGURE)[0].drawing, before, "{what}: the figure swaps");
        assert_ne!(slot(tree), keyed, "{what}: the former rail's local card does not carry over");
        let tab = super::named(tree.nodes(), Role::Tab, &next.headline);
        assert!(tab.states.as_slice().contains(&skein_ui::State::Selected));
        let moves = view(&world.root, false).tree().nodes().iter().any(|node| {
            node.role == Role::Button
                && node.name.as_deref().is_some_and(|name| name.starts_with(b"Move ") && name.ends_with(b" earlier"))
        });
        assert_eq!(moves, may_change, "{what}: only who may change the ways can reorder them");
        // A terminal keeps every offered way's line row, each after its headline and in order.
        let terminal = view(&world.root, false);
        let mut print = skein_ui_text::Print::new(&terminal.limits().tree).expect("terminal print bounds");
        skein_ui_text::render(terminal.tree(), b"temper", None, &mut print);
        let mut output = core::str::from_utf8(print.text.as_slice()).expect("printed words");
        for row in &world.panel.offered {
            let headline = core::str::from_utf8(&row.headline).unwrap();
            let line = core::str::from_utf8(row.line.as_deref().unwrap()).unwrap();
            let (_, after) = output.split_once(headline).expect("the offered headline is printed in order");
            let (_, after) = after.split_once('\n').expect("the end of the tab's line");
            output = after.trim_start().strip_prefix(line).expect("the offered way's line follows its headline");
        }
    }
}
