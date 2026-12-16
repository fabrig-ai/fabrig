//! A kept method that cannot be read at a start (temper/docs/design/domain/forge/temper-dir-stock.md, 8).
use super::approval_identity::{approvals_of, settle};
use super::light_rules::{
    approve_review_gate, change_row, pushed_path_change_before_result, pushed_path_change_with_key,
};
use super::temper_dir::{METHOD, before_adoption_sized, restore_adoption, sign_off_wait};
use super::*;
use temper_engine_domain_forge::change_way::way_gate_number;
use temper_engine_domain_forge_change::{State, Status};
use temper_engine_domain_world::starting::{call, refused, start, ways};

const PROJECT: u32 = 1;
const APPROVALS: Token = Token::new(0x701);
const WAYS: Token = Token::new(0x702);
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
        pull_request: true,
        gates: Box::new([engine::Gate { number: 1, blocking: true, freshness: engine::Freshness::Exact }]),
        approvals: Box::new([]),
    }]));
    world.adopt();
    let mut world = restore_adoption(world);
    let long = [METHOD[2].1, &[b'x'; PROJECT_WORDS]].concat();
    world.fake_env.limits.limits.content_bytes = u32::try_from(long.len()).expect("fixture file fits");
    let files = [METHOD[0], METHOD[1], (CHARTER, &long)];
    let (mut world, install, _, _, result) = pushed_path_change_before_result(world, b"main", &files, None, None);
    world.send(result);
    approve_reviews(&mut world, install, 0);
    settle(&mut world);
    world.approve_temper_dir(install);
    settle(&mut world);
    assert!(matches!(change_row(&world, install).change.state, State::Landed { .. }));
    assert_offers(&mut world, &[b"pair"]);
    let kept = world.root.project_temper_revision(1).expect("the landed method").clone();

    world.next_host_charter_allowance(HOST_ALLOWANCE);
    for first in [true, false] {
        world.restart_same();
        if first {
            world.renew_sign_in();
        } else {
            world.until(Until::Ready);
        }
        settle(&mut world);
        let row = world.root.project_temper_revision(PROJECT).expect("the last good revision stays");
        let refused = row.refused.as_ref().expect("the tip was judged under the lowered bound");
        let tip = kept.commit.expect("the installed method's commit");
        assert_eq!(refused.commit, Some(tip));
        let fault = refused.words.clone();
        watch_notices(&mut world);
        let (approvals, ways) = notices(&mut world);
        let [need] = approvals.stock.as_ref() else { panic!("one stock notice: {:?}", approvals.stock) };
        assert_eq!((need.project, need.commit, &need.words), (PROJECT, tip, &fault));
        let notice = ways.stock.expect("ways names the stock cause");
        assert_eq!((notice.commit, notice.words), (Some(tip), fault));
        if first {
            unwatch_notices(&mut world);
        }
    }
    assert_offers(&mut world, &[b"land", b"change", b"goal", b"milestone"]);
    let row = world.root.project_temper_revision(1).expect("the last good revision stays");
    assert_eq!((row.number, &row.files), (kept.number, &kept.files));
    let fault = &row.refused.as_ref().expect("the new host room refuses the charter").words;
    assert!(fault.starts_with(CHARTER) && fault.windows(b"wake".len()).any(|part| part == b"wake"), "{fault:?}");
    refused(start(&mut world, 155, call(Some(b"pair"))), "way `pair` isn't offered");

    let (mut world, fix, _, _, result) = pushed_path_change_with_key(world, 93, b"main", &[METHOD[2]], None, None);
    world.send(result);
    approve_reviews(&mut world, fix, 1);
    settle(&mut world);
    assert_eq!(sign_off_wait(&mut world, fix).wait.task, fix);
    assert_eq!(world.merges, 1, "the review is not the owner's sign-off");
    world.approve_temper_dir(fix);
    settle(&mut world);
    assert!(matches!(change_row(&world, fix).change.state, State::Landed { .. }));
    assert_offers(&mut world, &[b"pair"]);
    // The watches were already open when the fix landed; the read must mark both subjects.
    let (approvals, ways) = notices(&mut world);
    assert!(approvals.stock.is_empty(), "{:?}", approvals.stock);
    assert!(ways.stock.is_none(), "{:?}", ways.stock);
    unwatch_notices(&mut world);
    world.close();
}

fn approve_reviews(world: &mut World, change: u64, merges: u32) {
    approve_review_gate(world, change, 1);
    assert_eq!(world.merges, merges, "deployment approval is not the named review");
    let named = way_gate_number(0);
    approve_review_gate(world, change, named);
    settle(world);
    let row = change_row(world, change);
    assert_eq!(
        row.verdicts.iter().map(|r| (r.number, r.status)).collect::<Vec<_>>(),
        [(1, Status::Passed), (named, Status::Passed)]
    );
}

fn watch_notices(world: &mut World) {
    use jig_domain_core::documents::{Watched, Window};
    world.approvals.clear();
    world.ways_documents.clear();
    for (watcher, scope, subject) in [
        (APPROVALS, people::ApplicationScope::Own, engine::APPROVALS_SUBJECT),
        (WAYS, people::ApplicationScope::Project(PROJECT), engine::ways::subject(PROJECT)),
    ] {
        world.send(engine::Event::Party(engine::PartyInput::Watch {
            watcher,
            sign_in: world.signed_in.expect("owner signed in"),
            subject: Watched::Application { scope, connector: 0, subject: Token::new(subject) },
            window: Window { rows: 1, after: None },
        }));
    }
}

fn notices(world: &mut World) -> (engine::Approvals, engine::ways::WaysDocument) {
    for _ in 0..200 {
        if !world.approvals.is_empty() && !world.ways_documents.is_empty() {
            break;
        }
        world.tick();
    }
    let approvals = approvals_of(world, APPROVALS);
    let (watcher, ways) = world.ways_documents.last().expect("the owner receives the ways panel");
    assert_eq!(*watcher, WAYS);
    (approvals, ways.clone())
}

fn unwatch_notices(world: &mut World) {
    for watcher in [APPROVALS, WAYS] {
        world.send(engine::Event::Party(engine::PartyInput::Unwatch { watcher }));
    }
}

fn assert_offers(world: &mut World, expected: &[&[u8]]) {
    let catalogue = ways(world);
    let offered: Vec<_> = catalogue.offered.iter().map(|way| way.name.as_ref()).collect();
    assert_eq!(offered, expected, "{catalogue:?}");
}
