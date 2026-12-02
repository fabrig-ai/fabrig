//! A bounded unified line diff (skein/docs/design/runtime/lib-bytes.md, 1.4).

use core::ops::Range;

use crate::{Buffer, Decimal, List, bytes, len_u64, usize_of};

const TEXT_BYTES: usize = 65_536;
const CONTEXT: u32 = 3;
// Bound the work of searching for a shortest script, not the linear passes
// that read the texts and render the result. Charge 16 units per frontier
// entry (capping the saved trace at 65,536 entries), one per line probe and
// one per byte it may compare. This covers several scans of a maximal pair
// with few edits without spending quadratic time or space on dissimilar text.
const SEARCH_BUDGET: usize = 1_048_576;
const FRONTIER_COST: usize = 16;

/// Appends a unified diff for the given single-line file name to `out`.
/// `None` denotes an absent file, distinct from a present but empty file.
/// Lines include their LF when present; all other bytes are taken literally.
/// Equal inputs append nothing. After matching the shared prefix and suffix
/// lines, searches the differing middle for a shortest edit script. If either
/// middle exceeds 65,536 bytes or the search budget runs out, the middle is
/// removed and added whole, with context from the shared ends.
///
/// Returns the number of bytes omitted. If both file headers don't fit,
/// nothing is appended. After the headers, the first line that doesn't fit
/// and every later line are left out whole.
#[must_use]
pub fn unified(name: &[u8], before: Option<&[u8]>, after: Option<&[u8]>, out: &mut Buffer) -> u64 {
    if before == after {
        return 0;
    }
    let mut output = Output { out, omitted: 0 };
    let [old_prefix, old_name]: [&[u8]; 2] = match before {
        Some(_) => [b"--- a/", name],
        None => [b"--- ", b"/dev/null"],
    };
    let [new_prefix, new_name]: [&[u8]; 2] = match after {
        Some(_) => [b"+++ b/", name],
        None => [b"+++ ", b"/dev/null"],
    };
    output.put(&[old_prefix, old_name, b"\n", new_prefix, new_name, b"\n"]);
    let middle = Middle::of(before.unwrap_or_default(), after.unwrap_or_default());
    let context = Context::of(&middle);
    match middle.script() {
        Script::Shortest { old, new, changes } => hunks(&old, &new, changes.as_slice(), &context, &mut output),
        Script::Replacement { removed, added } => replacement(&middle, removed, added, &context, &mut output),
    }
    output.omitted
}

/// The numbers of added and removed lines in a file's edit script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    pub added: u32,
    pub removed: u32,
}

/// Counts the lines that [`unified`] would add and remove with room for the
/// whole diff, including when it falls back to replacing the middle. An
/// absent side has no lines. Each count saturates at `u32::MAX`.
#[must_use]
pub fn counts(before: Option<&[u8]>, after: Option<&[u8]>) -> Counts {
    let mut counts = Counts { added: 0, removed: 0 };
    if before == after {
        return counts;
    }
    let middle = Middle::of(before.unwrap_or_default(), after.unwrap_or_default());
    match middle.script() {
        Script::Shortest { changes, .. } => {
            for change in changes.as_slice() {
                match change.edit {
                    Edit::Remove => counts.removed = counts.removed.saturating_add(1),
                    Edit::Add => counts.added = counts.added.saturating_add(1),
                }
            }
            counts
        }
        Script::Replacement { removed, added } => Counts {
            added: u32::try_from(added).unwrap_or(u32::MAX),
            removed: u32::try_from(removed).unwrap_or(u32::MAX),
        },
    }
}

struct Middle<'a> {
    old: &'a [u8],
    new: &'a [u8],
    prefix: &'a [u8],
    prefix_lines: u64,
    suffix: &'a [u8],
}

impl<'a> Middle<'a> {
    fn of(old: &'a [u8], new: &'a [u8]) -> Self {
        let mut prefix_bytes = 0_usize;
        let mut prefix_lines = 0_u64;
        for (a, b) in Lines(old).zip(Lines(new)) {
            if a != b {
                break;
            }
            prefix_bytes = prefix_bytes.checked_add(a.len()).expect("each matched line belongs to the prefix");
            prefix_lines = prefix_lines.saturating_add(1);
        }
        let (prefix, old) = old.split_at_checked(prefix_bytes).expect("the prefix is shared");
        let new = new.get(prefix_bytes..).expect("the prefix is shared");

        let mut suffix_bytes = 0_usize;
        // Scan only past the prefix, so no line can match at both ends.
        for (a, b) in Lines(old).rev().zip(Lines(new).rev()) {
            if a != b {
                break;
            }
            suffix_bytes = suffix_bytes.checked_add(a.len()).expect("each matched line belongs to the suffix");
        }
        let old_end = old.len().checked_sub(suffix_bytes).expect("the suffix is shared");
        let new_end = new.len().checked_sub(suffix_bytes).expect("the suffix is shared");
        let (old, suffix) = old.split_at_checked(old_end).expect("the suffix is within the old text");
        let new = new.get(..new_end).expect("the suffix is within the new text");
        Self { old, new, prefix, prefix_lines, suffix }
    }

