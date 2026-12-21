//! Drive issue, pull and status calls through the neutral face.

use skein_forge::api::{
    Answer, Check, Ci, Commit, Error, Excess, Kind, MergeHow, Op, Provenance, Pull, Read, Size, State, Status,
    UpdateStyle, Verdict, Write,
};
use skein_lib::Time;
use skein_lib::bytes::copy_of;

use super::neutral::{ADDRESS, FACE};
use super::{CI, ENGINE, FIRST, Harness, MAIN, MAINTAINER, PERSON, calm, setup};
use crate::api as raw;
use crate::neutral::Face;
use crate::{Config, commit_bytes};

const WORK: &[u8] = b"work";
const KEY: &[u8] = b"\x00\xff";
const FIRST_PAGE: u32 = 1;
const SECOND_PAGE: u32 = 2;
const FIRST_ITEM: u64 = 1;
const SECOND_ITEM: u64 = 2;
const THIRD_ITEM: u64 = 3;
const FOURTH_ITEM: u64 = 4;
const FIRST_COMMENT: u64 = 1;
const SECOND_COMMENT: u64 = 2;
const NO_COMMENTS_READ: u64 = 0;
const ONE_ROW: Face = Face { bounds: crate::neutral::Bounds { rows: 1, ..FACE.bounds }, ..FACE };
const TWO_ROWS: Face = Face { bounds: crate::neutral::Bounds { rows: 2, ..FACE.bounds }, ..FACE };

fn quiet_forge() -> Harness {
    let mut repository = setup();
    repository.checks.contexts = Box::new([]);
    Harness::with(calm(), repository)
}

fn call(h: &mut Harness, face: &Face, user: u64, op: Op) -> Result<Answer, Error> {
    let answered = h.domain.tally().answered;
    let result = h.call_neutral(face, ADDRESS, user, op);
    assert_eq!(h.domain.tally().answered, answered.saturating_add(1), "one shared terminal");
    result
}

fn read(h: &mut Harness, face: &Face, read: Read) -> Result<Answer, Error> {
    call(h, face, PERSON, Op::Read(read))
}

fn write(h: &mut Harness, user: u64, write: Write) -> Result<Answer, Error> {
    call(h, &FACE, user, Op::Write(write))
}

fn issue_op(title: &[u8], body: &[u8]) -> Write {
    Write::CreateIssue { key: copy_of(KEY), title: copy_of(title), body: copy_of(body) }
}

fn issue(h: &mut Harness, title: &[u8]) -> u64 {
    let Answer::Created(number) = write(h, PERSON, issue_op(title, b"")).unwrap() else { panic!("a created issue") };
    number
}

fn post(h: &mut Harness, number: u64, body: &[u8]) -> Result<Answer, Error> {
    write(h, ENGINE, Write::Post { number, key: copy_of(KEY), body: copy_of(body) })
}

fn thread(h: &mut Harness, face: &Face, number: u64, after: u64, since: Time) -> Answer {
    read(h, face, Read::Item { number, after, since }).unwrap()
}

fn edit_body(h: &mut Harness, number: u64, body: &[u8]) {
    write(h, PERSON, Write::Edit { number, title: None, body: Some(copy_of(body)) }).unwrap();
}

fn open(h: &mut Harness) -> u64 {
    let op = Write::OpenPull { title: copy_of(WORK), body: Box::new([]), head: copy_of(WORK), base: copy_of(MAIN) };
    let Answer::Created(number) = write(h, ENGINE, op).unwrap() else { panic!("an opened pull") };
    number
}

fn work_branch(h: &mut Harness) -> u64 {
    let head = h.commit(FIRST, &[(b"src", b"work\n")]);
    h.push(ENGINE, WORK, head).unwrap();
    head
}

fn pull_fixture() -> (Harness, u64, Commit) {
    let mut h = quiet_forge();
    let head = work_branch(&mut h);
    let number = open(&mut h);
    (h, number, commit_bytes(head))
}

fn pull(h: &mut Harness, number: u64, ci: bool) -> Pull {
    let Answer::Pull(pull) = read(h, &FACE, Read::Pull { number, ci }).unwrap() else { panic!("a pull") };
    pull
}

