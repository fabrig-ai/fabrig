//! What needs Home and the engine joined: a restart keeps the status rows and the Skip a person made, and a
//! small client shares every piece the engine's changes document names.
//! The rest of Home's status is told by the kit's stories (`temper-engine-kit-world`) and the client's step tests.
use jig_client::Key;
use jig_client_kit::harness::{App, ClientId, Duty, Front};
use skein_lib::{Duration, Env, Queue, Time, Wall};
use temper_client_domain::{
    Action, Address, Event, Request,
    forge::dismissed::{self, PersonFact},
    forge::status,
    owner::Owner,
    pages::{
        Act,
        home::{self, Facts, Status},
    },
};
use temper_client_protocol_wire::v1 as w;
use temper_client_world::{
    app::{Root, Temper},
    fixtures,
    front::Joint,
};
use temper_engine_domain::{Key as StoreKey, Record};
use temper_engine_domain_forge as forge;

const CLIENT: ClientId = ClientId(0);
const PROJECT: u32 = 1;
const PUMP_ROUNDS: usize = 32;
// Bounds immediate forge progression; no real clock or poll wait is needed.
const LANDING_ROUNDS: usize = 200;
const OFFLINE: Duration = Duration::from_millis(30);

struct Probe {
    root: Root,
    out: Queue<Request>,
    looks: Vec<u32>,
}

struct Story {
    front: Joint,
    probes: Vec<Probe>,
    env: Env<temper_client_domain::Limits>,
}

