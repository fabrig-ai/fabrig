//! Check the facts and expand the way chains (temper/docs/design/protocol/setup/playground-laying.md, 2 and 6).
use super::{At, AtState, Build, File, Goal, Offer, Piece, Route, Shape, Text, find_piece};
use crate::{Refusal, forge, read};
use alloc::boxed::Box;
use jig_protocol_config::Path;
use skein_lib::{Duration, List, Map};
use temper_engine_domain_forge_vocabulary::playground_story::{
    Name, PieceState, Requester, SeedCheck, SeedFile, SeedPiece, SeedResult, SeedTimes,
};

#[derive(Debug)]
pub(super) enum Origin {
    Chat { name: Name, way: Text },
    Milestone(Name),
    Triager,
}

pub(super) type Origins = Map<Name, Origin>;

pub(super) fn bind(origins: &mut Origins, name: &Name, origin: Origin, p: &Path) -> Result<(), Refusal> {
    if origins.insert(name.clone(), origin).expect("at most one origin per piece name").is_some() {
        return Err(read::why(p, b"this piece already has a requester"));
    }
    Ok(())
}

pub(super) fn fits(piece: &Piece, way: &[u8]) -> bool {
    match &piece.shape {
        Shape::Patch(_) => way == b"change" || way == b"land",
        Shape::Goal(_) => way == b"goal",
        Shape::Milestone(_) => way == b"milestone",
    }
}

pub(super) fn offer(
    origins: &mut Origins,
    work: &[Piece],
    name: &Name,
    offer: &Offer,
    accepted: bool,
    path: &Path,
) -> Result<(), Refusal> {
    let target = find_piece(work, &offer.work).expect("checked offer target");
    if accepted != target.at.is_some() {
        return Err(read::why(&path.member(b"offer"), b"offered work has arrival facts only if already accepted"));
    }
    bind(origins, &offer.work, Origin::Chat { name: name.clone(), way: offer.way.clone() }, &path.member(b"offer"))
}

fn milestones(work: &[Piece], origins: &mut Origins) -> Result<(), Refusal> {
    for parent in work {
        let goals = match &parent.shape {
            Shape::Milestone(goals) => goals,
            Shape::Patch(_) | Shape::Goal(_) => continue,
        };
        let p = parent.path.member(b"goals");
        if origins.get(&parent.name).is_none() {
            return Err(read::why(&p, b"a milestone needs its chat's offer"));
        }
        for (i, name) in goals.iter().enumerate() {
            let path = read::index(&p, i);
            let Some(goal) = find_piece(work, name) else { return Err(read::why(&path, b"names no goal")) };
            if goal.at.is_some() != parent.at.is_some() {
                return Err(read::why(
                    &goal.path.member(b"at"),
                    b"milestone and goal must both be in the arrival or both outside it",
                ));
            }
            if let Some(at) = &goal.at {
                let outer = parent.at.as_ref().expect("both are seeded").times;
                if at.times.created > outer.created || at.times.activity < outer.activity {
                    return Err(read::why(&goal.path.member(b"at"), b"goal's times are outside its milestone's"));
                }
            }
            for after in &goal.after {
                if !goals.get(..i).expect("goal list prefix").contains(after) {
                    return Err(read::why(&goal.path.member(b"after"), b"must name earlier goals of this milestone"));
                }
            }
            bind(origins, name, Origin::Milestone(parent.name.clone()), &path)?;
        }
    }
    Ok(())
}