fn pull_for(h: &mut Harness) -> Pull {
    let query = Read::PullFor { head: copy_of(WORK), base: copy_of(MAIN) };
    let Answer::Pull(pull) = read(h, &FACE, query).unwrap() else { panic!("a pull for the branches") };
    pull
}

#[test]
fn neutral_items_issue_and_post_keep_binary_keys_at_body_bound() {
    // The marker is 25 bytes for this key, then seven bytes of text fill the store's 32-byte body bound.
    const TEXT: &[u8] = b"message";
    const MARKED: &[u8] = b"<!-- temper:key 00ff -->\nmessage";
    // FNV-1a of MARKED, before XOR with the creation timestamp.
    const BODY_REVISION: u64 = 0x259e_eb87_5394_ada5;
    let mut h = quiet_forge();
    let created = write(&mut h, PERSON, issue_op(b"question", TEXT));
    let posted_at = h.env.now;
    let posted = post(&mut h, FIRST_ITEM, TEXT);
    let shown = thread(&mut h, &FACE, FIRST_ITEM, NO_COMMENTS_READ, Time::ZERO);

    assert_eq!(created, Ok(Answer::Created(FIRST_ITEM)));
    assert_eq!(posted, Ok(Answer::Commented(FIRST_COMMENT)));
    let Answer::Item { item, comments, more } = shown else { panic!("the issue and its thread") };
    assert_eq!((item.number, item.kind, item.state, item.author), (FIRST_ITEM, Kind::Issue, State::Open, PERSON));
    assert_eq!((&*item.title, &*item.body, item.key.as_deref()), (b"question".as_slice(), MARKED, Some(KEY)));
    assert!(item.labels.is_empty());
    assert_eq!(item.updated, posted_at);
    assert!(!more);
    assert_eq!(
        comments.as_ref(),
        [skein_forge::api::Comment {
            id: FIRST_COMMENT,
            provenance: Provenance::Original,
            author: ENGINE,
            created: posted_at,
            revision: BODY_REVISION ^ posted_at.as_nanos(),
            key: Some(copy_of(KEY)),
            body: copy_of(MARKED),
        }],
    );
}

#[test]
fn neutral_items_edits_only_recognize_leading_markers_and_revise_comments() {
    const EMBEDDED: &[u8] = b"text <!-- temper:key 00ff -->\n";
    // FNV-1a of EMBEDDED, before XOR with the editor timestamp and revised bit mask.
    const BODY_REVISION: u64 = 0xa3eb_c0ee_d8dd_f253;
    let mut h = quiet_forge();
    let number = issue(&mut h, b"question");
    let posted_at = h.env.now;
    post(&mut h, number, b"first").unwrap();
    post(&mut h, number, b"second").unwrap();
    edit_body(&mut h, number, EMBEDDED);
    let edited_at = h.env.now;
    // The neutral face edits items, not comments; edit the shared comment through the raw face.
    h.call(ENGINE, super::edit(FIRST_COMMENT, EMBEDDED)).unwrap();

    let shown = thread(&mut h, &FACE, number, NO_COMMENTS_READ, edited_at);
    let Answer::Item { item, comments, more } = shown else { panic!("the updated issue") };
    assert_eq!((&*item.body, item.key), (EMBEDDED, None));
    assert!(!more);
    assert_eq!(
        comments.as_ref(),
        [skein_forge::api::Comment {
            id: FIRST_COMMENT,
            provenance: Provenance::Revised,
            author: ENGINE,
            created: posted_at,
            revision: BODY_REVISION ^ edited_at.as_nanos() ^ u64::MAX,
            key: None,
            body: copy_of(EMBEDDED),
        }],
    );
}

