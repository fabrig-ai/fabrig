//! Findings are routed in the deciding decision (temper/docs/design/domain/areas.md, 3 to 7;
//! temper/docs/design/domain/finding-acceptance.md, 2).
#[cfg(test)]
mod tests;
use super::{Decision, Domain, Env, Limits, Work, forge, forge_route, tasks};
use alloc::boxed::Box;
pub(crate) use forge::findings::{news_words, ownership_words};
use forge::{Filer, FindingRefusal, Holder, settings::AreaOwner};
use jig_domain_contract::{
    Connector, Up, effects,
    requests::NamedTask,
    settings::{Facts, Roster},
    topics,
};
use skein_lib::{List, Queue};
use temper_engine_domain_reporting::findings;
use temper_engine_domain_reporting::findings::{self as reporting, owns};
pub(crate) mod backstop;
mod class;
pub(super) mod escalating;
pub(crate) mod holdings;
mod outlook;
pub(super) mod person;
mod repairing;
pub(super) use repairing::{RepairDraft, seeded as repair_seeded};

pub(super) fn record_decision(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, row: forge::Decided) {
    let mut out = Queue::uncapped();
    domain.forge.write_decided(&super::environment_forge(env), row, &mut out).expect("room checked in the act");
    forge_route::outputs(domain, env, decision, &mut out);
}

pub(crate) fn goal_ended(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    task: u64,
    ending: forge::ReleaseEnding,
) {
    let _old = domain.area_tasks.remove(&task);
    let Some(project) = domain.forge.finding_goal_project(task) else { return };
    let mut out = Queue::uncapped();
    domain.forge.judge_goal_findings(&super::environment_forge(env), project, task, ending, &mut out);
    forge_route::outputs(domain, env, decision, &mut out);
}
pub(crate) fn fail_repair(domain: &mut Domain, project: u32, task: u64, until: skein_lib::Wall) {
    if let Some(up) = findings::fail_repair(&domain.forge, project, task, until) {
        crate::route::forge_procedure(domain, up);
    }
}
pub(super) fn named_for(domain: &Domain, project: u32, act: &forge::Triage) -> Box<[u64]> {
    findings::named_for(area_view(domain), project, act)
}

pub(super) fn roster(domain: &mut Domain, env: &Env<Limits>, project: u32) -> Option<Roster> {
    let request = skein_lib::Token::new(u64::MAX);
    let connector = Connector(domain.config.forge_connector);
    let input =
        jig_domain_core::Event::Connector(connector, Up::Effects(effects::Up::ProjectRoster { request, project }));
    let mut out = crate::engine::step(&mut domain.engine, env, input);
    let Some(jig_domain_core::Request::Ask(
        source,
        jig_domain_contract::Ask::Effects(effects::Ask::ProjectRoster { request: answered, facts }),
    )) = out.pop()
    else {
        unreachable!("a roster exchange answers inline");
    };
    assert!(source == connector && request == answered && out.is_empty(), "the roster exchange advances no work");
    facts
}

