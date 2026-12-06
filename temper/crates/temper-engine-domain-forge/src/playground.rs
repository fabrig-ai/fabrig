//! Playground records and reset (temper/docs/design/protocol/setup/playground.md).
use crate::{
    Answered, Bot, BoxKind, Connection, Domain, EndAnswer, ForgeState, Key, Kind, Mode, Playground, PlaygroundConfig,
    PlaygroundState, Request, ResetAct, ResetStep, SetUpAnswer, StartAnswer, StartFailure, Stored,
};
use alloc::boxed::Box;
use skein_lib::{Queue, Time, Token};

impl Domain {
    pub fn configure_playground(&mut self, config: Option<PlaygroundConfig>) {
        self.playground_config = config;
    }

    #[must_use]
    pub fn playground_config(&self) -> Option<&PlaygroundConfig> {
        self.playground_config.as_ref()
    }

    /// Keep completed start acts in the row that a restart resets (8.4).
    pub fn playground_progress(&mut self, project: Option<u32>, account: Option<u32>) -> Option<Stored> {
        let mut row = self.playground?;
        if row.state != PlaygroundState::Starting {
            return None;
        }
        row.project = project;
        row.account = account;
        self.playground = Some(row);
        Some(Stored::Playground(row))
    }

    #[must_use]
    pub fn playground(&self) -> Option<&Playground> {
        self.playground.as_ref()
    }

    /// The attempt allowed to advance, including after an early answer.
    #[must_use]
    pub const fn playground_request(&self) -> Option<Token> {
        self.playground_request
    }
}

fn save(d: &mut Domain, row: Playground, out: &mut Queue<Request>) {
    d.playground = Some(row);
    out.push(Request::Save { record: Stored::Playground(row), release: None, read_afresh: None });
}

fn retire(d: &mut Domain) {
    d.playground_due = None;
    d.playground_request = None;
}

fn remember_answer(d: &mut Domain, token: Token, answer: Answered) {
    // A later start can take Running while the early answer and its history are still live.
    if d.playground_answers.len() == d.playground_answers.capacity() {
        let oldest = *d.playground_answers.first().expect("full answers").0;
        d.playground_answers.remove(&oldest);
    }
    d.playground_answers.insert(token, answer).expect("bounded playground answers");
}

fn answer_starts(d: &mut Domain, answer: StartAnswer, out: &mut Queue<Request>) {
    for _ in 0..d.playground_pending.len() {
        let Some((request, token)) = d.playground_pending.first() else { break };
        let (request, token) = (*request, *token);
        d.playground_pending.remove(&request);
        remember_answer(d, token, Answered::StartPlayground(answer.clone()));
        out.push(Request::ApplicationDone { request, token });
    }
}

fn answer_ends(d: &mut Domain, answer: EndAnswer, out: &mut Queue<Request>) {
    for _ in 0..d.playground_ends.len() {
        let Some((request, token)) = d.playground_ends.first() else { break };
        let (request, token) = (*request, *token);
        d.playground_ends.remove(&request);
        remember_answer(d, token, Answered::EndPlayground(answer));
        out.push(Request::ApplicationDone { request, token });
    }
}

pub(crate) fn start(d: &mut Domain, now: Time, request: Token, token: Token, out: &mut Queue<Request>) {
    if d.playground_pending.len() == d.playground_pending.capacity() {
        out.push(Request::ApplicationAgain { request, why: jig_domain_core_vocabulary::people::Again::Busy });
        return;
    }
    let first = d.playground_pending.is_empty();
    d.playground_pending.insert(request, token).expect("bounded starts");
    if !first {
        return;
    }
    if !d.welcome() || d.real_forge_kept() {
        answer_starts(d, StartAnswer::NotOffered, out);
        return;
    }
    if let Some(row) = d.playground {
        match row.state {
            PlaygroundState::Running => {
                answer_starts(d, StartAnswer::Running, out);
                return;
            }
            PlaygroundState::Resetting(_) => {
                answer_starts(d, StartAnswer::NotOffered, out);
                return;
            }
            PlaygroundState::Laid => {
                if d.playground_due.is_none() {
                    start_laid(d, now, row, request, out);
                }
                return;
            }
            PlaygroundState::Starting => {
                // A failed partial history must be reset, not admitted a second time.
                if d.playground_history_started {
                    answer_starts(d, StartAnswer::NotOffered, out);
                    return;
                }
            }
        }
    }
    let Some(config) = &d.playground_config else {
        answer_starts(d, StartAnswer::NotOffered, out);
        return;
    };
    d.playground_due = Some(now.saturating_add(config.deadline));
    if d.playground.is_none() {
        if !d.choosing.is_empty() || !crate::forges::room(d) {
            busy(d, out);
            return;
        }
        crate::domain::make::choose(d, request, BoxKind::Fake, crate::domain::make::Choosing::Fake, out);
        return;
    }
    start_effects(d, request, out);
}

