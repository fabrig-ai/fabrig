//! A change section reads immutable commits instead of a pull request
//! (temper/docs/design/domain/forge/change/direct.md, 5).
use super::{
    AFTER, BEFORE, BriefFetch, BriefStage, BriefWords, FILE, PullMode, Subject, advance, append, bounds, brief_part,
    decimal, file_words, gate_remarks, moved, moved_transient, own_writer, refused, room, unnamed, unread_section,
    wake_change,
};
use crate::tree_reads::Pair;
use crate::{BriefCommit, BriefRead, ChangeRow, Domain, Request, brief_words, commit_text};
use alloc::boxed::Box;
use skein_forge::api::{Answer, Commit, Error, File, Read};
use skein_lib::{Queue, Time, Token};
use temper_engine_domain_forge_change::{Repair, State};

#[derive(Clone, Copy, Hash, Debug)]
enum Base {
    Branch,
    Tip(Commit),
    Pinned(Commit),
}

#[derive(Hash, Debug)]
enum Side {
    Absent,
    Whole(Box<[u8]>),
    Cut,
}

#[derive(Hash, Debug)]
pub(super) struct Diff {
    branch: Box<[u8]>,
    base: Base,
    earlier: Option<Commit>,
    path: u32,
    before: Side,
    max_file_bytes: u32,
}

impl Domain {
    /// A prefix's own round decides which kind of brief the gate reads. The
    /// member's original pull, if any, is not that round's pull.
    #[must_use]
    pub fn brief_change_head(&self, row: &ChangeRow) -> Option<Commit> {
        if let State::Judging { target, .. } = &row.change.state {
            self.round_without_pull(target)?;
            return Some(target.prefix);
        }
        // A producer can have a branch head before its change opens a pull.
        if row.direct { row.change.last_head } else { None }
    }

    fn round_without_pull(&self, target: &temper_engine_domain_forge_change::Judgement) -> Option<&crate::LandingRow> {
        let row = self.landing(target.landing)?;
        if row.landing.preparation == target.round && row.landing.round.pull.is_none() { Some(row) } else { None }
    }
}

pub(crate) fn prefix_base(domain: &Domain, row: &ChangeRow, head: Commit) -> Option<Commit> {
    let State::Judging { target, .. } = &row.change.state else { return None };
    if head != target.prefix {
        return None;
    }
    for member in &domain.round_without_pull(target)?.landing.members {
        if member.change == row.task && member.candidate == Some(head) && member.branch == target.branch {
            return member.base;
        }
    }
    None
}

fn target(domain: &Domain, row: &ChangeRow, head: Commit, base: Option<BriefCommit>) -> Option<(Box<[u8]>, Base)> {
    if let State::Judging { target, .. } = &row.change.state {
        let tip = prefix_base(domain, row, head)?;
        if let Some(base) = base
            && base.0 != tip
        {
            return None;
        }
        return Some((target.branch.clone(), Base::Pinned(tip)));
    }
    let base = match (base, &row.change.state) {
        (Some(base), _) => Base::Pinned(base.0),
        (None, State::Resolving { base, .. }) => Base::Tip(*base),
        (None, _) => Base::Branch,
    };
    Some((row.branch.clone(), base))
}

#[expect(
    clippy::too_many_arguments,
    reason = "the change section carries the connector's part, section and file bounds"
)]
pub(super) fn gather(
    domain: &mut Domain,
    owner: Token,
    task: u64,
    head: BriefCommit,
    base: Option<BriefCommit>,
    parts: u32,
    bytes: u32,
    max_file_bytes: u32,
    out: &mut Queue<Request>,
) -> Option<BriefRead> {
    let subject = Subject::Change(task);
    let Some(row) = subject.row(domain) else { return Some(BriefRead::Failed(unnamed())) };
    let mode = super::pull_mode(&row.change.state, &row.change.clean);
    let current = domain.brief_change_head(row);
    if current != Some(head.0) {
        return Some(head_moved(domain, owner, subject, head.0, current, mode, out));
    }
    if parts == 0 || max_file_bytes == 0 {
        return Some(BriefRead::Failed(bounds()));
    }
    if domain.brief_fetches.len() == domain.brief_fetches.capacity() {
        return Some(BriefRead::Failed(room()));
    }
    let Some((branch, base)) = target(domain, row, head.0, base) else { return Some(unnamed_read()) };
    let repository = row.repository;
    let read = Read::Branch { branch: branch.clone() };
    let call = Token::new(owner.raw() | (1_u64 << 61_u32) | (1_u64 << 59_u32));
    let fetch = BriefFetch {
        owner,
        task: None,
        identity: 0,
        subject,
        head,
        repository,
        parts,
        bytes,
        stage: BriefStage::ChangeHead,
        read: read.clone(),
        refused: false,
        deadline: None,
        cutoff: None,
        waiting_on: false,
        files_read: 0,
        file_count: None,
        mode,
        base: None,
        pull_base: None,
        comparison: None,
        changed: Box::new([]),
        file_page: 1,
        file_skip: 0,
        request: None,
        review_ids: Box::new([]),
        next_review: 0,
        checks: Box::new([]),
        next_check: 0,
        max_job_bytes: 0,
        words: BriefWords::with_capacity(bytes, false),
        ci: None,
        direct: Some(Box::new(Diff { branch, base, earlier: None, path: 0, before: Side::Absent, max_file_bytes })),
    };
    domain.brief_fetches.insert(call, fetch).expect("brief read room checked");
    out.push(Request::BriefClient { event: skein_forge_client::Event::Read { owner: call, repository, read } });
    None
}

