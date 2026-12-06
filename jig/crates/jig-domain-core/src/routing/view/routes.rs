//! Watch admission and construction in the core's vocabulary.
//! Closed at once (jig/docs/design/domain/people/acts.md, 2).
//! `client/domain/contract/requests.md`, section 2, and `client/domain/contract/watches.md`, section 1. Documents are made when
//! views asks and moved into held outputs, taking the bound snapshot for project summaries.
//! Query documents wait in Pending while parts are made.
//! The child owns per-watch delivery and provisional text, and knows no concrete subject.
//!
//! | Event | State change | Emits |
//! | --- | --- | --- |
//! | Watch | retain authenticated construction inputs | first held delivery or refusal |
//! | Delivered | child clears its in-flight mark | next current held delivery if changed |
//! | Unwatch | child closes after outstanding terminals | held watch ending |

use crate::engine::{Peer, Request};
use crate::{
    Core, Limits, Output, WatchBinding, WatchRefusal,
    documents::{self, Missing, Subject, SubjectShape, Watched, Window},
};
use alloc::boxed::Box;
use jig_domain_contract as contract;
use jig_domain_views as views;
use skein_lib::{Env, List, Map, Queue, Token};

fn task_project(core: &Core, task: u64) -> Option<u32> {
    match core.tasks.task(task) {
        Some(row) => Some(row.project),
        None => None,
    }
}

fn subject_project(core: &Core, subject: &Subject) -> Option<u32> {
    match subject {
        Subject::Application { scope, .. } => match scope {
            jig_domain_people::ApplicationScope::Project(project) => Some(*project),
            jig_domain_people::ApplicationScope::Own | jig_domain_people::ApplicationScope::Deployment => None,
        },
        Subject::Project { project } | Subject::Summary { project } => Some(*project),
        Subject::Task { task }
        | Subject::Tree { task }
        | Subject::Run { task }
        | Subject::Escalation { task }
        | Subject::Question { task, .. }
        | Subject::PersonTask { task }
        | Subject::Result { task }
        | Subject::Proposal { proposer: jig_domain_people::Proposer::Task(task), .. } => task_project(core, *task),
        Subject::Query { query } => query.project,
        Subject::Proposal { proposer: jig_domain_people::Proposer::Party(party), number } => {
            match core.tasks.person_proposal(*party, *number) {
                Some(row) if row.project != jig_domain_people::DEPLOYMENT => Some(row.project),
                Some(_) | None => None,
            }
        }
        Subject::Chips { tasks } => {
            for task in tasks {
                if let Some(project) = task_project(core, *task)
                    && !core.open_project(project)
                {
                    return Some(project);
                }
            }
            None
        }
        Subject::Frame { .. }
        | Subject::Inbox { .. }
        | Subject::Terminal { .. }
        | Subject::Accounts { .. }
        | Subject::Settings
        | Subject::Deployment
        | Subject::Note { .. } => None,
    }
}

fn closed_subject(core: &Core, party: u64, subject: &Subject) -> bool {
    // Only the payer's Task watch crosses project 0 (domain/authority.md, 6.1).
    match subject {
        Subject::Task { task } => {
            if let Some(row) = core.tasks.task(*task)
                && documents::task_tree::person_funded(row, party)
            {
                return false;
            }
        }
        Subject::Application { .. }
        | Subject::Project { .. }
        | Subject::Tree { .. }
        | Subject::Run { .. }
        | Subject::Escalation { .. }
        | Subject::Question { .. }
        | Subject::PersonTask { .. }
        | Subject::Result { .. }
        | Subject::Proposal { .. }
        | Subject::Query { .. }
        | Subject::Summary { .. }
        | Subject::Chips { .. }
        | Subject::Frame { .. }
        | Subject::Inbox { .. }
        | Subject::Terminal { .. }
        | Subject::Accounts { .. }
        | Subject::Settings
        | Subject::Deployment
        | Subject::Note { .. } => {}
    }
    match subject_project(core, subject) {
        Some(project) => !core.open_project(project),
        None => false,
    }
}

