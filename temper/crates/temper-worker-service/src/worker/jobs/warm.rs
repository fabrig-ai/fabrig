//! Warm hook discovery and execution (temper/docs/design/protocol/hooks.md, 2.4).

use alloc::boxed::Box;
use skein_io::kernel::{Pipe, Spawn, Way};
use skein_lib::{Duration, List, Queue, Time, Token};
use temper_worker_domain::{self as root, tooling, warm};

use super::{Mode, Process, Timeout, Worker, hooks, joined, relative};

impl Worker {
    pub(crate) fn warm_request(&mut self, owner: Token, request: warm::Request) {
        match request {
            warm::Request::Find { directory, deadline, ceiling } => self.warm_find(owner, directory, deadline, ceiling),
            warm::Request::Spawn { directory, args, deadline } => {
                // The kernel's Spawn.program supplies argv[0].
                let [program, verb] = args.as_ref() else { unreachable!("warm hook arguments") };
                assert_eq!(program.as_ref(), warm::HOOK, "warm hook path");
                assert_eq!(verb.as_ref(), b"warm", "warm hook verb");
                let path = joined(&[&directory, b"/", warm::HOOK]);
                let env = self.warm_environment(&directory);
                let spawn = self.warm_command(directory, &path, Box::new([verb.clone()]), env);
                self.spawn_job_process(owner, spawn, deadline, Some(Timeout { line: None, cut_bytes: 0 }), Mode::Warm);
            }
            warm::Request::Stop => self.job_request(owner, tooling::Request::Kill { owner }),
            warm::Request::Encode(end) => {
                let bytes = crate::worker_route::warm_result(end, &self.payload).expect("bounded warm result");
                self.events.push(root::Event::Warm { owner, event: warm::Event::Encoded(bytes) });
            }
        }
    }

    fn warm_find(&mut self, owner: Token, directory: Box<[u8]>, deadline: Time, ceiling: u32) {
        let program = joined(&[&directory, b"/", warm::HOOK]);
        let bound = self.env.limits.tooling.path_bytes;
        let found = if !directory.ends_with(b"/tree") || !relative(&program, bound) || !relative(&directory, bound) {
            Err(tooling::hook_failure(warm::HOOK, b"invalid command or directory"))
        } else {
            let spawn = self.warm_command(directory, &program, Box::new([]), Box::new([]));
            self.job_check(owner, spawn, deadline, &program, warm::HOOK, tooling::Hooks::new(true, ceiling))
        };
        match found {
            Ok(()) => {
                self.jobs.checks.get_mut(&owner).expect("warm discovery in flight").discovery = hooks::Discovery::Warm;
            }
            Err(words) => self.events.push(root::Event::Warm { owner, event: warm::Event::NotFound { words } }),
        }
    }

    fn warm_environment(&self, directory: &[u8]) -> Box<[Box<[u8]>]> {
        let base = directory.strip_suffix(b"/tree").expect("warming tree has a base directory");
        let count = u32::try_from(self.agents_environment.len()).expect("bounded agent environment");
        let mut env = List::with_capacity(count.checked_add(2).expect("room for two variables"));
        for entry in &self.agents_environment {
            if !entry.starts_with(b"HOME=") && !entry.starts_with(b"TMPDIR=") {
                env.push(entry.clone()).expect("room for the agent environment");
            }
        }
        env.push(joined(&[b"HOME=", &self.path, b"/", base, b"/home"])).expect("room for HOME");
        env.push(joined(&[b"TMPDIR=", &self.path, b"/", base, b"/home"])).expect("room for TMPDIR");
        env.into_boxed()
    }

    fn warm_command(&self, dir: Box<[u8]>, program: &[u8], args: Box<[Box<[u8]>]>, env: Box<[Box<[u8]>]>) -> Spawn {
        Spawn {
            reach: None,
            program: joined(&[&self.path, b"/", program]),
            args,
            env,
            root: self.directory.expect("worker root"),
            dir,
            pipes: Box::new([
                Pipe { child: 1, way: Way::Out, parent: None },
                Pipe { child: 2, way: Way::Out, parent: None },
            ]),
        }
    }

    pub(super) fn warm_checked(&mut self, owner: Token, end: hooks::End) {
        let event = match end {
            hooks::End::Run { time, .. } => {
                let hooks::HookTime { asked, ceiling, path: _ } = time;
                let asked = asked.unwrap_or(ceiling);
                let cut = if asked > ceiling { Some(warm::Cut { asked, ceiling }) } else { None };
                warm::Event::Found { time: Duration::from_secs(u64::from(asked.min(ceiling))), cut }
            }
            hooks::End::NotRun { exit, tail } => match exit {
                tooling::Exit::Absent => warm::Event::NotFound { words: tooling::hook_failure(warm::HOOK, b"missing") },
                tooling::Exit::NotRun => warm::Event::NotFound { words: tail },
                tooling::Exit::Signal | tooling::Exit::Deadline => warm::Event::FindStopped,
                tooling::Exit::Time | tooling::Exit::Code(_) => unreachable!("discovery does not start a child"),
            },
        };
        self.events.push(root::Event::Warm { owner, event });
    }
}

impl Process {
    pub(super) fn warm_exited(&mut self, events: &mut Queue<root::Event>) {
        let exit = self.exit.take().unwrap_or(tooling::Exit::Signal);
        let event = warm::Event::Exited { exit, signal: self.signal, output: self.tail.tail() };
        events.push(root::Event::Warm { owner: self.owner, event });
    }
}
