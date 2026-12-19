//! A chat's goal offer lands its edit first, by the project's landing rule as it stood. When the project changes
//! that rule before its person accepts, the accept is refused naming the way and the new offer; the same edit
//! stands again under the new rule, and accepting it lands that edit.
//!
//! Carries the world's `land_first::a_changed_preliminary_landing_reoffers_the_same_goal_commit`. The pinned
//! landing's recipe and revision are the world's `accept_refuses_the_changed_recipe_and_reoffers_the_same_checked_commit`
//! and `temper-engine-domain-ways`' `milestone_prompts_keep_landing_waits_and_only_show_spend_while_on`; the
//! story reads the refusal's words, the offers' prompts and the file in main.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

const WAYS: &[u8] = b"offer = ['land', 'goal']\n";
const LAND_PATH: &[u8] = b".temper/ways/land.toml";
const GOAL_PATH: &[u8] = b".temper/ways/goal.toml";
const GOAL: &[u8] = br"headline = 'Goal'
start = 'goal'
takes = ['diff', 'words', 'documents']
[tasks.goal]
executor = { agent = 'goal' }
contract = 'report'
holds = ['branch']
lands = 'whole'
into = 'base'
gates = []
landing = { ci = true, up_to_date = true }
delegates = { change = {} }
[tasks.change]
executor = 'change'
into = 'parent'
producer = 'build'
landing = { ci = false, up_to_date = false }
[tasks.build]
executor = { agent = 'implementer' }
contract = 'change'
";
const CHARTERS: [(&[u8], &[u8]); 3] = [
    (b".temper/charters/chat.md", b"+++\nsettings = 'chat'\n+++\nTalk it through.\n"),
    (b".temper/charters/goal.md", b"+++\nsettings = 'goal'\n+++\nGet it done.\n"),
    (b".temper/charters/implementer.md", b"+++\nsettings = 'implementer'\n+++\nBuild what is asked.\n"),
];

/// The project's landing exit, which waits for CI or lands at once.
fn land(ci: bool) -> Vec<u8> {
    let text = format!(
        "headline = 'Land it'\nstart = 'accept'\ntakes = ['diff']\n[tasks.accept]\nexecutor = 'change'\nproducer = 'handed'\ninto = 'base'\nbudget = 1.05\ngates = []\nlanding = {{ ci = {ci}, up_to_date = false }}\n"
    );
    text.into_bytes()
}

#[test]
fn a_changed_landing_rule_reoffers_a_goals_edit_as_it_was() {
    let mut d = deploy();
    let after_ci = land(true);
    let [chat_charter, goal_charter, build_charter] = CHARTERS;
    d.add_way(&[
        (b".temper/ways.toml", WAYS),
        (LAND_PATH, &after_ci),
        (GOAL_PATH, GOAL),
        chat_charter,
        goal_charter,
        build_charter,
    ]);
    let chat = d.work(&CHAT, Ask::words("Fix a typo in the docs").file("chat.txt", "Checked edit"));
    d.next(Who::Charter("chat"), Act::Offer { way: "goal", title: "The chat's goal" });
    d.run_until_quiet();
    let before = d.offer_prompt(chat, 1).expect("the offer states what it does");
    assert!(before.starts_with("First this lands after CI"), "{before}");

    d.add_way(&[(LAND_PATH, &land(false))]);
    let refusal = d.try_accept_offer(chat, 1).expect_err("the landing rule changed since the offer");
    assert_eq!(refusal, "the way land changed since the offer; offered again as offer 2");
    assert_eq!(d.children(chat), [] as [u64; 0], "the refused accept started nothing");
    d.run_until_quiet();
    assert_eq!(d.file(b"main", b"chat.txt"), None, "nothing landed");
    let offers: Vec<_> = d.chat_page(chat).offers.iter().map(|offer| offer.number).collect();
    assert_eq!(offers, [2], "the same edit stands again as offer 2");
    let after = d.offer_prompt(chat, 2).expect("the new offer states what it does");
    assert!(after.starts_with("First this lands at once; then the work starts."), "{after}");

    d.next(Who::Charter("chat"), Act::Rest); // the landing wakes the chat once it has news
    d.next(Who::Charter("chat"), Act::Rest); // and again once the goal has landed
    let goal = d.accept_offer(chat, 2);
    d.run_until_quiet();
    assert_eq!(d.file(b"main", b"chat.txt").as_deref(), Some(b"Checked edit".as_slice()), "the same edit landed");
    assert!(d.task(goal).done, "the goal ended done: {:?}", d.task(goal).result);
}
