use super::*;

fn survey_limits(tool_payload: u32) -> Limits {
    crate::derive(&crate::Derivation {
        conversations: LIMITS.conversations,
        calls_per_response: LIMITS.calls,
        inbox: LIMITS.messages,
        max_waiting: LIMITS.waiting,
        max_turns: LIMITS.budget.turns,
        max_spend: LIMITS.budget.spend,
        max_time: LIMITS.budget.time,
        check_timeout: LIMITS.check_timeout,
        wrap_up: LIMITS.wrap_up,
        sections: LIMITS.brief_sections,
        host_tools: LIMITS.host_tools,
        verdicts: LIMITS.verdicts,
        guide: LIMITS.guide_bytes,
        shell_tail: LIMITS.check_tail,
        tool_payload,
        tool_deadline: LIMITS.host_timeout_max,
        host: LIMITS.host_part,
        offer: u64::from(LIMITS.offer_bytes),
        message: LIMITS.message_bytes,
        room: LIMITS.room,
        compaction_threshold: LIMITS.compaction_threshold,
        compaction_material: LIMITS.compaction_material,
        effort_bytes: LIMITS.effort_bytes,
        schema_costs: LIMITS.schema_costs,
    })
    .expect("survey declarations derive")
}

#[test]
fn derived_child_answer_allowance_preserves_a_survey() {
    const PAYLOAD: u32 = 16_384;
    const RECORDED_SURVEY: usize = 1_047;
    const LARGER_SURVEY: usize = 8_192;
    const AT_ALLOWANCE: usize = 16_384;
    const OVER_ALLOWANCE: usize = 16_385;
    const FINAL_SENTENCE: &str = "The survey ends here: café.";
    for (length, kept, omitted) in [
        (RECORDED_SURVEY, RECORDED_SURVEY, 0),
        (LARGER_SURVEY, LARGER_SURVEY, 0),
        (AT_ALLOWANCE, AT_ALLOWANCE, 0),
        (OVER_ALLOWANCE, AT_ALLOWANCE, 1),
    ] {
        let mut harness = Harness::new(survey_limits(PAYLOAD));
        let (_, main) = harness.running_on(1, 100, agents());
        let (child, opening) = harness.child(main, 7, families(true, false, false), 101);
        let mut survey = "s".repeat(length - FINAL_SENTENCE.len());
        survey.push_str(FINAL_SENTENCE);
        let survey = survey.into_bytes();
        drop(harness.step(Event::Used { conversation: child, spend: spend(50) }));
        assert_eq!(
            harness
                .step(Event::Yielded { held: None, conversation: child, stop: Stop::EndTurn, text: bytes(&survey) })
                .as_ref(),
            &[Request::Close { peer: Token::new(101) }]
        );
        let requests = harness.step(ended(child, End::Closed, spend(50)));
        let [Request::Return { call, result: Returned::Answered { text, cut, stop, used, left }, spent }] =
            requests.as_ref()
        else {
            panic!("one settled survey answer: {requests:?}");
        };
        assert_eq!(text.len(), kept, "survey answer retained bytes");
        assert_eq!(text.as_ref(), &survey[..kept]);
        assert_eq!((*cut, *stop, *call, *spent), (omitted, Stop::EndTurn, Token::new(7), 50));
        assert_eq!(*used, crate::facts::Used { turns: 1, time: Duration::ZERO, spend: 50 });
        assert_eq!(*left, Budget { turns: 9, spend: 9_950, ..BUDGET });
        assert!(skein_lib::bytes::find(&opening.system, b"16384").is_some(), "advertised answer cap");
        assert!(harness.step(ended(child, End::Closed, spend(50))).is_empty(), "survey settles once");
        harness.domain.reclaim();
        assert_eq!((harness.domain.conversations(), harness.domain.calls()), (1, 0));
    }
}

#[test]
fn a_child_closed_after_its_last_charge_tells_the_budget_of_its_return() {
    let mut harness = Harness::new(LIMITS);
    let (_, main) = harness.running_on(1, 100, agents());
    let (child, _) = harness.child(main, 7, families(true, false, false), 101);
    drop(harness.step(Event::Used { conversation: child, spend: spend(50) }));
    drop(harness.step(Event::Yielded { held: None, conversation: child, stop: Stop::EndTurn, text: bytes(b"Found.") }));
    harness.after(Duration::from_nanos(2_000_000_500));
    let requests = harness.step(ended(child, End::Closed, spend(50)));
    let [Request::Return { result: Returned::Answered { left, .. }, .. }] = &*requests else {
        panic!("expected the child's answer, got {requests:?}");
    };
    assert_eq!(*left, Budget { turns: 9, spend: 9_950, time: Duration::from_millis(597_999) });
    let mut told = List::with_capacity(2);
    for fact in &facts(&mut harness) {
        if let Fact::Budget { standing, call: Some(call), .. } = fact {
            told.push((*call, standing.time)).expect("two slots admit any duplicate");
        }
    }
    assert_eq!(told.as_slice(), &[(Token::new(7), Duration::from_millis(2_001))], "one snapshot names the call");
}

