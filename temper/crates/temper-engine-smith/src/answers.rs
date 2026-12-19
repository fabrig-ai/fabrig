//! Root committed call answers as bounded, UTF-8 Smith host feedback. The
//! root's typed record is authoritative; rendering has no effects or retry
//! policy.

use alloc::boxed::Box;
use jig_domain_core::reads::model_read;
use jig_domain_core::{CallRefusal, RefusalContext};
use jig_domain_core::{authority, notes, people, tasks};
use people::Why as RefusalWhy;
use skein_forge::api;
use skein_lib::{Decimal, List, Writer, bytes};
use smith_domain_run::HostAnswer;
use temper_engine_domain::{AskHow, CallAnswer, Changed};

use crate::Problem;

mod named_tests;

/// Configured forge-client answer bounds named in read refusals.
#[derive(Clone, Copy, Debug)]
pub struct ForgeReadBounds {
    pub rows: u32,
    pub answer_bytes: u32,
}

impl ForgeReadBounds {
    /// The stock figures for renderers without an engine's limits.
    pub const STOCK: Self = Self { rows: 8, answer_bytes: 65_536 };
}

pub(crate) struct Text {
    parts: List<Box<[u8]>>,
    len: usize,
    count_only: bool,
}

impl Text {
    pub(crate) fn new() -> Self {
        // Every retained fragment has at least one byte; the host byte bound
        // bounds their count too.
        Self {
            parts: List::with_capacity(u32::try_from(HostAnswer::CAPACITY).expect("host byte bound fits")),
            len: 0,
            count_only: false,
        }
    }

    fn counter() -> Self {
        Self { parts: List::with_capacity(0), len: 0, count_only: true }
    }

    pub(crate) fn add(&mut self, text: &[u8]) -> Result<(), Problem> {
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        let len = escaped_len(text);
        self.len = self.len.checked_add(len).ok_or(Problem::TooLarge)?;
        if self.count_only || text.is_empty() {
            return Ok(());
        }
        if self.len > HostAnswer::CAPACITY {
            return Err(Problem::TooLarge);
        }
        let mut writer = Writer::new(len);
        for byte in text {
            if (*byte >= b' ' && *byte <= b'~') || *byte == b'\n' {
                if writer.put(&[*byte]).is_err() {
                    return Err(Problem::TooLarge);
                }
            } else {
                let high = usize::from(byte.checked_div(16).ok_or(Problem::Range(b"answer"))?);
                let low = usize::from(byte.checked_rem(16).ok_or(Problem::Range(b"answer"))?);
                if writer
                    .put(&[
                        b'\\',
                        b'x',
                        *DIGITS.get(high).ok_or(Problem::Range(b"answer"))?,
                        *DIGITS.get(low).ok_or(Problem::Range(b"answer"))?,
                    ])
                    .is_err()
                {
                    return Err(Problem::TooLarge);
                }
            }
        }
        let Ok(()) = self.parts.push(writer.finish()) else { return Err(Problem::TooLarge) };
        Ok(())
    }

    // Add UTF-8 already validated by its producer, without escaping.
    pub(crate) fn literal(&mut self, text: &[u8]) -> Result<(), Problem> {
        if text.is_empty() {
            return Ok(());
        }
        self.len = self.len.checked_add(text.len()).ok_or(Problem::TooLarge)?;
        if self.len > HostAnswer::CAPACITY {
            return Err(Problem::TooLarge);
        }
        let part = bytes::copy_of(text);
        if self.parts.push(part).is_err() {
            return Err(Problem::TooLarge);
        }
        Ok(())
    }

    pub(crate) fn number(&mut self, value: u64) -> Result<(), Problem> {
        self.add(Decimal::of(value).as_bytes())
    }

    fn commit(&mut self, commit: &api::Commit) -> Result<(), Problem> {
        self.add(&temper_engine_domain::commit_text(commit))
    }

    pub(crate) fn finish(self, error: bool) -> Result<HostAnswer, Problem> {
        let mut writer = Writer::new(self.len);
        for part in &self.parts {
            if writer.put(part).is_err() {
                return Err(Problem::TooLarge);
            }
        }
        HostAnswer::new(writer.finish(), error).ok_or(Problem::TooLarge)
    }
}

/// Render file, pull-file and job reads within the host body bound, counting
/// metadata and escaping. Files keep a marked prefix; cut logs keep the end.
#[must_use]
pub fn answer_bounded(answer: &CallAnswer, max_bytes: u32) -> HostAnswer {
    bounded(answer, &[], max_bytes, None, ForgeReadBounds::STOCK, None)
}

/// Render a decided answer with its host tool's name, naming a refused family.
/// File, pull-file, compare and job reads fit the host body bound.
#[must_use]
pub fn answer_for_tool(answer: &CallAnswer, tool: &[u8], max_bytes: u32, forge: ForgeReadBounds) -> HostAnswer {
    bounded(answer, tool, max_bytes, None, forge, None)
}

/// Render a cut listing with the page and skip that its call asked for.
#[must_use]
pub fn answer_for_page(
    answer: &CallAnswer,
    tool: &[u8],
    max_bytes: u32,
    forge: ForgeReadBounds,
    page: u32,
    skip: u32,
) -> HostAnswer {
    let tool = crate::forge_reads::named_label(tool);
    if let CallAnswer::ForgeRead(read) = answer
        && let Ok(
            value @ (api::Answer::Reviews { cut: true, .. }
            | api::Answer::Remarks { cut: true, .. }
            | api::Answer::PullFiles { cut: true, .. }),
        ) = read.as_ref()
    {
        let cap = skein_lib::usize_of(max_bytes).min(HostAnswer::CAPACITY);
        let mut count = Text::counter();
        forge_answer_at(&mut count, value, (page, skip)).expect("counting allocates no answer text");
        if count.len <= cap {
            let mut text = Text::new();
            forge_answer_at(&mut text, value, (page, skip)).expect("measured page fits");
            return text.finish(false).expect("measured page fits");
        }
        let mut text = Text::new();
        read_size(&mut text, tool, count.len, cap, forge).expect("fixed size guidance");
        answer_configuration(&mut text).expect("configuration recovery");
        return clipped_refusal(text, cap);
    }
    answer_for_tool(answer, tool, max_bytes, forge)
}

/// Render host feedback with the proposing task's ctl name, retaining its holder.
/// Task, file, pull-file and job reads use the configured host body bound.
#[must_use]
pub fn answer_for_task(
    answer: &CallAnswer,
    tool: &[u8],
    max_bytes: u32,
    task: u64,
    forge: ForgeReadBounds,
) -> HostAnswer {
    bounded(answer, tool, max_bytes, Some(task), forge, None)
}

/// Render a job read with its own pin, including evidence when the attempt is missing.
#[must_use]
pub fn answer_for_job(
    answer: &CallAnswer,
    tool: &[u8],
    max_bytes: u32,
    forge: ForgeReadBounds,
    attempt: api::JobAttempt,
) -> HostAnswer {
    bounded(answer, tool, max_bytes, None, forge, Some(attempt))
}

/// Render by the decoded read, including its page and pinned job attempt.
#[must_use]
pub fn answer_for_read(answer: &CallAnswer, read: &api::Read, max_bytes: u32, forge: ForgeReadBounds) -> HostAnswer {
    let label = crate::forge_reads::label(read);
    match read {
        api::Read::Reviews { page, skip, .. }
        | api::Read::Remarks { page, skip, .. }
        | api::Read::PullFiles { page, skip, .. } => answer_for_page(answer, label, max_bytes, forge, *page, *skip),
        api::Read::Job { attempt, .. } => bounded(answer, label, max_bytes, None, forge, Some(*attempt)),
        api::Read::Locate { .. }
        | api::Read::Items { .. }
        | api::Read::Item { .. }
        | api::Read::Pull { .. }
        | api::Read::PullFor { .. }
        | api::Read::Statuses { .. }
        | api::Read::Branch { .. }
        | api::Read::Branches { .. }
        | api::Read::Compare { .. }
        | api::Read::Checks { .. }
        | api::Read::JobState { .. }
        | api::Read::Runs { .. }
        | api::Read::Run { .. }
        | api::Read::File { .. }
        | api::Read::Tree { .. }
        | api::Read::Artifact { .. }
        | api::Read::Commits { .. }
        | api::Read::Ref { .. }
        | api::Read::History { .. }
        | api::Read::Protection { .. }
        | api::Read::Settings
        | api::Read::Collaborators { .. }
        | api::Read::Permission { .. } => bounded(answer, label, max_bytes, None, forge, None),
    }
}

fn job_missing(attempt: api::JobAttempt, max_bytes: u32) -> HostAnswer {
    let mut text = Text::new();
    missing_attempt(&mut text, attempt).expect("fixed job refusal and bounded attempt");
    clipped_refusal(text, skein_lib::usize_of(max_bytes).min(HostAnswer::CAPACITY))
}

fn missing_attempt(text: &mut Text, attempt: api::JobAttempt) -> Result<(), Problem> {
    text.add(b"Forge read failed: job missing. No job attempt at head ")?;
    text.commit(&attempt.head)?;
    text.add(b", run ")?;
    text.number(attempt.run)?;
    text.add(b", job ")?;
    text.number(attempt.job)?;
    text.add(b", attempt ")?;
    text.number(u64::from(attempt.attempt))?;
    text.add(b", as asked: the forge no longer has it, or never had it. read_ci what=checks names each Actions job's run, job and attempt as read_ci what=job takes them, at the job's head or, for a tier's job, at a landing its run judged; a link's run number and its index of the job are not those ids.")
}

/// The kind of a forge read's answer no agent read asks for, as the log's
/// reason.
#[must_use]
pub fn unasked_kind(answer: &CallAnswer) -> Option<&'static str> {
    if let CallAnswer::ForgeRead(read) = answer {
        return match read.as_ref() {
            Ok(answer) => match answer {
                api::Answer::Runs { .. } => Some("answer of kind Runs"),
                api::Answer::Run(_) => Some("answer of kind Run"),
                api::Answer::Commits { .. } => Some("answer of kind Commits"),
                api::Answer::Tree { .. } => Some("answer of kind Tree"),
                api::Answer::Queued => Some("answer of kind Queued"),
                api::Answer::Located { .. }
                | api::Answer::Items { .. }
                | api::Answer::Item { .. }
                | api::Answer::Pull(_)
                | api::Answer::Reviews { .. }
                | api::Answer::Statuses { .. }
                | api::Answer::Remarks { .. }
                | api::Answer::Commit(_)
                | api::Answer::Branches(_)
                | api::Answer::PullFiles { .. }
                | api::Answer::Compare { .. }
                | api::Answer::Checks(_)
                | api::Answer::JobState { .. }
                | api::Answer::Job { .. }
                | api::Answer::File { .. }
                | api::Answer::Directory { .. }
                | api::Answer::Protection(_)
                | api::Answer::Settings(_)
                | api::Answer::Collaborators { .. }
                | api::Answer::Permission(_)
                | api::Answer::Created(_)
                | api::Answer::Commented(_)
                | api::Answer::Reviewed(_)
                | api::Answer::Merged(_)
                | api::Answer::Branch(_)
                | api::Answer::Done => None,
            },
            Err(_) => None,
        };
    }
    None
}

fn unasked_refusal(tool: &[u8], reason: &'static str, cap: usize) -> HostAnswer {
    let mut text = Text::new();
    text.add(b"Forge read refused: ").expect("fixed unasked refusal");
    text.add(if tool.is_empty() { b"the read" } else { tool }).expect("bounded tool name");
    text.add(b" got an ").expect("fixed unasked refusal");
    text.add(reason.as_bytes()).expect("fixed unasked kind");
    text.add(b", which it never asks for. Nothing was read; read again.").expect("fixed unasked refusal");
    clipped_refusal(text, cap)
}

fn bounded(
    answer: &CallAnswer,
    tool: &[u8],
    max_bytes: u32,
    task: Option<u64>,
    forge: ForgeReadBounds,
    job: Option<api::JobAttempt>,
) -> HostAnswer {
    let tool = crate::forge_reads::named_label(tool);
    let cap = skein_lib::usize_of(max_bytes).min(HostAnswer::CAPACITY);
    if let Some(reason) = unasked_kind(answer) {
        return unasked_refusal(tool, reason, cap);
    }
    if let CallAnswer::ReadNamedTests { answer, room } = answer {
        return named_tests::render(answer, cap.min(skein_lib::usize_of(*room)));
    }
    if let CallAnswer::Follow(answer) = answer {
        return crate::follow::render(answer, cap);
    }
    if let CallAnswer::Red(answer) = answer {
        return crate::red::render(answer, cap);
    }
    if let CallAnswer::Finding(answer) = answer {
        return crate::finding::render(answer, cap);
    }
    if let CallAnswer::ForgeRead(read) = answer {
        if let Some(job) = job
            && read.as_ref() == &Err(api::Error::MissingJob)
        {
            return job_missing(job, max_bytes);
        }
        if let Ok(value @ (api::Answer::File { .. } | api::Answer::Directory { .. } | api::Answer::PullFiles { .. })) =
            read.as_ref()
        {
            return file_read_bounded(value, cap, forge);
        }
        if tool == b"read_forge what=compare" {
            return compare_bounded(read, cap, forge);
        }
        if read.is_err() {
            let mut text = Text::new();
            forge_read(&mut text, read, tool, forge).expect("fixed forge refusal");
            return clipped_refusal(text, cap);
        }
        if let Ok(api::Answer::Job { attempt, step, log, truncated }) = read.as_ref() {
            return job_bounded(attempt, step.as_ref(), log, *truncated, max_bytes);
        }
    }
    if let CallAnswer::ModelRead(page) = answer {
        return match model_page(page, cap) {
            Ok(answer) => answer,
            Err(_) => {
                let why = b"Model page exceeds the host answer limit.";
                HostAnswer::new(bytes::copy_of(why.get(..cap.min(why.len())).expect("bounded refusal")), true)
                    .expect("bounded model page refusal")
            }
        };
    }
    if let CallAnswer::TaskRead(read, repair) = answer {
        return match task_read(read, *repair, cap) {
            Ok(answer) => answer,
            Err(_) => {
                let why = b"Task metadata exceeds the host answer limit.";
                HostAnswer::new(bytes::copy_of(why.get(..cap.min(why.len())).expect("bounded refusal")), true)
                    .expect("bounded task refusal")
            }
        };
    }
    answer_text(answer, tool, task, forge, AskHow::None)
}

