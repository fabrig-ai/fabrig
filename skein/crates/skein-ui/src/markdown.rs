//! A bounded Markdown subset (skein's ui/markdown.md).
//! Each line is visited once. Inline links and delimiter pairs are found by
//! bounded scans, then emitted without recursion. A fence retains only input
//! offsets until it closes; `read` copies an unclosed fence as literal text,
//! while `read_growing` emits its body as code.
//! No platform markup is created from bytes. Unsupported constructs retain
//! their characters, and copied text is bounded by the builder's limits.

use crate::highlight::Language;
use crate::{Builder, Role, Run};
use skein_lib::{List, Stack, usize_of};

#[derive(Clone, Copy, Debug)]
struct ListLevel {
    indent: usize,
    number: Option<u32>,
}
#[derive(Clone, Copy, Debug)]
struct Fence {
    start: usize,
    body: usize,
    language: Option<Language>,
}
#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent paragraph, table and lookahead state in the line machine"
)]
struct Blocks {
    lists: Stack<ListLevel>,
    paragraph: bool,
    follows: Option<u32>,
    fence: Option<Fence>,
    table: bool,
    delimiter: bool,
    growing: Option<usize>,
    closing: u32,
    candidate: bool,
}

/// At most two nodes per input byte, plus two block nodes.
#[must_use]
pub fn max_nodes(bytes: u32) -> Option<u32> {
    bytes.checked_mul(2)?.checked_add(2)
}
/// Copied words and link names/targets together fit twice the input bytes.
#[must_use]
pub fn max_text_bytes(bytes: u32) -> Option<u32> {
    bytes.checked_mul(2)
}

/// Read beneath the page's own heading levels; bytes must fit the view's input
/// bound. Depth and tree counts include the reader's nodes and its parent.
pub fn read(input: &[u8], heading_base: u8, builder: &mut Builder) {
    let mut blocks = read_blocks(input, heading_base, None, builder);
    close_table(&mut blocks, builder);
    close_paragraph(&mut blocks, builder);
    close_lists(&mut blocks, builder);
}

/// A text that may yet grow (ui/markdown.md). `end` runs once, if the text
/// holds a word, inside its last word's block, after its runs. Its caller
/// counts `end`'s nodes.
#[expect(
    clippy::impl_trait_in_params,
    clippy::disallowed_types,
    reason = "ui/markdown.md specifies a caller-owned FnOnce for the end nodes"
)]
pub fn read_growing(input: &[u8], heading_base: u8, end: impl FnOnce(&mut Builder), builder: &mut Builder) {
    let first = builder.tree.len();
    let mut blocks = read_blocks(input, heading_base, Some(growing_start(input)), builder);
    close_table(&mut blocks, builder);
    close_paragraph(&mut blocks, builder);
    close_lists(&mut blocks, builder);
    let mut words = false;
    for node in builder.tree.nodes().get(usize_of(first)..).expect("reader's nodes exist") {
        for run in &node.text {
            for byte in &run.text {
                if !byte.is_ascii_whitespace() {
                    words = true;
                }
            }
        }
    }
    if words {
        end(builder);
    }
    finish_closing(&mut blocks, builder);
}

// Locate the final block without retaining its lines. Only that block gets
// growing inline rules; a blank line inside a fence cannot commit it (ui/markdown.md).
fn growing_start(input: &[u8]) -> usize {
    let mut start = 0_usize;
    let mut growing = 0_usize;
    let mut fence = false;
    for (end, byte) in input.iter().enumerate() {
        if *byte != b'\n' {
            continue;
        }
        let raw = input.get(start..end).expect("line is in input");
        let raw = raw.strip_suffix(b"\r").unwrap_or(raw);
        if fence {
            if fence_end(raw) {
                fence = false;
            }
        } else if raw.starts_with(b"```") {
            fence = true;
        } else if raw.is_empty() {
            growing = end.checked_add(1).expect("line offset fits");
        }
        start = end.checked_add(1).expect("line offset fits");
    }
    growing
}

