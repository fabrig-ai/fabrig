//! The person's links to GitHub, which only GitHub uses (temper/docs/design/protocol/forge/engine.md, 6): manifest
//! pages, each link's return state and which link is the latest, setup visits waiting for the forge's run, Installs
//! held behind the engine's own run, and when each expires.
//!
//! The routing passes the time and the forges for which `Layer::busy` or `busy_internally` holds; every answer is a
//! value for it to act on.
use alloc::boxed::Box;
use core::num::NonZeroU64;
use skein_lib::{Duration, List, Map, Queue, Time, Token};

/// The link ended before it was finished (client/forge/served.md, 1).
pub const EXPIRED_WHY: &[u8] = b"the link to GitHub expired before it was finished";
/// GitHub sent a member's request, which installs nothing.
pub const REQUEST_WHY: &[u8] = b"GitHub sent an organization member's request, not an installation";
/// The forge was busy past the state's life, or had no room for the link.
pub const BUSY_WHY: &[u8] = b"temper was busy, and the link to GitHub ended";

/// The bounds the links keep to, and how long each lives.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub forges: u32,
    pub states: u32,
    pub life: Duration,
}

/// A link's return state: where the person goes back to once it is finished.
#[derive(Debug, PartialEq, Eq)]
pub struct ReturnTo {
    pub forge: u16,
    pub state: Box<[u8]>,
    pub back: Option<Box<[u8]>>,
    pub until: Time,
}

/// The latest link of a forge ended; the routing pushes its `WayEnded`.
#[derive(Debug, PartialEq, Eq)]
pub struct Ended {
    pub forge: u16,
    pub why: &'static [u8],
}

/// GitHub's setup visit for a forge busy with its one run, held until that run ends (client/forge/served.md, 1).
#[derive(Debug, PartialEq, Eq)]
pub struct Visit {
    pub forge: u16,
    pub call: Token,
    pub installation: NonZeroU64,
    pub state: Box<[u8]>,
    pub back: Option<Box<[u8]>>,
    pub held: Option<Box<[u8]>>,
    pub until: Time,
}

/// A person's Install that met only the engine's own run on its forge, held until that run ends
/// (protocol/setup/reconcile.md, 1): the forge's one person's request, so at most one per forge.
#[derive(Debug, PartialEq, Eq)]
pub struct HeldInstall {
    pub run: Token,
    pub forge: u16,
    pub until: Time,
}

/// What a wait has settled.
#[derive(Debug, PartialEq, Eq)]
pub enum Due {
    /// The visit's forge is free: accept it.
    Accept(Visit),
    /// The visit waited past its life: end it busy.
    Expired(Visit),
    /// The Install's forge is free: run it.
    Install(HeldInstall),
    /// The Install waited past its life, or a person's run holds the forge: end it busy.
    Busy(HeldInstall),
}

#[derive(Debug)]
struct Page {
    forge: u16,
    state: Box<[u8]>,
    bytes: Box<[u8]>,
    until: Time,
}

/// Manifest pages, return states, waiting visits and held Installs, each bounded and each with its own deadline.
#[derive(Debug)]
pub struct Links {
    limits: Limits,
    pages: Queue<Page>,
    backs: Queue<ReturnTo>,
    // Retain the latest state after it is consumed, so older ways stay superseded even at equal lives.
    latest: Map<u16, Box<[u8]>>,
    waiting: Queue<Visit>,
    held: Queue<HeldInstall>,
}

impl Links {
    #[must_use]
    pub fn new(limits: &Limits) -> Self {
        Self {
            limits: *limits,
            pages: Queue::with_capacity(limits.states),
            backs: Queue::with_capacity(limits.states),
            latest: Map::with_capacity(limits.forges),
            waiting: Queue::with_capacity(limits.states),
            held: Queue::with_capacity(limits.forges),
        }
    }

    /// How long a state lives.
    #[must_use]
    pub const fn life(&self) -> Duration {
        self.limits.life
    }

    /// Hold a manifest page; a full queue evicts its oldest.
    pub fn hold_page(&mut self, now: Time, forge: u16, state: Box<[u8]>, page: Box<[u8]>) {
        if self.pages.room() == 0 {
            let _oldest = self.pages.pop();
        }
        self.pages.push(Page { forge, state, bytes: page, until: now.saturating_add(self.limits.life) });
    }

