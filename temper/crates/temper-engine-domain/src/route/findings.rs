//! Findings are routed in the deciding decision (temper/docs/design/domain/areas.md, 3 to 7).
#[cfg(test)]
mod tests;
use super::{Decision, Domain, Env, Limits, Work, forge, forge_route, tasks};
use alloc::boxed::Box;
pub(crate) use forge::findings::{cut_words, news_words, ownership_words};
use forge::{Filer, FindingRefusal, Holder, settings::AreaOwner};
use jig_domain_contract::{
    Connector, Up, effects, procedures,
    requests::NamedTask,
    settings::{Facts, Roster},
    topics,
};
use skein_lib::{List, Map, Queue};
use temper_engine_domain_translate::project_settings;
mod class;
pub(super) mod escalating;
mod outlook;
mod repairing;
pub(super) use repairing::{GoalDraft, seeded as repair_seeded};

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
    let Some(context) = domain.forge.holding_context(task) else { return };
    let hours = until.as_nanos().saturating_sub(context.created_at.as_nanos()).div_euclid(3_600_000_000_000);
    let mut words = List::uncapped();
    for part in [b"past its repair deadline of ".as_slice(), skein_lib::Decimal::of(hours).as_bytes(), b" hours"] {
        for &byte in part {
            words.push(byte).expect("bounded deadline reason");
        }
    }
    crate::route::forge_procedure(
        domain,
        procedures::Up::Control {
            reply: skein_lib::ReplyTo::new(skein_lib::Token::new(task)),
            by: tasks::Party::Deployment { project },
            control: procedures::Control::Fail(procedures::Fail { task, reason: words.into_boxed() }),
        },
    );
}
fn live(row: &tasks::RunContext, project: u32) -> bool {
    if row.project != project {
        return false;
    }
    match row.phase {
        tasks::Phase::Waiting
        | tasks::Phase::Active(_)
        | tasks::Phase::Held { was: tasks::Was::Waiting | tasks::Was::Active(_), .. } => true,
        tasks::Phase::Closing(_) | tasks::Phase::Ended(_) | tasks::Phase::Held { was: tasks::Was::Closing(_), .. } => {
            false
        }
    }
}
pub(super) fn named_for(domain: &Domain, project: u32, act: &forge::Triage) -> Box<[u64]> {
    match act {
        forge::Triage::Route(goal) => Box::new([*goal]),
        forge::Triage::Repair(_) => {
            let charter = match domain.forge.project_triager(project) {
                Some(AreaOwner::Task(task)) => return Box::new([*task]),
                Some(AreaOwner::Charter(charter)) => Some(*charter),
                Some(AreaOwner::CharterNamed(name)) => domain.work_settings.charter_named(name),
                Some(AreaOwner::Party(_) | AreaOwner::Role(_)) | None => None,
            };
            if let Some(charter) = charter
                && let Some(task) = domain.forge.standing_task(project, charter)
            {
                Box::new([task])
            } else {
                Box::new([])
            }
        }
        forge::Triage::Backlog | forge::Triage::Drop(_) | forge::Triage::Blame(_) | forge::Triage::Escalate(_) => {
            Box::new([])
        }
    }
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

fn role(roster: Option<&Roster>, party: u64) -> Option<super::people::Role> {
    for member in &roster?.members {
        if member.number == party {
            return Some(member.role);
        }
    }
    None
}

pub(super) fn keep_areas(domain: &mut Domain, facts: &Facts) {
    let mut tasks = Map::uncapped();
    for project in &facts.projects {
        let number = project.number;
        let areas = domain.forge.project_areas(number);
        for area in &areas.areas {
            if let Some(owner) = &area.owner {
                keep_area_owner(domain, facts, number, owner, &mut tasks);
            }
        }
        if let Some(owner) = domain.forge.project_triager(number) {
            keep_area_owner(domain, facts, number, owner, &mut tasks);
        }
    }
    domain.area_tasks = tasks;
}

fn keep_area_owner(domain: &Domain, facts: &Facts, project: u32, owner: &AreaOwner, tasks: &mut Map<u64, u32>) {
    let AreaOwner::Task(task) = *owner else { return };
    let standing = match project_settings::task(facts, project, task) {
        Some(row) => project_settings::standing(&row.phase),
        None => false,
    };
    if domain.area_tasks.get(&task) == Some(&project) || standing {
        tasks.insert(task, project).expect("only configured task-owned areas and triagers");
    }
}

#[must_use]
pub fn stands(domain: &Domain, project: u32, owner: &AreaOwner, roster: Option<&Roster>) -> Option<Holder> {
    match owner {
        AreaOwner::Task(number) if domain.area_tasks.get(number) == Some(&project) => Some(Holder::Task(*number)),
        AreaOwner::Task(_) => None,
        AreaOwner::Party(number) => {
            role(roster, *number)?;
            Some(Holder::Party(*number))
        }
        AreaOwner::Role(number) => Some(Holder::Role(*number)),
        AreaOwner::Charter(charter) => standing_charter(domain, project, *charter),
        AreaOwner::CharterNamed(name) => standing_charter(domain, project, domain.work_settings.charter_named(name)?),
    }
}

fn standing_charter(domain: &Domain, project: u32, charter: u32) -> Option<Holder> {
    let task = domain.forge.standing_task(project, charter)?;
    Some(Holder::Task(task))
}

#[must_use]
pub fn holder(domain: &Domain, project: u32, area: Option<&[u8]>, roster: Option<&Roster>) -> Holder {
    let areas = domain.forge.project_areas(project);
    holder_in(domain, project, area, &areas.areas, roster)
}
fn holder_in(
    domain: &Domain,
    project: u32,
    area: Option<&[u8]>,
    areas: &[forge::AreaInForce],
    roster: Option<&Roster>,
) -> Holder {
    let triager = domain.forge.project_triager(project);
    let mut standing = List::with_capacity(2);
    for row in areas {
        if area == Some(row.name.as_ref())
            && let Some(owner) = &row.owner
            && let Some(holder) = stands(domain, project, owner, roster)
        {
            standing.push((owner, holder)).expect("one named area");
        }
    }
    if let Some(owner) = triager
        && let Some(holder) = stands(domain, project, owner, roster)
    {
        standing.push((owner, holder)).expect("one triager beside the named area");
    }
    forge::owner(area, areas, triager, standing.as_slice())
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
#[must_use]
pub fn mine(roster: Option<&Roster>, party: u64, holder: Holder) -> bool {
    match holder {
        Holder::Task(_) => false,
        Holder::Party(number) => number == party,
        Holder::Role(number) => match role(roster, party) {
            Some(role) => role.number() == number,
            None => false,
        },
    }
}
fn permitted(
    domain: &Domain,
    project: u32,
    number: u32,
    by: Filer,
    roster: Option<&Roster>,
) -> Result<(), FindingRefusal> {
    let row = domain.forge.finding(project, number).ok_or(FindingRefusal::NoFinding)?;
    let held = holder(domain, project, row.area.as_deref(), roster);
    let allowed = match by {
        Filer::Task(number) => held == Holder::Task(number),
        Filer::Party(party) => role(roster, party) == Some(super::people::Role::Owner) || mine(roster, party, held),
    };
    if allowed { Ok(()) } else { Err(FindingRefusal::NotYours(held)) }
}

/// The holder itself, without a project owner's override of another holder's act.
fn holds(
    domain: &Domain,
    project: u32,
    number: u32,
    by: Filer,
    roster: Option<&Roster>,
) -> Result<bool, FindingRefusal> {
    let row = domain.forge.finding(project, number).ok_or(FindingRefusal::NoFinding)?;
    let held = holder(domain, project, row.area.as_deref(), roster);
    Ok(owns(by, held, roster))
}

fn owns(by: Filer, held: Holder, roster: Option<&Roster>) -> bool {
    match by {
        Filer::Task(task) => held == Holder::Task(task),
        Filer::Party(party) => mine(roster, party, held),
    }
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
    match commit_prepared(domain, env, decision, result, false) {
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
) -> forge::FileFindingAnswer {
    let result = domain.forge.prepare_verdict_filing(&env.limits.forge, env.wall, Filer::Task(task), &filing);
    let result = match result {
        Ok(mut write) => {
            if let Some(follow) = filing.follow {
                write.row.area = follow_area(domain, env, filing.project, follow);
            }
            Ok(write)
        }
        Err(why) => Err(why),
    };
    match commit_prepared(domain, env, decision, result, false) {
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
    let result = match permitted(domain, call.project, call.number, by, roster) {
        Ok(()) => domain.forge.prepare_hand_finding(by, call),
        Err(why) => Err(why),
    };
    match commit_prepared(domain, env, decision, result, true) {
        Ok(_) => forge::HandFindingAnswer::Handed,
        Err(why) => forge::HandFindingAnswer::Refused(why),
    }
}
pub fn triage_finding(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    by: Filer,
    call: forge::TriageFinding,
    roster: Option<&Roster>,
    named: &[NamedTask],
) -> forge::TriageFindingAnswer {
    match &call.act {
        forge::Triage::Repair(act) => {
            return match repairing::repair(domain, env, decision, by, call.project, call.number, act, roster, named) {
                Ok(goal) => forge::TriageFindingAnswer::Repaired(goal),
                Err(why) => forge::TriageFindingAnswer::Refused(why),
            };
        }
        forge::Triage::Escalate(act) => {
            return match escalating::escalate(domain, env, by, call.project, call.number, act, roster) {
                Ok(task) => forge::TriageFindingAnswer::Escalated(task),
                Err(why) => forge::TriageFindingAnswer::Refused(why),
            };
        }
        forge::Triage::Route(_) | forge::Triage::Backlog | forge::Triage::Drop(_) | forge::Triage::Blame(_) => {}
    }
    let blame = match &call.act {
        forge::Triage::Blame(_) => true,
        forge::Triage::Route(_)
        | forge::Triage::Backlog
        | forge::Triage::Drop(_)
        | forge::Triage::Repair(_)
        | forge::Triage::Escalate(_) => false,
    };
    let result = prepare_triage(domain, by, call, roster, named);
    let result = if blame {
        match result {
            Ok(write) => Ok(commit_without_news(domain, env, decision, write)),
            Err(why) => Err(why),
        }
    } else {
        commit_prepared(domain, env, decision, result, false)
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
    permitted(domain, call.project, call.number, by, roster)?;
    if holds(domain, call.project, call.number, by, roster)? {
        let row = domain.forge.finding(call.project, call.number).expect("admitted finding");
        domain.forge.check_open_escalation(row)?;
    }
    match &call.act {
        forge::Triage::Route(goal) => {
            let Some(row) = super::work::named(named, *goal) else { return Err(FindingRefusal::NoGoal) };
            if !live(row, call.project) || row.label != 2 || row.tracked.is_none() {
                return Err(FindingRefusal::NoGoal);
            }
        }
        forge::Triage::Backlog
        | forge::Triage::Drop(_)
        | forge::Triage::Repair(_)
        | forge::Triage::Blame(_)
        | forge::Triage::Escalate(_) => {}
    }
    domain.forge.prepare_triage_finding(by, call)
}
fn commit_prepared(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    write: Result<forge::FindingWrite, FindingRefusal>,
    hand: bool,
) -> Result<u32, FindingRefusal> {
    commit(domain, env, decision, write?, hand)
}
#[expect(clippy::unnecessary_wraps, reason = "keep the finding commit result used by forge routes")]
pub(crate) fn commit(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    write: forge::FindingWrite,
    hand: bool,
) -> Result<u32, FindingRefusal> {
    let row = &write.row;
    let recipient = match row.state {
        forge::FindingState::New => {
            let roster = roster(domain, env, row.project);
            match holder(domain, row.project, row.area.as_deref(), roster.as_ref()) {
                Holder::Task(task) => Some(task),
                Holder::Party(_) | Holder::Role(_) => None,
            }
        }
        forge::FindingState::Routed => row.goal,
        forge::FindingState::Backlog | forge::FindingState::Dropped => None,
    };
    if let Some(task) = recipient
        && let Some(subscription) = subscribe(domain, env, decision, task, row.project)
    {
        let words = news_words(row, hand, env.limits.tasks.message_bytes);
        news(domain, task, subscription, words);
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
fn settings_stands(domain: &Domain, facts: &Facts, project: u32, owner: &AreaOwner) -> Option<Holder> {
    let charter = match owner {
        AreaOwner::Task(number) => {
            let task = project_settings::task(facts, project, *number)?;
            return if project_settings::standing(&task.phase) { Some(Holder::Task(*number)) } else { None };
        }
        AreaOwner::Party(number) => {
            project_settings::member(facts, project, *number)?;
            return Some(Holder::Party(*number));
        }
        AreaOwner::Role(number) => return Some(Holder::Role(*number)),
        AreaOwner::Charter(charter) => *charter,
        AreaOwner::CharterNamed(name) => {
            let mut number = None;
            for charter in &facts.current.charters {
                if let Some(offered) = &charter.offered
                    && offered.name.as_deref() == Some(name)
                    && match number {
                        Some(number) => offered.number < number,
                        None => true,
                    }
                {
                    number = Some(offered.number);
                }
            }
            number?
        }
    };
    standing_charter(domain, project, charter)
}

fn settings_holder(domain: &Domain, facts: &Facts, project: u32, area: Option<&[u8]>) -> Holder {
    let areas = domain.forge.project_areas(project);
    let triager = domain.forge.project_triager(project);
    let mut standing = List::with_capacity(17);
    for area in &areas.areas {
        if let Some(owner) = &area.owner
            && let Some(holder) = settings_stands(domain, facts, project, owner)
        {
            standing.push((owner, holder)).expect("sixteen areas");
        }
    }
    if let Some(owner) = triager
        && let Some(holder) = settings_stands(domain, facts, project, owner)
    {
        standing.push((owner, holder)).expect("one triager beside areas");
    }
    forge::owner(area, &areas.areas, triager, standing.as_slice())
}

/// Read the old holders while the effective settings still precede the save.
/// Only the grouped delta crosses the commit barrier (domain/areas.md, 5).
pub(super) fn settings_holders(
    domain: &Domain,
    facts: &Facts,
    items: &[forge::settings::Asked],
) -> List<(u32, u32, Holder)> {
    let mut projects = Map::uncapped();
    for item in items {
        if item.kind == 14 || item.kind == 15 {
            projects.insert(item.scope, ()).expect("one project per settings scope");
        }
    }
    let mut holders = List::uncapped();
    for (&project, ()) in &projects {
        for (_, row) in domain.forge.findings(project) {
            if !row.state.ended() && !row.needs_no_triage() {
                holders
                    .push((project, row.number, settings_holder(domain, facts, project, row.area.as_deref())))
                    .expect("one old holder per open finding");
            }
        }
    }
    holders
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
        let new = settings_holder(domain, facts, project, row.area.as_deref());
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
    let mut groups = Map::<(u32, u64), List<u32>>::uncapped();
    for &(project, number, new) in moves {
        domain.forge.leave_escalation(&env.limits.forge, project, number, out);
        match new {
            Holder::Task(task) => {
                let key = (project, task);
                if !groups.contains_key(&key) {
                    groups.insert(key, List::uncapped()).expect("one group per new task holder");
                }
                groups.get_mut(&key).expect("inserted holder group").push(number).expect("one number per finding");
            }
            Holder::Party(_) | Holder::Role(_) => {}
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
        news(domain, task, subscription, words);
    }
}

fn news(domain: &mut Domain, task: u64, subscription: u64, words: Box<[u8]>) {
    super::forge_up(
        domain,
        Up::Topics(topics::Up::News { task, subscription, topic: subscription, class: tasks::NewsClass::Wakes, words }),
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
            let subscriber =
                forge::Subscriber { task, number, topic, own_change: None, goal_tasks: None, paths: Box::default() };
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
        | topics::Ask::Ended { .. } => unreachable!("the engine answers the number request"),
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
#[must_use]
pub fn document(
    domain: &Domain,
    project: u32,
    party: u64,
    filter: forge::FindingsFilter,
    roster: Option<&Roster>,
) -> forge::Findings {
    let mut rows = List::with_capacity(128);
    let mut cut = false;
    for (_, row) in domain.forge.findings(project).rev() {
        let held = holder(domain, project, row.area.as_deref(), roster);
        let keep = match filter {
            forge::FindingsFilter::Triage { state, mine: only_mine } => {
                let state_kept = match state {
                    Some(state) => state == row.state,
                    None => true,
                };
                state_kept && (!only_mine || (!row.needs_no_triage() && mine(roster, party, held)))
            }
            forge::FindingsFilter::Goal(_) | forge::FindingsFilter::Milestone(_) => blamed_on(row, filter),
        };
        if !keep {
            continue;
        }
        if rows.push(domain.forge.finding_row(row, held)).is_err() {
            cut = true;
        }
    }
    let areas = domain.forge.project_areas(project);
    let mut listed = List::with_capacity(16);
    for area in areas.areas {
        listed
            .push(forge::AreaRow {
                holder: match &area.owner {
                    Some(owner) => stands(domain, project, owner, roster),
                    None => None,
                },
                name: area.name,
                words: area.words,
                owner: area.owner,
            })
            .expect("bounded areas");
    }
    forge::Findings {
        project,
        rows: rows.into_boxed(),
        areas: listed.into_boxed(),
        triager: domain.forge.project_triager(project).cloned(),
        holder: holder(domain, project, None, roster),
        cut,
        areas_from: match areas.source {
            Some(source) => Some(source.revision),
            None => None,
        },
    }
}
fn blamed_on(row: &forge::Finding, filter: forge::FindingsFilter) -> bool {
    let Some(blame) = &row.blame else { return false };
    for landing in &blame.landings {
        for goal in &landing.goals {
            let found = match filter {
                forge::FindingsFilter::Goal(number) => goal.goal == number,
                forge::FindingsFilter::Milestone(number) => goal.milestone == Some(number),
                forge::FindingsFilter::Triage { .. } => false,
            };
            if found {
                return true;
            }
        }
    }
    false
}
#[must_use]
pub fn read(domain: &Domain, project: u32, number: u32, roster: Option<&Roster>) -> Option<forge::FindingAnswer> {
    let row = domain.forge.finding(project, number)?;
    let held = holder(domain, project, row.area.as_deref(), roster);
    Some(answer(domain, row, held, Box::new([])))
}

pub(super) fn read_by(
    domain: &Domain,
    env: &Env<Limits>,
    project: u32,
    number: u32,
    by: Filer,
    roster: Option<&Roster>,
) -> Option<forge::FindingAnswer> {
    let row = domain.forge.finding(project, number)?;
    let held = holder(domain, project, row.area.as_deref(), roster);
    let outlook = if owns(by, held, roster) && row.kind == forge::FindingKind::Red && row.blame.is_some() {
        outlook::read(domain, env, by, row)
    } else {
        Box::new([])
    };
    Some(answer(domain, row, held, outlook))
}

fn answer(domain: &Domain, row: &forge::Finding, held: Holder, outlook: Box<[u8]>) -> forge::FindingAnswer {
    forge::FindingAnswer {
        row: domain.forge.finding_row(row, held),
        body: row.body.clone(),
        filer: row.filer,
        blame: row.blame.clone(),
        outlook,
    }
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
            let old = holder_in(domain, project, area, areas, roster.as_ref());
            let new = holder_in(domain, project, area, &current.areas, roster.as_ref());
            if old != new {
                moves.push((project, row.number, new)).expect("one move per open finding");
            }
        }
    }
    owners_moved(domain, env, decision, moves.as_slice(), out);
}
