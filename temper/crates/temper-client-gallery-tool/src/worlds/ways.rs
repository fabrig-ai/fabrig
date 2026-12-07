//! Hand-made ways documents (temper/docs/design/client/web/gallery.md, 2).
use super::{Address, Domain, Event, FirstRun, List, Queue, Request, Then, c, doc, step, world_in_layout};
use skein_lib::{Token, bytes};
use temper_client_domain::{Action, pages::Act};
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_protocol_reaches::{Classes, classes_record};

const PROJECT: u32 = 1;
const CORE_PATHS: &str = "include/vsr.h · src/protocol.* · src/transition.* · docs/protocol.md";
const SIGN_NOTE: &str =
    "A sign-off is for one head. A change pushed after it needs signing again; taking main cleanly keeps it.";
pub(super) fn world(name: &str) -> Domain {
    world_in_layout(
        if is_draft(name) || name == "how-team" { super::Reference } else { FirstRun { step: 7 } },
        Address::Settings { project: PROJECT },
        Then::Shown,
        false,
        None,
        Some(name),
        false,
    )
    .0
}

pub(super) fn is_how(name: &str) -> bool {
    name == "how" || name.starts_with("how-")
}

pub(super) fn is_draft(name: &str) -> bool {
    matches!(name, "how-draft" | "how-reaches" | "how-rules" | "how-rules-card" | "how-follows")
}

pub(super) fn rules_home(name: Option<&str>) -> Option<(&'static [u8], &'static [u8])> {
    match name {
        Some("how-rules" | "how-rules-card") => Some((b"cowsql", b"vsr")),
        Some("how-team") => Some((b"acme", b"shop")),
        _ => None,
    }
}

pub(super) fn frame(me: &mut c::Me, name: &str) {
    if matches!(name, "how-rules" | "how-rules-card" | "how-team") {
        me.projects.get_mut(0).expect("How project").name = doc(if name == "how-team" { "shop" } else { "vsr" });
    }
    if is_draft(name) {
        let project = me.projects.get_mut(0).expect("How project");
        let template = project.templates.iter_mut().find(|template| template.number == 4).expect("draft goal template");
        template.budget = c::TemplateBudget::Amount(80);
    }
}

fn reaches(name: Option<&str>) -> Classes {
    use temper_protocol_reaches::{Class, Item, Kind, PathSet, Subject};
    let name = name.unwrap_or("how");
    if !matches!(name, "how-reaches" | "how-rules" | "how-rules-card") {
        return if name == "how-approve" { Classes::default() } else { Classes::stock() };
    }
    Classes {
        items: [
            (Subject::Kind(Kind::Wording), Class::Decide),
            (Subject::Kind(Kind::Retry), Class::Decide),
            (Subject::Kind(Kind::Implementation), Class::Decide),
            (Subject::Kind(Kind::Tests), Class::Decide),
            (Subject::Set(1), Class::MustAsk),
            (Subject::Kind(Kind::Dependency), Class::Ask),
            (Subject::Kind(Kind::Departure), Class::Ask),
            (Subject::Kind(Kind::Findings), Class::Ask),
        ]
        .into_iter()
        .map(|(subject, class)| Item { subject, words: Box::default(), class, act: None })
        .collect(),
        sets: Box::new([PathSet {
            number: 1,
            name: if name == "how-reaches" { "vsr’s protocol core" } else { "protocol core" }.as_bytes().into(),
            patterns: ["include/vsr.h", "src/protocol.*", "src/transition.*", "docs/protocol.md"]
                .map(|pattern| pattern.as_bytes().into())
                .into(),
        }]),
    }
}

