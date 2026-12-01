//! The class shared by a repair, its escalation and the holder's read (temper/docs/design/domain/red-repairs.md, 4.1).
use super::{Domain, Env, FindingRefusal, Limits, append, forge};
use alloc::boxed::Box;
use skein_lib::{Decimal, List, Wall, bytes};
use temper_protocol_reaches::{Act, Ask, Kind, Reach, judge};

#[derive(Clone, Copy)]
pub(super) struct Judgement {
    pub(super) party: u64,
    pub(super) reach: Reach,
    pub(super) room: bool,
}

impl Judgement {
    pub(super) fn decides(self) -> bool {
        self.room && self.reach.decided()
    }

    pub(super) fn row(self, project: u32, task: u64, at: Wall, question: Box<[u8]>) -> forge::Decided {
        forge::Decided {
            project,
            number: 0,
            party: self.party,
            task,
            at,
            question,
            options: Box::new([]),
            took: None,
            why: Box::new([]),
            reach: self.reach,
            overturned: false,
            goal: None,
            answered: None,
            suggestion: None,
        }
    }
}

pub(super) fn for_task(
    domain: &Domain,
    env: &Env<Limits>,
    project: u32,
    row: Option<&jig_domain_contract::ops::RunContext>,
) -> Option<Judgement> {
    let row = row?;
    let party = crate::route::decided::person(domain.config.forge_connector, row)?;
    let classes = domain.forge.project_classes(project);
    let reach = judge(
        &classes,
        &Ask {
            kind: Kind::Findings,
            paths: &[],
            under: classes.acting(Act::Repair),
            away: domain.forge.person_away_at(party, project, env.wall),
            always: crate::route::decided::always(&row.spec.words),
        },
    );
    Some(Judgement {
        party,
        reach,
        room: domain.forge.decided_room(&crate::translate::environment_forge(env), project),
    })
}

pub(super) fn refusal(project: u32, number: u32, more: &[u32], decides: bool) -> FindingRefusal {
    let (judgement, act): (&[u8], &[u8]) = if decides { (b"decide", b"repair") } else { (b"ask", b"escalate") };
    FindingRefusal::Words(bytes::concat(&[
        b"routine repairs ",
        judgement,
        b" in project ",
        Decimal::of(u64::from(project)).as_bytes(),
        b": ",
        act,
        b" findings ",
        &addresses(project, number, more),
    ]))
}

pub(super) fn addresses(project: u32, number: u32, more: &[u32]) -> Box<[u8]> {
    let mut text = List::uncapped();
    let project = Decimal::of(u64::from(project));
    for (at, &number) in core::slice::from_ref(&number).iter().chain(more).enumerate() {
        if at != 0 {
            append(&mut text, b", ");
        }
        append(&mut text, project.as_bytes());
        append(&mut text, b"/");
        append(&mut text, Decimal::of(u64::from(number)).as_bytes());
    }
    text.into_boxed()
}
