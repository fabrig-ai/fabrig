//! The root makes each reader's ways through the core's watch and commit barrier
//! (temper/docs/design/domain/forge/change/branch-path.md; temper/docs/design/client/forge/records.md).
use jig_domain_core::{
    documents::{Watched, Window},
    settings as core_settings,
};
use jig_domain_people as people;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain::{self as engine, Delivery, Event, PartyInput, ways};
use temper_engine_domain_forge::{self as forge, settings};
use temper_engine_domain_world::{
    direct::Driver, fixtures, forge_stand::ForgeStand, host_tool::host_tool, kinds, store::Store,
};

#[path = "ways/roles.rs"]
mod roles;

const PROJECT: u32 = 1;
const FORGE: u16 = 1;
const WATCHER: Token = Token::new(700);
// The direct driver's eight passes reach an unacknowledged journal commit.
const HELD_PASSES: usize = 8;

fn configuration() -> (engine::Config, engine::Limits) {
    let mut limits = kinds::limits();
    limits.documents.roles = limits.documents.roles.max(2);
    limits.people.requests = 6; // Initial roles, three settings changes, adoption and changed roles.
    limits.authority.roles = 2; // Owner and member.
    limits.people.people = 3; // Owner, member and deployment service.
    limits.people.holdings = 3; // Owner of deployment and project, then member of project.
    let mut config = kinds::configuration(&limits);
    let policy = &mut config.core.seed_projects[0].policy.policy;
    let mut member = policy.roles[0].clone();
    member.number = people::Role::Member.number();
    policy.roles = Box::new([policy.roles[0].clone(), member]);
    (config, limits)
}

fn driver() -> Driver {
    let (config, limits) = configuration();
    let mut driver = Driver::cold(Store::with_limits(&limits), config, &limits);
    driver.forge = Some(ForgeStand::new());
    driver.settle();
    driver.sign_in();
    driver.settle();
    driver
}

fn watch(driver: &mut Driver, sign_in: u64) {
    driver.send(Event::Party(PartyInput::Watch {
        watcher: WATCHER,
        sign_in,
        subject: Watched::Application {
            scope: people::ApplicationScope::Project(PROJECT),
            connector: 0,
            subject: Token::new(ways::subject(PROJECT)),
        },
        window: Window { rows: 1, after: None },
    }));
}

fn documents(driver: &Driver) -> Vec<&ways::WaysDocument> {
    driver
        .delivered
        .iter()
        .filter_map(|delivery| match delivery {
            Delivery::Ways { watcher, document } => {
                assert_eq!(*watcher, WATCHER);
                Some(document.as_ref())
            }
            _ => None,
        })
        .collect()
}

fn ack(driver: &mut Driver) {
    driver.send(Event::Party(PartyInput::Delivered { watcher: WATCHER }));
    driver.settle();
}

fn rule() -> settings::LandingRule {
    settings::LandingRule {
        sets: Box::new([]),
        pattern: forge::GatePattern {
            segments: Box::new([b"branch".as_slice().into()]),
            last: forge::GateLast::Open(Box::new([])),
        },
        enforce: true,
        ci: false,
        up_to_date: false,
        gates: Box::new([]),
        approvals: Box::new([]),
    }
}

fn change(driver: &mut Driver, key: u8, items: Box<[core_settings::Item]>) {
    driver.send(kinds::change(driver.session(), kinds::revision(&driver.store.rows), key, items));
}

fn set_roles(driver: &mut Driver, key: u8, holdings: Box<[people::Holding]>) {
    driver.send(Event::Party(PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(u64::from(key))),
                sign_in: driver.session(),
                key: [key; 16],
            },
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::SetRoles { holdings },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
}

fn member(driver: &mut Driver) -> u64 {
    driver.send(Event::Party(PartyInput::SignedIn {
        until: None,
        held: None,
        reply_to: ReplyTo::new(Token::new(11)),
        identity: people::Identity {
            key: forge::user_key(1, 8),
            login: b"member".as_slice().into(),
            name: Box::new([]),
        },
    }));
    driver.settle();
    let owner_session = driver.session();
    let owner = driver
        .delivered
        .iter()
        .find_map(|delivery| match delivery {
            Delivery::WebReply { reply: people::Reply::SignedIn { person, sign_in, .. }, .. }
                if *sign_in == owner_session =>
            {
                Some(*person)
            }
            _ => None,
        })
        .expect("owner sign-in reply");
    let (person, session) = driver
        .delivered
        .iter()
        .find_map(|delivery| match delivery {
            Delivery::WebReply { reply: people::Reply::SignedIn { person, sign_in, .. }, .. }
                if *sign_in != owner_session =>
            {
                Some((*person, *sign_in))
            }
            _ => None,
        })
        .expect("member sign-in reply");
    set_roles(
        driver,
        12,
        Box::new([
            people::Holding { person: owner, role: people::Role::Owner },
            people::Holding { person, role: people::Role::Member },
        ]),
    );
    session
}

#[test]
fn a_ways_watch_delivers_the_readers_permission_after_commit() {
    for (is_member, may_change) in [(false, true), (true, false)] {
        let mut driver = driver();
        let session = if is_member { member(&mut driver) } else { driver.session() };
        change(
            &mut driver,
            20,
            Box::new([kinds::item(9, 0, 1, &settings::Value::CharterWords(b"makes changes".as_slice().into()))]),
        );
        watch(&mut driver, session);
        for _ in 0..HELD_PASSES {
            driver.advance(false);
        }
        assert!(documents(&driver).is_empty(), "the document stays behind the commit barrier");
        driver.settle();
        let got = documents(&driver);
        assert_eq!(got.len(), 1, "{is_member}: {:?}", driver.delivered);
        let document = got[0];
        assert_eq!(document.project, PROJECT);
        assert_eq!(document.may_change, may_change);
    }
}

#[test]
fn a_project_without_ways_toml_watches_the_stock_catalogue() {
    let mut driver = driver();
    let session = driver.session();
    watch(&mut driver, session);
    driver.settle();
    let documents = documents(&driver);
    let [panel] = documents.as_slice() else { panic!("one initial ways document") };
    let offered: Vec<_> = panel.offered.iter().map(|row| row.name.as_ref()).collect();
    assert_eq!(offered, [b"land".as_slice(), b"change", b"goal", b"milestone"]);
    for row in &panel.offered {
        let path = row.path.as_ref().expect("every stock way lands");
        assert_eq!(path.branch, panel.own.branch);
        assert!(!path.stops.is_empty());
        assert!(row.faults.is_empty());
    }
}

