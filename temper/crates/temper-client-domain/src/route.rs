//! Route the shared client's tells to temper's owning child.
use crate::{Action, Address, Domain, Event, Fact, Limits, Place, Request, forge, owner::Owner};
use skein_lib::{Env, List, Queue};
pub(crate) fn forge(root: &mut Domain, env: &Env<Limits>, event: forge::Event, out: &mut Queue<Request>) {
    let approvals = approvals_changed(&event);
    let mut child = Queue::uncapped();
    forge::step(&mut root.forge, &env.with(env.limits.forge), event, &mut child);
    route_forge(root, env, &mut child, out);
    if crate::playground_restart::parked(root) {
        return;
    }
    if approvals {
        let mut pages = Queue::uncapped();
        crate::pages::needs::reconcile_address(&mut root.pages, &root.client, root.forge.approvals(), &mut pages);
        route_pages(root, env, &mut pages, out);
    }
    crate::pages::decided::reconcile(&mut Routed { root, out }, env);
    crate::pages::home::look(&mut Routed { root, out }, env);
}
#[expect(clippy::match_like_matches_macro, reason = "the step subset does not use matches!")]
fn approvals_changed(event: &forge::Event) -> bool {
    if let forge::Event::Approvals { .. } = event { true } else { false }
}
#[expect(clippy::too_many_lines, reason = "the root dispatch names every boundary event")]
pub(crate) fn event(root: &mut Domain, env: &Env<Limits>, event: Event, out: &mut Queue<Request>) {
    if blocked_during_restart(root, env, &event, out) {
        return;
    }
    if let Event::Act { .. } = &event {
        crate::pages::acted(&mut root.pages);
    }
    match event {
        Event::Push(report) => pages(root, env, crate::pages::Event::Push(report), out),
        Event::Lends { terminal } => {
            crate::pages::accounts::terminal_login::offer(&mut Routed { root, out }, env, terminal);
        }
        Event::AskApproval { port } => crate::asked::ask(root, env, port, out),
        Event::Granted { grant } => crate::asked::granted(root, env, grant, out),
        Event::Launchpad => {
            let mut requests = Queue::uncapped();
            root.pages.enable_launchpad(&mut requests);
            crate::pages::launchpad::configure_projects(&mut root.pages, env, &root.client, &mut requests);
            route_pages(root, env, &mut requests, out);
        }
        Event::OpenTerminalChange { task, known } => crate::terminal_change::open(root, env, task, known, out),
        Event::CloseTerminalChange => crate::terminal_change::close(root, env, out),
        Event::TerminalChangeRefusalSeen => crate::terminal_change::clear_refusal(root),
        Event::Projects { open } => {
            let mut requests = Queue::uncapped();
            crate::pages::launchpad::projects(&mut root.pages, env, &root.client, open, &mut requests);
            route_pages(root, env, &mut requests, out);
        }
        Event::StatusTab { shown } => {
            let mut requests = Queue::uncapped();
            crate::pages::launchpad::status_tab(&mut root.pages, env, &root.client, shown, &mut requests);
            route_pages(root, env, &mut requests, out);
            if shown && root.pages.launchpad_status_tab().is_some() {
                crate::pages::home::look(&mut Routed { root, out }, env);
            }
        }
        Event::Config => {
            let mut requests = Queue::uncapped();
            let against = root.forge.settings_newest().unwrap_or(0);
            crate::pages::launchpad::config(&mut root.pages, &root.client, &env.limits, against, &mut requests);
            route_pages(root, env, &mut requests, out);
        }
        Event::ScreenLeft => pages(
            root,
            env,
            crate::pages::Event::Act { act: crate::pages::Act::Terminal(crate::pages::terminal::Act::Dismiss) },
            out,
        ),
        Event::Visibility { shown } => crate::pages::home::visibility(&mut Routed { root, out }, env, shown),
        Event::LookKept { look } => root.pages.restore_look(look),
        Event::Copied { token, written } => root.copy.copied(env.now, token, written),
        Event::Files { files, more } => pages(root, env, crate::pages::Event::Files { files, more }, out),
        Event::Saved { task, number, saved } => {
            pages(root, env, crate::pages::Event::Saved { task, number, saved }, out);
        }
        Event::Start { address, kept, with } => {
            if !root.unlinked {
                client(root, env, jig_client::Event::Start { kept }, out);
            }
            // Start restores the client; sign-in must precede the page's one-shot reads.
            if let Some(with) = with {
                client(root, env, jig_client::Event::SignIn { with }, out);
            }
            told(root, env, jig_client::Told::Link { link: root.client.link().state }, out);
            pages(root, env, crate::pages::Event::Started, out);
            went(root, env, Place::Address(address), false, out);
        }
        Event::Went { place } => went(root, env, place, false, out),
        Event::Returned { place } => went(root, env, place, true, out),
        Event::Act { action } => match action {
            Action::LoginEnded { number, exit } => {
                crate::pages::accounts::terminal_login::ended(&mut Routed { root, out }, env, number, exit);
            }
            Action::Approve(act) => crate::approve::act(root, act),
            Action::Copy { words } => root.copy.press(words, out),
            Action::Pages(crate::pages::Act::SignOut) => {
                root.signed_out = true;
                root.authorization_revision = root.authorization_revision.checked_add(1).expect("revision fits");
                pages(root, env, crate::pages::Event::Act { act: crate::pages::Act::SignOut }, out);
            }
            Action::Pages(crate::pages::Act::RetryPlayground) => crate::playground::start(root, env, true, out),
            Action::Pages(crate::pages::Act::Playground) => crate::playground::start(root, env, false, out),
            Action::Playground(act) => crate::playground::act(root, env, act, out),
            Action::Pages(crate::pages::Act::Suggest { cue }) => suggest(root, env, cue, out),
            Action::Pages(crate::pages::Act::Decided(act)) => {
                crate::pages::decided::act(&mut Routed { root, out }, env, act);
            }
            Action::Pages(crate::pages::Act::Go { address }) if root.unreleased().hides(&address) => {
                went(root, env, Place::Missing, false, out);
            }
            Action::Pages(act) => pages(root, env, crate::pages::Event::Act { act }, out),
            Action::Forge(act) => forge(root, env, forge::Event::Act { act }, out),
        },
        Event::Client { event } => client(root, env, event, out),
        Event::StreamWoke => stream_gone_retry_now(root, env, jig_client::PromptRetry::StreamAndWatches, out),
        Event::Forge(event) => forge(root, env, event, out),
        Event::SignInAddress { value } => pages(root, env, crate::pages::Event::SignInAddress { value }, out),
        Event::AccountKey { value } => pages(root, env, crate::pages::Event::AccountKey { value }, out),
        Event::SignInKept { source, address, refused } => {
            pages(root, env, crate::pages::Event::SignInKept { source, address, refused }, out);
        }
        Event::TabRefused => crate::sign_in_tab::refused(root),
        Event::SignedOut => client(root, env, jig_client::Event::Up { up: jig_client::Up::SignedOut }, out),
    }
    reconcile_pages(root, env, out);
}

