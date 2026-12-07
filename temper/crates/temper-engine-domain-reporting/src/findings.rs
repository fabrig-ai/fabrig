//! Finding and area views from standing owners and the current connector records (temper/docs/design/client/forge/records.md, 7).
pub mod deferral;
#[cfg(test)]
mod tests;
use alloc::boxed::Box;
use jig_domain_contract::settings::{Facts, Roster};
use jig_domain_core_vocabulary::{people, tasks};
use skein_lib::{List, Map};
use temper_engine_domain_forge::{self as forge, Filer, FindingRefusal, Holder, settings::AreaOwner};
use temper_engine_domain_settings::work::WorkSettings;
use temper_engine_domain_translate::project_settings;

/// The inputs to resolving an area owner; no engine or journal state is read.
#[derive(Clone, Copy, Debug)]
pub struct Owners<'a> {
    pub forge: &'a forge::Domain,
    pub standing: &'a Map<u64, u32>,
    pub work: &'a WorkSettings,
}

#[must_use]
pub fn keep_areas(domain: Owners<'_>, facts: &Facts) -> Map<u64, u32> {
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
    tasks
}

fn keep_area_owner(domain: Owners<'_>, facts: &Facts, project: u32, owner: &AreaOwner, tasks: &mut Map<u64, u32>) {
    let AreaOwner::Task(task) = *owner else { return };
    let standing = match project_settings::task(facts, project, task) {
        Some(row) => project_settings::standing(&row.phase),
        None => false,
    };
    if domain.standing.get(&task) == Some(&project) || standing {
        tasks.insert(task, project).expect("only configured task-owned areas and triagers");
    }
}

#[must_use]
pub fn role(roster: Option<&Roster>, party: u64) -> Option<people::Role> {
    for member in &roster?.members {
        if member.number == party {
            return Some(member.role);
        }
    }
    None
}

