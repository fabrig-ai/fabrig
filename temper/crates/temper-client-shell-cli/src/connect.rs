//! Explicit Box setup (temper/docs/design/protocol/setup/box-connect.md, 1, 3 and 4).
use crate::{
    bound::{Authorization, Binding, BoundDirectory},
    box_session::{Error, Session, SignedIn},
    limits,
    start::skill::{BoundInstall, preflight_bound},
};
use jig_client::contract::Me;
use skein_lib::{Secret, Time};
use skein_shell::Clock;
use std::path::Path;
use temper_shell::{
    box_connect::{Lease, UNAVAILABLE},
    directories::EnvironmentEntry,
};

#[cfg(test)]
mod tests;

/// Set up the selected running Box without reading stdin or running either agent.
pub fn run(
    program: &[u8],
    data: &Path,
    replace_skill: bool,
    environment: &[EnvironmentEntry],
    version: &str,
    commit: &str,
    clock: &Clock,
) -> u8 {
    let program = match program {
        b"claude" => Program::Claude,
        b"codex" => Program::Codex,
        _ => {
            eprintln!("temper box connect: give claude or codex");
            return 1;
        }
    };
    let setup = Setup { program, data, replace_skill, environment, version, commit, clock };
    match setup.connect(
        |lease, deadline, attempt| {
            let session = Session::new(lease, deadline, clock);
            match attempt {
                Attempt::Verify(bearer, party) => session.verify(bearer, Some(party)).map(Verified::Saved),
                Attempt::Exchange(party) => session.exchange(party).map(Verified::New),
            }
        },
        |skill| skill.install(clock),
    ) {
        Ok(report) => {
            print!("{report}");
            0
        }
        Err(why) => {
            eprintln!("temper box connect: {why}");
            1
        }
    }
}

#[derive(Clone, Copy)]
enum Program {
    Claude,
    Codex,
}

impl Program {
    const fn argument(self) -> &'static [u8] {
        match self {
            Self::Claude => b"claude",
            Self::Codex => b"codex",
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
        }
    }
}

struct Setup<'a> {
    program: Program,
    data: &'a Path,
    replace_skill: bool,
    environment: &'a [EnvironmentEntry],
    version: &'a str,
    commit: &'a str,
    clock: &'a Clock,
}

#[derive(Clone, Copy)]
enum Attempt<'a> {
    Verify(&'a Secret, u64),
    Exchange(Option<u64>),
}

enum Verified {
    Saved(Box<Me>),
    New(SignedIn),
}

impl Setup<'_> {
    // Only the two driven shells are substituted in the scripted setup tests.
    fn connect(
        &self,
        mut drive: impl FnMut(&Lease, Time, Attempt<'_>) -> Result<Verified, Error>,
        install: impl FnOnce(BoundInstall) -> Result<(), String>,
    ) -> Result<String, String> {
        let lease = Lease::open(self.data).map_err(|why| {
            if why == UNAVAILABLE {
                format!(
                    "No live Box handoff at {}. If your Box is stopped, start it with temper box, then try again. \
                     Use the Box's usual data directory (its effective data with fake backends), wait for startup, or restart it on this release.",
                    shown(self.data),
                )
            } else {
                format!("{why}; use ordinary ctl sign-in instead (temper help ctl).")
            }
        })?;
        let binding = Binding::new(lease.data(), lease.deployment()).map_err(fix_setup)?;
        let directory = binding.path(self.environment).map_err(fix_setup)?;
        let skill = preflight_bound(
            self.program.argument(),
            self.environment,
            self.version,
            self.commit,
            &directory,
            binding.key(),
            self.replace_skill,
        )
        .map_err(fix_setup)?;
        let skill_path = skill.path().to_owned();
        let bound = BoundDirectory::setup(binding, self.environment, self.clock).map_err(fix_setup)?;
        let saved = bound.authorization().map_err(fix_setup)?;
        let deadline = self.clock.now().now.saturating_add(limits::DEADLINE);
        let verified = verify_or_exchange(saved.as_ref(), |attempt| drive(&lease, deadline, attempt))
            .map_err(|why| fix_setup(why.to_string()))?;
        let me = match verified {
            Verified::Saved(me) => {
                lease.check().map_err(fix_setup)?;
                bound
                    .resync_authorization(&saved.expect("a verified saved bearer has authorization"))
                    .map_err(keep_failed)?;
                me
            }
            Verified::New(SignedIn { bearer, me }) => {
                bound
                    .publish_authorization_checked(
                        &Authorization { party: me.party.number, bearer: Some(bearer) },
                        || lease.check(),
                    )
                    .map_err(keep_failed)?;
                me
            }
        };
        lease.check().map_err(after_keep)?;
        install(skill).map_err(after_keep)?;
        lease.check().map_err(after_keep)?;
        // Keep the ctl lock until the last check, so no sign-out can intervene.
        let report = report(self.program, &lease, &me, &directory, &skill_path);
        drop(bound);
        Ok(report)
    }
}

fn verify_or_exchange(
    saved: Option<&Authorization>,
    mut drive: impl FnMut(Attempt<'_>) -> Result<Verified, Error>,
) -> Result<Verified, Error> {
    if let Some(saved) = saved
        && let Some(bearer) = &saved.bearer
    {
        match drive(Attempt::Verify(bearer, saved.party)) {
            Err(Error::SignedOut) => (),
            other => return other,
        }
    }
    drive(Attempt::Exchange(saved.map(|saved| saved.party)))
}

fn fix_setup(mut why: String) -> String {
    why.push_str(". Check the Box and the named paths before rerunning the same command.");
    why
}

fn keep_failed(mut why: String) -> String {
    why.insert_str(0, "could not make the Box ctl authorization durable: ");
    why.push_str(". Rerun the same command to verify any visible authorization before trying a new sign-in.");
    why
}

fn after_keep(mut why: String) -> String {
    why.insert_str(0, "ctl is signed in, but setup did not finish: ");
    why.push_str(". With the Box running, rerun the same command to finish skill installation.");
    why
}

fn report(program: Program, lease: &Lease, me: &Me, directory: &Path, skill_path: &Path) -> String {
    let expires = me.sign_in_expires.utc_second();
    let expires = std::str::from_utf8(&expires).expect("UTC second is ASCII");
    let name = String::from_utf8_lossy(me.party.name.bytes());
    format!(
        "Box: {}\nAddress: {}\nParty: {} · {:?}\nRole: deployment owner\nExpires: {expires} if unused; each use renews it\n\
         ctl directory: {}\nSkill: {}\n\
         In {}, try: “Use Temper to show my open work.”\n",
        shown(lease.data()),
        lease.address(),
        me.party.number,
        name,
        shown(directory),
        shown(skill_path),
        program.name(),
    )
}

#[expect(
    clippy::unnecessary_debug_formatting,
    reason = "Debug quotes paths and escapes untrusted terminal control and non-text bytes"
)]
fn shown(path: &Path) -> String {
    format!("{path:?}")
}
