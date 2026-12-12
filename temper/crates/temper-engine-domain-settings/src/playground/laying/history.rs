//! The landing log and project counts kept at arrival (temper/docs/design/protocol/setup/playground-laying.md, 3.3).
use super::{Laying, Site, forge};
use alloc::boxed::Box;
use skein_forge::api::Commit;
use skein_lib::{List, Wall};

pub(super) fn landed(lay: &mut Laying, change: &forge::ChangeRow, commit: Commit, at: Wall) {
    let logged = forge::logged_change(change, change.signed.clone());
    let landing = forge::LoggedLanding {
        commit,
        branch: change.base.clone(),
        at,
        changes: Box::new([logged]),
        tiers: Box::new([]),
        checks: None,
    };
    let previous = lay.landings.insert((at, change.task), landing).expect("one log entry per landed seed change");
    assert!(previous.is_none(), "a seed change lands once");
}

/// Return the landing totals covered by the laid history.
pub(super) fn write(lay: &mut Laying, site: &Site) -> (u64, u64) {
    if lay.landings.is_empty() {
        return (0, 0);
    }
    let mut log = forge::LandingLog {
        repository: site.repository,
        landings: Box::new([]),
        recent_main: None,
        attempts: Box::new([]),
    };
    let mut landings = List::uncapped();
    let mut facts = forge::ProjectFacts {
        project: site.project,
        landed: 0,
        last_landed: Wall::EPOCH,
        main: 0,
        last_main: Wall::EPOCH,
        recent_main: Box::new([]),
    };
    for (_, landing) in &lay.landings {
        let into_main = landing.branch == site.landing;
        if into_main {
            let change = landing.changes.first().expect("a seeded landing names its change");
            let _captured = forge::capture_main(&mut log, &landing.branch, landing.at, landing.commit, change);
        }
        forge::record_project_landing(&mut facts, landing.at, into_main);
        landings.push(landing.clone()).expect("room for the seed's landed history");
    }
    log.landings = landings.into_boxed();
    lay.forge(forge::Stored::LandingLog(log));
    let totals = (facts.landed, facts.main);
    lay.forge(forge::Stored::ProjectFacts(facts));
    totals
}