fn compare_bounded(read: &Result<api::Answer, api::Error>, cap: usize, forge: ForgeReadBounds) -> HostAnswer {
    if let Err(api::Error::TooLarge(excess)) = read {
        let mut text = Text::new();
        forge_refused_size(&mut text, *excess).expect("measured compare refusal");
        text.add(b"This comparison is too large to return whole. Its commit ids were read; another id won't help. Never retry with a changed or guessed id.\n")
            .expect("compare refusal");
        compare_contents(&mut text, forge).expect("compare contents");
        compare_paged_recovery(&mut text).expect("compare recovery");
        return clipped_refusal(text, cap);
    }
    let mut count = Text::counter();
    let error = forge_read(&mut count, read, b"read_forge what=compare", forge).expect("counting compare");
    if count.len <= cap {
        let mut text = Text::new();
        if forge_read(&mut text, read, b"read_forge what=compare", forge).is_ok()
            && let Ok(answer) = text.finish(error)
        {
            return answer;
        }
    }
    let measured = count.len;
    let mut text = Text::new();
    read_size(&mut text, b"read_forge what=compare", measured, cap, forge).expect("compare size");
    compare_recovery(&mut text, forge).expect("compare recovery");
    answer_configuration(&mut text).expect("configuration recovery");
    clipped_refusal(text, cap)
}

fn job_bounded(
    attempt: &api::JobAttempt,
    step: Option<&api::Step>,
    log: &[u8],
    truncated: bool,
    max_bytes: u32,
) -> HostAnswer {
    let mut text = Text::new();
    let result = job_text(&mut text, attempt, step, log, truncated, max_bytes);
    let result = match result {
        Ok(()) => text.finish(false),
        Err(problem) => Err(problem),
    };
    match result {
        Ok(answer) => answer,
        Err(_) => {
            const WHY: &[u8] = b"Job metadata exceeds the host answer limit.";
            let length = skein_lib::usize_of(max_bytes).min(WHY.len());
            HostAnswer::new(bytes::copy_of(WHY.get(..length).expect("bounded feedback")), true)
                .expect("fixed host feedback fits")
        }
    }
}

fn file_read_bounded(value: &api::Answer, cap: usize, forge: ForgeReadBounds) -> HostAnswer {
    let mut count = Text::counter();
    forge_answer(&mut count, value).expect("counting allocates no answer text");
    let mut text = Text::new();
    if count.len <= cap {
        let rendered = forge_answer(&mut text, value);
        if rendered.is_ok()
            && let Ok(answer) = text.finish(false)
        {
            return answer;
        }
    }
    if let api::Answer::File { head, path, bytes, .. } = value {
        let mut text = Text::new();
        if file_prefix(&mut text, head, path, bytes, count.len, cap, forge).is_ok() {
            return text.finish(false).expect("file prefix fits");
        }
        let mut text = Text::new();
        read_size(&mut text, b"read_forge what=file", count.len, cap, forge).expect("file size");
        text.add(b"File metadata leaves no room for content at the host answer limit. Use a shorter path; lowering max_bytes cannot fit metadata.\n").expect("fixed feedback");
        answer_configuration(&mut text).expect("configuration recovery");
        return clipped_refusal(text, cap);
    }
    if let api::Answer::PullFiles { head, files, more, .. } = value {
        return pull_inventory(head, files, *more, count.len, cap, forge);
    }
    file_read_refusal(b"read_forge what=file", count.len, cap, forge)
}

fn file_heading(text: &mut Text, head: &api::Commit, path: &[u8]) -> Result<(), Problem> {
    text.add(path)?;
    text.add(b" at ")?;
    text.commit(head)?;
    text.add(b":\n")
}

fn file_prefix(
    text: &mut Text,
    head: &api::Commit,
    path: &[u8],
    bytes: &[u8],
    measured: usize,
    cap: usize,
    forge: ForgeReadBounds,
) -> Result<(), Problem> {
    let mut footer = Text::new();
    footer.add(b"\n")?;
    read_size(&mut footer, b"read_forge what=file", measured, cap, forge)?;
    file_recovery(&mut footer)?;
    answer_configuration(&mut footer)?;
    footer.add(b"\n[file truncated]")?;
    let footer = footer.finish(false)?;
    file_heading(text, head, path)?;
    let room = cap.checked_sub(text.len).ok_or(Problem::TooLarge)?;
    let feedback_room = room.saturating_sub(footer.text().len());
    let footer = if fitting_prefix(bytes, feedback_room).is_empty() { b"\n[file truncated]" } else { footer.text() };
    let room = room.checked_sub(footer.len()).ok_or(Problem::TooLarge)?;
    let prefix = fitting_prefix(bytes, room);
    if prefix.is_empty() && !bytes.is_empty() {
        return Err(Problem::TooLarge);
    }
    text.add(prefix)?;
    text.add(footer)
}

fn fitting_prefix(bytes: &[u8], room: usize) -> &[u8] {
    let mut used = 0_usize;
    let mut count = 0_usize;
    for byte in bytes {
        let size = escaped_len(core::slice::from_ref(byte));
        if used.saturating_add(size) > room {
            break;
        }
        used = used.saturating_add(size);
        count = count.saturating_add(1);
    }
    bytes::utf8_prefix(bytes, count)
}

fn read_size(
    text: &mut Text,
    tool: &[u8],
    measured: usize,
    cap: usize,
    _forge: ForgeReadBounds,
) -> Result<(), Problem> {
    text.add(tool)?;
    text.add(b" rendered size ")?;
    text.number(u64::try_from(measured).expect("answer size fits u64"))?;
    text.add(b" bytes; host answer limit ")?;
    text.number(u64::try_from(cap).expect("host bound fits u64"))?;
    text.add(b" bytes.\n")
}

fn file_recovery(text: &mut Text) -> Result<(), Problem> {
    text.add(b"Retry read_forge what=file with smaller max_bytes, leaving room for path/commit metadata and byte escaping overhead (up to 4 bytes per input byte). A truncated prefix is not the whole file; max_bytes is a prefix limit, not an offset. A directory lists paths for selected reads.\n")
}

fn pull_recovery(text: &mut Text) -> Result<(), Problem> {
    text.add(b"Contents [omitted]. Use read_forge what=file for selected paths at the head commit (after) and the comparison's base commit (before; resolve separately), with max_bytes leaving room for metadata and escaping overhead. If paths are omitted, list directories there with read_forge what=file. Advancing page alone cannot recover this oversized page; later pages only list other files.\n")
}

fn clipped_refusal(text: Text, cap: usize) -> HostAnswer {
    let whole = text.finish(true).expect("fixed size guidance fits host capacity");
    let end = cap.min(whole.text().len());
    HostAnswer::new(bytes::copy_of(whole.text().get(..end).expect("bounded refusal")), true)
        .expect("refusal fits host capacity")
}

fn file_read_refusal(tool: &[u8], measured: usize, cap: usize, forge: ForgeReadBounds) -> HostAnswer {
    let mut text = Text::new();
    read_size(&mut text, tool, measured, cap, forge).expect("fixed size guidance");
    if tool == b"read_issues what=pull_files" {
        pull_recovery(&mut text).expect("fixed pull recovery");
        text.add(b"No changed-path inventory available; use read_forge what=file directories at both endpoints.\n")
            .expect("fixed inventory guidance");
    } else {
        file_recovery(&mut text).expect("fixed file recovery");
    }
    answer_configuration(&mut text).expect("configuration recovery");
    clipped_refusal(text, cap)
}

fn inventory_row(text: &mut Text, file: &api::File) -> Result<(), Problem> {
    text.add(&file.path)?;
    text.add(b": before ")?;
    text.add(if file.before.is_some() { b"[omitted]" } else { b"[absent]" })?;
    text.add(b", after ")?;
    text.add(if file.after.is_some() { b"[omitted]" } else { b"[absent]" })?;
    text.add(b"\n")
}

fn pull_inventory(
    head: &api::Commit,
    files: &[api::File],
    more: bool,
    size: usize,
    cap: usize,
    forge: ForgeReadBounds,
) -> HostAnswer {
    const CUT_ROOM: usize = 48;
    // Six row parts and three for the omitted-path count.
    const ROW_AND_CUT_PARTS: u32 = 9;
    let mut text = Text::new();
    read_size(&mut text, b"read_issues what=pull_files", size, cap, forge).expect("fixed size guidance");
    pull_recovery(&mut text).expect("fixed pull recovery");
    answer_configuration(&mut text).expect("configuration recovery");
    text.add(b"Head commit ").expect("fixed head label");
    text.commit(head).expect("commit fits");
    text.add(if more { b"\nMore files available on next page.\n" } else { b"\nNo more file pages.\n" })
        .expect("fixed pagination");
    let mut shown = 0_usize;
    for file in files {
        let mut count = Text::counter();
        inventory_row(&mut count, file).expect("counting inventory");
        if text.parts.room() < ROW_AND_CUT_PARTS || text.len.saturating_add(count.len).saturating_add(CUT_ROOM) > cap {
            break;
        }
        inventory_row(&mut text, file).expect("measured inventory fits");
        shown = shown.saturating_add(1);
    }
    if shown < files.len() {
        text.add(b"[changed paths omitted: ").expect("reserved marker");
        text.number(u64::try_from(files.len().saturating_sub(shown)).expect("file count fits"))
            .expect("reserved count");
        text.add(b"]\n").expect("reserved marker end");
    }
    clipped_refusal(text, cap)
}

fn job_text(
    text: &mut Text,
    attempt: &api::JobAttempt,
    step: Option<&api::Step>,
    log: &[u8],
    truncated: bool,
    max_bytes: u32,
) -> Result<(), Problem> {
    const CUT: &[u8] = b"[log bytes cut]\n";
    text.add(b"Job ")?;
    text.number(attempt.job)?;
    text.add(b" run ")?;
    text.number(attempt.run)?;
    if let Some(step) = step {
        text.add(b", failed step ")?;
        text.number(u64::from(step.number))?;
        if !step.name.is_empty() {
            text.add(b" ")?;
            text.add(&step.name)?;
        }
    } else {
        text.add(b", no step failed")?;
    }
    text.add(b":\n")?;
    let cap = skein_lib::usize_of(max_bytes).min(HostAnswer::CAPACITY);
    let room = cap.checked_sub(text.len).ok_or(Problem::TooLarge)?;
    let whole = escaped_len(log);
    if !truncated && whole <= room {
        return text.add(log);
    }
    let room = room.checked_sub(CUT.len()).ok_or(Problem::TooLarge)?;
    let mut used = 0_usize;
    let mut start = log.len();
    for byte in log.iter().rev() {
        let size = escaped_len(core::slice::from_ref(byte));
        if used.saturating_add(size) > room {
            break;
        }
        used = used.saturating_add(size);
        start = start.saturating_sub(1);
    }
    text.add(CUT)?;
    text.add(log.get(start..).expect("bounded suffix"))
}

fn escaped_len(text: &[u8]) -> usize {
    let mut len = 0_usize;
    for byte in text {
        len = len.saturating_add(if (*byte >= b' ' && *byte <= b'~') || *byte == b'\n' { 1 } else { 4 });
    }
    len
}

/// Render a durable root answer for Smith's LLM. Any unrenderable payload
/// becomes a bounded host error, so no decided call is left unanswered.
#[must_use]
pub fn answer(answer: &CallAnswer) -> HostAnswer {
    answer_text(answer, &[], None, ForgeReadBounds::STOCK, AskHow::None)
}

/// Render a decision with the asking route the root read from its caller, beside
/// the unchanged stored answer.
#[must_use]
pub fn answer_for_decided(answer: &CallAnswer, how: AskHow) -> HostAnswer {
    answer_text(answer, b"decided", None, ForgeReadBounds::STOCK, how)
}

fn answer_text(answer: &CallAnswer, tool: &[u8], task: Option<u64>, forge: ForgeReadBounds, how: AskHow) -> HostAnswer {
    match rendered(answer, tool, task, forge, how) {
        Ok(answer) => answer,
        Err(Problem::Unasked(reason)) => unasked_refusal(tool, reason, HostAnswer::CAPACITY),
        Err(Problem::TooLarge) => HostAnswer::new(
            bytes::copy_of(b"The recorded answer exceeded the host text limit; ask a narrower read."),
            true,
        )
        .expect("fixed host feedback fits"),
        Err(
            Problem::Malformed
            | Problem::Missing(_)
            | Problem::Needs { .. }
            | Problem::Type(_)
            | Problem::Range(_)
            | Problem::Beside(_)
            | Problem::BesideStart(_)
            | Problem::QuestionRoute
            | Problem::ActMember { .. }
            | Problem::UnknownTool,
        ) => HostAnswer::new(bytes::copy_of(b"The recorded answer cannot be rendered as text."), true)
            .expect("fixed host feedback fits"),
    }
}

fn proposed(text: &mut Text, proposal: u64, holder: tasks::ProposalHolder, task: Option<u64>) -> Result<(), Problem> {
    let settings = holder == (tasks::ProposalHolder::Policy { project: 0, kind: tasks::ProposalKind::Settings });
    text.add(if settings { b"proposed as " } else { b"Proposed as " })?;
    if let Some(task) = task {
        text.add(b"t")?;
        text.number(task)?;
        text.add(b"/")?;
    } else if settings {
        text.add(b"proposal ")?;
    }
    text.number(proposal)?;
    if settings {
        text.add(b" for the deployment's owners to decide: it waits as a card in this chat and in Needs you, and nothing changes until an owner accepts it. Tell the person so, without ")?;
        if let Some(task) = task {
            text.add(b"t")?;
            text.number(task)?;
            text.add(b"/")?;
        } else {
            text.add(b"proposal ")?;
        }
        text.number(proposal)?;
        text.add(b".")?;
    }
    Ok(())
}

