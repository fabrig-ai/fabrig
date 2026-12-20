//! Drives a real spawn and reap, substituting only the child's scheduler counters.

#![cfg(target_os = "linux")]

use std::path::Path;

use super::World;
use crate::{Controls, Deadline, Expired, Referee, Starved};
use skein_io::kernel::{Complete, Done, Exit, Fd, Op, Spawn, Submit};
use skein_lib::{Duration, Queue, Time, Token, Wall};
use skein_scratch::Scratch;
use skein_shell::{Clock, Host};

const BOUND: Duration = Duration::from_millis(60);
const WAITED: Duration = Duration::from_millis(40);

struct Child {
    root: Fd,
    input: Queue<Complete>,
    output: Queue<Submit>,
    pid: Option<u32>,
    reaped: bool,
}

impl Host for Child {
    fn iterate(&mut self, _: Time, _: Wall) {
        while let Some(complete) = self.input.pop() {
            match (complete.kind, complete.result) {
                (Op::Spawn { .. }, Ok(Done::Spawned { pidfd, .. })) => {
                    self.pid = Some(skein_shell::keeper::child_id(pidfd).expect("spawned child"));
                    self.output.push(Submit { op: Token::new(2), kind: Op::Wait { pidfd, reap: true } });
                    self.output.push(Submit { op: Token::new(4), kind: Op::Close { fd: self.root } });
                }
                (Op::Wait { pidfd, reap: true }, Ok(Done::Exit(Exit::Code(0)))) => {
                    let pid = self.pid.expect("admitted child");
                    assert!(!skein_shell::keeper::process_live(pid).expect("child status"), "reap precedes delivery");
                    self.reaped = true;
                    self.output.push(Submit { op: Token::new(3), kind: Op::Close { fd: pidfd } });
                }
                (Op::Close { .. }, Ok(Done::Nothing)) => {}
                (operation, result) => crate::fail(&format!("{operation:?}: {result:?}")),
            }
        }
    }
    fn completions(&mut self) -> &mut Queue<Complete> {
        &mut self.input
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        &mut self.output
    }
    fn work_pending(&self, _: Time) -> bool {
        !self.input.is_empty()
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        None
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        None
    }
    fn is_empty(&self) -> bool {
        self.reaped
    }
    fn operations(&self) -> u32 {
        2
    }
}

struct Judge {
    controls: Controls,
    deadline: Option<Deadline>,
    reaped: bool,
    starved: Option<Starved>,
}

impl Referee<Child> for Judge {
    fn act(&mut self, _: Time, _: &mut [Child]) {
        if self.deadline.is_none() {
            self.deadline = Some(self.controls.arm_deadline("the owned-child story", BOUND));
        }
    }
    fn watch(&mut self, now: Time, procs: &[Child]) -> Result<(), String> {
        self.reaped = procs.first().expect("child host").reaped;
        let deadline = self.deadline.as_ref().expect("armed on the first act");
        if self.reaped && now >= deadline.until() {
            let Expired::Starved(starved) = deadline.expired() else {
                return Err("the child's retained wait should starve this unanswered deadline".into());
            };
            if starved.figures().tree_waited != Some(WAITED) {
                return Err(format!("lost the reaped child's wait: {}", starved.figures()));
            }
            self.starved = Some(starved);
        }
        Ok(())
    }
    fn next_deadline(&self) -> Option<Time> {
        self.deadline.as_ref().filter(|_| self.reaped).map(Deadline::until)
    }
    fn passed(&self) -> bool {
        false
    }
    fn starved(&mut self) -> Option<Starved> {
        self.starved.take()
    }
}

fn spawn(root: Fd) -> Submit {
    Submit {
        op: Token::new(1),
        kind: Op::Spawn {
            spawn: Box::new(Spawn {
                reach: None,
                root,
                dir: Box::from([]),
                program: Box::from(&b"/bin/true"[..]),
                args: Box::from([]),
                env: Box::from([]),
                pipes: Box::from([]),
            }),
        },
    }
}

#[test]
#[ignore = "selected by the owned-child deadline regression to check the process exit"]
fn reaped_starved_child_story() {
    let mut world = World::new_controlled(|controls| {
        controls.owned.test_wait(WAITED);
        Judge { controls, deadline: None, reaped: false, starved: None }
    });
    let root = skein_shell::open_root(Path::new(".")).expect("fixture root");
    world.spawn_with_fds(vec![root], || {
        let mut output = Queue::with_capacity(2);
        output.push(spawn(root));
        Child { root, input: Queue::with_capacity(2), output, pid: None, reaped: false }
    });
    let _outcome = world.run(&Clock::new(), Duration::from_secs(2));
    crate::fail("the starved verdict must end the test process");
}

#[test]
fn a_reaped_starved_child_passes_the_real_referee_deadline() {
    // The story exits directly on its starved verdict, so the launcher owns the directory.
    let scratch = Scratch::new("owned-child-story");
    let mut command = std::process::Command::new(std::env::current_exe().expect("test binary"));
    if cfg!(panic = "abort") {
        // The verdict exits the subprocess directly, without returning to libtest.
        command.args(["-Z", "unstable-options", "--force-run-in-process"]);
    }
    let result = command
        .current_dir(scratch.path())
        .args([
            "--exact",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
            "real::owned_tests::reaped_starved_child_story",
        ])
        .env("TIERS_ONE_PROCESS", "1")
        .output()
        .expect("isolated real-loop test");
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_eq!(result.status.code(), Some(0_i32), "{stderr}");
    let lines: Vec<_> = stderr.lines().filter(|line| line.starts_with("skein-world: starved:")).collect();
    assert_eq!(lines.len(), 1, "{stderr}");
    assert!(
        lines.first().expect("starvation line").contains("by the owned-child story; tree waited 40 ms (threads)"),
        "{stderr}"
    );
}
