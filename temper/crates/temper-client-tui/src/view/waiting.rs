//! A delegate's tag in the TUI (temper/docs/design/client/tui/pages/waiting.md, 3).
use alloc::boxed::Box;
use skein_lib::bytes::{concat, copy_of, is_utf8, utf8_replaced};
use temper_client_domain::pages::delegation::{Kind, Tag};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    /// After "Waiting on " and on the launchpad.
    Row,
    /// After "Started ".
    Line,
    /// In the list's tag column and after "The " in an end line.
    Bare,
}

pub(crate) fn tag_words(tag: Tag<'_>, me: Option<u64>, form: Form) -> Box<[u8]> {
    let name: &[u8] = match tag {
        Tag::Way(way) => {
            if !is_utf8(way) {
                return named(&utf8_replaced(way), form);
            }
            way
        }
        Tag::Question { party } => match form {
            Form::Row if me == Some(party) => return copy_of(b"your answer"),
            Form::Row => return copy_of(b"an answer"),
            Form::Line | Form::Bare => b"question",
        },
        Tag::Contract(kind) => match kind {
            Kind::Change => b"change",
            Kind::Report => b"report",
            Kind::Verdict => b"verdict",
            Kind::Approval => b"approval",
            Kind::Job => b"job",
        },
        Tag::Task => b"task",
    };
    named(name, form)
}

fn named(name: &[u8], form: Form) -> Box<[u8]> {
    match form {
        Form::Row | Form::Line => {
            let article: &[u8] = if let Some(first) = name.first()
                && b"aeiouAEIOU".contains(first)
            {
                b"an "
            } else {
                b"a "
            };
            concat(&[article, name])
        }
        Form::Bare => copy_of(name),
    }
}
