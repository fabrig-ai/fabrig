//! Derive the played story until the hosts lay the arrival (temper/docs/design/playground.md, 5.1).
use super::{Piece, Shape, find_piece};
use crate::{Refusal, read};
use alloc::boxed::Box;
use jig_protocol_config::Path;
use skein_lib::{Duration, List, Map};
use temper_engine_domain_forge_vocabulary::playground_story::{
    Act, Arrival, ChatKind, PieceState, Requester, Seed, SeedPiece, Triaged,
};

pub(super) fn derive(work: &[Piece], seed: &Seed) -> Result<(Box<[Act]>, Arrival), Refusal> {
    let launches = work.len().saturating_add(seed.chats.len()).saturating_add(2); // Triager and await
    let mut acts = Map::with_capacity(u32::try_from(launches).expect("bounded work and chats"));
    let chats_path = Path::root().member(b"chats");
    for (i, chat) in seed.chats.iter().enumerate() {
        let ask_temper = chat.kind == ChatKind::AskTemper;
        let act = Act::Chat { name: chat.name.clone(), words: chat.words.clone(), ask_temper };
        add(&mut acts, chat.times.created, act, &read::index(&chats_path, i).member(b"created"))?;
    }
    let Some(role) = &seed.triager else { unreachable!("Whiteboard names its Triager") };
    let act = Act::Triager { name: role.name.clone(), words: role.words.clone() };
    add(&mut acts, role.times.created, act, &Path::root().member(b"triager").member(b"created"))?;

    let mut marks = Arrival { triager: Some(role.name.clone()), brief: seed.brief.is_some(), ..Arrival::default() };
    let mut landed = List::with_capacity(u32::try_from(work.len()).expect("bounded work list"));
    let mut await_at = None;
    for piece in &seed.pieces {
        // The played story binds source pieces, not the inner way-chain entries.
        let Some(source) = find_piece(work, &piece.name) else { continue };
        let path = source.path.member(b"at");
        if let Some(act) = launch(source, piece) {
            add(&mut acts, piece.times.created, act, &path.member(b"created"))?;
        }
        match &piece.state {
            PieceState::Landed { .. } => {
                landed.push(piece.name.clone()).expect("one mark per source piece");
                let event = piece.times.activity;
                await_at = Some(await_at.unwrap_or(event).min(event));
            }
            PieceState::Asking { .. } => {
                if marks.question.replace(piece.name.clone()).is_some() {
                    return Err(read::why(&path.member(b"state"), b"the played arrival marks one question"));
                }
            }
            PieceState::Checking { .. } => {
                if piece.way.as_ref() == b"land" && marks.landing.is_none() {
                    marks.landing = Some(piece.name.clone());
                } else if piece.requester == Requester::Triager && marks.checking.is_none() {
                    marks.checking = Some(Triaged { role: role.name.clone(), title: piece.title.clone() });
                } else {
                    return Err(read::why(
                        &path.member(b"state"),
                        b"the played arrival marks one landing and one Triager change in CI",
                    ));
                }
            }
            PieceState::Waiting | PieceState::Running | PieceState::Ended { .. } => {}
        }
    }
    marks.landed = landed.into_boxed();
    if let Some(at) = await_at {
        // Wait at the latest landing's offset, before the next admission in the play.
        let act = Act::Await { landed: marks.landed.clone() };
        add(&mut acts, at, act, &Path::root().member(b"work"))?;
    }
    let mut ordered = List::with_capacity(acts.len());
    for (_, act) in &acts {
        match act {
            Act::Work { name, after, .. } => {
                let piece = find_piece(work, name).expect("derived Work names its source");
                for dependency in after {
                    if !bound(ordered.as_slice(), dependency) {
                        return Err(read::why(
                            &piece.path.member(b"after"),
                            b"dependency must bind before the work is admitted",
                        ));
                    }
                }
            }
            Act::Chat { .. } | Act::Accept { .. } | Act::Triager { .. } | Act::Await { .. } => {}
        }
        ordered.push(act.clone()).expect("one act per event");
    }
    Ok((ordered.into_boxed(), marks))
}

fn launch(source: &Piece, piece: &SeedPiece) -> Option<Act> {
    match &piece.requester {
        Requester::Person => Some(Act::Work {
            name: piece.name.clone(),
            way: piece.way.clone(),
            words: piece.words.clone(),
            after: piece.after.clone(),
        }),
        Requester::Chat(chat) => {
            let goals = match &source.shape {
                Shape::Milestone(goals) => goals.clone(),
                Shape::Goal(_) | Shape::Patch(_) => Box::new([]),
            };
            Some(Act::Accept { name: piece.name.clone(), chat: chat.clone(), way: piece.way.clone(), goals })
        }
        Requester::Piece(_) | Requester::Triager => None,
    }
}

fn bound(acts: &[Act], dependency: &[u8]) -> bool {
    for act in acts {
        match act {
            Act::Work { name, .. } if name.as_ref() == dependency => return true,
            Act::Accept { name, goals, .. } => {
                if name.as_ref() == dependency {
                    return true;
                }
                for goal in goals {
                    if goal.as_ref() == dependency {
                        return true;
                    }
                }
            }
            Act::Chat { .. } | Act::Work { .. } | Act::Triager { .. } | Act::Await { .. } => {}
        }
    }
    false
}

fn add(acts: &mut Map<u64, Act>, ago: Duration, act: Act, path: &Path) -> Result<(), Refusal> {
    let key = u64::MAX.saturating_sub(ago.as_nanos()); // oldest launch first
    if acts.insert(key, act).expect("bounded acts").is_some() {
        return Err(read::why(path, b"played events need distinct offsets to order them"));
    }
    Ok(())
}
