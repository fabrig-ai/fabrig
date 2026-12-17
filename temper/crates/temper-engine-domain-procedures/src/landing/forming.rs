//! Select and stage a train's formation (temper/docs/design/domain/landing-forming.md, 2 and 3).
use super::{Box, Env, Limits, List, forge, landing, tasks};
use forge::routing::{append, branch_what, tree_branch, write_holding};
use jig_domain_contract::procedures;
use jig_domain_contract::settings::Budgets;
use skein_forge::api::Repository;
use temper_engine_domain_boundary::Fact;

/// The landing procedure the root declares and dispatches.
pub const LANDING_CODE: u32 = 3;

#[derive(Debug)]
pub enum Selected {
    Hold { task: u64, words: Box<[u8]> },
    Make(Form),
    TableFull { changes: Box<[u64]> },
}

/// The train's choice and target, made once together with its members.
#[derive(Debug)]
pub struct Form {
    pub project: u32,
    pub task: u64,
    pub members: List<landing::Member>,
    pub words: List<u8>,
    pub branch: Box<[u8]>,
    pub mode: Mode,
}

/// The writer relation for a direct turn (domain/forge/change/direct.md, 4).
#[derive(Debug)]
pub enum Mode {
    Pull,
    Goal(u64),
    Hold(forge::Name),
}

fn mode(
    forge: &forge::Domain,
    connector: u16,
    limits: &Limits,
    repository: &forge::Repository,
    branch: &[u8],
) -> Option<Mode> {
    if forge.held_requires(repository, branch, forge::Touched::UNKNOWN).pull_request {
        return Some(Mode::Pull);
    }
    let name = forge::Name {
        forge: repository.provider.forge,
        repository: repository.provider.repository,
        what: branch_what(branch, limits.forge.name_bytes)?,
    };
    match crate::workspace::workspace_holder(forge, connector, limits, &name) {
        Some(owner) if forge.is_goal_branch(&name) => Some(Mode::Goal(owner)),
        Some(_) => None,
        None => Some(Mode::Hold(name)),
    }
}

#[must_use]
pub fn select(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    repository: Repository,
    branch: &[u8],
    trains: &[(Repository, Box<[u8]>)],
) -> Option<Selected> {
    // Selection is empty while the train is occupied. No dependency unit
    // can change that verdict, and admitting an empty selection does nothing.
    if !forge.train_free(repository, branch)
        || !forge.settling_changes(repository, branch, 1).is_empty()
        || forge.probing_train(repository, branch)
    {
        return None;
    }
    if let Some((refusal, _)) = forge.forming_refusal(repository, branch) {
        match refusal.cause {
            // A saturated retry cannot establish that its queue window has passed.
            forge::FormingRefusal::Jig { retry, .. } if env.wall < retry || retry.as_nanos() == u64::MAX => {
                return None;
            }
            forge::FormingRefusal::Jig { .. } | forge::FormingRefusal::Landings => {}
        }
    }
    let mut excluded = List::with_capacity(env.limits.forge.changes);
    let repo = forge.repository(repository)?;
    let project = repo.project;
    for (provider, base) in trains {
        for candidate in forge.waiting_changes(*provider, base) {
            let Some(task) = forge.procedure_context(candidate.task) else { continue };
            let held = match task.phase {
                tasks::Phase::Active(_) | tasks::Phase::Waiting => false,
                tasks::Phase::Held { .. } | tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => true,
            };
            if (held
                || super::kept(forge, env, candidate.task)
                || crate::delegates::change_delegate_live(forge, connector, candidate.task))
                && !excluded.as_slice().contains(&candidate.task)
            {
                excluded.push(candidate.task).expect("bounded changes");
            }
        }
    }
    let graph = super::dependencies(forge, env, project);
    let units = forge.waiting_units(repository, branch, excluded.as_slice(), &graph, env.wall);
    // The outer forming loop checked this train's repository. A dependency unit
    // can also judge other repositories, including a refusal to join them.
    for unit in &units {
        for task in &unit.changes {
            if let Some(row) = forge.change(*task)
                && row.repository != repository
                && !forge.repository_fresh(row.repository)
            {
                return None;
            }
        }
    }
    let selection = forge.select_waiting(repository, branch, &units);
    // A hold is a committed decision too: judge the remaining train again afterwards.
    if let Some(index) = selection.hold.first() {
        let unit = units.get(skein_lib::usize_of(*index)).expect("selected unit");
        let words = forge.unit_words(&unit.changes);
        let first = unit.changes.first().copied().unwrap_or(unit.task);
        return Some(Selected::Hold { task: first, words });
    }
    let mut members = List::with_capacity(env.limits.forge.landing_members);
    let mut changes = List::with_capacity(env.limits.forge.landing_members);
    for (number, index) in selection.take.iter().enumerate() {
        let unit = units.get(skein_lib::usize_of(*index)).expect("selected unit");
        for task in &unit.changes {
            let mut member = forge.forming_member(*task, env.limits.forge.gates)?;
            member.unit = u16::try_from(number).expect("bounded units");
            members.push(member).expect("selected members");
            changes.push(*task).expect("selected members");
        }
    }
    match forge.landing_admits(project, changes.as_slice()) {
        Ok(()) => {
            let task = members.as_slice().first()?.change;
            let change = forge.change(task).expect("waiting change");
            let mut words = List::with_capacity(env.limits.tasks.spec_bytes.saturating_sub(32));
            append(&mut words, b"Land ");
            let room = skein_lib::usize_of(words.capacity().saturating_sub(words.len()));
            let title = temper_engine_domain_forge_issues::text::fit(&change.title, room, "…".as_bytes());
            append(&mut words, &title);
            let mode = mode(forge, connector, &env.limits, repo, branch)?;
            Some(Selected::Make(Form { project, task, members, words, branch: Box::from(branch), mode }))
        }
        Err(forge::LandingRefusal::Landings) => Some(Selected::TableFull { changes: changes.into_boxed() }),
        Err(
            forge::LandingRefusal::Way
            | forge::LandingRefusal::Members
            | forge::LandingRefusal::Repository
            | forge::LandingRefusal::Train,
        ) => None,
    }
}

