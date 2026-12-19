use super::{CONNECTOR, forge, restore, two_forges};
use crate::landing::forming;
use jig_domain_contract::procedures::{self, RepairSeed};
use jig_domain_core_vocabulary::tasks;
use skein_lib::List;
use temper_engine_step_kit::{change_row::change_row, project_charters::owned_repository, task_rows};

const LANDING: u64 = 2;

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
    let branches: Vec<_> = seeded.row.landing.members.iter().map(|member| member.branch.clone()).collect();
    let expected: [&[u8]; 3] = [b"temper/2/l2", b"temper/2/l2-2", b"temper/2/l2-3"];
    assert_eq!(branches.iter().map(AsRef::as_ref).collect::<Vec<_>>(), expected, "each member has its own prefix");
    assert_eq!(seeded.row.landing.members.iter().map(|member| member.change).collect::<Vec<_>>(), [7, 8, 9]);
    assert_eq!(seeded.names.len(), 3, "one branch name for each member");
    let Ok(procedures::Up::Repair(made)) = &seeded.make else { panic!("a made landing: {:?}", seeded.make) };
    assert_eq!(made.holdings.len(), 3, "each sealed branch is held from making");
    for (holding, branch) in made.holdings.iter().zip(&expected) {
        let tasks::Holding::Write { resource, .. } = holding else { panic!("a write holding: {holding:?}") };
        assert_eq!(resource.path.last().map(AsRef::as_ref), Some(*branch));
    }
}
