//! A goal agreed with its requester asks its plan in the reserve turn when its ordinary turns are spent.

use super::{assignment, engine, run, tasks};
use skein_lib::{Duration, Env, Queue, ReplyTo, Time, Token, Wall};

const PLAN: &str = "Survey complete: CSV first, then JSON reusing CSV's rows after it lands. Should I go ahead?";
const REQUESTER: u64 = 7;

/// The goal's charter as the stock coordinator's: nine turns, two of them the reserve, and the message tool.
fn goal_charter() -> run::Charter {
    let mut assignment = assignment();
    assignment.charter = 5;
    assignment.run.policy.turns = 9;
    assignment.run.policy.reserve_turns = 2;
    assignment.run.authority.tools = tasks::Tools(jig_domain_core::ToolFamilies::JIG.message.0);
    crate::tests::fixture_charter(&assignment)
}

/// Spend the ordinary turns through Smith's typed run boundary, take the reserve and send `input` by the message
/// tool at the name its completion gives; what the run asks of the host, and at which completion.
fn ask_in_reserve(charter: run::Charter, input: &[u8]) -> (run::CallName, run::HostInput) {
    let ordinary = charter.budget.turns.checked_sub(charter.reserve.turns).expect("a reserve inside the budget");
    let last = ordinary.checked_add(1).expect("a turn after the ordinary ones");
    let mut message = None;
    for tool in &charter.grants.host_tools {
        if tool.name.as_ref() == b"message" {
            message = Some(tool.effect);
        }
    }
    let effect = message.expect("the goal's message tool");
    let mut limits = smith_agent_world::Settings::calm(713).limits.run;
    limits.budget = charter.budget;
    limits.host_tools = u32::try_from(charter.grants.host_tools.len()).expect("stock tool count");
    limits.brief_sections = u32::try_from(charter.brief.sections.len()).expect("stock sections");
    limits.host_input_bytes = limits.host_input_bytes.max(u32::try_from(input.len()).expect("question bytes"));
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut domain = run::Domain::new(&env.limits, true, 713);
    let mut out = Queue::uncapped();
    run::step(
        &mut domain,
        &env,
        run::Event::Start {
            tell_parts: false,
            messages: Box::new([]),
            window: run::Window { turns: u32::MAX, bytes: u64::MAX, largest_turn: 1 },
            reply_to: ReplyTo::new(Token::new(1)),
            host_run: Token::new(1),
            identity: None,
            activation: 1,
            charter,
            workspace: None,
            transcript: None,
            resumed: false,
        },
        &mut out,
    );
    let Some(run::Request::Admitted { .. }) = out.pop() else { panic!("the goal's run is not admitted") };
    let opening = out.pop();
    let Some(run::Request::Open { conversation, .. }) = opening else { panic!("the run opens: {opening:?}") };
    run::step(&mut domain, &env, run::Event::Started { conversation, peer: Token::new(2) }, &mut out);
    for turn in 1..=last {
        let permit = run::completion_permit(&mut domain, conversation, env.now, run::Most::Unreserved);
        if turn <= ordinary {
            assert_eq!(permit, run::CompletionPermit::Allowed, "ordinary turn {turn}");
        } else {
            let run::CompletionPermit::Final { .. } = permit else { panic!("reserve turn {turn}: {permit:?}") };
        }
        let owner = Token::new(u64::from(turn));
        assert_eq!(run::reserve(&mut domain, conversation, owner, run::Most::Unreserved), Ok(()));
        assert!(run::settle_reservation(&mut domain, conversation, owner, 0));
        run::step(
            &mut domain,
            &env,
            run::Event::Used { conversation, spend: run::Spend { turns: 1, ..run::Spend::ZERO } },
            &mut out,
        );
    }
    let name = run::CallName { activation: 1, completion: last, position: 1 };
    run::step(
        &mut domain,
        &env,
        run::Event::Delegated {
            held: None,
            conversation,
            call: Token::new(20),
            name,
            ask: run::Ask::Host {
                tool: b"message".as_slice().into(),
                effect,
                input: run::HostInput::attested(input.into()).expect("question input"),
            },
            deadline: env.now.saturating_add(Duration::from_secs(30)),
        },
        &mut out,
    );
    while let Some(request) = out.pop() {
        if let run::Request::HostCall { name, ask: run::HostAsk::Tool { input, tool, .. }, .. } = request {
            assert_eq!(tool.as_ref(), b"message");
            return (name, input);
        }
        if let run::Request::Return { .. } = request {
            panic!("the reserve question was refused: {request:?}");
        }
    }
    panic!("Smith must admit the reserve question");
}

#[test]
fn a_goal_spending_its_ordinary_turns_still_asks_its_plan_in_the_reserve() {
    let charter = goal_charter();
    assert_eq!((charter.budget.turns, charter.reserve.turns), (9, 2));
    let input = format!(r#"{{"target":{REQUESTER},"form":"question","words":"{PLAN}"}}"#);
    let (name, input) = ask_in_reserve(charter, input.as_bytes());
    assert_eq!(name.completion, 8, "the question uses the reserve, not an ordinary turn");
    let crate::Decoded::Call(decoded) = crate::call(name, b"message", &input).expect("message decoded") else {
        panic!("message reaches the root")
    };
    assert_eq!(
        decoded.tool,
        engine::Tool::Message { target: REQUESTER, form: engine::MessageForm::Question, words: PLAN.as_bytes().into() }
    );
}