fn read_blocks(input: &[u8], heading_base: u8, growing: Option<usize>, builder: &mut Builder) -> Blocks {
    assert!(heading_base <= 249, "six Markdown heading levels fit after the page levels");
    assert!(crate::tree::length(input) <= builder.limits.text_bytes, "Markdown input fits the declared byte bound");
    let mut blocks = Blocks {
        lists: Stack::with_capacity(builder.limits.markdown_depth),
        paragraph: false,
        follows: None,
        fence: None,
        table: false,
        delimiter: false,
        growing,
        closing: 0,
        candidate: false,
    };
    let mut start = 0_usize;
    for (end, byte) in input.iter().enumerate() {
        if *byte == b'\n' {
            let next = end.checked_add(1).expect("line offset fits usize");
            line(input, start, end, next, heading_base, &mut blocks, builder);
            start = next;
        }
    }
    if start < input.len() {
        line(input, start, input.len(), input.len(), heading_base, &mut blocks, builder);
    }
    if let Some(fence) = blocks.fence {
        if growing.is_some() {
            let end = fence_body_end(input, fence.body);
            let body = input.get(fence.body..end).expect("code body is in input");
            code(fence, body, &mut blocks, builder);
        } else {
            builder.open(Role::Paragraph);
            builder.text(Run::Plain, input.get(fence.start..).expect("unclosed fence is in input"));
            builder.close();
        }
    }
    blocks
}

fn code(fence: Fence, body: &[u8], blocks: &mut Blocks, builder: &mut Builder) {
    open_block(Role::Code, blocks, builder);
    if builder.limits.styles_per_node > 0
        && let Some(language) = fence.language
    {
        builder.style(language.style());
    }
    builder.text(Run::Code, body);
    close_block(blocks, builder);
}

fn fence_end(raw: &[u8]) -> bool {
    let Some(rest) = raw.strip_prefix(b"```") else { return false };
    for byte in rest {
        if *byte != b' ' && *byte != b'\t' {
            return false;
        }
    }
    true
}

fn fence_body_end(input: &[u8], body: usize) -> usize {
    let mut start = body;
    for (at, byte) in input.get(body..).expect("fence body exists").iter().enumerate().rev() {
        if *byte == b'\n' {
            start = body.checked_add(at).expect("body offset fits").checked_add(1).expect("line offset fits");
            break;
        }
    }
    let tail = input.get(start..).expect("last code line exists");
    let mut ticks = !tail.is_empty() && tail.len() < 3;
    for byte in tail {
        if *byte != b'`' {
            ticks = false;
        }
    }
    if ticks { start } else { input.len() }
}

// Closed blocks remain open until another block starts, so the caller can put
// its end after the last runs even when blank lines follow that block.
fn close_block(blocks: &mut Blocks, builder: &mut Builder) {
    if blocks.growing.is_some() {
        blocks.closing = blocks.closing.checked_add(1).expect("pending closes fit the depth bound");
    } else {
        builder.close();
    }
}
fn finish_closing(blocks: &mut Blocks, builder: &mut Builder) {
    for _close in 0..blocks.closing {
        builder.close();
    }
    blocks.closing = 0;
}
fn open_block(role: Role, blocks: &mut Blocks, builder: &mut Builder) {
    finish_closing(blocks, builder);
    builder.open(role);
}

fn waiting_marker(raw: &[u8]) -> bool {
    let raw = trim(raw);
    if raw == b"-" || raw == b"*" || raw == b"+" || raw == b">" {
        return true;
    }
    let mut hashes = 0_u8;
    let mut digits = 0_usize;
    for byte in raw {
        if *byte == b'#' {
            hashes = hashes.saturating_add(1);
        }
        if byte.is_ascii_digit() {
            digits = digits.checked_add(1).expect("digits fit line");
        }
    }
    (hashes > 0 && hashes <= 6 && usize::from(hashes) == raw.len())
        || (digits > 0
            && (digits == raw.len() || (raw.get(digits..) == Some(b".") && digits.checked_add(1) == Some(raw.len()))))
}
fn waiting_delimiter(raw: &[u8]) -> bool {
    for byte in raw {
        if *byte != b'|' && *byte != b'-' && *byte != b':' && *byte != b' ' && *byte != b'\t' {
            return false;
        }
    }
    !raw.is_empty()
}

fn waiting_line(raw: &[u8], unfinished: bool, candidate: bool, depth: u32) -> bool {
    waiting_marker(raw)
        || (candidate && waiting_delimiter(raw))
        || (unfinished && raw.starts_with(b"```"))
        || waiting_words(raw, depth)
}

