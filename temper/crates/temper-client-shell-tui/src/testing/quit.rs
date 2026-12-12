//! Wire facts for the quit key's order against a chat's work (temper/docs/design/client/tui/box.md, 11).
use crate::{
    host::{Host, Report, Settings, Start},
    limits,
};
use jig_client_protocol_wire as w;
use skein_lib::{Time, Wall};
use skein_ui_screen::Size;
use temper_client_tui::{Origin, Scheme, words::Words};

/// Fresh hosts without rebuilding and checking their identical vocabulary per seed.
pub struct Hosts {
    settings: Settings,
    words: Words,
}

impl Hosts {
    #[must_use]
    pub fn new(most: Size) -> Self {
        let (mut limits, words) = limits::checked_tui();
        limits.most = most;
        Self { settings: Settings { limits, download_directory: false }, words }
    }

    #[must_use]
    pub fn front(&self, seed: u64) -> Host {
        let mut host = Host::with_checked_words(&self.settings, self.words.clone(), seed, Time::ZERO, Wall::EPOCH);
        host.report(Report::Start(Start {
            working: Box::default(),
            size: self.settings.limits.most,
            scheme: Some(Scheme::Dark),
            background: None,
            plain: false,
            version: Box::default(),
            address: Origin::Http("127.0.0.1:8367".parse().expect("fixture socket")),
            local: true,
            boxed: true,
            kept: Vec::new(),
            credential: None,
            note: None,
            project: None,
            front: true,
            set_up: false,
            box_log: Box::default(),
            site: Box::default(),
        }));
        host
    }
}

pub const CHAT: u64 = 9;
pub const DELEGATE: u64 = 10;
pub const PROJECT: u32 = 3;
const TITLE: &[u8] = b"csv-export";

#[derive(Clone, Copy, Debug)]
pub enum Read {
    Starting,
    Working,
    Writing,
    Tool,
    Retrying,
    Delegating,
    WaitingForWords,
    WaitingOnDelegate,
    ParkedOnDelegate,
    Woken,
    Parked,
}

impl Read {
    #[must_use]
    pub fn facts(self, details: w::ChipDetailsRow) -> ([w::Fact; 3], w::WaitsOn) {
        self.facts_of(CHAT, TITLE, details)
    }

    #[must_use]
    pub const fn has_delegate(self) -> bool {
        matches!(self, Self::Delegating | Self::WaitingOnDelegate | Self::ParkedOnDelegate)
    }

    fn facts_of(self, number: u64, title: &[u8], mut details: w::ChipDetailsRow) -> ([w::Fact; 3], w::WaitsOn) {
        let (phase, stage, work) = match self {
            Self::Starting => (w::Phase::Due, w::RunStage::Due, None),
            Self::Working => running(1, w::ChipWork::Active),
            Self::Writing => running(1, w::ChipWork::Writing),
            Self::Tool => running(
                1,
                w::ChipWork::Tool(w::ChipWorkTool { call: b"1".as_slice().into(), tool: b"shell".as_slice().into() }),
            ),
            Self::Retrying => {
                (w::Phase::BackingOff, w::RunStage::BackingOff(w::RunStageBackingOff { until: 100 }), None)
            }
            Self::Delegating => running(2, w::ChipWork::Active),
            Self::WaitingForWords => running(1, w::ChipWork::Waiting),
            Self::WaitingOnDelegate => running(2, w::ChipWork::Waiting),
            Self::Woken => running(3, w::ChipWork::Active),
            Self::ParkedOnDelegate | Self::Parked => (w::Phase::Idle, w::RunStage::Idle, None),
        };
        details.value.project = PROJECT;
        details.value.retry = matches!(self, Self::Retrying)
            .then_some(w::RetryNotice::Refused(w::RetryNoticeRefused { count: 1, reason: None }));
        details.value.observation =
            work.map(|work| w::ChipObservation { work, channel: 1, since: 7, reported_at: 7, started: Some(7) });
        details.value.live_delegates = u32::from(self.has_delegate());
        let waits_on = match self {
            Self::WaitingForWords => w::WaitsOn::News,
            Self::WaitingOnDelegate | Self::ParkedOnDelegate => w::WaitsOn::Delegates,
            Self::Starting
            | Self::Working
            | Self::Writing
            | Self::Tool
            | Self::Retrying
            | Self::Delegating
            | Self::Woken
            | Self::Parked => w::WaitsOn::Nothing,
        };
        let rows = [
            w::Fact::Chip(w::ChipRow {
                parent: None,
                value: w::ChipFields {
                    task: number,
                    title: w::DocumentText { bytes: title.into(), cut: false },
                    executor: w::ChipExecutor::Agent(w::ChipExecutorAgent { charter: 7, scope: None, kind: None }),
                    phase,
                    details: 1,
                },
            }),
            w::Fact::ChipPhase(w::ChipPhaseRow {
                parent: Some(0),
                value: w::ChipPhaseOwnerFields {
                    phase: w::ChipPhase::Active(w::ChipPhaseActive { value: stage }),
                    details: 2,
                },
            }),
            w::Fact::ChipDetails(Box::new(details)),
        ];
        (rows, waits_on)
    }
}

#[must_use]
pub fn delegate_facts(details: w::ChipDetailsRow) -> [w::Fact; 3] {
    Read::Working.facts_of(DELEGATE, b"Export the rows", details).0
}

/// The independently watched document of the chat's live delegate.
#[must_use]
pub fn delegate_document(mut task: w::Task, chip: w::Chip) -> w::Task {
    task.project = PROJECT;
    task.chip = chip;
    task.requester = w::Requester::Task(w::RequesterTask { value: CHAT });
    task
}

fn running(attempt: u64, work: w::ChipWork) -> (w::Phase, w::RunStage, Option<w::ChipWork>) {
    (w::Phase::Running, w::RunStage::Running(w::RunStageRunning { attempt }), Some(work))
}
