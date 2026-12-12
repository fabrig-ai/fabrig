//! Run names are set metadata, not charter words (jig/docs/design/domain/engine/project-charters.md, 2 and 6).
use super::*;

const FIRST: &[u8] = b"designer";
const LATER: &[u8] = b"coordinator";

fn with_runs(revision: u64, first: &[u8], later: &[u8]) -> ProjectCharters {
    let mut set = set(revision);
    set.charters[0].runs = Some(RunNames { first: first.into(), later: later.into() });
    set
}

#[test]
fn malformed_run_names_refuse_the_whole_project_set() {
    let (mut core, limits) = core();
    let current = set(1);
    assert!(saved(&send(&mut core, &limits, current.clone()), &current));
    for (first, later) in [(b"Designer".as_slice(), LATER), (FIRST, b"job".as_slice())] {
        let mut out = send(&mut core, &limits, with_runs(2, first, later));
        let Some(Output::Port(Request::Now(Peer::Application(application::Out::ChartersRefused {
            project,
            revision,
            fault,
        })))) = out.pop()
        else {
            panic!("expected malformed run names refusal: {out:?}");
        };
        assert_eq!((project, revision, fault), (PROJECT, 2, ProjectChartersFault::RunNames { charter: NAME.into() }));
        assert!(out.is_empty(), "the refusal writes nothing");
        assert_eq!(core.project_charters(PROJECT), 1);
        assert_eq!(core.project_charter_set(PROJECT, 1), Some(&current));
    }
}

#[test]
fn project_set_run_names_are_kept_and_restored_outside_the_run_words_bound() {
    let (mut core, mut limits) = core();
    let mut restarted = new_core(config(41), &limits).expect("configured core");
    let mut named = with_runs(1, FIRST, LATER);
    let charter = &mut named.charters[0];
    charter.parts = Box::new([]);
    limits.run_bytes = u32::try_from(charter.instructions.len()).unwrap();
    let out = send(&mut core, &limits, named.clone());
    let _begun = restarted.start_begin(false, Wall::EPOCH);
    for request in &out {
        if let Output::Port(Request::Write(Write::Save(Record::Core(
            record @ CoreRecord::Settings(crate::settings::Record::ProjectCharters(_)),
        )))) = request
        {
            assert_eq!(restarted.restore_core(record.clone(), &limits), Restored::Live);
        }
    }
    assert_eq!(restarted.project_charter_set(PROJECT, 1), Some(&named));
}
