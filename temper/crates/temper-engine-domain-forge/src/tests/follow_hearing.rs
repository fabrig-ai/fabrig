//! A follow hears its source's moves: baselines, path filters, bounded ranges and a full queue.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "ordinary test fixtures collect and inspect bounded fixture rows"
)]
use super::*;
use crate::follows::{self, followed};
use skein_forge::api::{self, Answer, Commit, Error, Op, Read};

const PROJECT: u32 = 2;
const SOURCE: api::Repository = api::Repository { forge: 1, repository: 3 };
const MAIN: &[u8] = b"main";
const BASELINE: Commit = [10; 32];

fn tip(number: u8) -> Commit {
    [number; 32]
}
fn setting(paths: &[&[u8]]) -> crate::settings::Follow {
    let mut follow = settings::follow();
    follow.source.repository = SOURCE;
    follow.target.repository = REPO;
    follow.source.paths = paths.iter().copied().map(Box::from).collect();
    follow
}
fn compare(before: Commit, after: Commit, files: &[&[u8]], changed: u64) -> Answer {
    Answer::Compare {
        before,
        after,
        ahead: 1,
        behind: 0,
        files: files.iter().copied().map(Box::from).collect(),
        changed,
        base: Some(before),
    }
}
fn commits(list: &[(Commit, &[u8])], more: bool) -> Answer {
    let commits = list
        .iter()
        .map(|(id, message)| api::CommitMessage {
            id: *id,
            time: 0,
            parents: Box::new([]),
            message: Box::from(*message),
        })
        .collect();
    Answer::Commits { commits, more }
}

/// An active connector following the source's main branch, scripted forge answers and all.
struct Hearing {
    d: Domain,
    clock: Env<Limits>,
    reads: Vec<Op>,
}
impl Hearing {
    /// Accept follow 1 and hear its baseline, with the queue bounded at `queue`.
    fn new(queue: u32) -> Self {
        Self::bounded(&Limits { follow_queue: queue, ..LIMITS })
    }
    fn bounded(limits: &Limits) -> Self {
        Self::following(limits, setting(&[b"src", b"include"]))
    }
    fn following(limits: &Limits, follow: crate::settings::Follow) -> Self {
        let (mut d, _) = follow_check::configured_in(active_domain_with_limits(limits));
        outputs(
            &mut d,
            Event::Restore {
                record: Stored::BranchHead(BranchHead {
                    name: crate::tiers::name(SOURCE, MAIN),
                    commit: BASELINE,
                    owned: false,
                }),
            },
        );
        let mut hearing = Self { d, clock: env().with(*limits), reads: Vec::new() };
        hearing.accept(1, 2, follow);
        hearing.serve(&|op| match op {
            Op::Read(Read::Branch { .. }) => Ok(Answer::Commit(BASELINE)),
            Op::Read(_) | Op::Write(_) => panic!("only the baseline is read: {op:?}"),
        });
        hearing
    }
    fn accept(&mut self, number: u32, revision: u64, follow: crate::settings::Follow) {
        follow_check::follow_setting(&mut self.d, revision, number, Some(follow));
    }
    fn row(&self) -> &FollowRow {
        self.d.follow_row(PROJECT, 1).expect("the accepted follow")
    }
    /// The source's branch moved: its head is observed, and the follow reads on its own time.
    fn moved(&mut self, after: Commit) {
        let mut out = Queue::uncapped();
        follows::observed(&mut self.d, SOURCE, MAIN, after, &mut out);
    }
    /// The next call the connector makes, if any.
    fn call(&mut self) -> Option<(Token, Op)> {
        let mut out = Queue::uncapped();
        for _ in 0..self.clock.limits.client.pending {
            resume(&mut self.d, &self.clock, &mut out);
            while let Some(request) = out.pop() {
                if let Request::Call { call, op, .. } = request {
                    self.reads.push(op.clone());
                    return Some((call, op));
                }
            }
        }
        None
    }
    fn answer(&mut self, call: Token, result: Result<Answer, Error>) {
        fixtures::answer_at(&mut self.d, &self.clock, call, result);
    }
    /// Answer every call the connector makes from the scripted forge until it is quiet.
    fn serve(&mut self, forge: &dyn Fn(&Op) -> Result<Answer, Error>) {
        while let Some((call, op)) = self.call() {
            self.answer(call, forge(&op));
        }
    }
    /// The commit ranges the follow asked for, with their page numbers, in order.
    fn ranges(&mut self) -> Vec<(Commit, Commit, u32)> {
        core::mem::take(&mut self.reads)
            .into_iter()
            .filter_map(|op| match op {
                Op::Read(Read::Commits { before, after, page }) => Some((before, after, page)),
                Op::Read(_) | Op::Write(_) => None,
            })
            .collect()
    }
}

