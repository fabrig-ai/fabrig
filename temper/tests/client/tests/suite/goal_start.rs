//! Starting and reading goals without the start sheet (temper/docs/design/client/pages/goal.md, 2–3).
use jig_client_kit::harness::{Until, World};
use skein_fake_person::{Find, Step};
use skein_ui::Role;
use skein_world::domain::Verdict;
use temper_client_domain::{Address, GoalsFilter};
use temper_client_world::{app::Temper, fixtures, front::Joint};

const PROJECT: u32 = 1;
const DRAFT: &[u8] = b"docs/away.md";
const FROM_DRAFT: &[u8] = b"Planning from away.md: reading it and the designs it cites.";
const FROM_REQUEST: &[u8] = b"Planning: reading what was asked.";

fn open_goal(
    world: &mut World<Temper, Joint>,
    number: u64,
    title: &[u8],
    words: &[u8],
    draft: Option<&[u8]>,
    planning: &[u8],
) {
    let person = world.client(fixtures::PARTY, Address::Goals { project: PROJECT, filter: GoalsFilter::All });
    let link = Find::named(Role::Link, title);
    world.person(
        person,
        vec![
            Step::See { find: link.clone(), within: fixtures::WITHIN },
            Step::Gone { find: Find::exactly_named(Role::Button, b"Start one"), within: fixtures::WITHIN },
            Step::Press { find: link },
            Step::See { find: Find::exactly_named(Role::Heading { level: 1 }, planning), within: fixtures::WITHIN },
        ],
    );
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{title:?}: {outcome:?}");
    let page = world.root(person).person().pages().task().expect("the goal page");
    assert_eq!(page.number, number);
    let goal = page.goal.as_ref().expect("loaded goal");
    assert_eq!((goal.draft.0.as_deref(), goal.draft.1), (draft, None));
    let task = world.front().engine.task(number).expect("engine goal");
    assert_eq!(task.spec.words.as_ref(), words);
}

#[test]
fn a_person_starts_a_goal_in_a_way_and_opens_it_from_goals() {
    const TITLE: &[u8] = b"Plan a faster welcome page";
    const PATH: &[u8] = b"docs/welcome.md";
    // The caller supplies the source in the brief; the way does not write a legacy brief.
    const BRIEF: &[u8] =
        b"Plan a faster welcome page\nDraft: docs/welcome.md\n\nKeep it usable while the forge is slow.";
    let mut world = fixtures::world_with_goal_way(fixtures::SEED);
    let ctl = fixtures::agent(&mut world);
    let call = fixtures::give(
        &mut world,
        ctl,
        &[b"work", b"start", b"--project", b"1", b"--way", b"goal", b"--as-allowed", BRIEF, b"--key", b"welcome-goal"],
    );
    let started = fixtures::answered(&mut world, ctl, call);
    assert_eq!(started.status, 0, "{started:?}");
    let goal = fixtures::done_task(&started);
    open_goal(
        &mut world,
        goal,
        TITLE,
        BRIEF,
        Some(PATH),
        b"Planning from welcome.md: reading it and the designs it cites.",
    );
}

#[test]
fn goals_reads_each_historical_form_and_shows_its_source() {
    // These are stored briefs from the retired sheet, not inputs to a current start.
    for (draft, title, words, planning) in [
        (
            None,
            b"Fix the stall".as_slice(),
            b"Fix the stall\n\nThe welcome page stalls on a slow forge.".as_slice(),
            FROM_REQUEST,
        ),
        (Some(DRAFT), b"Away", b"Away\nDraft: docs/away.md\n\nBuild docs/away.md.", FROM_DRAFT),
        (
            Some(DRAFT),
            b"Away",
            b"Away\nDraft: docs/away.md\n\nBuild docs/away.md.\n\nOnly its first section.",
            FROM_DRAFT,
        ),
    ] {
        let mut world = fixtures::world_with_goal_way(fixtures::SEED);
        let number = fixtures::historical_goal(world.front(), words);
        open_goal(&mut world, number, title, words, draft, planning);
    }
}