#[test]
fn committed_settings_adoptions_and_roles_mark_the_ways_watch() {
    let mut driver = driver();
    let _next_owner = member(&mut driver);
    let session = driver.session();
    watch(&mut driver, session);
    driver.settle();
    ack(&mut driver);
    let mut floor = rule();
    floor.pattern.segments = Box::new([b"forge".as_slice().into()]);
    change(&mut driver, 20, Box::new([kinds::item(1, 0, 1, &settings::Value::Rule(floor))]));
    for _ in 0..HELD_PASSES {
        driver.advance(false);
    }
    assert_eq!(documents(&driver).len(), 1, "the refreshed document waits for the rule's commit");
    driver.settle();
    assert_eq!(documents(&driver).len(), 2, "the rule's commit marks ways");
    ack(&mut driver);
    let mut charter = temper_engine_domain_world::walking::charter();
    charter.policy.instructions = b"Read the changed settings.".as_slice().into();
    change(
        &mut driver,
        21,
        Box::new([core_settings::Item {
            setting: core_settings::Setting::Charter(1),
            edit: core_settings::Edit::Set(core_settings::Value::Charter(Box::new(charter))),
        }]),
    );
    driver.settle();
    assert_eq!(documents(&driver).len(), 3, "jig's committed settings mark ways");
    ack(&mut driver);
    driver.send(Event::Party(PartyInput::Application {
        scope: people::ApplicationScope::Project(PROJECT),
        reply_to: ReplyTo::new(Token::new(30)),
        sign_in: driver.session(),
        key: [30; 16],
        digest: [30; 32],
        carried: None,
        // Observe adoption apart from the home's separate revision mark.
        request: engine::Application::Forge(forge::Ask::Adopt(forge::Adoption {
            home: false,
            ..fixtures::adoption(FORGE)
        })),
    }));
    driver.settle();
    let got = documents(&driver);
    assert_eq!(got.len(), 4, "adoption marks ways");
    assert_eq!(got[3].own.repository.as_deref(), Some(b"org/repo".as_slice()));
    ack(&mut driver);
    let mut holdings = driver
        .store
        .rows
        .values()
        .find_map(|record| match record {
            engine::Record::Core(jig_domain_core::Record::People(people::Stored::Roles {
                project: PROJECT,
                holdings,
            })) => Some(holdings.clone()),
            _ => None,
        })
        .expect("project role record");
    for holding in &mut holdings {
        holding.role = if holding.role == people::Role::Owner { people::Role::Member } else { people::Role::Owner };
    }
    set_roles(&mut driver, 40, holdings);
    let got = documents(&driver);
    assert_eq!(
        got.len(),
        5,
        "the reader's new role marks ways: {:?}",
        driver
            .delivered
            .iter()
            .filter(|delivery| matches!(delivery, Delivery::WebReply { .. } | Delivery::WatchEnded { .. }))
            .collect::<Vec<_>>()
    );
    assert!(!got[4].may_change, "the reader is now a member");
}

const VIEW_REPLY: Token = Token::new(800);
const CHANNEL: Token = Token::new(7);
const VIEW_MAIN: &[&str] =
    &["you ask", "produce", "check", "review", "repair", "check", "conflict", "resolve", "merge", "verify", "main"];
const VIEW_OTHER: &[&str] =
    &["you ask", "produce", "check", "review", "repair", "check", "conflict", "resolve", "merge", "other"];
const VIEW_AFTER_OWNER: &[&str] = &[
    "you ask",
    "produce",
    "check",
    "review",
    "repair",
    "check",
    "you approve",
    "conflict",
    "resolve",
    "merge",
    "verify",
    "main",
];
const VIEW_AFTER_MEMBER: &[&str] = &[
    "you ask",
    "produce",
    "check",
    "review",
    "repair",
    "check",
    "an owner approves",
    "conflict",
    "resolve",
    "merge",
    "verify",
    "main",
];
const VIEW_LANDING: &[u8] = b"[landing]\ntier_retries = 1\nverification_bound_ms = 60000\n";
const VIEW_WAY_LINE: &str = "Hand in a change.";
const VIEW_WAY_FILES: &[(&[u8], &[u8])] = &[
    (b".temper/ways.toml", b"offer = ['ship']\n"),
    (
        b".temper/ways/ship.toml",
        br"headline = 'Land it'
line = 'Hand in a change.'
start = 'land'
takes = ['diff']
[tasks.land]
executor = 'change'
producer = 'handed'
into = 'base'
",
    ),
];
const ADOPT_VIEW_HOME: u8 = 30;
const UNKNOWN_VIEW_ADDRESSES: &str =
    "views: way NAME [tN] · path OWNER/NAME [BRANCH] · proposal tN/K · charter N · rule K/N.";

fn view_driver() -> (Driver, engine::Assignment) {
    let (mut config, mut limits) = configuration();
    // One owner of the deployment and project, plus a project member and a stranger.
    limits.people.initial_owners = 2;
    limits.people.holdings = 4;
    limits.people.people = 4;
    limits.people.sign_ins = 3;
    limits.people.requests = 12;
    config.core.kinds = temper_engine_service_stock::stock::kinds(&limits, config.core.connectors[0]);
    limits.tasks.parameters = 4; // A tier procedure carries repository, tip, tier and run.
    limits.tasks.spec_bytes = 256; // The tier specification includes its commit and branch.
    let settings_family = config.core.settings.tools.settings;
    config.core.defaults.rules.ceiling.tools.0 |= settings_family;
    config.core.defaults.charters[0].policy.tools.0 |= settings_family;
    for project in &mut config.core.seed_projects {
        project.policy.policy.ceiling.tools.0 |= settings_family;
        for role in &mut project.policy.policy.roles {
            role.authority.tools.0 |= settings_family;
        }
    }
    let mut owner = config.core.owners[0].clone();
    owner.project = people::DEPLOYMENT;
    config.core.owners = Box::new([config.core.owners[0].clone(), owner]);
    let mut template = config.core.defaults.templates[1].clone();
    template.number = 4;
    template.executor = people::TemplateExecutor::Charter(1);
    template.resources = Box::new([people::Symbol { connector: 0, symbol: 1 }]);
    config.core.defaults.templates = config.core.defaults.templates.into_vec().into_iter().chain([template]).collect();
    let mut driver = Driver::cold(Store::with_limits(&limits), config, &limits);
    driver.forge = Some(ForgeStand::new());
    driver.settle();
    driver.sign_in();
    driver.settle();
    let run = view_agent(&mut driver);
    let mut files = VIEW_WAY_FILES.to_vec();
    files.extend([
        (temper_protocol_temper_dir::LANDING_TOML, VIEW_LANDING),
        (temper_protocol_temper_dir::CI_TOML, b"[[tiers]]\nname = 'focused'\nworkflow = 'checks.yml'\nartifact = 'result'\nformat = 'junit'\nbranch = 'main'\n".as_slice()),
        (b".forgejo/workflows/checks.yml".as_slice(), b"on: workflow_dispatch\n".as_slice()),
    ]);
    driver.adopt_way_home(ADOPT_VIEW_HOME, &files, &[]);
    // A second revision lets @revision 1 exercise the newest-only contract.
    change(
        &mut driver,
        31,
        Box::new([kinds::item(
            9,
            0,
            1,
            &settings::Value::CharterWords(b"Complete the task within its authority.".as_slice().into()),
        )]),
    );
    driver.settle();
    (driver, run)
}

