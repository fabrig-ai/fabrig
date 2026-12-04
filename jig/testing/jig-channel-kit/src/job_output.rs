//! A job crosses a redial and a cold engine start (jig/docs/design/protocol/channel/output.md, 7).
use crate::{
    fixtures,
    processes::{self, Machine, Proc, ServiceHost},
    world::Store,
};
use jig_domain_core::{self as core, engine::party};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_protocol_store::{OutputAnswer, OutputProcess, OutputRead};
use jig_protocol_worker_wire::{self as wire, Record};
use jig_test_domain as root;
use jig_test_service::{PartyOutput, Prepared};
use skein_io::kernel::{Op, Submit};
use skein_lib::{Duration, Reader, ReplyTo, Time, Token};
use skein_world::{Controls, Inherited, StartupRoot};
use std::{cell::RefCell, rc::Rc, sync::OnceLock};

const FIRST_CHUNK: u32 = 2;
const SECOND_BEGIN: u32 = 6;
const LAST_END: u32 = 8;
const SCRIPT: &[u8] = &[1, 2, 3, 4, 5, 6, 7, 8];
const SIGN_IN: Token = Token::new(1);
const CREATE: Token = Token::new(2);

#[derive(Debug, Default)]
pub(crate) struct KeptGate {
    number: u32,
    held: Option<Submit>,
}

impl KeptGate {
    pub(crate) fn holds(&self, submit: &Submit) -> bool {
        self.number != 0 && acknowledgement(submit, self.number)
    }

    pub(crate) fn hold(&mut self, submit: Submit) {
        assert!(self.held.replace(submit).is_none(), "one acknowledgement at the gate");
    }
}

fn acknowledgement(submit: &Submit, number: u32) -> bool {
    let Op::Send { bytes, from: 0, .. } = &submit.kind else { return false };
    bytes.get(..8).and_then(|header| skein_channel::parse_header(header).ok()).is_some_and(|header| {
        header.kind == wire::Kind::OutputKept.number()
            && wire::v22::OutputKept::decode(&wire::CEILINGS, &mut Reader::new(&bytes[8..]))
                .is_ok_and(|kept| kept.number == number)
    })
}

#[derive(Debug, Default)]
pub struct Evidence {
    pub received_before_restart: Vec<u32>,
    pub received_after_restart: Vec<u32>,
    pub committed: Vec<(u64, core::OutputRecord)>,
    pub answer_commit: Option<u64>,
    pub records: [Vec<core::OutputRecord>; 2],
    pub processes: Box<[OutputProcess]>,
}

#[derive(Debug, PartialEq, Eq)]
enum Phase {
    Opening,
    SigningIn,
    Creating,
    Running,
    Restarted,
    FinalKept(Time),
    Answering,
    Reading(u32),
    Done,
}

struct Judge {
    controls: Controls,
    phase: Phase,
    store: Store,
    task: u64,
    attempt: u64,
    seen: usize,
    finding: Option<String>,
    evidence: Rc<RefCell<Evidence>>,
}

impl skein_world::Referee<Proc> for Judge {
    fn act(&mut self, now: Time, procs: &mut [Proc]) {
        if self.finding.is_none() {
            self.finding = self.advance(now, procs).err();
        }
    }

    fn watch(&mut self, _: Time, _: &[Proc]) -> Result<(), String> {
        self.finding.clone().map_or(Ok(()), Err)
    }

    fn overdue(&self, now: Time) -> Option<String> {
        (now > Time::ZERO.saturating_add(Duration::from_secs(30)))
            .then(|| format!("job output did not settle in {:?}: {:?}", self.phase, self.evidence.borrow()))
    }

    fn next_deadline(&self) -> Option<Time> {
        if let Phase::FinalKept(at) = self.phase { Some(at) } else { None }
    }

    fn passed(&self) -> bool {
        self.phase == Phase::Done && self.finding.is_none()
    }

    fn last_word(&self) -> skein_world::LastWord {
        skein_world::LastWord::LastExpectation
    }
}

