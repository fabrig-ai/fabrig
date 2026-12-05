//! run-world message terminals and positive-first mutations.
//! Contract: smith/docs/design/domain/run-messages.md, section 1, and smith/docs/design/domain/run.md, section 12.
mod mid_work;

use skein_lib::{Time, Token};
use skein_world::domain::Verdict;
use smith_run_world::{
    Settings, World,
    messages_referee::{Seen, judge},
};

fn message_settings(seed: u64) -> Settings {
    let mut settings = Settings::calm(seed);
    settings.host.jobs = 1;
    settings.host.turns_min = 8;
    settings.host.turns_max = 8;
    settings.partner.yields = 1000;
    settings
}

fn observed() -> Vec<(Time, Token, Seen)> {
    let settings = message_settings(917);
    let mut world = World::new(settings);
    world.inject_messages(1000);
    world.run(100_000);
    let seen = world.message_seen().to_vec();
    assert!(seen.iter().any(|(_, _, seen)| matches!(seen, Seen::Read { .. })));
    assert!(seen.iter().any(|(_, _, seen)| matches!(seen, Seen::Unread { .. })));
    assert!(judge(&seen).iter().all(|verdict| *verdict == Verdict::Passed));
    seen
}

#[derive(Debug)]
enum Mutation {
    MissingRead,
    DuplicateRead,
    ForeignFence,
    ForeignAnswer,
}

#[test]
fn every_accepted_message_has_one_terminal_and_the_answer_retains_its_told_fence() {
    let good = observed();
    for change in [Mutation::MissingRead, Mutation::DuplicateRead, Mutation::ForeignFence, Mutation::ForeignAnswer] {
        let mut bad = good.clone();
        let terminal = bad.iter().position(|(_, _, seen)| matches!(seen, Seen::Read { .. })).expect("read");
        match change {
            Mutation::MissingRead => {
                bad.remove(terminal);
            }
            Mutation::DuplicateRead => {
                bad.insert(terminal, bad[terminal]);
            }
            Mutation::ForeignFence => {
                let (_, _, fence) = bad
                    .iter_mut()
                    .find(|(_, _, seen)| matches!(seen, Seen::Fence { read: Some(_) }))
                    .expect("told fence");
                *fence = Seen::Fence { read: Some(Token::new(0)) };
            }
            Mutation::ForeignAnswer => {
                let (_, _, answer) =
                    bad.iter_mut().find(|(_, _, seen)| matches!(seen, Seen::Answer { .. })).expect("answer");
                *answer = Seen::Answer { read: Some(Token::new(0)) };
            }
        }
        assert!(judge(&bad).iter().any(|verdict| matches!(verdict, Verdict::Failed(_))), "mutation {change:?}");
    }
}

#[test]
fn a_start_carrying_messages_opens_on_the_briefs_instruction_then_the_messages_in_order() {
    let settings = message_settings(918);
    let mut world = World::new(settings);
    world.carry_messages(Box::new([
        smith_domain_run::Message {
            finish_requested: false,
            name: Token::new(99),
            label: b"person".as_slice().into(),
            text: b"first".as_slice().into(),
        },
        smith_domain_run::Message {
            finish_requested: false,
            name: Token::new(0),
            label: b"person".as_slice().into(),
            text: b"second".as_slice().into(),
        },
    ]));
    world.run(100_000);
    assert_eq!(
        world.opening_prompts()[0].as_ref(),
        b"Begin the work your brief describes.\n\nperson: first\n\nperson: second"
    );
    let read: Vec<_> = world
        .message_seen()
        .iter()
        .filter_map(|(_, _, seen)| if let Seen::Read { name } = seen { Some(*name) } else { None })
        .collect();
    assert_eq!(read, [Token::new(99), Token::new(0)]);
    assert!(judge(world.message_seen()).iter().all(|verdict| *verdict == Verdict::Passed));
}

#[test]
fn an_empty_brief_without_wait_opens_on_its_instructions() {
    let settings = message_settings(919);
    let mut world = World::new(settings);
    world.empty_brief(false);
    world.run(100_000);
    assert_eq!(world.opening_prompts()[0].as_ref(), b"Begin the work your instructions describe.");
}