#[derive(Debug)]
pub struct Seeded {
    pub row: forge::LandingRow,
    pub names: Box<[forge::Name]>,
    pub take: Option<forge::Name>,
    pub make: Result<procedures::Up, tasks::Refusal>,
}

#[must_use]
pub fn seeded(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    form: Form,
    seed: procedures::RepairSeed,
    delegation: Option<&procedures::DelegationContext>,
    budgets: Budgets,
) -> Option<Seeded> {
    let Form { project, task, mut members, words, branch, mode } = form;
    let number = seed.number();
    let provider = forge.change(task).expect("member").repository;
    let repository = forge.repository(provider)?;
    let own_branch = tree_branch(repository, number, b'l', number, None, env.limits.forge.name_bytes)?;
    let mut holdings = List::with_capacity(env.limits.forge.landing_members.saturating_add(1));
    let mut names = List::with_capacity(env.limits.forge.landing_members);
    for (index, member) in members.iter_mut().enumerate() {
        let suffix =
            if index == 0 { None } else { Some(u64::try_from(index).expect("member index").saturating_add(1)) };
        let branch = tree_branch(repository, number, b'l', number, suffix, env.limits.forge.name_bytes)?;
        let what = branch_what(&branch, env.limits.forge.name_bytes)?;
        member.branch = branch;
        let name = forge::Name { forge: provider.forge, repository: provider.repository, what };
        let holding = write_holding(connector, &name, &env.limits.tasks)?;
        holdings.push(holding).expect("one holding per member");
        names.push(name).expect("one branch per member");
    }
    let mut take = None;
    let (direct, owner) = match mode {
        Mode::Pull => (false, None),
        Mode::Goal(owner) => (true, Some(owner)),
        Mode::Hold(name) => {
            holdings.push(write_holding(connector, &name, &env.limits.tasks)?).expect("train's hold");
            take = Some(name);
            (true, None)
        }
    };
    let row = forge::LandingRow {
        direct,
        push: None,
        formed: None,
        read_hold: None,
        gate_hold: None,
        last_event: None,
        turn_since: None,
        step_since: None,
        waiting: None,
        follows: None,
        flake_reruns: Box::new([]),
        room: None,
        job: None,
        landing: landing::Landing {
            last_left: None,
            searched: None,
            round: landing::Round::new(own_branch.clone()),

            task: number,
            project,
            phase: landing::Phase::Waiting,
            preparation: 0,
            stale_proofs: 0,
            last_prepare: None,
            branch,
            members: members.into_boxed(),
        },
        previous_asks: Box::new([]),
        entries: Box::new([]),
    };
    let spec = tasks::Spec {
        job: None,
        asks: false,
        words: words.into_boxed(),
        parameters: Box::new([
            tasks::Parameter::Number { name: 1, value: u64::from(project) },
            tasks::Parameter::Number { name: 2, value: task },
        ]),
        inputs: Box::new([]),
    };
    let contract = tasks::Contract::Report { words: env.limits.tasks.result_bytes };
    let holdings = holdings.into_boxed();
    let make = if let Some(owner) = owner {
        if let Some(context) = delegation {
            goal_delegate(seed, context, connector, owner, spec, contract, holdings, budgets)
        } else {
            Err(tasks::Refusal::Unknown)
        }
    } else {
        Ok(procedures::Up::Repair(Box::new(procedures::Repair {
            seed,
            executor: tasks::Executor::Procedure { connector, code: LANDING_CODE },
            spec,
            contract,
            holdings,
        })))
    };
    Some(Seeded { row, names: names.into_boxed(), take, make })
}