fn reconcile_pages(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    if !crate::playground_restart::parked(root) {
        crate::pages::launchpad::reconcile(&mut Routed { root, out }, env);
        // Findings subscriptions follow the event's foreground reads and acts.
        crate::pages::findings::reconcile(&mut Routed { root, out }, env);
    }
}

fn blocked_during_restart(root: &mut Domain, env: &Env<Limits>, event: &Event, out: &mut Queue<Request>) -> bool {
    if !root.playground_restart_held() {
        return false;
    }
    if let Event::Act { action: Action::Playground(crate::PlaygroundAct::StartOver) } = event {
        crate::playground_restart::retry(root, env, out);
        return true;
    }
    if let Event::Act { action: Action::Pages(crate::pages::Act::SignOut) }
    | Event::SignedOut
    | Event::Client { event: jig_client::Event::SignIn { .. } | jig_client::Event::SignOut } = event
    {
        crate::playground_restart::cancel(root);
    } else if let Event::Act { .. }
    | Event::Went { .. }
    | Event::Returned { .. }
    | Event::Forge(_)
    | Event::Files { .. }
    | Event::Saved { .. }
    | Event::ScreenLeft = event
    {
        return true;
    }
    false
}

fn went(root: &mut Domain, env: &Env<Limits>, place: Place, returned: bool, out: &mut Queue<Request>) {
    crate::terminal_change::leave(root, env, out);
    let place = if let Place::Address(address) = &place
        && root.unreleased().hides(address)
    {
        Place::Missing
    } else {
        place
    };
    crate::authorize::went(root, &place);
    crate::approve::went(root, &place);
    match place {
        Place::Address(address) => went_address(root, env, address, returned, out),
        Place::Named { name, page } => {
            crate::playground::leaving_page(root);
            crate::playground::page(root, true);
            pages(root, env, crate::pages::Event::Named { name, page, returning: returned }, out);
            crate::playground::navigated(root);
            went_forge(root, env, out);
        }
        Place::Root | Place::Missing => {
            crate::playground::leaving_page(root);
            crate::playground::page(root, true);
            pages(root, env, crate::pages::Event::Root, out);
            crate::playground::navigated(root);
            forge(root, env, forge::Event::Left, out);
        }
        Place::Approve { .. } | Place::Authorize { .. } | Place::AuthorizeMalformed | Place::Public(_) => {
            crate::playground::leaving_page(root);
            crate::playground::page(root, false);
            pages(root, env, crate::pages::Event::Left, out);
            forge(root, env, forge::Event::Left, out);
        }
    }
}
fn went_address(root: &mut Domain, env: &Env<Limits>, address: Address, returned: bool, out: &mut Queue<Request>) {
    crate::playground::page(root, true);
    crate::playground::navigating(root, &address);
    crate::playground::will_navigate(root, &address);
    let event =
        if returned { crate::pages::Event::Returned { address } } else { crate::pages::Event::Went { address } };
    pages(root, env, event, out);
    crate::playground::navigated(root);
    went_forge(root, env, out);
}

fn went_forge(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    if let Address::Adopt { project } = *root.pages.address() {
        forge(root, env, forge::Event::Went { address: forge::Address::Adopt { project } }, out);
    } else {
        forge(root, env, forge::Event::Left, out);
    }
}
pub(crate) fn park_playground(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let mut child = Queue::uncapped();
    crate::pages::park_playground(&mut root.pages, &root.client, &env.limits, &mut child);
    route_pages(root, env, &mut child, out);
    root.home_watches = skein_lib::Map::with_capacity(root.home_watches.capacity());
    forge(root, env, forge::Event::Left, out);
    forge(root, env, forge::Event::Panel { subject: None }, out);
}

pub(crate) fn playground_home(root: &mut Domain, env: &Env<Limits>, project: u32, out: &mut Queue<Request>) {
    let address = Address::Home { project };
    went_address(root, env, address.clone(), false, out);
    out.push(Request::Show { address, replace: true });
}

