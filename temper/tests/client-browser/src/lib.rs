//! The browser tier (client/web/testing.md, 3): Chromium against `temper box`, on a scratch deployment whose
//! forge and LLM endpoint are unreached, or the box's first-run demo with its own fakes, serving the
//! bundle scripts/browser.sh builds. Its helpers are jig's
//! `tests/client-browser/src/lib.rs`'s, for temper's binary and bundle.
use skein_fake_person::{Face, Find, Found, Next, Step as PersonStep};
use skein_fake_person_browser::{
    BrowserFace, Play, Script, Setup, Step,
    harness::{Asked, Names, Output, Printed, ServerAction},
};
use skein_lib::Time;
use skein_ui::{Act, Role};
use std::{
    collections::VecDeque,
    ffi::OsString,
    fs,
    net::TcpListener,
    path::{Path, PathBuf},
};
mod authorize;
mod configuration;

#[doc(hidden)]
pub mod testing {
    pub use crate::configuration::{ENDPOINT, PROVIDER, UNREACHED, flags, install};

    /// Write the same deployment the browser stories start from.
    pub fn write(directory: &std::path::Path, bundle: &std::path::Path) {
        let _fixture = crate::configuration::write(directory, bundle);
    }
}
mod forgery;
mod github;
pub mod handed_previews;
mod history;
mod issuer;
pub mod output_job;
mod public;
pub mod reading;
mod scripted;
mod story;
pub use history::{page_opens, reader_opens};
pub use story::Stories;

/// How long a story waits for what a page shows.
pub const WITHIN: skein_lib::Duration = skein_lib::Duration::from_secs(10);
/// How long a story watches for what a page must not show.
pub const ABSENT: skein_lib::Duration = skein_lib::Duration::from_secs(1);
/// The project made by browser stories that do not use the playground.
pub const PROJECT_NAME: &str = "project-1";
/// The first chat's link on the Chats page.
pub const FIRST_CHAT: &[u8] = b"T1";
/// Its address.
pub const FIRST_CHAT_ADDRESS: &[u8] = b"/chats/1";

const PAGE_QUERY: &[u8] = b"internal-loopback-navigation=1&internal-small-window=1";

/// The page's addresses (client/web/testing.md, 3), excluding the service's
/// GitHub routes and their closed queries (client/forge/served.md, 1).
fn is_page(address: &[u8]) -> bool {
    let address = address.split(|byte| *byte == b'?' || *byte == b'#').next().expect("address before query");
    let path = if let Some(scheme) = skein_lib::bytes::find(address, b"://") {
        let authority = &address[scheme + 3..];
        authority.iter().position(|byte| *byte == b'/').map_or(b"".as_slice(), |at| &authority[at..])
    } else {
        address
    };
    let Some(forge) = path.strip_prefix(b"/forges/") else { return true };
    let digits = forge.iter().take_while(|byte| byte.is_ascii_digit()).count();
    digits == 0 || !matches!(&forge[digits..], b"/github/manifest" | b"/github/redirect" | b"/github/setup")
}

/// A fresh load, adding the tier's settings only to the page (client/web/testing.md, 3).
#[must_use]
pub fn page_address(address: &[u8]) -> Box<[u8]> {
    skein_fake_person_browser::harness::page_with_query(address, PAGE_QUERY, is_page)
}

/// The tier's printed and command-opened pages carry the same settings as explicit loads.
#[must_use]
pub fn harness(setup: Setup<'_>) -> skein_fake_person_browser::Harness {
    skein_fake_person_browser::Harness::new(setup).page_query(PAGE_QUERY).page_addresses(is_page)
}

/// The `temper-box` binary built for the browser tier.
#[must_use]
pub fn temper() -> PathBuf {
    binary("temper-box")
}

/// The static host built for the browser tier (temper/docs/design/testing/tools.md, 5).
#[must_use]
pub fn playground_serve() -> PathBuf {
    binary("temper-playground-serve")
}

/// The static playground server's command and its browser downloads directory.
#[must_use]
pub fn playground_setup(bundle: &Path, downloads: PathBuf) -> Setup<'static> {
    let program = playground_serve();
    let wrapper = if cfg!(target_os = "linux") { temper() } else { program.clone() };
    server_setup(wrapper, chromium(), Server::Playground { program, bundle: bundle.into(), downloads })
}

enum Server {
    Box(Vec<OsString>),
    Playground { program: PathBuf, bundle: PathBuf, downloads: PathBuf },
}

/// Both starts use the server's original pipes and process identity
/// (`temper/docs/design/testing/fixture-lifetime.md`, 1 and 2).
fn server_setup(wrapper: PathBuf, chromium: PathBuf, server: Server) -> Setup<'static> {
    let (mut server, mut args, mut restart, downloads, signal) = match server {
        Server::Box(args) => (wrapper.clone(), args.clone(), args, None, "terminate"),
        Server::Playground { program, bundle, downloads } => {
            (program, vec![bundle.into_os_string()], vec![], Some(downloads), "kill")
        }
    };
    if cfg!(target_os = "linux") {
        let prefix = vec![
            "internal".into(),
            "forge-child".into(),
            "--parent".into(),
            skein_shell::process_id().to_string().into(),
            "--signal".into(),
            signal.into(),
            "--".into(),
            server.into_os_string(),
        ];
        let mut start = prefix.clone();
        start.append(&mut args);
        let mut again = prefix;
        again.append(&mut restart);
        server = wrapper;
        args = start;
        restart = again;
    }
    Setup {
        server,
        args,
        restart,
        printed: Printed {
            sent: skein_fake_person_browser::harness::Sent::Page,
            prefix: b"http://127.0.0.1:",
            on: Output::Stdout,
            names: Names::Url,
        },
        chromium,
        downloads,
        expected: vec![],
        origins: vec![],
    }
}