impl Story {
    fn with_front(limits: &temper_client_domain::Limits, front: Joint) -> Self {
        Self { front, probes: Vec::new(), env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits } }
    }

    fn client(&mut self, party: u64, address: Address) -> ClientId {
        let who = ClientId(self.probes.len());
        self.front.bind(who, party);
        let root = Root::Person(Box::new(temper_client_domain::unlinked(&self.env.limits, fixtures::SEED)));
        self.probes.push(Probe { root, out: Queue::uncapped(), looks: Vec::new() });
        self.event(who, Temper::start(address, Vec::new(), 0));
        who
    }

    fn with_landing() -> Self {
        // Leave room for the Changes watch alongside the other Home watches.
        let limits = fixtures::domain_limits();
        Self::with_front(&limits, Joint::with_status_landing(fixtures::SEED, limits))
    }

    fn begin_landing(&mut self) -> u64 {
        let change = self.front.begin_status_landing();
        self.pump();
        change
    }

    fn land(&mut self) {
        let change = self.begin_landing();
        self.complete_landing(change);
    }

    fn complete_landing(&mut self, change: u64) {
        self.finish_landing(change, change);
        let Record::Forge { row } = self
            .front
            .engine
            .store
            .rows
            .get(&StoreKey::Forge(forge::Key::ProjectFacts { project: PROJECT }))
            .expect("the landing committed project facts")
        else {
            panic!("forge facts")
        };
        let forge::Stored::ProjectFacts(row) = row.as_ref() else { panic!("project facts row") };
        assert_eq!(row.landed, 1, "the real landing counted once");
        assert!(
            self.front.engine.store.rows.values().any(|record| {
                matches!(record, Record::Forge { row } if matches!(row.as_ref(),
                forge::Stored::LandingLog(log) if log.landings.iter()
                    .any(|landing| landing.changes.iter().any(|member| member.task == change))))
            }),
            "the real landing log holds the change"
        );
    }

    fn advance_landing(&mut self, root: u64) {
        self.front.approve_status_landing(root);
        self.after(self.front.engine.env.limits.forge.client.poll);
    }

    fn finish_landing(&mut self, root: u64, change: u64) {
        for _ in 0..LANDING_ROUNDS {
            self.advance_landing(root);
            if self.front.engine.task(change).is_none() {
                return;
            }
        }
        panic!("change {change} did not land: {:?}", self.front.engine.store.change(change));
    }

    fn event(&mut self, who: ClientId, event: temper_client_world::app::Event) {
        let probe = &mut self.probes[who.0];
        Temper::step(&mut probe.root, &self.env, event, &mut probe.out);
        self.pump();
    }

    fn pump(&mut self) {
        for _ in 0..PUMP_ROUNDS {
            let mut worked = false;
            for (index, probe) in self.probes.iter_mut().enumerate() {
                Temper::take(&mut probe.root, &self.env, &mut probe.out);
                while let Some(request) = probe.out.pop() {
                    worked = true;
                    match Temper::duty(request) {
                        Duty::Wire(request) => {
                            if let Request::Unlinked {
                                request:
                                    jig_client::UnlinkedRequest::Down { down: jig_client::Down::Send { request, .. } },
                            } = &request
                                && Some(request) == status::ask(PROJECT, &self.env.limits.forge).as_ref()
                            {
                                probe.looks.push(PROJECT);
                            }
                            self.front.wire(ClientId(index), self.env.now, self.env.wall, request);
                        }
                        Duty::Show { address, replace } => {
                            self.front.shows.push((address.clone(), replace));
                            Temper::step(&mut probe.root, &self.env, Temper::went(address), &mut probe.out);
                        }
                        Duty::Store(_) | Duty::SignIn { .. } | Duty::SignOut | Duty::Fact => {}
                    }
                }
            }
            let callbacks = self.front.poll(self.env.now, self.env.wall);
            if !worked && callbacks.is_empty() {
                return;
            }
            for (who, event) in callbacks {
                self.front.received(who, &event);
                let probe = &mut self.probes[who.0];
                Temper::step(&mut probe.root, &self.env, event, &mut probe.out);
            }
        }
        panic!("status clients and engine did not settle");
    }

    fn enter(&mut self) {
        assert_eq!(self.client(fixtures::PARTY, fixtures::inbox()), CLIENT);
        // Keep the real dismissal before this Home's first entry, so To begin is already skipped.
        self.event(
            CLIENT,
            Event::Client {
                event: jig_client::Event::Send {
                    key: Key { asker: Owner::Forge.asker(), number: 2201 },
                    name: None,
                    request: dismissed::ask(PersonFact::ToBegin { project: PROJECT }, &self.env.limits.forge)
                        .expect("skip request"),
                },
            }
            .into(),
        );
        self.go(CLIENT, Address::Home { project: PROJECT });
    }

    fn go(&mut self, who: ClientId, address: Address) {
        self.event(who, Temper::went(address));
    }

    fn after(&mut self, elapsed: Duration) {
        self.env.now = self.env.now.saturating_add(elapsed);
        self.env.wall = Wall::from_nanos(self.env.now.as_nanos());
        for probe in &mut self.probes {
            Temper::fire(&mut probe.root, &self.env, &mut probe.out);
        }
        self.pump();
    }

    fn facts(&self) -> Facts {
        let root = self.probes[CLIENT.0].root.person();
        assert_eq!(root.pages().address(), &Address::Home { project: PROJECT });
        home::facts(root, PROJECT, skein_lib::Wall::EPOCH)
    }

    fn shown(&self) -> w::ProjectStatus {
        let Status::Shown(document) = self.facts().status else {
            panic!(
                "Home's status is shown at {:?}, link {:?}, row {:?}: {:?}",
                self.env.now,
                self.probes[CLIENT.0].root.person().client().link(),
                self.looked(fixtures::PARTY),
                self.facts()
            )
        };
        *document
    }

    fn looked(&self, party: u64) -> Option<forge::Looked> {
        self.looked_on(party, PROJECT)
    }

    fn looked_on(&self, party: u64, project: u32) -> Option<forge::Looked> {
        self.front.engine.store.rows.get(&StoreKey::Forge(forge::Key::Looked { party, project })).map(|record| {
            let Record::Forge { row } = record else { panic!("forge record") };
            let forge::Stored::Looked(row) = row.as_ref() else { panic!("looked row") };
            row.clone()
        })
    }

    fn view(&self) -> temper_client_world::app::View {
        let (_, mut view) = Temper::new(fixtures::SEED);
        let temper_client_world::app::View::Person(person) = &mut view else { panic!("person view") };
        temper_client_view::build(person, self.probes[CLIENT.0].root.person(), self.env.wall, &mut Queue::uncapped());
        view
    }

    fn words(&self) -> String {
        let view = self.view();
        let text: Vec<u8> = Temper::tree(&view)
            .nodes()
            .iter()
            .flat_map(|node| node.text.iter())
            .flat_map(|run| run.text.iter().copied())
            .collect();
        String::from_utf8(text).expect("Home words")
    }

    fn rows(&self) -> Vec<(StoreKey, Record)> {
        self.front
            .engine
            .store
            .rows
            .iter()
            .filter_map(|(key, record)| {
                if matches!(
                    key,
                    StoreKey::Forge(
                        forge::Key::ProjectFacts { .. } | forge::Key::Looked { .. } | forge::Key::PersonBrief { .. }
                    )
                ) {
                    Some((key.clone(), record.clone()))
                } else {
                    None
                }
            })
            .collect()
    }
}

