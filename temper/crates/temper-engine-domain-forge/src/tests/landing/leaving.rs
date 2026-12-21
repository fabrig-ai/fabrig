//! A member leaves a landing, or the landing ends: its words, its place and its train.
use super::*;
use temper_engine_domain_forge_change as change;

const SINCE: u64 = 3;
const MOVED: [u8; 32] = [8; 32];

fn since() -> Wall {
    Wall::from_nanos(SINCE)
}

fn ready_member(d: &mut Domain) {
    let row = d.changes.get_mut(&fixtures::CHANGE).expect("member change");
    row.pending = None;
    row.effect = change::EffectResult::None;
    row.change.way = change::Way::Turn;
    row.change.state = change::State::Ready { head: fixtures::HEAD, ready_since: since() };
    row.change.ready_since = Some(since());
}

#[test]
fn a_members_leave_words_name_its_cause() {
    let moved = skein_lib::bytes::concat(&[b"head moved to ", &commit_text(&MOVED)]);
    let cases: [(policy::Leave, &[u8]); 4] = [
        (policy::Leave::Held, b"held"),
        (policy::Leave::Cancelled, b"cancelled"),
        (policy::Leave::HeadMoved { head: MOVED }, &moved),
        (policy::Leave::Refused { gate: 9 }, b"gate 9 refused"),
    ];
    for (why, words) in cases {
        let mut d = landing_fixture();
        let mut row = member_landing_row(61, Box::new([]));
        assert_eq!(row.landing.members[0].left, None);
        row.landing.members[0].left = Some(why);
        restore_landing(&mut d, row);
        assert_eq!(d.landing_leave_words(61, 0).as_deref(), Some(words), "{why:?}");
    }
    let mut d = landing_fixture();
    restore_landing(&mut d, member_landing_row(61, Box::new([])));
    assert_eq!(d.landing_leave_words(61, 0), None, "a member that stays has no leaving words");
}

#[test]
fn cancelling_a_landing_returns_its_member_ready_in_its_place_and_frees_its_train() {
    let mut d = landing_fixture();
    ready_member(&mut d);
    member_landing(&mut d);
    assert_eq!(d.landing_of(fixtures::CHANGE), Some(61));
    outputs(&mut d, Event::SettleEffects { task: 61, root: 61, ending: ReleaseEnding::Cancelled });
    assert_eq!(d.landing_of(fixtures::CHANGE), None);
    let row = d.change(fixtures::CHANGE).expect("member change");
    assert!(matches!(row.change.state, change::State::Ready { .. }));
    assert_eq!(row.change.ready_since, Some(since()));
    assert!(d.train_free(REPO, b"main"));
    assert_eq!(d.first_waiting(REPO, b"main", &[], env().wall), Some(fixtures::CHANGE));
    let mut next = member_landing_row(62, Box::new([]));
    next.landing.round = policy::Round::new(Box::from(b"temper/1/l62".as_slice()));
    next.landing.members[0].branch = next.landing.round.branch.clone();
    outputs(&mut d, Event::Landing { row: next });
    assert_eq!(d.landing_of(fixtures::CHANGE), Some(62), "the freed train takes the next landing");
}

#[test]
fn a_finished_landing_surrenders_its_slot_to_the_next() {
    const NEXT_CHANGE: u64 = 52;
    let mut clock = env();
    clock.limits.landings = 1;
    let mut d = landing_fixture();
    d.landing.limits.landings = 1;
    let mut finished = member_landing_row(61, Box::new([]));
    finished.landing.phase = policy::Phase::Landed;
    finished.landing.members[0].landed = Some(fixtures::HEAD);
    restore_landing(&mut d, finished);
    let mut next_change = d.changes.get(&fixtures::CHANGE).expect("member change").clone();
    next_change.task = NEXT_CHANGE;
    next_change.change.task = NEXT_CHANGE;
    next_change.pull = Some(3);
    ready_member(&mut d);
    outputs(&mut d, Event::Change { row: next_change });
    assert!(d.landing_admits(5, &[NEXT_CHANGE]).is_ok(), "a finished landing leaves room for the next");

    let mut next = member_landing_row(62, Box::new([]));
    next.landing.members[0].change = NEXT_CHANGE;
    next.landing.members[0].pull = Some(3);
    let mut out = Queue::uncapped();
    step(&mut d, &clock, Event::Landing { row: next }, &mut out);
    let requests = collected(out);
    let mut erased = false;
    for request in &requests {
        if let Request::Erase { key: Key::Landing(61) } = request {
            erased = true;
        }
    }
    assert!(erased, "the finished landing's record is erased: {requests:?}");
    assert!(d.landing(61).is_none(), "the finished landing gave up its place");
    assert!(d.landing(62).is_some());
    assert_eq!(d.landing_of(NEXT_CHANGE), Some(62));
}

#[test]
fn a_failed_landing_tells_its_landed_member_once_and_frees_the_rest_with_its_train() {
    const NEXT_CHANGE: u64 = 52;
    let mut d = landing_fixture();
    ready_member(&mut d);
    let mut waiting = d.changes.get(&fixtures::CHANGE).expect("member change").clone();
    waiting.task = NEXT_CHANGE;
    waiting.change.task = NEXT_CHANGE;
    waiting.pull = Some(3);
    outputs(&mut d, Event::Change { row: waiting });
    let mut row = member_landing_row(61, Box::new([]));
    let mut second = row.landing.members[0].clone();
    second.change = NEXT_CHANGE;
    second.pull = Some(3);
    second.unit = 1;
    second.landed = None;
    row.landing.members[0].landed = Some(fixtures::HEAD);
    row.landing.members[0].recorded = true;
    row.landing.members = Box::new([row.landing.members[0].clone(), second]);
    restore_landing(&mut d, row);
    assert_eq!(d.landing_of(NEXT_CHANGE), Some(61));
    let mut told = 0;
    // A repeat of the ending owes no more news.
    for _ in 0..2_u32 {
        for request in outputs(&mut d, Event::SettleEffects { task: 61, root: 61, ending: ReleaseEnding::Failed }) {
            told +=
                usize::from(matches!(request, Request::LandingNews { task: 61, member: 0, step: LandingNews::Landed }));
        }
    }
    assert_eq!(told, 1);
    assert_eq!(d.landing(61).expect("landing").landing.phase, policy::Phase::Cancelled);
    for member in [fixtures::CHANGE, NEXT_CHANGE] {
        assert_eq!(d.landing_of(member), None);
    }
    assert!(d.train_free(REPO, b"main"));
    assert_eq!(d.first_waiting(REPO, b"main", &[], env().wall), Some(NEXT_CHANGE), "the unlanded member waits again");
    let waiting = &d.change(NEXT_CHANGE).expect("unlanded member").change;
    assert!(matches!(waiting.state, change::State::Ready { head, ready_since }
        if head == fixtures::HEAD && ready_since == since()));
    assert_eq!(waiting.ready_since, Some(since()), "failure does not move the member to the back of the queue");
    assert!(d.landing_admits(5, &[NEXT_CHANGE]).is_ok(), "the freed train takes its next landing");
}
