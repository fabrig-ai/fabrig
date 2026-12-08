//! New way records and the layouts that don't send them (temper/docs/design/domain/ways/README.md, 11).
use crate::{CLIENT_SCHEMA, v1 as w};
use skein_codec::{
    layout::{Mode, Plan, Workspace},
    schema,
};
use skein_lib::{Buffer, Duration, List, Reader, Writer};
use w::Record;

const BRANCH_BYTES: usize = 1024; // WorkFrom.branch, client-wire-v1.schema.
const SHA1_HEX: usize = 40;
const SHA256_HEX: usize = 64; // Also WorkFrom.at's wire bound.

#[test]
fn an_offered_way_line_round_trips_at_160_bytes_and_refuses_161() {
    let limits = &w::CEILINGS;
    let mut way = w::OfferedWay {
        name: b"give".as_slice().into(),
        start: Some(b"change".as_slice().into()),
        inputs: List::from_boxed(Box::new([b"repository".as_slice().into(), b"priority".as_slice().into()])),
        headline: b"Give it".as_slice().into(),
        line: Some(Box::new([b'x'; 160])),
        default: true,
        ignored: List::with_capacity(0),
        takes: List::with_capacity(0),
    };
    let encoded = way.encode(limits).expect("160 bytes fit");
    assert_eq!(w::OfferedWay::decode(limits, &mut Reader::new(&encoded)), Ok(way.clone()));
    way.line = Some(Box::new([b'x'; 161]));
    assert!(way.encode(limits).is_err(), "161 bytes must not fit");
}

#[test]
fn a_chat_exit_line_round_trips_at_160_bytes_and_refuses_161() {
    let limits = &w::CEILINGS;
    let mut exit = w::ChatExit {
        name: b"land".as_slice().into(),
        kind: w::ExitKind::Landing,
        headline: b"Land it".as_slice().into(),
        line: Some(Box::new([b'x'; 160])),
        takes: List::from_boxed(Box::new([w::ExitTake::Diff])),
    };
    let encoded = exit.encode(limits).expect("160 bytes fit");
    assert_eq!(w::ChatExit::decode(limits, &mut Reader::new(&encoded)), Ok(exit.clone()));
    exit.line = Some(Box::new([b'x'; 161]));
    assert!(exit.encode(limits).is_err(), "161 bytes must not fit");
}

fn ignored(line: &[u8]) -> List<Box<[u8]>> {
    List::from_boxed(Box::new([line.into()]))
}

fn start(deadline: w::WorkDeadline, after: List<u64>) -> w::Requesting {
    w::Requesting {
        request: w::Request::StartWork(w::StartWork {
            project: 3,
            way: None,
            words: b"Fix the docs".as_slice().into(),
            repository: None,
            into: Some(18),
            from: None,
            budget: Some(w::WorkBudget::AsAllowed(w::WorkBudgetAllowed { cap: Some(40) })),
            deadline: Some(deadline),
            priority: Some(2),
            llm: Some(w::WorkLlm {
                model: Some(b"sample-model".as_slice().into()),
                effort: None,
                speed: None,
                account: None,
            }),
            ci: Some(false),
            up_to_date: Some(true),
            approvals: Some(List::from_boxed(Box::new([]))),
            after,
        }),
    }
}

#[test]
fn work_start_round_trips_after_with_all_four_deadlines() {
    let limits = &w::CEILINGS;
    for deadline in [
        w::WorkDeadline::Named,
        w::WorkDeadline::Span(w::WorkDeadlineSpan { span: Duration::from_secs(60) }),
        w::WorkDeadline::At(w::WorkDeadlineAt { at: 1_793_797_200_000_000_000 }),
        w::WorkDeadline::None,
    ] {
        let record = start(deadline, List::from_boxed(Box::new([7, 9])));
        let encoded = record.encode(limits).unwrap();
        assert_eq!(crate::decode_requesting(&encoded, limits), Some(record));
    }
}

