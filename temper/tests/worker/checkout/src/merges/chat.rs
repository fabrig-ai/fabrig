//! Stories of file exchange on the same held checkout as the copy and documents.
use super::{Case, Domain, Event, Failure, Prepared, Request, Spec, Start, Token, World, merge_spec, translate};
use crate::forge::chat::Engine;
use skein_lib::sha256;
use temper_worker_domain_checkout::files::{Answer, Ask, FilesItem, HandBounds, Report, Unhand, WaitingFile};

const RECEIVED: &[u8] = b"received-2";
const HAND: &[u8] = b"to-hand";
const PIECE: usize = 65_536;
const LONG: usize = 2 * PIECE + 3;

fn bounds() -> HandBounds {
    HandBounds { file_bytes: u32::try_from(LONG).expect("fixture bound"), files: 2, bytes: 131_175 }
}

fn waiting(number: u64, name: &[u8], content: &[u8]) -> WaitingFile {
    WaitingFile {
        number,
        name: name.into(),
        size: u32::try_from(content.len()).expect("fixture size"),
        sha256: sha256::digest(content),
    }
}

fn spec(world: &World, waiting: Box<[WaitingFile]>, hand: HandBounds) -> Spec {
    let mut spec = merge_spec(world, Case::Unchanged);
    let copy = &mut spec.repositories[0];
    copy.name = b"received".as_slice().into();
    copy.copy = true;
    copy.save.clone_from(&copy.push);
    copy.start = Start::Branch { branch: b"topic".as_slice().into() };
    spec.files = Some(Box::new(FilesItem { received: RECEIVED.into(), to_hand: HAND.into(), waiting, hand }));
    spec
}

fn begin(world: &mut World, waiting: Box<[WaitingFile]>, hand: HandBounds) -> Request {
    world.finish(Event::Prepare { client: Token::new(1), spec: spec(world, waiting, hand) }, false)
}

fn ask(request: Request) -> (Token, Ask) {
    let Request::AskFiles { hold, ask, .. } = request else { panic!("expected a file ask, got {request:?}") };
    (hold, ask)
}

fn respond(world: &mut World, hold: Token, answer: Answer) -> Request {
    world.finish(Event::FilesAnswered { hold, answer }, false)
}

fn prepared(request: Request) -> Prepared {
    let Request::Prepared { prepared, .. } = request else { panic!("expected a prepare terminal, got {request:?}") };
    prepared
}

fn ready(request: Request) -> Token {
    let Prepared::Ready { workspace, .. } = prepared(request) else { panic!("prepare succeeded") };
    workspace
}

fn empty_prepare(world: &mut World, hand: HandBounds) -> Token {
    let (hold, tell) = ask(begin(world, Box::new([]), hand));
    assert_eq!(tell, Ask::Received { numbers: Box::new([]) });
    ready(respond(world, hold, Answer::Kept))
}

fn release(world: &mut World) {
    assert!(matches!(
        world.finish(Event::Release { hold: world.hold.expect("held") }, false),
        Request::Released { .. }
    ));
}

fn directory(workspace: Token, name: &[u8]) -> Vec<u8> {
    [translate::dir(workspace).as_slice(), b"/", name].concat()
}

fn path(workspace: Token, dir: &[u8], name: &[u8]) -> Vec<u8> {
    [directory(workspace, dir).as_slice(), b"/", name].concat()
}

fn hand(world: &mut World) -> Request {
    world.finish(Event::HandFiles { hold: world.hold.expect("held") }, false)
}

fn report(request: Request) -> Report {
    let Request::FilesHanded { report, .. } = request else { panic!("expected handing terminal, got {request:?}") };
    report
}

fn pass(world: &mut World, engine: &mut Engine, mut request: Request) -> Request {
    while let Request::AskFiles { hold, ask, .. } = request {
        request = respond(world, hold, engine.answer(ask, None));
    }
    request
}

pub fn prepares_waiting_files_in_a_warm_checkout_and_waits_for_the_tell() {
    let mut world = World::new(81, Case::Unchanged, 8);
    let workspace = empty_prepare(&mut world, bounds());
    let a = path(workspace, RECEIVED, b"a.txt");
    let b = path(workspace, RECEIVED, b"b.csv");
    let left = path(workspace, HAND, b"left");
    world.disk.write(&a, b"old");
    world.disk.write(&left, b"left by the last turn");
    release(&mut world);

    let mut engine = Engine::default();
    let bytes = vec![b'a'; LONG];
    let waiting = Box::new([waiting(8, b"a.txt", &bytes), waiting(9, b"b.csv", b"b,c\n")]);
    engine.waiting.insert(8, bytes.clone());
    engine.waiting.insert(9, b"b,c\n".to_vec());
    let mut request = begin(&mut world, waiting, bounds());
    for (number, offset) in [(8, 0), (8, 65_536), (8, 131_072), (9, 0)] {
        let (hold, question) = ask(request);
        assert_eq!(question, Ask::WaitingPiece { number, offset });
        if number == 8 {
            assert_eq!(world.disk.content(&a), Some(b"old".as_slice()), "the old file stays until rename");
        }
        request = respond(&mut world, hold, engine.answer(question, None));
    }
    let (hold, tell) = ask(request);
    assert_eq!(tell, Ask::Received { numbers: Box::new([8, 9]) });
    assert_eq!(world.disk.content(&a), Some(bytes.as_slice()));
    assert_eq!(world.disk.content(&b), Some(b"b,c\n".as_slice()));
    let received = world.disk.tree(&directory(workspace, RECEIVED));
    assert_eq!(received.keys().map(Vec::as_slice).collect::<Vec<_>>(), [b"a.txt", b"b.csv"]);
    assert_eq!(ready(respond(&mut world, hold, engine.answer(tell, None))), workspace);
    assert_eq!(world.disk.content(&left), Some(b"left by the last turn".as_slice()));
    release(&mut world);
    assert_eq!(empty_prepare(&mut world, bounds()), workspace);
    assert_eq!(world.disk.content(&a), Some(bytes.as_slice()));
    assert!(world.disk.exists(&left));
    release(&mut world);
}