#[test]
fn a_childs_return_delivers_one_budget_even_with_its_stage_change() {
    let mut harness = Harness::new(LIMITS);
    let mut charter = agents();
    charter.reserve.turns = 2;
    let (_, main) = harness.running_on(1, 100, charter);
    let (child, _) = harness.child(main, 7, families(true, false, false), 101);
    drop(harness.step(Event::Yielded { held: None, conversation: child, stop: Stop::EndTurn, text: bytes(b"Found.") }));
    drop(facts(&mut harness));
    drop(harness.step(Event::Ended {
        conversation: child,
        end: End::Closed,
        spend: Spend { turns: 8, ..spend(50) },
        detail: Box::default(),
    }));
    let mut snapshots = List::with_capacity(2);
    for fact in &facts(&mut harness) {
        if let Fact::Budget { standing, call, .. } = fact {
            snapshots.push((standing.stage, *call)).expect("two slots admit any duplicate");
        }
    }
    assert_eq!(snapshots.as_slice(), &[(crate::Stage::WindDown, Some(Token::new(7)))]);
}

#[test]
fn a_sub_agent_answers_with_its_last_message_once_it_has_ended() {
    for (yielded, kept, cut) in [
        (b"The parser is in src/parse.rs.".as_slice(), b"The parser is in".as_slice(), 14),
        ("The parser is aé in src.".as_bytes(), b"The parser is a".as_slice(), 10),
    ] {
        let mut harness = Harness::new(LIMITS);
        let (_, main) = harness.running_on(1, 100, agents());
        drop(harness.step(Event::Used { conversation: main, spend: spend(100) }));
        let (child, opening) = harness.child(main, 7, families(true, false, false), 101);
        assert_eq!(
            (&opening.llm, opening.finish, opening.families),
            (&agents().llm, false, families(true, false, false))
        );
        let left = Budget { turns: BUDGET.turns - 1, spend: BUDGET.spend - 100, ..BUDGET };
        assert_eq!(opening.budget, left, "its share is what the run has left");
        assert!(opening.system.starts_with(b"Find the parser."), "its brief is its asker's");
        drop(harness.step(Event::Used { conversation: child, spend: spend(50) }));
        let yielded = Event::Yielded { held: None, conversation: child, stop: Stop::EndTurn, text: bytes(yielded) };
        assert_eq!(
            &*harness.step(yielded),
            &[Request::Close { peer: Token::new(101) }],
            "a sub-agent that yields is done"
        );
        let requests = harness.step(ended(child, End::Closed, spend(50)));
        let answer = Returned::Answered {
            text: bytes(kept),
            cut,
            stop: Stop::EndTurn,
            used: crate::facts::Used { turns: 1, time: Duration::ZERO, spend: 50 },
            left: Budget { turns: 8, spend: 9850, ..BUDGET },
        };
        assert_eq!(
            &*requests,
            &[Request::Return { call: Token::new(7), result: answer, spent: 50 }],
            "its answer is cut at the limit and carries the exact priced subtree bill"
        );
        harness.domain.reclaim();
        assert_eq!((harness.domain.conversations(), harness.domain.calls()), (1, 0));
        let mut returned = 0_u32;
        while let Some(fact) = harness.pop_fact() {
            if let crate::facts::FactKind::Returned { call, result: Return::Answered { cut: omitted, .. }, .. } =
                fact.kind
                && call == Token::new(7)
            {
                assert_eq!(omitted, cut, "child cap omission");
                returned += 1;
            }
        }
        assert_eq!(returned, 1, "the child cap reaches its fact once");
    }
}

#[test]
fn writing_children_hold_the_lease_until_their_seen_end_even_after_withdrawal() {
    for tools in
        [Tools { inspect: true, modify: true, shell: false }, Tools { inspect: true, modify: false, shell: true }]
    {
        let mut harness = Harness::new(LIMITS);
        let mut charter = agents();
        charter.grants.tools.modify = true;
        let (run, main) = harness.running_on(1, 100, charter);
        let run = skein_lib::Id::from_token(run);
        assert_eq!(harness.domain.runs.get(run).unwrap().lease, crate::lease::Lease::Free);
        let (child, _) = harness.child(main, 7, crate::charter::Families { tools, agents: false }, 101);
        let call = harness.domain.calls.find(skein_lib::Id::from_token(main), Token::new(7)).unwrap();
        let held = crate::lease::Lease::Child { call };
        assert_eq!(harness.domain.runs.get(run).unwrap().lease, held);
        assert_eq!(
            harness.step(Event::Withdraw { conversation: main, call: Token::new(7) }).as_ref(),
            &[Request::Close { peer: Token::new(101) }]
        );
        assert_eq!(harness.domain.runs.get(run).unwrap().lease, held);
        assert_eq!(harness.step(ended(child, End::Closed, Spend::ZERO)).len(), 1);
        assert_eq!(harness.domain.runs.get(run).unwrap().lease, crate::lease::Lease::Free);
    }
}

#[test]
fn inspect_only_children_keep_the_lease_free_while_their_calls_overlap() {
    let mut harness = Harness::new(LIMITS);
    let (run, main) = harness.running_on(1, 100, agents());
    let run = skein_lib::Id::from_token(run);
    let (first, _) = harness.child(main, 7, families(true, false, false), 101);
    let (second, _) = harness.child(main, 8, families(true, false, false), 102);
    assert_eq!(harness.domain.calls(), 2);
    assert_eq!(harness.domain.runs.get(run).unwrap().lease, crate::lease::Lease::Free);
    for child in [second, first] {
        drop(harness.step(Event::Yielded {
            held: None,
            conversation: child,
            stop: Stop::EndTurn,
            text: bytes(b"found"),
        }));
        drop(harness.step(ended(child, End::Closed, Spend::ZERO)));
        assert_eq!(harness.domain.runs.get(run).unwrap().lease, crate::lease::Lease::Free);
    }
}