#[test]
fn work_start_round_trips_a_named_account() {
    let mut record = start(w::WorkDeadline::Named, List::with_capacity(0));
    let w::Request::StartWork(work) = &mut record.request else { unreachable!("work start fixture") };
    work.llm.as_mut().expect("model flags").account = Some(41);
    let encoded = record.encode(&w::CEILINGS).unwrap();
    assert_eq!(crate::decode_requesting(&encoded, &w::CEILINGS), Some(record));
}

#[test]
fn work_start_round_trips_a_source_with_or_without_a_commit() {
    for from in [
        None,
        Some(w::WorkFrom { branch: b"topic".as_slice().into(), at: None }),
        Some(w::WorkFrom { branch: b"topic".as_slice().into(), at: Some(Box::new([b'a'; SHA1_HEX])) }),
        Some(w::WorkFrom { branch: Box::new([b'b'; BRANCH_BYTES]), at: Some(Box::new([b'c'; SHA256_HEX])) }),
    ] {
        let record = start_from(from);
        let encoded = record.encode(&w::CEILINGS).unwrap();
        assert_eq!(crate::decode_requesting(&encoded, &w::CEILINGS), Some(record));
    }
}

fn start_from(from: Option<w::WorkFrom>) -> w::Requesting {
    let mut record = start(w::WorkDeadline::Named, List::from_boxed(Box::new([7, 9])));
    let w::Request::StartWork(work) = &mut record.request else { unreachable!("work start fixture") };
    work.from = from;
    record
}

#[test]
fn work_start_enforces_the_source_bounds_on_write_and_read() {
    let branch = [b'b'; BRANCH_BYTES + 1];
    let at = [b'c'; SHA256_HEX + 1];
    for (branch, at) in [(branch.as_slice(), &at[..SHA256_HEX]), (&branch[..BRANCH_BYTES], at.as_slice())] {
        let record = start_from(Some(w::WorkFrom { branch: branch.into(), at: Some(at.into()) }));
        assert!(record.encode(&w::CEILINGS).is_err(), "oversized source: {}, {}", branch.len(), at.len());
    }
    let record = start_from(Some(w::WorkFrom {
        branch: Box::new([b'b'; BRANCH_BYTES]),
        at: Some(Box::new([b'c'; SHA256_HEX])),
    }));
    let encoded = record.encode(&w::CEILINGS).unwrap();
    for limits in
        [w::Limits { work_from_branch: 1023, ..w::CEILINGS }, w::Limits { work_from_at_some: 63, ..w::CEILINGS }]
    {
        assert_eq!(crate::decode_requesting(&encoded, &limits), None);
    }
}

#[test]
fn chat_start_round_trips_as_its_own_request_with_a_named_account() {
    let limits = &w::CEILINGS;
    let request = w::Requesting {
        request: w::Request::StartChat(w::StartChat {
            project: 7,
            words: b"Can we simplify this?".as_slice().into(),
            budget: Some(w::WorkBudget::Amount(w::WorkBudgetAmount { amount: 40 })),
            deadline: Some(w::WorkDeadline::None),
            llm: Some(w::WorkLlm {
                model: Some(b"sample-model".as_slice().into()),
                effort: None,
                speed: None,
                account: Some(41),
            }),
            after: List::from_boxed(Box::new([9])),
        }),
    };
    let encoded = request.encode(limits).unwrap();
    assert_eq!(crate::decode_requesting(&encoded, limits), Some(request));
}

#[test]
fn work_start_without_after_and_from_reads_both_defaults() {
    let limits = &w::CEILINGS;
    let current = schema::parse(CLIENT_SCHEMA.as_bytes()).expect("current wire");
    let previous = CLIENT_SCHEMA.replacen(" after: list 32 u64 = [] from: option WorkFrom = none", "", 1);
    let old = schema::parse(previous.as_bytes()).expect("start without after and from");
    let name = b"Requesting";
    let current_root = current.root(name, None).unwrap();
    let old_root = old.root(name, None).unwrap();
    let write = Plan::between(Mode::Read, &current, current_root, &[], &old, old_root, &[]).unwrap();
    let read = Plan::between(Mode::Read, &old, old_root, &[], &current, current_root, &[]).unwrap();
    let record = start(w::WorkDeadline::Named, List::from_boxed(Box::new([])));
    let encoded = record.encode(limits).unwrap();
    let mut work = Workspace::new();
    let mut previous = Buffer::with_capacity(128);
    assert!(work.fit(&write));
    write.convert(&encoded, &mut previous, &mut work).unwrap();
    assert_eq!(previous.as_slice().len() + size_of::<u32>() + 1, encoded.len(), "no list count or option tag");
    let mut received = Buffer::with_capacity(128);
    assert!(work.fit(&read));
    read.convert(previous.as_slice(), &mut received, &mut work).unwrap();
    assert_eq!(crate::decode_requesting(received.as_slice(), limits), Some(record));
}