pub fn a_missing_file_skips_but_a_failed_piece_fails_prepare() {
    for case in 0..5 {
        let mut world = World::new(82, Case::Unchanged, 8);
        let workspace = empty_prepare(&mut world, bounds());
        let original = path(workspace, RECEIVED, b"same");
        world.disk.write(&original, b"original");
        release(&mut world);
        let content = vec![b'x'; PIECE + 1];
        let mut engine = Engine::default();
        engine.waiting.insert(1, content);
        engine.waiting.insert(2, Vec::new());
        let digest_content = if case == 3 { vec![b'y'; PIECE + 1] } else { engine.waiting[&1].clone() };
        let (hold, first) = ask(begin(
            &mut world,
            Box::new([waiting(1, b"same", &digest_content), waiting(2, b"empty", b"")]),
            bounds(),
        ));
        let (hold, second) = ask(respond(&mut world, hold, engine.answer(first, None)));
        let override_answer = match case {
            0 => Some(Answer::NotWaiting),
            1 => Some(Answer::Unadmitted { words: b"gone".as_slice().into() }),
            2 => Some(Answer::Unanswered),
            3 => None,
            4 => Some(Answer::Piece { bytes: Box::new([]) }),
            _ => unreachable!("five scenarios"),
        };
        let after = respond(&mut world, hold, engine.answer(second, override_answer));
        if case == 0 {
            assert_eq!(ready(pass(&mut world, &mut engine, after)), workspace);
            assert_eq!(engine.told, [vec![2]]);
            assert_eq!(world.disk.content(&path(workspace, RECEIVED, b"empty")), Some(b"".as_slice()));
        } else {
            assert!(matches!(prepared(after), Prepared::Failed { failure: Failure::Transient, .. }));
            assert_eq!(engine.told, Vec::<Vec<u64>>::new());
        }
        assert_eq!(world.disk.content(&original), Some(b"original".as_slice()));
        assert!(world.disk.tree(&directory(workspace, RECEIVED)).keys().all(|n| !n.starts_with(b".")));
        release(&mut world);
    }
}

pub fn hands_in_byte_order_and_reports_only_the_first_sixteen_left() {
    let mut world = World::new(83, Case::Unchanged, 8);
    let workspace = empty_prepare(&mut world, bounds());
    let a = path(workspace, HAND, b"a.bin");
    let b = path(workspace, HAND, b"b.txt");
    world.disk.write(&b, &[b'b'; 100]);
    world.disk.write(&a, &vec![b'a'; LONG]);
    world.disk.mkdir(&path(workspace, HAND, b"d"));
    world.disk.link(&path(workspace, HAND, b"l"), b"d");
    world.disk.write(&path(workspace, HAND, b".hidden"), b"");
    world.disk.write(&path(workspace, HAND, b"x"), &vec![0; LONG + 1]);
    let bad = [b'y', 0xff];
    world.disk.write(&path(workspace, HAND, &bad), b"");
    for number in 0..14 {
        world.disk.write(&path(workspace, HAND, format!("z{number:02}").as_bytes()), b"");
    }
    let mut engine = Engine::default();
    let start = hand(&mut world);
    let report = report(pass(&mut world, &mut engine, start));
    assert_eq!(
        engine.sent,
        [(b"a.bin".to_vec(), 0), (b"a.bin".to_vec(), 65_536), (b"a.bin".to_vec(), 131_072), (b"b.txt".to_vec(), 0)]
    );
    assert!(!world.disk.exists(&a));
    assert!(!world.disk.exists(&b));
    assert_eq!(report.unhanded.len(), 16);
    assert_eq!(report.more, 3);
    for (row, (name, why)) in report.unhanded.iter().zip([
        (b".hidden".as_slice(), Unhand::Name),
        (b"d", Unhand::NotRegular),
        (b"l", Unhand::NotRegular),
        (b"x", Unhand::TooLarge),
        (b"y?", Unhand::Name),
        (b"z00", Unhand::PastTurn),
    ]) {
        assert_eq!((&*row.name, &row.why), (name, &why));
    }
    for name in [b".hidden".as_slice(), b"d", b"l", b"x", &bad, b"z13"] {
        assert!(world.disk.exists(&path(workspace, HAND, name)));
    }
    release(&mut world);
}

