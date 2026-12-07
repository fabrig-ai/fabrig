//! Setup parts use the refusal held by their own watch (temper/docs/design/client/view.md, 4).
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "test fixtures collect public requests and inspect trees"
)]
use super::fixtures as f;
use crate::{
    bindings::Bindings,
    pages,
    words::{Times, Words},
};
use jig_client::{Down, Readable, TooLarge, UnlinkedRequest, Up, Watchable, contract as c};
use skein_lib::{Duration, Env, List, Queue, Time, Token};
use skein_ui::{Builder, Role, Tree};
use temper_client_domain::{self as d, Address, Domain, Event, Request, Step};
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_client_view_kit as kit;

const NOTICE: &[u8] = b"This couldn't be shown: it's too large to read.";
const BOUND: u64 = 16;
const PROJECT: u32 = f::PROJECT;
const READER: u64 = 73;
const SAM: u64 = 74;
const ROLE: u64 = 521;

struct Scene {
    root: Domain,
    down: Vec<Down>,
}
impl Scene {
    fn new(address: Address) -> Self {
        Self::with_unreleased(address, d::Unreleased::NONE)
    }
    fn with_unreleased(address: Address, unreleased: d::Unreleased) -> Self {
        let mut scene = Self { root: d::unlinked(&f::limits(), f::SEED), down: Vec::new() };
        scene.root.release_for_tests(unreleased);
        scene.event(Event::Start { address, kept: List::uncapped(), with: Some(jig_client::With::Transport) });
        scene.up(Up::Served { served: true });
        scene.budgets(c::Budgets::On);
        scene
    }
    fn budgets(&mut self, budgets: c::Budgets) {
        let mut me = kit::fixture_me(b"Shop");
        me.deployment_role = Some(c::HeldRole::Owner);
        me.budgets = budgets;
        assert_eq!(me.party.number, READER);
        self.document(Token::new(0), c::Delivery::Me(Box::new(me)));
    }
    fn event(&mut self, event: Event) {
        let mut out = Queue::uncapped();
        d::step(&mut self.root, &Env { now: Time::ZERO, wall: f::NOW, limits: f::limits() }, event, &mut out);
        while let Some(request) = out.pop() {
            if let Request::Unlinked { request: UnlinkedRequest::Down { down } } = request {
                self.down.push(down);
            }
        }
    }
    fn up(&mut self, up: Up) {
        self.event(Event::Client { event: jig_client::Event::Up { up } });
    }
    fn watch(&self, wanted: &Watchable) -> Token {
        self.watching(|subject| subject == wanted)
    }
    fn watching(&self, wanted: impl Fn(&Watchable) -> bool) -> Token {
        self.down
            .iter()
            .rev()
            .find_map(|down| {
                if let Down::Open { watch, subject, .. } = down
                    && wanted(subject)
                {
                    Some(*watch)
                } else {
                    None
                }
            })
            .expect("opened watch")
    }
    fn family_read(&self, wanted: &w::Read) -> Token {
        self.down
            .iter()
            .rev()
            .find_map(|down| {
                if let Down::Read { read, what: Readable::Family { record, .. } } = down
                    && &wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap().read == wanted
                {
                    Some(*read)
                } else {
                    None
                }
            })
            .expect("asked read")
    }
    fn answer_family(&mut self, wanted: &w::Read, record: Box<[u8]>) {
        let read = self.family_read(wanted);
        self.up(Up::ReadDone {
            read,
            result: jig_client::Readout::Family { family: wire::FORGE, record: Some(record) },
        });
    }
    fn read_project(&mut self) {
        self.read_project_with_period(None);
    }
    fn read_project_with_period(&mut self, current_period: Option<c::PoolLedger>) {
        let read = self
            .down
            .iter()
            .rev()
            .find_map(|down| {
                if let Down::Read { read, what: Readable::Jig(c::Read::Project { project: PROJECT }) } = down {
                    Some(*read)
                } else {
                    None
                }
            })
            .expect("Team reads the project once");
        let policy = c::ProjectPolicy {
            templates: List::uncapped(),
            ceiling: c::AuthorityDocument::complete(c::Authority {
                models: None,
                tools: 0,
                grants: List::uncapped(),
                delegation: c::Delegation { kinds: List::uncapped(), tasks: 0, depth: 0 },
                spend: 0,
                deadline: None,
                notes: 0,
                note_resources: List::uncapped(),
            }),
            period_spend: 0,
            escalation_role: None,
            projections: List::uncapped(),
            roles: List::uncapped(),
            requirements: List::uncapped(),
            permissions: None,
            permissions_cut: false,
            cut: false,
        };
        self.up(Up::ReadDone {
            read,
            result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Project(Box::new(c::Project {
                acts: List::uncapped(),
                number: PROJECT,
                name: text(b"Shop"),
                resources: List::uncapped(),
                policy,
                members: List::from_boxed(Box::new([member(READER, b"Pat"), member(SAM, b"Sam")])),
                current_period,
                pools: List::uncapped(),
                configured_period: 0,
                configured_pools: List::uncapped(),
                configured_pools_cut: false,
                spend: List::uncapped(),
                recurring: List::uncapped(),
                cut: false,
            })))),
        });
    }
    fn document(&mut self, watch: Token, value: c::Delivery) {
        self.up(Up::Watched { watch, event: c::WatchEvent::Delivered(value) });
    }
    fn family(&mut self, watch: Token, bytes: Box<[u8]>) {
        self.up(Up::FamilyDelivered {
            watch,
            record: jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
            digest: [1; 32],
        });
    }
    fn refused(&mut self, watch: Token, field: &'static str) {
        refuse(&mut self.root, watch, field);
    }
}
fn refuse(root: &mut Domain, watch: Token, field: &'static str) {
    f::root_event(
        root,
        Event::Client {
            event: jig_client::Event::Up {
                up: Up::Watched {
                    watch,
                    event: c::WatchEvent::TooLarge { refused: TooLarge { field, bound: BOUND }, digest: Some([2; 32]) },
                },
            },
        },
    );
}
fn text(bytes: &[u8]) -> c::DocumentText {
    c::DocumentText::complete(c::Text::new(bytes.into(), 64).unwrap())
}
fn member(party: u64, name: &[u8]) -> c::ProjectMember {
    c::ProjectMember {
        party,
        kind: c::PartyKind::Person,
        role: c::HeldRole::Owner,
        login: text(name),
        name: text(name),
    }
}
fn bindings() -> Bindings {
    Bindings::new(f::tree_limits().bindings)
}
fn accounts_bindings() -> crate::accounts::Bindings {
    crate::accounts::Bindings::new(f::limits().client.domain.accounts, 4, 8)
}
#[expect(clippy::wildcard_enum_match_arm, reason = "the fixture only draws the setup pages under test")]
pub(super) fn shown(root: &Domain, words: &Words) -> Tree {
    let mut b = Builder::new(&f::tree_limits());
    let mut bindings = bindings();
    let mut times = Times::new(f::NOW);
    match root.pages().address() {
        Address::Team { .. } => pages::team::main(&mut b, root, words, PROJECT, &mut bindings, &mut times),
        Address::Settings { .. } => pages::settings::how_work_runs(&mut b, root, words, &mut bindings, PROJECT),
        Address::Accounts => {
            pages::accounts::main(&mut b, root, words, &mut accounts_bindings(), &mut bindings, None, 512, &mut times);
        }
        Address::Builders { .. } => pages::builders::main(&mut b, root, words, &mut bindings, PROJECT, &mut times),
        Address::Limits => pages::deployment::limits(&mut b, root, words, &mut bindings),
        Address::Told => pages::told::main(&mut b, root, words, &mut bindings, &mut times),
        Address::Welcome { step } => pages::welcome::main(
            &mut b,
            root,
            words,
            &mut bindings,
            &mut accounts_bindings(),
            &mut crate::forge::bindings::Bindings::new(128, 16, wire::FORGE, 512),
            *step,
            512,
            &crate::forge_sign_in::Forges::new(),
        ),
        address => panic!("no setup fixture for {address:?}"),
    }
    b.finish()
}
fn notice(tree: &Tree, details: &[u8]) {
    let index = tree
        .nodes()
        .iter()
        .position(|node| node.role == Role::Status && node.name.as_deref() == Some(NOTICE))
        .expect("the shared status line");
    let span = usize::try_from(tree.nodes()[index].size).unwrap();
    let details_at = index.checked_add(span).unwrap();
    let disclosure = &tree.nodes()[details_at];
    assert_eq!(disclosure.role, Role::Disclosure);
    assert_eq!(disclosure.name.as_deref(), Some(b"Details".as_slice()));
    assert_eq!(kit::node_text(tree, details_at).as_ref(), details);
}
fn contains(tree: &Tree, words: &str) -> bool {
    skein_lib::bytes::find(&f::text(tree), words.as_bytes()).is_some()
}
fn replace(scene: &mut Scene, watch: Token, field: &'static str, detail: &[u8], stale: &str, sibling: &str) {
    let before = shown(&scene.root, &f::browser_words());
    assert!(contains(&before, stale), "before refusal: {stale}");
    assert!(contains(&before, sibling), "independent before refusal: {sibling}");
    let link = scene.root.client().link().state;
    scene.refused(watch, field);
    let after = shown(&scene.root, &f::browser_words());
    notice(&after, detail);
    assert!(!contains(&after, stale), "refusal must replace: {stale}");
    assert!(contains(&after, sibling), "refusal must leave: {sibling}");
    assert_eq!(scene.root.client().link().state, link);
}
fn healed(scene: &Scene, text: &str) {
    let tree = shown(&scene.root, &f::browser_words());
    assert!(f::find(&tree, Role::Status, NOTICE).is_none());
    assert!(contains(&tree, text), "healed: {text}");
}
fn tasks(rows: &[c::TaskLine]) -> c::Delivery {
    c::Delivery::Tasks(Box::new(c::Tasks {
        live_tail: None,
        ended_mark: 0,
        rows: List::from_boxed(rows.into()),
        more: false,
    }))
}
fn standing(scene: &Scene) -> Token {
    scene.watching(|subject| {
        if let Watchable::Jig(c::Subject::Tasks { query, .. }) = subject { query.label == Some(3) } else { false }
    })
}
fn how_standing(scene: &Scene) -> Token {
    scene.watching(|subject| {
        if let Watchable::Jig(c::Subject::Tasks { query, window }) = subject {
            query.label == Some(3) && *window == f::limits().client.domain.rows
        } else {
            false
        }
    })
}
fn role() -> c::TaskLine {
    let mut role = kit::goals::line();
    role.label = 3;
    role.project = PROJECT;
    role.chip.task = ROLE;
    role.chip.title = text(b"Prover list row");
    role
}
fn follows() -> w::FollowsPanel {
    let follow = w::FollowView {
        number: 1,
        setting: w::Follow {
            source: w::FollowSource {
                repository: w::FollowRepository { forge: 1, repository: 10 },
                branch: b"main".as_slice().into(),
                paths: List::uncapped(),
            },
            target: w::FollowTarget {
                repository: w::FollowRepository { forge: 1, repository: 11 },
                branch: b"main".as_slice().into(),
            },
            owner: w::FollowOwner::Person(w::FollowPerson { person: READER }),
            start: w::FollowStart::Owner,
            way: None,
            verification: w::FollowCheck {
                workflow: b"parity".as_slice().into(),
                artifact: Box::default(),
                format: w::FollowFormat::Lines,
            },
        },
        source: b"a/upstream".as_slice().into(),
        source_branch: b"main".as_slice().into(),
        target: b"a/downstream".as_slice().into(),
        target_branch: b"main".as_slice().into(),
        task: None,
        stopped: None,
        lag: 0,
        entries: List::uncapped(),
        skips: List::uncapped(),
        parity: None,
    };
    w::FollowsPanel { project: PROJECT, follows: List::from_boxed(Box::new([follow])), dependencies: List::uncapped() }
}

