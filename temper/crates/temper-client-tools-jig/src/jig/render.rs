//! Bounded terminal bytes and integer JSON (tools contract, 6).
mod activity;
pub mod acts;
pub mod document;
pub mod holds;
pub mod lists;
mod next_step;
mod notes;
pub mod outcome;
pub(crate) mod output;
pub mod pending;
pub(crate) mod roles;
mod runs;
pub mod suggestion;
pub mod task_source;
mod turn;
pub(super) mod visibility;
use crate::jig::{Limits, call::Call, runner::Printed};
use alloc::boxed::Box;
use jig_client::{
    Client, Handle, Latest, Readout,
    contract::{self, Delivery, ReadNone, ReadResult, ReadValue},
};
use skein_json::writer::{Encoder, Limits as JsonLimits};
use skein_lib::{List, Writer};
/// The supplementary read or the last delivery of a task's supplementary watch.
#[derive(Clone, Copy, Debug)]
pub enum TaskDetails<'a> {
    Read(&'a Readout),
    Watched(&'a jig_client::Family),
}
impl<'a> TaskDetails<'a> {
    pub(super) fn from_read(page: Option<&'a Readout>) -> Option<Self> {
        Some(Self::Read(page?))
    }
}

/// A subject's supplied facts, borrowed only during this step.
#[derive(Clone, Copy, Debug)]
pub enum Part<'a> {
    Me(&'a contract::Me),
    Workers(&'a contract::Deployment),
    Inbox(&'a contract::Inbox),
    InboxPage(&'a contract::InboxPage),
    Tasks(&'a contract::Tasks),
    TaskPage(&'a contract::TaskPage),
    Task(&'a contract::Task),
    Tree(&'a contract::Tree),
    Run(&'a contract::RunText),
    RunState(&'a contract::RunState),
}
impl<'a> Part<'a> {
    #[must_use]
    pub fn read(value: &'a ReadValue) -> Option<Self> {
        match value {
            ReadValue::Inbox(value) => Some(Self::InboxPage(value)),
            ReadValue::Tasks(value) => Some(Self::TaskPage(value)),
            ReadValue::Task(value) => Some(Self::Task(value)),
            ReadValue::Ended(value) => Some(Self::Task(ended_task(value)?.0)),
            ReadValue::TaskText(_)
            | ReadValue::Settings(_)
            | ReadValue::Setting(_)
            | ReadValue::Revision(_)
            | ReadValue::Revisions(_)
            | ReadValue::Project(_)
            | ReadValue::Me(_)
            | ReadValue::Turn(_)
            | ReadValue::Proposal(_)
            | ReadValue::Escalation(_)
            | ReadValue::Words(_)
            | ReadValue::Question(_)
            | ReadValue::PersonTask(_)
            | ReadValue::Result(_)
            | ReadValue::EndedPage(_)
            | ReadValue::Timeline(_)
            | ReadValue::History(_)
            | ReadValue::Activity(_)
            | ReadValue::Spend(_)
            | ReadValue::Notes(_)
            | ReadValue::Waits(_)
            | ReadValue::Processes(_)
            | ReadValue::Output(_)
            | ReadValue::Deployment(_) => None,
        }
    }
    #[must_use]
    pub fn delivery(delivery: &'a Delivery) -> Option<Self> {
        match delivery {
            Delivery::Me(value) => Some(Self::Me(value)),

            Delivery::Inbox(value) => Some(Self::Inbox(value)),
            Delivery::Tasks(value) => Some(Self::Tasks(value)),
            Delivery::Task(value) => Some(Self::Task(value)),

            Delivery::Tree(value) => Some(Self::Tree(value)),

            Delivery::Run(value) => Some(Self::Run(value)),
            Delivery::RunState(value) => Some(Self::RunState(value)),
            Delivery::Deployment(value) => Some(Self::Workers(value)),
            Delivery::Project(_)
            | Delivery::Proposal(_)
            | Delivery::Chips(_)
            | Delivery::Settings(_)
            | Delivery::Terminal(_)
            | Delivery::Summary(_)
            | Delivery::Accounts(_) => None,
        }
    }
}
pub(crate) fn terminal_phase(phase: contract::Phase) -> bool {
    match phase {
        contract::Phase::Ended | contract::Phase::Done | contract::Phase::Failed | contract::Phase::Cancelled => true,
        contract::Phase::Waiting
        | contract::Phase::Idle
        | contract::Phase::Due
        | contract::Phase::Preparing
        | contract::Phase::Claimed
        | contract::Phase::Running
        | contract::Phase::BackingOff
        | contract::Phase::Active
        | contract::Phase::Closing
        | contract::Phase::Held => false,
    }
}
/// Extract the live or retained person contract without using generic task offers.
#[must_use]
pub fn person_task(value: &ReadValue) -> Option<&contract::PersonTask> {
    match value {
        ReadValue::PersonTask(person) => Some(person),
        ReadValue::Ended(ended) => match &ended.value {
            contract::EndedValue::PersonTask { document, .. } => Some(document),
            contract::EndedValue::Task { .. }
            | contract::EndedValue::Proposal(_)
            | contract::EndedValue::PersonProposal { .. }
            | contract::EndedValue::Escalation { .. }
            | contract::EndedValue::Question { .. } => None,
        },
        ReadValue::Task(_)
        | ReadValue::Me(_)
        | ReadValue::Inbox(_)
        | ReadValue::Tasks(_)
        | ReadValue::Waits(_)
        | ReadValue::Processes(_)
        | ReadValue::Output(_)
        | ReadValue::TaskText(_)
        | ReadValue::Settings(_)
        | ReadValue::Setting(_)
        | ReadValue::Revision(_)
        | ReadValue::Revisions(_)
        | ReadValue::Project(_)
        | ReadValue::Turn(_)
        | ReadValue::Proposal(_)
        | ReadValue::Escalation(_)
        | ReadValue::Words(_)
        | ReadValue::Question(_)
        | ReadValue::Result(_)
        | ReadValue::EndedPage(_)
        | ReadValue::Timeline(_)
        | ReadValue::History(_)
        | ReadValue::Activity(_)
        | ReadValue::Spend(_)
        | ReadValue::Notes(_)
        | ReadValue::Deployment(_) => None,
    }
}
/// Who answered a retained person task, as its result says; a live document does not say.
pub(crate) fn person_answerer(value: &ReadValue) -> Option<u64> {
    match value {
        ReadValue::Ended(ended) => match &ended.value {
            contract::EndedValue::PersonTask { result, .. } => result.details.as_ref()?.chosen_by,
            contract::EndedValue::Task { .. }
            | contract::EndedValue::Proposal(_)
            | contract::EndedValue::PersonProposal { .. }
            | contract::EndedValue::Escalation { .. }
            | contract::EndedValue::Question { .. } => None,
        },
        ReadValue::PersonTask(_)
        | ReadValue::Task(_)
        | ReadValue::Me(_)
        | ReadValue::Inbox(_)
        | ReadValue::Tasks(_)
        | ReadValue::Waits(_)
        | ReadValue::Processes(_)
        | ReadValue::Output(_)
        | ReadValue::TaskText(_)
        | ReadValue::Settings(_)
        | ReadValue::Setting(_)
        | ReadValue::Revision(_)
        | ReadValue::Revisions(_)
        | ReadValue::Project(_)
        | ReadValue::Turn(_)
        | ReadValue::Proposal(_)
        | ReadValue::Escalation(_)
        | ReadValue::Words(_)
        | ReadValue::Question(_)
        | ReadValue::Result(_)
        | ReadValue::EndedPage(_)
        | ReadValue::Timeline(_)
        | ReadValue::History(_)
        | ReadValue::Activity(_)
        | ReadValue::Spend(_)
        | ReadValue::Notes(_)
        | ReadValue::Deployment(_) => None,
    }
}
#[must_use]
pub fn read_task(value: &ReadValue) -> Option<(&contract::Task, Option<&contract::Result>)> {
    if let ReadValue::Task(task) = value {
        return Some((task, None));
    }
    if let ReadValue::Ended(value) = value {
        return match ended_task(value) {
            Some((task, result)) => Some((task, Some(result))),
            None => None,
        };
    }
    None
}
pub(crate) fn ended_proposal(value: &contract::Ended) -> Option<contract::ProposalKey> {
    match &value.value {
        contract::EndedValue::Proposal(_) | contract::EndedValue::PersonProposal { .. } => {}
        contract::EndedValue::Task { .. }
        | contract::EndedValue::Escalation { .. }
        | contract::EndedValue::Question { .. }
        | contract::EndedValue::PersonTask { .. } => return None,
    }
    if let contract::ObjectKey::Proposal(key) = value.key
        && value.matches(value.key)
    {
        return Some(key);
    }
    None
}
fn proposal_matches_call(value: &contract::Ended, call: &Call) -> bool {
    if let Some(crate::jig::call::Value::Proposal(key)) = crate::jig::call::value(call, 0) {
        return value.matches(contract::ObjectKey::Proposal(*key));
    }
    false
}
pub(crate) fn ended_task(value: &contract::Ended) -> Option<(&contract::Task, &contract::Result)> {
    if let contract::EndedValue::Task { document, result } = &value.value
        && value.matches(contract::ObjectKey::Task(document.chip.task))
    {
        return Some((document, result));
    }
    None
}
impl Part<'_> {
    #[must_use]
    pub fn rows(&self) -> usize {
        let rows = match self {
            Self::Inbox(value) => value.needs.len().checked_add(value.updates.len()).expect("bounded inbox"),

            Self::InboxPage(value) => value.rows.len(),
            Self::Tasks(value) => value.rows.len(),
            Self::TaskPage(value) => value.live.len(),

            Self::Tree(value) => value.rows.len(),
            Self::Workers(value) => value.worker_settings.len(),
            Self::Me(_) | Self::Task(_) | Self::Run(_) | Self::RunState(_) => 1,
        };
        usize::try_from(rows).expect("row count fits")
    }
    #[must_use]
    pub fn more(&self) -> bool {
        match self {
            Self::Inbox(value) => value.next.is_some(),

            Self::InboxPage(value) => value.after.is_some(),
            Self::Tasks(value) => value.more,
            Self::TaskPage(value) => value.live_after.is_some(),
            Self::Tree(value) => value.next.is_some(),
            Self::Me(_) | Self::Workers(_) | Self::Task(_) | Self::Run(_) | Self::RunState(_) => false,
        }
    }
}
/// Shell spelling selected by the site; MCP always uses its own argument and key rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellCall<'a> {
    Text,
    JsonRetry,
    KeyPlaceholder,
    /// A site's shell spelling when its ordering or notation differs from argv's.
    Verbatim(&'a [u8]),
}

/// The project's revision in force and the names of its roles that stand from files.
#[derive(Debug)]
pub struct RoleFiles {
    pub directory: &'static [u8],
    pub commit: Box<[u8]>,
    pub names: skein_lib::Map<u64, Box<[u8]>>,
}

/// Application vocabulary for enum phrases, parts and changes, borrowed for this step alone.
pub trait Parts: core::fmt::Debug {
    fn inbox_watch(&self) -> Option<jig_client::Watchable> {
        None
    }
    fn inbox_delivery(&self, _record: &jig_client::Family, _inbox: &mut crate::jig::runner::inbox::Inbox) -> bool {
        false
    }
    /// Supplemental parts to watch for person-task rows in the inbox.
    fn inbox_need_parts(&self) -> Option<List<contract::PartAsk>> {
        None
    }
    /// The asker and question a person-task row asks about.
    fn card_about(&self, _row: &contract::InboxEntry) -> Option<(u64, u64)> {
        None
    }
    fn inbox_offers_text(&self, _inbox: &crate::jig::runner::inbox::Inbox, _out: &mut Text) {}
    fn inbox_offers_json(&self, _inbox: &crate::jig::runner::inbox::Inbox, _out: &mut Encoder) {}
    /// A host tool can open its call with a read instead of a jig tool's dispatch.
    fn opening_read(&self, _call: &Call) -> Option<jig_client::Readable> {
        None
    }
    /// Supplemental application reads use the same retained read set and call identity.
    fn extra_read(&self, _reading: &crate::jig::runner::reads::Reading) -> Option<(u32, jig_client::Readable)> {
        None
    }
    /// An optional family document read only after the task itself is readable.
    fn task_details_read(&self, _project: u32, _task: u64) -> Option<jig_client::Readable> {
        None
    }
    /// Copy presence in a served task-details record; None is not an absence of a copy.
    fn task_details_has_copy(&self, _page: &Readout) -> Option<bool> {
        None
    }
    /// Whether the retained task identifies itself as a copy chat after its copy has gone.
    fn recorded_copy_chat(&self, _task: &contract::Task) -> bool {
        false
    }
    /// A delegate that closes with the copy chat instead of being moved out of it.
    fn copy_person_delegate(&self, _delegate: &contract::LiveDelegate) -> bool {
        false
    }
    /// Watch the supplemental document beside its task, for the offered condition.
    fn task_details_watch(&self, _task: u64) -> Option<jig_client::Watchable> {
        None
    }
    /// Whether this supplemental delivery shows a standing offer.
    fn task_details_offered(&self, _record: &jig_client::Family) -> bool {
        false
    }
    fn task_details_text(&self, _details: TaskDetails<'_>, _out: &mut Text) {}
    fn task_details_json(&self, _details: TaskDetails<'_>, _out: &mut Encoder) {}
    /// Supplemental watches are read once and retained as family pages at their first delivery.
    fn extra_watch(&self, _reading: &crate::jig::runner::reads::Reading) -> Option<(u32, jig_client::Watchable)> {
        None
    }
    /// The role files from the host's document, or a read failure (not absence).
    fn role_files(&self, _reading: &crate::jig::runner::reads::Reading) -> Result<Option<RoleFiles>, &'static [u8]> {
        Ok(None)
    }
    /// A host renders its own joined record before the generic document dispatch.
    fn print_read(
        &self,
        _reading: &crate::jig::runner::reads::Reading,
        _me: Option<&contract::Me>,
        _client: &Client,
        _handle: Handle,
        _limits: &Limits,
    ) -> Option<Printed> {
        None
    }

    fn diagnostic_prefix(&self) -> &'static [u8];
    fn command_prefix(&self) -> &'static [u8];
    /// A next step in the host's call syntax.
    fn print_call(&self, call: &Call, shell_prefix: &[u8], shell: ShellCall<'_>) -> Box<[u8]>;
    /// Table index of an application-owned tool, when the host provides it.
    fn host_tool(&self, _name: &[u8]) -> Option<u8> {
        None
    }
    /// The repository directory of project charter files, with its trailing slash.
    fn project_charter_directory(&self) -> &'static [u8];
    /// What a hold for failed runs asks first.
    fn failures_recovery(&self) -> &'static [u8];
    fn phrasebook(&self, text: u32) -> skein_ui::phrases::Phrasebook;
    /// An application procedure may refuse a repeat choice before the act is submitted.
    fn release_again_refusal(&self, _task: &contract::Task) -> Option<&'static [u8]> {
        None
    }
    /// A host's local file command reads the newest setting named by argument zero.
    fn file_setting(&self, _call: &Call) -> Option<crate::jig::names::Kind> {
        None
    }
    /// Resolve the host's setting selector before reading the inventory.
    fn prepare_setting(&self, call: &mut Call, me: Option<&contract::Me>) -> bool;
    /// Select a host setting; none leaves selection to the kit's forms.
    fn setting_selector(&self, call: &Call) -> Option<contract::Setting>;
    /// The kind whose inventory name selects an application setting.
    fn setting_name_kind(&self, call: &Call) -> Option<crate::jig::names::Kind>;
    /// Build the family record and scope for one application read.
    fn application_read(&self, query: crate::jig::runner::application::Query) -> jig_client::Readable;
    /// Decode a family answer into settings items and values.
    /// Returns none for a record outside the query or the application's value form.
    fn application_answer(
        &self,
        query: crate::jig::runner::application::Query,
        page: &Readout,
    ) -> Option<crate::jig::runner::application::Answer>;
    /// Write a known application name, returning false without writing for other kinds.
    fn setting_name(&self, setting: contract::Setting, out: &mut Text) -> bool;
    /// Encode a known application value, returning false without writing for other kinds.
    fn setting_value(&self, kind: u32, bytes: &[u8], out: &mut Encoder) -> bool;
    /// Write a notice from the current answer before the setting and its value.
    fn setting_notice_text(
        &self,
        _setting: contract::Setting,
        _me: Option<&contract::Me>,
        _page: &Readout,
        _out: &mut Text,
    ) {
    }
    /// Details on the current answer that do not belong to the setting's value.
    fn setting_details_text(&self, _kind: u32, _page: &Readout, _out: &mut Text) {}
    /// Write the host's extra members beside `value`, inside the setting object.
    fn setting_details_json(&self, _kind: u32, _page: &Readout, _out: &mut Encoder) {}
    /// Name a procedure step for text; none leaves the code numeric.
    fn wait_step(&self, _code: u32) -> Option<&'static [u8]> {
        None
    }
    /// Name a procedure thing and give the separator before its number; none leaves the code numeric.
    fn wait_thing(&self, _code: u32) -> Option<(&'static [u8], &'static [u8])> {
        None
    }
    /// Whether a procedure thing's number is a wall instant (a count by default).
    fn wait_thing_is_wall(&self, _code: u32) -> bool {
        false
    }
    /// Write a procedure thing's number when it is neither a count nor a wall instant.
    fn wait_thing_number(&self, _code: u32, _number: u64, _out: &mut Text) -> bool {
        false
    }
    /// Words after a known procedure thing's number, if any.
    fn wait_thing_suffix(&self, _code: u32) -> &'static [u8] {
        b""
    }
    fn task_next(&self, task: &contract::Task, out: &mut Text);
    fn owner_part(&self, part: &contract::Part, out: &mut Text);
    fn part(&self, part: &contract::ApplicationPart, out: &mut Text);
    fn change_kind(&self, connector: u16, kind: u16, out: &mut Text);
    fn change(&self, kind: u16, part: &contract::Part, words: &contract::DocumentText, out: &mut Text);
}
/// A bounded text result; only free text is cut, never identities or authority.
pub use settings_form::{Text, text_end};
fn join_limit(joins: u32) -> Box<[u8]> {
    const PREFIX: &[u8] = b"join limit: more than ";
    const SUFFIX: &[u8] = b" per read";
    let number = skein_lib::Decimal::of(u64::from(joins));
    let size = PREFIX
        .len()
        .checked_add(number.as_bytes().len())
        .expect("join reason size")
        .checked_add(SUFFIX.len())
        .expect("join reason size");
    let mut reason = Writer::new(size);
    reason.put(PREFIX).expect("measured reason");
    reason.put(number.as_bytes()).expect("measured reason");
    reason.put(SUFFIX).expect("measured reason");
    reason.finish()
}
#[must_use]
pub fn failure(reason: &[u8], json: bool, status: u8) -> Printed {
    let stderr = if json {
        let limits = JsonLimits { depth: 2, length: 4096 };
        let mut measure = Encoder::measure(&limits);
        error(&mut measure, reason);
        let mut write = Encoder::write(measure.measured().expect("bounded error"), &limits);
        error(&mut write, reason);
        write.finish()
    } else {
        let mut out = Writer::new(reason.len().checked_add(1).expect("bounded error"));
        out.put(reason).expect("measured reason");
        out.put(b"\n").expect("measured newline");
        out.finish()
    };
    Printed { file: crate::jig::FileEnd::Keep, status, stdout: Box::default(), stderr }
}
fn error(out: &mut Encoder, reason: &[u8]) {
    out.object_start();
    out.key(b"error");
    out.string(reason);
    out.object_end();
}
#[must_use]
pub fn me(me: &contract::Me, json: bool, limits: &Limits, vocabulary: &dyn Parts) -> Printed {
    document::print(document::Document::Me(me), json, limits, vocabulary)
}
#[must_use]
pub(crate) fn budgets(budgets: contract::Budgets, json: bool, limits: &Limits, vocabulary: &dyn Parts) -> Printed {
    document::print(document::Document::Budgets(budgets), json, limits, vocabulary)
}
fn budgets_word(budgets: contract::Budgets) -> &'static [u8] {
    match budgets {
        contract::Budgets::On => b"on",
        contract::Budgets::Off => b"off",
    }
}
fn budgets_text(budgets: contract::Budgets, out: &mut Text) {
    out.put(b"budgets ");
    out.put(budgets_word(budgets));
}
fn budgets_json(budgets: contract::Budgets, out: &mut Encoder) {
    out.object_start();
    out.key(b"budgets");
    out.string(budgets_word(budgets));
    out.object_end();
}
#[must_use]
pub fn read(
    page: &Readout,
    client: &Client,
    me: Handle,
    json: bool,
    limits: &Limits,
    vocabulary: &dyn Parts,
) -> Printed {
    match page {
        Readout::Jig(ReadResult::Value(ReadValue::Task(task))) => {
            let party = match client.document(me) {
                Some(document) => match document.latest {
                    Some(Latest::Jig(Delivery::Me(me))) => Some(me.as_ref()),
                    _ => None,
                },
                None => None,
            };
            document::print(document::Document::Task(task, party), json, limits, vocabulary)
        }
        Readout::Jig(ReadResult::Value(ReadValue::Ended(value))) if ended_task(value).is_some() => {
            let (task, result) = ended_task(value).expect("matched ended task");
            let party = match client.document(me) {
                Some(document) => match document.latest {
                    Some(Latest::Jig(Delivery::Me(me))) => Some(me.as_ref()),
                    _ => None,
                },
                None => None,
            };
            document::print(document::Document::EndedTask(task, result, party), json, limits, vocabulary)
        }
        Readout::Jig(ReadResult::None(why)) => {
            let (reason, status): (&[u8], u8) = match why {
                ReadNone::Refused => (b"refused", 2),
                ReadNone::Unknown => (b"unknown", 2),
                ReadNone::Gone => (b"gone", 2),
                ReadNone::Busy => (b"busy", 1),
                ReadNone::SignedOut => (b"signed out", 1),
                ReadNone::Unreachable => (b"unreachable", 1),
                ReadNone::Malformed => (b"malformed document", 1),
                ReadNone::TooLinked { joins } => return failure(&join_limit(*joins), json, 1),
                ReadNone::TooLarge { .. } => (b"document limit", 1),
            };
            failure(reason, json, status)
        }
        Readout::Limit => failure(b"read table limit", json, 1),
        Readout::NotServed { .. } => failure(b"version not served", json, 1),
        Readout::Family { .. } | Readout::Jig(ReadResult::Value(_)) => {
            failure(b"tools' bug; unexpected document; report it as a finding", json, 1)
        }
    }
}

#[must_use]
#[expect(clippy::too_many_lines, reason = "read-set dispatch keeps terminal project reads beside other read failures")]
pub(crate) fn reads(
    reading: &crate::jig::runner::reads::Reading,
    client: &Client,
    me: Handle,
    limits: &Limits,
    vocabulary: &dyn Parts,
    wall: skein_lib::Wall,
) -> Printed {
    let party = match client.document(me) {
        Some(document) => match document.latest {
            Some(Latest::Jig(Delivery::Me(me))) => Some(me.as_ref()),
            _ => None,
        },
        None => None,
    };
    if let Some(printed) = vocabulary.print_read(reading, party, client, me, limits) {
        return printed;
    }
    for (local, page) in &reading.pages {
        if reading.called.call.tool == crate::jig::rows::ROLE_LIST_AT
            && *local == crate::jig::runner::reads::ROLE_FILES_SLOT
        {
            continue;
        }
        if reading.called.call.tool == crate::jig::rows::PROPOSAL_AT && *local >= crate::jig::runner::proposal::FIRST {
            continue;
        }
        match page {
            Readout::Jig(ReadResult::Value(ReadValue::Revision(answer)))
                if reading.called.call.tool == crate::jig::rows::REVISION_AT
                    && *answer.as_ref() == contract::RevisionAnswer::Unknown =>
            {
                return failure(b"unknown revision", reading.called.json, 2);
            }
            Readout::Family { .. } if reading.called.call.tool == crate::jig::rows::SETTINGS_AT && *local == 3 => {
                let query = crate::jig::runner::application::Query::Setting(contract::Setting::Application {
                    kind: 22,
                    scope: 0,
                    number: 1,
                });
                if vocabulary.application_answer(query, page).is_none() {
                    return failure(b"malformed limits setting", reading.called.json, 1);
                }
            }
            Readout::Jig(ReadResult::Value(value)) => {
                if let ReadValue::TaskText(page) = value
                    && !task_source::fits(page, limits)
                {
                    return failure(b"result limit", reading.called.json, 1);
                }
                if check_selected(&reading.called.call, *local, value).is_err() {
                    return failure(b"tools' bug; unexpected document; report it as a finding", reading.called.json, 1);
                }
            }
            Readout::Jig(ReadResult::None(ReadNone::Gone))
                if reading.called.call.tool == crate::jig::rows::PROJECT_SHOW_AT && *local == 1 =>
            {
                return failure(&deleted_project(reading.project.expect("project read")), reading.called.json, 2);
            }
            Readout::Jig(ReadResult::None(ReadNone::TooLarge { bytes })) if reading.called.call.tool == 6 => {
                let Some(crate::jig::call::Value::Turn(name)) = crate::jig::call::value(&reading.called.call, 1) else {
                    unreachable!("turn call")
                };
                let task = crate::jig::call::number(&reading.called.call, 0).expect("turn task");
                return document::print(
                    document::Document::SizedTurn { task, name: *name, bytes: *bytes },
                    reading.called.json,
                    limits,
                    vocabulary,
                );
            }
            Readout::Limit | Readout::NotServed { .. } | Readout::Jig(_) | Readout::Family { .. } => {
                return read(page, client, me, reading.called.json, limits, vocabulary);
            }
        }
    }
    if reading.called.call.tool == 22 || reading.called.call.tool == 23 {
        let current = match client.document(me) {
            Some(document) => document.state == jig_client::State::Live,
            None => false,
        };
        if !current {
            return failure(b"me is not current", reading.called.json, 1);
        }
        let Some(Delivery::Accounts(accounts)) = reading.documents.get(&3) else {
            return failure(b"accounts document missing", reading.called.json, 1);
        };
        let deployment = match reading.documents.get(&4) {
            Some(Delivery::Deployment(value)) => Some(value.as_ref()),
            _ => None,
        };
        let models = if reading.called.call.tool == 23 {
            let Some(party) = party else { return failure(b"me document missing", reading.called.json, 1) };
            let Ok(project) = crate::jig::runner::reads::model_project(&reading.called.call, party) else {
                return failure(b"unknown project", reading.called.json, 1);
            };
            Some((party, project, wall))
        } else {
            None
        };
        let mut viewer = None;
        if let Some(party) = party {
            viewer = Some(party.party.number);
        }
        return document::print(
            document::Document::Accounts(document::accounts::Accounts {
                viewer,
                party: Some(accounts),
                deployment,
                models,
                outcome: None,
                current: true,
            }),
            reading.called.json,
            limits,
            vocabulary,
        );
    }
    if reading.called.call.tool == crate::jig::rows::ROLE_LIST_AT {
        return roles::list(reading, limits);
    }
    if plain_task(reading) {
        return read(reading.pages.get(&1).expect("task read"), client, me, reading.called.json, limits, vocabulary);
    }
    if reading.called.call.tool == crate::jig::rows::TASK_NOTES_AT {
        let Some(Readout::Jig(ReadResult::Value(ReadValue::Notes(page)))) = reading.pages.get(&1) else {
            unreachable!("validated notes page")
        };
        return notes::print(page, &reading.called.call, reading.called.json, limits, reading.parts);
    }
    if reading.called.call.tool == crate::jig::rows::TASK_RUNS_AT {
        let Some(Readout::Jig(ReadResult::Value(ReadValue::History(page)))) = reading.pages.get(&1) else {
            unreachable!("validated history page")
        };
        return runs::print(page, &reading.called.call, reading.called.json, limits, reading.parts);
    }
    document::print(document::Document::ReadSet(reading, party, wall), reading.called.json, limits, vocabulary)
}

fn deleted_project(project: u32) -> Box<[u8]> {
    let number = skein_lib::Decimal::of(u64::from(project));
    let size = b"project  was deleted".len().checked_add(number.as_bytes().len()).expect("project reason");
    let mut reason = Writer::new(size);
    reason.put(b"project ").expect("measured reason");
    reason.put(number.as_bytes()).expect("measured reason");
    reason.put(b" was deleted").expect("measured reason");
    reason.finish()
}

fn check_selected(call: &Call, local: u32, value: &ReadValue) -> Result<(), ()> {
    match (call.tool, local, value) {
        (crate::jig::rows::SETTING_AT, 1, ReadValue::Setting(document))
            if crate::jig::settings_file::preview_project(call).is_some() =>
        {
            if document::settings::valid_preview(document) { Ok(()) } else { Err(()) }
        }
        (crate::jig::rows::ROLE_LIST_AT | 2, 1, ReadValue::Tasks(_))
        | (crate::jig::rows::ROLE_LIST_AT, 8.., ReadValue::Notes(_))
        | (crate::jig::rows::WAITS_AT, 1, ReadValue::Waits(_))
        | (crate::jig::rows::TASK_TEXT_AT, 1, ReadValue::TaskText(_))
        | (crate::jig::rows::TASK_NOTES_AT, 1, ReadValue::Notes(_))
        | (crate::jig::rows::TASK_RUNS_AT, 1, ReadValue::History(_))
        | (crate::jig::rows::DEPLOYMENT_CENSUS_AT | crate::jig::rows::WORKER_LIST_AT, 1, ReadValue::Deployment(_))
        | (1, _, ReadValue::Inbox(_))
        | (crate::jig::rows::PROPOSAL_AT, 1, ReadValue::Proposal(_))
        | (crate::jig::rows::PROJECT_SHOW_AT | crate::jig::rows::PROJECT_FUND_AT, 1, ReadValue::Project(_))
        | (3 | crate::jig::rows::TASK_OUTPUT_AT, 1, ReadValue::Task(_))
        | (3, 2, ReadValue::Activity(_))
        | (4 | 5, 1, ReadValue::Activity(_))
        | (6, 1, ReadValue::Turn(_))
        | (crate::jig::rows::SETTINGS_AT, 1, ReadValue::Settings(_))
        | (crate::jig::rows::SETTINGS_AT, 2, ReadValue::Setting(_))
        | (crate::jig::rows::SETTING_AT, 1, ReadValue::Setting(_))
        | (crate::jig::rows::REVISION_AT, 1, ReadValue::Revision(_))
        | (crate::jig::rows::REVISIONS_AT, 1, ReadValue::Revisions(_)) => Ok(()),
        (crate::jig::rows::SETTINGS_AT, 9..=24, ReadValue::Setting(document))
            if crate::jig::runner::providers::all(call)
                && let contract::Setting::Provider(number) = document.setting
                && number.number.checked_add(8) == Some(local) =>
        {
            Ok(())
        }
        (3 | crate::jig::rows::TASK_OUTPUT_AT, 1, ReadValue::Ended(value)) if ended_task(value).is_some() => Ok(()),
        (crate::jig::rows::PROPOSAL_AT, 1, ReadValue::Ended(value))
            if ended_proposal(value).is_some() && proposal_matches_call(value, call) =>
        {
            Ok(())
        }
        _ => Err(()),
    }
}

#[must_use]
pub(crate) fn waiting(
    mut wait: document::waiting::Waiting<'_>,
    json: bool,
    limits: &Limits,
    vocabulary: &dyn Parts,
) -> Printed {
    if wait.digest.is_none()
        && let Some(delivery) = wait.delivery
    {
        wait.digest = Some(crate::jig::digest::part(&Part::delivery(delivery).expect("subject form"), limits));
    }
    let met = wait.met;
    let mut printed = document::print(document::Document::Wait(wait), json, limits, vocabulary);
    if printed.status == 0 && !met {
        printed.status = 3;
    }
    printed
}

/// The engine's unsaved admission refusal (client/ctl/results.md, 3).
#[must_use]
pub fn answers_full(prefix: &[u8], held: u32, room_at: skein_lib::Wall) -> Printed {
    fn line(prefix: &[u8], held: u32, room_at: skein_lib::Wall, out: &mut Text) {
        out.put(prefix);
        out.put(b": the engine holds its ");
        out.number(u64::from(held));
        out.put(b" answers of the last day; room again at ");
        document::clock::deadline(room_at, out);
        out.put(b"\n");
    }
    let mut measured = Text::measure();
    line(prefix, held, room_at, &mut measured);
    let mut write = Text::writing_exact(measured);
    line(prefix, held, room_at, &mut write);
    Printed { file: crate::jig::FileEnd::Keep, status: 2, stdout: Box::default(), stderr: write.finish() }
}

/// Render a settings read with ctl's words and layout, before host pagination.
#[must_use]
pub fn settings_text(value: &ReadValue, requested: Option<u64>, limits: &Limits) -> Box<[u8]> {
    let mut measure = Text::measure();
    settings_form::render::text(
        &crate::jig::settings_adapter::form_read_value(value),
        requested,
        &crate::jig::settings_adapter::limits(limits),
        &mut measure,
    );
    let structural = measure.structural();
    let mut measure = Text::bounded(limits.words, structural);
    settings_form::render::text(
        &crate::jig::settings_adapter::form_read_value(value),
        requested,
        &crate::jig::settings_adapter::limits(limits),
        &mut measure,
    );
    let mut out = measure.writing(limits.words, structural);
    settings_form::render::text(
        &crate::jig::settings_adapter::form_read_value(value),
        requested,
        &crate::jig::settings_adapter::limits(limits),
        &mut out,
    );
    out.finish()
}

/// Render a settings read as ctl's `--json` prints it, without a trailing newline.
/// The read must fit ctl's JSON result bounds.
#[must_use]
pub fn settings_json(value: &ReadValue, limits: &Limits) -> Box<[u8]> {
    let bounds = document::result_json_bounds(limits);
    let mut measure = Encoder::measure(&bounds);
    document::settings::encode(value, &mut measure);
    let mut out = Encoder::write(measure.measured().expect("settings read fits ctl's result bounds"), &bounds);
    document::settings::encode(value, &mut out);
    out.finish()
}

/// Render a proposal refusal with the same words as ctl.
#[must_use]
pub fn settings_refusal(why: &contract::Refusal, text: u32) -> Box<[u8]> {
    let book = document::phrasebook(text);
    let mut measure = Text::measure();
    acts::refusal(why, &book, &mut measure);
    let mut out = Text::writing_exact(measure);
    acts::refusal(why, &book, &mut out);
    out.finish()
}

fn plain_task(reading: &crate::jig::runner::reads::Reading) -> bool {
    reading.task_details.is_none() && single_task(reading)
}

fn single_task(reading: &crate::jig::runner::reads::Reading) -> bool {
    reading.called.call.tool == crate::jig::rows::TASK_AT
        && reading.output.is_none()
        && reading.person.is_none()
        && reading.pages.len() == 1
        && reading.documents.is_empty()
        && reading.specification.is_none()
}

/// Print ctl's amount: a hundred spend units, with two decimals.
pub fn amount(value: u64, out: &mut Text) {
    out.amount(value);
}
