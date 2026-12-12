//! The Config tab's confinement switch (temper/docs/design/client/tui/pages/config.md, 5).
#[cfg(test)]
mod tests;

use super::{Pages, Request, Root, limit_settings};
use crate::{Address, forge, owner::Owner};
use alloc::boxed::Box;
use jig_client::{Answered, Client, Handle, Key, Outcome, Readout, Told, contract as c};
use skein_lib::{List, Queue, Reader};
use temper_client_protocol_wire::{self as wire, v1 as w};
use w::Record;

const KIND: u32 = 24;
const SETTING: c::Setting = c::Setting::Application { kind: KIND, scope: 0, number: 1 };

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

#[derive(Clone, Copy, Debug)]
struct Intent {
    project: u32,
    on: bool,
    retried: bool,
}

#[derive(Debug)]
struct Snapshot {
    against: u32,
    projects: Box<[u32]>,
}

impl Snapshot {
    fn edited(&self, intent: Intent) -> w::RunConfinement {
        let count = u32::try_from(self.projects.len()).expect("wire-bounded list");
        let mut projects = List::with_capacity(count.checked_add(u32::from(intent.on)).expect("one more project fits"));
        for &id in &self.projects {
            if id != intent.project {
                projects.push(id).expect("room for existing projects");
            }
        }
        if intent.on {
            projects.push(intent.project).expect("room for the added project");
        }
        let mut projects = projects.into_boxed();
        projects.sort_unstable();
        w::RunConfinement { projects: List::from_boxed(projects) }
    }
}

#[derive(Debug)]
struct Write {
    key: Key,
    intent: Intent,
    projects: Box<[u32]>,
}

/// The policy and its in-flight edit belong to the session, across project switches.
#[derive(Debug)]
pub(super) struct State {
    snapshot: Option<Snapshot>,
    read: Option<(Handle, u32)>,
    write: Option<Write>,
    retry: Option<Intent>,
    pub(super) answers: Queue<Answer>,
}

impl State {
    pub(super) fn new() -> Self {
        Self { snapshot: None, read: None, write: None, retry: None, answers: Queue::uncapped() }
    }

    pub(super) fn clear(&mut self, out: &mut Queue<Request>) {
        if let Some((handle, _)) = self.read {
            super::unwatch(handle, out);
        }
        *self = Self::new();
    }

    fn choice(&self, project: u32) -> Option<Choice> {
        let intent = match (self.retry, &self.write) {
            (Some(retry), _) => Some(retry),
            (None, Some(write)) => Some(write.intent),
            (None, None) => None,
        };
        if let Some(intent) = intent
            && intent.project == project
        {
            return Some(Choice { on: intent.on, sending: true });
        }
        let snapshot = self.snapshot.as_ref()?;
        Some(Choice { on: snapshot.projects.contains(&project), sending: intent.is_some() })
    }
}

fn available(pages: &Pages, client: &Client, project: u32) -> Option<Choice> {
    if !pages.on_launchpad() || pages.address != (Address::Home { project }) || !limit_settings::owner(pages.me(client))
    {
        return None;
    }
    pages.run_confinement.choice(project)
}

#[must_use]
pub fn choice(root: &dyn Root, project: u32) -> Option<Choice> {
    available(root.pages(), root.client(), project)
}

pub(super) fn refresh(pages: &mut Pages, limits: forge::Limits, against: u32, out: &mut Queue<Request>) {
    if pages.run_confinement.read.is_some() || pages.run_confinement.write.is_some() {
        return;
    }
    let Some(bounds) = forge::wire_limits(&limits) else { return };
    if let Some(inbox) = &pages.inbox {
        pages.next = pages.next.max(inbox.next);
    }
    let handle = super::handle(&mut pages.next);
    if let Some(inbox) = &mut pages.inbox {
        inbox.next = pages.next;
    }
    pages.run_confinement.read = Some((handle, against));
    limit_settings::read(handle, w::Read::Setting(w::SettingRead { kind: KIND, scope: 0, number: 1 }), &bounds, out);
}

