//! How work runs' parts, reaches, landing boxes and budgets
//! (temper/docs/design/client/pages/settings.md, 2, *Its parts* and *What reaches you*).
use crate::pages::Root;
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::{List, Map, Queue, Wall};
use temper_client_protocol_wire::v1 as w;
pub use temper_client_protocol_wire::v1::ReachDial;
use temper_protocol_reaches::{Class, Classes, Kind, Subject};

/// The project's `ways` read, as the page sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    Reading,
    Ended,
    TooLarge(jig_client::TooLarge),
    Shown,
}

/// What How work runs' parts are decided from.
#[expect(clippy::struct_excessive_bools, reason = "the page gathers independent facts for its parts")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    pub period: Option<Period>,
    pub standing: Box<[Standing]>,
    pub standing_too_large: Option<jig_client::TooLarge>,
    /// `me` lists Ask temper's template in the project.
    pub asking: bool,
    pub read: Read,
    /// The rows of the project's shown `ways` read.
    pub rules: List<w::PathRule>,
    /// The page has read at least one project role.
    pub roles: bool,
    /// The project’s `ways` document gave a valid classes table.
    pub classes: bool,
    /// `me` lists two projects or more.
    pub several: bool,
}

/// The path section's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    Reading,
    Ended,
    TooLarge(jig_client::TooLarge),
    Shown,
}

/// Rules by path's optional link and column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    pub add: bool,
    pub review: bool,
}

/// What How work runs draws (client/pages/settings.md, 2, *Its parts*).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parts {
    pub period: Option<Period>,
    pub standing: Box<[Standing]>,
    pub standing_too_large: Option<jig_client::TooLarge>,
    pub path: Path,
    pub rules: Option<Rules>,
    pub roles: bool,
    /// What reaches you draws its columns: `facts.classes`.
    pub reaches: bool,
    /// Its head says "each project has its own": `facts.several`.
    pub several: bool,
}

#[must_use]
pub fn parts(facts: &Facts) -> Parts {
    let path = match facts.read {
        Read::Reading => Path::Reading,
        Read::Ended => Path::Ended,
        Read::TooLarge(refused) => Path::TooLarge(refused),
        Read::Shown => Path::Shown,
    };
    let mut rules = None;
    if path == Path::Shown && !facts.rules.is_empty() {
        let mut review = false;
        for row in &facts.rules {
            review |= !row.review.is_empty();
        }
        rules = Some(Rules { add: facts.asking, review });
    }
    Parts {
        period: facts.period,
        standing: facts.standing.clone(),
        standing_too_large: facts.standing_too_large,
        path,
        rules,
        roles: facts.roles,
        reaches: facts.classes,
        several: facts.several,
    }
}

/// Gather from `me`, ways and roles held for the address.
#[must_use]
pub fn facts(root: &dyn Root, project: u32) -> Facts {
    use crate::{Address, pages::project_ways::State};
    let pages = root.pages();
    let me = pages.me(root.client());
    let asking = match me {
        Some(me) => jig_client::shapes::template(me, project, super::chats::ASKING_TEMPLATE).is_some(),
        None => false,
    };
    let mut read = Read::Reading;
    let mut path_rules = List::with_capacity(0);
    let mut classes = false;
    if (pages.address() == &(Address::Ask { project }) || pages.address() == &(Address::Settings { project }))
        && let Some(ways) = pages.project_ways()
    {
        read = if let Some(refused) = ways.too_large(root.client()) {
            Read::TooLarge(refused)
        } else {
            match ways.state() {
                State::Loading => Read::Reading,
                State::Ended => Read::Ended,
                State::Shown(panel) => {
                    path_rules = panel.rules.rows.clone();
                    classes = pages.address() == &(Address::Settings { project }) && ways.classes().is_some();
                    Read::Shown
                }
            }
        };
    }
    let roles = if pages.address() == &(Address::Settings { project }) {
        match pages.roles() {
            Some(roles) => match roles.read() {
                super::roles::Read::Drawn(w::View::Roles(view)) => !view.roles.is_empty(),
                super::roles::Read::Reading
                | super::roles::Read::Unreadable
                | super::roles::Read::Drawn(
                    w::View::Charter(_)
                    | w::View::Rule(_)
                    | w::View::NotDrawn(_)
                    | w::View::Way(_)
                    | w::View::Path(_)
                    | w::View::Proposal(_),
                ) => false,
            },
            None => false,
        }
    } else {
        false
    };
    let several = match me {
        Some(me) => me.projects.len() >= 2,
        None => false,
    };
    let period = match pages.team.document(project) {
        Some(document) => period(document),
        None => None,
    };
    let (standing, standing_too_large) = if let Some(open) = &pages.how {
        let refused = if let Some(doc) = root.client().document(open.standing) { doc.too_large } else { None };
        (open.standing(root.client(), project), refused)
    } else {
        (Box::default(), None)
    };
    Facts { period, standing, standing_too_large, asking, read, rules: path_rules, roles, classes, several }
}