#[expect(clippy::too_many_arguments, reason = "the seed binds the goal's delegate, holdings and current enforcement")]
fn goal_delegate(
    seed: procedures::RepairSeed,
    context: &procedures::DelegationContext,
    connector: u16,
    owner: u64,
    spec: tasks::Spec,
    contract: tasks::Contract,
    holdings: Box<[tasks::Holding]>,
    budgets: Budgets,
) -> Result<procedures::Up, tasks::Refusal> {
    let mut policy = seed.authority.clone();
    let mut make = seed.delegate(owner, context, connector, LANDING_CODE, spec, contract, budgets)?;
    let procedures::Up::MakeApplicationDelegate { batch, .. } = &mut make else { unreachable!("seeded delegate") };
    let task = batch.first_mut().expect("one seeded landing");
    task.holdings = holdings;
    // The branch is inherited from the goal, but the project's landing policy
    // supplies the procedure's permissions. Keep the seed's child accounting.
    policy.budget = task.authority.budget;
    policy.delegation.depth = policy.delegation.depth.min(task.authority.delegation.depth);
    task.authority = policy;
    Ok(make)
}

#[must_use]
pub fn refused(
    forge: &forge::Domain,
    env: &Env<Limits>,
    repository: Repository,
    row: forge::LandingRow,
    why: Option<tasks::Refusal>,
) -> (forge::Event, Option<forge::Event>, Option<Fact>) {
    let words = super::refusal_words(why);
    let held = held_below_goal(forge, env, &row, why);
    let number = row.landing.task;
    let branch = row.landing.branch;
    let log = match forge.forming_refusal(repository, &branch) {
        Some((previous, _)) => match &previous.cause {
            forge::FormingRefusal::Jig { why, .. } => why.as_ref() != words,
            forge::FormingRefusal::Landings => true,
        },
        None => true,
    };
    let retry =
        skein_lib::Wall::from_nanos(env.wall.as_nanos().saturating_add(env.limits.forge.queue_window.as_nanos()));
    let cause = forge::FormingRefusal::Jig { number, why: Box::from(words), retry };
    let fact = if log {
        let mut changes = List::with_capacity(env.limits.forge.landing_members);
        for member in &row.landing.members {
            changes.push(member.change).expect("bounded landing members");
        }
        Some(Fact::LandingRefused {
            task: number,
            repository,
            branch: branch.clone(),
            why: Box::from(words),
            changes: changes.into_boxed(),
        })
    } else {
        None
    };
    let mut members_hold = None;
    if held {
        let mut changes = List::with_capacity(env.limits.forge.landing_members);
        for member in &row.landing.members {
            changes.push(member.change).expect("bounded landing members");
        }
        let make = skein_lib::Decimal::of(number);
        let words = skein_lib::bytes::concat(&[
            b"landing ",
            make.as_bytes(),
            b" into ",
            &branch,
            b" not formed: its goal refused its make: ",
            words,
        ]);
        members_hold = Some(forge::Event::HoldRefusedMembers { changes: changes.into_boxed(), words });
    }
    let event = forge::Event::TrainRefusal { repository, branch, cause: Some(cause) };
    (event, members_hold, fact)
}

/// A direct landing made below its goal that jig refused for what only the goal's widening
/// frees: its funding, task room or depth (landing-forming.md, 3, *Refused below its goal*).
fn held_below_goal(
    forge: &forge::Domain,
    env: &Env<Limits>,
    row: &forge::LandingRow,
    why: Option<tasks::Refusal>,
) -> bool {
    let (true, Some(tasks::Refusal::Funding | tasks::Refusal::Tree | tasks::Refusal::Depth)) = (row.direct, why) else {
        return false;
    };
    let Some(first) = row.landing.members.first() else { return false };
    let Some(what) = branch_what(&row.landing.branch, env.limits.forge.name_bytes) else { return false };
    let name = forge::Name { forge: first.repository.forge, repository: first.repository.repository, what };
    forge.is_goal_branch(&name)
}

#[must_use]
pub fn table_full(
    forge: &forge::Domain,
    env: &Env<Limits>,
    repository: Repository,
    branch: &[u8],
    changes: Box<[u64]>,
) -> Option<(forge::Event, Fact)> {
    if let Some((refusal, _)) = forge.forming_refusal(repository, branch)
        && refusal.cause == forge::FormingRefusal::Landings
    {
        return None;
    }
    let holders = forge.landing_room_holders();
    let event = forge::Event::TrainRefusal {
        repository,
        branch: Box::from(branch),
        cause: Some(forge::FormingRefusal::Landings),
    };
    let fact = Fact::LandingTableRefused {
        repository,
        branch: Box::from(branch),
        limit: env.limits.forge.landings,
        holders,
        changes,
    };
    Some((event, fact))
}