    fn script(&self) -> Script<'a> {
        if !self.old.is_empty() && !self.new.is_empty() && self.old.len() <= TEXT_BYTES && self.new.len() <= TEXT_BYTES
        {
            let old = Text::of(self.old);
            let new = Text::of(self.new);
            if let Some(changes) = shortest(&old, &new) {
                return Script::Shortest { old, new, changes };
            }
            return Script::Replacement { removed: u64::from(old.len()), added: u64::from(new.len()) };
        }
        Script::Replacement { removed: len_u64(Lines(self.old).count()), added: len_u64(Lines(self.new).count()) }
    }
}

// Both public entry points use the same search and fallback. Only the bounded
// middle is indexed; a replacement can stream its lines without an index.
enum Script<'a> {
    Shortest { old: Text<'a>, new: Text<'a>, changes: List<Change> },
    Replacement { removed: u64, added: u64 },
}

struct Lines<'a>(&'a [u8]);

impl<'a> Iterator for Lines<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<Self::Item> {
        if self.0.is_empty() {
            return None;
        }
        let end = match bytes::find(self.0, b"\n") {
            Some(lf) => lf.checked_add(1).expect("the LF belongs to the remaining text"),
            None => self.0.len(),
        };
        let (line, rest) = self.0.split_at_checked(end).expect("the line ends within the remaining text");
        self.0 = rest;
        Some(line)
    }
}

impl DoubleEndedIterator for Lines<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        // Ignore the last byte when looking for the LF before this line. If
        // that byte is an LF, it terminates this line, not an empty one.
        let (_, preceding) = self.0.split_last()?;
        let mut start = preceding.len();
        for &byte in preceding.iter().rev() {
            if byte == b'\n' {
                break;
            }
            start = start.checked_sub(1).expect("one step back per byte before this line's end");
        }
        let (rest, line) = self.0.split_at_checked(start).expect("the line starts within the remaining text");
        self.0 = rest;
        Some(line)
    }
}

struct Text<'a>(List<&'a [u8]>);

impl<'a> Text<'a> {
    fn of(text: &'a [u8]) -> Self {
        let mut lines = List::with_capacity(u32::try_from(text.len()).expect("indexed text meets the byte limit"));
        for line in Lines(text) {
            lines.push(line).expect("every indexed line contains at least one byte");
        }
        Self(lines)
    }

    fn len(&self) -> u32 {
        self.0.len()
    }

    fn line(&self, index: u32) -> &'a [u8] {
        self.0.get(index).expect("a rendered line is within its text")
    }
}

#[derive(Clone, Copy, Debug)]
enum Edit {
    Remove,
    Add,
}

#[derive(Clone, Copy, Debug)]
struct Change {
    // How many old and new lines precede this edit.
    x: u32,
    y: u32,
    edit: Edit,
}

impl Change {
    fn old_end(self) -> u32 {
        match self.edit {
            Edit::Remove => self.x.checked_add(1).expect("a removal consumes one old line"),
            Edit::Add => self.x,
        }
    }

    fn new_end(self) -> u32 {
        match self.edit {
            Edit::Remove => self.y,
            Edit::Add => self.y.checked_add(1).expect("an addition consumes one new line"),
        }
    }
}

// Myers' furthest-reaching paths. At edit depth d, slot s is diagonal
// x - y = 2s - d. Each slot saves its furthest x after matching equal lines;
// the rows of d + 1 slots are saved in order for the backwards walk.
fn shortest(old: &Text<'_>, new: &Text<'_>) -> Option<List<Change>> {
    let mut budget = SEARCH_BUDGET;
    let cells = SEARCH_BUDGET.checked_div(FRONTIER_COST).expect("a frontier entry has a cost");
    let mut trace = List::with_capacity(u32::try_from(cells).expect("the trace limit fits a list"));
    let max_depth = old.len().checked_add(new.len()).expect("both indexed line counts fit a u32");
    let mut row = 0;
    let mut previous = 0;
    for depth in 0..=max_depth {
        for slot in 0..=depth {
            budget = budget.checked_sub(FRONTIER_COST)?;
            let mut x = if depth == 0 { 0 } else { previous_edit(&trace, previous, depth, slot).old_end() };
            let mut y = ordinate(x, depth, slot);
            while x < old.len() && y < new.len() {
                budget = budget.checked_sub(1)?;
                let a = old.line(x);
                let b = new.line(y);
                if a.len() != b.len() {
                    break;
                }
                budget = budget.checked_sub(a.len())?;
                if a != b {
                    break;
                }
                x = x.checked_add(1).expect("the match consumes one old line");
                y = y.checked_add(1).expect("the match consumes one new line");
            }
            if x == old.len() && y == new.len() {
                return Some(backtrack(&trace, depth, slot, previous));
            }
            trace.push(x).expect("every saved frontier entry was paid for");
        }
        previous = row;
        row = trace.len();
    }
    unreachable!("removing and adding all lines reaches the end if the search budget permits it")
}

