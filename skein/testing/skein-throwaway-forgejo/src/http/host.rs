//! A single admitted socket, closed at the HTTP terminal and fully drained.
use super::{Attempt, ExchangeHost};
use crate::Failure;
use skein_io::{self as io, kernel};
use skein_lib::{Duration, Env, Queue, Time, Token, Wall};
use skein_shell::{Clock, Host, Kernel};
use skein_world::{Deadline, Expired, Starved};

fn limits() -> io::Limits {
    io::Limits {
        sockets: 1,
        intake: 65_536,
        receive: 16_384,
        output: 65_536,
        sends: 4,
        close_timeout: Duration::from_millis(100),
        retry: Duration::from_millis(1),
        ..io::Limits::TEST
    }
}
struct OneShot<'a> {
    io: io::Io,
    complete: Queue<kernel::Complete>,
    submit: Queue<kernel::Submit>,
    events: Queue<io::Event>,
    requests: Queue<io::Request>,
    socket: Option<Token>,
    exchange: Option<&'a mut ExchangeHost>,
    deadline: Time,
    real_deadline: Option<Deadline>,
    arm_deadline: fn(&'static str, Duration) -> Deadline,
    process: Option<u32>,
    starved: Option<Starved>,
    closing: bool,
    connected: bool,
    patience: Duration,
}
impl OneShot<'_> {
    fn new(exchange: Option<&mut ExchangeHost>, deadline: Time) -> OneShot<'_> {
        OneShot {
            io: io::Io::new(&limits()),
            complete: Queue::with_capacity(64),
            submit: Queue::with_capacity(64),
            events: Queue::with_capacity(64),
            requests: Queue::with_capacity(64),
            socket: None,
            exchange,
            deadline,
            real_deadline: None,
            arm_deadline: Deadline::arm,
            process: None,
            starved: None,
            closing: false,
            connected: false,
            patience: Duration::from_secs(10),
        }
    }
    fn arm(&mut self, what: &'static str, patience: Duration) {
        let mut deadline = (self.arm_deadline)(what, patience);
        if let Some(pid) = self.process {
            deadline.watch_process(pid);
        }
        self.deadline = deadline.until();
        self.real_deadline = Some(deadline);
    }
    fn stop(&mut self) {
        if !self.closing {
            self.closing = true;
            if let Some(socket) = self.socket {
                self.requests.push(io::Request::Abort { entity: socket });
            }
        }
    }
}
impl Host for OneShot<'_> {
    fn iterate(&mut self, now: Time, wall: Wall) {
        let env = Env { now, wall, limits: limits() };
        // Deliver each io transition and its next HTTP demand before taking
        // another completion: Failed drops unread intake (runtime/io/sockets.md, 3).
        if self.events.room() >= 3 && self.submit.room() >= 2 {
            if self.io.is_ready() {
                io::resume(&mut self.io, &env, &mut self.events, &mut self.submit);
            } else if let Some(complete) = self.complete.pop() {
                io::up(&mut self.io, &env, complete, &mut self.events, &mut self.submit);
            } else if self.io.is_due(now) {
                io::fire(&mut self.io, &env, &mut self.events, &mut self.submit);
            }
        }
        while let Some(event) = self.events.pop() {
            match event {
                io::Event::Connecting { socket, .. } => self.socket = Some(socket),
                io::Event::Connected { .. } => {
                    self.connected = true;
                    if self.real_deadline.is_some() {
                        self.arm("the throwaway HTTP answer", self.patience);
                    } else {
                        self.deadline = now.saturating_add(self.patience);
                    }
                }
                io::Event::Stream { up, .. } => {
                    if !self.closing
                        && let Some(exchange) = self.exchange.as_mut()
                    {
                        exchange.up(up);
                    }
                }
                io::Event::Failed { error, .. } => {
                    if let Some(exchange) = self.exchange.as_mut() {
                        exchange.fail(format!("connection failed: {error:?}"));
                    }
                    self.stop();
                }
                io::Event::Closed { .. } => {
                    self.socket = None;
                }
                io::Event::Listening { .. }
                | io::Event::Accepted { .. }
                | io::Event::Output { .. }
                | io::Event::Spawned { .. }
                | io::Event::Exited { .. }
                | io::Event::ChildUsage { .. }
                | io::Event::Usage { .. }
                | io::Event::Resized
                | io::Event::Window { .. }
                | io::Event::Shutdown { .. } => unreachable!("one-shot client socket events"),
            }
        }
        if self.exchange.as_ref().is_some_and(|exchange| exchange.done) {
            self.stop();
        }
        if !self.closing
            && self.connected
            && let (Some(socket), Some(exchange)) = (self.socket, self.exchange.as_mut())
        {
            while self.requests.room() > 0 {
                let Some(down) = exchange.below.pop() else {
                    break;
                };
                exchange.capture(&down);
                self.requests.push(io::Request::Stream { stream: socket, down });
            }
        }
        io::stage::down(&mut self.io, &env, &mut self.requests, &mut self.submit);
        // Deliver completed input and its HTTP demands before classifying an unanswered wait.
        if !self.closing && !self.work_pending(now) && now >= self.deadline {
            if let Some(deadline) = &self.real_deadline {
                match deadline.expired() {
                    Expired::Starved(starved) => self.starved = Some(starved),
                    Expired::Failed(figures) => {
                        if let Some(exchange) = self.exchange.as_mut() {
                            exchange.fail(format!("HTTP exchange timed out: {figures}"));
                        }
                    }
                }
            } else if let Some(exchange) = self.exchange.as_mut() {
                exchange.fail("HTTP exchange timed out".into());
            }
            self.stop();
        }
        self.io.reclaim();
    }
    fn completions(&mut self) -> &mut Queue<kernel::Complete> {
        &mut self.complete
    }
    fn submissions(&mut self) -> &mut Queue<kernel::Submit> {
        &mut self.submit
    }
    fn work_pending(&self, _now: Time) -> bool {
        self.io.is_ready() || !self.complete.is_empty() || !self.events.is_empty() || !self.requests.is_empty()
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        self.io.next_deadline()
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        if self.closing { None } else { Some(self.deadline) }
    }
    fn is_empty(&self) -> bool {
        self.closing
            && self.io.is_empty()
            && self.complete.is_empty()
            && self.submit.is_empty()
            && self.requests.is_empty()
            && self.events.is_empty()
    }
    fn operations(&self) -> u32 {
        io::operations(&limits()).expect("one socket operations")
    }
}
fn drive(mut host: OneShot<'_>, clock: &Clock) -> Result<(), Attempt> {
    let mut kernel = Kernel::open(skein_shell::Config { operations: host.operations() })
        .map_err(|error| Attempt::Failed(Failure::Io(format!("HTTP ring: {error:?}"))))?;
    skein_shell::drive(&mut kernel, clock, &mut host);
    drop(kernel);
    match host.starved {
        Some(starved) => Err(Attempt::Starved(starved)),
        None => Ok(()),
    }
}
fn connect(
    port: u16,
    exchange: &mut ExchangeHost,
    process: Option<u32>,
    patience: Duration,
    arm_deadline: fn(&'static str, Duration) -> Deadline,
) -> OneShot<'_> {
    let mut host = OneShot::new(Some(exchange), Time::ZERO);
    host.process = process;
    host.patience = patience;
    host.arm_deadline = arm_deadline;
    host.arm("the throwaway HTTP connection", Duration::from_millis(100));
    host.requests
        .push(io::Request::Connect { owner: Token::new(0), addr: io::Addr::Ip(([127, 0, 0, 1], port).into()) });
    host
}
pub(super) fn exchange(
    port: u16,
    exchange: &mut ExchangeHost,
    process: Option<u32>,
    patience: Duration,
) -> Result<(), Attempt> {
    drive(connect(port, exchange, process, patience, Deadline::arm), &Clock::new())
}
pub(crate) fn wait(duration: Duration) -> Result<(), Failure> {
    let clock = Clock::new();
    match drive(OneShot::new(None, clock.now().now.saturating_add(duration)), &clock) {
        Ok(()) => Ok(()),
        Err(Attempt::Failed(error)) => Err(error),
        Err(Attempt::Starved(_)) => unreachable!("a polling delay has no unanswered exchange"),
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod patience_tests {
    use super::*;
    use crate::Outgoing;
    use skein_world::testing::deadline::at;

    #[test]
    fn the_answer_uses_the_callers_patience_after_the_connection() {
        const START: Time = Time::from_nanos(7);
        let patience = Duration::from_secs(180);
        for real in [false, true] {
            let mut exchange = ExchangeHost::new(3000, &Outgoing::get("/api/v1/version", None), None, 1024);
            let mut host = connect(3000, &mut exchange, None, patience, |what, patience| at(what, patience, START));
            let connection = host.real_deadline.as_ref().expect("connection deadline").until();
            assert!(connection >= START.saturating_add(Duration::from_millis(100)));
            assert!(connection <= START.saturating_add(Duration::from_millis(100)));
            host.requests.clear();
            if !real {
                host.real_deadline = None;
            }
            host.events.push(io::Event::Connected { owner: Token::new(0) });
            host.iterate(Time::ZERO, Wall::EPOCH);
            if real {
                let answer = host.real_deadline.as_ref().expect("answer deadline").until();
                assert!(answer >= START.saturating_add(patience));
                assert!(answer <= START.saturating_add(patience));
            } else {
                assert_eq!(host.next_policy_deadline(), Some(Time::ZERO.saturating_add(patience)));
            }
        }
    }
}