pub(crate) fn pages(root: &mut Domain, env: &Env<Limits>, event: crate::pages::Event, out: &mut Queue<Request>) {
    if crate::playground_restart::parked(root) {
        return;
    }
    let mut child = Queue::uncapped();
    playground_facts(root);
    root.pages.push = match root.forge.deployment() {
        Some(answer) => answer.push,
        None => None,
    };
    let task_document = match &event {
        crate::pages::Event::Told {
            told: jig_client::Told::Changed { handle } | jig_client::Told::Page { handle, .. },
        } => match root.pages.task() {
            Some(task) => *handle == task.document,
            None => false,
        },
        crate::pages::Event::Push(_)
        | crate::pages::Event::Files { .. }
        | crate::pages::Event::Saved { .. }
        | crate::pages::Event::Started
        | crate::pages::Event::Root
        | crate::pages::Event::Named { .. }
        | crate::pages::Event::Left
        | crate::pages::Event::SignInKept { .. }
        | crate::pages::Event::SignInAddress { .. }
        | crate::pages::Event::AccountKey { .. }
        | crate::pages::Event::Went { .. }
        | crate::pages::Event::Returned { .. }
        | crate::pages::Event::Act { .. }
        | crate::pages::Event::Told { .. }
        | crate::pages::Event::Link { .. } => false,
    };
    let me_changed = if let crate::pages::Event::Told { told: jig_client::Told::Changed { handle } } = &event {
        *handle == crate::pages::me_handle()
    } else {
        false
    };
    let resolving_link = if let crate::pages::Event::Link { .. } = &event { root.pages.root_pending() } else { false };
    #[expect(clippy::match_like_matches_macro, reason = "the step subset does not use matches!")]
    let opening_dashboard = if let crate::pages::Event::Act { act: crate::pages::Act::OpenDashboard { .. } } = &event {
        true
    } else {
        false
    };
    let adopting = if let Address::Adopt { project } = root.pages.address() { Some(*project) } else { None };
    crate::pages::routed_step(&mut Routed { root, out }, env, event, &mut child);
    if me_changed || resolving_link || opening_dashboard {
        if let Address::Adopt { project } = *root.pages.address() {
            if adopting != Some(project) {
                forge(root, env, forge::Event::Went { address: forge::Address::Adopt { project } }, out);
            }
        } else if adopting.is_some() {
            forge(root, env, forge::Event::Left, out);
        }
    }
    route_pages(root, env, &mut child, out);
    let unchanged = panel_subject(root, env, out);
    if unchanged
        && task_document
        && let Some(subject) = wanted_panel(root)
    {
        refresh_panel(root, env, subject, false, out);
    }
    crate::pages::decided::reconcile(&mut Routed { root, out }, env);
    crate::pages::home::look(&mut Routed { root, out }, env);
}

fn wanted_panel(root: &Domain) -> Option<forge::panel::Subject> {
    if let Some(subject) = root.terminal_change.subject() {
        return Some(subject);
    }
    root.pages.task()?.panel(&root.client, root.forge_number())
}

pub(crate) fn panel_subject(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) -> bool {
    let subject = wanted_panel(root);
    let watched = match root.forge.panel() {
        Some(panel) => Some(panel.subject),
        None => None,
    };
    if watched != subject {
        forge(root, env, forge::Event::Panel { subject }, out);
    }
    watched == subject
}

fn refresh_panel(
    root: &mut Domain,
    env: &Env<Limits>,
    subject: forge::panel::Subject,
    from_ending: bool,
    out: &mut Queue<Request>,
) {
    if root.terminal_change.subject() == Some(subject) {
        crate::terminal_change::refresh(root, env, subject, from_ending, out);
        return;
    }
    let forge_number = root.forge_number();
    if let Some(page) = root.pages.task_mut()
        && page.panel(&root.client, forge_number) == Some(subject)
        && let Some(task) = page.document(&root.client)
        && task.chip.task == page.number
        && forge::panel::refreshable(task, forge_number)
        && page.panel_reopened_at != Some(task.activity)
    {
        if from_ending {
            // Only a finished Change can recover without a later document; bound
            // missing-record replies to one immediate reopen per document.
            if task.chip.phase != jig_client::contract::Phase::Ended {
                return;
            }
            page.panel_reopened_at = Some(task.activity);
        }
        forge(root, env, forge::Event::RefreshPanel { subject }, out);
    }
}

pub(crate) fn fire_pages(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    if crate::playground_restart::parked(root) {
        return;
    }
    let mut child = Queue::uncapped();
    crate::pages::fire(&mut root.pages, env, &root.client, &mut child);
    route_pages(root, env, &mut child, out);
    crate::pages::home::fire(&mut Routed { root, out }, env);
}

pub(crate) fn route_pages(
    root: &mut Domain,
    env: &Env<Limits>,
    child: &mut Queue<crate::pages::Request>,
    out: &mut Queue<Request>,
) {
    for _ in 0..child.len() {
        page_request(root, env, child.pop().expect("counted pages output"), out);
    }
}
fn page_request(root: &mut Domain, env: &Env<Limits>, request: crate::pages::Request, out: &mut Queue<Request>) {
    match request {
        crate::pages::Request::Push(duty) => out.push(Request::Push(duty)),
        crate::pages::Request::Pick { files, bytes } => out.push(Request::Pick { files, bytes }),
        crate::pages::Request::Save { task, number, name, bytes } => {
            out.push(Request::Save { task, number, name, bytes });
        }
        crate::pages::Request::Screen { on } => out.push(Request::Screen { on }),
        crate::pages::Request::KeepLook { look } => out.push(Request::KeepLook { look }),
        crate::pages::Request::OpenTab { provider } => {
            root.tab = root.pages.sign_in_key();
            out.push(Request::Tab { tab: crate::Tab::Open { opening: crate::Opening::SignIn { provider } } });
        }
        crate::pages::Request::Client(event) => page_client(root, env, event, out),
        crate::pages::Request::Replace { address } => {
            crate::playground::navigating(root, &address);
            out.push(Request::Show { address, replace: true });
        }
        crate::pages::Request::Show { address } => {
            crate::playground::navigating(root, &address);
            out.push(Request::Show { address, replace: false });
        }
    }
}

