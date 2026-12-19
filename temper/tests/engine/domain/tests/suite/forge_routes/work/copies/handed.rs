//! A chat hands files through its worker link and reads them through the store.
use super::*;
use engine::HandedFileResult;
use jig_domain_core::reads::{Answer as TaskAnswer, Why};
use sha2::{Digest, Sha256};
use temper_engine_domain_world::{forge_routes::box_limits, starting::stock_defaults};

const PIECE: usize = 65_536;
const SIZE: usize = 150_000;
const READ: ReplyTo = ReplyTo::new(Token::new(0x4850));
const NEXT: u8 = COPY_START + 1;
const NAME: &[u8] = b"a.bin";
const NAME_WORDS: &[u8] =
    b"a file's name is 1 to 128 bytes of UTF-8, with no '/' or control character, not starting with '.'";
const ORDER: &[u8] = b"a piece out of order";
const ATTEMPT: &[u8] = b"only the chat's live attempt may hand files";
const TURN: &[u8] = b"past this turn's 2 files and 327680 bytes";

fn chat() -> (World, engine::Assignment) {
    let mut limits = box_limits();
    let small = temper_limits_fixtures::small().forge;
    limits.forge.chat_file_bytes = small.chat_file_bytes;
    limits.forge.chat_hand_files = small.chat_hand_files;
    limits.forge.chat_hand_bytes = small.chat_hand_bytes;
    limits.forge.chat_kept_files = small.chat_kept_files;
    limits.forge.chat_kept_bytes = small.chat_kept_bytes;
    let mut home = World::configured_stock_limits(&stock_defaults(), &stock::box_model(), &limits);
    home.fake_env.limits.limits.files = 16;
    home.fake_env.limits.limits.content_bytes = 2048;
    let (mut world, task) = start_watched_chat_in(adopted(home));
    let run = first_turn(&mut world, task);
    (world, run)
}

