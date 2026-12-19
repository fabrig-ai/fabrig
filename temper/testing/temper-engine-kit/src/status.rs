//! The home's status agent: a person turns its runs on, a person's look after a landing starts a run, and the
//! status document shows what the run wrote and when, and the person's sitting counts.
use crate::palette::HOME;
use crate::{D, Person};
use jig_domain_tasks as tasks;
use skein_lib::{ReplyTo, Token, Wall};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;
use temper_engine_domain_world::kinds;

/// What the status agent writes by default: two points and one purpose with its pieces.
pub(crate) const REPORT: &[u8] =
    b"- The widget fix has landed.\n- The review passed and the branch is ready.\n\nProgress:\nWidgets: 812";

/// The status document of the home, as its page shows it to one person.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Status {
    /// Whether the project's owner has the status agent's runs on.
    pub agent_on: bool,
    /// When the person's previous sitting last looked, in nanoseconds: none at their first.
    pub previous: Option<u64>,
    /// The pieces of work landed anywhere, as the page counts them: a whole goal is one.
    pub landed: u64,
    /// The pieces landed anywhere at the previous sitting's last look.
    pub seen: u64,
    /// The pieces landed in main.
    pub main: u64,
    /// The pieces landed in main at the previous sitting's last look.
    pub seen_main: u64,
    /// The brief's points, in order, once one was written.
    pub points: Vec<String>,
    /// Each purpose the brief names with its pieces, in order.
    pub purposes: Vec<(String, Vec<u64>)>,
    /// When the brief was written.
    pub written: Option<Wall>,
    /// The pieces landed in main that the brief was written for.
    pub brief_main: Option<u64>,
    /// Whether a run is writing the next brief.
    pub writing: bool,
}

impl D {
    /// The person turns the status agent's runs on for the home, as the project's settings let its owner: the next
    /// sitting's look starts one.
    ///
    /// # Errors
    /// The words the change was refused in.
    pub fn enable_status_agent(&mut self, person: Person) -> Result<(), String> {
        let key = self.next_key();
        let revision = kinds::revision(&self.world.store.rows);
        self.world.send(kinds::change(person.sign_in, revision, key, Box::new([kinds::status_agent_on(HOME)])));
        self.run_until_quiet();
        if kinds::revision(&self.world.store.rows) == revision + 1 {
            Ok(())
        } else {
            Err(format!("{:?}", self.world.web_replies.last()))
        }
    }

    /// The owner looks at the home's status page: the look is kept, and a run it starts goes on to its end.
    pub fn look(&mut self) {
        let key = self.next_key();
        self.world.send(engine::Event::Party(engine::PartyInput::Application {
            reply_to: ReplyTo::new(Token::new(u64::from(key))),
            sign_in: self.world.signed_in.expect("deployment owner signed in"),
            key: [key; 16],
            scope: jig_domain_contract::requests::ApplicationScope::Project(HOME),
            digest: [key; 32],
            carried: None,
            request: engine::Application::Looked { project: HOME, act: forge_top::LookAct::Look },
        }));
        self.run_until_quiet();
    }

    /// A sitting later, the owner looks again.
    pub fn next_sitting(&mut self) {
        self.pass(forge_top::SITTING);
        self.look();
    }

    /// The status document, as the person's page shows it.
    pub fn status(&mut self, person: Person) -> Status {
        let Some(forge_top::Document::Status(view)) =
            self.world.oracle_document(person.sign_in, HOME, forge_top::status_subject(HOME))
        else {
            panic!("the home has no status document for {person:?}")
        };
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        let brief = view.brief.as_ref();
        Status {
            agent_on: view.status_agent,
            previous: view.previous.map(Wall::as_nanos),
            landed: view.landed,
            seen: view.seen,
            main: view.main,
            seen_main: view.seen_main,
            points: brief.map_or_else(Vec::new, |brief| brief.points.iter().map(|point| text(point)).collect()),
            purposes: brief.map_or_else(Vec::new, |brief| {
                brief.purposes.iter().map(|purpose| (text(&purpose.name), purpose.pieces.to_vec())).collect()
            }),
            written: brief.map(|brief| brief.at),
            brief_main: brief.map(|brief| brief.main),
            writing: view.writing,
        }
    }

    /// The status agent's default run: it writes the brief it was asked for.
    pub(crate) fn write_status(&mut self, run: &engine::Assignment) {
        self.finish(run, tasks::TaskResult::Report { raised: Box::new([]), words: REPORT.into() });
    }
}
