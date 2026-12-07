//! Select and stage a train's formation (temper/docs/design/domain/landing-forming.md, 2 and 3).
use super::{Box, Env, Limits, List, forge, landing, tasks};
use forge::routing::{append, branch_what, tree_branch, write_holding};
use jig_domain_contract::procedures;
use skein_forge::api::Repository;
use temper_engine_domain_boundary::Fact;

/// The landing procedure the root declares and dispatches.
pub const LANDING_CODE: u32 = 3;

#[derive(Debug)]
pub enum Selected {
    Hold { task: u64, words: Box<[u8]> },
    Make { project: u32, task: u64, members: List<landing::Member>, words: List<u8> },
    TableFull { changes: Box<[u64]> },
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
            Some(Selected::Make { project, task, members, words })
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
    pub repair: procedures::Repair,
}

#[must_use]
#[expect(clippy::too_many_arguments, reason = "the seed joins the selected train with its reserved number")]
pub fn seeded(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    task: u64,
    mut members: List<landing::Member>,
    words: List<u8>,
    branch: Box<[u8]>,
    seed: procedures::RepairSeed,
) -> Option<Seeded> {
    let project = seed.project;
    let number = seed.number();
    let provider = forge.change(task).expect("member").repository;
    let repository = forge.repository(provider)?;
    let own_branch = tree_branch(repository, number, b'l', number, None, env.limits.forge.name_bytes)?;
    let mut holdings = List::with_capacity(env.limits.forge.landing_members);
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
    let row = forge::LandingRow {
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
    let repair = procedures::Repair {
        seed,
        executor: tasks::Executor::Procedure { connector, code: LANDING_CODE },
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: words.into_boxed(),
            parameters: Box::new([
                tasks::Parameter::Number { name: 1, value: u64::from(project) },
                tasks::Parameter::Number { name: 2, value: task },
            ]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Report { words: env.limits.tasks.result_bytes },
        holdings: holdings.into_boxed(),
    };
    Some(Seeded { row, names: names.into_boxed(), repair })
}

#[must_use]
pub fn refused(
    forge: &forge::Domain,
    env: &Env<Limits>,
    repository: Repository,
    row: forge::LandingRow,
    why: Option<tasks::Refusal>,
) -> (forge::Event, Option<Fact>) {
    let words = super::refusal_words(why);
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
    let event = forge::Event::TrainRefusal { repository, branch, cause: Some(cause) };
    (event, fact)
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
