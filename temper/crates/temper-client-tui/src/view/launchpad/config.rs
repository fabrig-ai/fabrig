//! The preference rows (temper/docs/design/client/tui/pages/config.md, 1).
use super::{Entry, Launchpad, columns, cut, ink, item, padded, span};
use crate::{
    Preference, Row, Tui, look,
    theme::ThemeChoice,
    words::{Word, Words, dial_position, switch_value},
};
use skein_lib::List;
use skein_ui::Builder;
use temper_client_domain::{
    Domain,
    pages::{how, run_confinement, status_agent},
};

#[derive(Debug)]
pub(crate) struct PreferenceRow {
    preference: Preference,
    name: Word,
    value: Word,
    hint: Word,
    sending: bool,
}

impl PreferenceRow {
    pub(super) const fn selection(&self) -> Row {
        Row::Preference { preference: self.preference }
    }
}

pub(super) fn read(part: &mut Launchpad, root: &Domain, tui: &Tui, project: u32) {
    for row in [
        PreferenceRow {
            preference: Preference::Thinking,
            name: Word::ConfigThinking,
            value: if tui.thinking_shown() { Word::ThinkingShown } else { Word::ThinkingHidden },
            hint: Word::ThinkingHint,
            sending: false,
        },
        PreferenceRow {
            preference: Preference::Theme,
            name: Word::ConfigTheme,
            value: match tui.theme_choice() {
                ThemeChoice::Auto => Word::ConfigThemeAuto,
                ThemeChoice::Light => Word::ConfigThemeLight,
                ThemeChoice::Dark => Word::ConfigThemeDark,
            },
            hint: Word::ConfigThemeHint,
            sending: false,
        },
    ] {
        part.entries.push(Entry::Preference(row)).expect("launchpad preferences");
    }
    if let Some(choice) = how::dial_choice(root, project) {
        let row = PreferenceRow {
            preference: Preference::Dial,
            name: Word::ConfigDial,
            value: dial_position(&choice.position),
            hint: Word::ConfigDialHint,
            sending: choice.sending,
        };
        part.entries.push(Entry::Preference(row)).expect("launchpad preferences");
    }
    if let Some(choice) = status_agent::choice(root, project) {
        let row = PreferenceRow {
            preference: Preference::StatusAgent,
            name: Word::ConfigStatusAgent,
            value: switch_value(choice.on),
            hint: Word::ConfigStatusAgentHint,
            sending: choice.sending,
        };
        part.entries.push(Entry::Preference(row)).expect("launchpad preferences");
    }
    if let Some(choice) = run_confinement::choice(root, project) {
        let row = PreferenceRow {
            preference: Preference::RunConfinement,
            name: Word::ConfigRunConfinement,
            value: switch_value(choice.on),
            hint: Word::ConfigRunConfinementHint,
            sending: choice.sending,
        };
        part.entries.push(Entry::Preference(row)).expect("launchpad preferences");
    }
}

pub(super) fn name_width(entries: &List<Entry>, words: &Words) -> usize {
    let mut width = 0;
    for entry in entries {
        if let Entry::Preference(row) = entry {
            width = width.max(columns(&words.say(row.name, &[])));
        }
    }
    width
}

pub(super) fn draw(b: &mut Builder, row: &PreferenceRow, name_width: usize, part: &Launchpad, words: &Words) {
    let picked = part.picks(row.selection());
    let name = words.say(row.name, &[]);
    let value = words.say(row.value, &[]);
    let hint = words.say(row.hint, &[]);
    let value_at = name_width.saturating_add(3);
    let (value, _) = cut(&value, part.room().saturating_sub(value_at), words);
    let used = value_at.saturating_add(columns(&value));
    let (shown_hint, prefix) = cut(&hint, part.room().saturating_sub(used).saturating_sub(2), words);
    // Unlike a title, a hint must start with a whole word or be left out.
    let mut first_word = 0_usize;
    for &byte in &hint {
        if byte == b' ' {
            break;
        }
        first_word = first_word.saturating_add(1);
    }

    item(b, picked);
    span(b, &name, ink(picked, look::NAME));
    if !value.is_empty() {
        span(b, &padded(b"", value_at.saturating_sub(columns(&name))), None);
        span(b, &value, row.sending.then_some(look::HINT));
    }
    if prefix >= first_word && !shown_hint.is_empty() {
        span(b, &padded(b"", part.room().saturating_sub(used).saturating_sub(columns(&shown_hint))), None);
        span(b, &shown_hint, ink(picked, look::HINT));
    }
    b.close();
}
