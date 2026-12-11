//! Owner verification and explicit setup under a pinned Box publication
//! (temper/docs/design/protocol/setup/box-connect.md, 2 and 3).
mod call;
mod guard;
mod probe;
#[cfg(test)]
mod tests;

use crate::{host::OneShot, signing, transport};
pub(crate) use call::{Admitted, Call, SIGNED_OUT};
use jig_client::contract::Me;
use jig_client_protocol_link::Signing;
use probe::{Answer, Probe};
use skein_io::kernel::Exit;
use skein_lib::{Duration, Queue, Secret, Time};
use skein_shell::{Clock, Config, Host, Kernel, Turns, Wait};
use std::{fmt, net::SocketAddr};
use temper_shell::box_connect::Lease;

/// Only an engine's definite signed-out answer permits setup to renew a held bearer.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    SignedOut,
    Other(String),
}

impl Error {
    fn other(words: &str) -> Self {
        Self::Other(words.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SignedOut => out.write_str("the Box sign-in has ended"),
            Self::Other(words) => out.write_str(words),
        }
    }
}

impl std::error::Error for Error {}

/// A new bearer and the live typed owner document that verified it. Nothing is kept on disk.
#[derive(Debug)]
pub struct SignedIn {
    pub bearer: Secret,
    pub me: Box<Me>,
}

/// One pinned Box and one absolute network deadline. For setup, give it the
/// 30 s deadline once, before checking a saved bearer or starting an exchange.
pub struct Session<'a> {
    lease: &'a Lease,
    deadline: Time,
    clock: &'a Clock,
}

impl<'a> Session<'a> {
    #[must_use]
    pub const fn new(lease: &'a Lease, deadline: Time, clock: &'a Clock) -> Self {
        Self { lease, deadline, clock }
    }

    /// Check a bearer in an empty volatile client, before admitting any kept requests.
    pub fn verify(&self, bearer: &Secret, party: Option<u64>) -> Result<Box<Me>, Error> {
        let probe = Probe::owner(self.lease.address(), self.deadline, bearer, party);
        let mut kernel = kernel(probe.operations())?;
        read_owner(self.lease, &mut guard::Native { kernel: &mut kernel, clock: self.clock }, probe)
    }

    /// Explicit setup only. Mint using the live private link; return only after
    /// verifying the new bearer. Verification failure is terminal, even if the
    /// engine answered signed out for the newly minted bearer.
    pub fn exchange(&self, party: Option<u64>) -> Result<SignedIn, Error> {
        let mut kernel = kernel(probe::operations())?;
        exchange(self.lease, self.deadline, party, &mut guard::Native { kernel: &mut kernel, clock: self.clock })
    }

    /// Drive an ordinary bound call *after* verifying its bearer, using this
    /// session's lease and the host's normal call deadlines. The caller handles
    /// startup descriptor ownership as for `skein_shell::drive`.
    pub fn drive_call(&self, host: &mut OneShot, kernel: &mut Kernel) -> Result<Exit, String> {
        guard::drive(self.lease, &mut guard::Native { kernel, clock: self.clock }, guard::Work::Call(host))
    }
}

pub(crate) fn drive_bound(host: &mut OneShot, kernel: &mut Kernel, clock: &Clock) -> Result<Exit, String> {
    drive_bound_with(&mut guard::Native { kernel, clock }, host)
}

pub(crate) fn drive_bound_with(turns: &mut impl Turns, host: &mut OneShot) -> Result<Exit, String> {
    guard::drive_bound(turns, host)
}

fn kernel(operations: u32) -> Result<Kernel, Error> {
    Kernel::open(Config { operations }).map_err(|_| Error::other("could not start the Box clients transport"))
}

fn read_owner(lease: &Lease, turns: &mut impl Turns, mut probe: Probe) -> Result<Box<Me>, Error> {
    guard::drive(lease, turns, guard::Work::Probe(&mut probe)).map_err(Error::Other)?;
    owner_answer(&mut probe)
}

fn owner_answer(probe: &mut Probe) -> Result<Box<Me>, Error> {
    match probe.take()? {
        Answer::Owner(me) => Ok(me),
        Answer::Exchange(..) => unreachable!("a typed owner read does not mint"),
    }
}

#[cfg(test)]
pub(super) fn verify_with(
    lease: &Lease,
    deadline: Time,
    bearer: &Secret,
    party: u64,
    turns: &mut impl Turns,
) -> Result<Box<Me>, Error> {
    read_owner(lease, turns, Probe::owner(lease.address(), deadline, bearer, Some(party)))
}