// The judgement's reason is kept with the answer.
fn ask_reason(text: &mut Text, reach: Option<temper_protocol_reaches::Reach>) -> Result<(), Problem> {
    use temper_protocol_reaches::{Class, Reason};
    let Some(reach) = reach else {
        return text.add(b"no person is asked through you");
    };
    if reach.decided() {
        return text.add(b"your person's decided list is full for today");
    }
    match reach.reason {
        Reason::Always => text.add(b"your words say Asks: always"),
        Reason::Kind | Reason::Set { .. } => {
            if reach.class == Class::Wait {
                text.add(reach.kind.name())?;
                return text.add(b" always waits for your person");
            }
            match reach.reason {
                Reason::Kind => {
                    text.add(reach.kind.name())?;
                    text.add(b" asks your person")?;
                }
                Reason::Set { number, name } => {
                    text.add(b"changes to ")?;
                    if let Some(name) = name {
                        text.add(name.as_bytes())?;
                    } else {
                        text.add(b"path set ")?;
                        text.number(u64::from(number))?;
                    }
                    text.add(b" ask your person")?;
                }
                Reason::Always => unreachable!("handled above"),
            }
            match reach.class {
                Class::MustAsk => text.add(b", whatever their dial"),
                Class::Ask => text.add(b" unless their dial is hands-off"),
                Class::Decide => text.add(b": their dial is hands-on"),
                Class::Wait => unreachable!("handled above"),
            }
        }
    }
}

fn decided_feedback(
    mut text: Text,
    feedback: &temper_engine_domain_forge::DecidedFeedback,
    choice: Option<&[u8]>,
    reach: Option<temper_protocol_reaches::Reach>,
) -> Result<HostAnswer, Problem> {
    use temper_engine_domain_forge::DecidedFeedback;
    let error = match feedback {
        DecidedFeedback::NotCopy => {
            text.add(b"answers: only a chat answers its work's questions")?;
            true
        }
        DecidedFeedback::NotOpen(question) => refused_question(&mut text, *question, b" is not open in your inbox")?,
        DecidedFeedback::NotWork(question) => refused_question(&mut text, *question, b" is not from your work")?,
        DecidedFeedback::AlreadyJudged(question) => {
            refused_question(&mut text, *question, b" was judged by your call already")?
        }
        DecidedFeedback::Answered { asker, question } => {
            text.add(b"Decided: your answer ")?;
            text.add(choice.ok_or(Problem::Missing(b"the taken option"))?)?;
            text.add(b" went to task ")?;
            text.number(*asker)?;
            text.add(b"'s question ")?;
            text.number(*question)?;
            text.add(b".")?;
            false
        }
        DecidedFeedback::Meanwhile(question) => {
            text.add(b"Decided, but question ")?;
            text.number(*question)?;
            text.add(b" was answered meanwhile.")?;
            false
        }
        DecidedFeedback::NotSent(question) => {
            text.add(b"Decided, but question ")?;
            text.number(*question)?;
            text.add(b" could not be answered.")?;
            true
        }
        DecidedFeedback::Suggested { question, choice } => {
            text.add(b"Ask: ")?;
            ask_reason(&mut text, reach)?;
            text.add(b". Your suggestion ")?;
            text.add(choice)?;
            text.add(b" waits beside question ")?;
            text.number(*question)?;
            text.add(b" for your person.")?;
            false
        }
        DecidedFeedback::Carded { question, task } => {
            text.add(b"Ask: ")?;
            ask_reason(&mut text, reach)?;
            text.add(b". Your question waits for your person as task ")?;
            text.number(*task)?;
            text.add(b"; once they answer, answer question ")?;
            text.number(*question)?;
            text.add(b" with `message`, in the answer form.")?;
            false
        }
        DecidedFeedback::Uncarded { question, why } => {
            text.add(b"Ask: ")?;
            ask_reason(&mut text, reach)?;
            text.add(b". No card was made: ")?;
            card_refusal(&mut text, *question, *why)?;
            text.add(b"; answer question ")?;
            text.number(*question)?;
            text.add(b" yourself, or ask your person here.")?;
            false
        }
    };
    text.finish(error)
}

fn card_refusal(text: &mut Text, question: u64, why: temper_engine_domain_forge::CardWhy) -> Result<(), Problem> {
    use temper_engine_domain_forge::CardWhy;
    match why {
        CardWhy::NoPerson => text.add(b"your chat has no person to ask"),
        CardWhy::Closing => text.add(b"your chat is closing"),
        CardWhy::Held => text.add(b"your chat is held"),
        CardWhy::Room => text.add(b"there is no room for another task beneath your chat"),
        CardWhy::NotOpen => {
            text.add(b"question ")?;
            text.number(question)?;
            text.add(b" is no longer open")
        }
        CardWhy::NotHeld => {
            text.add(b"question ")?;
            text.number(question)?;
            text.add(b" has passed on from you")
        }
        CardWhy::Linked => {
            text.add(b"you have asked above about question ")?;
            text.number(question)?;
            text.add(b" already")
        }
    }
}

fn refused_question(text: &mut Text, question: u64, reason: &[u8]) -> Result<bool, Problem> {
    text.add(b"answers: question ")?;
    text.number(question)?;
    text.add(reason)?;
    Ok(true)
}

#[expect(clippy::too_many_lines, reason = "one exhaustive durable answer vocabulary")]
fn rendered(
    answer: &CallAnswer,
    tool: &[u8],
    task: Option<u64>,
    forge: ForgeReadBounds,
    how: AskHow,
) -> Result<HostAnswer, Problem> {
    let mut text = Text::new();
    let error = match answer {
        CallAnswer::ReadNamedTests { answer, room } => {
            return Ok(named_tests::render(answer, HostAnswer::CAPACITY.min(skein_lib::usize_of(*room))));
        }
        CallAnswer::Red(answer) => return Ok(crate::red::render(answer, HostAnswer::CAPACITY)),
        CallAnswer::Finding(answer) => return Ok(crate::finding::render(answer, HostAnswer::CAPACITY)),
        CallAnswer::Follow(answer) => return Ok(crate::follow::render(answer, HostAnswer::CAPACITY)),
        CallAnswer::Decided { took: choice, reach, feedback } => {
            if let Some(feedback) = feedback {
                return decided_feedback(text, feedback, choice.as_deref(), *reach);
            }
            match choice {
                Some(words) => {
                    text.add(b"Decided: carry on with ")?;
                    text.add(words)?;
                    text.add(b".")?;
                }
                None => {
                    text.add(if how == AskHow::None { b"Not decided: " } else { b"Ask: " })?;
                    ask_reason(&mut text, *reach)?;
                    match how {
                        AskHow::Message => text.add(b". Ask your requester with message, as a question.")?,
                        AskHow::Person(person) => {
                            text.add(b". Ask person ")?;
                            text.number(person)?;
                            text.add(b" with delegate, a person task addressed to them.")?;
                        }
                        AskHow::None => text.add(b". Nothing you hold asks anyone: decide within your brief, or leave the choice and your recommendation in your result.")?,
                    }
                }
            }
            false
        }
        CallAnswer::ModelRead(page) => return model_page(page, HostAnswer::CAPACITY),
        CallAnswer::TaskRead(read, repair) => return task_read(read, *repair, HostAnswer::CAPACITY),
        CallAnswer::SettingsRefused(_)
        | CallAnswer::ForgeEffectDenied { .. }
        | CallAnswer::ToolDenied { .. }
        | CallAnswer::DelegationDenied { .. }
        | CallAnswer::ControlDenied { .. }
        | CallAnswer::EscalationRefused(_)
        | CallAnswer::ProposalRefused(_)
        | CallAnswer::EffectRefused(_)
        | CallAnswer::ControlRefused(_)
        | CallAnswer::MessageRefused(_)
        | CallAnswer::SubscriptionRefused(_)
        | CallAnswer::DelegationRefused(_)
        | CallAnswer::HoldOwner { .. }
        | CallAnswer::Again { .. }
        | CallAnswer::Moved { .. }
        | CallAnswer::NoteRefused(_)
        | CallAnswer::Unavailable => {
            // A core refusal never addresses a connector.
            let refusal = answer.core_part(0).into_refusal().expect("refused core call answer");
            core_refused(&mut text, &refusal, tool)?;
            true
        }
        CallAnswer::OutboxFull { entries } => {
            text.add(b"Unavailable for now: the forge's outbox is full, at most ")?;
            text.number(u64::from(*entries))?;
            text.add(b" entries; try again once its writes settle.")?;
            true
        }
        CallAnswer::ForgeEffect { entry, outcome, .. } => {
            text.add(b"Forge effect ")?;
            text.number(*entry)?;
            match outcome {
                Some(outcome) => {
                    text.add(b": ")?;
                    forge_outcome(&mut text, outcome)?;
                }
                None => text.add(b" committed and pending")?,
            }
            false
        }
        CallAnswer::ReadRepositoryRefused { named, repositories }
        | CallAnswer::SubscriptionRepositoryRefused { named, repositories, .. }
        | CallAnswer::ChangeRefused { named, repositories, .. } => {
            if repositories.is_empty() {
                if let CallAnswer::ReadRepositoryRefused { .. } | CallAnswer::SubscriptionRepositoryRefused { .. } =
                    answer
                {
                    text.add(b"this project has no repository to read")?;
                } else {
                    text.add(b"this project has no repository to change")?;
                }
            } else {
                match named {
                    Some(named) => {
                        text.add(b"no repository ")?;
                        text.add(named)?;
                        text.add(b" here; this project has: ")?;
                    }
                    None => text.add(b"name the repository: ")?,
                }
                for (at, repository) in repositories.iter().enumerate() {
                    if at != 0 {
                        text.add(b", ")?;
                    }
                    text.add(repository)?;
                }
            }
            true
        }
        CallAnswer::ForgeEffectRefused(refusal) => {
            text.add(b"Forge effect refused: ")?;
            forge_error(&mut text, *refusal)?;
            true
        }
        CallAnswer::ForgeRead(read) => forge_read(&mut text, read, tool, forge)?,
        CallAnswer::EscalationDecided { task, revision, .. } => {
            text.add(b"Escalation for task ")?;
            text.number(*task)?;
            text.add(b" revision ")?;
            text.number(*revision)?;
            text.add(b" decided")?;
            false
        }
        CallAnswer::ForgeSubscriptionRefused { task, topic, cause, limit, existing } => {
            subscription_refusal(&mut text, *task, topic, cause, *limit, *existing)?;
            true
        }
        CallAnswer::Proposed { proposal, holder } => {
            proposed(&mut text, *proposal, *holder, task)?;
            false
        }
        CallAnswer::ProposalDecided { proposal, .. } => {
            text.add(b"Proposal ")?;
            text.number(*proposal)?;
            text.add(b" decided")?;
            false
        }
        CallAnswer::PassedUp { task } => {
            text.add(b"Beyond your authority: task ")?;
            text.number(*task)?;
            text.add(b"'s escalation was passed up")?;
            false
        }
        CallAnswer::Amended { task, revision, changed } => {
            text.add(b"Done: task ")?;
            text.number(*task)?;
            text.add(b" is at spec revision ")?;
            text.number(*revision)?;
            let mut separator = b"; changed: ".as_slice();
            match changed.tracked {
                Some(tasks::Tracking::Tracked { priority }) => {
                    text.add(separator)?;
                    text.add(b"priority ")?;
                    text.number(u64::from(priority))?;
                    separator = b", ";
                }
                Some(tasks::Tracking::Untracked) => {
                    text.add(separator)?;
                    text.add(b"untracked")?;
                    separator = b", ";
                }
                None => {}
            }
            for (bit, name) in [
                (Changed::SPEC, b"spec".as_slice()),
                (Changed::WAKE, b"wake"),
                (Changed::DEPENDENCIES, b"dependencies"),
                (Changed::AUTHORITY, b"authority"),
                (Changed::INSTRUCTIONS, b"instructions"),
                (Changed::LLM, b"llm"),
            ] {
                if changed.fields & bit != 0 {
                    text.add(separator)?;
                    text.add(name)?;
                    separator = b", ";
                }
            }
            false
        }
        CallAnswer::Revised { task, revision } => {
            text.add(b"Done: task ")?;
            text.number(*task)?;
            text.add(b" is at spec revision ")?;
            text.number(*revision)?;
            false
        }
        CallAnswer::Controlled => {
            text.add(b"Done")?;
            false
        }
        CallAnswer::Sent { message, deferred, passed, subject } => {
            if let Some(subject) = subject {
                text.add(subject)?;
                text.add(b" deferred")?;
            } else if *deferred {
                text.add(b"Question ")?;
                text.number(*message)?;
                text.add(b" deferred")?;
            } else if let Some(pass) = passed {
                passed_receipt(&mut text, *message, pass)?;
            } else {
                text.add(b"Message ")?;
                text.number(*message)?;
                text.add(b" sent")?;
            }
            false
        }
        CallAnswer::Introduced => {
            text.add(b"Tasks introduced")?;
            false
        }
        CallAnswer::Subscribed { subscription } => {
            text.add(b"Subscription ")?;
            text.number(*subscription)?;
            text.add(b" added")?;
            false
        }
        CallAnswer::Unsubscribed => {
            text.add(b"Subscription removed")?;
            false
        }
        CallAnswer::Delegated(ids) => {
            // The client's chat cards read this line (temper-client-domain pages/delegation.rs `delegated`).
            text.add(b"Delegated tasks: ")?;
            for (at, id) in ids.iter().enumerate() {
                if at > 0 {
                    text.add(b", ")?;
                }
                text.number(id.task)?;
            }
            false
        }
        CallAnswer::WordsRecorded { recorded, unknown } => {
            recording(&mut text, recorded, unknown, false)?;
            false
        }
        CallAnswer::NoteDeleted { name } => {
            text.add(b"Deleted note ")?;
            text.number(*name)?;
            false
        }
        CallAnswer::NoteWritten { name, revision, lines, added, removed, first, recorded, unknown } => {
            note_written(
                &mut text,
                *name,
                *revision,
                notes::LineChange { lines: *lines, added: *added, removed: *removed, first: *first },
            )?;
            recording(&mut text, recorded, unknown, true)?;
            false
        }
        CallAnswer::NoteRecalled { entries, more } => {
            for entry in entries {
                text.add(b"Note ")?;
                text.number(entry.name)?;
                text.add(b" revision ")?;
                text.number(u64::from(entry.revision))?;
                text.add(b": ")?;
                text.add(&entry.description)?;
                text.add(b"\n")?;
                text.add(&entry.body)?;
                text.add(b"\n")?;
            }
            if *more {
                text.add(b"More notes are available.")?;
            }
            false
        }
        CallAnswer::Parts(parts) => crate::settings::parts(&mut text, parts)?,
        CallAnswer::Document(documented) => crate::document::render(&mut text, documented)?,
        CallAnswer::Remember(remembered) => crate::remember::render(&mut text, remembered)?,
    };
    text.finish(error)
}