    /// A served page stays available for reload, until its own clock/count evicts it.
    #[must_use]
    pub fn page(&self, now: Time, forge: u16, state: &[u8]) -> Option<&[u8]> {
        for page in &self.pages {
            if page.forge == forge && page.state.as_ref() == state && now < page.until {
                return Some(&page.bytes);
            }
        }
        None
    }

    /// Consume the page, dropping every expired one on the way.
    pub fn take_page(&mut self, now: Time, forge: u16, state: &[u8]) -> bool {
        let mut found = false;
        for _ in 0..self.pages.len() {
            let page = self.pages.pop().expect("page count");
            if page.until <= now {
                continue;
            }
            if page.forge == forge && page.state.as_ref() == state {
                found = true;
            } else {
                self.pages.push(page);
            }
        }
        found
    }

    /// Hold a link's return state, now the forge's latest; a full queue evicts its oldest.
    pub fn hold(&mut self, now: Time, forge: u16, state: Box<[u8]>, back: Option<Box<[u8]>>) {
        if self.backs.room() == 0 {
            let _oldest = self.backs.pop();
        }
        let until = now.saturating_add(self.limits.life);
        self.latest.insert(forge, state.clone()).expect("configured forge's latest way");
        self.backs.push(ReturnTo { forge, state, back, until });
    }

    /// Consume the live return state of a link.
    pub fn take(&mut self, now: Time, forge: u16, state: &[u8]) -> Option<ReturnTo> {
        let mut found = None;
        for _ in 0..self.backs.len() {
            let back = self.backs.pop().expect("back count");
            if back.until > now && back.forge == forge && back.state.as_ref() == state {
                found = Some(back);
            } else {
                self.backs.push(back);
            }
        }
        found
    }

    /// Whether the held state is the forge's latest, a consumed one included (client/forge/served.md, 1).
    #[must_use]
    pub fn latest(&self, forge: u16, held: Option<&[u8]>) -> bool {
        match (held, self.latest.get(&forge)) {
            (Some(state), Some(latest)) => latest.as_ref() == state,
            _ => false,
        }
    }

    /// Only the latest link's end reaches the row (client/forge/served.md, 1).
    #[must_use]
    pub fn ended(&self, forge: u16, held: Option<&[u8]>, why: &'static [u8]) -> Option<Ended> {
        if self.latest(forge, held) { Some(Ended { forge, why }) } else { None }
    }

    /// Expire the pages and the return states past their life; at most `room` ends are pushed to `out`.
    pub fn expire(&mut self, now: Time, room: u32, out: &mut Queue<Ended>) {
        for _ in 0..self.pages.len() {
            match self.pages.iter().next() {
                Some(page) if page.until <= now => {
                    let _expired = self.pages.pop();
                }
                _ => break,
            }
        }
        let mut pushed = 0_u32;
        for _ in 0..self.backs.len() {
            if pushed >= room || out.room() == 0 {
                break;
            }
            let back = self.backs.pop().expect("back count");
            if back.until <= now {
                if let Some(end) = self.ended(back.forge, Some(&back.state), EXPIRED_WHY) {
                    out.push(end);
                    pushed = pushed.saturating_add(1);
                }
            } else {
                self.backs.push(back);
            }
        }
    }

    /// Hold a visit until its forge's run ends; a full queue hands it back.
    pub fn wait(&mut self, visit: Visit) -> Result<(), Visit> {
        self.waiting.try_push(visit)
    }

    /// Whether an Install can be held.
    #[must_use]
    pub fn has_room_for_install(&self) -> bool {
        self.held.room() > 0
    }

    /// Hold an Install until the engine's own run ends; a full queue hands its run back.
    pub fn hold_install(&mut self, now: Time, run: Token, forge: u16) -> Result<(), Token> {
        let until = now.saturating_add(self.limits.life);
        match self.held.try_push(HeldInstall { run, forge, until }) {
            Ok(()) => Ok(()),
            Err(held) => Err(held.run),
        }
    }