pub(super) fn deliver(root: &mut Domain, watch: Token, project: u32, name: Option<&str>, out: &mut Queue<Request>) {
    let yours = matches!(name, Some("how-yours" | "how-rules" | "how-rules-card" | "how-team"));
    let path_fixture = match name {
        Some("how-approve") => 0,
        Some("how-draft" | "how-reaches" | "how-rules" | "how-rules-card" | "how-follows") => 2,
        _ => 1,
    };
    let path = match name {
        Some("how-rules" | "how-rules-card") => rules_path(false),
        Some("how-team") => rules_path(true),
        _ if yours => own(),
        _ => delivered_path(path_fixture, name),
    };
    let (offered, selected) = if let Some(name) = name.filter(|name| is_how(name)) {
        catalogue(name, yours, &path)
    } else {
        (List::with_capacity(0), None)
    };
    let panel = w::WaysPanel {
        rules: rules(name),
        project,
        own: path,
        may_change: true,
        files: files(name),
        offered,
        gallery: List::with_capacity(0),
        writing: None,
        own_ways: yours,
        written_default: None,
        classes: Some(classes_record(&reaches(name)).expect("the story's classes fit")),
        stock: None,
    };
    for up in [
        jig_client::Up::Watched { watch, event: c::WatchEvent::Opened },
        jig_client::Up::FamilyDelivered {
            watch,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::ways_panel(&panel),
            },
            digest: [0; 32],
        },
    ] {
        step(root, Event::Client { event: jig_client::Event::Up { up } }, out);
    }
    if let Some(name) = selected {
        act(
            root,
            Act::WaysEdit {
                project,
                act: temper_client_domain::pages::project_ways::Act::Select { name: name.as_bytes().into() },
            },
            out,
        );
    }
}

fn catalogue(name: &str, yours: bool, path: &w::BranchPath) -> (List<w::WayRow>, Option<&'static str>) {
    let own = [match name {
        "how-rules" | "how-rules-card" => ("local", "Draft first, with the protocol core asking you", None),
        "how-team" => ("local", "Shop's way", None),
        _ => ("local", "Hello's way", Some("Hello runs settings of its own.")),
    }];
    let stock = [
        (
            "land",
            "Land what you and the agent made",
            Some("The change you made together, checked by CI, lands in main."),
        ),
        ("change", "Change", Some("Describe a change. One agent writes it, another reviews it, and temper lands it.")),
        ("goal", "Goal", Some("Build one goal on its own branch and land it when done.")),
        ("milestone", "Milestone", Some("Design first. Each goal is built on its own branch and lands when done.")),
    ];
    let (rows, selected): (&[_], _) = if yours {
        (&own, "local")
    } else if is_draft(name) {
        (&stock, "goal")
    } else {
        (&stock, "change")
    };
    let rows = rows
        .iter()
        .map(|&(name, headline, line)| w::WayRow {
            name: name.as_bytes().into(),
            headline: headline.as_bytes().into(),
            line: line.map(|line| line.as_bytes().into()),
            exit: None,
            takes: List::with_capacity(0),
            path: (name == selected).then(|| path.clone()),
            faults: List::with_capacity(0),
        })
        .collect();
    (List::from_boxed(rows), Some(selected))
}

fn files(name: Option<&str>) -> List<w::RepositoryFile> {
    if name != Some("how-files") {
        return List::with_capacity(0);
    }
    let taken = w::FileRevision { number: 1, commit: bytes::copy_of(b"b61485dad64bf669b61485dad64bf669b61485da") };
    let not_read = w::FileRevision { number: 2, commit: bytes::copy_of(b"9c04d7e1a2b39c04d7e1a2b39c04d7e1a2b39c04") };
    List::from_boxed(Box::new([
        w::RepositoryFile {
            forge: 1,
            repository: 1,
            name: bytes::copy_of(b"cowsql/vsr"),
            stored: w::FileState::Held(taken.clone()),
            taken: Some(taken),
            refused: None,
            not_taken: None,
        },
        w::RepositoryFile {
            forge: 1,
            repository: 2,
            name: bytes::copy_of(b"cowsql/vsr-rs"),
            stored: w::FileState::Held(not_read),
            taken: None,
            refused: None,
            not_taken: None,
        },
    ]))
}

fn rules(name: Option<&str>) -> w::PathRules {
    let rows: &[(&str, &str, &str, &str)] = match name {
        Some("how-rules" | "how-rules-card") => &[(CORE_PATHS, "", "you", "once you sign off")],
        Some("how-team") => &[
            ("payments/", "an agent", "two of you", "once two have signed this head"),
            ("everything else", "an agent", "one of you", "once signed"),
        ],
        _ => &[],
    };
    let mut records = List::with_capacity(u32::try_from(rows.len()).expect("path rules"));
    for (paths, review, sign_off, lands) in rows {
        records
            .push(w::PathRule {
                paths: paths.as_bytes().into(),
                review: review.as_bytes().into(),
                sign_off: sign_off.as_bytes().into(),
                lands: lands.as_bytes().into(),
            })
            .expect("path rules");
    }
    w::PathRules { rows: records, note: if rows.is_empty() { "" } else { SIGN_NOTE }.as_bytes().into() }
}