/// End project subjects at the deletion's decision, before their rows are erased.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the deletion driver calls this integration point when beginning deletion")
)]
pub(crate) fn close_views(core: &mut Core, env: &Env<Limits>, project: u32) -> Queue<Output> {
    let mut subjects = List::with_capacity(core.watches.subjects().len());
    let mut changed = List::with_capacity(core.watches.subjects().len());
    for (name, watched) in core.watches.subjects() {
        if !watched.active() {
            continue;
        }
        let belongs = subject_project(core, watched.subject()) == Some(project);
        if belongs {
            subjects.push(name.token()).expect("bounded watched subjects");
        } else {
            changed.push(name).expect("bounded document list marks");
        }
    }
    for &name in &changed {
        core.watches.mark_subject(name);
    }
    let mut out = Queue::uncapped();
    for subject in subjects.into_boxed() {
        append_stream(route_view(core, env, views::Event::Gone { subject, why: views::End::Gone }), &mut out);
    }
    out
}

pub(crate) fn route_view(core: &mut Core, env: &Env<Limits>, event: views::Event) -> Queue<Output> {
    if let views::Event::EndWatch { watcher, .. } = &event {
        withdraw_terminal(core, *watcher);
    }
    let mut out = Queue::uncapped();
    crate::routing::step::step_views(core, env, event, &mut out);
    made_outputs(core, env, out)
}
pub(crate) use super::marks::{touch_number, touch_people_row, touch_task};

fn document_rosters(
    core: &Core,
    scope: contract::requests::ApplicationScope,
    party: u64,
) -> Box<[contract::settings::Roster]> {
    use crate::settings::facts::roster;
    use contract::requests::ApplicationScope;
    match scope {
        ApplicationScope::Project(project) => Box::new([roster(core, project)]),
        ApplicationScope::Deployment => Box::new([]),
        ApplicationScope::Own => {
            let Some(roles) = core.people.project_roles(party) else { return Box::new([]) };
            let mut rosters = List::with_capacity(roles.len());
            for role in &roles {
                rosters.push(roster(core, role.project)).expect("one roster per project role");
            }
            rosters.into_boxed()
        }
    }
}