#[test]
fn neutral_items_thread_resumes_after_the_last_retained_comment() {
    let mut h = quiet_forge();
    let number = issue(&mut h, b"question");
    post(&mut h, number, b"first").unwrap();
    post(&mut h, number, b"second").unwrap();

    for (after, expected, has_more) in [(NO_COMMENTS_READ, FIRST_COMMENT, true), (FIRST_COMMENT, SECOND_COMMENT, false)]
    {
        let shown = thread(&mut h, &ONE_ROW, number, after, Time::ZERO);
        let Answer::Item { comments, more, .. } = shown else { panic!("a thread page") };
        assert_eq!(comments.len(), 1, "one retained comment");
        for comment in &comments {
            assert_eq!(comment.id, expected);
        }
        assert_eq!(more, has_more);
    }
}

#[test]
fn neutral_items_lists_by_update_with_kind_time_and_single_pages() {
    let mut h = quiet_forge();
    work_branch(&mut h);
    issue(&mut h, b"old unchanged");
    let edited = issue(&mut h, b"later edited");
    let since = h.env.now;
    open(&mut h);
    issue(&mut h, b"more recent");
    edit_body(&mut h, edited, b"newest update");

    for (face, kind, page, single, numbers, has_more) in [
        (&FACE, None, FIRST_PAGE, false, &[THIRD_ITEM, FOURTH_ITEM][..], true),
        (&FACE, None, SECOND_PAGE, false, &[SECOND_ITEM], false),
        (&FACE, Some(Kind::Issue), FIRST_PAGE, false, &[FOURTH_ITEM, SECOND_ITEM], false),
        (&FACE, Some(Kind::Pull), FIRST_PAGE, false, &[THIRD_ITEM], false),
        (&FACE, None, SECOND_PAGE, true, &[FOURTH_ITEM], true),
        (&ONE_ROW, None, SECOND_PAGE, false, &[FOURTH_ITEM], true),
    ] {
        let shown = read(&mut h, face, Read::Items { since, page, kind, single }).unwrap();
        let Answer::Items { items, more, cut, now } = shown else { panic!("an item listing") };
        assert_eq!(items.len(), numbers.len());
        for (item, &number) in items.iter().zip(numbers) {
            assert_eq!(item.number, number);
            assert!(item.updated >= since && item.updated <= now);
        }
        assert_eq!(more, has_more);
        assert!(!cut);
    }
}

fn review_op(number: u64, verdict: Verdict) -> Write {
    Write::Review { number, key: copy_of(KEY), body: copy_of(b"review"), verdict }
}

fn pending(h: &mut Harness, user: u64, number: u64) -> u64 {
    let op = raw::Write::Review { number, verdict: None, body: copy_of(b"draft") };
    let raw::Answer::Reviewed(id) = h.call(user, raw::Op::Write(op)).unwrap() else { panic!("a pending review") };
    id
}

#[test]
fn neutral_items_reviews_page_submitted_order_before_skipping_rows() {
    const FIRST_REVIEW: u64 = 1;
    const SECOND_REVIEW: u64 = 2;
    const FIFTH_REVIEW: u64 = 5;
    const MARKED: &[u8] = b"<!-- temper:key 00ff -->\nreview";
    const BODY_REVISION: u64 = 0x8b06_53a6_6be5_36ee;
    let (mut h, number, head) = pull_fixture();
    let draft = pending(&mut h, MAINTAINER, number);
    write(&mut h, PERSON, review_op(number, Verdict::Comment)).unwrap();
    pending(&mut h, PERSON, number);
    write(&mut h, ENGINE, review_op(number, Verdict::Comment)).unwrap();
    let at = h.env.now;
    let submitted = write(&mut h, MAINTAINER, review_op(number, Verdict::RequestChanges));
    write(&mut h, CI, review_op(number, Verdict::Approve)).unwrap();
    let submit = raw::Write::Submit { number, review: draft, verdict: raw::Verdict::Approve };
    h.call(MAINTAINER, raw::Op::Write(submit)).unwrap();

    let first = read(&mut h, &TWO_ROWS, Read::Reviews { number, page: FIRST_PAGE, skip: 0 }).unwrap();
    let Answer::Reviews { reviews, .. } = first else { panic!("the first review page") };
    let expected = [FIRST_REVIEW, SECOND_REVIEW];
    assert_eq!(reviews.len(), expected.len());
    for (review, id) in reviews.iter().zip(expected) {
        assert_eq!(review.id, id);
    }
    let second = read(&mut h, &TWO_ROWS, Read::Reviews { number, page: SECOND_PAGE, skip: 1 }).unwrap();
    let Answer::Reviews { reviews, more, cut } = second else { panic!("the second review page") };
    assert_eq!(submitted, Ok(Answer::Reviewed(FIFTH_REVIEW)));
    assert!(more, "more is measured before applying the in-page skip");
    assert!(!cut);
    assert_eq!(
        reviews.as_ref(),
        [skein_forge::api::Review {
            id: FIFTH_REVIEW,
            provenance: Provenance::Original,
            revision: BODY_REVISION ^ at.as_nanos(),
            author: MAINTAINER,
            verdict: Verdict::RequestChanges,
            commit: head,
            key: Some(copy_of(KEY)),
            body: copy_of(MARKED),
            at,
            official: true,
        }],
    );
}

