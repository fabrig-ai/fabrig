//! Init's offers, template previews and runs for the party's usable accounts
//! (jig/docs/design/client/domain/contract/documents.md, 1;
//! temper/docs/design/protocol/configuration/stock.md; temper/docs/design/testing/tiers.md, 1).
#![expect(
    clippy::disallowed_methods,
    reason = "ordinary domain stories inspect generated settings and typed documents"
)]
use super::{fixtures, stock};
use jig_client_protocol_wire as wire;
use jig_client_protocol_wire::Record as _;
use jig_domain_accounts as accounts;
use jig_domain_core as core;
use jig_domain_core::test_access;
use jig_domain_host as host;
use jig_domain_link::{Bounds, EndpointBound, Login, LoginState, PROGRAM_ENDPOINTS, SourceName};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Duration, List, Reader, ReplyTo, Token, Writer};
use temper_engine_domain::{self as engine, Delivery, Event, PartyInput};
use temper_engine_domain_forge as forge;
use temper_engine_domain_world::{direct::Driver, forge_stand::ForgeStand, protocol, store::Store};

/// The stock chat's first `OpenAI` choice (temper/docs/design/protocol/configuration/stock.md, 8).
const SOL: &[u8] = b"gpt-6.2-sol";
const ASTRA: &[u8] = b"gpt-6.2-astra";
const CLAUDE: &[u8] = b"claude-opus-5-5";
const FABLE: &[u8] = b"claude-fable-5-2";
const TERRA: &[u8] = b"gpt-6.1-terra";
const CHANNEL: Token = Token::new(7);
const LOGIN: &[u8] = b"personal";
const ME_WATCH: Token = Token::new(802);

enum OneAccount {
    Claude,
    ChatGpt,
    None,
    Declared,
}

struct StockBox {
    driver: Driver,
    config: engine::Config,
    models: Box<[core::Model]>,
    templates: Box<[core::Template]>,
    charters: Box<[core::Charter]>,
    providers: jig_domain_accounts::Providers,
    client_models: Box<[jig_protocol_engine_clients::Model]>,
    client_limits: jig_protocol_engine_clients::Limits,
    login: Option<LoginState>,
}

enum WrittenStock {
    Current,
    WithoutModel(u32),
    WithActiveModel(u32),
    WithOutput(u32),
}

impl WrittenStock {
    fn apply(self, config: &mut engine::Config) {
        let models = &mut config.core.defaults.models;
        match self {
            Self::Current => return,
            Self::WithoutModel(number) => {
                let missing = &models.iter().find(|model| model.number == number).expect("stock model").model.name;
                // The stock's charters skip a first choice the catalogue lacks, so the next
                // one leads (temper/docs/design/protocol/configuration/stock.md, 8).
                for charter in &mut config.core.defaults.charters {
                    let kept: Box<[_]> = ::core::iter::once(&charter.policy.model)
                        .chain(charter.policy.alternatives.iter())
                        .filter(|model| &model.name != missing)
                        .cloned()
                        .collect();
                    let (main, rest) = kept.split_first().expect("a charter keeps another model");
                    charter.policy.model = main.clone();
                    charter.policy.alternatives = rest.into();
                }
                *models = models.iter().filter(|model| model.number != number).cloned().collect();
            }
            Self::WithActiveModel(number) => {
                let model = models.iter_mut().find(|row| row.number == number).expect("stock model");
                model.withdrawn = false;
                model.picker = true;
            }
            Self::WithOutput(output) => {
                for entry in &mut **models {
                    entry.model.output = output;
                }
            }
        }
        config.core.settings.models = core::settings::catalogue::rows(models);
    }
}

fn stock_box(account: OneAccount) -> StockBox {
    stock_box_written(account, WrittenStock::Current)
}

/// A box whose store was written by `written`'s stock; `config` keeps the binary's stock for a restart.
fn stock_box_written(account: OneAccount, written: WrittenStock) -> StockBox {
    stock_box_with(account, written, false)
}

fn stock_box_with(account: OneAccount, written: WrittenStock, with_home: bool) -> StockBox {
    let document = stock::generated();
    let parsed = stock::engine(&document);
    assert_eq!(parsed.llm.models[0].model.name.as_ref(), CLAUDE, "stock must put Claude first");
    let client_models = jig_protocol_config::clients::models(&parsed.llm);
    let client_limits = parsed.limits.clients;
    let application_bytes = fixtures::value(&document, b"application");
    let application_document = jig_protocol_config::document(
        &application_bytes,
        &jig_protocol_config::DocumentLimits { bytes: 1_048_576, tokens: 16_384, depth: 32 },
    )
    .unwrap();
    let mut problems = crate::startup::Problems::empty();
    let application = crate::startup::application::parse(
        &application_document,
        0,
        &parsed,
        &jig_protocol_config::Directories::working(),
        &mut problems,
    )
    .expect("init application");
    assert!(problems.is_empty());
    let limits = crate::limits::engine_candidate(&parsed.limits, &application.limits);
    let mut core = crate::startup::core(&parsed, [31; 16], 91);
    core.kinds = crate::stock::kinds(&limits, 1);
    let mut config = engine::Config {
        host_part: temper_engine_domain::room::HostPart {
            allowance: u64::MAX,
            ..temper_engine_domain::room::HostPart::EMPTY
        },
        period_span: crate::stock::PERIOD_SPAN,
        core,
        landing_held: false,
        kinds_stock: crate::stock::forge(&limits),
        forge: temper_engine_domain_forge::Config { push: None, namespace: Box::new([31; 16]), writers: Box::new([]) },
        identities: Box::new([]),
        machine: None,
        forges: Box::new([]),
        under_box: false,
        playground: None,
    };
    if with_home {
        let peer = temper_engine_domain_world::walking::config(91);
        config.forge.writers = peer.forge.writers;
        config.identities = peer.identities;
        config.forges = peer.forges;
    }
    let restart = temper_engine_domain_world::oracle::config::copy(&config);
    written.apply(&mut config);
    let models = config.core.settings.models.clone();
    let templates = config.core.defaults.templates.clone();
    let charters = config.core.defaults.charters.clone();
    let providers = config.core.settings.llm_providers.clone();
    let mut driver = Driver::cold(Store::with_limits(&limits), config, &limits);
    if with_home {
        driver.forge = Some(ForgeStand::new());
        driver.connect_forges();
    }
    driver.period_sent = true;
    driver.settle();
    assert!(driver.root.ready(), "the first start with the written stock: {:?}", driver.root.start_stop());
    let login = match account {
        OneAccount::Claude => Some(LoginState::Usable),
        OneAccount::Declared => Some(LoginState::NotSignedIn),
        OneAccount::ChatGpt | OneAccount::None => None,
    };
    let mut world = StockBox {
        driver,
        config: restart,
        models,
        templates,
        charters,
        providers,
        client_models,
        client_limits,
        login,
    };
    world.sign_in();
    world.ask(
        1,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Deployment,
            jig_domain_contract::ops::Op::MakeProject { name: "Studio".into(), policy: 1, maker: None },
        ),
    );
    world.ask(
        3,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Deployment,
            jig_domain_contract::ops::Op::MakeProject { name: "Other-work".into(), policy: 1, maker: None },
        ),
    );
    match account {
        OneAccount::Claude | OneAccount::Declared => world.declare_claude(),
        OneAccount::ChatGpt => world.add_openai(),
        OneAccount::None => {}
    }
    world
}

