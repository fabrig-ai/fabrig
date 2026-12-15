//! One bounded engine question for each waiting checkout hold
//! (temper/docs/design/domain/worker/checkouts-push.md, 1).
use crate::{Domain, Limits, Request, checkout, route, wire, workspace};
use alloc::boxed::Box;
use jig_domain_host as host;
use skein_lib::{Duration, Env, Map, Queue, Time, Token};

#[derive(Debug)]
pub(crate) struct Admits {
    pending: Map<Token, Pending>,
    cookie: u64,
}

#[derive(Debug)]
struct Pending {
    hold: Token,
    run: Token,
    attempt: Token,
    cookie: u64,
    deadline: Time,
    phase: Phase,
    mode: Mode,
    /// A settlement may be retransmitted with the same outcome. Admissions
    /// have no retained encoding and fail closed on a lost answer.
    settlement: Option<Box<[u8]>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Push,
    Offer,
    Publication,
    Files,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    Encoding,
    Numbering,
    Asked { number: u64 },
    Decoding,
    Retry,
}

impl Admits {
    pub(crate) fn new(slots: u32) -> Self {
        Self { pending: Map::with_capacity(slots), cookie: 0 }
    }

    pub(crate) fn next(&self) -> Option<Time> {
        let mut next = None;
        for (_, pending) in &self.pending {
            next = Some(match next {
                None => pending.deadline,
                Some(before) => pending.deadline.min(before),
            });
        }
        next
    }
}

#[expect(clippy::too_many_arguments, reason = "the checkout names the hold and its exact proposed write")]
pub(crate) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    client: Token,
    hold: Token,
    repository: u32,
    branch: Box<[u8]>,
    expected: Option<checkout::git::Commit>,
    commit: checkout::git::Commit,
    admission: checkout::Admission,
    out: &mut Queue<Request>,
) {
    if let Some((owner, tag)) = workspace::report_repository(domain, client, repository)
        && let Some(hosting) = domain.host.hosting(owner)
    {
        let expected = match expected {
            Some(tip) => Some(tip.raw()),
            None => None,
        };
        let (offer, rewind, documents, documents_parent, claims, merge_base, finish_hook) = match admission {
            checkout::Admission::Publication { base } => {
                let ask = wire::Ask::AdmitPublication { tag, branch, base: base.raw(), commit: commit.raw() };
                request(domain, env, client, hold, (hosting.run, hosting.attempt), ask, None, out);
                return;
            }
            checkout::Admission::Ordinary => (None, false, None, None, None, None, false),
            checkout::Admission::Checked { claims, merge_base, finish_hook } => {
                (None, false, None, None, Some(claims), Some(merge_base.raw()), finish_hook)
            }
            checkout::Admission::Rewind => (None, true, None, None, None, None, false),
            checkout::Admission::Documents { change, parent } => {
                let parent = if let Some(parent) = parent { Some(parent.raw()) } else { None };
                (None, false, Some(documents_change(change)), parent, None, None, false)
            }
            checkout::Admission::Offer { message, finish, way, hook, goals } => (
                Some(wire::OfferFacts {
                    goals,
                    wake: workspace::offer_wake(domain, client),
                    title: message.title,
                    body: message.body,
                    way,
                    hook,
                    finish: match finish {
                        checkout::FinishHook::Same => wire::FinishHook::Same,
                        checkout::FinishHook::None => wire::FinishHook::None,
                        checkout::FinishHook::Other => wire::FinishHook::Other,
                    },
                }),
                false,
                None,
                None,
                None,
                None,
                false,
            ),
        };
        let ask = wire::Ask::Admit {
            documents,
            documents_parent,
            claims,
            merge_base,
            finish_hook,
            tag,
            branch,
            expected,
            commit: commit.raw(),
            offer,
            rewind,
        };
        request(domain, env, client, hold, (hosting.run, hosting.attempt), ask, None, out);
    } else {
        reply(domain, env, hold, Err(b"the attempt is not hosted".as_slice().into()), out);
    }
}

pub(crate) fn land(
    domain: &mut Domain,
    env: &Env<Limits>,
    (client, hold): (Token, Token),
    (branch, expected, commit): (Box<[u8]>, checkout::git::Commit, checkout::git::Commit),
    last: Time,
    out: &mut Queue<Request>,
) {
    start(domain, env, client, hold, 0, branch, Some(expected), commit, checkout::Admission::Ordinary, out);
    if let Some(pending) = domain.push_admits.pending.get_mut(&client) {
        pending.deadline = pending.deadline.min(last);
    }
}