fn page_client(root: &mut Domain, env: &Env<Limits>, event: jig_client::Event, out: &mut Queue<Request>) {
    if let jig_client::Event::Watch { handle, subject } = event {
        root.home_watches.remove(&handle);
        let waiting_home =
            if let Address::Home { .. } = root.pages.address() { !root.pages.launchpad_enabled() } else { false };
        if (waiting_home || handle == forge::forges::handle())
            && root.client.watch_waits_for_close(&subject)
            && root.home_watches.len() < root.home_watches.capacity()
        {
            root.home_watches.insert(handle, subject).expect("room for a deferred Home watch");
        } else {
            client(root, env, jig_client::Event::Watch { handle, subject }, out);
        }
    } else {
        if let jig_client::Event::Unwatch { handle } = &event {
            root.home_watches.remove(handle);
        }
        client(root, env, event, out);
    }
}

/// The departing page's closing watches still count toward Jig's limit.
/// Offer Home's waiting watches once the client has taken the close answers.
pub(crate) fn admit_home_watches(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    for _ in 0..root.home_watches.len() {
        let Some((&handle, subject)) = root.home_watches.first() else { break };
        if root.client.watch_waits_for_close(subject) {
            break;
        }
        let subject = root.home_watches.remove(&handle).expect("waiting Home watch");
        client(root, env, jig_client::Event::Watch { handle, subject }, out);
    }
}

