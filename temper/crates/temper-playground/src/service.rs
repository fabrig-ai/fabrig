//! The service's host and observation hooks (temper/docs/design/playground.md, 3–4).
use crate::{
    programs::{Harness, Parameters},
    story::Links,
};
use skein_io::kernel::{Complete, Exit, Fd, Submit};
use skein_lib::{Env, Queue, Secret, Time, Token, Wall};
use skein_shell::Host;
use skein_sim_world::Inherited;

use std::{
    collections::BTreeSet,
    io::Write,
    ops::{Deref, DerefMut},
};

pub(crate) const LAID_EXIT: Exit = Exit::Code(75);

/// A harness owns every capture, wire, commit, cut and reserved listener here.
pub trait Observe: Sized {
    fn started(root: Fd, inherited: &Inherited) -> Self;
    /// Return a completion to the service, or consume one owned by a reserved listener.
    fn complete(&mut self, complete: Complete, _service: &mut temper_service::Service) -> Option<Complete> {
        Some(complete)
    }
    /// Observe completed store operations, then optionally run a reserved listener.
    /// Return true to replace the service's iteration on this turn.
    fn before_iterate(&mut self, _service: &mut temper_service::Service, _now: Time, _wall: Wall) -> bool {
        false
    }
    fn submitted(&mut self, _submit: &Submit) {}
    /// Submission counts and cut checks belong to the observer.
    fn after_iterate(&mut self, _service: &mut temper_service::Service, _submitted: u32) {}
    fn drain(&mut self, _service: &mut temper_service::Service, _now: Time) {}
    /// Override a scenario's handover answer; None reads the fake disk.
    fn handover_read(
        &mut self,
        _read: &temper_service::HandoverRead,
    ) -> Option<Result<Option<Secret>, temper_service::HandoverUnread>> {
        None
    }
    fn handover_removed(&mut self, _remove: &temper_service::HandoverRemoval) -> Option<Result<(), i32>> {
        None
    }
    /// A reserved listener can replace the service's readiness.
    fn work_pending(&self, _now: Time) -> Option<bool> {
        None
    }
    fn state_digest(&self, _service: &temper_service::Service) -> Option<[u8; 32]> {
        None
    }
}
impl Observe for () {
    fn started(_root: Fd, _inherited: &Inherited) -> Self {}
    fn drain(&mut self, service: &mut temper_service::Service, _now: Time) {
        // The modeled shell has no operator diagnostics stream, but still takes its notes.
        while service.notes().pop().is_some() {}
    }
}