pub(crate) fn chosen(
    d: &mut Domain,
    request: Token,
    place: Option<crate::Place>,
    git_program: Option<Box<[u8]>>,
    out: &mut Queue<Request>,
) {
    let Some(place) = place else {
        busy(d, out);
        return;
    };
    let bot = Bot {
        login: Box::from(b"temper".as_slice()),
        name: Box::from(b"temper".as_slice()),
        email: Box::from(b"temper@localhost".as_slice()),
    };
    let Some(forge) =
        crate::forges::make(d, Kind::Forgejo, Mode::Fake, place, git_program, false, bot, false, None, out)
    else {
        retire(d);
        answer_starts(d, StartAnswer::Failed(StartFailure::NotConnected), out);
        return;
    };
    save(d, Playground { state: PlaygroundState::Starting, forge, project: None, account: None }, out);
    start_effects(d, request, out);
}

fn needs_group(d: &Domain, forge: u16) -> bool {
    d.under_box
        && match d.connection(forge) {
            Connection::Connected { .. } | Connection::Connecting => false,
            Connection::NotConnected
            | Connection::NotSetUp
            | Connection::SettingUp { .. }
            | Connection::SetUpFailed { .. }
            | Connection::Stopped { .. } => true,
        }
}

fn start_effects(d: &mut Domain, request: Token, out: &mut Queue<Request>) {
    let Some(row) = d.playground else { return };
    if needs_group(d, row.forge) {
        out.push(Request::BoxGroup { forge: row.forge, kind: BoxKind::Fake, request });
    }
    connected(d, out);
}

fn start_laid(d: &mut Domain, now: Time, row: Playground, request: Token, out: &mut Queue<Request>) {
    let Some(config) = &d.playground_config else {
        answer_starts(d, StartAnswer::NotOffered, out);
        return;
    };
    d.playground_due = Some(now.saturating_add(config.deadline));
    if needs_group(d, row.forge) {
        d.playground_request = Some(request);
        out.push(Request::BoxGroup { forge: row.forge, kind: BoxKind::Fake, request });
    }
    match d.connection(row.forge) {
        Connection::Connected { .. } => {
            retire(d);
            publish_running(d, out);
        }
        Connection::NotConnected
        | Connection::NotSetUp
        | Connection::SettingUp { .. }
        | Connection::SetUpFailed { .. }
        | Connection::Connecting
        | Connection::Stopped { .. } => {}
    }
}

/// The box says whether it could take the group request, before the group itself answers.
pub(crate) fn group_answered(
    d: &mut Domain,
    forge: u16,
    request: Token,
    answer: SetUpAnswer,
    out: &mut Queue<Request>,
) {
    let Some(row) = d.playground else { return };
    if row.state == PlaygroundState::Laid && row.forge == forge && d.playground_request == Some(request) {
        match answer {
            SetUpAnswer::SettingUp => {}
            SetUpAnswer::Refused(_) => failed(
                d,
                request,
                StartFailure::Group { why: b"the box could not start the group".as_slice().into() },
                out,
            ),
        }
    }
}