pub fn a_refusal_leaves_the_file_and_no_answer_stops_entirely() {
    let mut world = World::new(84, Case::Unchanged, 8);
    let workspace = empty_prepare(&mut world, bounds());
    for name in [b"a", b"b", b"c", b"d"] {
        world.disk.write(&path(workspace, HAND, name), b"data");
    }
    let mut engine = Engine::default();
    let (hold, first) = ask(hand(&mut world));
    let words = b"chat closed".as_slice();
    let (hold, second) =
        ask(respond(&mut world, hold, engine.answer(first, Some(Answer::Unadmitted { words: words.into() }))));
    let (hold, third) = ask(respond(&mut world, hold, engine.answer(second, None)));
    let report = report(respond(&mut world, hold, engine.answer(third, Some(Answer::Unanswered))));
    assert_eq!(report.more, 0);
    assert_eq!(report.unhanded.iter().map(|row| row.name.as_ref()).collect::<Vec<_>>(), [b"a", b"c", b"d"]);
    assert_eq!(report.unhanded[0].why, Unhand::Refused { words: words.into() });
    assert_eq!(report.unhanded[1].why, Unhand::Unanswered);
    assert_eq!(report.unhanded[2].why, Unhand::Unanswered);
    assert_eq!(engine.sent, [(b"a".to_vec(), 0), (b"b".to_vec(), 0), (b"c".to_vec(), 0)]);
    assert!(!world.disk.exists(&path(workspace, HAND, b"b")));
    for name in [b"a", b"c", b"d"] {
        assert!(world.disk.exists(&path(workspace, HAND, name)));
    }
    release(&mut world);
}

pub fn interleaving(seed: u64) {
    let mut random = seed;
    let mut world = World::new(seed, Case::Unchanged, 8);
    let room_for_pieces = seed % 4 == 0;
    let hand_bounds = HandBounds {
        file_bytes: 65_538,
        files: if room_for_pieces { 1 + draw(&mut random) % 3 } else { draw(&mut random) % 4 },
        bytes: if room_for_pieces { 65_538 + draw(&mut random) % 131_076 } else { draw(&mut random) % 131_076 },
    };
    let workspace = empty_prepare(&mut world, hand_bounds);
    let mut original = Vec::new();
    for i in (0..(2 + draw(&mut random) % 7)).rev() {
        let name = format!("{i:02}").into_bytes();
        let sizes = [0, 100, PIECE - 1, PIECE, PIECE + 1, LONG];
        let size = if room_for_pieces && i == 0 {
            PIECE + 1
        } else {
            sizes[usize::try_from(draw(&mut random) % 6).expect("fixture draw")]
        };
        let content = vec![u8::try_from(i).expect("fixture file"); size];
        world.disk.write(&path(workspace, HAND, &name), &content);
        original.push((name, content));
    }
    world.disk.write(&path(workspace, RECEIVED, b"some"), b"received");
    let mut engine = Engine::default();
    let mut request = hand(&mut world);
    while let Request::AskFiles { hold, ask: Ask::Hand { ref name, size, .. }, .. } = request {
        assert!(world.disk.exists(&path(workspace, HAND, name)), "a file is present until the final acknowledgment");
        assert!(size <= hand_bounds.file_bytes);
        let fault = match draw(&mut random) % 7 {
            0 => Some(Answer::Handed),
            1 => Some(Answer::Kept),
            2 => Some(Answer::Unadmitted { words: b"no".as_slice().into() }),
            3 => Some(Answer::Unanswered),
            _ => None,
        };
        // Don't clone piece bytes: take the ask from the request answered here.
        let (_, question) = ask(request);
        request = respond(&mut world, hold, engine.answer(question, fault));
    }
    let _ = report(request);
    for (name, content) in &original {
        if let Some(kept) = engine.handed.get(name) {
            assert_eq!(kept, content);
            assert!(!world.disk.exists(&path(workspace, HAND, name)));
        } else {
            assert!(world.disk.exists(&path(workspace, HAND, name)), "only the final acknowledgment can remove a file");
            assert_eq!(world.disk.content(&path(workspace, HAND, name)), Some(content.as_slice()));
        }
    }
    assert!(engine.handed.len() <= usize::try_from(hand_bounds.files).expect("fixture bound"));
    assert!(
        engine.handed.values().map(Vec::len).sum::<usize>()
            <= usize::try_from(hand_bounds.bytes).expect("fixture bound")
    );
    release(&mut world);
    if draw(&mut random) % 2 == 0 {
        world.domain = Domain::new(&world.env.limits);
        let fresh = empty_prepare(&mut world, hand_bounds);
        assert!(world.disk.tree(&directory(fresh, RECEIVED)).is_empty());
        assert!(world.disk.tree(&directory(fresh, HAND)).is_empty());
        release(&mut world);
    }
}

fn draw(state: &mut u64) -> u32 {
    *state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    u32::try_from(*state >> 32).expect("upper half")
}
