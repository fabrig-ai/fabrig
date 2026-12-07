//! Test host vocabulary and the rows its step tests render.
use super::{
    argv,
    call::{Call, Value},
    names,
    render::{self, document},
    rows, runner,
    table::Tool,
};
use jig_client::{Readable, Readout, contract as c};

#[derive(Debug)]
pub(crate) struct Parts;

impl render::Parts for Parts {
    fn task_details_read(&self, project: u32, task: u64) -> Option<Readable> {
        Some(Readable::Family {
            scope: c::Scope::Project(project),
            window: c::Window { rows: 1, after: None },
            record: jig_client::Family { family: 7, version: 1, bytes: Box::new(task.to_le_bytes()) },
        })
    }
    fn diagnostic_prefix(&self) -> &'static [u8] {
        b"ctl"
    }
    fn command_prefix(&self) -> &'static [u8] {
        b"ctl"
    }
    fn print_call(&self, call: &Call, prefix: &[u8], form: render::ShellCall<'_>) -> Box<[u8]> {
        argv::shell_call(&tools(), call, prefix, form)
    }
    fn project_charter_directory(&self) -> &'static [u8] {
        b".project/charters/"
    }
    fn failures_recovery(&self) -> &'static [u8] {
        b"read again"
    }
    fn phrasebook(&self, text: u32) -> skein_ui::phrases::Phrasebook {
        document::phrasebook(text)
    }
    fn role_words(
        &self,
        _text: c::Text,
        _ways: &[Value],
        _may_set: &[Value],
        _may_tighten: &[Value],
        _hears: &[Value],
        _words_limit: u32,
    ) -> Result<(c::Text, Box<[u8]>), runner::acts::Failed> {
        unreachable!("charter preview does not start roles")
    }
    fn prepare_setting(&self, _call: &mut Call, _me: Option<&c::Me>) -> bool {
        true
    }
    fn setting_selector(&self, _call: &Call) -> Option<c::Setting> {
        None
    }
    fn setting_name_kind(&self, _call: &Call) -> Option<names::Kind> {
        None
    }
    fn application_read(&self, _query: runner::application::Query) -> Readable {
        unreachable!("no application setting")
    }
    fn application_answer(
        &self,
        _query: runner::application::Query,
        _page: &Readout,
    ) -> Option<runner::application::Answer> {
        None
    }
    fn setting_name(&self, _setting: c::Setting, _out: &mut render::Text) -> bool {
        false
    }
    fn setting_value(&self, _kind: u32, _bytes: &[u8], _out: &mut skein_json::writer::Encoder) -> bool {
        false
    }
    fn task_next(&self, _task: &c::Task, _out: &mut render::Text) {}
    fn owner_part(&self, _part: &c::Part, _out: &mut render::Text) {}
    fn part(&self, _part: &c::ApplicationPart, _out: &mut render::Text) {}
    fn change_kind(&self, _connector: u16, _kind: u16, _out: &mut render::Text) {}
    fn change(&self, _kind: u16, _part: &c::Part, _words: &c::DocumentText, _out: &mut render::Text) {}
}

const ROWS: usize = 121; // Includes task runs, at index 120.
pub(crate) fn tools() -> [&'static Tool; ROWS] {
    let mut tools = [&rows::HELP; ROWS];
    *tools.get_mut(usize::from(rows::TASK_RUNS_AT)).expect("task runs row") = &rows::TASK_RUNS;
    *tools.get_mut(usize::from(rows::TASK_AT)).expect("task show row") = &rows::TASK;
    *tools.get_mut(usize::from(rows::SETTINGS_AT)).expect("inventory row") = &rows::SETTINGS;
    *tools.get_mut(usize::from(rows::SETTING_AT)).expect("setting row") = &rows::SETTING;
    tools
}
