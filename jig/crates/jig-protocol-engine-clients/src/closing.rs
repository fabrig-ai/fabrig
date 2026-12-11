//! Signing out, mints, and component draining (protocol/client/sign-in.md).
use super::{
    Box, Component, Env, Limits, Queue, ReplyTo, Request, SecretOwner, SecretsRequest, Token, Waiting, core, routes, w,
};
use crate::{routes::Route, sign_in::Answer};
use jig_client_protocol_wire::Record as _;
use skein_lib::{List, Map, Reader};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    Active,
    Stopped,
    Closing,
    Aborting,
    Closed,
}
impl Component {
    pub(super) fn stopping(&self) -> bool {
        self.phase != Phase::Active
    }
    pub(super) fn closing(&self) -> bool {
        self.phase == Phase::Closing
    }
    pub(super) fn aborting(&self) -> bool {
        self.phase == Phase::Aborting
    }
    pub(super) fn closed(&self) -> bool {
        self.phase == Phase::Closed
    }

    #[expect(clippy::too_many_lines, reason = "one exhaustive route answers every exchange of the ended sign-in")]
    pub(super) fn ended(&mut self, sign_in: u64, out: &mut Queue<Request>) {
        self.renewals.end(sign_in);
        out.push(Request::Secrets(SecretsRequest::Erase { owner: SecretOwner::SignIn(sign_in) }));
        for _ in 0..self.pending.exchanges.capacity() {
            let mut found = None;
            for (exchange, waiting) in &self.pending.exchanges {
                match waiting {
                    Waiting::LinkAskWhose { sign_in: number, .. }
                    | Waiting::SignOut { sign_in: number, committed: false }
                    | Waiting::Watch { sign_in: number, .. }
                    | Waiting::Keep {
                        sign_in: number,
                        answer:
                            Answer::Service(Some(_)) | Answer::Approval(_) | Answer::SignedIn(_) | Answer::Minted { .. },
                        ..
                    }
                    | Waiting::Reissue { sign_in: Some(number), .. }
                    | Waiting::Get { owner: super::services::GetOwner::SignIn(number), .. }
                    | Waiting::LinkGet { sign_in: number, .. }
                    | Waiting::Moving { sign_in: number, .. }
                    | Waiting::Made { sign_in: number, .. }
                    | Waiting::Checked { sign_in: number, .. }
                    | Waiting::Read { sign_in: number, .. }
                    | Waiting::Authorize { sign_in: number, .. }
                    | Waiting::ApplicationRead { sign_in: number, .. }
                    | Waiting::Ask { sign_in: number, .. }
                    | Waiting::Carry { sign_in: number, .. }
                        if *number == sign_in =>
                    {
                        found = Some(*exchange);
                        break;
                    }
                    Waiting::LinkAskWhose { .. }
                    | Waiting::AskedWhose { .. }
                    | Waiting::ApprovalWhose { .. }
                    | Waiting::ApprovalCore { .. }
                    | Waiting::Core { .. }
                    | Waiting::LinkGet { .. }
                    | Waiting::SignOut { .. }
                    | Waiting::Watch { .. }
                    | Waiting::Keep { .. }
                    | Waiting::Get { .. }
                    | Waiting::Moving { .. }
                    | Waiting::Made { .. }
                    | Waiting::Reissue { .. }
                    | Waiting::Checked { .. }
                    | Waiting::Read { .. }
                    | Waiting::Authorize { .. }
                    | Waiting::ApplicationRead { .. }
                    | Waiting::Ask { .. }
                    | Waiting::Carry { .. } => {}
                }
            }
            let Some(exchange) = found else {
                break;
            };
            match self.pending.exchanges.remove(&exchange).expect("ended exchange") {
                Waiting::LinkGet { .. } => self.link_sign_in(exchange, None, out),
                Waiting::LinkAskWhose { .. } => self.denied(exchange, Route::LinkAsk),
                Waiting::Keep { answer: Answer::Approval(_), .. } => {
                    self.respond(exchange, routes::approval_sign_in(w::ApprovalSignInAnswer::Refused));
                }
                Waiting::Keep { owner, answer: Answer::Service(_), .. } => {
                    self.pending
                        .exchanges
                        .insert(exchange, Waiting::Keep { sign_in, owner, answer: Answer::Service(None) })
                        .expect("same keep slot");
                    self.respond(exchange, routes::refused());
                }
                Waiting::Reissue { party, phase, .. } => {
                    self.pending
                        .exchanges
                        .insert(exchange, Waiting::Reissue { sign_in: None, party, phase })
                        .expect("same reissue slot");
                    self.respond(exchange, routes::signed_out());
                }
                Waiting::Keep { answer: Answer::SignedIn(_) | Answer::Minted { .. }, .. } | Waiting::Made { .. } => {
                    if !self.mint_refused(exchange, crate::MintRefusal::Bound, out) {
                        self.respond(exchange, routes::refused());
                    }
                }
                Waiting::Read { .. }
                | Waiting::ApplicationRead { .. }
                | Waiting::Get { route: Route::Read, .. }
                | Waiting::Checked { route: Route::Read, .. } => {
                    self.respond(exchange, routes::read_none(core::reads::Why::SignedOut));
                }
                Waiting::Get { route, .. } | Waiting::Checked { route, .. } => {
                    self.denied(exchange, route);
                }
                Waiting::Authorize { .. } => {
                    self.denied(exchange, Route::Authorize);
                }
                Waiting::Ask { .. } | Waiting::Carry { .. } | Waiting::Moving { .. } => {
                    self.respond(exchange, routes::signed_out());
                }
                Waiting::Watch { opening, .. } => {
                    let body = if opening {
                        routes::open_answer(Some(core::WatchRefusal::SignedOut))
                    } else {
                        routes::close_answer(true)
                    };
                    self.respond(exchange, body);
                }
                Waiting::SignOut { .. } => {
                    self.pending
                        .exchanges
                        .insert(exchange, Waiting::SignOut { sign_in, committed: true })
                        .expect("same sign-out slot");
                }
                Waiting::AskedWhose { .. }
                | Waiting::ApprovalWhose { .. }
                | Waiting::ApprovalCore { .. }
                | Waiting::Core { .. } => {}
            }
        }
        self.end_streams(Some(sign_in));
    }
    pub(super) fn abort(&mut self) {
        if self.aborting() {
            return;
        }
        self.phase = Phase::Aborting;
        self.close_renewals();
        self.batches = Map::with_capacity(self.batches.capacity());
        self.members = Map::with_capacity(self.members.capacity());
        self.end_streams(None);
        self.printed = super::Slot::new();
        self.local = super::Slot::new();
        self.approval = super::approval::State::new();
        self.asked = super::asked_link::State::new(self.asked.capacity());
        self.pending.exchanges = Map::with_capacity(self.pending.exchanges.capacity());
        self.pending.carried = Map::with_capacity(self.pending.carried.capacity());
    }

