use super::{Preview, draw_catalogue, forge, gallery as rows, offers::Catalog, way_row, ways};
use skein_lib::List;
use temper_engine_domain_forge::{CopyExitKind, CopyExitTake};
use temper_protocol_ways::{GalleryEntry, GalleryKind, Way, gallery, read_way, read_ways_toml, stock_ways_toml};

const PREVIEW: Preview<'_> = Preview { delivery_hook: false, facts: None };

fn entry(name: &[u8]) -> &GalleryEntry {
    for entry in gallery() {
        if entry.name == name {
            return entry;
        }
    }
    panic!("missing shipped gallery entry")
}

fn fixture(name: &[u8]) -> Way {
    let file = entry(name).files.first().expect("the way's file comes first");
    read_way(name, file.text).expect("the shipped way reads")
}

fn inputs() -> ways::Inputs {
    ways::Inputs {
        branch: b"main".as_slice().into(),
        repository: None,
        rules: Box::default(),
        sets: Box::default(),
        start: ways::Start::Chat,
        producer: 1,
        reviewer: 2,
        by: temper_engine_domain_forge_change::Way::Turn,
        roles: Box::default(),
        agents: Box::default(),
        models: Box::default(),
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test checks for a stop in the whole path")]
fn a_waiting_deployment_rule_previews_only_the_branch_it_covers() {
    use forge::settings::{Held, RuleApproval, Value, stock_project_rule};
    let mut project = inputs();
    // Use a project approval only in the pending deployment rule; its last
    // path segment determines whether the normal path matcher draws it.
    let [mut proposed, _goal] = stock_project_rule();
    proposed.approvals = Box::new([RuleApproval { role: 0, people: 1, freshness: forge::JudgeFreshness::Clean }]);
    let [main, goal] = Held::stock_project(5);
    let item = ways::Item { kind: 1, scope: 0, number: 2, edit: ways::Edit::Set(Value::Rule(proposed.clone())) };
    project.roles = Box::new([ways::Role { number: 0, name: b"owner".as_slice().into(), holders: 1, yours: true }]);
    project.rules = super::preview_rules(Box::new([main.clone(), goal.clone()]), &[item]);
    assert_eq!(project.rules.as_ref(), &[Held { scope: 0, number: 2, rule: proposed }, main, goal]);
    assert!(ways::derive(&project).stops.iter().any(|stop| stop.words.as_ref() == b"you approve"));
    project.branch = b"other".as_slice().into();
    assert!(!ways::derive(&project).stops.iter().any(|stop| stop.words.as_ref() == b"you approve"));
}

fn owner_facts() -> super::ProjectFacts {
    use jig_domain_core_vocabulary::{authority as a, people::Role};

    super::ProjectFacts {
        role: Role::Owner,
        members: List::with_capacity(0),
        policy: a::Policy {
            escalation_role: None,
            ceiling: a::Authority {
                tools: a::Tools(0),
                models: a::Models::NONE,
                grants: Box::default(),
                delegation: a::Delegation { kinds: Box::default(), tasks: 0, depth: 0 },
                budget: a::Budget { spend: 0, deadline: None },
                notes: a::Scopes(0),
                note_resources: Box::default(),
            },
            projections: Box::default(),
            period_spend: 0,
            roles: Box::default(),
            requirements: Box::default(),
        },
        templates: Box::default(),
        charters: List::with_capacity(0),
        models: List::with_capacity(0),
        offer: List::with_capacity(0),
        settings: jig_domain_core::reads::SettingsWindow { newest: 0, oldest: 0 },
        application_settings: List::with_capacity(0),
    }
}

#[test]
fn a_rule_card_names_only_the_direct_landing() {
    use jig_domain_core_vocabulary::people::Kind;
    use temper_engine_forge_world::{REPO, World};

    const PROJECT: u32 = 5;
    const RULE_NUMBER: u32 = 1;
    const RULE: &[u8] = b"[[rules]]\npattern = { segments = ['branch'], last = 'exact', value = 'main' }\nenforce = true\nci = false\nup_to_date = false\npull_request = ";
    for (pull_request, expected) in [(true, None), (false, Some(b"No pull request".as_slice()))] {
        let mut world = World::new(21);
        world.adopt();
        world.store_before_restart(forge::Stored::DotTemperRevision(forge::DotTemperRevision {
            project: PROJECT,
            number: 1,
            home: REPO,
            commit: Some([1; 32]),
            method: true,
            delivery_hook: false,
            files: Box::new([forge::DotTemperFile {
                path: b".temper/landing.toml".as_slice().into(),
                bytes: skein_lib::bytes::concat(&[RULE, if pull_request { b"true\n" } else { b"false\n" }]),
            }]),
            roles: Box::default(),
            observed: 1,
            refused: None,
        }));
        world.restart();
        let view = super::rule::rule_card(&owner_facts(), world.domain(), PROJECT, Kind::Person, 2, RULE_NUMBER);
        let ways::View::Rule { card, .. } = view else { panic!("a card for the project's rule") };
        let mut landing = None;
        for fact in &card.facts {
            if fact.label.as_ref() == b"Landing" {
                landing = Some(fact.value.as_ref());
            }
        }
        assert_eq!(landing, expected);
    }
}

#[test]
fn a_ways_document_draws_the_classes_from_the_home_or_stock() {
    use jig_domain_core_vocabulary::people::Kind as Reader;
    use temper_engine_forge_world::{REPO, World};
    use temper_protocol_reaches::{Class, Classes, Item, Kind, Subject};

    const PROJECT: u32 = 5;
    let facts = owner_facts();
    for (number, files) in [
        (1, Box::default()),
        (
            2,
            Box::from(
                [
                    forge::DotTemperFile {
                        path: b".temper/ways.toml".as_slice().into(),
                        bytes: br#"offer = ['build']
[defaults.reaches]
dependency = "decide"

[[defaults.sets]]
name = "budgets"
patterns = ["tools/tiers/budgets.toml"]
reaches = "must-ask"
"#
                        .as_slice()
                        .into(),
                    },
                    forge::DotTemperFile {
                        path: b".temper/ways/build.toml".as_slice().into(),
                        bytes: b"headline = 'Build'\nstart = 'ask'\n[tasks.ask]\nexecutor = 'person'\n"
                            .as_slice()
                            .into(),
                    },
                ]
                .as_slice(),
            ),
        ),
    ] {
        let mut world = World::new(21);
        world.adopt();
        world.store_before_restart(forge::Stored::DotTemperRevision(forge::DotTemperRevision {
            project: PROJECT,
            number,
            home: REPO,
            commit: Some([1; 32]),
            method: true,
            delivery_hook: false,
            files,
            roles: Box::default(),
            observed: number,
            refused: None,
        }));
        world.restart();
        let panel = super::document(&facts, world.domain(), PROJECT, Reader::Person);
        let classes = panel.classes.expect("a root document includes classes");
        if number == 1 {
            assert_eq!(classes, Classes::stock());
        } else {
            assert_eq!(classes.class_of(Subject::Kind(Kind::Dependency)), Class::Decide);
            let set = classes.set(1).expect("the budgets set");
            assert_eq!(set.name.as_ref(), b"budgets");
            assert_eq!(set.patterns.as_ref(), &[Box::from(b"tools/tiers/budgets.toml".as_slice())]);
            assert!(classes.items.contains(&Item {
                subject: Subject::Set(1),
                class: Class::MustAsk,
                words: Box::default(),
                act: None
            }));
        }
    }
}

#[test]
fn an_offer_projects_the_catalogues_written_default() {
    const PROJECT: u32 = 1;
    const HOME: skein_forge::api::Repository = skein_forge::api::Repository { forge: 1, repository: 2 };
    const REVISION: u64 = 3;
    const CHANGE: &[u8] = b"change";
    const GOAL: &[u8] = b"goal";
    let mut files = List::with_capacity(2);
    for name in [CHANGE, GOAL] {
        let file = entry(name).files.first().unwrap();
        files.push(forge::DotTemperFile { path: file.path.into(), bytes: file.text.into() }).unwrap();
    }
    let home = forge::DotTemperRevision {
        project: PROJECT,
        number: REVISION,
        home: HOME,
        commit: Some([1; 32]),
        method: true,
        delivery_hook: false,
        files: files.into_boxed(),
        roles: Box::default(),
        observed: REVISION,
        refused: None,
    };
    for (keys, want) in [
        (b"offer = ['change', 'goal']\ndefault = 'goal'\n".as_slice(), Some(Box::from(GOAL))),
        (b"offer = ['change', 'goal']\n".as_slice(), None),
    ] {
        let catalog =
            Catalog::Own { ways: Box::new(read_ways_toml(keys).unwrap()), row: &home, source: Box::default() };
        let (offered, default) = draw_catalogue(Some(&catalog), None, &inputs(), PREVIEW, None);
        let [first, second] = offered.as_ref() else { panic!("expected two offered ways") };
        assert_eq!((first.name.as_ref(), second.name.as_ref()), (CHANGE, GOAL));
        assert_eq!(default, Some(ways::WrittenDefault { key: want }));
    }
    let (offered, default) = draw_catalogue(None, None, &inputs(), PREVIEW, None);
    assert!(offered.is_empty());
    assert_eq!(default, None);
}

#[test]
fn a_way_row_describes_its_exit_and_derives_its_chat_preview() {
    use CopyExitTake::{Diff, Documents, Words};
    use ways::{Actor, Step};

    let defaults = stock_ways_toml();
    for (name, exit, takes, next, words) in [
        (b"land".as_slice(), Some(CopyExitKind::Landing), [Diff].as_slice(), Step::Produce, b"it makes".as_slice()),
        (b"change", Some(CopyExitKind::Delegate), [Words, Documents].as_slice(), Step::Produce, b"build"),
        (b"goal", Some(CopyExitKind::Delegate), [Diff, Words, Documents].as_slice(), Step::Plan, b"plan"),
        (b"careful-newcomer", None, [].as_slice(), Step::Produce, b"build"),
    ] {
        let way = fixture(name);
        let mut inputs = inputs();
        let row = way_row(&way, &defaults, None, &[], &inputs, PREVIEW);
        assert_eq!((row.name, row.headline, row.line), (way.name.clone(), way.headline.clone(), way.line.clone()));
        assert_eq!((row.exit, row.takes.as_ref()), (exit, takes));
        assert!(row.faults.is_empty());
        let path = row.path.expect("offered way lands");
        let talk = &path.stops[0];
        assert_eq!(
            (&talk.actor, &talk.step, talk.words.as_ref()),
            (&Actor::Person, &Step::Ask, b"you talk".as_slice())
        );
        assert_eq!(talk.card.line.as_deref(), Some(b"You and the agent work out what to do.".as_slice()));
        assert!(talk.card.facts.is_empty());
        assert_eq!(
            (&path.stops[1].actor, &path.stops[1].step, path.stops[1].words.as_ref()),
            (&Actor::Agent, &next, words)
        );
        if exit == Some(CopyExitKind::Landing) {
            assert_eq!(path.stops[2].words.as_ref(), b"you accept");
        }
        let start = ways::candidate_start(&way, &defaults, None, &[]).expect("a start that lands");
        inputs.start = ways::Start::Way(Box::new(start));
        let recorded = ways::derive(&inputs);
        let prefix: &[u8] = if next == Step::Plan { b"draft" } else { b"you ask" };
        assert_eq!(recorded.stops[0].words.as_ref(), prefix);
        let (preview_prefix, recorded_prefix) = if exit == Some(CopyExitKind::Landing) {
            (3, 2)
        } else if next == Step::Plan {
            assert_eq!(path.stops[2].words.as_ref(), "build ×n".as_bytes());
            (3, 3)
        } else {
            (2, 2)
        };
        assert_eq!(&path.stops[preview_prefix..], &recorded.stops[recorded_prefix..]);
    }
}

#[test]
fn an_agent_start_without_a_landing_has_no_path() {
    let mut way = fixture(b"change");
    // Use the stock agent recipe as the start. It produces but delegates no change.
    way.start = b"build".as_slice().into();
    way.takes = Box::default();
    let row = way_row(&way, &stock_ways_toml(), None, &[], &inputs(), PREVIEW);
    assert!(row.path.is_none());
    assert!(row.faults.is_empty());
}

#[test]
fn gallery_rows_draw_ways_and_list_the_other_entries() {
    let stock = stock_ways_toml();
    let docs = entry(b"docs-fast-lane").files.first().unwrap();
    let own = read_ways_toml(docs.text).unwrap();
    let safety = entry(b"second-opinion").files.get(1).unwrap();
    let home = [(docs.path, docs.text), (b".temper/charters/reviewer.md".as_slice(), safety.text)];
    for (tree, defaults) in [([].as_slice(), &stock), (home.as_slice(), &own)] {
        let inputs = inputs();
        let rows = rows::rows(tree, defaults, None, &inputs, PREVIEW);
        assert_eq!(rows.len(), gallery().len());
        for (row, entry) in rows.iter().zip(gallery()) {
            assert_eq!(row.name.as_ref(), entry.name);
            assert_eq!(row.kind, entry.kind);
            assert_eq!(row.line.as_ref(), entry.line);
            assert!(row.needs.is_none());
            let mut files = List::uncapped();
            for file in &row.files {
                files.push(file.as_ref()).unwrap();
            }
            let files = files.as_slice();
            match row.kind {
                GalleryKind::Way => {
                    assert_eq!(files.len(), entry.files.len());
                    let mut overlay = List::uncapped();
                    for &file in tree {
                        overlay.push(file).unwrap();
                    }
                    for (&path, file) in files.iter().zip(entry.files) {
                        assert_eq!(path, file.path);
                        overlay.push((file.path, file.text)).unwrap();
                    }
                    let charters = forge::project_charters(overlay.as_slice());
                    let way = fixture(entry.name);
                    let expected = way_row(&way, defaults, None, &charters, &inputs, PREVIEW).path.unwrap();
                    assert_eq!(row.path.as_ref(), Some(&expected), "{:?}", way.name);
                }
                GalleryKind::Defaults => {
                    let base = [
                        b".temper/ways.toml".as_slice(),
                        b".temper/ways/land.toml",
                        b".temper/ways/change.toml",
                        b".temper/ways/milestone.toml",
                    ];
                    if row.name.as_ref() == b"sensitive-paths" {
                        assert_eq!(files, base);
                    } else {
                        assert_eq!(row.name.as_ref(), b"docs-fast-lane");
                        let [manifest, land, change, milestone] = base;
                        assert_eq!(files, [manifest, land, change, milestone, b".temper/landing.toml"]);
                    }
                    let path = row.path.as_ref().expect("defaults shown on their first offered way");
                    let mut builds = false;
                    for stop in &path.stops {
                        builds |= stop.step == ways::Step::Produce;
                    }
                    assert!(builds);
                    assert_eq!(path.stops[2].words.as_ref(), b"you accept", "Land is the first accompanying offer");
                }
                GalleryKind::Floor => panic!("no floor-only example in this gallery"),
                GalleryKind::Grant => {
                    assert_eq!(row.name.as_ref(), b"standing-triage");
                    assert_eq!(files, [b"grant".as_slice()]);
                    assert!(row.path.is_none());
                }
            }
        }
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test prints the example's name in failures")]
fn every_shipped_example_with_a_path_draws_on_the_settings_rail() {
    use jig_domain_core_vocabulary::people::Kind;
    use temper_client_protocol_wire::{Owner, decode_ways_panel, number, v1 as wire};
    use temper_client_view_words::{
        paths, rail,
        words::{Shell, Words},
    };
    use temper_engine_forge_world::World;
    use temper_engine_service_vocabulary::family::ways_panel;

    const PROJECT: u32 = 5;
    let mut world = World::new(21);
    world.adopt();
    let panel = super::document(&owner_facts(), world.domain(), PROJECT, Kind::Person);
    let bytes = ways_panel(panel, &wire::CEILINGS).expect("gallery fits the wire");
    let panel = decode_ways_panel(&bytes, &wire::CEILINGS).expect("gallery reads on the client");
    let words = Words::english(number(Owner::Forge), 64, Shell::Browser).expect("browser English fits");
    let mut scene = skein_ui::scene::Scene::new(&skein_ui::Limits {
        scene_marks: rail::MARKS,
        scene_bytes: rail::SCENE_BYTES,
        styles_per_node: 5, // The view's per-mark style bound.
        ..skein_ui::Limits::EMPTY
    });
    for row in &panel.gallery {
        if let Some(path) = &row.path {
            let name = core::str::from_utf8(&row.name).expect("gallery name");
            let Some(data) = rail::data(path, &words) else { panic!("{name} fell back to the stop list") };
            scene.clear();
            assert!(paths::draw_any(rail::KIND, &data, 972, 186, &mut scene), "{name} did not draw");
            assert!(!scene.refused(), "{name} exceeded the scene bounds");
        }
    }
}

#[test]
fn a_held_gallery_entry_only_lists_what_it_needs() {
    let needs = b"A landing rule";
    let entry = GalleryEntry { needs: Some(needs), files: &[], ..*entry(b"second-opinion") };
    let row = rows::row(&entry, &[], &stock_ways_toml(), None, &inputs(), PREVIEW);
    assert_eq!(row.needs.as_deref(), Some(needs.as_slice()));
    assert!(row.files.is_empty());
    assert!(row.path.is_none());
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the fixture counts the review stops in the whole gallery path")]
fn a_gallery_home_without_rules_only_previews_the_named_review() {
    use forge::settings::Held;
    use temper_protocol_temper_dir::FloorReviewer;
    use temper_protocol_ways::GalleryFile;

    const PROJECT: u32 = 5;
    const CHANGE_PATH: &[u8] = b".temper/ways/change.toml";
    const REVIEWER: &[u8] = b"Review the change.";
    const CHARTER: &[u8] = b"+++\nformat = 1\nsettings = 'reviewer'\n+++\nReview the change.\n";
    const LANDING: &[u8] = temper_protocol_temper_dir::LANDING_TOML;
    const CHANGE: &[u8] = br#"
headline = "Change"
start = "change"
[tasks.change]
executor = "change"
into = "base"
producer = "build"
gates = ["review"]
[tasks.build]
executor = { agent = "implementer" }
contract = "change"
[tasks.review]
executor = { agent = "reviewer" }
contract = "verdict"
max_verdicts = 1
"#;
    const FILES: &[GalleryFile] = &[
        GalleryFile { path: CHANGE_PATH, text: CHANGE },
        GalleryFile { path: LANDING, text: b"[landing]\nby = 'queue'\n" },
    ];
    let mut inputs = inputs();
    // The gallery replaces the whole home file, including its goal branch's CI rule.
    let [_main, mut home] = Held::stock_project(PROJECT);
    home.rule.ci = true;
    home.rule.pull_request = true;
    inputs.rules = Box::new([home]);
    let reviewer = FloorReviewer {
        name: Some(b"reviewer".as_slice().into()),
        instructions: REVIEWER.into(),
        parts: Box::default(),
    };
    let entry = GalleryEntry { name: b"change", kind: GalleryKind::Way, line: b"", needs: None, files: FILES };
    let tree = [(b".temper/charters/reviewer.md".as_slice(), CHARTER)];
    let file = temper_protocol_temper_dir::read_landing_file(FILES[1].text).unwrap();
    assert_eq!(rows::file_rules(&inputs.rules, file.rules).as_ref(), Held::stock_project(PROJECT));
    let path = rows::row(&entry, &tree, &stock_ways_toml(), Some(&reviewer), &inputs, PREVIEW).path.unwrap();
    let reviews: Box<[_]> = path.stops.iter().filter(|stop| stop.step == ways::Step::Review).collect();
    let [review] = reviews.as_ref() else { panic!("expected one review: {reviews:?}") };
    assert_eq!(review.opens, ways::Opens::Recipe(b"review".as_slice().into()));
    assert_eq!(review.card.name.as_ref(), b"reviewer");
}

#[test]
#[expect(clippy::disallowed_methods, reason = "compare the stops around the delivery check by their labels")]
fn the_delivery_hook_adds_a_check_before_accepting_the_diff() {
    use ways::Step;

    let land = fixture(b"land");
    let defaults = stock_ways_toml();
    let inputs = inputs();
    let mut without_hook = None;
    for (delivery_hook, expected) in [
        (
            false,
            [(Step::Ask, b"you talk".as_slice()), (Step::Produce, b"it makes"), (Step::Approve, b"you accept")]
                .as_slice(),
        ),
        (
            true,
            &[
                (Step::Ask, b"you talk".as_slice()),
                (Step::Produce, b"it makes"),
                (Step::Check, b"check"),
                (Step::Approve, b"you accept"),
            ],
        ),
    ] {
        let path = way_row(&land, &defaults, None, &[], &inputs, Preview { delivery_hook, facts: None }).path.unwrap();
        let prefix: Box<[_]> = path
            .stops
            .iter()
            .take_while(|stop| stop.step != Step::Approve)
            .chain(path.stops.iter().find(|stop| stop.step == Step::Approve))
            .map(|stop| (stop.step.clone(), stop.words.as_ref()))
            .collect();
        assert_eq!(prefix.as_ref(), expected);
        let makes = path.stops.iter().find(|stop| stop.step == Step::Produce).unwrap();
        assert_eq!(makes.card.line.as_deref(), Some(b"The agent makes the change in its own copy.".as_slice()));
        let ordinary_stops: Box<[_]> = path
            .stops
            .iter()
            .filter(|stop| stop.card.line.as_deref() != Some(b"It runs when the agent offers the change."))
            .map(|stop| (stop.step.clone(), stop.words.clone(), stop.opens.clone()))
            .collect();
        if delivery_hook {
            assert_eq!(without_hook.as_ref(), Some(&ordinary_stops));
        } else {
            without_hook = Some(ordinary_stops);
        }
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the assertion selects the producer card by step")]
fn a_project_chat_card_names_the_project_charter_but_shows_its_settings_model() {
    use jig_domain_contract::parts::WorkspacePolicy;
    use jig_domain_contract::settings::Model;
    use jig_domain_core::{
        ProjectCharter,
        documents::{Offered, Text},
        reads::{CharterFacts, ModelFacts},
    };
    use jig_domain_tasks::{Tools, WakePolicy};

    let mut facts = owner_facts();
    facts.models = List::with_capacity(1);
    facts.charters = List::with_capacity(1);
    facts.offer = List::with_capacity(1);
    facts.offer.push(Offered { model: 0, accounts: List::uncapped() }).unwrap();
    let model = Model {
        name: b"chat model".as_slice().into(),
        efforts: Box::new([b"high".as_slice().into()]),
        ..Model::hole()
    };
    facts.models.push(ModelFacts { index: 0, model: model.clone(), shown: None, withdrawn: false }).unwrap();
    facts
        .charters
        .push(CharterFacts {
            number: 12,
            name: Some(b"goal".as_slice().into()),
            workspace: WorkspacePolicy { tools: Tools(0), inspect: true, modify: true, shell: false },
            agents: false,
            instructions: Text { bytes: b"Make the change.".as_slice().into(), cut: false },
            model,
            alternatives: Box::default(),
            rest: false,
            wake: WakePolicy::DEFAULT,
        })
        .unwrap();
    let project = ProjectCharter {
        name: b"planner".as_slice().into(),
        settings: b"goal".as_slice().into(),
        instructions: b"Plan the change.".as_slice().into(),
        parts: Box::default(),
        runs: None,
    };
    let defaults = read_ways_toml(b"offer = ['land']\n[chat]\nexecutor = { agent = 'planner' }\ncontract = 'report'\nholds = ['copy']\nconversation = true\n").unwrap();
    let preview = Preview { facts: Some(&facts), ..PREVIEW };
    let path = way_row(&fixture(b"land"), &defaults, None, &[project], &inputs(), preview).path.unwrap();
    let makes = path.stops.iter().find(|stop| stop.step == ways::Step::Produce).unwrap();
    assert_eq!(makes.card.name.as_ref(), b"planner");
    let [model] = makes.card.facts.as_ref() else { panic!("the model is the only fact on this stop") };
    assert_eq!((model.label.as_ref(), model.value.as_ref()), (b"Model".as_slice(), "chat model · high".as_bytes()));
}