// A last line whose runs have no words is still a marker. Probe with the same
// token tables as emission, releasing them before that line is read (ui/markdown.md).
fn waiting_words(raw: &[u8], depth: u32) -> bool {
    if raw.starts_with(b"```") || raw.contains(&b'<') || raw.contains(&b'|') {
        return false;
    }
    let body = if let Some(count) = heading(raw) {
        raw.get(usize::from(count).checked_add(1).expect("heading prefix fits")..)
    } else if let Some(body) = raw.strip_prefix(b"> ") {
        Some(body)
    } else if let Some(item) = list_item(raw) {
        if u32::try_from(item.level.indent.checked_div(2).expect("nonzero divisor")).expect("indent fits u32") >= depth
        {
            return false;
        }
        raw.get(item.body..)
    } else {
        Some(raw)
    }
    .expect("line body exists");
    !inline_words(body, depth)
}

fn inline_words(line: &[u8], depth: u32) -> bool {
    let ranges = ranges(line, true);
    let markers = markers(line, &ranges, depth);
    let mut range = 0_u32;
    let mut marker = 0_u32;
    let mut skip = 0_usize;
    for (at, byte) in line.iter().enumerate() {
        if at < skip {
            continue;
        }
        if let Some(link) = ranges.get(range)
            && at == link.start
        {
            let text = match link.kind {
                RangeKind::Link | RangeKind::Label => line.get(link.label..link.label_end),
                RangeKind::Literal => line.get(link.start..link.end),
            }
            .expect("link's text exists");
            for byte in text {
                if !byte.is_ascii_whitespace() {
                    return true;
                }
            }
            skip = link.end;
            range = range.checked_add(1).expect("range index fits");
            continue;
        }
        if let Some(mark) = markers.get(marker)
            && at == mark.at
        {
            skip = at.checked_add(mark.len).expect("marker end fits");
            marker = marker.checked_add(1).expect("marker index fits");
            continue;
        }
        if !byte.is_ascii_whitespace() {
            return true;
        }
    }
    false
}

#[expect(
    clippy::too_many_lines,
    reason = "the closing fence joins the existing Markdown line machine (ui/markdown.md, 1)"
)]
fn line(input: &[u8], start: usize, end: usize, next: usize, base: u8, blocks: &mut Blocks, builder: &mut Builder) {
    let raw = input.get(start..end).expect("line is in input");
    let raw = raw.strip_suffix(b"\r").unwrap_or(raw);
    let growing = match blocks.growing {
        Some(from) => start >= from,
        None => false,
    };
    if let Some(fence) = blocks.fence {
        if fence_end(raw) {
            let info = input.get(fence.start..fence.body).expect("fence opening is in input");
            let body = input.get(fence.body..start).expect("code body is in input");
            if let Some(flow) = crate::flow::read::read(info, body, &builder.limits) {
                finish_closing(blocks, builder);
                builder.drawing(crate::flow::KIND, flow.name, flow.data.as_slice(), builder.limits.drawing_bytes);
                open_block(Role::Paragraph, blocks, builder);
                builder.text(Run::Plain, flow.fallback.as_slice());
                close_block(blocks, builder);
                close_block(blocks, builder);
            } else {
                code(fence, body, blocks, builder);
            }
            blocks.fence = None;
        }
        return;
    }
    if growing
        && next == input.len()
        && waiting_line(raw, end == input.len(), blocks.candidate, builder.limits.markdown_depth)
    {
        return;
    }
    if blocks.delimiter {
        blocks.delimiter = false;
        return;
    }
    if blocks.table {
        if table_row(raw) {
            row(raw, Role::Cell, growing, blocks, builder);
            return;
        }
        close_table(blocks, builder);
    }
    blocks.candidate = false;
    if raw.is_empty() {
        close_paragraph(blocks, builder);
        close_lists(blocks, builder);
        return;
    }
    if let Some(info) = raw.strip_prefix(b"```") {
        close_paragraph(blocks, builder);
        close_lists(blocks, builder);
        blocks.fence = Some(Fence { start, body: next, language: Language::of_info(info) });
        return;
    }
    if let Some(count) = heading(raw) {
        close_paragraph(blocks, builder);
        close_lists(blocks, builder);
        let level = base.checked_add(count).expect("heading base reserves six levels");
        open_block(Role::Heading { level }, blocks, builder);
        let start = usize::from(count).checked_add(1).expect("heading prefix fits usize");
        inline(raw.get(start..).expect("heading body exists"), false, growing, builder);
        close_block(blocks, builder);
        return;
    }
    if let Some(body) = raw.strip_prefix(b"> ") {
        close_paragraph(blocks, builder);
        close_lists(blocks, builder);
        open_block(Role::Quote, blocks, builder);
        inline(body, false, growing, builder);
        close_block(blocks, builder);
        return;
    }
    if let Some(item) = list_item(raw)
        && (!blocks.paragraph
            || item.level.number.is_none()
            || item.level.number == Some(1)
            || item.level.number == blocks.follows)
    {
        close_paragraph(blocks, builder);
        if list_step(blocks, item.level, builder) {
            inline(raw.get(item.body..).expect("list body exists"), false, growing, builder);
        } else {
            close_lists(blocks, builder);
            open_block(Role::Paragraph, blocks, builder);
            builder.text(Run::Plain, raw);
            close_block(blocks, builder);
        }
        return;
    }
    close_lists(blocks, builder);
    if table_header(raw, input.get(next..).expect("next line is in input")) {
        close_paragraph(blocks, builder);
        open_block(Role::Table, blocks, builder);
        row(raw, Role::ColumnHeader, growing, blocks, builder);
        blocks.table = true;
        blocks.delimiter = true;
        return;
    }
    blocks.candidate = unescaped_pipe(raw);
    if blocks.paragraph {
        builder.text(Run::Plain, b"\n");
    } else {
        open_block(Role::Paragraph, blocks, builder);
        blocks.paragraph = true;
    }
    if raw.contains(&b'<') || raw.contains(&b'|') {
        builder.text(Run::Plain, raw);
    } else {
        inline(raw, false, growing, builder);
    }
}

