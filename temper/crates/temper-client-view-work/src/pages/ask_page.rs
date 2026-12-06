//! Ask temper before its first words (temper/docs/design/client/pages/README.md).
use crate::cards::CardWords as _;
use crate::{
    bindings::Bindings,
    look,
    words::{Shell, Word, Words},
};
use alloc::boxed::Box;
use skein_ui::{Builder, Role, Run, State, phrases::Hole};
use temper_client_domain::{
    Domain,
    pages::{Act, chats::Question},
};

pub fn main(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    accounts: &mut crate::accounts::Bindings,
    project: u32,
    _text_limit: u32,
) {
    if root.pages().me(root.client()).is_some()
        && super::project_name(root.pages().me(root.client()), project).is_none()
    {
        let mut times = crate::words::Times::new(skein_lib::Wall::EPOCH);
        super::home::main(b, root, w, bindings, accounts, project, &mut times, 0, &crate::forge_sign_in::Forges::new());
        return;
    }
    let terminal = super::terminal::shown(root, w);
    let project_name = super::project_name(root.pages().me(root.client()), project).unwrap_or_default();
    let pending = match root.pages().chats() {
        Some(chats) => chats.start.is_some(),
        None => false,
    };
    let (available, over) = readiness(root);
    b.open(Role::Main);
    if terminal {
        super::terminal::style(b, root.pages().look());
    }
    b.style(look::MAIN);
    b.style(look::SESSION);
    if terminal {
        let heading = w.say(Word::AskTitle, &[]);
        super::terminal::top(
            b,
            root,
            w,
            bindings,
            super::terminal::Top {
                project: Some(project),
                heading: &heading,
                name: &heading,
                hint: None,
                refused: None,
                number: None,
                draft: super::terminal::Draft::None,
            },
        );
    } else {
        super::session::top(
            b,
            root,
            w,
            bindings,
            Some(project),
            super::session::Path::Home,
            super::session::Heading::Words(&w.say(Word::AskTitle, &[])),
        );
        super::session::right(b);
        b.close();
        b.close();
    }
    b.open(Role::Region);
    b.name(&w.say_card(crate::cards::P::ConversationLog, &[]));
    b.style(look::CONVO);
    b.open(Role::Slot);
    b.style(look::THREAD);
    b.open(Role::Slot);
    b.style(look::STARTER);
    opening(b, w, bindings, project_name, !available || pending, terminal || w.shell == Shell::Terminal);
    b.close();
    if terminal {
        super::terminal::notes(b, root, w);
    }
    b.close();
    composer(b, root, w, bindings, pending, available, over);
    if !terminal {
        crate::bindings::link(
            b,
            &w.say(Word::TellTitle, &[]),
            bindings.insert(Act::Go { address: temper_client_domain::Address::Tell { project } }),
        );
        b.style(look::TELL_LINK);
        b.text(Run::Plain, &w.say(Word::TellTitle, &[]));
        b.close();
    }
    b.close();
    b.close();
}

fn paragraph(b: &mut Builder, words: &[u8], style: skein_ui::Style) {
    b.open(Role::Paragraph);
    b.style(style);
    b.text(Run::Plain, words);
    b.close();
}

fn opening(b: &mut Builder, w: &Words, bindings: &mut Bindings, project: Box<[u8]>, disabled: bool, terminal: bool) {
    let line = w.say(Word::AskLine, &[Hole::Name(project.clone())]);
    b.open(Role::Paragraph);
    b.name(&line);
    b.style(look::ASK_LINE);
    b.text(Run::Plain, &line);
    b.close();
    b.open(Role::List);
    b.style(if terminal { look::STARTERS } else { look::ASK_CARDS });
    b.name(&w.say(Word::AskQuestions, &[]));
    for (question, label, detail, style) in [
        (Question::Explain, Word::AskHow, Word::AskHowDetail, look::ASK_EXPLAIN),
        (Question::Configure, Word::AskConfigure, Word::AskConfigureDetail, look::ASK_CONFIGURE),
    ] {
        let label = w.say(label, &[]);
        b.open(Role::Item);
        b.open(Role::Button);
        b.name(&label);
        if !terminal {
            b.style(style);
        }
        if disabled {
            b.state(State::Disabled);
        }
        b.bind(bindings.insert(Act::AskQuestion(question)));
        if !terminal {
            b.hint(&skein_lib::bytes::concat(&[&w.say(Word::AskSends, &[]), &question.message(&project)]));
            b.open(Role::Text);
            b.style(look::ASK_ICON);
            b.close();
            text(b, &label, look::ASK_Q);
            text(b, &w.say(detail, &[]), look::ASK_D);
        }
        b.close();
        b.close();
    }
    b.close();
}

fn text(b: &mut Builder, words: &[u8], style: skein_ui::Style) {
    b.open(Role::Text);
    b.style(style);
    b.run(Run::Plain, words);
    b.close();
}

fn readiness(root: &Domain) -> (bool, u64) {
    let Some(me) = root.pages().me(root.client()) else { return (false, 0) };
    let Some(project) = root.pages().project() else { return (false, 0) };
    let Some(chats) = root.pages().chats() else { return (false, 0) };
    (
        jig_client::shapes::template(me, project, temper_client_domain::pages::chats::ASKING_TEMPLATE).is_some(),
        temper_client_domain::pages::composer::over(&chats.words, chats.beyond, me.words_bytes),
    )
}

fn composer(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    pending: bool,
    available: bool,
    over: u64,
) {
    let Some(chats) = root.pages().chats() else { return };
    let terminal = super::terminal::shown(root, w);
    super::session::foot(b, &w.say(Word::AskTitle, &[]));
    if terminal {
        super::terminal::prompt(b, w);
    }
    b.open(Role::TextArea);
    let name = w.say(Word::AskWords, &[]);
    b.name(&name);
    b.placeholder(&name);
    if !available {
        b.state(State::Disabled);
    }
    b.value(&chats.words, temper_client_domain::pages::shown(root.pages()));
    if root.pages().switcher().renaming().is_none() {
        b.focus(if terminal { temper_client_domain::pages::shown(root.pages()) } else { 0 });
    }
    if !available || over > 0 || pending && (!terminal || !super::terminal::commands::typing(root)) {
        bindings.block_submissions();
    } else {
        b.state(State::SubmitsOnEnter);
    }
    b.bind(bindings.insert(Act::ChatWords { words: Box::default() }));
    b.close();
    if !terminal {
        b.open(Role::Button);
        b.name(&w.say(Word::Send, &[]));
        if !available || pending || over > 0 || chats.words.is_empty() {
            b.state(State::Disabled);
        }
        b.bind(bindings.insert(Act::StartChat));
        b.close();
    }
    if terminal {
        b.close();
        super::terminal::under(b, root, None, w, bindings, super::terminal::Hint::Commands);
    } else {
        super::session::foot_row(b, root, None, w, bindings, Word::ChatSendHint);
    }
    if !available {
        paragraph(b, &w.say(Word::AskUnavailable, &[]), look::STATUS_QUIET);
    }
    super::session::over(b, w, over);
    super::session::refusals(b, root, w);
    b.close();
}