fn binary(name: &str) -> PathBuf {
    skein_scratch::paths::built(name, name)
}
#[must_use]
pub fn chromium() -> PathBuf {
    if let Some(path) = temper_test_env::value(&temper_test_env::SKEIN_TEST_CHROMIUM) {
        let path = PathBuf::from(path);
        assert!(path.is_file(), "SKEIN_TEST_CHROMIUM must name a file");
        return path.canonicalize().expect("configured Chromium");
    }
    for directory in std::env::split_paths(&temper_test_env::value(&temper_shell::environment::PATH).expect("PATH")) {
        let path = directory.join("chromium");
        if path.is_file() {
            return path.canonicalize().expect("Chromium on PATH");
        }
    }
    panic!("Chromium is required: set SKEIN_TEST_CHROMIUM or put chromium on PATH");
}
/// The bundle scripts/browser.sh builds, named by `TEMPER_TEST_BUNDLE`.
#[must_use]
pub fn bundle() -> PathBuf {
    let path = PathBuf::from(
        temper_test_env::value(&temper_test_env::BUNDLE)
            .expect("run scripts/browser.sh to build the bundle and set TEMPER_TEST_BUNDLE"),
    );
    let path = if path.is_absolute() { path } else { skein_scratch::paths::tree().join(path) };
    assert!(
        path.join("index.html").is_file(),
        "build the bundle with scripts/bundle.sh {}: it holds no index.html",
        path.display()
    );
    path.canonicalize().expect("absolute bundle")
}
/// The heading of the first chat a story starts: its number and its first line, `title`.
#[must_use]
pub fn first_chat(title: &[u8]) -> Find {
    Find::exactly_named(Role::Heading { level: 1 }, &[b"T1 \xc2\xb7 ".as_slice(), title].concat())
}
/// Open the rail's New change link (temper/docs/design/client/view-navigation.md, 1).
#[must_use]
pub fn start_change() -> [Step; 2] {
    let find = Find::exactly_named(Role::Link, b"New change");
    [Step::Person(PersonStep::See { find: find.clone(), within: WITHIN }), Step::Person(PersonStep::Press { find })]
}
/// Choose the playground at the printed link's welcome and await its ready project.
#[must_use]
pub fn playground_ready() -> Vec<Step> {
    playground_button(b"Try the playground")
}
/// Choose the playground from Forge, then let ctl seed the histories before
/// any page starts watching them (temper/docs/design/client/web/testing.md, 3).
#[must_use]
pub fn scripted_playground_ready() -> Vec<Step> {
    let mut steps = playground_button(b"Try the playground instead");
    steps.push(park_page());
    steps
}

/// The bundle's plain text, on the same origin but with no page or watches.
#[must_use]
pub fn park_page() -> Step {
    Step::Person(PersonStep::Go { address: b"/robots.txt".as_slice().into() })
}
fn playground_button(button: &[u8]) -> Vec<Step> {
    let see = |find| Step::Person(PersonStep::See { find, within: WITHIN });
    let button = Find::exactly_named(Role::Button, button);
    let mut steps = vec![see(button.clone()), Step::Person(PersonStep::Press { find: button })];
    steps.extend(dismiss_playground_guide());
    // The running panel and arrival guide mark readiness (temper/docs/design/client/pages/welcome.md, 2).
    steps.extend([
        see(Find::exactly_named(Role::Complementary, b"Playground")),
        Step::Person(PersonStep::Gone { find: Find::exactly_named(Role::Status, b"Starting"), within: WITHIN }),
        see(Find::exactly_named(Role::Button, PLAYGROUND_HEAD).within(Box::new([
            skein_fake_person::Target::ExactRole { role: Role::Complementary, name: b"Playground".as_slice().into() },
        ]))),
        see(live()),
        connected(),
    ]);
    steps
}

const PLAYGROUND_GUIDE: &[u8] = b"This is the playground";

/// The desktop playground panel button that opens the guide.
pub const PLAYGROUND_HEAD: &[u8] = b"Playground: scripted model, in-memory forge. About the playground";

/// The arrival dialog opens in each fresh client in the running playground
/// (temper/docs/design/client/pages/welcome.md, 2).
#[must_use]
pub fn dismiss_playground_guide() -> [Step; 3] {
    let close = Find::exactly_named(Role::Button, b"Close playground guide")
        .within(Box::new([skein_fake_person::Target::ExactRole { role: Role::Dialog, name: PLAYGROUND_GUIDE.into() }]));
    playground_guide_through(Step::Person(PersonStep::Press { find: close }))
}

/// The same native dialog dismissed from the keyboard, without locating its close control.
#[must_use]
pub fn escape_playground_guide() -> [Step; 3] {
    playground_guide_through(Step::Key(skein_browser::boundary::Key::Escape))
}

fn playground_guide_through(dismiss: Step) -> [Step; 3] {
    let dialog = Find::exactly_named(Role::Dialog, PLAYGROUND_GUIDE);
    [
        Step::Person(PersonStep::See { find: dialog.clone(), within: WITHIN }),
        dismiss,
        Step::Person(PersonStep::Gone { find: dialog, within: ABSENT }),
    ]
}

/// Leave Home's optional "To begin" card so the Dashboard and full rail are available
/// (temper/docs/design/client/pages/home-to-begin.md, 1).
#[must_use]
pub fn dismiss_to_begin() -> [Step; 2] {
    use skein_fake_person::{Find, Target};
    let skip = Find::exactly_named(Role::Button, b"Skip")
        .within(Box::new([Target::ExactRole { role: Role::Region, name: b"To begin".as_slice().into() }]));
    [
        Step::Person(PersonStep::See { find: skip.clone(), within: WITHIN }),
        Step::Person(PersonStep::Press { find: skip }),
    ]
}

