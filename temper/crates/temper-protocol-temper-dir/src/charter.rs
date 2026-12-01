//! Whole charter files and their deployment's bounds (temper/docs/design/protocol/temper-dir.md, 3.3, 8–8.1).
use crate::{FILE_BYTES, judge::Report};
use alloc::boxed::Box;
use alloc::string::ToString;
use jig_domain_core_vocabulary::tasks::{REASON_NAMES, Reasons};
use jig_domain_core_vocabulary::{CharterPart, ProjectCharter, limits::parts_owned_bytes};
use skein_lib::{Decimal, List, Writer, bytes, len_u64};
use temper_charter_set::FormatFault;
use temper_engine_domain_room::WakeRoom;

/// Room left for a project charter by one named settings charter.
#[derive(Debug, Hash, PartialEq, Eq)]
pub struct CharterRoom {
    pub name: Box<[u8]>,
    /// None if even a charter with no project words cannot fit.
    pub bytes: Option<u64>,
    pub parts: u32,
    /// First, then later (the room crate's order).
    pub wakes: [WakeRoom; 2],
}

/// The root's newest named settings charters and the bound on a project's set.
#[derive(Debug, Hash, PartialEq, Eq)]
pub struct DeploymentCharters {
    pub offered: Box<[CharterRoom]>,
    pub limit: u32,
    pub reviewer: Option<FloorReviewer>,
}

/// The words a work path uses to recognize that a recipe shares the floor review.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct FloorReviewer {
    pub name: Option<Box<[u8]>>,
    pub instructions: Box<[u8]>,
    pub parts: Box<[CharterPart]>,
}

#[expect(clippy::disallowed_methods, reason = "the protocol decodes charter text and locates invalid UTF-8")]
pub(crate) fn check(path: &[u8], body: &[u8], deployment: &DeploymentCharters, report: &mut Report) {
    let text = match core::str::from_utf8(body) {
        Ok(text) => text,
        Err(error) => {
            let prefix = body.get(..error.valid_up_to()).expect("the UTF-8 error gives its valid prefix");
            let before = bytes::count(prefix, b"\n", FILE_BYTES);
            report.add(path, before.saturating_add(1), bytes::copy_of(b"not UTF-8"));
            return;
        }
    };
    let file = match read_charter_file(text) {
        Ok(file) => file,
        Err(fault) => {
            report.add(path, fault.line, fault.to_string().into_bytes().into_boxed_slice());
            return;
        }
    };
    let stem = path
        .strip_prefix(b".temper/charters/")
        .expect("a charter file is in .temper/charters/")
        .strip_suffix(b".md")
        .expect("the listing held only NAME.md");
    let settings = match &file.settings {
        Some(name) => name.as_bytes(),
        None => stem,
    };
    for room in &deployment.offered {
        if room.name.as_ref() == settings {
            let made = parts(file.parts);
            let parts = u32::try_from(made.len()).expect("the file bounds its parts");
            let word_bytes = len_u64(file.instructions.len())
                .checked_add(parts_owned_bytes(&made).expect("bounded file and parts"))
                .expect("bounded words");
            // None ranks below any populated room: even an empty file cannot fit.
            if room.bytes < Some(word_bytes) || parts > room.parts {
                report.add(path, 0, whole_words(room, word_bytes, parts));
                return;
            }
            for wake in room.wakes {
                let word_bytes = wake.wake.word_bytes(file.instructions.as_bytes(), &made);
                if wake.bytes < Some(word_bytes) {
                    report.add(path, 0, wake_words(&room.name, wake, word_bytes));
                    return;
                }
            }
            return;
        }
    }
    let (line, words) = if file.settings.is_some() {
        // The shared overlay reader locates the key it refuses, including quoted TOML keys.
        let Err(FormatFault::Settings { line, .. }) = temper_charter_set::read_file(text) else {
            unreachable!("a valid project charter with `settings` is not an overlay file");
        };
        (line, bytes::concat(&[b"`settings` names `", settings, b"`, which this deployment's settings don't offer"]))
    } else {
        (0, bytes::concat(&[b"no `settings`, and this deployment offers no charter `", settings, b"`"]))
    };
    report.add(path, line, words);
}

