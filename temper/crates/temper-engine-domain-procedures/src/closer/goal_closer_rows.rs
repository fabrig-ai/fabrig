//! What the world's goal closer tests held about the closer's refusals, hold words and report, as rows.
use super::*;
use skein_lib::{Decimal, Queue, Time, Wall, bytes};
use temper_engine_domain_forge_change as forge_change;
use temper_engine_step_kit::{change_row::change_row, goal_hold, project_charters::owned_repository, start};

const CLOSER: u64 = 11;
const GOAL: u64 = goal_hold::HOLDER;
const LANDING: u64 = 30;
const BRANCH: &[u8] = b"temper/10/g10";
const QUESTION: &[u8] = b"Two reds remain: known reds, or change the golden test's policy?";
const FORGE: u16 = 3;

fn fixture() -> (forge::Domain, Env<forge::Limits>) {
    let limits = start::limits();
    let env = Env {
        now: Time::ZERO,
        wall: Wall::EPOCH,
        limits: temper_engine_domain_settings::startup::forge_limits(&limits),
    };
    let config = forge::Config { push: None, namespace: b"root".as_slice().into(), writers: Box::new([]) };
    let mut domain = forge::Domain::new(&env.limits, 7, config, &[], &[], false).expect("bounded forge fixture");
    domain.restore_begin(env.wall);
    restore(&mut domain, &env, forge::Stored::Repository(owned_repository(FORGE)));
    (domain, env)
}

fn restore(domain: &mut forge::Domain, env: &Env<forge::Limits>, record: forge::Stored) {
    forge::step(domain, env, forge::Event::Restore { record }, &mut Queue::uncapped());
}

fn closer_row() -> forge::CloserRow {
    forge::CloserRow {
        task: CLOSER,
        goal: GOAL,
        closer: c::Closer::new(),
        making: None,
        close_changes: Box::new([]),
        catch_up_changes: Box::new([]),
        superseded: Box::new([]),
        landing_changes: Box::new([]),
        done: false,
        relay: c::relay::Relay::new(),
    }
}

/// A change of the goal's tree, ended as given, into `base` with `pull`.
fn change(task: u64, base: &[u8], pull: u64, ending: forge::Ending, title: &[u8]) -> forge::ChangeRow {
    let mut row = change_row(Some(pull));
    row.task = task;
    row.repository = skein_forge::api::Repository { forge: FORGE, repository: 1 };
    row.base = base.into();
    row.title = title.into();
    row.goal = Some(GOAL);
    row.ending = Some(ending);
    row
}

fn asking(stands: c::relay::Stands) -> forge::CloserRow {
    let mut row = closer_row();
    row.relay.open =
        Some(c::relay::Question { asker: LANDING, number: 5, step: c::Step::Land, words: QUESTION.into(), stands });
    row
}

/// `words` cut to `bound` bytes with a mark, as the engine cuts a message past its bound.
fn cut(words: &[u8], bound: usize) -> Box<[u8]> {
    let mark = "…".as_bytes();
    bytes::concat(&[bytes::utf8_prefix(words, bound.saturating_sub(mark.len())), mark])
}

fn number(value: u64) -> Decimal {
    Decimal::of(value)
}

#[test]
fn the_closers_relay_refuses_an_answer_that_does_not_name_its_question() {
    let up: u64 = 50;
    let asked = c::relay::Stands::Asked { question: up, answer: None, held: None };
    let answered =
        c::relay::Stands::Asked { question: up, answer: Some(b"Use known reds.".as_slice().into()), held: None };
    let closer = number(CLOSER);
    let nothing_open = bytes::concat(&[
        b"Task ",
        closer.as_bytes(),
        b" has no question open to you; read_task on task ",
        closer.as_bytes(),
        b" shows its questions.",
    ]);
    let wrong_number = bytes::concat(&[
        b"Question 5 is not open at task ",
        closer.as_bytes(),
        b"; its question to you is ",
        number(up).as_bytes(),
        b": ",
        QUESTION,
        b". Answer it: message target=",
        closer.as_bytes(),
        b", form=answer, question=",
        number(up).as_bytes(),
        b".",
    ]);
    let room: u32 = 4096;
    // The question standing at the closer, who answers, the question they name, the room, the refusal.
    for (open, from, named, room, expected) in [
        (closer_row(), GOAL, 1, room, Some(nothing_open.clone())),
        (asking(asked.clone()), GOAL, 5, room, Some(wrong_number.clone())),
        (asking(asked.clone()), GOAL, up, room, None),
        (asking(asked.clone()), LANDING, up, room, Some(nothing_open.clone())),
        (asking(answered), GOAL, up, room, Some(nothing_open.clone())),
        (asking(asked), GOAL, 5, 60, Some(cut(&wrong_number, 60))),
    ] {
        let (mut domain, env) = fixture();
        restore(&mut domain, &env, forge::Stored::Closer(open.clone()));
        let refusal = crate::relay::refused_answer(&domain, from, CLOSER, named, room);
        assert_eq!(refusal, expected, "{:?} answered by {from} naming {named}", open.relay.open);
    }
}

