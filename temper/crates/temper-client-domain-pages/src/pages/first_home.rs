//! The frozen Welcome submission and Home's first-repository recovery (client/pages/welcome.md, 1.3; home-to-begin.md, 1).
use super::{Pages, Request, choose_project, contains, copy_all, copy_rows, me_handle, project_name_bytes, welcome};
use crate::forge::{self, forges, listed};
use crate::{Address, Limits, Step, owner::Owner};
use alloc::boxed::Box;
use jig_client::{Ask, Client, Key, Outcome, Told, contract as c};
use skein_lib::{Env, List, Queue};
use temper_client_protocol_wire::{self as wire, v1 as w};
use welcome::{Adopting, AdoptionEnded, Ended, First, FirstSource, Submitted, Target};

pub(super) fn make_default(pages: &mut Pages, client: &Client, out: &mut Queue<Request>) {
    if pages.address != (Address::Welcome { step: Step::Ready })
        || pages.default_project.busy()
        || pages.welcome_waiting()
        || !pages.welcome_ready
    {
        return;
    }
    let Some(me) = live_me(client) else { return };
    pages.welcome_discovery.pressed();
    // An unknown can only recover the submitted name, never a follow-up write.
    if let Some(Ended::Unknown) = &pages.default_project.ended
        && let Some(submitted) = &pages.default_project.submitted
        && submitted.party == me.party.number
        && let Some(project) = named(me, &submitted.name)
    {
        pages.default_project.project = Some(project);
        open_home(pages, client, out);
        return;
    }
    let offered = pages.welcome_offered();
    let Ok(name) = c::Text::new(pages.default_project.asked(&offered).into(), project_name_bytes()) else { return };
    if name.bytes().is_empty() {
        pages.default_project.unnamed = true;
        return;
    }
    let target = if let Some(first) = pages.welcome_first() {
        Target::First(first.clone())
    } else if let Some(copies) = pages.welcome_copies() {
        Target::Copies(copies.clone())
    } else {
        Target::None
    };
    let key = next_key(pages);
    let state = &mut pages.default_project;
    state.unnamed = false;
    state.making = Some(key);
    state.ended = None;
    state.submitted = Some(Submitted { party: me.party.number, name: name.bytes().into(), target });
    out.push(Request::Client(jig_client::Event::Send {
        key,
        name: None,
        request: Ask::Jig(Box::new(c::Ask::MakeProject { name, policy: 1 })),
    }));
}

/// Ask once for the current Welcome observation and start Ready's bounded wait.
pub fn discover(pages: &mut Pages, env: &Env<Limits>) -> Option<Request> {
    let Address::Welcome { .. } = pages.address else { return None };
    if pages.default_project.busy() {
        return None;
    }
    let ask = pages.welcome_discovery.ask()?;
    let request =
        forge::family::scoped_request(c::Scope::Deployment, w::Request::WelcomeRepository(ask), &env.limits.forge)?;
    let key = next_key(pages);
    pages.welcome_discovery.asked(key, env.now.saturating_add(env.limits.client.domain.requests.most));
    pages.shown = pages.shown.checked_add(1).expect("pages shown fits");
    Some(Request::Client(jig_client::Event::Send { key, name: None, request }))
}

fn next_key(pages: &mut Pages) -> Key {
    pages.serial = pages.serial.checked_add(1).expect("pages keys fit");
    Key { asker: Owner::Welcome.asker(), number: pages.serial }
}

pub(super) fn live_me(client: &Client) -> Option<&c::Me> {
    let jig_client::Document {
        state: jig_client::State::Live,
        latest: Some(jig_client::Latest::Jig(c::Delivery::Me(me))),
        ..
    } = client.document(me_handle())?
    else {
        return None;
    };
    Some(me)
}

fn named(me: &c::Me, name: &[u8]) -> Option<u32> {
    for row in &me.projects {
        if row.name.bytes().eq_ignore_ascii_case(name) {
            return Some(row.project);
        }
    }
    None
}

