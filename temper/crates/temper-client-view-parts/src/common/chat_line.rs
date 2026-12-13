//! A run of calls and its rows (temper/docs/design/client/pages/README.md).
use crate::{
    look,
    shared::{RunCall, RunCount, RunLine},
    words::{Shell, Word, Words},
};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::{Decimal, List, Wall, Writer};
use skein_ui::{Builder, Key, Role, Run as TextRun, phrases::Hole};
use temper_client_domain::pages::calls::{self, Touched};

/// The end of a conversation's run, or its live phase (client/pages/chat/conversation.md, 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunStatus {
    Ended,
    Running,
    Writing,
}
impl RunStatus {
    #[must_use]
    pub const fn running(running: bool) -> Self {
        if running { Self::Running } else { Self::Ended }
    }
}

#[derive(Debug)]
struct Call<'a> {
    tool: &'a [u8],
    touched: Touched,
    number: Option<u64>,
    failed: bool,
    writing: bool,
    outcome: Option<&'a c::Text>,
    summary: Option<&'a c::Text>,
    body: Option<Box<[u8]>>,
}
impl<'a> Call<'a> {
    fn current(call: &'a c::CurrentCall, writing: bool) -> Self {
        let tool = call.tool.bytes();
        Self {
            tool,
            touched: calls::touched(tool, call.input.bytes()),
            number: None,
            failed: false,
            writing,
            outcome: None,
            summary: None,
            body: None,
        }
    }
    fn delivery(&self) -> Delivery {
        if self.writing {
            return Delivery::Writing;
        }
        match &self.touched {
            Touched::Deliver { offer: true, .. } => Delivery::Offer,
            Touched::Deliver { offer: false, .. }
            | Touched::Doc { .. }
            | Touched::Search { .. }
            | Touched::Inventory
            | Touched::Setting { .. }
            | Touched::SettingHistory
            | Touched::Task { .. }
            | Touched::Other { .. } => Delivery::Draft,
        }
    }
    fn outcome(&self) -> Option<&[u8]> {
        match self.outcome.or(self.summary) {
            Some(outcome) => Some(outcome.bytes()),
            None => None,
        }
    }
    fn whole(&self, words: &Words) -> RunCall {
        let under_way = self.number.is_none();
        let (tool, argument) = row_words(self.tool, &self.touched, words);
        let outcome = match self.summary.or(self.outcome) {
            Some(result) => Some(whole_result(self.tool, result.bytes())),
            None => None,
        };
        let result = match (outcome, self.body.as_deref()) {
            (Some(outcome), Some(body)) => Some(joined(&[outcome, b"\n", body])),
            (Some(text), None) | (None, Some(text)) => Some(text.into()),
            (None, None) => None,
        };
        RunCall { tool, argument, result, failed: self.failed, under_way }
    }
}
/// A run of calls (temper/docs/design/client/pages/README.md, its calls).
#[derive(Debug)]
pub struct Run<'a> {
    calls: List<Call<'a>>,
    first: Option<Wall>,
    key: Option<Key>,
    last: Option<Wall>,
}
impl<'a> Run<'a> {
    /// Starts an empty run within the conversation window (temper/docs/design/client/pages/README.md, its calls).
    #[must_use]
    pub fn with_capacity(calls: u32) -> Self {
        Self { calls: List::with_capacity(calls), first: None, key: None, last: None }
    }
    pub fn key(&mut self, key: Key) {
        self.key.get_or_insert(key);
    }
    /// Adds an ended call at its activity time (temper/docs/design/client/pages/README.md, its calls).
    pub fn call(&mut self, call: &'a c::Call, at: Wall, since: Option<Wall>) {
        self.call_with_body(call, at, since, None);
    }
    /// Adds an ended call with an optional input body to display after its expanded result.
    pub fn call_with_body(&mut self, call: &'a c::Call, at: Wall, since: Option<Wall>, body: Option<Box<[u8]>>) {
        self.first.get_or_insert(since.unwrap_or(at));
        self.last = Some(at);
        let tool = call.tool.bytes();
        self.calls
            .push(Call {
                tool,
                touched: calls::touched(tool, call.input.bytes()),
                number: Some(call.number),
                failed: call.failed,
                writing: false,
                outcome: call.outcome.as_ref(),
                summary: None,
                body,
            })
            .expect("window bounds run calls");
    }
    /// Whether this run holds the numbered call (temper/docs/design/client/pages/README.md, its calls).
    #[must_use]
    pub fn has_call(&self, number: u64) -> bool {
        for call in &self.calls {
            if call.number == Some(number) {
                return true;
            }
        }
        false
    }
    /// Adds the summary of a call whose result followed it (temper/docs/design/client/pages/README.md, its calls).
    pub fn result(&mut self, call: u64, summary: &'a c::Text) {
        for row in self.calls.iter_mut().rev() {
            if row.number == Some(call) {
                row.summary = Some(summary);
                return;
            }
        }
    }
    /// Whether no ended call is held (temper/docs/design/client/pages/README.md, its calls).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.calls.is_empty()
    }
    /// The TUI's run line, emptied after reading (temper/docs/design/client/tui/pages/chat.md, 1).
    pub fn line(
        &mut self,
        current: Option<&c::CurrentCall>,
        status: RunStatus,
        whole: bool,
        words: &Words,
    ) -> Option<RunLine> {
        let running = status != RunStatus::Ended;
        let writing = status == RunStatus::Writing;
        let current = if running { current } else { None };
        let live = match current {
            Some(call) => Some(Call::current(call, writing)),
            None => None,
        };
        let mut counts = List::uncapped();
        let name = match (self.calls.as_slice(), live.as_ref()) {
            ([], None) => return None,
            ([], Some(call)) | ([call], None) => {
                let name = alone(call, running, words);
                if running { copy_prefix(&name, 256) } else { cut(&name, 256) }
            }
            (calls, live) => phrases(calls, live, running, words, Some(&mut counts)),
        };
        let (failed, failure) = self.failures();
        let description = if running {
            None
        } else {
            bounded_description(status, None, true, failed, failure, self.duration(words), words)
        };
        let call = match live.as_ref() {
            Some(_) if writing => Some(words.say(Word::WorkWritingIt, &[])),
            Some(call) => {
                let argument = argument(&call.touched, words);
                if argument.is_empty() { None } else { Some(cut(&argument, 160)) }
            }
            None => None,
        };
        let began = match current {
            Some(call) => call.began,
            None => None,
        };
        let mut calls = List::uncapped();
        if whole {
            for call in self.calls.iter().chain(live.as_ref()) {
                calls.push(call.whole(words)).expect("the run's calls fit memory");
            }
        }
        self.clear();
        Some(RunLine {
            name,
            counts: counts.into_boxed(),
            description,
            failed,
            running,
            call,
            began,
            calls: calls.into_boxed(),
        })
    }
    fn failures(&self) -> (u64, Option<&Call<'a>>) {
        let mut failed = 0_u64;
        let mut failure = None;
        for call in &self.calls {
            if call.failed {
                failed = failed.checked_add(1).expect("window call count");
                if failure.is_none() {
                    failure = Some(call);
                }
            }
        }
        (failed, failure)
    }
    fn duration(&self, words: &Words) -> Option<Box<[u8]>> {
        time(self.first?, self.last?, words)
    }
    fn clear(&mut self) {
        self.calls.clear();
        self.first = None;
        self.key = None;
        self.last = None;
    }
    /// Draws its turn and empties; nothing when empty and with nothing under way.
    pub fn flush(
        &mut self,
        b: &mut Builder,
        current: Option<&c::CurrentCall>,
        running: bool,
        words: &Words,
        terminal: bool,
    ) {
        self.flush_status(b, current, RunStatus::running(running), words, terminal);
    }

    /// Draws the run with the phase supplied by the chat's run watch.
    pub fn flush_status(
        &mut self,
        b: &mut Builder,
        current: Option<&c::CurrentCall>,
        status: RunStatus,
        words: &Words,
        terminal: bool,
    ) {
        self.flush_as(b, current, status, words, terminal, false);
    }

    /// Draws a committed Tasks run with a hover name and a failure count in either shell.
    pub fn flush_tasks(&mut self, b: &mut Builder, words: &Words) {
        self.flush_as(b, None, RunStatus::Ended, words, false, true);
    }

    fn flush_as(
        &mut self,
        b: &mut Builder,
        current: Option<&c::CurrentCall>,
        status: RunStatus,
        words: &Words,
        terminal: bool,
        tasks: bool,
    ) {
        let name = match self.calls.as_slice() {
            [] => {
                let Some(call) = current else { return };
                under_way(call, status == RunStatus::Writing, words, true)
            }
            [call] => alone(call, false, words),
            calls => phrases(calls, None, false, words, None),
        };
        let (failed, failure) = self.failures();
        let description = bounded_description(status, current, terminal, failed, failure, self.duration(words), words);
        b.open(Role::Slot);
        b.key(self.key.unwrap_or(Key { owner: look::owner(), kind: 52, a: 0, b: 0 }));
        b.style(look::TURN);
        b.open(Role::Disclosure);
        b.style(look::WORK);
        b.style(look::TURN_TOOL);
        b.style(look::WORK_RUN);
        if status != RunStatus::Ended {
            b.style(look::WORK_RUNNING);
        }
        if failed != 0 {
            b.style(look::WORK_FAILED);
        }
        let name = cut(&name, 256);
        b.name(&name);
        if tasks {
            b.style(look::TASKS_RUN);
            b.hint(&name);
        }
        if let Some(description) = description {
            b.description(&description);
        }
        b.open(Role::Slot);
        b.style(look::WORK);
        b.style(look::WORK_CALLS);
        for call in &self.calls {
            row(b, call.tool, &call.touched, call.outcome(), call.failed, words);
        }
        if let Some(call) = current {
            row(b, call.tool.bytes(), &calls::touched(call.tool.bytes(), call.input.bytes()), None, false, words);
        }
        b.close();
        b.close();
        b.close();
        self.clear();
    }
}
fn bounded_description(
    status: RunStatus,
    current: Option<&c::CurrentCall>,
    terminal: bool,
    failed: u64,
    failure: Option<&Call<'_>>,
    duration: Option<Box<[u8]>>,
    words: &Words,
) -> Option<Box<[u8]>> {
    let description = if terminal && let Some(call) = failure {
        let error = call.outcome().unwrap_or(b"");
        let tail = if call.tool == b"deliver" { delivery_failure_line(error) } else { None };
        let error = tail.as_deref().unwrap_or(error);
        let end = skein_lib::bytes::find(error, b"\n").unwrap_or(error.len());
        let failure = joined(&[
            &crate::words::terminal::say(words, crate::words::terminal::TerminalWord::Failed),
            error.get(..end).expect("failure first line").trim_ascii_end(),
        ]);
        with_duration(failure, duration)
    } else if status != RunStatus::Ended {
        let description = under_way(current?, status == RunStatus::Writing, words, false);
        if words.shell == Shell::Terminal { joined(&[&description, "…".as_bytes()]) } else { description }
    } else if failed == 0 {
        duration?
    } else {
        with_duration(words.say(Word::WorkFailedCount, &[Hole::Number(failed)]), duration)
    };
    Some(cut(&description, 256))
}
fn with_duration(description: Box<[u8]>, duration: Option<Box<[u8]>>) -> Box<[u8]> {
    match duration {
        Some(duration) => joined(&[&description, " · ".as_bytes(), &duration]),
        None => description,
    }
}
fn phrases(
    calls: &[Call<'_>],
    live: Option<&Call<'_>>,
    running: bool,
    words: &Words,
    mut counts: Option<&mut List<RunCount>>,
) -> Box<[u8]> {
    let mut parts = List::uncapped();
    let mut length = 0_usize;
    for (at, call) in calls.iter().chain(live).enumerate() {
        let tool = call.tool;
        let mut earlier = false;
        for previous in calls.get(..at).expect("earlier calls") {
            if same_group(previous, call, running) {
                earlier = true;
                break;
            }
        }
        if earlier || see_more_beside_another(call, calls, live) {
            continue;
        }
        let see = see_words(tool, &call.touched);
        let table = phrase_words(call, running);
        let mut count = 0_u64;
        for (index, other) in calls.iter().chain(live).enumerate() {
            if !same_group(other, call, running) {
                continue;
            }
            let mut repeated = false;
            if let Some(table) = &table {
                for previous in calls.get(..index).expect("earlier calls") {
                    if same_group(previous, call, running)
                        && same_argument(table.count, &previous.touched, &other.touched)
                    {
                        repeated = true;
                        break;
                    }
                }
            }
            if let Some(see) = &see {
                for previous in calls.get(..index).expect("earlier calls") {
                    if same_group(previous, call, running) && see_same_argument(see, &previous.touched, &other.touched)
                    {
                        repeated = true;
                        break;
                    }
                }
            }
            if !repeated {
                count = count.checked_add(1).expect("window calls");
            }
        }
        let part = match &see {
            Some(see) => see_counted(see, count, running),
            None => counted(tool, table.as_ref(), count, running, words),
        };
        let part = capitalized(part, parts.is_empty() && (table.is_some() || see.is_some()));
        let extra = if parts.is_empty() { 0 } else { 2 };
        let next =
            length.checked_add(extra).expect("bounded separators").checked_add(part.len()).expect("bounded phrase");
        let bound = if running { 256 } else { 253 };
        if next > bound {
            if !running {
                parts.push(skein_lib::bytes::copy_of("…".as_bytes())).expect("omission replaces next phrase");
                length = length.checked_add(3).expect("bounded ellipsis");
            }
            break;
        }
        if let Some(counts) = counts.as_deref_mut() {
            let numbered = match (&table, &see) {
                (Some(table), _) => table.numbered,
                (None, Some(see)) => see.noun.is_some(),
                (None, None) => false,
            };
            if count > 1 || numbered {
                let known = table.is_some() || see.is_some();
                let offset = length.checked_add(extra).expect("bounded separator");
                counts
                    .push(count_span(&part, offset, if known { 0 } else { tool.len() }, count))
                    .expect("one count per phrase");
            }
        }
        let part = if parts.is_empty() { part } else { joined(&[b", ", &part]) };
        length = next;
        parts.push(part).expect("one phrase per tool");
    }
    let mut out = Writer::new(length);
    for part in &parts {
        out.put(part).expect("measured phrase");
    }
    out.finish()
}
fn count_span(part: &[u8], offset: usize, tool_len: usize, count: u64) -> RunCount {
    // Only the number hole contributes digits to these phrases; skip an unknown tool's name.
    let digits = Decimal::of(count);
    let from = skein_lib::bytes::find_from(part, digits.as_bytes(), tool_len).expect("count in numbered phrase");
    let from = offset.checked_add(from).expect("bounded phrase offset");
    let to = from.checked_add(digits.as_bytes().len()).expect("bounded count");
    RunCount { from: u32::try_from(from).expect("name bound"), to: u32::try_from(to).expect("name bound") }
}
fn same_group(first: &Call<'_>, other: &Call<'_>, running: bool) -> bool {
    if first.tool == b"see" && other.tool == b"see" {
        return match (see_words(b"see", &first.touched), see_words(b"see", &other.touched)) {
            (Some(first), Some(other)) => first.group == other.group,
            (None, None) => true,
            (Some(_), None) | (None, Some(_)) => false,
        };
    }
    if first.tool == b"deliver" && other.tool == b"deliver" {
        return first.delivery() == other.delivery();
    }
    first.tool == other.tool && (running || first.tool != b"propose_settings" || first.failed == other.failed)
}
#[derive(Clone, Copy)]
enum Count {
    Calls,
    Arguments,
    Docs,
}
struct ToolWords {
    count: Count,
    done: Forms,
    live: Forms,
    numbered: bool,
    alone: Word,
    present: Word,
    argument: SingleArgument,
}
enum SingleArgument {
    None,
    Name,
    Task,
}
struct Forms {
    one: Word,
    many: Word,
}
fn forms(one: Word, many: Word) -> Forms {
    Forms { one, many }
}
fn tool_words(tool: &[u8], touched: &Touched) -> Option<ToolWords> {
    use Word::{
        WorkChecked, WorkCheckedSettings, WorkCheckedSettingsCount, WorkChecking, WorkCheckingSettings,
        WorkCheckingSettingsCount, WorkEditedArgument, WorkEditedFile, WorkEditedFiles, WorkEditing, WorkEditingFile,
        WorkEditingFiles, WorkListedArgument, WorkListedFolder, WorkListedFolders, WorkListing, WorkListingFolder,
        WorkListingFolders, WorkProposedChange, WorkProposedChangeCount, WorkProposingChange, WorkProposingChangeCount,
        WorkRanArgument, WorkRanCommand, WorkRanCommands, WorkReadArgument, WorkReadFile, WorkReadFiles, WorkReading,
        WorkReadingFile, WorkReadingFiles, WorkRemovedArgument, WorkRemovedFile, WorkRemovedFiles, WorkRemoving,
        WorkRemovingFile, WorkRemovingFiles, WorkRunning, WorkRunningCommand, WorkRunningCommands,
        WorkSearchedArgument, WorkSearchedFiles, WorkSearchedFilesCount, WorkSearchingFiles, WorkSearchingTheFiles,
        WorkSearchingTheFilesCount, WorkWriting, WorkWritingFile, WorkWritingFiles, WorkWroteArgument, WorkWroteFile,
        WorkWroteFiles,
    };
    let (count, done, live, numbered, alone, present) = match tool {
        b"read" | b"Read" => (
            Count::Arguments,
            forms(WorkReadFile, WorkReadFiles),
            forms(WorkReadingFile, WorkReadingFiles),
            true,
            WorkReadArgument,
            WorkReading,
        ),
        b"list" | b"Glob" => (
            Count::Arguments,
            forms(WorkListedFolder, WorkListedFolders),
            forms(WorkListingFolder, WorkListingFolders),
            true,
            WorkListedArgument,
            WorkListing,
        ),
        b"write" | b"Write" => (
            Count::Arguments,
            forms(WorkWroteFile, WorkWroteFiles),
            forms(WorkWritingFile, WorkWritingFiles),
            true,
            WorkWroteArgument,
            WorkWriting,
        ),
        b"edit" | b"Edit" => (
            Count::Arguments,
            forms(WorkEditedFile, WorkEditedFiles),
            forms(WorkEditingFile, WorkEditingFiles),
            true,
            WorkEditedArgument,
            WorkEditing,
        ),
        b"remove" => (
            Count::Arguments,
            forms(WorkRemovedFile, WorkRemovedFiles),
            forms(WorkRemovingFile, WorkRemovingFiles),
            true,
            WorkRemovedArgument,
            WorkRemoving,
        ),
        b"search" | b"Grep" => (
            Count::Calls,
            forms(WorkSearchedFiles, WorkSearchedFilesCount),
            forms(WorkSearchingTheFiles, WorkSearchingTheFilesCount),
            false,
            WorkSearchedArgument,
            WorkSearchingFiles,
        ),
        b"shell" | b"Bash" => (
            Count::Calls,
            forms(WorkRanCommand, WorkRanCommands),
            forms(WorkRunningCommand, WorkRunningCommands),
            true,
            WorkRanArgument,
            WorkRunning,
        ),
        b"read_docs" => return Some(doc_words(touched)),
        b"propose_settings" => (
            Count::Calls,
            forms(WorkProposedChange, WorkProposedChangeCount),
            forms(WorkProposingChange, WorkProposingChangeCount),
            false,
            WorkProposedChange,
            WorkProposingChange,
        ),
        b"settings" => (
            Count::Calls,
            forms(WorkCheckedSettings, WorkCheckedSettingsCount),
            forms(WorkCheckingSettings, WorkCheckingSettingsCount),
            false,
            WorkChecked,
            WorkChecking,
        ),
        _ => return stock_tool_words(tool),
    };
    let argument = if tool == b"propose_settings" { SingleArgument::None } else { SingleArgument::Name };
    Some(ToolWords { count, done, live, numbered, alone, present, argument })
}
fn plain(done: Forms, live: Forms) -> ToolWords {
    ToolWords {
        count: Count::Calls,
        numbered: false,
        alone: done.one,
        present: live.one,
        argument: SingleArgument::None,
        done,
        live,
    }
}
// The second table in temper/docs/design/client/pages/chat/conversation.md, 1.
#[expect(clippy::too_many_lines, reason = "the stock tools' forms are one declaration table")]
fn stock_tool_words(tool: &[u8]) -> Option<ToolWords> {
    use Word as W;
    let (one, many, live_one, live_many) = match tool {
        b"finish" => (W::WorkFinished, W::WorkFinishedCount, W::WorkFinishing, W::WorkFinishingCount),
        b"wait" => (W::WorkWaited, W::WorkWaitedCount, W::WorkWaiting, W::WorkWaitingCount),
        b"save" => (W::WorkSavedTheWork, W::WorkSavedTheWorkCount, W::WorkSavingTheWork, W::WorkSavingTheWorkCount),
        b"job" => {
            (W::WorkCheckedACommand, W::WorkCheckedACommandCount, W::WorkCheckingACommand, W::WorkCheckingACommandCount)
        }
        b"sub_agent" => (W::WorkAskedASubAgent, W::WorkAskedSubAgents, W::WorkAskingASubAgent, W::WorkAskingSubAgents),
        b"read_task" => {
            return Some(ToolWords {
                count: Count::Arguments,
                done: forms(W::WorkReadOneTask, W::WorkReadTasks),
                live: forms(W::WorkReadingOneTask, W::WorkReadingTasks),
                numbered: false,
                alone: W::WorkReadTask,
                present: W::WorkReadingTask,
                argument: SingleArgument::Task,
            });
        }
        b"read_forge" => (
            W::WorkReadTheRepository,
            W::WorkReadTheRepositoryCount,
            W::WorkReadingTheRepository,
            W::WorkReadingTheRepositoryCount,
        ),
        b"read_issues" => (W::WorkReadIssues, W::WorkReadIssuesCount, W::WorkReadingIssues, W::WorkReadingIssuesCount),
        b"read_ci" => (W::WorkCheckedCi, W::WorkCheckedCiCount, W::WorkCheckingCi, W::WorkCheckingCiCount),
        b"read_ways" => {
            (W::WorkReadTheWays, W::WorkReadTheWaysCount, W::WorkReadingTheWays, W::WorkReadingTheWaysCount)
        }
        b"read_models" => {
            (W::WorkReadTheModels, W::WorkReadTheModelsCount, W::WorkReadingTheModels, W::WorkReadingTheModelsCount)
        }
        b"message" => (W::WorkSentAMessage, W::WorkSentMessages, W::WorkSendingAMessage, W::WorkSendingMessages),
        b"introduce" => {
            let mut table = plain(
                forms(W::WorkIntroducedTasks, W::WorkIntroducedTasksCount),
                forms(W::WorkIntroducingTwoTasks, W::WorkIntroducingTwoTasksCount),
            );
            table.alone = W::WorkIntroducedTwoTasks;
            return Some(table);
        }
        b"mark_read" => {
            (W::WorkMarkedWordsRead, W::WorkMarkedWordsReadCount, W::WorkMarkingWordsRead, W::WorkMarkingWordsReadCount)
        }
        b"delegate" => (W::WorkDelegated, W::WorkDelegatedCount, W::WorkDelegating, W::WorkDelegatingCount),
        b"start" => (W::WorkStartedWork, W::WorkStartedWorkCount, W::WorkStartingWork, W::WorkStartingWorkCount),
        b"goal" => (W::WorkStartedAGoal, W::WorkStartedGoals, W::WorkStartingAGoal, W::WorkStartingGoals),
        b"change" => (W::WorkStartedAChange, W::WorkStartedChanges, W::WorkStartingAChange, W::WorkStartingChanges),
        b"finding" => {
            (W::WorkKeptFindings, W::WorkKeptFindingsCount, W::WorkKeepingFindings, W::WorkKeepingFindingsCount)
        }
        b"red" => (W::WorkKeptTheReds, W::WorkKeptTheRedsCount, W::WorkKeepingTheReds, W::WorkKeepingTheRedsCount),
        b"follow" => (W::WorkKeptFollows, W::WorkKeptFollowsCount, W::WorkKeepingFollows, W::WorkKeepingFollowsCount),
        b"decided" => {
            (W::WorkAskedWhoDecides, W::WorkAskedWhoDecidesCount, W::WorkAskingWhoDecides, W::WorkAskingWhoDecidesCount)
        }
        b"amend" => (W::WorkAmendedATask, W::WorkAmendedTasks, W::WorkAmendingATask, W::WorkAmendingTasks),
        b"cancel" => (W::WorkCancelledATask, W::WorkCancelledTasks, W::WorkCancellingATask, W::WorkCancellingTasks),
        b"release" => (W::WorkReleasedATask, W::WorkReleasedTasks, W::WorkReleasingATask, W::WorkReleasingTasks),
        b"measure" => (W::WorkAskedForACheck, W::WorkAskedForChecks, W::WorkAskingForACheck, W::WorkAskingForChecks),
        b"decide" => {
            (W::WorkDecidedAProposal, W::WorkDecidedProposals, W::WorkDecidingAProposal, W::WorkDecidingProposals)
        }
        b"decide_escalation" => (
            W::WorkDecidedAnEscalation,
            W::WorkDecidedEscalations,
            W::WorkDecidingAnEscalation,
            W::WorkDecidingEscalations,
        ),
        b"propose" => (W::WorkMadeAProposal, W::WorkMadeProposals, W::WorkMakingAProposal, W::WorkMakingProposals),
        b"withdraw" => (
            W::WorkWithdrewAProposal,
            W::WorkWithdrewProposals,
            W::WorkWithdrawingAProposal,
            W::WorkWithdrawingProposals,
        ),
        b"subscribe" => (W::WorkSubscribed, W::WorkSubscribedCount, W::WorkSubscribing, W::WorkSubscribingCount),
        b"unsubscribe" => {
            (W::WorkUnsubscribed, W::WorkUnsubscribedCount, W::WorkUnsubscribing, W::WorkUnsubscribingCount)
        }
        b"subscribe_forge" => (
            W::WorkSubscribedToTheRepository,
            W::WorkSubscribedToTheRepositoryCount,
            W::WorkSubscribingToTheRepository,
            W::WorkSubscribingToTheRepositoryCount,
        ),
        b"note" => (W::WorkWroteANote, W::WorkWroteNotes, W::WorkWritingANote, W::WorkWritingNotes),
        b"recall" => (W::WorkRecalledANote, W::WorkRecalledNotes, W::WorkRecallingANote, W::WorkRecallingNotes),
        b"document" => (
            W::WorkWroteTheDocument,
            W::WorkWroteTheDocumentCount,
            W::WorkWritingTheDocument,
            W::WorkWritingTheDocumentCount,
        ),
        b"remember" => (W::WorkRemembered, W::WorkRememberedCount, W::WorkRemembering, W::WorkRememberingCount),
        b"effect_forge" => (
            W::WorkWroteToTheRepository,
            W::WorkWroteToTheRepositoryCount,
            W::WorkWritingToTheRepository,
            W::WorkWritingToTheRepositoryCount,
        ),
        _ => return None,
    };
    Some(plain(forms(one, many), forms(live_one, live_many)))
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Delivery {
    Draft,
    Offer,
    Writing,
}
fn deliver_words(delivery: Delivery) -> ToolWords {
    let (done, live) = match delivery {
        Delivery::Draft => (
            forms(Word::WorkDeliveredDraft, Word::WorkDeliveredDraftCount),
            forms(Word::WorkDeliveringDraft, Word::WorkDeliveringDraftCount),
        ),
        Delivery::Offer => {
            (forms(Word::WorkMadeOffer, Word::WorkMadeOffers), forms(Word::WorkMakingOffer, Word::WorkMakingOffers))
        }
        Delivery::Writing => (
            forms(Word::WorkDeliveredDraft, Word::WorkDeliveredDraftCount),
            forms(Word::WorkDelivering, Word::WorkDelivering),
        ),
    };
    plain(done, live)
}
fn doc_words(touched: &Touched) -> ToolWords {
    let (alone, present) = match touched {
        Touched::Search { .. } => (Word::WorkSearched, Word::WorkSearching),
        Touched::Doc { .. }
        | Touched::Inventory
        | Touched::Setting { .. }
        | Touched::SettingHistory
        | Touched::Deliver { .. }
        | Touched::Task { .. }
        | Touched::Other { .. } => (Word::WorkReadPage, Word::WorkReading),
    };
    ToolWords {
        count: Count::Docs,
        done: forms(Word::WorkReadDoc, Word::WorkReadDocs),
        live: forms(Word::WorkReadingDoc, Word::WorkReadingDocs),
        numbered: true,
        alone,
        present,
        argument: SingleArgument::Name,
    }
}
#[derive(PartialEq, Eq)]
enum Distinct<'a> {
    Name { bytes: &'a [u8] },
    Task { number: u64 },
}
fn same_argument(count: Count, previous: &Touched, other: &Touched) -> bool {
    match (distinct_argument(count, previous), distinct_argument(count, other)) {
        (Some(previous), Some(other)) => previous == other,
        (Some(_) | None, None) | (None, Some(_)) => false,
    }
}
fn distinct_argument(count: Count, touched: &Touched) -> Option<Distinct<'_>> {
    match count {
        Count::Calls => None,
        Count::Arguments => match touched {
            Touched::Other { argument } => Some(Distinct::Name { bytes: argument.as_deref()? }),
            Touched::Task { number, .. } => Some(Distinct::Task { number: (*number)? }),
            Touched::Doc { .. }
            | Touched::Search { .. }
            | Touched::Inventory
            | Touched::Setting { .. }
            | Touched::SettingHistory
            | Touched::Deliver { .. } => None,
        },
        Count::Docs => match touched {
            Touched::Doc { topic, .. } => Some(Distinct::Name { bytes: topic }),
            Touched::Search { .. }
            | Touched::Inventory
            | Touched::Setting { .. }
            | Touched::SettingHistory
            | Touched::Deliver { .. }
            | Touched::Task { .. }
            | Touched::Other { .. } => None,
        },
    }
}
fn counted(tool: &[u8], table: Option<&ToolWords>, count: u64, running: bool, words: &Words) -> Box<[u8]> {
    match table {
        Some(table) => {
            let forms = if running { &table.live } else { &table.done };
            let word = if count == 1 { forms.one } else { forms.many };
            if count == 1 && !table.numbered { words.say(word, &[]) } else { words.say(word, &[Hole::Number(count)]) }
        }
        None if count == 1 => skein_lib::bytes::copy_of(tool),
        None => words.say(Word::WorkRepeated, &[crate::cards::name(&cut(tool, 256)), Hole::Number(count)]),
    }
}
fn phrase_words(call: &Call<'_>, running: bool) -> Option<ToolWords> {
    if call.tool == b"deliver" {
        return Some(deliver_words(call.delivery()));
    }
    let mut table = tool_words(call.tool, &call.touched)?;
    if !running && call.tool == b"propose_settings" && call.failed {
        table.done = forms(Word::WorkProposalFailed, Word::WorkProposalFailedCount);
        table.alone = Word::WorkProposalFailed;
    }
    Some(table)
}
fn alone(call: &Call<'_>, running: bool, words: &Words) -> Box<[u8]> {
    if let Some(see) = see_words(call.tool, &call.touched) {
        return capitalized(see_alone(&see, running), true);
    }
    let Some(table) = phrase_words(call, running) else {
        return skein_lib::bytes::copy_of(call.tool);
    };
    let phrase = match single_phrase(call, &table, running, words) {
        Some(phrase) => phrase,
        None => counted(call.tool, Some(&table), 1, running, words),
    };
    capitalized(phrase, true)
}
fn single_phrase(call: &Call<'_>, table: &ToolWords, running: bool, words: &Words) -> Option<Box<[u8]>> {
    let word = if running { table.present } else { table.alone };
    match table.argument {
        SingleArgument::None => Some(words.say(word, &[])),
        SingleArgument::Task => match &call.touched {
            Touched::Task { number: Some(number), .. } => Some(words.say(word, &[Hole::Number(*number)])),
            Touched::Task { number: None, .. }
            | Touched::Doc { .. }
            | Touched::Search { .. }
            | Touched::Inventory
            | Touched::Setting { .. }
            | Touched::SettingHistory
            | Touched::Deliver { .. }
            | Touched::Other { .. } => Some(counted(call.tool, Some(table), 1, running, words)),
        },
        SingleArgument::Name => {
            let argument = match &call.touched {
                Touched::Doc { topic, .. } if !running => topic.clone(),
                Touched::Doc { .. }
                | Touched::Search { .. }
                | Touched::Inventory
                | Touched::Setting { .. }
                | Touched::SettingHistory
                | Touched::Deliver { .. }
                | Touched::Task { .. }
                | Touched::Other { .. } => argument(&call.touched, words),
            };
            if argument.is_empty() { None } else { Some(words.say(word, &[Hole::Name(argument)])) }
        }
    }
}
/// The conversation's lower-case present form (client/pages/chat/conversation.md, 2).
#[must_use]
pub fn present(call: &c::CurrentCall, words: &Words) -> Box<[u8]> {
    under_way(call, false, words, false)
}
fn under_way(call: &c::CurrentCall, writing: bool, words: &Words, capitalize: bool) -> Box<[u8]> {
    let call = Call::current(call, writing);
    if let Some(see) = see_words(call.tool, &call.touched) {
        return capitalized(see_alone(&see, true), capitalize);
    }
    if let Some(table) = phrase_words(&call, true)
        && let Some(phrase) = single_phrase(&call, &table, true, words)
    {
        return capitalized(phrase, capitalize);
    }
    skein_lib::bytes::copy_of(call.tool)
}
fn time(first: Wall, last: Wall, words: &Words) -> Option<Box<[u8]>> {
    let seconds = last.as_nanos().checked_sub(first.as_nanos())?.checked_div(1_000_000_000)?;
    if seconds == 0 {
        return None;
    }
    Some(words.say(
        if seconds < 60 { Word::WorkSeconds } else { Word::WorkMinutes },
        &[Hole::Number(if seconds < 60 { seconds } else { seconds.checked_div(60)? })],
    ))
}
fn argument(touched: &Touched, words: &Words) -> Box<[u8]> {
    match touched {
        Touched::Doc { topic, from } => match from {
            Some(from) => words.say(Word::WorkFromLine, &[crate::cards::name(topic), Hole::Number(*from)]),
            None => topic.clone(),
        },
        Touched::Search { words } => words.clone(),
        Touched::Inventory => words.say(Word::WorkInventory, &[]),
        Touched::SettingHistory => words.say(Word::WorkHistory, &[]),
        Touched::Setting { kind, number } => match number {
            Some(number) => words.say(Word::WorkNumber, &[crate::cards::name(kind), Hole::Number(*number)]),
            None => kind.clone(),
        },
        Touched::Deliver { title: argument, .. } | Touched::Task { argument, .. } | Touched::Other { argument } => {
            argument.clone().unwrap_or_default()
        }
    }
}
fn trim_result(bytes: &[u8]) -> &[u8] {
    let mut end = bytes.len();
    for byte in bytes.iter().rev() {
        if *byte != b'\n' {
            break;
        }
        end = end.saturating_sub(1);
    }
    bytes.get(..end).expect("result without trailing newlines")
}
fn whole_result<'a>(tool: &[u8], bytes: &'a [u8]) -> &'a [u8] {
    let bytes = trim_result(bytes);
    if tool == b"see" {
        let mut start = bytes.len();
        for byte in bytes.iter().rev() {
            if *byte == b'\n' {
                break;
            }
            start = start.saturating_sub(1);
        }
        if bytes.get(start..).expect("result's last line").starts_with(b"see: ") {
            return trim_result(bytes.get(..start.saturating_sub(1)).expect("result before the see footer"));
        }
    }
    bytes
}
fn row_words(tool: &[u8], touched: &Touched, words: &Words) -> (Box<[u8]>, Box<[u8]>) {
    let tool = cut(tool, 160);
    let argument = argument(touched, words);
    let argument = cut(&argument, 160_usize.saturating_sub(tool.len()).saturating_sub(1));
    (tool, argument)
}
/// The first line of smith's quoted delivery diagnostic, if the answer has that form.
#[must_use]
pub fn delivery_failure_line(outcome: &[u8]) -> Option<Box<[u8]>> {
    use skein_lib::bytes::{decimal, find, hex_value};

    let fields = outcome.strip_prefix(b"delivery-failed directory=")?;
    let mut fields = calls::first_line(fields);
    for (separator, numeric) in [(b" reason=".as_slice(), true), (b" cut=", false), (b" tail=\"", true)] {
        let at = find(fields, separator)?;
        let field = fields.get(..at)?;
        if numeric {
            decimal(field)?;
        } else {
            if field.is_empty() {
                return None;
            }
            for byte in field {
                if !byte.is_ascii_lowercase() && *byte != b'-' {
                    return None;
                }
            }
        }
        fields = fields.get(at..)?.strip_prefix(separator)?;
    }
    let encoded = fields.strip_suffix(b"\"")?;
    let mut line = List::with_capacity(u32::try_from(encoded.len()).ok()?);
    let mut rest = encoded;
    for _ in encoded {
        let Some((&byte, after)) = rest.split_first() else { break };
        rest = after;
        let byte = match byte {
            b'\\' => {
                let [b'x', high, low, after @ ..] = rest else { return None };
                rest = after;
                (hex_value(*high)? << 4_u8) | hex_value(*low)?
            }
            b'"' => return None,
            0x20..=0x7e => byte,
            _ => return None,
        };
        if byte == b'\n' || byte == b'\r' {
            break;
        }
        line.push(byte).ok()?;
    }
    Some(line.into_boxed())
}