#[test]
fn work_wire_round_trips_without_moving_existing_tags() {
    let limits = &w::CEILINGS;
    let record = w::Requesting { request: w::Request::MoveWork(w::MoveWork { task: 21 }) };
    let encoded = record.encode(limits).unwrap();
    assert_eq!(crate::decode_requesting(&encoded, limits), Some(record));
    let reading = w::Reading { read: w::Read::Ways(w::WaysRead { project: 3 }) };
    assert_eq!(crate::decode_reading(&reading.encode(limits).unwrap(), limits), Some(reading));
    for state in [
        w::WaysState::Own(w::OwnWays { revision: 7, source: b"acme/shop at 123456789abc".as_slice().into() }),
        w::WaysState::Stock,
        w::WaysState::Unread,
    ] {
        let record = w::Ways {
            offered: List::from_boxed(Box::new([w::OfferedWay {
                name: b"give".as_slice().into(),
                start: Some(b"change".as_slice().into()),
                inputs: List::from_boxed(Box::new([
                    b"repository".as_slice().into(),
                    b"priority".as_slice().into(),
                    b"from".as_slice().into(),
                ])),
                takes: List::from_boxed(Box::new([w::ExitTake::Words, w::ExitTake::Diff])),
                headline: b"Give it".as_slice().into(),
                line: Some(b"Plan and hand it over.".as_slice().into()),
                default: true,
                ignored: ignored(b"build: model no-such: the deployment holds no such model"),
            }])),
            state,
            refused: Some(b"ways.toml:2: a fault".as_slice().into()),
            ignored: ignored(b"gate: model extra: charter reviewer's settings offer no such model"),
        };
        let encoded = record.encode(limits).unwrap();
        let mut reader = Reader::new(&encoded);
        assert_eq!(w::Ways::decode(limits, &mut reader), Ok(record));
        assert!(reader.is_empty());
    }
    for outcome in [
        w::Outcome::Started(w::Started {
            task: 21,
            way: b"careful".as_slice().into(),
            source: b"acme/shop at 123456789abc".as_slice().into(),
            ignored: List::from_boxed(Box::new([b"--model sample-model".as_slice().into()])),
        }),
        w::Outcome::Unread,
        w::Outcome::WorkRefused(w::WorkRefused { words: b"This way is not offered.".as_slice().into() }),
        w::Outcome::WorkMoved(w::WorkMoved { revision: 9 }),
    ] {
        let record = w::Answer { outcome };
        let encoded = record.encode(limits).unwrap();
        let mut reader = Reader::new(&encoded);
        assert_eq!(w::Answer::decode(limits, &mut reader), Ok(record));
        assert!(reader.is_empty());
    }

    let previous = CLIENT_SCHEMA
        .replace(", start_work: StartWork, move_work: MoveWork", "")
        .replace(", ways: WaysRead", "")
        .replace(", started: Started, work_refused: WorkRefused, unread, work_moved: WorkMoved", "");
    let old = schema::parse(previous.as_bytes()).expect("previous request, read and answer choices");
    let current = schema::parse(CLIENT_SCHEMA.as_bytes()).expect("current wire");
    for (name, record) in [
        (b"Requesting".as_slice(), w::Requesting { request: w::Request::Checkpoint }.encode(limits).unwrap()),
        (
            b"Reading".as_slice(),
            w::Reading { read: w::Read::LimitHolds(w::LimitHoldsRead { after: Some(3) }) }.encode(limits).unwrap(),
        ),
        (
            b"Answer".as_slice(),
            w::Answer { outcome: w::Outcome::Opened(w::Opened { task: 21 }) }.encode(limits).unwrap(),
        ),
    ] {
        let read = Plan::between(
            Mode::Read,
            &current,
            current.root(name, None).unwrap(),
            &[],
            &old,
            old.root(name, None).unwrap(),
            &[],
        )
        .unwrap();
        let mut work = Workspace::new();
        assert!(work.fit(&read));
        let mut bytes = Buffer::with_capacity(128);
        read.convert(&record, &mut bytes, &mut work).unwrap();
        assert_eq!(bytes.as_slice(), record.as_ref(), "earlier choices keep their tags and payloads");
    }
}