/// A subject's line in one of What reaches you's columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub subject: Subject,
    /// The item's place in the table, from 1; 0 for a subject with no item
    /// of its own: a movable kind or a set with none, and every fixed kind.
    pub item: u8,
    /// The line's class: its item's, `MustAsk` with no item, `Wait` for a fixed kind.
    pub class: Class,
}

/// What reaches you's three columns (client/pages/settings.md, 2, *What reaches you*).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reaches {
    /// "Agents decide, then tell you": the lines at `Decide`, in the settings order.
    pub decide: Box<[Line]>,
    /// "Asks you": the lines at `MustAsk`, then those at `Ask`, each in the settings order.
    pub ask: Box<[Line]>,
    /// "Always waits for you": the fixed kinds in `Kind::ALL`'s order, item 0, `Wait`.
    pub wait: Box<[Line]>,
}

#[must_use]
pub fn reaches(classes: &Classes, budgets: c::Budgets) -> Reaches {
    let mut decide = List::uncapped();
    let mut ask = List::uncapped();
    let mut wait = List::uncapped();
    settings_lines(classes, Class::Decide, &mut decide);
    settings_lines(classes, Class::MustAsk, &mut ask);
    settings_lines(classes, Class::Ask, &mut ask);
    for kind in Kind::ALL {
        if kind.fixed() && (budgets == c::Budgets::On || kind != Kind::Money) {
            wait.push(Line { subject: Subject::Kind(kind), item: 0, class: Class::Wait }).expect("fixed kinds fit");
        }
    }
    Reaches { decide: decide.into_boxed(), ask: ask.into_boxed(), wait: wait.into_boxed() }
}

fn settings_lines(classes: &Classes, class: Class, lines: &mut List<Line>) {
    for kind in Kind::ALL {
        if kind.fixed() {
            continue;
        }
        let subject = Subject::Kind(kind);
        let mut own = None;
        for (index, item) in classes.items.iter().enumerate() {
            if item.subject == subject && item.words.is_empty() {
                own = Some((index, item));
                break;
            }
        }
        match own {
            Some((index, item)) => {
                if item.class == class {
                    item_line(lines, subject, index, class);
                }
            }
            None => {
                if class == Class::MustAsk {
                    lines.push(Line { subject, item: 0, class }).expect("settings lines grow");
                }
            }
        }
    }
    for (index, item) in classes.items.iter().enumerate() {
        let shown = match item.subject {
            Subject::Kind(kind) => !kind.fixed() && !item.words.is_empty(),
            Subject::Set(number) => classes.set(number).is_some(),
        };
        if shown && item.class == class {
            item_line(lines, item.subject, index, class);
        }
    }
    for set in &classes.sets {
        let subject = Subject::Set(set.number);
        let mut own = false;
        for item in &classes.items {
            if item.subject == subject && item.words.is_empty() {
                own = true;
                break;
            }
        }
        if !own && class == Class::MustAsk {
            lines.push(Line { subject, item: 0, class }).expect("settings lines grow");
        }
    }
}

