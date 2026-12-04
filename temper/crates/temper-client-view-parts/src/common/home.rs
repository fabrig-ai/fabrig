//! Shared home items (temper/docs/design/client/view-crates.md, 3.3;
//! temper/docs/design/client/pages/home.md, 1, where nothing pays).
use crate::words::{TimeForm, Times, Word, Words};
use alloc::boxed::Box;
use skein_ui::phrases::Hole;
use temper_client_domain::pages::{
    home::{Facts, Mode, Needs, Status},
    needs,
};

pub fn kicker(w: &Words, previous: Option<u64>, times: &mut Times) -> Box<[u8]> {
    let mut kicker = day_time(w, times);
    if let Some(span) = previous_span(w, previous, times) {
        kicker = w.say(Word::HomeLooked, &[Hole::Name(kicker), Hole::Name(span)]);
    }
    kicker
}

fn day_time(w: &Words, times: &mut Times) -> Box<[u8]> {
    let day = times.say(w, TimeForm::Weekday, times.now);
    let clock = times.say(w, TimeForm::Clock, times.now);
    let minute = skein_lib::Duration::from_secs(60);
    let tick = times.now.as_nanos().checked_div(minute.as_nanos()).expect("minute is nonzero");
    let next = match tick.checked_add(1) {
        Some(tick) => match tick.checked_mul(minute.as_nanos()) {
            Some(nanos) => Some(skein_lib::Wall::from_nanos(nanos)),
            None => None,
        },
        None => None,
    };
    times.next = [times.next, next].into_iter().flatten().min();
    w.say(Word::HomeDayTime, &[Hole::Name(day), Hole::Name(clock)])
}

fn previous_span(w: &Words, previous: Option<u64>, times: &mut Times) -> Option<Box<[u8]>> {
    let previous = previous?;
    if times.now.as_nanos().saturating_sub(previous) > 60_000_000_000 {
        Some(times.say(w, TimeForm::Looked, skein_lib::Wall::from_nanos(previous)))
    } else {
        None
    }
}

/// The complete findings-only read counts findings; every other read counts open needs.
#[must_use]
pub fn needs_count(needs: Needs) -> (u32, bool) {
    match needs {
        Needs::Count { count, cut, findings } => (if findings.only && !cut { findings.total() } else { count }, cut),
        Needs::Unknown => (0, false),
    }
}

#[must_use]
pub fn needs_sentence(w: &Words, needs: Needs, unknown: &[u8]) -> Box<[u8]> {
    let (count, _) = needs_count(needs);
    match needs {
        Needs::Unknown => unknown.into(),
        Needs::Count { cut: true, .. } => w.say(Word::HomeNeedsCut, &[Hole::Number(u64::from(count))]),
        Needs::Count { cut: false, .. } if count == 0 => w.say(Word::HomeNeedsNone, &[]),
        Needs::Count { cut: false, findings, .. } if count == 1 => {
            w.say(if findings.only { Word::HomeNeedsFindingOne } else { Word::HomeNeedsOne }, &[])
        }
        Needs::Count { cut: false, findings, .. } => {
            let number = match number_word(count) {
                Some(word) => w.say(word, &[]),
                None => skein_lib::Decimal::of(u64::from(count)).as_bytes().into(),
            };
            w.say(if findings.only { Word::HomeNeedsFindingMany } else { Word::HomeNeedsMany }, &[Hole::Name(number)])
        }
    }
}

#[must_use]
pub fn brief_words(points: &[Box<[u8]>]) -> Option<Box<[u8]>> {
    let least = u32::try_from(points.len()).expect("bounded points");
    let mut parts = skein_lib::List::<&[u8]>::with_capacity(least.saturating_mul(2));
    for point in points {
        if !point.is_empty() {
            if !parts.is_empty() {
                parts.push(b" ").expect("space fits");
            }
            parts.push(point).expect("point fits");
        }
    }
    if parts.is_empty() { None } else { Some(skein_lib::bytes::concat(parts.as_slice())) }
}

/// The one Away form used by both the top line and Brief's headline.
#[must_use]
pub fn away_intro(w: &Words, facts: &Facts, times: &mut Times) -> Option<AwayIntro> {
    let spell = facts.spell.as_ref()?;
    if let Some(end) = spell.end {
        let expires = skein_lib::Wall::from_nanos(end.as_nanos().saturating_add(86_400_000_000_000));
        times.next = [times.next, Some(expires)].into_iter().flatten().min();
    }
    let since = times.say(w, TimeForm::Clock, spell.since);
    let end = match spell.end {
        Some(end) => times.say(w, TimeForm::Clock, end),
        None => w.say(Word::HomeAwayNow, &[]),
    };
    let top = w.say(Word::HomeAwaySpan, &[Hole::Name(since), Hole::Name(end)]);
    let landed = match spell.landed {
        None | Some(0) => Box::default(),
        Some(1) => w.say(Word::HomeAwayLandedOne, &[]),
        Some(count) => w.say(Word::HomeAwayLandedMany, &[Hole::Number(count)]),
    };
    let headline = if spell.landed.is_none() {
        Box::default()
    } else if let Some(shown) = &facts.decided {
        times.next = [times.next, Some(shown.expires)].into_iter().flatten().min();
        let decided = if shown.showing == 1 {
            w.say(Word::HomeDecidedOne, &[])
        } else {
            w.say(Word::HomeDecidedMany, &[Hole::Name(count_word(w, u64::from(shown.showing)))])
        };
        if landed.is_empty() { decided } else { skein_lib::bytes::concat(&[&landed, b" ", &decided]) }
    } else if landed.is_empty() {
        landed_sentence(w, facts, times)
    } else {
        landed
    };
    Some(AwayIntro { top, headline })
}

