//! The box's scripted copy chat through native ctl (temper/docs/design/testing/qa/setups.md, 2).
use crate::{
    ctl::{self, Answer, Caller, Command},
    fixtures,
    world::HarnessProcess,
};
use skein_fake_forge_domain::api;
use skein_io::kernel::{Exit, ServiceSignal};
use skein_lib::{Duration, Time};
use skein_shell::Host;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use temper_fake::{backends, credential, forge, llm};
use temper_playground::{
    Links, documents,
    machine::{self, Machine, SignalHost},
    programs::{self, Harness},
};

const MODEL: SocketAddr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 7101));
const REPO: &[u8] = b"work/hello";
const MAIN: &[u8] = b"main";
const FILE: &[u8] = b"notes/copy.txt";
const CONTENT: &[u8] = b"Written in the chat's own copy on the local fake box.\n";
const TITLE: &str = "Add a copy note";
const WORDS: &[u8] = b"Add a copy note to hello.";
const DEADLINE: Time = Time::ZERO.saturating_add(Duration::from_secs(1200));

struct CopyChat;
impl Harness for CopyChat {
    type Service = ();
    type Process = HarnessProcess;

    fn agent_workspace_roots() -> u32 {
        2 // the copy and its sibling documents directory
    }

    fn agent_llm_address() -> Option<SocketAddr> {
        Some(MODEL)
    }
}
type Proc = programs::Process<CopyChat>;

fn setup(caller: &mut Caller) {
    let api = fixtures::FORGE.to_string();
    let git = format!("http://{api}");
    caller.commands.extend([
        Command::new(&[b"project", b"make", b"Hello", b"--key", b"qa-hello-project"]),
        Command::new(&[
            b"forge",
            b"connect",
            b"forgejo-admin",
            b"/setup/forgejo-admin.token",
            b"--first",
            REPO,
            b"--project",
            b"Hello",
            b"--api",
            api.as_bytes(),
            b"--git",
            git.as_bytes(),
            b"--git-program",
            b"/usr/bin/git",
            b"--key",
            b"qa-hello",
        ]),
        Command::new(&[b"forge", b"list", b"--until", b"made:1"]),
        Command::new(&[b"account", b"add-key", b"1", b"/setup/llm.key", b"--key", b"qa-model"]),
        Command::new(&[b"account", b"list", b"--until", b"usable"]),
        Command::new(&[b"way", b"list", b"--project", b"Hello"]),
    ]);
}

fn output(answer: &Answer, call: usize) -> &str {
    assert_eq!(
        answer.exit,
        Exit::Code(0),
        "ctl call {call}: {}\n{}",
        String::from_utf8_lossy(&answer.output),
        String::from_utf8_lossy(&answer.error)
    );
    std::str::from_utf8(&answer.output).expect("ctl output")
}

fn number(text: &str, prefix: &str) -> u64 {
    text.split_once(prefix)
        .unwrap_or_else(|| panic!("missing {prefix:?}: {text}"))
        .1
        .split(|c: char| !c.is_ascii_digit())
        .next()
        .expect("task number")
        .parse()
        .expect("numeric task number")
}

fn check_file(forge: &skein_fake_peers::forge::Forge, head: u64) {
    let commit = forge.domain.object(head).expect("commit on work/hello");
    assert_eq!(commit.tree.get(FILE).map(AsRef::as_ref), Some(CONTENT));
}

fn commit_prefix(commit: u64, digits: usize) -> String {
    let id = skein_fake_forge_domain::commit_bytes(commit);
    let text = temper_engine_domain_forge::commit_text(&id);
    std::str::from_utf8(&text[..digits]).expect("commit hex").to_owned()
}

fn check_offer(forge: &skein_fake_peers::forge::Forge, text: &str, chat: u64, base: u64) {
    assert!(text.lines().any(|line| line == "met"), "offered wait did not hold:\n{text}");
    assert_eq!(forge.domain.branch(REPO, MAIN), Some(base), "main has not moved before acceptance");
    let offer = format!("temper/{chat}/o{chat}");
    let head = forge.domain.branch(REPO, offer.as_bytes()).expect("offer pinned before acceptance");
    assert_ne!(head, base);
    check_file(forge, head);
    let commit = forge.domain.object(head).expect("offer commit");
    assert_eq!(commit.message.split(|byte| *byte == b'\n').next(), Some(TITLE.as_bytes()));
    let offer =
        format!("\noffer 1 for land: Land what you and the agent made, \"{TITLE}\"\n  {},", commit_prefix(head, 7));
    assert!(text.contains(&offer), "{text}");
}

fn check_main(forge: &skein_fake_peers::forge::Forge, base: u64) {
    let main = forge.domain.branch(REPO, MAIN).expect("work/hello's landed main");
    assert_ne!(main, base);
    check_file(forge, main);
    let api::Answer::Checks(checks) =
        forge.domain.inspect(&forge.config, REPO, &api::Read::Checks { commit: main }).expect("main's CI")
    else {
        panic!("forge checks");
    };
    assert!(checks.iter().any(|check| check.status.context.as_ref() == b"check"));
    assert!(checks.iter().all(|check| check.status.state == api::Check::Passed), "{checks:?}");
}

