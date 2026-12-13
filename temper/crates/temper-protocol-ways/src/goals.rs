//! The reader of a chat's `goals.md` (temper/docs/design/domain/copies/goals-file.md, 1–2).
use crate::Name;
use crate::read_amount;
use crate::way_toml::{control_free, name_words};
use alloc::boxed::Box;
use jig_domain_contract::recipes::is_name;
use skein_lib::{List, bytes};

/// Name within a chat's documents directory.
pub const FILE: &[u8] = b"goals.md";

const FILE_BYTES: usize = 16_384;
const MAX_GOALS: u32 = 16;
const MAX_WAITS: u32 = 16;
const TITLE_BYTES: usize = 120;
const WORDS_BYTES: usize = 4_096;
const HEADING_FORM: &[u8] = b"a goal begins with a line `## NAME: TITLE`";

/// The reading that accompanies an offer push. An older worker has not read it.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub enum Delivery {
    NotRead,
    None,
    Read(Goals),
    Fault(GoalsFault),
}

/// A nonempty list of goals, in the order of their headings.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Goals {
    pub goals: Box<[Goal]>,
}

/// A goal as written; `line` is its heading and `budget` is in spend units.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Goal {
    pub name: Name,
    pub title: Box<[u8]>,
    pub after: Box<[Name]>,
    pub budget: Option<u64>,
    /// Line of the budget, if the file sets it.
    pub budget_line: Option<u32>,
    pub words: Box<[u8]>,
    pub line: u32,
}

/// The first fault, with a one-based line and no path.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct GoalsFault {
    pub line: u32,
    pub why: Box<[u8]>,
}

struct Draft {
    goal: Goal,
    words: Option<(usize, usize)>,
}

/// Read a chat's goals file, without supplying recipe defaults.
#[expect(clippy::disallowed_methods, reason = "the goals file must be UTF-8")]
pub fn read(bytes: &[u8]) -> Result<Goals, GoalsFault> {
    if bytes.len() > FILE_BYTES {
        return Err(fault(1, b"a goals file holds at most 16,384 bytes"));
    }
    let Ok(text) = core::str::from_utf8(bytes) else { return Err(fault(1, b"a goals file is UTF-8")) };
    let mut goals = List::with_capacity(MAX_GOALS);
    let mut current: Option<Draft> = None;
    let mut offset = 0_usize;
    for (index, raw) in text.split_inclusive('\n').enumerate() {
        let line = u32::try_from(index).expect("line count fits the file's bound").saturating_add(1);
        let start = offset;
        offset = offset.saturating_add(raw.len());
        let body = if let Some(body) = raw.strip_suffix('\n') { body.strip_suffix('\r').unwrap_or(body) } else { raw };
        if heading_marker(body) {
            if let Some(draft) = current.take() {
                keep(&mut goals, draft, bytes);
            }
            current = Some(heading(body, line, &goals)?);
        } else if let Some(draft) = &mut current {
            draft.read_line(body, line, start, goals.as_slice())?;
        }
    }
    let Some(last) = current else {
        return Err(GoalsFault { line: 1, why: bytes::concat(&[b"holds no goal; ", HEADING_FORM]) });
    };
    keep(&mut goals, last, bytes);
    Ok(Goals { goals: goals.into_boxed() })
}

// A level-two heading separates goals; other heading levels can be prose.
fn heading_marker(body: &str) -> bool {
    let Some(rest) = body.as_bytes().strip_prefix(b"##") else { return false };
    match rest.first() {
        None | Some(b' ' | b'\t') => true,
        Some(_) => false,
    }
}

