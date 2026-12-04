//! A stray's turn, part or output record waits by value for adoption. A live attempt
//! transfers the value and keeps only its admission until commitment.

use skein_lib::{Id, Queue, Token};

use crate::attempt::{Attempt, State, Where};
use crate::boundary::Request;
use crate::channel;
use crate::domain::Domain;
use crate::facts::Fact;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) enum Kind {
    Turn,
    Part,
    Output,
}

impl Kind {
    fn prefix(self, entry: &Attempt) -> u32 {
        match self {
            Self::Turn => entry.kept,
            Self::Part => entry.kept_part,
            Self::Output => entry.kept_output,
        }
    }
}

#[derive(Hash, Debug)]
pub(crate) enum Piece {
    Turn(jig_domain_link::Turn),
    Part(jig_domain_link::Part),
    Output(jig_domain_link::Output),
}

impl Piece {
    const fn key(&self) -> (Kind, u32) {
        match self {
            Self::Turn(turn) => (Kind::Turn, turn.turn),
            Self::Part(part) => (Kind::Part, part.number),
            Self::Output(output) => (Kind::Output, output.number),
        }
    }

    fn bytes(&self) -> u64 {
        match self {
            Self::Turn(turn) => skein_lib::length::len_u64(turn.body.len()),
            Self::Part(part) => skein_lib::length::len_u64(part.body.len()),
            Self::Output(output) => output.part.owned_bytes(),
        }
    }

    fn handed(self, run: Token, attempt: Token) -> Request {
        match self {
            Self::Turn(turn) => Request::Turned { run, attempt, turn },
            Self::Part(part) => Request::Parted { run, attempt, part },
            Self::Output(output) => Request::Outputted { run, attempt, output },
        }
    }
}

#[derive(Hash, Debug)]
pub(crate) enum Pending {
    Held(Piece),
    Handed,
}