#[test]
fn accepted_follow_hears_a_baseline_queues_matching_moves_and_stops_watching_once_removed() {
    let mut hearing = Hearing::new(16);
    assert_eq!(hearing.row().heard, Some(BASELINE), "the first watched read establishes the baseline");
    assert_eq!(hearing.d.follow_lag(PROJECT, 1).count, 0);
    assert!(hearing.row().queue.is_empty());
    let watch = crate::tiers::name(SOURCE, MAIN);
    assert!(crate::tiers::watched(&hearing.d).as_slice().contains(&watch));
    let message = b"Fix handoff\n\nThe body.";
    hearing.moved(tip(11));
    hearing.serve(&|op| match op {
        Op::Read(Read::Compare { before, after }) => Ok(compare(*before, *after, &[b"src/a.c"], 1)),
        Op::Read(Read::Commits { .. }) => Ok(commits(&[(tip(11), message)], false)),
        Op::Read(_) | Op::Write(_) => panic!("{op:?}"),
    });
    let entry = hearing.row().queue.first().expect("matching move queued");
    assert_eq!((entry.before, entry.after), (BASELINE, tip(11)));
    assert_eq!(entry.commits.as_ref(), &[FollowCommit { id: tip(11), message: message.as_slice().into() }]);
    assert_eq!(entry.files.as_deref(), Some([Box::from(b"src/a.c".as_slice())].as_slice()));
    assert_eq!((entry.more_commits, entry.more_files), (0, 0));
    assert_eq!(entry.state, FollowState::NotMade);
    assert_eq!(hearing.row().heard, Some(tip(11)));
    // Keep the source tree intact: only the paths under `src` and `include` count as the follow's.
    for (number, path) in [(12, b"docs/x.md".as_slice()), (13, b"src-old/a.c")] {
        hearing.moved(tip(number));
        hearing.serve(&|op| match op {
            Op::Read(Read::Compare { before, after }) => Ok(compare(*before, *after, &[path], 1)),
            Op::Read(Read::Commits { .. }) => Ok(commits(&[(tip(number), b"other")], false)),
            Op::Read(_) | Op::Write(_) => panic!("{op:?}"),
        });
        assert_eq!(hearing.row().heard, Some(tip(number)), "an outside move still moves the cursor");
    }
    assert_eq!(hearing.d.follow_lag(PROJECT, 1).count, 1);
    assert_eq!(hearing.d.follow_lag(PROJECT, 1).entries, hearing.row().queue);
    // Keeping an accepted setting preserves its queue and cursor.
    let saved = hearing.row().clone();
    hearing.accept(1, 3, setting(&[b"src", b"include"]));
    assert_eq!(hearing.row(), &saved);
    followed(&mut hearing.d, PROJECT, 1, &[tip(11)], &mut Queue::uncapped());
    assert_eq!(hearing.d.follow_lag(PROJECT, 1).count, 0);
    follow_check::follow_setting(&mut hearing.d, 4, 1, None);
    assert!(hearing.d.follow_row(PROJECT, 1).is_none());
    assert!(!crate::tiers::watched(&hearing.d).as_slice().contains(&watch), "a removed follow's watch ends");
}

#[test]
fn a_follow_on_an_existing_watch_takes_a_fresh_baseline() {
    let mut hearing = Hearing::new(16);
    hearing.moved(tip(11));
    hearing.accept(2, 2, setting(&[b"src"]));
    hearing.serve(&|op| match op {
        Op::Read(Read::Branch { .. }) => Ok(Answer::Commit(tip(11))),
        Op::Read(Read::Compare { before, after }) => Ok(compare(*before, *after, &[b"src/a.c"], 1)),
        Op::Read(Read::Commits { after, .. }) => Ok(commits(&[(*after, b"move")], false)),
        Op::Read(_) | Op::Write(_) => panic!("{op:?}"),
    });
    let second = hearing.d.follow_row(PROJECT, 2).expect("second follow");
    assert_eq!(second.heard, Some(tip(11)));
    assert_eq!(hearing.d.follow_lag(PROJECT, 2).count, 0, "a move before acceptance is only the fresh baseline");
    // Either follow owns the shared source watch until the last removal.
    follow_check::follow_setting(&mut hearing.d, 3, 1, None);
    assert!(crate::tiers::watched(&hearing.d).as_slice().contains(&crate::tiers::name(SOURCE, MAIN)));
    hearing.moved(tip(12));
    hearing.serve(&|op| match op {
        Op::Read(Read::Compare { before, after }) => Ok(compare(*before, *after, &[b"src/a.c"], 1)),
        Op::Read(Read::Commits { after, .. }) => Ok(commits(&[(*after, b"move")], false)),
        Op::Read(_) | Op::Write(_) => panic!("{op:?}"),
    });
    assert_eq!(hearing.d.follow_lag(PROJECT, 2).count, 1);
}