fn table_row(raw: &[u8]) -> bool {
    !raw.starts_with(b"```")
        && heading(raw).is_none()
        && !raw.starts_with(b"> ")
        && list_item(raw).is_none()
        && unescaped_pipe(raw)
}

fn table_header(line: &[u8], following: &[u8]) -> bool {
    if !unescaped_pipe(line) {
        return false;
    }
    let mut end = following.len();
    for (at, byte) in following.iter().enumerate() {
        if *byte == b'\n' {
            end = at;
            break;
        }
    }
    let following = following.get(..end).expect("next line ends in input");
    let following = following.strip_suffix(b"\r").unwrap_or(following);
    unescaped_pipe(following) && cell_count(line, false) == cell_count(following, true)
}

// Tables keep only their open block and scan each line's cells (ui/markdown.md).
fn close_table(blocks: &mut Blocks, builder: &mut Builder) {
    if blocks.table {
        close_block(blocks, builder);
        blocks.table = false;
    }
}
fn unescaped_pipe(line: &[u8]) -> bool {
    let mut previous = None;
    for byte in line {
        if *byte == b'|' && previous != Some(b'\\') {
            return true;
        }
        previous = Some(*byte);
    }
    false
}
fn trim(line: &[u8]) -> &[u8] {
    let mut start = 0_usize;
    let mut end = line.len();
    for byte in line {
        if *byte != b' ' && *byte != b'\t' {
            break;
        }
        start = start.checked_add(1).expect("cell offset fits");
    }
    for byte in line.get(start..).expect("trimmed start exists").iter().rev() {
        if *byte != b' ' && *byte != b'\t' {
            break;
        }
        end = end.checked_sub(1).expect("trimmed byte remains");
    }
    line.get(start..end).expect("trimmed cell exists")
}
fn cells(line: &[u8]) -> &[u8] {
    let line = trim(line);
    let line = line.strip_prefix(b"|").unwrap_or(line);
    // A final pipe has no closing backtick after it, so is outside a pair (ui/markdown.md).
    if line.last() == Some(&b'|') && line.get(line.len().saturating_sub(2)) != Some(&b'\\') {
        line.strip_suffix(b"|").expect("final pipe exists")
    } else {
        line
    }
}
#[derive(Debug)]
struct Cells {
    next: Option<usize>,
    ticks: usize,
    code: bool,
}
impl Cells {
    fn new(line: &[u8]) -> Self {
        let mut ticks = 0_usize;
        for byte in line {
            if *byte == b'`' {
                ticks = ticks.checked_add(1).expect("backticks fit the line");
            }
        }
        Self { next: Some(0), ticks, code: false }
    }
    fn next(&mut self, line: &[u8]) -> Option<(usize, usize)> {
        let start = self.next?;
        for (offset, byte) in line.get(start..).expect("cell starts in line").iter().enumerate() {
            let at = start.checked_add(offset).expect("cell offset fits");
            if *byte == b'`' {
                self.ticks = self.ticks.checked_sub(1).expect("counted backtick remains");
                if self.code || self.ticks > 0 {
                    self.code = !self.code;
                }
            }
            if *byte == b'|' && !self.code && line.get(at.saturating_sub(1)) != Some(&b'\\') {
                self.next = Some(at.checked_add(1).expect("cell offset fits"));
                return Some((start, at));
            }
        }
        self.next = None;
        Some((start, line.len()))
    }
}
fn cell_count(line: &[u8], delimiter: bool) -> Option<usize> {
    let line = cells(line);
    let mut scan = Cells::new(line);
    let mut count = 0_usize;
    for _cell in 0..=line.len() {
        let Some((start, end)) = scan.next(line) else { break };
        if delimiter {
            let cell = trim(line.get(start..end).expect("cell is in line"));
            let cell = cell.strip_prefix(b":").unwrap_or(cell);
            let cell = cell.strip_suffix(b":").unwrap_or(cell);
            if cell.is_empty() {
                return None;
            }
            for byte in cell {
                if *byte != b'-' {
                    return None;
                }
            }
        }
        count = count.checked_add(1).expect("cell count fits");
    }
    Some(count)
}
fn row(line: &[u8], role: Role, growing: bool, blocks: &mut Blocks, builder: &mut Builder) {
    let line = cells(line);
    let mut scan = Cells::new(line);
    open_block(Role::Row, blocks, builder);
    for _cell in 0..=line.len() {
        let Some((start, end)) = scan.next(line) else { break };
        let cell = trim(line.get(start..end).expect("cell is in line"));
        open_block(role, blocks, builder);
        if cell.contains(&b'<') {
            flush(cell, 0, cell.len(), Run::Plain, true, builder);
        } else {
            inline(cell, true, growing, builder);
        }
        close_block(blocks, builder);
    }
    close_block(blocks, builder);
}