pub(crate) fn connection(d: &mut Domain, forge: u16, out: &mut Queue<Request>) {
    let Some(row) = d.playground else { return };
    if row.forge != forge {
        return;
    }
    match row.state {
        PlaygroundState::Laid => {
            if d.playground_due.is_none() {
                return;
            }
            match d.connection(forge) {
                Connection::Connected { .. } => {
                    retire(d);
                    publish_running(d, out);
                }
                Connection::SetUpFailed { why } => {
                    retire(d);
                    answer_starts(d, StartAnswer::Failed(StartFailure::Group { why }), out);
                }
                Connection::NotConnected
                | Connection::NotSetUp
                | Connection::SettingUp { .. }
                | Connection::Connecting
                | Connection::Stopped { .. } => {}
            }
        }
        PlaygroundState::Starting => connected(d, out),
        PlaygroundState::Running | PlaygroundState::Resetting(_) => {}
    }
}

fn connected(d: &mut Domain, out: &mut Queue<Request>) {
    let Some(row) = d.playground else { return };
    if row.state != PlaygroundState::Starting || d.playground_request.is_some() {
        return;
    }
    match d.connection(row.forge) {
        Connection::Connected { .. } => {
            let request = match d.playground_pending.first() {
                Some((request, _)) => *request,
                None => return,
            };
            d.playground_request = Some(request);
            out.push(Request::PlaygroundActs { request, forge: row.forge });
        }
        Connection::NotConnected
        | Connection::NotSetUp
        | Connection::SettingUp { .. }
        | Connection::SetUpFailed { .. }
        | Connection::Connecting
        | Connection::Stopped { .. } => {}
    }
}

pub(crate) fn adopted(d: &mut Domain, request: Token, out: &mut Queue<Request>) {
    if d.playground_request != Some(request) || d.playground_history_started {
        return;
    }
    d.playground_history_started = true;
    if let Some(config) = &d.playground_config
        && !config.wait_for_arrival
    {
        publish_running(d, out);
    }
}

pub(crate) fn made(d: &mut Domain, request: Token, out: &mut Queue<Request>) {
    if d.playground_request != Some(request) || !d.playground_history_started {
        return;
    }
    retire(d);
    publish_running(d, out);
}

fn publish_running(d: &mut Domain, out: &mut Queue<Request>) {
    let Some(mut row) = d.playground else { return };
    match row.state {
        PlaygroundState::Starting | PlaygroundState::Laid => {}
        PlaygroundState::Running | PlaygroundState::Resetting(_) => return,
    }
    row.state = PlaygroundState::Running;
    save(d, row, out);
    answer_starts(d, StartAnswer::Running, out);
}

pub(crate) fn failed(d: &mut Domain, request: Token, why: StartFailure, out: &mut Queue<Request>) {
    if d.playground_request == Some(request) {
        retire(d);
        answer_starts(d, StartAnswer::Failed(why), out);
    }
}

pub(crate) fn expire(d: &mut Domain, now: Time, out: &mut Queue<Request>) {
    if let Some(due) = d.playground_due
        && due <= now
    {
        let why = if d.playground_history_started { StartFailure::History } else { StartFailure::NotConnected };
        retire(d);
        answer_starts(d, StartAnswer::Failed(why), out);
    }
}

pub(crate) fn end(d: &mut Domain, request: Token, token: Token, out: &mut Queue<Request>) {
    if d.playground_ends.len() == d.playground_ends.capacity() {
        out.push(Request::ApplicationAgain { request, why: jig_domain_core_vocabulary::people::Again::Busy });
        return;
    }
    let first = d.playground_ends.is_empty();
    d.playground_ends.insert(request, token).expect("bounded ends");
    if !first {
        return;
    }
    let Some(mut row) = d.playground else {
        answer_ends(d, EndAnswer::NotOffered, out);
        return;
    };
    match row.state {
        PlaygroundState::Starting | PlaygroundState::Laid | PlaygroundState::Running => {
            retire(d);
            answer_starts(d, StartAnswer::NotOffered, out);
            row.state = PlaygroundState::Resetting(ResetStep::Project);
            save(d, row, out);
        }
        PlaygroundState::Resetting(_) => {}
    }
    reset(d, out);
}

pub(crate) fn reset_key(forge: u16, step: ResetStep) -> [u8; 16] {
    let mut hash = skein_lib::sha256::Sha256::new();
    hash.update(b"temper playground reset\0");
    hash.update(&forge.to_be_bytes());
    hash.update(match step {
        ResetStep::Project => b"project",
        ResetStep::Forge => b"forge",
        ResetStep::Account => b"account",
    });
    let mut key = [0; 16];
    for (slot, byte) in key.iter_mut().zip(hash.finish()) {
        *slot = byte;
    }
    key
}

