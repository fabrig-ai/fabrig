//! Shared setup items (temper/docs/design/client/view-crates.md, 3.3).
use crate::{
    look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use skein_ui::{Builder, Role, Run, phrases::Hole};
use temper_client_domain::Domain;

#[must_use]
pub fn project_name(root: &Domain, w: &Words, project: u32) -> Box<[u8]> {
    match super::project_name(root.pages().me(root.client()), project) {
        Some(name) => name,
        None => w.say(Word::Project, &[Hole::Number(u64::from(project))]),
    }
}

pub fn text(b: &mut Builder, role: Role, words: &[u8], style: skein_ui::Style) {
    b.open(role);
    b.style(style);
    b.name(words);
    b.text(Run::Plain, words);
    b.close();
}

#[derive(Debug)]
pub enum Who {
    None,
    Code,
    Agent,
    Person,
}

pub fn chip(b: &mut Builder, words: &[u8], who: Who) {
    let style = match who {
        Who::None => look::HOW_WHO_NONE,
        Who::Code => look::HOW_WHO_CODE,
        Who::Agent => look::HOW_WHO_AGENT,
        Who::Person => look::HOW_WHO_PERSON,
    };
    text(b, Role::Text, words, style);
}