fn heading(line: &[u8]) -> Option<u8> {
    let mut count = 0_u8;
    for byte in line {
        if *byte != b'#' {
            break;
        }
        count = count.checked_add(1)?;
        if count > 6 {
            return None;
        }
    }
    if count > 0 && line.get(usize::from(count)) == Some(&b' ') { Some(count) } else { None }
}

#[derive(Debug)]
struct Item {
    level: ListLevel,
    body: usize,
}
fn list_item(line: &[u8]) -> Option<Item> {
    let mut indent = 0_usize;
    for byte in line {
        if *byte != b' ' {
            break;
        }
        indent = indent.checked_add(1)?;
    }
    let rest = line.get(indent..)?;
    for marker in [b"- ", b"* ", b"+ "] {
        if rest.starts_with(marker) {
            return Some(Item { level: ListLevel { indent, number: None }, body: indent.checked_add(2)? });
        }
    }
    let mut digits = 0_usize;
    let mut number = 0_u32;
    for byte in rest {
        if !byte.is_ascii_digit() {
            break;
        }
        digits = digits.checked_add(1)?;
        if digits > 9 || (digits > 1 && rest.first() == Some(&b'0')) {
            return None;
        }
        number = number.checked_mul(10)?.checked_add(u32::from(byte.checked_sub(b'0')?))?;
    }
    if digits > 0 && rest.get(digits..digits.checked_add(2)?) == Some(b". ") {
        Some(Item {
            level: ListLevel { indent, number: Some(number) },
            body: indent.checked_add(digits)?.checked_add(2)?,
        })
    } else {
        None
    }
}

