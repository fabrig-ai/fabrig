//! The selected person task's whole words and ending (temper/docs/design/client/pages/tasks.md, 3.1).
use super::{Request, handle, unwatch};
use crate::pages::{inbox::whole::Whole, tasks::RowClock};
use alloc::boxed::Box;
use jig_client::{Handle, Readable, Readout, contract as c};
use skein_lib::{Duration, Queue, Time, Wall};

const MINUTE: Duration = Duration::from_secs(60);

#[derive(Debug)]
enum ResultRead {
    Unasked,
    Reading(Handle),
    Answered(Option<Box<c::Result>>),
}

#[derive(Debug)]
pub(super) struct Person {
    spec: Option<Whole>,
    spec_revision: c::Revision,
    result: ResultRead,
    report: Option<Whole>,
    clock: RowClock,
    age_due: Option<Time>,
}

impl Person {
    pub(super) fn new(task: &c::Task, now: Time, clock: RowClock) -> Self {
        Self {
            spec: None,
            spec_revision: task.spec_revision,
            result: ResultRead::Unasked,
            report: None,
            clock,
            age_due: next_minute(now),
        }
    }

    pub(super) fn changed(&mut self, task: &c::Task, ended: bool, next: &mut u64, out: &mut Queue<Request>) {
        let number = task.chip.task;
        let words = &task.spec.specification.words;
        if self.spec_revision != task.spec_revision || !words.cut {
            close_whole(&mut self.spec, out);
            self.spec_revision = task.spec_revision;
        }
        if words.cut && self.spec.is_none() {
            self.spec = Some(Whole::start(number, c::TaskTextField::Specification, handle(next), out));
        }
        if ended {
            self.stop_age();
            if embedded_result_with_details(task).is_none()
                && let ResultRead::Unasked = self.result
            {
                let handle = handle(next);
                self.result = ResultRead::Reading(handle);
                out.push(Request::Client(jig_client::Event::Read {
                    handle,
                    read: Readable::Jig(c::Read::Result { task: number }),
                }));
            }
            self.read_report(task, next, out);
        }
    }

    pub(super) fn stop_age(&mut self) {
        self.age_due = None;
    }

    pub(super) const fn next_age(&self) -> Option<Time> {
        self.age_due
    }

    pub(super) fn advance_age(&mut self, now: Time) -> bool {
        if let Some(at) = self.age_due
            && at <= now
        {
            self.age_due = next_minute(now);
            return true;
        }
        false
    }

    pub(super) const fn wall_at(&self, now: Time) -> Wall {
        self.clock.wall_at(now)
    }

    pub(super) fn result<'a>(&'a self, task: &'a c::Task) -> Option<&'a c::Result> {
        embedded_result_with_details(task)
            .or(match &self.result {
                ResultRead::Answered(result) => result.as_deref(),
                ResultRead::Unasked | ResultRead::Reading(_) => None,
            })
            .or(match &task.result {
                Some(c::TaskResult::Document(result)) => Some(result.as_ref()),
                Some(c::TaskResult::Ending(_)) | None => None,
            })
    }

    pub(super) fn answer<'a>(&'a self, task: &'a c::Task) -> Option<&'a c::ResultValue> {
        let owner = match &task.result {
            Some(c::TaskResult::Ending(ending)) => Some(ending.as_ref()),
            Some(c::TaskResult::Document(_)) | None => task.chip.details.details.ending.as_ref(),
        };
        let value = if let Some(result) = self.result(task) {
            match &result.ending {
                c::Ending::Task(ending) => Some(result.value.as_ref().unwrap_or(done(ending)?)),
                c::Ending::Done => {
                    if let Some(value) = &result.value {
                        Some(value)
                    } else {
                        done(owner?)
                    }
                }
                c::Ending::Failed { .. }
                | c::Ending::Cancelled { .. }
                | c::Ending::Withdrawn { .. }
                | c::Ending::Decided { .. }
                | c::Ending::Deleted => None,
            }
        } else {
            done(owner?)
        }?;
        if let c::ResultValue::Failure(_) = value { None } else { Some(value) }
    }

    fn read_report(&mut self, task: &c::Task, next: &mut u64, out: &mut Queue<Request>) {
        if let Some(c::ResultValue::Report(report)) = self.answer(task)
            && report.cut
        {
            if self.report.is_none() {
                self.report = Some(Whole::start(task.chip.task, c::TaskTextField::Result, handle(next), out));
            }
        } else {
            close_whole(&mut self.report, out);
        }
    }

    pub(super) fn words<'a>(&'a self, task: &'a c::Task) -> Option<&'a [u8]> {
        let words = &task.spec.specification.words;
        if words.cut { self.spec.as_ref()?.words() } else { Some(words.bytes()) }
    }

    pub(super) fn whole_report(&self) -> Option<&[u8]> {
        self.report.as_ref()?.words()
    }

    pub(super) fn owns(&self, handle: Handle) -> bool {
        owns(self.spec.as_ref(), handle)
            || owns(self.report.as_ref(), handle)
            || if let ResultRead::Reading(read) = self.result { read == handle } else { false }
    }

    pub(super) fn page(
        &mut self,
        task: &c::Task,
        handle: Handle,
        page: Readout,
        bound: u32,
        next: &mut u64,
        out: &mut Queue<Request>,
    ) {
        for whole in [&mut self.spec, &mut self.report].into_iter().flatten() {
            if whole.handle == handle {
                whole.told(task.chip.task, bound, page, out);
                return;
            }
        }
        if let ResultRead::Reading(read) = self.result
            && handle == read
        {
            let result = if let Readout::Jig(c::ReadResult::Value(c::ReadValue::Result(result))) = page
                && result.task.task == task.chip.task
                && result.task.details.details.project == task.project
            {
                Some(result)
            } else {
                None
            };
            self.result = ResultRead::Answered(result);
            self.read_report(task, next, out);
        }
    }

    pub(super) fn leave(mut self, out: &mut Queue<Request>) {
        close_whole(&mut self.spec, out);
        close_whole(&mut self.report, out);
        self.close_result(out);
    }

    fn close_result(&mut self, out: &mut Queue<Request>) {
        if let ResultRead::Reading(handle) = core::mem::replace(&mut self.result, ResultRead::Unasked) {
            unwatch(handle, out);
        }
    }
}

fn embedded_result_with_details(task: &c::Task) -> Option<&c::Result> {
    if let Some(c::TaskResult::Document(result)) = &task.result
        && result.details.is_some()
    {
        Some(result)
    } else {
        None
    }
}

fn next_minute(now: Time) -> Option<Time> {
    let next = now.saturating_add(MINUTE);
    (next > now).then_some(next)
}

fn done(ending: &c::ChipEnding) -> Option<&c::ResultValue> {
    match ending {
        c::ChipEnding::Done(value) => Some(value),
        c::ChipEnding::Failed(_) | c::ChipEnding::Cancelled { .. } => None,
    }
}

fn owns(whole: Option<&Whole>, handle: Handle) -> bool {
    if let Some(whole) = whole { whole.reading && whole.handle == handle } else { false }
}

fn close_whole(whole: &mut Option<Whole>, out: &mut Queue<Request>) {
    if let Some(whole) = whole.take()
        && whole.reading
    {
        unwatch(whole.handle, out);
    }
}