#[test]
#[expect(clippy::too_many_lines, reason = "the fixture shows the independence of all the Team watches in one page")]
fn team_replaces_each_refused_watch_without_hiding_its_neighbors() {
    let mut s = Scene::new(Address::Team { project: PROJECT, role: None });
    let limits = f::limits().forge;
    let areas_watch =
        s.watch(&d::forge::findings::watching(PROJECT, Some(w::FindingState::New), false, &limits).unwrap());
    s.refused(areas_watch, "Findings.areas");
    let opening = shown(&s.root, &f::browser_words());
    notice(&opening, b"Areas: Findings.areas passes its bound of 16.");
    assert!(!contains(&opening, "This project's people can't be read now."));
    s.read_project();
    let changes_watch = s.watch(&d::forge::changes::watch(PROJECT, &limits).unwrap());
    let follow_watch = s.watch(&d::forge::follows::watch(PROJECT, &limits).unwrap());
    let roles_watch = standing(&s);
    let sam_watch = s.watching(|subject| {
        if let Watchable::Jig(c::Subject::Tasks { query, .. }) = subject {
            query.requester == Some(c::Requester::Person(SAM))
        } else {
            false
        }
    });
    let mut areas = w::Findings {
        reds_owed: 0,
        project: PROJECT,
        rows: List::uncapped(),
        areas: List::uncapped(),
        triager: None,
        holder: kit::team::holder_task(800),
        cut: false,
        areas_from: None,
        roles_from: None,
    };
    areas
        .areas
        .push(w::AreaRow {
            name: b"Shopper area".as_slice().into(),
            words: b"billing paths".as_slice().into(),
            owner: None,
            holder: None,
        })
        .unwrap();
    let areas = wire::findings(&areas);
    s.family(areas_watch, areas.clone());
    healed(&s, "billing paths");
    let mut changes = kit::home::empty_changes();
    changes.landed_default = List::from_boxed(Box::new([w::ChangesLanded {
        work: None,
        signed: List::from_boxed(Box::new([w::ChangesSigned { name: None, party: SAM, head: [3; 32], at: 0 }])),
        task: 3,
        at: 0,
        title: b"Change".as_slice().into(),
        commit: [1; 32],
        default_branch: true,
        goal: None,
        chat: None,
        milestone: None,
    }]));
    let changes = wire::changes_panel(&changes);
    s.family(changes_watch, changes.clone());
    let follows = wire::follows_panel(&follows());
    s.family(follow_watch, follows.clone());
    let yours_watch = s.watching(|subject| {
        if let Watchable::Jig(c::Subject::Inbox { project, .. }) = subject { project.is_none() } else { false }
    });
    let yours = c::Delivery::Inbox(Box::new(c::Inbox {
        needs: List::uncapped(),
        updates: List::uncapped(),
        next: None,
        party: READER,
        cached_needs: 0,
        cached_updates: c::Count { value: 0, limited: false },
        results_seen: 0,
        updates_time_complete: true,
        selection: None,
    }));
    s.document(yours_watch, yours.clone());
    let roles = tasks(&[role()]);
    s.document(roles_watch, roles.clone());
    let card_watch = s.watch(&Watchable::Jig(c::Subject::Task { task: ROLE }));
    let mut card = kit::task::document();
    card.chip.task = ROLE;
    card.chip.title = text(b"Prover held task");
    card.project = PROJECT;
    let card = c::Delivery::Task(Box::new(card));
    s.document(card_watch, card.clone());
    let mut waiting = kit::goals::line();
    waiting.waits_on =
        c::WaitsOn::Party { whom: c::Whom::Person(SAM), entries: 1, task: 92, kind: c::WaitedFor::Question };
    let waits = tasks(&[waiting]);
    s.document(sam_watch, waits.clone());

    for (watch, field, details, stale, sibling, bytes) in [
        (
            areas_watch,
            "Findings.areas",
            b"Areas: Findings.areas passes its bound of 16.".as_slice(),
            "billing paths",
            "Signed one last week.",
            areas,
        ),
        (
            changes_watch,
            "ChangesPanel.landed_default",
            b"Changes: ChangesPanel.landed_default passes its bound of 16.",
            "Signed one last week.",
            "billing paths",
            changes,
        ),
        (
            follow_watch,
            "FollowsPanel.follows",
            b"Follows: FollowsPanel.follows passes its bound of 16.",
            "a/upstream",
            "billing paths",
            follows,
        ),
    ] {
        replace(&mut s, watch, field, details, stale, sibling);
        s.family(watch, bytes);
        healed(&s, stale);
    }
    for (watch, field, details, stale, sibling, doc) in [
        (
            sam_watch,
            "Tasks.rows",
            b"Sam: Tasks.rows passes its bound of 16.".as_slice(),
            "waits on Sam.",
            "Signed one last week.",
            waits,
        ),
        (
            yours_watch,
            "Inbox.needs",
            b"You: Inbox.needs passes its bound of 16.",
            "Nothing waits on you.",
            "waits on Sam.",
            yours,
        ),
        (
            roles_watch,
            "Tasks.rows",
            b"Standing roles: Tasks.rows passes its bound of 16.",
            "Prover list row",
            "Prover held task",
            roles,
        ),
        (
            card_watch,
            "Task.subscriptions",
            b"Prover list row: Task.subscriptions passes its bound of 16.",
            "Prover held task",
            "billing paths",
            card,
        ),
    ] {
        replace(&mut s, watch, field, details, stale, sibling);
        s.document(watch, doc);
        healed(&s, stale);
    }
}

