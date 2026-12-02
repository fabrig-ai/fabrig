//! The store-only part of `temper-box serve` on the world's kernel (temper/docs/design/protocol/configuration/limit-settings.md, 3).
use super::History;
use crate::referee::Capture;
use skein_fake_machine::Machine;
use skein_io::kernel::{Complete, Fd, Submit};
use skein_lib::Queue;
use skein_shell::{Now, Wait};
use skein_sim::{Pid, Sim};
use temper_engine_service::{
    limit_settings::{LimitInputs, LimitSettings},
    store::Store,
};
use temper_engine_shell::testing::{LimitsIo, rehearse_opening};
use temper_playground::{
    documents,
    programs::{self, Harness},
};

pub(super) struct Opening {
    root: Fd,
    inputs: LimitInputs,
    store: Store,
}

pub(super) struct Opened {
    pub(super) store: Store,
    pub(super) settings: LimitSettings,
    pub(super) capture: Capture,
}

impl Opening {
    pub(super) fn new(root: Fd, service: &mut temper_service::Service) -> Self {
        let parameters = programs::parameters();
        let mut document = parameters.deployment.as_ref().clone();
        let given = History::given(&document);
        documents::settings::strip_models(&mut document);
        document.as_object_mut().expect("deployment document").remove("world_settings");
        let bytes = serde_json::to_vec(&document).expect("deployment bytes");
        let inputs = LimitInputs::new(
            &bytes,
            &jig_protocol_config::Directories::working(),
            &History::files(),
            Some(&History::agent_settings().declaration()),
            &History::seeds(parameters.seed),
            &given,
            true,
            Some((&document.jig, &document.limits)),
        );
        let engine = service.engine_component();
        let mut store = Store::for_limits(&inputs, engine.domain().models()).expect("stock-sized opening store");
        store.prepared_schemas(programs::prepared_schemas());
        // The playground factory has not submitted any I/O. Use its same root
        // for the pre-open, and replace its unstepped store at handoff.
        store.adopt(root, crate::testing::USER).expect("deployment root");
        Self { root, inputs, store }
    }

    pub(super) fn run(self, sim: &mut Sim, pid: Pid, machine: &mut Machine) -> Opened {
        let mut io = OpeningIo { sim, pid, machine, capture: Capture::default() };
        io.capture.root(self.root);
        let began = io.sim.now();
        // open_limits selects a real ring. Its testing seam uses the same
        // opened/resolved functions with this world's kernel, before any host steps.
        let mut diagnostics = Vec::new();
        let opening = rehearse_opening(self.store, &mut io, began, self.inputs, None, &mut diagnostics)
            .expect("box store opening");
        assert!(diagnostics.is_empty(), "box limit settings: {}", String::from_utf8_lossy(&diagnostics));
        Opened {
            store: opening.store,
            settings: opening.settings.expect("opened store's settings"),
            capture: io.capture,
        }
    }
}

struct OpeningIo<'a> {
    sim: &'a mut Sim,
    pid: Pid,
    machine: &'a mut Machine,
    capture: Capture,
}
impl LimitsIo for OpeningIo<'_> {
    fn now(&self) -> Now {
        Now { now: self.sim.now(), wall: self.sim.wall() }
    }
    fn reap(&mut self, completions: &mut Queue<Complete>) {
        assert!(completions.is_empty());
        let mut arrived = Queue::uncapped();
        self.sim.reap(self.pid, &mut arrived);
        while let Some(complete) = arrived.pop() {
            self.capture.complete(&complete);
            completions.push(complete);
        }
    }
    fn in_flight(&self) -> u32 {
        self.sim.in_flight(self.pid)
    }
    fn submit(&mut self, submissions: &mut Queue<Submit>, wait: Wait) {
        for submit in submissions.iter() {
            self.capture.pending(&submit.kind);
        }
        self.sim.submit(self.pid, submissions);
        skein_fake_machine::serve(self.machine, self.sim);
        if self.sim.ready(self.pid) == 0 {
            match wait {
                Wait::No => {}
                Wait::Forever => assert!(self.sim.advance(), "opening waits for an effect"),
                Wait::Until(at) => self.sim.advance_to(self.sim.next_due().map_or(at, |due| due.min(at))),
            }
        }
    }
}
