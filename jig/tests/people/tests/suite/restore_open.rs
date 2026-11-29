use jig_domain_contract::{
    Connector,
    ops::{Act, Actor, Op},
    requests::ApplicationScope,
};
use jig_domain_people::{
    self as people, Domain, Event, Key, Outcome, PartyIntent, Refusal, Reply, Request, RequestKey, Stored,
    TaskExecutor, fire, step,
};
use jig_people_world::{
    LIMITS,
    fixtures::{PERSON, PROJECT, SIGN_IN, people_member},
    identity,
};
use skein_lib::{Duration, Env, Queue, ReplyTo, Time, Token, Wall};

const TASK: u64 = 20;
const PROPOSAL: u64 = 30;
const KEY: RequestKey = RequestKey { person: PERSON, key: [7; 16] };
const WORDS: &[u8] = b"open request";

fn restoring() -> (Domain, Env<people::Limits>, Queue<Request>) {
    let env = Env { limits: LIMITS, now: Time::ZERO, wall: Wall::EPOCH };
    let mut domain = Domain::new(&LIMITS, Box::new([]), 1, Box::new([]));
    domain.start_restore(env.wall);
    (domain, env, Queue::uncapped())
}

fn complete(domain: &mut Domain, env: &Env<people::Limits>) {
    if domain.start_link() {
        domain.start_sweep();
        assert!(domain.start_complete(env));
    }
}

fn answers(executor: TaskExecutor, conversation: bool) -> [(PartyIntent, Outcome); 2] {
    let mut member = people_member(WORDS, 1);
    member.executor = executor;
    member.flags.ended_by = people::EndedBy::Requester;
    member.flags.conversation = conversation;
    [
        (
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                jig_domain_contract::ops::Op::Create {
                    batch: jig_domain_contract::ops::Batch::People(Box::new([member.clone()])),
                },
            ),
            Outcome::Created { first: TASK, last: TASK, given: None },
        ),
        (
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                jig_domain_contract::ops::Op::Propose {
                    reason: b"proposed work".as_slice().into(),
                    as_holder: false,
                    proposed: jig_domain_contract::ops::Proposed::Batch(jig_domain_contract::ops::Batch::People(
                        Box::new([member]),
                    )),
                },
            ),
            Outcome::Proposed { proposal: PROPOSAL, to: 0 },
        ),
    ]
}

fn answer(ask: PartyIntent, outcome: Outcome) -> Stored {
    Stored::Answer { key: KEY, intent: Box::new(ask), models: Box::new([]), outcome, at: Wall::EPOCH }
}

#[test]
fn a_restored_open_answer_replays_its_batch_once() {
    for (ask, outcome) in answers(TaskExecutor::Agent { charter: 1 }, true) {
        let (mut domain, mut env, mut out) = restoring();
        let records = [
            answer(ask.clone(), outcome.clone()),
            Stored::Person { number: PERSON, identity: identity(PERSON) },
            Stored::SignIn {
                number: SIGN_IN,
                person: PERSON,
                expires: Wall::from_nanos(Duration::from_secs(3600).as_nanos()),
            },
        ];
        for record in records {
            step(&mut domain, &env, Event::Restore { record }, &mut out);
        }
        complete(&mut domain, &env);
        assert!(domain.ready());
        assert!(out.is_empty());
        assert_eq!(domain.identity(PERSON), Some(&identity(PERSON)));
        let token = Token::new(1);
        step(
            &mut domain,
            &env,
            Event::Act {
                act: Box::new({
                    let intent = ask;
                    jig_domain_contract::ops::Act {
                        by: jig_domain_contract::ops::Actor::Party {
                            reply: ReplyTo::new(token),
                            sign_in: SIGN_IN,
                            key: KEY.key,
                        },
                        scope: intent.scope,
                        ops: intent.ops,
                        compound: intent.compound,
                    }
                }),
                models: Box::new([]),
            },
            &mut out,
        );
        assert_eq!(out.len(), 1, "replay routes and saves nothing");
        assert_eq!(out.pop(), Some(Request::Reply { to: ReplyTo::new(token), reply: Reply::Outcome(outcome) }));
        env.now = Time::from_nanos(LIMITS.request_retention.as_nanos());
        env.wall = Wall::from_nanos(LIMITS.request_retention.as_nanos());
        fire(&mut domain, &env, &mut out);
        assert_eq!(out.len(), 1, "one retained answer expires");
        assert_eq!(out.pop(), Some(Request::Erase { key: Key::Answer(KEY) }));
    }
}

