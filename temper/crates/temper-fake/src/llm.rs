//! The QA model's document and played scripts (protocol/setup/playground.md).
mod menu;
pub mod observations;
mod scripts;
use crate::{Refusal, credential, read, turn};
use alloc::boxed::Box;
use core::net::SocketAddr;
use jig_protocol_config::Path;
pub use scripts::ScriptJoin;
use skein_fake_llm_domain::{self as domain, api};
use skein_json::Document as Json;
use skein_lib::{Duration, List};

/// One checked advertised model. The peer has no model-name admission table.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Model {
    pub name: Box<[u8]>,
    pub window: u32,
    pub output: u32,
}
/// A standalone model document, checked before any output is created.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Document {
    listen: SocketAddr,
    control: Option<SocketAddr>,
    key: Box<[u8]>,
    added_keys: Box<[Box<[u8]>]>,
    root: Option<Box<[u8]>>,
    models: Box<[Model]>,
    scripts: api::Scripts,
    rules: api::Rules,
    menu: api::Menu,
    calls_per_answer: u32,
    pace: api::Pace,
    strict: bool,
}
impl Document {
    pub fn decode(bytes: &[u8]) -> Result<Self, Refusal> {
        Self::decode_with_scripts(bytes, None)
    }
    /// Replaces the script members before checking them; stretches use the document's menu.
    pub fn decode_with_scripts(bytes: &[u8], scripts: Option<&[u8]>) -> Result<Self, Refusal> {
        let d = read::document(bytes)?;
        let p = Path::root();
        let mut o = read::object(&d, 0, &p)?;
        let listen_at = read::required(&mut o, &d, b"listen", &p)?;
        let control_at = o.member(&d, b"control");
        let key = read::field(&mut o, &d, b"key", crate::limits::PATH_BYTES, &p)?;
        let added_keys_at = o.member(&d, b"added_keys");
        let tls_at = read::required(&mut o, &d, b"tls", &p)?;
        let models_at = read::required(&mut o, &d, b"models", &p)?;
        let members = ScriptMembers::read(&mut o, &d, &p, ScriptForm::Document)?;
        let menu_at = o.member(&d, b"menu");
        let reply_pace = pace(&mut o, &d, &p)?.unwrap_or(IMMEDIATE);
        read::finish(o, &d, &p)?;
        let listen = read::listen(&d, listen_at, &p.member(b"listen"))?;
        let control = match control_at {
            Some(at) => Some(read::listen(&d, at, &p.member(b"control"))?),
            None => None,
        };
        read::absolute(&key, &p.member(b"key"))?;
        let added_keys = match added_keys_at {
            Some(at) => added_keys(&d, at, &key, &p.member(b"added_keys"))?,
            None => Box::new([]),
        };
        let credentials =
            u32::try_from(added_keys.len()).expect("fifteen added keys").checked_add(1).expect("primary key");
        let root = if read::is_null(&d, tls_at) {
            None
        } else {
            let p = p.member(b"tls");
            let mut o = read::object(&d, tls_at, &p)?;
            let root = read::field(&mut o, &d, b"root", crate::limits::PATH_BYTES, &p)?;
            read::finish(o, &d, &p)?;
            read::absolute(&root, &p.member(b"root"))?;
            Some(root)
        };
        let models = models(&d, models_at, &p.member(b"models"))?;
        let (scripts, rules) = match scripts {
            Some(bytes) => given_scripts(bytes, credentials)?,
            None => members.decode(&d, &p, Some(credentials))?,
        };
        if control.is_none() && holds(&scripts) {
            return Err(read::why(&p.member(b"control"), b"required when a piece has a hold"));
        }
        let (menu, calls_per_answer) = match menu_at {
            Some(at) => menu::read(&d, at, &p.member(b"menu"))?,
            None => {
                require_menu_for_stretches(&scripts, &p)?;
                (empty_menu(), LIMITS.calls_per_answer)
            }
        };
        let document = Self {
            listen,
            control,
            key,
            added_keys,
            root,
            models,
            scripts,
            rules,
            menu,
            calls_per_answer,
            pace: reply_pace,
            strict: false,
        };
        check_inputs(&document.limits(), &document.scripts, &document.rules, &document.menu, &p)?;
        Ok(document)
    }
    pub(crate) fn embedded(listen: SocketAddr, key: Box<[u8]>, models: Box<[Model]>, data: EmbeddedScripts) -> Self {
        Self {
            listen,
            control: None,
            key,
            added_keys: Box::new([]),
            root: None,
            models,
            scripts: data.scripts,
            rules: data.rules,
            menu: empty_menu(),
            calls_per_answer: LIMITS.calls_per_answer,
            pace: data.pace,
            strict: false,
        }
    }
    /// Request scripts, whose cues are the playground's suggestions.
    #[must_use]
    pub fn asked(&self) -> &[api::Script] {
        &self.scripts.asked
    }
    /// Largest reply delay admitted by any script or by the document's default.
    #[must_use]
    pub fn longest_reply(&self) -> Duration {
        let mut longest = self.pace.max;
        for scripts in [&self.scripts.cued, &self.scripts.asked] {
            for script in scripts.as_ref() {
                if let Some(pace) = script.pace {
                    longest = longest.max(pace.max);
                }
            }
        }
        longest
    }