#[test]
fn team_removes_the_standing_figure_and_areas_column_live() {
    use super::how::{children, styled};
    use crate::look;
    // Prover owns the tests area; Porter stands apart from the areas table.
    const PORTER: u64 = 522;
    let mut scene = Scene::new(Address::Team { project: PROJECT, role: Some(ROLE) });
    scene.read_project();
    let watch = scene
        .watch(&d::forge::findings::watching(PROJECT, Some(w::FindingState::New), false, &f::limits().forge).unwrap());
    let owner = kit::team::holder_task(ROLE);
    scene.family(
        watch,
        wire::findings(&w::Findings {
            reds_owed: 0,
            project: PROJECT,
            rows: List::uncapped(),
            areas: List::from_boxed(Box::new([w::AreaRow {
                name: b"tests".as_slice().into(),
                words: b"Checks and their tiers".as_slice().into(),
                owner: Some(kit::team::owner_task(ROLE)),
                holder: Some(owner.clone()),
            }])),
            triager: Some(kit::team::owner_task(ROLE)),
            holder: owner,
            cut: false,
            areas_from: None,
            roles_from: None,
        }),
    );
    let mut prover = role();
    prover.budget.numbers.spent = 21;
    prover.budget.numbers.budget = 40;
    let mut porter = prover.clone();
    porter.chip.task = PORTER;
    porter.chip.title = text(b"Porter");
    porter.budget.numbers.spent = 8;
    porter.budget.numbers.budget = 60;
    scene.document(standing(&scene), tasks(&[prover, porter]));

    for (budgets, columns, visible) in [(c::Budgets::On, 5, true), (c::Budgets::Off, 4, false)] {
        scene.budgets(budgets);
        for words in [f::browser_words(), f::words()] {
            let tree = shown(&scene.root, &words);
            for row in children(styled(&tree, look::HOW_TABLE)) {
                assert_eq!(children(super::how::subtree(&tree, row)).len(), columns);
            }
            for words in ["This week", "21 of 40", "8 of 60", "in Prover list row's"] {
                assert_eq!(contains(&tree, words), visible, "{words}");
            }
            assert!(contains(&tree, "Checks and their tiers"));
            assert!(contains(&tree, "Porter"));
            assert!(f::find(&tree, Role::Heading { level: 2 }, b"Prover list row").is_some());
        }
    }
}

