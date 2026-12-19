//! A home's ways as the ways page shows them: the ways it offers.
//! The deployment whose home cannot be read is here too.
use crate::palette::HOME;
use crate::{D, hello};
use jig_domain_core::documents::{Watched, Window};
use jig_domain_people as people;
use skein_lib::Token;
use temper_engine_domain as engine;
use temper_engine_domain_world::forge_routes::World;
use temper_engine_domain_world::{starting, stock};
use temper_engine_forge_world::translate;

/// The watch the kit's ways page holds.
const WATCHER: Token = Token::new(0x5001);

/// A way as the ways page draws it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WayLine {
    pub name: Box<[u8]>,
    /// Whether the page draws the way's path: a way with a fault is named, not drawn.
    pub drawn: bool,
    /// The faults the page says of the way, as words.
    pub faults: Vec<String>,
}

/// The ways page of the home project.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ways {
    /// The ways the home offers, in the order it offers them.
    pub offered: Vec<WayLine>,
    /// The repository the home's files are in, when the project has one.
    pub repository: Option<Box<[u8]>>,
    /// Whether its person may change the ways.
    pub may_change: bool,
}

fn lines(rows: &[engine::ways::WayRow]) -> Vec<WayLine> {
    rows.iter()
        .map(|row| WayLine {
            name: row.name.clone(),
            drawn: row.path.is_some(),
            faults: row.faults.iter().map(|fault| String::from_utf8_lossy(fault).into_owned()).collect(),
        })
        .collect()
}

/// A deployment of its own whose home's `.temper` the forge refuses to show: nothing of the home is read.
/// Not cached: only a test about an unread home needs one.
#[must_use]
pub fn deploy_unread() -> D {
    let defaults = starting::stock_defaults();
    let spend = defaults.rules.maximum_run_spend;
    let mut world =
        World::configured_stock_limits_with(&defaults, &stock::box_model(), &crate::box_limits(), crate::timing())
            .with_forge_pages(b"https://forge.test/");
    world.quiet_checks(false);
    let max_bytes = temper_protocol_ways::judgement::FILE_BYTES.min(world.env.limits.forge.client.answer_bytes);
    world.scripted_forge_reads.push((
        skein_forge::api::Read::File { head: translate::commit(1), path: b".temper".as_slice().into(), max_bytes },
        Err(skein_forge::api::Error::Forbidden),
    ));
    world.declare_settings_kinds();
    world.adopt();
    world.work_answers = Some(Vec::new());
    for _ in 0..crate::TICKS {
        let read = world.root.project_temper_revision(HOME);
        if read.is_some_and(|row| row.number == 0 && row.refused.is_some()) {
            break;
        }
        world.tick();
    }
    let mut d = D::over(world);
    d.spend = spend;
    d.run_until_quiet();
    d.world.sign_in();
    d.budgets_off();
    hello(&mut d.world, spend, false);
    d.run_until_quiet();
    d
}

impl D {
    /// The ways page of the home project, as its person opens it.
    pub fn ways(&mut self) -> Ways {
        let world = &mut self.world;
        let seen = world.ways_documents.len();
        world.send(engine::Event::Party(engine::PartyInput::Watch {
            watcher: WATCHER,
            sign_in: world.signed_in.expect("deployment owner signed in"),
            subject: Watched::Application {
                scope: people::ApplicationScope::Project(HOME),
                connector: 1,
                subject: Token::new(engine::ways::subject(HOME)),
            },
            window: Window { rows: 1, after: None },
        }));
        for _ in 0..crate::TICKS {
            if let Some((_, document)) = world.ways_documents[seen..].iter().find(|(watcher, _)| *watcher == WATCHER) {
                return Ways {
                    offered: lines(&document.offered),
                    repository: document.own.repository.clone(),
                    may_change: document.may_change,
                };
            }
            world.tick();
        }
        panic!("the ways page was not shown");
    }
}