#[test]
fn neutral_items_empty_remarks_still_require_a_pull() {
    const ABSENT_REVIEW: u64 = 77;
    let (mut h, number, _) = pull_fixture();
    let issue = issue(&mut h, b"question");
    let query = |number| Read::Remarks { number, review: ABSENT_REVIEW, page: SECOND_PAGE, skip: 1 };

    assert_eq!(
        read(&mut h, &FACE, query(number)),
        Ok(Answer::Remarks { remarks: Box::new([]), more: false, cut: false }),
    );
    assert_eq!(read(&mut h, &FACE, query(issue)), Err(Error::Missing));
}

fn status_op(commit: Commit, context: &[u8], check: Check) -> Write {
    Write::Status { commit, context: copy_of(context), check, description: Box::new([]), link: Box::new([]) }
}

#[test]
fn neutral_items_ci_counts_failures_outside_the_status_page() {
    const LINT: &[u8] = b"a-lint";
    const TEST: &[u8] = b"z-test";
    const DESCRIPTION: &[u8] = b"in progress";
    const URL: &[u8] = b"https://example.test/lint";
    let (mut h, number, head) = pull_fixture();
    let at = h.env.now;
    write(
        &mut h,
        CI,
        Write::Status {
            commit: head,
            context: copy_of(LINT),
            check: Check::Pending,
            description: copy_of(DESCRIPTION),
            link: copy_of(URL),
        },
    )
    .unwrap();
    let failed_at = h.env.now;
    write(&mut h, CI, status_op(head, TEST, Check::Failed)).unwrap();

    assert_eq!(
        read(&mut h, &ONE_ROW, Read::Statuses { commit: head, page: FIRST_PAGE }),
        Ok(Answer::Statuses {
            ci: Ci::Failed,
            statuses: Box::new([Status {
                at,
                context: copy_of(LINT),
                check: Check::Pending,
                description: copy_of(DESCRIPTION),
                url: copy_of(URL),
                job: None,
            }]),
            more: true,
        }),
    );
    assert_eq!(
        read(&mut h, &ONE_ROW, Read::Statuses { commit: head, page: SECOND_PAGE }),
        Ok(Answer::Statuses {
            ci: Ci::Failed,
            statuses: Box::new([Status {
                at: failed_at,
                context: copy_of(TEST),
                check: Check::Failed,
                description: Box::new([]),
                url: Box::new([]),
                job: None,
            }]),
            more: false,
        }),
    );
    for (requested, expected) in [(true, Ci::Failed), (false, Ci::None)] {
        assert_eq!(pull(&mut h, number, requested).ci, expected);
    }
    assert_eq!(pull_for(&mut h).ci, Ci::None);
}

#[test]
fn neutral_items_pull_lookup_prefers_open_after_close_and_reopen() {
    let (mut h, first, _) = pull_fixture();
    let closed = write(&mut h, ENGINE, Write::Close { number: first });
    let older = pull_for(&mut h);
    let second = open(&mut h);
    let newer = pull_for(&mut h);
    write(&mut h, ENGINE, Write::Close { number: second }).unwrap();
    let reopened = write(&mut h, ENGINE, Write::Reopen { number: first });
    let shown = pull(&mut h, first, false);

    assert_eq!(closed, Ok(Answer::Done));
    assert_eq!((older.number, older.state), (first, State::Closed));
    assert_eq!((newer.number, newer.state), (second, State::Open));
    assert_eq!(reopened, Ok(Answer::Done));
    assert_eq!(shown.state, State::Open);
    assert_eq!(shown.size, Some(Size { files: 1, additions: 1, deletions: 0 }), "the pull adds one one-line file");
}

