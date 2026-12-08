//! Ordinary ctl admission (temper/docs/design/protocol/setup/box-connect.md, 3).
use super::{Error, probe::Probe};
use crate::{arguments::Class, bound::BoundDirectory, limits};
use jig_client::Record;
use skein_lib::{Secret, Time, Wall};
use skein_shell::Host;
use temper_shell::box_connect::Lease;

pub(crate) const SIGNED_OUT: &str = "the Box ctl directory is not signed in; rerun temper box connect PROGRAM";

pub(crate) enum Admitted {
    Offline,
    Pending(Vec<Record>),
    Online(Secret),
}

/// The checked directory is kept through all its effects, but the live lease
/// stays pinned until even the last output and socket have drained.
pub(crate) struct Call {
    directory: Option<BoundDirectory>,
    lease: Option<Lease>,
    check: Option<Check>,
    lock_until: Option<Time>,
    retry: Option<Time>,
    admitted: bool,
}

struct Check {
    probe: Probe,
    bearer: Secret,
}

impl Call {
    pub(crate) fn new(directory: BoundDirectory) -> Self {
        Self { directory: Some(directory), lease: None, check: None, lock_until: None, retry: None, admitted: false }
    }

    pub(crate) fn admitted(&self) -> bool {
        self.admitted
    }

    pub(crate) fn directory(&self) -> &BoundDirectory {
        self.directory.as_ref().expect("directory kept through its effects")
    }

    pub(crate) fn lease(&self) -> Option<&Lease> {
        self.lease.as_ref()
    }

    pub(crate) fn probe(&self) -> Option<&impl Host> {
        self.check.as_ref().map(|check| &check.probe)
    }

    pub(crate) fn probe_mut(&mut self) -> Option<&mut impl Host> {
        self.check.as_mut().map(|check| &mut check.probe)
    }

    fn begin(&mut self, class: Class, now: Time) -> Result<Option<Admitted>, String> {
        if let Some(why) = class.box_refusal() {
            return Err(why.into());
        }
        if class == Class::Pending {
            return self.directory().records(limits::native().connections.body_bytes).map(Admitted::Pending).map(Some);
        }
        if matches!(class, Class::Help | Class::SettingsUpgrade) {
            self.directory().check()?;
            return Ok(Some(Admitted::Offline));
        }
        if class.locks() {
            if self.retry.is_some_and(|at| now < at) {
                return Ok(None);
            }
            let until = *self.lock_until.get_or_insert_with(|| now.saturating_add(limits::LOCK));
            if now >= until {
                return Err("DIRECTORY is busy with another call".into());
            }
            if !self.directory.as_mut().expect("directory waiting for lock").admit_writer()? {
                self.retry = Some(now.saturating_add(limits::LOCK_TRY).min(until));
                return Ok(None);
            }
        }
        self.retry = None;
        let saved = self.directory().authorization()?.ok_or(SIGNED_OUT)?;
        let bearer = saved.bearer.ok_or(SIGNED_OUT)?;
        let binding = self.directory().binding();
        let lease = Lease::open(binding.data())?;
        if lease.deployment() != binding.deployment() || lease.data() != binding.data() {
            return Err(
                "the live Box does not match this ctl directory's deployment; rerun temper box connect PROGRAM".into(),
            );
        }
        let probe = Probe::owner(lease.address(), now.saturating_add(limits::DEADLINE), &bearer, Some(saved.party));
        self.lease = Some(lease);
        self.check = Some(Check { probe, bearer });
        Ok(None)
    }

    /// Run the same empty, typed probe as setup, alongside the invocation's
    /// input and signal handling on the one kernel loop.
    pub(crate) fn progress(
        &mut self,
        class: Option<Class>,
        closing: bool,
        now: Time,
        wall: Wall,
    ) -> Result<Option<Admitted>, String> {
        if closing {
            self.retry = None;
            if let Some(check) = &mut self.check {
                check.probe.stop(now);
                check.probe.iterate(now, wall);
                if check.probe.is_empty() {
                    self.check = None;
                }
            }
            return Ok(None);
        }
        let Some(class) = class.filter(|_| !self.admitted) else { return Ok(None) };
        let result = if let Some(check) = &mut self.check {
            check.probe.iterate(now, wall);
            if !check.probe.is_empty() {
                return Ok(None);
            }
            let mut check = self.check.take().expect("settled probe");
            self.lease.as_ref().expect("owner probe pins a lease").check()?;
            match super::owner_answer(&mut check.probe) {
                Ok(_) => {
                    self.directory().check()?;
                    Some(Admitted::Online(check.bearer))
                }
                Err(Error::SignedOut) => return Err(SIGNED_OUT.into()),
                Err(Error::Other(why)) => return Err(why),
            }
        } else {
            self.begin(class, now)?
        };
        self.admitted = result.is_some();
        Ok(result)
    }

    pub(crate) fn retry(&self) -> Option<Time> {
        self.retry
    }

    pub(crate) fn clear_bearer(&self) -> Result<(), String> {
        self.lease.as_ref().expect("verified sign-out pins a lease").check()?;
        self.directory().clear_bearer()
    }

    pub(crate) fn release_directory(&mut self) {
        self.directory = None;
    }
}
