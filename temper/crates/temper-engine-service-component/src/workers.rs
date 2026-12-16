//! The workers' host and temper's typed root handoff (jig/docs/design/protocol/service-parts.md, 1.3).
//! Worker figures and link timers: temper/docs/design/protocol/configuration/figures.md, 2,
//! and temper/docs/design/protocol/configuration/limit-settings.md, 5.2.
use crate::{FiguresRevision, assignment::Encoding, limit_settings::Resolved, settings::Forge, values::Values};
use alloc::boxed::Box;
use jig_domain_host as host;
use jig_protocol_config::{self as config, Problems, What};
use jig_protocol_engine_workers as kit;
use jig_protocol_worker_wire::Part;
use skein_codec::{layout::Refusal, schema::Schema};
use skein_io::{self as io};
use skein_lib::{Buffer, List, Map, Queue, Reader, Time, Token};
use temper_client_protocol_wire::v1::AgentFigures;
use temper_engine_domain as root;
use temper_protocol_worker_wire::v1 as wire;
use temper_protocol_worker_wire::v1::Record;
/// Temper's roots and spoken entry, without constructing the other
/// families in the engine's statement (temper/docs/design/protocol/wires.md, 4 and 10).
pub fn application(
    limits: &wire::Limits,
    schemas: &[Schema],
) -> Result<jig_protocol_worker_wire::Application, wire::Problem> {
    temper_protocol_worker_wire::application(limits, schemas)
}

// The service calls the wire owner's function before taking another output
// (jig/docs/design/protocol/channel/layouts.md, 7).
fn convert(
    kit::host::Converting { wire, mode, from, to, value, bound }: kit::host::Converting<'_>,
) -> Result<Box<[u8]>, Refusal> {
    let mut out = Buffer::with_capacity(bound);
    let result = if jig_protocol_worker_wire::owns(wire) {
        jig_protocol_worker_wire::convert(mode, &from, &to, value, &mut out)
    } else {
        assert_eq!(wire, temper_protocol_worker_wire::wire::FAMILY, "a declared application wire");
        temper_protocol_worker_wire::convert(mode, &from, &to, value, &mut out)
    };
    result?;
    Ok(out.to_boxed())
}

#[cfg(test)]
#[test]
fn routes_written_conversions_by_the_waiting_wire() {
    use skein_codec::{
        layout::{Mode, Side},
        schema::parse,
    };
    let text = parse(temper_protocol_worker_wire::wire::TEXT.as_bytes()).expect("temper's text");
    let root = text.root(b"Items", None).expect("temper Items");
    let cases = [
        ("jig-worker-wire", "jig"),
        ("smith-pieces", "jig"),
        ("smith-charter", "jig"),
        ("smith-transcript", "jig"),
        ("temper-worker-wire", "temper"),
    ];
    for (wire, owner) in cases {
        let from = Side { text: &text, root, held: &[] };
        let to = Side { text: &text, root, held: &[] };
        let refused = convert(kit::host::Converting { wire, mode: Mode::Keep, from, to, value: b"items", bound: 16 })
            .expect_err("with no written converters the owner refuses");
        assert_eq!(&*refused.declaration, "Items");
        assert_eq!(&*refused.part, "");
        assert!(refused.why.starts_with(owner), "{wire} was routed to {refused:?}");
    }
}