pub(super) fn copy_answer() -> w::CopyAnswer {
    w::CopyAnswer {
        attended: false,
        repair_holding: None,
        sent_files: List::with_capacity(0),
        handed_files: List::with_capacity(0),
        started: List::with_capacity(0),
        offers: List::with_capacity(0),
        branch: b"temper/7/p7".as_slice().into(),
        head: [3; 32],
        base: [2; 32],
        saved: Some(w::CopySaved { at: 937, outcome: w::CopySaveOutcome::Refused }),
        conflicts: List::from_boxed(Box::new([b"filename".as_slice().into()])),
        offer: Some(w::StandingOffer {
            goals: List::with_capacity(0),
            documents: Some([8; 32]),
            number: 2,
            commit: [4; 32],
            title: "État".as_bytes().into(),
            saves_after: 1,
            prompt: Some(b"Land this? It lands at once.".as_slice().into()),
            way: Some(b"land".as_slice().into()),
        }),
        change: Some(w::CopyChange { task: 31, state: b"landing".as_slice().into(), applying_repair: None }),
        asks: List::from_boxed(Box::new([w::CopyAsk {
            task: 31,
            revision: 3,
            words: b"Release it".as_slice().into(),
        }])),
        exits: List::from_boxed(Box::new([
            w::ChatExit {
                name: b"ship".as_slice().into(),
                kind: w::ExitKind::Delegate,
                headline: b"Ship a note".as_slice().into(),
                line: None,
                takes: List::from_boxed(Box::new([w::ExitTake::Words, w::ExitTake::Documents])),
            },
            w::ChatExit {
                name: b"land".as_slice().into(),
                kind: w::ExitKind::Landing,
                headline: b"Land it".as_slice().into(),
                line: Some(b"Use the queue.".as_slice().into()),
                takes: List::from_boxed(Box::new([w::ExitTake::Diff])),
            },
        ])),
        state: w::CopyState::AsksYou,
    }
}

#[test]
fn the_copy_read_and_its_complete_answer_round_trip() {
    let limits = &w::CEILINGS;
    let read = w::Reading { read: w::Read::Copy(w::CopyRead { task: 7 }) };
    assert_eq!(crate::decode_reading(&read.encode(limits).unwrap(), limits), Some(read));
    let answer = copy_answer();
    let bytes = answer.encode(limits).unwrap();
    assert_eq!(crate::decode_copy_answer(&bytes, limits), Some(answer));
    let trailing = skein_lib::bytes::concat(&[&bytes, b"\0"]);
    assert_eq!(crate::decode_copy_answer(&trailing, limits), None);
}

#[test]
fn an_applying_repair_round_trips_and_defaults_for_the_previous_copy_layout() {
    let prior = CLIENT_SCHEMA.replace(" applying_repair: option u32 = none", "");
    let old = schema::parse(prior.as_bytes()).expect("client layout before applying repairs");
    let current = schema::parse(CLIENT_SCHEMA.as_bytes()).expect("current wire");
    let old_root = old.root(b"CopyAnswer", None).unwrap();
    let current_root = current.root(b"CopyAnswer", None).unwrap();
    let write = Plan::between(Mode::Read, &current, current_root, &[], &old, old_root, &[]).unwrap();
    let read = Plan::between(Mode::Read, &old, old_root, &[], &current, current_root, &[]).unwrap();
    let mut answer = copy_answer();
    answer.change.as_mut().unwrap().applying_repair = Some(u32::MAX);
    let encoded = answer.encode(&w::CEILINGS).unwrap();
    assert_eq!(crate::decode_copy_answer(&encoded, &w::CEILINGS), Some(answer));
    let mut workspace = Workspace::new();
    let mut previous = Buffer::with_capacity(4096);
    assert!(workspace.fit(&write));
    write.convert(&encoded, &mut previous, &mut workspace).unwrap();
    let mut received = Buffer::with_capacity(4096);
    assert!(workspace.fit(&read));
    read.convert(previous.as_slice(), &mut received, &mut workspace).unwrap();
    assert_eq!(crate::decode_copy_answer(received.as_slice(), &w::CEILINGS), Some(copy_answer()));
}

