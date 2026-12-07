//! A standing role fills template 7 (domain/agent/standing.md, 6).
use super::{Call, Failed, Limits, Prepared, Request, c, empty, number, render, shapes, words};
use crate::jig::{
    argv,
    call::{Value, repeated, value},
    rows::ROLE_START_CADENCE,
};
use alloc::boxed::Box;

pub(super) fn start(
    call: &Call,
    me: &c::Me,
    limits: &Limits,
    parts: &dyn render::Parts,
    warnings: &mut Box<[u8]>,
) -> Prepared {
    let project = super::super::reads::project(call, me).ok_or(Failed::Fixed(b"unknown project"))?;
    let cadence = if let Some(Value::Text(text)) = value(call, usize::from(ROLE_START_CADENCE)) {
        Some(argv::cadence(text).ok_or(Failed::Fixed(b"invalid role cadence"))?)
    } else {
        None
    };
    let (words, notices) = parts.role_words(
        words(call, 2, limits)?,
        repeated(call, 4).unwrap_or_default(),
        repeated(call, 5).unwrap_or_default(),
        repeated(call, 6).unwrap_or_default(),
        repeated(call, 7).unwrap_or_default(),
        limits.words,
    )?;
    *warnings = notices;
    let draft = shapes::GoalDraft {
        cadence,
        words,
        executor: c::Executor::Agent { charter: u32::try_from(number(call, 3).unwrap_or(13)).expect("charter fits") },
        budget: number(call, 1).expect("period budget"),
        deadline: None,
        priority: None,
        llm: None,
    };
    match shapes::set_goal_from(me, project, 7, draft, empty(limits)) {
        shapes::Judged::Create(ask) => Ok((Request::Ask(ask), None)),
        shapes::Judged::Propose { ask, to } => Ok((Request::Ask(ask), Some(to))),
        shapes::Judged::Refused(why) => Err(refused(&why, limits)),
        shapes::Judged::NotOffered(why) => Err(Failed::Fixed(match why {
            shapes::NotOffered::Project => b"unknown project",
            shapes::NotOffered::Template => b"standing role template 7 not offered",
            shapes::NotOffered::ChipExecutor => b"role charter not offered",
            shapes::NotOffered::Ceiling => b"role budget or deadline exceeds the project's offered ceiling",
            shapes::NotOffered::Creating => b"project has no creating offer",
        })),
    }
}

fn refused(why: &c::Refusal, limits: &Limits) -> Failed {
    let book = render::document::phrasebook(limits.text);
    let mut measure = render::Text::measure();
    render::acts::refusal(why, &book, &mut measure);
    let mut out = render::Text::writing_exact(measure);
    render::acts::refusal(why, &book, &mut out);
    Failed::Detail(out.finish())
}
