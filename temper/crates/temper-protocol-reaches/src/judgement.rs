//! The strictest subject wins (temper/docs/design/domain/forge/attention.md, 6).
use crate::pattern::set_bit;
use crate::{Ask, Class, Classes, Dial, Reach, Reason, Subject, WORDS_BYTES};
use skein_lib::Name;

fn subject_class(classes: &Classes, subject: Subject, under: u8) -> (Class, u8, Option<Name<WORDS_BYTES>>) {
    match subject {
        Subject::Kind(kind) => {
            if kind.fixed() {
                return (Class::Wait, 0, None);
            }
        }
        Subject::Set(_number) => {}
    }
    if let Some(index) = under.checked_sub(1)
        && let Some(item) = classes.items.get(usize::from(index))
        && item.subject == subject
        && !item.words.is_empty()
    {
        return (item.class, under, Name::from_checked(&item.words));
    }
    (classes.class_of(subject), 0, None)
}
#[must_use]
pub fn judge(classes: &Classes, ask: &Ask<'_>) -> Reach {
    let (class, under, words) = subject_class(classes, Subject::Kind(ask.kind), ask.under);
    let mut reach =
        Reach { kind: ask.kind, class, reason: Reason::Kind, under, sets: 0, matched: 0, dial: ask.dial, words };
    for set in &classes.sets {
        let matched = set.matched(ask.paths);
        if matched == 0 {
            continue;
        }
        reach.sets |= set_bit(set.number);
        let (class, under, words) = subject_class(classes, Subject::Set(set.number), ask.under);
        if under != 0 {
            reach.under = under;
            reach.words = words;
        }
        let lower = match reach.reason {
            Reason::Set { number, .. } => set.number < number,
            Reason::Kind | Reason::Always => false,
        };
        if class.strictness() > reach.class.strictness() || (class == reach.class && lower) {
            reach.class = class;
            reach.reason = Reason::Set { number: set.number, name: crate::record::set_name(&set.name) };
            reach.matched = matched;
        }
    }
    if ask.always && reach.class.strictness() < Class::MustAsk.strictness() {
        reach.class = Class::MustAsk;
        reach.reason = Reason::Always;
        reach.matched = 0;
    }
    reach
}
impl Reach {
    #[must_use]
    pub const fn moved(&self) -> bool {
        match (self.class, self.dial) {
            (Class::Decide, Dial::HandsOn) | (Class::Ask, Dial::HandsOff) => true,
            (Class::Decide, Dial::AsSet | Dial::HandsOff)
            | (Class::Ask, Dial::HandsOn | Dial::AsSet)
            | (Class::MustAsk | Class::Wait, Dial::HandsOn | Dial::AsSet | Dial::HandsOff) => false,
        }
    }

    #[must_use]
    pub const fn decided(&self) -> bool {
        match self.class {
            Class::Decide => !self.moved(),
            Class::Ask => self.moved(),
            Class::MustAsk | Class::Wait => false,
        }
    }
}