#[test]
fn unknown_comparisons_failed_reads_and_empty_paths_keep_the_move() {
    let mut hearing = Hearing::new(16);
    // A comparison that names fewer files than it counts is unknown, even when what it names is outside the paths.
    hearing.moved(tip(11));
    hearing.serve(&|op| match op {
        Op::Read(Read::Compare { before, after }) => Ok(compare(*before, *after, &[b"docs/a", b"docs/b"], 3)),
        Op::Read(Read::Commits { after, .. }) => Ok(commits(&[(*after, b"wide")], false)),
        Op::Read(_) | Op::Write(_) => panic!("{op:?}"),
    });
    assert_eq!(hearing.row().queue.len(), 1, "incomplete comparison is unknown even outside paths");
    assert!(hearing.row().queue.first().expect("unknown move").files.is_none());
    // A failed comparison read keeps the move too.
    hearing.moved(tip(12));
    hearing.serve(&|op| match op {
        Op::Read(Read::Compare { .. }) => Err(Error::Forbidden),
        Op::Read(Read::Commits { after, .. }) => Ok(commits(&[(*after, b"failed comparison")], false)),
        Op::Read(_) | Op::Write(_) => panic!("{op:?}"),
    });
    assert_eq!(hearing.row().queue.len(), 2);
    assert!(hearing.row().queue.last().expect("failed read").files.is_none());
    // A commits failure also makes overlap unknown rather than silently missing work.
    hearing.moved(tip(13));
    hearing.serve(&|op| match op {
        Op::Read(Read::Compare { before, after }) => Ok(compare(*before, *after, &[b"docs/a"], 1)),
        Op::Read(Read::Commits { .. }) => Err(Error::Forbidden),
        Op::Read(_) | Op::Write(_) => panic!("{op:?}"),
    });
    assert_eq!(hearing.row().queue.len(), 3);
    assert!(hearing.row().queue.last().expect("failed commits").files.is_none());

    // With no paths every move counts, on the adopted default branch.
    let mut follow = setting(&[]);
    follow.source.branch = Box::new([]);
    let mut all = Hearing::following(&LIMITS, follow);
    all.moved(tip(14));
    all.serve(&|op| match op {
        Op::Read(Read::Compare { before, after }) => Ok(compare(*before, *after, &[b"docs/alone"], 1)),
        Op::Read(Read::Commits { after, .. }) => Ok(commits(&[(*after, b"no paths")], false)),
        Op::Read(_) | Op::Write(_) => panic!("{op:?}"),
    });
    assert_eq!(all.d.follow_lag(PROJECT, 1).count, 1);
    assert_eq!(all.row().queue.first().expect("all moves").after, tip(14));
}

#[expect(clippy::unnecessary_wraps, reason = "it stands for the forge's answer")]
fn moves(op: &Op) -> Result<Answer, Error> {
    match op {
        Op::Read(Read::Compare { before, after }) => Ok(compare(*before, *after, &[b"src/a.c"], 1)),
        Op::Read(Read::Commits { after, .. }) => Ok(commits(&[(*after, b"move")], false)),
        Op::Read(_) | Op::Write(_) => panic!("{op:?}"),
    }
}

#[test]
fn a_second_move_during_the_read_starts_at_the_cursor_the_first_leaves() {
    let mut hearing = Hearing::new(16);
    hearing.moved(tip(11));
    let (first, op) = hearing.call().expect("the first move's comparison");
    assert_eq!(op, Op::Read(Read::Compare { before: BASELINE, after: tip(11) }));
    hearing.moved(tip(12));
    assert!(hearing.call().is_none(), "one read of a follow is in flight");
    assert_eq!(hearing.row().heard, Some(BASELINE));
    assert_eq!(hearing.d.follow_lag(PROJECT, 1).count, 0);
    let head = hearing.d.heads.get(&crate::tiers::name(SOURCE, MAIN)).expect("source head");
    assert_eq!(head.commit, tip(12), "the second move is observed while the first read is held");
    hearing.answer(first, moves(&op));
    hearing.serve(&moves);
    let entries = hearing.d.follow_lag(PROJECT, 1).entries;
    assert_eq!(
        entries.iter().map(|entry| (entry.before, entry.after)).collect::<Vec<_>>(),
        [(BASELINE, tip(11)), (tip(11), tip(12))]
    );
    assert_eq!(hearing.ranges(), [(BASELINE, tip(11), 1), (tip(11), tip(12), 1)]);
}