fn ordinate(x: u32, depth: u32, slot: u32) -> u32 {
    // Along this diagonal, every path has slot removals and depth - slot additions.
    let keeps = x.checked_sub(slot).expect("x includes every removal");
    let added = depth.checked_sub(slot).expect("one edit per depth");
    keeps.checked_add(added).expect("both indexed line counts fit a u32")
}

fn previous_edit(trace: &List<u32>, row: u32, depth: u32, slot: u32) -> Change {
    let at = row.checked_add(slot).expect("the previous row and slot fit the trace");
    let remove = if slot == 0 {
        None
    } else {
        let index = at.checked_sub(1).expect("a removal comes from the preceding slot");
        Some(*trace.get(index).expect("the previous row has the removal slot"))
    };
    let add = if slot == depth { None } else { Some(*trace.get(at).expect("the previous row has the addition slot")) };
    let (x, edit, source) = match remove {
        Some(x) if Some(x) >= add => {
            (x, Edit::Remove, slot.checked_sub(1).expect("a removal comes from the preceding slot"))
        }
        Some(_) | None => (add.expect("each noninitial slot has a predecessor"), Edit::Add, slot),
    };
    let previous = depth.checked_sub(1).expect("an edit follows the initial match");
    Change { x, y: ordinate(x, previous, source), edit }
}

fn backtrack(trace: &List<u32>, depth: u32, mut slot: u32, mut row: u32) -> List<Change> {
    let mut changes = List::allocated(depth);
    for d in (1..=depth).rev() {
        let change = previous_edit(trace, row, d, slot);
        changes.push(change).expect("one change per depth");
        match change.edit {
            Edit::Remove => slot = slot.checked_sub(1).expect("a removal comes from the preceding slot"),
            Edit::Add => (),
        }
        let width = d.checked_sub(1).expect("the previous row has one fewer slot than this row");
        row = row.checked_sub(width).expect("the earlier row precedes this one in the trace");
    }
    changes
}

struct Context<'a> {
    prefix_lines: u64,
    leading: List<&'a [u8]>,
    trailing: List<&'a [u8]>,
}

impl<'a> Context<'a> {
    fn of(middle: &Middle<'a>) -> Self {
        let mut leading = List::with_capacity(CONTEXT);
        let mut trailing = List::with_capacity(CONTEXT);
        for line in Lines(middle.prefix).rev().take(usize_of(CONTEXT)) {
            leading.push(line).expect("at most CONTEXT lines are taken");
        }
        for line in Lines(middle.suffix).take(usize_of(CONTEXT)) {
            trailing.push(line).expect("at most CONTEXT lines are taken");
        }
        Self { prefix_lines: middle.prefix_lines, leading, trailing }
    }

    fn start_hunk(&self, old: Range<u64>, new: Range<u64>, leading: u32, trailing: u32, out: &mut Output<'_>) {
        out.hunk(self.range(old, leading, trailing), self.range(new, leading, trailing));
        for line in self.leading.as_slice().iter().take(usize_of(leading)).rev() {
            out.text(b" ", line);
        }
    }

    fn range(&self, range: Range<u64>, leading: u32, trailing: u32) -> Range<u64> {
        let offset = self.prefix_lines.checked_sub(u64::from(leading)).expect("leading context is in the prefix");
        let start = offset.checked_add(range.start).expect("the hunk starts within the whole text");
        let end = self.prefix_lines.checked_add(range.end).expect("the hunk ends within the whole text");
        start..end.checked_add(u64::from(trailing)).expect("trailing context is in the whole text")
    }

    fn end_hunk(&self, trailing: u32, out: &mut Output<'_>) {
        for line in self.trailing.as_slice().iter().take(usize_of(trailing)) {
            out.text(b" ", line);
        }
    }
}