fn rules_path(team: bool) -> w::BranchPath {
    let mut parts = delivered_path(if team { 1 } else { 2 }, Some("how-rules"));
    let mut stops = parts.stops.into_boxed().into_vec();
    let mut sign = stop(w::PathStep::Approve);
    sign.words = if team { "one of you" } else { "you" }.as_bytes().into();
    sign.over = if team { "" } else { "if protocol core" }.as_bytes().into();
    // The scenario's scope is in the stop label; sign-off details are in Rules by path.
    let at = stops.iter().rposition(|value| value.step == w::PathStep::Conflict).expect("main conflict");
    stops.insert(at, sign);
    if !team {
        stops.insert(at, stop(w::PathStep::Repair));
    }
    parts.stops = List::from_boxed(stops.into_boxed_slice());
    parts
}

pub(super) fn roles(root: &mut Domain, read: Token, team: bool, out: &mut Queue<Request>) {
    let mut rows = vec![
        (
            2,
            "Chat",
            "For each chat: talks with you and asks for the changes",
            "read the code and the forge; start sub-agents; never merge",
            "Help the person with their work.",
        ),
        (
            7,
            "Ask temper",
            "When you ask: explains how work runs here, and proposes changes to it",
            "read temper’s records and the forge; propose settings; never change anything",
            "Explain how temper works, where work stands and how to configure it.",
        ),
        (
            12,
            "Drafter",
            "When you start a draft: writes it with you, in the terminal",
            "read the code and the forge; never merge",
            "Write this draft with the person, in their words.",
        ),
        (
            5,
            "Coordinator",
            "For each goal: designs it, cuts it into changes and lands it",
            "read the code and the forge; change and push its branch; start sub-agents; never merge",
            "Coordinate one goal: a draft built into code through changes into your own goal branch.",
        ),
        (
            1,
            "Coding agent",
            "For each change: makes it, repairs it and resolves its conflicts",
            "read the code and the forge; change and push its branch; run commands; never merge",
            "Make the change this task names, on its own branch.",
        ),
        (
            9,
            "Status agent",
            "When you look at Home after landings or findings: writes the lines at its top",
            "read the facts in its task; never merge",
            "Write the few lines at the top of the project’s Home, from the facts in your task.",
        ),
    ];
    if team {
        rows.retain(|(charter, ..)| !matches!(charter, 12 | 5));
        let coder = rows.get_mut(2).expect("coding agent");
        coder.3 = "read the code and the forge; change and push its branch; start sub-agents; never merge";
        let foreman = rows.get_mut(3).expect("foreman");
        foreman.2 = "When a coding agent asks: answers from the change’s words, or passes it up to you";
        rows.insert(
            3,
            (
                4,
                "Reviewer",
                "For each change: reviews it, and holds it until it approves",
                "read the code and the forge; never merge",
                "Review the change at the named head, against what it was asked to do.",
            ),
        );
    }
    let roles = rows
        .into_iter()
        .map(|(charter, name, who, can, asked)| w::CharterView { charter, card: agent(who, name, can, asked) })
        .collect();
    let view = w::View::Roles(w::RolesView { roles: List::from_boxed(roles) });
    let answer = w::ViewAnswer { view };
    step(
        root,
        Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::ReadDone {
                    read,
                    result: jig_client::Readout::Family {
                        family: wire::FORGE,
                        record: Some(wire::view_answer(&answer)),
                    },
                },
            },
        },
        out,
    );
}

fn act(root: &mut Domain, action: Act, out: &mut Queue<Request>) {
    step(root, Event::Act { action: Action::Pages(action) }, out);
}

