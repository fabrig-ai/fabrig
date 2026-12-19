use super::{caller_person, person, tasks};
use alloc::boxed::Box;
use jig_domain_contract::ops::{AncestorContext, ChatContext};
use jig_domain_core::test_access;
use skein_lib::{Queue, Wall};
use temper_engine_domain_forge as forge;
use temper_engine_domain_room::COPY_CHAT_CHARTER;
use temper_engine_domain_translate::copy_decisions::answerable_chat_question;
use temper_engine_step_kit::goal_hold;

const CHAT: u64 = 10;
const ASKER: u64 = 30;
const QUESTION: u64 = 4;
const PERSON: u64 = 1;
const BASE: [u8; 32] = [1; 32];

#[test]
fn a_chat_requested_changes_delegate_does_not_decide_for_the_chats_person() {
    let (domain, _, task) = crate::tests::live_task(None, tasks::Executor::Agent { charter: 1 });
    let mut caller = test_access::core(&domain.engine).tasks.run_context(task).expect("caller facts");
    let forge = domain.config.forge_connector;
    let change = task + 1;
    let chat = task + 2;
    caller.requester = tasks::Party::Task(change);
    caller.lineage = Box::new([AncestorContext {
        task: change,
        executor: tasks::Executor::Procedure { connector: forge, code: crate::route::forge_route::CHANGE_CODE },
        contract: caller.contract.clone(),
        requester: tasks::Party::Task(chat),
        work: None,
        flags: caller.flags,
    }]);
    caller.served_chat = Some(ChatContext { task: chat, requester: tasks::Party::Person(9) });
    assert_eq!(person(forge, &caller), None);

    caller.lineage[0].executor = tasks::Executor::Agent { charter: 1 };
    assert_eq!(person(forge, &caller), Some(9), "other delegates still use their served chat");
}

const FORGE_COMMIT: [u8; 32] = [1; 32];

/// A builder of a change that its chat's person asked for, who its caller decides for.
#[test]
#[expect(clippy::type_complexity, reason = "each row pairs its name, its setup and the person expected")]
fn a_builder_decides_for_the_person_of_the_chat_whose_work_it_builds() {
    const PERSON: u64 = 9;
    let rows: [(&str, fn(&mut Caller), Option<u64>); 7] = [
        ("a change the chat's work started", |_| {}, Some(PERSON)),
        ("a review, which delivers a verdict", |c| c.caller.contract = verdict(), None),
        ("a change of another kind", |c| set_kind(&mut c.caller, 3), None),
        ("a change not yet made as work", |c| c.caller.lineage[0].work.as_mut().unwrap().revision = 0, None),
        ("a change made by another chat", |c| c.caller.served_chat.as_mut().unwrap().task += 1, None),
        ("a chat with no copy", |c| c.copy = false, None),
        ("a change a person made", |c| c.caller.lineage[0].requester = tasks::Party::Person(4), Some(4)),
    ];
    for (name, setup, expected) in rows {
        let mut caller = Caller::new();
        setup(&mut caller);
        let forge = caller.domain.config.forge_connector;
        let copies = if caller.copy { Some(&caller.domain.forge) } else { None };
        assert_eq!(caller_person(forge, &caller.caller, copies), expected, "{name}");
    }
}

#[expect(clippy::struct_field_names, reason = "the fixture holds a domain beside its caller")]
struct Caller {
    domain: crate::Domain,
    caller: Box<tasks::RunContext>,
    copy: bool,
}

fn set_kind(caller: &mut tasks::RunContext, kind: u16) {
    let tasks::Contract::Change { connector, words, choices, .. } = caller.contract.clone() else {
        unreachable!("a change contract")
    };
    caller.contract = tasks::Contract::Change { connector, kind, words, choices };
}

fn verdict() -> tasks::Contract {
    tasks::Contract::Verdict { choices: Box::new([]) }
}

impl Caller {
    fn new() -> Self {
        let (mut domain, env, task) = crate::tests::live_task(None, tasks::Executor::Agent { charter: 1 });
        let mut caller = test_access::core(&domain.engine).tasks.run_context(task).expect("caller facts");
        let forge = domain.config.forge_connector;
        let (change, chat) = (task.saturating_add(1), task.saturating_add(2));
        caller.contract = tasks::Contract::Change { connector: forge, kind: 2, words: 1, choices: Box::new([]) };
        caller.requester = tasks::Party::Task(change);
        caller.lineage = Box::new([AncestorContext {
            task: change,
            executor: tasks::Executor::Procedure { connector: forge, code: crate::route::forge_route::CHANGE_CODE },
            contract: caller.contract.clone(),
            requester: tasks::Party::Task(chat),
            work: Some(jig_domain_contract::ops::WorkBinding {
                name: b"change".as_slice().into(),
                revision: 1,
                recipe: None,
                charters: 0,
            }),
            flags: caller.flags,
        }]);
        caller.served_chat = Some(ChatContext { task: chat, requester: tasks::Party::Person(9) });
        domain.forge.restore_begin(env.wall);
        let copy = forge::CopyRecord::new(chat, forge::tag(1, 1), FORGE_COMMIT);
        forge::step(
            &mut domain.forge,
            &env.with(env.limits.forge),
            forge::Event::Restore { record: forge::Stored::Copy(Box::new(copy)) },
            &mut Queue::uncapped(),
        );
        Self { domain, caller, copy: true }
    }
}