pub(crate) fn route_forge(
    root: &mut Domain,
    env: &Env<Limits>,
    child: &mut Queue<forge::Request>,
    out: &mut Queue<Request>,
) {
    for _ in 0..child.len() {
        match child.pop().expect("counted forge output") {
            forge::Request::Repositories { project } => {
                out.push(Request::Show { address: Address::Repositories { project }, replace: false });
            }
            forge::Request::ConnectForge { forge } => {
                let choice = Some(crate::Choice::Forge(forge));
                let address = match root.pages.address() {
                    Address::ConnectForge {
                        forge: Some(crate::Choice::Managed | crate::Choice::Owned | crate::Choice::GitHub),
                    } => Address::ConnectForge { forge: choice },
                    Address::Welcome { step: crate::Step::Forge { forge: Some(crate::Choice::Managed) } } => {
                        Address::Welcome { step: crate::Step::Forge { forge: choice } }
                    }
                    Address::AllHome
                    | Address::Inbox { .. }
                    | Address::InboxDetail { .. }
                    | Address::Chats { .. }
                    | Address::NewChat
                    | Address::Told
                    | Address::Remembered
                    | Address::Members
                    | Address::Limits
                    | Address::Accounts
                    | Address::Forges
                    | Address::ConnectForge { .. }
                    | Address::ConnectModel { .. }
                    | Address::Welcome { .. }
                    | Address::Chat { .. }
                    | Address::Talk { .. }
                    | Address::Task { .. }
                    | Address::Work { .. }
                    | Address::Home { .. }
                    | Address::WorkOverview { .. }
                    | Address::Changes { .. }
                    | Address::Team { .. }
                    | Address::Settings { .. }
                    | Address::Models { .. }
                    | Address::Builders { .. }
                    | Address::Role { .. }
                    | Address::Rule { .. }
                    | Address::Repositories { .. }
                    | Address::Goals { .. }
                    | Address::Waits { .. }
                    | Address::Tasks { .. }
                    | Address::Ask { .. }
                    | Address::Tell { .. }
                    | Address::Adopt { .. } => continue,
                };
                out.push(Request::Show { address, replace: true });
            }
            forge::Request::PanelEnded { subject } => refresh_panel(root, env, subject, true, out),
            forge::Request::Client { asked } => client(root, env, asked, out),
            forge::Request::Leave { to } => out.push(Request::Leave { to, replace: false }),
            forge::Request::OpenTab { key } => {
                root.tab = Some(key);
                out.push(Request::Tab { tab: crate::Tab::Open { opening: crate::Opening::GitHub } });
            }
            forge::Request::PointTab { key, to, on_origin } => {
                if root.tab == Some(key) {
                    root.tab = None;
                    out.push(Request::Tab {
                        tab: if on_origin { crate::Tab::PointOnOrigin { to } } else { crate::Tab::Point { to } },
                    });
                }
            }
            forge::Request::CloseTab { key } => {
                if root.tab == Some(key) {
                    root.tab = None;
                    out.push(Request::Tab { tab: crate::Tab::Close });
                }
            }
            forge::Request::GitHubEnded { forge } => {
                crate::pages::forge_ended(&mut Routed { root, out }, env, forge);
            }
            forge::Request::PlaygroundReset => crate::playground::reset(root, env, out),
            forge::Request::Show { address } => {
                let forge::Address::Adopt { project } = address;
                out.push(Request::Show { address: Address::Adopt { project }, replace: false });
            }
            forge::Request::Send { request, name, ask } => client(
                root,
                env,
                jig_client::Event::Send {
                    key: jig_client::Key { asker: Owner::Forge.asker(), number: request.raw() },
                    name,
                    request: ask,
                },
                out,
            ),
        }
    }
}
pub(crate) fn client(root: &mut Domain, env: &Env<Limits>, event: jig_client::Event, out: &mut Queue<Request>) {
    if root.unlinked {
        let mut child = Queue::uncapped();
        root.client.step_unlinked(env.now, env.wall, event, &mut child);
        route_unlinked(root, env, &mut child, out);
    } else if let jig_client::Event::StreamGone = &event
        && root.forge.playground_starting()
    {
        stream_gone_retry_now(root, env, jig_client::PromptRetry::Stream, out);
    } else {
        let mut child = Queue::uncapped();
        root.client.step(env.now, env.wall, event, &mut child);
        route_client(root, env, &mut child, out);
    }
}
fn stream_gone_retry_now(
    root: &mut Domain,
    env: &Env<Limits>,
    retry: jig_client::PromptRetry,
    out: &mut Queue<Request>,
) {
    let mut child = Queue::uncapped();
    root.client.stream_gone_retry_now(env.now, env.wall, retry, &mut child);
    route_client(root, env, &mut child, out);
}
pub(crate) fn route_client(
    root: &mut Domain,
    env: &Env<Limits>,
    child: &mut Queue<jig_client::Request>,
    out: &mut Queue<Request>,
) {
    while let Some(request) = child.pop() {
        match request {
            jig_client::Request::Told { told: value } => told(root, env, value, out),
            jig_client::Request::Approval(answer) => approval(root, env, answer, out),
            jig_client::Request::Authorized(answer) => crate::authorize::answered(root, answer, out),
            request @ (jig_client::Request::AskedLink(_)
            | jig_client::Request::Save { .. }
            | jig_client::Request::Erase { .. }
            | jig_client::Request::Exchange { .. }
            | jig_client::Request::OpenStream { .. }
            | jig_client::Request::CloseStream
            | jig_client::Request::ServiceCredential { .. }) => out.push(Request::Client { request }),
        }
    }
    forge_served(root, env, out);
}
pub(crate) fn route_unlinked(
    root: &mut Domain,
    env: &Env<Limits>,
    child: &mut Queue<jig_client::UnlinkedRequest>,
    out: &mut Queue<Request>,
) {
    while let Some(request) = child.pop() {
        match request {
            jig_client::UnlinkedRequest::Told { told: value } => told(root, env, value, out),
            jig_client::UnlinkedRequest::AskedLink(_) => {}
            jig_client::UnlinkedRequest::Approval(answer) => approval(root, env, answer, out),
            jig_client::UnlinkedRequest::Authorized(answer) => crate::authorize::answered(root, answer, out),
            request @ (jig_client::UnlinkedRequest::ApprovalAct(_)
            | jig_client::UnlinkedRequest::Down { .. }
            | jig_client::UnlinkedRequest::SignOut) => {
                out.push(Request::Unlinked { request });
            }
        }
    }
    forge_served(root, env, out);
}
pub(crate) fn told(root: &mut Domain, env: &Env<Limits>, told: jig_client::Told, out: &mut Queue<Request>) {
    let link = if let jig_client::Told::Link { link } = &told { Some(*link) } else { None };
    crate::playground_restart::credentials(root, link);
    tell(root, env, told, out);
    if crate::playground_restart::parked(root) {
        return;
    }
    crate::pages::decided::reconcile(&mut Routed { root, out }, env);
    crate::pages::home::look(&mut Routed { root, out }, env);
    trials(root, env, out);
}
fn tell(root: &mut Domain, env: &Env<Limits>, told: jig_client::Told, out: &mut Queue<Request>) {
    use jig_client::Told;
    crate::sign_in_tab::told(root, &told, out);
    let asker = match &told {
        Told::Link { link } => {
            if *link == jig_client::Link::SignedOut {
                crate::terminal_change::leave(root, env, out);
            }
            pages(root, env, crate::pages::Event::Link { link: *link }, out);
            forge_served(root, env, out);
            forge_ways(root, env, &told, out);
            forge_playground(root, env, &told, out);
            forge_me(root, env, &told, out);
            forge_configure(root, env, out);
            return;
        }
        Told::Dropped { count } => {
            out.push(Request::Dropped { count: *count });
            return;
        }
        Told::Kept { key, .. } | Told::Pending { key } | Told::Answered { key, .. } => key.asker,
        Told::Changed { handle } | Told::Text { handle } | Told::Ended { handle, .. } | Told::Page { handle, .. } => {
            handle.asker
        }
    };
    if asker == crate::terminal_change::ASKER {
        crate::terminal_change::told(root, env, told, out);
        return;
    }
    match Owner::of(asker) {
        Some(Owner::Pages | Owner::Welcome) => {
            crate::playground::told(root, env, &told, out);
            pages(root, env, crate::pages::Event::Told { told }, out);
        }
        Some(Owner::Forge) => {
            if root.forge.held_refusal(&root.client, &told)
                || forge::model::told(&mut root.forge, &told)
                || forge_ways(root, env, &told, out)
                || forge_playground(root, env, &told, out)
            {
                return;
            }
            if forge_forges(root, env, &told, out) {
                return;
            }
            if forge_me(root, env, &told, out) {
                forge_configure(root, env, out);
                return;
            }
            if let Some(event) = forge::told(&root.client, &env.limits, told) {
                forge(root, env, event, out);
            }
        }
        Some(Owner::Runner) | None => out.push(Request::Fact { fact: Fact::UnknownAsker }),
    }
}

fn forge_served(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let served = if root.client.link().not_served.contains(&root.forge_number()) {
        forge::Served::OutOfDate
    } else {
        forge::Served::Yes
    };
    if root.forge.served() != served {
        forge(root, env, forge::Event::Served { served }, out);
    }
}