// Construct and move each document into the decision that asked for it.
#[expect(clippy::too_many_lines, reason = "watch construction and delivery share one bounded scratch")]
pub(crate) fn made_outputs(core: &mut Core, env: &Env<Limits>, mut child: Queue<views::Request>) -> Queue<Output> {
    let mut ready = Queue::uncapped();
    let mut documents = Map::with_capacity(env.limits.views.watchers);
    let mut out = Queue::uncapped();
    for _ in 0..child.len() {
        match child.pop().expect("view output count") {
            views::Request::Make { watcher, .. } => {
                if let Some((connector, subject, scope, party, window)) = application_subject(core, watcher)
                    && !watch_closed(core, watcher)
                {
                    let rosters = document_rosters(core, scope, party);
                    let signers = super::signers::document(core, connector, &rosters);
                    out.push(Output::Port(Request::Ask(
                        contract::Connector(connector),
                        contract::Ask::Parts(contract::parts::Ask::Document {
                            watcher,
                            scope,
                            subject,
                            party,
                            window,
                            rosters,
                            signers,
                        }),
                    )));
                    continue;
                }
                let outcome = match watch_document(core, env, watcher) {
                    Ok(documents::Document::Lines(lines)) if !lines.query.parts.is_empty() => {
                        append_stream(crate::reads::parts::watch(core, env, watcher, lines), &mut out);
                        continue;
                    }
                    Ok(documents::Document::Inbox(inbox)) => {
                        let binding = core.flights.watch_binding_mut(watcher).expect("bound inbox watch");
                        binding.inbox_tasks = documents::inbox_tasks(&inbox, &env.limits);
                        let name = binding.subject;
                        let subject = core.watches.subject(name).expect("bound inbox subject");
                        let Subject::Inbox { parts, .. } = subject else { unreachable!("inbox document") };
                        if !parts.is_empty() {
                            append_stream(crate::reads::parts::inbox(core, env, watcher, inbox), &mut out);
                            continue;
                        }
                        let previous = documents
                            .insert(watcher, documents::Document::Inbox(inbox))
                            .expect("bounded construction scratch");
                        assert!(previous.is_none(), "one construction per watcher");
                        views::Made::Ready
                    }
                    Ok(document) => {
                        let previous = documents.insert(watcher, document).expect("bounded construction scratch");
                        assert!(previous.is_none(), "one construction per watcher");
                        views::Made::Ready
                    }
                    Err(views::End::Gone) if retained_task(core, watcher).is_some() && !watch_closed(core, watcher) => {
                        append_stream(crate::reads::start_watch(core, env, watcher), &mut out);
                        continue;
                    }
                    Err(why) => views::Made::Gone { why },
                };
                crate::routing::step::step_views(core, env, views::Event::Made { watcher, outcome }, &mut ready);
            }
            request @ (views::Request::Watching { .. }
            | views::Request::Refused { .. }
            | views::Request::Stream { .. }
            | views::Request::Deliver { .. }
            | views::Request::Ended { .. }) => ready.push(request),
        }
    }
    for _ in 0..ready.len() {
        match ready.pop().expect("made output count") {
            views::Request::Watching { .. } => {}
            views::Request::Make { .. } => unreachable!("construction answered within the step"),
            views::Request::Deliver { watcher, .. } => match application_subject(core, watcher) {
                Some((connector, subject, _, _, _)) => {
                    out.push(Output::Port(Request::Held(Peer::Party(
                        crate::engine::party::Out::ApplicationDelivery {
                            watcher: core.flights.watcher(watcher).expect("bound watcher"),
                            connector,
                            subject,
                        },
                    ))));
                }
                None => {
                    let document = documents.remove(&watcher).expect("delivery follows construction");
                    out.push(Output::Port(Request::Held(Peer::Party(crate::engine::party::Out::Delivery {
                        watcher: core.flights.watcher(watcher).expect("bound watcher"),
                        document: Box::new(document),
                    }))));
                }
            },
            views::Request::Ended { watcher, end: why } => {
                out.push(watch_ended(core, watcher, why));
            }
            views::Request::Refused { watcher, refusal } => {
                let external = core.flights.watcher(watcher).expect("bound watcher");
                forget_watch(core, watcher);
                let why = match refusal {
                    views::Refusal::Busy => WatchRefusal::Busy,
                };
                out.push(Output::Port(Request::Now(Peer::Party(crate::engine::party::Out::WatchRefused {
                    watcher: external,
                    why,
                }))));
            }
            views::Request::Stream { watcher, turn, revision, from, to, text, cut, mut call, mut writing } => {
                let binding = core.flights.watch_binding(watcher).expect("stream has a bound watcher");
                let subject = core.watches.subject(binding.subject).expect("bound stream subject");
                let Subject::Run { task } = subject else { unreachable!("only runs stream text") };
                crate::reads::withheld::live(core, binding.party, *task, &mut call, &mut writing);
                out.push(Output::Port(Request::Now(Peer::Party(crate::engine::party::Out::RunText {
                    watcher: core.flights.watcher(watcher).expect("bound watcher"),
                    turn,
                    revision,
                    from,
                    to,
                    text,
                    cut,
                    call,
                    writing,
                }))));
            }
        }
    }
    out
}

fn watch_ended(core: &mut Core, watcher: Token, why: views::End) -> Output {
    use crate::engine::party;

    let external = core.flights.watcher(watcher).expect("bound watcher");
    let value = match application_subject(core, watcher) {
        Some((connector, subject, _, _, _)) => {
            party::Out::ApplicationWatchEnded { watcher: external, connector, subject, why }
        }
        None => party::Out::WatchEnded { watcher: external, why },
    };
    forget_watch(core, watcher);
    Output::Port(Request::Held(Peer::Party(value)))
}

fn refused(watcher: Token, why: WatchRefusal) -> Queue<Output> {
    let mut out = Queue::uncapped();
    out.push(Output::Port(Request::Now(Peer::Party(crate::engine::party::Out::WatchRefused { watcher, why }))));
    out
}

fn refused_subject(watcher: Token, subject: &Subject, why: WatchRefusal) -> Queue<Output> {
    match subject.shape() {
        SubjectShape::Application { connector, subject, .. } => {
            let mut out = Queue::uncapped();
            out.push(Output::Port(Request::Ask(
                contract::Connector(connector),
                contract::Ask::Parts(contract::parts::Ask::DropDocument { subject }),
            )));
            out.push(Output::Port(Request::Now(Peer::Party(crate::engine::party::Out::WatchRefused { watcher, why }))));
            out
        }
        SubjectShape::Run(_) | SubjectShape::Retained(_) | SubjectShape::Chips | SubjectShape::Other => {
            refused(watcher, why)
        }
    }
}