#[test]
fn how_removes_the_budget_section_when_me_turns_it_off() {
    // A period from the epoch to the next Thursday is one week long.
    const WEEK: u64 = 604_800_000_000_000;
    let mut scene = Scene::new(Address::Settings { project: PROJECT });
    scene.read_project_with_period(Some(c::PoolLedger {
        source: c::Funder::Period { project: PROJECT, period: 1 },
        parent: None,
        numbers: c::Numbers { budget: 200, spent: 12, spent_below: 0, reserved: 0 },
        left: 188,
        closed: false,
        began: Some(skein_lib::Wall::EPOCH),
        next: Some(skein_lib::Wall::from_nanos(WEEK)),
    }));
    let mut role = role();
    role.budget.left = 28;
    role.budget.numbers.budget = 40;
    scene.document(how_standing(&scene), tasks(&[role]));
    for (budgets, visible) in [(c::Budgets::On, true), (c::Budgets::Off, false)] {
        scene.budgets(budgets);
        for words in [f::browser_words(), f::words()] {
            let tree = shown(&scene.root, &words);
            for words in ["Budgets", "a week · renews Thursday", "Prover list row", "a standing role · 28 left"] {
                assert_eq!(contains(&tree, words), visible, "{words}");
            }
            assert_eq!(f::find(&tree, Role::Text, b"40").is_some(), visible);
            assert!(contains(&tree, "What reaches you"));
        }
    }
}

