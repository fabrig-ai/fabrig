//! A chat's Exits section (temper/docs/design/domain/copies/README.md, 4).
use super::{BriefWords, append, bounds, brief_part};
use crate::{BriefRead, Domain};
use alloc::boxed::Box;
use temper_engine_domain_ways::work::{Refusal, offers};
use temper_protocol_temper_dir::{Exit, ExitKind};

pub(super) fn read(domain: &Domain, project: u32, parts: u32, bytes: u32) -> BriefRead {
    if parts == 0 {
        return BriefRead::Failed(bounds());
    }
    let mut words = BriefWords::with_capacity(bytes, false);
    match project_exits(domain, project) {
        Ok(exits) if exits.is_empty() => {
            append(&mut words, b"- None: this project's ways offer no exit, so nothing you deliver can be offered.");
        }
        Ok(exits) => {
            let landing = landing(&exits);
            for (index, exit) in exits.iter().enumerate() {
                if index > 0 {
                    append(&mut words, b"\n");
                }
                line(&mut words, exit, landing);
            }
        }
        Err(_) => append(&mut words, b"- Exits unavailable: this project's `.temper/` could not be read."),
    }
    brief_part(&words, 1, bytes)
}

fn project_exits(domain: &Domain, project: u32) -> Result<Box<[Exit]>, Refusal> {
    let catalog = offers::catalog(domain.home(project), domain.temper_revision(project))?;
    offers::exits(&catalog)
}

/// The project's landing exit, the first landing exit in `offer` order,
/// through which an exit that lands first lands the chat's commits
/// (temper/docs/design/protocol/way-file.md, 4.4).
fn landing(exits: &[Exit]) -> Option<&[u8]> {
    for exit in exits {
        match exit.kind {
            ExitKind::Landing => return Some(&exit.name),
            ExitKind::Delegate => {}
        }
    }
    None
}

fn line(words: &mut BriefWords, exit: &Exit, landing: Option<&[u8]>) {
    append(words, b"- `");
    append(words, &exit.name);
    append(
        words,
        match exit.kind {
            ExitKind::Landing => b"`, a landing exit: ",
            ExitKind::Delegate => b"`, a delegate exit: ",
        },
    );
    append(words, &exit.headline);
    append(words, b". ");
    if let Some(line) = &exit.line {
        append(words, line);
        append(words, b" ");
    }
    if exit.lands_first()
        && let Some(landing) = landing
    {
        append(words, b"Accepting it lands what you made through `");
        append(words, landing);
        append(words, b"` first, then starts the work. ");
    }
    append(words, b"Deliver with way `");
    append(words, &exit.name);
    append(words, b"`.");
}
