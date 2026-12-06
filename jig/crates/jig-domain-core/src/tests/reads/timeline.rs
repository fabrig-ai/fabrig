use crate::engine::{Peer, store as engine_store};
use crate::reads;
use crate::tests::*;
use tasks::timeline::{
    NeedIdentity, NeedObject, NeedQuestion, NeedScope, NeedText, TimelineEvent, TimelineKind, TimelineRow, TimelineTask,
};

#[test]
fn timeline_completion_proves_project_visibility_and_hides_other_parties_words() {
    let (mut core, limits) = watch_core();
    let owner = core.tasks.task(1).expect("live task").project;
    for project in [owner, owner + 99] {
        let Peer::Store(engine_store::Out::Load { load, range: engine_store::Range::Read(range) }) =
            read_start(&mut core, &limits, 10, reads::Read::Timeline { task: 1, after: None })
        else {
            panic!("retained read")
        };
        let task = TimelineTask { task: 1, title: Box::from(&b"title"[..]) };
        let mut events = List::with_capacity(2);
        events
            .push(TimelineEvent {
                task: task.clone(),
                number: 2,
                at: Wall::from_nanos(10),
                kind: TimelineKind::Words { sender: range.party, snippet: Some(Box::from(&b"mine"[..])) },
            })
            .unwrap();
        events
            .push(TimelineEvent {
                task,
                number: 1,
                at: Wall::from_nanos(9),
                kind: TimelineKind::Words { sender: range.party + 1, snippet: Some(Box::from(&b"private"[..])) },
            })
            .unwrap();
        let answer = loaded_answer(
            &mut core,
            &limits,
            load,
            engine_store::Answer::Rows(engine_store::Rows::Timeline(Box::new(reads::TimelineRows {
                task: 1,
                project,
                page: Ok(reads::TimelinePage { events, next: None }),
            }))),
        )
        .expect("one terminal");
        if project == owner {
            let reads::Answer::Timeline(page) = answer else { panic!("{answer:?}") };
            assert_eq!(
                page.events.get(0).unwrap().kind,
                TimelineKind::Words { sender: range.party, snippet: Some(Box::from(&b"mine"[..])) }
            );
            assert_eq!(
                page.events.get(1).unwrap().kind,
                TimelineKind::Words { sender: range.party + 1, snippet: None }
            );
        } else {
            assert_eq!(answer, reads::Answer::None(reads::Why::Unknown));
        }
        core.reclaim();
    }
}

const ROOT: u64 = 1;
const PARENT: u64 = 2;
const ASKER: u64 = 3;
const PROJECT: u32 = 1;
const FIRST: u64 = 1;
const RESOLVER: u64 = 2;
const OTHER: u64 = 3;
const REPLY: ReplyTo = ReplyTo::new(Token::new(90));
const QUESTION: u64 = 21;

fn history_step(core: &mut Core, limits: &Limits, at: u64, event: tasks::Event) -> Box<[TimelineRow]> {
    let env = Env { now: Time::from_nanos(at), wall: Wall::from_nanos(at), limits: *limits };
    let mut child = Queue::uncapped();
    tasks::step(&mut core.tasks, &env.with(limits.tasks), event, &mut child);
    let mut out = crate::routing::task::tag_task_outputs(core, &env, child);
    let mut facts = List::with_capacity(out.len());
    while let Some(output) = out.pop() {
        if let Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Timeline(fact))))) = output {
            facts.push(*fact).expect("subset of outputs");
        }
    }
    core.reclaim();
    facts.into_boxed()
}

fn tree() -> (Core, Limits) {
    let (mut core, limits) = tree_core();
    let root = new_row(&core, ROOT, tasks::Funder::Period { project: PROJECT, period: 1 }, Some(1));
    fixtures::make_batch(&mut core, &limits, tasks::Party::Person(FIRST), Box::new([root]));
    let mut parent = new_row(&core, PARENT, tasks::Funder::Task(ROOT), None);
    parent.authority.budget.spend = 50;
    parent.numbers.budget = 50;
    fixtures::make_batch(&mut core, &limits, tasks::Party::Task(ROOT), Box::new([parent]));
    let mut asker = new_row(&core, ASKER, tasks::Funder::Task(PARENT), None);
    asker.spec.words = Box::from(&b"Closing review\nCheck the work."[..]);
    fixtures::make_batch(&mut core, &limits, tasks::Party::Task(PARENT), Box::new([asker]));
    let root = core.tasks.task(ROOT).unwrap().clone();
    let mut parent = core.tasks.task(PARENT).unwrap().clone();
    parent.closer = Some(ASKER);
    let mut closer = core.tasks.task(ASKER).unwrap().clone();
    closer.purpose = tasks::TaskPurpose::Closer;
    let ledger = *core.tasks.funding(root.funder).unwrap();
    fixtures::restore(&mut core, &limits, Box::new([root, parent, closer]));
    send_task(&mut core, &limits, tasks::Event::Restore { record: tasks::Stored::Ledger(ledger) });
    send_task(&mut core, &limits, tasks::Event::Check);
    assert!(core.tasks.checked());
    send_task(&mut core, &limits, tasks::Event::Restored);
    core.lifecycle.set_opened_for_test(true);
    (core, limits)
}