#[test]
fn how_refused_catalogue_follows_and_budgets_leave_each_other_intact() {
    let mut s = how();
    let limits = f::limits().forge;
    let ways_watch = s.watch(&d::pages::project_ways::watch(PROJECT, &limits).unwrap());
    let follow_watch = s.watch(&d::forge::follows::watch(PROJECT, &limits).unwrap());
    let roles_watch = how_standing(&s);
    let catalogue = wire::ways_panel(&w::WaysPanel {
        project: PROJECT,
        own: w::BranchPath {
            branch: b"main".as_slice().into(),
            repository: None,
            gathered: None,
            stops: List::from_boxed(Box::new([w::Stop {
                actor: w::Actor::Bar,
                step: w::PathStep::Branch,
                words: b"main".as_slice().into(),
                needed: false,
                over: Box::default(),
                opens: w::Opens::Nothing,
                card: w::Card { line: None, who: Box::default(), name: Box::default(), facts: List::uncapped() },
            }])),
        },
        rules: w::PathRules { rows: List::uncapped(), note: Box::default() },
        files: List::uncapped(),
        offered: List::uncapped(),
        gallery: List::uncapped(),
        writing: None,
        own_ways: false,
        written_default: Some(w::WrittenDefault { key: None }),
        classes: None,
        may_change: false,
        stock: None,
    });
    let follows = wire::follows_panel(&follows());
    s.family(ways_watch, catalogue.clone());
    s.family(follow_watch, follows.clone());
    s.document(roles_watch, tasks(&[role()]));
    replace(
        &mut s,
        ways_watch,
        "WaysPanel.ways",
        b"In Shop: WaysPanel.ways passes its bound of 16.",
        "the 0 that come with temper",
        "a/upstream",
    );
    assert!(!contains(&shown(&s.root, &f::browser_words()), "The ways can't be read now."));
    s.family(ways_watch, catalogue);
    healed(&s, "the 0 that come with temper");
    replace(
        &mut s,
        follow_watch,
        "FollowsPanel.follows",
        b"What follows a landing: FollowsPanel.follows passes its bound of 16.",
        "a/upstream",
        "Prover list row",
    );
    s.family(follow_watch, follows);
    healed(&s, "a/upstream");
    replace(
        &mut s,
        roles_watch,
        "Tasks.rows",
        b"Budgets: Tasks.rows passes its bound of 16.",
        "Prover list row",
        "the 0 that come with temper",
    );
    s.document(roles_watch, tasks(&[role()]));
    healed(&s, "Prover list row");
}