fn row(b: &mut Builder, tool: &[u8], touched: &Touched, outcome: Option<&[u8]>, failed: bool, words: &Words) {
    let failed_deliver = failed && tool == b"deliver";
    let (tool, argument) = row_words(tool, touched, words);
    let used = tool
        .len()
        .checked_add(argument.len())
        .expect("bounded row")
        .checked_add(usize::from(!argument.is_empty()))
        .expect("row separator");
    let outcome = if failed { Some(outcome.unwrap_or(b"")) } else { outcome };
    let outcome = match outcome {
        Some(outcome) if used < 158 => {
            let tail = if failed_deliver { delivery_failure_line(outcome) } else { None };
            let line = match tail.as_deref() {
                Some(line) => line,
                None => calls::first_line(outcome),
            };
            let line = if failed {
                words.say(Word::WorkFailedOut, &[crate::cards::name(&cut(line, 160))])
            } else {
                skein_lib::bytes::copy_of(line)
            };
            Some(cut(&line, 160_usize.saturating_sub(used).saturating_sub(2)))
        }
        Some(_) | None => None,
    };
    let name = if argument.is_empty() { tool.clone() } else { joined(&[&tool, b" ", &argument]) };
    let name = match &outcome {
        Some(outcome) => joined(&[&name, b": ", outcome]),
        None => name,
    };
    b.open(Role::Paragraph);
    b.name(&name);
    if failed {
        b.style(look::WORK_FAILED);
    }
    b.text(TextRun::Code, &tool);
    if !argument.is_empty() {
        let argument = if words.shell == Shell::Terminal { joined(&[b" ", &argument]) } else { argument };
        b.text(TextRun::Plain, &argument);
    }
    if let Some(outcome) = outcome {
        let outcome = if words.shell == Shell::Terminal { joined(&[b": ", &outcome]) } else { outcome };
        b.open(Role::Text);
        b.style(look::WORK_OUT);
        b.run(TextRun::Plain, &outcome);
        b.close();
    }
    b.close();
}
fn capitalized(mut bytes: Box<[u8]>, capitalize: bool) -> Box<[u8]> {
    if capitalize && let Some(first) = bytes.first_mut() {
        first.make_ascii_uppercase();
    }
    bytes
}
fn cut(bytes: &[u8], most: usize) -> Box<[u8]> {
    if bytes.len() <= most {
        return skein_lib::bytes::copy_of(bytes);
    }
    if most < 3 {
        return Box::default();
    }
    joined(&[prefix(bytes, most.saturating_sub(3)), "…".as_bytes()])
}
fn copy_prefix(bytes: &[u8], most: usize) -> Box<[u8]> {
    skein_lib::bytes::copy_of(prefix(bytes, most))
}
fn prefix(bytes: &[u8], most: usize) -> &[u8] {
    let mut end = most.min(bytes.len());
    for _continuation in 0_u8..3 {
        match bytes.get(end) {
            Some(byte) if byte & 0xc0 == 0x80 => end = end.saturating_sub(1),
            Some(_) | None => break,
        }
    }
    bytes.get(..end).expect("UTF-8 prefix")
}
fn joined(parts: &[&[u8]]) -> Box<[u8]> {
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len()).expect("bounded text join");
    }
    let mut out = Writer::new(length);
    for part in parts {
        out.put(part).expect("measured text join");
    }
    out.finish()
}

