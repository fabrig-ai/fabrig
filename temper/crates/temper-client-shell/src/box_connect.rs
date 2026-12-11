//! Client-only setup dispatch (temper/docs/design/protocol/setup/box-connect.md, 1).
use crate::{CLIENT, Capture};
use skein_shell::{Argument, Clock, Command, Reach, Set, Switch};
use std::path::PathBuf;
use temper_shell::{directories, table};

pub(crate) const CONNECT: Command = Command {
    reach: Reach::Words(&["box", "connect"]),
    set: Set::Public,
    forms: &["PROGRAM [--data DATA] [--replace-skill]"],
    line: "Sign ctl in to a running Box as a deployment owner and install a personal Temper skill.",
    arguments: &[Argument { shown: "PROGRAM", line: "claude or codex." }],
    settings: &[&directories::DATA],
    switches: &[Switch {
        name: "replace-skill",
        set: Set::Public,
        line: "Replace this program's one Temper skill, without changing either Box or signing out the other directory.",
        notes: "An edited, standalone or differently bound skill otherwise conflicts; an unchanged skill for this Box can be refreshed.",
    }],
    variables: &[&table::CLAUDE_CONFIG_DIR, skein_shell::Base::State.variable(), &skein_shell::HOME],
    notes: "Run after onboarding in a second terminal and keep the Box running. Select its usual data directory (for fake backends, the reported effective data directory). Connect reads no stdin and launches no agent. This sign-in permits owner writes, not just the skill's examples; use manual ctl sign-in with a separately provisioned role for less authority. Rerun to refresh the skill, or to sign in again after the sign-in was signed out or went unused past its lifetime. See temper help box.",
};

#[derive(Debug, PartialEq, Eq)]
pub struct Arguments<'a> {
    program: &'a [u8],
    data: &'a [directories::Argument],
    replace_skill: bool,
}

/// Parse only the words after `box connect`; do not resolve paths or open anything.
pub fn parse(words: &[directories::Argument]) -> Result<Arguments<'_>, (u8, String)> {
    let Some((program, mut flags)) = words.split_first() else {
        return Err(refused("give claude or codex"));
    };
    if !matches!(program.as_ref(), b"claude" | b"codex") {
        return Err(refused("PROGRAM must be claude or codex"));
    }
    let mut data = &[][..];
    let mut replace_skill = false;
    while let Some((flag, rest)) = flags.split_first() {
        match flag.as_ref() {
            b"--replace-skill" if !replace_skill => {
                replace_skill = true;
                flags = rest;
            }
            b"--data" if data.is_empty() => {
                if !rest.first().is_some_and(|path| !path.is_empty() && !path.starts_with(b"--")) {
                    return Err(refused("--data needs a directory"));
                }
                (data, flags) = flags.split_at(2);
            }
            _ => return Err(refused("invalid or repeated argument")),
        }
    }
    Ok(Arguments { program, data, replace_skill })
}

fn refused(why: &str) -> (u8, String) {
    (1, table::refused(&CLIENT, &CONNECT, why))
}

impl Arguments<'_> {
    pub(super) fn data(&self, captured: &Capture) -> Result<PathBuf, (u8, String)> {
        let working = captured.working.as_ref().map_err(|why| (1, format!("temper box connect: {why}\n")))?;
        directories::resolve_data(self.data, &captured.environment, working).map_err(|why| refused(&why.to_string()))
    }

    pub(super) fn run(self, captured: &Capture) -> Result<u8, (u8, String)> {
        let data = self.data(captured)?;
        Ok(temper_client_shell_cli::connect::run(
            self.program,
            &data,
            self.replace_skill,
            &captured.environment,
            &captured.version,
            &captured.commit,
            &Clock::new(),
        ))
    }
}
