//! Renewal by use and repair of a stale digest expiry (jig/docs/design/protocol/client/sign-in.md, section 7).
use super::{
    Box, Component, Env, Kept, Limits, Queue, ReplyTo, Request, Route, SecretOwner, SecretsRequest, Time, Token,
    Waiting, people,
};
use skein_lib::{Deadlines, Duration, List, Map, Secret, Wall};

const FIRST_RETRY: Duration = Duration::from_secs(1);
const MAX_RETRY: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug)]
pub(crate) enum Rejection {
    SignedOut,
    Busy,
    NotReady,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Check {
    Renewing,
    Ready(Result<Wall, Rejection>),
}

#[derive(Debug)]
enum Renewal {
    Asked { reply: Token, digest: Secret, delay: Duration },
    Backoff { digest: Secret, delay: Duration },
    Keeping { expires: Wall },
}

/// The work belongs to the sign-in, not to the exchange that first asked.
#[derive(Debug)]
pub(super) struct State {
    by_sign_in: Map<u64, Renewal>,
    replies: Map<Token, u64>,
    retries: Deadlines<u64>,
}
impl State {
    pub(super) fn new(sign_ins: u32) -> Self {
        Self {
            by_sign_in: Map::with_capacity(sign_ins),
            replies: Map::with_capacity(sign_ins),
            retries: Deadlines::with_capacity(sign_ins),
        }
    }

    pub(super) fn next(&self) -> Option<Time> {
        self.retries.next()
    }

    pub(super) fn end(&mut self, sign_in: u64) {
        match self.by_sign_in.remove(&sign_in) {
            Some(Renewal::Asked { reply, .. }) => {
                self.replies.remove(&reply);
            }
            Some(Renewal::Backoff { .. }) => self.retries.cancel(sign_in),
            Some(Renewal::Keeping { .. }) | None => {}
        }
    }

    pub(super) fn kept(&mut self, sign_in: u64) {
        if let Some(Renewal::Keeping { .. }) = self.by_sign_in.get(&sign_in) {
            self.by_sign_in.remove(&sign_in);
        }
    }
}

impl Component {
    pub(super) fn check_sign_in(
        &mut self,
        env: &Env<Limits>,
        sign_in: u64,
        value: &Kept,
        route: Route,
        out: &mut Queue<Request>,
    ) -> Check {
        let expires = value.expires;
        let live = expires > env.wall;
        if self.closing() {
            return if live { Check::Ready(Ok(expires)) } else { Check::Ready(Err(Rejection::NotReady)) };
        }
        if live {
            if route.renews()
                && due(env, expires)
                && self.renewals.by_sign_in.get(&sign_in).is_none()
                && self.renewals.by_sign_in.len() < self.renewals.by_sign_in.capacity()
            {
                self.ask_renewal(sign_in, value.digest.clone(), FIRST_RETRY, out);
            }
            return Check::Ready(Ok(expires));
        }
        match self.renewals.by_sign_in.get(&sign_in) {
            Some(Renewal::Asked { .. } | Renewal::Backoff { .. }) => Check::Renewing,
            // A Get reads the durable row. A keep may still be on its way there,
            // but these expiries have already been committed by people.
            Some(Renewal::Keeping { expires }) if *expires > env.wall => Check::Ready(Ok(*expires)),
            Some(Renewal::Keeping { .. }) => Check::Ready(Err(Rejection::Busy)),
            None if self.renewals.by_sign_in.len() == self.renewals.by_sign_in.capacity() => {
                Check::Ready(Err(Rejection::Busy))
            }
            None => {
                self.ask_renewal(sign_in, value.digest.clone(), FIRST_RETRY, out);
                Check::Renewing
            }
        }
    }