fn chat_context() -> tasks::RunContext {
    let mut chat = goal_hold::holder(Box::new([]));
    chat.task = CHAT;
    chat.root = CHAT;
    chat.requester = tasks::Party::Person(PERSON);
    chat.executor = tasks::Executor::Agent { charter: COPY_CHAT_CHARTER };
    chat
}

fn asker_context(lineage: Box<[AncestorContext]>) -> tasks::RunContext {
    let mut asker = chat_context();
    asker.task = ASKER;
    asker.requester = tasks::Party::Task(CHAT);
    asker.executor = tasks::Executor::Procedure { connector: 1, code: crate::route::forge_route::CHANGE_CODE };
    asker.lineage = lineage;
    asker
}

fn offer(state: forge::CopyOfferState) -> forge::CopyOffer {
    forge::CopyOffer {
        wake: false,
        landing: None,
        kept_at: Wall::EPOCH,
        goals: Box::default(),
        documents: None,
        number: 1,
        commit: BASE,
        base: BASE,
        finish: forge::FinishHook::Other,
        title: b"Offer".as_slice().into(),
        body: Box::new([]),
        repairs: None,
        state,
        way: Some(b"change".as_slice().into()),
        revision: 0,
        recipe: Box::new([]),
        spend: None,
        prompt: Box::new([]),
        hook: None,
        recipe_digest: Some([7; 32]),
    }
}

/// A domain whose chat has a copy with one offer in this state, or none.
fn with_copy(state: Option<forge::CopyOfferState>) -> (crate::Domain, skein_lib::Env<crate::Limits>) {
    let (mut domain, env) = crate::tests::resume_fixture::root();
    if let Some(state) = state {
        let mut row = forge::CopyRecord::new(CHAT, 1, BASE);
        row.offer = Some(offer(state));
        row.next_offer = 2;
        domain.forge.restore_begin(env.wall);
        let forge_env = crate::translate::environment_forge(&env);
        forge::step(
            &mut domain.forge,
            &forge_env,
            forge::Event::Restore { record: forge::Stored::Copy(Box::new(row)) },
            &mut Queue::uncapped(),
        );
    }
    (domain, env)
}

fn ancestor(task: u64) -> AncestorContext {
    AncestorContext {
        task,
        executor: tasks::Executor::Agent { charter: 1 },
        contract: tasks::Contract::Report { words: 1 },
        requester: tasks::Party::Task(CHAT),
        work: None,
        flags: tasks::Flags::PLAIN,
    }
}

/// How the chat stands when it judges.
#[derive(Clone, Copy, Debug)]
enum Standing {
    Open,
    WithoutPerson,
    Closed,
    Judged,
}

/// One question put to the chat: its copy, how it stands, whether jig found the asker open, the asker's
/// ancestors, and what is judged: the person and asker, or the feedback that refuses.
struct Put {
    copy: Option<forge::CopyOfferState>,
    standing: Standing,
    asker_open: bool,
    lineage: Box<[AncestorContext]>,
    judged: Result<(u64, u64), forge::DecidedFeedback>,
}

fn put(
    copy: Option<forge::CopyOfferState>,
    standing: Standing,
    asker_open: bool,
    lineage: Box<[AncestorContext]>,
    judged: Result<(u64, u64), forge::DecidedFeedback>,
) -> Put {
    Put { copy, standing, asker_open, lineage, judged }
}