    #[must_use]
    pub fn listen(&self) -> SocketAddr {
        self.listen
    }
    #[must_use]
    pub fn control(&self) -> Option<SocketAddr> {
        self.control
    }
    #[must_use]
    pub fn key(&self) -> &[u8] {
        &self.key
    }
    #[must_use]
    pub fn added_keys(&self) -> &[Box<[u8]>] {
        &self.added_keys
    }
    #[must_use]
    pub fn root(&self) -> Option<&[u8]> {
        self.root.as_deref()
    }
    #[must_use]
    pub fn models(&self) -> &[Model] {
        &self.models
    }
    /// The document command's strict switch (skein/docs/design/testing/fakes/llm.md, 2.5).
    #[must_use]
    pub fn with_strict(mut self, strict: bool) -> Self {
        self.strict = strict;
        self
    }
    /// Live-domain limits with the document's default reply range (protocol/setup/playground.md).
    #[must_use]
    pub fn limits(&self) -> domain::Config {
        domain::Config {
            latency_min: self.pace.min,
            latency_max: self.pace.max,
            strict: self.strict,
            calls_per_answer: self.calls_per_answer,
            ..LIMITS
        }
    }
    /// Only stretches draw tool calls from the menu. Unknown model names receive the same scripts:
    /// skein's provider retains no model list and performs no per-model admission.
    #[must_use]
    pub fn domain(&self, seed: u64) -> domain::Domain {
        self.played(seed, &self.limits())
    }

    fn played(&self, seed: u64, limits: &domain::Config) -> domain::Domain {
        domain::Domain::played_by_input(limits, seed, self.scripts.clone(), self.menu.clone(), self.rules.clone())
            .expect("checked scripts, rules and menu")
    }
}
/// `OpenAI`'s public-route configuration, accepting the primary and added keys.
/// Typed wire codecs are constructed by the peer factory; the document's advertised
/// models stay here beside the played domain, which has no per-model admission.
#[derive(Debug)]
pub struct Configuration {
    pub listen: SocketAddr,
    pub control: Option<SocketAddr>,
    pub tls: bool,
    pub key: skein_lib::Secret,
    pub added_keys: Box<[skein_lib::Secret]>,
    pub models: Box<[Model]>,
    pub domain: domain::Domain,
    pub limits: domain::Config,
}
/// The public `OpenAI` Responses route; no Codex account id is configured.
pub const ROUTE: &[u8] = b"/v1/responses";
/// Builds the played domain with its default reply range, and its accepted keys.
#[must_use]
pub fn configuration(document: &Document, key: &[u8], seed: u64) -> Configuration {
    configure(document, key, seed, document.limits())
}