#[derive(Debug)]
pub struct Workers {
    pub(crate) host: kit::host::Workers,
    pub(crate) encoding: Encoding,
    pub(crate) forges: crate::forges::Forges,
    pub(crate) bad_parts: u64,
    pub(crate) notes: Queue<crate::Note>,
    opening_limits: kit::Limits,
    roots: List<jig_protocol_worker_wire::Root>,
    defaults: List<jig_protocol_store::KeptWorker>,
    pub(crate) jobs: Box<[jig_domain_link::JobBound]>,
    figures: temper_engine_service_vocabulary::figures::Composer,
    composed: Option<Composed>,
    copy: Option<AgentsCopy>,
    local: Option<LocalCopy>,
    opening_ends: Map<Option<Box<[u8]>>, kit::Loss>,
}
#[derive(Debug)]
struct Composed {
    agents: Box<AgentFigures>,
    revision: u32,
}
/// The box's shell keeps this copy after restore and each committed change.
#[derive(Debug)]
struct AgentsCopy {
    path: Box<[u8]>,
    initial: Option<AgentFigures>,
    restored: bool,
    writes: Queue<Box<[u8]>>,
}
/// The box's local worker setting, copied without changing the running worker.
#[derive(Debug)]
struct LocalCopy {
    path: Box<[u8]>,
    value: Option<jig_client_protocol_wire::WorkerSetting>,
    writes: Queue<Box<[u8]>>,
}
impl Workers {
    pub fn new(
        config: &config::Engine,
        encoding: Encoding,
        forges: Box<[Forge]>,
        own: &crate::limits::Limits,
        limits: &kit::Limits,
        schemas: &'static [Schema],
    ) -> Result<Self, Problems> {
        let tokens = kit::host::Tokens {
            listeners: crate::tokens::prefix(Token::new(crate::tokens::WORKER_LISTENERS)),
            connections: crate::tokens::prefix(Token::new(crate::tokens::WORKER_CONNECTIONS)),
        };
        let application = application(&encoding.limits, schemas).or(Err(kit::host::invalid(What::Bound)))?;
        let roots = application.roots.clone();
        let host = kit::host::Workers::new(config, tokens, application, limits, schemas)?;
        let mut table = crate::forges::Forges::with_capacity(own.forge.forges);
        for forge in forges {
            assert!(table.insert(forge), "unique fixture forges");
        }
        let opening_names = limits.names.checked_add(1).ok_or(kit::host::invalid(What::Bound))?;
        Ok(Self {
            host,
            figures: temper_engine_service_vocabulary::figures::Composer::new(config, own),
            encoding,
            forges: table,
            bad_parts: 0,
            notes: Queue::uncapped(),
            opening_limits: *limits,
            roots,
            defaults: List::with_capacity(0),
            jobs: crate::limits::jobs(&config.limits),
            composed: None,
            copy: None,
            local: None,
            opening_ends: Map::with_capacity(opening_names),
        })
    }
    pub(crate) fn keep_agents(&mut self, path: Box<[u8]>, initial: Option<AgentFigures>) {
        self.copy = Some(AgentsCopy { path, initial, restored: false, writes: Queue::uncapped() });
    }
    #[expect(clippy::type_complexity, reason = "a file act is its destination and whole value bytes")]
    pub(crate) fn take_agents_write(&mut self) -> Option<(Box<[u8]>, Box<[u8]>)> {
        let copy = self.copy.as_mut()?;
        Some((copy.path.clone(), copy.writes.pop()?))
    }
    pub(crate) fn keep_local(&mut self, path: Box<[u8]>, value: Option<jig_client_protocol_wire::WorkerSetting>) {
        self.local = Some(LocalCopy { path, value, writes: Queue::uncapped() });
    }
    #[expect(clippy::type_complexity, reason = "a file act is its destination and whole value bytes")]
    pub(crate) fn take_local_write(&mut self) -> Option<(Box<[u8]>, Box<[u8]>)> {
        let copy = self.local.as_mut()?;
        Some((copy.path.clone(), copy.writes.pop()?))
    }
    /// Keep the box's setting after restore and each committed worker change (configuration/figures.md, 4).
    pub(crate) fn local(&mut self, workers: &[jig_domain_core::settings::WorkerSetting]) {
        use jig_client_protocol_wire::WorkerSetting;
        let Some(copy) = &mut self.local else { return };
        for worker in workers {
            if worker.number != 1 || worker.name.as_ref() != b"local" || worker.withdrawn {
                continue;
            }
            let value = WorkerSetting {
                number: worker.number,
                name: worker.name.clone(),
                places: worker.places,
                digest: worker.digest,
                withdrawn: worker.withdrawn,
            };
            if copy.value.as_ref() != Some(&value) {
                copy.writes.push(value.encode(&jig_client_protocol_wire::CEILINGS).expect("bounded local value"));
                copy.value = Some(value);
            }
            break;
        }
    }
    /// Give restored or changed agents figures to every worker (protocol/configuration/figures.md, 2).
    pub(crate) fn figures(
        &mut self,
        now: Time,
        agents: Box<AgentFigures>,
        revision: u32,
        events: &mut Queue<root::Event>,
    ) {
        if let Some(copy) = &mut self.copy {
            if copy.restored || copy.initial.as_ref() != Some(agents.as_ref()) {
                copy.writes.push(
                    agents.encode(&temper_client_protocol_wire::v1::CEILINGS).expect("admitted agents within ceilings"),
                );
            }
            copy.initial = None;
            copy.restored = true;
        }
        let composed = Composed { agents, revision };
        let figures = self.figures.compose(&composed.agents);
        let revision = FiguresRevision::Agents(composed.revision);
        self.composed = Some(composed);
        self.send_figures(now, figures, revision, events);
    }
    /// Retain all figures in force; only a change read by workers or the host sends figures.
    pub(crate) fn limits_taken(
        &mut self,
        now: Time,
        before: &Resolved,
        next: &Resolved,
        live_moved: bool,
        revision: u32,
        events: &mut Queue<root::Event>,
    ) {
        let old = before.jig.link;
        let link = next.jig.link;
        if old.handshake != link.handshake || old.hello != link.hello || old.stall != link.stall {
            assert!(
                self.host.retime(kit::Timers { handshake: link.handshake, hello: link.hello, stall: link.stall }),
                "the taken timers passed start resolution"
            );
        }
        self.figures.take_limits(&next.jig, &next.temper);
        if live_moved && let Some(composed) = &self.composed {
            let figures = self.figures.compose(&composed.agents);
            self.send_figures(now, figures, FiguresRevision::Limits(revision), events);
        }
    }
    fn send_figures(
        &mut self,
        now: Time,
        figures: jig_protocol_worker_wire::Figures,
        revision: FiguresRevision,
        events: &mut Queue<root::Event>,
    ) {
        self.notes.push(crate::Note::WorkerFigures {
            limits: figures.limits.len(),
            endpoints: figures.agents.endpoints.len(),
            revision,
        });
        self.down(now, kit::Event::Figures { figures }, events);
    }
    pub fn down(&mut self, now: Time, event: kit::Event, events: &mut Queue<root::Event>) {
        self.host.down(now, event);
        self.pull(events);
    }
    pub fn assignment(
        &mut self,
        now: Time,
        channel: Token,
        value: root::Assignment,
        values: &Values,
        events: &mut Queue<root::Event>,
    ) {
        let (task, attempt) = (value.task, value.attempt);
        match self.encoded_assignment(now, channel, value, values) {
            Ok(event) => self.down(now, event, events),
            Err(reason) => events.push(root::Event::Worker(root::WorkerInput::Link {
                channel,
                link: root::Link::Up {
                    up: host::LinkUp::Answer {
                        run: Token::new(task),
                        attempt: Token::new(attempt),
                        answer: host::RunAnswer {
                            bound: None,
                            cut: Box::new([]),
                            read: None,
                            refused: Box::default(),
                            turns: 0,
                            spent: 0,
                            ending: host::Ending::Refused(host::Refusal::Invalid(host::Invalid::Start {
                                cause: host::StartCause::Other,
                                why: reason.words(b"assignment"),
                            })),
                        },
                    },
                    parts: root::Parts::none(),
                },
            })),
        }
    }
    pub fn encoded_assignment(
        &self,
        now: Time,
        channel: Token,
        value: root::Assignment,
        values: &Values,
    ) -> Result<kit::Event, kit::Unencoded> {
        crate::assignment::down(value, &self.forges, &self.encoding, values, channel, now)
    }
    pub fn send(
        &mut self,
        now: Time,
        channel: Token,
        down: host::LinkDown,
        values: &Values,
        events: &mut Queue<root::Event>,
    ) {
        self.down(now, delivery(now, channel, down, values), events);
    }
    pub fn up(&mut self, now: Time, event: io::Event, events: &mut Queue<root::Event>) -> bool {
        let seen = self.host.up(now, event);
        self.pull(events);
        match seen {
            kit::host::Seen::Taken => true,
            kit::host::Seen::Unknown => false,
            kit::host::Seen::ListenerClosed { ending } => ending,
        }
    }
    pub fn iterate(&mut self, now: Time, events: &mut Queue<root::Event>) {
        self.host.iterate(now);
        self.pull(events);
    }
    pub fn abort(&mut self, now: Time, events: &mut Queue<root::Event>) {
        self.host.abort(now);
        self.pull(events);
    }
    /// Queue the restart word before the workers' part closes (domain/root-restart.md, 1.2).
    pub fn restarting(&mut self, wait: skein_lib::Duration, events: &mut Queue<root::Event>) {
        self.host.restarting(wait);
        self.pull(events);
    }
    pub fn close(&mut self, now: Time, events: &mut Queue<root::Event>) {
        self.host.close(now);
        self.pull(events);
    }
    pub(crate) fn default_workers(&mut self, defaults: &[jig_domain_core::settings::WorkerSetting]) {
        let mut workers = List::with_capacity(u32::try_from(defaults.len()).expect("configured worker count"));
        for worker in defaults {
            workers
                .push(jig_protocol_store::KeptWorker {
                    number: worker.number,
                    name: worker.name.clone(),
                    withdrawn: worker.withdrawn,
                })
                .expect("one row per default worker");
        }
        self.defaults = workers;
    }
    pub(crate) fn judgement(&self) -> crate::upgrade::Workers {
        crate::upgrade::Workers {
            defaults: self.defaults.clone(),
            room: self.opening_limits.room,
            limits: *self.host.component.codec(),
            spoken: self.host.component.spoken().clone(),
            roots: self.roots.clone(),
            jobs: self.jobs.clone(),
        }
    }
    fn pull(&mut self, events: &mut Queue<root::Event>) {
        for _ in 0..self.host.pending() {
            if let Some(output) = self.host.output() {
                self.route(output, events);
            }
        }
    }
    pub(crate) fn route(&mut self, output: kit::host::Output, events: &mut Queue<root::Event>) {
        match output {
            kit::host::Output::Convert => {
                let answer = match self.host.converting() {
                    Some(waiting) => convert(waiting),
                    None => Ok(Box::<[u8]>::default()), // The channel went away before the answer.
                };
                self.host.converted(self.host.now(), answer);
            }
            kit::host::Output::Unpaused { worker, version, mode } => {
                self.notes.push(crate::Note::WorkerUnpaused { worker, version, mode });
            }
            kit::host::Output::Told { worker, version, wait } => {
                self.notes.push(crate::Note::WorkerTold { worker, version, wait });
            }
            kit::host::Output::Opened { worker, converted, statement } => {
                let name = worker_name(&worker);
                self.notes.push(crate::Note::WorkerOpened { worker, converted });
                events.push(root::Event::Worker(root::WorkerInput::Opened {
                    worker: name,
                    statement: statement_to_root(statement),
                }));
            }
            kit::host::Output::FiguresTaken { worker } => {
                self.notes.push(crate::Note::WorkerFiguresTaken { worker });
            }
            kit::host::Output::Refused { worker, reason, text } => {
                self.notes.push(crate::Note::WorkerOpeningRefused { worker, reason, text });
            }
            kit::host::Output::Hello { channel, worker, hello } => {
                let name =
                    skein_lib::bytes::copy_of(self.host.component.worker_name(worker).expect("hello worker position"));
                let _last = self.opening_ends.remove(&Some(name));
                events.push(root::Event::Worker(root::WorkerInput::Link {
                    channel,
                    link: root::Link::Hello { worker, hello },
                }));
            }
            kit::host::Output::Up { channel, up: host::LinkUp::Guides { run, attempt, bytes }, parts: _ } => {
                self.received_guides(channel, run, attempt, &bytes, events);
            }
            kit::host::Output::Up { channel, up: host::LinkUp::Ask { run, attempt, number, bytes }, parts: _ } => {
                let asking = root::wire::Asking { channel, run, attempt, number };
                events.push(root::Event::Worker(crate::translate::incoming_ask(asking, &bytes, &self.encoding.limits)));
            }
            kit::host::Output::Up { channel, up, parts } => self.received(channel, up, &parts, events),
            kit::host::Output::Lost { channel } => {
                events.push(root::Event::Worker(root::WorkerInput::Link { channel, link: root::Link::Lost }));
            }
            kit::host::Output::Unsent { worker, channel, unsent } => {
                if unsent.mismatches() {
                    events.push(root::Event::Worker(root::WorkerInput::Link { channel, link: root::Link::Mismatch }));
                }
                self.notes.push(crate::Note::WorkerUnsent { worker, channel, unsent });
            }
            kit::host::Output::Unread { worker, kind, problem } => {
                self.notes.push(crate::Note::WorkerUnread { worker, kind, text: problem.read() });
            }
            kit::host::Output::Ended { worker, channel: Some(channel), why } => {
                self.notes.push(crate::Note::WorkerLost { worker, channel, why });
            }
            kit::host::Output::Ended { worker, channel: None, why } => {
                if self.opening_ends.get(&worker) != Some(&why) {
                    self.opening_ends
                        .insert(worker.clone(), why)
                        .expect("configured worker names and unnamed openings");
                    self.notes.push(crate::Note::WorkerOpeningEnded { worker, why });
                }
            }
        }
    }
}