#[test]
fn simultaneous_sessions_reserve_one_run_budget_and_return_unused_credit() {
    let mut harness = Harness::new(LIMITS);
    let (_, main) = harness.running_on(1, 100, agents());
    let (child, _) = harness.child(main, 7, families(true, false, false), 101);
    let first = Token::new(801);
    let second = Token::new(802);

    assert_eq!(crate::reserve(&mut harness.domain, main, first, crate::Most::Bounded(6_000)), Ok(()));
    assert_eq!(crate::reserve(&mut harness.domain, child, second, crate::Most::Bounded(5_000)), Err(Exhausted::Spend));
    assert!(crate::settle_reservation(&mut harness.domain, main, first, 2_000));
    drop(harness.step(Event::Priced { conversation: main, own_spent: 2_000, subtree_spent: 2_000 }));
    assert_eq!(crate::reserve(&mut harness.domain, child, second, crate::Most::Bounded(5_000)), Ok(()));
    assert!(!crate::settle_reservation(&mut harness.domain, child, second, 5_001));
    assert_eq!(crate::reserve(&mut harness.domain, child, Token::new(803), crate::Most::Bounded(8_000)), Ok(()));
}

#[test]
fn a_sub_agent_runs_on_the_llm_named_for_it_among_the_charters() {
    let mut harness = Harness::new(LIMITS);
    let (_, main) = harness.running_on(1, 100, agents());
    let requests = harness.step(ask(main, 7, families(true, false, false), Some(bytes(b"model-b")), None));
    let [Request::Open { opening, .. }] = &*requests else { panic!("expected the sub-agent to open") };
    assert_eq!(&opening.llm, &agents().models[0]);
    let share = crate::Share { turns: Some(2), time: Some(Duration::from_secs(30)) };
    let requests = harness.step(ask(main, 8, families(true, false, false), None, Some(share)));
    let [Request::Open { opening, .. }] = &*requests else { panic!("expected the sub-agent to open") };
    let budget = Budget { turns: 2, spend: BUDGET.spend, time: Duration::from_secs(30) };
    assert_eq!(opening.budget, budget, "a share asked for, no larger than what is left");
}

#[test]
fn a_child_with_no_requested_share_gets_only_the_ordinary_pool() {
    let mut harness = Harness::new(LIMITS);
    let mut charter = agents();
    charter.reserve = crate::charter::Reserve { turns: 2, time: Duration::from_secs(60) };
    let (_, main) = harness.running_on(1, 100, charter);
    drop(harness.step(Event::Used { conversation: main, spend: spend(100) }));
    let (_, opening) = harness.child(main, 7, families(true, false, false), 101);
    assert_eq!(opening.budget, Budget { turns: 7, spend: BUDGET.spend - 102, time: Duration::from_secs(540) });
}

#[test]
fn asked_child_parts_are_clamped_independently_and_name_the_cause() {
    use crate::{Granted, Set, Share};

    let mut charter = agents();
    charter.reserve = crate::charter::Reserve { turns: 2, time: Duration::from_secs(60) };
    let ordinary = Duration::from_secs(540);
    for (asked, call_left, turns, time, turns_set, time_set) in [
        (Share::UNASKED, ordinary, 8, ordinary, Set::Pool, Set::Pool),
        (
            Share { turns: Some(3), time: Some(Duration::from_secs(4)) },
            ordinary,
            3,
            Duration::from_secs(4),
            Set::Asked,
            Set::Asked,
        ),
        (Share { turns: Some(8), time: Some(ordinary) }, ordinary, 8, ordinary, Set::Asked, Set::Asked),
        (Share { turns: Some(u32::MAX), time: Some(BUDGET.time) }, ordinary, 8, ordinary, Set::Reserve, Set::Reserve),
        (Share { turns: Some(3), time: None }, ordinary, 3, ordinary, Set::Asked, Set::Pool),
        (
            Share { turns: None, time: Some(Duration::from_secs(4)) },
            ordinary,
            8,
            Duration::from_secs(4),
            Set::Pool,
            Set::Asked,
        ),
        (Share::UNASKED, Duration::from_secs(1), 8, Duration::from_secs(1), Set::Pool, Set::Deadline),
        (
            Share { turns: Some(3), time: Some(Duration::from_secs(4)) },
            Duration::from_secs(1),
            3,
            Duration::from_secs(1),
            Set::Asked,
            Set::Deadline,
        ),
    ] {
        let plan = crate::agent::plan(
            &charter,
            crate::agent::Means { spent: Spend::ZERO, left: BUDGET.time, call_left },
            families(true, false, false),
            asked,
        )
        .expect("positive ordinary pool");
        assert_eq!(plan.granted, Granted { turns, time, spend: BUDGET.spend - 2, turns_set, time_set });
        assert_eq!(plan.budget, Budget { turns, time, spend: BUDGET.spend - 2 });
    }
}

#[test]
fn the_entrance_names_a_reserve_that_its_budget_cannot_hold() {
    for (reserve, part) in [
        (crate::charter::Reserve { turns: BUDGET.turns, time: Duration::ZERO }, crate::Part::Turns),
        (crate::charter::Reserve { turns: 0, time: BUDGET.time }, crate::Part::Time),
    ] {
        let mut charter = charter();
        charter.reserve = reserve;
        assert_eq!(
            answered(Harness::new(LIMITS).start(7, charter)),
            (7, Answer::Refused(Refusal::Invalid(Invalid::Budget(crate::BudgetRefusal::Reserve(part)))))
        );
    }
}