fn forge_me(root: &mut Domain, env: &Env<Limits>, told: &jig_client::Told, out: &mut Queue<Request>) -> bool {
    let mut child = Queue::uncapped();
    let consumed = forge::me::told(&mut root.forge, &root.client, told, &mut child);
    route_forge(root, env, &mut child, out);
    consumed
}

fn forge_configure(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let mut child = Queue::uncapped();
    forge::ways::configure(&mut root.forge, &mut child);
    forge::forges::configure(&mut root.forge, env.limits.forge, &mut child);
    forge::dismissed::configure(&mut root.forge, env.limits.forge, &mut child);
    forge::trials::configure(&mut root.forge, env.limits.forge, &mut child);
    forge::approvals::configure(&mut root.forge, env.limits.forge, &mut child);
    route_forge(root, env, &mut child, out);
}

pub(crate) fn fire_playground(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let mut child = Queue::uncapped();
    forge::playground::fire(&mut root.forge, env.now, &mut child);
    route_forge(root, env, &mut child, out);
}

fn forge_playground(root: &mut Domain, env: &Env<Limits>, told: &jig_client::Told, out: &mut Queue<Request>) -> bool {
    let mut child = Queue::uncapped();
    let unknown = if let jig_client::Told::Pending { key } = told {
        match root.client.pending(*key) {
            Some(pending) => pending.progress == jig_client::Progress::Unknown,
            None => false,
        }
    } else {
        false
    };
    let value;
    let told = if unknown && let jig_client::Told::Pending { key } = told {
        value = jig_client::Told::Answered { key: *key, outcome: jig_client::Outcome::Unknown };
        &value
    } else {
        told
    };
    let consumed = forge::deployment::told(&mut root.forge, told, env.limits.forge, &mut child)
        || crate::playground::told(root, env, told, out)
        || forge::playground::cancelled_read(&mut root.forge, told, root.client.link().state)
        || forge::playground::told(&mut root.forge, told, env.now, env.limits.forge, &mut child);
    route_forge(root, env, &mut child, out);
    // A playground answer can arrive after the page and account watch. Way resolution
    // must exclude its provider on that same rebuild.
    playground_facts(root);
    consumed
}
fn suggest(root: &mut Domain, env: &Env<Limits>, cue: u8, out: &mut Queue<Request>) {
    if !crate::playground::in_project(root)
        || root.forge.playground_starting()
        || root.forge.playground_failure().is_some()
    {
        return;
    }
    let Some(playground) = root.forge.playground() else { return };
    let Some(words) = playground.suggestion(usize::from(cue)) else { return };
    let mut child = Queue::uncapped();
    root.pages.suggest(env, &root.client, words, &mut child);
    route_pages(root, env, &mut child, out);
}

fn forge_forges(root: &mut Domain, env: &Env<Limits>, told: &jig_client::Told, out: &mut Queue<Request>) -> bool {
    let mut child = Queue::uncapped();
    let consumed = forge::sheet::told(&mut root.forge, &root.client, told, env.limits.forge, &mut child)
        || forge::dismissed::told(&mut root.forge, &root.client, told, env.limits.forge, &mut child)
        || forge::admin::told(&mut root.forge, &root.client, told, env.limits.forge, &mut child)
        || forge::github::told(&mut root.forge, &root.client, told, env.limits.forge, &mut child)
        || forge::forges::told(&mut root.forge, &root.client, told, env.limits.forge, &mut child);
    if consumed
        && let jig_client::Told::Answered { .. } = told
        && let Some(last) = root.forge.set_up()
        && last.answer == Some(forge::forges::SetUpAnswer::Outcome(forge::forges::SetUpOutcome::SettingUp))
        && let Address::Welcome { step: crate::Step::Forge { .. } } = root.pages.address()
    {
        out.push(Request::Show {
            address: Address::Welcome { step: crate::Step::Model { way: None } },
            replace: false,
        });
    }
    forge::sheet::progress(&mut root.forge, env.limits.forge, &mut child);
    route_forge(root, env, &mut child, out);
    if consumed
        && let jig_client::Told::Changed { handle } | jig_client::Told::Ended { handle, .. } = told
        && *handle == forge::dismissed::handle()
    {
        pages(root, env, crate::pages::Event::Told { told: told.clone() }, out);
    }
    if consumed
        && let jig_client::Told::Changed { handle } = told
        && *handle == forge::forges::handle()
    {
        crate::pages::first_home::observed(&mut root.pages, &root.client, root.forge.forges());
    }
    consumed
}

fn playground_facts(root: &mut Domain) {
    use crate::pages::welcome;
    let playground = forge::connect::playground(&root.forge);
    let shown = forge::connect::personal(root.forge.forges(), playground);
    let observation = welcome::observing(root, shown);
    root.pages.observe_welcome(observation);
    if let Some(shown) = shown
        && shown.kind == forge::forges::Kind::GitHub
    {
        root.pages.welcome_first = root.pages.welcome_discovery.offer(shown).cloned();
        root.pages.welcome_copies = None;
    } else {
        root.pages.welcome_first = welcome::first(root.forges());
        root.pages.welcome_copies = forge::making::copies(root.forges(), playground);
    }
    root.pages.welcome_ready = welcome::ready(root);
    root.pages.playground_provider = root.forge.playground_provider();
    root.pages.playground_model = match root.forge.playground() {
        Some(playground) => playground.state == forge::PlaygroundState::Running,
        None => false,
    };
}

