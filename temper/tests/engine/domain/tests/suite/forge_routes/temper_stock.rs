//! A kept method that cannot be read at a start (temper/docs/design/domain/forge/temper-dir-stock.md, 8).
use super::approval_identity::settle;
use super::light_rules::{
    approve_way_review, change_row, pushed_path_change_after_adoption, pushed_path_change_with_key,
};
use super::temper_dir::{METHOD, before_adoption_sized, restore_adoption, sign_off_wait};
use super::*;
use temper_engine_domain_forge_change::{Delegate, State};
use temper_engine_domain_world::starting::{call, refused, start, ways};

const CHARTER: &[u8] = METHOD[2].0;
const HOST_ALLOWANCE: u64 = 2_048;
const PROJECT_WORDS: usize = 2_500;

#[test]
fn a_start_with_less_charter_room_uses_stock_until_an_owner_signs_the_fix() {
    let owner = forge_top::user_key(1, 7);
    let mut world = before_adoption_sized(
        &owner,
        forge_top::Mode::Connected,
        None,
        &[],
        StoryLimits { person_executor: true, party_requests: Some(12), ..StoryLimits::default() },
    )
    .with_sign_in_lifetime(Duration::from_secs(3_600))
    .with_landing_deployment(Box::new([engine::LandingRule {
        sets: Box::new([]),
        connector: 0,
        kind: 4,
        enforce: true,
        pattern: authority::Pattern {
            segments: Box::new([b"forge".as_slice().into()]),
            last: authority::Last::Open(Box::new([])),
        },
        ci: false,
        up_to_date: false,
        gates: Box::new([engine::Gate { number: 1, blocking: true, freshness: engine::Freshness::Exact }]),
        approvals: Box::new([]),
    }]));
    world.adopt();
    let mut world = restore_adoption(world);
    let long = [METHOD[2].1, &[b'x'; PROJECT_WORDS]].concat();
    world.fake_env.limits.limits.content_bytes = u32::try_from(long.len()).expect("fixture file fits");
    let files = [METHOD[0], METHOD[1], (CHARTER, &long)];
    let (mut world, install, _, _) = pushed_path_change_after_adoption(world, b"main", &files, None);
    settle(&mut world);
    world.approve_temper_dir(install);
    settle(&mut world);
    assert!(matches!(change_row(&world, install).change.state, State::Landed { .. }));
    assert_offers(&mut world, &[b"pair"]);
    let kept = world.root.project_temper_revision(1).expect("the landed method").clone();

    world.next_host_charter_allowance(HOST_ALLOWANCE);
    world.restart_same();
    world.renew_sign_in();
    settle(&mut world);
    assert_offers(&mut world, &[b"land", b"change", b"goal", b"milestone"]);
    let row = world.root.project_temper_revision(1).expect("the last good revision stays");
    assert_eq!((row.number, &row.files), (kept.number, &kept.files));
    let fault = &row.refused.as_ref().expect("the new host room refuses the charter").words;
    assert!(fault.starts_with(CHARTER) && fault.windows(b"wake".len()).any(|part| part == b"wake"), "{fault:?}");
    refused(start(&mut world, 155, call(Some(b"pair"))), "way `pair` isn't offered");

    let (mut world, fix, _, _, result) = pushed_path_change_with_key(world, 93, b"main", &[METHOD[2]], None, None);
    world.send(result);
    for _ in 0..400 {
        if matches!(change_row(&world, fix).delegate, Some((_, Delegate::Gate { .. }))) {
            break;
        }
        world.tick();
    }
    let row = change_row(&world, fix);
    assert!(matches!(row.delegate, Some((_, Delegate::Gate { number: 1, .. }))), "{row:?}");
    assert_eq!(world.merges, 1, "the stock change waits for rule 1's review");
    approve_way_review(&mut world, fix);
    settle(&mut world);
    assert_eq!(sign_off_wait(&mut world, fix).wait.task, fix);
    assert_eq!(world.merges, 1, "the review is not the owner's sign-off");
    world.approve_temper_dir(fix);
    settle(&mut world);
    assert!(matches!(change_row(&world, fix).change.state, State::Landed { .. }));
    assert_offers(&mut world, &[b"pair"]);
    world.close();
}

fn assert_offers(world: &mut World, expected: &[&[u8]]) {
    let catalogue = ways(world);
    let offered: Vec<_> = catalogue.offered.iter().map(|way| way.name.as_ref()).collect();
    assert_eq!(offered, expected, "{catalogue:?}");
}