fn land_status_goal(story: &mut Story) -> (u64, u64, u64) {
    let goal = story.front.begin_status_goal();
    story.pump();
    let child = story.front.status_goal_change(goal);
    story.pump();
    story.front.push_status_child(child);
    let child_landing = story.front.engine.store.change(child).expect("child change");
    assert_eq!(child_landing.goal, Some(goal));
    assert_ne!(&*child_landing.base, b"main");
    story.finish_landing(goal, child);
    story.front.check_status_branch(&child_landing.base);
    let landing = story.front.close_status_goal(goal);
    let whole = story.front.engine.store.change(landing).expect("whole goal landing");
    assert_eq!((&*whole.branch, &*whole.base), (&*child_landing.base, b"main".as_slice()));
    story.finish_landing(goal, landing);
    (goal, child, landing)
}

#[test]
fn a_restart_keeps_the_rows() {
    let mut story = Story::with_landing();
    story.client(fixtures::PARTY, Address::Home { project: PROJECT });
    story.event(CLIENT, Event::Act { action: Action::Pages(Act::SkipToBegin) }.into());
    story.go(CLIENT, fixtures::inbox());
    story.land();
    story.after(Duration::from_secs(31 * 60));
    story.go(CLIENT, Address::Home { project: PROJECT });
    assert_eq!(story.facts().landed_since(), 1);
    let document = story.shown();
    let looked = story.looked(fixtures::PARTY).expect("look before restart");
    assert_eq!(document.previous, Some(Wall::EPOCH.as_nanos()));
    assert_eq!(looked.previous, Some(Wall::EPOCH));
    let rows = story.rows();
    assert_eq!(rows.len(), 3, "one ProjectFacts, one Looked and one PersonBrief row");
    story.front.restart_status_people(OFFLINE);
    assert_eq!(story.rows(), rows, "the committed rows survive the engine restart");
    story.front.reload(CLIENT, story.env.now);
    story.probes[CLIENT.0] = Probe {
        root: Root::Person(Box::new(temper_client_domain::unlinked(&story.env.limits, fixtures::SEED))),
        out: Queue::uncapped(),
        looks: Vec::new(),
    };
    story.event(CLIENT, Temper::start(fixtures::inbox(), Vec::new(), 0));
    story.after(OFFLINE);
    story.go(CLIENT, Address::Home { project: PROJECT });
    assert!(!story.facts().to_begin(), "the Skip dismissal survives the engine and client restarts");
    let view = story.view();
    assert!(
        !Temper::tree(&view)
            .nodes()
            .iter()
            .any(|node| node.role == skein_ui::Role::Button && node.name.as_deref() == Some(b"Skip")),
        "a fresh Home has no Skip button"
    );
    let words = story.words();
    assert!(words.contains("One piece of work landed since your last sitting."), "{words}");
    assert!(words.contains("Landing: "), "{words}");
    assert!(!words.contains("nothing has landed yet"), "{words}");
    assert_eq!(story.shown(), document, "a fresh Home reads the restored rows");
    assert_eq!(story.facts().landed_since(), 1);
    let after = story.looked(fixtures::PARTY).expect("look after restart");
    assert_eq!(after.previous, looked.previous);
    assert_eq!((after.seen, after.next_seen), (looked.seen, looked.next_seen));
    assert_eq!(after.latest, story.env.wall);
}

