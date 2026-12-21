use super::{CONNECTOR, forge, restore, two_forges};
use crate::landing::forming;
use jig_domain_contract::procedures::{self, RepairSeed};
use jig_domain_core_vocabulary::tasks;
use skein_lib::List;
use temper_engine_step_kit::{change_row::change_row, project_charters::owned_repository, task_rows};

const LANDING: u64 = 2;

#[test]
fn a_landing_names_the_selected_change_within_its_title_bound() {
    use temper_engine_domain_forge_change::{State, Way};
    use temper_engine_domain_forge_landing::Project;

    let (mut forge, mut env) = two_forges();
    let repo = owned_repository(1);
    let after = forge.after_landing(repo.project).expect("landing defaults");
    assert!(forge.project_landing(repo.project, Way::Turn, Box::new([]), Project::DEFAULT, after));
    let mut row = change_row(Some(7));
    row.repository = repo.provider;
    row.title = b"Small fix. Keep the full detail.".as_slice().into();
    row.change.way = Way::Turn;
    row.change.last_head = Some(super::SHA1);
    row.change.ready_since = Some(env.wall);
    row.change.state = State::Ready { head: super::SHA1, ready_since: env.wall };
    restore(&mut forge, &env, forge::Stored::Change(Box::new(row)));
    let trains = [(repo.provider, repo.landing)];
    for (spec_bytes, expected) in
        [(96, b"Land Small fix. Keep the full detail.".as_slice()), (64, "Land Small fix. Keep the full…".as_bytes())]
    {
        env.limits.tasks.spec_bytes = spec_bytes;
        let Some(forming::Selected::Make(form)) =
            forming::select(&forge, CONNECTOR, &env, repo.provider, b"main", &trains)
        else {
            panic!("a free train selects the ready change")
        };
        assert_eq!(form.words.as_slice(), expected, "spec byte bound {spec_bytes}");
    }
}

#[test]
fn a_landing_of_three_names_a_branch_and_holds_a_write_for_each_member() {
    let (mut forge, mut env) = two_forges();
    env.limits.forge.landing_members = 3;
    let mut members = List::with_capacity(3);
    for change in [7, 8, 9] {
        let mut row = change_row(Some(change));
        row.task = change;
        row.change.task = change;
        row.repository = owned_repository(1).provider;
        restore(&mut forge, &env, forge::Stored::Change(Box::new(row)));
        members.push(forge.forming_member(change, env.limits.forge.gates).expect("adopted member")).expect("room");
    }
    let jig = task_rows::live_procedure(&env, LANDING, CONNECTOR, forming::LANDING_CODE);
    let task = jig.task(LANDING).expect("landing task");
    let seed = RepairSeed {
        number: task.number,
        project: task.project,
        funder: task.funder,
        opens: (None, None),
        authority: task.authority.clone(),
        budget: task.numbers.budget,
    };
    let form = forming::Form {
        task: 7,
        project: seed.project,
        members,
        words: List::from_boxed(b"Land Changes".as_slice().into()),
        branch: b"main".as_slice().into(),
        mode: forming::Mode::Pull,
    };
    let seeded = forming::seeded(&forge, CONNECTOR, &env, form, seed, None, jig_domain_contract::settings::Budgets::On)
        .expect("a seeded landing row");
    let expected: [(u64, &[u8]); 3] = [(7, b"temper/2/l2"), (8, b"temper/2/l2-2"), (9, b"temper/2/l2-3")];
    assert_eq!(seeded.row.landing.members.len(), expected.len());
    for (member, (change, branch)) in seeded.row.landing.members.iter().zip(expected) {
        assert_eq!((member.change, member.branch.as_ref()), (change, branch), "each member has its own prefix");
    }
    assert_eq!(seeded.names.len(), expected.len(), "one branch name for each member");
    let Ok(procedures::Up::Repair(made)) = &seeded.make else { panic!("a made landing: {:?}", seeded.make) };
    assert_eq!(made.holdings.len(), expected.len(), "each sealed branch is held from making");
    for (holding, (_, branch)) in made.holdings.iter().zip(expected) {
        let tasks::Holding::Write { resource, .. } = holding else { panic!("a write holding: {holding:?}") };
        assert_eq!(resource.path.last().expect("the held branch").as_ref(), branch);
    }
}
