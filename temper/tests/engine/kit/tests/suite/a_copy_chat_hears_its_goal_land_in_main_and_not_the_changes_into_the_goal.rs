//! A chat's accepted goal makes a change; the change lands in the goal's branch and the goal's closer lands the
//! branch in main. The chat is told of the landing in main, once, and not of the change into the goal.
//!
//! A port of `work/copies/delegate/hearing.rs`'s `a_copy_chat_hears_the_closer_but_not_a_change_into_the_goal`. The
//! port drops the closer's change rows, its base and its title (`copy_hearing`'s and the forge's unit tests hold
//! the landings a chat is told of): it reads the file in main and the words the woken chat was handed.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

#[test]
fn a_copy_chat_hears_its_goal_land_in_main_and_not_the_changes_into_the_goal() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Improve the store").file("chat.txt", "Checked edit"));
    d.next(Who::Charter("chat"), Act::Offer { way: "goal", title: "The chat's goal" });
    d.next(Who::Charter("chat"), Act::Call(vec![])); // the landing of its edit wakes it
    d.next(Who::Charter("chat"), Act::Rest); // and so does the goal's end
    d.run_until_quiet();
    let goal = d.accept_offer(chat, 1);
    d.commit_files(goal, &[("store.txt", "Fixed")]);
    d.run_until_quiet();
    assert!(d.task(goal).done, "the goal ended done: {:?}", d.task(goal).result);
    assert_eq!(d.file(b"main", b"store.txt").as_deref(), Some(b"Fixed".as_slice()), "the goal landed");
    d.next(Who::Charter("chat"), Act::Call(vec![]));
    d.tell(chat, "Any news?");
    d.run_until_quiet();
    let told: Vec<String> = d
        .told(Who::Task(chat))
        .iter()
        .map(|words| String::from_utf8_lossy(words).into_owned())
        .filter(|words| words.starts_with("Your work"))
        .collect();
    let changes = d.children(goal);
    assert!(changes.len() >= 2, "the goal made a change into its branch and a closer: {changes:?}");
    let [offered, closer] = told.as_slice() else { panic!("the offered edit's landing and the goal's: {told:#?}") };
    for line in [offered, closer] {
        assert!(line.starts_with("Your work landed: task "), "{line}");
        assert!(line.contains(", into main at ") && line.ends_with(" (offer 1)."), "{line}");
    }
}
