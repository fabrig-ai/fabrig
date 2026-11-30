//! One paced SSE writer, with one outstanding item of each kind per watch (protocol/client/README.md, 5).
use crate::{Limits, translate::watches as translate};
use alloc::boxed::Box;
use jig_client_protocol_wire as w;
use skein_lib::{Env, Map, Time, Token, Wall};
#[derive(Debug)]
pub(crate) struct Watch {
    pub name: u64,
    pub family: Option<u16>,
    pub version: u32,
    pub rows: u32,
    pub parts: skein_lib::List<crate::translate::parts::Slot>,
    pub digest: crate::digest::State,
    pub opening: Option<Token>,
    pub closing: Option<Token>,
    pub unwatch: bool,
    pub delivery_pending: bool,
    pub text_pending: bool,
    pub end: Option<jig_domain_core_vocabulary::views::End>,
    pub delivery: Option<Packet>,
    pub text: Option<Packet>,
    pub ended: Option<Packet>,
}
#[derive(Clone, Copy, Debug)]
pub(crate) enum Taken {
    None,
    Delivery(Token),
    Text(Token),
    Ended { watcher: Token, signed_out: bool },
}
#[derive(Debug)]
pub(crate) struct Packet {
    pub event: Box<[u8]>,
    pub taken: Taken,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Open,
    Closing,
}
#[derive(Debug)]
pub(crate) struct Stream {
    pub name: [u8; 16],
    pub sign_in: u64,
    pub sign_in_expires: Wall,
    pub me: Option<Token>,
    pub hello: Option<w::Hello>,
    pub opened: bool,
    pub watches: Map<Token, Watch>,
    pub waiting: bool,
    pub phase: Phase,
    pub closed_connection: bool,
    pub deadline: Time,
    pub message: Option<crate::Streamed>,
    pub ending: crate::Ended,
    pub taken: Taken,
    pub bytes: u32,
}
impl Stream {
    pub fn closing(&self) -> bool {
        self.phase == Phase::Closing
    }
    pub fn new(name: [u8; 16], sign_in: u64, sign_in_expires: Wall, env: &Env<Limits>) -> Self {
        Self {
            name,
            sign_in,
            sign_in_expires,
            me: None,
            hello: None,
            opened: false,
            watches: Map::with_capacity(env.limits.watches_per_stream),
            waiting: false,
            phase: Phase::Open,
            closed_connection: false,
            deadline: env.now,
            message: None,
            ending: crate::Ended::Stopping,
            taken: Taken::None,
            bytes: 0,
        }
    }
    pub fn write(&mut self, packet: Packet) {
        assert!(!self.waiting, "one SSE event at a time");
        self.bytes = u32::try_from(packet.event.len()).expect("bounded packet");
        self.opened = true;
        self.taken = packet.taken;
        self.waiting = true;
        self.message = Some(crate::Streamed::Record(packet.event));
    }
    pub fn heartbeat(&mut self) {
        self.waiting = true;
        self.taken = Taken::None;
        self.message = Some(crate::Streamed::Heartbeat);
    }
    pub fn queue(&mut self, packet: Packet, bound: u32) -> bool {
        let length = u32::try_from(packet.event.len()).expect("bounded packet");
        let mut held = self.bytes;
        for (_, watch) in &self.watches {
            for packet in [&watch.delivery, &watch.text, &watch.ended].into_iter().flatten() {
                held = held.saturating_add(u32::try_from(packet.event.len()).expect("bounded packet"));
            }
        }
        if length > bound.saturating_sub(held) {
            return false;
        }
        let (watcher, kind) = match packet.taken {
            Taken::Delivery(watcher) => (watcher, 0_u8),
            Taken::Text(watcher) => (watcher, 1_u8),
            Taken::Ended { watcher, .. } => (watcher, 2_u8),
            Taken::None => return false,
        };
        let Some(watch) = self.watches.get_mut(&watcher) else {
            return true;
        };
        let slot = if kind == 0 {
            &mut watch.delivery
        } else if kind == 1 {
            &mut watch.text
        } else {
            &mut watch.ended
        };
        if slot.is_none() {
            *slot = Some(packet);
        }
        true
    }
    pub fn next(&mut self) -> Option<Packet> {
        if self.waiting || self.closing() {
            return None;
        }
        let mut selected = None;
        for (watcher, watch) in &self.watches {
            if watch.opening.is_none() && (watch.delivery.is_some() || watch.text.is_some() || watch.ended.is_some()) {
                selected = Some(*watcher);
                break;
            }
        }
        let watch = self.watches.get_mut(&selected?)?;
        if let Some(packet) = watch.delivery.take() {
            return Some(packet);
        }
        if let Some(packet) = watch.text.take() {
            return Some(packet);
        }
        watch.ended.take()
    }
    pub fn sent(&mut self, env: &Env<Limits>, heartbeat: skein_lib::Duration) -> Taken {
        self.waiting = false;
        self.bytes = 0;
        self.deadline = env.now.saturating_add(heartbeat);
        let taken = ::core::mem::replace(&mut self.taken, Taken::None);
        match taken {
            Taken::Delivery(watcher) => {
                let Some(watch) = self.watches.get_mut(&watcher) else {
                    return Taken::None;
                };
                if !watch.delivery_pending {
                    return Taken::None;
                }
                watch.delivery_pending = false;
                watch.digest.sent();
            }
            Taken::Text(watcher) => {
                if let Some(watch) = self.watches.get_mut(&watcher) {
                    watch.text_pending = false;
                }
            }
            Taken::Ended { watcher, signed_out } => {
                self.watches.remove(&watcher);
                if signed_out {
                    self.phase = Phase::Closing;
                }
            }
            Taken::None => {}
        }
        taken
    }
    pub fn ready(&self) -> bool {
        if self.closing() {
            return true;
        }
        if self.message.is_some() {
            return true;
        }
        if !self.waiting {
            for (_, watch) in &self.watches {
                if watch.opening.is_none()
                    && (watch.delivery.is_some() || watch.text.is_some() || watch.ended.is_some())
                {
                    return true;
                }
            }
        }
        false
    }
}
pub(crate) fn packet(value: w::StreamEvent, taken: Taken) -> Packet {
    Packet { event: translate::packet(&value), taken }
}
pub(crate) fn taken(taken: Taken) -> Option<jig_domain_core_vocabulary::engine::party::In> {
    match taken {
        Taken::Delivery(watcher) => Some(jig_domain_core_vocabulary::engine::party::In::Delivered { watcher }),
        Taken::Text(watcher) => Some(jig_domain_core_vocabulary::engine::party::In::StreamDelivered { watcher }),
        Taken::None | Taken::Ended { .. } => None,
    }
}