#[must_use]
pub fn live(row: &tasks::RunContext, project: u32) -> bool {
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

#[must_use]
pub fn stands(domain: Owners<'_>, project: u32, owner: &AreaOwner, roster: Option<&Roster>) -> Option<Holder> {
    match owner {
        AreaOwner::Task(number) if domain.standing.get(number) == Some(&project) => Some(Holder::Task(*number)),
        AreaOwner::Task(_) => None,
        AreaOwner::Party(number) => {
            role(roster, *number)?;
            Some(Holder::Party(*number))
        }
        AreaOwner::Role(number) => Some(Holder::Role(*number)),
        AreaOwner::Charter(charter) => standing_charter(domain, project, *charter),
        AreaOwner::CharterNamed(name) => standing_charter(domain, project, domain.work.charter_named(name)?),
    }
}

fn standing_charter(domain: Owners<'_>, project: u32, charter: u32) -> Option<Holder> {
    let task = domain.forge.standing_task(project, charter)?;
    Some(Holder::Task(task))
}

#[must_use]
pub fn holder(domain: Owners<'_>, project: u32, area: Option<&[u8]>, roster: Option<&Roster>) -> Holder {
    let areas = domain.forge.project_areas(project);
    holder_in(domain, project, area, &areas.areas, roster)
}

#[must_use]
pub fn holder_in(
    domain: Owners<'_>,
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

pub fn permitted(
    domain: Owners<'_>,
    project: u32,
    number: u32,
    by: Filer,
    roster: Option<&Roster>,
) -> Result<(), FindingRefusal> {
    let row = domain.forge.finding(project, number).ok_or(FindingRefusal::NoFinding)?;
    let held = holder(domain, project, row.area.as_deref(), roster);
    let allowed = match by {
        Filer::Task(number) => held == Holder::Task(number),
        Filer::Party(party) => role(roster, party) == Some(people::Role::Owner) || mine(roster, party, held),
    };
    if allowed { Ok(()) } else { Err(FindingRefusal::NotYours(held)) }
}

/// The holder itself, without a project owner's override of another holder's act.
pub fn holds(
    domain: Owners<'_>,
    project: u32,
    number: u32,
    by: Filer,
    roster: Option<&Roster>,
) -> Result<bool, FindingRefusal> {
    let row = domain.forge.finding(project, number).ok_or(FindingRefusal::NoFinding)?;
    let held = holder(domain, project, row.area.as_deref(), roster);
    Ok(owns(by, held, roster))
}

#[must_use]
pub fn owns(by: Filer, held: Holder, roster: Option<&Roster>) -> bool {
    match by {
        Filer::Task(task) => held == Holder::Task(task),
        Filer::Party(party) => mine(roster, party, held),
    }
}

#[must_use]
#[expect(clippy::manual_map, reason = "step code matches the current area owner without a closure")]
pub fn document(
    domain: Owners<'_>,
    project: u32,
    party: u64,
    filter: forge::FindingsFilter,
    roster: Option<&Roster>,
) -> forge::Findings {
    let mut rows = List::with_capacity(128);
    let mut cut = false;
    let mut reds_owed = 0_u32;
    for (_, row) in domain.forge.findings(project).rev() {
        let held = holder(domain, project, row.area.as_deref(), roster);
        let keep = match filter {
            forge::FindingsFilter::Triage { state, mine: only_mine } => {
                triage_kept(row, state, only_mine, held, party, roster)
            }
            forge::FindingsFilter::Goal(_) | forge::FindingsFilter::Milestone(_) | forge::FindingsFilter::Piece(_) => {
                row.blamed_on(filter)
            }
        };
        if !keep {
            continue;
        }
        if let forge::FindingsFilter::Piece(_) = filter
            && row.uncleared_red()
        {
            reds_owed = reds_owed.saturating_add(1);
        }
        if rows.room() == 0 {
            cut = true;
            continue;
        }
        rows.push(domain.forge.finding_row(row, held)).expect("findings row room");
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
        reds_owed,
        areas_from: match areas.source {
            Some(source) => Some(source.revision),
            None => None,
        },
        roles_from: roles_from(domain.forge, project),
    }
}

fn roles_from(domain: &forge::Domain, project: u32) -> Option<Box<forge::findings::HeldRoles>> {
    let forge::InForce::Revision(row) = domain.temper_in_force(project) else { return None };
    if row.roles.is_empty() {
        return None;
    }
    let commit = row.commit?;
    let mut roles = List::with_capacity(u32::try_from(row.roles.len()).expect("bounded role count"));
    for role in &row.roles {
        let path = skein_lib::bytes::concat(&[temper_protocol_temper_dir::ROLES, b"/", &role.name, b".toml"]);
        let mut charter = None;
        for file in &row.files {
            if file.path == path {
                if let Ok(parsed) = temper_protocol_temper_dir::read_role_file(&role.name, &file.bytes) {
                    charter = Some(parsed.charter);
                }
                break;
            }
        }
        let (charter, address) = if let Some(charter) = charter {
            let address = charter_link(domain, row.home, commit, &charter);
            (charter, address)
        } else {
            (role.name.clone(), None)
        };
        roles
            .push(forge::findings::RoleFrom { name: role.name.clone(), task: role.task, charter, address })
            .expect("one source per kept role");
    }
    Some(Box::new(forge::findings::HeldRoles {
        revision: forge::AreaRevision { number: row.number, commit },
        roles: roles.into_boxed(),
    }))
}

fn charter_link(
    domain: &forge::Domain,
    repository: skein_forge::api::Repository,
    commit: skein_forge::api::Commit,
    charter: &[u8],
) -> Option<Box<[u8]>> {
    let home = domain.repository(repository)?;
    let configured = domain.configured(repository.forge)?;
    if configured.mode == forge::Mode::Fake {
        return None;
    }
    forge::charter_address(
        configured.kind,
        &configured.git,
        configured.web.as_deref(),
        (&home.owner, &home.name),
        commit,
        charter,
    )
}

fn triage_kept(
    row: &forge::Finding,
    state: Option<forge::FindingState>,
    only_mine: bool,
    held: Holder,
    party: u64,
    roster: Option<&Roster>,
) -> bool {
    if only_mine {
        if let Some(ask) = row.pending_ask() {
            return ask.asked == Some(party)
                || ((ask.asked.is_none() || ask.raised) && role(roster, party) == Some(people::Role::Owner));
        }
        if row.needs_no_triage() {
            return false;
        }
    }
    if only_mine
        && let Some(holding) = &row.holding
        && holding.holder.is_some()
    {
        return holding.raised && role(roster, party) == Some(people::Role::Owner);
    }
    let state_kept = match state {
        Some(state) => state == row.state,
        None => true,
    };
    state_kept && (!only_mine || mine(roster, party, held))
}

#[must_use]
pub fn read(domain: Owners<'_>, project: u32, number: u32, roster: Option<&Roster>) -> Option<forge::FindingAnswer> {
    let row = domain.forge.finding(project, number)?;
    let held = holder(domain, project, row.area.as_deref(), roster);
    Some(answer(domain.forge, row, held, Box::new([])))
}

#[must_use]
pub fn answer(forge: &forge::Domain, row: &forge::Finding, held: Holder, outlook: Box<[u8]>) -> forge::FindingAnswer {
    forge::FindingAnswer {
        row: forge.finding_row(row, held),
        body: row.body.clone(),
        filer: row.filer,
        blame: row.blame.clone(),
        outlook,
        rate: row.rate,
        trials: row.trials.clone(),
    }
}

use jig_domain_contract::procedures;
use jig_domain_contract::requests::NamedTask;
use skein_lib::{Decimal, Queue, ReplyTo, Token, Wall};

#[must_use]
pub fn named_for(domain: Owners<'_>, project: u32, act: &forge::Triage) -> Box<[u64]> {
    match act {
        forge::Triage::Route(goal) => Box::new([*goal]),
        forge::Triage::Repair(_) => {
            let charter = match domain.forge.project_triager(project) {
                Some(AreaOwner::Task(task)) => return Box::new([*task]),
                Some(AreaOwner::Charter(charter)) => Some(*charter),
                Some(AreaOwner::CharterNamed(name)) => domain.work.charter_named(name),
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
        forge::Triage::Backlog
        | forge::Triage::Drop(_)
        | forge::Triage::Blame(_)
        | forge::Triage::Escalate(_)
        | forge::Triage::Proof(_) => Box::new([]),
    }
}

/// A route, whether requested or chosen by the landing tier, names a live tracked goal in the project.
#[must_use]
pub fn can_route(project: u32, context: Option<&tasks::RunContext>) -> bool {
    if let Some(row) = context { live(row, project) && row.label == 2 && row.tracked.is_some() } else { false }
}

pub fn prepare_triage(
    domain: Owners<'_>,
    by: Filer,
    call: forge::TriageFinding,
    roster: Option<&Roster>,
    named: &[NamedTask],
) -> Result<forge::FindingWrite, FindingRefusal> {
    permitted(domain, call.project, call.number, by, roster)?;
    let row = domain.forge.finding(call.project, call.number).expect("admitted finding");
    forge::findings::check_triage_proof(row, &call.act)?;
    if holds(domain, call.project, call.number, by, roster)? {
        domain.forge.check_open_escalation(row)?;
    }
    match &call.act {
        forge::Triage::Route(goal) => {
            if !can_route(call.project, named_task(named, *goal)) {
                return Err(FindingRefusal::NoGoal);
            }
        }
        forge::Triage::Backlog
        | forge::Triage::Drop(_)
        | forge::Triage::Repair(_)
        | forge::Triage::Blame(_)
        | forge::Triage::Escalate(_)
        | forge::Triage::Proof(_) => {}
    }
    domain.forge.prepare_triage_finding(by, call)
}

fn settings_stands(domain: Owners<'_>, facts: &Facts, project: u32, owner: &AreaOwner) -> Option<Holder> {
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
    stands(domain, project, &AreaOwner::Charter(charter), None)
}

#[must_use]
pub fn settings_holder(domain: Owners<'_>, facts: &Facts, project: u32, area: Option<&[u8]>) -> Holder {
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
#[must_use]
pub fn settings_holders(
    domain: Owners<'_>,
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

#[must_use]
pub fn owners_moved(
    forge: &mut forge::Domain,
    limits: &forge::Limits,
    moves: &[(u32, u32, Holder)],
    out: &mut Queue<forge::Request>,
) -> Map<(u32, u64), List<u32>> {
    let mut groups = Map::<(u32, u64), List<u32>>::uncapped();
    for &(project, number, new) in moves {
        forge.leave_escalation(limits, project, number, out);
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
    groups
}

#[must_use]
pub fn fail_repair(forge: &forge::Domain, project: u32, task: u64, until: Wall) -> Option<procedures::Up> {
    let context = forge.holding_context(task)?;
    let hours = until.as_nanos().saturating_sub(context.created_at.as_nanos()).div_euclid(3_600_000_000_000);
    let mut words = List::uncapped();
    for part in [b"past its repair deadline of ".as_slice(), Decimal::of(hours).as_bytes(), b" hours"] {
        for &byte in part {
            words.push(byte).expect("bounded deadline reason");
        }
    }
    Some(procedures::Up::Control {
        reply: ReplyTo::new(Token::new(task)),
        by: tasks::Party::Deployment { project },
        control: procedures::Control::Fail(procedures::Fail { task, reason: words.into_boxed() }),
    })
}

#[must_use]
pub fn question(project: u32, numbers: &[u32], act: &forge::EscalateAct) -> Box<[u8]> {
    let mut text = List::uncapped();
    append(&mut text, &act.question);
    append(&mut text, b"\n\n");
    if !act.context.is_empty() {
        append(&mut text, &act.context);
        append(&mut text, b"\n\n");
    }
    for (at, choice) in act.choices.iter().enumerate() {
        append(&mut text, b"Choice: ");
        append(&mut text, choice);
        if at == 0 {
            append(&mut text, b" (recommended)");
        }
        append(&mut text, b"\n");
    }
    append(&mut text, b"Findings:");
    let project = Decimal::of(u64::from(project));
    for &number in numbers {
        append(&mut text, b" ");
        append(&mut text, project.as_bytes());
        append(&mut text, b"/");
        append(&mut text, Decimal::of(u64::from(number)).as_bytes());
    }
    append(&mut text, b"\nGroup: ");
    append(&mut text, &act.noun);
    if !act.phrase.is_empty() {
        append(&mut text, " · ".as_bytes());
        append(&mut text, &act.phrase);
    }
    text.into_boxed()
}

#[must_use]
pub fn culprit(domain: &forge::Domain, project: u32, numbers: &[u32]) -> Option<u64> {
    let mut person = None;
    for &number in numbers {
        let blame = domain.finding(project, number)?.blame.as_ref()?;
        let mut found = None;
        for landing in &blame.landings {
            for goal in &landing.goals {
                if let Some(named) = goal.person {
                    if person.is_some() && person != Some(named) {
                        return None;
                    }
                    found = Some(named);
                    person = found;
                }
            }
        }
        found?;
    }
    person
}

#[must_use]
pub fn party_refused(why: people::Refusal) -> FindingRefusal {
    use jig_domain_core_vocabulary::people::{LimitKind, Refusal};
    let why: &[u8] = match why {
        Refusal::Judged { why, .. } | Refusal::Recipe { words: why } => return FindingRefusal::Words(why),
        Refusal::Unknown => b"unknown",
        Refusal::Role { .. } => b"role",
        Refusal::Authority { .. } => b"outside authority",
        Refusal::NoEscalationHolder => b"no escalation holder",
        Refusal::NotOffered => b"not offered",
        Refusal::NotWellFormed { .. } => b"not well formed",
        Refusal::Limit { which: LimitKind::Spec } => b"spec",
        Refusal::Limit { which: LimitKind::Contract } => b"contract",
        Refusal::Limit { .. } => b"limit",
        Refusal::Full { .. } => b"full",
        Refusal::Ended { .. } => b"ended",
        Refusal::Kept { .. } => b"kept",
        Refusal::Forgotten { .. } | Refusal::Stale { .. } | Refusal::Moved { .. } => b"moved",
        Refusal::Taken { .. } => b"taken",
        Refusal::NameTaken => b"name taken",
        Refusal::Circle { .. } => b"dependency circle",
        Refusal::Dependency { .. } => b"dependency",
        Refusal::Llm { .. }
        | Refusal::Provider
        | Refusal::Account { .. }
        | Refusal::AccountMove { .. }
        | Refusal::LoginUnderWay
        | Refusal::ProgramNameReserved
        | Refusal::NoTerminal
        | Refusal::NotLending
        | Refusal::SignInRedirect { .. }
        | Refusal::Unlinked { .. }
        | Refusal::NotRequester { .. }
        | Refusal::NotWaiting
        | Refusal::NoFurther
        | Refusal::QuestionAnswered { .. }
        | Refusal::Concluded { .. }
        | Refusal::KeyConflict
        | Refusal::LiveTasks { .. }
        | Refusal::NotAPerson { .. } => unreachable!("making a person task in a project"),
    };
    FindingRefusal::Words(skein_lib::bytes::concat(&[b"Refused: ", why]))
}

fn named_task(tasks: &[NamedTask], task: u64) -> Option<&tasks::RunContext> {
    for fact in tasks {
        if fact.task == task {
            return fact.context.as_deref();
        }
    }
    None
}

fn append(text: &mut List<u8>, words: &[u8]) {
    forge::routing::append(text, words);
}