pub(crate) fn open(
    core: &mut Core,
    env: &Env<Limits>,
    watcher: Token,
    sign_in: u64,
    subject: Watched,
    window: Window,
) -> Queue<Output> {
    let follow = match &subject {
        Watched::Run { task } => Some(views::Follow { run: Token::new(*task), turn: None, offset: 0 }),
        Watched::Frame
        | Watched::Task { .. }
        | Watched::Tree { .. }
        | Watched::Chips { .. }
        | Watched::Terminal { .. }
        | Watched::Accounts
        | Watched::Inbox { .. }
        | Watched::Query { .. }
        | Watched::Summary { .. }
        | Watched::Settings
        | Watched::Deployment
        | Watched::Application { .. } => None,
    };
    open_follow(core, env, watcher, sign_in, subject, window, follow)
}

pub(crate) fn open_run(
    core: &mut Core,
    env: &Env<Limits>,
    watcher: Token,
    sign_in: u64,
    task: u64,
    turn: Option<views::TurnName>,
    offset: u32,
) -> Queue<Output> {
    open_follow(
        core,
        env,
        watcher,
        sign_in,
        Watched::Run { task },
        Window { rows: env.limits.documents.rows, after: None },
        Some(views::Follow { run: Token::new(task), turn, offset }),
    )
}

// Retain one clamped window for every construction (`client/domain/contract/watches.md`, 1.2).
fn open_follow(
    core: &mut Core,
    env: &Env<Limits>,
    watcher: Token,
    sign_in: u64,
    subject: Watched,
    window: Window,
    follow: Option<views::Follow>,
) -> Queue<Output> {
    let Some(party) = core.people.person(sign_in, env.now, env.wall) else {
        return match subject {
            Watched::Application { scope, connector, subject } => {
                refused_subject(watcher, &Subject::Application { scope, connector, subject }, WatchRefusal::SignedOut)
            }
            Watched::Frame
            | Watched::Task { .. }
            | Watched::Tree { .. }
            | Watched::Chips { .. }
            | Watched::Terminal { .. }
            | Watched::Accounts
            | Watched::Inbox { .. }
            | Watched::Query { .. }
            | Watched::Summary { .. }
            | Watched::Run { .. }
            | Watched::Settings
            | Watched::Deployment => refused(watcher, WatchRefusal::SignedOut),
        };
    };
    if let Watched::Terminal { .. } = &subject
        && core.accounts.terminal_count(party) >= jig_domain_accounts::TERMINALS
    {
        return refused(watcher, WatchRefusal::Busy);
    }
    let subject = named_subject(subject, party);
    let rows = if let Subject::Inbox { parts, .. } = &subject {
        let Some(rows) = crate::reads::parts::inbox_rows(core, &env.limits, parts) else {
            return refused_subject(watcher, &subject, WatchRefusal::Unknown);
        };
        window.rows.clamp(1, rows)
    } else {
        window.rows.min(env.limits.documents.rows)
    };
    let window = Window { rows, ..window };
    if core.flights.watch_flight_id(watcher).is_some() || core.flights.watch_flights() >= env.limits.views.watchers {
        return refused_subject(watcher, &subject, WatchRefusal::Busy);
    }
    if let Some(why) = admission(core, env, party, &subject, &window) {
        return refused_subject(watcher, &subject, why);
    }
    let subject = match subject.chips() {
        Some(named) => {
            let mut tasks = List::with_capacity(named.len());
            for number in named {
                tasks.push(*number).expect("admitted chip count");
            }
            Subject::Chips { tasks }
        }
        None => subject,
    };
    let name = match core.watches.bind_subject(subject) {
        Ok(name) => name,
        Err(subject) => return refused_subject(watcher, &subject, WatchRefusal::Busy),
    };
    let view_window = views::Window { rows: window.rows, after: None };
    let watcher = core.flights.fly(crate::routing::flight::Flight::Watch {
        watcher,
        binding: WatchBinding {
            party,
            sign_in,
            subject: name,
            window,
            inbox_tasks: List::with_capacity(0),
            inbox_needs: List::with_capacity(0),
            goal_inputs: Map::uncapped(),
            work_origins: Map::uncapped(),
            parts: crate::reads::parts::retry::Wait::None,
        },
    });
    if let Subject::Terminal { terminal, .. } = core.watches.subject(name).expect("admitted subject") {
        core.accounts.offer_terminal(party, watcher, *terminal);
        core.touch_accounts(Some(party));
    }
    route_view(
        core,
        env,
        views::Event::Watch { watcher, party: Token::new(party), subject: name.token(), window: view_window, follow },
    )
}

