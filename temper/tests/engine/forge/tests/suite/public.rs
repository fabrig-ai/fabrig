//! Visitor stories against the independent forge.
use temper_client_protocol_wire::public_v1 as w;
use temper_engine_domain_forge as top;
use temper_engine_domain_forge_landing as policy;
use temper_engine_forge_world::{
    changes,
    public::{self, BRANCH, CHANGE, SEED},
};
#[test]
fn a_public_change_read_at_each_step_until_landed() {
    let mut world = public::world(1000);
    let mut row = changes::change_row();
    row.task = CHANGE;
    row.change.task = CHANGE;
    row.branch = Box::from(BRANCH);
    public::mark(&mut row);
    world.event(top::Event::Change { row });
    assert_eq!(&public::change(&world).step, &w::PublicStep::Producing, "seed {SEED}");
    public::ready(&mut world, CHANGE, BRANCH);
    assert_eq!(&public::change(&world).step, &w::PublicStep::Ready, "seed {SEED}");
    public::install_landing(&mut world);
    let mut finished = false;
    // The same bound as landings::drive_landing; each iteration reads both public kinds.
    for position in 0..80 {
        let decision = public::step(&mut world, position, false);
        let _change = public::change(&world);
        let _answer = public::answer(&world, w::PUBLIC_LANDING, Some(CHANGE), &public::handed());
        let _answer = public::answer(&world, w::PUBLIC_LANDINGS, None, &public::handed());
        if decision == policy::Decision::Finish {
            finished = true;
            break;
        }
    }
    assert!(finished, "seed {SEED}: landing did not finish");
    assert_eq!(&public::change(&world).step, &w::PublicStep::Landed, "seed {SEED}");
}