#[expect(clippy::disallowed_methods, reason = "configuration validates worker names as UTF-8")]
fn worker_name(name: &[u8]) -> Box<str> {
    core::str::from_utf8(name).expect("configured worker name is UTF-8").into()
}

fn statement_to_root(statement: kit::Statement) -> root::WorkerStatement {
    let mut wires = List::with_capacity(statement.wires.len());
    for wire in statement.wires.into_boxed() {
        wires
            .push(root::OpenedWire { name: wire.name, layout: wire.layout, text: wire.text })
            .expect("one root wire per stated wire");
    }
    let mut terms = List::with_capacity(statement.terms.len());
    for term in statement.terms.into_boxed() {
        terms.push(root::OpenedTerm { kind: term.kind, largest: term.largest }).expect("one root term per stated term");
    }
    root::WorkerStatement {
        wires: wires.into_boxed(),
        output: statement.output,
        terms: terms.into_boxed(),
        jobs: statement.jobs.into_boxed(),
    }
}

fn delivery(now: Time, channel: Token, down: host::LinkDown, values: &Values) -> kit::Event {
    let values = values.grants(kit::host::grants(&down), now);
    kit::Event::Down { channel, down, parts: Box::default(), values }
}

impl Workers {
    fn received_guides(
        &mut self,
        channel: Token,
        run: Token,
        attempt: Token,
        bytes: &[u8],
        events: &mut Queue<root::Event>,
    ) {
        if let Some(guides) = crate::translate::guides(bytes, &self.encoding.limits) {
            events.push(root::Event::Worker(root::WorkerInput::Link {
                channel,
                link: root::Link::Decoded(jig_domain_core::engine::host::In::Guides { run, attempt, guides }),
            }));
        } else {
            self.bad_parts = self.bad_parts.saturating_add(1);
        }
    }

