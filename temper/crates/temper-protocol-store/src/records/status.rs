//! Status families (temper/docs/design/protocol/store.md, 2).
use super::w;
use crate::generated::store as maps;
use skein_codec::convert;
use skein_lib::List;
use temper_engine_domain_forge_vocabulary as d;

#[must_use]
pub fn status_brief_to_record(brief: &d::Brief) -> w::StatusBrief {
    let (first, rest) = brief.points.split_first().expect("a kept brief has a first point");
    let mut purposes = List::with_capacity(u32::try_from(brief.purposes.len()).expect("bounded purposes"));
    for purpose in &brief.purposes {
        let purpose = maps::status_purpose_to_record(purpose).expect(super::FITS);
        purposes.push(purpose).expect("brief purposes fit");
    }
    let mut tones = List::with_capacity(u32::try_from(brief.points.len()).expect("bounded points"));
    for index in 0..brief.points.len() {
        let tone = maps::point_tone_to_record(&brief.point_tone(index));
        tones.push(tone).expect("one tone per point");
    }
    w::StatusBrief {
        first: first.clone(),
        at: convert::wall_to_record(&brief.at),
        landed: brief.landed,
        findings: brief.findings,
        main: brief.main,
        more: List::from_boxed(rest.into()),
        purposes,
        tones,
    }
}

#[must_use]
pub fn status_brief_to_domain(brief: w::StatusBrief) -> d::Brief {
    let mut points = List::with_capacity(brief.more.len().checked_add(1).expect("bounded points"));
    points.push(brief.first).expect("first point fits");
    for point in brief.more.into_boxed() {
        points.push(point).expect("remaining points fit");
    }
    let mut purposes = List::with_capacity(brief.purposes.len());
    for purpose in brief.purposes.into_boxed() {
        purposes.push(maps::status_purpose_to_domain(purpose)).expect("brief purposes fit");
    }
    let mut tones = List::with_capacity(points.len());
    let mut stored_tones = brief.tones.into_boxed().into_iter();
    for _ in &points {
        let tone = stored_tones.next().unwrap_or(w::PointTone::None);
        let tone = maps::point_tone_to_domain(tone);
        tones.push(tone).expect("one tone per point");
    }
    d::Brief {
        points: points.into_boxed(),
        tones: tones.into_boxed(),
        purposes: purposes.into_boxed(),
        at: convert::wall_to_domain(brief.at),
        landed: brief.landed,
        findings: brief.findings,
        main: brief.main,
    }
}

pub(super) fn encode_facts(row: &d::ProjectFacts) -> w::ProjectFacts {
    maps::project_facts_to_record(row).expect(super::FITS)
}
pub(super) fn decode_facts(row: w::ProjectFacts) -> d::ProjectFacts {
    crate::generated::store::project_facts_to_domain(row)
}

pub(super) fn encode_person_brief(row: &d::PersonBrief) -> w::PersonBrief {
    crate::generated::store::person_brief_to_record(row)
}

pub(super) fn decode_person_brief(row: w::PersonBrief) -> d::PersonBrief {
    crate::generated::store::person_brief_to_domain(row)
}

pub(super) fn encode_looked(row: &d::Looked) -> w::Looked {
    crate::generated::store::looked_to_record(row)
}

pub(super) fn decode_looked(row: w::Looked) -> d::Looked {
    crate::generated::store::looked_to_domain(row)
}
