//! The census and task detail, shared by the browser and terminal (temper/docs/design/client/pages/tasks.md, 2–3).
mod detail;
mod facts;
mod list;
mod live;
pub(super) use live::draw as live;
mod question;
#[cfg(test)]
mod tests;
mod transcript;

use crate::{
    bindings::Bindings,
    forge_sign_in::Forges,
    look,
    words::{Times, Word, Words},
};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_ui::{Builder, Key, Role, Run, State, Style, phrases::Hole};
use temper_client_domain::{
    Address, Domain,
    address::TasksView,
    pages::{Act, tasks::Tasks},
};

pub fn main(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    project: u32,
    times: &Times,
    sign_in: &Forges,
) {
    let Some(census) = root.pages().tasks() else { return };
    let Address::Tasks { task, view: addressed, raw, .. } = root.pages().address() else { return };
    let view = Census { tasks: census, words, me: root.pages().me(root.client()), project, addressed };
    if let Some(number) = task {
        detail::draw(b, root, &view, *number, *raw, bindings, times, sign_in);
    } else {
        view.list(b, bindings);
    }
}

struct Census<'a> {
    tasks: &'a Tasks,
    words: &'a Words,
    me: Option<&'a c::Me>,
    project: u32,
    addressed: &'a TasksView,
}

impl Census<'_> {
    fn address(&self, task: Option<u64>) -> Address {
        Address::Tasks { project: self.project, task, view: self.addressed.clone(), raw: false }
    }

    fn kicker(&self) -> Box<[u8]> {
        let name = super::project_name(self.me, self.project)
            .unwrap_or(self.words.say(Word::Project, &[Hole::Number(u64::from(self.project))]));
        self.words.say(Word::TasksKicker, &[Hole::Name(name)])
    }

    fn piece_title(&self, task: u64) -> Option<Box<[u8]>> {
        let parent = self.tasks.in_piece(task)?;
        facts::named_piece(parent)
    }

    fn kind_text(&self, b: &mut Builder, kind: &[u8], said: &[u8]) {
        b.open(Role::Text);
        b.style(look::TASKS_KIND);
        self.dot(b, kind);
        b.run(Run::Plain, said);
        b.close();
    }

    fn dot(&self, b: &mut Builder, kind: &[u8]) {
        b.style(look::HOME_TILE_KIND);
        if let Some(summary) = self.tasks.summary() {
            for name in &summary.names {
                if name.name.as_ref() == kind
                    && let Some(index) = name.mark.checked_sub(1)
                    && let Some(style) = look::HOME_TILE_KIND_MARKS.get(usize::from(index))
                {
                    b.style(*style);
                    break;
                }
            }
        }
    }

    fn status(&self, b: &mut Builder, word: Word, busy: bool) {
        b.open(Role::Status);
        if busy {
            b.state(State::Busy);
        }
        self.words.text(b, word, &[]);
        b.close();
    }
}

const fn key(kind: u16, a: u64, b: u64) -> Key {
    Key { owner: look::owner(), kind, a, b }
}

fn text(b: &mut Builder, role: Role, style: Style, words: &[u8]) {
    b.open(role);
    b.style(style);
    b.name(words);
    if role == Role::Text {
        b.run(Run::Plain, words);
    } else {
        b.text(Run::Plain, words);
    }
    b.close();
}

fn button(b: &mut Builder, bindings: &mut Bindings, words: &[u8], act: Act) {
    b.open(Role::Button);
    b.name(words);
    b.bind(bindings.insert(act));
}
