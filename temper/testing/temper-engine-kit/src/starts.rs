//! A deployment whose home lands into a branch other than main.
use crate::D;
use crate::palette::HOME;
use temper_engine_domain_forge as forge;
use temper_engine_domain_world::forge_routes::World;
use temper_engine_domain_world::{starting, stock};

/// The branch the staged home lands into.
const STAGING: &[u8] = b"staging";

/// A deployment of its own, as `deploy_closing` makes one, whose home lands into the branch `staging` rather than
/// main: a goal closes and lands there. The home's landing file asks no sign-off for `.temper/`.
#[must_use]
pub fn deploy_staged() -> D {
    let mut limits = crate::timing();
    limits.close_kind = Some(true);
    limits.goal_closer = true;
    let defaults = starting::stock_defaults();
    let spend = defaults.rules.maximum_run_spend;
    let mut world = World::configured_stock_limits_with(&defaults, &stock::box_model(), &crate::box_limits(), limits)
        .with_forge_pages(b"https://forge.test/");
    world.quiet_checks(false);
    world.configure_landing_file(
        HOME,
        forge::settings::ProjectLanding { temper_dir_sign_off: false, ..Default::default() },
    );
    world.declare_settings_kinds();
    world.adopt_landing(STAGING);
    for _ in 0..crate::TICKS {
        if world.root.project_temper_revision(HOME).is_some_and(|row| row.number > 0) {
            break;
        }
        world.tick();
    }
    world.work_answers = Some(Vec::new());
    let mut d = D::over(world);
    d.spend = spend;
    d.closing = true;
    d.run_until_quiet();
    d.world.sign_in();
    d.budgets_off();
    crate::hello(&mut d.world, spend, true);
    d.run_until_quiet();
    d
}