fn word(number: u64, from: tasks::Party, kind: tasks::MessageKind, words: &[u8], at: u64) -> tasks::Word {
    tasks::Word {
        number,
        from,
        kind,
        words: Box::from(words),
        at: Wall::from_nanos(at),
        hits: 1,
        eligible: true,
        each: false,
        passed: None,
    }
}

fn ask(core: &mut Core, limits: &Limits, message: u64, held_until: Option<Wall>, at: u64) -> Box<[TimelineRow]> {
    let mut word = word(message, tasks::Party::Task(ASKER), tasks::MessageKind::Question, b"Keep both?", at);
    word.passed = Some(tasks::Passed { task: PARENT, requester: true });
    history_step(
        core,
        limits,
        at,
        tasks::Event::PersonQuestion { reply_to: REPLY, project: PROJECT, task: ROOT, person: FIRST, held_until, word },
    )
}

fn inbox(core: &Core, person: u64, message: u64) -> Option<people::Entry> {
    let mut found = None;
    for row in core.people.inbox_needs(person)? {
        if row.kind == (people::EntryKind::Question { message }) {
            assert!(found.is_none(), "one Inbox route per question and party");
            found = Some(row);
        }
    }
    found
}

fn one_need(rows: &[TimelineRow]) -> &TimelineRow {
    let mut found = None;
    for row in rows {
        if row.address == row.event.task.task
            && let TimelineKind::NeedAsked { .. } | TimelineKind::NeedAnswered { .. } = row.event.kind
        {
            assert!(found.is_none(), "one event, not another relay or retry");
            found = Some(row);
        }
    }
    found.expect("one retained need event")
}

fn assert_copies(rows: &[TimelineRow], source: &TimelineRow, expected: &[u64]) {
    let mut addresses = List::with_capacity(u32::try_from(expected.len()).unwrap());
    for row in rows {
        if let TimelineKind::NeedAsked { .. } | TimelineKind::NeedAnswered { .. } = row.event.kind {
            assert_eq!(row.event, source.event);
            addresses.push(row.address).expect("one per timeline");
        }
    }
    assert_eq!(addresses.as_slice(), expected);
}