fn passed_receipt(text: &mut Text, message: u64, pass: &jig_domain_core::MessagePass) -> Result<(), Problem> {
    text.add(b"Sent message ")?;
    text.number(message)?;
    text.add(b"; task ")?;
    text.number(pass.addressed)?;
    text.add(if pass.question { b" reads no questions" } else { b" reads no words" })?;
    text.add(b", so it went to ")?;
    match pass.reader {
        tasks::Party::Task(task) => {
            text.add(b"task ")?;
            text.number(task)
        }
        tasks::Party::Person(person) => {
            text.add(b"person ")?;
            text.number(person)?;
            text.add(b"'s inbox")
        }
        tasks::Party::Deployment { .. } => unreachable!("the deployment is not a reader"),
    }
}

fn core_refused(text: &mut Text, call: &CallRefusal, tool: &[u8]) -> Result<(), Problem> {
    match &call.refused.why {
        RefusalWhy::Refusal(why) => settings_refused(text, why),
        RefusalWhy::Denied { answer, .. } if call.context == RefusalContext::Control => {
            text.add(b"Control denied: ")?;
            authority(text, *answer)
        }
        RefusalWhy::Denied { answer, findings } => {
            authority_findings(text, *answer, findings, tool, call.context == RefusalContext::Delegation)
        }
        RefusalWhy::Problem(problem) => {
            refused_problem(text, problem, call.context == RefusalContext::Message)?;
            if tool == b"subscribe_forge"
                && let Some(tasks::Capacity { cause: tasks::CapacityCause::Subscriptions { limit }, .. }) =
                    problem.capacity
            {
                text.add(b"; tasks.subscriptions (limit ")?;
                text.number(u64::from(limit))?;
                text.add(b")")?;
            }
            Ok(())
        }
        RefusalWhy::HoldOwner { task, hold, revision, owner } => hold_owner(text, *task, *hold, *revision, *owner),
        RefusalWhy::Moved { task, now } => moved(text, *task, now),
        RefusalWhy::Again { task, required } => {
            text.add(b"Refused: task ")?;
            text.number(*task)?;
            text.add(if *required {
                b" holds an effect whose outcome is uncertain; say again: true or false"
            } else {
                b" holds no uncertain effect; leave again out"
            })
        }
        RefusalWhy::Note(why) => {
            text.add(b"Note refused: ")?;
            let ending: &[u8] = match &**why {
                notes::Refusal::Busy => b"busy",
                notes::Refusal::Oversized => b"oversized",
                notes::Refusal::Full => b"full",
                notes::Refusal::Exists => b"already exists",
                notes::Refusal::Missing => b"missing",
                notes::Refusal::Moved { revision } => {
                    text.add(b"revision moved, now ")?;
                    text.number(u64::from(*revision))?;
                    b""
                }
                notes::Refusal::PastEnd { lines } => {
                    text.add(b"range past the end, ")?;
                    text.number(u64::from(*lines))?;
                    b" lines"
                }
                notes::Refusal::PastBound { bytes, bound } => {
                    text.add(b"body past its bound, ")?;
                    text.number(u64::from(*bytes))?;
                    text.add(b" bytes of ")?;
                    text.number(u64::from(*bound))?;
                    b""
                }
                notes::Refusal::RevisionExhausted => b"revision exhausted",
                notes::Refusal::Headline => {
                    text.add(b"write the note again; for your own Now only, give headline as one line of at most ")?;
                    text.number(u64::from(tasks::NOW_HEADLINE))?;
                    b" characters, with at least one non-space character; omit headline for other notes"
                }
            };
            text.add(ending)
        }
        RefusalWhy::Unavailable => text.add(b"This engine tool is unavailable."),
    }
}

/// The client's note line reads this acknowledgement.
fn recording(text: &mut Text, recorded: &[u64], unknown: &[u64], mut has_line: bool) -> Result<(), Problem> {
    for (label, numbers) in
        [(b"recorded: ".as_slice(), recorded), (b"named none of your unrecorded words: ".as_slice(), unknown)]
    {
        if numbers.is_empty() {
            continue;
        }
        if has_line {
            text.add(b"\n")?;
        }
        text.add(label)?;
        for (at, &number) in numbers.iter().enumerate() {
            if at != 0 {
                text.add(b", ")?;
            }
            text.number(number)?;
        }
        has_line = true;
    }
    Ok(())
}

pub(crate) fn note_written(
    text: &mut Text,
    name: u64,
    revision: u32,
    change: notes::LineChange,
) -> Result<(), Problem> {
    text.add(b"Note ")?;
    text.number(name)?;
    text.add(b" revision ")?;
    text.number(u64::from(revision))?;
    text.literal(" written · ".as_bytes())?;
    if revision == 1 {
        text.number(u64::from(change.lines))?;
        text.add(b" lines")?;
    } else {
        text.add(b"+")?;
        text.number(u64::from(change.added))?;
        text.literal(" −".as_bytes())?;
        text.number(u64::from(change.removed))?;
        text.literal(" · line ".as_bytes())?;
        text.number(u64::from(change.first))?;
        text.literal(" · ".as_bytes())?;
        text.number(u64::from(change.lines))?;
        text.add(b" lines")?;
    }
    Ok(())
}

fn forge_outcome(text: &mut Text, outcome: &skein_forge_client::Outcome) -> Result<(), Problem> {
    match outcome {
        skein_forge_client::Outcome::Made { made, found } => {
            if *found {
                text.add(b"found ")?;
            } else {
                text.add(b"made ")?;
            }
            made_text(text, *made)
        }
        skein_forge_client::Outcome::Failed(failure) => forge_error(text, *failure),
        skein_forge_client::Outcome::Raced { made, why } => {
            made_text(text, *made)?;
            text.add(b" raced: ")?;
            forge_error(text, *why)
        }
        skein_forge_client::Outcome::Queued => text.add(b"queued"),
        skein_forge_client::Outcome::Uncertain => text.add(b"uncertain; connector will find it"),
        skein_forge_client::Outcome::Held => text.add(b"uncertain; task held for a person"),
        skein_forge_client::Outcome::Withdrawn => text.add(b"withdrawn before write"),
    }
}

fn made_text(text: &mut Text, made: skein_forge_client::Made) -> Result<(), Problem> {
    match made {
        skein_forge_client::Made::Created(number)
        | skein_forge_client::Made::Commented(number)
        | skein_forge_client::Made::Reviewed(number) => text.number(number),
        skein_forge_client::Made::Merged(commit)
        | skein_forge_client::Made::Updated(commit)
        | skein_forge_client::Made::Branch(commit) => text.commit(&commit),
        skein_forge_client::Made::Set => text.add(b"state set"),
    }
}

fn authority(text: &mut Text, answer: authority::Answer) -> Result<(), Problem> {
    match answer {
        authority::Answer::Allow => text.add(b"allowed"),
        authority::Answer::Wait => text.add(b"waiting"),
        authority::Answer::Propose => text.add(b"needs proposal"),
        authority::Answer::Refuse => text.add(b"refused"),
    }
}

pub(crate) fn authority_findings(
    text: &mut Text,
    answer: authority::Answer,
    findings: &[authority::Finding],
    tool: &[u8],
    delegation: bool,
) -> Result<(), Problem> {
    use authority::Finding;
    text.add(b"Authority ")?;
    authority(text, answer)?;
    text.add(b": ")?;
    let mut family_seen = false;
    let mut finding_seen = false;
    let mut reference_hint = false;
    let mut change_hint = false;
    for finding in findings {
        if *finding == Finding::Tool && family_seen {
            continue;
        }
        if finding_seen {
            text.add(b"; ")?;
        }
        finding_seen = true;
        if *finding == Finding::Tool {
            family_seen = true;
            text.add(b"tool family")?;
            if let Some(family) = tool_family(tool) {
                text.add(b" ")?;
                text.add(family)?;
            }
        } else {
            finding_text(text, *finding)?;
        }
        if *finding == Finding::Reference && tool == b"message" {
            reference_hint = true;
        }
        if delegation
            && tool != b"delegate"
            && let Finding::Executor { .. } | Finding::Grant { .. } = finding
        {
            change_hint = true;
        }
    }
    if reference_hint {
        text.add(b". Your brief's [Requested by ...] line names your requester; [This task: N] is you. If it says [Requested by person N], they have no task to message: ask with delegate, a person task addressed to person N.")?;
    }
    if change_hint {
        text.add(if tool == b"start" {
            b". To start work, call start."
        } else {
            b". For a change to a repository, call change with what to change."
        })?;
    }
    Ok(())
}

fn tool_family(tool: &[u8]) -> Option<&'static [u8]> {
    Some(match tool {
        b"decided" | b"amend" | b"cancel" | b"release" | b"measure" => b"control",
        b"start" | b"goal" | b"change" | b"delegate" => b"delegate",
        b"message" | b"introduce" => b"message",
        b"decide" | b"withdraw" | b"decide_escalation" => b"decide",
        b"propose" => b"propose",
        b"subscribe" | b"subscribe_forge" | b"unsubscribe" => b"subscribe",
        b"effect_forge" => b"effect",
        b"note" => b"note",
        b"recall" => b"recall",
        b"settings" | b"propose_settings" => b"settings",
        b"see" | b"document" | b"remember" => b"asking",
        name if name.starts_with(b"read_") => b"read",
        _ => return None,
    })
}

fn finding_text(text: &mut Text, finding: authority::Finding) -> Result<(), Problem> {
    use authority::Finding;
    match finding {
        Finding::Oversized => text.add(b"too large"),
        Finding::UnknownProject => text.add(b"unknown project"),
        Finding::UnknownRole => text.add(b"unknown role"),
        Finding::Authority { source, lacks, executor } => authority_lacks(text, source, lacks, executor),
        Finding::Executor { source, executor } => {
            missing_authority_for(text, source, b"executor permission", b"delegation.kinds", executor)
        }
        Finding::Tasks { source } => missing_authority(text, source, b"task allowance", b"delegation.tasks"),
        Finding::Spend { source } => missing_authority(text, source, b"spend allowance", b"budget.spend"),
        Finding::Price { source } => missing_authority(text, source, b"effect price", b"budget.spend"),
        Finding::Arithmetic => text.add(b"arithmetic limit"),
        Finding::RunBudget => text.add(b"run budget"),
        Finding::RunCap => text.add(b"run cap"),
        Finding::Deadline => text.add(b"deadline"),
        Finding::Account => text.add(b"account unavailable"),
        Finding::Writer => text.add(b"writer held"),
        Finding::Tool => text.add(b"tool family"),
        Finding::Grant { source } => missing_authority(text, source, b"resource grant", b"grants"),
        Finding::ResourceUnavailable => text.add(b"resource unavailable"),
        Finding::ResourceAccess => text.add(b"resource write unavailable"),
        Finding::Reference => text.add(b"task reference"),
        Finding::Scope { source } => missing_authority(text, source, b"note scope", b"notes"),
        Finding::Required { .. } => text.add(b"required fact"),
        Finding::Failed { .. } => text.add(b"failed fact"),
        Finding::Unpermitted => text.add(b"request not permitted"),
        Finding::Undecidable => text.add(b"proposal decision not permitted"),
        Finding::PeriodSpend => text.add(b"period spend ceiling"),
        Finding::Unguarded { .. } => text.add(b"required guard unavailable"),
    }
}

fn authority_source(source: authority::Source) -> &'static [u8] {
    use authority::Source;
    match source {
        Source::Task => b"task authority",
        Source::Role => b"project role authority",
        Source::Project => b"project policy.ceiling",
        Source::Deployment => b"rules.ceiling",
    }
}

fn missing_authority(
    text: &mut Text,
    source: authority::Source,
    dimension: &[u8],
    setting: &[u8],
) -> Result<(), Problem> {
    missing_authority_for(text, source, dimension, setting, None)
}

fn missing_authority_for(
    text: &mut Text,
    source: authority::Source,
    dimension: &[u8],
    setting: &[u8],
    executor: Option<tasks::AuthorityExecutor>,
) -> Result<(), Problem> {
    text.add(b"missing ")?;
    text.add(dimension)?;
    if let Some(executor) = executor {
        let (kind, number) = executor.words();
        text.add(b" for ")?;
        text.add(kind)?;
        text.add(b" ")?;
        text.number(u64::from(number))?;
    }
    text.add(b" (")?;
    text.add(authority_source(source))?;
    text.add(b".")?;
    text.add(setting)?;
    text.add(b")")
}

