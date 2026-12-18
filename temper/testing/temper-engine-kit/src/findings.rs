//! A project's standing triager and the findings it is given: a red no goal owns is the triager's finding, its
//! repair is one funded goal, and a run that passes clears the finding.
//!
//! The deployment is the tiered one (`deploy_tiered`) with a standing triager of the stock charter, set as the
//! project's triager. By default the triager parks on whatever it hears; `Act::Repair` has it name a repair.
use crate::palette::HOME;
use crate::{D, Duration, OnceLock, Ready, TICKS, open, ready_with, timing};
use jig_domain_contract::ops::{Act as Acting, Actor, Batch, Op};
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_core::settings as core_settings;
use jig_domain_tasks as tasks;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain::Record;
use temper_engine_domain_forge as forge;
use temper_engine_domain_world::forge_routes::Until;
use temper_engine_domain_world::kinds;
use temper_engine_domain_world::starting::send_application;
use temper_engine_domain_world::tier_runs::Tier;

pub use forge::{FindingState, Holder};

/// The stock charter the standing triager acts by.
const TRIAGER: u32 = 14;
/// The project's triager setting, by its kind number.
const TRIAGER_SETTING: u32 = 15;
/// The first key of the acts that seat the triager, and of those after.
const SEAT_KEYS: u8 = 200;
const AFTER_SEAT_KEYS: u8 = 210;
/// The project's landing file: what the triager may repair with.
const REPAIRS: &str =
    "[landing]\nwait = 'landed'\nrepairs = { repair_goals = 2, repair_attempts = 2, repair_deadline_ms = 86400000 }\n";
/// What the standing triager may spend over its life.
const BUDGET: u64 = 95_000;

/// A finding as the triager's mine page shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Finding {
    /// Its number in the project.
    pub id: u32,
    pub state: FindingState,
    /// Who holds it now.
    pub owner: Holder,
    /// The words with which it was last handed back or returned, as the page shows them.
    pub why: Option<Box<[u8]>>,
}

static TRIAGED: OnceLock<Ready> = OnceLock::new();

/// A deployment of its own, from a ready one built once per process beside the tiered one, whose project has a
/// standing triager, parked: `deploy_tiered`'s tier, and findings filed in the triager's hands.
#[must_use]
pub fn deploy_triaged() -> D {
    let mut d = open(TRIAGED.get_or_init(|| {
        let mut limits = timing();
        limits.tier = Some(Tier::default());
        // A repair's pull carries the goal's words, which carry the red's.
        limits.forge_body_bytes = Some(16_384);
        let ready = ready_with(limits);
        let mut d = open(&ready);
        // Keys of the ready world's own acts are spent in its store: the seat takes the next ones.
        d.key = SEAT_KEYS;
        d.seat_triager();
        Ready { snapshot: d.world.snapshot(), ..ready }
    }));
    // The tier judges main as it stands once it is set up, as `deploy_tiered`'s baseline does.
    d.key = AFTER_SEAT_KEYS;
    d.pass(Duration::from_secs(120));
    d
}

