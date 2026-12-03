//! A session's path, bar and composer (temper/docs/design/client/pages/README.md).
use crate::{
    bindings::Bindings,
    look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use skein_ui::{Builder, Role, Run, Shortcut, State, phrases::Hole};
use temper_client_domain::{
    Address, Domain,
    pages::{self, Act, chat_name},
};

/// Where the session's path leads.
#[derive(Debug)]
pub enum Path {
    Chats,
    Ask,
    Home,
}
/// A chat retains its numbered name while the browser shows its title.
#[derive(Debug)]
pub enum Heading<'a> {
    Words(&'a [u8]),
    Refused {
        subject: &'a [u8],
        refused: jig_client::TooLarge,
    },
    Rename(&'a chat_name::ChatName),
    /// A chat's: named `whole`, "TN · TITLE"; showing `short` in a browser and `numbered`,
    /// "TN · SHORT", in the terminal; with `hint`, the whole title, where it is cut.
    Chat {
        whole: &'a [u8],
        short: &'a [u8],
        numbered: &'a [u8],
        hint: Option<&'a [u8]>,
    },
}
/// Opens the bar and its path; the caller adds its right part and closes it.
pub fn top(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    project: Option<u32>,
    path: Path,
    heading: Heading<'_>,
) {
    // Banner is a page landmark in skein-ui; this bar belongs inside the main.
    b.open(Role::Slot);
    b.style(look::SESSION_TOP);
    b.open(Role::Navigation);
    b.name(&w.say(Word::AskWhere, &[]));
    b.style(look::CRUMBS);
    let address = match path {
        Path::Chats => Address::Chats { filter: temper_client_domain::ChatsFilter::All },
        Path::Ask => Address::Ask { project: project.expect("Ask has a project") },
        Path::Home => Address::Home { project: project.expect("a new Ask has a project") },
    };
    let label = w.say(
        match path {
            Path::Chats => Word::Chats,
            Path::Ask => Word::AskTitle,
            Path::Home => Word::RailHome,
        },
        &[],
    );
    link(b, bindings, &label, address.clone(), Some(look::BACK));
    b.open(Role::Slot);
    b.style(look::TRAIL);
    match path {
        Path::Chats | Path::Ask => link(b, bindings, &label, address, None),
        Path::Home => {
            if let Some(project) = project {
                let name = match super::project_name(root.pages().me(root.client()), project) {
                    Some(name) => name,
                    None => w.say(Word::Project, &[Hole::Number(u64::from(project))]),
                };
                link(b, bindings, &name, Address::Home { project }, None);
            }
        }
    }
    b.close();
    match heading {
        Heading::Words(words) => text(b, Role::Heading { level: 1 }, words, None),
        Heading::Refused { subject, refused } => crate::common::too_large::part(b, w, subject, refused),
        Heading::Rename(name) => rename_form(b, name, pages::shown(root.pages()), w, bindings),
        Heading::Chat { whole, short, numbered, hint } => {
            b.open(Role::Heading { level: 1 });
            b.name(whole);
            if let Some(hint) = hint {
                b.hint(hint);
            }
            b.text(
                Run::Plain,
                match w.shell {
                    crate::words::Shell::Browser => short,
                    crate::words::Shell::Terminal => numbered,
                },
            );
            b.close();
        }
    }
    b.close();
}
fn rename_form(b: &mut Builder, name: &chat_name::ChatName, version: u64, w: &Words, bindings: &mut Bindings) {
    b.open(Role::Form);
    b.style(look::CHAT_RENAME);
    let label = w.say(Word::Rename, &[]);
    b.name(&label);
    b.open(Role::TextField);
    b.name(&label);
    b.state(State::SubmitsOnEnter);
    b.value(name.words(), version);
    b.focus(0);
    if name.sending() {
        b.state(State::Disabled);
    }
    b.bind(bindings.insert(Act::ChatName(chat_name::Act::Words { words: Box::default() })));
    b.close();
    if let Some(refusal) = name.refusal() {
        crate::common::chats::outcome_text(b, w, refusal, w.name_bytes);
    }
    for (word, act) in [(Word::Save, chat_name::Act::Save), (Word::Cancel, chat_name::Act::Cancel)] {
        b.open(Role::Button);
        b.name(&w.say(word, &[]));
        if name.sending() {
            b.state(State::Disabled);
        }
        let cancel = act == chat_name::Act::Cancel;
        b.bind(bindings.insert(Act::ChatName(act)));
        if cancel {
            b.shortcut(Shortcut::ESCAPE);
        }
        b.close();
    }
    b.close();
}

/// Opens the bar's right part; the caller closes it.
pub(crate) fn right(b: &mut Builder) {
    b.open(Role::Slot);
    b.style(look::SESSION_RIGHT);
}
/// Opens the shared composer form and its entry; the caller adds controls and closes it.
pub(crate) fn foot(b: &mut Builder, name: &[u8]) {
    form(b, name);
    composer(b);
}
/// Opens the shared composer form; the caller adds its lines and closes it.
pub(crate) fn form(b: &mut Builder, name: &[u8]) {
    b.open(Role::Form);
    b.name(name);
    b.style(look::SESSION_FOOT);
}
/// Opens the form's entry; the caller adds controls and closes it.
pub(crate) fn composer(b: &mut Builder) {
    b.open(Role::Slot);
    b.style(look::SESSION_COMPOSER);
}
/// Closes the entry and draws its row: hint and picker (client/pages/README.md).
pub(crate) fn foot_row(
    b: &mut Builder,
    root: &Domain,
    task: Option<&jig_client::contract::Task>,
    w: &Words,
    bindings: &mut Bindings,
    hint: Word,
) {
    b.close();
    b.open(Role::Slot);
    b.style(look::FOOT_ROW);
    b.open(Role::Paragraph);
    b.style(look::SESSION_HINT);
    if hint == Word::ChatSendResumes || hint == Word::DraftSendResumes {
        b.style(look::HINT);
    }
    let words = w.say(hint, &[]);
    b.name(&words);
    b.text(Run::Plain, &words);
    b.close();
    crate::choice::picker(b, root, task, w, bindings);
    b.close();
}

fn text(b: &mut Builder, role: Role, words: &[u8], style: Option<skein_ui::Style>) {
    b.open(role);
    if let Some(style) = style {
        b.style(style);
    }
    b.name(words);
    b.text(Run::Plain, words);
    b.close();
}
fn link(b: &mut Builder, bindings: &mut Bindings, words: &[u8], address: Address, style: Option<skein_ui::Style>) {
    crate::bindings::link(b, words, bindings.insert(Act::Go { address }));
    if let Some(style) = style {
        b.style(style);
    }
    b.text(Run::Plain, words);
    b.close();
}

pub(crate) use crate::common::chat::composer_over as over;

/// The browser bar keeps the chat's number (client/pages/README.md).
pub(crate) fn number(b: &mut Builder, w: &Words, task: u64) {
    match w.shell {
        crate::words::Shell::Browser => {
            text(b, Role::Paragraph, &w.say(Word::Chat, &[Hole::Number(task)]), Some(look::BYLINE));
        }
        crate::words::Shell::Terminal => {}
    }
}

/// A closed chat's number and what it ran on, in both shells (client/pages/README.md).
pub(crate) fn closed_number(b: &mut Builder, w: &Words, task: u64, line: Option<&[u8]>) {
    match line {
        Some(line) => text(
            b,
            Role::Paragraph,
            &w.say(Word::BylineTask, &[Hole::Number(task), Hole::Name(skein_lib::bytes::copy_of(line))]),
            Some(look::BYLINE),
        ),
        None => number(b, w, task),
    }
}

/// Send feedback beneath the composer (temper/docs/design/client/pages/README.md).
pub(crate) fn refusals(b: &mut Builder, root: &Domain, w: &Words) {
    for line in &crate::shared::composer_refusals(root, w) {
        crate::confirm::feedback(b, line);
    }
}