#[test]
fn change_contracts_reserve_the_checks_and_other_contracts_need_no_check_allowance() {
    let mut policy = coding();
    let reserve = Duration::from_nanos(LIMITS.check_timeout.as_nanos() - 1_000_000);
    policy.reserve.time = reserve;
    assert_eq!(
        answered(Harness::new(LIMITS).start(7, policy)),
        (
            7,
            Answer::Refused(Refusal::Invalid(Invalid::Budget(crate::BudgetRefusal::Checks {
                reserve,
                checks: LIMITS.check_timeout
            })))
        )
    );
    let equal = Harness::new(LIMITS).start(7, coding());
    let [Request::Admitted { .. }, ..] = equal.as_ref() else { panic!("equal checks reserve: {equal:?}") };
    let mut policy = charter();
    policy.reserve.time = Duration::from_millis(1);
    let report = Harness::new(LIMITS).start(7, policy);
    let [Request::Admitted { .. }, ..] = report.as_ref() else { panic!("report reserve: {report:?}") };
}

#[test]
fn pending_children_cannot_reserve_the_same_last_ordinary_turn() {
    let mut harness = Harness::new(LIMITS);
    let mut charter = agents();
    charter.budget.turns = 3;
    charter.reserve = crate::charter::Reserve { turns: 1, time: Duration::ZERO };
    let (_, main) = harness.running_on(1, 100, charter);
    drop(harness.step(Event::Used { conversation: main, spend: spend(1) }));
    let (first, _) = harness.child(main, 7, families(true, false, false), 101);
    let (second, _) = harness.child(main, 8, families(true, false, false), 102);
    let owner = Token::new(701);
    assert_eq!(crate::reserve(&mut harness.domain, first, owner, crate::Most::Bounded(1)), Ok(()));
    assert_eq!(
        crate::completion_permit(&mut harness.domain, second, harness.env.now, crate::Most::Bounded(0)),
        crate::CompletionPermit::Closing
    );
    assert_eq!(
        crate::reserve(&mut harness.domain, second, Token::new(702), crate::Most::Bounded(1)),
        Err(Exhausted::Turns)
    );
    assert_eq!(
        crate::completion_permit(&mut harness.domain, main, harness.env.now, crate::Most::Bounded(0)),
        crate::CompletionPermit::Held
    );
    assert!(crate::settle_reservation(&mut harness.domain, first, owner, 1));
    drop(harness.step(Event::Used { conversation: first, spend: spend(1) }));
    assert_eq!(harness.resume().as_ref(), &[Request::Close { peer: Token::new(101) }]);
    assert_eq!(harness.resume().as_ref(), &[Request::Close { peer: Token::new(102) }]);
    let second_return = harness.step(ended(second, End::Closed, Spend::ZERO));
    let [Request::Return { call, result: Returned::Unanswered { end, .. }, .. }] = second_return.as_ref() else {
        panic!("one settled child return: {second_return:?}");
    };
    assert_eq!((*call, end.clone()), (Token::new(8), End::Budget(Exhausted::Turns)));
    let first_return = harness.step(ended(first, End::Closed, spend(1)));
    let [
        Request::Return { call, result: Returned::Unanswered { end, .. }, .. },
        Request::CompletionReady { conversation },
    ] = first_return.as_ref()
    else {
        panic!("last child releases main: {first_return:?}");
    };
    assert_eq!((*call, end.clone(), *conversation), (Token::new(7), End::Budget(Exhausted::Turns), main));
    let note = crate::prompt::wind_down_note(
        crate::Mode::Finite,
        crate::wind_down::Cause::Budget(Exhausted::Turns),
        crate::charter::Reserve { turns: 1, time: Duration::ZERO },
        &[],
        false,
    );
    assert_eq!(
        crate::completion_permit(&mut harness.domain, main, harness.env.now, crate::Most::Bounded(0)),
        crate::CompletionPermit::Final { note: Some(note) }
    );
    assert_eq!(
        crate::completion_permit(&mut harness.domain, main, harness.env.now, crate::Most::Bounded(0)),
        crate::CompletionPermit::Final { note: None }
    );
    assert_eq!(crate::reserve(&mut harness.domain, main, Token::new(703), crate::Most::Bounded(1)), Ok(()));
    assert!(crate::settle_reservation(&mut harness.domain, main, Token::new(703), 1));
    drop(harness.step(Event::Used { conversation: main, spend: spend(1) }));
    assert_eq!(
        crate::completion_permit(&mut harness.domain, main, harness.env.now, crate::Most::Bounded(0)),
        crate::CompletionPermit::Denied(Exhausted::Turns)
    );
}

