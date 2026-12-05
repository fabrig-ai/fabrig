//! The engine link's vocabulary (domain/hosts/README.md, section 2, and domain/hosts/hub.md, section 1).
use crate::{
    AskAnswer, Assignment, CountKind, Grant, JobAssignment, JobEnding, ListOutcome, Login, Operation, Output, Part,
    PauseMode, PauseState, Phase, RunAnswer, SignOutResult, SourceName, Turn, UsageOutcome, UsageWindow,
};
use alloc::boxed::Box;
use skein_lib::{Duration, Token};

#[derive(PartialEq, Eq, Hash, Debug)]
pub enum LinkDown {
    /// The engine's pause ask (jig/docs/design/protocol/channel/pause.md, 2).
    Pause {
        mode: PauseMode,
    },
    Asked {
        run: Token,
        attempt: Token,
        number: u64,
        answer: AskAnswer,
    },
    ReadUsage {
        read: u64,
        source: SourceName,
    },
    ReadList {
        read: u64,
        endpoint: u32,
        grant: Grant,
    },
    Sources {
        sources: Box<[SourceName]>,
    },
    Check {
        name: SourceName,
    },
    SignOut {
        name: SourceName,
    },
    Assign {
        assignment: Assignment,
    },
    AssignJob {
        job: JobAssignment,
    },
    Message {
        run: Token,
        attempt: Token,
        name: Token,
        sender: Box<[u8]>,
        words: Box<[u8]>,
        finish_requested: bool,
    },
    Relayed {
        run: Token,
        attempt: Token,
        call: Box<[u8]>,
        answer: Relayed,
    },
    ModelGiven {
        run: Token,
        attempt: Token,
        call: Box<[u8]>,
        answer: ModelAnswer,
    },
    PartKept {
        run: Token,
        attempt: Token,
        part: u32,
    },
    OutputKept {
        run: Token,
        attempt: Token,
        output: u32,
    },
    TurnKept {
        run: Token,
        attempt: Token,
        turn: u32,
    },
    Acknowledge {
        run: Token,
        attempt: Token,
    },
    Cancel {
        run: Token,
        attempt: Token,
    },
    Grant {
        run: Token,
        attempt: Token,
        grant: Grant,
    },
}

impl LinkDown {
    /// Whether this message starts work rather than settling admitted work (domain/hosts/hub.md).
    #[must_use]
    pub const fn new_work(&self) -> bool {
        match self {
            Self::ReadUsage { .. }
            | Self::ReadList { .. }
            | Self::Sources { .. }
            | Self::Check { .. }
            | Self::SignOut { .. }
            | Self::AssignJob { .. }
            | Self::Assign { .. }
            | Self::Message { .. } => true,
            Self::Asked { .. }
            | Self::Relayed { .. }
            | Self::ModelGiven { .. }
            | Self::TurnKept { .. }
            | Self::PartKept { .. }
            | Self::OutputKept { .. }
            | Self::Acknowledge { .. }
            | Self::Pause { .. }
            | Self::Cancel { .. }
            | Self::Grant { .. } => false,
        }
    }
}

#[derive(PartialEq, Eq, Hash, Debug)]
pub enum LinkUp {
    /// The application report preceding the matching retained answer.
    Guides {
        run: Token,
        attempt: Token,
        bytes: Box<[u8]>,
    },
    /// The worker's pause state (jig/docs/design/protocol/channel/pause.md, 2).
    Paused {
        state: PauseState,
    },
    Ask {
        run: Token,
        attempt: Token,
        number: u64,
        bytes: Box<[u8]>,
    },
    /// The host has started to shut down (domain/hosts/hub.md, 7).
    Draining,
    Usage {
        run: Token,
        attempt: Token,
        account: u32,
        window: UsageWindow,
    },
    UsageRead {
        read: u64,
        outcome: UsageOutcome,
    },
    ListRead {
        read: u64,
        outcome: ListOutcome,
    },
    JobAnswer {
        run: Token,
        attempt: Token,
        answer: JobEnding,
    },
    /// A piece of live content (domain/hosts/hub.md, 5).
    Piece {
        run: Token,
        attempt: Token,
        piece: Piece,
    },
    /// A background command reported by a live attempt, independent of turns.
    Background {
        run: Token,
        attempt: Token,
        change: BackgroundChange,
    },
    Logins {
        logins: Box<[Login]>,
    },
    SignedOut {
        name: SourceName,
        result: SignOutResult,
    },
    Activity {
        run: Token,
        attempt: Token,
        activity: AgentActivity,
    },
    Unauthorized {
        run: Token,
        attempt: Token,
        account: u32,
        generation: u64,
    },
    Limited {
        run: Token,
        attempt: Token,
        account: u32,
        reset: Option<Duration>,
    },
    AccountRefused {
        run: Token,
        attempt: Token,
        account: u32,
        code: Box<[u8]>,
        reason: Box<[u8]>,
    },
    Part {
        run: Token,
        attempt: Token,
        part: Part,
    },
    Output {
        run: Token,
        attempt: Token,
        output: Output,
    },
    Turn {
        run: Token,
        attempt: Token,
        turn: Turn,
    },
    Call {
        contract: u16,
        run: Token,
        attempt: Token,
        call: Box<[u8]>,
        tool: Box<[u8]>,
        writes: bool,
        input: Box<[u8]>,
        deadline: Duration,
    },
    Model {
        run: Token,
        attempt: Token,
        call: Box<[u8]>,
        model: Box<[u8]>,
    },
    Answer {
        run: Token,
        attempt: Token,
        answer: RunAnswer,
    },
}

