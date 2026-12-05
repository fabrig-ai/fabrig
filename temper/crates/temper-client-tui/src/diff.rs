//! Lines of a copy's changes (temper/docs/design/client/tui/pages/copy.md, 10, A diff).
use alloc::boxed::Box;
use skein_lib::{List, bytes};

/// One drawn line of a unified diff.
#[derive(Debug, PartialEq, Eq)]
pub enum DiffLine<'a> {
    /// A hunk's start: its file's path and its first line on the new side,
    /// or no line number if the file was removed.
    Hunk { path: &'a [u8], line: Option<u32> },
    /// An added line, numbered on the new side.
    Added { line: u32, text: &'a [u8] },
    /// A removed line.
    Removed { text: &'a [u8] },
    /// A context line, numbered on the new side.
    Context { line: u32, text: &'a [u8] },
}

/// Reads skein's unified text up to the first malformed or incomplete line.
/// Paths and text borrow the input, without the file prefixes, marks or line feeds.
#[must_use]
pub fn diff_lines(diff: &[u8]) -> Box<[DiffLine<'_>]> {
    let mut input = diff;
    let mut drawn = List::uncapped();
    let mut file = None;
    let mut hunk = Hunk { old_left: 0, new_left: 0, next_new: None };
    let mut marker_allowed = false;
    // Each pass consumes at least one line feed or stops.
    for _ in 0..diff.len() {
        let Some(line) = take_until(&mut input, b"\n") else { break };
        if line == b"\\ No newline at end of file" && marker_allowed {
            marker_allowed = false;
            continue;
        }
        let item = if hunk.old_left != 0 || hunk.new_left != 0 {
            // Within the counts, even text starting with --- or +++ is a body line.
            let Some(item) = hunk.text(line) else { break };
            marker_allowed = true;
            item
        } else {
            marker_allowed = false;
            if let Some(old) = line.strip_prefix(b"--- ") {
                let Some(new) = take_until(&mut input, b"\n") else { break };
                file = file_path(old, new);
                if file.is_none() {
                    break;
                }
                continue;
            }
            let Some((path, removed)) = file else { break };
            let Some(next) = Hunk::read(line) else { break };
            hunk = next;
            DiffLine::Hunk { path, line: if removed { None } else { hunk.next_new } }
        };
        if drawn.push(item).is_err() {
            break;
        }
    }
    drawn.into_boxed()
}

fn take_until<'a>(input: &mut &'a [u8], delimiter: &[u8]) -> Option<&'a [u8]> {
    let at = bytes::find(input, delimiter)?;
    let (head, tail) = input.split_at_checked(at)?;
    *input = tail.strip_prefix(delimiter)?;
    Some(head)
}

fn file_path<'a>(old: &'a [u8], new: &'a [u8]) -> Option<(&'a [u8], bool)> {
    let old_path = path(old, b"a/");
    if old != b"/dev/null" && old_path.is_none() {
        return None;
    }
    let new = new.strip_prefix(b"+++ ")?;
    if new == b"/dev/null" { Some((old_path?, true)) } else { Some((path(new, b"b/")?, false)) }
}

fn path<'a>(side: &'a [u8], prefix: &[u8]) -> Option<&'a [u8]> {
    let path = side.strip_prefix(prefix)?;
    if path.is_empty() { None } else { Some(path) }
}

struct Hunk {
    old_left: u64,
    new_left: u64,
    next_new: Option<u32>,
}

impl Hunk {
    fn read(line: &[u8]) -> Option<Self> {
        let mut ranges = line.strip_prefix(b"@@ -")?.strip_suffix(b" @@")?;
        bytes::decimal(take_until(&mut ranges, b",")?)?;
        let old_left = bytes::decimal(take_until(&mut ranges, b" +")?)?;
        let new_start = u32::try_from(bytes::decimal(take_until(&mut ranges, b",")?)?).ok()?;
        let new_left = bytes::decimal(ranges)?;
        Some(Self { old_left, new_left, next_new: Some(new_start) })
    }

    fn take_new(&mut self) -> Option<u32> {
        let line = self.next_new?;
        self.new_left = self.new_left.checked_sub(1)?;
        self.next_new = line.checked_add(1);
        Some(line)
    }

    fn text<'a>(&mut self, line: &'a [u8]) -> Option<DiffLine<'a>> {
        let (&mark, text) = line.split_first()?;
        match mark {
            b'+' => Some(DiffLine::Added { line: self.take_new()?, text }),
            b'-' => {
                self.old_left = self.old_left.checked_sub(1)?;
                Some(DiffLine::Removed { text })
            }
            b' ' => {
                self.old_left = self.old_left.checked_sub(1)?;
                Some(DiffLine::Context { line: self.take_new()?, text })
            }
            _ => None,
        }
    }
}