fn authority_lacks(
    text: &mut Text,
    source: authority::Source,
    lacks: authority::Lacks,
    executor: Option<tasks::AuthorityExecutor>,
) -> Result<(), Problem> {
    let mut first = true;
    for (missing, dimension, setting, named) in [
        (lacks.tools, b"tool permission".as_slice(), b"tools".as_slice(), None),
        (lacks.grants, b"resource grant", b"grants", None),
        (lacks.executors, b"executor permission", b"delegation.kinds", executor),
        (lacks.tasks, b"task allowance", b"delegation.tasks", None),
        (lacks.depth, b"descendant depth", b"delegation.depth", None),
        (lacks.spend, b"spend allowance", b"budget.spend", None),
        (lacks.deadline, b"deadline", b"budget.deadline", None),
        (lacks.notes, b"note scope", b"notes", None),
        (lacks.models, b"model permission", b"models", None),
    ] {
        if missing {
            if !first {
                text.add(b", ")?;
            }
            missing_authority_for(text, source, dimension, setting, named)?;
            first = false;
        }
    }
    if first {
        text.add(authority_source(source))?;
        text.add(b" authority ceiling")?;
    }
    Ok(())
}

// These refusals name their tasks, matching jig-protocol-tools' render vocabulary.
fn dependency_problem(text: &mut Text, problem: &tasks::Problem) -> Result<(), Problem> {
    use tasks::Refusal;
    let blocked = problem.blocked_by.as_deref().unwrap_or(&[]);
    if let Refusal::Circle { cut } = problem.why {
        text.add(b"these tasks would wait for one another")?;
        for (index, task) in blocked.iter().enumerate() {
            text.add(if index == 0 { b": T" } else { b", T" })?;
            text.number(*task)?;
        }
        if cut && !blocked.is_empty() {
            text.add(b"; some task lists are incomplete")?;
        }
        return Ok(());
    }
    if let Refusal::DependencyEnded { how } = problem.why {
        let Some(task) = blocked.first() else { return text.add(b"a dependency has ended") };
        if how != tasks::Status::Done {
            text.add(b"dependency ")?;
        }
        text.add(b"T")?;
        text.number(*task)?;
        return text.add(match how {
            tasks::Status::Failed => b" failed",
            tasks::Status::Cancelled => b" was cancelled",
            tasks::Status::Done => b" is done",
        });
    }
    if blocked.is_empty() {
        return text.add(b"kept by its dependencies");
    }
    for (index, task) in blocked.iter().enumerate() {
        text.add(if index == 0 { b"kept until T" } else { b", kept until T" })?;
        text.number(*task)?;
        text.add(b" is done")?;
    }
    Ok(())
}

fn deferral_problem(text: &mut Text, problem: &tasks::Problem, why: tasks::DeferralRefusal) -> Result<(), Problem> {
    use tasks::DeferralRefusal;
    match why {
        DeferralRefusal::NotOpen { question } => deferral_question(text, question, b" is not open"),
        DeferralRefusal::NotHeld { question } => {
            deferral_question(text, question, b" is not held by this task; only its current holder defers it")
        }
        DeferralRefusal::NoBound { question } => {
            deferral_question(text, question, b" has no bound to fall back on; answer it, or ask your requester")
        }
        DeferralRefusal::Words => text.add(b"a deferral's words are 1 to 200 bytes on one line"),
        DeferralRefusal::Answer { question } => {
            text.add(b"until answer ")?;
            text.number(question)?;
            text.add(b": ")?;
            text.number(question)?;
            text.add(b" is no open question of this task's")
        }
        DeferralRefusal::Task { task } => {
            text.add(b"until task ")?;
            text.number(task)?;
            text.add(b": ")?;
            ordinary_task_problem(text, problem)
        }
        DeferralRefusal::TaskNotWork { task } => {
            text.add(b"until task ")?;
            text.number(task)?;
            text.add(b": ")?;
            text.number(task)?;
            text.add(b" is not part of this task's work")
        }
        DeferralRefusal::AtNotAllowed => {
            text.add(b"until at: a deferral waits for an answer or a task's end, never a time")
        }
        DeferralRefusal::AtPast => text.add(b"until at: the time is not after now"),
        DeferralRefusal::AtBound { question, bound } => {
            text.add(b"until at: the time is not before question ")?;
            text.number(question)?;
            text.add(b"'s bound, ")?;
            text.number(bound.as_nanos())
        }
        DeferralRefusal::AtStall { stall } => {
            text.add(b"until at: the time is not before ")?;
            text.add(problem.deferral_subject().expect("stall refusal names its subject"))?;
            text.add(b"'s stall, ")?;
            text.number(stall.as_nanos())
        }
        DeferralRefusal::AtHorizon { horizon } => {
            text.add(b"until at: the time is more than six hours ahead, past ")?;
            text.number(horizon)
        }
        DeferralRefusal::HoldingNotHeld => match problem.deferral_subject() {
            Some(subject) => {
                text.add(subject)?;
                text.add(b" is no holding of this task's")
            }
            None => text.add(b"the holding is not held here"),
        },
        DeferralRefusal::ConditionRoom => ordinary_task_problem(text, problem),
        DeferralRefusal::Circle { question } => {
            text.add(b"deferring question ")?;
            text.number(question)?;
            text.add(b" so would close a circle of deferrals")
        }
    }
}

fn deferral_question(text: &mut Text, question: u64, why: &[u8]) -> Result<(), Problem> {
    text.add(b"question ")?;
    text.number(question)?;
    text.add(why)
}

fn task_problem(text: &mut Text, problem: &tasks::Problem) -> Result<(), Problem> {
    if let Some(why) = problem.deferral_check() {
        return deferral_problem(text, problem, why);
    }
    ordinary_task_problem(text, problem)
}

#[expect(clippy::too_many_lines, reason = "the exhaustive tasks refusal vocabulary stays together")]
fn ordinary_task_problem(text: &mut Text, problem: &tasks::Problem) -> Result<(), Problem> {
    use tasks::Refusal;
    if let Refusal::Unread { .. } = problem.why {
        return text.add(&problem.words());
    }
    if let Refusal::Circle { .. } | Refusal::DependencyEnded { .. } | Refusal::Kept = problem.why {
        return dependency_problem(text, problem);
    }
    if let Some(task) = problem.task {
        text.add(b"task ")?;
        text.number(task)?;
        text.add(b" ")?;
    }
    match problem.why {
        Refusal::Concluded { at } => {
            text.add(b"gathering concluded at ")?;
            text.number(at.as_nanos())
        }
        Refusal::Account { account, why } => {
            text.add(b"account ")?;
            text.number(u64::from(account))?;
            text.add(b": ")?;
            text.add(match why {
                tasks::AccountWhy::Unknown => b"not found",
                tasks::AccountWhy::Provider => b"belongs to another provider",
                tasks::AccountWhy::Uses => b"does not serve the payer",
                tasks::AccountWhy::Limited => b"is limited",
            })
        }

        Refusal::Placed { .. } => text.add(b"held by a placed hold"),
        Refusal::HoldOwner { .. } => text.add(b"only the placed hold's owner may release it"),
        Refusal::HoldRevision { .. } => text.add(b"placed hold revision changed"),
        Refusal::NotStanding => text.add(b"the task does not stand"),
        Refusal::NotRequester { .. } => text.add(&problem.why.words()),
        Refusal::NoTalk => text.add(b"no talk of yours to leave"),
        Refusal::TalkOpen { party } => {
            text.add(b"talk open with party ")?;
            text.number(party)
        }
        Refusal::NotReady => text.add(b"not ready"),
        Refusal::Unknown => text.add(b"unknown"),
        Refusal::Busy => {
            text.add(b"busy")?;
            task_capacity(text, problem)
        }
        Refusal::Duplicate => text.add(b"duplicate"),
        Refusal::Empty => text.add(b"empty batch"),
        Refusal::Batch => text.add(b"batch limit"),
        Refusal::Grace => text.add(b"finish grace"),
        Refusal::Goals => text.add(b"goal limit"),
        Refusal::Live => {
            text.add(b"live task limit: tasks.tasks")?;
            if let Some(tasks::Capacity { cause: tasks::CapacityCause::Tasks { limit }, .. }) = problem.capacity {
                text.add(b" is ")?;
                text.number(u64::from(limit))?;
            }
            text.add(b", a limit in limits; ask temper to raise it")
        }
        Refusal::Project => text.add(b"project"),
        Refusal::Tree => text.add(b"task tree limit"),
        Refusal::Depth => text.add(b"depth limit"),
        Refusal::Delegates => text.add(b"delegate limit"),
        Refusal::Reference => text.add(b"no reference"),
        Refusal::Subscription => text.add(b"subscription"),
        Refusal::Dependencies => {
            if let Some([dependency]) = problem.blocked_by.as_deref() {
                text.add(b"dependency T")?;
                text.number(*dependency)?;
                return text.add(b" is outside your reach");
            }
            text.add(b"dependencies")
        }
        Refusal::Circle { .. } => text.add(b"circle"),
        Refusal::DependencyEnded { .. } => text.add(b"dependency"),
        Refusal::Kept | Refusal::KeptQuestion { .. } => text.add(b"kept"),
        Refusal::QuestionAnswered { question, by } => text.add(&by.answered_words(question)),
        Refusal::PersonAnswers { question } => {
            text.add(b"your person answers question ")?;
            text.number(question)?;
            text.add(b" in their inbox")
        }
        Refusal::Executor => text.add(b"executor"),
        Refusal::Spec => text.add(b"specification"),
        Refusal::Cadence => text.add(b"cadence"),
        Refusal::Contract => {
            text.add(b"result contract (words at most the result bound; a person's or a role's report at least ")?;
            text.number(u64::from(tasks::REPORT_FLOOR))?;
            text.add(b")")
        }
        Refusal::AuthorityShape => text.add(b"authority shape"),
        Refusal::Inputs => text.add(b"historical inputs"),
        Refusal::State => text.add(b"task state"),
        Refusal::Attempt => text.add(b"attempt"),
        Refusal::LiveDelegates => text.add(b"live delegates"),
        Refusal::Restore => text.add(b"restoration"),
        Refusal::Read => text.add(b"read fence"),
        Refusal::Turn => text.add(b"turn order"),
        Refusal::Funding => text.add(b"funding"),
        Refusal::HoldKind => text.add(b"resource hold kind"),
        Refusal::HoldTaken => text.add(b"resource held by"),
        Refusal::ResourceUnavailable => text.add(b"resource unavailable"),
        Refusal::Unreported => {
            text.add(b"unreported: no report came within tasks.hold_wait for a resource held by tasks")?;
            if let Some(members) = &problem.blocked_by {
                for member in members {
                    text.add(b" ")?;
                    text.number(*member)?;
                }
            }
            return text.add(b"; nothing was made; call again");
        }
        Refusal::Holds => text.add(b"resource hold limit"),
        Refusal::Unread { .. } => unreachable!("unread names the original task above"),
        Refusal::Unproposable => text.add(b"no one may accept this proposal"),
        Refusal::PersonRevision { .. } => text.add(b"older person task revision"),
        // As jig-protocol-tools' render names each fault.
        Refusal::Llm { why, .. } => text.add(match why {
            tasks::LlmFault::Unconfigured => b"model not configured",
            tasks::LlmFault::Effort => b"effort not declared",
            tasks::LlmFault::Charter => b"model outside the charter",
            tasks::LlmFault::Authority => b"model outside authority",
            tasks::LlmFault::Procedure => b"no model runs this task",
            tasks::LlmFault::Repeated => b"model repeated",
            tasks::LlmFault::Speed => b"speed is not one the model declares",
        }),
    }?;
    if let Some(blocked_by) = &problem.blocked_by {
        for task in blocked_by {
            text.add(b" ")?;
            text.number(*task)?;
        }
    }
    Ok(())
}

fn subscription_refusal(
    text: &mut Text,
    task: u64,
    topic: &temper_engine_domain_forge::Topic,
    cause: &[u8],
    limit: Option<u32>,
    existing: Option<u64>,
) -> Result<(), Problem> {
    text.add(b"Refused: task ")?;
    text.number(task)?;
    text.add(b" forge subscription ")?;
    subscription_topic(text, topic)?;
    text.add(b": ")?;
    text.add(cause)?;
    if let Some(existing) = existing {
        text.add(b" (existing subscription ")?;
        text.number(existing)?;
        text.add(b")")?;
    }
    if let Some(limit) = limit {
        text.add(b" (limit ")?;
        text.number(u64::from(limit))?;
        text.add(b")")?;
    }
    Ok(())
}

fn subscription_topic(text: &mut Text, topic: &temper_engine_domain_forge::Topic) -> Result<(), Problem> {
    use temper_engine_domain_forge::Topic;
    let repository = match topic {
        Topic::Copy { holder } => {
            text.add(b"copy task ")?;
            return text.number(*holder);
        }
        Topic::Documents { goal } => {
            text.add(b"documents of goal ")?;
            return text.number(*goal);
        }
        Topic::Findings { project } => {
            text.add(b"findings project ")?;
            return text.number(u64::from(*project));
        }
        Topic::Landings { repository, branch } => {
            text.add(b"landings branch ")?;
            text.add(branch)?;
            *repository
        }
        Topic::Ci { repository, head } => {
            text.add(b"ci head ")?;
            text.commit(head)?;
            *repository
        }
        Topic::Pull { repository, number } | Topic::Participation { repository, number } => {
            text.add(match topic {
                Topic::Pull { .. } => b"pull ",
                Topic::Participation { .. } => b"participation ",
                Topic::Landings { .. }
                | Topic::Ci { .. }
                | Topic::Findings { .. }
                | Topic::Copy { .. }
                | Topic::Documents { .. } => {
                    unreachable!("numbered topic")
                }
            })?;
            text.number(*number)?;
            *repository
        }
    };
    text.add(b" repository {forge: ")?;
    text.number(u64::from(repository.forge))?;
    text.add(b", repository: ")?;
    text.number(u64::from(repository.repository))?;
    text.add(b"}")
}