#[test]
fn the_previous_copy_layout_defaults_work_facts() {
    let (before, started) = CLIENT_SCHEMA.split_once("record CopyStarted {").expect("started offers");
    let (_, after) = started.split_once('}').expect("end of the started offer");
    let prior = skein_lib::bytes::concat(&[
        before.as_bytes(),
        b"record CopyStarted { offer: u32 way: text 32 task: u64 state: text 16 }",
        after.as_bytes(),
    ]);
    let old = schema::parse(&prior).expect("client layout without the joined facts");
    let current = schema::parse(CLIENT_SCHEMA.as_bytes()).expect("current wire");
    let name = b"CopyAnswer";
    let old_root = old.root(name, None).unwrap();
    let current_root = current.root(name, None).unwrap();
    let write = Plan::between(Mode::Read, &current, current_root, &[], &old, old_root, &[]).unwrap();
    let read = Plan::between(Mode::Read, &old, old_root, &[], &current, current_root, &[]).unwrap();
    let mut answer = copy_answer();
    answer.started = List::from_boxed(Box::new([w::CopyStarted {
        offer: 3,
        way: b"milestone".as_slice().into(),
        task: 42,
        state: b"asks you".as_slice().into(),
        milestone: Some(w::CopyWorkMilestone { goals: 3, landed: 1 }),
        reds: List::from_boxed(Box::new([w::CopyWorkRed { goal: 43, key: b"layout".as_slice().into() }])),
        questions: List::from_boxed(Box::new([w::CopyWorkQuestion { task: 43, number: 9, card: None }])),
        answered: 2,
        cut: true,
        title: b"A work root".as_slice().into(),
    }]));
    let encoded = answer.encode(&w::CEILINGS).unwrap();
    let mut workspace = Workspace::new();
    let mut previous = Buffer::with_capacity(4096);
    assert!(workspace.fit(&write));
    write.convert(&encoded, &mut previous, &mut workspace).unwrap();
    assert!(previous.as_slice().len() < encoded.len());
    let mut received = Buffer::with_capacity(4096);
    assert!(workspace.fit(&read));
    read.convert(previous.as_slice(), &mut received, &mut workspace).unwrap();
    let decoded = crate::decode_copy_answer(received.as_slice(), &w::CEILINGS).expect("old copy decodes");
    let [work] = decoded.started.as_slice() else { panic!("one started offer") };
    assert_eq!((work.offer, work.task, work.state.as_ref()), (3, 42, b"asks you".as_slice()));
    assert!(work.milestone.is_none());
    assert!(work.reds.is_empty());
    assert!(work.questions.is_empty());
    assert_eq!(work.answered, 0);
    assert!(!work.cut);
    assert!(work.title.is_empty());
}