#[test]
fn a_held_closer_question_records_the_first_visible_offer_and_the_real_answerer() {
    let (mut core, limits) = tree();
    assert_eq!(ask(&mut core, &limits, QUESTION, Some(Wall::from_nanos(10)), 4).as_ref(), &[]);
    assert!(core.tasks.question_ticket(ROOT, QUESTION).is_some(), "question admitted");
    assert_eq!(inbox(&core, FIRST, QUESTION), None);
    let offer = |holder| tasks::Event::PassQuestion {
        asker: ASKER,
        question: QUESTION,
        offer: tasks::QuestionOffer { holder, since: Wall::from_nanos(6), relay: None, holding: None, context: None },
    };
    let asked = history_step(&mut core, &limits, 6, offer(tasks::EscalationHolder::Person(FIRST)));
    assert_eq!(inbox(&core, FIRST, QUESTION).unwrap().task, ASKER, "the held question uses its offered link");
    let asked_rows = asked;
    let asked = one_need(&asked_rows);
    assert_copies(&asked_rows, asked, &[PARENT, ROOT, ASKER]);
    assert_eq!(asked.event.task, TimelineTask { task: ASKER, title: Box::from(&b"Closing review"[..]) });
    assert_eq!(asked.event.at, Wall::from_nanos(6));
    let key = NeedIdentity { task: ASKER, object: NeedObject::Question { message: QUESTION } };
    assert_eq!(
        asked.event.kind,
        TimelineKind::NeedAsked {
            need: key,
            question: NeedQuestion::Question { words: NeedText { bytes: Box::from(&b"Keep both?"[..]), cut: false } },
            scope: NeedScope { project: PROJECT, audience: Box::new([tasks::PersonAddress::Person(FIRST)]) },
        }
    );
    assert_eq!(history_step(&mut core, &limits, 7, offer(tasks::EscalationHolder::Person(FIRST))).as_ref(), &[]);
    let answer = |number| tasks::Event::AnswerOfferedQuestion {
        reply_to: REPLY,
        project: PROJECT,
        asker: ASKER,
        word: word(number, tasks::Party::Person(FIRST), tasks::MessageKind::Answer { question: QUESTION }, b"Yes", 8),
    };
    let answered = history_step(&mut core, &limits, 8, answer(22));
    let answered_rows = answered;
    let answered = one_need(&answered_rows);
    assert_copies(&answered_rows, answered, &[PARENT, ROOT, ASKER]);
    assert_eq!(
        answered.event.kind,
        TimelineKind::NeedAnswered {
            need: key,
            actor: tasks::Party::Person(FIRST),
            choice: None,
            scope: NeedScope { project: PROJECT, audience: Box::new([tasks::PersonAddress::Person(FIRST)]) },
        }
    );
    assert_eq!(
        core.tasks.task(ASKER).unwrap().inbox.first().unwrap().from,
        tasks::Party::Task(PARENT),
        "delivery sender is rewritten"
    );
    assert_eq!(inbox(&core, FIRST, QUESTION), None);
    assert_eq!(history_step(&mut core, &limits, 9, answer(23)).as_ref(), &[]);

    let asked = ask(&mut core, &limits, 24, None, 10);
    assert_eq!(inbox(&core, FIRST, 24).unwrap().task, ROOT);
    let TimelineKind::NeedAsked { need, .. } = one_need(&asked).event.kind else { panic!("direct ask: {asked:?}") };
    assert_eq!(need, NeedIdentity { task: ROOT, object: NeedObject::Question { message: 24 } });
    core.counters.deployment.messages = 24;
    let withdrawn = history_step(
        &mut core,
        &limits,
        11,
        tasks::Event::CancelQuestion { reply_to: REPLY, task: ASKER, question: 24 },
    );
    assert_eq!(withdrawn.as_ref(), &[], "withdrawal is not an answer");
    assert_eq!(inbox(&core, FIRST, 24), None);
    cold_reads(core::slice::from_ref(&answered.event), &[(FIRST, &[8]), (OTHER, &[])]);
}

fn cold_reads(events: &[TimelineEvent], expected: &[(u64, &[u64])]) {
    let (mut cold, mut limits) = watch_core();
    limits.people.people = 3;
    limits.people.holdings = 3;
    limits.people.sign_ins = 3;
    let mut identity = cold.people.identity(FIRST).unwrap().clone();
    cold.people =
        people::Domain::new(&limits.people, Box::new([]), cold.settings.configured().deployment_provider, Box::new([]));
    cold.people.start_restore(Wall::EPOCH);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people };
    let mut out = Queue::uncapped();
    for (number, login) in [(FIRST, b"first".as_slice()), (RESOLVER, b"resolver"), (OTHER, b"other")] {
        identity.login = Box::from(login);
        identity.key.subject = Box::new([u8::try_from(number).unwrap()]);
        for record in [
            people::Stored::Person { number, identity: identity.clone() },
            people::Stored::SignIn {
                number: 10_u64.checked_add(number).unwrap(),
                person: number,
                expires: Wall::from_nanos(1_000),
            },
        ] {
            people::step(&mut cold.people, &env, people::Event::Restore { record }, &mut out);
        }
    }
    people::step(
        &mut cold.people,
        &env,
        people::Event::Restore {
            record: people::Stored::Roles {
                project: PROJECT,
                holdings: Box::new([
                    people::Holding { person: FIRST, role: people::Role::Owner },
                    people::Holding { person: RESOLVER, role: people::Role::Member },
                    people::Holding { person: OTHER, role: people::Role::Member },
                ]),
            },
        },
        &mut out,
    );
    finish_people(&mut cold.people, &env);
    assert!(cold.tasks.task(ASKER).is_none(), "no live asker, question or relay participates in completion");
    let last = events.last().expect("raw page with at least one row");
    let next = Some(reads::TimelinePosition {
        task: ROOT,
        at: tasks::Newest::of(last.at.as_nanos()),
        source: last.task.task,
        number: last.number,
    });
    for (party, walls) in expected {
        let Peer::Store(engine_store::Out::Load { load, .. }) = read_start(
            &mut cold,
            &limits,
            10_u64.checked_add(*party).unwrap(),
            reads::Read::Timeline { task: ROOT, after: None },
        ) else {
            panic!("retained read")
        };
        let answer = loaded_answer(
            &mut cold,
            &limits,
            load,
            engine_store::Answer::Rows(engine_store::Rows::Timeline(Box::new(reads::TimelineRows {
                task: ROOT,
                project: PROJECT,
                page: Ok(reads::TimelinePage { events: List::from_boxed(Box::from(events)), next }),
            }))),
        );
        let Some(reads::Answer::Timeline(page)) = answer else { panic!("{answer:?}") };
        let mut visible = List::with_capacity(page.events.len());
        for event in &page.events {
            visible.push(event.at.as_nanos()).unwrap();
        }
        assert_eq!(visible.as_slice(), *walls, "party {party}");
        assert_eq!(page.next, next, "filtered rows still advance the cursor");
        for received in &page.events {
            assert!(events.contains(received), "completion preserves the owner payload");
        }
        cold.reclaim();
    }
}

