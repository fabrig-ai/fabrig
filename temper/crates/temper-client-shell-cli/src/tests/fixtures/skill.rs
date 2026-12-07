//! A ctl process whose startup opens and later file effects use the same fake tree.
use super::{Frame, OneShot, charter::Case, startup};
use crate::start::{Command, parse_with_status, skill};
use temper_shell::directories::EnvironmentEntry;

const VERSION: &str = "9.9.9";
const COMMIT: &str = "abc123";

pub fn text() -> Box<[u8]> {
    temper_client_tools::skill::text(VERSION, COMMIT)
}

pub fn frame(words: &[&[u8]], environment: &[EnvironmentEntry], mut disk: Case) -> Result<Frame, (u8, String)> {
    let Command::Skill(form) = parse_with_status(words)? else { unreachable!("fixture skill command") };
    let mut closed = Vec::new();
    let install = skill::prepare(form, environment, |path| disk.open_startup(path), |fd| closed.push(fd))
        .map_err(|why| (1, String::from_utf8_lossy(&why).into_owned()))?;
    for fd in closed {
        disk.close_startup(fd);
    }
    let (parent, target) = install.map_or((None, None), |install| (Some(install.parent), Some(install.target)));
    let host = OneShot::skill(startup(None, parent), target, text()).expect("native limits");
    let mut frame = Frame::with_host(host, false, false);
    frame.charter = Some(disk);
    Ok(frame)
}