impl StockBox {
    fn declare_claude(&mut self) {
        let provider = self.provider(CLAUDE);
        self.ask(
            2,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Own,
                jig_domain_contract::ops::Op::AccountChange {
                    holder: people::AccountHolder::Own,
                    change: people::AccountChange::DeclareProgram { provider, join: None, name: LOGIN.into() },
                },
            ),
        );
        let declared = self
            .driver
            .delivered
            .iter()
            .find_map(|delivery| {
                if let Delivery::WebReply {
                    reply: people::Reply::Outcome(people::Outcome::AccountProgramDeclared { name, .. }),
                    ..
                } = delivery
                {
                    Some(name.as_ref())
                } else {
                    None
                }
            })
            .expect("program name is durably issued");
        assert_eq!(declared, LOGIN);
    }

    fn sign_in(&mut self) {
        self.driver.send(Event::Party(PartyInput::SignedIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(Token::new(900)),
            identity: people::Identity {
                key: self.config.core.owners[0].identity.clone(),
                login: b"owner".as_slice().into(),
                name: b"Owner".as_slice().into(),
            },
        }));
        self.pump();
    }

    /// The shared world's worker reports no logins. Replace each queued whole
    /// inventory with this box's declaration before the root receives it.
    /// Waiting account tasks stay due, so drain inputs rather than requiring quiescence.
    fn pump(&mut self) {
        for _ in 0_u32..200 {
            for event in &mut self.driver.events {
                if let Event::Worker(engine::WorkerInput::Link {
                    link: engine::Link::Up { up: host::LinkUp::Logins { logins }, .. },
                    ..
                }) = event
                {
                    *logins = match &self.login {
                        Some(state) => Box::new([Login {
                            name: SourceName::new(LOGIN).unwrap(),
                            state: state.clone(),
                            email: None,
                        }]),
                        None => Box::new([]),
                    };
                }
            }
            self.driver.advance(true);
        }
        assert!(
            self.driver.events.is_empty() && self.driver.store.pending.is_empty(),
            "box inputs and commits drained"
        );
    }

    fn provider(&self, name: &[u8]) -> u32 {
        let model = self.models.iter().find(|model| model.name.as_ref() == name).expect("configured init model");
        self.providers.get(model.provider).expect("configured init provider").number
    }

    fn ask(&mut self, key: u8, ask: jig_domain_people::PartyIntent) {
        self.driver.send(Event::Party(PartyInput::Act {
            act: Box::new({
                let intent = ask;
                jig_domain_contract::ops::Act {
                    by: jig_domain_contract::ops::Actor::Party {
                        reply: ReplyTo::new(Token::new(u64::from(key))),
                        sign_in: self.driver.session(),
                        key: [key; 16],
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
        self.pump();
        let reply = self
            .driver
            .delivered
            .iter()
            .rev()
            .find_map(|delivery| {
                if let Delivery::WebReply { to, reply } = delivery {
                    (*to == ReplyTo::new(Token::new(u64::from(key)))).then_some(reply)
                } else {
                    None
                }
            })
            .expect("party reply");
        let people::Reply::Outcome(_) = reply else { panic!("ask {key}: {reply:?}") };
    }

    fn add_openai(&mut self) {
        self.driver.send(Event::Party(PartyInput::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(10)),
                    sign_in: self.driver.session(),
                    key: [10; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Own,
                jig_domain_contract::ops::Op::AccountSignIn {
                    holder: people::AccountHolder::Own,
                    provider: self.provider(SOL),
                },
            )),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        self.pump();
        let source = self
            .driver
            .protocol
            .accounts
            .iter()
            .find_map(|request| {
                if let accounts::Request::Signing(accounts::Signing::SignIn { source, .. }) = request {
                    Some(*source)
                } else {
                    None
                }
            })
            .expect("ChatGPT plan sign-in");
        self.driver.send(Event::Account(accounts::Event::Visited {
            source,
            address: b"http://issuer/visit".as_slice().into(),
        }));
        self.pump();
        self.driver.send(Event::Account(accounts::Event::SignedIn {
            source,
            subject: b"plan-owner".as_slice().into(),
            display: b"ChatGPT plan".as_slice().into(),
            declined: false,
            said: jig_domain_accounts::Said::default(),
        }));
        self.pump();
        self.driver.send(Event::Account(accounts::Event::Credential {
            number: source,
            generation: 1,
            valid: Duration::from_secs(3600),
        }));
        self.pump();
    }

    fn frame(&mut self) -> core::documents::Frame {
        self.driver.send(Event::Party(PartyInput::Read {
            reply_to: ReplyTo::new(Token::new(801)),
            sign_in: self.driver.session(),
            read: Box::new(core::reads::Read::Frame),
        }));
        self.pump();
        self.driver
            .delivered
            .iter()
            .rev()
            .find_map(|delivery| {
                if let Delivery::Read { answer: core::reads::Answer::Document(document), .. } = delivery
                    && let core::documents::Document::Frame(frame) = document.as_ref()
                {
                    Some(frame.clone())
                } else {
                    None
                }
            })
            .expect("me document")
    }

    fn watched_frame(&self, after: usize) -> &core::documents::Frame {
        self.driver
            .delivered
            .iter()
            .skip(after)
            .rev()
            .find_map(|delivery| {
                if let Delivery::Document { watcher, document } = delivery
                    && *watcher == ME_WATCH
                    && let core::documents::Document::Frame(frame) = document.as_ref()
                {
                    Some(frame)
                } else {
                    None
                }
            })
            .expect("the watched me is updated")
    }

    fn me(&mut self) -> wire::Me {
        let frame = self.frame();
        jig_protocol_engine_clients::translate::owner::frame(
            &frame,
            skein_lib::Wall::from_nanos(86_400_000_000_000),
            &self.client_models,
            &self.client_limits.wire,
        )
        .expect("stock me fits the client wire")
    }

    fn assert_offer(&mut self, expected: &[(&[u8], &[u8])]) {
        let record = self.me();
        let mut projects = Reader::new(record.projects.as_ref());
        let mut count = 0_u32;
        while let Some(bytes) = skein_codec::piece::split(&mut projects).unwrap() {
            count = count.checked_add(1).unwrap();
            let project = wire::MeProject::decode(&self.client_limits.wire, &mut Reader::new(&bytes)).unwrap();
            assert_eq!(project.models.len(), u32::try_from(expected.len()).unwrap());
            for (index, (name, effort)) in expected.iter().enumerate() {
                let model = project.models.get(u32::try_from(index).unwrap()).unwrap();
                assert_eq!(model.name.as_ref(), *name, "offer order and provider filtering");
                assert_eq!(model.effort.as_deref(), Some(*effort));
                let account = self
                    .driver
                    .store
                    .rows
                    .values()
                    .find_map(|row| {
                        if let engine::Record::Core(core::Record::Accounts(accounts::Stored::Account {
                            number,
                            provider,
                            ..
                        })) = row
                        {
                            (*provider == self.provider(name)).then_some(*number)
                        } else {
                            None
                        }
                    })
                    .expect("offered model's account");
                assert_eq!(model.accounts.as_slice(), [account]);
            }
        }
        assert_eq!(count, 2, "both of the party's projects are present");
    }

    fn assert_previews(&mut self, chat: Option<&[u8]>, asking: Option<&[u8]>) {
        let record = self.me();
        let mut projects = Reader::new(record.projects.as_ref());
        while let Some(bytes) = skein_codec::piece::split(&mut projects).unwrap() {
            let project = wire::MeProject::decode(&self.client_limits.wire, &mut Reader::new(&bytes)).unwrap();
            assert_eq!(project.defaults.len(), if chat.is_some() { 3 } else { 0 });
            for (template, expected) in [(1, chat), (5, asking), (7, chat)] {
                let preview = (0..project.defaults.len()).find_map(|at| {
                    let preview = project.defaults.get(at).unwrap();
                    (preview.template == template).then_some(preview)
                });
                match expected {
                    Some(name) => {
                        let preview = preview.expect("usable template preview");
                        let main = preview.choice.main.as_ref().expect("preview names a main model");
                        assert_eq!(main.model.as_ref(), name);
                        assert_eq!(main.effort.as_deref(), Some(b"high".as_slice()));
                        assert_eq!(preview.choice.account, None, "a preview reserves no account");
                    }
                    None => assert_eq!(preview, None),
                }
            }
        }
    }

    fn application(&mut self, key: u8, request: engine::Application) -> engine::ApplicationAnswer {
        let token = Token::new(u64::from(key));
        self.driver.send(Event::Party(PartyInput::Application {
            scope: people::ApplicationScope::Project(1),
            reply_to: ReplyTo::new(token),
            sign_in: self.driver.session(),
            key: [key; 16],
            digest: [key; 32],
            carried: None,
            request,
        }));
        self.pump();
        self.driver
            .delivered
            .iter()
            .rev()
            .find_map(|delivery| {
                if let Delivery::Application { to: reply_to, outcome } = delivery
                    && *reply_to == ReplyTo::new(token)
                {
                    outcome.clone()
                } else {
                    None
                }
            })
            .expect("application answer")
    }

    fn start_goal(&mut self, in_milestone: bool) -> u64 {
        let home = temper_engine_domain_world::fixtures::adoption(1);
        let adoption = self.application(18, engine::Application::Forge(forge::Ask::Adopt(home)));
        let engine::ApplicationAnswer::Adopt(forge::ApplicationOutcome::Adopted(_)) = adoption else {
            panic!("adopt the stock goal's home: {adoption:?}");
        };
        let mut start = engine::ways::work::creation(1, b"Do the work".as_slice().into());
        if in_milestone {
            let mut milestone = engine::ways::work::creation(1, b"Gather the work".as_slice().into());
            milestone.way = Some(b"milestone".as_slice().into());
            milestone.values.budget = Some(people::TemplateBudget::AsAllowed { cap: None });
            let answer = self.application(19, engine::Application::StartWork(Box::new(milestone)));
            let engine::ApplicationAnswer::Work(forge::WorkOutcome::Started { task, .. }) = answer else {
                panic!("start the stock milestone: {answer:?}")
            };
            start.into = Some(task);
        } else {
            start.way = Some(b"goal".as_slice().into());
            start.values.budget = Some(people::TemplateBudget::AsAllowed { cap: None });
        }
        let answer = self.application(20, engine::Application::StartWork(Box::new(start)));
        let engine::ApplicationAnswer::Work(forge::WorkOutcome::Started { task, way, .. }) = answer else {
            panic!("start the stock goal: {answer:?}")
        };
        assert_eq!(way.as_ref(), if in_milestone { b"milestone".as_slice() } else { b"goal" });
        self.driver.send(Event::Credential { number: 1, generation: 1, valid: Duration::from_secs(3600) });
        self.pump();
        task
    }

    fn create(&mut self, template: u32, named: Option<&[u8]>) -> u64 {
        let template = self.templates.iter().find(|value| value.number == template).expect("stock template");
        let mut ask = fixtures::chat(1, b"Do the work");
        let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) =
            ask.ops.get_mut(0)
        else {
            panic!("create")
        };
        let member = batch.first_mut().expect("one member");
        member.executor = people::TaskExecutor::Agent {
            charter: match template.executor {
                people::TemplateExecutor::Charter(charter) => charter,
                people::TemplateExecutor::Chosen => panic!("these chats have stock charters"),
            },
        };
        let tasks::Contract::Report { words } = template.contract else { panic!("report template") };
        member.contract = people::Contract::Report { words };
        member.flags = people::Flags {
            ended_by: match template.flags.ended_by {
                tasks::EndedBy::Requester => people::EndedBy::Requester,
                tasks::EndedBy::Standing => people::EndedBy::Standing,
                tasks::EndedBy::Closer(closer) => {
                    people::EndedBy::Closer(people::Closer { connector: closer.connector, code: closer.code })
                }
                tasks::EndedBy::Result => people::EndedBy::Result,
            },
            conversation: template.flags.conversation,
            listed: template.flags.listed,
            retention: people::Retention::Kept,
        };
        member.authority = self
            .driver
            .store
            .rows
            .values()
            .find_map(|row| {
                if let engine::Record::Core(core::Record::People(people::Stored::Policy {
                    project: 1, value, ..
                })) = row
                {
                    Some(value.roles.iter().find(|role| role.number == 0).expect("stock owner role").authority.clone())
                } else {
                    None
                }
            })
            .expect("created project's policy");
        member.authority.delegation.tasks =
            member.authority.delegation.tasks.min(self.driver.env.limits.tasks.tree_tasks).saturating_sub(1);
        member.authority.delegation.depth = member.authority.delegation.depth.saturating_sub(1);
        member.authority.spend = 0;
        member.label = template.label;
        member.wake = None;
        member.llm = named.map(|name| people::LlmChoice {
            later: None,
            account: None,
            main: Some(people::ModelEffort {
                model: u8::try_from(
                    self.models.iter().position(|model| model.name.as_ref() == name).expect("named model"),
                )
                .unwrap(),
                effort: self
                    .models
                    .iter()
                    .find(|model| model.name.as_ref() == name)
                    .filter(|model| !model.efforts.is_empty())
                    .map(|_| 0),
                speed: None,
            }),
            subagents: Some(Box::new([])),
        });
        self.ask(20, ask);
        self.driver
            .store
            .rows
            .values()
            .filter_map(|row| {
                if let engine::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))) = row {
                    Some(row.number)
                } else {
                    None
                }
            })
            .max()
            .expect("created task")
    }

    fn document(&mut self, task: u64) -> Box<core::documents::Task> {
        self.driver.send(Event::Party(PartyInput::Read {
            reply_to: ReplyTo::new(Token::new(800)),
            sign_in: self.driver.session(),
            read: Box::new(core::reads::Read::Task { task }),
        }));
        self.pump();
        self.driver
            .delivered
            .iter()
            .rev()
            .find_map(|delivery| {
                if let Delivery::Read { answer: core::reads::Answer::Document(document), .. } = delivery
                    && let core::documents::Document::Task(task) = document.as_ref()
                {
                    Some(task.clone())
                } else {
                    None
                }
            })
            .expect("Task document")
    }

    fn main(&self, document: &core::documents::Task) -> &[u8] {
        let main = document.llm.as_ref().expect("agent LLM in document").first.main;
        &self.models.get(usize::from(main.model)).expect("document model index").name
    }

    fn worker(&mut self) {
        let mut greeting = protocol::hello_at(CHANNEL, 0, 1, Box::new([]));
        let Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut greeting
        else {
            panic!("hello")
        };
        let mut endpoints = List::with_capacity(PROGRAM_ENDPOINTS);
        for model in &self.models {
            if model.program.is_some() && !endpoints.as_slice().contains(&model.endpoint) {
                endpoints.push(model.endpoint).expect("configured program endpoints");
            }
        }
        hello.bounds = Bounds {
            program_endpoints: endpoints.into_boxed(),
            endpoints: self
                .models
                .iter()
                .map(|model| EndpointBound { endpoint: model.endpoint, window: model.window, output: model.output })
                .collect(),
            turns: 800,
            spend: u64::MAX,
            time: Duration::from_secs(28_800),
            waiting: Duration::from_secs(60),
            checks: Duration::from_secs(1),
            message_bytes: self.driver.env.limits.tasks.message_bytes,
            inbox: self.driver.env.limits.tasks.inbox_messages,
            unacknowledged: self.driver.env.limits.fleet.turns,
            reply_bytes: None,
        };
        self.driver.send(greeting);
        self.pump();
    }

    fn assert_claim(&mut self, task: u64, model: &[u8]) -> engine::Assignment {
        self.assert_claim_at(task, model, b"high")
    }

    fn assert_claim_at(&mut self, task: u64, model: &[u8], effort: &[u8]) -> engine::Assignment {
        assert_eq!(self.document(task).run_wait, None, "a connected worker can run the task");
        let assignment = self.driver.last_assignment();
        assert_eq!(assignment.task, task);
        assert_eq!(assignment.run.policy.model.name.as_ref(), model, "claim's main");
        assert_eq!(assignment.run.policy.model.default_effort().unwrap(), effort);
        let charter = self.charters.iter().find(|charter| charter.number == assignment.charter).unwrap();
        assert!(assignment.run.budget <= charter.spend, "claim stays within its charter's spend");
        assert!(
            assignment.run.budget > core::reserve_floor(&assignment.run.policy).unwrap(),
            "claim has its admission reserve"
        );
        // Complete this activation before the world's cold-restart oracle.
        let end = match assignment.run.ended_by {
            tasks::EndedBy::Requester | tasks::EndedBy::Standing => tasks::End::Parked,
            tasks::EndedBy::Result | tasks::EndedBy::Closer(_) => tasks::End::Finished {
                result: tasks::TaskResult::Report { raised: Box::new([]), words: b"Done".as_slice().into() },
                cancel_delegates: false,
            },
        };
        let mut event = self.driver.protocol.answer(CHANNEL, task, assignment.attempt, 0, end, engine::Parts::none());
        let Event::Worker(engine::WorkerInput::Link {
            link: engine::Link::Up { up: host::LinkUp::Answer { answer, .. }, .. },
            ..
        }) = &mut event
        else {
            panic!("run answer")
        };
        answer.read = assignment.messages.last().map(|word| Token::new(word.number));
        self.driver.send(event);
        self.pump();
        assignment
    }
}

#[test]
fn claude_alone_runs_the_stock_chat() {
    let mut world = stock_box(OneAccount::Claude);
    world.worker();
    world.assert_offer(&[(CLAUDE, b"high"), (b"claude-sonnet-5-5", b"high"), (FABLE, b"high")]);
    world.assert_previews(Some(CLAUDE), Some(CLAUDE));
    let task = world.create(1, None);
    let document = world.document(task);
    assert_eq!(world.main(&document), CLAUDE, "Task before claim");
    world.assert_claim(task, CLAUDE);
}

#[test]
fn claude_alone_runs_the_stock_ask_temper_chat() {
    let mut world = stock_box(OneAccount::Claude);
    let task = world.create(5, None);
    let document = world.document(task);
    assert_eq!(world.main(&document), CLAUDE, "Ask temper Task before claim");
    world.worker();
    let assignment = world.assert_claim(task, CLAUDE);
    assert_eq!(assignment.charter, 11);
}

#[test]
fn claude_alone_runs_the_goals_coding_task() {
    let mut world = stock_box_with(OneAccount::Claude, WrittenStock::Current, true);
    let task = world.start_goal(false);
    let document = world.document(task);
    assert_eq!(world.main(&document), CLAUDE, "goal Task before claim");
    assert_eq!(document.goal, Some(task));
    world.worker();
    let assignment = world.assert_claim_at(task, CLAUDE, b"xhigh");
    assert_eq!(assignment.charter, 5);
}

#[test]
fn chatgpt_alone_runs_the_stock_chat() {
    let mut world = stock_box(OneAccount::ChatGpt);
    world.worker();
    world.assert_offer(&[(TERRA, b"medium"), (SOL, b"high"), (ASTRA, b"high")]);
    world.assert_previews(Some(SOL), Some(ASTRA));
    let task = world.create(1, None);
    let document = world.document(task);
    assert_eq!(world.main(&document), SOL, "Task before claim");
    world.assert_claim(task, SOL);
}

#[test]
fn chatgpt_alone_runs_the_goal_agent_on_astra_at_xhigh_and_standard() {
    let mut world = stock_box_with(OneAccount::ChatGpt, WrittenStock::Current, true);
    let task = world.start_goal(false);
    let document = world.document(task);
    assert_eq!(world.main(&document), ASTRA, "goal Task before claim");
    assert_eq!(document.goal, Some(task));
    world.worker();
    let assignment = world.assert_claim_at(task, ASTRA, b"xhigh");
    assert_eq!(assignment.charter, 5);
    assert_eq!(assignment.run.policy.model.speed, None, "no faster tier selected");
}

#[test]
fn chatgpt_alone_runs_a_gathered_goal_on_astra_at_xhigh_and_standard() {
    let mut world = stock_box_with(OneAccount::ChatGpt, WrittenStock::Current, true);
    let task = world.start_goal(true);
    let document = world.document(task);
    assert_eq!(world.main(&document), ASTRA);
    world.worker();
    let assignment = world.assert_claim_at(task, ASTRA, b"xhigh");
    assert_eq!(assignment.charter, 5);
    assert_eq!(assignment.run.policy.model.speed, None, "no faster tier selected");
}

#[test]
fn a_named_openai_model_waits_on_the_claude_box() {
    let mut world = stock_box(OneAccount::Claude);
    let task = world.create(1, Some(ASTRA));
    world.worker();
    let document = world.document(task);
    assert_eq!(world.main(&document), ASTRA);
    assert_eq!(
        document.run_wait,
        Some(core::documents::TaskRunWait::Account {
            account: None,
            source: None,
            why: core::documents::TaskWaitWhy::Empty,
        })
    );
    assert!(world.driver.task(task).unwrap().kept_account().is_none());
}

#[test]
fn adding_chatgpt_keeps_the_chats_claude_account() {
    let mut world = stock_box(OneAccount::Claude);
    let task = world.create(1, None);
    world.worker();
    let first = world.assert_claim(task, CLAUDE);
    let account = world.driver.task(task).unwrap().kept_account().expect("claimed Claude account");
    world.add_openai();
    let document = world.document(task);
    assert_eq!(world.main(&document), CLAUDE);
    assert_eq!(document.kept_account, Some(account));
    world.driver.say(task, 21);
    let next = world.assert_claim(task, CLAUDE);
    assert_ne!(first.attempt, next.attempt);
    assert_eq!(world.driver.task(task).unwrap().kept_account(), Some(account));
    assert_eq!(next.run.accounts.first().map(|binding| binding.account), Some(account));
}

#[test]
fn a_declared_login_without_sign_in_names_its_host_wait() {
    let mut world = stock_box(OneAccount::Declared);
    let task = world.create(1, None);
    world.worker();
    let document = world.document(task);
    assert_eq!(world.main(&document), CLAUDE);
    let Some(core::documents::TaskRunWait::Account {
        account: Some(_),
        source: Some(_),
        why: core::documents::TaskWaitWhy::Host,
    }) = document.run_wait
    else {
        panic!("declared login waits for its source on a host: {:?}", document.run_wait)
    };
}

#[test]
fn no_account_offers_nothing_and_an_unnamed_chat_names_no_model() {
    let mut world = stock_box(OneAccount::None);
    world.assert_offer(&[]);
    world.assert_previews(None, None);
    let task = world.create(1, None);
    world.worker();
    let document = world.document(task);
    assert_eq!(document.llm, None, "no account offers a model in the task document");
    let row = world.driver.task(task).expect("live chat");
    let fallback = test_access::core(world.driver.root.test_engine())
        .tasks
        .default_llm_at(17, row.settings.task, row.authority.models, false)
        .expect("the charter keeps its first model for run policy");
    assert_eq!(
        world.models.get(usize::from(fallback.main.unwrap().model)).expect("charter model").name.as_ref(),
        CLAUDE
    );
    assert_eq!(
        document.run_wait,
        Some(core::documents::TaskRunWait::Account {
            account: None,
            source: None,
            why: core::documents::TaskWaitWhy::Empty,
        })
    );
}

#[test]
fn chatgpt_alone_runs_the_stock_ask_temper_chat() {
    let mut world = stock_box(OneAccount::ChatGpt);
    let task = world.create(5, None);
    let document = world.document(task);
    assert_eq!(world.main(&document), ASTRA, "Ask temper Task before claim");
    world.worker();
    assert_eq!(world.assert_claim(task, ASTRA).charter, 11);
}

#[test]
fn both_accounts_offer_every_model_and_preview_the_users_first_choice() {
    let mut world = stock_box(OneAccount::Claude);
    world.add_openai();
    world.worker();
    world.assert_offer(&[
        (CLAUDE, b"high"),
        (b"claude-sonnet-5-5", b"high"),
        (TERRA, b"medium"),
        (SOL, b"high"),
        (FABLE, b"high"),
        (ASTRA, b"high"),
    ]);
    world.assert_previews(Some(CLAUDE), Some(CLAUDE));
}

#[test]
fn no_account_keeps_an_explicitly_named_model_while_waiting() {
    let mut world = stock_box(OneAccount::None);
    let task = world.create(1, Some(ASTRA));
    world.worker();
    let document = world.document(task);
    assert_eq!(world.main(&document), ASTRA);
    assert_eq!(
        document.run_wait,
        Some(core::documents::TaskRunWait::Account {
            account: None,
            source: None,
            why: core::documents::TaskWaitWhy::Empty,
        })
    );
}

#[test]
fn a_lapsed_login_withdraws_its_offer_and_marks_me_but_keeps_the_tasks_model() {
    let mut world = stock_box(OneAccount::Claude);
    let task = world.create(1, None);
    world.worker();
    world.assert_claim(task, CLAUDE);
    let account = world.document(task).kept_account.expect("the run kept its Claude account");
    world.driver.send(Event::Party(PartyInput::Watch {
        watcher: ME_WATCH,
        sign_in: world.driver.session(),
        subject: core::documents::Watched::Frame,
        window: core::documents::Window { rows: world.driver.env.limits.documents.rows, after: None },
    }));
    world.pump();
    assert!(world.watched_frame(0).projects.iter().all(|project| project.offer.len() == 3));
    world.driver.send(Event::Party(PartyInput::Delivered { watcher: ME_WATCH }));
    world.pump();
    let before_lapse = world.driver.delivered.len();
    world.login = Some(LoginState::NotSignedIn);
    world.driver.send(protocol::up(
        CHANNEL,
        host::LinkUp::Logins {
            logins: Box::new([Login {
                name: SourceName::new(LOGIN).unwrap(),
                state: LoginState::NotSignedIn,
                email: None,
            }]),
        },
        engine::Parts::none(),
    ));
    world.pump();
    assert!(
        world
            .watched_frame(before_lapse)
            .projects
            .iter()
            .all(|project| project.offer.is_empty() && project.defaults.is_empty()),
        "the login lapse invalidates me's watched offer and previews"
    );
    world.assert_offer(&[]);
    world.assert_previews(None, None);
    let document = world.document(task);
    assert_eq!(document.kept_account, Some(account));
    assert_eq!(world.main(&document), CLAUDE);
}

#[test]
fn init_limits_hold_the_stock_models_and_four_previews_per_project_on_the_wire() {
    let mut world = stock_box(OneAccount::Claude);
    world.add_openai();
    world.worker();
    let mut frame = world.frame();
    let limits = world.driver.env.limits;
    let mut project = frame.projects.as_slice().first().unwrap().clone();
    assert_eq!(project.offer.len(), 6);
    // Size the goal preview too: a project's chosen goal executor may be resolved
    // to the coding charter. The stock leaves that executor for the person to pick.
    let choice = project.defaults.as_slice().first().unwrap().1.clone();
    project.defaults.push((2, choice)).unwrap();
    project.templates.iter_mut().find(|template| template.number == 2).unwrap().executor =
        people::TemplateExecutor::Charter(2);
    for offered in project.offer.iter_mut() {
        offered.accounts = List::with_capacity(limits.accounts.accounts);
        for account in 1..=limits.accounts.accounts {
            offered.accounts.push(account).unwrap();
        }
    }
    // The standing template still names its settings charter and contributes a preview.
    assert_eq!(project.defaults.len(), 4);
    project.name.bytes = skein_lib::bytes::zeroed(usize::try_from(limits.documents.text_bytes).unwrap());
    project.name.bytes.fill(b'p');
    let count = limits.people.projects.min(limits.documents.lines);
    frame.projects = List::with_capacity(count);
    for number in 1..=count {
        let mut row = project.clone();
        row.project = number;
        frame.projects.push(row).unwrap();
    }
    frame.login.bytes = skein_lib::bytes::zeroed(usize::try_from(limits.documents.text_bytes).unwrap());
    frame.login.bytes.fill(b'l');
    frame.name.bytes.clone_from(&frame.login.bytes);
    let record = jig_protocol_engine_clients::translate::owner::frame(
        &frame,
        skein_lib::Wall::from_nanos(86_400_000_000_000),
        &world.client_models,
        &world.client_limits.wire,
    )
    .expect("init's largest me translates to the client wire");
    assert!(
        record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")
            <= world.client_limits.message_bytes,
        "me fits the client message bound: {} <= {}",
        record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"),
        world.client_limits.message_bytes
    );
    assert!(
        u64::from(record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
            <= wire::Me::encoded_bound(&world.client_limits.wire).unwrap()
    );
    let mut writer = Writer::new(
        usize::try_from(record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    record.write(&jig_client_protocol_wire::CEILINGS, &mut writer).unwrap();
    let decoded = wire::Me::decode(&world.client_limits.wire, &mut Reader::new(&writer.finish())).unwrap();
    assert_eq!(decoded, record);
    let mut projects = Reader::new(decoded.projects.as_ref());
    let mut seen = 0_u32;
    while let Some(bytes) = skein_codec::piece::split(&mut projects).unwrap() {
        let project = wire::MeProject::decode(&world.client_limits.wire, &mut Reader::new(&bytes)).unwrap();
        assert_eq!(project.models.len(), 6);
        assert_eq!(project.defaults.len(), 4);
        seen = seen.checked_add(1).unwrap();
    }
    assert_eq!(seen, count);
}

#[test]
fn the_stock_start_keeps_an_existing_gpt_6_2_sol_at_its_own_number() {
    use core::settings::{Changed, ModelSource, Record, Setting, Value};

    let mut world = stock_box_written(OneAccount::None, WrittenStock::WithoutModel(9));
    let stock = Setting::Model(9);
    let own = Setting::Model(64);
    assert!(test_access::core(world.driver.root.test_engine()).settings.current().value(stock).is_none());
    let mut model = world.config.core.defaults.models.iter().find(|model| model.number == 9).unwrap().clone();
    assert_eq!(model.model.name.as_ref(), SOL);
    model.number = 64;
    model.source = ModelSource::Person;
    model.model.speeds = Box::default();
    model.shown = Some(b"Our Sol".as_slice().into());
    let value = Value::Model(Box::new(model));
    world.driver.store.seed(
        Box::new([engine::Record::Core(core::Record::Core(core::CoreRecord::Settings(Record::Changed {
            setting: own,
            changed: Changed { revision: 1, value: Some(value.clone()) },
        })))]),
        Box::new([]),
    );
    world.driver.reopen(world.config);
    world.driver.settle();
    assert!(world.driver.root.ready(), "{:?}", world.driver.root.start_stop());
    let current = test_access::core(world.driver.root.test_engine()).settings.current();
    assert_eq!(current.value(own), Some(&value));
    assert_eq!(current.value(stock), None);
    let domain = test_access::core(world.driver.root.test_engine());
    let charter = domain.tasks.charter_models(17, domain.tasks.newest()).expect("charter 17's models");
    // A charter's models are positions in the catalogue's rows, model 1 at position 0.
    assert_eq!(
        charter.get(..2),
        Some([0, 63].as_slice()),
        "charter 17 takes Claude, then gpt-6.2-sol at the deployment's own number 64"
    );
}

#[test]
fn a_stored_charter_keeps_its_value_across_stock_changes() {
    use core::settings::{Changed, Record, Setting, Value};
    let mut world = stock_box(OneAccount::Claude);
    let mut stored = world.config.core.defaults.charters.iter().find(|value| value.number == 17).unwrap().clone();
    stored.policy.instructions = b"The stored charter's instructions.".as_slice().into();
    world.driver.store.seed(
        Box::new([engine::Record::Core(core::Record::Core(core::CoreRecord::Settings(Record::Changed {
            setting: Setting::Charter(17),
            changed: Changed { revision: 1, value: Some(Value::Charter(Box::new(stored.clone()))) },
        })))]),
        Box::new([]),
    );
    let mut changed = temper_engine_domain_world::oracle::config::copy(&world.config);
    for charter in &mut changed.core.defaults.charters {
        if [2, 17].contains(&charter.number) {
            charter.policy.instructions = b"The new stock's instructions.".as_slice().into();
        }
    }
    world.driver.reopen(changed);
    world.driver.settle();
    for row in world.driver.store.rows.values() {
        if let engine::Record::Core(core::Record::Core(core::CoreRecord::Settings(Record::Revision {
            revision, ..
        }))) = row
        {
            assert!(
                !revision.items.iter().any(|item| item.setting == Setting::Charter(17)),
                "a stock release skips the stored charter"
            );
        }
    }
    world.sign_in();
    let task = world.create(1, None);
    world.worker();
    let assignment = world.assert_claim(task, CLAUDE);
    assert_eq!(assignment.run.policy.instructions, stored.policy.instructions);
}

#[test]
fn a_release_withdraws_a_stock_model_from_new_work_without_renaming_a_held_choice() {
    use core::settings::{Setting, Value};
    let mut world = stock_box_written(OneAccount::ChatGpt, WrittenStock::WithActiveModel(4));
    let old_name = b"gpt-6.1-sol";
    let task = world.create(1, Some(old_name));
    let document = world.document(task);
    assert_eq!(world.main(&document), old_name);
    let before = world.driver.task(task).unwrap().llm().unwrap().main.unwrap();
    assert_eq!(before.model, 3, "the choice holds stock model number 4");

    world.driver.reopen(temper_engine_domain_world::oracle::config::copy(&world.config));
    world.driver.settle();
    assert!(world.driver.root.ready(), "{:?}", world.driver.root.start_stop());
    let domain = test_access::core(world.driver.root.test_engine());
    let Some(Value::Model(model)) = domain.settings.current().value(Setting::Model(4)) else {
        panic!("retirement keeps the model's number")
    };
    assert_eq!(model.model.name.as_ref(), old_name);
    assert!(model.withdrawn && !model.picker);
    let offered = domain.tasks.charter_models(17, domain.tasks.newest()).expect("new chats' models");
    assert!(!offered.contains(&before.model), "new chats do not offer the retired model");
    assert_eq!(world.driver.task(task).unwrap().llm().unwrap().main, Some(before));
    world.sign_in();
    let document = world.document(task);
    assert_eq!(world.main(&document), old_name);
}

// temper/docs/design/protocol/configuration/stock.md, 8: a release raises the stock
// models' output and leaves a deployment's own changes as they are.
#[test]
fn a_release_raises_the_stock_output_past_the_stored_model_changes() {
    use core::settings::{Changed, Edit, Record, Setting, Value};
    const WRITTEN: u32 = 48_000;
    const OUTPUT: u32 = 128_000;
    const OWN: u32 = 48_000;

    fn stored_choice(world: &StockBox, task: u64) -> tasks::LlmChoice {
        world
            .driver
            .store
            .rows
            .values()
            .find_map(|row| {
                if let engine::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))) = row
                    && row.number == task
                {
                    row.llm().cloned()
                } else {
                    None
                }
            })
            .expect("the task's stored LLM choice")
    }

    let mut world = stock_box_written(OneAccount::Claude, WrittenStock::WithOutput(WRITTEN));
    let task = world.create(1, Some(CLAUDE));
    let chosen = stored_choice(&world, task);
    assert_eq!(chosen.main.unwrap().model, 0, "model index 0 names catalogue model 1");
    let stock = |number: u32| {
        world.config.core.defaults.models.iter().find(|entry| entry.number == number).expect("stock model").clone()
    };
    let opus = stock(1);
    assert_eq!(opus.model.output, OUTPUT);
    let mut sol = stock(4);
    sol.model.output = OWN;
    sol.withdrawn = false;
    sol.picker = true;
    let changes = [(1, Value::Model(Box::new(opus))), (4, Value::Model(Box::new(sol)))];
    world.driver.store.seed(
        changes
            .iter()
            .map(|(number, value)| {
                engine::Record::Core(core::Record::Core(core::CoreRecord::Settings(Record::Changed {
                    setting: Setting::Model(*number),
                    changed: Changed { revision: 1, value: Some(value.clone()) },
                })))
            })
            .collect(),
        Box::new([]),
    );
    world.driver.reopen(temper_engine_domain_world::oracle::config::copy(&world.config));
    world.driver.settle();
    assert!(world.driver.root.ready(), "{:?}", world.driver.root.start_stop());
    let mut released: Option<&core::settings::Revision> = None;
    for row in world.driver.store.rows.values() {
        if let engine::Record::Core(core::Record::Core(core::CoreRecord::Settings(Record::Revision {
            revision, ..
        }))) = row
            && released.is_none_or(|newest| newest.head.number < revision.head.number)
        {
            released = Some(revision);
        }
    }
    let mut raised: Box<[u32]> = released
        .expect("the release's revision")
        .items
        .iter()
        .filter_map(|item| {
            let Setting::Model(number) = item.setting else { return None };
            let Edit::Set(Value::Model(entry)) = &item.edit else { panic!("model {number}: {:?}", item.edit) };
            assert_eq!(entry.model.output, OUTPUT, "model {number}");
            Some(number)
        })
        .collect();
    raised.sort_unstable();
    assert_eq!(raised.as_ref(), [2_u32, 3, 5, 6, 7, 9, 10, 11], "the release carries the unchanged stock models");

    let current = test_access::core(world.driver.root.test_engine()).settings.current();
    for (number, value) in &changes {
        let setting = Setting::Model(*number);
        assert!(current.changed(setting), "model {number} is still a stored change");
        assert_eq!(current.value(setting), Some(value), "model {number} keeps its change");
    }
    assert_eq!(current.default_value(Setting::Model(1)), Some(&changes[0].1), "model 1's change equals the default");
    assert_ne!(current.default_value(Setting::Model(4)), Some(&changes[1].1));
    assert_eq!(stored_choice(&world, task), chosen, "the task's choice names model 1 after the start");
}
