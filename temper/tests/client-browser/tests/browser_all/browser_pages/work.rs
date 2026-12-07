//! The browser walk from Home into a piece (temper/docs/design/client/web/testing.md, 2).
use super::{
    Find, HOME, PersonStep, Role, Script, Step, Stories, Target, Tier, address, go_in_playground, see, welcome_steps,
};

const ROOT_TITLE: &str = "Improve the widget reports";
const PART_TITLE: &str = "Clarify the table headings";
const ROOT_WORK: &[u8] = b"/work/1";
const PART_WORK: &[u8] = b"/work/2";
const PART_TASK: &[u8] = b"/tasks/2";

#[test]
fn home_opens_work_and_its_part() {
    let tier = Tier::demo("home-opens-work");
    let mut owner = tier.ctl_face(tier.ctl(&["playground", "start", "--key", "work-playground"]).into());
    let mut steps = welcome_steps();
    let mut stories = Stories::of_person(1);
    stories.begin("Home into a piece and its part", &steps);
    steps.extend(go_in_playground(HOME));
    steps.push(address(HOME));
    // Running means the forge has connected, not that the adopted home's
    // .temper/ has been read. See its stock catalogue before the keyed start.
    steps.extend(temper_client_browser_world::await_stock_ways());
    steps.extend(seed_work(&tier));
    steps.extend([Step::Back, address(HOME)]);
    steps.extend(temper_client_browser_world::dismiss_to_begin());
    let dashboard = Find::exactly_named(Role::Button, b"Dashboard");
    steps.extend([see(dashboard.clone()), Step::Person(PersonStep::Press { find: dashboard })]);

    let flight = Target::Role { role: Role::Region, name: b"In flight".as_slice().into() };
    steps.extend(follow(link_in(ROOT_TITLE, flight), ROOT_WORK));
    let parts = Find::exactly_named(Role::Region, b"Parts");
    steps.extend(follow(link_in(PART_TITLE, parts.target), PART_WORK));

    let trail = Find::exactly_named(Role::Navigation, b"Where it is");
    let root_in_trail = link_in(ROOT_TITLE, trail.target);
    steps.extend(follow(root_in_trail.clone(), ROOT_WORK));
    steps.extend([Step::Back, address(PART_WORK), see(root_in_trail.clone())]);

    steps.extend(follow(Find::exactly_named(Role::Link, b"Details"), PART_TASK));
    // A tracked goal's title is in its header's meta line, not the h1
    // (temper/docs/design/client/pages/goal.md, 2). Report identifies the goal layout.
    let main = Target::Role { role: Role::Main, name: Box::default() };
    steps.extend([
        see(Find::exactly_named(Role::Region, b"Report").within(Box::new([main.clone()]))),
        see(Find::text(PART_TITLE.as_bytes()).within(Box::new([main]))),
        Step::Back,
        address(PART_WORK),
        see(root_in_trail),
    ]);
    let mut reader = Script::new(steps.into_boxed_slice());
    stories.assert_done(
        temper_client_browser_world::harness(tier.held_widget_setup()).run(&mut [&mut owner, &mut reader]),
    );
}

fn seed_work(tier: &Tier) -> Vec<Step> {
    // The fresh Widget playground has no tasks. Leave milestone T1 open so it
    // stays In flight even if its tracked goal T2 ends before the walk.
    let mut calls = Vec::from(tier.ctl(&[
        "work",
        "start",
        "--project",
        "1",
        "--way",
        "milestone",
        "--as-allowed",
        "--key",
        "work-root",
        ROOT_TITLE,
    ]));
    calls.extend(tier.ctl(&[
        "work",
        "start",
        "--project",
        "1",
        "--into",
        "1",
        "--as-allowed",
        "--model",
        "demo",
        "--key",
        "work-part",
        PART_TITLE,
    ]));
    calls
}

fn link_in(title: &str, section: Target) -> Find {
    Find::exactly_named(Role::Link, title.as_bytes()).within(Box::new([section]))
}

fn follow(find: Find, path: &[u8]) -> [Step; 3] {
    [see(find.clone()), Step::Person(PersonStep::Press { find }), address(path)]
}