    /// The waiting visits to settle, at most `room`: one at or past its `until` is expired, otherwise it is
    /// accepted once its forge is free. A forge accepted here is busy for the rest of the call.
    pub fn due_visits(&mut self, now: Time, busy: &[u16], room: u32, out: &mut Queue<Due>) {
        let mut pushed = 0_u32;
        for _ in 0..self.waiting.len() {
            if pushed >= room || out.room() == 0 {
                break;
            }
            let visit = self.waiting.pop().expect("waiting count");
            if now >= visit.until {
                out.push(Due::Expired(visit));
            } else if !busy.contains(&visit.forge) && !accepting(out, visit.forge) {
                out.push(Due::Accept(visit));
            } else {
                self.waiting.push(visit);
                continue;
            }
            pushed = pushed.saturating_add(1);
        }
    }

    /// The held Installs to settle, at most `room`: one is run once its forge is free, stays held before its
    /// `until` while only the engine's own runs (`internal`) hold the forge, and is ended busy otherwise.
    pub fn due_installs(&mut self, now: Time, busy: &[u16], internal: &[u16], room: u32, out: &mut Queue<Due>) {
        let mut pushed = 0_u32;
        for _ in 0..self.held.len() {
            if pushed >= room || out.room() == 0 {
                break;
            }
            let held = self.held.pop().expect("held count");
            if !busy.contains(&held.forge) {
                out.push(Due::Install(held));
            } else if now < held.until && internal.contains(&held.forge) {
                self.held.push(held);
                continue;
            } else {
                out.push(Due::Busy(held));
            }
            pushed = pushed.saturating_add(1);
        }
    }

    /// Whether a waiting visit or a held Install has a free forge to go to.
    #[must_use]
    pub fn ready(&self, busy: &[u16]) -> bool {
        for visit in &self.waiting {
            if !busy.contains(&visit.forge) {
                return true;
            }
        }
        for held in &self.held {
            if !busy.contains(&held.forge) {
                return true;
            }
        }
        false
    }

    /// Drop every link of a removed forge; the runs of its held Installs come back, for the routing to drop.
    pub fn forget(&mut self, forge: u16) -> Box<[Token]> {
        for _ in 0..self.pages.len() {
            let page = self.pages.pop().expect("page count");
            if page.forge != forge {
                self.pages.push(page);
            }
        }
        for _ in 0..self.waiting.len() {
            let visit = self.waiting.pop().expect("waiting count");
            if visit.forge != forge {
                self.waiting.push(visit);
            }
        }
        let mut runs = List::with_capacity(self.held.len());
        for _ in 0..self.held.len() {
            let held = self.held.pop().expect("held count");
            if held.forge == forge {
                runs.push(held.run).expect("held install count");
            } else {
                self.held.push(held);
            }
        }
        self.latest.remove(&forge);
        for _ in 0..self.backs.len() {
            let back = self.backs.pop().expect("back count");
            if back.forge != forge {
                self.backs.push(back);
            }
        }
        runs.into_boxed()
    }

    /// Drop everything at close.
    pub fn close(&mut self) {
        *self = Self::new(&self.limits);
    }

    /// The first moment a link needs the routing again.
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        let mut next = None;
        if let Some(page) = self.pages.iter().next() {
            next = Some(page.until);
        }
        for back in &self.backs {
            next = skein_lib::earliest(next, Some(back.until));
        }
        for visit in &self.waiting {
            next = skein_lib::earliest(next, Some(visit.until));
        }
        for held in &self.held {
            next = skein_lib::earliest(next, Some(held.until));
        }
        next
    }

    /// How many of each are held now.
    #[must_use]
    pub fn counts(&self) -> Counts {
        Counts {
            pages: self.pages.len(),
            returns: self.backs.len(),
            visits: self.waiting.len(),
            installs: self.held.len(),
        }
    }
}

/// How many pages, return states, waiting visits and held Installs the links hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    pub pages: u32,
    pub returns: u32,
    pub visits: u32,
    pub installs: u32,
}

fn accepting(out: &Queue<Due>, forge: u16) -> bool {
    for due in out {
        if let Due::Accept(visit) = due
            && visit.forge == forge
        {
            return true;
        }
    }
    false
}