#[expect(clippy::too_many_arguments, reason = "the bounded fetch and its one reply share the connector's read context")]
pub(super) fn answered(
    domain: &mut Domain,
    owner: Token,
    mut fetch: BriefFetch,
    mut diff: Box<Diff>,
    result: Result<Answer, Error>,
    rows: u32,
    now: Time,
    out: &mut Queue<Request>,
) {
    let read = match take_answer(domain, &mut fetch, &mut diff, result, rows, out) {
        Ok(read) => read,
        Err(read) => {
            crate::held::ready(domain, fetch.owner, read, out);
            return;
        }
    };
    fetch.direct = Some(diff);
    advance(domain, owner, fetch, read, now, out);
}

fn take_answer(
    domain: &mut Domain,
    fetch: &mut BriefFetch,
    diff: &mut Diff,
    result: Result<Answer, Error>,
    rows: u32,
    out: &mut Queue<Request>,
) -> Result<Option<Read>, BriefRead> {
    match (fetch.stage, result) {
        (BriefStage::ChangeHead, Ok(Answer::Commit(head))) => {
            if head != fetch.head.0 {
                if !own_writer(domain, fetch, Some(&diff.branch)) {
                    return Err(head_moved(
                        domain,
                        fetch.owner,
                        fetch.subject,
                        fetch.head.0,
                        Some(head),
                        fetch.mode,
                        out,
                    ));
                }
                diff.earlier = Some(fetch.head.0);
                fetch.head = BriefCommit(head);
            }
            match diff.base {
                Base::Branch => {
                    let Some(row) = fetch.subject.row(domain) else { return Err(unnamed_read()) };
                    fetch.stage = BriefStage::ChangeBase;
                    Ok(Some(Read::Branch { branch: row.base.clone() }))
                }
                Base::Tip(tip) => Ok(Some(find_base(fetch, tip))),
                Base::Pinned(base) => {
                    identity(domain, fetch, diff, base)?;
                    Ok(Some(compare(fetch, base)))
                }
            }
        }
        (BriefStage::ChangeBase, Ok(Answer::Commit(base))) => Ok(Some(find_base(fetch, base))),
        (
            BriefStage::ChangeMergeBase | BriefStage::ChangeCompare,
            Ok(answer @ Answer::Compare { before, after, .. }),
        ) if fetch.comparison == Some((before, after)) => {
            if fetch.stage == BriefStage::ChangeMergeBase {
                let pair = Pair { repository: fetch.repository, before, after }.with_merge_base(
                    fetch.subject.checks(domain),
                    Some(&answer),
                    None,
                );
                identity(domain, fetch, diff, pair.before)?;
                if pair.before != before {
                    return Ok(Some(compare(fetch, pair.before)));
                }
            }
            let Answer::Compare { files, changed, .. } = answer else { unreachable!("pinned comparison") };
            fetch.file_count = Some(changed);
            fetch.changed = files;
            Ok(next_file(fetch, diff, rows))
        }
        (BriefStage::ChangeCompare | BriefStage::ChangeMergeBase, Err(Error::TooLarge(excess))) => {
            if fetch.stage == BriefStage::ChangeMergeBase {
                let (before, after) = fetch.comparison.expect("the merge base compares both tips");
                let pair = Pair { repository: fetch.repository, before, after }.with_merge_base(
                    fetch.subject.checks(domain),
                    None,
                    None,
                );
                identity(domain, fetch, diff, pair.before)?;
                if pair.before != before {
                    return Ok(Some(compare(fetch, pair.before)));
                }
            }
            let error = Error::TooLarge(excess);
            refused(fetch.owner, fetch.stage, brief_words::reason_of(&Err(error)), None, Some(error), out);
            finish_files(fetch, true, rows);
            append(&mut fetch.words, b"[comparison omitted: past ");
            append(&mut fetch.words, &crate::bound_words(excess));
            append(&mut fetch.words, b"]\n");
            Ok(None)
        }
        (BriefStage::ChangeBefore | BriefStage::ChangeAfter, mut result) => {
            if let Some(side) = file_side(&fetch.read, &mut result) {
                Ok(take_side(fetch, diff, side, rows))
            } else {
                unread(domain, fetch, &result, out)
            }
        }
        (
            BriefStage::ChangeHead | BriefStage::ChangeBase | BriefStage::ChangeMergeBase | BriefStage::ChangeCompare,
            result,
        ) => unread(domain, fetch, &result, out),
        (
            BriefStage::Item
            | BriefStage::Pull
            | BriefStage::Files
            | BriefStage::Compare
            | BriefStage::Reviews
            | BriefStage::Remarks
            | BriefStage::Checks
            | BriefStage::Run
            | BriefStage::Job,
            _,
        ) => unreachable!("direct diff read"),
    }
}