#[test]
fn ways_ignored_fields_drop_and_default_across_layouts() {
    let prior = CLIENT_SCHEMA.replace(" ignored: list 8 text 480 = []", "");
    let old = schema::parse(prior.as_bytes()).expect("layout without the two fields");
    let current = schema::parse(CLIENT_SCHEMA.as_bytes()).expect("current wire");
    let old_root = old.root(b"Ways", None).unwrap();
    let current_root = current.root(b"Ways", None).unwrap();
    let to_prior = Plan::between(Mode::Read, &current, current_root, &[], &old, old_root, &[]).unwrap();
    let to_current = Plan::between(Mode::Read, &old, old_root, &[], &current, current_root, &[]).unwrap();

    let build = b"build: model extra: the deployment holds no such model";
    let review = b"review: model extra: charter reviewer's settings offer no such model";
    let way = w::OfferedWay {
        name: b"give".as_slice().into(),
        start: Some(b"change".as_slice().into()),
        inputs: List::from_boxed(Box::new([b"repository".as_slice().into(), b"priority".as_slice().into()])),
        headline: b"Give it".as_slice().into(),
        line: None,
        default: true,
        ignored: ignored(build),
        takes: List::with_capacity(0),
    };
    let mut next = way.clone();
    next.name = b"another".as_slice().into();
    next.ignored = List::with_capacity(0);
    let mut ways = w::Ways {
        state: w::WaysState::Own(w::OwnWays { revision: 3, source: b"acme/shop at 123456789abc".as_slice().into() }),
        refused: None,
        offered: List::from_boxed(Box::new([way, next])),
        ignored: ignored(review),
    };
    let encoded = ways.encode(&w::CEILINGS).unwrap();
    let mut work = Workspace::new();
    let mut prior_bytes = Buffer::with_capacity(512);
    assert!(work.fit(&to_prior));
    to_prior.convert(&encoded, &mut prior_bytes, &mut work).unwrap();
    assert_eq!(encoded.len() - prior_bytes.as_slice().len(), build.len() + review.len() + 5 * size_of::<u32>());

    let mut current_bytes = Buffer::with_capacity(512);
    assert!(work.fit(&to_current));
    to_current.convert(prior_bytes.as_slice(), &mut current_bytes, &mut work).unwrap();
    ways.ignored = List::with_capacity(0);
    ways.offered.get_mut(0).unwrap().ignored = List::with_capacity(0);
    let mut reader = Reader::new(current_bytes.as_slice());
    assert_eq!(w::Ways::decode(&w::CEILINGS, &mut reader), Ok(ways));
    assert!(reader.is_empty());
}

#[test]
#[expect(clippy::disallowed_macros, reason = "allocate each maximal file on the heap in the codec test")]
fn documents_reads_and_answers_round_trip_at_the_frozen_version() {
    let limits = &w::CEILINGS;
    for read in [
        w::Read::DocumentsShow(w::DocumentsShowRead { task: 7, at: None }),
        w::Read::DocumentsShow(w::DocumentsShowRead { task: 7, at: Some(b"0123456789ab".as_slice().into()) }),
        w::Read::DocumentsVersions(w::DocumentsVersionsRead { task: 7, page: 2 }),
        w::Read::TaskDetails(w::TaskDetailsRead { task: 7 }),
    ] {
        let request = w::Reading { read };
        let encoded = crate::reading(&request);
        assert_eq!(crate::decode_reading(&encoded, limits), Some(request));
    }
    let mut files = List::with_capacity(4);
    for name in [b"a.md", b"b.md", b"c.md", b"d.md"] {
        files
            .push(w::LinkedDocument {
                name: name.as_slice().into(),
                bytes: vec![0x80; 65_536].into_boxed_slice(),
                link: skein_lib::bytes::concat(&[b"https://github.com/some/docs/blob/0123456789ab/", name]),
            })
            .unwrap();
    }
    for result in [
        w::DocumentsShown::Version(w::DocumentsVersion { commit: [5; 32], kept: true, files }),
        w::DocumentsShown::Refused(w::DocumentsRefusal { words: b"forge timed out".as_slice().into() }),
    ] {
        let answer = w::DocumentsShowAnswer { result };
        let bytes = answer.encode(limits).unwrap();
        assert!(bytes.len() < 1_048_576, "the whole version fits one client document");
        let mut reader = Reader::new(&bytes);
        assert_eq!(w::DocumentsShowAnswer::decode(limits, &mut reader).unwrap(), answer);
        assert!(reader.is_empty());
    }
    for result in [
        w::DocumentsListed::Page(w::DocumentsVersionsPage {
            commits: List::from_boxed(Box::new([w::DocumentsCommit {
                commit: [6; 32],
                time: 91,
                subject: b"Design".as_slice().into(),
            }])),
            more: true,
        }),
        w::DocumentsListed::Refused(w::DocumentsRefusal { words: b"forge unavailable".as_slice().into() }),
    ] {
        let answer = w::DocumentsVersionsAnswer { result };
        let bytes = answer.encode(limits).unwrap();
        let mut reader = Reader::new(&bytes);
        assert_eq!(w::DocumentsVersionsAnswer::decode(limits, &mut reader).unwrap(), answer);
        assert!(reader.is_empty());
    }
    let answer = w::TaskDetailsAnswer {
        copy: None,
        documents: Some(w::DocumentsSummary {
            unsaved_holding: None,
            reference: b"refs/temper/1/d7".as_slice().into(),
            head: Some([6; 32]),
            saved: Some(w::CopySaved { at: 91, outcome: w::CopySaveOutcome::Landed }),
        }),
    };
    let bytes = answer.encode(limits).unwrap();
    let mut reader = Reader::new(&bytes);
    assert_eq!(w::TaskDetailsAnswer::decode(limits, &mut reader).unwrap(), answer);
    assert!(reader.is_empty());
}