// Construction authenticates jig's named values; connector values remain opaque.
// Unmakeable documents refuse Unknown (`client/domain/contract/watches.md`, 1.2).
fn admission(core: &Core, env: &Env<Limits>, party: u64, subject: &Subject, window: &Window) -> Option<WatchRefusal> {
    if closed_subject(core, party, subject) {
        return Some(WatchRefusal::NotAllowed);
    }
    if let Subject::Summary { project } = subject {
        // Unlike a query window, a census is always makeable at the admitted task limit.
        return match documents::summary::admission(core, party, *project) {
            Ok(()) => None,
            Err(Missing::NotAllowed) => Some(WatchRefusal::NotAllowed),
            Err(Missing::Unknown | Missing::Ended | Missing::TooLarge) => Some(WatchRefusal::Unknown),
        };
    }
    match subject.shape() {
        SubjectShape::Application { scope, connector, .. } => {
            if !core.config.connectors().contains(&connector) {
                return Some(WatchRefusal::Unknown);
            }
            if scope != jig_domain_people::ApplicationScope::Own && core.people.role(party, scope.project()).is_none() {
                return Some(WatchRefusal::NotAllowed);
            }
            None
        }
        SubjectShape::Run(_) | SubjectShape::Retained(_) | SubjectShape::Chips | SubjectShape::Other => {
            match documents::make(core, &env.limits, party, subject, window, env.wall) {
                Ok(_) => None,
                Err(Missing::NotAllowed) => Some(WatchRefusal::NotAllowed),
                Err(Missing::Unknown | Missing::Ended) if retained_subject(subject).is_some() => {
                    if core.loads.accepts_new_read() { None } else { Some(WatchRefusal::Busy) }
                }
                Err(Missing::Unknown | Missing::Ended | Missing::TooLarge) => Some(WatchRefusal::Unknown),
            }
        }
    }
}

fn named_subject(subject: Watched, party: u64) -> Subject {
    match subject {
        Watched::Application { scope, connector, subject } => Subject::Application { scope, connector, subject },
        Watched::Frame => Subject::Frame { party },
        Watched::Task { task } => Subject::Task { task },
        Watched::Tree { task } => Subject::Tree { task },
        Watched::Chips { tasks } => Subject::Chips { tasks },
        Watched::Inbox { project, parts } => Subject::Inbox { party, project, parts },
        Watched::Accounts => Subject::Accounts { party },
        Watched::Terminal { terminal } => Subject::Terminal { party, terminal },
        Watched::Summary { project } => Subject::Summary { project },
        Watched::Query { query } => Subject::Query { query },
        Watched::Run { task } => Subject::Run { task },
        Watched::Settings => Subject::Settings,
        Watched::Deployment => Subject::Deployment,
    }
}

pub(super) fn application_subject(
    core: &Core,
    watcher: Token,
) -> Option<(u16, Token, jig_domain_people::ApplicationScope, u64, Window)> {
    let binding = core.flights.watch_binding(watcher)?;
    let subject = core.watches.subject(binding.subject)?;
    match subject.shape() {
        SubjectShape::Application { scope, connector, subject } => {
            Some((connector, subject, scope, binding.party, binding.window))
        }
        SubjectShape::Run(_) | SubjectShape::Retained(_) | SubjectShape::Chips | SubjectShape::Other => None,
    }
}

/// Marks are gathered until all of the decision's connector handoffs finish.
pub(crate) fn marked(core: &mut Core, connector: u16, subjects: List<Token>) -> Queue<Output> {
    for (_, flight) in core.flights.iter() {
        let crate::routing::flight::Flight::Watch { binding, .. } = flight else { continue };
        let subject = core.watches.subject(binding.subject).expect("bound application subject");
        let touched = match subject.shape() {
            SubjectShape::Application { connector: owner, subject, .. } => {
                owner == connector && subjects.as_slice().contains(&subject)
            }
            SubjectShape::Run(_) | SubjectShape::Retained(_) | SubjectShape::Chips | SubjectShape::Other => false,
        };
        if touched {
            core.watches.mark_subject(binding.subject);
        }
    }
    Queue::uncapped()
}