impl Judge {
    fn observe(&mut self, engine: &mut ServiceHost) -> Result<(), String> {
        let mut evidence = self.evidence.borrow_mut();
        let received = if self.phase == Phase::Running {
            &mut evidence.received_before_restart
        } else {
            &mut evidence.received_after_restart
        };
        for (_, kind, bytes) in &engine.wire.frames[self.seen..] {
            if *kind == wire::Kind::Output.number() {
                let record = wire::v22::Output::decode(&wire::CEILINGS, &mut Reader::new(bytes))
                    .map_err(|why| format!("output frame: {why:?}"))?;
                received.push(record.number);
            }
        }
        self.seen = engine.wire.frames.len();
        for commit in self.store.check(
            &mut engine.files.events,
            &engine.codec,
            fixtures::store_names(),
            &engine.store_limits.root.connector,
        )? {
            for write in commit.writes {
                match write {
                    root::Write::Output { task, record } => {
                        if self.task == 0 {
                            (self.task, self.attempt) = (task, record.attempt);
                        }
                        if (task, record.attempt) != (self.task, self.attempt) {
                            return Err("the same job attempt keeps its output across both cuts".into());
                        }
                        evidence.committed.push((commit.number, record));
                    }
                    root::Write::Save(root::Record::Core(core::Record::Core(core::CoreRecord::Terminal(end))))
                        if end.task == self.task =>
                    {
                        if end.attempt != self.attempt
                            || !matches!(end.end, tasks::End::Finished { result: tasks::TaskResult::Job { ref bytes }, .. }
                                if bytes.as_ref() == b"script complete")
                        {
                            return Err(format!("the original job finishes: {end:?}"));
                        }
                        if evidence.answer_commit.replace(commit.number).is_some() {
                            return Err("one terminal commit for the job".into());
                        }
                    }
                    root::Write::Save(root::Record::Connector {
                        record: jig_test_connector::Record::ProcedureDelegateOutcome { child: None, .. },
                        ..
                    }) => return Err("the fixture procedure's job delegate was refused".into()),
                    _ => {}
                }
            }
        }
        Ok(())
    }