fn configure(document: &Document, key: &[u8], seed: u64, limits: domain::Config) -> Configuration {
    let mut added_keys = List::with_capacity(u32::try_from(document.added_keys.len()).expect("fifteen keys"));
    for i in 0..u32::try_from(document.added_keys.len()).expect("fifteen keys") {
        let key = credential::credential(seed, credential::added_key(i));
        added_keys.push(skein_lib::Secret::new(skein_lib::bytes::copy_of(&key))).expect("fifteen keys");
    }
    Configuration {
        listen: document.listen,
        control: document.control,
        tls: document.root.is_some(),
        key: skein_lib::Secret::new(skein_lib::bytes::copy_of(key)),
        added_keys: added_keys.into_boxed(),
        models: document.models.clone(),
        domain: document.played(seed, &limits),
        limits,
    }
}
/// A plan's model rows, escaped by the JSON writer (skein/docs/design/testing/fakes/llm.md, 3.2).
pub(crate) fn list(models: &[Model]) -> Box<[u8]> {
    let limits = skein_json::writer::Limits { depth: 3, length: crate::DOCUMENT_BYTES };
    let mut out = skein_json::writer::Encoder::measure(&limits);
    list_body(models, &mut out);
    let size = out.measured().expect("sixteen bounded model names and their wrappers fit the document");
    let mut out = skein_json::writer::Encoder::write(size, &limits);
    list_body(models, &mut out);
    out.finish()
}
fn list_body(models: &[Model], out: &mut skein_json::writer::Encoder) {
    out.object_start();
    out.key(b"models");
    out.array_start();
    for model in models {
        out.object_start();
        out.key(b"slug");
        out.string(&model.name);
        out.key(b"display_name");
        out.string(&model.name);
        out.key(b"visibility");
        out.string(b"list");
        out.object_end();
    }
    out.array_end();
    out.object_end();
}
fn empty_menu() -> api::Menu {
    api::Menu { arguments: Box::new([]), invalid: Box::new([]), slots: Box::new([]) }
}
fn added_keys(d: &Json, at: u32, key: &[u8], p: &Path) -> Result<Box<[Box<[u8]>]>, Refusal> {
    let items = match jig_protocol_config::read::list(d, at, credential::ADDED_KEYS) {
        Ok(items) => items,
        Err(w) => return Err(read::kind(p, w)),
    };
    let mut keys = List::<Box<[u8]>>::with_capacity(items.len());
    for (i, at) in items.iter().enumerate() {
        let p = read::index(p, i);
        let path = read::text(d, *at, crate::limits::PATH_BYTES, &p)?;
        read::absolute(&path, &p)?;
        if path.as_ref() == key || keys.as_slice().contains(&path) {
            return Err(read::why(&p, b"must be unique and other than key"));
        }
        keys.push(path).expect("fifteen added keys");
    }
    Ok(keys.into_boxed())
}
fn models(d: &Json, at: u32, p: &Path) -> Result<Box<[Model]>, Refusal> {
    let items = read::list(d, at, 1, p)?;
    let mut out = List::<Model>::with_capacity(items.len());
    for (i, at) in items.iter().enumerate() {
        let p = read::index(p, i);
        let mut o = read::object(d, *at, &p)?;
        let name = read::field(&mut o, d, b"name", crate::limits::MODEL_NAME_BYTES, &p)?;
        let window_at = read::required(&mut o, d, b"window", &p)?;
        let output_at = read::required(&mut o, d, b"output", &p)?;
        read::finish(o, d, &p)?;
        let window = read::integer(d, window_at, u64::from(u32::MAX), &p.member(b"window"))?;
        let output = read::integer(d, output_at, u64::from(u32::MAX), &p.member(b"output"))?;
        out.push(Model {
            name,
            window: u32::try_from(window).expect("u32 bound"),
            output: u32::try_from(output).expect("u32 bound"),
        })
        .expect("sixteen models");
    }
    check_models(out.as_slice(), p, true)?;
    Ok(out.into_boxed())
}
/// The same model bounds for the document and a deployment's derivation.
/// The latter reports every model problem at its provider member.
pub(crate) fn check_models(models: &[Model], p: &Path, indexed: bool) -> Result<(), Refusal> {
    if models.len() > usize::try_from(crate::ENTRIES).expect("sixteen models") {
        return Err(read::why(p, b"past its bound"));
    }
    if models.is_empty() {
        return Err(read::why(p, b"must be non-empty"));
    }
    for (i, model) in models.iter().enumerate() {
        let here = if indexed { read::index(p, i) } else { p.clone() };
        let name = if indexed { here.member(b"name") } else { here.clone() };
        let window = if indexed { here.member(b"window") } else { here.clone() };
        let output = if indexed { here.member(b"output") } else { here.clone() };
        read::nonempty(&model.name, &name)?;
        if model.name.len() > usize::try_from(crate::limits::MODEL_NAME_BYTES).expect("name bound") {
            return Err(read::why(&name, b"past its bound"));
        }
        if model.window == 0 {
            return Err(read::why(&window, b"must be at least 1"));
        }
        if model.output == 0 {
            return Err(read::why(&output, b"must be at least 1"));
        }
        if model.output > model.window {
            return Err(read::why(&output, b"must not exceed window"));
        }
        for prev in models.iter().take(i) {
            if prev.name == model.name {
                return Err(read::why(&name, b"must be unique"));
            }
        }
    }
    Ok(())
}
const IMMEDIATE: api::Pace = api::Pace { min: Duration::ZERO, max: Duration::ZERO };
/// The bound on a cue group.
pub const SCRIPT_COUNT: u32 = 40;