fn withdraw_terminal(core: &mut Core, watcher: Token) {
    let Some(binding) = core.flights.watch_binding(watcher) else { return };
    if let Some(Subject::Terminal { .. }) = core.watches.subject(binding.subject) {
        let party = binding.party;
        core.accounts.withdraw_terminal(party, watcher);
        core.touch_accounts(Some(party));
    }
}
fn forget_watch(core: &mut Core, watcher: Token) {
    core.watches.unmark_watch(watcher);
    withdraw_terminal(core, watcher);
    let Some(crate::routing::flight::Flight::Watch { binding, .. }) =
        core.flights.land_kind(watcher, crate::routing::flight::Kind::Watch)
    else {
        return;
    };
    core.watches.release_subject(binding.subject);
}

fn watch_closed(core: &Core, watcher: Token) -> bool {
    match core.flights.watch_binding(watcher) {
        Some(binding) => {
            closed_subject(core, binding.party, core.watches.subject(binding.subject).expect("bound subject"))
        }
        None => false,
    }
}

fn watch_document(core: &mut Core, env: &Env<Limits>, watcher: Token) -> Result<documents::Document, views::End> {
    let binding = core.flights.watch_binding(watcher).ok_or(views::End::Gone)?;
    if core.people.person(binding.sign_in, env.now, env.wall) != Some(binding.party) {
        return Err(views::End::SignedOut);
    }
    let subject = core.watches.subject(binding.subject).expect("bound watched subject");
    if closed_subject(core, binding.party, subject) {
        return Err(views::End::Gone);
    }
    if let Subject::Summary { project } = subject {
        if let Err(missing) = documents::summary::admission(core, binding.party, *project) {
            return Err(watch_missing(missing));
        }
        let name = binding.subject;
        if core.watches.summary(name).is_none() {
            let snapshot = documents::summary::make(core, &env.limits, *project, env.now);
            core.watches.keep_summary(name, snapshot);
        }
        let snapshot = core.watches.summary(name).expect("summary snapshot made");
        return Ok(documents::Document::Summary(snapshot.document.clone()));
    }
    let filtered = match subject.chips() {
        Some(named) => {
            let mut tasks = List::with_capacity(named.len());
            for number in named {
                let Some(row) = core.tasks.task(*number) else { continue };
                match row.phase {
                    jig_domain_tasks::Phase::Ended(_) => {}
                    jig_domain_tasks::Phase::Waiting
                    | jig_domain_tasks::Phase::Active(_)
                    | jig_domain_tasks::Phase::Closing(_)
                    | jig_domain_tasks::Phase::Held { .. } => tasks.push(*number).expect("bounded live chips"),
                }
            }
            Some(Subject::Chips { tasks })
        }
        None => None,
    };
    let subject = match &filtered {
        Some(filtered) => filtered,
        None => subject,
    };
    match documents::make_with_clock(
        core,
        &env.limits,
        binding.party,
        subject,
        &binding.window,
        documents::DocumentClock { now: env.now, wall: env.wall },
    ) {
        Ok(document) => Ok(document),
        Err(missing) => Err(watch_missing(missing)),
    }
}

fn watch_missing(missing: Missing) -> views::End {
    match missing {
        Missing::NotAllowed => views::End::NotAllowed,
        Missing::Unknown | Missing::Ended | Missing::TooLarge => views::End::Gone,
    }
}

pub(crate) struct Written {
    pub run: Token,
    pub turn: views::TurnName,
    pub offset: u32,
}

pub(crate) fn run_text(
    core: &mut Core,
    env: &Env<Limits>,
    written: Written,
    text: Box<[u8]>,
    call: Option<views::Call>,
) -> Queue<Output> {
    let Written { run, turn, offset } = written;
    let mut out = Queue::uncapped();
    append_stream(super::marks::end_invalid(core, env), &mut out);
    let live = match core.runs.proof(run.raw()) {
        Some(proof) => {
            proof.attempt == turn.attempt
                && proof.terminal.is_none()
                && turn.turn != 0
                && match proof.turn {
                    Some(kept) => turn.turn > kept.turn,
                    None => true,
                }
        }
        None => false,
    };
    if live {
        let had_call = views::has_current_call(&core.views, run, turn.attempt);
        append_stream(route_view(core, env, views::Event::Text { run, turn, offset, text, call }), &mut out);
        if had_call && !views::has_current_call(&core.views, run, turn.attempt) {
            changed_run(core, env, run, &mut out);
        }
    }
    out
}

