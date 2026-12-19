//! A home's ways as the ways page shows them: the ways it offers, and the preview of a batch of files over them.
//! The deployment whose home cannot be read is here too.
use crate::palette::HOME;
use crate::{D, hello};
use jig_domain_core::documents::{Watched, Window};
use jig_domain_people as people;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_boundary::WaysBatchRead;
use temper_engine_domain_forge as forge_top;
use temper_engine_domain_world::forge_routes::World;
use temper_engine_domain_world::{starting, stock};
use temper_engine_forge_world::translate;

/// The first of the watches the kit's ways pages hold; each page opened takes the next.
const WATCHER: u64 = 0x5100;
/// The reply the kit's batch previews ask by.
const PREVIEW: ReplyTo = ReplyTo::new(Token::new(0x5002));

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
    /// Whether the home keeps ways of its own: the stock's are offered until a change writes them.
    pub own_ways: bool,
    /// The change written for the ways while it lives, as the page marks it.
    pub writing: Option<Writing>,
}

/// The change a person's save of ways opened, as the ways page names it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Writing {
    pub task: u64,
    pub title: String,
}

/// A ways page held open: it is drawn again as the home's ways, and the change written for them, move.
#[derive(Clone, Copy, Debug)]
pub struct WaysWatch {
    watcher: Token,
    seen: usize,
}

/// What a person sees of a `view` block that names a way.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Viewed {
    /// The way drawn: its name and line, whether it runs as the project's own way of that name does now, and
    /// the stops of its path.
    Way { name: String, line: String, current: bool, stops: usize },
    /// The one line that says why it is not drawn.
    NotDrawn(String),
}

/// A batch of files laid over the home's ways, drawn and judged and saved nowhere.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WaysPreview {
    /// The ways offered, in the batch's order.
    pub ways: Vec<WayLine>,
    /// The faults the batch has beyond the ways', as words.
    pub faults: Vec<String>,
    /// How many more faults there were than the page keeps.
    pub past: u32,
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
    /// The person reads a `view` block in the home project, as the page that shows it does: what they see, or the
    /// refusal where they may not read it, as for a chat that is not theirs.
    pub fn view_way(&mut self, person: crate::link::Person, address: &str) -> Result<Viewed, String> {
        const REPLY: ReplyTo = ReplyTo::new(Token::new(0x5003));
        let world = &mut self.world;
        world.send(engine::Event::Party(engine::PartyInput::ForgeRead {
            reply: REPLY,
            sign_in: person.sign_in,
            scope: people::ApplicationScope::Project(HOME),
            query: engine::ForgeRead::View { project: HOME, address: address.as_bytes().into() },
        }));
        for _ in 0..crate::TICKS {
            if let Some(index) = world.view_reads.iter().position(|(reply, _)| *reply == REPLY) {
                return match *world.view_reads.remove(index).1 {
                    engine::ways::View::Way(way) => Ok(Viewed::Way {
                        name: String::from_utf8_lossy(&way.name).into_owned(),
                        line: String::from_utf8_lossy(&way.line).into_owned(),
                        current: way.current,
                        stops: way.path.stops.len(),
                    }),
                    engine::ways::View::NotDrawn(words) => {
                        Ok(Viewed::NotDrawn(String::from_utf8_lossy(&words).into_owned()))
                    }
                    other => panic!("a way's view is drawn or not: {other:?}"),
                };
            }
            if let Some(index) = world.reads.iter().position(|(reply, _)| *reply == REPLY) {
                return Err(format!("{:?}", world.reads.remove(index).1));
            }
            world.tick();
        }
        panic!("the view was not answered");
    }

    /// The ways page of the home project, as its person opens it.
    pub fn ways(&mut self) -> Ways {
        self.watch_ways().1
    }

    /// The ways page of the home project, opened and held: its first drawing, and the watch that reads the next.
    pub fn watch_ways(&mut self) -> (WaysWatch, Ways) {
        let key = self.next_key();
        let world = &mut self.world;
        let watcher = Token::new(WATCHER + u64::from(key));
        let seen = world.ways_documents.len();
        world.send(engine::Event::Party(engine::PartyInput::Watch {
            watcher,
            sign_in: world.signed_in.expect("deployment owner signed in"),
            subject: Watched::Application {
                scope: people::ApplicationScope::Project(HOME),
                connector: 1,
                subject: Token::new(engine::ways::subject(HOME)),
            },
            window: Window { rows: 1, after: None },
        }));
        let (seen, page) = self.drawn(watcher, seen);
        (WaysWatch { watcher, seen }, page)
    }

    /// The page its watch is drawn again with, once the ways or the change written for them have moved.
    pub fn ways_redrawn(&mut self, watch: &mut WaysWatch) -> Ways {
        let (seen, page) = self.drawn(watch.watcher, watch.seen);
        watch.seen = seen;
        page
    }

    fn drawn(&mut self, watcher: Token, from: usize) -> (usize, Ways) {
        let world = &mut self.world;
        for _ in 0..crate::TICKS {
            if let Some(at) = world.ways_documents[from..].iter().position(|(drawn, _)| *drawn == watcher) {
                let document = &world.ways_documents[from + at].1;
                let page = Ways {
                    offered: lines(&document.offered),
                    repository: document.own.repository.clone(),
                    may_change: document.may_change,
                    own_ways: document.own_ways,
                    writing: document.writing.as_ref().map(|writing| Writing {
                        task: writing.task,
                        title: String::from_utf8_lossy(&writing.title).into_owned(),
                    }),
                };
                return (from + at + 1, page);
            }
            world.tick();
        }
        panic!("the ways page was not shown");
    }

    /// The person previews a batch of files over the home's ways, as the ways page's writing does before it
    /// saves anything: the ways it would offer, by name, with the default among them and the files of `.temper/`
    /// that change.
    pub fn preview_ways(&mut self, offer: &[&str], default: Option<&str>, files: &[(&str, &[u8])]) -> WaysPreview {
        let world = &mut self.world;
        let seen = world.ways_batches.len();
        let batch = WaysBatchRead {
            project: HOME,
            offer: offer.iter().map(|name| Box::from(name.as_bytes())).collect(),
            default: default.map(|name| Box::from(name.as_bytes())),
            files: files
                .iter()
                .map(|(path, bytes)| forge_top::DotTemperFile { path: path.as_bytes().into(), bytes: (*bytes).into() })
                .collect(),
        };
        world.send(engine::Event::Party(engine::PartyInput::ForgeRead {
            reply: PREVIEW,
            sign_in: world.signed_in.expect("deployment owner signed in"),
            scope: people::ApplicationScope::Project(HOME),
            query: engine::ForgeRead::WaysBatch(Box::new(batch)),
        }));
        for _ in 0..crate::TICKS {
            if let Some((_, answer)) = world.ways_batches[seen..].iter().find(|(reply, _)| *reply == PREVIEW) {
                return WaysPreview {
                    ways: lines(&answer.ways),
                    faults: answer.faults.iter().map(|fault| String::from_utf8_lossy(fault).into_owned()).collect(),
                    past: answer.past,
                };
            }
            world.tick();
        }
        panic!("the batch was not previewed");
    }
}