#[test]
fn a_small_client_shares_all_43_pieces_from_the_engines_changes_document() {
    use temper_client_domain::pages::{changes::State, work::recent};
    use temper_client_view::look;

    const GOAL_TITLE: &[u8] = b"Land one piece of work";
    const INDEPENDENT: u8 = 42;
    const LANDED: usize = 43; // One real piece and 42 independent changes.
    const DOCUMENT_ROWS: usize = LANDED + 1; // Also includes an older landing of the same piece.
    let limits = fixtures::domain_limits();
    assert!(usize::try_from(limits.client.domain.rows).unwrap() < LANDED);
    let front = Joint::with_status_goal_landing(fixtures::SEED, limits);
    let mut story = Story::with_front(&limits, front);
    let (goal, child, whole) = land_status_goal(&mut story);
    let goal_at = restore_recent_changes(&mut story, INDEPENDENT);
    story.enter();
    let root = story.probes[CLIENT.0].root.person();
    let clock = recent::Clock::new(story.env.wall, root.zone_minutes());
    let current = recent::dashboard_window(root, PROJECT, &clock).unwrap();
    assert_eq!(current.rows.len(), u32::try_from(LANDED).unwrap());
    let newest = current.rows.as_slice()[0];
    assert_eq!(recent::subject(newest).1, b"Independent 42");
    // At the real landing's wall the restored independent changes are still in the future.
    let previous_clock = recent::Clock::new(goal_at, root.zone_minutes());
    let previous = recent::dashboard_window(root, PROJECT, &previous_clock).unwrap();
    let [landed] = previous.rows.as_slice() else { panic!("one piece at its real landing") };
    assert_eq!((recent::subject(landed), Wall::from_nanos(landed.at)), ((goal, GOAL_TITLE), goal_at));
    let looks = story.probes[CLIENT.0].looks.len();
    let read = story.shown().read;
    story.event(CLIENT, Event::Act { action: Action::Pages(Act::OpenDashboard { project: PROJECT }) }.into());
    assert_eq!(story.probes[CLIENT.0].looks.len(), looks, "the in-place entry does not look again");
    assert_eq!(story.shown().read, read, "the entry does not mark the brief read");
    let home_view = landing_view(&story);
    let home_bars = landing_bars(home_view.tree(), look::HOME_TILE_HOUR);
    assert_eq!(home_bars.len(), 24);
    assert_eq!(home_bars[22].done, 1, "the older goal piece");
    assert_eq!(home_bars[23].done, u64::from(INDEPENDENT));
    assert_eq!(home_bars[23].total, u64::from(INDEPENDENT));
    let root = story.probes[CLIENT.0].root.person();
    let changes = root.pages().changes().expect("Dashboard watches changes");
    let State::Shown(panel) = changes.state() else { panic!("the engine's document decoded: {changes:?}") };
    assert_eq!(usize::try_from(panel.landed_default.len()).unwrap(), DOCUMENT_ROWS);
    assert!(panel.landed.iter().any(|row| row.task == child && !row.default_branch));
    assert!(!panel.landed_default.iter().any(|row| row.task == child));
    let goal_row = panel.landed_default.iter().find(|row| row.task == whole).expect("goal branch into main");
    assert_eq!(goal_row.goal.as_ref().map(|from| (from.task, from.title.as_ref())), Some((goal, GOAL_TITLE)));
    let work = goal_row.work.as_ref().expect("the real goal's work provenance arrived over the wire");
    assert_eq!((work.piece.task, work.piece.title.as_ref(), &work.inside), (goal, GOAL_TITLE, &None));
    assert_eq!(panel.landed_default.iter().filter(|row| row.work.is_none()).count(), usize::from(INDEPENDENT));
    assert_recent_rows(home_view.tree(), GOAL_TITLE);
}