fn fact(label: &str, value: &str) -> w::Fact {
    w::Fact { label: label.as_bytes().into(), value: value.as_bytes().into() }
}
fn card(who: &str, name: &str, facts: &[(&str, &str)]) -> w::Card {
    let mut rows = List::with_capacity(u32::try_from(facts.len()).expect("card facts"));
    for (label, value) in facts {
        rows.push(fact(label, value)).expect("card facts");
    }
    w::Card { line: None, who: who.as_bytes().into(), name: name.as_bytes().into(), facts: rows }
}
fn stop_card(who: &str, name: &str, line: &str, facts: &[(&str, &str)]) -> w::Card {
    w::Card { line: Some(line.as_bytes().into()), ..card(who, name, facts) }
}

fn model_stop(who: &str, name: &str, line: &str) -> w::Card {
    stop_card(who, name, line, &[("Model", "Claude Opus 5.5 · high")])
}

fn agent(who: &str, name: &str, can: &str, asked: &str) -> w::Card {
    // The derivation keeps the sentence whole within 184 bytes, both quotation marks included.
    let asked =
        bytes::concat(&["“".as_bytes(), bytes::utf8_prefix(asked.as_bytes(), 184 - "“”".len()), "”".as_bytes()]);
    card(
        who,
        name,
        &[
            ("Model", "Claude Opus 5.5 · high"),
            ("Can", can),
            ("Asked to", std::str::from_utf8(&asked).expect("UTF-8 instructions")),
        ],
    )
}

#[expect(clippy::too_many_lines, reason = "the fixture gives each derived stop its own card")]
fn stop(step: w::PathStep) -> w::Stop {
    use w::{
        Actor::{Agent, Bar, Code, Person},
        PathStep::{
            Approve, Ask, Branch, CatchUp, Check, Conflict, Draft, Merge, Plan, Prepare, Produce, ProduceMany, Prove,
            Repair, Resolve, Review, Turn, Verify,
        },
    };
    let rule = w::Opens::Rule(w::OpensRule { kind: 2, scope: PROJECT, number: 1 });
    let coder = w::Opens::Charter(w::OpensCharter { charter: 1 });
    let (actor, words, opens, card) = match step {
        Ask => (
            Person,
            "you ask",
            w::Opens::Nothing,
            stop_card("a person · asks for the change", "you", "You say what you want changed.", &[]),
        ),
        Draft => (
            Person,
            "draft",
            w::Opens::Nothing,
            stop_card(
                "a person · writes the draft with an agent",
                "you",
                "You work out what to build before starting the goal.",
                &[],
            ),
        ),
        Plan | w::PathStep::Design | w::PathStep::CloseOut => (
            Agent,
            "plan",
            w::Opens::Charter(w::OpensCharter { charter: 5 }),
            model_stop(
                "an agent · cuts the draft into changes",
                "the coordinator",
                "It designs the goal and splits it into changes.",
            ),
        ),
        Produce | ProduceMany | Repair | Resolve => {
            let (words, who, line) = match step {
                Produce => ("produce", "an agent · makes the change", "It writes the change on its own branch."),
                ProduceMany => {
                    ("produce ×n", "agents · make the goal's changes, in parallel", "Each change gets its own agent.")
                }
                Repair => (
                    "repair",
                    "an agent · fixes what failed",
                    "If CI or the review fails, an agent fixes it, then they run again.",
                ),
                Resolve => (
                    "resolve",
                    "an agent · fixes a conflict",
                    "If the change clashes with main, an agent fixes it, then the checks run again.",
                ),
                _ => unreachable!("coding steps"),
            };
            (Agent, words, coder, model_stop(who, "the coding agent", line))
        }
        Check => (
            Code,
            "check",
            rule,
            stop_card(
                "code · holds the change until CI passes",
                "CI",
                "CI runs the repository's checks on the change.",
                &[("Workflows", "ci.yml")],
            ),
        ),
        Review => (
            Agent,
            "review",
            w::Opens::Gate(w::OpensGate { number: 1, charter: 4 }),
            model_stop(
                "an agent · holds the change until it approves",
                "the reviewer",
                "It reads the change before it can land.",
            ),
        ),
        Approve => (
            Person,
            "you approve",
            rule,
            stop_card(
                "a person · an owner decides whether it lands",
                "owner",
                "Nothing lands until an owner approves it.",
                &[],
            ),
        ),
        Conflict => (
            Code,
            "conflict",
            w::Opens::Queue,
            stop_card(
                "code · finds a clash with main",
                "the queue",
                "When main has moved, it is merged into the change; a clash goes to resolve.",
                &[],
            ),
        ),
        Merge => (
            Code,
            "merge",
            w::Opens::Queue,
            stop_card("code · lands the change", "the queue", "Only the commit that passed its checks lands.", &[]),
        ),
        Verify => (
            Code,
            "verify",
            w::Opens::Tier(w::OpensTier { name: b"main checks".as_slice().into() }),
            stop_card(
                "code · checks what landed",
                "main checks",
                "The tier runs on main after each landing.",
                &[("Checks", "main checks")],
            ),
        ),
        Branch => (
            Bar,
            "main",
            w::Opens::Nothing,
            stop_card("a branch · where the change lands", "main", "The finished work lands here.", &[]),
        ),
        CatchUp | Prepare | Prove | Turn => unreachable!("the gallery ways use the queue"),
    };
    w::Stop { needed: false, over: Box::default(), actor, step, words: words.as_bytes().into(), opens, card }
}

