//! Accept a chat offer through the keyed command, with the engine's answers.
use super::fixtures as f;
use jig_client::{self as client, contract as c};
use skein_lib::List;
use temper_client_protocol_wire::{self as wire, v1 as w};

fn request_bytes(ask: &client::Ask) -> &[u8] {
    let client::Ask::Family { record, .. } = ask else { panic!("forge request") };
    &record.bytes
}
fn usage(words: &[&str], expected: &str) {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit(words);
    let printed = root.answer(call).expect("local usage");
    assert_eq!((printed.status, printed.stderr.as_ref()), (1, expected.as_bytes()));
    assert!(printed.stdout.is_empty());
    assert!(root.nothing_sent());
}
#[test]
fn branch_landing_has_no_separate_command_or_destination_override() {
    f::parse(&[
        "change",
        "open",
        "--project",
        "shop",
        "--branch",
        "docs/x",
        "--title",
        "Fix",
        "--as-allowed",
        "--key",
        "old",
    ])
    .expect_err("the separate command is retired");
    f::parse(&["work", "start", "--project", "shop", "--from", "docs/x", "--into", "release", "--as-allowed", "Fix"])
        .expect_err("--into must name a task");
    for group in ["change", "work"] {
        let printed = f::selected_help(crate::help::selection(&f::call(&["help", group])).unwrap());
        assert!(skein_lib::bytes::find(&printed, b"change open").is_none());
        assert!(skein_lib::bytes::find(&printed, b"--into BRANCH").is_none());
    }
    let work = f::selected_help(crate::help::selection(&f::call(&["help", "work", "start"])).unwrap());
    assert!(skein_lib::bytes::find(&work, b"--into TASK").is_some());
    assert!(skein_lib::bytes::find(&work, b"--from BRANCH").is_some());
}

const ACCEPT: &[&str] = &["task", "accept", "5", "2", "--key", "accept-offer"];

#[test]
fn task_accept_sends_a_key_and_prints_the_change() {
    for (flag, budget) in [
        (&["--budget", "5.00"][..], w::OpenBudget::Amount(w::OpenAmount { amount: 500 })),
        (&["--as-allowed"][..], w::OpenBudget::AsAllowed),
    ] {
        let mut root = f::signed_in(f::PARTY);
        let call = root.submit(f::extended(ACCEPT, flag).as_slice());
        let ask = root.adoption_bytes(call);
        let bounds = temper_client_domain_forge::forge::wire_limits(&root.limits.domain.forge).unwrap();
        let request = wire::decode_requesting(request_bytes(ask), &bounds).unwrap().request;
        assert_eq!(request, w::Request::AcceptOffer(w::AcceptOffer { project: f::PROJECT, task: 5, offer: 2, budget }));
        assert_eq!(root.sent_name(call), Some(f::named("accept-offer")));
        root.adoption_answer(call, w::Outcome::OfferLanding(w::OfferLanding { task: 7 }));
        let reply = root.answer(call).unwrap();
        assert_eq!((reply.status, reply.stdout.as_ref()), (0, b"landing: task 7\n".as_slice()));
    }
}

#[test]
fn task_accept_prints_a_started_task_and_its_landing_dependency() {
    for (after, words, json) in [
        (None, "started: task 8\n", "{\"task\":8}\n"),
        (Some(7), "started: task 8, once change 7 lands\n", "{\"task\":8,\"after\":7}\n"),
    ] {
        for (with_json, expected) in [(false, words), (true, json)] {
            let mut root = f::signed_in(f::PARTY);
            let flags = if with_json { &["--budget", "30", "--json"][..] } else { &["--budget", "30"][..] };
            let call = root.submit(f::extended(ACCEPT, flags).as_slice());
            root.adoption_answer(
                call,
                w::Outcome::OfferStarted(w::OfferStarted { task: 8, after, goals: List::with_capacity(0) }),
            );
            let answer = root.answer(call).unwrap();
            assert_eq!((answer.status, answer.stdout.as_ref()), (0, expected.as_bytes()));
        }
    }
}

#[test]
fn task_accept_prints_the_milestone_and_ordered_goals() {
    for (json, expected) in [
        (false, "started: milestone 8, goals 9 11 12, once change 7 lands\n"),
        (true, "{\"task\":8,\"goals\":[9,11,12],\"after\":7}\n"),
    ] {
        let mut root = f::signed_in(f::PARTY);
        let flags = if json { &["--budget", "60", "--json"][..] } else { &["--budget", "60"][..] };
        let call = root.submit(f::extended(ACCEPT, flags).as_slice());
        root.adoption_answer(
            call,
            w::Outcome::OfferStarted(w::OfferStarted {
                task: 8,
                goals: List::from_boxed(Box::new([9, 11, 12])),
                after: Some(7),
            }),
        );
        let answer = root.answer(call).unwrap();
        assert_eq!((answer.status, answer.stdout.as_ref()), (0, expected.as_bytes()));
    }
}