fn reset(d: &mut Domain, out: &mut Queue<Request>) {
    // Three ordered steps bound this decision's fall-through.
    for _ in 0_u8..3 {
        let Some(mut row) = d.playground else { return };
        match row.state {
            PlaygroundState::Starting | PlaygroundState::Laid | PlaygroundState::Running => return,
            PlaygroundState::Resetting(ResetStep::Project) => {
                if let Some(project) = row.project {
                    out.push(Request::ResetAct {
                        key: reset_key(row.forge, ResetStep::Project),
                        act: ResetAct::RemoveProject { project },
                    });
                    return;
                }
                row.state = PlaygroundState::Resetting(ResetStep::Forge);
                save(d, row, out);
            }
            PlaygroundState::Resetting(ResetStep::Forge) => {
                if crate::removal::begin(d, row.forge, out) {
                    return;
                }
                // An ended forge can still be waiting for its secrets or box (temper/docs/design/domain/forge/adoption-connection.md, 1).
                removed(d, out);
                return;
            }
            PlaygroundState::Resetting(ResetStep::Account) => {
                if let Some(account) = row.account {
                    out.push(Request::ResetAct {
                        key: reset_key(row.forge, ResetStep::Account),
                        act: ResetAct::RemoveAccount { account },
                    });
                    return;
                }
                finish(d, out);
                return;
            }
        }
    }
}

fn finish(d: &mut Domain, out: &mut Queue<Request>) {
    d.playground = None;
    d.playground_history_started = false;
    out.push(Request::Erase { key: Key::Playground });
    answer_ends(d, EndAnswer::Reset, out);
}

pub(crate) fn act_answered(d: &mut Domain, key: [u8; 16], keep: bool, out: &mut Queue<Request>) {
    let Some(mut row) = d.playground else { return };
    match row.state {
        PlaygroundState::Starting | PlaygroundState::Laid | PlaygroundState::Running => return,
        PlaygroundState::Resetting(step) => {
            if keep || key != reset_key(row.forge, step) {
                return;
            }
            match step {
                ResetStep::Project => row.state = PlaygroundState::Resetting(ResetStep::Forge),
                ResetStep::Forge => return,
                ResetStep::Account => {
                    finish(d, out);
                    return;
                }
            }
        }
    }
    save(d, row, out);
    reset(d, out);
}

pub(crate) fn removed(d: &mut Domain, out: &mut Queue<Request>) {
    let Some(mut row) = d.playground else { return };
    let complete = match d.record(row.forge) {
        None => true,
        Some(record) => match record.state {
            ForgeState::Kept => false,
            ForgeState::Ended { secrets_erased, box_removed } => secrets_erased && box_removed,
        },
    };
    if row.state == PlaygroundState::Resetting(ResetStep::Forge) && complete {
        row.state = PlaygroundState::Resetting(ResetStep::Account);
        save(d, row, out);
        reset(d, out);
    }
}

/// Resume a laid start or reset one whose work did not survive the restart.
pub(crate) fn restart(d: &mut Domain, now: Time, out: &mut Queue<Request>) {
    let Some(mut row) = d.playground else { return };
    match row.state {
        PlaygroundState::Starting | PlaygroundState::Running => {
            retire(d);
            row.state = PlaygroundState::Resetting(ResetStep::Project);
            save(d, row, out);
            reset(d, out);
        }
        PlaygroundState::Resetting(_) => reset(d, out),
        // The group starts at open, with no pending application to own its request.
        PlaygroundState::Laid => start_laid(d, now, row, Token::new(0), out),
    }
}

fn busy(d: &mut Domain, out: &mut Queue<Request>) {
    d.playground_due = None;
    for _ in 0..d.playground_pending.len() {
        let request = *d.playground_pending.first().expect("pending start").0;
        d.playground_pending.remove(&request);
        out.push(Request::ApplicationAgain { request, why: jig_domain_core_vocabulary::people::Again::Busy });
    }
}