pub(super) fn told(
    pages: &mut Pages,
    env: &Env<Limits>,
    client: &Client,
    told: &Told,
    out: &mut Queue<Request>,
) -> bool {
    let (key, outcome) = match told {
        Told::Kept { key, request } if key.asker == Owner::Welcome.asker() => {
            restore(pages, env, client, *key, request);
            return true;
        }
        Told::Answered { key, outcome } if key.asker == Owner::Welcome.asker() => (*key, outcome),
        Told::Pending { key } if key.asker == Owner::Welcome.asker() => return true,
        Told::Kept { .. }
        | Told::Answered { .. }
        | Told::Pending { .. }
        | Told::Link { .. }
        | Told::Dropped { .. }
        | Told::Changed { .. }
        | Told::Text { .. }
        | Told::Ended { .. }
        | Told::Page { .. } => return false,
    };
    if pages.welcome_discovery.answered(key, outcome, &pages.default_project, env) {
        return true;
    }
    if pages.default_project.making == Some(key) {
        project_answered(pages, env, client, outcome, out);
    } else {
        let mut project = None;
        for (number, adopting) in &pages.adopting {
            if adopting.out == Some(key) {
                project = Some(*number);
                break;
            }
        }
        if let Some(project) = project {
            adoption_answered(pages, env, client, project, outcome, out);
        }
    }
    true
}

fn restore(pages: &mut Pages, env: &Env<Limits>, client: &Client, key: Key, request: &Ask) {
    let Some(kept) = client.pending(key) else { return };
    pages.serial = pages.serial.max(key.number);
    if let Ask::Jig(request) = request {
        if let c::Ask::MakeProject { name, policy: 1 } = request.as_ref()
            && !pages.default_project.busy()
        {
            pages.default_project.making = Some(key);
            // MakeProject carries no repository intent. Never invent the lost handoff.
            pages.default_project.submitted =
                Some(Submitted { party: kept.party, name: name.bytes().into(), target: Target::None });
        }
        return;
    }
    if let Some((project, first)) = decode(request, env.limits.forge) {
        pages
            .adopting
            .insert(
                project,
                Adopting { project, first, out: Some(key), ended: None, party: kept.party, checking: false },
            )
            .expect("one tracked first home per project");
    }
}

fn project_answered(
    pages: &mut Pages,
    env: &Env<Limits>,
    client: &Client,
    outcome: &Outcome,
    out: &mut Queue<Request>,
) {
    let state = &mut pages.default_project;
    state.making = None;
    match outcome {
        Outcome::Answered(jig_client::Answered::Jig(c::Answer::Done(c::Outcome::Document(
            c::DocumentOutcome::ProjectMade { project },
        )))) => state.project = Some(*project),
        Outcome::Answered(jig_client::Answered::Jig(c::Answer::Refused { refusal, .. })) => {
            if *refusal == c::Refusal::NameTaken
                && let Some(me) = live_me(client)
                && let Some(submitted) = &state.submitted
                && submitted.party == me.party.number
            {
                state.project = named(me, &submitted.name);
            }
            if state.project.is_none() {
                state.ended = Some(Ended::Refused(refusal.clone()));
                state.submitted = None;
            }
        }
        Outcome::Answered(jig_client::Answered::Family(_) | jig_client::Answered::Jig(c::Answer::Done(_)))
        | Outcome::NotKept
        | Outcome::Unknown
        | Outcome::Limit
        | Outcome::Unconfirmed
        | Outcome::Held
        | Outcome::Unsent
        | Outcome::Full { .. }
        | Outcome::Lost => state.ended = Some(Ended::Unknown),
    }
    project_chosen(pages, env, client, out);
}

pub(super) fn project_chosen(pages: &mut Pages, env: &Env<Limits>, client: &Client, out: &mut Queue<Request>) {
    let state = &pages.default_project;
    let Some(submitted) = &state.submitted else { return };
    let Some(me) = live_me(client) else { return };
    if submitted.party != me.party.number {
        // Jig keeps this request scoped to its person; it cannot bind this Ready.
        pages.default_project = welcome::DefaultProject::new();
        return;
    }
    if state.until.is_some() {
        return;
    }
    let Some(project) = state.project else {
        if state.ended == Some(Ended::Unknown)
            && let Some(project) = named(me, &submitted.name)
        {
            pages.default_project.project = Some(project);
            open_home(pages, client, out);
        }
        return;
    };
    if !contains(me, Some(project)) {
        return;
    }
    if let Some(rows) = live_rows(env, client)
        && listed::without_repository(&rows, None, project) == Some(true)
    {
        match &submitted.target {
            Target::First(first)
                if match first.source {
                    FirstSource::Made => welcome::eligible(first, &rows),
                    FirstSource::Selected { .. } => pages.welcome_discovery.eligible(first, &rows),
                } =>
            {
                let first = first.clone();
                if send(pages, env, project, me.party.number, first, out) {
                    pages.default_project.until = Some(env.now.saturating_add(env.limits.client.domain.requests.most));
                    return;
                }
            }
            Target::Copies(copies) if copy_forge(&rows, copies.forge) => {
                let copies = copies.clone();
                copy_all(pages, env, client, project, &copies, out);
            }
            Target::First(_) | Target::Copies(_) | Target::None => {}
        }
    }
    open_home(pages, client, out);
}