fn unnamed_read() -> BriefRead {
    BriefRead::Failed(unnamed())
}

fn head_moved(
    domain: &mut Domain,
    owner: Token,
    subject: Subject,
    pinned: Commit,
    head: Option<Commit>,
    mode: PullMode,
    out: &mut Queue<Request>,
) -> BriefRead {
    let heads = match head {
        Some(head) => Some((pinned, head)),
        None => None,
    };
    refused(owner, BriefStage::ChangeHead, "the change's head moved", heads, None, out);
    wake_change(domain, subject);
    BriefRead::Failed(match mode {
        PullMode::Conflict(_) => moved_transient(),
        PullMode::Review | PullMode::Other | PullMode::Semantic(_) => moved(),
    })
}

fn unread(
    domain: &mut Domain,
    fetch: &mut BriefFetch,
    result: &Result<Answer, Error>,
    out: &mut Queue<Request>,
) -> Result<Option<Read>, BriefRead> {
    let error = match result {
        Ok(_) => None,
        Err(error) => Some(*error),
    };
    refused(fetch.owner, fetch.stage, brief_words::reason_of(result), None, error, out);
    match unread_section(domain, fetch.owner, fetch.stage, brief_words::unread_of(result), &mut fetch.words) {
        Some(read) => Err(read),
        None => Ok(None),
    }
}

fn find_base(fetch: &mut BriefFetch, tip: Commit) -> Read {
    let read = compare(fetch, tip);
    fetch.stage = BriefStage::ChangeMergeBase;
    read
}

fn compare(fetch: &mut BriefFetch, before: Commit) -> Read {
    let after = fetch.head.0;
    fetch.comparison = Some((before, after));
    fetch.stage = BriefStage::ChangeCompare;
    Read::Compare { before, after }
}

const DIFF: &[u8] = b"Files and diff:\n";
const OMITTED: &[u8] = b"[more files omitted]\n";
const AGAINST: &[u8] = b"Against base:\n";
const TAIL_ROOM: usize = OMITTED.len().saturating_add(AGAINST.len());
const DIFF_ROOM: usize = 256;

fn identity(domain: &Domain, fetch: &mut BriefFetch, diff: &Diff, base: Commit) -> Result<(), BriefRead> {
    let Some(row) = fetch.subject.row(domain) else { return Err(unnamed_read()) };
    fetch.base = Some(base);
    for part in [
        b"Branch: ".as_slice(),
        &diff.branch,
        b"\nBase: ",
        &commit_text(&base),
        b"\nHead: ",
        &commit_text(&fetch.head.0),
        b"\nTitle: ",
        &row.title,
        b"\n",
    ] {
        append(&mut fetch.words, part);
    }
    if fetch.words.left > 0 {
        return Err(unnamed_read());
    }
    if let Some(pinned) = diff.earlier {
        append(&mut fetch.words, b"[an earlier attempt of this task pushed past its recorded head ");
        append(&mut fetch.words, &commit_text(&pinned));
        append(&mut fetch.words, b"; this section reads at the head above]\n");
    }
    let report = b"Report:\n";
    let available = skein_lib::usize_of(fetch.words.bytes.room());
    let Some(room) =
        available.checked_sub(report.len().saturating_add(1).saturating_add(DIFF.len()).saturating_add(TAIL_ROOM))
    else {
        return Err(unnamed_read());
    };
    // Leave room for evidence even when the producer wrote a long report.
    let marker = b"\n[report cut]";
    let report_room = room.saturating_sub(DIFF_ROOM).max(marker.len().min(room));
    let kept = crate::text::fit(&row.report, report_room, marker);
    append(&mut fetch.words, report);
    append(&mut fetch.words, &kept);
    append(&mut fetch.words, b"\n");
    append(&mut fetch.words, DIFF);
    Ok(())
}