/// Read the project's settled stock catalogue before starting named work or a copy chat
/// (temper/docs/design/client/pages/settings-workflow.md, 1).
#[must_use]
pub fn await_stock_ways() -> [Step; 3] {
    use skein_fake_person::Find;
    let ways = Find::exactly_named(Role::Link, b"How work runs");
    [
        Step::Person(PersonStep::See { find: ways.clone(), within: WITHIN }),
        Step::Person(PersonStep::Press { find: ways }),
        Step::Person(PersonStep::See { find: Find::text(b"that come with temper"), within: WITHIN }),
    ]
}

/// Browser scripts separated by checks for a history arrival's guide
/// (temper/docs/design/client/pages/welcome.md, 2).
#[derive(Default)]
pub struct PlaygroundHistory {
    parts: VecDeque<HistoryPart>,
    done: u32,
}

enum HistoryPart {
    Run(Box<Script>),
    Guide(HistoryGuide),
}

struct HistoryGuide {
    after: &'static str,
    until: Option<Time>,
    retry: Option<Time>,
    look: GuideLook,
}

#[derive(Clone, Copy)]
enum GuideLook {
    Dialog,
    Owner,
    Panel,
}

enum Arrival {
    GuideOpen,
    GuideClosed,
}

impl HistoryGuide {
    fn observe(&mut self, face: &mut BrowserFace<'_>, now: Time) -> Option<Arrival> {
        self.until.get_or_insert(now.saturating_add(WITHIN));
        if self.retry.is_some_and(|at| now < at) {
            return None;
        }
        self.retry = None;
        let find = match self.look {
            GuideLook::Dialog => Find::exactly_named(Role::Dialog, PLAYGROUND_GUIDE),
            // Look for the signed-in rail, then for the running playground's
            // accessible, enabled panel head. On these private project pages a fresh
            // client's member and running-playground facts open its guide in
            // the same domain step, before painting the panel. A modal guide
            // makes the rail and panel unavailable to accessibility queries.
            GuideLook::Owner => live(),
            GuideLook::Panel => Find::exactly_named(Role::Button, PLAYGROUND_HEAD),
        };
        match (self.look, face.find(&find)) {
            (_, Found::Pending) => {}
            (GuideLook::Dialog, Found::Node(_)) => return Some(Arrival::GuideOpen),
            (GuideLook::Dialog, Found::Absent) => self.look = GuideLook::Owner,
            (GuideLook::Owner, Found::Node(_)) => self.look = GuideLook::Panel,
            (GuideLook::Panel, Found::Node(node)) if face.allows(node, &Act::Press) => {
                return Some(Arrival::GuideClosed);
            }
            (GuideLook::Owner, Found::Absent) | (GuideLook::Panel, Found::Absent | Found::Node(_)) => {
                self.retry = face.look_again_at(&find);
                self.look = GuideLook::Dialog;
            }
        }
        None
    }
}

impl PlaygroundHistory {
    /// Append ordinary steps without changing their order or assertions.
    pub fn steps(&mut self, steps: impl IntoIterator<Item = Step>) {
        self.parts.push_back(HistoryPart::Run(Box::new(Script::new(steps.into_iter().collect()))));
    }

    /// Check a history landing that can either restore the same client or load a new one.
    pub fn after_history(&mut self, after: &'static str) {
        self.parts.push_back(HistoryPart::Guide(HistoryGuide {
            after,
            until: None,
            retry: None,
            look: GuideLook::Dialog,
        }));
    }

    fn script(&mut self) -> Option<&mut Script> {
        match self.parts.front_mut()? {
            HistoryPart::Run(script) => Some(script),
            HistoryPart::Guide(_) => None,
        }
    }
}

impl Play for PlaygroundHistory {
    fn next(&mut self, face: &mut BrowserFace<'_>, now: Time) -> Next<Box<[u8]>> {
        let Some(part) = self.parts.front_mut() else { return Next::Done };
        let dismiss = match part {
            HistoryPart::Run(script) => match script.next(face, now) {
                Next::Done => {
                    self.done += script.at();
                    false
                }
                Next::Failed { step, why } => return Next::Failed { step: self.done + step, why },
                next => return next,
            },
            HistoryPart::Guide(guide) => {
                let Some(arrival) = guide.observe(face, now) else { return Next::Wait { until: None } };
                let (branch, dismiss) = match arrival {
                    Arrival::GuideOpen => ("guide open; dismissing", true),
                    Arrival::GuideClosed => ("settled with guide closed; no dismissal", false),
                };
                eprintln!("history step {} after {}: {branch}", self.done, guide.after);
                self.done += 1;
                dismiss
            }
        };
        self.parts.pop_front();
        if dismiss {
            self.parts.push_front(HistoryPart::Run(Box::new(Script::new(Box::new(dismiss_playground_guide())))));
        }
        if self.parts.is_empty() { Next::Done } else { Next::Wait { until: None } }
    }

    fn next_wake(&self, face: &BrowserFace<'_>, now: Time, runnable: bool) -> Option<Time> {
        match self.parts.front()? {
            HistoryPart::Run(script) => script.next_wake(face, now, runnable),
            HistoryPart::Guide(guide) => {
                let due = runnable.then(|| guide.retry.unwrap_or(now));
                guide.until.into_iter().chain(due).min()
            }
        }
    }

    fn check_deadline(&mut self, face: &mut BrowserFace<'_>, now: Time) {
        match self.parts.front_mut() {
            Some(HistoryPart::Run(script)) => script.check_deadline(face, now),
            Some(HistoryPart::Guide(guide)) if guide.until.is_some_and(|until| now >= until) => {
                face.expire(
                    WITHIN,
                    format!("after {}: neither the playground guide nor the ready tag appeared", guide.after),
                );
            }
            Some(HistoryPart::Guide(_)) | None => {}
        }
    }