    pub(super) fn sign_out(
        &mut self,
        env: &Env<Limits>,
        exchange: Token,
        sign_in: u64,
        body: &[u8],
        out: &mut Queue<Request>,
    ) {
        if self.stopping() {
            self.respond(exchange, routes::sign_out_not_ready());
            return;
        }
        let mut reader = Reader::new(body);
        if w::SignOut::decode(&env.limits.wire, &mut reader).is_err() || !reader.is_empty() {
            if let Some(owner) = self.owner(exchange) {
                self.connections.get_mut(&owner).expect("exchange owner").respond(crate::Reply::NotARecord);
            }
            return;
        }
        self.pending
            .exchanges
            .insert(exchange, Waiting::SignOut { sign_in, committed: false })
            .expect("same checked slot");
        out.push(Request::Party(Box::new(jig_domain_core_vocabulary::engine::party::In::SignOut {
            reply_to: ReplyTo::new(exchange),
            sign_in,
        })));
    }
    pub(super) fn erased(&mut self, owner: SecretOwner) {
        for _ in 0..self.pending.exchanges.capacity() {
            let mut found = None;
            for (exchange, waiting) in &self.pending.exchanges {
                match waiting {
                    Waiting::SignOut { sign_in, committed: true } if owner == SecretOwner::SignIn(*sign_in) => {
                        found = Some(*exchange);
                        break;
                    }
                    Waiting::LinkAskWhose { .. }
                    | Waiting::AskedWhose { .. }
                    | Waiting::ApprovalWhose { .. }
                    | Waiting::ApprovalCore { .. }
                    | Waiting::Core { .. }
                    | Waiting::LinkGet { .. }
                    | Waiting::SignOut { .. }
                    | Waiting::Watch { .. }
                    | Waiting::Keep { .. }
                    | Waiting::Get { .. }
                    | Waiting::Moving { .. }
                    | Waiting::Made { .. }
                    | Waiting::Reissue { .. }
                    | Waiting::Read { .. }
                    | Waiting::Authorize { .. }
                    | Waiting::ApplicationRead { .. }
                    | Waiting::Ask { .. }
                    | Waiting::Carry { .. }
                    | Waiting::Checked { .. } => {}
                }
            }
            let Some(exchange) = found else { break };
            self.pending.exchanges.remove(&exchange);
            self.respond(exchange, routes::sign_out_answer());
        }
    }
    pub(super) fn stop(&mut self) {
        if self.phase == Phase::Active {
            self.phase = Phase::Stopped;
        }
    }
    pub(super) fn close(&mut self) {
        if !self.aborting() {
            self.phase = Phase::Closing;
            self.close_renewals();
            self.printed = super::Slot::new();
            self.local = super::Slot::new();
            self.approval = super::approval::State::new();
            self.asked = super::asked_link::State::new(self.asked.capacity());
            self.stop();
        }
    }
    pub(super) fn application_drained(&mut self) {
        let mut abandoned = List::with_capacity(self.pending.exchanges.len());
        for (exchange, waiting) in &self.pending.exchanges {
            if let Waiting::Ask { family: Some(_), .. } | Waiting::Carry { family: Some(_), .. } = waiting {
                abandoned.push(*exchange).expect("at most the pending exchanges");
            }
        }
        // Leave the carried table alone: the store still owes in-flight carries,
        // which will be erased as unused. Values already handed over stay the application's.
        for exchange in abandoned.into_boxed() {
            self.pending.exchanges.remove(&exchange);
            if let Some(owner) = self.owner(exchange) {
                self.connections.get_mut(&owner).expect("exchange owner").close();
            }
        }
    }
    pub(super) fn settled(&self) -> bool {
        let mut carrying = false;
        for (_, kept) in &self.pending.carried {
            carrying |= kept.is_none();
        }
        let mut issuing = false;
        for (_, waiting) in &self.pending.exchanges {
            issuing |= waiting.service_work();
        }
        !self.closed()
            && !carrying
            && !issuing
            && self.connections.is_empty()
            && self.streams.is_empty()
            && self.pending.mints.is_empty()
    }
    pub(super) fn close_up(&mut self, out: &mut Queue<Request>) -> bool {
        if !self.closing() {
            return false;
        }

        let mut unwatch = None;
        let mut finish = None;
        for (owner, stream) in &self.streams {
            if stream.closing() {
                continue;
            }
            for (watcher, watch) in &stream.watches {
                if !watch.unwatch {
                    unwatch = Some((*owner, *watcher));
                    break;
                }
            }
            if unwatch.is_some() {
                break;
            }
            if stream.watches.is_empty() && !stream.waiting {
                finish = Some(*owner);
                break;
            }
        }
        if let Some((owner, watcher)) = unwatch {
            self.streams
                .get_mut(&owner)
                .expect("closing stream")
                .watches
                .get_mut(&watcher)
                .expect("closing watch")
                .unwatch = true;
            out.push(Request::Party(Box::new(jig_domain_core_vocabulary::engine::party::In::Unwatch { watcher })));
            return true;
        }
        if let Some(owner) = finish {
            let stream = self.streams.get_mut(&owner).expect("finishing stream");
            stream.phase = crate::stream::Phase::Closing;
            stream.ending = crate::Ended::Stopping;
            return true;
        }
        if self.settled() {
            self.phase = Phase::Closed;
            out.push(Request::Closed);
            return true;
        }
        false
    }
}