pub(super) fn pieces(work: &[Piece], origins: &mut Origins, approval: &[u8]) -> Result<Box<[SeedPiece]>, Refusal> {
    milestones(work, origins)?;
    // The screenplay's bounded work list expands to at most four entries per piece.
    let mut entries = List::with_capacity(u32::try_from(work.len()).expect("bounded work").saturating_mul(4));
    for (i, piece) in work.iter().enumerate() {
        let origin = origins.get(&piece.name);
        if let Some(Origin::Milestone(_)) = origin {
            continue; // emitted below its parent, in goal document order
        }
        for after in &piece.after {
            let earlier = work.get(..i).expect("work list prefix");
            if find_piece(earlier, after).is_none() || piece.at.is_none() {
                return Err(read::why(&piece.path.member(b"after"), b"must name earlier seeded work"));
            }
        }
        let Some(at) = &piece.at else {
            if origin.is_none() {
                return Err(read::why(&piece.path.member(b"at"), b"work belongs to neither the arrival nor an offer"));
            }
            continue;
        };
        expand(&mut entries, work, piece, at, origin, approval)?;
        match &piece.shape {
            Shape::Milestone(goals) => {
                for name in goals {
                    let goal = find_piece(work, name).expect("checked goal reference");
                    expand(
                        &mut entries,
                        work,
                        goal,
                        goal.at.as_ref().expect("checked goal facts"),
                        origins.get(name),
                        approval,
                    )?;
                }
            }
            Shape::Patch(_) | Shape::Goal(_) => {}
        }
    }
    Ok(entries.into_boxed())
}

// Also find the earliest usable time inside the parent's lifetime: a child
// implementing a piece cannot start while that piece is waiting on a prerequisite.
fn ready(work: &[Piece], piece: &Piece, at: &At) -> Result<Duration, Refusal> {
    let path = piece.path.member(b"after");
    let waiting = match at.state {
        AtState::Waiting => true,
        AtState::Asking | AtState::Running | AtState::Checking(_) | AtState::Landed => false,
    };
    if waiting && piece.after.is_empty() {
        return Err(read::why(&path, b"waiting work needs an unfinished prerequisite"));
    }
    let mut ready = at.times.created;
    for name in &piece.after {
        let Some(Piece { at: Some(prior), .. }) = find_piece(work, name) else {
            return Err(read::why(&path, b"dependency must name a seeded piece"));
        };
        match &prior.state {
            AtState::Landed if !waiting && prior.times.activity > at.times.activity => {
                ready = ready.min(prior.times.activity);
            }
            AtState::Checking(_) | AtState::Waiting | AtState::Asking if waiting => {}
            AtState::Landed | AtState::Asking | AtState::Waiting | AtState::Running | AtState::Checking(_) => {
                return Err(read::why(
                    &path,
                    b"prerequisite must still be in flight if waiting, or already landed before work advanced",
                ));
            }
        }
    }
    Ok(ready)
}

fn identity<'a>(piece: &Piece, origin: Option<&'a Origin>) -> (&'a [u8], Requester) {
    match origin {
        Some(Origin::Chat { name, way }) => (way, Requester::Chat(name.clone())),
        Some(Origin::Milestone(name)) => (b"goal", Requester::Piece(name.clone())),
        Some(Origin::Triager) => (b"change", Requester::Triager),
        None => {
            let way: &[u8] = match &piece.shape {
                Shape::Patch(_) => b"change",
                Shape::Goal(_) => b"goal",
                Shape::Milestone(_) => b"milestone", // refused by milestones()
            };
            (way, Requester::Person)
        }
    }
}

fn expand(
    out: &mut List<SeedPiece>,
    work: &[Piece],
    piece: &Piece,
    at: &At,
    origin: Option<&Origin>,
    approval: &[u8],
) -> Result<(), Refusal> {
    let path = piece.path.member(b"at");
    let (way, requester) = identity(piece, origin);
    if !fits(piece, way) {
        return Err(read::why(&path.member(b"state"), b"requester's way does not fit the piece"));
    }
    let spend = match &piece.shape {
        Shape::Goal(goal) => goal.budget,
        Shape::Milestone(_) | Shape::Patch(_) => None,
    };
    let ready = ready(work, piece, at)?;
    let state = state(piece, at, &path)?;
    if at.reviewed && !(way == b"change" && is_at_landed(at)) {
        return Err(read::why(&path.member(b"reviewed"), b"this piece has not reached approval of its change"));
    }
    out.push(SeedPiece {
        name: piece.name.clone(),
        way: way.into(),
        title: piece.title.clone(),
        words: super::words(&piece.title, &piece.words),
        requester,
        after: piece.after.clone(),
        spend,
        conversation: Box::new([]),
        times: at.times,
        state,
    })
    .expect("at most four entries per work row");
    let times = SeedTimes { created: ready, activity: at.times.activity };
    match &piece.shape {
        Shape::Goal(goal) if is_at_landed(at) => goal_change(out, piece, goal, times, &path),
        Shape::Patch(edit) if way == b"change" && is_delivered(at) => {
            if edit.review_fix.is_some() || edit.ci_fix.is_some() {
                return Err(read::why(
                    &path.member(b"state"),
                    b"arrival does not describe the repaired head's history",
                ));
            }
            agents(out, &piece.name, &piece.title, &piece.words, times, at.reviewed.then_some(approval), &path)
        }
        Shape::Patch(_) | Shape::Goal(_) | Shape::Milestone(_) => Ok(()),
    }
}

