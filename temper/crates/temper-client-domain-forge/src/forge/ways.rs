//! The session's settings and project values (temper/docs/design/client/pages/settings.md, 2).
use super::{Limits, Request, Side, wire_limits};
use crate::generated::client_wire as maps;
use alloc::boxed::Box;
use jig_client::{Handle, Latest, Link, Readable, Readout, Told, contract as c};
use skein_lib::{Duration, List, Queue, Reader, Time, Token};
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_protocol_reaches::{Classes, classes_from};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Route {
    None,
    Up,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Proposed {
    Questions { project: u32, route: Route },
    Classes { project: u32, classes: Classes },
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Act {
    Set { project: u32, route: Route },
}

#[derive(Debug, PartialEq, Eq)]
enum Watch {
    Unknown,
    Open,
    Ended,
}
#[derive(Debug)]
pub(super) struct State {
    proposals: List<ProposalRead>,
    watch: Watch,
    document: Option<Box<c::SettingsDocument>>,
    project: Option<u32>,
    on_tab: bool,
    live: bool,
    questions: Slot,
}
#[derive(Debug)]
struct ProposalRead {
    number: u64,
    key: u64,
    pending: Option<Handle>,
    values: Option<List<Proposed>>,
    owned_approval: bool,
    again: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Unknown,
    Known(Option<u32>),
}
impl Line {
    fn newer_than(self, revision: Option<u32>) -> bool {
        match self {
            Self::Known(Some(last)) => Some(last) > revision,
            Self::Known(None) => revision.is_some(),
            Self::Unknown => false,
        }
    }
}
#[derive(Debug)]
struct Slot {
    value: Option<Route>,
    pending: Option<Reading>,
    again: bool,
    line: Line,
    // The newest revision named by a read or the settings inventory.
    revision: Option<u32>,
    read_named: bool,
    newer: bool,
    setting: Option<Setting>,
    refused: Option<c::Refusal>,
    retry_at: Option<Time>,
    wait: Duration,
}
#[derive(Clone, Copy, Debug)]
struct Reading {
    handle: Handle,
    project: u32,
    publish: bool,
    // A line received while this read was pending may still need a read.
    line_changed: bool,
}
#[derive(Debug)]
struct Setting {
    request: Token,
    project: u32,
    route: Route,
    retried: bool,
}
impl Slot {
    const fn new() -> Self {
        Self {
            value: None,
            pending: None,
            again: false,
            line: Line::Unknown,
            revision: None,
            read_named: false,
            newer: false,
            setting: None,
            refused: None,
            retry_at: None,
            wait: Duration::from_secs(1),
        }
    }
    fn forget(&mut self) {
        self.value = None;
        self.line = Line::Unknown;
        self.revision = None;
        self.read_named = false;
        self.newer = false;
        self.again = true;
        self.refused = None;
        self.retry_at = None;
        self.wait = Duration::from_secs(1);
    }
    fn notice(&mut self, line: Line) {
        if self.line != line {
            self.line = line;
            self.newer = line.newer_than(if self.read_named { self.revision } else { None });
            match line {
                Line::Known(last) => self.revision = self.revision.max(last),
                Line::Unknown => {}
            }
            if let Some(pending) = &mut self.pending {
                pending.line_changed = true;
            }
        }
    }
}
impl State {
    pub fn new() -> Self {
        Self {
            proposals: List::with_capacity(super::forges::ROWS),
            watch: Watch::Unknown,
            document: None,
            project: None,
            on_tab: false,
            live: false,
            questions: Slot::new(),
        }
    }
}
impl Side {
    /// Whether the proposal's items read answered `owned_approval`; false until it has.
    #[must_use]
    pub fn owned_approval(&self, proposal: u64) -> bool {
        for read in &self.ways.proposals {
            if read.number == proposal {
                return read.owned_approval;
            }
        }
        false
    }

    /// Kinds 6 and 8 from a proposal's deployment-scoped items read.
    #[must_use]
    pub fn proposed(&self, number: u64) -> Option<&[Proposed]> {
        for read in &self.ways.proposals {
            if read.number == number {
                return Some(read.values.as_ref()?.as_slice());
            }
        }
        None
    }

    #[must_use]
    pub fn questions(&self, project: u32) -> Option<Route> {
        if self.ways.project != Some(project) {
            return None;
        }
        self.ways.questions.value
    }
    /// The settings revision delivered to this session, until its watch ends.
    #[must_use]
    pub fn settings_newest(&self) -> Option<u32> {
        Some(self.ways.document.as_ref()?.newest)
    }
    #[must_use]
    pub fn ways_asked(&self) -> Option<Route> {
        let pending = self.ways.questions.setting.as_ref()?;
        if self.ways.project == Some(pending.project) { Some(pending.route) } else { None }
    }
    #[must_use]
    pub fn ways_refused(&self) -> Option<&c::Refusal> {
        self.ways.questions.refused.as_ref()
    }
    #[must_use]
    pub fn ways_too_large(&self, client: &jig_client::Client) -> Option<jig_client::TooLarge> {
        client.document(handle())?.too_large
    }

    #[must_use]
    pub fn settings_handle(&self) -> Handle {
        handle()
    }
}
#[must_use]
pub fn handle() -> Handle {
    Handle { asker: crate::owner::Owner::Forge.asker(), number: super::me::SETTINGS }
}
pub fn configure(side: &mut Side, out: &mut Queue<Request>) {
    if side.link == Link::SignedOut || side.link == Link::OutOfDate {
        end(side, out);
        side.ways = State::new();
        side.changed();
        return;
    }
    if side.link == Link::Live && side.ways.watch == Watch::Unknown {
        side.ways.watch = Watch::Open;
        out.push(Request::Client {
            asked: jig_client::Event::Watch {
                handle: handle(),
                subject: jig_client::Watchable::Jig(c::Subject::Settings),
            },
        });
        side.changed();
    }
}
#[must_use]
pub fn ended(side: &Side) -> bool {
    side.ways.watch == Watch::Ended
}
fn end(side: &mut Side, out: &mut Queue<Request>) {
    if side.ways.watch == Watch::Open {
        out.push(Request::Client { asked: jig_client::Event::Unwatch { handle: handle() } });
    }
    side.ways.watch = Watch::Ended;
    side.ways.document = None;
}

/// Reconcile the open project and the How work runs tab after every step and fire.
pub fn progress(side: &mut Side, now: Time, open: Option<u32>, on_tab: bool, limits: Limits, out: &mut Queue<Request>) {
    let open = if side.party.is_some() { open } else { None };
    if side.ways.project != open {
        side.ways.project = open;
        side.ways.questions.forget();
        side.changed();
    }
    side.ways.on_tab = on_tab;
    if !on_tab {
        side.ways.questions.retry_at = None;
    } else if let Some(project) = open {
        let line = line(side.ways.document.as_deref(), project);
        side.ways.questions.notice(line);
        read(side, now, limits, out);
    }
}
fn line(document: Option<&c::SettingsDocument>, project: u32) -> Line {
    let Some(document) = document else { return Line::Unknown };
    for line in &document.settings {
        if line.setting == setting(project) {
            return Line::Known(line.last);
        }
    }
    Line::Known(None)
}
fn read(side: &mut Side, now: Time, limits: Limits, out: &mut Queue<Request>) {
    let Some(project) = side.ways.project else { return };
    if !side.ways.on_tab {
        return;
    }
    let slot = &mut side.ways.questions;
    if (!slot.again && !slot.newer) || slot.pending.is_some() || side.party.is_none() {
        return;
    }
    if let Some(at) = slot.retry_at
        && at > now
    {
        return;
    }
    let Some(bounds) = wire_limits(&limits) else { return };
    let value = w::SettingRead { kind: 6, scope: project, number: 1 };
    let record = w::Reading { read: w::Read::Setting(value) };
    side.serial = side.serial.checked_add(1).expect("forge handles fit");
    let handle = Handle { asker: crate::owner::Owner::Forge.asker(), number: side.serial };
    slot.pending = Some(Reading { handle, project, publish: true, line_changed: false });
    slot.again = false;
    slot.newer = false;
    slot.retry_at = None;
    out.push(Request::Client {
        asked: jig_client::Event::Read {
            handle,
            read: Readable::Family {
                scope: c::Scope::Project(project),
                window: c::Window { rows: 0, after: None },
                record: jig_client::Family {
                    family: wire::FORGE,
                    version: wire::CLIENT_VERSION,
                    bytes: record.encode(&bounds).expect("setting read fits"),
                },
            },
        },
    });
}
#[expect(
    clippy::too_many_lines,
    reason = "settings deliveries reconcile proposals and the live questions setting together"
)]
pub fn told(
    side: &mut Side,
    now: Time,
    client: &jig_client::Client,
    told: &Told,
    limits: Limits,
    out: &mut Queue<Request>,
) -> bool {
    match told {
        Told::Link { link } => {
            if *link == Link::Live && !side.ways.live {
                for index in 0..side.ways.proposals.len() {
                    let read = side.ways.proposals.get_mut(index).expect("bounded proposal read");
                    read.again = true;
                }
                side.ways.questions.again = true;
            }
            side.ways.live = *link == Link::Live;
            false
        }
        Told::Changed { handle: changed } if *changed == handle() => {
            if side.ways.watch != Watch::Open {
                return true;
            }
            match client.document(*changed) {
                Some(document) if document.too_large.is_some() => {}
                Some(document) if document.state == jig_client::State::Ended => end(side, out),
                Some(document) => match document.latest {
                    Some(Latest::Jig(c::Delivery::Settings(value))) => side.ways.document = Some(value.clone()),
                    Some(Latest::Jig(_) | Latest::Family(_)) => end(side, out),
                    None => side.ways.document = None,
                },
                None => side.ways.document = None,
            }
            side.changed();
            true
        }
        Told::Ended { handle: ended, .. } if *ended == handle() => {
            end(side, out);
            side.changed();
            true
        }
        Told::Page { handle, page } => {
            for index in 0..side.ways.proposals.len() {
                let read = side.ways.proposals.get_mut(index).expect("bounded proposal read");
                if read.pending == Some(*handle) {
                    read.pending = None;
                    match proposal_values(page, limits) {
                        Some((values, owned_approval)) => {
                            read.values = Some(values);
                            read.owned_approval = owned_approval;
                        }
                        None => {
                            read.values = None;
                            read.owned_approval = false;
                        }
                    }
                    side.changed();
                    return true;
                }
            }
            if let Some(pending) = side.ways.questions.pending
                && pending.handle == *handle
            {
                let current = side.ways.project == Some(pending.project) && pending.publish;
                let slot = &mut side.ways.questions;
                slot.pending = None;
                if current {
                    if transient(client, page) {
                        slot.again = true;
                        slot.retry_at = Some(now.saturating_add(slot.wait));
                        slot.wait = slot.wait.saturating_mul(2).min(Duration::from_secs(30));
                    } else {
                        match value(page, limits) {
                            Some((value, revision)) => {
                                slot.value = Some(value);
                                slot.revision = slot.revision.max(revision);
                                slot.read_named = revision.is_some();
                                slot.newer = pending.line_changed && slot.line.newer_than(revision);
                            }
                            None => slot.value = None,
                        }
                        slot.retry_at = None;
                        slot.wait = Duration::from_secs(1);
                    }
                }
                side.changed();
                read(side, now, limits, out);
                return true;
            }
            false
        }
        Told::Answered { key, outcome } => {
            if let Some(pending) = &side.ways.questions.setting
                && key.asker == crate::owner::Owner::Forge.asker()
                && key.number == pending.request.raw()
            {
                answered(side, now, outcome, limits, out);
                return true;
            }
            false
        }
        Told::Changed { .. }
        | Told::Ended { .. }
        | Told::Text { .. }
        | Told::Pending { .. }
        | Told::Kept { .. }
        | Told::Dropped { .. } => false,
    }
}
pub(crate) const fn next_deadline(side: &Side) -> Option<Time> {
    side.ways.questions.retry_at
}
fn transient(client: &jig_client::Client, page: &Readout) -> bool {
    match page {
        Readout::Limit => true,
        Readout::Jig(c::ReadResult::None(why)) => match why {
            c::ReadNone::Busy | c::ReadNone::Unreachable => true,
            c::ReadNone::SignedOut => client.link().state != Link::SignedOut,
            c::ReadNone::Unknown
            | c::ReadNone::Refused
            | c::ReadNone::Gone
            | c::ReadNone::TooLinked { .. }
            | c::ReadNone::TooLarge { .. }
            | c::ReadNone::Malformed => false,
        },
        Readout::Jig(c::ReadResult::Value(_)) | Readout::Family { .. } | Readout::NotServed { .. } => false,
    }
}
fn value(page: &Readout, limits: Limits) -> Option<(Route, Option<u32>)> {
    let answer = match page {
        Readout::Family { family, record } if *family == wire::FORGE => {
            wire::decode_setting_answer(record.as_ref()?, &wire_limits(&limits)?)?
        }
        Readout::Family { .. } | Readout::Jig(_) | Readout::NotServed { .. } | Readout::Limit => return None,
    };
    Some((questions(answer.value.as_deref(), limits)?, answer.revision))
}
fn questions(bytes: Option<&[u8]>, limits: Limits) -> Option<Route> {
    let Some(bytes) = bytes else { return Some(Route::None) };
    let mut reader = Reader::new(bytes);
    let value = w::ProjectQuestions::decode(&wire_limits(&limits)?, &mut reader).ok()?;
    if reader.is_empty() { Some(maps::questions_route_to_domain(value.route)) } else { None }
}
fn proposed_classes(bytes: Option<&[u8]>, bounds: &w::Limits) -> Option<Classes> {
    let Some(bytes) = bytes else { return Some(Classes::stock()) };
    let mut reader = Reader::new(bytes);
    let record = w::ProjectClasses::decode(bounds, &mut reader).ok()?;
    let classes = classes_from(&record);
    if !reader.is_empty() || classes.check().is_err() {
        return None;
    }
    Some(classes)
}
const fn setting(project: u32) -> c::Setting {
    c::Setting::Application { kind: 6, scope: project, number: 1 }
}
pub fn act(side: &mut Side, limits: Limits, act: Act, out: &mut Queue<Request>) {
    let Act::Set { project, route } = act;
    if side.party.is_none()
        || side.served == super::Served::OutOfDate
        || side.ways.project != Some(project)
        || side.ways.questions.setting.is_some()
    {
        return;
    }
    let Some(document) = &side.ways.document else { return };
    let newest = document.newest;
    side.ways.questions.refused = None;
    send(side, Setting { request: Token::new(0), project, route, retried: false }, newest, limits, out);
}
fn setting_item(project: u32, route: Route, limits: Limits) -> Option<c::SettingItem> {
    let bounds = wire_limits(&limits)?;
    let record = w::ProjectQuestions { route: maps::questions_route_to_record(&route) };
    Some(c::SettingItem {
        setting: setting(project),
        edit: c::SettingEdit::Set(c::SettingSet { value: c::SettingValue::Application(record.encode(&bounds).ok()?) }),
    })
}
fn send(side: &mut Side, mut pending: Setting, against: u32, limits: Limits, out: &mut Queue<Request>) {
    let Some(item) = setting_item(pending.project, pending.route, limits) else { return };
    let mut items = List::with_capacity(1);
    items.push(item).expect("one setting");
    side.serial = side.serial.checked_add(1).expect("forge requests fit");
    pending.request = Token::new(side.serial);
    out.push(Request::Send {
        request: pending.request,
        name: None,
        ask: jig_client::Ask::Jig(Box::new(c::Ask::ChangeSettings(c::ChangeSettings {
            against,
            items,
            running: c::Running::Stays,
        }))),
    });
    side.ways.questions.setting = Some(pending);
    side.changed();
}
fn answered(side: &mut Side, now: Time, outcome: &jig_client::Outcome, limits: Limits, out: &mut Queue<Request>) {
    let Some(mut pending) = side.ways.questions.setting.take() else { return };
    if let jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Refused {
        refusal: c::Refusal::Stale(stale),
        ..
    })) = outcome
        && !pending.retried
    {
        pending.retried = true;
        send(side, pending, stale.newest, limits, out);
        return;
    }
    let current = side.ways.project == Some(pending.project);
    let slot = &mut side.ways.questions;
    if current {
        if let jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Refused { refusal, .. })) = outcome {
            slot.refused = Some(refusal.clone());
        }
        if let jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Done(c::Outcome::SettingsChanged(
            _,
        )))) = outcome
        {
            slot.value = Some(pending.route);
            if let Some(read) = &mut slot.pending {
                read.publish = false;
            }
            slot.again = true;
        }
    }
    read(side, now, limits, out);
    side.changed();
}