fn hash(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

struct File {
    name: &'static [u8],
    bytes: Box<[u8]>,
    sha256: [u8; 32],
}

impl File {
    fn new(name: &'static [u8], length: usize, byte: u8) -> Self {
        let bytes = vec![byte; length].into_boxed_slice();
        let sha256 = hash(&bytes);
        Self { name, bytes, sha256 }
    }

    fn piece(&self, from: usize) -> wire::HandPiece {
        let size = self.bytes.len();
        wire::HandPiece {
            name: self.name.into(),
            size: u32::try_from(size).expect("test file size fits"),
            sha256: self.sha256,
            offset: u32::try_from(from).expect("test offset fits"),
            bytes: self.bytes[from..size.min(from + PIECE)].into(),
        }
    }
}

fn hand(world: &mut World, task: u64, attempt: u64, piece: wire::HandPiece) -> wire::Answer {
    world.ask_worker((CHANNEL, task, attempt), &wire::Ask::Hand(piece)).expect("the hand gets a typed answer")
}

fn piece(world: &mut World, run: &engine::Assignment, file: &File, offset: usize) -> wire::Answer {
    hand(world, run.task, run.attempt, file.piece(offset))
}

fn handed(number: u64) -> wire::Answer {
    wire::Answer::Handed(wire::Handed { number })
}

fn refuse(words: &[u8]) -> wire::Answer {
    wire::Answer::Unadmitted(wire::Unadmitted { words: words.into() })
}

fn keep(world: &mut World, run: &engine::Assignment, file: &File, number: u64) {
    let mut from = 0;
    loop {
        let answer = piece(world, run, file, from);
        from += PIECE;
        if from >= file.bytes.len() {
            assert_eq!(answer, handed(number));
            break;
        }
        assert_eq!(answer, wire::Answer::Kept);
    }
}

fn kept(world: &World, task: u64) -> Vec<&forge_top::HandedFileRecord> {
    world
        .store
        .rows
        .values()
        .filter_map(|row| match row {
            Record::Forge { row } => match row.as_ref() {
                forge_top::Stored::HandedFile(file) if file.task == task => Some(file),
                _ => None,
            },
            Record::Core(_) => None,
        })
        .collect()
}

fn pieces(world: &World, task: u64, number: u64) -> Vec<&[u8]> {
    world
        .store
        .rows
        .values()
        .filter_map(|row| match row {
            Record::Forge { row } => match row.as_ref() {
                forge_top::Stored::HandedPiece { task: owner, number: file, piece, .. }
                    if *owner == task && *file == number =>
                {
                    Some(piece.bytes.as_ref())
                }
                _ => None,
            },
            Record::Core(_) => None,
        })
        .collect()
}

fn request(world: &mut World, task: u64, number: u64, from: u32, reply: ReplyTo) {
    world.send(engine::Event::Party(engine::PartyInput::ForgeRead {
        reply,
        sign_in: world.signed_in.expect("reader signed in"),
        scope: ApplicationScope::Project(PROJECT),
        query: engine::ForgeRead::HandedFile { task, number, from },
    }));
}

fn read(world: &mut World, task: u64, number: u64, from: usize) -> Result<HandedFileResult, Why> {
    request(world, task, number, u32::try_from(from).expect("file offset"), READ);
    answer(world, &READ)
}

fn answer(world: &mut World, reply: &ReplyTo) -> Result<HandedFileResult, Why> {
    for _ in 0..BOUND {
        if let Some(index) = world.handed_file_reads.iter().position(|(to, _)| to == reply) {
            return Ok(world.handed_file_reads.remove(index).1);
        }
        if let Some(index) = world.reads.iter().position(|(to, _)| to == reply) {
            let (_, answer) = world.reads.remove(index);
            let TaskAnswer::None(why) = answer else { panic!("expected a refusal: {answer:?}") };
            return Err(why);
        }
        world.tick();
    }
    panic!("no handed file answer for {reply:?}");
}

fn expected_piece(file: &File, from: usize) -> HandedFileResult {
    let len = file.bytes.len();
    let end = ((from / PIECE + 1) * PIECE).min(len);
    HandedFileResult::Piece(engine::HandedFilePiece {
        name: file.name.into(),
        size: u32::try_from(len).expect("test file size"),
        sha256: file.sha256,
        from: u32::try_from(from).expect("test offset"),
        bytes: file.bytes[from..end].into(),
    })
}

#[test]
fn handed_bytes_stay_whole_across_restart_and_read_from_the_requested_offset() {
    let (mut world, run) = chat();
    let file = File::new(NAME, SIZE, 0x5c);
    assert_eq!(piece(&mut world, &run, &file, 0), wire::Answer::Kept);
    assert_eq!(piece(&mut world, &run, &file, PIECE), wire::Answer::Kept);
    assert_eq!(read(&mut world, run.task, 1, 0), Ok(HandedFileResult::Unknown), "a file is kept only whole");
    assert_eq!(piece(&mut world, &run, &file, PIECE * 2), handed(1));

    let incoming = File::new(b"b.bin", SIZE, 0xf2);
    assert_eq!(piece(&mut world, &run, &incoming, 0), wire::Answer::Kept);
    world.crash_restart(1);
    world.sign_in();
    assert_eq!(piece(&mut world, &run, &incoming, PIECE), refuse(ORDER));
    for from in [0, 7, PIECE, PIECE * 2, SIZE] {
        assert_eq!(read(&mut world, run.task, 1, from), Ok(expected_piece(&file, from)));
    }
    assert_eq!(read(&mut world, run.task, 1, SIZE + 1), Ok(HandedFileResult::Unknown));
    assert_eq!(read(&mut world, run.task, 2, 0), Ok(HandedFileResult::Unknown));
    keep(&mut world, &run, &incoming, 2);
    world.close();
}

#[test]
fn a_closing_chat_refuses_hands_and_its_release_erases_kept_files() {
    let (mut world, run) = chat();
    let file = File::new(NAME, 2, 0xcc);
    keep(&mut world, &run, &file, 1);
    watch::start_close(&mut world, run.task);
    assert!(live_task(&world, run.task).grace.is_some());
    let words = format!("chat {} is closed", run.task);
    assert_eq!(piece(&mut world, &run, &file, 0), refuse(words.as_bytes()));
    jump(&mut world, 5);
    goal_landing::finish_run(
        &mut world,
        &run,
        tasks::TaskResult::Report { raised: Box::new([]), words: b"Finished".as_slice().into() },
    );
    for _ in 0..BOUND {
        if world.root.forge().copy(run.task).is_none() {
            break;
        }
        world.tick();
    }
    world.drain_cut();
    assert!(world.root.forge().copy(run.task).is_none());
    assert_eq!(kept(&world, run.task), [] as [&forge_top::HandedFileRecord; 0]);
    assert_eq!(pieces(&world, run.task, 1), [] as [&[u8]; 0]);
    world.close();
}

pub(crate) fn seeded_hands(seed: u64) -> [bool; 8] {
    use skein_lib::Rng;
    const ACTIONS: u64 = 8;
    const STEPS: u8 = 24;
    let (mut world, mut run) = chat();
    let mut random = Rng::new(seed + 810);
    let mut covered = [false; 8];
    let file = File::new(NAME, PIECE + 3, 0x96);
    let tiny = File::new(b"tiny", 1, 0x42);
    let (mut last, mut pending) = (0, false);
    // Close cuts a different prefix of the interleaving for each seed.
    let close_at = STEPS - u8::try_from(random.below(8)).expect("within eight steps");
    for step in 0..close_at {
        let action = usize::try_from(random.below(ACTIONS)).expect("bounded action");
        covered[action] = true;
        let accepted = match action {
            0 => {
                pending = piece(&mut world, &run, &file, 0) == wire::Answer::Kept;
                None
            }
            1 => {
                let answer = piece(&mut world, &run, &file, PIECE);
                assert_eq!(answer, if pending { handed(last + 1) } else { refuse(ORDER) });
                let landed = pending.then_some(&file);
                pending = false;
                landed
            }
            2 => {
                if last == 0 {
                    assert_eq!(read(&mut world, run.task, 1, 0), Ok(HandedFileResult::Unknown));
                } else if let Some(row) = world.root.forge().handed_file(run.task, last) {
                    let file = if row.name.as_ref() == NAME { &file } else { &tiny };
                    read_whole(&mut world, run.task, last, file);
                }
                None
            }
            3 => {
                world.crash_restart(seed + u64::from(step));
                world.sign_in();
                pending = false;
                None
            }
            4 => {
                reply(&mut world, &run, engine::Parts::none());
                run = say(&mut world, run.task, NEXT + step);
                pending = false;
                None
            }
            5 => {
                assert_eq!(hand(&mut world, run.task, run.attempt + 1, tiny.piece(0)), refuse(ATTEMPT));
                None
            }
            6 => {
                let malformed = wire::HandPiece { name: b".bad".as_slice().into(), ..tiny.piece(0) };
                assert_eq!(hand(&mut world, run.task, run.attempt, malformed), refuse(NAME_WORDS));
                pending = false;
                None
            }
            7 => {
                let answer = piece(&mut world, &run, &tiny, 0);
                assert!(answer == refuse(TURN) || answer == handed(last + 1), "{answer:?}");
                pending = false;
                (answer == handed(last + 1)).then_some(&tiny)
            }
            _ => unreachable!("bounded draw"),
        };
        if let Some(accepted) = accepted {
            last += 1;
            let row = world.root.forge().handed_file(run.task, last).expect("an answered hand is kept");
            assert_eq!(row.sha256, accepted.sha256);
            assert_eq!(hash(&pieces(&world, run.task, last).concat()), accepted.sha256);
            read_whole(&mut world, run.task, last, accepted);
        }
        let limits = world.env.limits.forge;
        let rows = kept(&world, run.task);
        assert!(rows.len() <= usize::try_from(limits.chat_kept_files).expect("kept files fit"));
        assert!(rows.iter().map(|file| file.size).sum::<u32>() <= limits.chat_kept_bytes);
        assert_eq!(copy(&world, run.task).handed_files, last, "only a keep issues a number");
    }
    cancel_task(&mut world, run.task);
    assert_eq!(kept(&world, run.task), [] as [&forge_top::HandedFileRecord; 0]);
    assert!((1..=last).all(|number| pieces(&world, run.task, number).is_empty()));
    world.close();
    covered
}

fn read_whole(world: &mut World, task: u64, number: u64, file: &File) {
    let mut received = Vec::new();
    for from in (0..file.bytes.len()).step_by(PIECE) {
        let Ok(HandedFileResult::Piece(piece)) = read(world, task, number, from) else {
            panic!("a kept file's piece at {from} loads");
        };
        assert_eq!(piece.sha256, file.sha256);
        received.extend_from_slice(&piece.bytes);
    }
    assert_eq!(hash(&received), file.sha256);
}