fn branch(stops: Vec<w::Stop>) -> w::BranchPath {
    w::BranchPath {
        gathered: None,
        repository: Some(b"work/hello".as_slice().into()),
        branch: b"main".as_slice().into(),
        stops: List::from_boxed(stops.into_boxed_slice()),
    }
}
pub(super) fn land_path() -> w::BranchPath {
    path(0)
}

fn path(index: usize) -> w::BranchPath {
    use w::PathStep::{
        Approve, Ask, Branch, Check, Conflict, Draft, Merge, Plan, Produce, ProduceMany, Repair, Resolve, Review,
        Verify,
    };
    let stops = match index {
        0 => vec![Ask, Produce, Check, Repair, Check, Approve, Conflict, Resolve, Merge, Branch],
        1 => vec![Ask, Produce, Check, Review, Repair, Check, Conflict, Resolve, Merge, Branch],
        2 => {
            vec![
                Draft,
                Plan,
                ProduceMany,
                Merge,
                Check,
                Repair,
                Branch,
                Check,
                Conflict,
                Resolve,
                Merge,
                Verify,
                Branch,
            ]
        }
        _ => unreachable!("three stock ways"),
    };
    let mut stops: Vec<_> = stops.into_iter().map(stop).collect();
    if index == 0 {
        stops[3].card.line = Some(b"If CI fails, an agent fixes it, then CI runs again.".as_slice().into());
    }
    if index == 2 {
        stops[3].card = stop_card(
            "code · lands each change into the goal's branch",
            "the queue",
            "Each checked change joins the goal's branch.",
            &[],
        );
        let goal_check = stops.get_mut(4).expect("goal tier");
        let mut parts = goal_check.clone();
        parts.opens = w::Opens::Tier(w::OpensTier { name: b"goal checks".as_slice().into() });
        parts.card = stop_card(
            "code · checks the goal's branch",
            "goal checks",
            "The tier checks work on the goal's branch.",
            &[("Checks", "goal checks")],
        );
        *goal_check = parts;
        let repair = stops.get_mut(5).expect("goal repair");
        let mut parts = repair.clone();
        parts.opens = w::Opens::Charter(w::OpensCharter { charter: 5 });
        parts.card = model_stop(
            "an agent · fixes what failed",
            "the coordinator",
            "If a gate fails, an agent fixes it, then the gates run again.",
        );
        *repair = parts;
        let goal = stops.get_mut(6).expect("goal landing");
        let mut parts = goal.clone();
        parts.words = b"goal branch".as_slice().into();
        parts.card =
            stop_card("a branch · holds the goal's changes", "goal branch", "They land on main together, as one.", &[]);
        *goal = parts;
    }
    branch(stops)
}
fn own() -> w::BranchPath {
    use w::PathStep::{Ask, Branch, Merge, Produce};
    branch(vec![stop(Ask), stop(Produce), stop(Merge), stop(Branch)])
}

