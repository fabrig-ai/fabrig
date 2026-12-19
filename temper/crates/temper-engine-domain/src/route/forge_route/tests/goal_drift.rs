//! A goal branch moved outside temper's writes holds its goal, the account naming the branch, the repository and
//! the move.
use super::super::{self as route, Work, commit_text, forge, tasks};
use super::{adopted, restore_forge};
use jig_domain_contract::{Up, resources};
use skein_forge::api::Commit;

const AT: u64 = 13_300_000_000;
const EXPECTED: Commit = [0xab; 32];
const MERGE_ENTRY: u64 = 23;

#[test]
fn a_goal_branchs_drift_account_names_the_branch_the_repository_and_the_move() {
    // (what the keep found, the words naming the move)
    for (found, moved) in [
        (Some([0xcd; 32]), skein_lib::bytes::concat(&[b"found ", &commit_text(&[0xcd; 32])])),
        (None, b"found deletion".as_slice().into()),
    ] {
        let (mut domain, env, task) = crate::tests::live_task(Some(1), tasks::Executor::Agent { charter: 1 });
        let repository = adopted(1);
        let resource = forge::Name {
            forge: repository.provider.forge,
            repository: repository.provider.repository,
            what: forge::What::Branch(Box::new([
                b"temper".as_slice().into(),
                b"7".as_slice().into(),
                b"g7".as_slice().into(),
            ])),
        };
        domain.forge.restore_begin(env.wall);
        restore_forge(&mut domain, &env, forge::Stored::Repository(repository.clone()));
        restore_forge(
            &mut domain,
            &env,
            forge::Stored::Hold(forge::Hold {
                name: resource.clone(),
                task,
                writer: None,
                design_writers: Box::new([]),
                beside: None,
                dot_goal: forge::DotGoal::Goal,
                drift: Some(forge::Drift {
                    at: skein_lib::Wall::from_nanos(AT),
                    change: forge::DriftChange::Branch { expected: EXPECTED, observed: found },
                }),
                caught_up: None,
                start_head: None,
            }),
        );
        restore_forge(
            &mut domain,
            &env,
            forge::Stored::Writes(forge::writes::Writes {
                name: resource.clone(),
                head: Some(EXPECTED),
                next: 2,
                entries: Box::new([forge::writes::Written {
                    order: 1,
                    operation: forge::writes::Operation::MergedInto {
                        pull: 1,
                        before: Some([0x44; 32]),
                        after: Some(EXPECTED),
                    },
                    sender: forge::writes::Sender::Entry { task: 51, entry: MERGE_ENTRY },
                    state: forge::writes::WriteState::Confirmed,
                    copy: None,
                    delivery: None,
                }]),
            }),
        );
        let mut out = skein_lib::Queue::uncapped();
        out.push(forge::Request::Drift { task, resource: resource.clone() });
        let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
        route::outputs(&mut domain, &env, &mut decision, &mut out);
        let Some(Work::Connector(connector, up @ Up::Resources(resources::Up::Hold { source: Some(_), .. }))) =
            domain.work.pop()
        else {
            panic!("the drift holds its goal");
        };
        super::connector_event(&mut domain, &env, connector, up);
        let tasks::Phase::Held { why, source: Some(source), .. } =
            &jig_domain_core::test_access::core(&domain.engine).tasks.task(task).unwrap().phase
        else {
            panic!("the goal retains its drift account");
        };
        assert_eq!(*why, tasks::Hold::Drift);
        let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("forge account") };
        let named = skein_lib::bytes::concat(&[&repository.owner, b"/", &repository.name]);
        for part in [
            b"Resource drift".as_slice().into(),
            b"branch temper/7/g7".as_slice().into(),
            named,
            skein_lib::bytes::concat(&[b"at ", skein_lib::Decimal::of(AT).as_bytes(), b" ns since Unix epoch"]),
            skein_lib::bytes::concat(&[b"expected ", &commit_text(&EXPECTED)]),
            moved.clone(),
            b"temper's last write on it: merge into branch".as_slice().into(),
        ] {
            assert!(skein_lib::bytes::find(words, &part).is_some(), "{part:?} in {words:?}");
        }
    }
}
