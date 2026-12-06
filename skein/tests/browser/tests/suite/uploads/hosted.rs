use skein_fake_person_browser::harness::{Hosted, Names, Output, Printed, Scripted, Sent, Shown};
use skein_fake_person_browser::person::{Find, Step as PersonStep};
use skein_fake_person_browser::{Harness, Outcome, Play, Script, Setup, Step};
use skein_io::kernel::Spawn;
use skein_lib::Time;
use skein_ui::Role;
use skein_world::{Delegate, Host, HostedProgram, Inherited, Memory, Referee, World};
use skein_world_tests::hosted::{Act, RootMachine, Script as Child};

const SERVER: &str = "/file-story-server";
const LISTENING: &str = "listening ";

enum Process<'a, 'p, 'l> {
    Story(Box<Hosted<'a, 'p, 'l>>),
    Server(Box<Child>),
}

impl Delegate for Process<'_, '_, '_> {
    fn host(&self) -> &dyn Host {
        match self {
            Self::Story(story) => &**story,
            Self::Server(server) => &**server,
        }
    }

    fn host_mut(&mut self) -> &mut dyn Host {
        match self {
            Self::Story(story) => &mut **story,
            Self::Server(server) => &mut **server,
        }
    }
}

struct Settled(bool);

impl Referee<Process<'_, '_, '_>> for Settled {
    fn watch(&mut self, _now: Time, processes: &[Process<'_, '_, '_>]) -> Result<(), String> {
        self.0 = processes.first().is_some_and(Host::is_empty);
        Ok(())
    }

    fn passed(&self) -> bool {
        self.0
    }
}

fn serve<'a, 'p, 'l>(_: &Spawn, inherited: &Inherited) -> Process<'a, 'p, 'l> {
    let output = inherited.pipes.iter().position(|(descriptor, _)| *descriptor == 2).expect("stderr");
    Process::Server(Box::new(Child::child(
        inherited,
        &[Act::ListenAndPrint { output, prefix: LISTENING, suffix: "" }, Act::AnswerRequests(200)],
    )))
}

#[test]
fn a_hosted_story_completes_each_file_step_with_the_scripted_browser() {
    let path: &[u8] = b"/files";
    let mut harness = Harness::new(Setup {
        server: SERVER.into(),
        args: vec![],
        printed: Printed { sent: Sent::Page, prefix: LISTENING.as_bytes(), on: Output::Stderr, names: Names::Address },
        restart: vec![],
        chromium: "/not-a-hosted-program".into(),
        downloads: None,
        expected: vec![],
        origins: vec![],
    });
    let name: &[u8] = b"Take a file";
    let browser = Scripted::new()
        .page(path, Shown { nodes: vec![(b"textbox".as_slice().into(), name.into())], elements: vec![] });
    let files = super::file(super::FILE.into()).into_boxed();
    let find = Find::exactly_named(Role::TextField, name);
    let mut story = Script::new(Box::new([
        Step::Person(PersonStep::Go { address: path.into() }),
        Step::Choose { files: files.clone() },
        Step::Drop { find: find.clone(), files: files.clone() },
        Step::Paste { find, files },
    ]));
    let mut people: [&mut dyn Play; 1] = [&mut story];
    let mut world =
        World::new(0, skein_sim::Config::calm(), Settled(false), Memory::Unchecked).with_machine(RootMachine);
    world.host(HostedProgram { program: SERVER.as_bytes().into(), make: serve, instances: 1, operations: 8 });
    world.spawn_root(skein_sim::Handle::new(1), |root| {
        Process::Story(Box::new(harness.hosted(&mut people, &mut [], browser).at_root(root)))
    });
    let mut settled = world.run();
    let Some(Process::Story(hosted)) = std::mem::take(&mut settled.procs).into_iter().next() else {
        panic!("the hosted story is the root process");
    };
    assert_eq!(hosted.finish(), Outcome::Done);
    drop(settled);
    assert_eq!(story.at(), 4);
}
