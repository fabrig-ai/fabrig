//! A project that follows another's repository: once its owner's follow is accepted, each landing in the source
//! that touches its paths makes a change in the target project, ordered as the source landed. The owner's word
//! starts each change; it lands in the target's main and leaves the follow's queue.
//! A port of `follow_changes.rs`'s `accepted_follow_makes_owner_waiting_changes_with_code_words_and_chain`.
//!
//! The port drops the change's parameters and its pull's dispatch inputs, the source commits' messages (the kit's
//! landings are made with none), and the tick counts that waited for reads: it keeps what the follow's page and the
//! change's page show, the file in the target's main and its merged pull.
use temper_engine_kit::{Ask, CHANGE, Duration, FollowStart, FollowState, OwnerAct, TARGET, deploy_following};

#[test]
fn an_accepted_follow_makes_its_target_change_for_each_source_landing() {
    let mut d = deploy_following();
    let owner = d.owner();
    d.offer_follow(owner, FollowStart::Owner, None);
    let task = d.follow().task.expect("the follow has its task");
    assert_eq!(&*d.task(task).words, b"Follow 1 of project 2: org/repo main into org/vsr-rs main");
    d.work(&CHANGE, Ask::words("Fix handoff").file("src/handoff.c", "int x;\n"));
    d.run_until_quiet();
    let [first] = d.follow().queue.try_into().expect("the landing is queued");
    let a = first.change.expect("the landing has its change");
    assert_eq!(first.state, FollowState::WaitsWord);
    let words = String::from_utf8_lossy(&d.task(a).words).into_owned();
    assert!(words.starts_with("Follow org/repo "), "{words}");
    assert!(words.contains("Files in the follow's paths:\n- src/handoff.c"), "{words}");
    assert!(words.contains("Compare: https://forge.test/org/repo/compare/"), "{words}");
    d.pass(Duration::from_secs(300));
    assert!(d.children(a).is_empty(), "an owner's change produces nothing before their word");
    d.work(&CHANGE, Ask::words("Second fix").file("src/second.c", "int y;\n"));
    d.run_until_quiet();
    let page = d.follow();
    let [_, second] = page.queue.as_slice() else { panic!("two landings queued: {page:?}") };
    let b = second.change.expect("the second landing has its change");
    assert_eq!(second.state, FollowState::WaitsFor(a), "the second change waits for the first");
    d.follow_act(owner, &OwnerAct::Start(first.after)).expect("the owner starts the first");
    d.pass(Duration::from_secs(600));
    assert!(d.task(a).done, "the first change landed: {:?}", d.task(a).phase);
    assert!(d.file_in(TARGET, b"main", format!("kit/{a}.md").as_bytes()).is_some(), "its file is in the target's main");
    assert!(d.pulls_in(TARGET)[0].merged.is_some(), "its pull is merged");
    let page = d.follow();
    let [second] = page.queue.as_slice() else { panic!("the second landing is left: {page:?}") };
    assert_eq!(second.state, FollowState::WaitsWord);
    d.follow_act(owner, &OwnerAct::Start(second.after)).expect("the owner starts the second");
    d.pass(Duration::from_secs(600));
    assert!(d.task(b).done && d.follow().queue.is_empty());
    assert!(d.file_in(TARGET, b"main", format!("kit/{b}.md").as_bytes()).is_some());
    d.close();
}
