//! Trial hooks use the same file check and process lifecycle as the other job hooks.
//! Unlike a tooling command, their only arguments are the source and the test ids.

use alloc::boxed::Box;
use skein_io::kernel::{Pipe, Spawn, Way};
use skein_lib::{Time, Token};
use temper_service_core::limits::HOOK_TIME;
use temper_worker_domain::{self as root, tooling, trial};

use super::{Mode, Process, Timeout, Worker, hooks, joined, relative};

impl Worker {
    pub(crate) fn trial_request(&mut self, owner: Token, request: trial::Request) {
        match request {
            trial::Request::Find { directory, deadline, ceiling } => {
                self.trial_find(owner, directory, deadline, ceiling);
            }
            trial::Request::Spawn { directory, args, deadline } => {
                let (_, spawn) = self.trial_command(directory, args);
                self.spawn_job_process(owner, spawn, deadline, Some(Timeout { line: None, cut_bytes: 0 }), Mode::Trial);
            }
            trial::Request::Stop => self.job_request(owner, tooling::Request::Kill { owner }),
            trial::Request::Encode(result) => {
                let bytes = crate::worker_route::trial_result(&result, &self.payload).expect("bounded trial result");
                self.events.push(root::Event::Trial { owner, event: trial::Event::Encoded(bytes) });
            }
        }
    }

    fn trial_find(&mut self, owner: Token, directory: Box<[u8]>, deadline: Time, ceiling: u32) {
        let (program, spawn) = self.trial_command(directory, Box::new([]));
        let bound = self.env.limits.tooling.path_bytes;
        let found = if !relative(&program, bound) || !relative(&spawn.dir, bound) {
            Err(tooling::hook_failure(trial::HOOK, b"invalid command or directory"))
        } else {
            self.job_check(owner, spawn, deadline, &program, trial::HOOK, tooling::Hooks::new(true, ceiling))
        };
        match found {
            Ok(()) => {
                self.jobs.checks.get_mut(&owner).expect("trial discovery in flight").discovery =
                    hooks::Discovery::Trial;
            }
            Err(words) => self.events.push(root::Event::Trial { owner, event: trial::Event::NotFound { words } }),
        }
    }

    fn trial_command(&self, directory: Box<[u8]>, args: Box<[Box<[u8]>]>) -> (Box<[u8]>, Spawn) {
        let program = joined(&[&directory, b"/", trial::HOOK]);
        let spawn = Spawn {
            reach: None,
            program: joined(&[&self.path, b"/", &program]),
            args,
            env: Box::new([
                joined(&[b"PATH=", &self.env.limits.tooling.path]),
                joined(&[b"HOME=", &self.path, b"/", &directory]),
                b"LANG=C.UTF-8".as_slice().into(),
            ]),
            root: self.directory.expect("worker root"),
            dir: directory,
            pipes: Box::new([
                Pipe { child: 1, way: Way::Out, parent: None },
                Pipe { child: 2, way: Way::Out, parent: None },
            ]),
        };
        (program, spawn)
    }

    pub(super) fn trial_checked(&mut self, owner: Token, end: hooks::End) {
        let event = match end {
            hooks::End::Run { time, .. } => {
                let timing = super::command_time(time, b"trial", HOOK_TIME);
                if let Some(line) = timing.cut {
                    super::above(&mut self.events, owner, tooling::Event::TimeCut { owner, line });
                }
                trial::Event::Found { time: timing.duration }
            }
            hooks::End::NotRun { exit, tail } => match exit {
                tooling::Exit::Absent => {
                    trial::Event::NotFound { words: tooling::hook_failure(trial::HOOK, b"missing") }
                }
                tooling::Exit::NotRun => trial::Event::NotFound { words: tail },
                tooling::Exit::Signal | tooling::Exit::Deadline => trial::Event::FindStopped,
                tooling::Exit::Time | tooling::Exit::Code(_) => unreachable!("discovery does not start a child"),
            },
        };
        self.events.push(root::Event::Trial { owner, event });
    }
}

impl Process {
    pub(super) fn trial_exited(&mut self, events: &mut skein_lib::Queue<root::Event>) {
        let exit = self.exit.take().unwrap_or(tooling::Exit::Signal);
        let output = self.tail.tail();
        let event = trial::Event::Exited { exit, output, cpu: self.cpu };
        events.push(root::Event::Trial { owner: self.owner, event });
    }
}
