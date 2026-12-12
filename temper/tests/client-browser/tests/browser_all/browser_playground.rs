//! Whiteboard's pair tour in Chromium, its figures and its downloaded log replayed natively
//! (temper/docs/design/client/web/testing.md, 6, item 12; temper/docs/design/playground.md, 9).
use skein_browser::boundary::Key;
use skein_fake_person::{Face, Find, Found, Next, Step as PersonStep, Target};
use skein_fake_person_browser::{BrowserFace, Outcome, Play, Script, Step};
use skein_lib::Time;
use skein_ui::Role;
use skein_ui_web::log;
use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    process::{Child, Command},
};
use temper_client_browser_world::{PLAYGROUND_HEAD, WITHIN, await_stock_ways, dismiss_to_begin, playground_setup};
use temper_playground::{programs, story};

const HOME: &[u8] = b"/whiteboard";
const BRIEF: &[u8] = b"7 landed today, Offline mode is three fifths done, and one question waits for you.";
const ARRIVAL: &[u8] = b"This is the playground";
const BAR: &[u8] = b"Open playground panel: Pair on a change, 1 of 4, Ask for it";
const PANEL: &[u8] = b"Playground";
const PAIR: &[u8] = b"Pair on a change";
const PAIR_REQUEST: &[u8] = b"Snap shapes to a grid while dragging";
const PAIR_OFFER: &[u8] = b"Snap dragged shapes to the grid";
const START_PAIR: &[u8] = b"Start Pair on a change";
const START_MILESTONE: &[u8] = b"Start Run a milestone";
const DOWNLOAD: &[u8] = b"Download the session log";
const PHONE: u32 = 420;

// A script hands back to the same person for reads that need more than a name or role.
struct Walk {
    parts: VecDeque<Part>,
    done: u32,
    until: Option<Time>,
    bar_top: i64,
    memory: String,
    slice: String,
    pair_log: Option<log::Read>,
}

enum Part {
    Script(Box<Script>),
    Read(Readout),
}

#[derive(Clone, Copy, Debug)]
enum Readout {
    BarBox,
    NightBox,
    Memory,
    Slice,
    PairLog,
    FreshLog,
}

impl Readout {
    fn find(self) -> Option<Find> {
        Some(match self {
            Self::BarBox => button(BAR),
            Self::NightBox => button(b"Night mode"),
            Self::Memory => Find::text(b"Memory high water"),
            Self::Slice => Find::text(b"Longest slice"),
            Self::PairLog | Self::FreshLog => return None,
        })
    }

    fn download_index(self) -> usize {
        match self {
            Self::PairLog => 0,
            Self::FreshLog => 1,
            _ => unreachable!("only log reads wait on downloads"),
        }
    }
}

impl Walk {
    fn read(&mut self, face: &mut BrowserFace<'_>, read: Readout) -> bool {
        let Some(find) = read.find() else {
            let Some(download) = face.downloads().get(read.download_index()) else { return false };
            assert_eq!(download.name.as_ref(), b"temper-playground.log");
            let bytes = fs::read(&download.path).expect("completed session log download");
            let log = log::read(&bytes).expect("session log");
            if matches!(read, Readout::PairLog) {
                assert!(matches!(log.end, log::End::At { .. }), "the complete pair fits the log");
                self.pair_log = Some(log);
            } else {
                let pair = self.pair_log.as_ref().expect("pair log kept before Start over");
                assert_ne!((log.start, log.seed), (pair.start, pair.seed), "Start over starts a different worker life");
            }
            return true;
        };
        let found =
            if matches!(read, Readout::BarBox | Readout::NightBox) { face.find_boxed(&find) } else { face.find(&find) };
        let Found::Node(node) = found else { return false };
        let seen = face.seen(node).expect("observed browser node");
        match read {
            Readout::BarBox | Readout::NightBox => {
                let rect = seen.rect.expect("phone control box");
                let right = rect.x + i64::try_from(rect.width).expect("box width");
                assert!(
                    rect.width > 0 && rect.height > 0 && rect.x >= 0 && right <= i64::from(PHONE),
                    "{read:?} at {rect:?}"
                );
                if matches!(read, Readout::BarBox) {
                    self.bar_top = rect.y;
                } else {
                    let bottom = rect.y + i64::try_from(rect.height).expect("box height");
                    assert!(bottom <= self.bar_top, "playground bar and Night mode overlap at {PHONE}px");
                }
            }
            Readout::Memory => self.memory = String::from_utf8_lossy(&seen.name).into_owned(),
            Readout::Slice => self.slice = String::from_utf8_lossy(&seen.name).into_owned(),
            Readout::PairLog | Readout::FreshLog => unreachable!("log reads have no node"),
        }
        true
    }
}

