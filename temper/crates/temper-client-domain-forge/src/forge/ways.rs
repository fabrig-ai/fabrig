//! The session's settings and project values (temper/docs/design/client/pages/settings.md, 2).
use super::{Limits, Request, Side, wire_limits};
use crate::generated::client_wire as maps;
use alloc::boxed::Box;
use jig_client::{Handle, Latest, Link, Readable, Readout, Told, contract as c};
use skein_lib::{List, Queue, Reader};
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
    StatusAgent { project: u32, on: Option<bool> },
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
    live: bool,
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
impl State {
    pub fn new() -> Self {
        Self { proposals: List::with_capacity(super::forges::ROWS), watch: Watch::Unknown, document: None, live: false }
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

    /// The settings revision delivered to this session, until its watch ends.
    #[must_use]
    pub fn settings_newest(&self) -> Option<u32> {
        Some(self.ways.document.as_ref()?.newest)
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

pub fn told(
    side: &mut Side,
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
            false
        }
        Told::Answered { .. }
        | Told::Changed { .. }
        | Told::Ended { .. }
        | Told::Text { .. }
        | Told::Pending { .. }
        | Told::Kept { .. }
        | Told::Dropped { .. } => false,
    }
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
fn status_agent(bytes: &[u8], bounds: &w::Limits) -> Option<bool> {
    let mut reader = Reader::new(bytes);
    let record = w::StatusAgent::decode(bounds, &mut reader).ok()?;
    if reader.is_empty() { Some(record.on) } else { None }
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
            if let c::Setting::Application { kind: 1 | 2 | 6 | 7 | 8 | 23, .. } = item.setting {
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
        } else if item.kind == 23 {
            let on = if let Some(bytes) = bytes { Some(status_agent(bytes, &bounds)?) } else { None };
            Proposed::StatusAgent { project: item.scope, on }
        } else {
            continue;
        };
        values.push(value).expect("one value per item");
    }
    Some((values, owned_approval))
}
