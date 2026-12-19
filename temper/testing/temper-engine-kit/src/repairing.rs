//! A goal whose landing's CI repairs run out: the deployment where one repair is all a change may ask.
use crate::{D, Ready, open, timing};
use temper_engine_domain_world::forge_routes::{World, box_limits};
use temper_engine_domain_world::{starting, stock};

/// A deployment of its own, as `deploy_closing` makes one, in which a change is repaired once and then held: a goal's
/// landing whose CI is red again after its one repair holds, naming its repairs.
#[must_use]
pub fn deploy_repairing() -> D {
    let mut limits = timing();
    limits.close_kind = Some(true);
    limits.goal_closer = true;
    let mut bounds = box_limits();
    bounds.forge.change_policy.repairs = 1;
    let defaults = starting::stock_defaults();
    let spend = defaults.rules.maximum_run_spend;
    let world = World::configured_stock_limits_with(&defaults, &stock::box_model(), &bounds, limits)
        .with_forge_pages(b"https://forge.test/");
    let mut ready = D::over(starting::adopted(world));
    ready.run_until_quiet();
    ready.world.sign_in();
    ready.budgets_off();
    ready.run_until_quiet();
    let signed_in = ready.world.signed_in.expect("deployment owner signed in");
    open(&Ready { snapshot: ready.world.snapshot(), signed_in, spend, closing: true })
}