fn assert_recent_rows(tree: &skein_ui::Tree, goal_title: &[u8]) {
    use skein_ui::Role;
    use temper_client_view::look;
    let section_at = tree
        .nodes()
        .iter()
        .position(|node| node.role == Role::Region && node.name.as_deref() == Some("Landed, last 24 h · 43".as_bytes()))
        .expect("the named landing section");
    let end = section_at + usize::try_from(tree.nodes()[section_at].size).expect("section size fits");
    let section = &tree.nodes()[section_at..end];
    let fold_at = section
        .iter()
        .position(|n| n.role == Role::Disclosure && n.name.as_deref() == Some(b"35 more in the last 24 hours"))
        .expect("the remainder is folded");
    let row = |n: &&skein_ui::Node| n.styles.as_slice().contains(&look::WORK_DAY_ROW);
    assert_eq!(section[..fold_at].iter().filter(row).count(), 8);
    assert_eq!(section[fold_at..].iter().filter(row).count(), 35);
    let names = |nodes: &[skein_ui::Node]| {
        nodes
            .iter()
            .filter_map(|n| (n.role == Role::Link).then_some(n.name.as_deref()).flatten().map(<[u8]>::to_vec))
            .collect::<Vec<_>>()
    };
    let mut newest = vec![b"Changes".to_vec()];
    newest.extend((35..=42).rev().map(|n| format!("Independent {n}").into_bytes()));
    assert_eq!(names(&section[..fold_at]), newest);
    assert_eq!(names(&section[fold_at..]).last().expect("the oldest landed piece"), goal_title);
}

fn restore_recent_changes(story: &mut Story, independent: u8) -> Wall {
    const SUPERSEDED_CHANGE: u64 = 20_000;
    let mut record = story
        .front
        .engine
        .store
        .rows
        .values()
        .find_map(|record| {
            if let Record::Forge { row } = record
                && let forge::Stored::LandingLog(log) = row.as_ref()
                && log.recent_main.is_some()
            {
                return Some(log.clone());
            }
            None
        })
        .expect("the real goal landing kept a separate main history");
    let recent = record.recent_main.as_mut().expect("main history");
    let [goal] = recent.changes.as_ref() else { panic!("one real landing into main") };
    let goal_at = goal.at;
    let mut superseded = goal.clone();
    superseded.task = SUPERSEDED_CHANGE;
    superseded.at = Wall::from_nanos(goal_at.as_nanos().saturating_sub(1));
    superseded.work.as_mut().expect("the landing retained the work root").piece.title =
        b"Superseded title".as_slice().into();
    let mut changes = vec![superseded, goal.clone()];
    let engine = &mut story.front.engine;
    engine.close();
    story.env.now = story.env.now.saturating_add(Duration::from_secs(90 * 60));
    story.env.wall = Wall::from_nanos(story.env.now.as_nanos());
    let at = story.env.wall.as_nanos() - 60_000_000_000;
    changes.extend((1..=independent).map(|n| forge::RecentLanding {
        work: None,
        task: 10_000 + u64::from(n),
        at: Wall::from_nanos(at + u64::from(n)),
        commit: [n; 32],
        title: format!("Independent {n}").into_bytes().into_boxed_slice(),
        signed: Box::new([]),
    }));
    recent.changes = changes.into_boxed_slice();
    let mut snapshot = engine.store.fork();
    snapshot.seed(Box::new([Record::Forge { row: Box::new(forge::Stored::LandingLog(record)) }]), Box::new([]));
    let mut cold = temper_engine_domain_world::direct::Driver::from_store_at(
        snapshot,
        engine.restart_configuration(),
        &engine.env.limits,
        story.env.wall,
    );
    cold.forge = engine.forge.take();
    cold.settle();
    *engine = cold;
    goal_at
}

fn landing_view(story: &Story) -> temper_client_view::View {
    let root = story.probes[CLIENT.0].root.person();
    let mut words = fixtures::phrasebooks(&story.env.limits);
    words.shell = temper_client_view::words::Shell::Browser;
    let bounds = fixtures::view_bounds(&story.env.limits, &words);
    let mut view = temper_client_view::View::new(&bounds, &story.env.limits, words, fixtures::FORGE);
    temper_client_view::build(&mut view, root, story.env.wall, &mut Queue::uncapped());
    view
}

fn landing_bars(tree: &skein_ui::Tree, style: skein_ui::Style) -> Vec<skein_ui::Fraction> {
    tree.nodes()
        .iter()
        .filter(|n| n.styles.as_slice().contains(&style))
        .map(|n| n.fraction.expect("the semantic bar carries its height"))
        .collect()
}