pub(crate) fn run_input(
    core: &mut Core,
    env: &Env<Limits>,
    written: Written,
    id: Box<[u8]>,
    tool: Box<[u8]>,
    input: Box<[u8]>,
) -> Queue<Output> {
    let Written { run, turn, offset } = written;
    let mut out = Queue::uncapped();
    append_stream(super::marks::end_invalid(core, env), &mut out);
    let live = match core.runs.proof(run.raw()) {
        Some(proof) => {
            proof.attempt == turn.attempt
                && proof.terminal.is_none()
                && turn.turn != 0
                && match proof.turn {
                    Some(kept) => turn.turn > kept.turn,
                    None => true,
                }
        }
        None => false,
    };
    if live {
        let had_call = views::has_current_call(&core.views, run, turn.attempt);
        append_stream(route_view(core, env, views::Event::Input { run, turn, offset, id, tool, input }), &mut out);
        if had_call && !views::has_current_call(&core.views, run, turn.attempt) {
            changed_run(core, env, run, &mut out);
        }
    }
    out
}

pub(crate) fn run_call(
    core: &mut Core,
    env: &Env<Limits>,
    run: Token,
    attempt: Token,
    call: views::Call,
) -> Queue<Output> {
    run_call_change(core, env, run, attempt, views::Event::Called { run, attempt: attempt.raw(), call })
}

pub(crate) fn run_call_ended(
    core: &mut Core,
    env: &Env<Limits>,
    key: crate::CallKey,
    identity: views::CallIdentity,
) -> Queue<Output> {
    let run = Token::new(key.task);
    let attempt = Token::new(key.attempt);
    run_call_change(core, env, run, attempt, views::Event::CallEnded { run, attempt: key.attempt, identity })
}

pub(crate) fn run_background(
    core: &mut Core,
    env: &Env<Limits>,
    host: Token,
    run: Token,
    attempt: Token,
    change: jig_domain_link::BackgroundChange,
) -> Queue<Output> {
    let attempt = attempt.raw();
    let mut out = Queue::uncapped();
    if !live_attempt(core, run, attempt) {
        return out;
    }
    let event = match change {
        jig_domain_link::BackgroundChange::Begun { number, description } => {
            views::Event::BackgroundBegun { run, attempt, host, number, description }
        }
        jig_domain_link::BackgroundChange::Ended { number } => {
            views::Event::BackgroundEnded { run, attempt, host, number }
        }
    };
    append_stream(super::marks::end_invalid(core, env), &mut out);
    let before = views::background_mark(&core.views, run, attempt);
    append_stream(route_view(core, env, event), &mut out);
    if before != views::background_mark(&core.views, run, attempt) {
        changed_run(core, env, run, &mut out);
    }
    out
}

fn live_attempt(core: &Core, run: Token, attempt: u64) -> bool {
    match core.runs.proof(run.raw()) {
        Some(proof) => proof.attempt == attempt && proof.terminal.is_none(),
        None => false,
    }
}

fn run_call_change(
    core: &mut Core,
    env: &Env<Limits>,
    run: Token,
    attempt: Token,
    event: views::Event,
) -> Queue<Output> {
    let mut out = Queue::uncapped();
    if live_attempt(core, run, attempt.raw()) {
        append_stream(super::marks::end_invalid(core, env), &mut out);
        let before = (views::retained_attempt(&core.views, run), views::revision(&core.views, run));
        append_stream(route_view(core, env, event), &mut out);
        if before != (views::retained_attempt(&core.views, run), views::revision(&core.views, run)) {
            changed_run(core, env, run, &mut out);
        }
    }
    out
}

fn changed_run(core: &mut Core, env: &Env<Limits>, run: Token, out: &mut Queue<Output>) {
    let mut named = None;
    for (_, flight) in core.flights.iter() {
        let crate::routing::flight::Flight::Watch { binding, .. } = flight else { continue };
        let subject = core.watches.subject(binding.subject).expect("bound current-run subject");
        match subject.shape() {
            SubjectShape::Run(task) if task == run.raw() => {
                named = Some(binding.subject.token());
                break;
            }
            SubjectShape::Application { .. }
            | SubjectShape::Run(_)
            | SubjectShape::Retained(_)
            | SubjectShape::Chips
            | SubjectShape::Other => {}
        }
    }
    if let Some(name) = named {
        let mut subjects = List::with_capacity(1);
        subjects.push(name).expect("one watched run subject");
        append_stream(route_view(core, env, views::Event::Changed { subjects }), out);
    }
}