struct Judge {
    controls: skein_world::Controls,
    transport: temper_fake_git_hosted::Typed,
    queued: bool,
    checked: usize,
    base: u64,
    chat: u64,
    change: u64,
    stopping: bool,
}

impl Judge {
    fn next(&mut self, text: &str) -> Option<Command> {
        let forge = self.transport.forge.borrow();
        let command = match self.checked {
            7 => {
                self.base = forge.domain.branch(REPO, MAIN).expect("work/hello's initial main");
                Command::new(&[
                    b"chat",
                    b"start",
                    b"--project",
                    b"Hello",
                    b"--as-allowed",
                    b"--key",
                    b"qa-copy-chat",
                    WORDS,
                ])
            }
            8 => {
                self.chat = number(text, "done: task ");
                let notice = "Your chat saves its copy and its documents at each turn's end, \
                              where whoever can read the repository can read them.";
                assert!(text.lines().any(|line| line == notice), "{text}");
                Command::new(&[
                    b"task",
                    b"show",
                    self.chat.to_string().as_bytes(),
                    b"--until",
                    b"offered",
                    b"--timeout",
                    b"300",
                ])
            }
            9 => {
                check_offer(&forge, text, self.chat, self.base);
                Command::new(&[
                    b"task",
                    b"accept",
                    self.chat.to_string().as_bytes(),
                    b"1",
                    b"--as-allowed",
                    b"--key",
                    b"qa-copy-accept",
                ])
            }
            10 => {
                self.change = number(text, "landing: task ");
                Command::new(&[
                    b"change",
                    b"show",
                    self.change.to_string().as_bytes(),
                    b"--until",
                    b"landed",
                    b"--timeout",
                    b"900",
                ])
            }
            11 => Command::new(&[
                b"landing",
                b"history",
                b"--project",
                b"Hello",
                b"--change",
                self.change.to_string().as_bytes(),
            ]),
            12 => {
                let main = forge.domain.branch(REPO, MAIN).expect("work/hello's landed main");
                let landed = format!(" landed change {} head {}", self.change, commit_prefix(main, 12));
                assert!(text.lines().any(|line| line.ends_with(&landed)), "{text}");
                Command::new(&[b"task", b"show", self.chat.to_string().as_bytes()])
            }
            _ => return None,
        };
        Some(command)
    }
}

impl skein_world::Referee<Proc> for Judge {
    fn act(&mut self, _: Time, procs: &mut [Proc]) {
        let [
            Proc::Service(service),
            Proc::Other(HarnessProcess::Calls(caller)),
            Proc::Peer(model),
            Proc::Forge(peer),
            ..,
        ] = procs
        else {
            panic!("service, ctl caller and the box's two peers");
        };
        while let Some(note) = service.service.notes().pop() {
            use temper_service::{EngineNote, Note, worker_alone};
            match note {
                Note::Engine(EngineNote::RunFailed(failure)) => {
                    eprintln!("run failed: {}", String::from_utf8_lossy(&failure.detail));
                }
                Note::Worker(worker_alone::Note::Unprepared { detail, .. }) => {
                    eprintln!("unprepared: {}", String::from_utf8_lossy(&detail));
                }
                Note::Engine(EngineNote::RunRefused(_) | EngineNote::BriefFailed { .. })
                | Note::Worker(worker_alone::Note::AgentStopped { .. }) => eprintln!("{note:?}"),
                _ => {}
            }
        }
        if self.stopping {
            return;
        }
        if !self.queued {
            if let Some(link) = service.service.links().pop() {
                caller.sign_in(&link);
                setup(caller);
                self.queued = true;
            }
            return;
        }
        if self.checked == caller.answers.len() {
            return;
        }
        for answer in &caller.answers[self.checked..] {
            self.checked += 1;
            if self.checked == 10 && answer.exit != Exit::Code(0) {
                eprintln!("offered wait before accept:\n{}", output(&caller.answers[8], 9));
            }
            output(answer, self.checked);
        }
        let text = output(&caller.answers[self.checked - 1], self.checked);
        if self.checked == 13 {
            let change = format!("change: task {}, landed", self.change);
            assert!(text.lines().any(|line| line == change), "{text}");
            check_main(&self.transport.forge.borrow(), self.base);
            eprintln!("chat-landed: chat {}, offered wait met, offer 1 accepted, change {}", self.chat, self.change);
            caller.closed = true;
            self.controls.signal(0, ServiceSignal::Terminate);
            model.shutdown();
            peer.shutdown();
            self.stopping = true;
        } else if let Some(command) = self.next(text) {
            caller.commands.push_back(command);
        }
    }

    fn watch(&mut self, _: Time, procs: &[Proc]) -> Result<(), String> {
        if let Proc::Service(service) = &procs[0]
            && let Some(end) = service.service.end()
            && (!self.stopping || *end != temper_service::End::Engine(temper_service::EngineEnd::Drained))
        {
            return Err(format!("chat-landed service ended: {end:?}"));
        }
        Ok(())
    }