impl D {
    /// Make the standing triager and name it the project's triager, as the owner does; it parks.
    fn seat_triager(&mut self) {
        // The project's landing allows the triager two repair goals at a time, two attempts each.
        self.add_way(&[(b".temper/landing.toml", REPAIRS.as_bytes())]);
        let ask = self.world.standing(1, TRIAGER, BUDGET, b"Triage the project's findings");
        let Some(Op::Create { batch: Batch::People(batch) }) = ask.ops.into_boxed().into_iter().next() else {
            panic!("the standing role's creation")
        };
        self.act_on(0, Op::Create { batch: Batch::People(batch) });
        self.run_until_quiet();
        let triager = self.triager_task().expect("the triager was made");
        let items: Box<[_]> = Box::new([kinds::item(
            TRIAGER_SETTING,
            1,
            1,
            &forge::settings::Value::ProjectTriager(forge::settings::ProjectTriager {
                owner: forge::settings::AreaOwner::Task(triager),
            }),
        )]);
        let against = kinds::revision(&self.world.store.rows);
        let key = self.next_key();
        let kinds = kinds::decoded(&items);
        let change = Box::new(core_settings::Change { against, items, running: core_settings::Running::Stays });
        self.world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new(Acting::one(
                Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: self.world.signed_in.expect("deployment owner signed in"),
                    key: [key; 16],
                },
                ApplicationScope::Deployment,
                Op::ChangeSettings {
                    against: change.against,
                    digest: [key; 32],
                    projects: core_settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
            kinds,
        }));
        self.world.until(Until::Ready);
        assert_eq!(kinds::revision(&self.world.store.rows), against + 1, "the triager's setting was kept");
        self.run_until_quiet();
    }

    /// The standing triager's task: the live task that acts by the stock triager charter.
    fn triager_task(&self) -> Option<u64> {
        self.world.store.rows.values().find_map(|record| match record {
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))
                if row.executor() == tasks::Executor::Agent { charter: TRIAGER } =>
            {
                Some(row.number)
            }
            _ => None,
        })
    }

    /// The triager's default run: read what it was told and park.
    pub(crate) fn triage(&mut self, run: &engine::Assignment) {
        self.park(run);
    }

    /// The findings of the triager's mine page, whatever their state: those it holds, none a goal or a clearing
    /// run has taken from it. The triager reads its page in a run of its own, woken by the words it is told.
    pub fn findings(&mut self) -> Vec<Finding> {
        self.run_until_quiet();
        let task = self.triager_task().expect("the deployment has a triager: deploy_triaged");
        let before = self.world.assigned.len();
        self.tell(task, "List the findings you hold.");
        let mut run = None;
        for _ in 0..TICKS {
            run = self.world.assigned.get(before..).and_then(|made| made.iter().find(|run| run.task == task)).cloned();
            if run.is_some() {
                break;
            }
            self.world.tick();
        }
        let run = run.expect("the triager woke to read its page");
        let number = self.call_number();
        let tool = engine::Tool::Finding(engine::FindingCall::List { state: None, mine: true });
        let engine::CallAnswer::Finding(answer) = self.world.scripted_call(&run, number, tool) else {
            panic!("the triager's mine page is no finding answer")
        };
        let engine::FindingToolAnswer::List(page) = *answer else { panic!("the triager's mine page is no list") };
        self.park(&run);
        // The run the kit made itself is not one for the agents to act on again.
        assert_eq!(self.world.assigned.len(), before + 1, "no other run was handed out while the page was read");
        self.agents.runs = before + 1;
        self.run_until_quiet();
        page.rows
            .iter()
            .map(|row| Finding { id: row.number, state: row.state, owner: row.holder, why: row.why.clone() })
            .collect()
    }

    /// The owner files a finding, of the kind a test run or a review leaves for the project's triager, as a person
    /// does; the project numbers it next. The work in hand goes on at the next wait.
    pub fn file_finding(&mut self, title: &str) {
        let filing = forge::FileFinding {
            project: HOME,
            kind: forge::FindingKind::Qa,
            severity: forge::Severity::Low,
            area: None,
            title: title.as_bytes().into(),
            body: b"Try a fresh start".as_slice().into(),
            proof: None,
            proof_why: None,
        };
        let key = self.next_key();
        send_application(&mut self.world, key, u64::from(key), engine::Application::FileFinding(filing));
        self.world.until(Until::Ready);
    }

    /// The owner routes the finding `number` to a goal, as the findings page lets them.
    pub fn route_finding(&mut self, number: u32, goal: u64) {
        let act = forge::Triage::Route(goal);
        let key = self.next_key();
        let triage = forge::TriageFinding { project: HOME, number, act };
        send_application(&mut self.world, key, u64::from(key), engine::Application::TriageFinding(triage));
        self.world.until(Until::Ready);
        assert_eq!(self.world.finding_triages.last(), Some(&forge::TriageFindingAnswer::Triaged), "the route was kept");
    }

    /// The goal's run hands the finding routed to it back to its owner, in these words, and parks.
    pub(crate) fn name_return(&mut self, run: &engine::Assignment, finding: u32, why: &str) {
        let number = self.call_number();
        let tool = engine::Tool::Finding(engine::FindingCall::Return { number: finding, why: why.as_bytes().into() });
        let engine::CallAnswer::Finding(answer) = self.world.scripted_call(run, number, tool) else {
            panic!("the return's answer is no finding answer")
        };
        let engine::FindingToolAnswer::Write(reply) = *answer else { panic!("the return's answer is no write") };
        assert!(reply.result.is_ok(), "the return was refused: {reply:?}");
        self.park(run);
    }

    /// The owner names a repair of these findings by the stock way `way` ("goal"), in these words, as the
    /// findings page offers it: the goal it made, whose change commits `failures` empty.
    pub fn repair_findings(&mut self, numbers: &[u32], words: &str, way: &str) -> u64 {
        let (first, more) = numbers.split_first().expect("a repair names a finding");
        let key = self.next_key();
        let before = self.world.finding_triages.len();
        self.world.send(engine::Event::Party(engine::PartyInput::Application {
            reply_to: ReplyTo::new(Token::new(u64::from(key))),
            sign_in: self.world.signed_in.expect("deployment owner signed in"),
            scope: ApplicationScope::Project(HOME),
            key: [key; 16],
            digest: [key; 32],
            carried: None,
            request: engine::Application::TriageFinding(forge::TriageFinding {
                project: HOME,
                number: *first,
                act: forge::Triage::Repair(forge::RepairAct {
                    more: more.into(),
                    words: words.as_bytes().into(),
                    way: Some(way.as_bytes().into()),
                    answered: None,
                }),
            }),
        }));
        // The goal's files are set before its agents act, as the triager's repair does.
        for _ in 0..TICKS {
            if self.world.finding_triages.len() > before {
                break;
            }
            self.world.tick();
        }
        let Some(forge::TriageFindingAnswer::Repaired(goal)) = self.world.finding_triages.get(before) else {
            panic!("the repair was not made: {:?}", self.world.finding_triages.get(before..));
        };
        let goal = *goal;
        self.files.insert(goal, vec![(b"failures".as_slice().into(), crate::tiers::PASSING.as_bytes().into())]);
        self.run_until_quiet();
        goal
    }

    /// What the triager's tries at a repair (`Act::TryRepair`) were answered, in order: the goal made, or the
    /// words that refused it.
    #[must_use]
    pub fn repairs_named(&self) -> &[Result<u64, String>] {
        &self.named
    }

    /// The triager's run names a repair of these findings by its tool, and parks: one goal, funded by the
    /// triager's budget, whose change commits `failures` empty, as a repair does (a test says otherwise with
    /// `Act::Deliver` for `Who::Charter("implementer")`). The goal, or the words that refused it.
    pub(crate) fn name_repair(
        &mut self,
        run: &engine::Assignment,
        ids: &[&str],
        answered: Option<u64>,
    ) -> Result<u64, String> {
        let (first, more) = numbers(ids);
        let act = forge::Triage::Repair(forge::RepairAct {
            more,
            words: b"Repair the failing tests\n\nMake them pass again.".as_slice().into(),
            way: None,
            answered,
        });
        let number = self.call_number();
        let answer = self.world.scripted_call(
            run,
            number,
            engine::Tool::Finding(engine::FindingCall::Triage { number: first, act }),
        );
        let engine::CallAnswer::Finding(answer) = answer else { panic!("the repair's answer: {answer:?}") };
        let engine::FindingToolAnswer::Write(reply) = *answer else { panic!("the repair's answer is no write") };
        let named = match reply.result {
            Ok(forge::FindingDone::Repaired(goal)) => {
                self.files.insert(goal, vec![(b"failures".as_slice().into(), crate::tiers::PASSING.as_bytes().into())]);
                Ok(goal)
            }
            Err(forge::FindingRefusal::Words(words)) => Err(String::from_utf8_lossy(&words).into_owned()),
            other => panic!("the repair's answer: {other:?}"),
        };
        self.park(run);
        named
    }

    /// The triager's run asks its person about these findings by its tool, and parks until they answer.
    pub(crate) fn escalate(&mut self, run: &engine::Assignment, ids: &[&str], question: &str, choices: &[&str]) {
        let (first, more) = numbers(ids);
        let act = forge::Triage::Escalate(forge::EscalateAct {
            more,
            question: question.as_bytes().into(),
            context: Box::default(),
            choices: choices.iter().map(|choice| choice.as_bytes().into()).collect(),
            noun: b"reds".as_slice().into(),
            phrase: Box::default(),
            repair: Some(0),
            because: forge::Because::Decision,
        });
        let number = self.call_number();
        let answer = self.world.scripted_call(
            run,
            number,
            engine::Tool::Finding(engine::FindingCall::Triage { number: first, act }),
        );
        let engine::CallAnswer::Finding(answer) = answer else { panic!("the question's answer: {answer:?}") };
        let engine::FindingToolAnswer::Write(reply) = *answer else { panic!("the question's answer is no write") };
        let Ok(forge::FindingDone::Escalated(task)) = reply.result else {
            panic!("the question was refused: {reply:?}")
        };
        self.escalated.push(task);
        self.park(run);
    }
}

/// A finding's number and those named with it.
fn numbers(ids: &[&str]) -> (u32, Box<[u32]>) {
    let numbers: Vec<u32> = ids.iter().map(|id| id.parse().expect("a finding's number")).collect();
    let (first, more) = numbers.split_first().expect("an act names a finding");
    (*first, more.into())
}