fn list_step(blocks: &mut Blocks, mut level: ListLevel, builder: &mut Builder) -> bool {
    let limit = builder.limits.markdown_depth;
    if u32::try_from(level.indent.checked_div(2).expect("nonzero divisor")).expect("input indentation fits u32")
        >= limit
    {
        return false;
    }
    for _level in 0..blocks.lists.len() {
        if blocks.lists.top().expect("list level remains").indent <= level.indent {
            break;
        }
        close_block(blocks, builder);
        close_block(blocks, builder);
        let _closed = blocks.lists.pop().expect("list level remains");
    }
    if let Some(top) = blocks.lists.top_mut() {
        if top.indent == level.indent && top.number == level.number {
            if let Some(number) = top.number {
                top.number = Some(number.checked_add(1).expect("nine-digit list number has a successor"));
            }
            close_block(blocks, builder);
            open_block(Role::Item, blocks, builder);
            return true;
        }
        if top.indent == level.indent {
            close_block(blocks, builder);
            close_block(blocks, builder);
            let _closed = blocks.lists.pop().expect("list level remains");
        }
    }
    if blocks.lists.len() >= limit {
        return false;
    }
    open_block(Role::List, blocks, builder);
    if let Some(first) = level.number {
        builder.ordered(first);
        level.number = Some(first.checked_add(1).expect("nine-digit list number has a successor"));
    }
    blocks.lists.push(level).expect("list nesting fits its bound");
    open_block(Role::Item, blocks, builder);
    true
}
fn close_lists(blocks: &mut Blocks, builder: &mut Builder) {
    for _level in 0..blocks.lists.len() {
        let closed = blocks.lists.pop().expect("list level remains");
        if let Some(number) = closed.number {
            blocks.follows = Some(number);
        }
        close_block(blocks, builder);
        close_block(blocks, builder);
    }
}
fn close_paragraph(blocks: &mut Blocks, builder: &mut Builder) {
    if blocks.paragraph {
        close_block(blocks, builder);
        blocks.paragraph = false;
    }
}

#[derive(Clone, Copy, Debug)]
enum RangeKind {
    Link,
    Label,
    Literal,
}
#[derive(Clone, Copy, Debug)]
struct Range {
    start: usize,
    end: usize,
    label: usize,
    label_end: usize,
    target: usize,
    target_end: usize,
    kind: RangeKind,
}
#[derive(Debug)]
enum LinkScan {
    None,
    Label { start: usize, label: usize, image: bool },
    Target { start: usize, label: usize, label_end: usize, target: usize, image: bool },
}
fn ranges(line: &[u8], growing: bool) -> List<Range> {
    let mut ranges = List::with_capacity(crate::tree::length(line));
    let mut state = LinkScan::None;
    let mut code = false;
    for (index, byte) in line.iter().enumerate() {
        let outside_link = match &state {
            LinkScan::None => true,
            LinkScan::Label { .. } | LinkScan::Target { .. } => false,
        };
        if outside_link && *byte == b'`' {
            code = !code;
            continue;
        }
        state = match state {
            LinkScan::None => {
                if *byte == b'[' && !code {
                    let image = match index.checked_sub(1) {
                        Some(previous) => line.get(previous) == Some(&b'!'),
                        None => false,
                    };
                    let start = if image { index.checked_sub(1).expect("image has a prefix") } else { index };
                    LinkScan::Label { start, label: index.checked_add(1).expect("label index fits"), image }
                } else {
                    LinkScan::None
                }
            }
            LinkScan::Label { start, label, image } => {
                if *byte == b']' && line.get(index.checked_add(1).expect("link index fits")) == Some(&b'(') {
                    LinkScan::Target {
                        start,
                        label,
                        label_end: index,
                        target: index.checked_add(2).expect("target index fits"),
                        image,
                    }
                } else {
                    LinkScan::Label { start, label, image }
                }
            }
            LinkScan::Target { start, label, label_end, target, image } => {
                if *byte == b')' && index >= target {
                    let safe = safe_url(line.get(target..index).expect("target is in line"));
                    let kind = if safe && !image && label < label_end { RangeKind::Link } else { RangeKind::Literal };
                    ranges
                        .push(Range {
                            start,
                            end: index.checked_add(1).expect("range end fits"),
                            label,
                            label_end,
                            target,
                            target_end: index,
                            kind,
                        })
                        .expect("ranges fit input bytes");
                    LinkScan::None
                } else {
                    LinkScan::Target { start, label, label_end, target, image }
                }
            }
        };
    }
    let unclosed = match state {
        LinkScan::None => None,
        LinkScan::Label { start, label, image } => {
            let label_end = if line.last() == Some(&b']') {
                line.len().checked_sub(1).expect("label suffix exists")
            } else {
                line.len()
            };
            Some((start, label, label_end, image))
        }
        LinkScan::Target { start, label, label_end, image, .. } => Some((start, label, label_end, image)),
    };
    if let Some((start, label, label_end, image)) = unclosed {
        ranges
            .push(Range {
                start,
                end: line.len(),
                label,
                label_end,
                target: start,
                target_end: start,
                kind: if growing && !image { RangeKind::Label } else { RangeKind::Literal },
            })
            .expect("ranges fit input bytes");
    }
    ranges
}

