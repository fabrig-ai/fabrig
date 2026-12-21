//! A recipe-bearing application part makes work for the person, beneath their conversation.
use super::*;

const PERSON: u64 = 1;
const CONVERSATION_BUDGET: u64 = 10;
const WORK_BUDGET: u64 = 20;
const REPLY: ReplyTo = ReplyTo::new(Token::new(1));

fn conversation(left: u64) -> (Core, Env<Limits>) {
    let (mut core, env) = fixture(&[]);
    core.counters.deployment.budgets = contract::settings::Budgets::On;
    send_task(
        &mut core,
        &env.limits,
        tasks::Event::CarvePool {
            reply_to: REPLY,
            project: PROJECT,
            period: 1,
            person: PERSON,
            budget: CONVERSATION_BUDGET.checked_add(left).expect("the fixture's budget fits"),
        },
    );
    let (pool, _) = core.person_pool(PROJECT, PERSON);
    let mut chat = maker(&core, Executor::Agent { charter: 1 });
    chat.flags.conversation = true;
    chat.authority.delegation.depth = 0;
    chat.authority.budget.spend = CONVERSATION_BUDGET;
    chat.numbers.budget = CONVERSATION_BUDGET;
    chat.funder = pool;
    fixtures::make_batch(&mut core, &env.limits, tasks::Party::Person(PERSON), Box::new([chat]));
    (core, env)
}

fn handover(core: &mut Core, env: &Env<Limits>) -> people::Outcome {
    let request = application_request(core, env);
    let mut out = connector_step(
        core,
        env,
        1,
        contract::Up::Requests(contract::requests::Up::Part {
            request,
            intent: contract::requests::PartyIntent::one(
                contract::requests::ApplicationScope::Project(PROJECT),
                ops::Op::Delegate { task: PARENT, batch: Box::new([application_work(WORK_BUDGET)]) },
            ),
        }),
    );
    while let Some(row) = out.pop() {
        if let Output::Port(Request::Ask(
            _,
            contract::Ask::Requests(contract::requests::Ask::PartAnswered { request: answered, outcome, .. }),
        )) = row
            && request == answered
        {
            return outcome;
        }
    }
    panic!("the part answers");
}

#[test]
fn a_handover_reserves_the_persons_last_funds_not_the_conversations() {
    let (mut core, env) = conversation(WORK_BUDGET);
    let (pool, before) = core.person_pool(PROJECT, PERSON);
    let conversation_before = core.tasks.task(PARENT).expect("conversation").numbers;

    let outcome = handover(&mut core, &env);
    let Some(child) = core.tasks.task(CHILD) else { panic!("work not started: {outcome:?}") };
    assert_eq!(child.requester, tasks::Party::Task(PARENT));
    assert_eq!(child.root, PARENT);
    assert_eq!(child.work, CHILD);
    assert_eq!(child.funder, pool);
    assert_eq!(child.numbers.budget, WORK_BUDGET);
    assert_eq!(core.person_pool(PROJECT, PERSON).1.reserved, before.reserved + WORK_BUDGET);
    assert_eq!(core.tasks.task(PARENT).expect("conversation").numbers, conversation_before);
}

#[test]
fn a_handover_one_unit_past_the_persons_pool_is_refused_before_allocation() {
    const LEFT: u64 = WORK_BUDGET - 1;
    let (mut core, env) = conversation(LEFT);
    let (_, before) = core.person_pool(PROJECT, PERSON);

    let outcome = handover(&mut core, &env);
    let refusal = outcome.refusal().expect("handover refused");
    assert_eq!(
        refusal.party(),
        Some(&people::Refusal::Authority {
            lacking: people::Lack::Budget { needs: WORK_BUDGET, left: LEFT },
            proposable: Some(people::Accepter::Role(0)),
        })
    );
    assert!(core.tasks.task(CHILD).is_none());
    assert_eq!(core.counters.deployment.tasks, PARENT, "the refused work did not take a task number");
    assert_eq!(core.person_pool(PROJECT, PERSON).1.reserved, before.reserved);
}