fn how() -> Scene {
    let mut scene = Scene::new(Address::Settings { project: PROJECT });
    scene.read_project();
    scene
}

fn settings_document() -> c::Delivery {
    c::Delivery::Settings(Box::new(c::SettingsDocument {
        newest: 1,
        settings: List::uncapped(),
        held: List::uncapped(),
        pending: List::uncapped(),
    }))
}

fn deployment() -> c::Deployment {
    let cap = c::Capacity { used: 19, limit: 26 };
    c::Deployment {
        worker_settings: List::from_boxed(Box::new([c::WorkerState {
            number: 1,
            name: b"Mill worker".as_slice().into(),
            places: 4,
            digest: None,
            withdrawn: false,
            linked: false,
            since: None,
            pause: c::WorkerPause::Taking,
        }])),
        store: c::StoreFill { bytes: 100, mark: 1000 },
        census: None,
        hosts: List::uncapped(),
        attempts: List::uncapped(),
        accounts: List::uncapped(),
        tasks: cap.clone(),
        workers: cap.clone(),
        attempts_capacity: cap.clone(),
        waiting_attempts: 0,
        proposals: cap,
        projects: List::uncapped(),
        grace_bound: Duration::ZERO,
        hello_refusals: List::uncapped(),
        hosts_forgotten: 0,
        hello_refusals_forgotten: 0,
        person_room_refusals: List::uncapped(),
        person_room_refusals_forgotten: 0,
        person_answer_retention: Duration::ZERO,
        task_room_refusals: List::uncapped(),
        task_room_refusals_forgotten: 0,
        cut: false,
        connectors: List::uncapped(),
        connectors_cut: false,
        providers: List::uncapped(),
        providers_cut: false,
        key_bytes: 4096,
        readiness: List::uncapped(),
        readiness_cut: false,
    }
}

#[test]
fn workers_and_limits_replace_the_deployment_part_not_the_settings_read() {
    let mut builders = Scene::new(Address::Builders { project: PROJECT });
    builders.read_project();
    let watch = builders.watch(&Watchable::Jig(c::Subject::Deployment));
    let doc = c::Delivery::Deployment(Box::new(deployment()));
    builders.refused(watch, "Deployment.worker_settings");
    notice(&shown(&builders.root, &f::browser_words()), b"Workers: Deployment.worker_settings passes its bound of 16.");
    builders.document(watch, doc.clone());
    healed(&builders, "Mill worker");
    replace(
        &mut builders,
        watch,
        "Deployment.worker_settings",
        b"Workers: Deployment.worker_settings passes its bound of 16.",
        "Mill worker",
        "Workers",
    );

    let mut limits = Scene::new(Address::Limits);
    let watch = limits.watch(&Watchable::Jig(c::Subject::Deployment));
    limits.document(watch, doc.clone());
    let settings = limits.watch(&Watchable::Jig(c::Subject::Settings));
    limits.document(settings, settings_document());
    let read = limits.family_read(&w::Read::Limits(w::LimitsRead { after: None }));
    let row = w::LimitRow {
        name: b"forge.entries".as_slice().into(),
        line: b"Bounds concurrent changes.".as_slice().into(),
        unit: w::LimitUnit::Count,
        stock: Some(8),
        setting: None,
        in_force: Some(8),
        applies: w::LimitApplies::AtOnce,
        waiting: false,
        left_out: false,
        held: None,
    };
    let answer = w::LimitsAnswer { rows: List::from_boxed(Box::new([row])), next: None, revision: 1 };
    limits.up(Up::ReadDone {
        read,
        result: jig_client::Readout::Family { family: wire::FORGE, record: Some(wire::limits_answer(&answer)) },
    });
    replace(
        &mut limits,
        watch,
        "Deployment.projects",
        b"Capacities: Deployment.projects passes its bound of 16.",
        "19 of 26",
        "forge.entries",
    );
    limits.document(watch, doc);
    healed(&limits, "19 of 26");
}