#[test]
fn acted_rows_restore_without_a_person_or_grant_and_expire() {
    let (mut domain, mut env, mut out) = restoring();
    let key = people::ActKey { connector: 1, key: KEY.key };
    let intent = people::DeploymentIntent {
        scope: ApplicationScope::Project(PROJECT),
        op: Op::Close { task: TASK, reason: Box::new([]), grace: None },
    };
    let act = |reply| {
        Act::one(
            Actor::Deployment { connector: Connector(key.connector), key: key.key, reply: Some(reply) },
            intent.scope,
            intent.op.clone(),
        )
    };
    let outcome = Outcome::Compound { project: PROJECT, operations: 1, first_message: 1 };
    step(
        &mut domain,
        &env,
        Event::Restore {
            record: Stored::Acted { key, act: Box::new(intent.clone()), outcome: outcome.clone(), at: Wall::EPOCH },
        },
        &mut out,
    );
    complete(&mut domain, &env);
    assert!(domain.ready());
    let to = Token::new(1);
    step(&mut domain, &env, Event::Act { act: Box::new(act(ReplyTo::new(to))), models: Box::new([]) }, &mut out);
    assert_eq!(out.pop(), Some(Request::Acted { to: ReplyTo::new(to), outcome }));
    env.now = env.now.saturating_add(LIMITS.request_retention);
    fire(&mut domain, &env, &mut out);
    assert_eq!(out.pop(), Some(Request::Erase { key: Key::Acted(key) }));
    step(&mut domain, &env, Event::Act { act: Box::new(act(ReplyTo::new(to))), models: Box::new([]) }, &mut out);
    assert_eq!(
        out.pop(),
        Some(Request::Acted { to: ReplyTo::new(to), outcome: Outcome::refused(Refusal::NotOffered) })
    );
}
#[test]
fn not_ready_acts_are_not_saved() {
    let (mut domain, env, mut out) = restoring();
    let to = Token::new(1);
    step(
        &mut domain,
        &env,
        Event::Act {
            act: Box::new(Act::one(
                Actor::Deployment { connector: Connector(1), key: KEY.key, reply: Some(ReplyTo::new(to)) },
                ApplicationScope::Deployment,
                Op::RemoveAccount { account: 1 },
            )),
            models: Box::new([]),
        },
        &mut out,
    );
    assert_eq!(
        out.pop(),
        Some(Request::Acted { to: ReplyTo::new(to), outcome: Outcome::Again(people::Again::NotReady) })
    );
    assert!(out.is_empty());
}

#[test]
fn selected_ended_read_hints_stay_read_after_the_loaded_position_retires() {
    use people::{Entry, EntryKind, Holding, ReplyRef, RestoreProjection, Role, Whom};
    let (mut domain, env, mut out) = restoring();
    for record in [
        Stored::Person { number: PERSON, identity: identity(PERSON) },
        Stored::Roles { project: PROJECT, holdings: Box::new([Holding { person: PERSON, role: Role::Member }]) },
        Stored::ReadConversation { party: PERSON, task: TASK, through: 2 },
    ] {
        step(&mut domain, &env, Event::Restore { record }, &mut out);
    }
    let replies: Box<[_]> = (2..=3)
        .map(|message| ReplyRef {
            activity: message,
            entry: Entry {
                task: TASK,
                project: PROJECT,
                whom: Whom::Person(PERSON),
                kind: EntryKind::ChatReply { message },
                at: Wall::from_nanos(message),
            },
        })
        .collect();
    let unread = replies[1];
    assert!(domain.start_project(
        &env.limits,
        RestoreProjection::ChatState {
            party: PERSON,
            project: PROJECT,
            task: TASK,
            last_reply: 3,
            live: false,
            seen: Some(2),
            replies,
        }
    ));
    assert!(domain.start_project(&env.limits, RestoreProjection::EndedConversation { task: TASK }));
    assert_eq!(domain.conversation_seen(PERSON, TASK), Some(2));
    assert!(domain.start_link());
    assert!(domain.read_conversations().is_empty());
    assert_eq!(
        &*domain.cached_updates(&env.limits, PERSON).expect("loaded updates"),
        &[people::Update::ChatReply(unread)]
    );
    assert!(out.is_empty());
    assert_eq!(domain.next_deadline(), None);
    domain.start_sweep();
    assert!(domain.start_complete(&env));
    assert_eq!(
        &*domain.cached_updates(&env.limits, PERSON).expect("opened updates"),
        &[people::Update::ChatReply(unread)]
    );
    assert!(out.is_empty());
}