    fn at(&self) -> u32 {
        self.done
            + match self.parts.front() {
                Some(HistoryPart::Run(script)) => script.at(),
                Some(HistoryPart::Guide(_)) | None => 0,
            }
    }

    fn expected(&self) -> Vec<Box<[u8]>> {
        self.parts
            .iter()
            .flat_map(|part| match part {
                HistoryPart::Run(script) => script.expected(),
                HistoryPart::Guide(_) => Vec::new(),
            })
            .collect()
    }

    fn request(&mut self) -> Option<Asked> {
        self.script()?.request()
    }

    fn answered(&mut self, status: u16) {
        self.script().expect("a request was made by the active script").answered(status);
    }

    fn server_action(&mut self) -> Option<ServerAction> {
        self.script()?.server_action()
    }
}

/// From the ready playground, start a chat with `words` and accept the CSV offer, if requested.
#[must_use]
pub fn playground_chat(words: &[u8]) -> Vec<Step> {
    let see = |find| Step::Person(PersonStep::See { find, within: WITHIN });
    let composer = || Find::exactly_named(Role::TextArea, b"What do you want done?");
    // With no chat that started work, Work has no Chats filter.
    let mut steps = vec![
        Step::Person(PersonStep::Go { address: crate::page_address(b"/chats".as_slice()) }),
        see(Find::named(Role::Heading { level: 1 }, b"Talk to an agent")),
    ];
    steps.extend(start_change());
    steps.extend([
        see(Find::exactly_named(Role::Heading { level: 1 }, b"New chat")),
        see(composer()),
        Step::Focused(composer()),
        Step::Address(b"/chats/new".as_slice().into()),
        Step::Type { find: composer(), words: words.into() },
        Step::Key(skein_browser::boundary::Key::Enter),
        see(first_chat(words)),
    ]);
    if words == b"Add CSV export to widget" {
        use skein_fake_person::Target;
        let offers = || Box::new([Target::Role { role: Role::Region, name: b"Offers".as_slice().into() }]);
        let accept = Find::exactly_named(Role::Button, b"Accept").within(offers());
        steps.extend([
            see(Find::text("Change · Export widget's table as CSV".as_bytes()).within(offers())),
            see(accept.clone()),
            Step::Person(PersonStep::Press { find: accept }),
            see(Find::exactly_named(Role::Status, b"Landed")),
        ]);
    }
    steps
}
fn live() -> Find {
    Find::exactly_named(Role::Button, b"Owner")
}
/// Read the positive Live DOM marker, which the project rail hides from accessibility
/// (temper/docs/design/client/view-navigation.md, 1), after the page's readiness observation.
#[must_use]
pub fn connected() -> Step {
    Step::Keep {
        selector: b"[data-region='temper-link'] > [role='status'].temper-live".as_slice().into(),
        attribute: Some(b"class".as_slice().into()),
        name: b"live-link".as_slice().into(),
    }
}

/// A scratch deployment for one story's `temper box`.
pub struct Tier {
    scratch: skein_scratch::Scratch,
    forged: Box<[u8]>,
}
impl Tier {
    #[must_use]
    pub fn new(name: &str) -> Self {
        let scratch = skein_scratch::Scratch::new(name);
        configuration::write(scratch.path(), &bundle());
        Self { scratch, forged: forgery::request() }
    }
    /// Give the deployment a usable model without a credential or a reachable LLM peer.
    #[must_use]
    pub fn with_model(self) -> Self {
        let mut value = configuration::configuration(self.scratch.path());
        value["world_providers"] = temper_agent_fixtures::providers::read(self.scratch.path());
        // As in jig's browser deployment, a provider offering no credential source gets a
        // deployment-held None account at startup: the view's demo_accounts fixture has this shape.
        temper_agent_fixtures::providers::input(&mut value)["providers"][0]["sources"] = serde_json::json!({});
        configuration::persist(self.scratch.path(), &value);
        self
    }
    /// Offer the stock models and their efforts to the composer, with matching worker bounds.
    #[must_use]
    pub fn with_model_picker(self) -> Self {
        self
    }
    /// The first-run demo, with the box's own fake LLM and forge, started when the playground is chosen.
    #[must_use]
    pub fn demo(name: &str) -> Self {
        let scratch = skein_scratch::Scratch::new(name);
        configuration::demo(scratch.path(), &temper(), &bundle());
        Self { scratch, forged: forgery::request() }
    }
    /// The demo with reading's replies on a private bundle, with the position story's
    /// anchoring switch and the long story's compact footer at its shorter height.
    #[must_use]
    pub fn reading(name: &str) -> Self {
        let tier = Self::demo(name);
        let private_bundle = tier.scratch.path().join("bundle");
        copy_bundle(&bundle(), &private_bundle);
        let digest = fs::read_dir(&private_bundle)
            .expect("bundle entries")
            .map(|entry| entry.expect("bundle entry"))
            .find(|entry| entry.file_type().expect("bundle entry type").is_dir())
            .expect("digest directory");
        let path = digest.path().join("temper.css");
        let mut css = fs::read(&path).expect("bundle stylesheet");
        css.extend_from_slice(
            b"\n@media (height: 801px) { #app > .temper-session .temper-thread > [role=log] { overflow-anchor: none !important; margin-top: 7px !important; } }\n",
        );
        // Leave room on both sides of the read margins at the shorter height.
        // Use whole-pixel line heights there so the box of the same paragraph
        // height is not rounded differently in the two windows.
        css.extend_from_slice(
            format!(
                "\n@media (height: {}px) {{\n\
                 #app > .temper-session .temper-session-foot {{ padding-block: 0; }}\n\
                 #app > .temper-session .temper-by-agent > .temper-says p {{ line-height: 24px; }}\n\
                 #app > .temper-session > .temper-session-top {{ padding-block: 6px; }}\n}}\n",
                reading::LATER_HEIGHT
            )
            .as_bytes(),
        );
        let mut compressed = vec![0; skein_deflate::gzip::bound(css.len()).expect("stylesheet gzip bound")];
        let length = skein_deflate::gzip::encode(&css, &mut compressed).expect("compressed private stylesheet");
        compressed.truncate(length);
        fs::write(path.with_extension("css.gz"), compressed).expect("private compressed stylesheet");
        fs::write(path, css).expect("private stylesheet");
        let mut file = configuration::read_init(tier.scratch.path()).file;
        file.internal.bundle = Some(private_bundle);
        configuration::private(
            &tier.scratch.path().join(temper_config_shell::FILE),
            &temper_config_shell::render(&file, temper_config_shell::Shape::Standalone),
        );
        tier.with_reading_scripts()
    }
    /// The reading scripts and small pages, with the shipped Tasks stylesheet.
    #[must_use]
    pub fn tasks_transcript(name: &str) -> Self {
        Self::demo(name).with_reading_scripts()
    }