#[expect(clippy::disallowed_methods, reason = "the charter parser takes UTF-8 reason names")]
/// Read one charter file, including its presentation metadata.
///
/// # Errors
/// The project file does not conform to format 1.
pub fn read_charter_file(text: &str) -> Result<temper_charter_set::CharterFile, temper_charter_set::CharterFault> {
    let mut reasons = [""; REASON_NAMES.len()];
    for (slot, name) in reasons.iter_mut().zip(REASON_NAMES) {
        *slot = core::str::from_utf8(name).expect("jig's reason names are ASCII");
    }
    temper_charter_set::read_charter(text, &reasons)
}

fn parts(parts: Box<[temper_charter_set::FilePart]>) -> Box<[CharterPart]> {
    let mut made = List::with_capacity(u32::try_from(parts.len()).expect("the file bounds its parts"));
    for part in parts {
        let mut on = Reasons::EMPTY;
        for reason in &part.reasons {
            on = on.union(Reasons::named(reason.as_bytes()).expect("the reader checked jig's names"));
        }
        made.push(CharterPart { on, instructions: part.text.into_boxed_bytes() }).expect("parts counted");
    }
    made.into_boxed()
}

/// Read the named project charter's words as a work started from this file takes them.
///
/// # Errors
/// The charter cannot be read as a project file.
pub fn read_project_charter(name: &[u8], text: &str) -> Result<ProjectCharter, temper_charter_set::CharterFault> {
    let file = read_charter_file(text)?;
    let settings = match file.settings {
        Some(settings) => settings.into_boxed_bytes(),
        None => Box::from(name),
    };
    Ok(ProjectCharter {
        name: Box::from(name),
        settings,
        instructions: file.instructions.into_boxed_bytes(),
        parts: parts(file.parts),
    })
}

pub(crate) fn check_count(count: u32, deployment: &DeploymentCharters, report: &mut Report) {
    if count > deployment.limit {
        report.add(
            b".temper/charters/",
            0,
            bytes::concat(&[
                Decimal::of(u64::from(count)).as_bytes(),
                b" charters; this deployment's tasks hold at most ",
                Decimal::of(u64::from(deployment.limit)).as_bytes(),
            ]),
        );
    }
}

fn whole_words(room: &CharterRoom, bytes: u64, parts: u32) -> Box<[u8]> {
    bytes::concat(&[
        b"its words take ",
        &grouped(bytes),
        b" bytes and ",
        &grouped(u64::from(parts)),
        b" parts on every wake, as jig counts a run's; charter `",
        &room.name,
        b"` leaves them ",
        &grouped(room.bytes.unwrap_or(0)),
        b" bytes and ",
        &grouped(u64::from(room.parts)),
        b" parts",
    ])
}

fn wake_words(charter: &[u8], wake: WakeRoom, bytes: u64) -> Box<[u8]> {
    bytes::concat(&[
        b"on a ",
        wake.wake.name(),
        b" wake its words take ",
        &grouped(bytes),
        b" bytes ",
        wake.measure.name(),
        b"; charter `",
        charter,
        b"` leaves them ",
        &grouped(wake.bytes.unwrap_or(0)),
    ])
}

fn grouped(value: u64) -> Box<[u8]> {
    let digits = Decimal::of(value);
    let digits = digits.as_bytes();
    let commas = digits.len().saturating_sub(1).checked_div(3).expect("nonzero group size");
    let mut out = Writer::new(digits.len().saturating_add(commas));
    for (index, &digit) in digits.iter().enumerate() {
        if index != 0 && digits.len().saturating_sub(index).is_multiple_of(3) {
            out.put(b",").expect("comma counted");
        }
        out.put(&[digit]).expect("digit counted");
    }
    out.finish()
}
