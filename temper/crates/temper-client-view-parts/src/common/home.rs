//! Shared home items (temper/docs/design/client/view-crates.md, 3.3;
//! temper/docs/design/client/pages/home.md, 1, where nothing pays).
use crate::words::{TimeForm, Times, Word, Words};
use alloc::boxed::Box;
use skein_ui::phrases::Hole;
use temper_client_domain::pages::{
    home::{Facts, Needs, Status},
    needs,
};

#[derive(Debug)]
pub struct Intro {
    pub kicker: Box<[u8]>,
    pub headline: Box<[u8]>,
    pub lede: Option<Box<[u8]>>,
    pub byline: Option<Box<[u8]>>,
    pub accounts: bool,
}

pub fn kicker(w: &Words, previous: Option<u64>, times: &mut Times) -> Box<[u8]> {
    // The kicker is this Home's day and time, not a project's creation time.
    let day = times.say(w, TimeForm::Weekday, times.now);
    let clock = times.say(w, TimeForm::Clock, times.now);
    let mut kicker = w.say(Word::HomeDayTime, &[Hole::Name(day), Hole::Name(clock)]);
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
    if let Some(previous) = previous
        && times.now.as_nanos().saturating_sub(previous) > minute.as_nanos()
    {
        let span = times.say(w, TimeForm::Looked, skein_lib::Wall::from_nanos(previous));
        kicker = w.say(Word::HomeLooked, &[Hole::Name(kicker), Hole::Name(span)]);
    }
    kicker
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

pub fn intro_words(w: &Words, name: &[u8], facts: &Facts, times: &mut Times) -> Intro {
    let previous = match &facts.status {
        Status::Shown(status) => status.previous,
        Status::Unknown => None,
    };
    let mut kicker = kicker(w, previous, times);
    let needs = if facts.to_begin() {
        w.say(Word::HomeProjectReady, &[Hole::Name(name.into())])
    } else {
        needs_sentence(w, facts.needs, name)
    };
    let brief = if facts.to_begin() { None } else { facts.brief() };
    let accounts = brief.is_none() && facts.unpaid() && !facts.to_begin();
    let (lede, byline) = match brief {
        Some(brief) => {
            let lede = brief_words(brief.points.as_slice());
            let at = times.say(w, TimeForm::Clock, skein_lib::Wall::from_nanos(brief.at));
            (lede, Some(w.say(Word::HomeByline, &[Hole::Name(at)])))
        }
        None => (if accounts { Some(w.say(Word::HomeUnpaid, &[])) } else { None }, None),
    };
    if let Some(spell) = &facts.spell {
        if let Some(end) = spell.end {
            let expires = skein_lib::Wall::from_nanos(end.as_nanos().saturating_add(86_400_000_000_000));
            times.next = [times.next, Some(expires)].into_iter().flatten().min();
        }
        let since = times.say(w, TimeForm::Clock, spell.since);
        let end = match spell.end {
            Some(end) => times.say(w, TimeForm::Clock, end),
            None => w.say(Word::HomeAwayNow, &[]),
        };
        kicker = w.say(Word::HomeAwaySpan, &[Hole::Name(since), Hole::Name(end)]);
        let decided = match &facts.decided {
            Some(shown) if shown.showing == 1 => w.say(Word::HomeDecidedOne, &[]),
            Some(shown) => {
                let number = match number_word(shown.showing) {
                    Some(word) => w.say(word, &[]),
                    None => skein_lib::Decimal::of(u64::from(shown.showing)).as_bytes().into(),
                };
                w.say(Word::HomeDecidedMany, &[Hole::Name(number)])
            }
            None => needs,
        };
        let landed = match spell.landed {
            None | Some(0) => Box::default(),
            Some(1) => w.say(Word::HomeAwayLandedOne, &[]),
            Some(count) => w.say(Word::HomeAwayLandedMany, &[Hole::Number(count)]),
        };
        let headline =
            if landed.is_empty() { decided } else { crate::accounts::words::join(&[&landed, b" ", &decided]) };
        return Intro { kicker, headline, lede, byline, accounts };
    }
    let sentence = if facts.to_begin() { Box::default() } else { landed_sentence(w, facts, times) };
    let headline = if sentence.is_empty() { needs } else { crate::accounts::words::join(&[&sentence, b" ", &needs]) };
    Intro { kicker, headline, lede, byline, accounts }
}

fn landed_sentence(w: &Words, facts: &Facts, times: &mut Times) -> Box<[u8]> {
    match facts.landed_since() {
        0 => match facts.last_landed() {
            Some(last) if times.now.as_nanos().saturating_sub(last.as_nanos()) < 60_000_000_000 => {
                // The landing may have happened between two of the kicker's minute ticks.
                let _span = times.say(w, TimeForm::Looked, last);
                w.say(Word::HomeLandedNow, &[])
            }
            Some(last) => {
                let span = times.say(w, TimeForm::Looked, last);
                w.say(Word::HomeLandedLast, &[Hole::Name(span)])
            }
            None => Box::default(),
        },
        1 => w.say(Word::HomeLandedOne, &[]),
        count => {
            let word = match u32::try_from(count) {
                Ok(count) => number_word(count),
                Err(core::num::TryFromIntError { .. }) => None,
            };
            let number = match word {
                Some(word) => w.say(word, &[]),
                None => skein_lib::Decimal::of(count).as_bytes().into(),
            };
            w.say(Word::HomeLandedMany, &[Hole::Name(number)])
        }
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
pub fn need_words(need: &needs::Need<'_>, w: &Words) -> (Box<[u8]>, Box<[u8]>, crate::shared::NeedKind) {
    match need {
        needs::Need::Card(card) => {
            let asked = super::ask::read(card, w);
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