// The batch's bounds (temper/docs/design/client/forge/records.md, 13).
const BATCH_FILES: u32 = 62;
const BATCH_PATH_BYTES: usize = 256;
const BATCH_TEXT_BYTES: usize = 16_609;
const WAY_NAME_BYTES: usize = 32;

fn batch_file(text: Box<[u8]>) -> w::BatchFile {
    w::BatchFile { path: Box::new([b'p'; BATCH_PATH_BYTES]), text }
}

fn write_ways_request(offer: List<Box<[u8]>>, default: Option<Box<[u8]>>, files: List<w::BatchFile>) -> w::Requesting {
    const PROJECT: u32 = 18;
    w::Requesting {
        request: w::Request::WriteWays(w::WriteWays {
            batch: w::WaysBatchRead { project: PROJECT, offer, default, files },
        }),
    }
}

#[test]
fn write_ways_at_its_bound_fits_the_family_request() {
    // jig's carried family request ceiling, and Requesting's version and request tag.
    const FAMILY_REQUEST: u64 = 1_048_576;
    const REQUEST_HEAD: u64 = 2 + 1;
    let limits = &w::CEILINGS;
    let mut offer: List<Box<[u8]>> = List::with_capacity(limits.ways_batch_read_offer);
    for _ in 0..limits.ways_batch_read_offer {
        offer.push(Box::new([b'w'; WAY_NAME_BYTES])).unwrap();
    }
    let default = Some(Box::<[u8]>::from([b'w'; WAY_NAME_BYTES]));
    let mut files = List::with_capacity(BATCH_FILES);
    for _ in 0..BATCH_FILES {
        files.push(batch_file(skein_lib::bytes::zeroed(BATCH_TEXT_BYTES))).unwrap();
    }
    let request = write_ways_request(offer, default, files);
    let bound = w::Requesting::encoded_bound(limits).unwrap();
    assert!(bound < FAMILY_REQUEST, "Requesting's bound is {bound} bytes");
    let bytes = request.encode(limits).unwrap();
    let size = u64::try_from(bytes.len()).unwrap();
    assert_eq!(size, w::WriteWays::encoded_bound(limits).unwrap() + REQUEST_HEAD);
    assert!(size <= bound);
    assert_eq!(crate::decode_requesting(&bytes, limits), Some(request));
}

#[test]
fn write_ways_refuses_a_file_one_byte_past_its_bound() {
    let limits = &w::CEILINGS;
    let request =
        write_ways_request(List::with_capacity(0), None, List::from_boxed(Box::new([batch_file(Box::new([]))])));
    let bytes = request.encode(limits).unwrap();
    // The empty file text is last: replace its length and supply all the claimed bytes.
    let text = skein_lib::bytes::zeroed(BATCH_TEXT_BYTES + 1);
    let mut peer = Writer::new(bytes.len() + text.len());
    peer.put(&bytes[..bytes.len() - size_of::<u32>()]).unwrap();
    peer.put(&u32::try_from(text.len()).unwrap().to_be_bytes()).unwrap();
    peer.put(&text).unwrap();
    assert_eq!(
        w::Requesting::decode(limits, &mut Reader::new(&peer.finish())).unwrap_err(),
        w::Problem { path: w::paths::BATCH_FILE_TEXT, reason: skein_codec::Reason::Bound },
    );
}