fn is_at_landed(at: &At) -> bool {
    match &at.state {
        AtState::Landed => true,
        AtState::Asking | AtState::Waiting | AtState::Running | AtState::Checking(_) => false,
    }
}

fn is_delivered(at: &At) -> bool {
    match &at.state {
        AtState::Landed | AtState::Checking(_) => true,
        AtState::Asking | AtState::Waiting | AtState::Running => false,
    }
}

fn state(piece: &Piece, at: &At, path: &Path) -> Result<PieceState, Refusal> {
    let state = match &at.state {
        AtState::Asking => match &piece.shape {
            Shape::Goal(Goal { route: Route::Ask(question), .. }) => {
                let [first, second] = &question.choices;
                PieceState::Asking {
                    question: question.words.clone(),
                    choices: Box::new([first.words.clone(), second.words.clone()]),
                    card_question: question.card_title.clone(),
                    why: question.why.clone(),
                }
            }
            Shape::Goal(Goal { route: Route::Build(_), .. }) | Shape::Patch(_) | Shape::Milestone(_) => {
                return Err(read::why(&path.member(b"state"), b"asking needs a goal with a question"));
            }
        },
        AtState::Waiting => match &piece.shape {
            Shape::Patch(_) | Shape::Goal(_) => PieceState::Waiting,
            Shape::Milestone(_) => {
                return Err(read::why(&path.member(b"state"), b"this milestone's offer already started its goals"));
            }
        },
        AtState::Running => match &piece.shape {
            Shape::Milestone(_) => PieceState::Running,
            Shape::Patch(_) | Shape::Goal(_) => {
                return Err(read::why(&path.member(b"state"), b"only a milestone is running at arrival"));
            }
        },
        AtState::Checking(checks) => match &piece.shape {
            Shape::Patch(edit) => {
                let mut states = List::with_capacity(u32::try_from(checks.len()).expect("bounded contexts"));
                for check in checks {
                    states.push(check.state).expect("one state per context");
                }
                PieceState::Checking { files: files(&edit.files), checks: states.into_boxed() }
            }
            Shape::Goal(_) | Shape::Milestone(_) => {
                return Err(read::why(&path.member(b"state"), b"only a change or land checks a head"));
            }
        },
        AtState::Landed => match &piece.shape {
            Shape::Goal(goal) => PieceState::Landed { files: Box::new([]), report: Some(goal.report.clone()) },
            Shape::Patch(edit) => PieceState::Landed { files: files(&edit.files), report: None },
            Shape::Milestone(_) => {
                return Err(read::why(&path.member(b"state"), b"a milestone does not land a change"));
            }
        },
    };
    Ok(state)
}

fn files(source: &[File]) -> Box<[SeedFile]> {
    let mut files = List::with_capacity(u32::try_from(source.len()).expect("bounded files"));
    for file in source {
        files.push(SeedFile { path: file.path.clone(), content: file.content.clone() }).expect("one value per file");
    }
    files.into_boxed()
}