fn copy_forge(rows: &forges::State, forge: u16) -> bool {
    let forges::State::Rows(rows) = rows else { return false };
    for row in rows {
        if row.number == forge
            && row.kind == forges::Kind::Forgejo
            && (row.mode == forges::Mode::Owned || row.mode == forges::Mode::Managed)
            && let forges::Connection::Connected { .. } = row.connection
        {
            return row.ended.is_none();
        }
    }
    false
}

fn open_home(pages: &mut Pages, client: &Client, out: &mut Queue<Request>) {
    let Some(project) = pages.default_project.project.take() else { return };
    let submitted = pages.default_project.submitted.take();
    pages.default_project.until = None;
    pages.default_project.ended = None;
    if let Some(me) = pages.me(client)
        && let Some(submitted) = submitted
        && submitted.party == me.party.number
        && contains(me, Some(project))
    {
        choose_project(pages, client, project);
        out.push(Request::Show { address: Address::Home { project } });
    }
}

pub(super) fn fire(pages: &mut Pages, env: &Env<Limits>, client: &Client, out: &mut Queue<Request>) {
    if pages.welcome_discovery.expire(env.now) {
        pages.shown = pages.shown.checked_add(1).expect("pages shown fits");
    }
    if let Some(until) = pages.default_project.until
        && env.now >= until
    {
        // Presentation only; the request table can still replay or answer this ask.
        if let Some(project) = pages.default_project.project
            && let Some(adopting) = pages.adopting(project)
            && let Some(key) = adopting.out
            && client.pending(key).is_none()
        {
            adoption_answered(pages, env, client, project, &Outcome::Unknown, out);
        }
        open_home(pages, client, out);
        pages.shown = pages.shown.checked_add(1).expect("pages shown fits");
    }
}

fn live_rows(env: &Env<Limits>, client: &Client) -> Option<forges::State> {
    if !listing_current(client) {
        return None;
    }
    let rows = copy_rows(env, client);
    let forges::State::Rows(_) = rows else { return None };
    Some(rows)
}

pub(super) fn listing_current(client: &Client) -> bool {
    if let Some(document) = client.document(forges::handle()) {
        document.state == jig_client::State::Live && document.latest.is_some()
    } else {
        false
    }
}

/// The still-eligible first-home offer after an answer, or the ordinary one on a cold Home.
pub(super) fn retry(pages: &mut Pages, env: &Env<Limits>, client: &Client, project: u32, out: &mut Queue<Request>) {
    let Some(me) = live_me(client) else { return };
    if !contains(me, Some(project)) {
        return;
    }
    let Some(rows) = live_rows(env, client) else { return };
    if listed::without_repository(&rows, None, project) != Some(true) {
        return;
    }
    let first = if let Some(previous) = pages.adopting(project) {
        if previous.out.is_some()
            || previous.ended == Some(AdoptionEnded::Adopted)
            || previous.checking
            || !welcome::eligible(&previous.first, &rows)
        {
            return;
        }
        previous.first.clone()
    } else {
        let Some(first) = welcome::first(&rows) else { return };
        first
    };
    send(pages, env, project, me.party.number, first, out);
}

