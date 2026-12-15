//! One GitHub forge's bounded delivery-log poll (forge/connection-webhooks.md, 1.5, and forge/connection-machines.md, 2.7).
use crate::Limits;
use alloc::boxed::Box;
use skein_forge::{api, github::log};
use skein_lib::{Env, Queue, Time, Token};

#[derive(Debug)]
pub enum State {
    Resting,
    Reading,
    Delivery { id: u64 },
    Holding { hint: Option<api::Hint> },
}
#[derive(Debug)]
pub struct Poll {
    newest: Option<[u8; 16]>,
    ask: Option<log::Ask>,
    rows: Box<[log::Row]>,
    row: usize,
    pages: u32,
    next: Option<log::Cursor>,
    installations: bool,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Health {
    Starting,
    Delivering,
    Failed,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Retry {
    Waiting,
    Ready,
    Offered,
}
#[derive(Debug)]
pub struct Puller {
    newest: Option<[u8; 16]>,
    due: Option<Time>,
    state: State,
    source: Option<Token>,
    poll: Option<Poll>,
    primed: bool,
    health: Health,
    returned: Queue<api::Hint>,
    retry: Retry,
}
#[derive(Debug)]
pub enum Action {
    Idle,
    Progress,
    Installations,
    Finished { gap: bool, reread: bool },
    Hint(api::Hint),
}
impl Puller {
    pub fn new() -> Self {
        Self {
            newest: None,
            due: None,
            state: State::Resting,
            source: None,
            poll: None,
            primed: false,
            health: Health::Starting,
            returned: Queue::uncapped(),
            retry: Retry::Waiting,
        }
    }
    pub fn pause(&mut self) {
        self.state = State::Resting;
        self.poll = None;
        self.source = None;
        self.due = None;
        self.health = Health::Starting;
        self.returned.clear();
        self.retry = Retry::Waiting;
    }
    pub fn answered(&mut self) -> bool {
        core::mem::replace(&mut self.health, Health::Delivering) != Health::Delivering
    }
    pub fn failed(&mut self, env: &Env<Limits>) -> bool {
        self.finish(env, false);
        core::mem::replace(&mut self.health, Health::Failed) != Health::Failed
    }
    pub fn finish(&mut self, env: &Env<Limits>, commit: bool) {
        if let Some(poll) = self.poll.take()
            && commit
        {
            self.newest = poll.newest.or(self.newest);
            self.primed = true;
        }
        self.state = State::Resting;
        self.due = Some(env.now.saturating_add(env.limits.log_poll));
    }
    // Admission has had an entry point to refuse the preceding offer.
    pub fn admitted(&mut self) {
        if self.retry == Retry::Offered {
            self.retry = Retry::Waiting;
        }
        match &self.state {
            State::Holding { hint: None, .. } => self.state = State::Reading,
            State::Resting | State::Reading | State::Delivery { .. } | State::Holding { hint: Some(_), .. } => {}
        }
    }
    pub fn refused(&mut self, hint: api::Hint) {
        // A later drive may already have selected or read a new delivery.
        self.returned.push(hint);
    }
    pub fn offer(&mut self) {
        if !self.returned.is_empty() {
            self.retry = Retry::Ready;
        }
    }
    fn retrying(&self) -> bool {
        self.retry == Retry::Offered || !self.returned.is_empty()
    }
    pub fn deadline(&self) -> Option<Time> {
        if self.retrying() { None } else { self.due }
    }
    pub const fn newest(&self) -> Option<[u8; 16]> {
        self.newest
    }
    pub const fn source(&self) -> Option<Token> {
        self.source
    }
    pub fn hold(&mut self, source: Token, hint: api::Hint) {
        self.source = Some(source);
        self.state = State::Holding { hint: Some(hint) };
    }
    pub fn reading(&mut self) {
        self.state = State::Reading;
    }
    pub(crate) fn request(&mut self) -> Option<super::component::OwnPlan> {
        match self.state {
            State::Reading => {
                let ask = self.poll.as_mut().expect("active poll").ask.take()?;
                Some(super::component::OwnPlan::GitHubLogPage(Box::new(
                    skein_forge::github::plans::start::LogPage::new(ask),
                )))
            }
            State::Delivery { id } => Some(super::component::OwnPlan::GitHubLogDelivery(Box::new(
                skein_forge::github::plans::start::LogDelivery::new(id, {
                    let poll = self.poll.as_ref().expect("active poll");
                    let row = poll.row.checked_sub(1).expect("selected row");
                    poll.rows.get(row).expect("selected row").event.clone()
                }),
            ))),
            State::Resting | State::Holding { .. } => None,
        }
    }
    pub fn wants_request(&self) -> bool {
        if self.retrying() {
            return false;
        }
        match self.state {
            State::Reading => self.poll.as_ref().expect("active poll").ask.is_some(),
            State::Delivery { .. } => true,
            State::Resting | State::Holding { .. } => false,
        }
    }
    pub fn page(&mut self, page: log::Page) {
        let poll = self.poll.as_mut().expect("active poll");
        poll.pages = poll.pages.checked_add(1).expect("bounded log pages");
        poll.rows = page.rows;
        poll.row = 0;
        poll.next = page.next;
    }
    pub fn fire(&mut self, env: &Env<Limits>) -> bool {
        if self.retrying() {
            return false;
        }
        match self.state {
            State::Resting => {}
            State::Reading | State::Delivery { .. } | State::Holding { .. } => return false,
        }
        let due = self.due.get_or_insert(env.now.saturating_add(env.limits.log_poll));
        if *due > env.now {
            return false;
        }
        self.due = None;
        self.poll = Some(Poll {
            newest: None,
            ask: Some(log::Ask::First { validator: None }),
            rows: Box::from([]),
            row: 0,
            pages: 0,
            next: None,
            installations: false,
        });
        self.state = State::Reading;
        true
    }
    pub fn local(&mut self, env: &Env<Limits>) -> Action {
        if self.retry == Retry::Ready {
            self.retry = Retry::Offered;
            return Action::Hint(self.returned.pop().expect("offered a refused hint"));
        }
        if self.retrying() {
            return Action::Idle;
        }
        match &mut self.state {
            State::Resting => {
                if self.fire(env) {
                    Action::Progress
                } else {
                    Action::Idle
                }
            }
            State::Holding { hint } => match hint.take() {
                Some(hint) => Action::Hint(hint),
                None => Action::Idle,
            },
            State::Delivery { .. } => Action::Idle,
            State::Reading => self.row(env),
        }
    }
    fn row(&mut self, env: &Env<Limits>) -> Action {
        let poll = self.poll.as_mut().expect("active poll");
        if poll.ask.is_some() {
            return Action::Idle;
        }
        let Some(row) = poll.rows.get(poll.row) else {
            if let Some(cursor) = poll.next.take() {
                if poll.pages >= env.limits.log_pages {
                    return self.end(env, true);
                }
                poll.rows = Box::from([]);
                poll.ask = Some(log::Ask::Next { cursor });
                return Action::Progress;
            }
            return self.end(env, false);
        };
        poll.row = poll.row.checked_add(1).expect("bounded page index");
        if row.redelivery {
            return Action::Progress;
        }
        if poll.newest.is_none() {
            poll.newest = Some(row.guid);
        }
        if !self.primed || self.newest == Some(row.guid) {
            return self.end(env, false);
        }
        if env.wall.as_nanos().saturating_sub(row.delivered_at.as_nanos()) > env.limits.log_catch_up.as_nanos() {
            return self.end(env, true);
        }
        match row.kind() {
            log::Kind::Installations => {
                if poll.installations {
                    Action::Progress
                } else {
                    poll.installations = true;
                    Action::Installations
                }
            }
            log::Kind::Hinted | log::Kind::Repositories => {
                self.state = State::Delivery { id: row.id };
                Action::Progress
            }
            log::Kind::Other => Action::Progress,
        }
    }
    fn end(&mut self, env: &Env<Limits>, gap: bool) -> Action {
        let reread = !self.poll.as_ref().expect("active poll").installations;
        let gap = gap && self.newest.is_some();
        self.finish(env, true);
        Action::Finished { gap, reread }
    }
}
