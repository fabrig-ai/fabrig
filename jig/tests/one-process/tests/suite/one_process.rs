use jig_one_process_world::{fixtures, world};
use skein_world::domain::Verdict;

#[test]
fn a_person_s_chat_is_answered_by_the_in_process_worker() {
    let mut settings = fixtures::calm(fixtures::SEED);
    settings.chat = fixtures::Chat::Drawn;
    let outcome = world::run(settings, fixtures::one_person_chat(b"Hello"));
    assert_eq!(outcome.verdict, Verdict::Passed);
    assert_eq!(outcome.chats_made, 1);
    assert_eq!(outcome.runs_answered, 1);
}

#[test]
fn a_delegate_s_withheld_wait_is_answered_after_parking_on_nothing() {
    let mut settings = fixtures::calm(fixtures::SEED);
    settings.chat = fixtures::Chat::DelegateWait;
    let outcome = world::run(settings, fixtures::one_person_chat(b"Hello"));
    assert_eq!(outcome.verdict, Verdict::Passed);
    assert_eq!(outcome.chats_made, 1);
    // The delegate has a judged result. The referee separately checks that the
    // chat's accepted report became a durable parked terminal for its attempt.
    assert_eq!(outcome.runs_answered, 1);
    assert!(outcome.drained);
}

#[test]
fn a_signal_mid_run_drains_then_ends_the_worker_with_nothing_waiting() {
    let outcome = world::drain_mid_run(fixtures::calm(fixtures::SEED), false);
    assert_eq!(outcome.verdict, Verdict::Passed);
    assert!(outcome.drained);
    assert_eq!(outcome.chats_made, 1);
    assert_eq!(outcome.runs_answered, 0);
}

#[test]
fn a_drained_stop_interrupts_the_worker_s_claims_and_spends_no_try() {
    let outcome = world::drain_mid_run(fixtures::calm(fixtures::SEED), true);
    assert_eq!(outcome.verdict, Verdict::Passed);
    assert!(outcome.drained);
    assert_eq!(outcome.claims_interrupted_at_stop, 1);
    assert_eq!(outcome.claims_settled_at_restart, 0);
    assert_eq!(outcome.lost_tries, 0);
}

#[test]
fn a_kill_before_a_commit_loses_nothing_a_person_saw() {
    // Cut after chat admission is durable, before preparation saves the first attempt or any turn commits.
    const BEFORE_TURN_COMMIT: u32 = 177;
    let outcome = crash(skein_world::Cut::Kill, BEFORE_TURN_COMMIT);
    assert_eq!(outcome.verdict, Verdict::Passed);
    assert_eq!(outcome.restarts, 1);
    assert!(outcome.drained);
}
#[test]
fn a_cold_chat_takes_its_identity_from_the_first_durable_claim() {
    // Cut once with an unclaimed reservation, and once after claim 1 has started and kept a turn.
    // The agent pipe referee requires conversation 2 in the first case and conversation 1 in the second.
    for (before, settled) in [(192, 0), (289, 1)] {
        let outcome = world::crash(fixtures::calm(1), skein_world::Cut::Kill, before);
        assert_eq!(outcome.verdict, Verdict::Passed, "kill before {before}");
        assert_eq!(outcome.restarts, 1, "kill before {before}");
        assert_eq!(outcome.claims_settled_at_restart, settled, "kill before {before}");
        assert!(outcome.drained, "kill before {before}");
    }
}

#[test]
fn a_power_loss_mid_run_restarts_and_adopts_nothing_from_the_dead_worker() {
    // Submission 289 cuts after the first durable turn.
    const AFTER_FIRST_TURN: u32 = 289;
    let outcome = crash(skein_world::Cut::PowerLoss, AFTER_FIRST_TURN);
    assert_eq!(outcome.verdict, Verdict::Passed);
    assert_eq!(outcome.restarts, 1);
    assert!(outcome.first_turn_survived_cut, "{outcome:?}");
    assert_eq!(outcome.claims_settled_at_restart, 1, "{outcome:?}");
    assert!(outcome.drained);
}

fn crash(cut: skein_world::Cut, before: u32) -> world::Outcome {
    world::crash(fixtures::calm(fixtures::SEED), cut, before)
}

#[test]
fn an_open_text_reply_parks_after_one_call() {
    let chat = text_chat(fixtures::Chat::OpenText);
    assert_eq!(chat.calls, 1);
    assert_eq!(chat.reply, fixtures::TEXT);
    assert_eq!(chat.last_reply, 1);
    assert_eq!(chat.phase, jig_domain_tasks::Phase::Active(jig_domain_tasks::Active::Idle));
    assert_eq!(chat.tries, jig_domain_tasks::Tries::NONE);
    assert!(chat.idle_elapsed);
    assert_eq!(chat.claims, 1);
    assert_eq!(chat.mode, Some(smith_charter::Mode::Open));
}

#[test]
fn a_finite_text_reply_fails_as_a_run_and_retries() {
    let chat = text_chat(fixtures::Chat::FiniteText);
    assert_eq!(chat.reply, [fixtures::TEXT, fixtures::TEXT].concat());
    assert_eq!(chat.last_reply, 2);
    assert_eq!(chat.calls, 2, "initial completion and one unfinished nudge");
    assert_eq!(chat.tries.run, 1);
    assert_eq!(chat.tries.invalid, 0);
    assert!(matches!(chat.phase, jig_domain_tasks::Phase::Active(jig_domain_tasks::Active::BackingOff { .. })));
    assert_eq!(chat.claims, 2);
    assert_eq!(chat.mode, Some(smith_charter::Mode::Finite));
}

fn text_chat(chat: fixtures::Chat) -> jig_one_process_world::referee::ChatOutcome {
    let mut settings = fixtures::calm(fixtures::SEED);
    settings.chat = chat;
    let outcome = world::run(settings, Box::new([jig_one_process_world::Script::start_chat(b"Hello")]));
    assert_eq!(outcome.verdict, Verdict::Passed);
    outcome.chat.expect("text scenario evidence")
}

#[test]
fn the_accounts_driver_waits_for_the_mark() {
    let outcome = world::accounts_mark_gate(fixtures::calm(fixtures::SEED));
    assert_eq!(outcome.verdict, Verdict::Passed);
    assert!(outcome.mark_gate_checked);
    assert!(outcome.drained);
}