fn snapshot(page: &Readout, limits: forge::Limits, against: u32) -> Option<Snapshot> {
    let Readout::Family { family: wire::FORGE, record: Some(bytes) } = page else { return None };
    let bounds = forge::wire_limits(&limits)?;
    let answer = wire::decode_setting_answer(bytes, &bounds)?;
    let projects = if let Some(value) = answer.value {
        let mut reader = Reader::new(&value);
        let value = w::RunConfinement::decode(&bounds, &mut reader).ok()?;
        if !reader.is_empty() {
            return None;
        }
        let mut active = List::with_capacity(value.projects.len());
        for &id in &value.projects {
            if !answer.inactive.as_slice().contains(&id) {
                active.push(id).expect("room for read projects");
            }
        }
        active.into_boxed()
    } else {
        Box::new([])
    };
    Some(Snapshot { against: against.max(answer.revision.unwrap_or(0)), projects })
}

pub(super) fn set(
    pages: &mut Pages,
    client: &Client,
    limits: forge::Limits,
    project: u32,
    on: bool,
    out: &mut Queue<Request>,
) {
    let Some(choice) = available(pages, client, project) else { return };
    if choice.sending || choice.on == on {
        return;
    }
    send(pages, limits, Intent { project, on, retried: false }, out);
}

fn send(pages: &mut Pages, limits: forge::Limits, intent: Intent, out: &mut Queue<Request>) {
    let state = &mut pages.run_confinement;
    let Some(snapshot) = &state.snapshot else {
        state.answers.push(Answer::Unchanged);
        return;
    };
    if snapshot.projects.contains(&intent.project) == intent.on {
        state.answers.push(Answer::Saved { project: intent.project, on: intent.on });
        return;
    }
    let value = snapshot.edited(intent);
    let Some(bounds) = forge::wire_limits(&limits) else {
        state.answers.push(Answer::Unchanged);
        return;
    };
    let Ok(encoded) = value.encode(&bounds) else {
        state.answers.push(Answer::Unchanged);
        return;
    };
    let mut items = List::with_capacity(1);
    items
        .push(c::SettingItem {
            setting: SETTING,
            edit: c::SettingEdit::Set(c::SettingSet { value: c::SettingValue::Application(encoded) }),
        })
        .expect("one confinement item");
    let request =
        c::Ask::ChangeSettings(c::ChangeSettings { against: snapshot.against, items, running: c::Running::Stays });
    pages.serial = pages.serial.checked_add(1).expect("page keys fit");
    let key = Key { asker: Owner::Pages.asker(), number: pages.serial };
    state.write = Some(Write { key, intent, projects: value.projects.into_boxed() });
    out.push(Request::Client(jig_client::Event::Send {
        key,
        name: None,
        request: jig_client::Ask::Jig(Box::new(request)),
    }));
}

pub(super) fn told(pages: &mut Pages, limits: forge::Limits, told: &Told, out: &mut Queue<Request>) -> bool {
    let state = &mut pages.run_confinement;
    if let Told::Page { handle, page } = told
        && let Some((pending, against)) = state.read
        && *handle == pending
    {
        state.read = None;
        state.snapshot = snapshot(page, limits, against);
        if let Some(intent) = state.retry.take() {
            send(pages, limits, intent, out);
        }
        return true;
    }
    let Told::Answered { key, outcome } = told else { return false };
    let Some(write) = &state.write else { return false };
    if write.key != *key {
        return false;
    }
    let Write { mut intent, projects, .. } = state.write.take().expect("matched confinement write");
    let (answer, against) = match outcome {
        Outcome::Answered(Answered::Jig(c::Answer::Done(c::Outcome::SettingsChanged(changed)))) => {
            state.snapshot = Some(Snapshot { against: changed.revision, projects });
            (Answer::Saved { project: intent.project, on: intent.on }, changed.revision)
        }
        Outcome::Answered(Answered::Jig(c::Answer::Refused { refusal: c::Refusal::Stale(outdated), .. }))
            if !intent.retried =>
        {
            intent.retried = true;
            state.retry = Some(intent);
            state.snapshot = None;
            if let Some((handle, _)) = state.read.take() {
                super::unwatch(handle, out);
            }
            refresh(pages, limits, outdated.newest, out);
            return true;
        }
        Outcome::NotKept
        | Outcome::Answered(_)
        | Outcome::Unknown
        | Outcome::Limit
        | Outcome::Unconfirmed
        | Outcome::Held
        | Outcome::Unsent
        | Outcome::Full { .. }
        | Outcome::Lost => {
            let against = match &state.snapshot {
                Some(snapshot) => snapshot.against,
                None => 0,
            };
            (Answer::Unchanged, against)
        }
    };
    state.answers.push(answer);
    if let Some((handle, _)) = state.read.take() {
        super::unwatch(handle, out);
    }
    refresh(pages, limits, against, out);
    true
}