#[test]
fn a_new_requester_can_see_their_resolution_but_does_not_inherit_the_ask() {
    let (mut core, limits) = tree();
    let asked = ask(&mut core, &limits, QUESTION, None, 4);
    let asked = one_need(&asked);
    history_step(
        &mut core,
        &limits,
        5,
        tasks::Event::Move {
            reply_to: REPLY,
            person: RESOLVER,
            period: 1,
            pool_budget: 200,
            period_budget: 1_000,
            operation: tasks::Move { task: ROOT, reason: Box::from(&b"take over"[..]) },
        },
    );
    assert_eq!(core.tasks.task(ROOT).unwrap().requester, tasks::Party::Person(RESOLVER));
    let answered = history_step(
        &mut core,
        &limits,
        8,
        tasks::Event::PersonQuestionAnswer {
            reply_to: REPLY,
            project: PROJECT,
            asked: ROOT,
            person: RESOLVER,
            question: QUESTION,
            notice: 23,
            word: word(
                22,
                tasks::Party::Person(RESOLVER),
                tasks::MessageKind::Answer { question: QUESTION },
                b"Yes",
                8,
            ),
        },
    );
    let answered_rows = answered;
    let answered = one_need(&answered_rows);
    assert_copies(&answered_rows, answered, &[PARENT, ROOT, ASKER]);
    assert_eq!(
        answered.event.kind,
        TimelineKind::NeedAnswered {
            need: NeedIdentity { task: ROOT, object: NeedObject::Question { message: QUESTION } },
            actor: tasks::Party::Person(RESOLVER),
            choice: None,
            scope: NeedScope { project: PROJECT, audience: Box::new([tasks::PersonAddress::Person(FIRST)]) },
        }
    );
    assert_eq!(core.tasks.task(ASKER).unwrap().inbox.first().unwrap().from, tasks::Party::Task(PARENT));
    cold_reads(&[answered.event.clone(), asked.event.clone()], &[(FIRST, &[8, 4]), (RESOLVER, &[8]), (OTHER, &[])]);
}

