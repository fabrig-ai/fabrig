//! A project that writes a chat recipe in its ways starts its chats by the charter that recipe names, and the run
//! is told that charter file's words. A project that writes only a chat charter gets the stock recipe with those
//! words.
//!
//! A port of `work/copies.rs`'s `project_chat_uses_its_written_recipe_or_the_stock_recipe_with_project_words`. The
//! port drops the chat's work record, its recipes and its wake template and the refusal of a delivery that names no
//! way: the ways crate's `a_projects_chat_recipe_is_the_chat_alone_by_the_charter_it_names_and_wakes_only_as_written`
//! and `a_delivery_names_one_of_the_chats_current_exits_in_the_offered_order` hold them. The chat the stock recipe
//! starts by a written `chat.md` is the story `a_project_without_a_chat_charter_cannot_start_a_chat`'s.
use temper_engine_kit::{Ask, CHAT, Who, deploy};

const WORDS: &str = "Show the code before suggesting a change.";
const WAYS: &[u8] =
    b"offer = ['deliver']\n[chat]\nexecutor = { agent = 'guide' }\nholds = ['copy']\nconversation = true\nwakes = ['words']\n";
const DELIVER: &[u8] =
    b"headline = 'Get it done'\nstart = 'goal'\n[tasks.goal]\nexecutor = { agent = 'careful' }\ntracked = true\n";
const CAREFUL: &[u8] = b"+++\nsettings = 'implementer'\n+++\nRead the brief, then name the risk.\n";

#[test]
fn a_project_chat_recipe_names_the_charter_its_chat_acts_by() {
    let mut d = deploy();
    let guide = format!("+++\nsettings = 'implementer'\n+++\n{WORDS}\n");
    d.add_way(&[
        (b".temper/ways.toml", WAYS),
        (b".temper/ways/deliver.toml", DELIVER),
        (b".temper/charters/careful.md", CAREFUL),
        (b".temper/charters/guide.md", guide.as_bytes()),
    ]);
    d.script_as("guide", "chat");
    let chat = d.try_work(&CHAT, Ask::words("Talk it through")).expect("the written recipe starts the chat");
    d.run_until_quiet();
    assert_eq!(
        d.task(chat).agent.as_deref(),
        Some(b"guide".as_slice()),
        "the chat acts by the charter its recipe names"
    );
    assert_eq!(d.instructed(Who::Charter("guide")), [Box::<[u8]>::from(WORDS.as_bytes())]);
}