fn task_capacity(text: &mut Text, problem: &tasks::Problem) -> Result<(), Problem> {
    use tasks::CapacityCause;
    let Some(capacity) = problem.capacity else { return Ok(()) };
    match capacity.cause {
        CapacityCause::Inbox { task, messages, bytes } => {
            if problem.task == Some(task) {
                text.add(b": its inbox is full")?;
            } else {
                text.add(b": task ")?;
                text.number(task)?;
                text.add(b"'s inbox is full")?;
            }
            text.add(b" (at most ")?;
            text.number(u64::from(messages))?;
            text.add(b" messages and ")?;
            text.number(u64::from(bytes))?;
            text.add(b" bytes, counting the room it keeps for the answers to its open questions, its delegates' results and a proposal's decision); room returns as those arrive and are read: retry then, or ask fewer at once")
        }
        CapacityCause::Proposals { limit } => {
            text.add(b": it has a proposal pending (at most ")?;
            text.number(u64::from(limit))?;
            text.add(b" at once): wait for its decision")
        }
        CapacityCause::Subscriptions { limit } => {
            text.add(b": it holds its most subscriptions (at most ")?;
            text.number(u64::from(limit))?;
            text.add(b", counting the topics the engine keeps for a goal); unsubscribe one it made to make room")
        }
        CapacityCause::ResourceReports { limit } => {
            text.add(b": the engine keeps reports of at most ")?;
            text.number(u64::from(limit))?;
            text.add(b" resources, those live tasks and waiting batches hold, and this batch's do not fit; call again once tasks have ended")
        }
        CapacityCause::PlacedHolds { .. }
        | CapacityCause::ProjectPlacedHolds { .. }
        | CapacityCause::PartyPlacedHolds { .. }
        | CapacityCause::Exemptions { .. }
        | CapacityCause::Tasks { .. }
        | CapacityCause::CreationFlights { .. }
        | CapacityCause::ProjectTasks { .. }
        | CapacityCause::Tree { .. }
        | CapacityCause::Delegates { .. }
        | CapacityCause::Holdings { .. }
        | CapacityCause::HoldWaiters { .. }
        | CapacityCause::References { .. }
        | CapacityCause::Funders { .. }
        | CapacityCause::Writers { .. } => Ok(()),
    }
}

fn forge_read(
    text: &mut Text,
    read: &Result<api::Answer, api::Error>,
    tool: &[u8],
    _forge: ForgeReadBounds,
) -> Result<bool, Problem> {
    match read {
        Ok(read) => {
            forge_answer(text, read)?;
            Ok(false)
        }
        Err(refusal) => {
            text.add(b"Forge read failed: ")?;
            forge_error(text, *refusal)?;
            if let api::Error::TooLarge(_) = refusal {
                text.add(b". ")?;
                read_on(text, tool)?;
            } else if tool == b"read_forge what=branches" && *refusal == api::Error::Empty {
                text.add(b". ")?;
                branches_empty_recovery(text)?;
            } else if tool == b"read_forge what=branch" && *refusal == api::Error::Missing {
                text.add(b". ")?;
                branch_missing_recovery(text)?;
            }
            Ok(true)
        }
    }
}

fn branches_empty_recovery(text: &mut Text) -> Result<(), Problem> {
    const WORDS: &[u8] = b"read_forge what=branches needs a nonempty prefix, as temper/ for temper's branches. read_forge what=settings names the default branch, and read_forge what=branch reads one branch by its name.";
    text.add(WORDS)
}

fn branch_missing_recovery(text: &mut Text) -> Result<(), Problem> {
    const WORDS: &[u8] = b"The forge has no branch of that name in this repository. read_forge what=settings names its default branch, and read_forge what=branches lists the names under a prefix, as temper/. A goal's own branch is there only where its goal holds one, and a run branch from its first push.";
    text.add(WORDS)
}

fn compare_recovery(text: &mut Text, forge: ForgeReadBounds) -> Result<(), Problem> {
    compare_contents(text, forge)?;
    compare_paged_recovery(text)
}

fn compare_contents(text: &mut Text, forge: ForgeReadBounds) -> Result<(), Problem> {
    text.add(
        b"read_forge what=compare returns a whole comparison, with no pages. Its files and commits each must fit ",
    )?;
    forge_rows(text, forge)?;
    text.add(b"; both whole sides of every changed file must fit ")?;
    forge_answer_bytes(text, forge)?;
    text.add(b".\n")
}

fn forge_rows(text: &mut Text, forge: ForgeReadBounds) -> Result<(), Problem> {
    text.add(b"forge.client.rows (")?;
    text.number(u64::from(forge.rows))?;
    text.add(b")")
}

fn forge_answer_bytes(text: &mut Text, forge: ForgeReadBounds) -> Result<(), Problem> {
    text.add(b"forge.client.answer_bytes (")?;
    text.number(u64::from(forge.answer_bytes))?;
    text.add(b")")
}

fn compare_paged_recovery(text: &mut Text) -> Result<(), Problem> {
    text.add(b"For an existing pull, use read_issues what=pull to get its head, then read_issues what=pull_files with that head and page=1; advance page while more follows. Pull-file sides must fit whole too. Otherwise, or if a pull-file page is too large, use read_forge what=file to list directories at both endpoints, then read selected files at each endpoint within max_bytes.")
}

fn answer_configuration(text: &mut Text) -> Result<(), Problem> {
    text.add(b"To read the whole content, increase the limiting core.call_answer_bytes (including tool name) or agents setting declared.tool_payload (agent.limits.bodies.host_reply_text). Raising core.call_answer_bytes alone cannot overcome a smaller agent allowance.\n")
}

fn forge_error(text: &mut Text, error: api::Error) -> Result<(), Problem> {
    match error {
        api::Error::Unavailable => text.add(b"unavailable"),
        api::Error::Timeout => text.add(b"timed out"),
        api::Error::RateLimited { .. } => text.add(b"rate limited"),
        api::Error::Forbidden => text.add(b"forbidden"),
        api::Error::Missing => text.add(b"missing"),
        api::Error::MissingJob => text.add(b"job missing"),
        api::Error::TooLarge(excess) => {
            text.add(b"too large: past ")?;
            text.add(&temper_engine_domain_forge::bound_words(excess))
        }
        api::Error::Empty => text.add(b"empty"),
        api::Error::Full => text.add(b"full"),
        api::Error::Exists => text.add(b"already exists"),
        api::Error::NothingToMerge => text.add(b"nothing to merge"),
        api::Error::Closed => text.add(b"closed"),
        api::Error::Stale => text.add(b"stale head"),
        api::Error::BaseMoved { .. } => text.add(b"base moved"),
        api::Error::Conflict => text.add(b"conflict"),
        api::Error::Protected => text.add(b"protected"),
        api::Error::Refused => text.add(b"refused"),
        api::Error::InvalidAnswer => text.add(b"invalid provider answer"),
        api::Error::Busy => text.add(b"busy"),
        api::Error::NotInstalled => text.add(b"not installed"),
        api::Error::NotConnected => text.add(b"not connected"),
    }
}

fn forge_answer(text: &mut Text, answer: &api::Answer) -> Result<(), Problem> {
    forge_answer_at(text, answer, (1, 0))
}
fn page_end(text: &mut Text, more: bool, cut: bool, kept: usize, at: (u32, u32)) -> Result<(), Problem> {
    if cut {
        text.add(b"Page cut: read on with page ")?;
        text.number(u64::from(at.0))?;
        text.add(b", skip ")?;
        text.number(u64::from(at.1).saturating_add(skein_lib::len_u64(kept)))?;
        text.add(b".\n")?;
    } else if more {
        text.add(b"More pages available.\n")?;
    }
    Ok(())
}
#[expect(clippy::too_many_lines, reason = "one exhaustive forge answer vocabulary")]
fn forge_answer_at(text: &mut Text, answer: &api::Answer, at: (u32, u32)) -> Result<(), Problem> {
    match answer {
        api::Answer::JobState { .. } => unreachable!("job state is internal to stall diagnostics"),
        api::Answer::Located { repository } => {
            text.add(b"Repository ")?;
            text.number(u64::from(*repository))?;
        }
        api::Answer::Items { items, more, cut, .. } => {
            text.add(b"Items:\n")?;
            for item in items {
                summary(text, item)?;
            }
            if *cut {
                text.add(b"Page cut at forge.client.answer_bytes.\n")?;
            }
            if *more {
                text.add(b"More pages available.\n")?;
            }
        }
        api::Answer::Item { item, comments, more } => {
            summary(text, item)?;
            for comment in comments {
                text.add(b"Comment ")?;
                text.number(comment.id)?;
                text.add(b": ")?;
                text.add(&comment.body)?;
                text.add(b"\n")?;
            }
            if *more {
                text.add(b"More comments available.\n")?;
            }
        }
        api::Answer::Pull(pull) => {
            text.add(b"Pull ")?;
            text.number(pull.number)?;
            text.add(b" head ")?;
            text.add(&pull.head)?;
            text.add(b" commit ")?;
            text.commit(&pull.commit)?;
            text.add(b" base ")?;
            text.add(&pull.base)?;
            text.add(b" state ")?;
            match pull.state {
                api::State::Open => text.add(b"open")?,
                api::State::Closed => text.add(b"closed")?,
            }
            if let Some(merge) = &pull.merged {
                text.add(b" merged commit ")?;
                text.commit(merge)?;
            }
            text.add(b" CI ")?;
            ci(text, pull.ci)?;
        }
        api::Answer::Reviews { reviews, more, cut } => {
            for review in reviews {
                text.add(b"Review ")?;
                text.number(review.id)?;
                text.add(b" by ")?;
                text.number(review.author)?;
                text.add(b": ")?;
                text.add(&review.body)?;
                text.add(b"\n")?;
            }
            page_end(text, *more, *cut, reviews.len(), at)?;
        }
        api::Answer::Statuses { ci: status, statuses, more } => {
            text.add(b"CI ")?;
            ci(text, *status)?;
            text.add(b"\n")?;
            for status in statuses {
                status_text(text, status)?;
            }
            if *more {
                text.add(b"More statuses available.\n")?;
            }
        }
        api::Answer::Remarks { remarks, more, cut } => {
            for remark in remarks {
                text.add(b"Remark on ")?;
                text.add(&remark.path)?;
                text.add(b": ")?;
                text.add(&remark.body)?;
                text.add(b"\n")?;
            }
            page_end(text, *more, *cut, remarks.len(), at)?;
        }
        api::Answer::Commit(commit) | api::Answer::Merged(commit) => text.commit(commit)?,
        api::Answer::Branches(branches) => {
            for branch in branches {
                text.add(branch)?;
                text.add(b"\n")?;
            }
        }
        api::Answer::PullFiles { files, more, cut, .. } => {
            for file in files {
                file_text(text, file)?;
            }
            page_end(text, *more, *cut, files.len(), at)?;
        }
        api::Answer::Compare { before, after, ahead, behind, files, changed, .. } => {
            text.commit(after)?;
            text.add(b" is ")?;
            text.number(*ahead)?;
            text.add(b" commits ahead of ")?;
            text.commit(before)?;
            text.add(b" and ")?;
            text.number(*behind)?;
            text.add(b" behind it.\n")?;
            text.commit(after)?;
            text.add(if *behind == 0 { b" contains " } else { b" lacks " })?;
            text.commit(before)?;
            text.add(b".\nChanged files: ")?;
            text.number(*changed)?;
            text.add(b"\n")?;
            for path in files {
                text.add(path)?;
                text.add(b"\n")?;
            }
            let left = changed.saturating_sub(skein_lib::len_u64(files.len()));
            if left > 0 {
                text.add(b"[")?;
                text.number(left)?;
                text.add(
                    b" not listed: read_issues what=pull_files lists a pull's files; read_forge what=file reads a path at each commit]\n",
                )?;
            }
        }
        api::Answer::Checks(statuses) => {
            for status in statuses {
                status_text(text, status)?;
            }
        }
        api::Answer::Job { attempt, step, log, truncated } => {
            job_text(text, attempt, step.as_ref(), log, *truncated, u32::try_from(HostAnswer::CAPACITY).expect("cap"))?;
        }
        api::Answer::Directory { head, path, entries, truncated } => {
            directory_text(text, head, path, entries, *truncated)?;
        }
        api::Answer::File { head, path, bytes, truncated } => {
            file_heading(text, head, path)?;
            text.add(bytes)?;
            if *truncated {
                text.add(b"\n[file truncated]")?;
            }
        }
        api::Answer::Protection(protection) => match protection {
            Some(rule) => {
                text.add(b"Protected branch ")?;
                text.add(&rule.branch)?;
                text.add(b" approvals ")?;
                text.number(u64::from(rule.approvals))?;
            }
            None => text.add(b"No protection rule")?,
        },
        api::Answer::Settings(settings) => {
            text.add(b"Default branch ")?;
            text.add(&settings.default_branch)?;
            text.add(b"; merge ")?;
            text.add(if settings.merge { b"yes" } else { b"no" })?;
        }
        api::Answer::Collaborators { collaborators, more } => {
            for collaborator in collaborators {
                text.add(b"User ")?;
                text.number(collaborator.user)?;
                text.add(b"\n")?;
            }
            if *more {
                text.add(b"More collaborators available.\n")?;
            }
        }
        api::Answer::Permission(value) => {
            text.add(match value.permission {
                api::Permission::None => b"No permission",
                api::Permission::Read => b"Read",
                api::Permission::Write => b"Write",
                api::Permission::Admin => b"Admin",
            })?;
            text.add(b"; forge user ")?;
            text.number(value.user)?;
            if !value.login.is_empty() {
                text.add(b", login ")?;
                text.add(&value.login)?;
            }
        }
        api::Answer::Created(number) | api::Answer::Commented(number) | api::Answer::Reviewed(number) => {
            text.number(*number)?;
        }
        api::Answer::Branch(branch) => match branch {
            api::BranchCreation::Created => text.add(b"Branch created")?,
            api::BranchCreation::Exists => text.add(b"Branch already exists")?,
        },
        api::Answer::Runs { .. } => return Err(Problem::Unasked("answer of kind Runs")),
        api::Answer::Run(_) => return Err(Problem::Unasked("answer of kind Run")),
        api::Answer::Commits { .. } => return Err(Problem::Unasked("answer of kind Commits")),
        api::Answer::Tree { .. } => return Err(Problem::Unasked("answer of kind Tree")),
        api::Answer::Queued => return Err(Problem::Unasked("answer of kind Queued")),
        api::Answer::Done => text.add(b"Done")?,
    }
    Ok(())
}