    /// Script the world's standalone model for the reading stories.
    #[must_use]
    fn with_reading_scripts(self) -> Self {
        // Four raw rows page one parked copy-chat exchange: the person's words,
        // run beginning, reply and run end. The earlier position reply stays
        // out of the opening read even though it fits in the retained window.
        scripted::limits(self.scratch.path(), &[("documents.rows", 4)]);
        scripted::write(self.scratch.path(), &reading::configure());
        self
    }
    /// The box's demo and a standalone model with one request's scripted turns replaced.
    #[must_use]
    pub fn demo_cued(name: &str, cue: &str, turns: serde_json::Value) -> Self {
        let tier = Self::demo(name);
        configuration::demo_cued(tier.scratch.path(), cue, turns);
        tier
    }
    /// Account offers with a static public key set, served by the same scratch server before Visit.
    #[must_use]
    pub fn accounts(name: &str) -> Self {
        let tier = Self::reserved(name);
        let mut value = configuration::configuration(tier.scratch.path());
        let private_bundle = tier.scratch.path().join("bundle");
        copy_bundle(&bundle(), &private_bundle);
        let digest = fs::read_dir(&private_bundle)
            .expect("bundle entries")
            .map(|entry| entry.expect("bundle entry"))
            .find(|entry| entry.file_type().expect("bundle entry type").is_dir())
            .expect("digest directory");
        // Public, synthetic 2048-bit RSA modulus; no callback or signature is exercised here.
        let keys = serde_json::json!({"keys":[{"kty":"RSA","n":format!("g{}", "A".repeat(341)),"e":"AQAB"}]});
        fs::write(digest.path().join("issuer.webmanifest"), serde_json::to_vec(&keys).expect("key set"))
            .expect("static issuer key set");
        let socket = value["application"]["clients"]["listener"]["socket"].as_str().expect("reserved socket");
        let keys =
            format!("http://{socket}/bundle/{}/issuer.webmanifest", digest.file_name().to_str().expect("digest"));
        value["application"]["clients"]["bundle"] = serde_json::json!(private_bundle);
        value.jig_over("accounts.sign_in_deadline_ms", 2000);
        let mut sign_in = account_registration("http://127.0.0.1:9");
        sign_in["keys"] = keys.into();
        account_provider(&mut value, &sign_in);
        configuration::persist(tier.scratch.path(), &value);
        tier
    }
    /// A real loopback issuer for the tab's complete sign-in round trip.
    #[must_use]
    pub fn accounts_sign_in(name: &str) -> (Self, skein_fake_peers::oauth::Peer) {
        use std::os::fd::{AsRawFd, IntoRawFd};
        let tier = Self::reserved(name);
        let listener = TcpListener::bind("127.0.0.1:0").expect("reserve issuer port");
        let address = listener.local_addr().expect("issuer address");
        let origin = format!("http://{address}");
        let mut value = configuration::configuration(tier.scratch.path());
        let sign_in = account_registration(&origin);
        account_provider(&mut value, &sign_in);
        welcome_provider(&mut value, &sign_in);
        configuration::persist(tier.scratch.path(), &value);
        let mut peer = issuer::peer(address, &sign_in);
        peer.adopt_listener(skein_io::kernel::Fd::new(listener.as_raw_fd()), address).expect("held issuer listener");
        let _ = listener.into_raw_fd();
        (tier, peer)
    }
    /// A GitHub forge on the browser harness's loop, with a fixed clients' listener.
    #[must_use]
    pub fn github(name: &str) -> (Self, skein_fake_peers::forge::Peer) {
        Self::github_repositories(name, 1, 1)
    }
    /// A fake GitHub with enough repositories to read on by scrolling the sheet.
    #[must_use]
    pub fn github_repositories(name: &str, repositories: u32, page: u32) -> (Self, skein_fake_peers::forge::Peer) {
        use std::os::fd::{AsRawFd, IntoRawFd};
        let tier = Self::reserved(name);
        let listener = TcpListener::bind("127.0.0.1:0").expect("reserve GitHub port");
        let address = listener.local_addr().expect("GitHub address");
        let mut value = configuration::configuration(tier.scratch.path());
        value["application"]["test"]["github"] = serde_json::json!({
            "api":{"socket":address.to_string()}, "transport":"plaintext",
            "remote":format!("http://{address}"), "web":format!("http://{address}")
        });
        github::project_creation(&mut value, address);
        value.temper_over("picker.page", page);
        // repo-NN is longer than the single-repository fixture's app.
        value.jig_over("people.amendment_bytes", 2048);
        configuration::persist(tier.scratch.path(), &value);
        let mut peer = github::peer_repositories(address, repositories, page);
        peer.adopt_listener(skein_io::kernel::Fd::new(listener.as_raw_fd()), address).expect("held GitHub listener");
        let _ = listener.into_raw_fd();
        (tier, peer)
    }
    /// Sign in ctl with the held server link, then open its printed manifest link in the tab.
    #[must_use]
    pub fn github_connect(&self) -> Vec<Step> {
        use skein_fake_person_browser::{Command, Opens, Stdin};
        let command = |words: &[&str], stdin, opens| {
            let mut args = vec!["ctl".into(), self.scratch.path().join("client").into_os_string()];
            args.extend(words.iter().map(std::ffi::OsString::from));
            Step::Run(Command { program: temper(), args, env: vec![], stdin, opens, within: WITHIN })
        };
        let mut steps =
            vec![command(&["sign-in", "-"], Stdin::Printed, None), Step::Exited { code: 0, within: WITHIN }];
        steps.extend(self.project_calls());
        steps.extend([
            command(
                &["forge", "connect", "github", "--key", "github-connect"],
                Stdin::Closed,
                Some(Opens {
                    prefix: b"http://127.0.0.1:".as_slice().into(),
                    on: Output::Stdout,
                    keep: b"manifest-link".as_slice().into(),
                }),
            ),
            Step::Exited { code: 0, within: WITHIN },
        ]);
        steps
    }
    /// A tier whose server listens at a loopback port reserved beforehand, so that a restart opens the same
    /// address and a page reconnects to it. Jig's tier has the same hook.
    #[must_use]
    pub fn reserved(name: &str) -> Self {
        let tier = Self::new(name);
        let address = temper_fixtures::ports::addresses::<1>(&[])[0];
        let mut value = configuration::configuration(tier.scratch.path());
        value["application"]["clients"]["listener"]["socket"] = serde_json::json!(address.to_string());
        configuration::persist(tier.scratch.path(), &value);
        tier
    }
    /// The serve step after the playground's planned restart (temper/docs/design/protocol/setup/box-supervision.md, 1).
    #[must_use]
    pub fn restarted_box_serve(&self) -> Vec<std::ffi::OsString> {
        let mut args = vec!["internal".into(), "serve".into()];
        args.extend(configuration::flags(self.scratch.path()));
        args.extend(["--box".into(), "--no-first-link".into()]);
        args
    }
    /// The box's arguments after exec, also used to identify it in the process tree.
    #[must_use]
    pub fn box_arguments(&self) -> Vec<OsString> {
        configuration::flags(self.scratch.path())
    }
    #[must_use]
    pub fn setup(&self) -> Setup<'_> {
        self.box_setup(temper())
    }

    /// Hold the sign-in link for ctl and run the box's explicit Widget fixture.
    #[must_use]
    pub fn held_widget_setup(&self) -> Setup<'_> {
        let program = skein_scratch::paths::built("temper-box-widget", "temper-box-widget");
        let mut setup = self.box_setup(program);
        setup.printed.sent = skein_fake_person_browser::harness::Sent::Command;
        setup
    }

    fn box_setup(&self, program: PathBuf) -> Setup<'_> {
        let _sitting = configuration::install(self.scratch.path());
        // The box supplies serve's pipe and --box at every start, including its welcome default
        // (temper/docs/design/protocol/configuration/settings-kinds.md, 1, kind 20).
        server_setup(program, chromium(), Server::Box(self.box_arguments()))
    }
    /// Owner observes the signed-in document; `connected` checks Live even when hidden.
    /// Offline and signed-out states remain visible.
    #[must_use]
    pub fn states(&self) -> jig_client_fake_person_browser::States {
        jig_client_fake_person_browser::States {
            live: live(),
            offline: Find::exactly_named(Role::Status, b"Offline"),
            signed_out: Find::text(b"To sign in, open a sign-in link temper printed."),
        }
    }
    /// A forged chat would show its words on the chats page if accepted.
    #[must_use]
    pub fn target(&self) -> jig_client_fake_person_browser::Target<'_> {
        jig_client_fake_person_browser::Target {
            prefix: b"/jig",
            page: b"/chats",
            request: &self.forged,
            done: Find::text(b"Forged"),
        }
    }
}