#[test]
fn accounts_refusals_keep_own_and_deployment_sections_independent() {
    let mut s = Scene::new(Address::Accounts);
    let own = s.watch(&Watchable::Jig(c::Subject::Accounts));
    let shared = s.watch(&Watchable::Jig(c::Subject::Deployment));
    let own_doc = f::accounts::card_document(b"anthropic", b"Personal test account", c::AccountKind::Program);
    let mut row = own_doc.accounts.get(0).unwrap().clone();
    row.sources.get_mut(0).unwrap().name = Some(b"Deployment test account".as_slice().into());
    let own_doc = c::Delivery::Accounts(Box::new(own_doc));
    let mut shared_doc = deployment();
    shared_doc
        .accounts
        .push(c::Account {
            display: text(b"Deployment test account"),
            holder: c::AccountHolder::Deployment,
            list: row.list,
            number: row.number,
            place: row.place,
            uses: row.uses,
            plan: row.plan,
            provider: row.provider,
            provider_name: row.provider_name,
            manage_usage: row.manage_usage,
            sources: row.sources,
            facts: row.facts,
            generation: None,
            state: c::AccountState::Granted,
            usable: true,
            expiring: false,
            attention: false,
            spent_until: None,
            runs: List::uncapped(),
            waiting: List::uncapped(),
            cut: false,
        })
        .unwrap();
    let shared_doc = c::Delivery::Deployment(Box::new(shared_doc));
    s.document(own, own_doc.clone());
    s.document(shared, shared_doc.clone());
    replace(
        &mut s,
        own,
        "Accounts.accounts",
        b"Your accounts: Accounts.accounts passes its bound of 16.",
        "Personal test account",
        "Deployment test account",
    );
    s.document(own, own_doc);
    healed(&s, "Personal test account");
    replace(
        &mut s,
        shared,
        "Deployment.accounts",
        b"Deployment accounts: Deployment.accounts passes its bound of 16.",
        "Deployment test account",
        "Personal test account",
    );
    s.document(shared, shared_doc);
    healed(&s, "Deployment test account");
}

#[test]
fn the_devices_refusal_replaces_rows_but_not_this_browser() {
    let mut s = Scene::with_unreleased(Address::Told, d::Unreleased { told: true, ..d::Unreleased::NONE });
    let watch = s.watch(&d::forge::devices::watch(f::limits().forge).unwrap());
    let read = s.family_read(&w::Read::Deployment);
    s.up(Up::ReadDone {
        read,
        result: jig_client::Readout::Family {
            family: wire::FORGE,
            record: Some(wire::deployment_answer(&w::DeploymentAnswer {
                owned: true,
                welcome: false,
                program_login: None,
                push: Some([4; 65]),
            })),
        },
    });
    s.event(Event::Push(d::pages::told::Report::State(d::pages::told::Browser {
        capable: false,
        user_agent: b"test browser".as_slice().into(),
        permission: d::pages::told::Permission::Ask,
        endpoint: None,
    })));
    let rows = wire::devices(&w::Devices {
        rows: List::from_boxed(Box::new([w::DeviceRow {
            number: 1,
            label: b"Phone on the desk".as_slice().into(),
            at: 0,
            endpoint: b"https://example.test/phone".as_slice().into(),
        }])),
    });
    s.family(watch, rows.clone());
    replace(
        &mut s,
        watch,
        "Devices.rows",
        b"Your devices: Devices.rows passes its bound of 16.",
        "Phone on the desk",
        "This browser can't be pushed to.",
    );
    s.family(watch, rows);
    healed(&s, "Phone on the desk");
}

#[test]
fn welcome_names_the_refused_model_delivery_in_its_step() {
    let address = Address::Welcome { step: Step::Model { way: None } };
    let (mut root, watch) = kit::forge_root_accounts(address, kit::home::forge_rows(false));
    kit::welcome_account(&mut root, watch);
    let before = shown(&root, &f::browser_words());
    assert!(contains(&before, "Connect a model"));
    refuse(&mut root, watch, "Accounts.accounts");
    let refused = shown(&root, &f::browser_words());
    notice(&refused, b"Connect a model: Accounts.accounts passes its bound of 16.");
    assert!(contains(&refused, "Connect a model"));
    kit::welcome_account(&mut root, watch);
    assert!(f::find(&shown(&root, &f::browser_words()), Role::Status, NOTICE).is_none());
}