    /// Decode application records in this step, discarding and counting a bad set.
    pub fn received(&mut self, channel: Token, up: host::LinkUp, records: &[Part], events: &mut Queue<root::Event>) {
        let parts = match parts(&up, records, &self.encoding.limits) {
            Some(parts) => parts,
            None => {
                self.bad_parts = self.bad_parts.saturating_add(1);
                root::Parts::none()
            }
        };
        events.push(root::Event::Worker(root::WorkerInput::Link { channel, link: root::Link::Up { up, parts } }));
    }
}
/// Decode the answer's named parts; any missing or bad part discards all parts.
#[must_use]
pub fn parts(up: &host::LinkUp, parts: &[Part], limits: &wire::Limits) -> Option<root::Parts> {
    let (work, preparation) = match up {
        host::LinkUp::JobAnswer { answer, .. } => match answer {
            host::JobEnding::Finished { work, .. } => (Some(work), None),
            host::JobEnding::Failed { work, failure, .. } => (
                Some(work),
                match failure {
                    host::JobFailure::Unprepared(host::Preparation::Permanent { resource }) => *resource,
                    host::JobFailure::Unprepared(host::Preparation::Transient)
                    | host::JobFailure::Failed
                    | host::JobFailure::Deadline
                    | host::JobFailure::Result
                    | host::JobFailure::Unstarted
                    | host::JobFailure::Undelivered(_)
                    | host::JobFailure::Cancelled(_) => None,
                },
            ),
            host::JobEnding::Refused(_) => (None, None),
        },
        host::LinkUp::Answer { answer, .. } => match &answer.ending {
            host::Ending::Ended { work, .. } | host::Ending::Parked { work } => (Some(work), None),
            host::Ending::Failed { work, failure, .. } => (
                Some(work),
                match failure {
                    host::Failure::Unprepared(host::Preparation::Permanent { resource }) => *resource,
                    host::Failure::Unprepared(host::Preparation::Transient)
                    | host::Failure::Run(_)
                    | host::Failure::Agent(_)
                    | host::Failure::Cancelled(_) => None,
                },
            ),
            host::Ending::Refused(_) => (None, None),
        },
        host::LinkUp::ListRead { .. }
        // jig/docs/design/domain/engine/fleet.md, A paused worker leaves placement too.
        | host::LinkUp::Guides { .. }
        | host::LinkUp::Paused { .. }
        | host::LinkUp::UsageRead { .. }
        | host::LinkUp::Draining
        | host::LinkUp::Logins { .. }
        | host::LinkUp::SignedOut { .. }
        | host::LinkUp::Piece { .. }
        | host::LinkUp::Background { .. }
        | host::LinkUp::Activity { .. }
        | host::LinkUp::Unauthorized { .. }
        | host::LinkUp::Usage { .. }
        | host::LinkUp::Limited { .. }
        | host::LinkUp::AccountRefused { .. }
        | host::LinkUp::Part { .. }
        | host::LinkUp::Output { .. }
        | host::LinkUp::Turn { .. }
        | host::LinkUp::Ask { .. }
        | host::LinkUp::Call { .. }
        | host::LinkUp::Model { .. } => (None, None),
    };
    let left = match work {
        Some(work) => left(work.left, parts, limits).ok()?,
        None => None,
    };
    let saved = match work {
        Some(work) => saved(work.saved, parts, limits).ok()?,
        None => None,
    };
    let preparation = preparation_part(preparation, parts, limits).ok()?;
    Some(crate::translate::parts(left, saved, preparation))
}
fn bytes(token: Token, parts: &[Part]) -> Option<&[u8]> {
    for part in parts {
        if part.token == token {
            return Some(&part.bytes);
        }
    }
    None
}
fn left(token: Option<Token>, parts: &[Part], limits: &wire::Limits) -> Result<Option<wire::Left>, ()> {
    let Some(token) = token else {
        return Ok(None);
    };
    let mut reader = Reader::new(bytes(token, parts).ok_or(())?);
    let value = wire::Left::decode(limits, &mut reader).or(Err(()))?;
    if !reader.is_empty() {
        return Err(());
    }
    Ok(Some(value))
}
fn saved(token: Option<Token>, parts: &[Part], limits: &wire::Limits) -> Result<Option<wire::Saved>, ()> {
    let Some(token) = token else {
        return Ok(None);
    };
    let mut reader = Reader::new(bytes(token, parts).ok_or(())?);
    let value = wire::Saved::decode(limits, &mut reader).or(Err(()))?;
    if !reader.is_empty() {
        return Err(());
    }
    Ok(Some(value))
}
fn preparation_part(
    token: Option<Token>,
    parts: &[Part],
    limits: &wire::Limits,
) -> Result<Option<wire::Preparation>, ()> {
    let Some(token) = token else {
        return Ok(None);
    };
    let mut reader = Reader::new(bytes(token, parts).ok_or(())?);
    let value = wire::Preparation::decode(limits, &mut reader).or(Err(()))?;
    if !reader.is_empty() {
        return Err(());
    }
    Ok(Some(value))
}
/// Channel bounds, with application parts measured from temper's codecs.
#[must_use]
pub fn limits(settings: &crate::settings::Engine) -> Option<kit::Limits> {
    let limits = derived_limits(settings)?;
    if !valid(&limits) {
        return None;
    }
    Some(limits)
}

