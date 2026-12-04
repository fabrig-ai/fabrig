//! The outside actors, the drain boundary and the kill boundary.
use super::{CoreRecord, HarnessProcess, Proc, Record, STATE, Story, continued, ctl, golden, referee, stories};
use skein_io::kernel::ServiceSignal;
use skein_lib::Time;
use skein_shell::Host;
use std::{cell::RefCell, rc::Rc};

// Setup, two work starts and the keyed message, in caller order.
const SOURCE_SETUP: usize = 9;
const KEPT_ANSWER: usize = SOURCE_SETUP + 2;

fn setup_source(caller: &mut ctl::Caller, link: &[u8]) {
    caller.commands.extend([
        ctl::Command::sign_in(link),
        ctl::Command::new(&[b"project", b"make", b"Demo", b"--key", b"source-project"]),
        ctl::Command::new(&[
            b"forge",
            b"connect",
            b"forgejo-admin",
            b"/setup/upgrade-admin.token",
            b"--api",
            b"127.0.0.1:3000",
            b"--git",
            b"http://127.0.0.1:3000",
            b"--key",
            b"source-forge",
        ]),
        ctl::Command::new(&[b"forge", b"list", b"--until", b"connected:1"]),
        ctl::Command::new(&[
            b"repository",
            b"adopt",
            b"--project",
            b"1",
            b"--owner",
            b"playground",
            b"--name",
            b"widget",
            b"--landing",
            b"main",
            b"--key",
            b"source-home",
        ]),
        ctl::Command::new(&[
            b"account",
            b"add-key",
            b"1",
            b"/setup/llm.key",
            b"--deployment",
            b"--key",
            b"source-account",
        ]),
        ctl::Command::new(&[b"account", b"list", b"--until", b"usable"]),
        ctl::Command::new(&[b"way", b"list", b"--project", b"1"]),
        ctl::Command::new(&[
            b"chat",
            b"start",
            b"--template",
            b"ask-temper",
            b"--project",
            b"1",
            b"Add CSV export to widget",
            b"--key",
            b"source-chat",
        ]),
    ]);
}
#[expect(clippy::struct_excessive_bools, reason = "independent stop, fault, client and upgrade observations")]
pub(super) struct Judge {
    finding: Option<String>,
    controls: skein_world::Controls,
    store: Rc<RefCell<referee::Store>>,
    forge: referee::forge::Forge,
    transport: temper_fake_git_hosted::Typed,
    upgrade: bool,
    stopped: bool,
    released: bool,
    client_started: bool,
    write_released: bool,
    ledger: Rc<RefCell<Vec<skein_fake_forge_domain::Observation>>>,
    finished: bool,
    epoch: u32,
    ticks: u32,
    answer_kept: bool,
    source_starts: usize,
    agent_at: usize,
    attempt_started: bool,
    observed_commit: Option<u64>,
    chat_resumed: bool,
    write_in_flight: bool,
}
impl Judge {
    pub(super) fn new(
        controls: skein_world::Controls,
        store: Rc<RefCell<referee::Store>>,
        transport: temper_fake_git_hosted::Typed,
        upgrade: bool,
        ledger: Rc<RefCell<Vec<skein_fake_forge_domain::Observation>>>,
    ) -> Self {
        Self {
            finding: None,
            controls,
            store,
            forge: referee::forge::Forge::new(transport.clone(), Story::PlaygroundA).keeping_ledger(),
            transport,
            upgrade,
            stopped: false,
            released: false,
            client_started: false,
            write_released: false,
            ledger,
            finished: false,
            epoch: 0,
            ticks: 0,
            answer_kept: false,
            source_starts: 0,
            agent_at: 0,
            attempt_started: false,
            observed_commit: None,
            chat_resumed: false,
            write_in_flight: false,
        }
    }