/// Public registration shared by the browser's account fixtures.
fn account_registration(origin: &str) -> serde_json::Value {
    serde_json::json!({
        "issuer":origin, "client":"temper-test", "scopes":["openid","chat"],
        "authorization":format!("{origin}/authorize"), "token":format!("{origin}/token"),
        "revocation":format!("{origin}/revoke"), "keys":format!("{origin}/keys"),
        "transport":"plaintext", "must_grant":["chat"], "redirect_path":"callback"
    })
}

/// The two account stories share their provider and room for its driver.
fn account_provider(value: &mut temper_playground::documents::Configuration, sign_in: &serde_json::Value) {
    // One git operation leaves the small profile's sockets room for the accounts driver.
    value.temper_over("git_component.operations", 1);
    value.temper_over("checkout.workspaces", 1);
    let mut endpoint = temper_agent_fixtures::providers::input(value)["endpoints"][0].clone();
    endpoint["provider"] = "openai".into();
    endpoint["name"] = "openai".into();
    endpoint["number"] = configuration::ENDPOINT.into();
    endpoint["address"] = serde_json::json!({"socket":configuration::UNREACHED});
    endpoint["transport"] = "plaintext".into();
    for key in ["server_name", "trust"] {
        endpoint.as_object_mut().expect("endpoint").remove(key);
    }
    temper_agent_fixtures::providers::input(value)["endpoints"] = serde_json::json!([endpoint]);
    temper_agent_fixtures::providers::input(value)["providers"] = serde_json::json!([{
        "name":"openai", "number":configuration::PROVIDER, "signed_in_plan":false, "endpoint":"openai",
        "sources":{"keys":true,"sign_in":sign_in}
    }]);
}