fn derived_limits(settings: &crate::settings::Engine) -> Option<kit::Limits> {
    let jig = &settings.jig.limits;
    let wire = crate::translate::limits(&settings.limits)?;
    let largest = temper_protocol_worker_wire::largest(&wire)?;
    let core = jig.core;
    let hub = jig.hub;
    let link = jig.link;
    let ceilings = jig_protocol_worker_wire::CEILINGS;
    let sizes = jig_protocol_worker_wire::sizes::Sizes {
        output_chunk: link.output_chunk_bytes,
        output_room: jig.link_output_room()?,
        application_ask: largest.ask,
        application_answer: largest.answer,
        program_sources: core.fleet.program_sources,
        piece: hub.piece_bytes,
        charter: u32::try_from(hub.charter_bytes).ok()?,
        transcript: u32::try_from(hub.transcript_bytes).ok()?,
        turn: u32::try_from(hub.turn_bytes).ok()?,
        message: core.tasks.message_bytes,
        sender: ceilings.message_sender,
        call_name: u32::try_from(core.fleet.call_name_bytes).ok()?,
        tool_name: ceilings.call_tool,
        call_input: core.call_answer_bytes,
        model_record: temper_service_core::derived::model_record_bytes()?,
        model_refusal: ceilings.model_words_words,
        answer: core.call_answer_bytes,
        result: u32::try_from(hub.outcome_bytes).ok()?,
        detail: hub.detail_bytes,
        grant: crate::values::grant_bytes(
            crate::values::credential_bytes(&settings.jig),
            u32::try_from(wire::Identity::encoded_bound(&wire)?).ok()?,
        )?,
        name: link.name,
        secret: link.secret,
        items: u32::try_from(wire::Items::encoded_bound(&wire)?).ok()?,
        left: largest.left,
        saved: u32::try_from(wire::Saved::encoded_bound(&wire)?).ok()?,
        evidence: u32::try_from(hub.delivery_evidence_bytes).ok()?,
        resource: u32::try_from(wire::Preparation::encoded_bound(&wire)?).ok()?,
        slots: core.fleet.slots,
        calls: hub.run_calls,
        turns: hub.turns,
        inbox: core.tasks.run_inbox,
        answered: core.call_records,
        models: ceilings.bounds_endpoints,
        workstreams: core.fleet.workstreams,
        accounts: core.accounts.accounts,
        credentials: settings.limits.forge.forges,
        facts: link.facts,
    };
    Some(kit::Limits {
        room: jig.io.largest_room(),
        sizes,
        names: link.names,
        workers: core.fleet.workers,
        opening: link.opening,
        chunk: link.chunk,
        handshake: link.handshake,
        hello: link.hello,
        ping: link.ping,
        silence: link.silence,
        stall: link.stall,
    })
}

