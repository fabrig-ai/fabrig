//! The root makes each reader's ways through the core's watch and commit barrier.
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
        pull_request: true,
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
    &["you ask", "produce", "check", "repair", "check", "conflict", "resolve", "merge", "verify", "main"];
const VIEW_AFTER_OWNER: &[&str] = &[
    "you ask",
    "produce",
    "check",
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

fn strings(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

/// A drawn view, as far as a waiting proposal's reader sees it.
#[derive(Debug, PartialEq, Eq)]
enum Picture {
    Proposal { before: Vec<String>, after: Vec<String> },
    NotDrawn(String),
}

fn drawn(view: ways::View) -> Picture {
    match view {
        ways::View::Proposal { before, after } => {
            Picture::Proposal { before: strings(&words(&before)), after: strings(&words(&after)) }
        }
        ways::View::NotDrawn(words) => Picture::NotDrawn(String::from_utf8(words.into()).expect("view text")),
        other => panic!("not a proposal's view: {other:?}"),
    }
}

// The address views, the rule and charter cards and the refusals have unit tests (`temper-engine-domain`'s ways
// tests, `temper-engine-domain-translate`'s rule cards). What stays here is the flow only a world runs: a run's
// proposal waits in the core, each reader's view of it reads the core's proposal and the forge's rules, and its
// deciding leaves the project's own rule as it was.
#[test]
fn a_waiting_proposals_path_is_drawn_for_each_reader_and_a_decided_one_is_not() {
    let (mut driver, run) = view_driver();
    let member = member(&mut driver);
    let owner = driver.session();
    let (task, proposal) = view_proposal(&mut driver, &run);
    let address = format!("proposal t{task}/{proposal}");
    for (address, session, expected) in [
        ("proposal t99/1", owner, Picture::NotDrawn("no proposal t99/1.".into())),
        (&address, owner, Picture::Proposal { before: strings(VIEW_MAIN), after: strings(VIEW_AFTER_OWNER) }),
        (&address, member, Picture::Proposal { before: strings(VIEW_MAIN), after: strings(VIEW_AFTER_MEMBER) }),
    ] {
        assert_eq!(drawn(read_view(&mut driver, session, address).expect("authorized view")), expected, "{address}");
    }
    let project_rule =
        |driver: &Driver| driver.root.forge().landing_rules(PROJECT).into_iter().find(|rule| rule.scope == PROJECT);
    let before = project_rule(&driver);
    driver.send(Event::Party(PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(50)),
                sign_in: owner,
                key: [50; 16],
            },
            jig_domain_contract::requests::ApplicationScope::Project(people::DEPLOYMENT),
            jig_domain_contract::ops::Op::DecideProposal {
                proposer: people::Proposer::Task(task),
                proposal,
                decision: people::ProposalDecision::Accept,
                running: Some(people::Running::Stays),
            },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
    assert_eq!(project_rule(&driver), before, "accepting a deployment proposal does not change the project's rule");
    assert_eq!(
        drawn(read_view(&mut driver, owner, &address).expect("authorized view")),
        Picture::NotDrawn(format!(
            "proposal t{task}/{proposal} is decided; a decided proposal's paths aren't drawn yet."
        ))
    );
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
        tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: REPLY.into() },
            cancel_delegates: false,
        },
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
