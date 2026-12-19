//! A chat's milestone accepted by its person starts the goals its goals file names, in the order it names them,
//! each waiting for the goals it says it follows, funded as the file says (none where budgets are off and the file
//! names none), and named by its title and words. The milestone is named by the chat's title, and by its words too
//! where the way takes them. The goals are briefed with the chat's documents only where the way takes them.
//!
//! A port of `work/copies/milestone.rs`'s `a_documents_only_milestone_passes_the_title_and_pinned_documents`,
//! `a_words_only_milestone_makes_goals_without_inherited_documents` and
//! `a_milestone_with_no_goal_budgets_starts_each_goal_at_zero_while_off`. The port drops the rows of the goals'
//! documents (their pinned commit and source), the offer's own record of the documents and the milestone's
//! conclusion: it reads the milestone's and the goals' words and budgets from their pages, the goals' waits, and
//! whether the first goal's run was briefed with documents. The words and documents an exit takes are
//! `temper-engine-domain-ways`'s `an_accepted_offer_gives_the_work_only_the_inputs_its_exit_takes`, the goals' waits
//! its `goals_wait_for_the_goals_they_follow_and_for_the_chats_live_change`, the goals kept with no budget while
//! budgets are off `temper-engine-domain-translate`'s
//! `a_milestones_goals_come_from_the_delivered_file_or_the_refusal_names_why`, and the run such a goal may spend
//! `jig-domain-authority`'s `budgets_off_gives_the_run_cap_regardless_of_balance_and_delegation`.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

const GOALS: &str = "# Goals\n\n## shape: The store's new shape\nBudget: 20\n\nRewrite the store to the shape the draft names.\n\n## reads: Reads of the new shape\nAfter: shape\nBudget: 20\n\nThe reads the pages draw.\n\n## pages: Draw the pages\nAfter: shape, reads\nBudget: 20\n";
const GOAL_WORDS: [&str; 3] = [
    "The store's new shape\n\nRewrite the store to the shape the draft names.",
    "Reads of the new shape\n\nThe reads the pages draw.",
    "Draw the pages\n\n",
];
// Goals that name no budget, offered while budgets are off.
const UNBUDGETED: &str = "## reads: Reads\n\n## pages: Pages\nAfter: reads\n";
const UNBUDGETED_WORDS: [&str; 2] = ["Reads\n\n", "Pages\n\n"];
const DOCUMENTS: &[u8] = b"Your documents are the directory documents in your workspace";
const CAREFUL: &[u8] = b"+++\nsettings = 'implementer'\n+++\nRead the brief, then name the risk.\n";
const CHAT_CHARTER: &[u8] = b"+++\nsettings = 'implementer'\n+++\nTalk the code through.\n";

#[test]
#[expect(clippy::type_complexity, reason = "each row pairs what the way takes with the goals file and what it starts")]
fn a_chats_accepted_milestone_starts_its_goals_in_order() {
    // (what the way takes, the goals file, the words of each goal it starts, the budget of each, the milestone's
    // words, whether its goals are briefed with the chat's documents)
    let rows: [(&str, &str, &[&str], u64, &str, bool); 3] = [
        ("documents", GOALS, &GOAL_WORDS, 2_000, "The chat's edit", true),
        ("words", GOALS, &GOAL_WORDS, 2_000, "The chat's edit\n\nChecked changes", false),
        ("words", UNBUDGETED, &UNBUDGETED_WORDS, 0, "The chat's edit\n\nChecked changes", false),
    ];
    for (takes, file, goal_words, budget, words, documents) in rows {
        let mut d = deploy();
        let way = format!(
            "headline = 'Milestone'\nstart = 'milestone'\ntakes = ['{takes}']\n[tasks.milestone]\nexecutor = 'gathering'\ngathers = 'goal'\n[tasks.goal]\nexecutor = {{ agent = 'careful' }}\ntracked = true\n"
        );
        d.add_way(&[
            (b".temper/ways.toml", b"offer = ['milestone']"),
            (b".temper/ways/milestone.toml", way.as_bytes()),
            (b".temper/charters/careful.md", CAREFUL),
            (b".temper/charters/chat.md", CHAT_CHARTER),
        ]);
        let chat = d.work(&CHAT, Ask::words("Plan the store").file("documents/goals.md", file));
        d.chat_documents(chat, "notes.md", "The draft.\n");
        d.next(Who::Task(chat), Act::OfferUnchanged { way: "milestone", title: "The chat's edit" });
        d.run_until_quiet();
        d.next(Who::Charter("careful"), Act::Wait);
        let milestone = d.accept_offer(chat, 1);
        d.run_until_quiet();
        let named = format!("{takes} {budget}");
        assert_eq!(d.task_words(milestone).as_ref(), words.as_bytes(), "{named}: the milestone's words");
        let goals = d.children(milestone);
        assert_eq!(goals.len(), goal_words.len(), "{named}: a goal for each the file names");
        for (index, (&goal, words)) in goals.iter().zip(goal_words).enumerate() {
            assert_eq!(d.task_words(goal).as_ref(), words.as_bytes(), "{named}: goal {index}'s words");
            assert_eq!(d.task(goal).budget, budget, "{named}: goal {index}'s budget");
            assert_eq!(d.waits_on(goal), goals[..index], "{named}: goal {index} follows the goals before it");
        }
        let told = d.told(Who::Task(goals[0]));
        let heard = told.iter().any(|words| words.starts_with(DOCUMENTS));
        assert_eq!(heard, documents, "{named}: the first goal is briefed with documents only where the way takes them");
    }
}