/// Check the channel's limits independently of the service's containers.
#[must_use]
pub fn valid(limits: &kit::Limits) -> bool {
    // jig's valid() replaces this at the set's repin
    kit::valid(limits)
}

#[cfg(test)]
#[test]
fn channel_limits_accept_stock_and_refuse_zero_handshake() {
    let mut limits = limits(&crate::tests::fixtures::engine()).unwrap();
    assert!(valid(&limits));
    limits.handshake = skein_lib::Duration::ZERO;
    assert!(!valid(&limits));
}

impl Workers {
    /// Construct checked channels from the service's typed settings.
    pub fn configured(settings: &mut crate::settings::Engine, deployment: [u8; 16]) -> Result<Self, Problems> {
        // The host validates these derived bounds against its prepared schema.
        let worker_limits = derived_limits(settings).ok_or(kit::host::invalid(What::Bound))?;
        let mut endpoints =
            List::with_capacity(u32::try_from(settings.jig.llm.endpoints.len()).expect("endpoint count"));
        for endpoint in &settings.jig.llm.endpoints {
            endpoints
                .push(smith_protocol_translate::Endpoint {
                    name: endpoint.name.clone(),
                    number: endpoint.number,
                    dialect: endpoint.dialect,
                })
                .expect("endpoint count");
        }
        let workers = Self::new(
            &settings.jig,
            Encoding {
                limits: crate::translate::limits(&settings.limits).ok_or(kit::host::invalid(What::Bound))?,
                endpoints: smith_protocol_translate::Endpoints::new(endpoints),
                context_routes: crate::assignment::ContextRoutes::configured(&settings.jig.llm.endpoints),
                deployment,
                reply_bytes: settings.jig.limits.core.call_answer_bytes,
                message_bytes: skein_lib::usize_of(settings.jig.limits.core.tasks.message_bytes)
                    .min(usize::try_from(settings.jig.limits.hub.event_bytes).unwrap_or(usize::MAX)),
                forge_reads: temper_engine_smith::ForgeReadBounds {
                    rows: settings.limits.forge.client.rows,
                    answer_bytes: settings.limits.forge.client.answer_bytes,
                },
                charter_bytes: crate::assignment::charter_bound(
                    settings.jig.limits.hub.charter_bytes,
                    settings.agent_charter_bytes,
                ),
            },
            Box::new([]),
            &settings.limits,
            &worker_limits,
            settings.schemas,
        )?;
        Ok(workers)
    }
}