#[test]
fn neutral_items_requesting_reviewers_replaces_the_set_until_submission() {
    let (mut h, number, _) = pull_fixture();
    let set = |reviewers| Write::SetReviewers { number, reviewers };
    write(&mut h, ENGINE, set(Box::new([PERSON]))).unwrap();
    let replaced = write(&mut h, ENGINE, set(Box::new([MAINTAINER])));
    let requested = pull(&mut h, number, false).reviewers;
    write(&mut h, MAINTAINER, review_op(number, Verdict::Approve)).unwrap();
    let reviewed = pull(&mut h, number, false).reviewers;

    assert_eq!(replaced, Ok(Answer::Done));
    assert_eq!(requested.as_ref(), [MAINTAINER]);
    assert!(reviewed.is_empty());
}

#[test]
fn neutral_items_update_rebases_before_exact_head_fast_forward_merge() {
    let mut h = quiet_forge();
    let work = work_branch(&mut h);
    let base = h.commit(FIRST, &[(b"README", b"base")]);
    h.push(ENGINE, MAIN, base).unwrap();
    let number = open(&mut h);
    let merge = |head| Write::Merge { number, head, how: MergeHow::FastForwardOnly };
    let diverged = write(&mut h, ENGINE, merge(commit_bytes(work)));
    let before = pull(&mut h, number, false);
    let update = write(&mut h, ENGINE, Write::Update { number, style: UpdateStyle::Rebase });
    let updated = pull(&mut h, number, false);
    let rebased = h.domain.object(crate::commit_count(&updated.commit).unwrap()).unwrap();
    let parents = (rebased.parent, rebased.merge_parent);
    let stale = write(&mut h, ENGINE, merge(commit_bytes(work)));
    let merged = write(&mut h, ENGINE, merge(updated.commit));
    let shown = pull(&mut h, number, false);

    assert_eq!(diverged, Err(Error::Conflict), "no world fault changes divergence into a timeout");
    assert_eq!((before.base_commit, before.merge_base), (Some(commit_bytes(base)), Some(commit_bytes(FIRST))));
    assert_eq!(update, Ok(Answer::Done));
    assert_eq!(updated.merge_base, Some(commit_bytes(base)));
    assert_eq!(parents, (Some(base), None), "rebase replays the work instead of making a merge commit");
    assert_eq!(stale, Err(Error::Stale));
    assert_eq!(merged, Ok(Answer::Merged(updated.commit)));
    assert_eq!((shown.state, shown.merged), (State::Closed, Some(updated.commit)));
}

#[test]
fn neutral_items_oversize_marker_body_never_waits_to_land() {
    // Eight text bytes plus the 25-byte marker go one past the 32-byte body bound.
    const OVERSIZE_TEXT: &[u8] = b"too long";
    let mut h = Harness::new(Config { landing: 1000, ..calm() });
    let result = h.call_neutral(&FACE, ADDRESS, PERSON, Op::Write(issue_op(b"question", OVERSIZE_TEXT)));

    assert_eq!(result, Err(Error::TooLarge(Excess::unnamed())));
    assert_eq!(h.next_fire(), None, "no late call retained");
}

#[test]
fn neutral_items_malformed_commit_does_not_alias_an_existing_commit() {
    let mut h = quiet_forge();
    let mut malformed = commit_bytes(FIRST);
    *malformed.first_mut().unwrap() ^= 0x80;
    let result =
        h.call_neutral(&FACE, ADDRESS, PERSON, Op::Read(Read::Statuses { commit: malformed, page: FIRST_PAGE }));

    assert_eq!(result, Err(Error::Missing));
    assert_eq!(h.next_fire(), None, "no raw operation was submitted");
}