fn read_view(driver: &mut Driver, sign_in: u64, address: &str) -> Result<ways::View, jig_domain_core::reads::Why> {
    driver.delivered.clear();
    driver.send(Event::Party(PartyInput::ForgeRead {
        reply: ReplyTo::new(VIEW_REPLY),
        sign_in,
        scope: people::ApplicationScope::Project(PROJECT),
        query: engine::ForgeRead::View { project: PROJECT, address: address.as_bytes().into() },
    }));
    driver.settle();
    driver
        .delivered
        .iter()
        .find_map(|delivery| match delivery {
            Delivery::ForgeRead { reply, answer: engine::ForgeReadAnswer::View(view) }
                if *reply == ReplyTo::new(VIEW_REPLY) =>
            {
                Some(Ok(view.as_ref().clone()))
            }
            Delivery::Read { reply, answer: jig_domain_core::reads::Answer::None(why) }
                if *reply == ReplyTo::new(VIEW_REPLY) =>
            {
                Some(Err(*why))
            }
            _ => None,
        })
        .expect("one terminal view answer")
}

fn view_agent(driver: &mut Driver) -> engine::Assignment {
    driver.send(Event::Party(PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(39)),
                sign_in: driver.session(),
                key: [39; 16],
            },
            jig_domain_contract::requests::ApplicationScope::Own,
            jig_domain_contract::ops::Op::AccountChange {
                holder: people::AccountHolder::Deployment,
                change: people::AccountChange::AddKey { provider: 1, join: None, digest: [39; 32] },
            },
        )),
        carrying: Some(jig_domain_core::Carrying::Key(jig_domain_core::Carried {
            number: 1_u64 << 63,
            digest: [39; 32],
        })),
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
    driver.hello(CHANNEL);
    driver.period();
    driver.settle();
    driver.send(Event::Party(PartyInput::Act {
        act: Box::new({
            let intent = driver.chat_ask(PROJECT, b"Explain the ways");
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(40)),
                    sign_in: driver.session(),
                    key: [40; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
    driver.last_assignment()
}

fn view_proposal(driver: &mut Driver, run: &engine::Assignment) -> (u64, u64) {
    let home = driver.root.forge().home(PROJECT).expect("preview home");
    let segments = [b"forge".as_slice(), home.host.as_ref(), home.owner.as_ref(), home.name.as_ref(), b"branch"];
    let pattern = segments.map(crate::configuring::hex_segment);
    let value = serde_json::json!({
        "pattern":{"segments":pattern,"last":{"exact":"6d61696e"}},
        "enforce":true,"ci":false,"up_to_date":false,"gates":[],
        "approvals":[{"role":0,"people":1,"freshness":"clean"}]
    });
    let input = serde_json::json!({"against": kinds::revision(&driver.store.rows), "reason":"Let the owner approve", "items":[{"setting":{"kind":"landing-rule","number":1},"set":value}]});
    let (body, error) = host_tool(driver, run, 1, b"propose_settings", input.to_string().as_bytes());
    assert!(!error, "{}", String::from_utf8_lossy(&body));
    let proposal = driver.task(run.task).expect("proposing task").proposal.as_ref().expect("waiting proposal").number;
    (run.task, proposal)
}

fn words(path: &ways::Path) -> Vec<&str> {
    path.stops.iter().map(|stop| std::str::from_utf8(&stop.words).expect("path words are text")).collect()
}

#[derive(Debug, PartialEq, Eq)]
enum Picture {
    Way { name: String, line: String, repository: Option<String>, branch: String, current: bool },
    Path { repository: Option<String>, branch: String, words: Vec<String> },
    Proposal { before: Vec<String>, after: Vec<String> },
    Charter { number: u32, who: String, name: String, facts: Vec<(String, String)> },
    Rule { kind: u32, number: u32, who: String, name: String, facts: Vec<(String, String)> },
    Roles(Vec<(String, String)>),
    NotDrawn(String),
}
fn strings(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}
fn drawn(view: ways::View) -> Picture {
    let text = |bytes: Box<[u8]>| String::from_utf8(bytes.into()).expect("view text");
    match view {
        ways::View::Way(way) => Picture::Way {
            name: text(way.name),
            line: text(way.line),
            repository: way.path.repository.map(text),
            branch: text(way.path.branch),
            current: way.current,
        },
        ways::View::Path(path) => Picture::Path {
            words: strings(&words(&path)),
            repository: path.repository.map(text),
            branch: text(path.branch),
        },
        ways::View::Proposal { before, after } => {
            Picture::Proposal { before: strings(&words(&before)), after: strings(&words(&after)) }
        }
        ways::View::Charter { charter, card } => Picture::Charter {
            number: charter,
            who: text(card.who),
            name: text(card.name),
            facts: card.facts.into_iter().map(|fact| (text(fact.label), text(fact.value))).collect(),
        },
        ways::View::Rule { kind, number, card } => Picture::Rule {
            kind,
            number,
            who: text(card.who),
            name: text(card.name),
            facts: card.facts.into_iter().map(|fact| (text(fact.label), text(fact.value))).collect(),
        },
        ways::View::Roles(roles) => {
            Picture::Roles(roles.into_iter().map(|(_, card)| (text(card.name), text(card.who))).collect())
        }
        ways::View::NotDrawn(words) => Picture::NotDrawn(text(words)),
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "view address and rule card rows share one project and proposal")]
fn views_draw_stored_ways_paths_charters_and_waiting_proposals() {
    let (mut driver, run) = view_driver();
    let member = member(&mut driver);
    let owner = driver.session();
    let (task, proposal) = view_proposal(&mut driver, &run);
    let proposal_address = format!("proposal t{task}/{proposal}");
    let newest = kinds::revision(&driver.store.rows);
    let mut project_rule = rule();
    project_rule.approvals =
        Box::new([settings::RuleApproval { role: 0, people: 1, freshness: forge::JudgeFreshness::Clean }]);
    let mut proposal_decided = false;
    let mut home_written = false;
    for (address, session, accept, expected) in [
        ("roles".to_owned(), owner, false, Picture::Roles(vec![("Chat".into(), "For each chat: Complete the task within its authority.".into()), ("Coding agent".into(), "For each change: makes each change, repairs it and resolves its conflicts".into()), ("Reviewer".into(), "For each change: reviews each change at its head, and holds it until it approves".into())])),
        ("path org/repo".to_owned(), owner, false, Picture::Path { repository: Some("org/repo".into()), branch: "main".into(), words: strings(VIEW_MAIN) }),
        ("path org/repo other".to_owned(), owner, false, Picture::Path { repository: Some("org/repo".into()), branch: "other".into(), words: strings(VIEW_OTHER) }),
        ("path org/repo @revision 1".to_owned(), owner, false, Picture::NotDrawn(format!("revision 1 isn't drawn yet; views draw the newest settings, revision {newest}."))),
        ("charter 4".to_owned(), owner, false, Picture::Charter { number: 4, who: "an agent".into(), name: "the reviewer".into(), facts: vec![("Models".into(), "scripted".into()), ("Can".into(), "read the code and the forge; change and push its branch; run commands; start sub-agents; never merge".into()), ("Wakes".into(), "at once on words, results, failures and questions".into()), ("Asked to".into(), "Complete the task within its authority.".into())] }),
        (format!("path org/repo @revision {newest}"), owner, false, Picture::Path { repository: Some("org/repo".into()), branch: "main".into(), words: strings(VIEW_MAIN) }),
        ("rule 2/1".to_owned(), owner, false, Picture::Rule { kind: 2, number: 1, who: "a landing rule · holds a merge until it is met".into(), name: "the project's rule 1".into(), facts: vec![("Covers".into(), "every branch".into()), ("Asks".into(), "CI, up to date".into()), ("Gates".into(), "the reviewer, blocking, at a clean head".into())] }),
        ("rule 1/1".to_owned(), owner, false, Picture::NotDrawn("no rule 1/1.".into())),
        ("rule 3/1".to_owned(), owner, false, Picture::NotDrawn(format!("no view rule 3/1; {UNKNOWN_VIEW_ADDRESSES}"))),
        ("rule 2/0".to_owned(), owner, false, Picture::NotDrawn(format!("no view rule 2/0; {UNKNOWN_VIEW_ADDRESSES}"))),
        ("rule 2/1 @revision 2".to_owned(), owner, false, Picture::NotDrawn(format!("no view rule 2/1 @revision 2; {UNKNOWN_VIEW_ADDRESSES}"))),
        ("path org/missing".to_owned(), owner, false, Picture::NotDrawn("no repository org/missing in this project.".into())),
        ("proposal p99/1".to_owned(), owner, false, Picture::NotDrawn("no proposal p99/1.".into())),
        ("proposal t99/1".to_owned(), owner, false, Picture::NotDrawn("no proposal t99/1.".into())),
        ("path malformed".to_owned(), owner, false, Picture::NotDrawn(format!("no view path malformed; {UNKNOWN_VIEW_ADDRESSES}"))),
        ("charter 99".to_owned(), owner, false, Picture::NotDrawn("no charter 99.".into())),
        (proposal_address.clone(), owner, false, Picture::Proposal { before: strings(VIEW_MAIN), after: strings(VIEW_AFTER_OWNER) }),
        ("way You approve".to_owned(), owner, false, Picture::NotDrawn(format!("no view way You approve; {UNKNOWN_VIEW_ADDRESSES}"))),
        ("way ship".to_owned(), owner, false, Picture::Way { name: "ship".into(), line: VIEW_WAY_LINE.into(), repository: Some("org/repo".into()), branch: "main".into(), current: true }),
        ("charter 99".to_owned(), member, false, Picture::NotDrawn("no charter 99.".into())),
        (proposal_address.clone(), member, false, Picture::Proposal { before: strings(VIEW_MAIN), after: strings(VIEW_AFTER_MEMBER) }),
        (proposal_address.clone(), owner, true, Picture::NotDrawn(format!("proposal t{task}/{proposal} is decided; a decided proposal's paths aren't drawn yet."))),
        ("rule 2/1".to_owned(), owner, false, Picture::Rule { kind: 2, number: 1, who: "a landing rule · holds a merge until it is met".into(), name: "the project's rule 1".into(), facts: vec![("Covers".into(), "every branch".into()), ("Approvals".into(), "you approve".into())] }),
        ("rule 2/1".to_owned(), member, false, Picture::Rule { kind: 2, number: 1, who: "a landing rule · holds a merge until it is met".into(), name: "the project's rule 1".into(), facts: vec![("Covers".into(), "every branch".into()), ("Approvals".into(), "an owner approves".into())] }),
    ] {
        if accept {
            let project_rule_before = driver.root.forge().landing_rules(PROJECT).into_iter().find(|rule| rule.scope == PROJECT);
            driver.send(Event::Party(PartyInput::Act { act: Box::new(jig_domain_contract::ops::Act::one(jig_domain_contract::ops::Actor::Party { reply: ReplyTo::new(Token::new(50)), sign_in: owner, key: [50; 16] }, jig_domain_contract::requests::ApplicationScope::Project(people::DEPLOYMENT), jig_domain_contract::ops::Op::DecideProposal { proposer: people::Proposer::Task(task), proposal, decision: people::ProposalDecision::Accept, running: Some(people::Running::Stays) })), carrying: None, models: Box::new([]), kinds: Box::new([]) }));
            driver.settle();
            assert_eq!(
                driver.root.forge().landing_rules(PROJECT).into_iter().find(|rule| rule.scope == PROJECT),
                project_rule_before,
                "accepting a deployment proposal does not change the project's rule",
            );
            proposal_decided = true;
        }
        if proposal_decided && !home_written && address == "rule 2/1" {
            write_view_rule(&mut driver, &[project_rule.clone()]);
            home_written = true;
        }
        assert_eq!(drawn(read_view(&mut driver, session, &address).expect("authorized view")), expected, "{address}");
    }
    for (key, forge_pattern, last, covers) in [
        (70, false, forge::GateLast::Exact(b"main".as_slice().into()), "the branch main"),
        (71, false, forge::GateLast::Open(b"temper".as_slice().into()), "branches beginning temper"),
        (72, true, forge::GateLast::Exact(b"main".as_slice().into()), "org/repo's branch main"),
        (73, true, forge::GateLast::Open(Box::new([])), "org/repo's every branch"),
        (74, true, forge::GateLast::Open(b"temper".as_slice().into()), "org/repo's branches beginning temper"),
    ] {
        let mut advice = rule();
        advice.enforce = false;
        if forge_pattern {
            advice.pattern.segments = [b"forge".as_slice(), b"host", b"org", b"repo"].map(Box::from).into();
        }
        advice.pattern.last = last;
        advice.gates = Box::new([
            settings::RuleGate { number: 1, blocking: true, freshness: forge::JudgeFreshness::Exact },
            settings::RuleGate { number: 2, blocking: false, freshness: forge::JudgeFreshness::Clean },
        ]);
        advice.approvals = Box::new([
            settings::RuleApproval { role: 0, people: 2, freshness: forge::JudgeFreshness::Clean },
            settings::RuleApproval { role: 1, people: 1, freshness: forge::JudgeFreshness::Exact },
        ]);
        let kind = if forge_pattern { 1 } else { 2 };
        let scope = if forge_pattern { 0 } else { PROJECT };
        if forge_pattern {
            let against = kinds::revision(&driver.store.rows);
            driver.send(kinds::change(
                owner,
                against,
                key,
                Box::new([kinds::item(kind, scope, 1, &settings::Value::Rule(advice))]),
            ));
            driver.settle();
            assert_eq!(kinds::revision(&driver.store.rows), against + 1, "{key}: {:?}", driver.delivered);
        } else {
            write_view_rule(&mut driver, &[advice]);
        }
        assert_eq!(
            drawn(read_view(&mut driver, member, &format!("rule {kind}/1")).expect("rule advice")),
            Picture::Rule {
                kind,
                number: 1,
                who: "a landing rule · advice, enforcing nothing".into(),
                name: if forge_pattern { "the deployment's rule 1" } else { "the project's rule 1" }.into(),
                facts: vec![
                    ("Covers".into(), covers.into()),
                    ("Gates".into(), "the reviewer, advice; the reviewer, advice, at a clean head".into()),
                    ("Approvals".into(), "an owner approves ×2; a role 1 approves".into())
                ],
            }
        );
    }
    write_view_rule(&mut driver, &[]);
    let restored = drawn(read_view(&mut driver, owner, "rule 2/1").expect("stock rule from cleared file"));
    assert_eq!(
        restored,
        Picture::Rule {
            kind: 2,
            number: 1,
            who: "a landing rule · holds a merge until it is met".into(),
            name: "the project's rule 1".into(),
            facts: vec![
                ("Covers".into(), "every branch".into()),
                ("Asks".into(), "CI, up to date".into()),
                ("Gates".into(), "the reviewer, blocking, at a clean head".into())
            ],
        }
    );
    let owner_view = read_view(&mut driver, owner, "charter 4");
    assert_eq!(read_view(&mut driver, member, "charter 4"), owner_view);
    driver.send(Event::Party(PartyInput::SignedIn {
        until: None,
        held: None,
        reply_to: ReplyTo::new(Token::new(60)),
        identity: people::Identity {
            key: forge::user_key(1, 9),
            login: b"stranger".as_slice().into(),
            name: Box::new([]),
        },
    }));
    driver.settle();
    let stranger = driver
        .delivered
        .iter()
        .find_map(|delivery| match delivery {
            Delivery::WebReply { reply: people::Reply::SignedIn { sign_in, .. }, .. } => Some(*sign_in),
            _ => None,
        })
        .expect("stranger sign-in");
    assert_eq!(read_view(&mut driver, stranger, "way Agents review"), Err(jig_domain_core::reads::Why::Unknown));
    close_view_chat(&mut driver, &run, owner, proposal);
    // Let the configured tier finish its pending poll before the restart oracle takes its snapshot.
    if let Some(due) = driver.root.next_deadline(&driver.env) {
        driver.fire_at(skein_lib::Duration::from_nanos(due.as_nanos()));
        driver.settle();
    }
}

fn close_view_chat(driver: &mut Driver, run: &engine::Assignment, owner: u64, proposal: u64) {
    use jig_domain_tasks as tasks;
    const REPLY: &[u8] = b"The ways are explained.";
    let decision = driver
        .task(run.task)
        .expect("live proposing chat")
        .inbox
        .iter()
        .find(|word| {
            matches!(word.kind,
            tasks::MessageKind::SettingsDecision { proposal: named, outcome: tasks::SettingsOutcome::Accepted { .. } }
                if named == proposal)
        })
        .expect("the run hears its accepted proposal")
        .number;
    driver.send(temper_engine_domain_world::protocol::turn(
        CHANNEL,
        run.task,
        run.attempt,
        1,
        0,
        Some(decision),
        REPLY,
    ));
    driver.settle();
    driver.answer(
        CHANNEL,
        run.task,
        run.attempt,
        0,
        tasks::End::Finished { result: tasks::TaskResult::Report { words: REPLY.into() }, cancel_delegates: false },
        engine::Parts::none(),
    );
    driver.settle();
    let parked = driver.task(run.task).expect("finish leaves the conversation live");
    assert_eq!(parked.phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(parked.last_answer(), Some(run.attempt));
    assert_eq!(parked.tries(), tasks::Tries::NONE);
    assert!(parked.inbox.is_empty(), "the turn kept the proposal decision as read");
    let token = Token::new(61);
    driver.send(Event::Party(PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party { reply: ReplyTo::new(token), sign_in: owner, key: [61; 16] },
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Cancel {
                task: run.task,
                reason: b"Chat closed".as_slice().into(),
                grace: None,
            },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
    assert!(driver.delivered.iter().any(|delivery| matches!(delivery,
        Delivery::WebReply { to, reply: people::Reply::Outcome(people::Outcome::Cancelled { task }) }
            if *to == ReplyTo::new(token) && *task == run.task)));
    assert!(driver.task(run.task).is_none(), "requester cancel ends the parked chat");
}

// The stock paths cross the root's settings, adoption and watch boundaries.
fn path_driver(ci_and_tiers: bool) -> Driver {
    let mut limits = kinds::limits();
    limits.tasks.spec_bytes = 512;
    limits.tasks.parameters = 4;
    limits.people.requests = 8; // Adoption, chat and the owner's settings change.
    let mut config = kinds::configuration(&limits);
    config.core.defaults.rules.ceiling.tools.0 |= jig_domain_core::ToolFamilies::JIG.ask.0;
    let policy = &mut config.core.seed_projects[0].policy.policy;
    policy.ceiling.tools.0 |= jig_domain_core::ToolFamilies::JIG.ask.0;
    policy.roles[0].authority.tools.0 |= jig_domain_core::ToolFamilies::JIG.ask.0;
    let files: &[(u32, &[u8], &[u8])] = if ci_and_tiers {
        &[
            (2, temper_protocol_temper_dir::LANDING_TOML, b"[landing]\ntier_retries = 0\nverification_bound_ms = 1000\n"),
            (2, temper_protocol_temper_dir::CI_TOML, b"[[tiers]]\nname = 'slow'\nworkflow = 'slow.yml'\nartifact = 'tests'\nformat = 'lines'\n[[tiers]]\nname = 'goal'\nworkflow = 'goal.yml'\nartifact = 'tests'\nformat = 'lines'\nbranch = 'goal'\n"),
            (2, b".forgejo/workflows/slow.yml", b"on: workflow_dispatch\n"),
            (2, b".forgejo/workflows/goal.yml", b"on: workflow_dispatch\n"),
        ]
    } else {
        &[]
    };
    let restart = temper_engine_domain_world::oracle::config::copy(&config);
    config.kinds_stock = config.kinds_stock.into_vec().into_iter().filter(|v| v.kind != 4 && v.kind != 5).collect();
    let accounts = fixtures::account_rows(&config.core.settings.llm_providers);
    let bootstrap = temper_engine_domain_world::oracle::config::copy(&config);
    let mut cold = Driver::cold(Store::with_limits(&limits), bootstrap, &limits);
    cold.settle();
    let mut store = cold.take_store();
    store.seed(accounts, Box::new([]));
    let mut driver = Driver::cold(store, config, &limits);
    driver.forge = Some(ForgeStand::with_checks_and_files(&[(b"org", b"repo", 2)], &[], files));
    driver.settle();
    driver.sign_in();
    driver.settle();
    driver.connect_forges();
    driver.send(Event::Credential { number: 1, generation: 1, valid: skein_lib::Duration::from_secs(3600) });
    driver.settle();
    let adoption = fixtures::adoption(FORGE);

    driver.send(Event::Party(PartyInput::Application {
        scope: people::ApplicationScope::Project(PROJECT),
        reply_to: ReplyTo::new(Token::new(30)),
        sign_in: driver.session(),
        key: [30; 16],
        digest: [30; 32],
        carried: None,
        request: engine::Application::Forge(forge::Ask::Adopt(adoption)),
    }));
    driver.settle();
    if ci_and_tiers {
        let revision = driver.root.project_temper_revision(PROJECT).expect("the adopted home");
        assert!(revision.refused.is_none(), "tier files: {revision:?}");
    }
    if ci_and_tiers {
        let repo = skein_forge::api::Repository { forge: FORGE, repository: 2 };
        let forge = driver.root.forge();
        assert!(forge.checks_revision(repo).is_some(), "tier revision: {:?}", forge.repository_revision(repo));
    }
    // Restore the adopted repository before the configured tiers start following it.
    let mut store = driver.take_store();
    if !ci_and_tiers {
        // Adoption asks replacement checks; this saved snapshot exercises neither kind of check.
        let saved = store
            .rows
            .values()
            .find_map(|record| match record {
                engine::Record::Forge { row } => match row.as_ref() {
                    forge::Stored::Repository(repository) => {
                        let mut repository = repository.clone();
                        repository.ci = false;
                        Some(engine::Record::Forge { row: Box::new(forge::Stored::Repository(repository)) })
                    }
                    _ => None,
                },
                engine::Record::Core(_) => None,
            })
            .expect("adopted repository");
        store.seed(Box::new([saved]), Box::new([]));
    }
    let mut driver = Driver::cold(store, restart, &limits);
    driver.forge = Some(ForgeStand::with_checks_and_files(&[(b"org", b"repo", 2)], &[], files));
    driver.settle();
    driver.sign_in();
    driver.settle();
    driver.send(Event::Credential { number: 1, generation: 1, valid: skein_lib::Duration::from_secs(3600) });
    driver.settle();
    let session = driver.session();
    watch(&mut driver, session);
    driver.settle();
    driver
}

fn path_words(path: &ways::Path) -> String {
    path.stops.iter().map(|stop| std::str::from_utf8(&stop.words).expect("path words")).collect::<Vec<_>>().join(", ")
}

#[test]
fn a_projects_own_path_follows_its_ci_and_tiers() {
    for (ci_and_tiers, expected) in [
        (true, "you ask, produce, check, review, repair, check, conflict, resolve, merge, verify, main"),
        (false, "you ask, produce, review, repair, conflict, resolve, merge, main"),
    ] {
        let driver = path_driver(ci_and_tiers);
        let got = documents(&driver);
        let [panel] = got.as_slice() else { panic!("one initial ways document") };
        let ways::WaysDocument {
            project,
            own,
            rules: _,
            may_change,
            files: _,
            offered,
            gallery: _,
            writing,
            own_ways,
            written_default: _,
            classes: _,
            stock: _,
        } = panel;
        assert_eq!(*project, PROJECT);
        assert!(*may_change);
        assert!(writing.is_none() && !own_ways);
        assert_eq!(own.repository.as_deref(), Some(b"org/repo".as_slice()));
        assert_eq!(path_words(own), expected);
        let names: Vec<_> = offered.iter().map(|row| row.name.as_ref()).collect();
        assert_eq!(names, [b"land".as_slice(), b"change", b"goal", b"milestone"]);
    }
}

#[test]
fn a_ways_watch_draws_the_gallery_over_the_project() {
    // The full nested route over this floor's CI and tiers exceeds the ordinary 24 stops.
    const NESTED_MILESTONE_STOPS: usize = 30;
    let driver = path_driver(true);
    let got = documents(&driver);
    let [panel] = got.as_slice() else { panic!("one initial ways document") };
    assert_eq!(panel.gallery.len(), temper_protocol_ways::gallery().len());
    for (row, entry) in panel.gallery.iter().zip(temper_protocol_ways::gallery()) {
        assert_eq!(row.name.as_ref(), entry.name);
    }
    let milestone = panel.gallery.iter().find(|row| row.name.as_ref() == b"one-landing-milestone").unwrap();
    let path = milestone.path.as_ref().unwrap();
    assert_eq!(path.repository, panel.own.repository);
    assert_eq!(path.branch, panel.own.branch);
    assert_eq!(path.stops.len(), NESTED_MILESTONE_STOPS, "{}", path_words(path));
    assert_eq!(path.gathered.as_ref().unwrap().recipe.as_ref(), b"goal");
    let offered: Vec<_> = panel.offered.iter().map(|row| row.name.as_ref()).collect();
    assert_eq!(offered, [b"land".as_slice(), b"change", b"goal", b"milestone"]);
}

fn see(driver: &mut Driver, completion: u32, line: &[u8], error: bool) -> String {
    let run = driver.last_assignment();
    driver.call(
        Token::new(7),
        run.task,
        run.attempt,
        u64::from(completion),
        engine::Call { completion, position: 0, tool: engine::Tool::See { line: line.into(), from: 0, page: None } },
    );
    driver.pump();
    let at = driver
        .delivered
        .iter()
        .rposition(|delivery| {
            matches!(delivery,
                Delivery::Host(delivery) if matches!(delivery.as_ref(), engine::HostDelivery::See { .. })
            )
        })
        .expect("chat person's see ways");
    let Delivery::Host(delivery) = driver.delivered.remove(at) else { unreachable!() };
    let engine::HostDelivery::See { to, answer, .. } = *delivery else { unreachable!() };
    let rendered =
        temper_engine_smith::see_answer(line, 0, None, &answer, &[], 8192, temper_engine_smith::ForgeReadBounds::STOCK);
    let text = std::str::from_utf8(rendered.text()).expect("see text").to_owned();
    assert_eq!(rendered.error(), error, "{text}");
    driver.send(Event::Worker(engine::WorkerInput::RenderedHostCall {
        to,
        answer: jig_domain_core::SettledAnswer::Host { error, body: text.as_bytes().into() },
    }));
    driver.settle();
    text
}

fn ask_about_ways(driver: &mut Driver) -> engine::Assignment {
    const WORKER: Token = Token::new(7);
    const CHAT: u8 = 31;
    driver.hello(WORKER);
    driver.settle();
    let intent = driver.chat_ask(PROJECT, b"How do we work?");
    driver.send(Event::Party(PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act {
            by: jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(u64::from(CHAT))),
                sign_in: driver.session(),
                key: [CHAT; 16],
            },
            scope: intent.scope,
            ops: intent.ops,
            compound: intent.compound,
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
    driver.last_assignment()
}

const READ_WAYS: &[u8] = b"read_ways";
const WAYS: &[u8] = br#"{"what":"ways"}"#;
const FIRST_CALL: u32 = 1;

#[test]
fn a_chat_reads_the_same_ways_as_ask_temper() {
    let mut driver = path_driver(false);
    let chat = ask_about_ways(&mut driver);
    let ask = see(&mut driver, FIRST_CALL, b"ways", false);
    let footer = ask.rfind("\nsee: ").expect("see ways footer");
    let ways = &ask[..=footer];
    let applied = driver.store.applied;
    let (body, error) = host_tool(&mut driver, &chat, FIRST_CALL + 1, READ_WAYS, WAYS);
    assert!(!error, "{}", String::from_utf8_lossy(&body));
    assert_eq!(body.as_ref().strip_suffix(b"end\n"), Some(ways.as_bytes()));
    assert_eq!(driver.store.applied, applied, "the ways read keeps no call record");
}

fn owner_goal() -> (Driver, engine::Assignment) {
    use temper_engine_domain_world::{budget, starting, walking};
    const ADOPT: u8 = 79;
    const START: u8 = 80;
    const ALLOTMENT: u64 = 50;
    const GOAL_WORDS: u32 = 32; // The walking fixture's goal report size.
    const GOAL_AND_DELEGATE_DEPTH: u32 = 2;
    let mut limits = kinds::limits();
    limits.tasks.spec_bytes = 512; // The report way's task carries its work binding.
    limits.tasks.parameters = 4;
    limits.tasks.inbox_bytes = 512; // The goal reserves the delegate's report and its terminal words.
    limits.tasks.depth = GOAL_AND_DELEGATE_DEPTH;
    limits.fleet.slots = 2; // The goal and its reader run together.
    let mut config = walking::config(kinds::SEED);
    config.core.defaults.rules.ceiling.delegation.depth = GOAL_AND_DELEGATE_DEPTH;
    let policy = &mut config.core.seed_projects[0].policy.policy;
    policy.ceiling.delegation.depth = GOAL_AND_DELEGATE_DEPTH;
    policy.roles[0].authority.delegation.depth = GOAL_AND_DELEGATE_DEPTH;
    fixtures::way_shapes(&mut config);
    starting::scripted_goal_settings(&mut config, GOAL_WORDS);
    let configs = [temper_engine_domain_world::oracle::config::copy(&config), config];
    let mut driver = Driver::configured(Store::with_limits(&limits), configs, &limits);
    driver.send(temper_engine_domain_world::protocol::hello_slots(budget::CHANNEL, limits.fleet.slots, Box::new([])));
    driver.settle();
    driver.sign_in();
    driver.settle();
    let delegate = b"delegates = { report = {} }\n[tasks.report]\nexecutor = { agent = 'goal' }\n";
    let [offer, charter, recipe] = starting::REPORT_GOAL else { unreachable!("report goal fixture") };
    let way = skein_lib::bytes::concat(&[recipe.1, delegate]);
    driver.adopt_way_home(ADOPT, &[*offer, *charter, (recipe.0, &way)], &[]);
    let task = driver.start_work(
        START,
        starting::goal_call(
            b"goal",
            PROJECT,
            b"Learn how the project works",
            jig_test_profile::fixtures::Goal { budget: ALLOTMENT, priority: 1, deadline: None },
        ),
    );
    let goal = budget::latest(&driver, task);
    (driver, goal)
}

#[test]
fn a_goals_delegate_reads_ways_for_the_goals_requester() {
    const DELEGATION: u64 = 81;
    let (mut driver, goal) = owner_goal();
    let mut member = fixtures::report_delegate(b"Read the ways", Box::new([]));
    member.authority.tools = jig_domain_tasks::Tools(jig_domain_core::ToolFamilies::JIG.read.0);
    let member = driver.recipe_member(goal.task, b"report", member);
    fixtures::tool_call(&mut driver, &goal, DELEGATION, engine::Tool::Delegate { batch: Box::new([member]) });
    let Some(engine::CallAnswer::Delegated(tasks)) = driver.answered(DELEGATION) else {
        panic!("the goal's delegate: {:?}", driver.answered(DELEGATION))
    };
    let run = temper_engine_domain_world::budget::latest(&driver, tasks[0].task);
    let (body, error) = host_tool(&mut driver, &run, FIRST_CALL, READ_WAYS, WAYS);
    let body = std::str::from_utf8(&body).expect("UTF-8 ways");
    assert!(!error, "{body}");
    assert!(body.contains("you ask (a person)"), "{body}");
}

#[test]
fn the_copy_form_refuses_a_goal_without_a_copy() {
    let (mut driver, goal) = owner_goal();
    let (body, error) = host_tool(&mut driver, &goal, FIRST_CALL, READ_WAYS, br#"{"what":"copy"}"#);
    assert_eq!((body.as_ref(), error), (b"read_ways: this task holds no copy".as_slice(), true));
}

fn write_view_rule(driver: &mut Driver, rules: &[settings::LandingRule]) {
    let rule = temper_landing_fixtures::rule_text(rules);
    write_home_landing(driver, &[rule.as_ref(), VIEW_LANDING].concat());
}

fn replace_home_rule(driver: &mut Driver, rule: settings::LandingRule) {
    write_home_landing(driver, &temper_landing_fixtures::rule_text(&[rule]));
}

fn write_home_landing(driver: &mut Driver, body: &[u8]) {
    let path = temper_protocol_temper_dir::LANDING_TOML;
    let tip = driver.forge.as_mut().expect("adopted home").advance_file(2, b"main", path, body);
    driver.send(Event::Forge(Box::new(forge::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: skein_forge::api::Repository { forge: FORGE, repository: 2 },
            change: skein_forge::api::Change::Branch(b"main".as_slice().into()),
            key: None,
        },
    })));
    driver.settle();
    for _ in 0..200 {
        if driver.root.forge().landing_file_in_force(PROJECT).is_some_and(|(_, commit)| commit == tip) {
            return;
        }
        let at = driver.env.now.saturating_add(driver.env.limits.forge.client.hinted);
        driver.fire_at(skein_lib::Duration::from_nanos(at.as_nanos()));
        driver.settle();
    }
    assert_eq!(driver.root.forge().landing_file_in_force(PROJECT).map(|(_, commit)| commit), Some(tip));
}

#[test]
fn see_ways_follows_the_project_path_after_a_rule_changes() {
    const PATH_START: &str = "The way a change goes\n- you ask (a person)\n- produce (an agent)\n";
    let mut driver = path_driver(true);
    ask_about_ways(&mut driver);
    let text = see(&mut driver, 1, b"ways", false);
    assert_eq!(text.strip_prefix(PATH_START).and_then(|path| path.lines().next()), Some("- check (code)"), "{text}");
    assert!(!text.contains("Agents review"), "{text}");
    ack(&mut driver);
    let mut own = rule();
    own.up_to_date = true;
    own.gates = Box::new([settings::RuleGate { number: 1, blocking: true, freshness: forge::JudgeFreshness::Clean }]);
    replace_home_rule(&mut driver, own);
    driver.settle();
    let document = documents(&driver).last().copied().expect("changed ways");
    assert!(!document.own.stops.iter().any(|stop| stop.words.as_ref() == b"check"));
    let text = see(&mut driver, 2, b"ways", false);
    assert_eq!(
        text.strip_prefix(PATH_START).and_then(|path| path.lines().next()),
        Some("- review (an agent)"),
        "{text}"
    );
    let text = see(&mut driver, 3, b"way \"You approve\"", true);
    assert_eq!(text, format!("see: no address way \"You approve\"; addresses: {}", temper_engine_smith::ADDRESSES));
}

#[test]
fn sign_offs_refresh_when_another_person_becomes_an_owner() {
    let mut driver = driver();
    let other = member(&mut driver);
    let mut rule = rule();
    rule.approvals = Box::new([settings::RuleApproval { role: 0, people: 1, freshness: forge::JudgeFreshness::Clean }]);
    let body = temper_landing_fixtures::rule_text(&[rule]);
    driver.adopt_way_home(20, &[(temper_protocol_temper_dir::LANDING_TOML, &body)], &[]);
    let session = driver.session();
    watch(&mut driver, session);
    driver.settle();
    let got = documents(&driver);
    assert_eq!(got.len(), 1);
    let stop = got[0].own.stops.iter().find(|stop| stop.step == ways::Step::Approve).unwrap();
    assert_eq!(stop.words.as_ref(), b"you approve");
    ack(&mut driver);
    let mut holdings = driver
        .store
        .rows
        .values()
        .find_map(|record| match record {
            engine::Record::Core(jig_domain_core::Record::People(people::Stored::Roles {
                project: PROJECT,
                holdings,
            })) => Some(holdings.clone()),
            _ => None,
        })
        .unwrap();
    for holding in &mut holdings {
        holding.role = people::Role::Owner;
    }
    set_roles(&mut driver, 40, holdings);
    let got = documents(&driver);
    assert_eq!(got.len(), 2, "another person's role change marks the reader's document");
    let stop = got[1].own.stops.iter().find(|stop| stop.step == ways::Step::Approve).unwrap();
    assert_eq!(stop.words.as_ref(), b"one of you");
    assert_ne!(other, session);
}