/// Service state available to the harness through `ServiceHost`'s dereference.
pub struct ServiceState<H: Harness> {
    pub service: temper_service::Service,
    pub observer: H::Service,
    pub parameters: Parameters,
    in_flight: BTreeSet<Token>,
    now: Time,
    output_failed: bool,
}
/// The service, with an optional world printer for standard output.
pub struct ServiceHost<H: Harness> {
    state: ServiceState<H>,
}
impl<H: Harness> ServiceHost<H> {
    #[must_use]
    pub fn new(service: temper_service::Service, observer: H::Service, parameters: Parameters) -> Self {
        Self {
            state: ServiceState {
                service,
                observer,
                parameters,
                in_flight: BTreeSet::new(),
                now: Time::ZERO,
                output_failed: false,
            },
        }
    }
}
impl<H: Harness> Deref for ServiceHost<H> {
    type Target = ServiceState<H>;
    fn deref(&self) -> &Self::Target {
        &self.state
    }
}
impl<H: Harness> DerefMut for ServiceHost<H> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.state
    }
}
impl<H: Harness> Host for ServiceHost<H> {
    fn state_digest(&self) -> Option<[u8; 32]> {
        self.state.state_digest()
    }
    fn drain(&mut self) {
        self.state.drain();
    }
    fn iterate(&mut self, now: Time, wall: Wall) {
        self.state.iterate(now, wall);
    }
    fn completions(&mut self) -> &mut Queue<Complete> {
        self.state.completions()
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        self.state.submissions()
    }
    fn work_pending(&self, now: Time) -> bool {
        self.state.work_pending(now)
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        self.state.next_mechanism_deadline()
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        self.state.next_policy_deadline()
    }
    fn is_empty(&self) -> bool {
        self.state.is_empty()
    }
    fn exit(&self) -> Option<Exit> {
        self.state.exit()
    }
    fn operations(&self) -> u32 {
        self.state.operations()
    }
}
impl<H: Harness> Host for ServiceState<H> {
    fn state_digest(&self) -> Option<[u8; 32]> {
        self.observer.state_digest(&self.service)
    }
    fn drain(&mut self) {
        place_io(&mut self.service, &self.parameters);
        if let Some(lay) = self.service.take_lay() {
            let mut forge = self.parameters.forge.forge.borrow_mut();
            if self.parameters.lay_attempted.replace(true) && lay.site.name.as_ref() == b"whiteboard" {
                crate::stories::reseed_whiteboard_forge(&self.parameters, &mut forge);
            }
            let env = Env { now: self.now, wall: lay.now, limits: forge.config.clone() };
            self.service.lay(lay_playground(&mut forge.domain, &env, lay));
            #[cfg(not(target_arch = "wasm32"))]
            crate::timing::mark(crate::timing::Mark::SubmittedRows, Some(self.now));
        }
        while let Some(read) = self.service.take_handover_read() {
            let answer = self
                .observer
                .handover_read(&read)
                .unwrap_or_else(|| read_handover(&mut self.parameters.disk.borrow_mut(), &read));
            self.service.handover_read(read.forge, read.run, answer);
        }
        while let Some(remove) = self.service.take_handover_removal() {
            let answer = self.observer.handover_removed(&remove).unwrap_or(Ok(()));
            self.service.handover_removed(remove.forge, remove.run, answer);
        }
        if self.parameters.links == Links::Print {
            let output = self.parameters.output.as_mut().expect("Links::Print has a standard output");
            while let Some(link) = self.service.links().pop() {
                if output.write_all(&link).and_then(|()| output.write_all(b"\n")).is_err() {
                    self.output_failed = true;
                    self.service.shutdown();
                    break;
                }
            }
        }
        self.observer.drain(&mut self.service, self.now);
        #[cfg(not(target_arch = "wasm32"))]
        if crate::timing::enabled() {
            crate::timing::service(&self.service, self.now);
        }
    }
    fn iterate(&mut self, now: Time, wall: Wall) {
        self.now = now;
        for _ in 0..self.service.completions().len() {
            let complete = self.service.completions().pop().expect("completion count");
            assert!(self.in_flight.remove(&complete.op), "completion has an operation in flight");
            if let Some(complete) = self.observer.complete(complete, &mut self.service) {
                self.service.completions().push(complete);
            }
        }
        if !self.observer.before_iterate(&mut self.service, now, wall) {
            temper_service::iterate(&mut self.service, now, wall);
        }
        for submit in self.service.submissions().iter() {
            assert!(self.in_flight.insert(submit.op), "one operation per token");
            self.observer.submitted(submit);
        }
        let submitted = self.service.submissions().len();
        self.observer.after_iterate(&mut self.service, submitted);
    }
    fn completions(&mut self) -> &mut Queue<Complete> {
        self.service.completions()
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        self.service.submissions()
    }
    fn work_pending(&self, now: Time) -> bool {
        self.observer.work_pending(now).unwrap_or_else(|| self.service.work_pending(now))
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        self.service.next_deadline()
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        self.service.next_policy_deadline()
    }
    fn is_empty(&self) -> bool {
        self.service.is_empty()
    }
    fn exit(&self) -> Option<Exit> {
        self.service.is_empty().then(|| match self.service.end() {
            Some(temper_service::End::Engine(temper_service::EngineEnd::Laid)) => LAID_EXIT,
            Some(temper_service::End::Engine(temper_service::EngineEnd::Drained)) if !self.output_failed => {
                Exit::Code(0)
            }
            _ => Exit::Code(1),
        })
    }
    fn operations(&self) -> u32 {
        self.service.operations()
    }
}
/// Read exactly the handover's fake path, bounded before allocating its contents.
///
/// # Errors
/// Returns the same closed private-file refusals as the shipped host.
pub fn read_handover(
    disk: &mut skein_fake_machine::Machine,
    read: &temper_service::HandoverRead,
) -> Result<Option<Secret>, temper_service::HandoverUnread> {
    use skein_fake_machine::{How, Is, Refusal};
    use skein_io::file::Unsafe;
    use temper_service::HandoverUnread;
    if read.forge == 0 {
        // The world supplies the kernel's random-source result at the same shell boundary.
        crate::machine::lay_handover(disk, &read.path, crate::documents::KEY);
    }
    let (index, path) = crate::machine::path(&read.path);
    let root = disk.reopen_root(index);
    let opened = disk.open(root, path, How::ReadNoFollow);
    disk.close(root);
    let file = match opened {
        Ok(file) => file,
        Err(Refusal::NotFound) => return Ok(None),
        Err(Refusal::IsADirectory | Refusal::NotAFile) => return Err(HandoverUnread::NotAFile),
        Err(Refusal::Loop) => return Err(HandoverUnread::Unsafe(Unsafe::Link)),
        Err(why) => return Err(HandoverUnread::Kernel(errno(why))),
    };
    let stat = disk.stat(file);
    let result = if stat.is != Is::File {
        Err(HandoverUnread::NotAFile)
    } else if stat.owner != 1000 {
        Err(HandoverUnread::Unsafe(Unsafe::Owner { found: stat.owner, expected: 1000 }))
    } else if stat.mode & 0o077 != 0 {
        Err(HandoverUnread::Unsafe(Unsafe::Mode(stat.mode & 0o077)))
    } else if stat.links != 1 {
        Err(HandoverUnread::Unsafe(Unsafe::Links(stat.links)))
    } else if stat.size > u64::from(read.max) {
        Err(HandoverUnread::TooLarge)
    } else {
        disk.read(file, 0, read.max)
            .map(|bytes| {
                let bytes = bytes.strip_suffix(b"\n").unwrap_or(&bytes);
                Some(Secret::new(bytes.into()))
            })
            .map_err(|why| HandoverUnread::Kernel(errno(why)))
    };
    disk.close(file);
    result
}
fn errno(why: skein_fake_machine::Refusal) -> i32 {
    use skein_fake_machine::Refusal;
    match why {
        Refusal::Held => 11,
        Refusal::NotFound => 2,
        Refusal::Exists => 17,
        Refusal::NotADirectory => 20,
        Refusal::IsADirectory => 21,
        Refusal::NotEmpty => 39,
        Refusal::Permission => 13,
        Refusal::NoSpace => 28,
        Refusal::Loop => 40,
        Refusal::NameTooLong => 36,
        Refusal::Escape => 18,
        Refusal::NotAFile | Refusal::Beneath | Refusal::NotALink => 22,
    }
}

