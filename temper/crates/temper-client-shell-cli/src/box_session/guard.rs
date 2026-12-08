//! Check the pinned publication at the shared kernel boundary of both ctl transports
//! (temper/docs/design/protocol/setup/box-connect.md, 2). This driver adapter
//! checks the filesystem; the wrapped step machines only see kernel records.
use super::probe::Probe;
use crate::host::OneShot;
use skein_io::kernel::{Complete, Error, Exit, Op, Submit};
use skein_lib::{Duration, Queue, Time, Wall};
use skein_shell::{Clock, Host, Kernel, Now, Turns, Wait};
use temper_shell::box_connect::Lease;

// Even a wait on an otherwise idle stream ends when its publication is withdrawn.
const CHECK_EVERY: Duration = Duration::from_millis(250);

pub(super) enum Work<'a> {
    Call(&'a mut OneShot),
    Probe(&'a mut Probe),
}

impl Work<'_> {
    fn stop(&mut self, now: Time) {
        match self {
            Self::Call(call) => call.publication_changed(),
            Self::Probe(probe) => probe.stop(now),
        }
    }

    fn admits_network(&self) -> bool {
        match self {
            Self::Call(call) => call.box_running(),
            Self::Probe(probe) => !probe.closing(),
        }
    }

    fn host(&self) -> &dyn Host {
        match self {
            Self::Call(call) => *call,
            Self::Probe(probe) => *probe,
        }
    }

    fn host_mut(&mut self) -> &mut dyn Host {
        match self {
            Self::Call(call) => *call,
            Self::Probe(probe) => *probe,
        }
    }
}

pub(super) fn drive(lease: &Lease, turns: &mut impl Turns, work: Work<'_>) -> Result<Exit, String> {
    run(Some(lease), turns, work)
}

pub(super) fn drive_bound(turns: &mut impl Turns, call: &mut OneShot) -> Result<Exit, String> {
    run(None, turns, Work::Call(call))
}

fn run(lease: Option<&Lease>, turns: &mut impl Turns, work: Work<'_>) -> Result<Exit, String> {
    let mut guarded = Guarded { lease, work, error: None, again: Time::ZERO, now: Time::ZERO };
    let exit = skein_shell::drive_with(turns, &mut guarded);
    if let Some(error) = guarded.error {
        return Err(error);
    }
    if let Some(lease) = guarded.lease() {
        lease.check()?;
    }
    Ok(exit)
}

struct Guarded<'a, 'b> {
    lease: Option<&'a Lease>,
    work: Work<'b>,
    error: Option<String>,
    again: Time,
    now: Time,
}

impl Guarded<'_, '_> {
    fn lease(&self) -> Option<&Lease> {
        self.lease.or_else(|| match &self.work {
            Work::Call(call) => call.box_lease(),
            Work::Probe(_) => None,
        })
    }

    fn abort(&mut self, why: String) {
        if self.error.is_none() {
            self.error = Some(why);
            self.work.stop(self.now);
        }
    }

    fn check(&mut self) {
        if self.error.is_none()
            && let Some(lease) = self.lease()
            && let Err(why) = lease.check()
        {
            self.abort(why);
        }
    }
}

fn network(op: &Op) -> bool {
    matches!(op, Op::Socket { .. } | Op::Connect { .. } | Op::Send { .. })
}

fn validate(lease: Option<&Lease>, queue: &Queue<Submit>) -> Result<(), String> {
    for submit in queue.iter().filter(|submit| network(&submit.kind)) {
        let lease = lease.ok_or("the Box call tried to open a transport without a live publication")?;
        lease.check()?;
        if let Op::Connect { addr, .. } = submit.kind
            && addr != lease.address()
        {
            return Err("the client tried to connect outside the selected Box".into());
        }
    }
    Ok(())
}

impl Host for Guarded<'_, '_> {
    fn iterate(&mut self, now: Time, wall: Wall) {
        self.now = now;
        if now >= self.again {
            self.check();
            self.again = now.saturating_add(CHECK_EVERY);
        }
        self.work.host_mut().iterate(now, wall);
    }

    fn drain(&mut self) {
        self.work.host_mut().drain();
        if self.lease.is_none() && matches!(&self.work, Work::Call(call) if call.box_manual()) {
            return;
        }
        // Validate again on every submission, including a short-send continuation
        // and any records the previous kernel turn had no room for. The phase is
        // after Connect completes and before the first Send reaches the kernel.
        if self.error.is_none() && self.work.admits_network() {
            let (lease, submissions) = match &mut self.work {
                Work::Call(call) => {
                    let (pinned, submissions) = call.box_guard_submission();
                    (self.lease.or(pinned), submissions)
                }
                Work::Probe(probe) => (self.lease, probe.submissions()),
            };
            match validate(lease, submissions) {
                Ok(()) => return,
                Err(why) => self.abort(why),
            }
        }
        // If any check failed, not even earlier validated operations from this
        // batch reach the kernel. A settled probe also admits nothing further.
        for _ in 0..self.work.host_mut().submissions().len() {
            let submit = self.work.host_mut().submissions().pop().expect("counted submissions");
            if network(&submit.kind) {
                // The operation has not entered the kernel. Complete it as failed
                // so the owner's normal teardown still closes its descriptors.
                self.work.host_mut().completions().push(Complete {
                    op: submit.op,
                    kind: submit.kind,
                    result: Err(Error::Unreachable),
                });
            } else {
                self.work.host_mut().submissions().push(submit);
            }
        }
    }

    fn completions(&mut self) -> &mut Queue<Complete> {
        self.work.host_mut().completions()
    }

    fn submissions(&mut self) -> &mut Queue<Submit> {
        self.work.host_mut().submissions()
    }

    fn work_pending(&self, now: Time) -> bool {
        self.work.host().work_pending(now)
    }

    fn next_mechanism_deadline(&self) -> Option<Time> {
        self.work.host().next_mechanism_deadline()
    }

    fn next_policy_deadline(&self) -> Option<Time> {
        let host = self.work.host().next_policy_deadline();
        if self.error.is_none() && self.lease().is_some() {
            Some(host.map_or(self.again, |at| at.min(self.again)))
        } else {
            host
        }
    }

    fn is_empty(&self) -> bool {
        self.work.host().is_empty()
    }

    fn exit(&self) -> Option<Exit> {
        self.work.host().exit()
    }

    fn operations(&self) -> u32 {
        self.work.host().operations()
    }
}

pub(super) struct Native<'a> {
    pub(super) kernel: &'a mut Kernel,
    pub(super) clock: &'a Clock,
}

impl Turns for Native<'_> {
    fn reap(&mut self, out: &mut Queue<Complete>) {
        self.kernel.reap(out);
    }

    fn now(&self) -> Now {
        self.clock.now()
    }

    fn until(&self, deadline: Option<Time>) -> Option<Time> {
        self.clock.until(deadline)
    }

    fn in_flight(&self) -> u32 {
        self.kernel.in_flight()
    }

    fn submit(&mut self, records: &mut Queue<Submit>, wait: Wait) {
        self.kernel.submit(records, wait);
    }
}