fn hunks(old: &Text<'_>, new: &Text<'_>, mut edits: &[Change], context: &Context<'_>, out: &mut Output<'_>) {
    // Backtracking stores changes in reverse order. From the last slot,
    // gather edits until there is a gap that both contexts cannot cover.
    while let Some((first, rest)) = edits.split_last() {
        let mut last = first;
        let mut later = rest;
        while let Some((next, tail)) = later.split_last() {
            let gap = next.x.checked_sub(last.old_end()).expect("successive edits are in text order");
            if gap > CONTEXT.saturating_mul(2) {
                break;
            }
            last = next;
            later = tail;
        }
        let hunk = edits.get(later.len()..).expect("the hunk was taken from these edits");
        render_hunk(old, new, hunk, context, out);
        edits = later;
    }
}

fn render_hunk(old: &Text<'_>, new: &Text<'_>, edits: &[Change], context: &Context<'_>, out: &mut Output<'_>) {
    let first = edits.last().expect("a hunk has an edit");
    let last = edits.first().expect("a hunk has an edit");
    let leading = CONTEXT.min(first.x).min(first.y);
    let old_start = first.x.checked_sub(leading).expect("leading context is within the old text");
    let new_start = first.y.checked_sub(leading).expect("leading context is within the new text");
    let old_end = last.old_end();
    let new_end = last.new_end();
    let old_rest = old.len().checked_sub(old_end).expect("the last edit ends within the old text");
    let new_rest = new.len().checked_sub(new_end).expect("the last edit ends within the new text");
    let trailing = CONTEXT.min(old_rest).min(new_rest);
    let old_end = old_end.checked_add(trailing).expect("trailing context is within the old text");
    let new_end = new_end.checked_add(trailing).expect("trailing context is within the new text");
    let before = context.leading.len().min(CONTEXT.saturating_sub(leading));
    let after = context.trailing.len().min(CONTEXT.saturating_sub(trailing));
    context.start_hunk(
        u64::from(old_start)..u64::from(old_end),
        u64::from(new_start)..u64::from(new_end),
        before,
        after,
        out,
    );
    let mut x = old_start;
    for change in edits.iter().rev() {
        for i in x..change.x {
            out.text(b" ", old.line(i));
        }
        match change.edit {
            Edit::Remove => out.text(b"-", old.line(change.x)),
            Edit::Add => out.text(b"+", new.line(change.y)),
        }
        x = change.old_end();
    }
    for i in x..old_end {
        out.text(b" ", old.line(i));
    }
    context.end_hunk(after, out);
}

fn replacement(middle: &Middle<'_>, removed: u64, added: u64, context: &Context<'_>, out: &mut Output<'_>) {
    if removed == 0 && added == 0 {
        return;
    }
    let trailing = context.trailing.len();
    context.start_hunk(0..removed, 0..added, context.leading.len(), trailing, out);
    for line in Lines(middle.old) {
        out.text(b"-", line);
    }
    for line in Lines(middle.new) {
        out.text(b"+", line);
    }
    context.end_hunk(trailing, out);
}

struct Output<'a> {
    out: &'a mut Buffer,
    omitted: u64,
}

impl Output<'_> {
    // Write a whole line, or the file header pair, without a partial write.
    fn put(&mut self, parts: &[&[u8]]) {
        let mut size = 0_u64;
        for part in parts {
            size = size.saturating_add(len_u64(part.len()));
        }
        if self.omitted != 0 || size > u64::from(self.out.room()) {
            self.omitted = self.omitted.saturating_add(size);
            return;
        }
        for part in parts {
            self.out.put(part).expect("the whole output unit fits");
        }
    }

    fn text(&mut self, prefix: &[u8], line: &[u8]) {
        if line.ends_with(b"\n") {
            self.put(&[prefix, line]);
        } else {
            self.put(&[prefix, line, b"\n"]);
            self.put(&[b"\\ No newline at end of file\n"]);
        }
    }

    fn hunk(&mut self, old: Range<u64>, new: Range<u64>) {
        let old_count = old.end.checked_sub(old.start).expect("the old hunk range is in order");
        let new_count = new.end.checked_sub(new.start).expect("the new hunk range is in order");
        let old_line = Decimal::of(if old_count == 0 { 0 } else { old.start.saturating_add(1) });
        let new_line = Decimal::of(if new_count == 0 { 0 } else { new.start.saturating_add(1) });
        let old_count = Decimal::of(old_count);
        let new_count = Decimal::of(new_count);
        self.put(&[
            b"@@ -",
            old_line.as_bytes(),
            b",",
            old_count.as_bytes(),
            b" +",
            new_line.as_bytes(),
            b",",
            new_count.as_bytes(),
            b" @@\n",
        ]);
    }
}