/// Reconcile only proposals on the current chat or inbox page (client/pages/settings.md, 2).
pub fn proposals(
    side: &mut Side,
    cards: &mut dyn ExactSizeIterator<Item = Option<&c::ReadValue>>,
    limits: Limits,
    out: &mut Queue<Request>,
) {
    let skip = cards.len().saturating_sub(usize::try_from(super::forges::ROWS).expect("bounded cards"));
    for page in cards.skip(skip) {
        let Some(c::ReadValue::Proposal(proposal)) = page else { continue };
        let c::ProposalAction::Settings(settings) = &proposal.action else { continue };
        let Some(review) = &settings.review else { continue };
        let Some(key) = review.key else { continue };
        let number = proposal.key.number;
        let mut needed = false;
        for item in &review.items {
            if let c::Setting::Application { kind: 1 | 2 | 6 | 7 | 8, .. } = item.setting {
                needed = true;
            }
        }
        if !needed {
            continue;
        }
        let mut found = None;
        for (index, read) in side.ways.proposals.iter().enumerate() {
            if read.number == number {
                found = Some(u32::try_from(index).expect("bounded proposal index"));
            }
        }
        let index = match found {
            Some(index) => index,
            None => {
                if side.ways.proposals.len() == side.ways.proposals.capacity() {
                    let old = core::mem::replace(&mut side.ways.proposals, List::with_capacity(super::forges::ROWS));
                    for (index, read) in old.into_boxed().into_iter().enumerate() {
                        if index != 0 {
                            side.ways.proposals.push(read).expect("retained proposals fit");
                        }
                    }
                }
                let index = side.ways.proposals.len();
                side.ways
                    .proposals
                    .push(ProposalRead { number, key, pending: None, values: None, owned_approval: false, again: true })
                    .expect("bounded proposals");
                index
            }
        };
        let read = side.ways.proposals.get(index).expect("retained proposal");
        if !read.again || read.pending.is_some() || side.party.is_none() {
            continue;
        }
        let Some(bounds) = wire_limits(&limits) else { continue };
        let record = w::Reading { read: w::Read::ProposalItems(w::ProposalItemsRead { key: read.key }) };
        side.serial = side.serial.checked_add(1).expect("forge handles fit");
        let handle = Handle { asker: crate::owner::Owner::Forge.asker(), number: side.serial };
        let read = side.ways.proposals.get_mut(index).expect("retained proposal");
        read.pending = Some(handle);
        read.again = false;
        out.push(Request::Client {
            asked: jig_client::Event::Read {
                handle,
                read: Readable::Family {
                    scope: c::Scope::Deployment,
                    window: c::Window { rows: 1, after: None },
                    record: jig_client::Family {
                        family: wire::FORGE,
                        version: wire::CLIENT_VERSION,
                        bytes: record.encode(&bounds).expect("fixed reading"),
                    },
                },
            },
        });
    }
}
fn proposal_values(page: &Readout, limits: Limits) -> Option<(List<Proposed>, bool)> {
    let Readout::Family { family: wire::FORGE, record: Some(bytes) } = page else { return None };
    let bounds = wire_limits(&limits)?;
    let answer = wire::decode_proposal_items_answer(bytes, &bounds)?;
    let owned_approval = answer.owned_approval;
    let mut values = List::with_capacity(answer.items.len());
    for item in answer.items.into_boxed() {
        let bytes = match &item.edit {
            w::SettingEdit::Set(set) => Some(set.value.as_ref()),
            w::SettingEdit::Removed | w::SettingEdit::Reset => None,
        };
        let value = if item.kind == 6 {
            Proposed::Questions { project: item.scope, route: questions(bytes, limits)? }
        } else if item.kind == 8 {
            Proposed::Classes { project: item.scope, classes: proposed_classes(bytes, &bounds)? }
        } else {
            continue;
        };
        values.push(value).expect("one value per item");
    }
    Some((values, owned_approval))
}
