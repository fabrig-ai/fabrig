//! Calls share an asker and partition their local numbers (tools contract, 4).
use crate::jig::{call::Call, render, rows, wait};
use alloc::{boxed::Box, collections::BTreeMap};
use jig_client::{Asker, Client, Event, Handle, State, Told, Watchable, contract::Subject};
use skein_lib::{Deadlines, Env, Queue};
mod accounts;
pub mod acts;
pub mod application;
pub mod inbox;
pub(crate) mod milestone;
mod moves;
pub(crate) mod proposal;
pub(crate) mod providers;
pub mod reads;
mod recovery;
mod role;
pub(crate) mod specification;
pub(crate) mod talk;
mod worker;
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileEnd {
    Keep,
    Remove,
    /// Match the one-time credential to this durable service answer before writing.
    Service {
        party: u64,
    },
    /// The terminal host creates a local file, or reports why it could not.
    WriteNew {
        file: Box<FileCopy>,
    },
    /// A checked download; the host publishes it without replacing the destination.
    Download {
        path: Box<[u8]>,
        bytes: Box<[u8]>,
    },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileCopy {
    pub name: Box<[u8]>,
    pub into: Option<Box<[u8]>>,
    pub bytes: Box<[u8]>,
    pub json: bool,
}
#[derive(Debug)]
pub struct Printed {
    pub file: FileEnd,
    pub status: u8,
    pub stdout: Box<[u8]>,
    pub stderr: Box<[u8]>,
}
#[derive(Debug)]
pub struct Runner {
    pub(crate) asker: Asker,
    waiting: BTreeMap<u32, Called>,
    active: BTreeMap<u32, reads::Reading>,
    pub(crate) waits: BTreeMap<u32, wait::Wait>,
    pub(crate) wait_timers: Option<Deadlines<u32>>,
    salt: &'static [u8],
    names: skein_lib::Rng,
    acts: BTreeMap<u32, acts::Reading>,
    sent: BTreeMap<jig_client::Key, acts::Sent>,
    visibility: BTreeMap<u32, acts::Visibility>,
    recording: BTreeMap<u32, moves::Recording>,
    kept: BTreeMap<jig_client::Key, render::outcome::Operation>,
    kept_json: bool,
    activity_thinking: Option<()>,
    ready: bool,
    watching: bool,
    pub(crate) parts: Option<&'static dyn render::Parts>,
}
#[derive(Debug)]
pub struct Called {
    pub number: u32,
    pub call_number: u32,
    pub call: Call,
    pub json: bool,
    pub value: Option<skein_lib::Secret>,
}
#[derive(Debug)]
pub enum Out {
    Client { event: Event },
    Ready,
    Record { number: u32, record: skein_lib::Secret },
    Kept { line: Box<[u8]> },
    WaitingForWays { call_number: u32, until: skein_lib::Time, line: Box<[u8]> },
    Progress { line: Box<[u8]> },
    Printed { number: u32, printed: Printed },
    DraftAmendment { called: Box<Called>, task: Box<jig_client::contract::Task> },
}
impl Runner {
    #[must_use]
    pub fn new(asker: Asker, salt: &'static [u8], seed: u64) -> Self {
        Self {
            asker,
            waiting: BTreeMap::new(),
            active: BTreeMap::new(),
            waits: BTreeMap::new(),
            wait_timers: None,
            salt,
            names: skein_lib::Rng::new(seed ^ 0x4143_434F_554E_5453),
            acts: BTreeMap::new(),
            sent: BTreeMap::new(),
            visibility: BTreeMap::new(),
            recording: BTreeMap::new(),
            kept: BTreeMap::new(),
            kept_json: false,
            activity_thinking: None,
            ready: false,
            watching: false,
            parts: None,
        }
    }
    /// Selects display summaries for the one-shot human activity JSON reader.
    pub fn show_activity_thinking(&mut self) {
        self.activity_thinking = Some(());
    }
    pub fn parts(&mut self, parts: &'static dyn render::Parts) {
        self.parts = Some(parts);
    }
    #[must_use]
    pub fn calls(&self) -> usize {
        self.waiting
            .len()
            .checked_add(self.recording.len())
            .expect("bounded calls")
            .checked_add(self.active.len())
            .expect("bounded calls")
            .checked_add(self.acts.len())
            .expect("bounded calls")
            .checked_add(self.waits.len())
            .expect("bounded calls")
            .checked_add(self.visibility.len())
            .expect("bounded calls")
            .checked_add(self.sent.len())
            .expect("bounded calls")
    }
    pub fn forget_kept(&mut self, key: jig_client::Key) {
        self.kept.remove(&key);
    }
    pub fn kept_json(&mut self, json: bool) {
        self.kept_json = json;
    }
    #[must_use]
    pub fn kept(&self, client: &Client) -> u32 {
        recovery::count(self, client)
    }
    pub(crate) fn me(&self) -> Handle {
        Handle { asker: self.asker, number: 0 }
    }
    pub fn start(&mut self, out: &mut Queue<Out>) {
        if !self.watching {
            self.watching = true;
            out.push(Out::Client { event: Event::Watch { handle: self.me(), subject: Watchable::Jig(Subject::Me) } });
        }
    }
}
pub fn call(runner: &mut Runner, client: &Client, env: &Env<crate::jig::Limits>, called: Called, out: &mut Queue<Out>) {
    let importing = called.call.tool == rows::IMPORT_AT;
    let bound = if importing { crate::jig::call::MOVED_BYTES } else { crate::jig::call::KEY_BYTES };
    if let Some(value) = &called.value
        && (value.is_empty() || value.len() > usize::try_from(bound).expect("value bound"))
    {
        let printed = render::failure(
            if importing {
                b"record file must contain 1 to 131072 bytes"
            } else {
                b"key file must contain 1 to 4096 bytes"
            },
            called.json,
            1,
        );
        finish(called, printed, out);
        return;
    }
    if called.value.is_some()
        != (called.call.tool == rows::ADD_KEY_AT || called.call.tool == rows::REPLACE_KEY_AT || importing)
    {
        let printed = render::failure(b"key file must be supplied only for add-key or replace-key", called.json, 1);
        finish(called, printed, out);
        return;
    }
    let count = runner.calls();
    if count >= usize::try_from(env.limits.rows).expect("rows fit") {
        let printed = render::failure(b"call limit", called.json, 1);
        finish(called, printed, out);
    } else if !live(runner, client) {
        runner.waiting.insert(called.call_number, called);
    } else {
        run(runner, client, env, called, out);
    }
}
fn live(runner: &Runner, client: &Client) -> bool {
    let Some(document) = client.document(runner.me()) else { return false };
    document.state == State::Live
}
fn run(runner: &mut Runner, client: &Client, env: &Env<crate::jig::Limits>, called: Called, out: &mut Queue<Out>) {
    if let Some(row) = rows::watched(called.call.tool)
        && super::call::waiting(row, &called.call)
        && called.call.tool != rows::WORKER_LIST_AT
    {
        wait::start(runner, client, env, called, out);
        return;
    }
    match called.call.tool {
        rows::ME_AT | rows::DEPLOYMENT_BUDGETS_AT => {
            let Some(me) = acts::me(runner, client) else { return };
            let parts = runner.parts.expect("host supplies part vocabulary");
            let printed = if called.call.tool == rows::ME_AT {
                render::me(me, called.json, &env.limits, parts)
            } else {
                render::budgets(me.budgets, called.json, &env.limits, parts)
            };
            finish(called, printed, out);
        }
        rows::INBOX_AT..=rows::RUN_AT
        | rows::ACCOUNTS_AT
        | rows::MODELS_AT
        | rows::DISCONNECT_AT
        | rows::REPLACE_KEY_AT..=rows::RETRY_AT
        | rows::VERIFY_AT
        | rows::EXPORT_AT
        | rows::USES_AT
        | rows::SETTINGS_AT..=rows::REVISIONS_AT
        | rows::PROPOSAL_AT
        | rows::TASK_TEXT_AT
        | rows::TASK_OUTPUT_AT
        | rows::TASK_NOTES_AT
        | rows::TASK_RUNS_AT
        | rows::MILESTONE_LIST_AT
        | rows::MILESTONE_SHOW_AT
        | rows::ROLE_LIST_AT
        | rows::ROLE_SHOW_AT
        | rows::GOAL_SHOW_AT
        | rows::PROJECT_SHOW_AT
        | rows::WAITS_AT
        | rows::DEPLOYMENT_CENSUS_AT
        | rows::WORKER_LIST_AT..=rows::WORKER_REMOVE_AT
        | rows::WORKER_PAUSE_AT..=rows::WORKER_RESUME_AT => {
            reads::start(runner, client, env, called, out);
        }
        rows::CONNECT_AT | rows::ADD_KEY_AT | rows::DECLARE_AT | rows::IMPORT_AT => {
            accounts::start(runner, client, env, called, out);
        }
        rows::TAKE_AT
        | rows::HAND_BACK_AT
        | rows::MILESTONE_WHOLE_AT
        | rows::ROLE_START_AT
        | rows::NEED_ASK_AT
        | rows::ROLE_TALK_AT
        | rows::CHAT_CREATE_AT..=rows::CANCEL_AT
        | rows::LIFT_AT
        | rows::TASK_DECIDE_AT
        | rows::WITHDRAW_AT
        | rows::MEASURE_AT
        | rows::AMEND_AT
        | rows::CHANGE_SETTINGS_AT
        | rows::PROPOSE_SETTINGS_AT
        | rows::MOVE_TO_NEWEST_AT
        | rows::SET_BUDGETS_AT
        | rows::RESTORE_AT
        | rows::PROJECT_MAKE_AT
        | rows::PARTY_MAKE_AT
        | rows::PARTY_REISSUE_AT
        | rows::PROJECT_FUND_AT
        | rows::PROJECT_AMEND_AT
        | rows::PROJECT_DELETE_AT
        | rows::PROJECT_ROLE_AT => {
            acts::start(runner, client, env, called, out);
        }
        rows::TREE_AT => reads::start(runner, client, env, called, out),
        _ if runner.parts.expect("host vocabulary").file_setting(&called.call).is_some() => {
            reads::start(runner, client, env, called, out);
        }
        _ => {
            if let Some(what) = runner.parts.expect("host vocabulary").opening_read(&called.call) {
                reads::open(runner, called, what, out);
            } else {
                let printed = render::failure(b"call not supported", called.json, 1);
                finish(called, printed, out);
            }
        }
    }
}
pub fn told(runner: &mut Runner, client: &Client, env: &Env<crate::jig::Limits>, told: Told, out: &mut Queue<Out>) {
    if wait::told(runner, client, env, &told, out) {
        return;
    }
    match told {
        Told::Changed { handle } if handle == runner.me() => {
            if live(runner, client) {
                acts::visibility_changed(runner, client, out);
                if !runner.ready {
                    runner.ready = true;
                    recovery::parked(runner, client, out);
                    out.push(Out::Ready);
                }
                for _ in 0..runner.waiting.len() {
                    let Some((_, called)) = runner.waiting.pop_first() else { break };
                    run(runner, client, env, called, out);
                }
            }
        }
        Told::Page { handle, page } => {
            let prefix = u32::try_from(handle.number >> 32u32).expect("high half");
            if runner.acts.contains_key(&prefix) {
                acts::page(runner, client, env, handle, page, out);
            } else {
                reads::page(runner, client, env, handle, page, out);
            }
        }
        Told::Changed { handle } | Told::Text { handle } => reads::changed(runner, client, env, handle, out),
        Told::Ended { handle, why: jig_client::Why::SignedOut } if handle == runner.me() => {
            runner.ready = false;
            runner.watching = false;
            runner.start(out);
        }
        Told::Ended { handle, why } => reads::ended(runner, client, env, handle, why, out),
        Told::Kept { key, request } => recovery::kept(runner, key, &request, client),
        Told::Dropped { count } => recovery::dropped(runner, count, out),
        Told::Answered { key, outcome } => acts::answered(runner, client, env, key, &outcome, out),
        Told::Pending { key } => {
            if let Some(sent) = runner.sent.get_mut(&key)
                && sent.operation.exported.is_some()
                && let Some(pending) = client.pending(key)
            {
                match pending.progress {
                    jig_client::Progress::InFlight | jig_client::Progress::Retrying { .. } => sent.dispatched = true,
                    jig_client::Progress::Parked | jig_client::Progress::Unknown | jig_client::Progress::NotServed => {}
                }
            }
        }
        Told::Link { .. } => {}
    }
}
pub(crate) fn finish(called: Called, mut printed: Printed, out: &mut Queue<Out>) {
    if called.call.tool == rows::EXPORT_AT {
        printed.file = FileEnd::Remove;
    }
    out.push(Out::Printed { number: called.number, printed });
}

/// The runner decides cleanup on signals and shell failures too.
#[must_use]
pub fn file_end(runner: &Runner, number: u32) -> FileEnd {
    for sent in runner.sent.values() {
        if sent.called.number == number && sent.dispatched {
            return FileEnd::Keep;
        }
    }
    FileEnd::Remove
}
pub fn recorded(
    runner: &mut Runner,
    client: &Client,
    env: &Env<crate::jig::Limits>,
    number: u32,
    result: Result<(), Box<[u8]>>,
    out: &mut Queue<Out>,
) {
    moves::recorded(runner, client, env, number, result, out);
}