#[test]
fn ordinary_time_closes_a_child_then_main_receives_its_final_permit() {
    let mut harness = Harness::new(LIMITS);
    let mut charter = agents();
    charter.reserve = crate::charter::Reserve { turns: 2, time: Duration::from_secs(60) };
    let (_, main) = harness.running_on(1, 100, charter);
    let (child, _) = harness.child(main, 7, families(true, false, false), 101);
    harness.env.now = Time::ZERO.saturating_add(Duration::from_secs(540));
    assert_eq!(harness.fire().as_ref(), &[]);
    assert_eq!(
        crate::completion_permit(&mut harness.domain, main, harness.env.now, crate::Most::Bounded(0)),
        crate::CompletionPermit::Held
    );
    assert_eq!(harness.resume().as_ref(), &[Request::Close { peer: Token::new(101) }]);
    let returned = harness.step(ended(child, End::Closed, Spend::ZERO));
    let [Request::Return { result: Returned::Unanswered { end, .. }, .. }, Request::CompletionReady { conversation }] =
        returned.as_ref()
    else {
        panic!("last child releases main: {returned:?}");
    };
    assert_eq!((end.clone(), *conversation), (End::Budget(Exhausted::Time), main));
    let note = crate::prompt::wind_down_note(
        crate::Mode::Finite,
        crate::wind_down::Cause::Budget(Exhausted::Turns),
        crate::charter::Reserve { turns: 2, time: Duration::from_secs(60) },
        &[],
        false,
    );
    assert_eq!(
        crate::completion_permit(&mut harness.domain, main, harness.env.now, crate::Most::Bounded(0)),
        crate::CompletionPermit::Final { note: Some(note) }
    );
    harness.env.now = EXPIRY;
    assert_eq!(
        crate::completion_permit(&mut harness.domain, main, harness.env.now, crate::Most::Bounded(0)),
        crate::CompletionPermit::Denied(Exhausted::Time)
    );
}

#[test]
fn an_ask_the_run_cannot_grant_returns_why_and_the_run_goes_on() {
    // Not granted sub-agents, or wider families than its own.
    let mut harness = Harness::new(LIMITS);
    let (_, main) = harness.running_on(1, 100, charter());
    assert_eq!(
        &*harness.step(ask(main, 7, families(true, false, false), None, None)),
        &[returned(7, refused(AskRefusal::NotGranted))]
    );
    let (_, main) = harness.running_on(2, 101, agents());
    assert_eq!(
        &*harness.step(ask(main, 8, families(true, true, false), None, None)),
        &[returned(8, refused(AskRefusal::NotGranted))]
    );
    // An LLM the charter does not list.
    assert_eq!(
        &*harness.step(ask(main, 9, families(true, false, false), Some(bytes(b"model-z")), None)),
        &[returned(9, refused(AskRefusal::UnknownLlm))]
    );
    // A share with no turn in it.
    let none = crate::Share { turns: Some(0), time: None };
    assert_eq!(
        &*harness.step(ask(main, 10, families(true, false, false), None, Some(none))),
        &[returned(10, refused(AskRefusal::Unworkable))]
    );

    // Too many.
    let mut harness = Harness::new(Limits { run_conversations: 2, ..LIMITS });
    let (_, main) = harness.running_on(1, 100, agents());
    drop(harness.child(main, 7, families(true, false, false), 101));
    assert_eq!(
        &*harness.step(ask(main, 8, families(true, false, false), None, None)),
        &[returned(8, refused(AskRefusal::TooMany))]
    );

    // No room for the call or the conversation.
    let mut harness = Harness::new(Limits { calls: 1, run_conversations: 3, ..LIMITS });
    let (_, main) = harness.running_on(1, 100, agents());
    drop(harness.child(main, 7, families(true, false, false), 101));
    assert_eq!(&*harness.step(ask(main, 8, families(true, false, false), None, None)), &[returned(8, Returned::Busy)]);

    // Past the budget, new sub-agent work is refused as over.
    let mut harness = Harness::new(LIMITS);
    let (_, main) = harness.running_on(1, 100, agents());
    drop(harness.step(Event::Used { conversation: main, spend: spend(BUDGET.spend + 1) }));
    assert_eq!(
        &*harness.step(ask(main, 7, families(true, false, false), None, None)),
        &[returned(7, refused(AskRefusal::Over))]
    );
}

#[test]
fn a_refused_model_record_never_opens_a_child() {
    let mut llm = agents().models[0].clone();
    llm.model = bytes(b"model-z");
    let mut unpriced = llm.clone();
    unpriced.prices.cached = 0;
    let mut effort = llm.clone();
    effort.effort = Some(bytes(&[b'x'; 33]));
    let mut speed = llm.clone();
    speed.speed = Some(crate::charter::Speed { name: bytes(b"BAD"), also: Box::new([]), prices: llm.prices });
    let mut window = llm.clone();
    window.window = 512;
    let mut unaffordable = llm;
    unaffordable.prices.unit = 1;
    unaffordable.prices.input = BUDGET.spend;
    let cases: [(crate::ModelReply, &[u8]); 9] = [
        (crate::ModelReply::Invalid(Invalid::Endpoint), b"its endpoint is not configured here"),
        (crate::ModelReply::Invalid(Invalid::Llm), b"its window or output is outside the configured bounds"),
        (crate::ModelReply::Llm(unpriced), b"its prices must be positive"),
        (crate::ModelReply::Llm(effort), b"its effort is outside the permitted bound"),
        (crate::ModelReply::Llm(speed), b"its speed is invalid"),
        (crate::ModelReply::Llm(window), b"its window cannot hold the child's brief and required room"),
        (crate::ModelReply::Invalid(Invalid::Grants), b"its account is not among the run's grants"),
        (crate::ModelReply::Llm(unaffordable), b"the spend above the reserve cannot hold one completion"),
        (crate::ModelReply::Invalid(Invalid::MalformedCharter), b"the host's LLM record does not decode"),
    ];
    for (reply, why) in cases {
        let mut harness = Harness::new(LIMITS);
        let mut charter = agents();
        charter.more = Some(bytes(b"Ask for more models."));
        let (_, main) = harness.running_on(1, 100, charter);
        let asked = harness.step(ask(main, 9, families(true, false, false), Some(bytes(b"model-z")), None));
        let [Request::HostCall { relay, ask: crate::HostAsk::Model { model }, .. }] = asked.as_ref() else {
            panic!("model lookup: {asked:?}")
        };
        assert_eq!(model.as_ref(), b"model-z");
        assert_eq!(
            harness.step(Event::HostReturned { relay: *relay, reply: crate::HostReply::Model(reply) }).as_ref(),
            &[returned(9, refused(AskRefusal::Model { name: bytes(b"model-z"), why: bytes(why) }))]
        );
        assert_eq!(harness.domain.conversations(), 1, "only the parent remains");
    }
}