#[test]
fn task_accept_requires_exactly_one_budget() {
    for flags in [&[][..], &["--budget", "5.00", "--as-allowed"][..]] {
        usage(f::extended(ACCEPT, flags).as_slice(), "task accept needs either --budget AMOUNT or --as-allowed\n");
    }
}

#[test]
fn task_accept_names_the_stock_replacement_for_hand_it_over() {
    let mut root = f::started(List::with_capacity(0));
    let mut me = f::me(f::PARTY);
    me.projects.get_mut(0).expect("the sole project").name = f::document_text(b"acme");
    root.deliver(c::Delivery::Me(Box::new(me)));
    let call = root.submit(&["task", "accept", "5", "3", "--as-allowed", "--key", "accept-offer"]);
    let reason = w::LandRefusal::WayNotExit(w::WayNotExit {
        way: b"hand-it-over".as_slice().into(),
        exits: List::from_boxed(Box::new([
            b"land".as_slice().into(),
            b"change".as_slice().into(),
            b"goal".as_slice().into(),
            b"milestone".as_slice().into(),
        ])),
        again: Some(4),
    });
    root.adoption_answer(call, w::Outcome::LandRefused(w::LandRefused { task: 5, offer: 3, reason }));
    let answer = root.answer(call).expect("the refusal prints");
    assert_eq!(answer.status, 2);
    assert_eq!(answer.stderr.as_ref(), b"way `hand-it-over` is no longer an exit in acme; its exits: land, change, goal, milestone; offer 4 stands for the same commit\n");
}

#[test]
fn task_accept_prints_its_ordered_refusal_vocabulary() {
    const CHANGE: u64 = 812;
    for (reason, words) in [
        (w::LandRefusal::NoCopy, "task 5 is no chat\n"),
        (w::LandRefusal::Ended, "task 5 has ended\n"),
        (w::LandRefusal::NotRequester(w::OfferRequester { person: 4 }), "only person 4 accepts task 5's offers\n"),
        (w::LandRefusal::NoOffer, "task 5 has made no offer 2\n"),
        (w::LandRefusal::Superseded(w::SupersededOffer { newest: 5 }), "offer 2 is superseded by offer 5\n"),
        (w::LandRefusal::Retired, "offer 2 is retired: its base moved\n"),
        (
            w::LandRefusal::Landing(w::OfferWork { task: CHANGE }),
            "offer 2 is already accepted: change 812 is landing\n",
        ),
        (w::LandRefusal::Landed, "offer 2 has landed\n"),
        (w::LandRefusal::NotLanded, "offer 2's change ended without landing\n"),
        (w::LandRefusal::Started(w::OfferWork { task: 8 }), "offer 2 started task 8\n"),
        (
            w::LandRefusal::DelegateNotAccepted,
            "offer 2 is a delegate exit's offer and isn't accepted by this build yet\n",
        ),
        (
            w::LandRefusal::Words(w::OfferRefusalWords {
                words: b"offer 2's goals need 60; --budget gives 40".as_slice().into(),
            }),
            "offer 2's goals need 60; --budget gives 40\n",
        ),
        (
            w::LandRefusal::Words(w::OfferRefusalWords {
                words: b"offer 2's goal `reads` was refused: budget needs 20; 19 left".as_slice().into(),
            }),
            "offer 2's goal `reads` was refused: budget needs 20; 19 left\n",
        ),
        (w::LandRefusal::Busy(w::CopyBusy { change: 7 }), "task 5's change 7 is still landing\n"),
        (
            w::LandRefusal::WayNotExit(w::WayNotExit {
                way: b"land".as_slice().into(),
                exits: List::from_boxed(Box::new([b"ship".as_slice().into()])),
                again: Some(3),
            }),
            "way `land` is no longer an exit in shop; its exits: ship; offer 3 stands for the same commit\n",
        ),
        (
            w::LandRefusal::RecipeChanged(w::RecipeChanged {
                way: b"land".as_slice().into(),
                offered_revision: 12,
                current_revision: 14,
                again: Some(3),
            }),
            "way `land` changed at revision 14 since offer 2 was made at revision 12; offer 3 stands for the same commit\n",
        ),
        (
            w::LandRefusal::WayNotExit(w::WayNotExit {
                way: b"land".as_slice().into(),
                exits: List::with_capacity(0),
                again: None,
            }),
            "way `land` is no longer an exit in shop; its exits: none\n",
        ),
    ] {
        let mut root = f::signed_in(f::PARTY);
        let call = root.submit(f::extended(ACCEPT, &["--as-allowed"]).as_slice());
        root.adoption_answer(call, w::Outcome::LandRefused(w::LandRefused { task: 5, offer: 2, reason }));
        let answer = root.answer(call).unwrap();
        assert_eq!((answer.status, answer.stderr.as_ref()), (2, words.as_bytes()));
    }
}