fn pace(o: &mut jig_protocol_config::read::Object, d: &Json, p: &Path) -> Result<Option<api::Pace>, Refusal> {
    match read::pace_range(o, d, b"reply_ms", p)? {
        Some((min, max)) => Ok(Some(api::Pace { min, max })),
        None => Ok(None),
    }
}

/// Checked script data without a listener, key or catalogue.
#[derive(Clone, Debug)]
pub(crate) struct EmbeddedScripts {
    scripts: api::Scripts,
    rules: api::Rules,
    pace: api::Pace,
}
impl EmbeddedScripts {
    pub(crate) fn into_scripts(self) -> api::Scripts {
        self.scripts
    }

    pub(crate) fn for_transcript(self) -> (domain::Domain, domain::Config) {
        // Play the admitted document with no external faults or cache. The
        // chooser still applies its system/request cues, input rules and takes.
        let limits = domain::Config { strict: true, ..LIMITS };
        let domain =
            domain::Domain::played_by_input(&limits, crate::backends::SEED, self.scripts, empty_menu(), self.rules)
                .expect("embedded scripts were admitted with these bounds");
        (domain, limits)
    }
}

pub(crate) fn embedded_scripts(bytes: &[u8], p: &Path, max_scripts: u32) -> Result<EmbeddedScripts, Refusal> {
    let d = read::document(bytes)?;
    let mut o = read::object(&d, 0, p)?;
    let members = ScriptMembers::read(&mut o, &d, p, ScriptForm::Embedded)?;
    let pace = pace(&mut o, &d, p)?.unwrap_or(IMMEDIATE);
    read::finish(o, &d, p)?;
    let (scripts, rules) = members.decode(&d, p, None)?;
    let cp = p.member(b"cued");
    let total = scripts.asked.len().checked_add(scripts.cued.len()).expect("two bounded script lists");
    if total > skein_lib::usize_of(max_scripts) {
        return Err(read::why(&cp, b"past its bound"));
    }
    for (index, script) in scripts.cued.iter().enumerate() {
        for previous in &scripts.asked {
            if previous.cue == script.cue {
                return Err(read::why(&read::index(&cp, index).member(b"cue"), b"must be unique"));
            }
        }
    }
    check_inputs(&LIMITS, &scripts, &rules, &empty_menu(), p)?;
    Ok(EmbeddedScripts { scripts, rules, pace })
}

