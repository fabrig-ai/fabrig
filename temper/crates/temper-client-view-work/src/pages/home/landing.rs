//! Home's landing foot (temper/docs/design/client/pages/home.md, 1.1, The foot).
use super::{Bindings, Facts, Shell, Status, TimeForm, Times, Word, Words, go, look};
use alloc::boxed::Box;
use skein_lib::Wall;
use skein_ui::{Builder, Role, Run, State, phrases::Hole};
use temper_client_domain::Address;

pub(super) fn foot(
    b: &mut Builder,
    w: &Words,
    bindings: &mut Bindings,
    project: u32,
    facts: &Facts,
    times: &mut Times,
) {
    if facts.to_begin() {
        return;
    }
    let status = match &facts.status {
        Status::Shown(status) => status,
        Status::TooLarge(refused) => {
            crate::common::too_large::part(b, w, &w.say(Word::RailHome, &[]), *refused);
            return;
        }
        Status::Unknown => return,
    };
    let count = match &facts.landing_queue {
        Ok(Some(queue)) => Some(queue.count()),
        Ok(None) | Err(_) => None,
    };
    let branch = if status.branch.is_empty() { w.say(Word::ChangesLanding, &[]) } else { status.branch.clone() };
    let last = match status.last_main {
        Some(at) => Some(Wall::from_nanos(at)),
        None => None,
    };
    b.open(Role::Paragraph);
    b.style(look::HOME_FACTS);
    if w.shell == Shell::Terminal {
        b.state(State::InlineActs);
    }
    b.text(Run::Plain, &w.say(Word::HomeLanding, &[]));
    if let Some(count) = count
        && count > 0
    {
        part(b, w, &w.say(Word::HomeOnTheWay, &[Hole::Number(count)]), true, false);
        if let Some(last) = last {
            part(b, w, &w.say(Word::ChangesLast, &[Hole::Name(ago(w, times, last))]), false, false);
        }
    } else {
        let moved = if let Some(last) = last {
            w.say(Word::ChangesMoved, &[Hole::Name(branch.clone()), Hole::Name(ago(w, times, last))])
        } else {
            w.say(Word::ChangesNothingLanded, &[])
        };
        part(b, w, &moved, true, false);
        if count == Some(0) {
            part(b, w, &w.say(Word::HomeNothingOnTheWay, &[]), false, false);
        }
    }
    if status.red {
        part(b, w, &w.say(Word::ChangesRed, &[Hole::Name(branch)]), false, true);
    }
    b.text(Run::Plain, &w.say(Word::ToolSeparator, &[]));
    go(b, bindings, &w.say(Word::Changes, &[]), Address::Changes { project }, None);
    b.close();
}

fn ago(w: &Words, times: &mut Times, last: Wall) -> Box<[u8]> {
    let elapsed = times.now.as_nanos().saturating_sub(last.as_nanos());
    if (60_000_000_000..120_000_000_000).contains(&elapsed) {
        w.say(Word::TimeAgo, &[Hole::Name(times.say(w, TimeForm::Looked, last))])
    } else {
        times.say(w, TimeForm::Ago, last)
    }
}

fn part(b: &mut Builder, w: &Words, line: &[u8], first: bool, red: bool) {
    b.open(Role::Text);
    if red {
        b.style(look::CHANGES_RED);
    }
    if !first {
        b.run(Run::Plain, &w.say(Word::ToolSeparator, &[]));
    }
    b.run(Run::Plain, line);
    b.close();
}