#[test]
fn person_choice_and_task_decision_needs_keep_the_admitted_options() {
    let (mut core, mut limits) = tree();
    limits.tasks.contract_choices = 2;
    let mut form = new_row(&core, 4, tasks::Funder::Task(PARENT), None);
    form.spec.words = Box::from(&b"Which option?"[..]);
    form.executor = tasks::Executor::Person(tasks::PersonAddress::Person(FIRST));
    form.contract = tasks::Contract::Verdict {
        choices: Box::new([ops::Verdict { code: 7, words: 64, followups: 0, fields: Box::new([]) }]),
    };
    let asks = history_step(
        &mut core,
        &limits,
        2,
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: REPLY,
            creator: tasks::Party::Task(PARENT),
            batch: Box::new([form]),
        },
    );
    let form_need = NeedIdentity { task: 4, object: NeedObject::PersonTask };
    let TimelineKind::NeedAsked { need, question: NeedQuestion::PersonTask { form, .. }, .. } =
        one_need(&asks).event.kind
    else {
        panic!("person form: {asks:?}")
    };
    assert_eq!(need, form_need);
    assert_eq!(form, tasks::timeline::PersonForm::Choice);
    let answer = |code| tasks::Event::AnswerPerson {
        reply_to: REPLY,
        task: 4,
        person: FIRST,
        result: tasks::TaskResult::Verdict { code, words: Box::from(&b"private rationale"[..]), fields: Box::new([]) },
    };
    assert_eq!(history_step(&mut core, &limits, 3, answer(6)).as_ref(), &[]);
    let accepted = history_step(&mut core, &limits, 4, answer(7));
    assert_resolution(one_need(&accepted), form_need, FIRST, b"7");

    let proposal = tasks::Proposal {
        number: 31,
        proposer: ASKER,
        project: PROJECT,
        reason: Box::from(&b"Let me delegate"[..]),
        as_holder: false,
        action: tasks::ProposalAction::Batch(Box::new([new_row(&core, 5, tasks::Funder::Task(ASKER), None)])),
        state: tasks::ProposalState::Pending {
            holder: tasks::ProposalHolder::Person(FIRST),
            since: Wall::from_nanos(5),
            holding: None,
        },
    };
    let asked = history_step(&mut core, &limits, 5, tasks::Event::Propose { reply_to: REPLY, proposal });
    let proposal_need = NeedIdentity { task: ASKER, object: NeedObject::Proposal { number: 31 } };
    let TimelineKind::NeedAsked { need, question: NeedQuestion::Proposal { kind, .. }, .. } =
        one_need(&asked).event.kind
    else {
        panic!("proposal ask: {asked:?}")
    };
    assert_eq!(need, proposal_need);
    assert_eq!(kind, tasks::ProposalKind::Batch);
    let rejected = history_step(
        &mut core,
        &limits,
        6,
        tasks::Event::DecideProposal {
            reply_to: REPLY,
            proposer: ASKER,
            proposal: 31,
            message: Some(32),
            by: tasks::Party::Person(FIRST),
            decision: tasks::ProposalDecision::Reject { reason: Box::from(&b"not needed"[..]) },
        },
    );
    assert_resolution(one_need(&rejected), proposal_need, FIRST, b"Reject");
}

#[test]
fn a_role_scoped_escalation_keeps_the_hold_fact_and_accepted_choice() {
    let (mut core, limits) = tree();
    history_step(&mut core, &limits, 4, tasks::Event::HoldTask { task: ASKER, why: tasks::Hold::Budget });
    let revision = core.tasks.escalation(ASKER).unwrap().escalation.revision();
    let asked = history_step(
        &mut core,
        &limits,
        5,
        tasks::Event::RoutedEscalation {
            task: ASKER,
            revision,
            entry: 20,
            holder: tasks::EscalationHolder::Role { project: PROJECT, role: people::Role::Member.number() },
        },
    );
    let asked_rows = asked;
    let asked = one_need(&asked_rows);
    let key = NeedIdentity { task: ASKER, object: NeedObject::Escalation { revision } };
    assert_copies(&asked_rows, asked, &[PARENT, ROOT, ASKER]);
    assert_eq!(
        asked.event.kind,
        TimelineKind::NeedAsked {
            need: key,
            question: NeedQuestion::Escalation { why: tasks::Hold::Budget },
            scope: NeedScope {
                project: PROJECT,
                audience: Box::new([tasks::PersonAddress::Role(people::Role::Member.number())])
            },
        }
    );
    let resolved = history_step(
        &mut core,
        &limits,
        6,
        tasks::Event::DecideEscalation {
            reply_to: REPLY,
            task: ASKER,
            revision,
            entry: None,
            by: tasks::EscalationDecider::Person(RESOLVER),
            decision: tasks::EscalationDecision::Reject { reason: Box::from(&b"private rationale"[..]) },
        },
    );
    let resolved = one_need(&resolved);
    assert_resolution(resolved, key, RESOLVER, b"Leave it");
    cold_reads(&[resolved.event.clone(), asked.event.clone()], &[(FIRST, &[]), (RESOLVER, &[6, 5]), (OTHER, &[6, 5])]);
}

fn assert_resolution(fact: &TimelineRow, key: NeedIdentity, person: u64, label: &[u8]) {
    let TimelineKind::NeedAnswered { need, actor, choice, .. } = &fact.event.kind else {
        panic!("resolution: {fact:?}")
    };
    assert_eq!(*need, key);
    assert_eq!(*actor, tasks::Party::Person(person));
    assert_eq!(choice.as_deref(), Some(label));
}
