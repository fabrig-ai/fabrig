//! Watch exchanges and released stream outputs (protocol/client/wire.md, 2, and protocol/client/README.md, 5).
use super::{Box, Component, Env, Limits, Queue, Request, Token, Waiting, core, routes, w};
use crate::{
    digest::{self, Compare},
    routes::Route,
    stream::{self, Stream, Taken, Watch},
    translate::watches as translate,
};
use jig_client_protocol_wire::Record as _;
use skein_lib::{Reader, Wall};

struct ActiveExchanges {
    count: u32,
    keyed: bool,
}

impl Component {
    fn issued_name(&self, name: Token) -> bool {
        name.raw() != 0 && name.raw() < self.next
    }
    fn stream_owner(&self, name: &[u8; 16], sign_in: u64) -> Option<Token> {
        for (owner, stream) in &self.streams {
            if stream.name == *name && stream.sign_in == sign_in && !stream.closing() {
                return Some(*owner);
            }
        }
        None
    }
    fn watcher_owner(&self, watcher: Token) -> Option<Token> {
        for (owner, stream) in &self.streams {
            if stream.watches.contains_key(&watcher) {
                return Some(*owner);
            }
        }
        None
    }
    pub(super) fn watch_route(
        &mut self,
        env: &Env<Limits>,
        exchange: Token,
        sign_in: u64,
        route: Route,
        body: &[u8],
        out: &mut Queue<Request>,
    ) {
        if self.owner(exchange).is_none() {
            return;
        }
        let mut reader = Reader::new(body);
        match route {
            Route::Watch => match w::Open::decode(&env.limits.wire, &mut reader) {
                Ok(value) if reader.is_empty() => self.open_watch(env, Some(exchange), sign_in, value, out),
                Ok(_) | Err(_) => {
                    self.response(exchange, crate::Reply::NotARecord);
                }
            },
            Route::Unwatch => {
                let Ok(value) = w::WatchClose::decode(&env.limits.wire, &mut reader) else {
                    self.response(exchange, crate::Reply::NotARecord);
                    return;
                };
                if !reader.is_empty() {
                    self.response(exchange, crate::Reply::NotARecord);
                    return;
                }
                let Some(owner) = self.stream_owner(&value.stream, sign_in) else {
                    self.respond(exchange, routes::close_answer(false));
                    return;
                };
                let stream = self.streams.get_mut(&owner).expect("selected stream");
                if value.watch == 0 && stream.me.is_some() {
                    self.respond(exchange, routes::close_answer(false));
                    return;
                }
                let mut found = None;
                for (watcher, watch) in &stream.watches {
                    if watch.name == value.watch {
                        found = Some(*watcher);
                        break;
                    }
                }
                if let Some(watcher) = found {
                    let watch = stream.watches.get_mut(&watcher).expect("named watch");
                    if watch.closing.is_some() {
                        self.response(exchange, crate::Reply::Conflict);
                        return;
                    }
                    if watch.end.is_some() {
                        self.respond(exchange, routes::close_answer(false));
                        return;
                    }
                    watch.closing = Some(exchange);
                    if !watch.unwatch {
                        watch.unwatch = true;
                        out.push(Request::Party(Box::new(jig_domain_core_vocabulary::engine::party::In::Unwatch {
                            watcher,
                        })));
                    }
                    self.pending
                        .exchanges
                        .insert(exchange, Waiting::Watch { sign_in, watcher, opening: false })
                        .expect("admitted close");
                } else {
                    self.respond(exchange, routes::close_answer(false));
                }
            }
            Route::Gone => match w::Gone::decode(&env.limits.wire, &mut reader) {
                Ok(value) if reader.is_empty() => {
                    if let Some(owner) = self.stream_owner(&value.stream, sign_in) {
                        self.streams.get_mut(&owner).expect("selected stream").phase = stream::Phase::Closing;
                    }
                    self.respond(exchange, Box::new([]));
                }
                Ok(_) | Err(_) => {
                    self.response(exchange, crate::Reply::NotARecord);
                }
            },
            Route::ApprovalAsk
            | Route::LinkAsk
            | Route::ApprovalRead
            | Route::ApprovalDecide
            | Route::ApprovalTake
            | Route::Stream
            | Route::Link
            | Route::Service
            | Route::Authorize
            | Route::SignOut
            | Route::Read
            | Route::Batch
            | Route::Request => {
                self.response(exchange, crate::Reply::NotARecord);
            }
        }
    }
    pub(super) fn stream_route(
        &mut self,
        env: &Env<Limits>,
        exchange: Token,
        sign_in: u64,
        expires: Wall,
        body: &[u8],
        out: &mut Queue<Request>,
    ) {
        let Some(owner) = self.owner(exchange) else { return };
        if let Ok(name) = <&[u8; 16]>::try_from(body) {
            if let Some(replaced) = self.stream_owner(name, sign_in) {
                self.streams.get_mut(&replaced).expect("replaced stream").phase = stream::Phase::Closing;
                let steps = env.limits.watches_per_stream.saturating_mul(4).saturating_add(1);
                for _ in 0..steps {
                    if !self.streams.contains_key(&replaced) {
                        break;
                    }
                    self.stream_step(replaced, out);
                }
            }
        } else if !body.is_empty() {
            self.response(exchange, crate::Reply::NotARecord);
            return;
        }
        self.stream_open(env, owner, sign_in, expires, out);
    }
    fn stream_open(&mut self, env: &Env<Limits>, owner: Token, sign_in: u64, expires: Wall, out: &mut Queue<Request>) {
        if self.streams.len() == self.streams.capacity() {
            self.connections
                .get_mut(&owner)
                .expect("stream owner")
                .respond(crate::Reply::StreamsFull { size: env.limits.streams });
            return;
        }
        let mut name = [0; 16];
        self.rng.fill(&mut name);
        let hello = translate::hello(name, &self.settings);
        let mut stream = Stream::new(name, sign_in, expires, env);
        let version = self.connections.get(&owner).expect("stream owner").version;
        let served = match version {
            Some(version) => self.serves(None, version),
            None => false,
        };
        if served {
            stream.hello = Some(hello);
        } else {
            stream.write(stream::packet(w::StreamEvent::Hello(hello), Taken::None));
        }
        self.streams.insert(owner, stream).expect("admitted stream");
        let connection = self.connections.get_mut(&owner).expect("stream owner");
        connection.stream = true;
        if served {
            let subject = w::Subject::Me;
            let mut record = skein_lib::Writer::new(skein_lib::length::usize_of(
                subject.measure(&env.limits.wire).expect("decoded client record"),
            ));
            subject.write(&env.limits.wire, &mut record).expect("measured subject");
            let subject =
                w::Owned { owner: w::Owner::Jig, version: version.expect("served opening"), record: record.finish() };
            let open = w::Open { stream: name, watch: 0, subject, holds: None };
            self.open_watch(env, None, sign_in, open, out);
        }
    }
    fn open_watch(
        &mut self,
        env: &Env<Limits>,
        exchange: Option<Token>,
        sign_in: u64,
        open: w::Open,
        out: &mut Queue<Request>,
    ) {
        let Some(owner) = self.stream_owner(&open.stream, sign_in) else {
            if let Some(exchange) = exchange {
                self.response(exchange, crate::Reply::Conflict);
            }
            return;
        };
        let stream = self.streams.get(&owner).expect("named stream");
        let mut duplicate = false;
        for (_, watch) in &stream.watches {
            if watch.name == open.watch {
                duplicate = true;
            }
        }
        if duplicate
            || stream.watches.len() == stream.watches.capacity()
            || !match exchange {
                Some(exchange) => self.exchange_room(env, exchange, sign_in),
                None => {
                    self.active(sign_in) < env.limits.exchanges_per_client && self.admitted() < env.limits.exchanges
                }
            }
            || self.member_count(sign_in, true) >= env.limits.openings_per_client
        {
            if let Some(exchange) = exchange {
                self.respond(exchange, routes::open_answer(Some(core::WatchRefusal::Busy)));
            } else {
                let stream = self.streams.get_mut(&owner).expect("stream watch");
                stream.phase = stream::Phase::Closing;
                stream.ending = crate::Ended::Busy;
            }
            return;
        }
        let subject = open.subject;
        let family = match &subject.owner {
            w::Owner::Jig => None,
            w::Owner::Family(value) => Some(value.number),
        };
        let Some(layout) = crate::served::layout(&self.settings, family, subject.version) else {
            let answer = w::OpenAnswer::NotServed(crate::served::not_served(&self.settings, subject.owner));
            if let Some(exchange) = exchange {
                self.respond(exchange, routes::encoded_open(&answer));
            }
            return;
        };
        let digest = if exchange.is_some() {
            let subject_bytes = subject.encode(&env.limits.wire).expect("decoded subject fits its wire limits");
            digest::State::new(layout, &subject_bytes, open.holds)
        } else {
            digest::State::new(layout, &[], None)
        };
        let watcher = self.name();
        let version = subject.version;
        let Some(opening) =
            crate::served::watch(subject, watcher, sign_in, self.settings.rows, &env.limits.wire, &self.settings)
        else {
            if let Some(exchange) = exchange {
                self.respond(exchange, routes::open_answer(Some(core::WatchRefusal::Unknown)));
            }
            return;
        };
        self.streams
            .get_mut(&owner)
            .expect("named stream")
            .watches
            .insert(
                watcher,
                Watch {
                    name: open.watch,
                    family,
                    version,
                    rows: opening.rows,
                    parts: opening.parts,
                    digest,
                    opening: exchange,
                    closing: None,
                    unwatch: false,
                    delivery_pending: false,
                    text_pending: false,
                    end: None,
                    delivery: None,
                    text: None,
                    ended: None,
                },
            )
            .expect("admitted watch");
        if let Some(exchange) = exchange {
            self.pending
                .exchanges
                .insert(exchange, Waiting::Watch { sign_in, watcher, opening: true })
                .expect("admitted exchange");
        } else {
            self.streams.get_mut(&owner).expect("stream watch").me = Some(watcher);
        }
        self.admit_watch(env, owner, watcher, opening.request, out);
    }
    fn admit_watch(
        &mut self,
        env: &Env<Limits>,
        owner: Token,
        watcher: Token,
        request: Request,
        out: &mut Queue<Request>,
    ) {
        if self.stopping() {
            self.streams.get_mut(&owner).expect("watch stream").watches.get_mut(&watcher).expect("new watch").unwatch =
                true;
            self.watch_answer(watcher, None);
            self.watch_ended(env, watcher, jig_domain_core_vocabulary::views::End::Stopping, out);
        } else {
            out.push(request);
        }
    }
    pub(super) fn active(&self, sign_in: u64) -> u32 {
        self.active_exchanges(sign_in).count
    }
    pub(super) fn keyed_room(&self, sign_in: u64, limit: u32) -> bool {
        let active = self.active_exchanges(sign_in);
        active.count < limit || !active.keyed
    }
    fn active_exchanges(&self, sign_in_number: u64) -> ActiveExchanges {
        let mut active = ActiveExchanges { count: self.active_batches(sign_in_number), keyed: false };
        for (exchange, waiting) in &self.pending.exchanges {
            if self.members.contains_key(exchange) {
                continue;
            }
            let number = match waiting {
                Waiting::Watch { sign_in, .. }
                | Waiting::Read { sign_in, .. }
                | Waiting::Authorize { sign_in, .. }
                | Waiting::ApplicationRead { sign_in, .. } => Some(*sign_in),
                Waiting::Ask { sign_in, .. }
                | Waiting::Carry { sign_in, .. }
                | Waiting::Reissue { sign_in: Some(sign_in), .. } => {
                    let caller = self.keyed_caller(*exchange, Some(*sign_in));
                    active.keyed |= caller == Some(sign_in_number);
                    caller
                }
                Waiting::Reissue { sign_in: None, .. }
                | Waiting::LinkAskWhose { .. }
                | Waiting::AskedWhose { .. }
                | Waiting::ApprovalWhose { .. }
                | Waiting::ApprovalCore { .. }
                | Waiting::Core { .. }
                | Waiting::LinkGet { .. }
                | Waiting::SignOut { .. }
                | Waiting::Keep { .. }
                | Waiting::Get { .. }
                | Waiting::Moving { .. }
                | Waiting::Made { .. }
                | Waiting::Checked { .. } => None,
            };
            if number == Some(sign_in_number) {
                active.count = active.count.saturating_add(1);
            }
        }
        active
    }
    pub(super) fn watch_answer(&mut self, watcher: Token, why: Option<core::WatchRefusal>) {
        let Some(owner) = self.watcher_owner(watcher) else {
            return;
        };
        let stream = self.streams.get_mut(&owner).expect("watch stream");
        if stream.me == Some(watcher) {
            if let Some(why) = why {
                stream.watches.remove(&watcher);
                if !stream.closing() {
                    stream.phase = stream::Phase::Closing;
                    stream.ending =
                        if why == core::WatchRefusal::SignedOut { crate::Ended::SignedOut } else { crate::Ended::Busy };
                }
            }
            return;
        }
        if stream.closing() {
            // Stream teardown answers the opening as a conflict.
            return;
        }
        let watch = stream.watches.get_mut(&watcher).expect("watch binding");
        let Some(exchange) = watch.opening.take() else {
            return;
        };
        if let Some(Waiting::Watch { watcher: wanted, opening: true, .. }) = self.pending.exchanges.get(&exchange)
            && *wanted == watcher
        {
            self.pending.exchanges.remove(&exchange);
            self.respond(exchange, routes::open_answer(why));
        }
        if why.is_some() {
            self.streams.get_mut(&owner).expect("watch stream").watches.remove(&watcher);
        }
    }
    fn queue_packet(
        &mut self,
        env: &Env<Limits>,
        watcher: Token,
        value: Result<w::StreamEvent, w::Problem>,
        taken: Taken,
        me: bool,
        out: &mut Queue<Request>,
    ) {
        let Some(owner) = self.watcher_owner(watcher) else {
            return;
        };
        let stream = self.streams.get_mut(&owner).expect("watch stream");
        if stream.closing() {
            return;
        }
        let implicit_me = stream.me == Some(watcher);
        let (bytes, ends_watch) = match value {
            Ok(w::StreamEvent::Delivery(delivery)) if implicit_me => {
                let value = match stream.hello.take() {
                    Some(hello) => w::StreamEvent::Opened(w::Opened {
                        hello,
                        layouts: translate::layouts(&self.settings),
                        me: delivery.document,
                    }),
                    None => w::StreamEvent::Delivery(delivery),
                };
                (value.encode(&env.limits.wire), false)
            }
            Ok(value @ (w::StreamEvent::Delivery(_) | w::StreamEvent::Text(_))) => {
                (value.encode(&env.limits.wire), !me && !implicit_me)
            }
            Ok(
                value @ (w::StreamEvent::Hello(_)
                | w::StreamEvent::Opened(_)
                | w::StreamEvent::Ended(_)
                | w::StreamEvent::Unchanged(_)),
            ) => (value.encode(&env.limits.wire), false),
            Err(problem) => (Err(problem), !me && !implicit_me),
        };
        match bytes {
            Err(problem) if ends_watch => self.fail_watch(env, owner, watcher, taken, problem, out),
            bytes => queue_stream_packet(env, stream, bytes, taken, out),
        }
    }
    fn fail_watch(
        &mut self,
        env: &Env<Limits>,
        owner: Token,
        watcher: Token,
        taken: Taken,
        why: w::Problem,
        out: &mut Queue<Request>,
    ) {
        let stream = self.streams.get_mut(&owner).expect("watch stream");
        out.push(Request::WatchFailed { sign_in: stream.sign_in, why });
        let watch = stream.watches.get_mut(&watcher).expect("watch binding");
        // Unwatch before settling the dropped record, so settlement cannot release another.
        if !watch.unwatch {
            watch.unwatch = true;
            out.push(Request::Party(Box::new(core::engine::party::In::Unwatch { watcher })));
        }
        match taken {
            Taken::Delivery(_) => {
                watch.delivery_pending = false;
                watch.digest.discard();
            }
            Taken::Text(_) => watch.text_pending = false,
            Taken::None | Taken::Ended { .. } => unreachable!("only a delivery or text can fail a watch"),
        }
        if let Some(ack) = stream::taken(taken) {
            out.push(Request::Party(Box::new(ack)));
        }
        self.watch_ended(env, watcher, core::views::End::Gone, out);
    }
    pub(crate) fn delivery_owner(
        &self,
        watcher: Token,
        family: Option<u16>,
        out: &mut Queue<Request>,
    ) -> Option<Token> {
        if let Some(owner) = self.watcher_owner(watcher) {
            let watch = self.streams.get(&owner).expect("watch stream").watches.get(&watcher).expect("watch binding");
            if watch.family != family || watch.delivery_pending {
                return None;
            }
            if watch.end.is_none() {
                return Some(owner);
            }
        }
        if self.issued_name(watcher) {
            out.push(Request::Party(Box::new(core::engine::party::In::Delivered { watcher })));
        }
        None
    }
    pub(super) fn delivery(
        &mut self,
        env: &Env<Limits>,
        watcher: Token,
        document: &core::documents::Document,
        out: &mut Queue<Request>,
    ) {
        let Some(owner) = self.delivery_owner(watcher, None, out) else {
            return;
        };
        let watch = self.streams.get(&owner).expect("watch stream").watches.get(&watcher).expect("watch binding");
        let limits = &env.limits.wire;
        let value = translate::prepared(document, watch, &self.settings.models, limits);
        self.queue_delivery(env, owner, watcher, value, false, out);
    }
    pub(super) fn application_delivery(
        &mut self,
        env: &Env<Limits>,
        watcher: Token,
        family: u16,
        record: Box<[u8]>,
        out: &mut Queue<Request>,
    ) {
        let Some(owner) = self.delivery_owner(watcher, Some(family), out) else {
            return;
        };
        let watch = self.streams.get(&owner).expect("watch stream").watches.get(&watcher).expect("watch binding");
        let document =
            w::Owned { owner: w::Owner::Family(w::Family { number: family }), version: watch.version, record };
        let value = watch.digest.whole(document);
        self.queue_delivery(env, owner, watcher, Ok(value), false, out);
    }
    pub(crate) fn queue_delivery(
        &mut self,
        env: &Env<Limits>,
        owner: Token,
        watcher: Token,
        value: Result<digest::Prepared, w::Problem>,
        me: bool,
        out: &mut Queue<Request>,
    ) {
        let stream = self.streams.get_mut(&owner).expect("watch stream");
        let closing = stream.closing();
        let watch = stream.watches.get_mut(&watcher).expect("watch binding");
        watch.delivery_pending = true;
        if closing {
            return;
        }
        let value = match value {
            Ok(digest::Prepared { document, made }) => {
                let event = match watch.digest.compare(&made) {
                    Compare::Equal => {
                        watch.digest.taken(made);
                        watch.delivery_pending = false;
                        out.push(Request::Party(Box::new(jig_domain_core_vocabulary::engine::party::In::Delivered {
                            watcher,
                        })));
                        return;
                    }
                    Compare::Unchanged => w::StreamEvent::Unchanged(w::Unchanged { watch: watch.name }),
                    Compare::Whole => {
                        w::StreamEvent::Delivery(w::Delivery { watch: watch.name, document, digest: made.bytes() })
                    }
                };
                watch.digest.stage(made);
                Ok(event)
            }
            Err(problem) => Err(problem),
        };
        self.queue_packet(env, watcher, value, Taken::Delivery(watcher), me, out);
    }
    pub(super) fn run_text(
        &mut self,
        env: &Env<Limits>,
        watcher: Token,
        writing: jig_domain_core_vocabulary::views::Writing,
        out: &mut Queue<Request>,
    ) {
        let Some(owner) = self.watcher_owner(watcher) else {
            if self.issued_name(watcher) {
                out.push(Request::Party(Box::new(jig_domain_core_vocabulary::engine::party::In::StreamDelivered {
                    watcher,
                })));
            }
            return;
        };
        let watch =
            self.streams.get_mut(&owner).expect("watch stream").watches.get_mut(&watcher).expect("watch binding");
        if watch.family.is_some() || watch.text_pending {
            return;
        }
        if watch.end.is_some() {
            out.push(Request::Party(Box::new(core::engine::party::In::StreamDelivered { watcher })));
            return;
        }
        watch.text_pending = true;
        let value = translate::text_packet(&writing, watch.name);
        self.queue_packet(env, watcher, value, Taken::Text(watcher), false, out);
    }
    pub(super) fn watch_ended(
        &mut self,
        env: &Env<Limits>,
        watcher: Token,
        why: jig_domain_core_vocabulary::views::End,
        out: &mut Queue<Request>,
    ) {
        let Some(owner) = self.watcher_owner(watcher) else {
            return;
        };
        let watch =
            self.streams.get_mut(&owner).expect("watch stream").watches.get_mut(&watcher).expect("watch binding");
        if watch.end.is_some() {
            return;
        }
        watch.end = Some(why);
        let stream = self.streams.get_mut(&owner).expect("watch stream");
        if stream.me == Some(watcher) {
            if !stream.closing() {
                stream.phase = stream::Phase::Closing;
                stream.ending = if why == jig_domain_core_vocabulary::views::End::SignedOut {
                    crate::Ended::SignedOut
                } else {
                    crate::Ended::Busy
                };
            }
            return;
        }
        let watch = stream.watches.get_mut(&watcher).expect("watch binding");
        let name = watch.name;
        let close = watch.closing.take();
        if let Some(exchange) = close
            && let Some(Waiting::Watch { watcher: wanted, opening: false, .. }) = self.pending.exchanges.get(&exchange)
            && *wanted == watcher
        {
            self.pending.exchanges.remove(&exchange);
            self.respond(exchange, routes::close_answer(why == jig_domain_core_vocabulary::views::End::SignedOut));
        }
        let stream = self.streams.get_mut(&owner).expect("watch stream");
        if !stream.closing() {
            let bytes = translate::end_packet(why, name).encode(&env.limits.wire);
            queue_stream_packet(
                env,
                stream,
                bytes,
                Taken::Ended { watcher, signed_out: why == jig_domain_core_vocabulary::views::End::SignedOut },
                out,
            );
        }
    }
    pub(super) fn end_streams(&mut self, sign_in: Option<u64>) {
        for _ in 0..self.streams.capacity() {
            let mut found = None;
            for (owner, stream) in &self.streams {
                if !stream.closing() && (sign_in.is_none() || sign_in == Some(stream.sign_in)) {
                    found = Some(*owner);
                    break;
                }
            }
            let Some(owner) = found else {
                break;
            };
            let stream = self.streams.get_mut(&owner).expect("ending stream");
            stream.phase = stream::Phase::Closing;
            stream.ending = if sign_in.is_some() { crate::Ended::SignedOut } else { crate::Ended::Stopping };
        }
    }
    pub(super) fn stream_up(&mut self, out: &mut Queue<Request>) -> bool {
        let mut selected = None;
        for (owner, stream) in &self.streams {
            if stream.ready() || self.aborting() {
                selected = Some(*owner);
                break;
            }
        }
        let Some(owner) = selected else {
            return false;
        };
        self.stream_step(owner, out);
        true
    }
    fn stream_step(&mut self, owner: Token, out: &mut Queue<Request>) {
        let mut stream = self.streams.remove(&owner).expect("selected stream");
        if stream.closing() {
            if !stream.closed_connection {
                stream.closed_connection = true;
                if let Some(connection) = self.connections.get_mut(&owner) {
                    connection.ended = Some(stream.ending);
                }
            }
            let selected = match stream.watches.first() {
                Some((watcher, _)) => Some(*watcher),
                None => None,
            };
            if let Some(watcher) = selected {
                let watch = stream.watches.get_mut(&watcher).expect("closing watch");
                if !watch.unwatch {
                    watch.unwatch = true;
                    out.push(Request::Party(Box::new(jig_domain_core_vocabulary::engine::party::In::Unwatch {
                        watcher,
                    })));
                } else if watch.delivery_pending {
                    watch.delivery_pending = false;
                    watch.delivery = None;
                    watch.digest.discard();
                    out.push(Request::Party(Box::new(jig_domain_core_vocabulary::engine::party::In::Delivered {
                        watcher,
                    })));
                } else if watch.text_pending {
                    watch.text_pending = false;
                    watch.text = None;
                    out.push(Request::Party(Box::new(
                        jig_domain_core_vocabulary::engine::party::In::StreamDelivered { watcher },
                    )));
                } else {
                    let watch = stream.watches.remove(&watcher).expect("ended watch");
                    if let Some(exchange) = watch.closing {
                        self.pending.exchanges.remove(&exchange);
                        self.respond(exchange, routes::close_answer(false));
                    }
                    if let Some(exchange) = watch.opening {
                        self.pending.exchanges.remove(&exchange);
                        self.response(exchange, crate::Reply::Conflict);
                    }
                }
            } else if stream.watches.is_empty() {
                return;
            }
        } else if let Some(message) = stream.message.take() {
            out.push(Request::Transport(crate::ToTransport::Streamed { stream: owner, message }));
        } else if let Some(packet) = stream.next() {
            stream.write(packet);
        }
        self.streams.insert(owner, stream).expect("same stream slot");
    }
}

fn queue_stream_packet(
    env: &Env<Limits>,
    stream: &mut Stream,
    bytes: Result<Box<[u8]>, w::Problem>,
    taken: Taken,
    out: &mut Queue<Request>,
) {
    let why = match bytes {
        Ok(event) => {
            if stream.queue(stream::Packet { event, taken }, env.limits.queued_bytes) {
                return;
            }
            crate::StreamFailure::QueueBound { queued_bytes: env.limits.queued_bytes }
        }
        Err(problem) => crate::StreamFailure::Translation(problem),
    };
    stream.phase = stream::Phase::Closing;
    out.push(Request::StreamFailed { sign_in: stream.sign_in, why });
}