    fn next_deadline(&self) -> Option<Time> {
        Some(DEADLINE)
    }

    fn overdue(&self, now: Time) -> Option<String> {
        (now >= DEADLINE).then(|| format!("chat-landed did not settle (chat {}, change {})", self.chat, self.change))
    }

    fn passed(&self) -> bool {
        self.stopping
    }
}

/// Walk the fresh box's ctl recipe with the generated fake model and Forgejo documents.
pub fn run() {
    let mut document = documents::world_document();
    documents::chat_policy(&mut document);
    // The change's repository grants need the stock task authority bound, not the chat-only fixture's.
    let stock = jig_protocol_config::stock().core.tasks;
    // Keep the chat and its change together, including the copy's named authority and landing recipe.
    document.jig_over_all([
        ("tasks.authority_bytes", u64::from(stock.authority_bytes)),
        // The create member holds the offer's way and repository-scoped authority.
        ("people.amendment_bytes", 2055),
        ("tasks.tasks", 4),
        ("people.inbox_tasks", 8),
        ("tasks.project_tasks", 4),
        ("tasks.tree_tasks", 6),
        // The accepted change carries the repository, base, title, source, copy holder and way.
        ("tasks.parameters", 6),
        ("tasks.spec_bytes", 2048),
        ("fleet.attempts", 4),
        ("fleet.turns", 16),
    ]);
    document["world_settings"]["empty_projects"] = true.into();
    let catalogue = &mut document["world_settings"]["llm"];
    catalogue["providers"][0]["name"] = "openai".into();
    catalogue["providers"][0]["models"][0] = "gpt-6.1-sol".into();
    catalogue["endpoints"][0]["provider"] = "openai".into();
    catalogue["models"][0]["name"] = "gpt-6.1-sol".into();
    let paths = backends::Paths {
        config: b"/config".as_slice().into(),
        data: b"/setup".as_slice().into(),
        cache: b"/cache".as_slice().into(),
        bundle: b"/config/bundle".as_slice().into(),
        claude: b"/config/fake-claude".as_slice().into(),
    };
    let peers = backends::Peers {
        github: (Ipv4Addr::LOCALHOST, 7103).into(),
        oauth: (Ipv4Addr::LOCALHOST, 7104).into(),
        llm: MODEL,
        forgejo: fixtures::FORGE,
    };
    let box_documents = backends::rewrite(&serde_json::to_vec(&document).expect("deployment JSON"), &paths, &peers)
        .expect("box's generated fake backends");
    let seed = backends::SEED;
    let model = llm::Document::decode(&box_documents.llm).expect("box model document").with_strict(true);
    let forge = forge::Document::decode(&box_documents.forgejo).expect("box Forgejo document");
    let key = credential::credential(seed, credential::KEY);
    let token = credential::credential(seed, credential::ADMIN_TOKEN);
    let model = llm::peer(llm::configuration(&model, &key, seed)).expect("box model peer");
    let (peer, shared) = forge::peer(&forge, &token, seed).expect("box forge peer");
    let (_, table) = forge.seed(seed);
    let transport = temper_fake_git_hosted::Typed::new(shared, &table);
    let mut disk = machine::fresh();
    machine::setup(&mut disk);
    machine::lay_handover(&mut disk, b"/setup/llm.key", &key);
    machine::lay_handover(&mut disk, b"/setup/forgejo-admin.token", &token);
    let root = disk.reopen_root(2);
    let machine = Machine::new(disk);
    let parameters = programs::Parameters {
        deployment: document.into(),
        seed,
        links: Links::Keep,
        forge: transport.clone(),
        route: Some(forge::git_limits().git()),
        disk: machine.0.clone(),
    };
    let outcome = programs::with(parameters, || {
        let mut world = skein_world::World::new_controlled(
            seed,
            skein_sim::Config::calm(),
            skein_world::Memory::Unchecked,
            |controls| Judge {
                controls,
                transport,
                queued: false,
                checked: 0,
                base: 0,
                chat: 0,
                change: 0,
                stopping: false,
            },
        )
        .with_machine(machine);
        for (program, roots) in programs::programs::<CopyChat>() {
            world.host_roots(program, roots);
        }
        world.host_roots(
            ctl::program(|spawn, inherited| Proc::Other(HarnessProcess::Ctl(Box::new(ctl::host(spawn, inherited))))),
            ctl::roots,
        );
        world.spawn_restartable(programs::service_roots(), programs::service::<CopyChat>);
        world.spawn_root(skein_sim::Handle::new(root.raw()), |root| {
            Proc::Other(HarnessProcess::Calls(Box::new(Caller::scripted(root))))
        });
        world.spawn(|| Proc::Peer(Box::new(SignalHost::new(model, None))));
        world.spawn(|| Proc::Forge(Box::new(SignalHost::new(peer, None))));
        world.run()
    });
    assert!(outcome.procs.iter().all(Host::is_empty), "deployment and its peers drained");
    assert_eq!(outcome.procs[0].exit(), Some(Exit::Code(0)), "service drained successfully");
    assert!(machine::roots_are_released(), "all supplied agent roots were released");
}
