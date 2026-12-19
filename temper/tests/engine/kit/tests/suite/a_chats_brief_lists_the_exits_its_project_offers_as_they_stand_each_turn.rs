//! A chat is told the exits its project offers each time it wakes, as they stand then: the stock's four before a
//! project has ways of its own, the line asking for a goal's budget while budgets are on, the ways its project later
//! offers in the order it offers them, and the words saying there are none. A chat that asks temper has no copy to
//! deliver and is told none.
//!
//! A port of `work/copies/exits.rs`'s `only_copy_chat_briefs_list_the_stock_exits`,
//! `a_chats_next_turn_reads_the_deployments_budget_switch` and `a_chats_exits_follow_the_latest_good_revision_each_turn`.
//! The port drops the chat's pinned work revision, a row that nothing shows beyond the chat going on as the same
//! chat. The words of each exit and of an unread `.temper/`, the cut at the brief's budget, and which tasks are
//! briefed with exits at all are `temper-engine-domain-forge`'s
//! `a_projects_exits_are_those_its_ways_in_force_offer_and_the_stock_when_it_has_none` and `temper-engine-domain`'s
//! `only_a_task_holding_a_copy_is_briefed_with_the_exits`.
use temper_engine_kit::{Act, Ask, Budgets, CHAT, D, Who, deploy};

const STOCK: &str = "- `land`, a landing exit: Land. The change you made together, checked by CI, lands in main. Deliver with way `land`.\n\
- `change`, a delegate exit: Change. Describe a change. One agent writes it, another reviews it, and temper lands it. Deliver with way `change`.\n\
- `goal`, a delegate exit: Goal. Build one goal on its own branch and land it when done. Accepting it lands what you made through `land` first, then starts the work. Deliver with way `goal`.\n\
- `milestone`, a delegate exit: Milestone. Design first. Each goal is built on its own branch and lands when done. Accepting it lands what you made through `land` first, then starts the work. Write its goals in `documents/goals.md` first: a line `## name: Title` for each; straight under it, before its words, `After: name, name` where it waits for goals above it";
const STOCK_END: &str = "; then its words. Deliver with way `milestone`.";
const BUDGET: &str = ", and `Budget: AMOUNT`";
const SHIP: &[u8] = b"headline = 'Ship the patch'\nline = 'Use the release queue.'\nstart = 'accept'\ntakes = ['diff']\n[tasks.accept]\nexecutor = 'change'\nproducer = 'handed'\ninto = 'base'\ngates = []\n";
const SEND: &[u8] = b"headline = 'Send the patch'\nstart = 'accept'\ntakes = ['diff']\n[tasks.accept]\nexecutor = 'change'\nproducer = 'handed'\ninto = 'base'\ngates = []\n";
// A way that takes nothing is no exit.
const DELIVER: &[u8] =
    b"headline = 'Get it done'\nstart = 'goal'\n[tasks.goal]\nexecutor = { agent = 'careful' }\ntracked = true\n";
const CAREFUL: &[u8] = b"+++\nsettings = 'implementer'\n+++\nRead the brief, then name the risk.\n";
const CHAT_CHARTER: &[u8] = b"+++\nsettings = 'implementer'\n+++\nTalk the code through.\n";

/// The exits sections the runs of `who` were briefed with, one for each run that had one, in order.
fn briefed(d: &D, who: Who) -> Vec<String> {
    d.told(who)
        .iter()
        .map(|words| String::from_utf8_lossy(words).into_owned())
        .filter(|words| words.starts_with("- `") || words.starts_with("- None:") || words.starts_with("- Exits"))
        .collect()
}

/// Wake the chat with more words and let its turn pass.
fn wake(d: &mut D, chat: u64, words: &str) {
    d.next(Who::Charter("chat"), Act::Rest);
    d.tell(chat, words);
    d.run_until_quiet();
}

#[test]
fn a_chats_brief_lists_the_exits_its_project_offers_as_they_stand_each_turn() {
    let mut d = deploy();
    d.budgets(Budgets::On);
    let chat = d.work(&CHAT, Ask::words("Fix a typo in the docs"));
    d.run_until_quiet();
    let stock = format!("{STOCK}{STOCK_END}");
    let budgeted = format!("{STOCK}{BUDGET}{STOCK_END}");
    assert_eq!(briefed(&d, Who::Charter("chat")), core::slice::from_ref(&budgeted), "budgets on asks a goal's budget");

    d.budgets(Budgets::Off);
    wake(&mut d, chat, "Once more");
    assert_eq!(briefed(&d, Who::Charter("chat")), [budgeted, stock], "the next turn lists the stock exits");

    d.add_way(&[
        (b".temper/ways.toml", b"offer = ['ship', 'deliver']"),
        (b".temper/ways/ship.toml", SHIP),
        (b".temper/ways/deliver.toml", DELIVER),
        (b".temper/charters/careful.md", CAREFUL),
        (b".temper/charters/chat.md", CHAT_CHARTER),
    ]);
    wake(&mut d, chat, "And again");
    let ship = "- `ship`, a landing exit: Ship the patch. Use the release queue. Deliver with way `ship`.";
    let told = briefed(&d, Who::Charter("chat"));
    assert_eq!(told.len(), 3);
    assert_eq!(told[2], ship, "the next turn lists the exits of the project's newest ways");

    d.add_way(&[(b".temper/ways.toml", b"offer = ['deliver', 'send']"), (b".temper/ways/send.toml", SEND)]);
    wake(&mut d, chat, "Then this");
    let send = "- `send`, a landing exit: Send the patch. Deliver with way `send`.";
    assert_eq!(briefed(&d, Who::Charter("chat")).last().map(String::as_str), Some(send));

    d.add_way(&[(b".temper/ways.toml", b"offer = ['deliver']")]);
    wake(&mut d, chat, "Last of all");
    let none = "- None: this project's ways offer no exit, so nothing you deliver can be offered.";
    let told = briefed(&d, Who::Charter("chat"));
    assert_eq!((told.len(), told.last().map(String::as_str)), (5, Some(none)), "{told:?}");
    assert_eq!(d.exits(chat), Vec::<Box<[u8]>>::new(), "the page lists none either");

    let asking = d.asking_chat("Explain how our work runs");
    d.run_until_quiet();
    assert!(d.runs(asking) >= 1, "the asking chat ran");
    assert_eq!(briefed(&d, Who::Task(asking)), Vec::<String>::new(), "a chat with no copy is told no exits");
}