// The phrase book's declarations live in words.rs. These literal phrases keep its
// fixed capacities while sharing the run's words (client/pages/README.md, its calls).
#[derive(Clone, Copy)]
enum SeeCount {
    Calls,
    Distinct,
    Docs,
}
struct SeeWords<'a> {
    group: &'a [u8],
    count: SeeCount,
    noun: Option<&'static [u8]>,
    done: &'static [u8],
    present: &'static [u8],
    argument: &'a [u8],
}
fn address(touched: &Touched) -> Option<&[u8]> {
    match touched {
        Touched::Other { argument } => argument.as_deref(),
        Touched::Doc { .. }
        | Touched::Search { .. }
        | Touched::Inventory
        | Touched::Setting { .. }
        | Touched::SettingHistory
        | Touched::Deliver { .. }
        | Touched::Task { .. } => None,
    }
}
fn first_word(words: &[u8]) -> (&[u8], &[u8]) {
    let words = words.trim_ascii();
    for (at, byte) in words.iter().enumerate() {
        if byte.is_ascii_whitespace() {
            return (words.get(..at).expect("word prefix"), words.get(at..).expect("word suffix").trim_ascii_start());
        }
    }
    (words, b"")
}
fn see_words<'a>(tool: &[u8], touched: &'a Touched) -> Option<SeeWords<'a>> {
    if tool != b"see" {
        return None;
    }
    let (group, rest) = first_word(address(touched)?);
    let (done, present): (&[u8], &[u8]) = match group {
        b"changes" => (b"listed changes", b"listing changes"),
        b"tasks" => (b"listed tasks", b"listing tasks"),
        b"goals" => (b"listed goals", b"listing goals"),
        b"inbox" => (b"checked the inbox", b"checking the inbox"),
        b"me" => (b"checked your role", b"checking your role"),
        b"project" => (b"read the project", b"reading the project"),
        b"settings" => (b"checked settings", b"checking settings"),
        b"ways" => (b"read the ways", b"reading the ways"),
        b"revisions" | b"revision" => (b"read the history", b"reading the history"),
        b"more" => (b"read on", b"reading on"),
        b"change" | b"task" | b"proposal" | b"help" | b"file" => (b"read ", b"reading "),
        _ => return None,
    };
    let mut see = SeeWords { group, count: SeeCount::Calls, noun: None, done, present, argument: b"" };
    match group {
        b"change" | b"task" => {
            let (number, _) = first_word(rest);
            if number.is_empty() {
                return None;
            }
            for byte in number {
                if !byte.is_ascii_digit() {
                    return None;
                }
            }
            // Numbers compare without their leading zeros.
            let mut start = 0;
            for (at, byte) in number.iter().enumerate() {
                start = at;
                if *byte != b'0' {
                    break;
                }
            }
            see.argument = number.get(start..).expect("number suffix");
            see.count = SeeCount::Distinct;
            see.noun = Some(if group == b"change" { b"change" } else { b"task" });
        }
        b"proposal" => {
            see.argument = first_word(rest).0;
            if see.argument.is_empty() {
                return None;
            }
            see.count = SeeCount::Distinct;
            see.noun = Some(b"proposal");
        }
        b"file" => {
            let (_, path) = first_word(rest);
            see.argument = first_word(path).0;
            if see.argument.is_empty() {
                return None;
            }
            see.count = SeeCount::Distinct;
            see.noun = Some(b"file");
        }
        b"help" => {
            see.count = SeeCount::Docs;
            see.noun = Some(b"doc");
            let (page, rest) = first_word(rest);
            if page == b"search" && !rest.is_empty() {
                see.done = b"searched the docs for ";
                see.present = b"searching the docs for ";
                see.argument = rest;
            } else if page.is_empty() {
                see.done = b"read the docs";
                see.present = b"reading the docs";
            } else {
                see.done = b"read the page ";
                see.argument = page;
            }
        }
        b"changes" | b"tasks" | b"goals" | b"inbox" | b"me" | b"project" | b"settings" | b"ways" | b"revisions"
        | b"revision" | b"more" => {}
        _ => return None,
    }
    Some(see)
}
fn see_same_argument(see: &SeeWords<'_>, previous: &Touched, other: &Touched) -> bool {
    match see.count {
        SeeCount::Calls => return false,
        SeeCount::Distinct | SeeCount::Docs => {}
    }
    match (see_words(b"see", previous), see_words(b"see", other)) {
        (Some(previous), Some(other)) => {
            let distinct = match see.count {
                SeeCount::Calls => false,
                SeeCount::Distinct => true,
                SeeCount::Docs => other.done == b"read the page ",
            };
            distinct && previous.done == other.done && previous.argument == other.argument
        }
        (Some(_) | None, None) | (None, Some(_)) => false,
    }
}
fn see_counted(see: &SeeWords<'_>, count: u64, running: bool) -> Box<[u8]> {
    let number = Decimal::of(count);
    let verb: &[u8] = if running { b"reading " } else { b"read " };
    let phrase = if running { see.present } else { see.done };
    match see.noun {
        Some(noun) => joined(&[verb, number.as_bytes(), b" ", noun, if count == 1 { b"" } else { b"s" }]),
        None if count == 1 => phrase.into(),
        None => joined(&[phrase, b" ", number.as_bytes(), "×".as_bytes()]),
    }
}
fn see_alone(see: &SeeWords<'_>, present: bool) -> Box<[u8]> {
    let prefix = if present { see.present } else { see.done };
    if see.group == b"change" || see.group == b"task" || see.group == b"proposal" {
        joined(&[prefix, see.group, b" ", see.argument])
    } else {
        joined(&[prefix, see.argument])
    }
}
fn see_more_beside_another(call: &Call<'_>, calls: &[Call<'_>], live: Option<&Call<'_>>) -> bool {
    let Some(see) = see_words(call.tool, &call.touched) else { return false };
    if see.group != b"more" {
        return false;
    }
    for other in calls.iter().chain(live) {
        if other.tool == b"see" {
            match see_words(b"see", &other.touched) {
                Some(see) if see.group == b"more" => {}
                Some(_) | None => return true,
            }
        }
    }
    false
}