/// The welcome's own provider on the same issuer, whose one subject would renew on the first
/// provider (temper/docs/design/client/web/testing.md, 2). Its models are bound in the setup sitting.
fn welcome_provider(value: &mut serde_json::Value, sign_in: &serde_json::Value) {
    let mut endpoint = temper_agent_fixtures::providers::input(value)["endpoints"][0].clone();
    endpoint["name"] = "anthropic".into();
    endpoint["number"] = configuration::WELCOME_ENDPOINT.into();
    endpoint["provider"] = "anthropic".into();
    temper_agent_fixtures::providers::input(value)["endpoints"].as_array_mut().expect("endpoints").push(endpoint);
    temper_agent_fixtures::providers::input(value)["providers"].as_array_mut().expect("providers").push(
        serde_json::json!({
            "name":"anthropic", "number":configuration::WELCOME_PROVIDER, "signed_in_plan":false, "endpoint":"anthropic",
            "sources":{"keys":true,"sign_in":sign_in}
        }),
    );
}

/// Keep the built bundle immutable while giving this one-serve story its static issuer document.
fn copy_bundle(from: &Path, to: &Path) {
    fs::create_dir(to).expect("private bundle directory");
    for entry in fs::read_dir(from).expect("built bundle") {
        let entry = entry.expect("bundle entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("bundle entry type").is_dir() {
            copy_bundle(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).expect("copy bundle file");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::configuration::{UNREACHED, typed_documents as documents};
    use std::{fs, path::Path};

    #[test]
    fn browser_servers_start_and_restart_with_their_parent_signal() {
        let parent = std::process::id().to_string();
        let box_program = "/build/bin/temper-box";
        let playground = "/build/bin/temper-playground-serve";
        let cases = [
            (
                super::Server::Box(vec!["--config".into(), "/scratch/config".into()]),
                box_program,
                "terminate",
                vec!["--config", "/scratch/config"],
                vec!["--config", "/scratch/config"],
            ),
            (
                super::Server::Playground {
                    program: playground.into(),
                    bundle: "/build/playground".into(),
                    downloads: "/scratch/downloads".into(),
                },
                playground,
                "kill",
                vec!["/build/playground"],
                vec![],
            ),
        ];
        for (server, program, signal, start, restart) in cases {
            let setup = super::server_setup(box_program.into(), "/chromium".into(), server);
            let (launcher, prefix) = if cfg!(target_os = "linux") {
                (box_program, vec!["internal", "forge-child", "--parent", &parent, "--signal", signal, "--", program])
            } else {
                (program, vec![])
            };
            assert_eq!(setup.server, Path::new(launcher));
            assert_eq!(setup.args, [prefix.as_slice(), &start].concat());
            assert_eq!(setup.restart, [prefix.as_slice(), &restart].concat());
        }
    }

    #[test]
    fn a_model_without_credentials_keeps_the_world_provider_for_every_start() {
        let scratch = skein_scratch::Scratch::new("browser-model-provider");
        super::configuration::write(scratch.path(), &scratch.path().join("bundle"));
        let tier = super::Tier { scratch, forged: Box::new([]) }.with_model();
        let wanted = temper_agent_fixtures::providers::read(tier.scratch.path());
        assert_eq!(wanted["endpoints"][0]["address"]["socket"], UNREACHED);
        assert_eq!(wanted["providers"][0]["sources"], serde_json::json!({}));
        let settings: serde_json::Value =
            serde_json::from_slice(&fs::read(tier.scratch.path().join("browser-agents.json")).expect("ctl settings"))
                .expect("settings JSON");
        let providers: Vec<_> = settings["items"]
            .as_array()
            .expect("settings items")
            .iter()
            .filter(|item| item["setting"]["kind"] == "provider")
            .cloned()
            .collect();
        assert_eq!(providers, temper_box_kit::provider_setup::items(&wanted));
    }

    #[test]
    fn the_page_excludes_only_the_three_decimal_github_routes() {
        for (path, page) in [
            ("/forges/1/github/manifest", false),
            ("/forges/12/github/redirect", false),
            ("/forges/0/github/setup", false),
            ("/forges", true),
            ("/forges/connect?forge=1", true),
            ("/chats", true),
            ("/", true),
            ("/Demo/settings/repositories", true),
            ("/forges/1/github", true),
            ("/forges//github/manifest", true),
            ("/forges/1x/github/manifest", true),
            ("/forges/1/github/manifest/", true),
            ("/forges/1/github/setup/other", true),
        ] {
            for prefix in ["", "http://127.0.0.1:9", "http://127.0.0.1:41000"] {
                for suffix in ["", "?state=abc", "#t", "?x=1#t"] {
                    let address = format!("{prefix}{path}{suffix}");
                    assert_eq!(super::is_page(address.as_bytes()), page, "{address}");
                    let opened = super::page_address(address.as_bytes());
                    let expected = if page {
                        skein_fake_person_browser::harness::with_query(address.as_bytes(), super::PAGE_QUERY)
                    } else {
                        address.as_bytes().into()
                    };
                    assert_eq!(opened, expected, "{address}");
                }
            }
        }
    }

    fn tier_configuration() -> (serde_json::Value, temper_playground::documents::Configuration) {
        let (agent, value) = documents(Path::new("/private/test"), Path::new("/test/bundle"));
        (serde_json::from_slice(&agent).expect("agent JSON"), value)
    }
    fn stock_defaults(value: &temper_playground::documents::Configuration) -> jig_domain_core::settings::Defaults {
        let engine = super::configuration::stock_engine(value);
        let core = jig_protocol_config::core(&engine, [0; 16], 1);
        core.defaults
    }
    fn written_tier(directory: &Path) -> temper_playground::documents::Configuration {
        let mut value = super::configuration::write(directory, Path::new("/test/bundle"));
        value.document =
            serde_json::from_slice(&super::configuration::read_init(directory).document).expect("file's start");
        value
    }
    fn assert_turn_admission(value: &temper_playground::documents::Configuration, directory: &Path) {
        let agent = temper_agent_fixtures::at(value, directory);
        assert!(
            agent["endpoints"]
                .as_array()
                .expect("composed endpoints")
                .iter()
                .any(|endpoint| { endpoint["name"] == "demo" && endpoint["number"] == 3 }),
            "the box includes its scripted provider"
        );
        let turn = u64::from(temper_playground::documents::turn_bounds::turn_body(&agent));
        let hub = value.jig.hub.turn_bytes;
        let transcript = u64::from(value.limits.root.loads.transcript_bytes);
        let loaded = u64::from(value.limits.root.loads.bytes);
        let row = u64::try_from(size_of::<temper_engine_domain::Record>()).expect("record slot");
        assert!(
            value["workers"].as_array().expect("workers").iter().all(|worker| worker.get("limits").is_none()),
            "workers inherit the engine's turn bound"
        );
        assert!(
            hub >= turn && transcript >= turn && loaded >= turn + row,
            "turn admission: T={turn}, engine and inherited worker hub.turn_bytes={hub}, root.loads.transcript_bytes={transcript}, root.loads.bytes={loaded}, row={row}"
        );
    }
    #[test]
    fn the_tier_passes_startup_validation_with_stock_defaults() {
        let scratch = skein_scratch::Scratch::new("browser-turn-admission");
        let value = written_tier(scratch.path());
        assert_turn_admission(&value, scratch.path());
        let shape = super::configuration::shape(value.document);
        assert_eq!(shape, temper_service_core::startup::Shape::Standalone);
    }
    #[test]
    fn the_accounts_provider_keeps_the_stock_offer() {
        let mut value = tier_configuration().1;
        super::account_provider(&mut value, &super::account_registration("http://127.0.0.1:9"));
        let defaults = stock_defaults(&value);
        assert_eq!(defaults.models.len(), 10);
        for provider in [1, 2] {
            assert_eq!(
                defaults.models.iter().filter(|entry| entry.model.provider == provider && !entry.withdrawn).count(),
                3
            );
        }
    }
    #[test]
    fn the_welcome_provider_has_its_own_stock_offer() {
        let mut value = tier_configuration().1;
        let sign_in = super::account_registration("http://127.0.0.1:9");
        super::account_provider(&mut value, &sign_in);
        super::welcome_provider(&mut value, &sign_in);
        let defaults = stock_defaults(&value);
        assert!(defaults.models.iter().any(|entry| entry.model.provider == 2));
    }
    #[test]
    fn the_sign_in_tiers_two_providers_pass_startup_validation() {
        let scratch = skein_scratch::Scratch::new("browser-sign-in-turn-admission");
        let mut value = written_tier(scratch.path());
        let sign_in = super::account_registration("http://127.0.0.1:9");
        super::account_provider(&mut value, &sign_in);
        super::welcome_provider(&mut value, &sign_in);
        super::configuration::persist(scratch.path(), &value);
        value.document =
            serde_json::from_slice(&super::configuration::read_init(scratch.path()).document).expect("file's start");
        assert_turn_admission(&value, scratch.path());
        let agent = temper_agent_fixtures::at(&value, scratch.path());
        value["world_providers"] = temper_agent_fixtures::providers::read(scratch.path());
        let shape = super::configuration::shape(value.document.clone());
        assert_eq!(shape, temper_service_core::startup::Shape::Standalone);
        let engine = super::configuration::stock_engine(&value);
        let core = jig_protocol_config::core(&engine, [0; 16], 1);
        let defaults = &core.defaults;
        let bound = &agent["endpoints"][0]["limits"];
        let (charters, _) = temper_engine_service_stock::stock::counts();
        assert_eq!(u64::try_from(defaults.charters.len()).unwrap(), charters);
        for charter in &defaults.charters {
            let resolved =
                jig_domain_core::settings::charters::resolved(charter, &defaults.models, &engine.limits.core)
                    .expect("two-provider stock charter resolves");
            for model in std::iter::once(&resolved.policy.model).chain(resolved.policy.alternatives.iter()) {
                assert!(bound["window"].as_u64().expect("window") >= u64::from(model.window));
                assert!(bound["output"].as_u64().expect("output") >= u64::from(model.output));
            }
        }
    }
    #[test]
    fn the_tier_names_the_bundle_for_its_server() {
        assert_eq!(tier_configuration().1["application"]["clients"]["bundle"], "/test/bundle");
    }
    #[test]
    fn the_tier_listens_on_loopback_at_a_dynamic_port() {
        assert_eq!(tier_configuration().1["application"]["clients"]["listener"]["socket"], "127.0.0.1:0");
    }
    #[test]
    fn the_tier_starts_without_a_kept_forge() {
        let value = tier_configuration().1;
        assert!(value["application"]["test"]["github"].is_null());
        assert!(value["application"].get("forges").is_none());
    }
    #[test]
    fn the_tiers_llm_endpoint_is_unreached() {
        let (agent, mut value) = tier_configuration();
        assert_eq!(temper_agent_fixtures::providers::input(&mut value)["endpoints"][0]["address"]["socket"], UNREACHED);
        assert_eq!(agent["endpoints"][0]["address"], UNREACHED);
    }
    #[test]
    fn the_tiers_paths_are_absolute() {
        let value = tier_configuration().1;
        assert!(value["application"].get("workers").is_none());
    }
}
