//! Brief's headline, latest brief and goals (temper/docs/design/client/tui/pages/launchpad.md, 3).
use super::{Entry, Launchpad, activity, add_tick, push, refused_lines};
use crate::{
    Row, look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::{
    Wall,
    bytes::{concat, copy_of},
};
use skein_ui::{Role, phrases::Hole};
use temper_client_domain::{
    Domain,
    pages::{chats, home},
};
use temper_client_view_parts::{
    common::home::{brief_words, needs_sentence, number_word, top_line},
    shared,
};
use temper_client_view_words::words::{TimeForm, Times, Word as Shared};

pub(super) fn read(part: &mut Launchpad, root: &Domain, me: &c::Me, project: u32, needs: home::Needs, words: &Words) {
    if part.playground {
        push(&mut part.before, Role::Paragraph, &words.say(Word::PlaygroundBanner, &[]), None);
    } else if !status(part, root, project, needs, words) {
        return;
    }
    let (rows, refused) = goals(root);
    if let Some(tasks) = rows {
        for row in activity::newest(&tasks.rows) {
            if row.project != project
                || row.requester != c::Requester::Person(me.party.number)
                || row.ended_at.is_some()
                || chats::ended(&row.chip)
            {
                continue;
            }
            let row = activity::read(row, Row::Goal { task: row.chip.task }, false, me, words, part.wall);
            part.entries.push(Entry::Activity(row)).expect("launchpad goal rows");
        }
    }
    let heading = words.say(Word::YourGoals, &[]);
    if !part.entries.is_empty() {
        gap(part);
        push(&mut part.before, Role::Paragraph, &heading, Some(look::HEAD));
    }
    if let Some(refused) = refused {
        gap(part);
        refused_lines(&mut part.before, words, &heading, refused);
    }
}

fn status(part: &mut Launchpad, root: &Domain, project: u32, needs: home::Needs, words: &Words) -> bool {
    let facts = home::facts(root, project, part.wall);
    let project = part.project.as_deref().unwrap_or_default();
    if facts.status == home::Status::Unknown && !facts.to_begin() {
        let reading = words.say(Word::ReadingBrief, &[Hole::Name(copy_of(project))]);
        push(&mut part.before, Role::Paragraph, b"", None);
        push(&mut part.before, Role::Paragraph, &reading, Some(look::HINT));
        return false;
    }
    let (headline, tick) = headline(words, project, &facts, needs, part.wall);
    if !headline.is_empty() {
        push(&mut part.before, Role::Paragraph, &headline, None);
    }
    add_tick(&mut part.tick, tick);
    match &facts.status {
        home::Status::Shown(document) => {
            if let Some(brief) = &document.brief
                && let Some((sentence, lede)) = brief.points.as_slice().split_first()
            {
                gap(part);
                push(&mut part.before, Role::Paragraph, sentence, None);
                if let Some(lede) = brief_words(lede) {
                    push(&mut part.before, Role::Paragraph, &lede, None);
                }
                let (clock, tick) = words.view().time(TimeForm::Clock, Wall::from_nanos(brief.at), part.wall);
                add_tick(&mut part.tick, tick);
                push(
                    &mut part.before,
                    Role::Paragraph,
                    &words.say(Word::Byline, &[Hole::Name(clock)]),
                    Some(look::BYLINE),
                );
            }
        }
        home::Status::TooLarge(refused) => {
            gap(part);
            refused_lines(&mut part.before, words, &words.view().say(Shared::HomeBrief, &[]), *refused);
        }
        home::Status::Unknown => {}
    }
    true
}

fn goals(root: &Domain) -> (Option<&c::Tasks>, Option<jig_client::TooLarge>) {
    let Some(reads) = root.pages().left_off() else { return (None, None) };
    let client = root.client();
    let [_, refused] = reads.too_large(client);
    (reads.goals(client), refused)
}

fn gap(part: &mut Launchpad) {
    if !part.before.is_empty() {
        push(&mut part.before, Role::Paragraph, b"", None);
    }
}

fn headline(
    words: &Words,
    name: &[u8],
    facts: &home::Facts,
    needs: home::Needs,
    wall: Wall,
) -> (Box<[u8]>, Option<Wall>) {
    let count = facts.landed_since();
    let (landed, tick) = if !facts.to_begin() && count > 0 {
        let mut times = Times::new(wall);
        let _line = top_line(words.view(), facts, &mut times, facts.mode);
        (since_looked(words, count), times.next)
    } else {
        shared::home_headline(words.view(), name, facts, wall)
    };
    if facts.to_begin() {
        return (landed, tick);
    }
    let needs = needs_sentence(words.view(), needs, name);
    let gap: &[u8] = if landed.is_empty() || needs.is_empty() { b"" } else { b" " };
    (concat(&[&landed, gap, &needs]), tick)
}
fn since_looked(words: &Words, count: u64) -> Box<[u8]> {
    if count == 1 {
        return words.say(Word::LookedLandedOne, &[]);
    }
    let count = if let Ok(number) = u32::try_from(count)
        && let Some(word) = number_word(number)
    {
        words.view().say(word, &[])
    } else {
        skein_lib::Decimal::of(count).as_bytes().into()
    };
    words.say(Word::LookedLandedMany, &[Hole::Name(count)])
}
