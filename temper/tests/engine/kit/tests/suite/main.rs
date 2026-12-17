//! The kit's deployment: what a test may count on before it begins.
use jig_domain_core::documents::PhaseLine;
use temper_engine_domain_world::starting;
use temper_engine_kit::deploy;

#[test]
fn a_deployment_is_ready() {
    let mut d = deploy();
    assert!(d.world().signed_in.is_some(), "the owner is signed in");
    assert!(d.world().root.project_temper_revision(1).is_some(), "the project's temper revision is read");
    assert!(d.tip(b"main").is_some(), "the home repository has a main");
}

#[test]
fn deployments_are_independent() {
    let mut first = deploy();
    let tip = first.tip(b"main").expect("ready tip");
    {
        let world = first.world();
        skein_fake_forge_domain::advance(
            &mut world.fake,
            &world.fake_env,
            b"org/repo",
            b"main",
            b"docs.md",
            b"words",
            1,
        )
        .expect("the owner advances main");
    }
    assert_ne!(first.tip(b"main"), Some(tip), "the first deployment's main moved");
    let second = deploy();
    assert_eq!(second.tip(b"main"), Some(tip), "the second deployment still has the ready tip");
}

#[test]
fn a_task_reads_as_the_page_shows_it() {
    let mut d = deploy();
    let answer = starting::start(d.world(), 1, starting::call(Some(b"goal")));
    let (task, _, _) = starting::started(answer, b"goal");
    d.run_until_quiet();
    let view = d.task(task);
    assert!(!matches!(view.phase, PhaseLine::Ended), "the task is live: {:?}", view.phase);
    assert_eq!(view.result, None);
    assert_eq!(view.hold, None);
}
