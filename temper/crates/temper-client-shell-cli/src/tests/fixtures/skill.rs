//! A ctl process whose startup opens and later file effects use the same fake tree.
use super::{Frame, OneShot, charter::Case, startup};
use crate::start::{
    Command, parse_with_status,
    skill::{self, Policy, Skill},
};
use std::path::Path;
use temper_shell::directories::EnvironmentEntry;

const VERSION: &str = "9.9.9";
const COMMIT: &str = "abc123";
pub const BINDING: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub const OTHER_BINDING: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const DIRECTORY: &str = "/scratch/Box's ctl/$literal";

pub fn text() -> Box<[u8]> {
    temper_docs::skill::text(VERSION, COMMIT)
}

pub fn bound_text(version: &str, key: &str) -> Box<[u8]> {
    skill::bound_text(version, COMMIT, Path::new(DIRECTORY), key).expect("bound fixture renders")
}

pub fn current_bound() -> Box<[u8]> {
    bound_text(VERSION, BINDING)
}

pub fn bound(
    program: &[u8],
    environment: &[EnvironmentEntry],
    disk: Case,
    replace: bool,
) -> Result<Frame, (u8, String)> {
    start(Skill::For(program), environment, disk, current_bound(), Policy::bound(BINDING, replace))
}

pub fn frame(words: &[&[u8]], environment: &[EnvironmentEntry], disk: Case) -> Result<Frame, (u8, String)> {
    let Command::Skill(form) = parse_with_status(words)? else { unreachable!("fixture skill command") };
    start(form, environment, disk, text(), Policy::Explicit)
}

fn start(
    form: Skill<'_>,
    environment: &[EnvironmentEntry],
    mut disk: Case,
    bytes: Box<[u8]>,
    policy: Policy<'_>,
) -> Result<Frame, (u8, String)> {
    let mut closed = Vec::new();
    let refusal = |why: Box<[u8]>| (1, String::from_utf8_lossy(&why).into_owned());
    let install =
        skill::resolve(form, environment, |path| disk.open_startup(path), |fd| closed.push(fd)).map_err(refusal)?;
    for fd in closed {
        disk.close_startup(fd);
    }
    let host = if let Some((parent, target)) = install {
        let copy = skill::checked(target, bytes, || disk.skill_before(parent, policy)).map_err(refusal)?;
        let startup = startup(None, Some(parent));
        OneShot::install_skill(startup.call_startup(), Some(startup), copy)
    } else {
        OneShot::skill(startup(None, None), bytes)
    }
    .expect("native limits");
    let mut frame = Frame::with_host(host, false, false);
    frame.charter = Some(disk);
    Ok(frame)
}
