//! The adoption form after an answer: the same repository adopted again from its page is a new request under a
//! key of its own, whatever the first was answered, and the form is ready for it at once.
use super::fixtures;
use crate::{Event, Request, forge};
use skein_lib::{Queue, RequestEnvelope, Token};

/// The kept request's key and the attempt of the one adoption the press sent.
fn pressed(root: &mut crate::Domain) -> (skein_lib::RequestKey, Token) {
    let mut out = fixtures::form_act(root, forge::Act::Adopt);
    let (mut key, mut attempt) = (None, None);
    for _ in 0..out.len() {
        match out.pop() {
            Some(Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Save { record } },
            }) => key = Some(record.key),
            Some(Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Send { attempt: sent, .. } },
            }) => attempt = Some(sent),
            _ => {}
        }
    }
    (key.expect("the adoption is kept under a key"), attempt.expect("the adoption is sent once"))
}

fn answered(root: &mut crate::Domain, attempt: Token, answer: Option<jig_client::Answered>) {
    let limits = fixtures::limits();
    let mut out = Queue::uncapped();
    crate::step(
        root,
        &fixtures::env(&limits),
        Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Answer { attempt, envelope: RequestEnvelope::Final, answer, why: None },
            },
        },
        &mut out,
    );
}

fn fill(root: &mut crate::Domain) {
    for act in fixtures::valid_fields() {
        assert!(fixtures::form_act(root, act).is_empty());
    }
}

#[test]
fn adopting_the_same_repository_again_after_its_answer_is_a_request_of_its_own() {
    let mut root = fixtures::filled();
    let (first, attempt) = pressed(&mut root);
    answered(&mut root, attempt, Some(jig_client::Answered::Family(fixtures::adopted_bytes())));
    assert_eq!(root.forge().form().expect("the page stays").pending, None, "the answer frees the form");
    fill(&mut root);
    let (second, _) = pressed(&mut root);
    assert_ne!(first, second, "the second adoption draws its own key");
}

#[test]
fn a_press_while_the_first_is_unanswered_sends_nothing_and_the_answer_frees_the_next() {
    let mut root = fixtures::filled();
    let (_, attempt) = pressed(&mut root);
    assert!(fixtures::form_act(&mut root, forge::Act::Adopt).is_empty(), "one adoption is out at a time");
    answered(&mut root, attempt, Some(jig_client::Answered::Family(fixtures::adopted_bytes())));
    fill(&mut root);
    assert_eq!(fixtures::sends(&mut fixtures::form_act(&mut root, forge::Act::Adopt)), 1);
}