impl LinkUp {
    /// Calls start new work; other reports give notices or settle hosted work (domain/hosts/hub.md).
    #[must_use]
    pub const fn new_work(&self) -> bool {
        match self {
            Self::Call { .. } | Self::Model { .. } | Self::Ask { .. } => true,
            Self::Paused { .. }
            | Self::Draining
            | Self::Usage { .. }
            | Self::UsageRead { .. }
            | Self::ListRead { .. }
            | Self::JobAnswer { .. }
            | Self::Piece { .. }
            | Self::Background { .. }
            | Self::Logins { .. }
            | Self::SignedOut { .. }
            | Self::Activity { .. }
            | Self::Unauthorized { .. }
            | Self::Limited { .. }
            | Self::AccountRefused { .. }
            | Self::Part { .. }
            | Self::Output { .. }
            | Self::Turn { .. }
            | Self::Guides { .. }
            | Self::Answer { .. } => false,
        }
    }
}

#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Relayed {
    Answer { error: bool, text: Box<[u8]> },
    Busy,
}

/// A model read (jig/docs/design/protocol/channel/records.md, 2).
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum ModelAnswer {
    Llm(Box<[u8]>),
    Refused(Box<[u8]>),
    Busy,
}

/// A piece's kind (domain/hosts/hub.md, 5); input names its call by the provider's id.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum LiveKind {
    Text,
    Reasoning,
    Input { call: Box<[u8]>, tool: Box<[u8]> },
}

/// A piece of a run's live content, with the agent's numbers (domain/hosts/hub.md, 5).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Piece {
    pub turn: u32,
    pub retry: u32,
    pub kind: LiveKind,
    pub offset: u64,
    pub bytes: Box<[u8]>,
}

#[derive(PartialEq, Eq, Hash, Debug)]
pub enum BackgroundChange {
    Begun { number: u64, description: Option<Box<[u8]>> },
    Ended { number: u64 },
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AgentActivity {
    Phase(Phase),
    Long { operation: Operation, span: Duration },
    LongDone,
    Count { kind: CountKind, elapsed: Duration, count: u64 },
}

#[cfg(test)]
mod tests {
    use super::LinkUp;
    use crate::{
        AgentActivity, Ending, JobEnding, ListOutcome, LiveKind, Phase, Piece, RunAnswer, SignOutResult, SourceName,
        Turn, Work,
    };
    use alloc::boxed::Box;
    use skein_lib::{Duration, Token};

    #[test]
    fn calls_and_asks_start_new_work() {
        let run = Token::new(1);
        let attempt = Token::new(2);
        for writes in [false, true] {
            assert!(
                LinkUp::Call {
                    contract: 1,
                    run,
                    attempt,
                    call: Box::new([]),
                    tool: Box::new([]),
                    writes,
                    input: Box::new([]),
                    deadline: Duration::ZERO,
                }
                .new_work()
            );
        }
        assert!(LinkUp::Ask { run, attempt, number: 1, bytes: Box::new([]) }.new_work());
        let work = Work { left: None, saved: None };
        for record in [
            LinkUp::Draining,
            LinkUp::JobAnswer {
                run,
                attempt,
                answer: JobEnding::Finished { result: Box::new([]), work: work.clone() },
            },
            LinkUp::Piece {
                run,
                attempt,
                piece: Piece { turn: 1, retry: 0, kind: LiveKind::Text, offset: 0, bytes: Box::new([]) },
            },
            LinkUp::ListRead { read: 7, outcome: ListOutcome::Listed(Box::new([])) },
            LinkUp::Logins { logins: Box::new([]) },
            LinkUp::SignedOut {
                name: SourceName::new(b"source").expect("source name"),
                result: SignOutResult::SignedOut,
            },
            LinkUp::Activity { run, attempt, activity: AgentActivity::Phase(Phase::Active) },
            LinkUp::Unauthorized { run, attempt, account: 1, generation: 1 },
            LinkUp::Limited { run, attempt, account: 1, reset: None },
            LinkUp::AccountRefused { run, attempt, account: 1, code: Box::new([]), reason: Box::new([]) },
            LinkUp::Turn {
                run,
                attempt,
                turn: Turn {
                    opens_window: true,
                    refused: Box::new([]),
                    turn: 1,
                    spent: 0,
                    read: None,
                    body: Box::new([]),
                },
            },
            LinkUp::Answer {
                run,
                attempt,
                answer: RunAnswer {
                    bound: None,
                    cut: Box::new([]),
                    read: None,
                    refused: Box::new([]),
                    turns: 1,
                    spent: 0,
                    ending: Ending::Parked { work },
                },
            },
        ] {
            assert!(!record.new_work(), "hosted work is admitted: {record:?}");
        }
    }
}