#[test]
fn an_empty_brief_parks_at_idle_wall_or_zero_waiting_without_opening() {
    use skein_lib::Duration;
    use skein_world::domain::Span;
    for (idle, wall) in [(7, 30), (30, 7), (0, 30)] {
        let mut settings = Settings::calm(920 + idle);
        settings.host.jobs = 1;
        settings.host.writable = 0;
        settings.host.changes = 0;
        settings.host.verdicts = 1000;
        settings.host.time = Span { min: Duration::from_secs(wall), max: Duration::from_secs(wall) };
        settings.network = Span::millis(0, 0);
        settings.hop = Span::millis(0, 0);
        settings.checkout.io = Span::millis(0, 0);
        let mut world = World::new(settings);
        world.empty_brief(true);
        world.waiting_time(Duration::from_secs(idle));
        world.run(100_000);
        assert_eq!((world.opening_prompts()).len(), 0);
        let answers: Vec<_> = world.answers().map(|answer| answer.expect("one terminal")).collect();
        assert!(
            matches!(answers.as_slice(), [smith_domain_run::Answer::Parked { budget: None, spent, turns: 0 }] if *spent == smith_domain_run::Spend::ZERO)
        );
    }
}

#[test]
fn an_empty_brief_opens_on_the_first_message_after_its_seen_awaiting_notice() {
    let settings = message_settings(921);
    let mut world = World::new(settings);
    world.empty_brief(true);
    world.message_when_awaiting(smith_domain_run::Message {
        finish_requested: false,
        name: Token::new(0),
        label: b"person".as_slice().into(),
        text: b"first work".as_slice().into(),
    });
    world.run(100_000);
    assert_eq!(world.opening_prompts()[0].as_ref(), b"person: first work");
    assert_eq!(world.stats().opens, 1);
    assert!(
        world.message_seen().iter().any(|(_, _, seen)| matches!(seen, Seen::Read { name } if *name == Token::new(0)))
    );
    assert!(judge(world.message_seen()).iter().all(|verdict| *verdict == Verdict::Passed));
}

#[test]
fn a_finish_crossing_queued_messages_offers_them_before_another_completion() {
    let mut settings = Settings::calm(925);
    settings.host.jobs = 1;
    settings.host.changes = 0;
    settings.host.reports = 1000;
    settings.host.turns_min = 8;
    settings.host.turns_max = 8;
    settings.partner.finishes = 1000;
    settings.partner.reports = 1000;
    settings.partner.changes = 0;
    let mut world = World::new(settings);
    world.inject_messages(1000);
    world.run(100_000);
    assert!(world.stats().partner.crossed_finishes > 0);
    assert!(world.message_seen().iter().any(|(_, _, seen)| matches!(seen, Seen::Read { .. })));
    assert!(judge(world.message_seen()).iter().all(|verdict| *verdict == Verdict::Passed));
}

#[test]
fn finite_conversation_parks_after_its_text_reply_or_reads_the_queued_message_first() {
    for crossing in [false, true] {
        let mut settings = message_settings(919);
        settings.partner.turn = smith_run_world::Span::millis(100, 100);
        settings.partner.odd_stops = 0;
        settings.partner.finishes = 0;
        settings.partner.yields = 1000;
        let mut world = World::new(settings);
        world.finite_conversations(crossing);
        world.waiting_time(skein_lib::Duration::ZERO);
        world.run(100_000);
        let answers: Vec<_> = world.answers().flatten().collect();
        let [smith_domain_run::Answer::Parked { turns, .. }] = answers.as_slice() else {
            panic!("one parked answer: {answers:?}")
        };
        assert_eq!(*turns, 1 + u32::from(crossing));
        assert_eq!(world.stats().partner.yields, *turns);
        if crossing {
            assert!(
                world
                    .message_seen()
                    .iter()
                    .any(|(_, _, seen)| matches!(seen, Seen::Read { name } if *name == Token::new(u64::MAX)))
            );
        } else {
            assert_eq!(world.stats().partner.nudged, 0);
        }
        assert!(judge(world.message_seen()).iter().all(|verdict| *verdict == Verdict::Passed));
    }
}