impl Workers {
    #[must_use]
    pub fn encoding(&self) -> &Encoding {
        &self.encoding
    }
    pub fn configured_forges(&mut self, forges: crate::forges::Forges) {
        self.forges = forges;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::fixtures;

    #[test]
    fn engine_start_uses_prepared_wire_texts_without_reparsing() {
        use skein_codec::schema;
        use skein_heap::Span;

        let measure = |schemas| {
            let mut settings = fixtures::engine();
            settings.schemas = schemas;
            let span = Span::start();
            let workers = Workers::configured(&mut settings, fixtures::seeds().deployment).unwrap();
            (workers, span.made())
        };
        let schemas = fixtures::prepared_schemas();
        let (prepared, prepared_allocations) = measure(schemas);
        let (fresh, fresh_allocations) = measure(&[]);
        assert_eq!(prepared.host.component.spoken(), fresh.host.component.spoken());

        // The fresh path parses once to speak each wire and once to own it in the plans.
        let span = Span::start();
        for wire in fresh.host.component.spoken() {
            let spoken = schema::parse(wire.text.as_bytes()).unwrap();
            let owned = Box::new(schema::parse(wire.text.as_bytes()).unwrap());
            assert_eq!(spoken.family_fingerprint().digest(), wire.layout);
            assert_eq!(owned.family_fingerprint().digest(), wire.layout);
        }
        assert_eq!(fresh_allocations - prepared_allocations, span.made());
    }

    #[test]
    fn engine_start_refuses_an_over_ceiling_payload_with_or_without_prepared_wires() {
        let mut settings = fixtures::engine();
        let mut payload = crate::translate::limits(&settings.limits).unwrap();
        payload.reds_reds = wire::CEILINGS.reds_reds.checked_add(1).unwrap();
        assert!(wire::check_limits(&payload).is_err());
        settings.limits.forge.branch_reds = payload.reds_reds;
        for schemas in [fixtures::prepared_schemas(), &[]] {
            settings.schemas = schemas;
            assert_eq!(
                Workers::configured(&mut settings, fixtures::seeds().deployment).err(),
                Some(kit::host::invalid(What::Bound)),
            );
        }
    }

    #[test]
    fn engine_start_refuses_a_kind_outside_its_link_room_with_or_without_prepared_wires() {
        use jig_protocol_worker_wire::{Kind, sizes};

        let mut settings = fixtures::engine();
        let stock = derived_limits(&settings).unwrap();
        let room = sizes::largest_body(&stock.sizes, Kind::Asked).unwrap().checked_add(8).unwrap();
        settings.jig.limits.io.output = room;
        assert!(kit::valid(&derived_limits(&settings).unwrap()));
        settings.jig.limits.io.output = room.checked_sub(1).unwrap();
        let short = derived_limits(&settings).unwrap();
        let schema = kit::limits::schema(&short).expect("the kinds' table builds within its codec limits");
        assert!(!kit::limits::valid_with_schema(&short, &schema), "a required kind cannot fit the link's room");
        for schemas in [fixtures::prepared_schemas(), &[]] {
            settings.schemas = schemas;
            assert_eq!(
                Workers::configured(&mut settings, fixtures::seeds().deployment).err(),
                Some(kit::host::invalid(What::Bound)),
            );
        }
    }

    #[test]
    fn a_hello_forwards_a_nonzero_configured_worker_position() {
        let mut service = fixtures::started();
        let channel = Token::new(7);
        let hello = jig_domain_link::Hello {
            fresh: false,
            application: Box::new([]),
            reads_usage: true,
            models: false,
            jobs: Box::default(),
            slots: 1,
            stop_bound: skein_lib::Duration::from_millis(100),
            workstreams: Box::new([]),
            hosting: Box::new([]),
            bounds: fixtures::worker_agent().bounds,
        };
        let mut events = Queue::uncapped();
        service.engine.as_mut().expect("engine").workers.down(
            Time::ZERO,
            kit::Event::Workers(fixtures::opening_workers()),
            &mut events,
        );
        service
            .engine
            .as_mut()
            .expect("engine")
            .workers
            .route(kit::host::Output::Hello { channel, worker: 1, hello }, &mut events);
        let Some(root::Event::Worker(root::WorkerInput::Link {
            channel: forwarded_channel,
            link: root::Link::Hello { worker, .. },
        })) = events.pop()
        else {
            panic!("hello reaches the root");
        };
        assert_eq!((forwarded_channel, worker), (channel, 1));
    }
}