fn file_side(read: &Read, answer: &mut Result<Answer, Error>) -> Option<Side> {
    let Read::File { head, path, max_bytes } = read else { unreachable!("one pinned file side") };
    match answer {
        Ok(Answer::File { head: read_head, path: read_path, bytes, truncated })
            if read_head == head && read_path == path && skein_lib::len_u64(bytes.len()) <= u64::from(*max_bytes) =>
        {
            Some(if *truncated { Side::Cut } else { Side::Whole(core::mem::replace(bytes, Box::new([]))) })
        }
        Ok(Answer::Directory { head: read_head, path: read_path, .. }) if read_head == head && read_path == path => {
            Some(Side::Absent)
        }
        Err(Error::Missing) => Some(Side::Absent),
        Ok(_) | Err(_) => None,
    }
}

const FILE_CUT: &[u8] =
    b"\n[not carried, past the brief's room; read_forge what=file reads this path at the base or the head]\n";

fn file_room(words: &BriefWords, path: &[u8]) -> Option<usize> {
    let room = skein_lib::usize_of(words.bytes.room()).checked_sub(TAIL_ROOM)?;
    room.checked_sub(
        FILE.len()
            .saturating_add(path.len())
            .saturating_add(BEFORE.len())
            .saturating_add(AFTER.len())
            .saturating_add(1),
    )
}

fn file_read(path: &[u8], head: Commit, room: usize, diff: &Diff) -> Read {
    let max_bytes = u32::try_from(room).unwrap_or(u32::MAX).min(diff.max_file_bytes).max(1);
    Read::File { head, path: path.into(), max_bytes }
}

fn next_file(fetch: &mut BriefFetch, diff: &Diff, rows: u32) -> Option<Read> {
    if let Some(path) = fetch.changed.get(skein_lib::usize_of(diff.path))
        && let Some(room) = file_room(&fetch.words, path)
        && room > 0
    {
        fetch.stage = BriefStage::ChangeBefore;
        return Some(file_read(path, fetch.base.expect("file comparison has a base"), room, diff));
    }
    let omitted = fetch.files_read < fetch.file_count.unwrap_or(0);
    finish_files(fetch, omitted, rows);
    None
}

impl Side {
    fn cut(&self) -> bool {
        match self {
            Self::Cut => true,
            Self::Absent | Self::Whole(_) => false,
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::Whole(bytes) => bytes.len(),
            Self::Absent | Self::Cut => 0,
        }
    }

    fn whole(self) -> Option<Box<[u8]>> {
        match self {
            Self::Whole(bytes) => Some(bytes),
            Self::Absent => None,
            Self::Cut => unreachable!("a truncated side is not a blob"),
        }
    }
}

fn take_side(fetch: &mut BriefFetch, diff: &mut Diff, side: Side, rows: u32) -> Option<Read> {
    let path = fetch.changed.get(skein_lib::usize_of(diff.path)).expect("the path's read is in flight");
    let room = file_room(&fetch.words, path).expect("file reads reserve their headers");
    if fetch.stage == BriefStage::ChangeBefore {
        let room = room.saturating_sub(side.len());
        diff.before = side;
        fetch.stage = BriefStage::ChangeAfter;
        return Some(file_read(path, fetch.head.0, room, diff));
    }
    let before = core::mem::replace(&mut diff.before, Side::Absent);
    let text_room = skein_lib::usize_of(fetch.words.bytes.room()).saturating_sub(TAIL_ROOM);
    if before.cut() || side.cut() || before.len().saturating_add(side.len()) > room {
        file_cut(&mut fetch.words, path, text_room);
    } else {
        let file = File { path: path.clone(), before: before.whole(), after: side.whole() };
        let mut words = BriefWords::with_capacity(u32::try_from(text_room).expect("section room fits"), false);
        if super::name_if_not_text(&mut words, fetch.head.0, &file) {
            if words.left == 0 {
                append(&mut fetch.words, words.bytes.as_slice());
            } else {
                file_cut(&mut fetch.words, path, text_room);
            }
        } else {
            file_words(&mut fetch.words, &file);
        }
    }
    diff.path = diff.path.checked_add(1).expect("paths bounded by comparison rows");
    fetch.files_read = fetch.files_read.saturating_add(1);
    next_file(fetch, diff, rows)
}