    fn advance(&mut self, now: Time, procs: &mut [Proc]) -> Result<(), String> {
        let [Proc::Engine(engine), Proc::Worker(worker)] = procs else { return Err("one engine and worker".into()) };
        if self.phase == Phase::Done {
            return Ok(());
        }
        self.observe(engine)?;
        if let Some(end) = engine.service.end() {
            return Err(format!("job engine stopped: {end:?}"));
        }
        let ready = engine.wire.admitted_hellos != 0;
        let service = engine.service.engine().ok_or("engine service")?;
        match self.phase {
            Phase::Opening if ready => {
                service.scripted_inputs().push(root::Event::Engine(core::Event::Party(party::In::SignIn {
                    until: None,
                    held: None,
                    reply_to: ReplyTo::new(SIGN_IN),
                    identity: people::Identity {
                        key: people::IdentityKey { provider: 1, subject: b"owner-a".as_slice().into() },
                        login: b"owner".as_slice().into(),
                        name: b"Owner".as_slice().into(),
                    },
                })));
                self.phase = Phase::SigningIn;
            }
            Phase::SigningIn => {
                if let Some(reply) = reply(service, SIGN_IN)? {
                    let people::Reply::SignedIn { sign_in, .. } = reply else {
                        return Err(format!("sign in: {reply:?}"));
                    };
                    service.scripted_inputs().push(create_procedure(sign_in));
                    self.phase = Phase::Creating;
                }
            }
            Phase::Creating => {
                if let Some(reply) = reply(service, CREATE)? {
                    if !matches!(reply, people::Reply::Outcome(people::Outcome::Created { .. })) {
                        return Err(format!("create procedure: {reply:?}"));
                    }
                    self.phase = Phase::Running;
                    engine.output_kept.number = FIRST_CHUNK;
                }
            }
            Phase::Running if engine.output_kept.held.is_some() => {
                self.check_cut(engine.output_kept.number)?;
                if engine.output_kept.number == FIRST_CHUNK {
                    // The simulator resets this send, after the chunk's durable receipt.
                    engine.service.submissions().push(engine.output_kept.held.take().expect("first chunk's receipt"));
                    engine.output_kept.number = SECOND_BEGIN;
                } else {
                    self.phase = Phase::Restarted;
                    self.seen = 0;
                    self.store.crash();
                    self.controls.cut(0, skein_world::Cut::Kill);
                }
            }
            Phase::Restarted => {
                engine.output_kept.number = LAST_END;
                if engine.output_kept.held.is_some() {
                    // Let the worker report Ended and Gone with this receipt still held.
                    self.phase = Phase::FinalKept(now.saturating_add(Duration::from_millis(1)));
                }
            }
            Phase::FinalKept(at) if now >= at => {
                if worker.wire.frames.iter().any(|(_, kind, _)| *kind == wire::Kind::JobAnswer.number()) {
                    return Err("the job answer cannot leave before the last OutputKept".into());
                }
                self.check_cut(LAST_END)?;
                engine.output_kept.number = 0;
                engine.service.submissions().push(engine.output_kept.held.take().expect("last output kept held"));
                self.phase = Phase::Answering;
            }
            Phase::Answering if self.evidence.borrow().answer_commit.is_some() => {
                self.read(service, 0, None);
            }
            Phase::Reading(page) => {
                if let Some((owner, answer)) = service.take_output() {
                    assert_eq!(owner, Token::new(u64::from(page)));
                    match answer {
                        OutputAnswer::Processes { processes, next: None, gone: false } if page == 0 => {
                            self.evidence.borrow_mut().processes = processes;
                            self.read(service, 1, None);
                        }
                        OutputAnswer::Records { records, next, .. } if page == 1 || page == 2 => {
                            self.evidence.borrow_mut().records[(page - 1) as usize].extend(records);
                            if next.is_some() {
                                self.read(service, page, next);
                            } else if page == 1 {
                                self.read(service, 2, None);
                            } else {
                                self.phase = Phase::Done;
                                worker.service.shutdown();
                                engine.service.shutdown();
                            }
                        }
                        other => return Err(format!("output read {page}: {other:?}")),
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn check_cut(&self, number: u32) -> Result<(), String> {
        let evidence = self.evidence.borrow();
        if evidence.committed.len() != number as usize || evidence.answer_commit.is_some() {
            return Err(format!(
                "acknowledgement {number} follows its durable output and precedes the answer: {evidence:?}"
            ));
        }
        Ok(())
    }

    fn read(&mut self, engine: &mut jig_test_service::Engine, page: u32, after: Option<u64>) {
        let task = self.task;
        let read = if page == 0 {
            OutputRead::Processes { task, after: None }
        } else {
            OutputRead::Page { task, attempt: self.attempt, process: page, backwards: false, after }
        };
        engine.read_output(Token::new(u64::from(page)), read, 2, 4096);
        self.phase = Phase::Reading(page);
    }
}

fn reply(engine: &mut jig_test_service::Engine, owner: Token) -> Result<Option<people::Reply>, String> {
    match engine.parties_out().pop() {
        Some(PartyOutput::Held(root::Delivery::Party(party::Out::Reply { to, reply }))) => {
            assert_eq!(to.into_token(), owner);
            Ok(Some(reply))
        }
        Some(_) => Err("unexpected reply while starting the job procedure".into()),
        None => Ok(None),
    }
}

fn create_procedure(sign_in: u64) -> root::Event {
    use jig_domain_contract::{ops, requests::ApplicationScope};
    let mut member = fixtures::people_member(b"run the output script", 0);
    member.executor = people::TaskExecutor::Procedure { connector: 1, code: 1 };
    member.authority.delegation =
        people::Delegation { kinds: Box::new([people::Executor::Job(7)]), tasks: 1, depth: 1 };
    root::Event::Engine(core::Event::Party(party::In::Act {
        act: Box::new(ops::Act {
            by: ops::Actor::Party { reply: ReplyTo::new(CREATE), sign_in, key: [1; 16] },
            scope: ApplicationScope::Project(1),
            ops: skein_lib::List::from_boxed(Box::new([ops::Op::Create {
                batch: ops::Batch::People(Box::new([member])),
            }])),
            compound: false,
        }),
        carrying: None,
        models: Box::new([]),
    }))
}

fn engine(inherited: &Inherited) -> Proc {
    static PREPARED: OnceLock<Prepared> = OnceLock::new();
    let prepared = PREPARED.get_or_init(|| {
        let document = String::from_utf8(fixtures::engine_document())
            .expect("engine JSON")
            .replace(r#""accounts","workers","clients""#, r#""workers""#)
            .replace(r#""tasks.project_tasks":1,"tasks.tree_tasks":1"#, r#""tasks.project_tasks":2,"tasks.tree_tasks":2"#)
            .replace(
                r#""kinds": [{"kind": "charter", "number": 1}]"#,
                r#""kinds": [{"kind": "charter", "number": 1}, {"kind": "procedure", "number": 1}, {"kind": "job", "number": 7}]"#,
            );
        jig_test_service::prepare(document.as_bytes()).expect("job engine configuration").with_scripted_job(SCRIPT.into())
    });
    processes::engine_document(inherited, prepared)
}

fn worker(inherited: &Inherited) -> Proc {
    static PREPARED: OnceLock<Prepared> = OnceLock::new();
    let prepared = PREPARED.get_or_init(|| {
        // An oversized record may go alone. Until it is kept, the next record waits in the hub.
        let document = String::from_utf8(fixtures::WORKER_DOCUMENT.to_vec())
            .expect("worker JSON")
            .replace(r#""hub.slots":1"#, r#""hub.slots":1,"output.room_bytes":1"#);
        jig_test_service::prepare(document.as_bytes()).expect("job worker configuration")
    });
    let root = inherited.roots[0].1;
    let mut proc = processes::worker_document(root, false, false, false, processes::Backend::Direct, prepared);
    let Proc::Worker(host) = &mut proc else { unreachable!("worker factory") };
    host.service.adopt_signals(inherited.signal).expect("worker signals");
    host.service.worker(0).expect("one worker").enable_scripted_jobs();
    proc
}

#[must_use]
pub fn run() -> Evidence {
    let mut files = skein_fake_machine::Machine::new();
    // The channel machine names its engine, client and worker roots by position.
    for _ in 0..3 {
        let root = files.lay(&[]);
        files.close(root);
    }
    let evidence = Rc::new(RefCell::new(Evidence::default()));
    let config = skein_sim::Config::calm();
    let mut world = skein_world::World::new_controlled(584, config, skein_world::Memory::Unchecked, |controls| Judge {
        controls,
        phase: Phase::Opening,
        store: Store::default(),
        task: 0,
        attempt: 0,
        seen: 0,
        finding: None,
        evidence: evidence.clone(),
    })
    .with_machine(Machine(files, None));
    world.spawn_restartable(
        vec![StartupRoot { name: b"state".as_slice().into(), path: b"state".as_slice().into() }],
        engine,
    );
    world.spawn_restartable(
        vec![StartupRoot { name: b"worker".as_slice().into(), path: b"worker".as_slice().into() }],
        worker,
    );
    let mut reset = false;
    let outcome = world.run_with_faults(|host, _, submissions| {
        // Lose the first chunk's acknowledgement, not the chunk. The redial must replay it.
        let cut = host == 0 && !reset && submissions.iter().any(|submit| acknowledgement(submit, FIRST_CHUNK));
        reset |= cut;
        Some(skein_sim::Faults { reset: if cut { 1000 } else { 0 }, ..config.faults })
    });
    assert!(reset, "first chunk acknowledgement cut");
    assert_eq!(
        crate::world::worker_wire(&outcome.procs).adopting_hellos,
        2,
        "the worker offers its job after both cuts"
    );
    assert_eq!(outcome.machine.0.open_handles(), 0, "world closes its files");
    std::mem::take(&mut *evidence.borrow_mut())
}