fn heading(body: &str, line: u32, earlier: &List<Goal>) -> Result<Draft, GoalsFault> {
    let Some(heading) = body.strip_prefix("## ") else { return Err(fault(line, HEADING_FORM)) };
    let Some((name, title)) = heading.split_once(": ") else { return Err(fault(line, HEADING_FORM)) };
    let name = name.as_bytes();
    let title = title.as_bytes();
    if !is_name(name) {
        return Err(GoalsFault { line, why: name_words(name) });
    }
    if title.is_empty() || title.len() > TITLE_BYTES || !control_free(title) {
        return Err(fault(line, b"a goal's title is 1 to 120 bytes with no control character"));
    }
    if names(earlier.as_slice(), name) {
        return Err(GoalsFault { line, why: bytes::concat(&[b"goal name `", name, b"` is written twice"]) });
    }
    if earlier.len() == MAX_GOALS {
        return Err(fault(line, b"a goals file holds at most 16 goals"));
    }
    Ok(Draft {
        goal: Goal {
            name: bytes::copy_of(name),
            title: bytes::copy_of(title),
            after: Box::default(),
            budget: None,
            budget_line: None,
            words: Box::default(),
            line,
        },
        words: None,
    })
}

impl Draft {
    fn read_line(&mut self, body: &str, line: u32, start: usize, earlier: &[Goal]) -> Result<(), GoalsFault> {
        if let Some(raw) = body.strip_prefix("After:") {
            if self.words.is_some() {
                return Err(fault(line, b"`After:` goes straight under its goal's heading, before its words"));
            }
            if !self.goal.after.is_empty() {
                return Err(fault(line, b"`After:` is written twice"));
            }
            self.goal.after = waits(raw.strip_prefix(' ').unwrap_or_default(), line, earlier)?;
            return Ok(());
        }
        if let Some(raw) = body.strip_prefix("Budget:") {
            if self.words.is_some() {
                return Err(fault(line, b"`Budget:` goes straight under its goal's heading, before its words"));
            }
            if self.goal.budget.is_some() {
                return Err(fault(line, b"`Budget:` is written twice"));
            }
            let Some(budget) = read_amount(raw.strip_prefix(' ').unwrap_or_default().as_bytes()) else {
                return Err(fault(line, b"`Budget:` takes an amount with at most two decimals, as 130 or 1.25"));
            };
            self.goal.budget = Some(budget);
            self.goal.budget_line = Some(line);
            return Ok(());
        }
        if !body.trim_ascii().is_empty() {
            let first = if let Some((first, _)) = self.words { first } else { start };
            let end = start.saturating_add(body.len());
            if end.saturating_sub(first) > WORDS_BYTES {
                return Err(fault(line, b"a goal's words hold at most 4,096 bytes"));
            }
            self.words = Some((first, end));
        }
        Ok(())
    }
}

fn waits(raw: &str, line: u32, earlier: &[Goal]) -> Result<Box<[Name]>, GoalsFault> {
    let why = b"`After:` takes 1 to 16 names of earlier goals";
    let mut after: List<Name> = List::with_capacity(MAX_WAITS);
    for entry in raw.split(',') {
        let name = entry.trim_ascii().as_bytes();
        if name.is_empty() || after.len() == MAX_WAITS {
            return Err(fault(line, why));
        }
        if !names(earlier, name) {
            return Err(GoalsFault {
                line,
                why: bytes::concat(&[b"`After:` names `", name, b"`, which no goal before this one is"]),
            });
        }
        for prior in &after {
            if prior.as_ref() == name {
                return Err(GoalsFault { line, why: bytes::concat(&[b"`After:` names `", name, b"` twice"]) });
            }
        }
        after.push(bytes::copy_of(name)).expect("room for a checked number of waits");
    }
    Ok(after.into_boxed())
}

fn names(goals: &[Goal], name: &[u8]) -> bool {
    for goal in goals {
        if goal.name.as_ref() == name {
            return true;
        }
    }
    false
}

fn keep(goals: &mut List<Goal>, mut draft: Draft, bytes: &[u8]) {
    if let Some((start, end)) = draft.words {
        draft.goal.words = bytes::copy_of(bytes.get(start..end).expect("the words span lines in these bytes"));
    }
    goals.push(draft.goal).expect("a slot checked at each heading");
}

fn fault(line: u32, why: &[u8]) -> GoalsFault {
    GoalsFault { line, why: bytes::copy_of(why) }
}