fn summary(text: &mut Text, item: &api::Summary) -> Result<(), Problem> {
    text.add(b"#")?;
    text.number(item.number)?;
    text.add(b" ")?;
    text.add(&item.title)?;
    text.add(b"\n")?;
    text.add(&item.body)?;
    text.add(b"\n")
}

fn ci(text: &mut Text, state: api::Ci) -> Result<(), Problem> {
    match state {
        api::Ci::None => text.add(b"none"),
        api::Ci::Pending => text.add(b"pending"),
        api::Ci::Passed => text.add(b"passed"),
        api::Ci::Failed => text.add(b"failed"),
    }
}

fn status_text(text: &mut Text, status: &api::Status) -> Result<(), Problem> {
    text.add(&status.context)?;
    text.add(b": ")?;
    match status.check {
        api::Check::Pending => text.add(b"pending")?,
        api::Check::Passed => text.add(b"passed")?,
        api::Check::Failed => text.add(b"failed")?,
    }
    text.add(b" ")?;
    text.add(&status.description)?;
    text.add(b" ")?;
    text.add(&status.url)?;
    match status.job {
        Some(attempt) => {
            text.add(b"\nread_ci what=job commit ")?;
            text.commit(&attempt.head)?;
            text.add(b" run ")?;
            text.number(attempt.run)?;
            text.add(b" job ")?;
            text.number(attempt.job)?;
            text.add(b" attempt ")?;
            text.number(u64::from(attempt.attempt))?;
        }
        None => text.add(b"\nNo job attempt resolved from this check's link.")?,
    }
    text.add(b"\n")
}

fn file_text(text: &mut Text, file: &api::File) -> Result<(), Problem> {
    text.add(&file.path)?;
    text.add(b"\n")?;
    match &file.before {
        Some(before) => text.add(before)?,
        None => text.add(b"[absent]")?,
    }
    text.add(b"\n->\n")?;
    match &file.after {
        Some(after) => text.add(after)?,
        None => text.add(b"[absent]")?,
    }
    text.add(b"\n")
}

fn moved(text: &mut Text, task: u64, now: &people::Moved) -> Result<(), Problem> {
    use people::Moved;
    text.add(b"Moved: task ")?;
    text.number(task)?;
    let (kind, revision) = match now {
        Moved::PlacedHold { revision } => (b" is held at placed hold revision ".as_slice(), *revision),
        Moved::Spec { revision } => (b" is at spec revision ".as_slice(), *revision),
        Moved::Person { revision } => (b" is at person revision ".as_slice(), *revision),
        Moved::Note { revision } => (b" is at note revision ".as_slice(), u64::from(*revision)),
        Moved::Hold { revision, .. } => (b" is held at hold revision ".as_slice(), *revision),
    };
    text.add(kind)?;
    text.number(revision)?;
    text.add(b" now")?;
    if let Moved::Hold { reason, .. } = now {
        text.add(b", ")?;
        text.add(hold_reason(reason))?;
    }
    Ok(())
}

fn hold_reason(reason: &people::HoldReason) -> &'static [u8] {
    use people::{FailureClass, HoldReason};
    match reason {
        HoldReason::Failures { class } => match class {
            FailureClass::Transient => b"for transient failures",
            FailureClass::Permanent => b"for permanent failures",
            FailureClass::Run => b"for run failures",
            FailureClass::Agent => b"for agent failures",
            FailureClass::Lost => b"for lost runs",
            FailureClass::Invalid => b"for invalid results",
            FailureClass::Infrastructure => b"for infrastructure failures",
        },
        HoldReason::Exceeded(_) => b"for its configured model allowance",
        HoldReason::Circle => b"for a circle of waits",
        HoldReason::Waited => b"because a wait passed its bound",
        HoldReason::Stalled => b"because it stalled",
        HoldReason::Dependency { .. } => b"for its dependency",
        HoldReason::Stopped => b"because it was stopped",
        HoldReason::Placed { .. } => b"because a placed hold holds it",
        HoldReason::Drift => b"for drift",
        HoldReason::Effects => b"for its effects",
        HoldReason::EffectFailed => b"for a failed effect",
        HoldReason::Uncertain { .. } => b"for an uncertain effect",
        HoldReason::Budget => b"for its budget",
        HoldReason::Deadline => b"for its deadline",
        HoldReason::HoldsWaited => b"for waiting on holds",
        HoldReason::ResourceUnavailable => b"for an unavailable resource",
        HoldReason::ResourceAccess => b"for resource access",
        HoldReason::PoolLost { .. } => b"for a lost pool",
        HoldReason::Procedure => b"for its procedure",
    }
}

fn settings_refused(text: &mut Text, why: &people::Refusal) -> Result<(), Problem> {
    text.add(&crate::settings::refusal(why))
}

fn hold_owner(text: &mut Text, task: u64, hold: u64, revision: u64, owner: people::HoldOwner) -> Result<(), Problem> {
    text.add(b"Refused: task ")?;
    text.number(task)?;
    text.add(b" is held by hold ")?;
    text.number(hold)?;
    text.add(b" (revision ")?;
    text.number(revision)?;
    text.add(b"), placed by ")?;
    match owner {
        people::HoldOwner::Party { person } => {
            text.add(b"person ")?;
            text.number(person)?;
            text.add(b"; only they may release it. Propose it: ")?;
        }
        people::HoldOwner::Task { task } => {
            text.add(b"task ")?;
            text.number(task)?;
            text.add(b"; only it or a task above it may release it. Propose it: ")?;
        }
    }
    text.add(b"{\"action\": \"release\", \"task\": ")?;
    text.number(task)?;
    text.add(b", \"hold\": ")?;
    text.number(hold)?;
    text.add(b", \"revision\": ")?;
    text.number(revision)?;
    text.add(b", \"reason\": \"...\"}")
}

fn directory_text(
    text: &mut Text,
    head: &api::Commit,
    path: &[u8],
    entries: &[api::Entry],
    truncated: bool,
) -> Result<(), Problem> {
    text.add(if path.is_empty() { b"." } else { path })?;
    text.add(b" at ")?;
    text.commit(head)?;
    text.add(b" (a directory):\n")?;
    for (index, entry) in entries.iter().enumerate() {
        if index != 0 {
            text.add(b"\n")?;
        }
        text.add(&entry.name)?;
        match entry.kind {
            api::EntryKind::File | api::EntryKind::Link => {}
            api::EntryKind::Directory => text.add(b"/")?,
            api::EntryKind::Submodule => text.add(b" (submodule)")?,
        }
    }
    if truncated {
        if !entries.is_empty() {
            text.add(b"\n")?;
        }
        text.add(b"[directory cut]")?;
    }
    Ok(())
}

fn model_page(page: &model_read::Page, maximum: usize) -> Result<HostAnswer, Problem> {
    let mut measured = Writer::measure(maximum);
    if model_page_words(page, &mut measured).is_err() {
        return Err(Problem::TooLarge);
    }
    let mut out = Writer::new(measured.written());
    model_page_words(page, &mut out).expect("measured model page fits");
    HostAnswer::new(out.finish(), false).ok_or(Problem::Malformed)
}

fn model_page_words(page: &model_read::Page, out: &mut Writer) -> Result<(), skein_lib::Overflow> {
    for row in &page.rows {
        model_read::line(out, &row.model)?;
    }
    if let Some(next) = page.next {
        model_read::continuation(out, next)
    } else if page.rows.is_empty() {
        out.put(b"No model beyond the run's named ones is offered.")
    } else {
        Ok(())
    }
}

fn task_read(
    read: &Result<jig_domain_core::reads::run_task::TaskRead, tasks::Refusal>,
    repair: Option<temper_engine_domain_forge::CopyRepairProgress>,
    maximum: usize,
) -> Result<HostAnswer, Problem> {
    let mut text = Text::new();
    let read = match read {
        Ok(read) => read,
        Err(why) => {
            text.add(b"Task read refused: ")?;
            if *why == tasks::Refusal::Unknown {
                text.add(b"unknown: no such task, no result yet, or no text at that offset. A task has a result only once it has ended, and its requester hears it then as a result message; while it runs, read its specification (leave out field) for its state, holds and questions.")?;
            } else {
                task_problem(&mut text, &tasks::Problem::new(None, *why))?;
            }
            if text.len > maximum {
                return Err(Problem::TooLarge);
            }
            return text.finish(true);
        }
    };
    task_read_metadata(&mut text, read)?;
    if let Some(repair) = repair {
        text.add(b"\nRepair offer ")?;
        text.number(u64::from(repair.offer))?;
        text.add(if repair.applying { b" accepted; applying repair to change " } else { b" applied to change " })?;
        text.number(repair.change)?;
        text.add(b".")?;
    }
    if read.result_pending {
        text.add(b"\nResult: none yet; it comes when the task ends. Its specification follows; continue it with field left out.")?;
    }
    if let Some(code) = read.verdict_code {
        text.add(b"\nVerdict: ")?;
        text.number(u64::from(code))?;
    }
    text.add(match read.words.field {
        jig_domain_core::reads::TaskTextField::Specification => b"\nWords from ",
        jig_domain_core::reads::TaskTextField::Result => b"\nResult from ",
        jig_domain_core::reads::TaskTextField::Instructions => b"\nInstructions from ",
    })?;
    text.number(read.words.from)?;
    text.add(b":\n")?;
    task_read_words(&mut text, &read.words, maximum)?;
    text.finish(false)
}

fn task_read_metadata(text: &mut Text, read: &jig_domain_core::reads::run_task::TaskRead) -> Result<(), Problem> {
    use jig_domain_core::reads::run_task::TaskState;
    text.add(b"Task ")?;
    text.number(read.task)?;
    text.add(b", spec revision ")?;
    text.number(read.spec_revision)?;
    text.add(b"\nState: ")?;
    text.add(match read.state {
        TaskState::Waiting => b"waiting",
        TaskState::Active(_) => b"active",
        TaskState::Closing(_) => b"closing",
        TaskState::Held => b"held",
        TaskState::Ended(tasks::Status::Done) => b"done",
        TaskState::Ended(tasks::Status::Failed) => b"failed",
        TaskState::Ended(tasks::Status::Cancelled) => b"cancelled",
    })?;
    text.add(b"\nDependencies:")?;
    for task in &read.dependencies {
        text.add(b" ")?;
        text.number(*task)?;
    }
    task_read_questions(text, read)?;
    task_read_received(text, read)?;
    if let Some(hold) = &read.hold {
        text.add(b"\nHold revision ")?;
        text.number(hold.revision)?;
        text.add(b": ")?;
        task_hold_reason(text, hold.reason)?;
        if let Some(words) = &hold.words {
            text.add(b"\n")?;
            text.add(words)?;
        }
    }
    Ok(())
}

fn task_hold_reason(text: &mut Text, reason: tasks::Hold) -> Result<(), Problem> {
    use tasks::{Class, Hold};
    let (label, number): (&[u8], Option<u64>) = match reason {
        Hold::Dependency(task) => (b"dependency ", Some(task)),
        Hold::Placed { hold } => (b"placed hold ", Some(hold)),
        Hold::Uncertain { entry } => (b"effect outcome uncertain, entry ", Some(entry)),
        Hold::PoolLost { pool } => (b"pool lost ", Some(pool)),
        Hold::Exceeded(exceeded) => return task_exceeded(text, exceeded),
        Hold::Failures(class) => {
            return text.add(match class {
                Class::Transient => b"retry allowance exhausted: transient failures",
                Class::Permanent => b"retry allowance exhausted: permanent failures",
                Class::Run => b"retry allowance exhausted: run failures",
                Class::Agent => b"retry allowance exhausted: agent failures",
                Class::Lost => b"retry allowance exhausted: lost runs",
                Class::Invalid => b"retry allowance exhausted: invalid results",
                Class::Infrastructure => b"retry allowance exhausted: infrastructure failures",
            });
        }
        Hold::Stalled => (b"executor stalled", None),
        Hold::Stopped => (b"stopped", None),
        Hold::Drift => (b"resource drift", None),
        Hold::ResourceUnavailable => (b"resource unavailable", None),
        Hold::ResourceAccess => (b"resource access", None),
        Hold::Effects => (b"effects", None),
        Hold::EffectFailed => (b"effect failed", None),
        Hold::Budget => (b"budget spent", None),
        Hold::Deadline => (b"deadline", None),
        Hold::HoldsWaited => (b"hold wait exceeded", None),
        Hold::Procedure => (b"procedure held", None),
        Hold::Circle => (b"circle of waits", None),
        Hold::Waited => (b"wait past its bound", None),
    };
    text.add(label)?;
    match number {
        Some(number) => text.number(number),
        None => Ok(()),
    }
}

