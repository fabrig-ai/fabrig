//! A home's ways as the ways page shows them: the ways it offers.
use crate::D;
use crate::palette::HOME;
use jig_domain_core::documents::{Watched, Window};
use jig_domain_people as people;
use skein_lib::Token;
use temper_engine_domain as engine;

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
