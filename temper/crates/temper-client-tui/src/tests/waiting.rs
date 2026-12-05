use crate::view::waiting::{Form, tag_words};
use temper_client_domain::pages::delegation::{Kind, Tag};

const ME: u64 = 9;
const SOMEONE_ELSE: u64 = 73;
const GOAL: Tag<'_> = Tag::Way(b"goal");
const QUESTION: Tag<'_> = Tag::Question { party: ME };

#[test]
fn a_waiting_tag_takes_an_article_for_its_name() {
    for (tag, expected) in [
        (GOAL, b"a goal".as_slice()),
        (Tag::Way(b"milestone"), b"a milestone"),
        (Tag::Contract(Kind::Approval), b"an approval"),
        (Tag::Way(b"Audit"), b"an Audit"),
        (Tag::Task, b"a task"),
    ] {
        assert_eq!(tag_words(tag, None, Form::Row).as_ref(), expected);
    }
}

#[test]
fn a_waiting_question_names_who_is_to_answer() {
    for (me, expected) in
        [(Some(ME), b"your answer".as_slice()), (Some(SOMEONE_ELSE), b"an answer"), (None, b"an answer")]
    {
        assert_eq!(tag_words(QUESTION, me, Form::Row).as_ref(), expected);
    }
}

#[test]
fn a_start_line_calls_it_a_question() {
    assert_eq!(tag_words(QUESTION, Some(ME), Form::Line).as_ref(), b"a question");
}

#[test]
fn a_bare_tag_names_its_kind_without_an_article() {
    for (tag, expected) in [
        (GOAL, b"goal".as_slice()),
        (QUESTION, b"question"),
        (Tag::Contract(Kind::Report), b"report"),
        (Tag::Task, b"task"),
    ] {
        assert_eq!(tag_words(tag, Some(ME), Form::Bare).as_ref(), expected);
    }
}

#[test]
fn a_way_tag_replaces_invalid_utf8() {
    assert_eq!(tag_words(Tag::Way(b"g\xffal"), None, Form::Row).as_ref(), b"a g?al");
}
