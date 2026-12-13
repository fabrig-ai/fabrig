//! A wire offer on the numbered ask reaches the Smith delivery terminal.
use temper_protocol_worker_wire::{self as protocol, v1};
use temper_worker_domain::{agent, wire};

fn encode(number: u32, way: &[u8], standing: bool) -> Box<[u8]> {
    protocol::answer(&v1::Answer::Offered(v1::Offered { number, way: Some(way.into()), standing }))
}

fn decode(bytes: &[u8]) -> wire::Answer {
    temper_worker_service::translate::answer(bytes, &v1::CEILINGS).expect("engine answer is on the wire")
}

pub(super) fn run(seed: u64, changed: bool) -> agent::Delivery {
    const EXITS: [&str; 4] = ["land", "milestone", "hand-it-over", "ship"];
    let at = usize::try_from(seed % 4).expect("bounded exit draw");
    let exits = [EXITS[at], EXITS[(at + 1) % EXITS.len()]];
    temper_worker_domain_world::whole::offers::deliveries(seed, exits, changed, encode, decode)
}

#[test]
fn the_offer_admission_carries_the_chats_wake_choice() {
    temper_worker_domain_world::whole::offers::wake_requests(1, encode, decode);
}

#[test]
fn a_wire_offer_reaches_the_receipt_and_smith_explains_the_standing_match() {
    use skein_fake_llm_domain::api::Part;
    use smith_agent_world::{Job, Settings, World};
    // The first delivery names milestone and has no edits; the second exit sees a changed copy.
    let answer = run(1, true);
    let agent::Delivery::Nothing(Some(why)) = &answer else { panic!("the first standing match gives host words") };
    let words = std::str::from_utf8(why.explanation()).expect("ASCII offer explanation");
    let expected = format!("nothing explanation=\"{words}\"");
    let mut smith = World::with_parent_deliveries(Settings { job: Job::MidReport, ..Settings::calm(1) });
    for _ in 0..2000 {
        assert!(!smith.drive(1), "Smith waits for the delivery answer");
        if !smith.delivery_submissions().is_empty() {
            break;
        }
    }
    let [submission] = smith.delivery_submissions() else { panic!("one mid-run delivery") };
    smith.return_delivery(submission.owner, answer).expect("the worker's terminal reaches Smith");
    smith.run(2000);
    assert!(smith.prompts().last().expect("the model received feedback").messages.iter().flat_map(|message| &message.parts).any(|part| {
        matches!(part, Part::ToolOutput { output, is_error: true, .. } if output.as_ref() == expected.as_bytes())
    }), "Smith explains why no new offer was made");
}
