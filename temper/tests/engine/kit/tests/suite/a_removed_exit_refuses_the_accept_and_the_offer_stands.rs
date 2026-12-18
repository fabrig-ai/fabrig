//! A chat offered its copy by the `goal` exit, and the project then stopped offering that exit: the accept is
//! refused naming the exits that remain, the offer stands on the chat's page, and no work starts.
//!
//! A port of `work/copies/land_first.rs`'s `a_removed_exit_after_the_landing_refuses_the_work_and_leaves_the_offer_standing`.
//! The port drops the race with the landing the accept had begun (the way's removal between the landing's start and
//! the goal's) and the rows of the chat's copy: it reads the refusal's words, the chat's offers, and main.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

const WAYS: &[u8] = b"offer = ['second-opinion']\n";
const SECOND_OPINION: &[u8] = b"headline = 'Second opinion'\nstart = 'change'\n[tasks.change]\nexecutor = 'change'\nproducer = 'build'\n[tasks.build]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n";
const BUILD_PATH: &[u8] = b".temper/charters/implementer.md";
const BUILD: &[u8] = b"+++\nsettings = 'implementer'\n+++\nBuild what is asked.\n";

#[test]
fn a_removed_exit_refuses_the_accept_and_the_offer_stands() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Fix a typo in the docs").file("chat.txt", "Checked edit"));
    d.next(Who::Charter("chat"), Act::Offer { way: "goal", title: "The chat's goal" });
    d.run_until_quiet();
    d.add_way(&[
        (b".temper/ways.toml", WAYS),
        (b".temper/ways/second-opinion.toml", SECOND_OPINION),
        (BUILD_PATH, BUILD),
    ]);
    let refusal = d.try_accept_offer(chat, 1).expect_err("the goal exit is gone");
    assert!(refusal.starts_with("goal is no longer an exit"), "the words name the exit: {refusal}");
    assert_eq!(d.offers(chat).len(), 1, "the offer stands");
    assert_eq!(d.try_accept_offer(chat, 1), Err(refusal), "a second accept is refused alike");
    d.run_until_quiet();
    assert_eq!(d.file(b"main", b"chat.txt"), None, "nothing landed");
}