fn goal_change(
    out: &mut List<SeedPiece>,
    goal: &Piece,
    spec: &Goal,
    times: SeedTimes,
    path: &Path,
) -> Result<(), Refusal> {
    let build = match &spec.route {
        Route::Build(build) => build,
        Route::Ask(_) => {
            return Err(read::why(&path.member(b"state"), b"a landed goal needs a landed change with a known patch"));
        }
    };
    let Build { title, words, patch: edit } = build;
    if edit.review_fix.is_some() || edit.ci_fix.is_some() {
        return Err(read::why(&path.member(b"state"), b"arrival does not describe the repaired head's history"));
    }
    let change = read::joined(&[&goal.name, b"/change"]);
    // The change ended before the goal reported and its closer landed.
    let activity = times.activity.saturating_add(Duration::from_secs(1));
    let times = SeedTimes { created: times.created, activity };
    out.push(SeedPiece {
        name: change.clone(),
        way: b"change".as_slice().into(),
        title: title.clone(),
        words: super::words(title, words),
        requester: Requester::Piece(goal.name.clone()),
        after: Box::new([]),
        spend: None,
        conversation: Box::new([]),
        times,
        state: PieceState::Landed { files: files(&edit.files), report: None },
    })
    .expect("at most four entries per work row");
    agents(out, &change, title, words, times, None, path)
}

fn agents(
    out: &mut List<SeedPiece>,
    change: &Name,
    title: &[u8],
    words: &[u8],
    times: SeedTimes,
    approval: Option<&[u8]>,
    path: &Path,
) -> Result<(), Refusal> {
    // The producer and any reviewer ended before the head was pushed or landed.
    let build_start = times.activity.saturating_add(Duration::from_secs(3));
    let build_end = times.activity.saturating_add(Duration::from_secs(2));
    if build_start > times.created || build_end >= build_start {
        return Err(read::why(&path.member(b"activity"), b"no time for the change's agents inside their parent"));
    }
    agent(
        out,
        change,
        b"build",
        title,
        words,
        SeedTimes { created: build_start, activity: build_end },
        SeedResult::Change,
    );
    if let Some(approval) = approval {
        let review_end = times.activity.saturating_add(Duration::from_secs(1));
        agent(
            out,
            change,
            b"review",
            title,
            words,
            SeedTimes { created: build_end, activity: review_end },
            SeedResult::Approved { words: approval.into() },
        );
    }
    Ok(())
}

fn agent(
    out: &mut List<SeedPiece>,
    change: &Name,
    way: &[u8],
    title: &[u8],
    words: &[u8],
    times: SeedTimes,
    result: SeedResult,
) {
    out.push(SeedPiece {
        name: read::joined(&[change, b"/", way]),
        way: way.into(),
        title: title.into(),
        words: super::words(title, words),
        requester: Requester::Piece(change.clone()),
        after: Box::new([]),
        spend: None,
        conversation: Box::new([]),
        times,
        state: PieceState::Ended { result },
    })
    .expect("at most four entries per work row");
}

pub(in crate::whiteboard) fn check_ci(work: &[Piece], ci: Option<&forge::Ci>) -> Result<(), Refusal> {
    let stall = temper_engine_service_vocabulary::limits::stock().forge.change_policy.stall;
    for piece in work {
        let Some(At { state: AtState::Checking(checks), times, .. }) = &piece.at else { continue };
        let path = piece.path.member(b"at").member(b"checks");
        let Some(forge::Ci::Sequence { contexts, .. }) = ci else {
            return Err(read::why(&path, b"checking work needs the repository's CI sequence"));
        };
        if contexts.len() != checks.len() {
            return Err(read::why(&path, b"expected one state per CI context"));
        }
        let mut running = false;
        let mut since = times.activity;
        for (i, (context, check)) in contexts.iter().zip(checks).enumerate() {
            let row = read::index(&path, i);
            if context != &check.context {
                return Err(read::why(&row.member(b"context"), b"must follow the repository's CI context order"));
            }
            match check.state {
                SeedCheck::Passed { ago } if !running && ago <= since => since = ago,
                SeedCheck::Running { left } if !running => {
                    if left == Duration::ZERO || left > stall {
                        return Err(read::why(
                            &row.member(b"left"),
                            b"expected positive time within the stock change stall bound",
                        ));
                    }
                    running = true;
                }
                SeedCheck::Blocked if running => {}
                SeedCheck::Passed { .. } | SeedCheck::Running { .. } | SeedCheck::Blocked => {
                    return Err(read::why(
                        &row,
                        b"expected passed checks in time order, then one running, then any blocked",
                    ));
                }
            }
        }
        if !running {
            return Err(read::why(&path, b"a checking head must have a running check"));
        }
    }
    Ok(())
}