impl Play for Walk {
    fn next(&mut self, face: &mut BrowserFace<'_>, now: Time) -> Next<Box<[u8]>> {
        match self.parts.front_mut() {
            None => return Next::Done,
            Some(Part::Script(script)) => match script.next(face, now) {
                Next::Done => self.done += script.at(),
                Next::Failed { step, why } => return Next::Failed { step: self.done + step, why },
                next => return next,
            },
            Some(Part::Read(read)) => {
                let read = *read;
                let until = *self.until.get_or_insert(now.saturating_add(WITHIN));
                if !self.read(face, read) {
                    return Next::Wait { until: Some(until) };
                }
                self.until = None;
                self.done += 1;
            }
        }
        self.parts.pop_front();
        if self.parts.is_empty() { Next::Done } else { Next::Wait { until: None } }
    }

    fn next_wake(&self, face: &BrowserFace<'_>, now: Time, runnable: bool) -> Option<Time> {
        match self.parts.front()? {
            Part::Script(script) => script.next_wake(face, now, runnable),
            Part::Read(read) => {
                let until = self.until.unwrap_or(now);
                let work = if !runnable {
                    until
                } else if let Some(find) = read.find() {
                    face.look_again_at(&find).unwrap_or(now)
                } else if face.downloads().get(read.download_index()).is_some() {
                    now
                } else {
                    // A completed download wakes the person, or the deadline reports it missing.
                    until
                };
                Some(work.min(until))
            }
        }
    }

    fn check_deadline(&mut self, face: &mut BrowserFace<'_>, now: Time) {
        match self.parts.front_mut() {
            Some(Part::Script(script)) => script.check_deadline(face, now),
            Some(Part::Read(read)) if self.until.is_some_and(|until| now >= until) => {
                face.expire(WITHIN, format!("playground observation did not arrive: {read:?}"));
            }
            _ => {}
        }
    }

    fn at(&self) -> u32 {
        self.done
            + match self.parts.front() {
                Some(Part::Script(script)) => script.at(),
                _ => 0,
            }
    }
}

fn button(name: &[u8]) -> Find {
    Find::exactly_named(Role::Button, name)
}

fn dialog(name: &[u8]) -> Find {
    Find::exactly_named(Role::Dialog, name)
}

fn within(find: Find, role: Role, name: &[u8]) -> Find {
    find.within(Box::new([Target::ExactRole { role, name: name.into() }]))
}

fn chats_link() -> Find {
    within(Find::exactly_named(Role::Link, b"Chats"), Role::Navigation, b"Where")
}

fn chats_page(find: Find) -> Find {
    within(find, Role::Main, b"")
}

fn see(find: Find) -> Step {
    Step::Person(PersonStep::See { find, within: WITHIN })
}

fn gone(find: Find) -> Step {
    Step::Person(PersonStep::Gone { find, within: WITHIN })
}

fn press(find: Find) -> Step {
    Step::Person(PersonStep::Press { find })
}

fn address(path: &[u8]) -> Step {
    Step::Address(path.into())
}

fn script(steps: Vec<Step>) -> Part {
    Part::Script(Box::new(Script::new(steps.into_boxed_slice())))
}

fn arrival() -> Part {
    let loading = || Find::text("Loading the playground…".as_bytes());
    let mut steps = vec![
        see(loading()),
        see(Find::text(b"temper's playground: a scripted model and forge, running in your browser")),
        see(button(b"Try the playground")),
        gone(loading()),
        // Leave the worker at 1× until the restarted service serves the laid Home.
        press(button(b"Try the playground")),
        see(dialog(ARRIVAL)),
        address(HOME),
        Step::Keep {
            selector: b"dialog:modal".as_slice().into(),
            attribute: Some(b"open".as_slice().into()),
            name: b"native playground modal".as_slice().into(),
        },
        Step::Key(Key::Escape),
        gone(dialog(ARRIVAL)),
    ];
    steps.extend(dismiss_to_begin());
    steps.extend([
        // The region's accessible name does not depend on the heading's CSS capitalization.
        see(Find::named(Role::Region, b"Landed, last 24 h")),
        see(Find::named(Role::Link, b"Offline mode")),
        gone(Find::text(BRIEF)),
        gone(button(b"Brief")),
        gone(button(b"Dashboard")),
    ]);
    // The laid forge connects before its home catalogue is available to Send.
    steps.extend(await_stock_ways());
    steps.extend([Step::Back, address(HOME), Step::Viewport { width: PHONE, height: 900 }]);
    script(steps)
}