    fn ask_renewal(&mut self, sign_in: u64, digest: Secret, delay: Duration, out: &mut Queue<Request>) {
        let reply = self.name();
        self.renewals.by_sign_in.insert(sign_in, Renewal::Asked { reply, digest, delay }).expect("room for renewal");
        self.renewals.replies.insert(reply, sign_in).expect("one reply per renewal");
        out.push(Request::Party(Box::new(jig_domain_core_vocabulary::engine::party::In::Renew {
            reply_to: ReplyTo::new(reply),
            sign_in,
        })));
    }

    pub(super) fn retry_renewal(&mut self, now: Time, out: &mut Queue<Request>) -> bool {
        let Some(sign_in) = self.renewals.retries.expire(now) else { return false };
        let Some(Renewal::Backoff { digest, delay }) = self.renewals.by_sign_in.remove(&sign_in) else {
            unreachable!("every renewal timer belongs to a backoff");
        };
        self.ask_renewal(sign_in, digest, delay, out);
        true
    }

    pub(super) fn renewal_reply(
        &mut self,
        env: &Env<Limits>,
        to: Token,
        reply: people::Reply,
        out: &mut Queue<Request>,
    ) -> Option<people::Reply> {
        let Some(sign_in) = self.renewals.replies.remove(&to) else { return Some(reply) };
        let Some(Renewal::Asked { digest, delay, .. }) = self.renewals.by_sign_in.remove(&sign_in) else {
            unreachable!("a renewal reply names an outstanding ask");
        };
        let answer = match reply {
            people::Reply::Renewed { expires } => {
                self.renewals.by_sign_in.insert(sign_in, Renewal::Keeping { expires }).expect("same renewal slot");
                out.push(Request::Secrets(SecretsRequest::Keep {
                    owner: SecretOwner::SignIn(sign_in),
                    value: Kept { digest, expires },
                }));
                Ok(expires)
            }
            people::Reply::Again(again) => {
                self.renewals.retries.arm(sign_in, env.now.saturating_add(delay)).expect("one timer per renewal");
                self.renewals
                    .by_sign_in
                    .insert(sign_in, Renewal::Backoff { digest, delay: delay.saturating_mul(2).min(MAX_RETRY) })
                    .expect("same renewal slot");
                Err(match again {
                    people::Again::NotReady => Rejection::NotReady,
                    people::Again::Busy | people::Again::Full { .. } | people::Again::TableFull(_) => Rejection::Busy,
                })
            }
            people::Reply::SignedOut | people::Reply::Refused(_) => Err(Rejection::SignedOut),
            people::Reply::Signer(_)
            | people::Reply::SignedIn { .. }
            | people::Reply::Full { .. }
            | people::Reply::Outcome(_) => unreachable!("people answers a renewal"),
        };
        self.resolve_renewal_checks(Some(sign_in), answer);
        None
    }

    pub(super) fn close_renewals(&mut self) {
        self.renewals = State::new(self.renewals.by_sign_in.capacity());
        self.resolve_renewal_checks(None, Err(Rejection::NotReady));
    }

    fn resolve_renewal_checks(&mut self, sign_in: Option<u64>, answer: Result<Wall, Rejection>) {
        let mut waiting = List::with_capacity(self.pending.exchanges.len());
        for (exchange, state) in &self.pending.exchanges {
            if let Waiting::Checked { sign_in: number, check: Check::Renewing, .. } = state
                && (sign_in.is_none() || sign_in == Some(*number))
            {
                waiting.push(*exchange).expect("at most the pending exchanges");
            }
        }
        for exchange in waiting.into_boxed() {
            let Some(Waiting::Checked { check, .. }) = self.pending.exchanges.get_mut(&exchange) else {
                unreachable!("selected credential check");
            };
            *check = Check::Ready(answer);
        }
    }
}

fn due(env: &Env<Limits>, expires: Wall) -> bool {
    match env.wall.as_nanos().checked_add(env.limits.sign_in_lifetime.as_nanos()) {
        Some(threshold) => expires.as_nanos() < threshold,
        None => true,
    }
}