#[test]
fn a_model_read_without_a_learnable_answer_returns_refused() {
    let mut charter = agents();
    charter.more = Some(bytes(b"Ask for more models."));
    let mut harness = Harness::new(LIMITS);
    let (_, main) = harness.running_on(1, 100, charter);
    let mut request = ask(main, 9, families(true, false, false), Some(bytes(b"model-z")), None);
    let Event::Delegated { deadline, .. } = &mut request else { unreachable!("delegated ask") };
    *deadline = Time::ZERO.saturating_add(LIMITS.host_backoff);
    let asked = harness.step(request);
    let [Request::HostCall { relay, ask: crate::HostAsk::Model { .. }, .. }] = asked.as_ref() else {
        panic!("model lookup: {asked:?}")
    };
    assert_eq!(
        harness
            .step(Event::HostReturned { relay: *relay, reply: crate::HostReply::Unanswered(crate::Unanswered::Lost) })
            .as_ref(),
        &[returned(9, refused(AskRefusal::Model { name: bytes(b"model-z"), why: bytes(b"the host gave no answer") }))]
    );
}

#[test]
fn a_sub_agent_that_ends_without_answering_returns_how_it_ended() {
    for fault in [
        Fault::Provider,
        Fault::Program { name: bytes(b"claude_code"), exit: None, detail: bytes(b"program failed") },
        Fault::Untooled {
            name: bytes(b"claude_code"),
            detail: bytes(b"smith: the program started without smith's tools"),
        },
    ] {
        let mut harness = Harness::new(LIMITS);
        let (_, main) = harness.running_on(1, 100, agents());
        let (child, _) = harness.child(main, 7, families(true, false, false), 101);
        let requests = harness.step(ended(child, End::Fault(fault.clone()), Spend::ZERO));
        assert_eq!(
            &*requests,
            &[returned(
                7,
                Returned::Unanswered {
                    end: End::Fault(fault),
                    used: crate::facts::Used { turns: 0, time: Duration::ZERO, spend: 0 },
                    left: BUDGET
                }
            )]
        );
        assert_eq!(harness.step(end_turn(main)).len(), 1, "the run goes on: main is nudged");
    }
}

#[test]
fn a_withdrawn_sub_agent_is_closed_and_its_call_returns_once_it_has_ended() {
    let mut harness = Harness::new(LIMITS);
    let (_, main) = harness.running_on(1, 100, agents());
    let (child, _) = harness.child(main, 7, families(true, false, false), 101);
    assert_eq!(
        &*harness.step(Event::Withdraw { conversation: main, call: Token::new(7) }),
        &[Request::Close { peer: Token::new(101) }]
    );
    // Its answer crossed the close: the call is cancelled all the same.
    let yielded = Event::Yielded { held: None, conversation: child, stop: Stop::EndTurn, text: bytes(b"late") };
    assert!(harness.step(yielded).is_empty(), "closing already");
    let requests = harness.step(ended(child, End::Closed, Spend::ZERO));
    assert_eq!(&*requests, &[returned(7, Returned::Cancelled)]);
    harness.domain.reclaim();

    // One withdrawn before it starts is closed once it does.
    let requests = harness.step(ask(main, 8, families(true, false, false), None, None));
    let [Request::Open { conversation: child, .. }] = &*requests else { panic!("expected the sub-agent to open") };
    let child = *child;
    assert!(harness.step(Event::Withdraw { conversation: main, call: Token::new(8) }).is_empty(), "not started yet");
    assert_eq!(
        &*harness.step(Event::Started { conversation: child, peer: Token::new(102) }),
        &[Request::Close { peer: Token::new(102) }]
    );
    let requests = harness.step(ended(child, End::Closed, Spend::ZERO));
    assert_eq!(&*requests, &[returned(8, Returned::Cancelled)]);
}