#[test]
fn write_ways_refuses_one_file_past_the_count_bound() {
    let limits = &w::CEILINGS;
    let request = write_ways_request(List::with_capacity(0), None, List::with_capacity(0));
    let bytes = request.encode(limits).unwrap();
    // Replace the empty list's count and supply a complete file for each entry.
    let count = BATCH_FILES + 1;
    let file = batch_file(Box::new([])).encode(limits).unwrap();
    let mut peer = Writer::new(bytes.len() + usize::try_from(count).unwrap() * file.len());
    peer.put(&bytes[..bytes.len() - size_of::<u32>()]).unwrap();
    peer.put(&count.to_be_bytes()).unwrap();
    for _ in 0..count {
        peer.put(&file).unwrap();
    }
    assert_eq!(
        w::Requesting::decode(limits, &mut Reader::new(&peer.finish())).unwrap_err(),
        w::Problem { path: w::paths::WAYS_BATCH_READ_FILES, reason: skein_codec::Reason::Bound },
    );
}

#[test]
fn write_ways_and_its_refusal_round_trip_whole() {
    let limits = &w::CEILINGS;
    let request = write_ways_request(
        List::from_boxed(Box::new([b"quick".as_slice().into()])),
        Some(b"quick".as_slice().into()),
        List::from_boxed(Box::new([w::BatchFile {
            path: b".temper/ways/quick.toml".as_slice().into(),
            text: Box::new([0xff]),
        }])),
    );
    let bytes = request.encode(limits).unwrap();
    assert_eq!(crate::decode_requesting(&bytes, limits), Some(request));
    let answer = w::Answer {
        outcome: w::Outcome::WaysRefused(w::WaysRefused {
            faults: List::from_boxed(Box::new([
                b".temper/ways/quick.toml: malformed".as_slice().into(),
                b".temper/: batch fault".as_slice().into(),
            ])),
            past: 3,
        }),
    };
    let bytes = answer.encode(limits).unwrap();
    let mut reader = Reader::new(&bytes);
    assert_eq!(w::Answer::decode(limits, &mut reader), Ok(answer));
    assert!(reader.is_empty());
}

#[test]
fn copy_changes_reads_and_answers_round_trip_at_the_frozen_version() {
    let limits = &w::CEILINGS;
    for (since, path, diff) in
        [(w::CopySince::Base, None, false), (w::CopySince::Turn, Some(b"src/\xff.rs".as_slice().into()), true)]
    {
        let request = w::Reading { read: w::Read::CopyChanges(w::CopyChangesRead { task: 71, since, path, diff }) };
        let encoded = crate::reading(&request);
        assert_eq!(crate::decode_reading(&encoded, limits), Some(request));
    }
    // The largest shape stays within one client document, including the former path of each rename.
    let path = skein_lib::bytes::zeroed(4096);
    let mut files = List::with_capacity(64);
    for _ in 0_u32..64 {
        files
            .push(w::CopyChangedFile {
                path: path.clone(),
                change: w::CopyFileChange::Renamed(w::CopyRenamed { from: path.clone() }),
                lines: w::CopyLines::Counted(w::CopyLineCounts { added: 0, removed: 0 }),
            })
            .unwrap();
    }
    for result in [
        w::CopyChangesShown::Changes(w::CopyChanges {
            from: [2; 32],
            to: [3; 32],
            files,
            cut: Some(path.clone()),
            diff: skein_lib::bytes::zeroed(262_144),
            diff_cut: Some(path),
        }),
        w::CopyChangesShown::Refused(w::CopyChangesRefusal { words: b"forge timed out".as_slice().into() }),
    ] {
        let answer = w::CopyChangesAnswer { result };
        let bytes = answer.encode(limits).unwrap();
        assert!(bytes.len() < 1_048_576);
        let mut reader = Reader::new(&bytes);
        assert_eq!(w::CopyChangesAnswer::decode(limits, &mut reader).unwrap(), answer);
        assert!(reader.is_empty());
    }
}