/// Resolve the follow owner's first standing area where liveness is known
/// (temper/docs/design/domain/forge/follows.md, 6).
#[must_use]
pub(super) fn follow_area(domain: &mut Domain, env: &Env<Limits>, project: u32, follow: u32) -> Option<Box<[u8]>> {
    let roster = roster(domain, env, project);
    let follow = domain.forge.follow(project, follow)?;
    let owner = match follow.owner {
        forge::settings::FollowOwner::Task(task) => Holder::Task(task),
        forge::settings::FollowOwner::Person(party) => Holder::Party(party),
    };
    for area in domain.forge.project_areas(project).areas {
        if let Some(area_owner) = &area.owner
            && stands(domain, project, area_owner, roster.as_ref()) == Some(owner)
        {
            return Some(area.name);
        }
    }
    None
}
/// Trusted root filing entry, also used after a party's membership admission.
/// The caller names the filer; automatic filings need no agent run or public request.
pub fn file_finding(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    filer: Filer,
    call: forge::FileFinding,
) -> forge::FileFindingAnswer {
    let result = domain.forge.prepare_file_finding(&env.limits.forge, env.wall, filer, call);
    match commit_prepared(domain, env, decision, result, Notice::Finding) {
        Ok(number) => forge::FileFindingAnswer::Filed { number },
        Err(why) => forge::FileFindingAnswer::Refused(why),
    }
}
/// Trusted landing-tier filing, with the follow's standing area (domain/red-findings.md, 2 and 9).
pub fn file_verdict(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    task: u64,
    filing: forge::VerdictFiling,
    told: Option<u64>,
) -> forge::FileFindingAnswer {
    let result = domain.forge.prepare_verdict_filing(&env.limits.forge, env.wall, Filer::Task(task), &filing);
    let mut write = match result {
        Ok(write) => write,
        Err(why) => return forge::FileFindingAnswer::Refused(why),
    };
    if let Some(follow) = filing.follow {
        write.row.area = follow_area(domain, env, filing.project, follow);
    }
    let mut notice = Notice::Finding;
    if let Some(goal) = told {
        use jig_domain_core::engine::application::{Facts, Read};
        let Facts::TaskContext(context) = super::application::facts(domain, env, Read::TaskContext { task: goal })
        else {
            unreachable!("task context answers its own read");
        };
        if reporting::can_route(filing.project, context.as_deref()) {
            write.row.state = forge::FindingState::Routed;
            write.row.goal = Some(goal);
            notice = Notice::RedAlreadyTold;
        }
    }
    match commit(domain, env, decision, write, notice) {
        Ok(number) => forge::FileFindingAnswer::Filed { number },
        Err(why) => forge::FileFindingAnswer::Refused(why),
    }
}
pub fn hand_finding(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    by: Filer,
    call: forge::HandFinding,
    roster: Option<&Roster>,
) -> forge::HandFindingAnswer {
    let result = match reporting::permitted(area_view(domain), call.project, call.number, by, roster) {
        Ok(()) => domain.forge.prepare_hand_finding(by, call),
        Err(why) => Err(why),
    };
    match commit_prepared(domain, env, decision, result, Notice::Hand) {
        Ok(_) => forge::HandFindingAnswer::Handed,
        Err(why) => forge::HandFindingAnswer::Refused(why),
    }
}
pub(super) fn return_finding(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    task: u64,
    call: forge::ReturnFinding,
    roster: &Roster,
) -> Result<forge::FindingDone, FindingRefusal> {
    let write = domain.forge.prepare_return_finding(task, call)?;
    let owner = holder(domain, write.row.project, write.row.area.as_deref(), Some(roster));
    let _number = commit(domain, env, decision, write, Notice::Hand)?;
    Ok(forge::FindingDone::Returned(owner))
}

