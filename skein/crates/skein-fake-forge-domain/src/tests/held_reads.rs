//! A commit's file-read cue (skein/docs/design/testing/fakes/forge.md, 2.3).

use super::*;

const CUE: &[u8] = b".fake-forge/reads";
const HELD: &[u8] = b"held.txt";
const OTHER: &[u8] = b"other.txt";
const BODY: &[u8] = b"contents";
const HOLD: Duration = Duration::from_secs(7);
const DRAWN: Duration = Duration::from_secs(1);

fn configuration() -> Config {
    Config { held_reads: Some(copy_of(CUE)), ..calm() }
}

fn seeded(mut config: Config, cue: Option<&[u8]>) -> Harness {
    config.limits.name_bytes = u32::try_from(CUE.len()).expect("cue path fits");
    let tree = match cue {
        Some(cue) => files(&[(HELD, BODY), (OTHER, BODY), (CUE, cue)]),
        None => files(&[(HELD, BODY), (OTHER, BODY)]),
    };
    Harness::with(config, Setup { tree, ..setup() })
}

fn file(path: &[u8]) -> Op {
    read(Read::File { commit: FIRST, path: copy_of(path) })
}

#[test]
fn a_held_read_answers_on_its_own_timer() {
    let mut h = seeded(configuration(), Some(b"7s held.txt"));
    let head = h.commit(FIRST, &[(CUE, b"2s held.txt")]);
    assert_eq!(h.push(ENGINE, MAIN, head), Ok(Answer::Pushed(Pushed::Pushed)));
    h.settle();
    let token = Token::new(99);
    let start = h.env.now;
    let event =
        Event::Call { reply_to: ReplyTo::new(token), user: PERSON, repository: copy_of(REPOSITORY), op: file(HELD) };
    step(&mut h.domain, &h.env, event, &mut h.out);
    assert!(h.out.is_empty());

    assert_eq!(h.ok(PERSON, file(OTHER)), Answer::File(copy_of(BODY)));
    assert_eq!(h.env.now, start.saturating_add(DRAWN));
    assert_eq!(h.domain.calls(), 1, "the held read is still in flight");
    let due = start.saturating_add(HOLD);
    h.until(Time::from_nanos(due.as_nanos().saturating_sub(1)));
    assert!(h.answered.is_empty(), "the read has not answered early");
    assert_eq!(h.domain.next_deadline(), Some(due));

    h.env.now = due;
    fire(&mut h.domain, &h.env, &mut h.out);
    let Some(Request::Reply { to, result }) = h.out.pop() else { panic!("the held read answers at its deadline") };
    assert_eq!((to.into_token(), result), (token, Ok(Answer::File(copy_of(BODY)))));
    assert!(h.out.is_empty());
}

#[test]
fn only_the_first_matching_line_of_an_admitted_cue_holds() {
    let limit = LIMITS.content_bytes;
    let above = limit.checked_add(1).unwrap();
    let at_limit = b"7s held.txt\nother malformed line";
    let above_limit = b"7s held.txt\nother malformed line!";
    assert_eq!(at_limit.len(), usize::try_from(limit).unwrap());
    assert_eq!(above_limit.len(), usize::try_from(above).unwrap());
    let cases: [(bool, Option<&[u8]>, Duration); 9] = [
        (true, Some(b"7s held.txt\n2s held.txt"), HOLD),
        (true, Some(b"seven held.txt\n7s held.txt"), HOLD),
        (true, Some(b"seven held.txt"), DRAWN),
        (true, Some(b"25h held.txt"), DRAWN),
        (true, Some(b"7s held.txt "), DRAWN),
        (true, Some(at_limit), HOLD),
        (true, Some(above_limit), DRAWN),
        (true, None, DRAWN),
        (false, Some(b"7s held.txt"), DRAWN),
    ];
    for (enabled, cue, expected) in cases {
        let config = if enabled { configuration() } else { calm() };
        let mut h = seeded(Config { limits: Limits { content_bytes: above, ..config.limits }, ..config }, cue);
        h.env.limits.limits.content_bytes = limit;
        let start = h.env.now;
        assert_eq!(h.ok(PERSON, file(HELD)), Answer::File(copy_of(BODY)));
        assert_eq!(h.env.now, start.saturating_add(expected), "{enabled}, {cue:?}");
    }
}

#[test]
fn a_held_read_keeps_the_draws_but_records_no_late_fault() {
    let config = Config { late: 1000, late_min: Duration::from_secs(20), ..configuration() };
    let cue = Some(b"7s held.txt".as_slice());
    let mut held = seeded(config.clone(), cue);
    let mut unheld = seeded(Config { held_reads: None, ..config }, cue);
    assert_eq!(held.ok(PERSON, file(HELD)), unheld.ok(PERSON, file(HELD)));
    assert_eq!(held.env.now, Time::ZERO.saturating_add(HOLD));
    assert_eq!(held.domain.tally().late, 0);
    assert_eq!(held.domain.pop_fell(), None);
    assert_eq!(unheld.domain.tally().late, 1, "the late draw hits");

    held.env.now = unheld.env.now;
    assert_eq!(held.ok(PERSON, file(OTHER)), unheld.ok(PERSON, file(OTHER)));
    assert_eq!(held.env.now, unheld.env.now, "the next draw is unchanged");
    assert_eq!(held.domain.tally().late, 1, "the unheld read reports its late fault");
}
