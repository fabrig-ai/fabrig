//! From Goals' “Start one” to the goal's page (temper/docs/design/client/pages/goal.md, 3).
use jig_client_kit::harness::{Settings, Until, World};
use skein_fake_person::{Find, Step};
use skein_ui::Role;
use skein_world::domain::Verdict;
use temper_client_domain::{Address, GoalsFilter};
use temper_client_world::{fixtures, front::Joint};

const PROJECT: u32 = 1;
const DRAFT: &[u8] = b"docs/away.md";
const FROM_DRAFT: &[u8] = b"Planning from away.md: reading it and the designs it cites.";

#[test]
fn goals_starts_each_form_and_shows_its_source() {
    for (draft, name, request, words, planning) in [
        (
            None,
            b"Fix the stall".as_slice(),
            Some(b"The welcome page stalls on a slow forge.".as_slice()),
            b"Fix the stall\n\nThe welcome page stalls on a slow forge.".as_slice(),
            b"Planning: reading what was asked.".as_slice(),
        ),
        (Some(DRAFT), b"Away", None, b"Away\nDraft: docs/away.md\n\nBuild docs/away.md.", FROM_DRAFT),
        (
            Some(DRAFT),
            b"Away",
            Some(b"Only its first section."),
            b"Away\nDraft: docs/away.md\n\nBuild docs/away.md.\n\nOnly its first section.",
            FROM_DRAFT,
        ),
    ] {
        let mut front = Joint::with_chat_draft(fixtures::SEED, fixtures::domain_limits());
        fixtures::adopt_change_repository(&mut front);
        let mut world = World::new(
            Settings { seed: fixtures::SEED, words: fixtures::decision_words(), ..Settings::default() },
            front,
        );
        let person = world.client(fixtures::PARTY, Address::Goals { project: PROJECT, filter: GoalsFilter::All });
        let start = Find::exactly_named(Role::Button, b"Start one");
        let mut steps = vec![Step::See { find: start.clone(), within: fixtures::WITHIN }, Step::Press { find: start }];
        if let Some(request) = request {
            steps.push(Step::Type { find: Find::exactly_named(Role::TextArea, b"Request"), words: request.into() });
        }
        if let Some(draft) = draft {
            steps.push(Step::Type { find: Find::exactly_named(Role::TextField, b"Draft"), words: draft.into() });
        }
        steps.extend([
            Step::Type { find: Find::exactly_named(Role::TextField, b"Name"), words: name.into() },
            Step::Press { find: Find::exactly_named(Role::Button, b"Start goal") },
            Step::See { find: Find::exactly_named(Role::Heading { level: 1 }, planning), within: fixtures::WITHIN },
        ]);
        world.person(person, steps);
        let outcome = world.run(Until::Done);
        assert_eq!(outcome.verdict, Verdict::Passed, "{name:?}: {outcome:?}");
        let page = world.root(person).person().pages().task().expect("the goal page");
        let goal = page.goal.as_ref().expect("loaded goal");
        assert_eq!((goal.draft.0.as_deref(), goal.draft.1), (draft, None));
        let number = page.number;
        let task = world.front().engine.task(number).expect("created goal");
        assert_eq!(task.spec.words.as_ref(), words);
    }
}