pub(crate) fn remove(domain: &mut Domain, key: &(Id<Attempt>, Kind, u32)) -> Pending {
    let pending = domain.turns.remove(key).expect("the pending piece is present");
    match &pending {
        Pending::Held(piece) => {
            domain.turn_bytes = domain.turn_bytes.checked_sub(piece.bytes()).expect("the fleet held these bytes");
        }
        Pending::Handed => {}
    }
    pending
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Face {
    Live { channel: Option<Token> },
    Stray { channel: Option<Token> },
    Fenced { channel: Option<Token> },
    Unplaced,
}

fn contact(domain: &Domain, at: Where) -> Option<Token> {
    match at {
        Where::On(id) => Some(channel::token(&domain.channels, id)),
        Where::Adrift { .. } => None,
    }
}

fn face(domain: &Domain, entry: &Attempt, kind: Kind) -> Face {
    match &entry.state {
        State::Handed { at } | State::Kept { at, .. } if kind == Kind::Output => {
            Face::Fenced { channel: contact(domain, *at) }
        }
        State::Claimed { at, .. } | State::Handed { at } => Face::Live { channel: contact(domain, *at) },
        State::Stray { at, .. } | State::Kept { at, .. } => Face::Stray { channel: contact(domain, *at) },
        State::Cancelled { at, .. } | State::Crossed { at, .. } | State::Fenced { at } => {
            Face::Fenced { channel: contact(domain, *at) }
        }
        State::Acknowledged { .. } | State::Closed => Face::Fenced { channel: None },
        State::Waiting { .. } | State::Adopted { .. } => Face::Unplaced,
    }
}

fn acknowledged(kind: Kind, channel: Token, run: Token, attempt: Token, turn: u32, out: &mut Queue<Request>) {
    out.push(match kind {
        Kind::Turn => Request::AcknowledgeTurn { channel, run, attempt, turn },
        Kind::Part => Request::AcknowledgePart { channel, run, attempt, part: turn },
        Kind::Output => Request::AcknowledgeOutput { channel, run, attempt, output: turn },
    });
}

fn blocked(kind: Kind, channel: Token, run: Token, attempt: Token, turn: u32) -> Request {
    match kind {
        Kind::Turn => Request::TurnBusy { channel, run, attempt, turn },
        Kind::Part => Request::PartBusy { channel, run, attempt, part: turn },
        Kind::Output => Request::OutputBusy { channel, run, attempt, output: turn },
    }
}

pub(crate) fn received(
    domain: &mut Domain,
    channel: Token,
    run: Token,
    attempt: Token,
    piece: Piece,
    out: &mut Queue<Request>,
) {
    let (kind, number) = piece.key();
    if !domain.tokens.contains_key(&channel) || number == 0 {
        domain.facts.push(Fact::Dropped);
        return;
    }
    let Some(&id) = domain.names.get(&(run, attempt)) else {
        acknowledged(kind, channel, run, attempt, number, out);
        domain.facts.push(Fact::Dropped);
        return;
    };
    let entry = domain.attempts.get(id).expect("a named attempt is tracked");
    if entry.job.is_some() && kind != Kind::Output {
        domain.facts.push(Fact::Dropped);
        return;
    }
    let stray = match face(domain, entry, kind) {
        Face::Live { channel: Some(owned) } if owned == channel => false,
        Face::Stray { channel: Some(owned) } if owned == channel => true,
        Face::Fenced { channel: owned } if kind == Kind::Output || owned == Some(channel) => {
            acknowledged(kind, channel, run, attempt, number, out);
            domain.facts.push(Fact::Dropped);
            return;
        }
        Face::Live { .. } | Face::Stray { .. } | Face::Fenced { .. } | Face::Unplaced => {
            domain.facts.push(Fact::Dropped);
            return;
        }
    };
    if number <= kind.prefix(entry) {
        acknowledged(kind, channel, run, attempt, number, out);
        domain.facts.push(Fact::Dropped);
        return;
    }
    let key = (id, kind, number);
    if domain.turns.contains_key(&key) {
        domain.facts.push(Fact::Dropped);
        return;
    }
    if domain.turns.len() == domain.turns.capacity() {
        out.push(blocked(kind, channel, run, attempt, number));
        domain.facts.push(Fact::Dropped);
        return;
    }
    if stray {
        domain.turn_bytes = domain.turn_bytes.checked_add(piece.bytes()).expect("held piece bytes fit u64");
        let old = domain.turns.insert(key, Pending::Held(piece)).expect("room for the held piece");
        assert!(old.is_none(), "fresh piece admission");
    } else {
        hand(domain, key, piece, run, attempt, out);
    }
}

fn hand(
    domain: &mut Domain,
    key: (Id<Attempt>, Kind, u32),
    piece: Piece,
    run: Token,
    attempt: Token,
    out: &mut Queue<Request>,
) {
    let old = domain.turns.insert(key, Pending::Handed).expect("room for the handed piece");
    assert!(old.is_none(), "fresh handed admission");
    out.push(piece.handed(run, attempt));
}

/// The parent commits turns consecutively and acknowledges parts in order. A stale
/// completion after an attempt retires changes nothing. The admission is
/// released even while its worker is away; replay uses the kept prefix.
pub(crate) fn kept(domain: &mut Domain, kind: Kind, run: Token, attempt: Token, turn: u32, out: &mut Queue<Request>) {
    let Some(&id) = domain.names.get(&(run, attempt)) else { return };
    let entry = domain.attempts.get_mut(id).expect("a named attempt is tracked");
    if (entry.job.is_some() && kind != Kind::Output) || turn <= kind.prefix(entry) {
        return;
    }
    match kind {
        Kind::Turn => {
            assert!(entry.kept.checked_add(1) == Some(turn), "the parent commits turns consecutively");
            entry.kept = turn;
        }
        Kind::Part => {
            assert!(entry.kept_part.checked_add(1) == Some(turn), "the parent keeps parts consecutively");
            entry.kept_part = turn;
        }
        Kind::Output => {
            assert!(entry.kept_output.checked_add(1) == Some(turn), "the parent settles output consecutively");
            entry.kept_output = turn;
        }
    }
    // Handed metadata owns no payload. Held bodies are dropped by resume.
    match domain.turns.get(&(id, kind, turn)) {
        Some(Pending::Handed) => {
            domain.turns.remove(&(id, kind, turn));
        }
        Some(Pending::Held(_)) => domain.turning = true,
        None => {}
    }
    let entry = domain.attempts.get(id).expect("a named attempt is tracked");
    match face(domain, entry, kind) {
        Face::Live { channel: Some(channel) }
        | Face::Stray { channel: Some(channel) }
        | Face::Fenced { channel: Some(channel) } => acknowledged(kind, channel, run, attempt, turn, out),
        Face::Live { channel: None }
        | Face::Stray { channel: None }
        | Face::Fenced { channel: None }
        | Face::Unplaced => {}
    }
}

pub(crate) fn busy(domain: &mut Domain, kind: Kind, run: Token, attempt: Token, turn: u32, out: &mut Queue<Request>) {
    let Some(&id) = domain.names.get(&(run, attempt)) else { return };
    match domain.turns.get(&(id, kind, turn)) {
        Some(Pending::Handed) => {
            domain.turns.remove(&(id, kind, turn));
        }
        Some(Pending::Held(_)) | None => return,
    }
    let entry = domain.attempts.get(id).expect("a named attempt is tracked");
    match face(domain, entry, kind) {
        Face::Live { channel: Some(channel) } => out.push(blocked(kind, channel, run, attempt, turn)),
        Face::Live { channel: None } | Face::Stray { .. } | Face::Fenced { .. } | Face::Unplaced => {}
    }
}

/// One admission's next action, selected by a bounded scan. Held stray
/// bodies wait; handed metadata waits for the parent. No ready spin while
/// either waits. Every attempt transition schedules another scan.
pub(crate) fn resume(domain: &mut Domain, out: &mut Queue<Request>) {
    let mut ready: Option<(Id<Attempt>, Kind, u32)> = None;
    for (&key, pending) in &domain.turns {
        let action = match domain.attempts.get(key.0) {
            None => true,
            Some(entry) if entry.job.is_some() && key.1 != Kind::Output => true,
            Some(entry) => match face(domain, entry, key.1) {
                Face::Fenced { .. } => true,
                Face::Live { .. } => match pending {
                    Pending::Held(_) => true,
                    Pending::Handed => key.2 <= key.1.prefix(entry),
                },
                Face::Stray { .. } => key.2 <= key.1.prefix(entry),
                Face::Unplaced => false,
            },
        };
        if action {
            ready = Some(key);
            break;
        }
    }
    let Some(key) = ready else {
        domain.turning = false;
        return;
    };
    let pending = remove(domain, &key);
    match pending {
        Pending::Handed => {}
        Pending::Held(piece) => {
            let Some(entry) = domain.attempts.get(key.0) else {
                domain.facts.push(Fact::Dropped);
                return;
            };
            let kind = key.1;
            if entry.job.is_some() && kind != Kind::Output {
                domain.facts.push(Fact::Dropped);
                return;
            }
            let (run, attempt, turn) = (entry.run, entry.token, key.2);
            let kept = turn <= kind.prefix(entry);
            match face(domain, entry, kind) {
                Face::Live { .. } if !kept => {
                    hand(domain, key, piece, run, attempt, out);
                }
                Face::Live { channel } | Face::Stray { channel } | Face::Fenced { channel } => {
                    if let Some(channel) = channel {
                        acknowledged(kind, channel, run, attempt, turn, out);
                    }
                    domain.facts.push(Fact::Dropped);
                }
                Face::Unplaced => unreachable!("unplaced bodies are not ready"),
            }
        }
    }
}