/// Reconcile playground lifecycle after the shared client's account and forge tells.
pub(crate) fn playground_progress(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let mut child = Queue::uncapped();
    let page_needs_model = !crate::playground_restart::parked(root) && page_needs_model(root);
    forge::model::progress(&mut root.forge, &root.client, page_needs_model, &mut child);
    route_forge(root, env, &mut child, out);
    playground_facts(root);
    if let Some(request) = crate::pages::first_home::discover(&mut root.pages, env) {
        page_request(root, env, request, out);
    }
    crate::playground_restart::progress(root, env, out);
    crate::playground::progress(root, env, out);
}

/// The model line's readers, including the no-project screen's setup destination
/// (temper/docs/design/client/forge/family.md, 7).
fn page_needs_model(root: &Domain) -> bool {
    if crate::pages::welcome::no_project(root) {
        return root.forge.deployment().expect("the no-project screen has the deployment").welcome
            && crate::pages::welcome::forge_kept(root);
    }
    match root.pages.address() {
        Address::Welcome { .. } | Address::ConnectModel { .. } | Address::NewChat => true,
        // These terminal pages do not draw setup's deployment model line.
        Address::Chat { .. } | Address::Talk { .. } | Address::Task { .. } => !root.pages.launchpad_enabled(),
        Address::Work { .. }
        | Address::Goals { .. }
        | Address::Waits { .. }
        | Address::Tasks { .. }
        | Address::WorkOverview { .. }
        | Address::Changes { .. }
        | Address::Home { .. }
        | Address::AllHome
        | Address::Inbox { .. }
        | Address::InboxDetail { .. }
        | Address::Chats { .. }
        | Address::Told
        | Address::Remembered
        | Address::Members
        | Address::Limits
        | Address::Accounts
        | Address::Forges
        | Address::ConnectForge { .. }
        | Address::Models { .. }
        | Address::Builders { .. }
        | Address::Role { .. }
        | Address::Rule { .. }
        | Address::Repositories { .. }
        | Address::Settings { .. }
        | Address::Ask { .. }
        | Address::Tell { .. }
        | Address::Adopt { .. }
        | Address::Team { .. } => false,
    }
}

/// Advance Settings to its row and a named welcome forge to Model (temper/docs/design/client/pages/README.md).
pub(crate) fn welcome_progress(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    if let Some(pending) = root.forge.app()
        && pending.way.is_some()
    {
        return;
    }
    crate::pages::forge_progress(&mut Routed { root, out }, env);
    if let Address::Welcome { step: crate::Step::Forge { forge: Some(crate::Choice::Forge(number)) } } =
        root.pages.address()
        && let forge::forges::State::Rows(rows) = root.forges()
    {
        for row in rows {
            if row.number == *number && crate::pages::welcome::forge_connected(row) {
                out.push(Request::Show {
                    address: Address::Welcome { step: crate::Step::Model { way: None } },
                    replace: true,
                });
                return;
            }
        }
    }
}

/// Reconcile the session's proposal reads with the open cards.
#[expect(
    clippy::disallowed_methods,
    reason = "map lends each card read value without a list (client/domain-crates.md, 3.1)"
)]
pub(crate) fn ways_progress(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let mut child = Queue::uncapped();
    if let Some(cards) = root.pages.cards() {
        forge::ways::proposals(
            &mut root.forge,
            &mut cards.iter().map(|card| card.page.as_ref()),
            env.limits.forge,
            &mut child,
        );
    }
    route_forge(root, env, &mut child, out);
}
fn forge_ways(root: &mut Domain, env: &Env<Limits>, told: &jig_client::Told, out: &mut Queue<Request>) -> bool {
    let mut child = Queue::uncapped();
    let consumed = forge::ways::told(&mut root.forge, &root.client, told, env.limits.forge, &mut child);
    route_forge(root, env, &mut child, out);
    if consumed
        && let jig_client::Told::Changed { handle } | jig_client::Told::Ended { handle, .. } = told
        && *handle == root.forge.settings_handle()
    {
        pages(root, env, crate::pages::Event::Told { told: told.clone() }, out);
    }
    consumed
}

/// Settle the host check and advance a held sign-in or added key once usable (client/pages/README.md).
pub(crate) fn welcome_model_progress(root: &mut Domain, out: &mut Queue<Request>) {
    use crate::pages::{
        accounts::{self, ProgramSignIn, SignInState},
        connect_model::ProgramCheck,
    };
    if let Address::ConnectModel { .. } = root.pages.address() {
        return;
    }
    let usable = crate::pages::welcome::model_usable(root) == Some(true);
    let address = root.pages.address().clone();
    let Some(page) = &mut root.pages.connect_model else { return };
    if let Address::Welcome { step: crate::Step::Model { way: Some(way) } } = &address
        && way.kind == crate::WayKind::SignIn
    {
        let held = match page.request.sign_in_state(&root.client) {
            SignInState::Signing { .. } | SignInState::Ended { .. } => true,
            SignInState::Unknown | SignInState::Started { .. } => false,
        };
        if usable && held {
            out.push(Request::Show { address: Address::Welcome { step: crate::Step::Ready }, replace: true });
        }
        return;
    }
    if let Address::Welcome { step: crate::Step::Model { way: Some(way) } } = address
        && way.kind == crate::WayKind::Key
        && let Some(pending) = &page.request.pending
        && let jig_client::contract::Ask::AccountChange {
            change: jig_client::contract::AccountChange::AddKey { .. },
            ..
        } = &pending.ask
        && usable
    {
        if let Some(outcome) = &pending.outcome
            && !crate::pages::seen_answered(outcome)
        {
            return;
        }
        page.request.pending = None;
        out.push(Request::Show { address: Address::Welcome { step: crate::Step::Ready }, replace: true });
    }
    if page.check == ProgramCheck::Idle {
        return;
    }
    if usable {
        page.check = ProgramCheck::Idle;
        return;
    }
    if let ProgramCheck::Checking { source } = page.check
        && let Some(pending) = &page.request.pending
        && pending.outcome.is_some()
        && let Some(doc) = accounts::document(&root.client)
    {
        match accounts::program_sign_in(doc, source) {
            ProgramSignIn::Waiting => {}
            ProgramSignIn::SignedIn { .. } => page.check = ProgramCheck::Idle,
            ProgramSignIn::NotSignedIn => page.check = ProgramCheck::NotYet,
        }
    }
}