#[expect(clippy::too_many_arguments, reason = "the caller context joins the named task facts of this request")]
pub fn triage_finding(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    by: Filer,
    call: forge::TriageFinding,
    roster: Option<&Roster>,
    named: &[NamedTask],
    caller: Option<&tasks::RunContext>,
) -> forge::TriageFindingAnswer {
    match &call.act {
        forge::Triage::Repair(act) => {
            return match repairing::repair(
                domain,
                env,
                decision,
                by,
                call.project,
                call.number,
                act,
                roster,
                named,
                caller,
            ) {
                Ok(goal) => forge::TriageFindingAnswer::Repaired(goal),
                Err(why) => forge::TriageFindingAnswer::Refused(why),
            };
        }
        forge::Triage::Escalate(act) => {
            return match escalating::escalate(domain, env, decision, by, call.project, call.number, act, roster, caller)
            {
                Ok(task) => forge::TriageFindingAnswer::Escalated(task),
                Err(why) => forge::TriageFindingAnswer::Refused(why),
            };
        }
        forge::Triage::Route(_)
        | forge::Triage::Backlog
        | forge::Triage::Drop(_)
        | forge::Triage::Blame(_)
        | forge::Triage::Proof(_) => {}
    }
    let without_news = match &call.act {
        forge::Triage::Blame(_) | forge::Triage::Proof(_) => true,
        forge::Triage::Route(_)
        | forge::Triage::Backlog
        | forge::Triage::Drop(_)
        | forge::Triage::Repair(_)
        | forge::Triage::Escalate(_) => false,
    };
    let result = prepare_triage(domain, by, call, roster, named);
    let result = if without_news {
        match result {
            Ok(write) => Ok(commit_without_news(domain, env, decision, write)),
            Err(why) => Err(why),
        }
    } else {
        commit_prepared(domain, env, decision, result, Notice::Finding)
    };
    match result {
        Ok(_) => forge::TriageFindingAnswer::Triaged,
        Err(why) => forge::TriageFindingAnswer::Refused(why),
    }
}
fn prepare_triage(
    domain: &Domain,
    by: Filer,
    call: forge::TriageFinding,
    roster: Option<&Roster>,
    named: &[NamedTask],
) -> Result<forge::FindingWrite, FindingRefusal> {
    findings::prepare_triage(area_view(domain), by, call, roster, named)
}
fn commit_prepared(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    write: Result<forge::FindingWrite, FindingRefusal>,
    notice: Notice,
) -> Result<u32, FindingRefusal> {
    commit(domain, env, decision, write?, notice)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Notice {
    Finding,
    Hand,
    RedAlreadyTold,
}

#[expect(clippy::unnecessary_wraps, reason = "keep the finding commit result used by forge routes")]
pub(super) fn commit(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    mut write: forge::FindingWrite,
    notice: Notice,
) -> Result<u32, FindingRefusal> {
    let row = &mut write.row;
    let recipient = match row.state {
        forge::FindingState::New => {
            let roster = roster(domain, env, row.project);
            holdings::new_recipient(domain, row, roster.as_ref())
        }
        forge::FindingState::Routed
        | forge::FindingState::Backlog
        | forge::FindingState::Dropped
        | forge::FindingState::Claimed => None,
    };
    if let Some(current) = domain.forge.finding(row.project, row.number) {
        row.holding.clone_from(&current.holding);
    }
    holdings::assign(domain, env.wall, row, recipient);
    // A route wakes the goal without assigning a holding there.
    let wake = if row.state == forge::FindingState::Routed && row.cleared.is_none() { row.goal } else { recipient };
    if notice != Notice::RedAlreadyTold
        && let Some(task) = wake
        && let Some(subscription) = subscribe(domain, env, decision, task, row.project)
    {
        let words = news_words(row, notice == Notice::Hand, env.limits.tasks.message_bytes);
        news(domain, task, subscription, true, words);
    }
    Ok(commit_without_news(domain, env, decision, write))
}
fn commit_without_news(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    write: forge::FindingWrite,
) -> u32 {
    let number = write.row.number;
    let mut output = Queue::uncapped();
    domain.forge.commit_finding(&env.limits.forge, write, &mut output);
    forge_route::outputs(domain, env, decision, &mut output);
    number
}
/// Read the old holders while the effective settings still precede the save.
/// Only the grouped delta crosses the commit barrier (domain/areas.md, 5).
pub(super) fn settings_holders(
    domain: &Domain,
    facts: &Facts,
    items: &[forge::settings::Asked],
) -> List<(u32, u32, Holder)> {
    findings::settings_holders(area_view(domain), facts, items)
}

pub(super) fn settings_saved(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    facts: &Facts,
    before: &[(u32, u32, Holder)],
    out: &mut Queue<forge::Request>,
) {
    let mut moves = List::uncapped();
    for &(project, number, old) in before {
        let Some(row) = domain.forge.finding(project, number) else { continue };
        let new = findings::settings_holder(area_view(domain), facts, project, row.area.as_deref());
        if new != old {
            moves.push((project, number, new)).expect("one move per affected finding");
        }
    }
    owners_moved(domain, env, decision, moves.as_slice(), out);
}

fn owners_moved(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    moves: &[(u32, u32, Holder)],
    out: &mut Queue<forge::Request>,
) {
    let groups = findings::owners_moved(&mut domain.forge, &env.limits.forge, moves, out);
    for &(project, number, new) in moves {
        if let Some(row) = domain.forge.finding(project, number)
            && row.state == forge::FindingState::New
        {
            holdings::reassign(domain, env, (project, number), holdings::task(new), out);
        }
    }
    for (&(project, task), numbers) in &groups {
        super::emit(
            decision,
            &env.limits,
            crate::Delivery::FindingsOwned {
                project,
                task,
                words: ownership_words(project, numbers.as_slice(), env.limits.tasks.message_bytes),
            },
        );
    }
}

/// Subscribe and tell the new holder in the decision after the settings commit.
pub(crate) fn tell_owner(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    project: u32,
    task: u64,
    words: Box<[u8]>,
) {
    if let Some(subscription) = subscribe(domain, env, decision, task, project) {
        news(domain, task, subscription, true, words);
    }
}

fn news(domain: &mut Domain, task: u64, subscription: u64, each: bool, words: Box<[u8]>) {
    super::forge_up(
        domain,
        Up::Topics(topics::Up::News {
            task,
            subscription,
            topic: subscription,
            class: tasks::NewsClass::Wakes,
            each,
            words,
        }),
    );
}

fn subscribe(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: u64, project: u32) -> Option<u64> {
    let topic = forge::Topic::Findings { project };
    if let Some(row) = domain.forge.topic_subscriber(task, &topic) {
        let number = row.number;
        let subscription = forge_route::numbered_topic(domain, number, number);
        let _installed = install_topic(domain, env, decision, task, subscription);
        return Some(number);
    }
    let request = domain.subscription_request();
    let up = topics::Up::NumberTopic { request, task };
    match forge_route::topic_exchange(domain, env, up) {
        topics::Ask::TopicNumbered { request: answered, task: owner, subscription: number, topic: hub_topic } => {
            assert_eq!((answered, owner), (request, task), "findings topic's numbering answer");
            let subscription = forge_route::numbered_topic(domain, number, hub_topic);
            let subscriber = forge::Subscriber {
                named: false,
                task,
                number,
                topic,
                own_change: None,
                goal_tasks: None,
                paths: Box::default(),
            };
            if !domain.forge.can_subscribe(&env.limits.forge, &subscriber)
                || !install_topic(domain, env, decision, task, subscription)
            {
                return None;
            }
            super::forge_event(domain, env, decision, forge::Event::Subscribe { subscription: subscriber });
            Some(number)
        }
        topics::Ask::Refused { .. } => unreachable!("admitted message number"),
        topics::Ask::CallNumbered { .. }
        | topics::Ask::CallReserved { .. }
        | topics::Ask::Subscribed { .. }
        | topics::Ask::Unsubscribed { .. }
        | topics::Ask::Ended { .. }
        | topics::Ask::Holding { .. } => unreachable!("the engine answers the number request"),
    }
}

fn install_topic(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    task: u64,
    subscription: topics::Subscription,
) -> bool {
    let connector = domain.config.forge_connector;
    let requests = forge_route::step_engine(
        domain,
        env,
        jig_domain_core::Event::Connector(
            Connector(connector),
            Up::Topics(topics::Up::Subscribe { reply: super::internal(u64::MAX), task, subscription }),
        ),
    );
    let mut installed = false;
    for output in &requests {
        if let jig_domain_core::Request::Write(jig_domain_core::Write::Save(jig_domain_core::Record::Tasks(
            tasks::Stored::Live(row),
        ))) = output
            && row.number == task
        {
            for known in &row.subscriptions {
                installed |= known.number == subscription.number;
            }
        }
    }
    super::route_engine_requests(domain, env, decision, requests);
    installed
}
pub(super) fn triager(domain: &Domain, project: u32) -> Option<u64> {
    repairing::triager(domain, project)
}

pub(super) fn triager_funds(
    domain: &Domain,
    env: &Env<Limits>,
    project: u32,
    named: &[NamedTask],
    roster: Option<&Roster>,
) -> temper_engine_domain_reporting::outlook::Funds {
    let triager = triager(domain, project)?;
    for task in named {
        if task.task == triager {
            let left = repairing::funds_left(task.handed_down.as_ref()?.numbers);
            let standing = task.context.as_ref()?;
            let triager = super::work::repair::Triager { requester: standing.requester, words: &standing.spec.words };
            return Some((left, super::work::repair::budget(domain, env, project, triager, roster, left)));
        }
    }
    None
}

pub(super) fn outlook_triager(
    domain: &Domain,
    project: u32,
    number: u32,
    by: Filer,
    roster: Option<&Roster>,
) -> Option<u64> {
    let row = domain.forge.finding(project, number)?;
    let held = holder(domain, project, row.area.as_deref(), roster);
    if shows_outlook(by, row, held, roster) && domain.forge.project_repairs(project).is_ok() {
        return triager(domain, project);
    }
    None
}

fn shows_outlook(by: Filer, row: &forge::Finding, held: Holder, roster: Option<&Roster>) -> bool {
    owns(by, held, roster) && row.kind == forge::FindingKind::Red && row.blame.is_some()
}

#[expect(clippy::too_many_arguments, reason = "the finding outlook uses admitted filer and triager facts")]
pub(super) fn read_by(
    domain: &Domain,
    env: &Env<Limits>,
    project: u32,
    number: u32,
    by: Filer,
    roster: Option<&Roster>,
    caller: Option<&tasks::RunContext>,
    available: temper_engine_domain_reporting::outlook::Funds,
) -> Option<forge::FindingAnswer> {
    let row = domain.forge.finding(project, number)?;
    let held = holder(domain, project, row.area.as_deref(), roster);
    let outlook = if shows_outlook(by, row, held, roster) {
        outlook::read(domain, env, by, row, caller, available)
    } else {
        Box::new([])
    };
    Some(reporting::answer(&domain.forge, row, held, outlook))
}

fn append(text: &mut List<u8>, words: &[u8]) {
    for &byte in words {
        text.push(byte).expect("bounded findings words");
    }
}

/// The already-committed file edit replaces the old effective areas.
pub(super) fn areas_changed(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    project: u32,
    areas: &[forge::AreaInForce],
    out: &mut Queue<forge::Request>,
) {
    let roster = roster(domain, env, project);
    let mut moves = List::uncapped();
    let current = domain.forge.project_areas(project);
    for (_, row) in domain.forge.findings(project) {
        if !row.state.ended() && !row.needs_no_triage() {
            let area = row.area.as_deref();
            let old = reporting::holder_in(area_view(domain), project, area, areas, roster.as_ref());
            let new = reporting::holder_in(area_view(domain), project, area, &current.areas, roster.as_ref());
            if old != new {
                moves.push((project, row.number, new)).expect("one move per open finding");
            }
        }
    }
    owners_moved(domain, env, decision, moves.as_slice(), out);
}

pub(super) fn keep_areas(domain: &mut Domain, facts: &Facts) {
    domain.area_tasks = reporting::keep_areas(area_view(domain), facts);
}

#[must_use]
pub fn stands(domain: &Domain, project: u32, owner: &AreaOwner, roster: Option<&Roster>) -> Option<Holder> {
    reporting::stands(area_view(domain), project, owner, roster)
}

#[must_use]
pub fn holder(domain: &Domain, project: u32, area: Option<&[u8]>, roster: Option<&Roster>) -> Holder {
    reporting::holder(area_view(domain), project, area, roster)
}

#[must_use]
pub fn document(
    domain: &Domain,
    project: u32,
    party: u64,
    filter: forge::FindingsFilter,
    roster: Option<&Roster>,
) -> forge::Findings {
    reporting::document(area_view(domain), project, party, filter, roster)
}

#[must_use]
pub fn read(domain: &Domain, project: u32, number: u32, roster: Option<&Roster>) -> Option<forge::FindingAnswer> {
    reporting::read(area_view(domain), project, number, roster)
}

fn area_view(domain: &Domain) -> reporting::Owners<'_> {
    reporting::Owners { forge: &domain.forge, standing: &domain.area_tasks, work: &domain.work_settings }
}

fn holds(
    domain: &Domain,
    project: u32,
    number: u32,
    by: Filer,
    roster: Option<&Roster>,
) -> Result<bool, FindingRefusal> {
    reporting::holds(area_view(domain), project, number, by, roster)
}

fn permitted(
    domain: &Domain,
    project: u32,
    number: u32,
    by: Filer,
    roster: Option<&Roster>,
) -> Result<(), FindingRefusal> {
    reporting::permitted(area_view(domain), project, number, by, roster)
}