fn item_line(lines: &mut List<Line>, subject: Subject, index: usize, class: Class) {
    if let Ok(item) = u8::try_from(index.saturating_add(1)) {
        lines.push(Line { subject, item, class }).expect("settings lines grow");
    }
}

/// Budgets' period and rows (client/pages/settings.md, 2, *Budgets*).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Period {
    pub week: bool,
    pub next: Option<Wall>,
}
#[must_use]
pub fn period(project: &c::Project) -> Option<Period> {
    let current = project.current_period.as_ref()?;
    let week = match (current.began, current.next) {
        (Some(began), Some(next)) => next.as_nanos().checked_sub(began.as_nanos()) == Some(604_800_000_000_000),
        (Some(_) | None, None) | (None, Some(_)) => false,
    };
    Some(Period { week, next: current.next })
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Standing {
    pub number: u64,
    pub title: Box<[u8]>,
    pub left: u64,
    pub budget: u64,
}
#[must_use]
pub fn standing(tasks: &[c::TaskLine], project: u32) -> Box<[Standing]> {
    let mut rows = Map::uncapped();
    for task in tasks {
        if task.project == project && task.label == 3 && task.ended_at.is_none() {
            rows.insert(
                task.chip.task,
                Standing {
                    number: task.chip.task,
                    title: task.chip.title.bytes().into(),
                    left: task.budget.left,
                    budget: task.budget.numbers.budget,
                },
            )
            .expect("delivered rows fit");
        }
    }
    let mut ordered = List::uncapped();
    for (_, row) in &rows {
        ordered.push(row.clone()).expect("rows grow");
    }
    ordered.into_boxed()
}
/// Boxes after a landing (client/pages/settings.md, 2, *What follows a landing*).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landed {
    pub too_large: Option<jig_client::TooLarge>,
    pub follows: Box<[Follow]>,
    pub tiers: Option<Tiers>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Owner {
    You,
    Named(Box<[u8]>),
    Unknown,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Follow {
    pub source: Box<[u8]>,
    pub source_branch: Box<[u8]>,
    pub target: Box<[u8]>,
    pub target_branch: Box<[u8]>,
    pub paths: Box<[Box<[u8]>]>,
    pub owner: Owner,
    pub code_starts: bool,
    pub workflow: Box<[u8]>,
    pub lag: u32,
    pub parity: Box<[u8]>,
    pub stopped: Option<Box<[u8]>>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tier {
    pub name: Box<[u8]>,
    pub checks: Option<Box<[u8]>>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tiers {
    pub branch: Box<[u8]>,
    pub tiers: Box<[Tier]>,
}
#[must_use]
pub fn follows(
    panel: Option<&w::FollowsPanel>,
    path: Option<&w::BranchPath>,
    members: Option<&[c::ProjectMember]>,
    reader: u64,
    roles: &[Standing],
) -> Landed {
    let mut follows = List::uncapped();
    if let Some(panel) = panel {
        for row in &panel.follows {
            let setting = &row.setting;
            let owner = follow_owner(&setting.owner, members, reader, roles);
            let code_starts = match &setting.start {
                w::FollowStart::Code => true,
                w::FollowStart::Owner => false,
            };
            follows
                .push(Follow {
                    source: row.source.clone(),
                    source_branch: row.source_branch.clone(),
                    target: row.target.clone(),
                    target_branch: row.target_branch.clone(),
                    paths: setting.source.paths.clone().into_boxed(),
                    owner,
                    code_starts,
                    workflow: setting.verification.workflow.clone(),
                    lag: row.lag,
                    parity: crate::forge::follows::parity(row.parity.as_ref()),
                    stopped: row.stopped.clone(),
                })
                .expect("boxes grow");
        }
    }
    let mut tiers = List::uncapped();
    if let Some(path) = path {
        for stop in &path.stops {
            if stop.step == w::PathStep::Verify
                && let w::Opens::Tier(_) = &stop.opens
            {
                let mut checks = None;
                for fact in &stop.card.facts {
                    if fact.label.as_ref() == b"Checks" {
                        checks = Some(fact.value.clone());
                        break;
                    }
                }
                tiers.push(Tier { name: stop.card.name.clone(), checks }).expect("tiers grow");
            }
        }
    }
    let tiers = if tiers.is_empty() {
        None
    } else {
        Some(Tiers { branch: path.expect("tiers came from a path").branch.clone(), tiers: tiers.into_boxed() })
    };
    Landed { too_large: None, follows: follows.into_boxed(), tiers }
}
fn follow_owner(
    owner: &w::FollowOwner,
    members: Option<&[c::ProjectMember]>,
    reader: u64,
    roles: &[Standing],
) -> Owner {
    let owner = match owner {
        w::FollowOwner::Person(person) => person.person,
        w::FollowOwner::Task(task) => {
            for role in roles {
                if role.number == task.task {
                    return Owner::Named(role.title.clone());
                }
            }
            return Owner::Named(skein_lib::bytes::concat(&[b"task ", skein_lib::Decimal::of(task.task).as_bytes()]));
        }
    };
    if owner == reader {
        return Owner::You;
    }
    if let Some(members) = members {
        for member in members {
            if member.party == owner {
                let name = if member.name.bytes().is_empty() { member.login.bytes() } else { member.name.bytes() };
                return Owner::Named(name.into());
            }
        }
    }
    Owner::Unknown
}
/// The running way, not the inspected tab (client/pages/settings.md, 2, *Its parts*).
#[must_use]
pub fn landed(root: &dyn Root, project: u32) -> Landed {
    let pages = root.pages();
    if pages.address() != &(crate::Address::Settings { project }) {
        return follows(None, None, None, 0, &[]);
    }
    let client = root.client();
    let (panel, too_large) =
        if let Some(open) = &pages.how { (open.panel(client), open.follows_too_large(client)) } else { (None, None) };
    let path = match pages.project_ways() {
        Some(ways) if ways.too_large(client).is_none() => ways.path(),
        Some(_) | None => None,
    };
    let members = match pages.team.document(project) {
        Some(document) => Some(document.members.as_slice()),
        None => None,
    };
    let reader = match pages.me(root.client()) {
        Some(me) => me.party.number,
        None => 0,
    };
    let roles = match &pages.how {
        Some(open) => open.standing(root.client(), project),
        None => Box::default(),
    };
    Landed { too_large, ..follows(panel.as_ref(), path, members, reader, &roles) }
}
/// File-held gates and tiers from the shown ways read
/// (temper/docs/design/client/pages/settings-workflow.md, 1).
#[must_use]
pub fn files(root: &dyn Root, project: u32) -> &[w::RepositoryFile] {
    use super::project_ways::State;
    let pages = root.pages();
    if pages.address() != &(crate::Address::Settings { project }) {
        return &[];
    }
    let Some(ways) = pages.project_ways() else { return &[] };
    if ways.too_large(root.client()).is_some() {
        return &[];
    }
    match ways.state() {
        State::Shown(panel) => panel.files.as_slice(),
        State::Loading | State::Ended => &[],
    }
}

/// The stored position, with no row meaning the project's classes as set.
#[must_use]
pub fn dial(document: &w::Dials, project: u32) -> ReachDial {
    for row in &document.rows {
        if row.project == project {
            return row.position.clone();
        }
    }
    ReachDial::AsSet
}

/// The position to show and whether a choice is still being written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialChoice {
    pub position: ReachDial,
    pub sending: bool,
}

#[must_use]
pub fn dial_choice(root: &dyn Root, project: u32) -> Option<DialChoice> {
    let pages = root.pages();
    let stored = dial_watch(pages, project)?.document(root.client())?;
    if let Some(position) = pages.dial_writes.position(project) {
        return Some(DialChoice { position: position.clone(), sending: true });
    }
    Some(DialChoice { position: dial(&stored, project), sending: false })
}

fn dial_watch(pages: &super::Pages, project: u32) -> Option<&DialWatch> {
    if let Some(open) = &pages.how {
        return open.dial.as_ref();
    }
    if pages.address == (crate::Address::Home { project }) && pages.on_launchpad() {
        return pages.home.as_ref()?.dial.as_ref();
    }
    None
}

/// A write can finish after the person leaves the page that sent it.
#[derive(Debug)]
pub(super) struct DialWrites(Map<jig_client::Key, (u32, ReachDial)>);
impl DialWrites {
    pub(super) fn new() -> Self {
        Self(Map::uncapped())
    }
    fn position(&self, project: u32) -> Option<&ReachDial> {
        for (_, (number, position)) in &self.0 {
            if *number == project {
                return Some(position);
            }
        }
        None
    }
}

pub(super) fn set_dial(
    pages: &mut super::Pages,
    client: &jig_client::Client,
    project: u32,
    position: ReachDial,
    out: &mut Queue<super::Request>,
) {
    let on_settings = pages.address == (crate::Address::Settings { project });
    let on_launchpad = pages.address == (crate::Address::Home { project }) && pages.on_launchpad();
    if !(on_settings || on_launchpad) || pages.dial_writes.position(project).is_some() {
        return;
    }
    let Some(watch) = dial_watch(pages, project) else { return };
    let Some(document) = watch.document(client) else { return };
    if dial(&document, project) == position {
        return;
    }
    let Some(request) = crate::forge::dial::set(project, position.clone(), &watch.limits) else { return };
    pages.serial = pages.serial.checked_add(1).expect("page keys fit");
    let key = jig_client::Key { asker: crate::owner::Owner::Pages.asker(), number: pages.serial };
    pages.dial_writes.0.insert(key, (project, position)).expect("session writes grow");
    out.push(super::Request::Client(jig_client::Event::Send { key, name: None, request }));
}

pub(super) fn dial_told(
    pages: &mut super::Pages,
    client: &jig_client::Client,
    told: &jig_client::Told,
    env: &skein_lib::Env<crate::Limits>,
) -> bool {
    use jig_client::{Progress, Told};
    let (key, saved) = match told {
        Told::Answered { key, outcome } if pages.dial_writes.0.contains_key(key) => {
            (*key, crate::forge::family::outcome(outcome, env.limits.forge) == Some(w::Outcome::Dial))
        }
        Told::Pending { key } if pages.dial_writes.0.contains_key(key) => {
            if let Some(pending) = client.pending(*key)
                && pending.progress == Progress::Unknown
            {
                (*key, false)
            } else {
                return true;
            }
        }
        Told::Answered { .. }
        | Told::Pending { .. }
        | Told::Link { .. }
        | Told::Kept { .. }
        | Told::Dropped { .. }
        | Told::Changed { .. }
        | Told::Text { .. }
        | Told::Ended { .. }
        | Told::Page { .. } => return false,
    };
    let (project, position) = pages.dial_writes.0.remove(&key).expect("matched dial write");
    let toast = if saved {
        super::needs::Toasted::DialSaved { project, position }
    } else {
        super::needs::Toasted::DialUnchanged
    };
    pages.needs.say(toast, env.now);
    true
}

/// The own-scope dial watch, held by How work runs or the launchpad (client/tui/pages/config.md, 3).
#[derive(Debug)]
pub(super) struct DialWatch {
    handle: jig_client::Handle,
    limits: crate::forge::Limits,
}
impl DialWatch {
    pub(super) fn open(next: &mut u64, limits: crate::forge::Limits, out: &mut Queue<super::Request>) -> Option<Self> {
        let subject = crate::forge::dial::watch(&limits)?;
        let handle = handle(next);
        out.push(super::Request::Client(jig_client::Event::Watch { handle, subject }));
        Some(Self { handle, limits })
    }
    pub(super) fn leave(&self, out: &mut Queue<super::Request>) {
        out.push(super::Request::Client(jig_client::Event::Unwatch { handle: self.handle }));
    }
    pub(super) fn holds(watch: Option<&Self>, handle: jig_client::Handle) -> bool {
        match watch {
            Some(watch) => watch.handle == handle,
            None => false,
        }
    }
    fn document(&self, client: &jig_client::Client) -> Option<w::Dials> {
        let doc = client.document(self.handle)?;
        if doc.too_large.is_some() || doc.state == jig_client::State::Ended {
            return None;
        }
        let jig_client::Latest::Family(record) = doc.latest? else { return None };
        crate::forge::dial::document(record, &self.limits)
    }
}

/// Settings-only watches (client/pages/settings.md, 2, *What the client holds*).
#[derive(Debug)]
pub(crate) struct Open {
    dial: Option<DialWatch>,
    follows: Option<jig_client::Handle>,
    standing: jig_client::Handle,
    limits: crate::forge::Limits,
}
impl Open {
    pub(crate) fn new(project: u32, next: &mut u64, limits: &crate::Limits, out: &mut Queue<super::Request>) -> Self {
        let mut follows = None;
        if let Some(subject) = crate::forge::follows::watch(project, &limits.forge) {
            let handle = handle(next);
            out.push(super::Request::Client(jig_client::Event::Watch { handle, subject }));
            follows = Some(handle);
        }
        let standing = handle(next);
        let query = c::TaskQuery {
            parts: List::with_capacity(0),
            project: Some(project),
            label: Some(3),
            work_roots: false,
            order: c::QueryOrder::Number,
            requester: None,
            root: None,
            parent: None,
            phase: None,
            executor: None,
            tracked: None,
        };
        out.push(super::Request::Client(jig_client::Event::Watch {
            handle: standing,
            subject: jig_client::Watchable::Jig(c::Subject::Tasks { query, window: limits.client.domain.rows }),
        }));
        let dial = DialWatch::open(next, limits.forge, out);
        Self { dial, follows, standing, limits: limits.forge }
    }
    pub(crate) fn leave(&self, out: &mut Queue<super::Request>) {
        if let Some(handle) = self.follows {
            out.push(super::Request::Client(jig_client::Event::Unwatch { handle }));
        }
        if let Some(dial) = &self.dial {
            dial.leave(out);
        }
        out.push(super::Request::Client(jig_client::Event::Unwatch { handle: self.standing }));
    }
    pub(crate) fn told(&self, told: &jig_client::Told) -> bool {
        let handle = match told {
            jig_client::Told::Changed { handle } | jig_client::Told::Ended { handle, .. } => *handle,
            jig_client::Told::Link { .. }
            | jig_client::Told::Kept { .. }
            | jig_client::Told::Answered { .. }
            | jig_client::Told::Pending { .. }
            | jig_client::Told::Dropped { .. }
            | jig_client::Told::Text { .. }
            | jig_client::Told::Page { .. } => return false,
        };
        DialWatch::holds(self.dial.as_ref(), handle) || Some(handle) == self.follows || handle == self.standing
    }
    fn follows_too_large(&self, client: &jig_client::Client) -> Option<jig_client::TooLarge> {
        client.document(self.follows?)?.too_large
    }
    fn panel(&self, client: &jig_client::Client) -> Option<w::FollowsPanel> {
        let doc = client.document(self.follows?)?;
        if doc.too_large.is_some() || doc.state == jig_client::State::Ended {
            return None;
        }
        let jig_client::Latest::Family(record) = doc.latest? else { return None };
        temper_client_protocol_wire::decode_follows_panel(&record.bytes, &crate::forge::wire_limits(&self.limits)?)
    }
    fn standing(&self, client: &jig_client::Client, project: u32) -> Box<[Standing]> {
        if let Some(doc) = client.document(self.standing)
            && doc.too_large.is_none()
            && doc.state != jig_client::State::Ended
            && let Some(jig_client::Latest::Jig(c::Delivery::Tasks(tasks))) = doc.latest
        {
            return standing(tasks.rows.as_slice(), project);
        }
        Box::default()
    }
}
fn handle(next: &mut u64) -> jig_client::Handle {
    let handle = jig_client::Handle { asker: crate::owner::Owner::Pages.asker(), number: *next };
    *next = next.checked_add(1).expect("page handles fit");
    handle
}
