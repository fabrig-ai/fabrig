//! Ordinary window selection on committed files and logs (jig/docs/design/protocol/store/transcripts.md, 3 and 6).
use jig_domain_core::TurnRecord;
use jig_protocol_store::{Event, Request, TranscriptRead, WindowPage};
use jig_protocol_store_kit::fixture_turn;
use jig_store_world::{World, root};
use skein_lib::{Rng, Token};
use skein_world::{
    sweep::{Case, cases},
    this_test,
};
use smith_protocol_channel_fixtures::transcript::responses_turn;
use std::convert::Infallible;

const SEEDS: u64 = 32;
const ROWS: u32 = 4;
const SLOT: u32 = 32;
const ORDINARY: &[u8] = b"ordinary text and encrypted replay";
const MALFORMED: &[u8] = &[0, 8, 2];
const OWNER: Token = Token::new(1);

#[test]
fn seeded_display_copies_do_not_change_the_ordinary_window_walk() -> Result<(), Case<Infallible>> {
    cases(this_test!("seeded_display_copies_do_not_change_the_ordinary_window_walk"), 0..SEEDS, |seed| {
        ordinary_walk(seed);
        Ok(())
    })
}

fn ordinary_walk(seed: u64) {
    let mut random = Rng::new(seed);
    let optional = "sum text ".repeat(1 + usize::try_from(random.below(80)).expect("bounded synthetic fixture"));
    let mut kinds = [0, 1, 2, 3];
    kinds.rotate_left(usize::try_from(random.below(u64::from(ROWS))).expect("within four turns"));
    if random.below(2) == 1 {
        kinds.reverse();
    }
    let file = seed % 2 == 0;
    let mut ordinary = world(seed, file);
    let mut archived = world(seed, file);
    let mut exact = 0;
    for (index, kind) in kinds.into_iter().enumerate() {
        let place = u32::try_from(index).expect("bounded place") + 1;
        let payload = match kind {
            0 | 1 => responses_turn(ORDINARY, "", place),
            2 => fixture_turn(1, b"older words", b"older replay", 0),
            3 => Box::from(MALFORMED),
            _ => unreachable!("four fixture kinds"),
        };
        let archived_body = if kind == 1 { responses_turn(ORDINARY, &optional, place) } else { payload.clone() };
        if kind == 1 {
            exact = u32::try_from(payload.len()).expect("bounded turn");
        }
        let commit = u64::from(place) + 1;
        assert_eq!(ordinary.commit(root::turn_commit(commit, root::LIVE, place, &payload)), Some(commit));
        assert_eq!(archived.commit(root::turn_commit(commit, root::LIVE, place, &archived_body)), Some(commit));
    }
    let rows = u32::try_from(1 + random.below(u64::from(ROWS))).expect("bounded page rows");
    // Vary both decoded bounds and physical reply room around the ordinary fit.
    let row_bytes = [exact - 1, exact, exact + 32][usize::try_from(random.below(3)).expect("three bounds")];
    let bytes = row_bytes + SLOT + u32::try_from(random.below(320)).expect("page slack");
    let reply_bytes = u64::from(exact) + random.below(384);
    let limits = WindowPage { row_bytes, bytes, turn_overhead: SLOT };
    let expected = walk(&mut ordinary, rows, Some(limits), reply_bytes);
    let got = walk(&mut archived, rows, Some(limits), reply_bytes);
    assert_eq!(got, expected, "same pages and physical continuations relative to the committed rows");
}

fn world(seed: u64, file: bool) -> World {
    if file {
        super::super::map_held::world(seed, &root::limits(), &[root::LIVE])
    } else {
        let mut world = World::new(seed);
        assert_eq!(world.commit(root::first()), Some(1));
        world
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Page {
    turns: Box<[TurnRecord]>,
    cut: Option<u32>,
    more: bool,
}

fn walk(world: &mut World, rows: u32, limits: Option<WindowPage>, bytes: u64) -> Vec<Page> {
    let mut pages = Vec::new();
    let mut after = None;
    let mut seen = 0;
    for _ in 0..ROWS {
        let events = world.request(Request::Transcript {
            owner: OWNER,
            read: TranscriptRead::Window { task: root::LIVE, attempt: 1, turn: 1, after, limits },
            rows,
            bytes,
        });
        let [Event::Turns { owner: OWNER, turns, next, cut }] = events.as_slice() else {
            panic!("window page: {events:?}")
        };
        assert!(!turns.is_empty());
        for turn in turns {
            seen += 1;
            assert_eq!(turn.turn, seen, "physical cursor neither duplicates nor skips a frame");
        }
        pages.push(Page { turns: turns.clone(), cut: *cut, more: next.is_some() });
        if let Some(next) = next {
            assert!(*next > after.unwrap_or(0));
            after = Some(*next);
        } else {
            assert_eq!(seen, ROWS);
            return pages;
        }
    }
    panic!("window must terminate");
}