#[test]
fn full_queue_stops_reads_until_followed_then_reads_one_accumulated_range() {
    let mut hearing = Hearing::new(2);
    for number in [11, 12] {
        hearing.moved(tip(number));
        hearing.serve(&moves);
    }
    assert_eq!(hearing.ranges(), [(BASELINE, tip(11), 1), (tip(11), tip(12), 1)]);
    hearing.moved(tip(13));
    hearing.moved(tip(14));
    assert!(hearing.call().is_none(), "a full follow reads no commits");
    assert!(!follows::waiting(&hearing.d));
    assert_eq!(hearing.row().heard, Some(tip(12)));
    assert_eq!(hearing.d.follow_lag(PROJECT, 1).count, 2);
    followed(&mut hearing.d, PROJECT, 1, &[tip(11)], &mut Queue::uncapped());
    hearing.serve(&|op| match op {
        Op::Read(Read::Compare { before, after }) => Ok(compare(*before, *after, &[b"include/a.h"], 1)),
        Op::Read(Read::Commits { .. }) => Ok(commits(&[(tip(13), b"three"), (tip(14), b"four")], false)),
        Op::Read(_) | Op::Write(_) => panic!("{op:?}"),
    });
    assert_eq!(hearing.row().heard, Some(tip(14)));
    let last = hearing.row().queue.last().expect("resumed range");
    assert_eq!((last.before, last.after), (tip(12), tip(14)));
    assert_eq!(last.commits.len(), 2);
    assert_eq!(hearing.ranges(), [(tip(12), tip(14), 1)]);
}

#[test]
fn paged_commits_keep_the_newest_and_count_and_cut_the_rest() {
    let limits = Limits { follow_commits: 2, follow_files: 1, follow_message_bytes: 4, ..LIMITS };
    let mut hearing = Hearing::bounded(&limits);
    hearing.moved(tip(20));
    hearing.serve(&|op| match op {
        Op::Read(Read::Compare { before, after }) => Ok(compare(*before, *after, &[b"src/a.c", b"include/a.h"], 2)),
        Op::Read(Read::Commits { page: 1, .. }) => {
            Ok(commits(&[(tip(1), b"message body"), (tip(2), b"message body")], true))
        }
        Op::Read(Read::Commits { page: 2, .. }) => {
            Ok(commits(&[(tip(3), b"message body"), (tip(4), b"message body")], true))
        }
        Op::Read(Read::Commits { page: 3, .. }) => Ok(commits(&[(tip(5), b"message body")], false)),
        Op::Read(_) | Op::Write(_) => panic!("{op:?}"),
    });
    let entry = hearing.row().queue.first().expect("accumulated move");
    assert_eq!(entry.after, tip(20));
    assert_eq!(entry.commits.iter().map(|commit| commit.id).collect::<Vec<_>>(), [tip(4), tip(5)]);
    assert!(entry.commits.iter().all(|commit| commit.message.as_ref() == b"mess"));
    assert_eq!(entry.more_commits, 3);
    assert_eq!(entry.files.as_ref().expect("complete comparison").len(), 1);
    assert_eq!(entry.more_files, 1);
    assert_eq!(hearing.ranges(), [(BASELINE, tip(20), 1), (BASELINE, tip(20), 2), (BASELINE, tip(20), 3)]);
}

#[test]
fn a_move_that_landed_a_change_of_its_source_is_queued_with_its_pull_number() {
    const PULL: u64 = 9;
    let mut hearing = Hearing::new(16);
    let mut change = fixtures::opening_row();
    change.repository = SOURCE;
    change.pull = Some(PULL);
    outputs(&mut hearing.d, Event::Restore { record: Stored::Change(Box::new(change)) });
    hearing.d.landed.insert(tip(11), fixtures::CHANGE).expect("room for a landed commit");
    for number in [11, 12] {
        hearing.moved(tip(number));
        hearing.serve(&moves);
    }
    let pulls: Vec<_> = hearing.row().queue.iter().map(|entry| (entry.after, entry.pull)).collect();
    assert_eq!(pulls, [(tip(11), Some(PULL)), (tip(12), None)], "only a landing of the source's own change has one");
}