#[test]
fn a_hold_names_the_ended_step_and_counts_its_attempts_against_the_projects_bound() {
    let (mut domain, env) = fixture();
    let context = goal_hold::holder(Box::new([]));
    let bound = b"3"; // The stock bound, where the project's landing settings say none.
    let mut row = closer_row();
    row.close_changes = Box::new([20, 21, 22]);
    row.landing_changes = Box::new([30, 31, 32, 33]);
    for task in [20, 21, 22, 30, 31, 32, 33] {
        let ended = change(task, b"main", 40_u64.saturating_add(task), forge::Ending::Cancelled, b"Step");
        restore(&mut domain, &env, forge::Stored::Change(Box::new(ended)));
    }
    // The ended step, the attempts of its own kind that ended, the words.
    for (step, held, count, expected) in [
        (
            c::Step::Close,
            22,
            b"3",
            b"the close step's change T22 ended cancelled; attempts ended without landing: ".as_slice(),
        ),
        (c::Step::Land, 32, b"4", b"the landing T32 ended cancelled; attempts ended without landing: ".as_slice()),
    ] {
        let hold = c::Hold::ClosingStep { step, change: held };
        let words = view::hold_words(&context, &domain, &env.limits, &row, hold, false, 3);
        assert_eq!(words, bytes::concat(&[expected, count, b", the project's bound ", bound]));
    }
    // A close change superseded by new work is not counted.
    row.superseded = Box::new([20]);
    let hold = c::Hold::ClosingStep { step: c::Step::Close, change: 22 };
    let words = view::hold_words(&context, &domain, &env.limits, &row, hold, false, 3);
    let expected =
        b"the close step's change T22 ended cancelled; attempts ended without landing: 2, the project's bound 3";
    assert_eq!(words.as_ref(), expected.as_slice());
}

#[test]
fn a_closers_close_request_and_report_name_what_landed_and_what_ended_without_landing() {
    let (mut domain, env) = fixture();
    let context = goal_hold::holder(Box::new([]));
    let merge = [7; 32];
    let mut first = change(9, BRANCH, 41, forge::Ending::Landed, b"First");
    first.report = b"Built it.\n## Left:\nOne item".as_slice().into();
    let mut landing = change(LANDING, b"main", 50, forge::Ending::Landed, b"TITLE");
    landing.change.state = forge_change::State::Cleared { merge };
    let mut row = closer_row();
    row.close_changes = Box::new([20]);
    row.landing_changes = Box::new([LANDING]);
    row.closer.landing = Some(LANDING);
    let mut keep = |row: forge::ChangeRow| restore(&mut domain, &env, forge::Stored::Change(Box::new(row)));
    keep(first);
    keep(change(10, BRANCH, 0, forge::Ending::Cancelled, b"Cancelled"));
    keep(change(12, BRANCH, 42, forge::Ending::Landed, b"Third"));
    keep(change(20, BRANCH, 43, forge::Ending::Landed, b"Settle goal"));
    keep(landing);
    keep(change(31, b"main", 51, forge::Ending::Landed, b"Repair main"));
    let request = view::close_request(&context, &domain, &row, BRANCH);
    let goal = number(GOAL);
    assert_eq!(
        request,
        bytes::concat(&[
            b"{\"version\":1,\"goal\":",
            goal.as_bytes(),
            b",\"changes\":[{\"task\":9,\"landed\":true},{\"task\":10,\"landed\":false},{\"task\":12,\"landed\":true}]}",
        ]),
        "the close request lists the goal's own changes into its branch, not the close, the landing or main's repair"
    );
    let report = view::report(&context, &domain, &row, b"TITLE", Some(BRANCH));
    let landed = |task: u64, title: &[u8], pull: u64, branch: &[u8], left: Option<Box<[u8]>>| c::Landed {
        task,
        title: title.into(),
        pull,
        branch: branch.into(),
        left,
    };
    assert_eq!(
        report,
        c::Report {
            concluded: None,
            goal: GOAL,
            title: b"TITLE".as_slice().into(),
            landed: Box::new([
                landed(9, b"First", 41, BRANCH, Some(b"## Left:\nOne item".as_slice().into())),
                landed(12, b"Third", 42, BRANCH, None),
                landed(20, b"Settle goal", 43, BRANCH, None),
                landed(31, b"Repair main", 51, b"main", None),
            ]),
            unlanded: Box::new([c::Unlanded {
                task: 10,
                title: b"Cancelled".as_slice().into(),
                why: c::Why::Cancelled
            }]),
            goal_asked: None,
            goal_left: None,
            landing: c::Landing::Landed {
                pull: 50,
                base: b"main".as_slice().into(),
                commit: forge::commit_text(&merge),
                repairs: Box::new([]),
                resolutions: Box::new([]),
            },
            // Each pull merged into main, the landing's before the repair's, each to quote its CI selection.
            selections: Box::new([c::Selection { pull: 50, line: None }, c::Selection { pull: 51, line: None }]),
            goal_finish: None,
        }
    );
}

#[test]
fn a_question_dropped_with_its_asker_says_so_cut_at_the_message_bound() {
    use forge::relay_route::left_words;
    let open = bytes::concat(&[b"Task 9 ended with its question 4 open; it reached no one: ", QUESTION]);
    let answered = bytes::concat(&[b"Task 9 ended; your answer to its question 4 goes no further: ", QUESTION]);
    // Whether the answer had been given, the room, the words.
    for (given, room, expected) in [
        (false, 4096, open.clone()),
        (true, 4096, answered.clone()),
        (false, 60, cut(&open, 60)),
        (true, 60, cut(&answered, 60)),
    ] {
        assert_eq!(left_words(9, 4, QUESTION, given, room), expected, "answer given {given}, room {room}");
    }
}