pub(super) fn exchange(
    lease: &Lease,
    deadline: Time,
    bound_party: Option<u64>,
    turns: &mut impl Turns,
) -> Result<SignedIn, Error> {
    let mut secret = local_link(lease)?;
    let mut backoff = signing::FIRST;
    loop {
        lease.check().map_err(Error::Other)?;
        if turns.now().now >= deadline {
            return Err(Error::other("the Box sign-in deadline was reached without starting an exchange"));
        }
        let mut probe = Probe::mint(lease.address(), deadline, secret.clone());
        guard::drive(lease, turns, guard::Work::Probe(&mut probe))
            .map_err(|why| Error::Other(format!("{why}; the exchange may already occupy a sign-in slot")))?;
        let Answer::Exchange(answer, bearer) = probe.take()? else { unreachable!("one link exchange") };
        match answer {
            Signing::SignedIn { party } => {
                let bearer = bearer.ok_or_else(|| unverified("the Box returned no bearer"))?;
                if bound_party.is_some_and(|bound| bound != party) {
                    return Err(unverified("the exchange signed in a different party"));
                }
                let probe = Probe::owner(lease.address(), deadline, &bearer, Some(party));
                let me = read_owner(lease, turns, probe).map_err(|why| unverified(&why.to_string()))?;
                return Ok(SignedIn { bearer, me });
            }
            Signing::Again | Signing::Busy => {
                pause(turns, deadline, backoff);
                lease.check().map_err(Error::Other)?;
                if turns.now().now >= deadline {
                    let why = if answer == Signing::Busy { "busy" } else { "not ready" };
                    return Err(Error::Other(format!("the Box stayed {why} past the sign-in deadline")));
                }
                backoff = backoff.saturating_mul(2).min(Duration::from_secs(2));
            }
            Signing::LinkUsed | Signing::LinkExpired => {
                secret = changed_link(lease, deadline, turns, &secret)?;
                backoff = signing::FIRST;
            }
            Signing::LinkUnknown => return Err(Error::other("the Box did not recognize its private link")),
            Signing::Full { sign_ins, earliest, .. } => {
                let at = earliest.utc_second();
                let at = std::str::from_utf8(&at).expect("UTC second is ASCII");
                return Err(Error::Other(format!(
                    "all {sign_ins} Box sign-in slots are in use; the earliest now expires at {at} unless it is used"
                )));
            }
            Signing::Refused => return Err(Error::other("the Box refused the local link exchange")),
            Signing::Lost | Signing::SignedOut | Signing::Approval(_) => {
                return Err(Error::other(probe::NO_MINT_ANSWER));
            }
        }
    }
}

fn unverified(why: &str) -> Error {
    Error::Other(format!("the new sign-in was not verified: {why}; it may occupy a sign-in slot"))
}

/// Read the live private link for this exact numeric listener. Only a
/// successfully parsed and matched secret can be used for an exchange.
pub fn local_link(lease: &Lease) -> Result<Secret, Error> {
    lease
        .read_link(|address, bytes| {
            let link = jig_client_protocol_http::printed(&transport::mapping(), bytes).ok()?;
            let printed = std::str::from_utf8(&link.host).ok()?.parse::<SocketAddr>().ok()?;
            (printed == address).then_some(link.secret)
        })
        .map_err(Error::Other)
}

fn changed_link(lease: &Lease, deadline: Time, turns: &mut impl Turns, old: &Secret) -> Result<Secret, Error> {
    loop {
        lease.check().map_err(Error::Other)?;
        if turns.now().now >= deadline {
            return Err(Error::other(
                "the Box link was used or expired and no fresh link appeared before the deadline",
            ));
        }
        if let Ok(secret) = local_link(lease)
            && &secret != old
        {
            return Ok(secret);
        }
        pause(turns, deadline, signing::FIRST);
    }
}

// A settled attempt owns no kernel operation. Wait at a clock deadline, so
// the same absolute budget also covers retries and link rotation.
fn pause(turns: &mut impl Turns, deadline: Time, span: Duration) {
    let at = turns.now().now.saturating_add(span).min(deadline);
    while turns.now().now < at {
        let until = turns.until(Some(at)).expect("the clock translates a retry deadline");
        turns.submit(&mut Queue::with_capacity(0), Wait::Until(until));
    }
}