/// Only whole http/https targets with a nonempty host and no markup characters.
#[must_use]
pub fn safe_url(url: &[u8]) -> bool {
    let host = if let Some(host) = url.strip_prefix(b"https://") {
        host
    } else if let Some(host) = url.strip_prefix(b"http://") {
        host
    } else {
        return false;
    };
    if host.is_empty() || host.first() == Some(&b'/') {
        return false;
    }
    for byte in url {
        if *byte <= b' ' || *byte == b'"' || *byte == b'<' || *byte == b'>' {
            return false;
        }
    }
    true
}

/// Image addresses stay on the origin or use https with a nonempty host.
#[must_use]
pub fn safe_image_address(address: &[u8]) -> bool {
    let valid = if address.starts_with(b"/") && !address.starts_with(b"//") {
        true
    } else if let Some(host) = address.strip_prefix(b"https://") {
        !host.is_empty() && host.first() != Some(&b'/') && host.first() != Some(&b'?') && host.first() != Some(&b'#')
    } else {
        false
    };
    if !valid {
        return false;
    }
    for byte in address {
        if *byte <= b' ' || *byte == 0x7f || *byte == b'"' || *byte == b'\'' || *byte == b'<' || *byte == b'>' {
            return false;
        }
    }
    true
}

#[derive(Clone, Copy, Debug)]
struct Marker {
    at: usize,
    len: usize,
    run: Run,
    byte: u8,
    partner: Option<u32>,
    opening: bool,
}
fn word_character(byte: Option<&u8>) -> bool {
    match byte {
        Some(byte) => byte.is_ascii_alphanumeric() || *byte >= 0x80,
        None => false,
    }
}
fn markers(line: &[u8], ranges: &List<Range>, depth: u32) -> List<Marker> {
    let mut markers: List<Marker> = List::with_capacity(crate::tree::length(line));
    let mut open: Stack<u32> = Stack::with_capacity(depth);
    let mut skip = 0_usize;
    let mut range = 0_u32;
    for (index, byte) in line.iter().enumerate() {
        if let Some(link) = ranges.get(range)
            && index == link.start
        {
            skip = link.end;
            range = range.checked_add(1).expect("range index fits");
        }
        if index < skip {
            continue;
        }
        let mut in_code = false;
        if let Some(top) = open.top() {
            in_code = markers.get(*top).expect("open marker exists").run == Run::Code;
        }
        let (len, run) = if *byte == b'`' {
            (1, Run::Code)
        } else if !in_code && (*byte == b'*' || *byte == b'_') {
            if line.get(index.checked_add(1).expect("marker index fits")) == Some(byte) {
                (2, Run::Strong)
            } else {
                (1, Run::Emphasis)
            }
        } else {
            continue;
        };
        skip = index.checked_add(len).expect("marker end fits");
        if *byte == b'_'
            && word_character(line.get(..index).expect("marker starts in line").last())
            && word_character(line.get(skip))
        {
            continue;
        }
        let mut matched = None;
        if let Some(top) = open.top()
            && markers.get(*top).expect("open marker exists").run == run
            && markers.get(*top).expect("open marker exists").byte == *byte
        {
            matched = Some(*top);
        }
        let position = markers.len();
        if let Some(partner) = matched {
            let previous = markers.get_mut(partner).expect("open marker exists");
            let nonempty = index > previous.at.checked_add(previous.len).expect("marker end fits");
            if nonempty {
                previous.partner = Some(position);
            }
            markers
                .push(Marker {
                    at: index,
                    len,
                    run,
                    byte: *byte,
                    partner: if nonempty { Some(partner) } else { None },
                    opening: false,
                })
                .expect("markers fit input bytes");
            let _closed = open.pop().expect("matching marker remains");
        } else if open.len() < depth {
            markers
                .push(Marker { at: index, len, run, byte: *byte, partner: None, opening: true })
                .expect("markers fit input bytes");
            open.push(position).expect("emphasis fits its nesting bound");
        }
    }
    markers
}