/// SCRIPTS uses the standalone document's readers and bounds, with absent groups empty.
fn given_scripts(bytes: &[u8], credentials: u32) -> Result<(api::Scripts, api::Rules), Refusal> {
    let d = read::document(bytes)?;
    let p = Path::root();
    let mut o = read::object(&d, 0, &p)?;
    let members = ScriptMembers::read(&mut o, &d, &p, ScriptForm::Given)?;
    read::finish(o, &d, &p)?;
    members.decode(&d, &p, Some(credentials))
}

enum ScriptForm {
    Embedded,
    Document,
    Given,
}

struct ScriptMembers {
    cued: Option<u32>,
    asked: Option<u32>,
    otherwise: Option<u32>,
}
impl ScriptMembers {
    fn read(o: &mut jig_protocol_config::read::Object, d: &Json, p: &Path, form: ScriptForm) -> Result<Self, Refusal> {
        let cued = match form {
            ScriptForm::Document => Some(read::required(o, d, b"cued", p)?),
            ScriptForm::Embedded | ScriptForm::Given => o.member(d, b"cued"),
        };
        let (asked, otherwise) = match form {
            ScriptForm::Document | ScriptForm::Embedded => {
                (Some(read::required(o, d, b"asked", p)?), Some(read::required(o, d, b"otherwise", p)?))
            }
            ScriptForm::Given => (o.member(d, b"asked"), o.member(d, b"otherwise")),
        };
        Ok(Self { cued, asked, otherwise })
    }

