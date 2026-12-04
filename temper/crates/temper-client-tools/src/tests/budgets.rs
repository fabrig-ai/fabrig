//! The deployment switch's live read and keyed act (temper/docs/design/client/ctl/tools-reads.md, 1;
//! temper/docs/design/client/ctl/tools-acts.md, 1).
use super::fixtures as f;
use crate::jig;
use jig_client::contract as c;

const SWITCH_CASES: &[(c::Budgets, &str, &[u8], &[u8])] = &[
    (c::Budgets::Off, "off", b"budgets off\n", br#"{"budgets":"off"}"#),
    (c::Budgets::On, "on", b"budgets on\n", br#"{"budgets":"on"}"#),
];
const KEY: &str = "switch-budgets";

#[test]
fn deployment_budgets_reads_the_live_me_without_a_request() {
    let mut root = f::signed_in(f::PARTY);
    for (budgets, _, text, json) in SWITCH_CASES {
        let mut me = f::me(f::PARTY);
        me.budgets = *budgets;
        me.deployment_role = None;
        root.deliver(c::Delivery::Me(Box::new(me)));
        for (words, expected) in
            [(&["deployment", "budgets"][..], *text), (&["deployment", "budgets", "--json"][..], *json)]
        {
            let call = root.submit(words);
            let printed = root.answer(call).expect("answered by the live frame");
            assert_eq!((printed.status, printed.stdout.as_ref()), (0, expected));
            assert!(printed.stderr.is_empty());
        }
        assert!(root.sends.is_empty());
        assert!(root.reads.is_empty() && root.family_reads.is_empty());
    }
}

#[test]
fn deployment_budgets_sets_each_state_under_its_key_and_prints_the_answer() {
    for (budgets, word, text, json) in SWITCH_CASES {
        for (as_json, expected) in [(false, *text), (true, *json)] {
            let mut me = f::me(f::PARTY);
            me.deployment_role = Some(c::HeldRole::Owner);
            me.budgets = if *budgets == c::Budgets::On { c::Budgets::Off } else { c::Budgets::On };
            let mut root = f::choice_root(me);
            let call = f::call(&["deployment", "budgets", word, "--key", KEY]);
            let number = root.submit_prepared(call, as_json, None);
            assert_eq!(f::act_ask(&root, number), &c::Ask::SetBudgets(c::SetBudgets { budgets: *budgets }));
            assert_eq!(root.sent_name(number), Some(f::named(KEY)));
            assert!(root.answer(number).is_none());
            root.done(number, c::Outcome::BudgetsSet(c::OutcomeBudgetsSet { budgets: *budgets }));
            let printed = root.answer(number).expect("answered by jig, not by the live frame");
            assert_eq!((printed.status, printed.stdout.as_ref()), (0, expected));
            assert!(printed.stderr.is_empty());
        }
    }
}

#[test]
fn deployment_budgets_refuses_other_words_and_requires_a_key_only_to_set() {
    assert_eq!(
        f::parse(&["deployment", "budgets", "toggle", "--key", KEY]),
        Err(jig::argv::Usage::Kind { tool: jig::rows::SET_BUDGETS_AT, form: 0, argument: 0 }),
    );
    assert_eq!(f::parse(&["deployment", "budgets", "off"]), Err(jig::argv::Usage::Key));
    f::parse(&["deployment", "budgets", "--key", KEY]).expect_err("the read does not accept a key");
    assert_eq!(
        f::from_json(br#"{"tool":"deployment budgets","arguments":{"budgets":"off","key":"switch-budgets"}}"#),
        f::call(&["deployment", "budgets", "off", "--key", KEY]),
    );
    assert_eq!(f::from_json(br#"{"tool":"deployment budgets","arguments":{}}"#), f::call(&["deployment", "budgets"]),);
}

#[test]
fn deployment_budgets_role_refusal_exits_two_with_jigs_words() {
    let mut me = f::me(f::PARTY);
    me.deployment_role = None;
    let mut root = f::choice_root(me);
    let call = root.submit(&["deployment", "budgets", "off", "--key", KEY]);
    root.answered(call, c::Answer::Refused { refusal: c::Refusal::Role { held: None }, at: None });
    let printed = root.answer(call).expect("jig refusal");
    assert_eq!(printed.status, 2);
    assert_eq!(printed.stderr.as_ref(), b"deployment budgets: The held role does not permit this action\n");
    assert!(printed.stdout.is_empty());
}