fn inline(line: &[u8], cell: bool, growing: bool, builder: &mut Builder) {
    let ranges = ranges(line, growing);
    let markers = markers(line, &ranges, builder.limits.markdown_depth);
    let mut active = Stack::with_capacity(builder.limits.markdown_depth);
    let mut range = 0_u32;
    let mut marker = 0_u32;
    let mut plain = 0_usize;
    let mut skip = 0_usize;
    for index in 0..line.len() {
        if index < skip {
            continue;
        }
        let run = active.top().copied().unwrap_or(Run::Plain);
        if let Some(link) = ranges.get(range)
            && index == link.start
        {
            flush(line, plain, index, run, cell, builder);
            match link.kind {
                RangeKind::Link => {
                    if run == Run::Code {
                        flush(line, link.start, link.end, run, cell, builder);
                    } else {
                        builder.open(Role::Link);
                        builder.external(line.get(link.target..link.target_end).expect("link target exists"));
                        let label = line.get(link.label..link.label_end).expect("link label exists");
                        builder.name(label);
                        flush(label, 0, label.len(), run, cell, builder);
                        builder.close();
                    }
                }
                RangeKind::Label => flush(line, link.label, link.label_end, run, cell, builder),
                RangeKind::Literal => flush(line, link.start, link.end, run, cell, builder),
            }
            plain = link.end;
            skip = link.end;
            range = range.checked_add(1).expect("range index fits");
            continue;
        }
        if let Some(mark) = markers.get(marker)
            && index == mark.at
        {
            marker = marker.checked_add(1).expect("marker index fits");
            if mark.partner.is_some() || growing {
                flush(line, plain, index, run, cell, builder);
                if mark.opening {
                    active.push(mark.run).expect("emphasis fits its nesting bound");
                } else if active.top() == Some(&mark.run) {
                    let _closed = active.pop().expect("emphasis remains");
                }
                plain = index.checked_add(mark.len).expect("marker end fits");
                skip = plain;
            }
        }
    }
    flush(line, plain, line.len(), active.top().copied().unwrap_or(Run::Plain), cell, builder);
    assert!(growing || active.is_empty(), "finished emphasis has a closing marker");
}
fn flush(line: &[u8], start: usize, end: usize, run: Run, cell: bool, builder: &mut Builder) {
    let mut plain = start;
    if cell {
        // A cell drops the backslash at emission, without copying it (ui/markdown.md).
        for index in start..end {
            let next = index.checked_add(1).expect("text offset fits");
            if line.get(index) == Some(&b'\\') && next < end && line.get(next) == Some(&b'|') {
                if plain < index {
                    builder.text(run, line.get(plain..index).expect("text span is in line"));
                }
                plain = next;
            }
        }
    }
    if plain < end {
        builder.text(run, line.get(plain..end).expect("text span is in line"));
    }
}

/// Scratch heap for one line's token tables and block and emphasis stacks
/// (programming-model.md, 6.3).
#[must_use]
pub fn markdown_bound(bytes: u32, depth: u32) -> Option<u64> {
    List::<Range>::price(bytes)?
        .checked_add(List::<Marker>::price(bytes)?)?
        .checked_add(Stack::<u32>::price(depth)?)?
        .checked_add(Stack::<Run>::price(depth)?)?
        .checked_add(Stack::<ListLevel>::price(depth)?)?
        .checked_add(List::<crate::flow::read::Entry<'static>>::price(bytes.checked_div(2)?.checked_add(1)?)?)?
        .checked_add(List::<u8>::price(bytes)?.checked_mul(3)?)
}
