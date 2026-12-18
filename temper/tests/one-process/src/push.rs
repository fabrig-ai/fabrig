//! A need reaches a push service and Gone erases its device (domain/forge/being-told.md, 3; testing/fakes.md, 6).
use crate::{
    ctl::{Caller, Command},
    fixtures,
    referee::{self, Store},
    stories,
    world::{self, HarnessProcess, OneProcess, Proc, Story},
};
use skein_io::kernel::{Exit, ServiceSignal};
use skein_lib::{Secret, Time};
use skein_shell::Host;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use temper_playground::{
    machine::{Machine, SignalHost},
    programs,
};
const PEM: &[u8] = include_bytes!("fixtures/vapid.pem");
const ORIGIN: &str = "http://127.0.0.1:31999";
const SECOND_WORK: u64 = 3;
const FIRST_WORK: usize = 8;
const DEADLINE: Time = Time::from_nanos(10_000_000_000);
thread_local! { static ACTIVE: Cell<bool> = const { Cell::new(false) }; }
pub(crate) fn configure(document: &mut temper_playground::documents::Configuration) {
    if ACTIVE.with(Cell::get) {
        // Each figure's resolution checks every family's codec bounds: give them together.
        document.jig_over_all([
            ("tasks.tasks", 8),
            ("tasks.project_tasks", 8),
            ("tasks.tree_tasks", 4),
            ("tasks.spec_bytes", 2048),
            ("tasks.parameters", 10),
            ("tasks.delegates", 2),
            ("tasks.result_bytes", u64::from(jig_domain_tasks::REPORT_FLOOR)),
            ("people.inbox_tasks", 16),
            ("people.operations", 3),
        ]);
        document["world_settings"]["empty_projects"] = true.into();
        document["application"]["push"] = serde_json::json!({
            "key":"push.key", "subject":"mailto:operator@example.test", "services":[ORIGIN]
        });
    }
}
pub(crate) fn given(given: &mut temper_service::stock::Given) {
    if ACTIVE.with(Cell::get) {
        let temper_service::stock::Given::Own { jig, .. } = given else { panic!("fixture defaults") };
        let charter = jig.charters.iter_mut().find(|c| c.number == 2).expect("implementer charter");
        charter.policy.tools.0 |= 1; // Start the way's question recipe.
        charter.policy.waiting = skein_lib::Duration::from_millis(100);
    }
}
pub(crate) fn files(files: &mut temper_service::settings::Files) {
    if ACTIVE.with(Cell::get) {
        files.entries.push((b"push.key".as_slice().into(), Secret::new(PEM.into()))).expect("push fixture");
    }
}
fn provider() -> skein_fake_peers::llm::Peer {
    use skein_fake_llm_domain::api::{Finish, Line, Script, Turn};
    fixtures::scripted_provider(Box::new([Script {
        pace: None,
        cue: b"@push".as_slice().into(),
        turns: Box::new([
            Turn {
                lines: Box::new([Line::Call {
                    name: b"start".as_slice().into(),
                    arguments: br#"{"recipe":"answer","words":"Choose a colour? Blue or Green?"}"#.as_slice().into(),
                }]),
                finish: Finish::ToolCalls,
                tokens: 1,
            },
            Turn {
                lines: Box::new([Line::Call { name: b"wait".as_slice().into(), arguments: b"{}".as_slice().into() }]),
                finish: Finish::ToolCalls,
                tokens: 1,
            },
            Turn {
                lines: Box::new([
                    Line::Call {
                        name: b"finish".as_slice().into(),
                        arguments: br#"{"form":"report","text":"The question waits with the person.","fields":{}}"#
                            .as_slice()
                            .into(),
                    },
                ]),
                finish: Finish::ToolCalls,
                tokens: 1,
            },
        ]),
    }]))
}
#[derive(Clone, Copy, Debug)]
enum Stage {
    Setup,
    First,
    Devices,
    Gone,
    Empty,
    Done,
}
struct Judge {
    finding: Option<String>,
    controls: skein_world::Controls,
    store: Rc<RefCell<Store>>,
    stage: Stage,
    handed: bool,
    answers: usize,
    drained: bool,
    checked: Cell<u64>,
}
impl Judge {
    fn work(caller: &mut Caller, key: &[u8]) {
        caller.commands.push_back(Command::new(&[
            b"work",
            b"start",
            b"--way",
            b"ask-colour",
            b"--as-allowed",
            b"--project",
            b"1",
            b"--key",
            key,
            b"@push",
        ]));
    }
    fn second_parked(&self) -> bool {
        self.store.borrow().rows.values().any(|row| {
            matches!(row,
                temper_engine_domain::Record::Core(jig_domain_core::Record::Tasks(jig_domain_tasks::Stored::Live(task)))
                    if task.number == SECOND_WORK && !task.run().expect("hosted fixture").activation_open
                        && matches!(task.phase, jig_domain_tasks::Phase::Active(jig_domain_tasks::Active::Idle))
            )
        })
    }
    fn devices(&self) -> usize {
        self.store.borrow().rows.values().filter(|row| matches!(row,
            temper_engine_domain::Record::Forge { row } if matches!(row.as_ref(), temper_engine_domain_forge::Stored::Device(_))
        )).count()
    }
}
impl Judge {
    #[expect(clippy::too_many_lines, reason = "the ordered referee checks return their findings at each step")]
    fn act_checked(&mut self, _now: Time, procs: &mut [Proc]) -> Result<(), String> {
        let (first, others) = procs.split_at_mut(1);
        let Proc::Service(service) = &mut first[0] else { return Err(String::from("service first")) };
        let (callers, peers) = others.split_at_mut(1);
        let Proc::Other(HarnessProcess::Calls(caller)) = &mut callers[0] else {
            return Err(String::from("native caller second"));
        };
        let push = peers
            .iter_mut()
            .find_map(|proc| match proc {
                Proc::Other(HarnessProcess::Push(peer)) => Some(peer),
                _ => None,
            })
            .ok_or_else(|| String::from("fake push peer"))?;
        if !self.handed
            && push.address().is_some()
            && let Some(link) = service.service.links().pop()
        {
            let mut sign_in = Command::new(&[b"sign-in", b"-"]);
            sign_in.input = link;
            caller.commands.push_back(sign_in);
            caller.commands.push_back(Command::new(&[
                b"account",
                b"add-key",
                b"1",
                b"/setup/llm.key",
                b"--deployment",
                b"--key",
                b"push-account",
            ]));
            caller.commands.push_back(Command::new(&[
                b"push",
                b"add",
                b"/setup/subscription.json",
                b"--label",
                b"Alice",
                b"--key",
                b"push-device",
            ]));
            caller.commands.push_back(Command::new(&[b"project", b"make", b"Questions", b"--key", b"push-project"]));
            caller.commands.extend(fixtures::adopt_home());
            self.handed = true;
        }
        for answer in &caller.answers[self.answers..] {
            match (&(answer.exit), &(Exit::Code(0))) {
                (left, right) if left != right => {
                    let finding = format!(
                        "push {:?}: {} {}",
                        self.stage,
                        String::from_utf8_lossy(&answer.output),
                        String::from_utf8_lossy(&answer.error)
                    );
                    return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                }
                _ => {}
            }
            match (&(answer.error.len()), &(0)) {
                (left, right) if left != right => {
                    let finding = String::from("assertion `left == right` failed");
                    return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                }
                _ => {}
            }
        }
        self.answers = caller.answers.len();
        match self.stage {
            Stage::Setup
                if self.handed
                    && caller.answers.len() == FIRST_WORK - 1
                    && let Some(revision) =
                        service.service.engine_domain().and_then(|root| root.forge().temper_revision(1)) =>
            {
                if let Some(refused) = &revision.refused {
                    return Err(format!("question way: {}", String::from_utf8_lossy(&refused.words)));
                }
                Self::work(caller, b"push-first");
                self.stage = Stage::First;
            }
            Stage::First if caller.answers.len() == FIRST_WORK && push.received().len() == 1 => {
                let received = &push.received()[0];
                match (&(received.target.as_ref()), &(b"/push/alice")) {
                    (left, right) if left != right => {
                        let finding = String::from("assertion `left == right` failed");
                        return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                    }
                    _ => {}
                }
                match (&(received.topic.as_deref()), &(Some(b"p1".as_slice()))) {
                    (left, right) if left != right => {
                        let finding = String::from("assertion `left == right` failed");
                        return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                    }
                    _ => {}
                }
                match (&(received.ttl), &(86_400)) {
                    (left, right) if left != right => {
                        let finding = String::from("assertion `left == right` failed");
                        return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                    }
                    _ => {}
                }
                match (&(received.urgency.as_ref()), &(b"high")) {
                    (left, right) if left != right => {
                        let finding = String::from("assertion `left == right` failed");
                        return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                    }
                    _ => {}
                }
                match (&(self.devices()), &(1)) {
                    (left, right) if left != right => {
                        let finding = String::from("assertion `left == right` failed");
                        return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                    }
                    _ => {}
                }
                caller.commands.push_back(Command::new(&[b"push", b"list", b"--json"]));
                self.stage = Stage::Devices;
            }
            Stage::Devices if caller.answers.len() == FIRST_WORK + 1 => {
                let document: serde_json::Value = serde_json::from_slice(&caller.answers[FIRST_WORK].output)
                    .map_err(|why| format!("devices JSON: {why:?}"))?;
                match (&(document["devices"].as_array().ok_or_else(|| String::from("devices"))?.len()), &(1)) {
                    (left, right) if left != right => {
                        let finding = String::from("assertion `left == right` failed");
                        return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                    }
                    _ => {}
                }
                push.script(b"/push/alice".as_slice().into(), skein_fake_push::Script::Gone);
                Self::work(caller, b"push-second");
                self.stage = Stage::Gone;
            }
            Stage::Gone if caller.answers.len() == FIRST_WORK + 2 && self.devices() == 0 => {
                match (&(push.received().len()), &(1)) {
                    (left, right) if left != right => {
                        let finding = String::from("Gone records no accepted push");
                        return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                    }
                    _ => {}
                }
                caller.commands.push_back(Command::new(&[b"push", b"list", b"--json"]));
                self.stage = Stage::Empty;
            }
            Stage::Empty if caller.answers.len() == FIRST_WORK + 3 && self.second_parked() => {
                let document: serde_json::Value = serde_json::from_slice(&caller.answers[FIRST_WORK + 2].output)
                    .map_err(|why| format!("devices JSON: {why:?}"))?;
                if !(document["devices"].as_array().ok_or_else(|| String::from("devices"))?.is_empty()) {
                    return Err(String::from("Gone marks the devices document"));
                }
                caller.closed = true;
                push.shutdown();
                self.controls.signal(0, ServiceSignal::Terminate);
                self.stage = Stage::Done;
            }
            Stage::Setup | Stage::First | Stage::Devices | Stage::Gone | Stage::Empty | Stage::Done => {}
        }
        if matches!(self.stage, Stage::Done) && service.service.is_empty() {
            self.drained = true;
            for proc in peers {
                referee::shutdown_peer(proc);
            }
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
    fn watch(&mut self, _now: Time, procs: &[Proc]) -> Result<(), String> {
        if let Some(why) = &self.finding {
            return Err(why.clone());
        }
        for proc in procs {
            if let Proc::Service(service) = proc
                && let Some(why) = &service.observer.finding
            {
                return Err(why.clone());
            }
        }

        let Proc::Service(service) = &procs[0] else { return Err(String::from("service")) };
        // The roots are formatted and scanned whole, dear in every commit: scan them with the device
        // added, with the push received and at the end.
        let due = match self.stage {
            Stage::First => 1,
            Stage::Devices => 2,
            Stage::Done => 3,
            Stage::Setup | Stage::Gone | Stage::Empty => 0,
        };
        if due != 0 && self.checked.replace(due) != due {
            referee::Referee::check_roots(&service.service)?;
        }

        Ok(())
    }
    fn next_deadline(&self) -> Option<Time> {
        (!self.drained).then_some(DEADLINE)
    }
    fn overdue(&self, now: Time) -> Option<String> {
        (!self.drained && now >= DEADLINE).then(|| {
            format!(
                "push story {:?}, devices {}, agent {:?}, tasks {:?}",
                self.stage,
                self.devices(),
                self.store.borrow().agent_records,
                self.store
                    .borrow()
                    .rows
                    .values()
                    .filter_map(|row| match row {
                        temper_engine_domain::Record::Core(jig_domain_core::Record::Tasks(
                            jig_domain_tasks::Stored::Live(task),
                        )) => Some((task.number, task.executor(), &task.phase)),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            )
        })
    }
    fn passed(&self) -> bool {
        self.finding.is_none() && (self.drained)
    }
}
/// One wire path: the fake checks the token before recording the push, then answers Gone.
pub fn run() {
    ACTIVE.with(|active| active.set(true));
    stories::set(Story::Chat { words: b"@push" });
    stories::setup_settings(world::Phase::Story);
    let transport = stories::forge_with_files(Story::Chat { words: b"@push" }, None, &[
        (b".temper/ways.toml", b"offer = ['ask-colour']\n"),
        (b".temper/ways/ask-colour.toml", b"headline = 'Ask for a colour'\nstart = 'ask'\n[tasks.ask]\nexecutor = { agent = 'ask-colour' }\ncontract = 'report'\ndelegates = { answer = {} }\n[tasks.answer]\nexecutor = 'person'\n"),
        (b".temper/charters/ask-colour.md", b"+++\nsettings = 'implementer'\n+++\nAsk the person to choose a colour.\n"),
        (b".temper/charters/chat.md", b"+++\nsettings = 'chat'\n+++\nReply.\n"),
    ]);
    let store = Rc::new(RefCell::new(Store::new()));
    world::lower_store(Some(store.clone()));
    let mut disk = temper_playground::machine::fresh();
    // RFC 8291 Appendix A's user-agent public key and authentication secret.
    let subscription = serde_json::to_vec(&serde_json::json!({
        "endpoint":format!("{ORIGIN}/push/alice"),
        "keys":{"p256dh":"BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4", "auth":"BTBZMqHH6r4Tts7J_aSIgg"}
    })).expect("subscription JSON");
    let setup = disk.lay(&[
        skein_fake_machine::Item::file(b"llm.key", fixtures::LLM_TOKEN).mode(0o600),
        skein_fake_machine::Item::file(b"subscription.json", &subscription).mode(0o600),
    ]);
    disk.close(setup);
    temper_playground::machine::lay_handover(&mut disk, b"/setup/admin.token", temper_playground::fakes::ADMIN_TOKEN);
    let client = disk.reopen_root(2);
    let machine = Machine::new(disk);
    let parameters = world::parameters(&machine, transport.clone());
    let outcome = programs::with(parameters, || {
        let mut simulation = skein_world::World::new_controlled(
            fixtures::SEED,
            skein_sim::Config::calm(),
            skein_world::Memory::Unchecked,
            |controls| Judge {
                finding: None,
                controls,
                store,
                stage: Stage::Setup,
                handed: false,
                answers: 0,
                drained: false,
                checked: Cell::new(u64::MAX),
            },
        )
        .with_machine(machine);
        for (program, roots) in programs::programs::<OneProcess>() {
            simulation.host_roots(program, roots);
        }
        simulation.host_roots(
            crate::ctl::program(|spawn, inherited| {
                Proc::Other(HarnessProcess::Ctl(Box::new(crate::ctl::host(spawn, inherited))))
            }),
            crate::ctl::roots,
        );
        simulation.spawn_restartable(programs::service_roots(), programs::service::<OneProcess>);
        simulation.spawn_root(skein_sim::Handle::new(client.raw()), |root| {
            Proc::Other(HarnessProcess::Calls(Box::new(Caller::scripted(root))))
        });
        simulation.spawn(|| Proc::Peer(Box::new(SignalHost::new(provider(), None))));
        simulation.spawn(|| {
            Proc::Forge(Box::new(SignalHost::new(
                temper_playground::fakes::forge_peer(&transport, fixtures::SEED),
                None,
            )))
        });
        simulation.spawn(|| {
            Proc::Other(HarnessProcess::Push(Box::new(
                skein_fake_peers::push::Peer::new(
                    ([127, 0, 0, 1], 31999).into(),
                    fixtures::peer_limits(),
                    *skein_push::Vapid::from_pkcs8_pem(PEM).expect("VAPID fixture").public(),
                    fixtures::SEED,
                )
                .expect("fake push peer limits"),
            )))
        });
        simulation.run()
    });
    assert!(outcome.procs.iter().all(Host::is_empty), "every push story process drains");
    world::lower_store(None);
    ACTIVE.with(|active| active.set(false));
}