#[test]
fn a_copy_chat_answers_only_an_open_question_of_its_own_work_that_it_has_not_judged() {
    use forge::CopyOfferState::{Retired, Standing as Waiting, Started};
    use forge::DecidedFeedback::{AlreadyJudged, NotCopy, NotOpen, NotWork};
    let started = Started { task: ASKER };
    let rows = [
        put(None, Standing::Open, true, Box::new([]), Err(NotCopy)),
        put(Some(started), Standing::WithoutPerson, true, Box::new([]), Err(NotCopy)),
        put(Some(started), Standing::Closed, true, Box::new([]), Err(NotOpen(QUESTION))),
        // Jig supplies no asker for a question that is not open in the chat's inbox.
        put(Some(started), Standing::Open, false, Box::new([]), Err(NotOpen(QUESTION))),
        // An offer no work was started from, or one retired, makes the question none of the chat's work.
        put(Some(Waiting), Standing::Open, true, Box::new([]), Err(NotWork(QUESTION))),
        put(Some(Retired), Standing::Open, true, Box::new([]), Err(NotWork(QUESTION))),
        put(Some(started), Standing::Open, true, Box::new([]), Ok((PERSON, ASKER))),
        // A question of a task below the work started is the work's too.
        put(Some(Started { task: 31 }), Standing::Open, true, Box::new([ancestor(31)]), Ok((PERSON, ASKER))),
        put(Some(started), Standing::Judged, true, Box::new([]), Err(AlreadyJudged(QUESTION))),
    ];
    for Put { copy, standing, asker_open, lineage, judged } in rows {
        let (mut domain, _) = with_copy(copy);
        let mut chat = chat_context();
        match standing {
            Standing::Open => {}
            Standing::WithoutPerson => chat.requester = tasks::Party::Deployment { project: 1 },
            Standing::Closed => chat.in_grace = true,
            Standing::Judged => domain.forge.keep_chat_card(forge::ChatCard {
                chat: CHAT,
                card: 20,
                asker: ASKER,
                question: QUESTION,
                reach: temper_protocol_reaches::Reach {
                    kind: temper_protocol_reaches::Kind::Implementation,
                    class: temper_protocol_reaches::Class::MustAsk,
                    reason: temper_protocol_reaches::Reason::Kind,
                    under: 0,
                    sets: 0,
                    matched: 0,
                    dial: temper_protocol_reaches::Dial::AsSet,
                    words: None,
                },
            }),
        }
        let asker = asker_context(lineage);
        let found = if asker_open { Some(&asker) } else { None };
        let got = match answerable_chat_question(&domain.forge, &chat, QUESTION, found) {
            Ok((person, asker)) => Ok((person, asker.task)),
            Err(feedback) => Err(feedback),
        };
        assert_eq!(got, judged, "{copy:?}, {standing:?}, asker open {asker_open}");
    }
}

fn decided_call(answers: Option<u64>) -> forge::DecidedCall {
    forge::DecidedCall {
        question: b"Which?".as_slice().into(),
        options: Box::new([b"Small".as_slice().into(), b"Broad".as_slice().into()]),
        took: 0,
        why: b"The choice is the person's.".as_slice().into(),
        kind: temper_protocol_reaches::Kind::Implementation,
        paths: Box::new([]),
        under: 0,
        answers,
    }
}

/// What a copy chat's `decided` call hands the forge: its question's facts, or the call refused outright.
fn judge(chat: &tasks::RunContext, asker: &tasks::RunContext, answers: Option<u64>, copy: bool) -> Option<crate::Work> {
    let (mut domain, env) = with_copy(copy.then_some(forge::CopyOfferState::Started { task: ASKER }));
    let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
    let mut answering = None;
    if let Some(question) = answers {
        answering = Some(jig_domain_contract::requests::Answering {
            question,
            asker: Some(Box::new(asker.clone())),
            words: Some(b"Which?".as_slice().into()),
        });
    }
    let key = crate::CallKey { task: CHAT, attempt: 1, completion: 1, position: 1 };
    super::call(
        &mut domain,
        &env,
        &mut decision,
        skein_lib::ReplyTo::new(skein_lib::Token::new(5)),
        key,
        decided_call(answers),
        chat,
        answering.as_ref(),
    );
    domain.work.pop()
}

#[test]
fn always_in_either_tasks_words_lifts_the_askers_classes() {
    // (the chat's words, the change's words, whether the judgement is made without the classes)
    for (chat_words, asker_words, always) in [
        (b"Make the change".as_slice(), b"Checked changes".as_slice(), false),
        (b"Make the change\nAsks: always", b"Checked changes", true),
        (b"Make the change", b"Checked changes\nAsks: always", true),
        (b"Make the change", b"Asks: always\nChecked changes", true),
        (b"Make the change", b"Checked changes Asks: always", false),
    ] {
        let mut chat = chat_context();
        chat.spec.words = chat_words.into();
        let mut asker = asker_context(Box::new([]));
        asker.spec.words = asker_words.into();
        let Some(crate::Work::Forge(forge::Event::Decided { always: lifted, answering, party, task, .. })) =
            judge(&chat, &asker, Some(QUESTION), true)
        else {
            panic!("the chat's judgement of its work's question reaches the forge")
        };
        assert_eq!((lifted, party, task), (always, PERSON, CHAT), "{chat_words:?} {asker_words:?}");
        let (answer, _) = answering.expect("the question judged");
        assert_eq!((answer.asker, answer.question), (ASKER, QUESTION));
    }
}

#[test]
fn control_lets_a_copy_chat_steer_its_work_not_decide_without_a_work_question() {
    let chat = chat_context();
    let asker = asker_context(Box::new([]));
    assert!(judge(&chat, &asker, None, true).is_none(), "refused at the root, no judgement reaches the forge");
    let Some(crate::Work::Forge(forge::Event::Decided { party, task, answering: None, .. })) =
        judge(&chat, &asker, None, false)
    else {
        panic!("a task that is no copy chat decides for its own person")
    };
    assert_eq!((party, task), (PERSON, CHAT));
}
