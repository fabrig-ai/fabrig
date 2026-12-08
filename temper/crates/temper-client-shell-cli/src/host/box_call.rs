//! Bound calls keep the owner probe on the ctl loop, but give it no root or kept records.
//! See temper/docs/design/protocol/setup/box-connect.md, 3.
use super::{Invocation, OneShot, Parsed, Startup, root};
use crate::{
    bound::BoundDirectory,
    box_session::{Admitted, Call},
};
use skein_io::{
    Addr,
    kernel::{Complete, Fd, Op, Submit},
};
use skein_lib::{Queue, Time, Token, Wall};
use skein_shell::Host;
use std::path::{Path, PathBuf};
use temper_shell::box_connect::Lease;

const PROBE: u64 = 1 << 60;

pub(super) struct Selection {
    path: PathBuf,
    state: Option<PathBuf>,
}

pub(super) fn is_probe(complete: &Complete) -> bool {
    complete.op.raw() & PROBE != 0
}

impl OneShot {
    pub(crate) fn for_box(
        invocation: Invocation,
        startup: Startup,
        files: Vec<(u8, Fd)>,
        directory: BoundDirectory,
    ) -> Result<Self, jig_client::Unusable> {
        let mut host =
            Self::build(Some(invocation), startup.call_startup(), Some(startup), files, root::CallStyle::Shell)?;
        host.directory.select_box();
        assert!(matches!(host.call, Some(Parsed::Call { .. })), "an argv call already has a class");
        host.bound = Some(Box::new(Call::new(directory)));
        Ok(host)
    }

    pub(crate) fn classify_after_decode(&mut self, path: &Path, state: Option<PathBuf>) {
        assert!(matches!(self.call, Some(Parsed::File { .. })), "deferred directory for --call");
        self.box_selection = Some(Box::new(Selection { path: path.into(), state }));
    }

    pub(crate) fn box_manual(&self) -> bool {
        self.box_selection.is_none() && self.bound.is_none()
    }

    pub(crate) fn box_running(&self) -> bool {
        self.status.is_none()
    }

    pub(crate) fn box_lease(&self) -> Option<&Lease> {
        self.bound.as_deref().and_then(Call::lease)
    }

    pub(crate) fn box_guard_submission(&mut self) -> (Option<&Lease>, &mut Queue<Submit>) {
        (self.bound.as_deref().and_then(Call::lease), &mut self.submit)
    }

    pub(super) fn box_preparing(&self) -> bool {
        self.box_selection.is_some() || self.bound.as_ref().is_some_and(|bound| !bound.admitted())
    }

    pub(super) fn box_complete(&mut self, mut complete: Complete) {
        complete.op = Token::new(complete.op.raw() & !PROBE);
        if let Op::Cancel { target } = &mut complete.kind {
            *target = Token::new(target.raw() & !PROBE);
        }
        self.bound
            .as_deref_mut()
            .and_then(Call::probe_mut)
            .expect("owner probe completion")
            .completions()
            .push(complete);
    }

    pub(super) fn box_progress(&mut self, now: Time, wall: Wall) {
        let class = matches!(self.call, Some(Parsed::Call { .. })).then_some(self.class);
        if self.status.is_none()
            && let Some(class) = class
            && let Some(selection) = self.box_selection.take()
        {
            match crate::start::classify_directory(&selection.path, selection.state, Some(class)) {
                Ok(Some(directory)) => {
                    self.directory.select_box();
                    self.bound = Some(Box::new(Call::new(directory)));
                    self.box_class();
                }
                Ok(None) => self.prepare_start(),
                Err(why) => self.fail(why.as_bytes()),
            }
        }
        let Some(bound) = &mut self.bound else { return };
        let result = bound.progress(class, self.status.is_some(), now, wall);
        if let Some(probe) = bound.probe_mut() {
            Self::publish(probe.submissions(), PROBE, &mut self.submit);
        }
        match result {
            Ok(None) => (),
            Err(why) => self.fail(why.as_bytes()),
            Ok(Some(Admitted::Pending(records))) => {
                let json = matches!(self.call, Some(Parsed::Call { json: true, .. }));
                let printed = crate::pending::print(records, json);
                self.output.push(false, printed.stdout);
                self.finish(printed.status, false);
            }
            Ok(Some(Admitted::Online(bearer))) => {
                let addr = bound.lease().expect("admitted online call").address();
                self.directory.engine = Some(Addr::Ip(addr));
                self.directory.address = Some(format!("http://{addr}").into_bytes().into_boxed_slice());
                self.directory.token = Some(bearer);
                self.prepare_start();
            }
            Ok(Some(Admitted::Offline)) => self.prepare_start(),
        }
    }

    pub(super) fn box_class(&mut self) {
        self.waiting =
            if self.class == super::Class::Wait { super::Waiting::Condition } else { super::Waiting::Answer };
        self.act = if self.class == super::Class::Act { super::Act::NotSent } else { super::Act::None };
    }

    pub(super) fn box_work_pending(&self, now: Time) -> bool {
        self.bound.as_ref().is_some_and(|bound| {
            if let Some(probe) = bound.probe() {
                probe.work_pending(now)
            } else {
                self.status.is_none()
                    && !bound.admitted()
                    && matches!(self.call, Some(Parsed::Call { .. }))
                    && bound.retry().is_none_or(|at| now >= at)
            }
        })
    }

    pub(super) fn box_mechanism_deadline(&self) -> Option<Time> {
        self.bound.as_deref().and_then(Call::probe).and_then(Host::next_mechanism_deadline)
    }

    pub(super) fn box_policy_deadline(&self) -> Option<Time> {
        let bound = self.bound.as_ref()?;
        bound.retry().or_else(|| bound.probe().and_then(Host::next_policy_deadline))
    }

    pub(super) fn box_release_directory(&mut self) {
        if self.status.is_some()
            && self.directory.is_empty()
            && self.signing.as_ref().is_none_or(super::Signing::is_empty)
            && let Some(bound) = &mut self.bound
            && bound.probe().is_none()
        {
            bound.release_directory();
        }
    }

    pub(super) fn box_sign_out_keep(&mut self) {
        if self.box_signing_out.is_some() && self.root.client().link().state == jig_client::Link::SignedOut {
            match self.bound.as_ref().expect("bound sign-out").clear_bearer() {
                Ok(()) => self.finish(0, false),
                Err(why) => self.fail(why.as_bytes()),
            }
        }
    }
}