fn delivered_path(index: usize, name: Option<&str>) -> w::BranchPath {
    let path = path(index);
    let Some(name) = name.filter(|name| is_how(name)) else { return path };
    let mut parts = path;
    let mut stops = parts.stops.into_boxed().into_vec();
    if name == "how-approve" {
        stops.retain(|stop| {
            !matches!(&stop.step, w::PathStep::Check | w::PathStep::Verify)
                && (index != 0 || stop.step != w::PathStep::Repair)
        });
    } else if index != 2 {
        let main = stops.len().checked_sub(1).expect("main bar");
        stops.insert(main, stop(w::PathStep::Verify));
    }
    if name == "how-follows" {
        for stop in &mut stops {
            if stop.step == w::PathStep::Verify {
                let mut parts = stop.clone();
                parts.card = stop_card(
                    "code · checks what landed",
                    "fuzz",
                    "The tier runs on main after each landing.",
                    &[("Checks", "fuzzing for 6 hours")],
                );
                *stop = parts;
            }
        }
    }
    parts.stops = List::from_boxed(stops.into_boxed_slice());
    parts
}

pub(super) fn follow_row(
    paths: &[&[u8]],
    start: w::FollowStart,
    lag: u32,
    verdict: Option<w::FollowVerdict>,
) -> w::FollowView {
    let repo = w::FollowRepository { forge: 1, repository: 7 };
    let setting = w::Follow {
        source: w::FollowSource {
            repository: repo.clone(),
            branch: b"main".as_slice().into(),
            paths: List::from_boxed(paths.iter().map(|p| Box::from(*p)).collect()),
        },
        target: w::FollowTarget { repository: repo, branch: b"main".as_slice().into() },
        owner: w::FollowOwner::Person(w::FollowPerson { person: 4 }),
        start,
        way: None,
        verification: w::FollowCheck {
            workflow: b".forgejo/workflows/vsr-tests.yml".as_slice().into(),
            artifact: b"results".as_slice().into(),
            format: w::FollowFormat::Junit,
        },
    };
    let parity = verdict.map(|verdict| w::FollowParity {
        source: [0xab; 32],
        head: [0xcd; 32],
        verdict,
        run: b"check".as_slice().into(),
    });
    w::FollowView {
        number: 1,
        setting,
        source: b"cowsql/vsr".as_slice().into(),
        source_branch: b"main".as_slice().into(),
        target: b"cowsql/vsr-rs".as_slice().into(),
        target_branch: b"main".as_slice().into(),
        task: None,
        stopped: None,
        lag,
        entries: List::with_capacity(0),
        skips: List::with_capacity(0),
        parity,
    }
}
pub(super) fn follows(root: &mut Domain, watch: Token, out: &mut Queue<Request>) {
    let row = follow_row(&[b"src", b"include"], w::FollowStart::Owner, 2, Some(w::FollowVerdict::Passed));
    let panel = w::FollowsPanel {
        project: PROJECT,
        follows: List::from_boxed(Box::new([row])),
        dependencies: List::with_capacity(0),
    };
    for up in [
        jig_client::Up::Watched { watch, event: c::WatchEvent::Opened },
        jig_client::Up::FamilyDelivered {
            watch,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::follows_panel(&panel),
            },
            digest: [0; 32],
        },
    ] {
        step(root, Event::Client { event: jig_client::Event::Up { up } }, out);
    }
}
pub(super) fn how_project() -> c::Project {
    let mut project = super::team::project(4, true);
    project.members.get_mut(0).expect("Pat").name = doc("Pat");
    project.current_period = Some(c::PoolLedger {
        source: c::Funder::Period { project: PROJECT, period: 1 },
        parent: None,
        numbers: c::Numbers { budget: 1000, spent: 0, spent_below: 0, reserved: 0 },
        left: 1000,
        closed: false,
        began: Some(skein_lib::Wall::from_nanos(468_000_000_000_000)),
        next: Some(skein_lib::Wall::from_nanos(1_072_800_000_000_000)),
    });
    project
}
pub(super) fn standing() -> c::Tasks {
    let mut task = super::base_task(41, "Owns the tests");
    task.project = PROJECT;
    task.label = 3;
    task.chip.phase = c::Phase::Running;
    task.budget.numbers.budget = 40;
    task.budget.left = 28;
    c::Tasks { live_tail: None, ended_mark: 0, rows: List::from_boxed(Box::new([super::task_line(task)])), more: false }
}