    fn decode(self, d: &Json, p: &Path, credentials: Option<u32>) -> Result<(api::Scripts, api::Rules), Refusal> {
        let (asked, asked_rules) = scripts_with_inputs(d, self.asked, &p.member(b"asked"), credentials)?;
        let (cued, cued_rules) = scripts_with_inputs(d, self.cued, &p.member(b"cued"), credentials)?;
        let otherwise = match self.otherwise {
            Some(at) => read_turns(d, at, &p.member(b"otherwise"), credentials, u32::from(credentials.is_none()))?,
            None => Box::new([]),
        };
        Ok((api::Scripts { cued, asked, otherwise }, api::Rules { cued: cued_rules, asked: asked_rules }))
    }
}
fn check_inputs(
    limits: &domain::Config,
    scripts: &api::Scripts,
    rules: &api::Rules,
    menu: &api::Menu,
    p: &Path,
) -> Result<(), Refusal> {
    // The domain owns slot semantics and the joint byte accounting, including wrappers.
    let Err(error) = domain::Domain::played_by_input(limits, 0, scripts.clone(), menu.clone(), rules.clone()) else {
        return Ok(());
    };
    if menu.arguments.is_empty() {
        return Err(read::why(&p.member(b"otherwise"), b"scripts past their joint byte bound"));
    }
    let p = p.member(b"menu");
    if error == api::Error::InvalidRequest {
        return Err(read::why(
            &p.member(b"slots"),
            b"invalid slots or their use in arguments, or past joint byte bound",
        ));
    }
    Err(read::why(&p, b"scripts and menu past their joint byte bound"))
}
type InputRules = Box<[Box<[api::Rule]>]>;
fn scripts_with_inputs(
    d: &Json,
    at: Option<u32>,
    p: &Path,
    credentials: Option<u32>,
) -> Result<(Box<[api::Script]>, InputRules), Refusal> {
    let Some(at) = at else { return Ok((Box::new([]), Box::new([]))) };
    let items = read::bounded_list(d, at, 0, SCRIPT_COUNT, p)?;
    let mut out = List::<api::Script>::with_capacity(items.len());
    let mut rules = List::with_capacity(items.len());
    for (i, at) in items.iter().enumerate() {
        let p = read::index(p, i);
        let mut o = read::object(d, *at, &p)?;
        let cue = read::field(&mut o, d, b"cue", crate::limits::CUE_BYTES, &p)?;
        let turns_at = read::required(&mut o, d, b"turns", &p)?;
        let inputs_at = o.member(d, b"inputs");
        let pace = pace(&mut o, d, &p)?;
        read::finish(o, d, &p)?;
        read::nonempty(&cue, &p.member(b"cue"))?;
        for prev in &out {
            if prev.cue == cue {
                return Err(read::why(&p.member(b"cue"), b"must be unique"));
            }
        }
        let turns = read_turns(d, turns_at, &p.member(b"turns"), credentials, 1)?;
        let inputs = match inputs_at {
            Some(at) => inputs(d, at, &turns, &p.member(b"inputs"))?,
            None => Box::new([]),
        };
        rules.push(inputs).expect("bounded script group");
        out.push(api::Script { pace, cue, turns }).expect("bounded script group");
    }
    Ok((out.into_boxed(), rules.into_boxed()))
}
fn inputs(d: &Json, at: u32, turns: &[api::Turn], p: &Path) -> Result<Box<[api::Rule]>, Refusal> {
    const RULES: u32 = 16;
    let items = match jig_protocol_config::read::list(d, at, RULES) {
        Ok(items) => items,
        Err(w) => return Err(read::kind(p, w)),
    };
    if items.is_empty() {
        return Err(read::why(p, b"must be non-empty"));
    }
    let mut rules = List::with_capacity(items.len());
    for (i, at) in items.iter().enumerate() {
        let p = read::index(p, i);
        let mut o = read::object(d, *at, &p)?;
        let cue = read::field(&mut o, d, b"cue", crate::limits::CUE_BYTES, &p)?;
        let turn_at = read::required(&mut o, d, b"turn", &p)?;
        read::finish(o, d, &p)?;
        if cue.is_empty()
            != (i.checked_add(1).expect("sixteen rules") == usize::try_from(items.len()).expect("sixteen rules"))
        {
            return Err(read::why(&p.member(b"cue"), b"only the last rule must have an empty cue"));
        }
        let path = p.member(b"turn");
        let turn = read::integer(d, turn_at, u64::from(u32::MAX), &path)?;
        if turn >= skein_lib::len_u64(turns.len()) {
            return Err(read::why(&path, b"must index this script's turns"));
        }
        let turn = u32::try_from(turn).expect("sixteen turns");
        if is_stretch(turns.get(skein_lib::usize_of(turn)).expect("checked turn index")) {
            return Err(read::why(&path, b"must not index a stretch"));
        }
        rules.push(api::Rule { cue, turn }).expect("sixteen rules");
    }
    Ok(rules.into_boxed())
}
fn read_turns(
    d: &Json,
    at: u32,
    p: &Path,
    credentials: Option<u32>,
    minimum: u32,
) -> Result<Box<[api::Turn]>, Refusal> {
    let items = read::list(d, at, minimum, p)?;
    let mut out = List::with_capacity(items.len());
    for (i, at) in items.iter().enumerate() {
        let turn = turn::Turn::read_script(d, *at, &read::index(p, i), credentials)?;
        out.push(turn::into_skein(turn)).expect("sixteen turns");
    }
    Ok(out.into_boxed())
}
fn is_stretch(turn: &api::Turn) -> bool {
    if let Some(api::Line::Drawn { .. }) = turn.lines.first() {
        return true;
    }
    false
}
fn require_menu_for_stretches(scripts: &api::Scripts, p: &Path) -> Result<(), Refusal> {
    for (name, group) in [(b"cued".as_slice(), &scripts.cued), (b"asked", &scripts.asked)] {
        for (i, script) in group.iter().enumerate() {
            for (j, turn) in script.turns.iter().enumerate() {
                if is_stretch(turn) {
                    let p = read::index(&p.member(name), i).member(b"turns");
                    return Err(read::why(&read::index(&p, j), b"stretch requires menu"));
                }
            }
        }
    }
    for (i, turn) in scripts.otherwise.iter().enumerate() {
        if is_stretch(turn) {
            return Err(read::why(&read::index(&p.member(b"otherwise"), i), b"stretch requires menu"));
        }
    }
    Ok(())
}
fn holds(scripts: &api::Scripts) -> bool {
    for script in scripts.cued.iter().chain(scripts.asked.iter()) {
        if turns_hold(&script.turns) {
            return true;
        }
    }
    turns_hold(&scripts.otherwise)
}
fn turns_hold(turns: &[api::Turn]) -> bool {
    for turn in turns {
        for line in &turn.lines {
            if let api::Line::Pieces { pieces } = line {
                for piece in pieces {
                    if piece.hold.is_some() {
                        return true;
                    }
                }
            }
        }
    }
    false
}
/// Live-domain limits: joint script bytes include the scripts' wrappers.
pub const LIMITS: domain::Config = domain::Config {
    calls: 8,
    query_bytes: 1 << 20,
    script_bytes: crate::SCRIPT_BYTES,
    answer_bytes: crate::ANSWER_BYTES,
    latency_min: Duration::ZERO,
    latency_max: Duration::ZERO,
    overloaded: 0,
    rate_limited: 0,
    retry_after: Duration::ZERO,
    unavailable: 0,
    too_long: 0,
    unauthorized: 0,
    refused: 0,
    no_calls: 0,
    answer_tokens: 16_384,
    calls_per_answer: crate::ENTRIES,
    malformed: 0,
    outside_choice: 0,
    tool_rounds: 0,
    cache_lifetime: Duration::ZERO,
    cache_entries: 0,
    strict: false,
    unscoped_reads: 0,
    conversations: 0,
    capture_answers: 0,
    capture_bytes: 0,
    accounts: 0,
    unserved: 0,
    cut: 0,
};

