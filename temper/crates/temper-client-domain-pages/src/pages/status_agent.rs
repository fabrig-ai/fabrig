//! The Config tab's project setting (temper/docs/design/client/tui/pages/config.md, 4).
use super::{Pages, Request, Root, launchpad::Kept};
use crate::{Address, Limits, forge, owner::Owner};
use alloc::boxed::Box;
use jig_client::{Answered, Client, Handle, Key, Outcome, Readable, Readout, Told, contract as c};
use skein_lib::{List, Map, Queue, Reader, Writer};
use temper_client_protocol_wire::v1::{Record, StatusAgent};

pub(super) const KIND: u32 = 23;

const fn setting(project: u32) -> c::Setting {
    c::Setting::Application { kind: KIND, scope: project, number: 1 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub on: bool,
    pub sending: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Saved { project: u32, on: bool },
    Unchanged,
}

#[derive(Debug)]
struct Write {
    project: u32,
    on: bool,
    retried: bool,
}

/// The write and its answer outlive the launchpad entry that sent it.
#[derive(Debug)]
pub(super) struct Writes {
    pending: Map<Key, Write>,
    pub(super) answers: Queue<Answer>,
}

impl Writes {
    pub(super) fn new() -> Self {
        Self { pending: Map::uncapped(), answers: Queue::uncapped() }
    }
}

/// The setting's last value and its one-shot refresh, owned by Home.
#[derive(Debug)]
pub(super) struct Read {
    handle: Option<Handle>,
    on: Option<bool>,
}

impl Read {
    pub(super) const fn new() -> Self {
        Self { handle: None, on: None }
    }

    pub(super) fn leave(&mut self, out: &mut Queue<Request>) {
        if let Some(handle) = self.handle.take() {
            super::unwatch(handle, out);
        }
        self.on = None;
    }

    pub(super) fn told(&mut self, project: u32, limits: forge::Limits, told: &Told) -> bool {
        let Told::Page { handle, page } = told else { return false };
        if self.handle != Some(*handle) {
            return false;
        }
        self.handle = None;
        if let Some(on) = value(project, page, limits) {
            self.on = Some(on);
        }
        true
    }
}

fn value(project: u32, page: &Readout, limits: forge::Limits) -> Option<bool> {
    let Readout::Jig(c::ReadResult::Value(c::ReadValue::Setting(document))) = page else { return None };
    if document.setting != setting(project) {
        return None;
    }
    match &document.value {
        None => Some(false),
        Some(c::SettingValue::Application(bytes)) => {
            let mut reader = Reader::new(bytes);
            let record = StatusAgent::decode(&forge::wire_limits(&limits)?, &mut reader).ok()?;
            if reader.is_empty() { Some(record.on) } else { None }
        }
        Some(
            c::SettingValue::Policy(_)
            | c::SettingValue::Overlay(_)
            | c::SettingValue::Charter(_)
            | c::SettingValue::Template(_)
            | c::SettingValue::Rules(_)
            | c::SettingValue::Limits(_)
            | c::SettingValue::Provider(_)
            | c::SettingValue::Worker(_)
            | c::SettingValue::Model(_),
        ) => None,
    }
}

fn available(pages: &Pages, client: &Client, project: u32) -> Option<Choice> {
    if !pages.on_launchpad() || pages.address != (Address::Home { project }) {
        return None;
    }
    let mut owner = false;
    for row in &pages.me(client)?.projects {
        if row.project == project {
            owner = row.role == c::HeldRole::Owner;
            break;
        }
    }
    if !owner {
        return None;
    }
    let on = pages.home.as_ref()?.status_agent.on?;
    for (_, write) in &pages.status_agent_writes.pending {
        if write.project == project {
            return Some(Choice { on: write.on, sending: true });
        }
    }
    Some(Choice { on, sending: false })
}

#[must_use]
pub fn choice(root: &dyn Root, project: u32) -> Option<Choice> {
    available(root.pages(), root.client(), project)
}

pub(super) fn refresh(pages: &mut Pages, project: u32, saved: Option<bool>, out: &mut Queue<Request>) {
    if let Some(inbox) = &pages.inbox {
        pages.next = pages.next.max(inbox.next);
    }
    let handle = super::handle(&mut pages.next);
    let read = if pages.address == (Address::Home { project })
        && let Some(home) = &mut pages.home
        && home.launchpad
    {
        Some(&mut home.status_agent)
    } else {
        Kept::status_agent(pages, project)
    };
    let request =
        c::Read::Setting(c::ReadSetting { project: None, setting: setting(project), revision: 0, proposal: None });
    if let Some(read) = read {
        if let Some(on) = saved {
            read.on = Some(on);
        }
        // A refresh supersedes a read that might still carry the previous value.
        if let Some(previous) = read.handle.replace(handle) {
            super::unwatch(previous, out);
        }
    }
    out.push(Request::Client(jig_client::Event::Read { handle, read: Readable::Jig(request) }));
    if let Some(inbox) = &mut pages.inbox {
        inbox.next = pages.next;
    }
}

pub(super) fn set(
    pages: &mut Pages,
    client: &Client,
    limits: &Limits,
    project: u32,
    on: bool,
    against: u32,
    out: &mut Queue<Request>,
) {
    let Some(choice) = available(pages, client, project) else { return };
    if choice.sending || choice.on == on {
        return;
    }
    send(pages, limits.forge, Write { project, on, retried: false }, against, out);
}

fn send(pages: &mut Pages, limits: forge::Limits, write: Write, against: u32, out: &mut Queue<Request>) {
    let Some(bounds) = forge::wire_limits(&limits) else { return };
    let mut writer = Writer::new(usize::try_from(StatusAgent::ENCODED_AT_ZERO).expect("fixed record size"));
    StatusAgent { on: write.on }.write(&bounds, &mut writer).expect("fixed boolean encoding");
    let mut items = List::with_capacity(1);
    items
        .push(c::SettingItem {
            setting: setting(write.project),
            edit: c::SettingEdit::Set(c::SettingSet { value: c::SettingValue::Application(writer.finish()) }),
        })
        .expect("one status agent item");
    let request = c::Ask::ChangeSettings(c::ChangeSettings { against, items, running: c::Running::Stays });
    pages.serial = pages.serial.checked_add(1).expect("page keys fit");
    let key = Key { asker: Owner::Pages.asker(), number: pages.serial };
    pages.status_agent_writes.pending.insert(key, write).expect("session writes grow");
    out.push(Request::Client(jig_client::Event::Send {
        key,
        name: None,
        request: jig_client::Ask::Jig(Box::new(request)),
    }));
}

pub(super) fn told(pages: &mut Pages, limits: &Limits, told: &Told, out: &mut Queue<Request>) -> bool {
    let Told::Answered { key, outcome } = told else { return false };
    let Some(mut write) = pages.status_agent_writes.pending.remove(key) else { return false };
    if let Outcome::Answered(Answered::Jig(c::Answer::Refused { refusal: c::Refusal::Stale(stale), .. })) = outcome
        && !write.retried
    {
        write.retried = true;
        send(pages, limits.forge, write, stale.newest, out);
        return true;
    }
    let (answer, saved) =
        if let Outcome::Answered(Answered::Jig(c::Answer::Done(c::Outcome::SettingsChanged(_)))) = outcome {
            (Answer::Saved { project: write.project, on: write.on }, Some(write.on))
        } else {
            (Answer::Unchanged, None)
        };
    pages.status_agent_writes.answers.push(answer);
    refresh(pages, write.project, saved, out);
    true
}