fn approval(root: &mut Domain, env: &Env<Limits>, answer: jig_client::Approval, out: &mut Queue<Request>) {
    match answer {
        answer @ (jig_client::Approval::Asked { .. } | jig_client::Approval::NotAsked(_)) => {
            crate::asked::answered(root, env, answer, out);
        }
        answer @ (jig_client::Approval::Read { .. } | jig_client::Approval::Decided { .. }) => {
            crate::approve::answered(root, env, answer);
        }
    }
}

/// Routes a page's act immediately (temper/docs/design/client/domain-crates.md, 3.2).
pub(crate) struct Routed<'a> {
    pub(crate) root: &'a mut Domain,
    pub(crate) out: &'a mut Queue<Request>,
}
impl crate::pages::Root for Routed<'_> {
    fn pages(&self) -> &crate::pages::Pages {
        Domain::pages(self.root)
    }
    fn client(&self) -> &jig_client::Client {
        Domain::client(self.root)
    }
    fn forge(&self) -> &forge::Side {
        Domain::forge(self.root)
    }
    fn forges(&self) -> &forge::forges::State {
        Domain::forges(self.root)
    }
    fn zone_minutes(&self) -> i32 {
        Domain::zone_minutes(self.root)
    }
}

impl crate::pages::Routing for Routed<'_> {
    fn pages_mut(&mut self) -> &mut crate::pages::Pages {
        &mut self.root.pages
    }
    fn parts(&mut self) -> crate::pages::Parts<'_> {
        crate::pages::Parts {
            pages: &mut self.root.pages,
            client: &self.root.client,
            forge: &mut self.root.forge,
            terminal: &mut self.root.terminal,
        }
    }
    fn request(&mut self, env: &Env<Limits>, request: crate::pages::Request) {
        page_request(self.root, env, request, self.out);
    }
    fn event(&mut self, env: &Env<Limits>, event: crate::pages::Event) {
        pages(self.root, env, event, self.out);
    }
    fn forge_requests(&mut self, env: &Env<Limits>, requests: &mut Queue<forge::Request>) {
        route_forge(self.root, env, requests, self.out);
    }
}

/// Told after the pages (temper/docs/design/domain/trial.md, 6).
/// Reads the accounts document; the page holds no state of it.
fn trials(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let Some(document) = crate::pages::accounts::document(&root.client) else { return };
    let mut usable = List::with_capacity(document.accounts.len());
    for account in &document.accounts {
        for source in &account.sources {
            if source.usable {
                usable.push(account.number).expect("one usable entry per account");
                break;
            }
        }
    }
    let seen = root.forge.trials.seen.replace(usable);
    let Some(seen) = seen else { return };
    match root.pages.address() {
        Address::Welcome { step: crate::Step::Model { .. } | crate::Step::Ready } | Address::ConnectModel { .. } => {}
        Address::Told | Address::Remembered | Address::Members | Address::Limits | Address::Accounts => {
            let Some(page) = root.pages.accounts() else { return };
            if page.added.is_none() || !page.added_from_connect {
                return;
            }
        }
        Address::Welcome { step: crate::Step::Welcome | crate::Step::WelcomeAsked | crate::Step::Forge { .. } }
        | Address::AllHome
        | Address::Inbox { .. }
        | Address::InboxDetail { .. }
        | Address::Chats { .. }
        | Address::NewChat
        | Address::Models { .. }
        | Address::Forges
        | Address::ConnectForge { .. }
        | Address::Chat { .. }
        | Address::Talk { .. }
        | Address::Task { .. }
        | Address::Work { .. }
        | Address::Home { .. }
        | Address::Goals { .. }
        | Address::Waits { .. }
        | Address::Tasks { .. }
        | Address::WorkOverview { .. }
        | Address::Changes { .. }
        | Address::Team { .. }
        | Address::Settings { .. }
        | Address::Repositories { .. }
        | Address::Builders { .. }
        | Address::Role { .. }
        | Address::Rule { .. }
        | Address::Ask { .. }
        | Address::Tell { .. }
        | Address::Adopt { .. } => return,
    }
    let mut accounts = List::with_capacity(document.accounts.len());
    for account in &document.accounts {
        if seen.as_slice().contains(&account.number) {
            continue;
        }
        if let Some(provider) = root.forge.playground_provider()
            && account.provider == Some(provider)
        {
            continue;
        }
        let mut has_row = false;
        for row in &root.forge.trials.rows {
            has_row |= row.account == account.number;
        }
        if has_row {
            continue;
        }
        for source in &account.sources {
            if source.usable {
                accounts.push(account.number).expect("one new entry per account");
                break;
            }
        }
    }
    for account in &accounts {
        forge(root, env, forge::Event::Act { act: forge::Act::TryAccount { account: *account, again: false } }, out);
    }
}