#[derive(Debug)]
pub struct AwayIntro {
    pub top: Box<[u8]>,
    pub headline: Box<[u8]>,
}

#[derive(Debug)]
pub struct TopLine {
    pub words: Box<[u8]>,
    pub refresh: bool,
}

#[must_use]
pub fn top_line(w: &Words, facts: &Facts, times: &mut Times, mode: Mode) -> TopLine {
    let day = day_time(w, times);
    let Status::Shown(status) = &facts.status else { return TopLine { words: day, refresh: false } };
    let mut refresh = false;
    let line = match (mode, status.read) {
        (Mode::Brief, Some(read)) if Some(read) > status.previous && facts.brief().is_some() => {
            let brief = facts.brief().expect("shown brief");
            let count = status.main.saturating_sub(brief.main);
            refresh = count > 0;
            match count {
                0 => w.say(Word::HomeBriefLandedNone, &[]),
                1 => w.say(Word::HomeBriefLandedOne, &[]),
                _ => w.say(Word::HomeBriefLandedMany, &[Hole::Name(count_word(w, count))]),
            }
        }
        (Mode::Dashboard, Some(read)) if Some(read) > status.previous => {
            let clock = times.say(w, TimeForm::Clock, skein_lib::Wall::from_nanos(read));
            match status.main.saturating_sub(status.read_main) {
                0 => w.say(Word::HomeReadLandedNone, &[Hole::Name(clock)]),
                1 => w.say(Word::HomeReadLandedOne, &[Hole::Name(clock)]),
                count => w.say(Word::HomeReadLandedMany, &[Hole::Name(count_word(w, count)), Hole::Name(clock)]),
            }
        }
        (Mode::Brief | Mode::Dashboard, Some(_) | None) => {
            let Some(span) = previous_span(w, status.previous, times) else {
                return TopLine { words: day, refresh: false };
            };
            w.say(Word::HomeSittingEnded, &[Hole::Name(span)])
        }
    };
    let words = skein_lib::bytes::concat(&[&day, &w.say(Word::ToolSeparator, &[]), &line]);
    TopLine { words, refresh }
}

#[must_use]
pub fn landed_sentence(w: &Words, facts: &Facts, times: &mut Times) -> Box<[u8]> {
    if let Status::Unknown | Status::TooLarge(_) = facts.status {
        return Box::default();
    }
    match facts.landed_since() {
        0 => match facts.last_landed() {
            Some(last) => {
                let span = times.say(w, TimeForm::Looked, last);
                if times.now.as_nanos().saturating_sub(last.as_nanos()) < 60_000_000_000 {
                    w.say(Word::HomeLandedNow, &[])
                } else {
                    w.say(Word::HomeLandedLast, &[Hole::Name(span)])
                }
            }
            None => w.say(Word::HomeLandedNone, &[]),
        },
        1 => w.say(Word::HomeSittingLandedOne, &[]),
        count => w.say(Word::HomeSittingLandedMany, &[Hole::Name(count_word(w, count))]),
    }
}

fn count_word(w: &Words, count: u64) -> Box<[u8]> {
    if let Ok(count) = u32::try_from(count)
        && let Some(word) = number_word(count)
    {
        w.say(word, &[])
    } else {
        skein_lib::Decimal::of(count).as_bytes().into()
    }
}

#[must_use]
pub fn number_word(count: u32) -> Option<Word> {
    match count {
        2 => Some(Word::HomeTwo),
        3 => Some(Word::HomeThree),
        4 => Some(Word::HomeFour),
        5 => Some(Word::HomeFive),
        6 => Some(Word::HomeSix),
        7 => Some(Word::HomeSeven),
        8 => Some(Word::HomeEight),
        9 => Some(Word::HomeNine),
        0 | 1 | 10.. => None,
    }
}

/// Home's need words (temper/docs/design/client/pages/README.md, Home, Needs you).
#[must_use]
pub fn need_words(
    need: &needs::Need<'_>,
    w: &Words,
    budgets: jig_client::contract::Budgets,
) -> (Box<[u8]>, Box<[u8]>, crate::shared::NeedKind) {
    match need {
        needs::Need::Card(card) => {
            let asked = super::ask::read(card, w, budgets);
            let title = if card.page.is_none() { super::ask::need_title(card, w) } else { asked.title };
            let kind = match asked.kind {
                super::ask::Kind::Question => crate::shared::NeedKind::Question,
                super::ask::Kind::Words
                | super::ask::Kind::Proposal
                | super::ask::Kind::Held
                | super::ask::Kind::Funds { .. }
                | super::ask::Kind::PersonTask => crate::shared::NeedKind::Other,
            };
            (title, asked.short, kind)
        }
        needs::Need::Approval(row) => {
            (super::chat::row_title(&row.title), super::approval::question(row, w), crate::shared::NeedKind::Other)
        }
        needs::Need::Follow { row, .. } => {
            (row.title.clone(), super::follow_need::question(row, w), crate::shared::NeedKind::Other)
        }
    }
}

pub(crate) fn need_sentence(title: &[u8], short: &[u8], w: &Words) -> Box<[u8]> {
    w.say(Word::HomeAskLine, &[Hole::Name(title.into()), Hole::Name(short.into())])
}