/// Constructs the checked configuration's peer without io (protocol/setup/playground.md).
pub fn peer(configuration: Configuration) -> Result<skein_fake_peers::llm::Peer, skein_fake_peers::Error> {
    crate::wire::llm(configuration, false)
}

/// Construct the checked peer with room for a composed host's concurrent requests.
pub fn peer_with_connections(
    document: &Document,
    key: &[u8],
    seed: u64,
    connections: u32,
) -> Result<skein_fake_peers::llm::Peer, skein_fake_peers::Error> {
    let limits = domain::Config { calls: connections, ..document.limits() };
    let configuration = configure(document, key, seed, limits);
    crate::wire::llm_with_connections(configuration, false, connections)
}

/// Constructs a peer retaining the real loop's bounded outside query records.
pub fn recording_peer(configuration: Configuration) -> Result<skein_fake_peers::llm::Peer, skein_fake_peers::Error> {
    crate::wire::llm(configuration, true)
}

/// One bounded, bodyless HTTP/1.1 control exchange on skein's server machine.
/// The host queues the requested release before acknowledging it (protocol/setup/playground.md).
pub mod control {
    use alloc::boxed::Box;
    use skein_http::{Method, Version, server as http};
    use skein_lib::{
        Env, Queue, Time, Wall, bytes,
        stream::{Down, Up},
    };

    const LIMITS: http::Limits =
        http::Limits { head: 1024, headers: 1024 / 3, body: 0, read: 1, response: 256, send: 1 };
    const QUEUE: u32 = 8;