fn lay_playground(
    domain: &mut skein_fake_forge_domain::Domain,
    env: &Env<skein_fake_forge_domain::Config>,
    lay: temper_engine_service_vocabulary::Lay,
) -> Result<temper_engine_service_vocabulary::Laid, temper_engine_service_vocabulary::LayRefusal> {
    #[cfg(not(target_arch = "wasm32"))]
    if crate::timing::enabled() && lay.site.name.as_ref() == b"whiteboard" {
        return crate::timing::lay(domain, env, lay);
    }
    if temper_fake::laid::is_widget(&lay.site) {
        return temper_fake::laid::playground(domain, env, &lay.deployment, *lay.site, lay.now);
    }
    // The process's one expanded screenplay, which each start of a numbered forge reads too.
    let screenplay = crate::stories::whiteboard_screenplay();
    temper_fake::laid::playground_from(screenplay, domain, env, &lay.deployment, *lay.site, lay.now)
}

fn place_io(service: &mut temper_service::Service, parameters: &Parameters) {
    use temper_forge_setup::{
        machine::BoxKind,
        place::{File, Place},
    };
    use temper_service::PlaceIo;
    let mut disk = parameters.disk.borrow_mut();
    let engine = service.engine_component();
    while let Some(io) = engine.take_place_io() {
        match io {
            PlaceIo::Choose { request } => engine.place_port(request, Some(parameters.deployment.forge.port())),
            PlaceIo::Write { forge, setup, directories } => {
                let path = directories
                    .join(
                        jig_protocol_config::Directory::Data,
                        &temper_forge_setup::setup_file::path(forge, setup.kind()),
                    )
                    .expect("world setup path");
                crate::machine::lay_handover(&mut disk, &path, &temper_forge_setup::setup_file::encode(&setup));
                if setup.kind() == BoxKind::Fake
                    && parameters.standing_forge
                    && let Some(demo) = crate::documents::playground(&parameters.deployment)
                {
                    let entry =
                        setup.entry(forge, &directories, Some(demo.story.repository())).expect("numbered fake entry");
                    let handover = Place { directory: entry.directory, user: Box::new([]) }.path(File::AdminToken);
                    crate::machine::lay_handover(&mut disk, &handover, &crate::stories::admin_token(parameters.seed));
                }
                engine.place_file(forge, Ok(*setup));
            }
            PlaceIo::Read { forge, kind, directories } => {
                let path = directories
                    .join(jig_protocol_config::Directory::Data, &temper_forge_setup::setup_file::path(forge, kind))
                    .expect("world setup path");
                let read = temper_service::HandoverRead { forge, run: skein_lib::Token::new(0), path, max: 65536 };
                let file = read_handover(&mut disk, &read)
                    .ok()
                    .flatten()
                    .and_then(|bytes| temper_forge_setup::setup_file::decode(bytes.expose(), &directories).ok())
                    .ok_or_else(|| b"world setup file unreadable".as_slice().into());
                engine.place_file(forge, file);
            }
        }
    }
}
