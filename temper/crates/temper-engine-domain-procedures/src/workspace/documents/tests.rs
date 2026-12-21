use super::*;
use jig_domain_contract::{effects, ops, parts::Preparation};
use skein_lib::{List, Queue, Time, Wall};
use temper_engine_domain_translate::branch_what;
use temper_engine_step_kit::{project_charters::owned_repository, start::limits};

const GOAL: u64 = 7;

fn forge_with_hold(dot_goal: forge::DotGoal) -> (forge::Domain, Env<Limits>, forge::Name) {
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits() };
    let config = forge::Config { push: None, namespace: b"root".as_slice().into(), writers: Box::new([]) };
    let row = forge::Configured {
        admin_connect: false,
        bot: Box::new([]),
        owned: None,
        git: Box::new([]),
        web: None,
        read_only: false,
        number: 1,
        kind: forge::Kind::Forgejo,
        mode: forge::Mode::Owned,
        asked: true,
    };
    let mut configured = List::with_capacity(1);
    configured.push(row).expect("a bounded forge");
    let configured = configured.into_boxed();
    let mut forge = forge::Domain::new(
        &env.limits.forge,
        7,
        config,
        &[forge::GitIdentity { forge: 1, credential: 1 }],
        &configured,
        false,
    )
    .expect("bounded forge fixture");
    forge.restore_begin(env.wall);
    let name = forge::Name {
        forge: 1,
        repository: 1,
        what: branch_what(b"temper/7/g7", env.limits.forge.name_bytes).expect("a goal branch"),
    };
    let hold = forge::Hold {
        name: name.clone(),
        task: GOAL,
        writer: None,
        design_writers: Box::new([]),
        beside: None,
        dot_goal,
        drift: None,
        caught_up: None,
        start_head: None,
    };
    for record in [forge::Stored::Repository(owned_repository(1)), forge::Stored::Hold(hold)] {
        forge::step(&mut forge, &env.with(env.limits.forge), forge::Event::Restore { record }, &mut Queue::uncapped());
    }
    let restored = forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic };
    forge::step(&mut forge, &env.with(env.limits.forge), restored, &mut Queue::uncapped());
    (forge, env, name)
}

fn designer() -> Preparation {
    Preparation {
        task: GOAL,
        project: 5,
        requester: ops::Party::Person(1),
        root: GOAL,
        attempt: 1,
        executor: tasks::Executor::Agent { charter: 1 },
        workspace_policy: None,
        write_verdict: effects::Answer::Allow,
        spec: ops::Spec { job: None, words: Box::new([]), parameters: Box::new([]), inputs: Box::new([]), asks: false },
        saved: Box::new([]),
        documents: Box::new([]),
        core: Box::new([]),
        slots: 0,
        budget: 0,
    }
}

#[test]
fn an_offered_documents_checkout_reads_the_source_until_its_first_save() {
    const SOURCE: u64 = 4;
    const SOURCE_REF: &[u8] = b"refs/temper/temper/7/d4";
    const OWN_REF: &[u8] = b"refs/temper/temper/7/d7";
    const OFFERED: [u8; 32] = [1; 32];
    const SAVED: [u8; 32] = [2; 32];

    let (mut forge, env, name) = forge_with_hold(forge::DotGoal::Documents);
    for (source, head, read, destination) in
        [(Some(SOURCE), OFFERED, SOURCE_REF, Some(OWN_REF)), (None, SAVED, OWN_REF, None)]
    {
        let record = forge::Stored::Documents(forge::Documents {
            work: GOAL,
            repository: Repository { forge: name.forge, repository: name.repository },
            reference: OWN_REF.into(),
            head: Some(head),
            source,
            saved: None,
            ending: None,
            unsaved_holding: None,
        });
        forge::step(&mut forge, &env.with(env.limits.forge), forge::Event::Restore { record }, &mut Queue::uncapped());
        let item = workspace(&forge, &env, &designer(), GOAL, None, core::slice::from_ref(&name), &[])
            .expect("an offered plan is writable");
        assert_eq!((item.reference.as_ref(), item.destination.as_deref(), item.start), (read, destination, Some(head)));
        assert!(item.writable);
    }
}

/// A goal's hold decides where its plan lives: a hold made before documents named `.goal` gives its designer no
/// documents, and a hold of any other ownership gives it the writable directory `documents`.
#[test]
fn a_goal_holds_plan_selects_whether_its_designer_is_given_documents() {
    for (ownership, documents) in [
        (forge::DotGoal::Goal, false),
        (forge::DotGoal::Project, true),
        (forge::DotGoal::Unrecorded, true),
        (forge::DotGoal::Documents, true),
    ] {
        let (forge, env, name) = forge_with_hold(ownership);
        let item = workspace(&forge, &env, &designer(), GOAL, None, &[name], &[]);
        assert_eq!(item.is_some(), documents, "{ownership:?}");
        if let Some(item) = item {
            assert_eq!((item.name.as_ref(), item.start, item.writable), (b"documents".as_slice(), None, true));
            assert_eq!(item.reference.as_ref(), b"refs/temper/temper/7/d7");
        }
    }
}
