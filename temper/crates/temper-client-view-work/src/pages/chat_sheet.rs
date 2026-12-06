//! A chat's start fact (temper/docs/design/client/pages/goal.md, 3).
use crate::{
    bindings::Bindings,
    look,
    words::{Word, Words},
};
use jig_client::{contract as c, thread::Line};
use skein_lib::Wall;
use skein_ui::{Builder, Role, Run};
use temper_client_domain::{Address, Domain, pages::Act};

pub(super) fn goal_refused(b: &mut Builder, root: &Domain, words: &Words) {
    if !super::chat::asking(root)
        && let Some(chat) = root.pages().chat()
        && let Some(refused) = chat.goal_refusal(root.client())
    {
        crate::common::too_large::part(b, words, &words.say(Word::Goal, &[]), refused);
    }
}

pub(crate) fn started(root: Option<&Domain>) -> Option<(u64, &c::Chip)> {
    let root = root?;
    if super::chat::asking(root) {
        return None;
    }
    let chat = root.pages().chat()?;
    Some((chat.goal_from(root)?.1, chat.goal_chip(root)?))
}

/// A fact follows every line at the same time and precedes the first later line.
pub(crate) fn before(
    b: &mut Builder,
    started: &mut Option<(u64, &c::Chip)>,
    line: Option<&Line<'_>>,
    words: &Words,
    bindings: &mut Bindings,
) {
    let Some((at, chip)) = *started else { return };
    if let Some(line) = line {
        let time = match line {
            Line::Words { at, .. } => *at,
            Line::Turn { at, .. } | Line::Undecoded { at, .. } => Some(*at),
            Line::Activity { line } => Some(line.source.at),
            Line::Provisional { .. } => None,
        };
        let Some(time) = time else { return };
        if time <= Wall::from_nanos(at) {
            return;
        }
    }
    b.open(Role::Slot);
    b.style(look::TURN_TOOL);
    crate::cards::text(b, Role::Paragraph, &words.say(Word::DelegationLineGoal, &[]));
    b.open(Role::Paragraph);
    b.style(look::TOOL_FILE);
    b.text(Run::Plain, &crate::common::chat::row_title(crate::common::chat::display_title(chip)));
    b.close();
    let state = words.say_word(jig_client::words::Word::Phase(chip.phase), &[]);
    b.open(Role::Status);
    if chip.phase == c::Phase::Held || chip.phase == c::Phase::Failed {
        b.style(look::STATUS_HELD);
    }
    b.name(&state);
    b.text(Run::Plain, &state);
    b.close();
    let name = words.say(Word::DelegationOpen, &[]);
    crate::bindings::link(b, &name, bindings.insert(Act::Go { address: Address::Task { task: chip.task } }));
    b.text(Run::Plain, &name);
    b.close();
    b.close();
    *started = None;
}