fn select_pair() -> Part {
    script(vec![
        // Hit-test the compact bar and the sheet's head at phone width.
        press(button(BAR)),
        see(dialog(PANEL)),
        press(within(button(PLAYGROUND_HEAD), Role::Dialog, PANEL)),
        see(dialog(ARRIVAL)),
        press(within(button(START_PAIR), Role::Dialog, ARRIVAL)),
        gone(dialog(ARRIVAL)),
        press(within(button(b"Close playground panel"), Role::Dialog, PANEL)),
        gone(dialog(PANEL)),
        Step::Viewport { width: 1280, height: 800 },
        address(HOME),
        see(within(Find::text(PAIR_REQUEST), Role::Region, PAIR)),
        see(within(button(b"Send it in a new chat"), Role::Region, PAIR)),
        gone(Find::exactly_named(Role::Log, b"Conversation")),
        gone(Find::exactly_named(Role::Region, b"Offers")),
    ])
}

fn pair_landing() -> Vec<Step> {
    let step = |words| within(Find::paragraph_text(words), Role::Region, PAIR);
    let conversation = |find| within(find, Role::Log, b"Conversation");
    let offers = |find| within(find, Role::Region, b"Offers");
    vec![
        press(button("1×".as_bytes())),
        press(within(button(b"Send it in a new chat"), Role::Region, PAIR)),
        see(conversation(Find::text(PAIR_REQUEST))),
        see(step(b"The agent is reading the drag and grid code, to offer a change.")),
        see(offers(Find::text(PAIR_OFFER))),
        press(button("10×".as_bytes())),
        press(within(button(b"Accept the offer"), Role::Region, PAIR)),
        see(step(b"CI runs and a reviewer reads the change. Review asks for corner snapping; the agent fixes it and the checks run again.")),
        see(step(b"Grid snapping is on main: shapes now line up by their corners.")),
        gone(dialog(PAIR)),
        see(conversation(Find::text("CI passed. Landed · merge commit".as_bytes()))),
    ]
}

fn pair_steps() -> Part {
    let mut steps = pair_landing();
    steps.extend([press(chats_link()), see(chats_page(Find::text(PAIR_REQUEST))), press(button(DOWNLOAD))]);
    script(steps)
}

fn start_over() -> Part {
    let new_chat = || Find::exactly_named(Role::Link, b"New chat");
    let mut steps = vec![
        press(within(button(b"Start over"), Role::Complementary, PANEL)),
        see(dialog(ARRIVAL)),
        address(HOME),
        see(within(button(START_PAIR), Role::Dialog, ARRIVAL)),
        see(within(button(START_MILESTONE), Role::Dialog, ARRIVAL)),
        Step::Key(Key::Escape),
        gone(dialog(ARRIVAL)),
        see(within(button(b"Send it in a new chat"), Role::Region, PAIR)),
    ];
    steps.extend(dismiss_to_begin());
    steps.extend([
        see(Find::named(Role::Region, b"Landed, last 24 h")),
        press(button("10×".as_bytes())),
        see(new_chat()),
        press(new_chat()),
        see(chats_link()),
        press(chats_link()),
        see(chats_page(Find::named(Role::Link, b"Add Japanese translations"))),
        address(b"/chats"),
        gone(chats_page(Find::text(PAIR_REQUEST))),
        press(button(DOWNLOAD)),
    ]);
    script(steps)
}

fn set_up_temper() -> Part {
    script(vec![
        press(Find::exactly_named(Role::Link, b"Home")),
        see(button(PLAYGROUND_HEAD)),
        press(button(PLAYGROUND_HEAD)),
        see(dialog(ARRIVAL)),
        press(within(button(b"Exit playground"), Role::Dialog, ARRIVAL)),
        see(Find::exactly_named(Role::Heading { level: 1 }, b"Connect a forge")),
        address(b"/welcome?at=forge"),
        gone(button(PLAYGROUND_HEAD)),
    ])
}

fn start_download_measurement(directory: &Path, compressed: &Path) -> (u64, Option<Child>) {
    let mut files = Vec::new();
    let raw = download_files(directory, &mut files);
    if files.is_empty() {
        return (raw, None);
    }
    // Each file gets its own gzip member. Writing to a file lets gzip run during the walk
    // without waiting for the test to drain a pipe.
    let gzip = Command::new("gzip")
        .args(["--no-name", "--stdout", "--"])
        .args(files)
        .stdout(fs::File::create(compressed).expect("create compressed download measurement"))
        .spawn()
        .expect("gzip is required to measure the compressed download");
    (raw, Some(gzip))
}

