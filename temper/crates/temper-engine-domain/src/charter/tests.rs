use super::{build, messages};
use crate::{BriefBody, BriefKind, BriefSection, ForgeBriefKind};
use jig_domain_core::{brief, tasks};
use jig_domain_host::StartMessage;
use skein_lib::{Token, Wall};
use smith_domain_run::Section;
use temper_engine_step_kit::assignment::held_assignment;

fn rendered_brief(sections: Box<[BriefSection]>) -> Box<[Section]> {
    let mut assignment = held_assignment();
    assignment.sections = sections;
    build(&assignment).brief.sections
}

fn section(title: &[u8], text: &[u8]) -> Section {
    Section { title: title.into(), text: text.into() }
}

#[test]
fn a_missing_brief_read_names_why_it_is_missing() {
    for (reason, marker) in [
        (brief::GatherMissing::Failed, b"[read failed]".as_slice()),
        (brief::GatherMissing::Late, b"[read timed out]"),
        (brief::GatherMissing::Budget, b"[read exceeded limit]"),
    ] {
        let sections = rendered_brief(Box::new([BriefSection {
            kind: BriefKind::Forge(ForgeBriefKind::Home),
            body: BriefBody::Missing(reason),
        }]));
        assert_eq!(sections.as_ref(), [section(b"Home", marker)]);
    }
}

#[test]
fn a_worker_briefs_titles_and_bodies_are_text() {
    let sections = rendered_brief(Box::new([BriefSection {
        kind: BriefKind::Forge(ForgeBriefKind::Document(b"plan\xff".as_slice().into())),
        body: BriefBody::Text(b"Work\xff next.".as_slice().into()),
    }]));
    assert_eq!(sections.as_ref(), [section(b"Document plan?", b"Work? next.")]);
}

#[test]
fn a_binary_tail_is_cut_before_text_normalization() {
    let sections = rendered_brief(Box::new([BriefSection {
        kind: BriefKind::Core(brief::Core::TranscriptTail),
        body: BriefBody::Text(
            b"Text from an earlier turn in the brief.\x00More text\n\xffKept.\n\tNext.".as_slice().into(),
        ),
    }]));
    assert_eq!(sections.as_ref(), [section(b"Transcript tail", b"[earlier bytes not text, cut]\nKept.\n\tNext.")]);
}

const RECEIVER: u64 = 7;
const PERSON: u64 = 29;
const REPORTER: u64 = 19;
const QUESTION: u64 = 12;
const FINISH: u64 = 18;
const REPORT: u64 = 23;

fn word(number: u64, from: tasks::Party, kind: tasks::MessageKind, words: &[u8]) -> tasks::Word {
    tasks::Word {
        forced: false,
        number,
        from,
        kind,
        words: words.into(),
        at: Wall::EPOCH,
        hits: 1,
        eligible: true,
        each: false,
        passed: None,
    }
}

fn message(number: u64, sender: &[u8], words: &[u8], finish_requested: bool) -> StartMessage {
    StartMessage { name: Token::new(number), sender: sender.into(), words: words.into(), finish_requested }
}

#[test]
fn a_starting_inbox_preserves_word_order_and_envelopes() {
    let person = tasks::Party::Person(PERSON);
    let words = [
        word(FINISH, person, tasks::MessageKind::FinishRequested { revision: 1 }, b"Finish now."),
        word(QUESTION, person, tasks::MessageKind::Question, b"Review\xff?"),
    ];
    let seen = messages(RECEIVER, &words, usize::MAX);
    assert_eq!(
        seen.as_ref(),
        [message(FINISH, b"29", b"Finish now.", true), message(QUESTION, b"29 asks (question 12)", b"Review??", false)],
    );
}

#[test]
fn a_starting_result_reserves_raised_lines_within_sender_room() {
    let report = word(
        REPORT,
        tasks::Party::Task(REPORTER),
        tasks::MessageKind::Result(tasks::ResultKind::Report { raised: b"a\nb".as_slice().into() }),
        &[b'r'; 64],
    );
    const SENDER: &[u8] = b"19";
    const WORDS: &[u8] = b"Result from task 19:\nrrrrrrrr\n[56 bytes cut]\n\nRaised:\n- a\n- b";
    const ROOM: usize = SENDER.len() + WORDS.len();
    assert_eq!(messages(RECEIVER, &[report], ROOM).as_ref(), [message(REPORT, SENDER, WORDS, false)]);
}
