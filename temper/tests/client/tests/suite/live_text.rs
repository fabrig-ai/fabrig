//! Live text over the real wire (testing/checks.md, 3): a held prefix read again on returning to the chat, and an
//! answer longer than the engine retains followed from its start.
use jig_client_kit::harness::Until;
use skein_fake_person::{Find, Step};
use temper_client_world::fixtures;

const WRITING: &[u8] = "▍".as_bytes();
const PARTS: &[&[u8]] = &[b"QA joint prefix", b" and its full suffix."];
const WHOLE: &[u8] = b"QA joint prefix and its full suffix.";

#[test]
fn returning_to_the_chat_reads_the_held_prefix_and_its_commit() {
    // client/pages/README.md: leaving closes handles; the page watches what it shows.
    // The real-loop typist cannot follow a numbered task link inside a list row.
    let mut world = fixtures::open_world(fixtures::SEED);
    world.front().reply_in_pieces(PARTS);
    let task = fixtures::chat(world.front(), b"QA leave and return");
    let address = fixtures::chat_page(task);
    let client = world.client(fixtures::PARTY, address.clone());
    world.person(client, vec![Step::See { find: Find::text(PARTS[0]), within: fixtures::WITHIN }]);
    world.run(Until::Done);
    world.go(client, fixtures::chats_page());
    world.person(client, vec![Step::Gone { find: Find::text(WRITING), within: fixtures::WITHIN }]);
    world.run(Until::Done);
    assert!(world.front().release_reply());
    world.go(client, address);
    world.person(
        client,
        vec![
            Step::See { find: Find::text(WHOLE), within: fixtures::WITHIN },
            Step::See { find: Find::text(WRITING), within: fixtures::WITHIN },
        ],
    );
    world.run(Until::Done);
    assert!(world.front().release_reply());
    world.person(
        client,
        vec![
            Step::See { find: Find::text(WHOLE), within: fixtures::WITHIN },
            Step::Gone { find: Find::text(WRITING), within: fixtures::WITHIN },
        ],
    );
    world.run(Until::Done);
}

// Each delivery fits the wire; together these cross the engine's retained tail.
static FIRST_LONG_PIECE: [u8; 40_000] = [b'a'; 40_000];
static SECOND_LONG_PIECE: [u8; 40_000] = [b'z'; 40_000];

fn live_answer_arrives_whole(pieces: &'static [&'static [u8]]) {
    use skein_world::domain::Verdict;
    let mut world = fixtures::world_with_whole_turns(fixtures::SEED);
    world.front().reply_in_pieces(pieces);
    let task = fixtures::chat(world.front(), b"QA whole live answer");
    let client = fixtures::whole_turn_client(&mut world, task);
    world.person(client, vec![Step::See { find: Find::text(pieces[0]), within: fixtures::WITHIN }]);
    assert_eq!(world.run(Until::Done).verdict, Verdict::Passed);
    let mut whole = pieces[0].to_vec();
    for piece in &pieces[1..] {
        assert!(world.front().release_reply());
        whole.extend_from_slice(piece);
        world.person(
            client,
            vec![
                Step::See { find: Find::text(&whole), within: fixtures::WITHIN },
                Step::See { find: Find::text(WRITING), within: fixtures::WITHIN },
            ],
        );
        assert_eq!(world.run(Until::Done).verdict, Verdict::Passed);
    }
}

#[test]
fn a_live_answer_past_the_engines_retained_bytes_arrives_whole() {
    static PIECES: &[&[u8]] = &[b"QA followed from the start ", &FIRST_LONG_PIECE, &SECOND_LONG_PIECE];
    live_answer_arrives_whole(PIECES);
}
