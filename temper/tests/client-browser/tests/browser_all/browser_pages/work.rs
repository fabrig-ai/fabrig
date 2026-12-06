//! The browser walk from Home into a piece (temper/docs/design/client/web/testing.md, 2).
use super::{
    Find, HOME, PersonStep, Role, Script, Step, Stories, Target, Tier, address, go_in_playground, see, signed_in_steps,
};

const ROOT_TITLE: &str = "Improve the widget reports";
const PART_TITLE: &str = "Fix widget's empty search state";
const LEAF_TITLE: &str = "Read the search headings";
const ROOT_WORK: &[u8] = b"/work/1";
const PART_WORK: &[u8] = b"/work/2";
const PART_TASK: &[u8] = b"/tasks/2";
const LEAF_TASKS: &[u8] = b"/Demo/tasks/3";

#[test]
fn home_opens_work_and_its_part() {
    let tier = Tier::demo_cued(
        "home-opens-work",
        &format!("## Task\n\n{PART_TITLE}\n[Report: at most "),
        serde_json::json!([
            {"lines":[{"call":"start","arguments":{"advisor":true,"words":LEAF_TITLE}}],"finish":"tool_calls","tokens":8},
            {"lines":[{"call":"wait","arguments":{}}],"finish":"tool_calls","tokens":2},
        ]),
    );
    let _model = tier.scripted_model();
    let mut owner = tier.ctl_face(seed_work(&tier));
    let mut steps = signed_in_steps();
    let mut stories = Stories::of_person(1);
    stories.begin("Home into a piece and its part", &steps);
    steps.extend(go_in_playground(HOME));
    steps.push(address(HOME));
    let dashboard = Find::exactly_named(Role::Button, b"Dashboard");
    steps.extend([see(dashboard.clone()), Step::Person(PersonStep::Press { find: dashboard })]);

    let flight = Target::Role { role: Role::Region, name: b"In flight".as_slice().into() };
    steps.extend(follow(link_in(ROOT_TITLE, flight), ROOT_WORK));
    let parts = Find::exactly_named(Role::Region, b"Parts");
    steps.extend(follow(link_in(PART_TITLE, parts.target.clone()), PART_WORK));

    let leaf = link_in(LEAF_TITLE, parts.target);
    steps.extend(follow(leaf.clone(), LEAF_TASKS));
    steps.extend([
        see(Find::exactly_named(Role::Heading { level: 1 }, LEAF_TITLE.as_bytes())),
        see(Find::exactly_named(Role::Region, b"Transcript, as each turn commits")),
        Step::Back,
        address(PART_WORK),
        see(leaf),
    ]);

    let trail = Find::exactly_named(Role::Navigation, b"Where it is");
    let root_in_trail = link_in(ROOT_TITLE, trail.target);
    steps.extend(follow(root_in_trail.clone(), ROOT_WORK));
    steps.extend([Step::Back, address(PART_WORK), see(root_in_trail.clone())]);

    steps.extend(follow(Find::exactly_named(Role::Link, b"Details"), PART_TASK));
    let task_details = Find::exactly_named(Role::Region, b"Task details");
    let part_heading = Find::exactly_named(Role::Heading { level: 1 }, PART_TITLE.as_bytes());
    steps.extend([
        see(part_heading.within(Box::new([task_details.target]))),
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
    let mut calls = Vec::from(tier.ctl(&["playground", "start", "--key", "work-playground"]));
    // The fresh Widget playground has no tasks. Leave milestone T1 open so it
    // stays In flight. Its tracked goal T2 starts the untracked advisor T3.
    calls.extend(tier.ctl(&[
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