fn download_files(directory: &Path, files: &mut Vec<PathBuf>) -> u64 {
    let mut raw = 0;
    for entry in fs::read_dir(directory).expect("bundle directory") {
        let entry = entry.expect("bundle entry");
        if entry.file_type().expect("file type").is_dir() {
            raw += download_files(&entry.path(), files);
        } else {
            raw += entry.metadata().expect("bundle file size").len();
            files.push(entry.path());
        }
    }
    raw
}

// The macOS smoke (temper/docs/design/testing/macos.md, 1).
#[cfg(target_os = "macos")]
#[test]
fn whiteboard_lands_one_change_in_chromium() {
    let bundle =
        PathBuf::from(temper_test_env::value(&temper_test_env::PLAYGROUND).expect("run temper/scripts/browser.sh"))
            .canonicalize()
            .expect("built playground");
    let scratch = skein_scratch::Scratch::new("whiteboard-landing");
    let setup = playground_setup(&bundle, scratch.path().to_path_buf());
    let try_playground = || button(b"Try the playground");
    let send = within(button(b"Send it in a new chat"), Role::Region, PAIR);
    let mut steps = vec![
        Step::Viewport { width: 1280, height: 800 },
        see(try_playground()),
        press(try_playground()),
        see(dialog(ARRIVAL)),
        address(HOME),
        Step::Key(Key::Escape),
        gone(dialog(ARRIVAL)),
        see(Find::exactly_named(Role::Link, b"Offline mode")),
    ];
    steps.extend(await_stock_ways());
    steps.extend([Step::Back, address(HOME), see(send)]);
    steps.extend(pair_landing());
    let mut change = Script::new(steps.into_boxed_slice());
    assert_eq!(temper_client_browser_world::harness(setup).run(&mut [&mut change]), Outcome::Done);
}

#[test]
#[expect(clippy::result_large_err, reason = "the replay wrapper preserves the complete mismatch diagnostic")]
fn whiteboard_walks_the_pair_tour_in_the_built_playground() {
    let out =
        PathBuf::from(temper_test_env::value(&temper_test_env::PLAYGROUND).expect("run temper/scripts/browser.sh"))
            .canonicalize()
            .expect("built playground");
    let scratch = skein_scratch::Scratch::new("browser-playground");
    let downloads = scratch.path().join("downloads");
    fs::create_dir(&downloads).expect("downloads directory");
    let setup = playground_setup(&out, downloads);
    let mut walk = Walk {
        parts: [
            arrival(),
            Part::Read(Readout::BarBox),
            Part::Read(Readout::NightBox),
            select_pair(),
            pair_steps(),
            Part::Read(Readout::Memory),
            Part::Read(Readout::Slice),
            Part::Read(Readout::PairLog),
            start_over(),
            Part::Read(Readout::FreshLog),
            set_up_temper(),
        ]
        .into(),
        done: 0,
        until: None,
        bar_top: 0,
        memory: String::new(),
        slice: String::new(),
        pair_log: None,
    };
    let compressed = scratch.path().join("bundle.gz");
    let (raw, gzip) = start_download_measurement(&out, &compressed);
    // Empty expected trouble means the harness rejects every CSP violation and exception.
    assert_eq!(temper_client_browser_world::harness(setup).run(&mut [&mut walk]), Outcome::Done);
    let read = walk.pair_log.expect("old worker's log kept before Start over");
    let world = temper_playground::world(temper_playground::stories::WHITEBOARD.start(read.seed, read.start));
    let parameters = story::parameters(&world);
    programs::with(parameters, || skein_playground::replay::replay(world, story::reach(), &read, &mut ()))
        .unwrap_or_else(|differs| panic!("{differs:#?}"));

    let memory = walk
        .memory
        .strip_prefix("Memory high water ")
        .expect("memory label")
        .strip_suffix(" MiB")
        .expect("memory unit");
    let (whole, tenth) = memory.split_once('.').expect("tenths of MiB");
    let memory =
        (whole.parse::<u64>().expect("whole MiB") * 10 + tenth.parse::<u64>().expect("tenth MiB")) * 1024 * 1024 / 10;
    let slice =
        walk.slice.strip_prefix("Longest slice ").expect("slice label").strip_suffix(" ms").expect("slice unit");
    let _: f64 = slice.parse().expect("slice milliseconds");
    let gzip = gzip.map_or(0, |mut gzip| {
        assert!(gzip.wait().expect("gzip exit").success(), "gzip failed");
        fs::metadata(&compressed).expect("compressed download measurement").len()
    });
    eprintln!(
        "playground figures: download raw {raw} B gzip {gzip} B; memory high water {memory} B; longest slice {slice} ms"
    );
}