#[test]
fn a_sub_agent_past_its_deadline_is_closed_and_returns_timed_out_once_it_has_ended() {
    let mut harness = Harness::new(LIMITS);
    let (_, main) = harness.running_on(1, 100, agents());
    let minute = Duration::from_secs(60);
    let requests = harness.step(ask_by(main, 7, Time::ZERO.saturating_add(minute)));
    let [Request::Open { conversation: child, opening }] = &*requests else { panic!("expected the sub-agent to open") };
    assert_eq!(opening.budget.time, minute, "its time runs out by its call's deadline");
    let child = *child;
    drop(harness.step(Event::Started { conversation: child, peer: Token::new(101) }));
    harness.after(minute);
    assert_eq!(&*harness.fire(), &[Request::Close { peer: Token::new(101) }]);
    // Its answer crossed the close.
    let yielded = Event::Yielded { held: None, conversation: child, stop: Stop::EndTurn, text: bytes(b"late") };
    assert!(harness.step(yielded).is_empty(), "closing already");
    let requests = harness.step(ended(child, End::Closed, Spend::ZERO));
    assert_eq!(&*requests, &[returned(7, Returned::TimedOut)]);
    assert_eq!(harness.step(end_turn(main)).len(), 1, "the run goes on: main is nudged");
    harness.domain.reclaim();

    // One withdrawn first returns as cancelled, its deadline disarmed.
    let requests = harness.step(ask_by(main, 8, harness.env.now.saturating_add(minute)));
    let [Request::Open { conversation: child, .. }] = &*requests else { panic!("expected the sub-agent to open") };
    let child = *child;
    drop(harness.step(Event::Started { conversation: child, peer: Token::new(102) }));
    drop(harness.step(Event::Withdraw { conversation: main, call: Token::new(8) }));
    harness.after(minute);
    assert!(!harness.domain.is_due(harness.env.now), "a withdraw cancels its call's deadline");
    let requests = harness.step(ended(child, End::Closed, Spend::ZERO));
    assert_eq!(&*requests, &[returned(8, Returned::Cancelled)]);
}

#[test]
fn a_sub_agent_that_spends_past_the_budget_winds_the_run_down() {
    let mut harness = Harness::new(LIMITS);
    let (_, main) = harness.running_on(1, 100, agents());
    let (child, _) = harness.child(main, 7, families(true, false, false), 101);
    let requests = harness.step(Event::Used { conversation: child, spend: spend(BUDGET.spend + 1) });
    assert!(requests.is_empty(), "the crossing child and main settle their admitted turn");
    drop(harness.step(Event::Withdraw { conversation: main, call: Token::new(7) }));
    drop(harness.step(ended(child, End::Closed, spend(BUDGET.spend + 1))));
    assert_eq!(&*harness.step(end_turn(main)), &[Request::Close { peer: PEER }]);
    let requests = harness.step(ended(main, End::Closed, Spend::ZERO));
    assert_eq!(
        answered(requests),
        (
            1,
            failed(
                RunFailure::Budget {
                    exhausted: Exhausted::Spend,
                    used: Some(BUDGET.spend + 1),
                    bound: Some(BUDGET.spend)
                },
                spend(BUDGET.spend + 1)
            )
        )
    );
}

#[test]
fn a_supplied_identity_reaches_main_and_children_with_ordinals_never_reused() {
    let identity = crate::Identity::new([0; 16]);
    let mut harness = Harness::new(LIMITS);
    let (_, main, opening) = identity_open(&mut harness, Some(identity));
    assert_eq!((opening.identity, opening.ordinal), (identity, 0));
    assert_eq!(identity.bytes(), [0; 16]);
    let (first, opening) = harness.child(main, 7, families(false, false, false), 101);
    assert_eq!((opening.identity, opening.ordinal), (identity, 1));
    drop(harness.step(ended(first, End::Closed, Spend::ZERO)));
    harness.domain.reclaim();
    let (_, second) = harness.child(main, 8, families(false, false, false), 102);
    assert_eq!((second.identity, second.ordinal), (identity, 2), "ended children never free their ordinal");
    assert_eq!(harness.domain.calls(), 1);
}

#[test]
fn absent_identities_draw_deterministically_only_for_admitted_unspecified_starts() {
    let mut first = Harness::new(LIMITS);
    first.domain = Domain::new(&LIMITS, true, 91);
    let (_, _, first_opening) = identity_open(&mut first, None);
    let mut same = Harness::new(LIMITS);
    same.domain = Domain::new(&LIMITS, true, 91);
    let invalid = Charter { budget: Budget { spend: 0, ..BUDGET }, ..charter() };
    let refused = same.step(carried_start(invalid, Box::default(), None));
    assert_eq!(
        answered(refused),
        (1, Answer::Refused(Refusal::Invalid(Invalid::Budget(crate::BudgetRefusal::Empty(crate::Part::Spend)))))
    );
    assert_eq!(same.domain.runs(), 0, "a refused start admits no run or identity");
    let (_, _, same_opening) = identity_open(&mut same, None);
    assert_eq!(first_opening.identity, same_opening.identity, "a refused start does not consume randomness");
    let mut supplied = Harness::new(LIMITS);
    supplied.domain = Domain::new(&LIMITS, true, 91);
    let (_, _, opening) = identity_open(&mut supplied, Some(crate::Identity::new([255; 16])));
    assert_eq!(opening.identity.bytes(), [255; 16]);
    let (_, _, opening) = identity_open(&mut supplied, None);
    assert_eq!(opening.identity, first_opening.identity, "a host identity consumes no admission randomness");
    let (_, _, next) = identity_open(&mut first, None);
    assert_ne!(next.identity, first_opening.identity, "successive admissions draw independent opaque bytes");
    let mut different = Harness::new(LIMITS);
    different.domain = Domain::new(&LIMITS, true, 92);
    assert_ne!(identity_open(&mut different, None).2.identity, first_opening.identity);
}