#[expect(clippy::too_many_arguments, reason = "the checkout names the hold and its offer destination")]
pub(crate) fn check_offer_way(
    domain: &mut Domain,
    env: &Env<Limits>,
    client: Token,
    hold: Token,
    repository: u32,
    branch: Box<[u8]>,
    way: Option<Box<[u8]>>,
    out: &mut Queue<Request>,
) {
    if let Some((owner, tag)) = workspace::report_repository(domain, client, repository)
        && let Some(hosting) = domain.host.hosting(owner)
    {
        let ask = wire::Ask::CheckOfferWay { tag, branch, way };
        request(domain, env, client, hold, (hosting.run, hosting.attempt), ask, None, out);
    } else {
        reply(domain, env, hold, Err(b"the attempt is not hosted".as_slice().into()), out);
    }
}

pub(crate) fn settled(
    domain: &mut Domain,
    env: &Env<Limits>,
    client: Token,
    hold: Token,
    (outcome, phase): (checkout::Landing, checkout::DocumentsSavePhase),
    out: &mut Queue<Request>,
) {
    let owner = workspace::report_owner(domain, client).expect("the writing workspace owns the settlement");
    let hosting = domain.host.hosting(owner).expect("the run waits for its push, even as it ends");
    let ask =
        wire::Ask::Documents(wire::DocumentsEnd { landing: crate::translate::landing(outcome), phase: Some(phase) });
    request(domain, env, client, hold, (hosting.run, hosting.attempt), ask, Some(Box::new([])), out);
}

#[expect(clippy::too_many_arguments, reason = "both asks carry the named pending hold and its mode to the same codec")]
fn request(
    domain: &mut Domain,
    env: &Env<Limits>,
    client: Token,
    hold: Token,
    (run, attempt): (Token, Token),
    ask: wire::Ask,
    settlement: Option<Box<[u8]>>,
    out: &mut Queue<Request>,
) {
    let state = &mut domain.push_admits;
    state.cookie = state.cookie.checked_add(1).expect("push ask lifetime");
    let cookie = state.cookie;
    let mode = match &ask {
        wire::Ask::Admit { offer: Some(_), .. } => Mode::Offer,
        wire::Ask::AdmitPublication { .. } => Mode::Publication,
        wire::Ask::Admit { offer: None, .. }
        | wire::Ask::CheckOfferWay { .. }
        | wire::Ask::Documents(_)
        | wire::Ask::Reds
        | wire::Ask::Results(_)
        | wire::Ask::Landed { .. } => Mode::Push,
        wire::Ask::WaitingPiece { .. } | wire::Ask::Received { .. } | wire::Ask::Hand { .. } => Mode::Files,
    };
    let pending =
        Pending { hold, run, attempt, cookie, deadline: deadline(env), phase: Phase::Encoding, mode, settlement };
    assert!(state.pending.insert(client, pending).expect("one hold per slot").is_none(), "one push ask per hold");
    out.push(Request::AdmitAsk { client, cookie, ask });
}

fn deadline(env: &Env<Limits>) -> Time {
    env.now.saturating_add(Duration::from_millis(u64::from(env.limits.checkout.reds_read_ms)))
}

fn documents_change(change: checkout::documents::Change) -> wire::DocumentsChange {
    use checkout::documents::Edit;
    let mut files = skein_lib::List::with_capacity(u32::try_from(change.files.len()).expect("bounded edited files"));
    for file in change.files {
        let edit = match file.edit {
            Edit::Added => wire::DocumentEdit::Added,
            Edit::Changed => wire::DocumentEdit::Changed,
            Edit::Removed => wire::DocumentEdit::Removed,
        };
        files.push(wire::EditedDocument { name: file.name, edit }).expect("one entry per edit");
    }
    wire::DocumentsChange { files: files.into_boxed(), patch: change.patch, cut: change.cut }
}

pub(crate) fn withdraw(domain: &mut Domain, client: Token) {
    domain.push_admits.pending.remove(&client);
}

pub(crate) fn encoded(domain: &mut Domain, env: &Env<Limits>, client: Token, cookie: u64, bytes: Box<[u8]>) {
    let Some(pending) = domain.push_admits.pending.get_mut(&client) else { return };
    if pending.cookie != cookie || pending.phase != Phase::Encoding || pending.deadline < env.now {
        return;
    }
    if pending.settlement.is_some() {
        pending.settlement = Some(bytes.clone());
    }
    pending.phase = Phase::Numbering;
    let (run, attempt) = (pending.run, pending.attempt);
    route::host_step(domain, env, host::Event::Ask { run, attempt, bytes });
}

