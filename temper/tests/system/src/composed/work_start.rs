//! The fake person's keyed starts (temper/docs/design/domain/ways/README.md, 2).
use super::{ReplyTo, Token, World, engine, parties, people, tasks};
use temper_engine_domain_forge::{ApplicationOutcome, WorkOutcome};
use temper_engine_service_stock::stock::charter_set;
use temper_protocol_ways::stock_ways;

#[derive(Default)]
pub(super) struct Party {
    pub(super) entry: Option<engine::Application>,
    pub(super) pull_news: bool,
    pending: std::collections::BTreeSet<u64>,
    accepted: Option<u64>,
}

struct Pending {
    to: u64,
    sign_in: u64,
    project: u32,
    key: [u8; 16],
    request: engine::Application,
}

impl Pending {
    fn event(self) -> engine::Event {
        engine::Event::Party(engine::PartyInput::Application {
            scope: people::ApplicationScope::Project(self.project),
            reply_to: ReplyTo::new(Token::new(self.to)),
            sign_in: self.sign_in,
            key: self.key,
            digest: skein_lib::sha256::digest(&self.key),
            carried: None,
            request: self.request,
        })
    }
}

pub(super) fn work(way: &[u8], words: &[u8], budget: u64) -> engine::Application {
    engine::Application::StartWork(Box::new(engine::StartWork {
        project: 1,
        way: Some(way.into()),
        words: words.into(),
        repository: None,
        into: None,
        from: None,
        after: Box::default(),
        values: engine::ways::WorkValues {
            budget: Some(tasks::TemplateBudget::Amount(budget)),
            ..engine::ways::WorkValues::EMPTY
        },
        llm: None,
    }))
}

pub(super) fn stock_way_text(name: &[u8]) -> &'static str {
    let way = stock_ways().iter().find(|way| way.name == name).expect("stock way");
    std::str::from_utf8(way.text).expect("stock way is UTF-8")
}

pub(super) fn unreviewed_change() -> String {
    let (change, rest) = stock_way_text(b"change").split_once("[tasks.review]\n").expect("stock review recipe");
    let (_, reaches) = rest.split_once("[reaches]").expect("stock work reaches");
    format!("{}[reaches]{reaches}", change.replace("gates = [\"review\"]", "gates = []"))
}

pub(super) fn goal_recipe(world: &mut World, recipe: &str) {
    project_ways(world, b"offer = ['goal']\n", &[("goal", recipe)]);
}

pub(super) fn project_ways(world: &mut World, catalog: &[u8], recipes: &[(&str, &str)]) {
    let charters = charter_set();
    for (path, contents) in [
        (b".temper/ways.toml".as_slice(), catalog),
        (b".temper/charters/goal.md".as_slice(), charters.goal.expect("stock goal charter").as_bytes()),
        (
            b".temper/charters/implementer.md".as_slice(),
            charters.implementer.expect("stock implementer charter").as_bytes(),
        ),
    ] {
        world.forge.advance(&world.repository_name, b"main", path, contents);
    }
    for (name, recipe) in recipes {
        world.forge.advance(
            &world.repository_name,
            b"main",
            format!(".temper/ways/{name}.toml").as_bytes(),
            recipe.as_bytes(),
        );
    }
}

pub(super) fn project_chat_charter(world: &mut World) {
    let chat = world
        .restart_config
        .core
        .defaults
        .charters
        .iter()
        .find(|charter| charter.name.as_deref() == Some(b"chat"))
        .expect("stock chat charter");
    world.forge.advance(&world.repository_name, b"main", b".temper/charters/chat.md", &chat.policy.instructions);
}

pub(super) fn chat(words: &[u8]) -> engine::Application {
    engine::Application::StartChat(Box::new(engine::StartChat {
        project: 1,
        words: words.into(),
        budget: Some(tasks::TemplateBudget::Amount(200)),
        deadline: None,
        llm: None,
        after: Box::default(),
    }))
}

const DIRECT: u64 = 907;

impl World {
    pub(super) fn accept_offer(&mut self, chat: u64, budget: u64) -> u64 {
        use temper_engine_domain_forge::{AcceptOffer, CopyOfferState, Key, OpenBudget, Stored};
        let copy = engine::Key::Forge(Key::Copy(chat));
        let offer = (0..super::STEPS)
            .find_map(|_| {
                self.wait_tick();
                let Some(engine::Record::Forge { row }) = self.store.rows.get(&copy) else { return None };
                let Stored::Copy(copy) = row.as_ref() else { panic!("a chat copy") };
                copy.offers
                    .iter()
                    .find_map(|exit| (exit.offer.state == CopyOfferState::Standing).then_some(exit.offer.number))
            })
            .unwrap_or_else(|| panic!("the chat's offer is durable: {:?}", self.agent().prompts().last()));
        self.start_application(
            self.party.sign_in.expect("the chat's requester is signed in"),
            [42; 16],
            engine::Application::AcceptOffer(AcceptOffer {
                project: 1,
                task: chat,
                offer,
                budget: OpenBudget::Amount(budget),
            }),
        )
    }

    pub(super) fn start_application(&mut self, sign_in: u64, key: [u8; 16], request: engine::Application) -> u64 {
        self.send_work_start(DIRECT, sign_in, 1, key, request);
        for _ in 0..super::STEPS {
            self.wait_tick();
            if let Some(task) = self.work_start.accepted.take() {
                return task;
            }
        }
        panic!("the application did not start work");
    }

    pub(super) fn send_work_start(
        &mut self,
        to: u64,
        sign_in: u64,
        project: u32,
        key: [u8; 16],
        request: engine::Application,
    ) {
        self.root_events.push_back(Pending { to, sign_in, project, key, request }.event());
        assert!(self.work_start.pending.insert(to));
    }

    pub(super) fn work_start_ready(&self) -> bool {
        (self.work_start.entry.is_none() && self.account_case.is_none())
            || self.party.sign_in.is_none()
            || self.adoption == super::Adoption::Without
            || self.root.project_temper_revision(1).is_some_and(|row| row.number != 0)
    }

    pub(super) fn work_start_answer(&mut self, to: u64, outcome: Option<engine::ApplicationAnswer>) {
        assert!(self.work_start.pending.remove(&to), "a keyed start");
        let task = match outcome {
            Some(
                engine::ApplicationAnswer::Work(WorkOutcome::Started { task, .. })
                | engine::ApplicationAnswer::Adopt(
                    ApplicationOutcome::OfferStarted { task, .. } | ApplicationOutcome::OfferLanding { task },
                ),
            ) => task,
            other => panic!("start refused: {other:?}"),
        };
        if to == DIRECT {
            assert!(self.work_start.accepted.replace(task).is_none());
        } else if !self.account_started(to, task) {
            self.party.reply(to, parties::Reply::Started { task });
        }
    }
}