    fn after_kill(&mut self, first: &Proc, others: &mut [Proc]) -> Result<(), String> {
        if !(STATE.with(|s| s.borrow().killed)) {
            return Err(String::from("only a killed service is replaced by a closer"));
        }
        for proc in others.iter_mut() {
            if let Proc::Other(HarnessProcess::Client(person)) = proc {
                person.finish();
            }
            if let Proc::Other(HarnessProcess::Calls(caller)) = proc {
                caller.closed = true;
            }
            if let Proc::Other(HarnessProcess::Ctl(caller)) = proc {
                caller.drain();
            }
        }
        if !STATE.with(|s| s.borrow().kill_told) {
            for (index, proc) in others.iter().enumerate() {
                if matches!(proc, Proc::Agent(_)) && !proc.is_empty() {
                    self.controls.signal(index + 1, ServiceSignal::Terminate);
                    self.controls.signal(index + 1, ServiceSignal::Terminate);
                }
            }
            STATE.with(|s| s.borrow_mut().kill_told = true);
        }
        self.stopped = true;
        self.stop_peers(others)?;
        self.finished = first.is_empty() && others.iter().all(Host::is_empty);

        Ok(())
    }
    fn start_source_work(&mut self, service: &temper_service::Service, others: &mut [Proc]) -> Result<(), String> {
        if self.upgrade {
            return Ok(());
        }
        let Some(caller) = others.iter_mut().find_map(|proc| match proc {
            Proc::Other(HarnessProcess::Calls(caller)) => Some(caller),
            _ => None,
        }) else {
            return Err("source caller missing".into());
        };
        if let Some(answer) = caller.answers.last()
            && answer.exit != skein_io::kernel::Exit::Code(0)
        {
            let store = self.store.borrow();
            let outcomes = store
                .rows
                .values()
                .filter_map(|row| match row {
                    temper_engine_domain::Record::Core(Record::People(jig_domain_people::Stored::Answer {
                        outcome,
                        ..
                    })) => Some(outcome),
                    _ => None,
                })
                .collect::<Vec<_>>();
            return Err(format!("source ctl: {}; outcomes {outcomes:?}", String::from_utf8_lossy(&answer.error)));
        }
        let Some(revision) = service.engine_domain().and_then(|root| root.forge().temper_revision(1)) else {
            return Ok(());
        };
        if let Some(refused) = &revision.refused {
            return Err(format!("source .temper/: {}", String::from_utf8_lossy(&refused.words)));
        }
        let (way, spec): (&[u8], &[u8]) = match self.source_starts {
            0 if self.store.borrow().rows.values().any(|r| matches!(r, temper_engine_domain::Record::Core(Record::Tasks(jig_domain_tasks::Stored::Live(t))) if t.number == 1 && t.phase == jig_domain_tasks::Phase::Active(jig_domain_tasks::Active::Idle))) => (b"change", b"Export widget's table as CSV"),
            1 if self.forge.forge_complete() => (b"upgrade-probe", b"Golden coding in flight"),
            _ => return Ok(()),
        };
        let key = if self.source_starts == 0 { b"source-csv".as_slice() } else { b"source-coding" };
        caller.commands.push_back(ctl::Command::new(&[
            b"work",
            b"start",
            b"--project",
            b"1",
            b"--way",
            way,
            b"--as-allowed",
            b"--key",
            key,
            spec,
        ]));
        self.source_starts += 1;
        Ok(())
    }
    fn advance_write(&mut self, others: &mut [Proc]) -> Result<(), String> {
        if !self.upgrade
            && !STATE.with(|s| s.borrow().armed)
            && golden::in_flight(&self.store.borrow()).is_some()
            && self.forge.forge_complete()
        {
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                if !s.armed {
                    let store = self.store.borrow();
                    let task = golden::in_flight(&store).expect("mid-run task");
                    s.task = task.number;
                    s.attempt = task.attempt;
                    for proc in others.iter_mut() {
                        if let Proc::Other(HarnessProcess::Calls(caller)) = proc {
                            caller.commands.push_back(ctl::Command::new(&[
                                b"task",
                                b"message",
                                s.task.to_string().as_bytes(),
                                b"remember tail",
                                b"--key",
                                b"remember-tail",
                                b"--json",
                            ]));
                        }
                    }
                    s.armed = true;
                }
            });
        }
        if !self.upgrade && STATE.with(|s| s.borrow().armed && !s.borrow().faulted) && self.store.borrow().rows.values().any(|r| matches!(r,temper_engine_domain::Record::Forge {row} if matches!(row.as_ref(),temper_engine_domain_forge::Stored::Entry {entry,..} if entry.attempt.is_some() && STATE.with(|s| entry.task == s.borrow().task)))) {
            self.transport.forge.borrow_mut().config.timeouts = 1000;
            STATE.with(|s| s.borrow_mut().faulted = true);
        }
        // The message's kept answer precedes the uncertain write, so the stop can
        // observe both without waiting for a later client response to arrive.
        // A retry can reach the same hold after an earlier model connection closed.
        if !self.upgrade
            && !self.write_released
            && others
                .iter()
                .any(|p| matches!(p, Proc::Other(HarnessProcess::Calls(c)) if c.answers.len() == KEPT_ANSWER + 1))
        {
            for proc in others {
                if let Proc::Peer(peer) = proc
                    && peer.is_held(b"upgrade-write")
                {
                    peer.release(b"upgrade-write").map_err(|why| format!("write hold released: {why:?}"))?;
                }
            }
        }
        Ok(())
    }
    fn keep_answer(&mut self, procs: &[Proc]) {
        if self.upgrade || self.answer_kept {
            return;
        }
        for proc in procs {
            if let Proc::Other(HarnessProcess::Calls(caller)) = proc
                && let Some(answer) = caller.answers.get(KEPT_ANSWER)
            {
                STATE.with(|s| s.borrow_mut().kept_answer.clone_from(&answer.output));
                self.answer_kept = true;
            }
        }
    }
    fn continued_ready(&mut self) -> bool {
        let store = self.store.borrow();
        let (task, attempt) = STATE.with(|s| (s.borrow().task, s.borrow().attempt));
        self.attempt_started |= store.agent_records[self.agent_at..].iter().any(|record| {
            matches!(record, referee::AgentRecord::Start {task: found, attempt: next, ..} if *found == task && *next > attempt)
        });
        self.agent_at = store.agent_records.len();
        // After the wires check, rows change only at a committed observation.
        // Re-evaluate absence as well as presence at every such change.
        if self.observed_commit != Some(store.applied) {
            self.chat_resumed = store.rows.values().any(|record| {
                matches!(record, temper_engine_domain::Record::Core(Record::Core(CoreRecord::Turn(turn))) if turn.task == 1 && skein_lib::bytes::find(&turn.transcript, b"Paused chat resumed").is_some())
            });
            self.write_in_flight = store.rows.values().any(|record| {
                matches!(record, temper_engine_domain::Record::Forge {row} if matches!(row.as_ref(), temper_engine_domain_forge::Stored::Flight {task: found, ..} if *found == task))
            });
            self.observed_commit = Some(store.applied);
        }
        self.attempt_started && self.chat_resumed && !self.write_in_flight
    }
    fn advance_client(&mut self, others: &mut [Proc], clients_ready: bool) -> bool {
        if !self.upgrade || !STATE.with(|s| s.borrow().checked) {
            return false;
        }
        let continued = self.continued_ready();
        let live_restore = STATE.with(|s| s.borrow().killed);
        // A resumed copy chat needs a writable workspace. Let the recovered
        // work finish before asking it to claim a worker.
        if clients_ready
            && !self.client_started
            && (!live_restore
                || (self.attempt_started
                    && !self.write_in_flight
                    && others.iter().all(|p| !matches!(p, Proc::Agent(agent) if !agent.is_empty()))))
        {
            self.start_client(others, live_restore);
        }
        if live_restore && continued {
            for proc in others {
                if let Proc::Other(HarnessProcess::Calls(caller)) = proc
                    && !caller.closed
                    && caller.answers.len() == 2
                {
                    Self::start_next_chat(caller);
                }
            }
        }
        continued
    }

    fn start_client(&mut self, others: &mut [Proc], live_restore: bool) {
        for proc in others.iter_mut() {
            if let Proc::Other(HarnessProcess::Calls(caller)) = proc {
                let task = STATE.with(|s| s.borrow().task.to_string());
                caller.commands.push_back(ctl::Command::new(&[
                    b"task",
                    b"message",
                    task.as_bytes(),
                    b"remember tail",
                    b"--key",
                    b"remember-tail",
                    b"--json",
                ]));
                caller.commands.push_back(ctl::Command::new(&[
                    b"task",
                    b"message",
                    b"1",
                    b"Resume paused chat",
                    b"--key",
                    b"resume-paused",
                    b"--json",
                ]));
                if !live_restore {
                    Self::start_next_chat(caller);
                }
            }
        }
        self.client_started = true;
    }
    fn start_next_chat(caller: &mut ctl::Caller) {
        caller.commands.push_back(ctl::Command::new(&[
            b"chat",
            b"start",
            b"--template",
            b"ask-temper",
            b"After upgrade",
            b"--project",
            b"1",
            b"--key",
            b"after-upgrade",
            b"--json",
        ]));
        caller.closed = true;
    }

    fn stop_peers(&mut self, procs: &mut [Proc]) -> Result<(), String> {
        let ended = procs.iter().all(|p| !matches!(p, Proc::Agent(a) if !a.is_empty()));
        for p in procs {
            match p {
                Proc::Peer(peer) => {
                    if ended && !self.released {
                        peer.release(stories::STOP_HOLD).map_err(|why| format!("mid-run hold released: {why:?}"))?;
                        self.released = true;
                    }
                    peer.shutdown();
                }
                Proc::Forge(peer) => peer.shutdown(),
                _ => {}
            }
        }

        Ok(())
    }
}
impl Judge {
    fn act_checked(&mut self, _: Time, procs: &mut [Proc]) -> Result<(), String> {
        self.ticks += 1;
        let epoch = STATE.with(|s| s.borrow().epoch);
        if epoch != self.epoch {
            self.epoch = epoch;
            self.client_started = false;
            self.stopped = false;
            self.finished = false;
            self.released = false;
            self.agent_at = 0;
            self.attempt_started = false;
            self.observed_commit = None;
        }
        let (first, others) = procs.split_at_mut(1);
        let Proc::Service(service) = &mut first[0] else {
            self.after_kill(&first[0], others)?;
            return Ok(());
        };
        if !self.stopped
            && let Some(end) = service.service.end()
        {
            return Err(format!("upgrade service ended before the story settled: {end:?}"));
        }
        if self.ticks >= 100_000 {
            return Err(format!("upgrade bounded turns: {:?}", service.service.wait_state()));
        }
        self.keep_answer(others);
        if !self.upgrade
            && let Some(link) = service.service.links().pop()
        {
            for proc in others.iter_mut() {
                if let Proc::Other(HarnessProcess::Calls(caller)) = proc {
                    setup_source(caller, &link);
                }
            }
        }
        self.start_source_work(&service.service, others)?;
        self.advance_write(others)?;
        let recovery_continued = self.advance_client(others, service.observer.clients_ready);
        let complete = if self.upgrade {
            recovery_continued
                && others.iter().any(|p| matches!(p, Proc::Other(HarnessProcess::Calls(c)) if c.answers.len() == 3))
        } else {
            STATE.with(|s| s.borrow().issue)
                && others
                    .iter()
                    .any(|p| matches!(p, Proc::Other(HarnessProcess::Calls(c)) if c.answers.len() == KEPT_ANSWER + 1))
        };
        if complete && !self.stopped {
            for proc in others.iter() {
                if let Proc::Other(HarnessProcess::Calls(caller)) = proc {
                    for answer in &caller.answers {
                        match (&(answer.exit), &(skein_io::kernel::Exit::Code(0))) {
                            (left, right) if left != right => {
                                let finding = format!("ctl: {}", String::from_utf8_lossy(&answer.error));
                                return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                            }
                            _ => {}
                        }
                    }
                    if self.upgrade {
                        STATE.with(|s| {
                            match (&(caller.answers[0].output), &(s.borrow().kept_answer)) {
                                (left, right) if left != right => {
                                    let finding = String::from("replayed key is answered from its record");
                                    return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                                }
                                _ => {}
                            }

                            Ok(())
                        })?;
                    }
                }
            }
            if self.upgrade {
                continued(&self.store.borrow())?;
            }

            for proc in others.iter_mut() {
                if let Proc::Other(HarnessProcess::Client(person)) = proc {
                    person.finish();
                }
                if let Proc::Other(HarnessProcess::Calls(caller)) = proc {
                    caller.closed = true;
                }
            }
            if !self.upgrade && !(self.store.borrow().rows.values().any(|r| matches!(r,temper_engine_domain::Record::Forge {row} if matches!(row.as_ref(),temper_engine_domain_forge::Stored::Flight {task,..} if STATE.with(|s| *task == s.borrow().task))))) { return Err(String::from("write still in flight at the stop boundary")); }
            if STATE.with(|s| s.borrow().end_after_kill) {
                // The ledger has seen the write, and its flight is still durable.
                // Cut before the service's next turn can receive its answer.
                self.controls.cut(0, skein_world::Cut::Kill);
            } else {
                self.controls.signal(0, ServiceSignal::Terminate);
            }
            self.stopped = true;
        }
        if self.stopped {
            self.stop_peers(others)?;
            self.finished = service.is_empty() && others.iter().all(Host::is_empty);
        }

        Ok(())
    }
}
impl skein_world::Referee<Proc> for Judge {
    fn act(&mut self, now: Time, procs: &mut [Proc]) {
        if self.finding.is_none() {
            self.finding = self.act_checked(now, procs).err();
        }
    }
    fn watch(&mut self, _: Time, procs: &[Proc]) -> Result<(), String> {
        if let Some(why) = &self.finding {
            return Err(why.clone());
        }
        for proc in procs {
            if let Proc::Service(service) = proc
                && let Some(why) = &service.observer.inner.finding
            {
                return Err(why.clone());
            }
        }

        // Keep the fake's write ledger outside the service and peer lifetimes.
        // Forge's branch referee consumes the same observations after this copy.
        if self.stopped {
            self.finished = procs.iter().all(Host::is_empty);
        }
        self.forge.observe(procs)?;
        let observations = self.forge.take_ledger();
        let issue = observations.iter().any(|o| matches!(o, skein_fake_forge_domain::Observation::Opened {title, ..} if title.as_ref() == b"Upgrade once"));
        self.ledger.borrow_mut().extend(observations);
        if issue {
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                if !s.issue {
                    s.issue = true;
                    let Proc::Service(_) = &procs[0] else { return Err(String::from("service")) };
                    self.transport.forge.borrow_mut().config.timeouts = 0;
                }

                Ok(())
            })?;
        }

        Ok(())
    }
    fn next_deadline(&self) -> Option<Time> {
        Some(Time::from_nanos(60_000_000_000))
    }
    fn overdue(&self, now: Time) -> Option<String> {
        (!self.finished && now >= Time::from_nanos(60_000_000_000)).then(|| {
            format!(
                "upgrade stalled (upgrade {}): checked {}, armed {}, faulted {}, issue {}, tasks {:?}",
                self.upgrade,
                STATE.with(|s| s.borrow().checked),
                STATE.with(|s| s.borrow().armed),
                STATE.with(|s| s.borrow().faulted),
                STATE.with(|s| s.borrow().issue),
                self.store
                    .borrow()
                    .rows
                    .values()
                    .filter_map(|row| {
                        if let temper_engine_domain::Record::Core(Record::Tasks(jig_domain_tasks::Stored::Live(task))) =
                            row
                        {
                            Some((task.number, task.attempt, task.turn(), &task.phase))
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>()
            )
        })
    }
    fn passed(&self) -> bool {
        self.finding.is_none() && (self.finished)
    }
}