    #[derive(Debug)]
    pub struct Exchange {
        server: http::Server,
        events: Queue<http::Event>,
        requests: Queue<http::Request>,
        below: Queue<Down>,
        release: Option<Box<[u8]>>,
        done: bool,
    }
    impl Default for Exchange {
        fn default() -> Self {
            Self::new()
        }
    }
    impl Exchange {
        #[must_use]
        pub fn new() -> Self {
            let mut requests = Queue::with_capacity(QUEUE);
            requests.push(http::Request::Next);
            Self {
                server: http::Server::new(&LIMITS),
                events: Queue::with_capacity(QUEUE),
                requests,
                below: Queue::with_capacity(QUEUE),
                release: None,
                done: false,
            }
        }
        pub fn up(&mut self, now: Time, wall: Wall, up: Up) {
            http::up(&mut self.server, &Env { now, wall, limits: LIMITS }, up, &mut self.events, &mut self.below);
            self.events();
        }
        pub fn advance(&mut self, now: Time, wall: Wall) {
            for _ in 0..QUEUE {
                if self.events.room() < 3 || self.below.room() < 2 {
                    break;
                }
                let Some(request) = self.requests.pop() else { break };
                http::down(
                    &mut self.server,
                    &Env { now, wall, limits: LIMITS },
                    request,
                    &mut self.events,
                    &mut self.below,
                );
                self.events();
            }
        }
        pub fn shutdown(&mut self) {
            for _ in 0..self.requests.len() {
                self.requests.pop().expect("one pass over requests");
            }
            self.release = None;
            self.requests.push(http::Request::Close);
        }
        pub fn release(&mut self) -> Option<Box<[u8]>> {
            self.release.take()
        }
        pub fn released(&mut self, queued: bool) {
            self.respond(if queued { 204 } else { 400 });
        }
        pub fn pop(&mut self) -> Option<Down> {
            self.below.pop()
        }
        #[must_use]
        pub fn done(&self) -> bool {
            self.done && self.below.is_empty() && self.requests.is_empty()
        }
        #[must_use]
        pub fn work_pending(&self) -> bool {
            self.done || self.release.is_some() || !self.requests.is_empty() || !self.below.is_empty()
        }
        fn respond(&mut self, status: u16) {
            // Respond before discarding: a forbidden body gets no read or 100
            // Continue. The discard then settles even an empty body's stream.
            self.requests.push(http::Request::Respond(http::Response {
                status,
                headers: Box::new([]),
                body: http::Body::None,
                close: true,
            }));
            self.requests.push(http::Request::Discard);
        }
        fn events(&mut self) {
            while let Some(event) = self.events.pop() {
                match event {
                    http::Event::Call(call) => {
                        let bodyless = match call.body {
                            http::Body::None | http::Body::Length(0) => true,
                            http::Body::Length(_) | http::Body::Chunked => false,
                        };
                        if call.version != Version::Http11 || !bodyless {
                            self.respond(400);
                        } else if call.method != Method::Post || !call.target.starts_with(b"/release/") {
                            self.respond(404);
                        } else {
                            let name = call.target.strip_prefix(b"/release/").expect("checked release prefix");
                            if name.is_empty() || name.len() > 64 {
                                self.respond(400);
                            } else {
                                self.release = Some(bytes::copy_of(name));
                            }
                        }
                    }
                    http::Event::Failed(http::Error::Rejected(rejection)) => {
                        // The control has one refusal status, even for a head past its
                        // bound. Preserve the server's reserved Send and stream demands.
                        let answer: &[u8] = if rejection == http::Rejection::Method {
                            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        } else {
                            b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        };
                        for _ in 0..self.below.len() {
                            let down = self.below.pop().expect("one pass over outputs");
                            self.below.push(match down {
                                Down::Send(_) => Down::Send(bytes::copy_of(answer)),
                                other @ (Down::Demand { .. } | Down::Finish) => other,
                            });
                        }
                        self.requests.push(http::Request::Close);
                    }
                    http::Event::Failed(http::Error::Truncated) => {
                        // A partial head still owns the response room reserved before
                        // its first line. End crossed its outstanding read.
                        self.below.push(Down::Demand { read: skein_lib::stream::Read::Nothing, room: 0 });
                        self.below.push(Down::Send(bytes::copy_of(
                            b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )));
                        self.requests.push(http::Request::Close);
                    }
                    http::Event::Done(_) | http::Event::Ended | http::Event::Failed(_) => {
                        self.requests.push(http::Request::Close);
                    }
                    http::Event::Closed => self.done = true,
                    http::Event::Body(_) => {}
                    http::Event::Reply(_) | http::Event::Refused(_) => unreachable!("bodyless control exchange"),
                }
            }
        }
    }
}
