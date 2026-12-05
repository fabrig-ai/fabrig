//! How work runs' live order edit, preview and Save controls.
use super::{Act, Address, Down, List, Queue, Role, Token, Up, c, d, event, f, pages, up, view, w, wire};
use jig_client::{Answered, Ask, Family, Readable, Readout, Retry, UnlinkedRequest};
use skein_lib::{RequestEnvelope, RequestKey};
use w::Record;

const CHANGE: &[u8] = b"change";
const GOAL: &[u8] = b"goal";
const MILESTONE: &[u8] = b"milestone";
const REVIEW: &[u8] = b"Review the change";
const SAVE: &[u8] = b"Save";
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
        let address = Address::Settings { project: f::PROJECT };
        let (mut root, ..) = f::root_at_with_values(
            Address::Team { project: f::PROJECT, role: None },
            &f::domain_limits(),
            b"acme",
            None,
            None,
            None,
            Some(&[]),
            false,
        );
        up(&mut root, Up::FamilyServed { family: wire::FORGE, served: true });
        let out = event(&mut root, d::Event::Went { place: d::Place::Address(address) });
        let wanted = pages::project_ways::watch(f::PROJECT, &f::domain_limits().forge).unwrap();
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
            offered: List::from_boxed(Box::new([row(CHANGE), row(MILESTONE), row(GOAL)])),
            gallery: List::with_capacity(0),
            writing: None,
            own_ways: true,
            written_default,
            classes: None,
        };
        let mut world = Self { root, watch, panel };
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

    fn press(&mut self, name: &[u8]) -> Queue<d::Request> {
        let mut view = view(&self.root, true);
        let id = f::find(view.tree(), Role::Button, name).expect("reachable How work runs button");
        let action = crate::act(&mut view, id, Act::Press).expect("button bound to a page act");
        event(&mut self.root, d::Event::Act { action })
    }

    fn draft(&mut self, button: &[u8]) -> (Token, w::WaysBatchRead, Box<[u8]>) {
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
        let reply = w::WaysBatchAnswer { ways, faults: List::with_capacity(0), past: 0, exits: List::with_capacity(0) };
        up(
            &mut self.root,
            Up::ReadDone {
                read,
                result: Readout::Family { family: wire::FORGE, record: Some(reply.encode(&w::CEILINGS).unwrap()) },
            },
        );
    }

    fn save(&mut self) -> (Token, RequestKey, Box<[u8]>) {
        let mut out = self.press(SAVE);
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
    let leaves = super::children(super::subtree(tree, paragraph));
    assert_eq!(leaves.len(), 1);
    let leaf = leaves.first().unwrap();
    assert_eq!(leaf.role, Role::Text);
    assert_eq!(leaf.text.len(), 1);
    assert_eq!(leaf.text.get(0).unwrap().text.as_ref(), words);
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
    let world = World::open(None);
    let view = view(&world.root, true);
    assert!(f::find(view.tree(), Role::Text, GOAL).is_some());
    assert!(f::find(view.tree(), Role::Button, b"Move goal earlier").is_none());
    assert!(f::find(view.tree(), Role::Button, SAVE).is_none());
}

#[test]
fn a_pushed_save_names_its_branch_and_landing_instruction() {
    let mut world = World::open(Some(w::WrittenDefault { key: None }));
    let (attempt, key) = submit(&mut world, b"Move goal earlier");
    world.answer(attempt, push(BRANCH));
    receipt(&view(&world.root, true), PUSHED);

    let (attempt, next_key) = submit(&mut world, b"Move milestone earlier");
    assert_ne!(key, next_key);
    world.answer(attempt, push(NEXT_BRANCH));
    world.writing(VISIBLE_CHANGE);
    let view = view(&world.root, true);
    receipt(&view, NEXT_PUSHED);
    assert!(f::find(view.tree(), Role::Paragraph, PUSHED).is_none());
    assert!(f::find(view.tree(), Role::Link, REVIEW).is_none());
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
    for browser in [false, true] {
        receipt(&view(&world.root, browser), &words);
    }
}

#[test]
fn an_opened_save_links_to_its_admitted_change() {
    let mut world = World::open(Some(w::WrittenDefault { key: None }));
    let (attempt, _) = submit(&mut world, b"Move goal earlier");
    world.answer(attempt, w::Outcome::Opened(w::Opened { task: SAVED_CHANGE }));
    world.writing(VISIBLE_CHANGE);
    let mut view = view(&world.root, true);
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
    let view = view(&world.root, true);
    assert!(f::find(view.tree(), Role::Paragraph, PREVIEW_FAULT).is_some());
    assert!(f::find(view.tree(), Role::Button, SAVE).is_none());
    no_success(&view);
}

#[test]
fn a_pending_save_draws_no_success() {
    let mut world = World::open(Some(w::WrittenDefault { key: None }));
    let (attempt, _) = submit(&mut world, b"Move goal earlier");
    up(&mut world.root, Up::Answer { attempt, envelope: RequestEnvelope::Again, why: Some(Retry::Busy), answer: None });
    world.writing(VISIBLE_CHANGE);
    let pending = view(&world.root, true);
    assert!(f::find(pending.tree(), Role::Paragraph, "Saving ways…".as_bytes()).is_some());
    no_success(&pending);
}

#[test]
fn a_refused_save_draws_its_fault_and_no_success() {
    let mut world = World::open(Some(w::WrittenDefault { key: None }));
    let (attempt, _) = submit(&mut world, b"Move goal earlier");
    world.answer(
        attempt,
        w::Outcome::WaysRefused(w::WaysRefused { faults: List::from_boxed(Box::new([WRITE_FAULT.into()])), past: 0 }),
    );
    let refused = view(&world.root, true);
    assert!(f::find(refused.tree(), Role::Paragraph, WRITE_FAULT).is_some());
    no_success(&refused);
}