fn task_exceeded(text: &mut Text, exceeded: tasks::Exceeded) -> Result<(), Problem> {
    use tasks::Bound;
    text.add(b"configured limit exceeded: ")?;
    text.add(match exceeded.bound {
        Bound::Reasoning => b"reasoning bytes ",
        Bound::Metadata => b"metadata bytes ",
        Bound::Items => b"answer items ",
        Bound::Answer => b"answer bytes ",
        Bound::Tools => b"tools ",
        Bound::HistoryItems => b"history items ",
        Bound::History => b"history ",
        Bound::Window => b"window tokens ",
        Bound::Output => b"output tokens ",
    })?;
    text.number(exceeded.value)
}

fn task_read_words(text: &mut Text, words: &jig_domain_core::reads::TaskText, maximum: usize) -> Result<(), Problem> {
    // A continuation contains a newline, label and at most twenty decimal digits.
    const CONTINUATION: usize = 27;
    if words.next.is_none() && text.len.saturating_add(escaped_len(&words.bytes)) <= maximum {
        return text.add(&words.bytes);
    }
    let room =
        maximum.checked_sub(text.len).ok_or(Problem::TooLarge)?.checked_sub(CONTINUATION).ok_or(Problem::TooLarge)?;
    let prefix = fitting_prefix(&words.bytes, room);
    if prefix.is_empty() && !words.bytes.is_empty() {
        return Err(Problem::TooLarge);
    }
    text.add(prefix)?;
    text.add(b"\nnext: ")?;
    text.number(words.from.checked_add(skein_lib::len_u64(prefix.len())).ok_or(Problem::TooLarge)?)
}

fn task_read_questions(text: &mut Text, read: &jig_domain_core::reads::run_task::TaskRead) -> Result<(), Problem> {
    for question in &read.questions {
        text.add(b"\nAnswer target ")?;
        text.number(read.task)?;
        text.add(b", question ")?;
        text.number(question.number)?;
        text.add(b" answerer ")?;
        let (kind, number): (&[u8], u64) = match question.answerer {
            tasks::Party::Task(number) => (b"task ", number),
            tasks::Party::Person(number) => (b"person ", number),
            tasks::Party::Deployment { project } => (b"deployment for project ", u64::from(project)),
        };
        text.add(kind)?;
        text.number(number)?;
        text.add(b", activity ")?;
        text.number(question.line)?;
    }
    Ok(())
}

fn task_read_received(text: &mut Text, read: &jig_domain_core::reads::run_task::TaskRead) -> Result<(), Problem> {
    use jig_domain_core::{AtBound, Bound, WaitObject};
    for wait in &read.received {
        let number = match wait.object {
            WaitObject::Question { number, .. } => number,
            WaitObject::Entry { .. }
            | WaitObject::Task(_)
            | WaitObject::Resource { .. }
            | WaitObject::Run(_)
            | WaitObject::News { .. }
            | WaitObject::Procedure { .. } => return Err(Problem::Range(b"received question object")),
        };
        text.add(b"\nHolds question ")?;
        text.number(number)?;
        text.add(b" from task ")?;
        text.number(wait.task)?;
        text.add(b" since ")?;
        text.add(&wait.since.utc_second())?;
        match wait.bound {
            Bound::At { at, then } => {
                text.add(match then {
                    AtBound::PassUp => b", passes up at ",
                    AtBound::Overdue => b", is overdue at ",
                    AtBound::Hold | AtBound::GiveUp => return Err(Problem::Range(b"received question bound")),
                })?;
                text.add(&at.utc_second())?;
            }
            Bound::None(_) => text.add(b", no bound")?,
        }
        match &wait.deferral {
            Some(deferral) => task_read_deferral(text, deferral)?,
            None => text.add(b"; not deferred")?,
        }
    }
    let more = u64::from(read.received_count).saturating_sub(skein_lib::len_u64(read.received.len()));
    if more != 0 {
        text.add(b"\nHolds ")?;
        text.number(more)?;
        text.add(b" more questions")?;
    }
    Ok(())
}

fn task_read_deferral(text: &mut Text, deferral: &jig_domain_core::WaitDeferral) -> Result<(), Problem> {
    use tasks::DeferUntil;
    text.add(b"; deferred since ")?;
    text.add(&deferral.since.utc_second())?;
    text.add(b" until ")?;
    match deferral.until {
        DeferUntil::Answer { question } => {
            text.add(b"the answer to question ")?;
            text.number(question)?;
        }
        DeferUntil::Task { task } => {
            text.add(b"task ")?;
            text.number(task)?;
            text.add(b" ends")?;
        }
        DeferUntil::At { at } => {
            text.add(b"Unix-epoch ns ")?;
            text.number(at.as_nanos())?;
        }
    }
    text.add(b", because ")?;
    text.literal(&deferral.words)
}

fn refused_problem(text: &mut Text, problem: &tasks::Problem, recover_question: bool) -> Result<(), Problem> {
    text.add(b"Refused: ")?;
    task_problem(text, problem)?;
    if recover_question && problem.deferral.is_none() && problem.why == tasks::Refusal::Reference {
        text.add(b". Use read_task on the target task to find its open question number and authorized answerer; send message with target, form=answer and question set to that number.")?;
    }
    Ok(())
}

fn forge_refused_size(text: &mut Text, excess: api::Excess) -> Result<(), Problem> {
    text.add(b"Forge read failed: ")?;
    forge_error(text, api::Error::TooLarge(excess))?;
    text.add(b".\n")
}

fn read_on(text: &mut Text, tool: &[u8]) -> Result<(), Problem> {
    match tool {
        b"read_forge what=file" => file_recovery(text),
        b"read_issues what=pull_files" => pull_recovery(text),
        b"read_forge what=compare" => compare_paged_recovery(text),
        b"read_forge what=branches" => text.add(b"The names under this prefix pass forge.client.answer_bytes, the one bound a branch list has: name a longer prefix, as temper/goal/ in place of temper/, or read one branch by its name with read_forge what=branch."),
        b"read_issues what=item" => text.add(b"Advance comment to read later comments; read_issues what=items lists item summaries."),
        b"read_issues what=items" | b"read_issues what=reviews" | b"read_ci what=statuses" | b"read_issues what=remarks" | b"read_forge what=collaborators" => {
            text.add(b"Advance page to list the rest; a later page skips this oversized page.")
        }
        b"read_ci what=checks" => text.add(b"Use read_ci what=statuses by page, then read_ci what=job for a failed job."),
        b"read_ci what=job" => text.add(b"Read the same attempt with smaller max_bytes."),
        b"read_issues what=pull" | b"read_issues what=pull_for" => text.add(
            b"Use read_issues what=items for a summary and read_issues what=pull_files by page or read_forge what=file by path at the head or the base.",
        ),
        b"read_forge what=branch" => text.add(b"Use read_forge what=branches with a longer prefix."),
        b"read_forge what=protection" | b"read_forge what=settings" | b"read_forge what=permission" => {
            text.add(b"This object has no pages; read_issues what=items or read_forge what=branch for narrower context.")
        }
        _ => text.add(b"Read a narrower object by page or path with read_forge what=file."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_and_each_card_refusal_are_worded_for_the_chat() {
        use temper_engine_domain_forge::{CardWhy, DecidedFeedback};
        use temper_protocol_reaches::{Ask, Class, Classes, Dial, Kind, judge};
        let reach = judge(
            &Classes::stock(),
            &Ask { kind: Kind::Dependency, paths: &[], under: 0, dial: Dial::AsSet, always: false },
        );
        assert_eq!(reach.class, Class::Ask);
        let render = |feedback| {
            answer_for_decided(
                &CallAnswer::Decided { took: None, reach: Some(reach), feedback: Some(feedback) },
                AskHow::None,
            )
        };
        let card = render(DecidedFeedback::Carded { question: 3, task: 7 });
        assert_eq!(card.text(), b"Ask: dependency asks your person unless their dial is hands-off. Your question waits for your person as task 7; once they answer, answer question 3 with `message`, in the answer form.");
        assert!(!card.error());
        for (why, words) in [
            (CardWhy::NoPerson, "your chat has no person to ask"),
            (CardWhy::Closing, "your chat is closing"),
            (CardWhy::Held, "your chat is held"),
            (CardWhy::NotOpen, "question 3 is no longer open"),
            (CardWhy::NotHeld, "question 3 has passed on from you"),
            (CardWhy::Linked, "you have asked above about question 3 already"),
            (CardWhy::Room, "there is no room for another task beneath your chat"),
        ] {
            let rendered = render(DecidedFeedback::Uncarded { question: 3, why });
            assert_eq!(
                rendered.text(),
                bytes::concat(&[
                    b"Ask: dependency asks your person unless their dial is hands-off. No card was made: ",
                    words.as_bytes(),
                    b"; answer question 3 yourself, or ask your person here.",
                ])
                .as_ref()
            );
            assert!(!rendered.error());
        }
    }

    #[test]
    fn a_chats_judgement_of_a_work_question_is_worded_whole_when_it_answers_or_is_refused() {
        use temper_engine_domain_forge::DecidedFeedback;
        for (feedback, words, error) in [
            (DecidedFeedback::NotCopy, "answers: only a chat answers its work's questions", true),
            (DecidedFeedback::NotOpen(3), "answers: question 3 is not open in your inbox", true),
            (DecidedFeedback::NotWork(3), "answers: question 3 is not from your work", true),
            (DecidedFeedback::AlreadyJudged(3), "answers: question 3 was judged by your call already", true),
            (
                DecidedFeedback::Answered { asker: 21, question: 3 },
                "Decided: your answer Small went to task 21's question 3.",
                false,
            ),
            (DecidedFeedback::Meanwhile(3), "Decided, but question 3 was answered meanwhile.", false),
            (DecidedFeedback::NotSent(3), "Decided, but question 3 could not be answered.", true),
        ] {
            let rendered = answer_for_decided(
                &CallAnswer::Decided { took: Some(b"Small".as_slice().into()), reach: None, feedback: Some(feedback) },
                AskHow::None,
            );
            assert_eq!(rendered.text(), words.as_bytes());
            assert_eq!(rendered.error(), error, "{words}");
        }
    }

    #[test]
    fn the_live_task_refusal_names_its_setting_and_figure() {
        use tasks::{Capacity, CapacityAction, CapacityCause, Party, Refusal};
        let problem = tasks::Problem::capacity(
            None,
            Refusal::Live,
            Capacity {
                project: Some(1),
                by: Party::Task(7),
                action: CapacityAction::Batch { first: Some(8), members: 1 },
                cause: CapacityCause::Tasks { limit: 768 },
            },
        );
        let rendered = answer(&CallAnswer::DelegationRefused(problem));
        assert_eq!(
            rendered.text(),
            b"Refused: live task limit: tasks.tasks is 768, a limit in limits; ask temper to raise it"
        );
        assert!(rendered.error());
    }

    #[test]
    fn an_unreported_batch_names_every_missing_member_and_the_retry() {
        let problem = tasks::Problem::naming(Some(9871), tasks::Refusal::Unreported, &[9871, 9873]);
        let rendered = answer(&CallAnswer::DelegationRefused(problem));
        assert_eq!(rendered.text(), b"Refused: task 9871 unreported: no report came within tasks.hold_wait for a resource held by tasks 9871 9873; nothing was made; call again");
        assert!(rendered.error());
    }

    #[test]
    fn a_batch_past_the_report_table_names_its_bound_and_the_retry() {
        use tasks::{Capacity, CapacityAction, CapacityCause, Party, Refusal};
        let problem = tasks::Problem::capacity(
            None,
            Refusal::Busy,
            Capacity {
                project: Some(1),
                by: Party::Task(7),
                action: CapacityAction::Batch { first: Some(8), members: 4 },
                cause: CapacityCause::ResourceReports { limit: 256 },
            },
        );
        let rendered = answer(&CallAnswer::DelegationRefused(problem));
        assert_eq!(rendered.text(), b"Refused: busy: the engine keeps reports of at most 256 resources, those live tasks and waiting batches hold, and this batch's do not fit; call again once tasks have ended");
        assert!(rendered.error());
    }

    #[test]
    fn note_answers_give_the_first_writes_line_count() {
        for (lines, expected) in
            [(0, "Note 12 revision 1 written · 0 lines"), (64, "Note 12 revision 1 written · 64 lines")]
        {
            let rendered = answer(&CallAnswer::NoteWritten {
                name: 12,
                revision: 1,
                lines,
                added: lines,
                removed: 0,
                first: 1,
                recorded: Box::new([]),
                unknown: Box::new([]),
            });
            assert_eq!(rendered.text(), expected.as_bytes());
            assert!(!rendered.error());
        }
    }

    #[test]
    fn note_answers_give_later_writes_changes_and_first_line() {
        for (added, removed, first, expected) in [
            (18, 6, 31, "Note 12 revision 3 written · +18 −6 · line 31 · 64 lines"),
            (0, 0, 1, "Note 12 revision 3 written · +0 −0 · line 1 · 64 lines"),
        ] {
            let rendered = answer(&CallAnswer::NoteWritten {
                name: 12,
                revision: 3,
                lines: 64,
                added,
                removed,
                first,
                recorded: Box::new([]),
                unknown: Box::new([]),
            });
            assert_eq!(rendered.text(), expected.as_bytes());
            assert!(!rendered.error());
        }
    }
    #[test]
    fn note_refusals_say_what_to_do_next() {
        for (why, expected) in [
            (
                notes::Refusal::Headline,
                "Note refused: write the note again; for your own Now only, give headline as one line of at most 80 characters, with at least one non-space character; omit headline for other notes",
            ),
            (notes::Refusal::Moved { revision: 7 }, "Note refused: revision moved, now 7"),
            (notes::Refusal::PastEnd { lines: 64 }, "Note refused: range past the end, 64 lines"),
            (
                notes::Refusal::PastBound { bytes: 70000, bound: 65536 },
                "Note refused: body past its bound, 70000 bytes of 65536",
            ),
        ] {
            let rendered = answer(&CallAnswer::NoteRefused(why));
            assert_eq!(rendered.text(), expected.as_bytes());
            assert!(rendered.error());
        }
    }
}