pub(crate) fn stream_delivered(core: &mut Core, env: &Env<Limits>, watcher: Token) -> Queue<Output> {
    let mut out = Queue::uncapped();
    append_stream(super::marks::end_invalid(core, env), &mut out);
    append_stream(route_view(core, env, views::Event::StreamDelivered { watcher }), &mut out);
    out
}
fn append_stream(requests: Queue<Output>, out: &mut Queue<Output>) {
    let mut requests = requests;
    for _ in 0..requests.len() {
        let request = requests.pop().expect("stream output count");
        out.push(request);
    }
}

// Task facts serve both final task and final tree documents, through the same load.
pub(crate) fn retained_task(core: &Core, watcher: Token) -> Option<u64> {
    let binding = core.flights.watch_binding(watcher)?;
    retained_subject(core.watches.subject(binding.subject)?)
}

fn retained_subject(subject: &Subject) -> Option<u64> {
    match subject.shape() {
        SubjectShape::Retained(task) => Some(task),
        SubjectShape::Application { .. } | SubjectShape::Run(_) | SubjectShape::Chips | SubjectShape::Other => None,
    }
}

pub(crate) fn retained_made(
    core: &mut Core,
    env: &Env<Limits>,
    watcher: Token,
    document: Result<documents::Document, views::End>,
) -> Queue<Output> {
    let mut child = Queue::uncapped();
    let outcome = match &document {
        Ok(_) => views::Made::Ready,
        Err(why) => views::Made::Gone { why: *why },
    };
    crate::routing::step::step_views(core, env, views::Event::Made { watcher, outcome }, &mut child);
    if document.is_ok() {
        crate::routing::step::step_views(
            core,
            env,
            views::Event::EndWatch { watcher, end: views::End::Gone },
            &mut child,
        );
    }
    let mut out = Queue::uncapped();
    for _ in 0..child.len() {
        match child.pop().expect("made output count") {
            views::Request::Deliver { .. } => {
                let document = document.expect("ready retained document");
                out.push(Output::Port(Request::Held(Peer::Party(crate::engine::party::Out::Delivery {
                    watcher: core.flights.watcher(watcher).expect("bound watcher"),
                    document: Box::new(document),
                }))));
                return out;
            }
            views::Request::Ended { end, .. } => {
                let external = core.flights.watcher(watcher).expect("bound watcher");
                forget_watch(core, watcher);
                out.push(Output::Port(Request::Held(Peer::Party(crate::engine::party::Out::WatchEnded {
                    watcher: external,
                    why: end,
                }))));
            }
            views::Request::Watching { .. }
            | views::Request::Refused { .. }
            | views::Request::Make { .. }
            | views::Request::Stream { .. } => unreachable!("construction emits delivery or ending"),
        }
    }
    out
}

/// Finish a query construction after its connectors answered; the child may have closed meanwhile.
pub(crate) fn parts_made(
    core: &mut Core,
    env: &Env<Limits>,
    watcher: Token,
    document: Result<documents::Document, views::End>,
) -> Queue<Output> {
    let outcome = match &document {
        Ok(_) => views::Made::Ready,
        Err(why) => views::Made::Gone { why: *why },
    };
    let mut child = Queue::uncapped();
    crate::routing::step::step_views(core, env, views::Event::Made { watcher, outcome }, &mut child);
    let mut rest = Queue::uncapped();
    let mut out = Queue::uncapped();
    let mut document = document.ok();
    while let Some(request) = child.pop() {
        if let views::Request::Deliver { watcher } = request {
            out.push(Output::Port(Request::Held(Peer::Party(crate::engine::party::Out::Delivery {
                watcher: core.flights.watcher(watcher).expect("bound parts watcher"),
                document: Box::new(document.take().expect("ready parts document")),
            }))));
        } else {
            rest.push(request);
        }
    }
    append_stream(made_outputs(core, env, rest), &mut out);
    out
}

#[cfg(test)]
#[path = "../../tests/classify_subjects.rs"]
mod classifier_tests;
