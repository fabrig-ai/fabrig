//! Shared setup items (temper/docs/design/client/view-crates.md, 3.3).
use crate::{
    bindings::Bindings,
    look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use skein_ui::{Builder, Role, Run, phrases::Hole};
use temper_client_domain::{
    Address, Domain,
    pages::{
        Act,
        how::{self, Head},
    },
};

pub(crate) struct Intro {
    pub(crate) heading: Box<[u8]>,
    pub(crate) lede: Box<[u8]>,
    pub(crate) optional: bool,
}

pub(crate) fn head(root: &Domain, w: &Words, project: u32) -> Intro {
    let name = project_name(root, w, project);
    match how::parts(&how::facts(root, project)).head {
        Head::Reading => Intro {
            heading: w.say(Word::SettingsHowHeading, &[Hole::Name(name)]),
            lede: w.say(Word::HowChange, &[]),
            optional: false,
        },
        Head::Own if temper_client_domain::pages::home::project_ways_step(root, project) == Some(false) => Intro {
            heading: w.say(Word::BeginSettingsHeading, &[]),
            lede: w.say(Word::BeginSettingsLede, &[]),
            optional: true,
        },
        Head::Own => Intro {
            heading: w.say(Word::HowOwn, &[]),
            lede: w.say(Word::HowOwnLine, &[Hole::Name(name)]),
            optional: false,
        },
    }
}

#[must_use]
pub fn project_name(root: &Domain, w: &Words, project: u32) -> Box<[u8]> {
    match super::project_name(root.pages().me(root.client()), project) {
        Some(name) => name,
        None => w.say(Word::Project, &[Hole::Number(u64::from(project))]),
    }
}

pub(crate) fn ask(b: &mut Builder, root: &Domain, w: &Words, bindings: &mut Bindings, project: u32) {
    if how::parts(&how::facts(root, project)).ask {
        super::settings::button_to(
            b,
            &w.say(Word::HowAsk, &[]),
            bindings.insert(Act::Go { address: Address::Ask { project } }),
            true,
        );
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