fn send(
    pages: &mut Pages,
    env: &Env<Limits>,
    project: u32,
    party: u64,
    first: First,
    out: &mut Queue<Request>,
) -> bool {
    if let Some(previous) = pages.adopting(project)
        && (previous.out.is_some() || previous.checking || previous.ended == Some(AdoptionEnded::Adopted))
    {
        return false;
    }
    let source = match first.source {
        FirstSource::Made => w::FirstSource::Made,
        FirstSource::Selected { installation, repository } => {
            w::FirstSource::Selected(w::SelectedFirst { installation, repository })
        }
    };
    let ask =
        w::AdoptFirst { project, forge: first.forge, owner: first.owner.clone(), name: first.name.clone(), source };
    let Some(request) =
        forge::family::scoped_request(c::Scope::Project(project), w::Request::AdoptFirst(ask), &env.limits.forge)
    else {
        return false;
    };
    let key = next_key(pages);
    pages
        .adopting
        .insert(project, Adopting { project, first, party, out: Some(key), ended: None, checking: false })
        .expect("one tracked first home per project");
    out.push(Request::Client(jig_client::Event::Send { key, name: None, request }));
    true
}

fn decode(request: &Ask, limits: forge::Limits) -> Option<(u32, First)> {
    let Ask::Family { scope: c::Scope::Project(project), record } = request else { return None };
    if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
        return None;
    }
    let w::Request::AdoptFirst(first) = wire::decode_requesting(&record.bytes, &forge::wire_limits(&limits)?)?.request
    else {
        return None;
    };
    if *project != first.project {
        return None;
    }
    let source = match first.source {
        w::FirstSource::Made => FirstSource::Made,
        w::FirstSource::Selected(row) => {
            FirstSource::Selected { installation: row.installation, repository: row.repository }
        }
    };
    Some((first.project, First { forge: first.forge, owner: first.owner, name: first.name, source }))
}

fn adoption_answered(
    pages: &mut Pages,
    env: &Env<Limits>,
    client: &Client,
    project: u32,
    outcome: &Outcome,
    out: &mut Queue<Request>,
) {
    let adopting = pages.adopting.get_mut(&project).expect("tracked first home");
    let answer = match outcome {
        Outcome::Answered(answered) => forge::answer(&env.limits, answered).unwrap_or(forge::Answer::Unknown),
        Outcome::Unknown
        | Outcome::Limit
        | Outcome::Held
        | Outcome::NotKept
        | Outcome::Unsent
        | Outcome::Full { .. }
        | Outcome::Lost
        | Outcome::Unconfirmed => forge::Answer::Unknown,
    };
    adopting.out = None;
    adopting.ended = Some(match answer {
        forge::Answer::Adopted(_) => AdoptionEnded::Adopted,
        forge::Answer::Unknown => AdoptionEnded::Unknown,
        refused @ (forge::Answer::CoreRefused(_)
        | forge::Answer::ForgeRefused(_)
        | forge::Answer::EntranceRefused(_)) => AdoptionEnded::Refused(refused),
    });
    if adopting.ended == Some(AdoptionEnded::Unknown) {
        adopting.checking = true;
        if !pages.refreshing_first_home
            && let Some(subject) = forges::watch(&env.limits.forge)
        {
            pages.refreshing_first_home = true;
            let handle = forges::handle();
            // Release the previous digest: a fresh observation, not the held rows, reconciles the unknown.
            out.push(Request::Client(jig_client::Event::Unwatch { handle }));
            out.push(Request::Client(jig_client::Event::Watch { handle, subject }));
        }
    }
    if adopting.ended == Some(AdoptionEnded::Adopted)
        && let Some(rows) = live_rows(env, client)
        && listed::without_repository(&rows, None, project) == Some(false)
    {
        pages.adopting.remove(&project);
    }
    if pages.default_project.project == Some(project) && pages.default_project.until.is_some() {
        open_home(pages, client, out);
    }
}

/// A delivered shared forge listing resolves unknowns and supersedes local confirmations.
pub fn observed(pages: &mut Pages, client: &Client, rows: &forges::State) {
    if !listing_current(client) {
        return;
    }
    let forges::State::Rows(_) = rows else { return };
    pages.refreshing_first_home = false;
    let mut observed = List::uncapped();
    for (project, adopting) in &pages.adopting {
        if adopting.out.is_none() {
            observed.push(*project).expect("at most the tracked first homes");
        }
    }
    for project in &observed {
        if listed::without_repository(rows, None, *project) == Some(false) {
            pages.adopting.remove(project);
        } else if let Some(adopting) = pages.adopting.get_mut(project) {
            adopting.checking = false;
        }
    }
}