#[test]
fn child_wrap_up_is_an_exact_quarter_of_750ms_and_sixty_seconds_of_one_hour() {
    assert_eq!(
        crate::agent::final_allowance(Duration::from_millis(750), Duration::from_secs(60)),
        Duration::from_nanos(187_500_000)
    );
    assert_eq!(
        crate::agent::final_allowance(Duration::from_secs(3600), Duration::from_secs(60)),
        Duration::from_secs(60)
    );
    for (time, expected) in [
        (Duration::from_millis(750), Duration::from_nanos(187_500_000)),
        (Duration::from_secs(3600), Duration::from_secs(60)),
    ] {
        let mut harness = Harness::new(Limits {
            wrap_up: Duration::from_secs(60),
            budget: Budget { time: Duration::from_secs(7200), ..LIMITS.budget },
            ..LIMITS
        });
        let mut selected = agents();
        selected.budget.time = Duration::from_secs(7200);
        let (_, main) = harness.running_on(1, 100, selected);
        let mut request =
            ask(main, 7, families(true, false, false), None, Some(crate::Share { turns: Some(2), time: Some(time) }));
        let Event::Delegated { deadline, .. } = &mut request else { unreachable!() };
        *deadline = Time::ZERO.saturating_add(Duration::from_secs(7200));
        let requests = harness.step(request);
        let [Request::Open { opening, .. }] = requests.as_ref() else {
            panic!("child opening");
        };
        assert_eq!(opening.budget.time, time);
        let final_turn = opening.final_turn.as_ref().expect("child gets its final allowance");
        assert_eq!(final_turn.allowance, expected);
        assert_eq!(
            final_turn.note.as_ref(),
            b"Your share is ending. This is your final turn. Answer now with what you have. No tool calls will run."
        );
    }
}

#[test]
fn a_capped_child_answer_keeps_its_budget_stop_until_the_seen_end_and_returns_once() {
    let mut harness = Harness::new(LIMITS);
    let (_, main) = harness.running_on(1, 100, agents());
    let (child, _) = harness.child(main, 7, families(true, false, false), 101);
    drop(harness.step(Event::Used { conversation: child, spend: spend(50) }));
    assert_eq!(
        harness
            .step(Event::Yielded { held: None, conversation: child, stop: Stop::Budget, text: bytes(b"What I found.") })
            .as_ref(),
        &[Request::Close { peer: Token::new(101) }]
    );
    let requests = harness.step(ended(child, End::Closed, spend(50)));
    let [Request::Return { call, result: Returned::Answered { text, stop, used, .. }, spent }] = requests.as_ref()
    else {
        panic!("parent receives one answered terminal: {requests:?}");
    };
    assert_eq!(*call, Token::new(7));
    assert_eq!(text.as_ref(), b"What I found.");
    assert_eq!(*stop, Stop::Budget);
    assert_eq!(used.turns, 1);
    assert_eq!(*spent, 50);
    assert!(harness.step(ended(child, End::Closed, spend(50))).is_empty(), "stale end cannot answer twice");
}

#[test]
fn saving_is_offered_to_main_and_never_inherited_by_a_child() {
    let mut harness = Harness::new(LIMITS);
    let mut policy = agents();
    policy.grants.deliver = Some(ChangeSpec { checks_must_pass: true, fields: Box::new([]) });
    policy.grants.save = true;
    policy.reserve.time = LIMITS.check_timeout;
    let requests = harness.start(1, policy);
    let [Request::Admitted { run, .. }, Request::Read { .. }] = requests.as_ref() else {
        panic!("producer admitted: {requests:?}")
    };
    let run = *run;
    let requests = harness.step(Event::Read { owner: run, read: Read::Missing });
    let [Request::ProbeHooks { .. }] = requests.as_ref() else { panic!("delivery checks discovered: {requests:?}") };
    let requests = harness.step(Event::HooksProbed {
        owner: run,
        hooks: Some(crate::Hooks { deliver: crate::Hook::Executable, finish: crate::Hook::Executable }),
    });
    let [Request::Open { conversation, opening }] = requests.as_ref() else { panic!("main opens: {requests:?}") };
    assert!(opening.save);
    let main = *conversation;
    drop(harness.step(Event::Started { conversation: main, peer: PEER }));
    let (_, child) = harness.child(main, 7, families(true, false, false), 101);
    assert!(!child.save);
    assert!(skein_lib::bytes::find(&child.system, b"You may call `save`").is_none());
}

#[test]
fn a_finite_conversation_refuses_wider_children_and_opens_an_inspector() {
    let mut harness = Harness::new(LIMITS);
    let mut selected = Charter { conversation: true, ..agents() };
    selected.grants.tools = Tools { inspect: true, modify: true, shell: true };
    let (_, main) = harness.running_on(1, 100, selected);
    for (call, tools) in [
        (10, Tools { inspect: true, modify: true, shell: false }),
        (11, Tools { inspect: true, modify: false, shell: true }),
    ] {
        let wanted = crate::charter::Families { tools, agents: false };
        assert_eq!(
            harness.step(ask(main, call, wanted, None, None)).as_ref(),
            &[returned(call, refused(AskRefusal::NotGranted))]
        );
        assert_eq!(harness.domain.conversations(), 1);
    }
    let emitted = harness.step(ask(main, 12, families(true, false, false), None, None));
    let [Request::Open { opening, .. }] = emitted.as_ref() else { panic!("inspection opens: {emitted:?}") };
    assert_eq!(opening.tools, Tools { inspect: true, modify: false, shell: false });
    assert_eq!(harness.domain.conversations(), 2);
}