fn file_cut(words: &mut BriefWords, path: &[u8], room: usize) {
    if FILE.len().saturating_add(path.len()).saturating_add(FILE_CUT.len()) <= room {
        append(words, FILE);
        append(words, path);
        append(words, FILE_CUT);
    } else {
        append(words, FILE);
        append(words, path);
        append(words, b"\n[not carried]\n");
    }
}

fn finish_files(fetch: &mut BriefFetch, omitted: bool, rows: u32) {
    if omitted {
        append(&mut fetch.words, OMITTED);
    }
    append(&mut fetch.words, AGAINST);
    for path in &fetch.changed {
        append(&mut fetch.words, path);
        append(&mut fetch.words, b"\n");
    }
    let left = fetch.file_count.unwrap_or(0).saturating_sub(skein_lib::len_u64(fetch.changed.len()));
    if left > 0 {
        append(&mut fetch.words, b"[");
        append(&mut fetch.words, &decimal(left));
        append(&mut fetch.words, b" more files not listed: past forge.client.rows (");
        append(&mut fetch.words, &decimal(u64::from(rows)));
        append(&mut fetch.words, b"); read the comparison in your checkout]\n");
    }
}

pub(super) fn cut(fetch: &mut BriefFetch) {
    match fetch.stage {
        BriefStage::ChangeCompare => {
            append(&mut fetch.words, b"[comparison cut at the brief's deadline: not read; read it in your checkout]\n");
        }
        BriefStage::ChangeBefore | BriefStage::ChangeAfter => {
            append(&mut fetch.words, b"[files cut at the brief's deadline: ");
            append(&mut fetch.words, &decimal(fetch.files_read));
            if let Some(count) = fetch.file_count {
                append(&mut fetch.words, b" of ");
                append(&mut fetch.words, &decimal(count));
            }
            append(&mut fetch.words, b" files read; read_forge what=file reads a path at the base or the head]\n");
        }
        BriefStage::Item
        | BriefStage::Pull
        | BriefStage::Files
        | BriefStage::Compare
        | BriefStage::Reviews
        | BriefStage::Remarks
        | BriefStage::Checks
        | BriefStage::Run
        | BriefStage::Job
        | BriefStage::ChangeHead
        | BriefStage::ChangeBase
        | BriefStage::ChangeMergeBase => unreachable!("direct diff is past its identity"),
    }
}

pub(super) fn reviews(
    domain: &mut Domain,
    owner: Token,
    task: u64,
    head: BriefCommit,
    parts: u32,
    bytes: u32,
    out: &mut Queue<Request>,
) -> BriefRead {
    let subject = Subject::Change(task);
    let Some(row) = subject.row(domain) else { return unnamed_read() };
    let current = domain.brief_change_head(row);
    if current != Some(head.0) {
        return head_moved(domain, owner, subject, head.0, current, PullMode::Other, out);
    }
    let mut words = BriefWords::with_capacity(bytes, false);
    gate_remarks(domain, row, head, &mut words);
    if words.bytes.is_empty() {
        append(&mut words, b"[the gate gave no remarks]\n");
    }
    brief_part(&words, parts, bytes)
}

pub(super) fn landing_failure(
    domain: &mut Domain,
    owner: Token,
    task: u64,
    head: BriefCommit,
    parts: u32,
    bytes: u32,
    out: &mut Queue<Request>,
) -> BriefRead {
    let subject = Subject::Change(task);
    let Some(row) = subject.row(domain) else { return unnamed_read() };
    let current = domain.brief_change_head(row);
    if current != Some(head.0) {
        return head_moved(domain, owner, subject, head.0, current, PullMode::Other, out);
    }
    let State::Repairing { why: why @ (Repair::LandingAt { .. } | Repair::Landing { .. }), .. } = &row.change.state
    else {
        return unnamed_read();
    };
    let words = domain.landing_repair_ci(task, why);
    super::landing_failure(domain, owner, words, parts, bytes, out)
}