fn waiting(state: &Admits, run: Token, attempt: Token, number: Option<u64>) -> Option<Token> {
    for (client, pending) in &state.pending {
        if pending.run == run && pending.attempt == attempt {
            if pending.phase == Phase::Numbering {
                return Some(*client);
            }
            if let Some(number) = number
                && pending.phase == (Phase::Asked { number })
            {
                return Some(*client);
            }
        }
    }
    None
}

pub(crate) fn numbered(domain: &mut Domain, run: Token, attempt: Token, number: u64) -> bool {
    let Some(client) = waiting(&domain.push_admits, run, attempt, None) else { return false };
    domain.push_admits.pending.get_mut(&client).expect("just found").phase = Phase::Asked { number };
    true
}

/// The hub numbers forwarded asks. A refusal during numbering is synchronous
/// and may have no number. Once numbered, only that number can settle it.
pub(crate) fn asked(
    domain: &mut Domain,
    env: &Env<Limits>,
    run: Token,
    attempt: Token,
    number: u64,
    answer: host::AskAnswer,
    out: &mut Queue<Request>,
) -> Result<(), host::AskAnswer> {
    let Some(client) = waiting(&domain.push_admits, run, attempt, Some(number)) else { return Err(answer) };
    let pending = domain.push_admits.pending.get_mut(&client).expect("just found");
    if pending.deadline >= env.now || pending.settlement.is_some() {
        match answer {
            host::AskAnswer::Refused if pending.settlement.is_some() => retry(pending, env),
            host::AskAnswer::Refused => deny(domain, env, client, b"the engine refused the ask", out),
            host::AskAnswer::Bytes(bytes) => {
                pending.phase = Phase::Decoding;
                out.push(Request::AdmitAnswer { client, cookie: pending.cookie, bytes });
            }
        }
    }
    Ok(())
}

pub(crate) fn decoded(
    domain: &mut Domain,
    env: &Env<Limits>,
    client: Token,
    cookie: u64,
    answer: Option<wire::Answer>,
    out: &mut Queue<Request>,
) {
    let Some(pending) = domain.push_admits.pending.get_mut(&client) else { return };
    if pending.cookie != cookie || pending.phase != Phase::Decoding {
        return;
    }
    if pending.settlement.is_some() {
        let answer = match answer {
            Some(wire::Answer::Kept) => Ok(()),
            Some(wire::Answer::Unadmitted { words }) => Err(words),
            Some(
                wire::Answer::Admitted
                | wire::Answer::PublicationAdmitted
                | wire::Answer::Offered { .. }
                | wire::Answer::Landed
                | wire::Answer::Unlanded
                | wire::Answer::Reds { .. }
                | wire::Answer::Piece { .. }
                | wire::Answer::Handed { .. }
                | wire::Answer::NotWaiting,
            )
            | None => {
                retry(pending, env);
                return;
            }
        };
        let pending = domain.push_admits.pending.remove(&client).expect("just found");
        route::checkout_step(domain, env, checkout::Event::DocumentsTold { hold: pending.hold, answer });
        return;
    }
    if pending.deadline < env.now {
        return;
    }
    let pending = domain.push_admits.pending.remove(&client).expect("just found");
    if pending.mode == Mode::Files {
        file_reply(domain, env, pending.hold, file_answer(answer));
        return;
    }
    let answer = match answer {
        Some(wire::Answer::Offered { number, way, standing }) if pending.mode == Mode::Offer => {
            let offer = checkout::Offer { number, way };
            Ok(if standing { checkout::Admitted::StandingOffer(offer) } else { checkout::Admitted::Offer(offer) })
        }
        Some(wire::Answer::Admitted) if pending.mode == Mode::Push => Ok(checkout::Admitted::Push),
        Some(wire::Answer::PublicationAdmitted) if pending.mode == Mode::Publication => {
            Ok(checkout::Admitted::Publication)
        }
        Some(wire::Answer::Unadmitted { words }) => Err(words),
        Some(
            wire::Answer::Admitted
            | wire::Answer::PublicationAdmitted
            | wire::Answer::Kept
            | wire::Answer::Landed
            | wire::Answer::Unlanded
            | wire::Answer::Reds { .. }
            | wire::Answer::Offered { .. }
            | wire::Answer::Piece { .. }
            | wire::Answer::Handed { .. }
            | wire::Answer::NotWaiting,
        ) => Err(b"the engine answered a different ask".as_slice().into()),
        None => Err(b"the engine's answer did not decode".as_slice().into()),
    };
    reply(domain, env, pending.hold, answer, out);
}