fn owner_welcome(step: Step) -> (Scene, Token, Token) {
    // Use a personal model distinct from the playground's provider.
    const PLAYGROUND_FORGE: u16 = 4;
    const PLAYGROUND_PROVIDER: u32 = 17;
    const PERSONAL_PROVIDER: u32 = 18;
    let mut s = Scene::new(Address::Welcome { step });
    s.answer_family(
        &w::Read::Deployment,
        wire::deployment_answer(&w::DeploymentAnswer { owned: true, welcome: true, program_login: None, push: None }),
    );
    let forges = s.watch(&d::forge::forges::watch(&f::limits().forge).unwrap());
    let rows = kit::home::forge_rows(false);
    s.family(
        forges,
        wire::forges(&w::Forges { playground_revision: 0, forges: rows, full: List::uncapped(), linked: true }),
    );
    s.answer_family(
        &w::Read::Playground,
        wire::playground_answer(&w::PlaygroundAnswer {
            tours: List::with_capacity(0),
            state: w::PlaygroundState::Running,
            project: None,
            forge: PLAYGROUND_FORGE,
            provider: PLAYGROUND_PROVIDER,
            owner: b"demo".as_slice().into(),
            name: b"demo".as_slice().into(),
            cues: List::uncapped(),
        }),
    );
    let accounts = s.watch(&Watchable::Jig(c::Subject::Accounts));
    let mut model = kit::playground_accounts(true);
    let account = model.accounts.get_mut(0).unwrap();
    account.provider = Some(PERSONAL_PROVIDER);
    account.holder = c::AccountHolder::Party(READER);
    s.document(accounts, c::Delivery::Accounts(Box::new(model)));
    let deployment = s.watch(&Watchable::Jig(c::Subject::Deployment));
    (s, accounts, deployment)
}

fn ready_steps(root: &Domain, words: &Words) -> Tree {
    let mut b = Builder::new(&f::tree_limits());
    pages::welcome::steps(&mut b, root, words, &mut bindings(), Step::Ready);
    b.finish()
}

fn ticked(tree: &Tree, label: &[u8]) -> bool {
    for (index, node) in tree.nodes().iter().enumerate() {
        if node.role == Role::Item && kit::node_text(tree, index).as_ref() == label {
            return node.styles.as_slice().contains(&crate::look::FLOW_DONE);
        }
    }
    panic!("missing Welcome step {label:?}");
}

#[test]
fn welcome_replaces_the_model_when_owner_deployment_is_refused() {
    let (mut s, _, watch) = owner_welcome(Step::Model { way: None });
    let words = f::browser_words();
    s.refused(watch, "Deployment.accounts");
    let refused = shown(&s.root, &words);
    notice(&refused, b"Connect a model: Deployment.accounts passes its bound of 16.");
    assert!(f::find(&refused, Role::Heading { level: 1 }, b"Connect a model").is_some());

    s.event(Event::Went { place: d::Place::Address(Address::Welcome { step: Step::Ready }) });
    let ready = shown(&s.root, &words);
    notice(&ready, b"Model: Deployment.accounts passes its bound of 16.");
    assert!(f::find(&ready, Role::Heading { level: 1 }, b"Almost ready").is_some());
    assert!(contains(&ready, "work/hello"));
    assert!(!contains(&ready, "Your first project can be created once your forge and model are ready."));
    let marks = ready_steps(&s.root, &words);
    assert!(ticked(&marks, b"Forge"));
    assert!(!ticked(&marks, b"Model"));

    s.document(watch, c::Delivery::Deployment(Box::new(deployment())));
    let healed = shown(&s.root, &words);
    assert!(f::find(&healed, Role::Status, NOTICE).is_none());
    assert!(f::find(&healed, Role::Heading { level: 1 }, b"Ready").is_some());
    assert!(ticked(&ready_steps(&s.root, &words), b"Model"));
}

#[test]
fn welcome_prefers_the_accounts_refusal_to_the_deployment_refusal() {
    let (mut s, accounts, deployment) = owner_welcome(Step::Model { way: None });
    s.refused(deployment, "Deployment.accounts");
    s.refused(accounts, "Accounts.accounts");
    notice(&shown(&s.root, &f::browser_words()), b"Connect a model: Accounts.accounts passes its bound of 16.");
}