pub(crate) fn is_due(domain: &Domain, now: Time) -> bool {
    due(&domain.push_admits, now).is_some()
}

pub(crate) fn fire(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    for _ in 0..domain.push_admits.pending.len() {
        let Some(client) = due(&domain.push_admits, env.now) else { break };
        let pending = domain.push_admits.pending.get_mut(&client).expect("due push ask");
        if let Some(bytes) = &pending.settlement {
            pending.deadline = deadline(env);
            if bytes.is_empty() {
                continue;
            }
            let (run, attempt) = (pending.run, pending.attempt);
            if let Phase::Asked { number } = pending.phase {
                // The hub still owns this numbered ask. Resend on that number
                // to avoid filling its outstanding slots with retries.
                out.push(Request::Link(host::LinkUp::Ask { run, attempt, number, bytes: bytes.clone() }));
            } else {
                // A refused link or an undecodable answer retired the old number.
                let bytes = bytes.clone();
                pending.phase = Phase::Numbering;
                domain.push_admits.cookie = domain.push_admits.cookie.checked_add(1).expect("push ask lifetime");
                pending.cookie = domain.push_admits.cookie;
                route::host_step(domain, env, host::Event::Ask { run, attempt, bytes });
            }
        } else {
            deny(domain, env, client, b"the engine did not answer in time", out);
        }
    }
}

fn retry(pending: &mut Pending, env: &Env<Limits>) {
    pending.phase = Phase::Retry;
    pending.deadline = deadline(env);
}

fn due(state: &Admits, now: Time) -> Option<Token> {
    for (client, pending) in &state.pending {
        if pending.deadline <= now {
            return Some(*client);
        }
    }
    None
}

fn deny(domain: &mut Domain, env: &Env<Limits>, client: Token, why: &[u8], out: &mut Queue<Request>) {
    let pending = domain.push_admits.pending.remove(&client).expect("waiting admission");
    if pending.mode == Mode::Files {
        file_reply(domain, env, pending.hold, checkout::files::Answer::Unanswered);
    } else {
        reply(domain, env, pending.hold, Err(why.into()), out);
    }
}

fn reply(
    domain: &mut Domain,
    env: &Env<Limits>,
    hold: Token,
    answer: Result<checkout::Admitted, Box<[u8]>>,
    out: &mut Queue<Request>,
) {
    if !crate::jobs::land::admitted(domain, env, hold, &answer, out) {
        route::checkout_step(domain, env, checkout::Event::PushAdmission { hold, answer });
    }
}

pub(crate) fn files(
    domain: &mut Domain,
    env: &Env<Limits>,
    client: Token,
    hold: Token,
    ask: checkout::files::Ask,
    out: &mut Queue<Request>,
) {
    let owner = workspace::report_owner(domain, client).expect("the file exchange's workspace");
    let hosting = domain.host.hosting(owner).expect("prepare and step 7 keep the run hosted");
    let ask = match ask {
        checkout::files::Ask::WaitingPiece { number, offset } => wire::Ask::WaitingPiece { number, offset },
        checkout::files::Ask::Received { numbers } => wire::Ask::Received { numbers },
        checkout::files::Ask::Hand { name, size, sha256, offset, bytes } => {
            wire::Ask::Hand { name, size, sha256, offset, bytes }
        }
    };
    request(domain, env, client, hold, (hosting.run, hosting.attempt), ask, None, out);
}

fn file_answer(answer: Option<wire::Answer>) -> checkout::files::Answer {
    use checkout::files::Answer;
    match answer {
        Some(wire::Answer::Piece { bytes }) => Answer::Piece { bytes },
        Some(wire::Answer::NotWaiting) => Answer::NotWaiting,
        Some(wire::Answer::Kept) => Answer::Kept,
        Some(wire::Answer::Handed { .. }) => Answer::Handed,
        Some(wire::Answer::Unadmitted { words }) => Answer::Unadmitted { words },
        Some(
            wire::Answer::Offered { .. }
            | wire::Answer::Admitted
            | wire::Answer::PublicationAdmitted
            | wire::Answer::Landed
            | wire::Answer::Unlanded
            | wire::Answer::Reds { .. },
        )
        | None => Answer::Unanswered,
    }
}

fn file_reply(domain: &mut Domain, env: &Env<Limits>, hold: Token, answer: checkout::files::Answer) {
    route::checkout_step(domain, env, checkout::Event::FilesAnswered { hold, answer });
}
