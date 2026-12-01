//! A connector makes its person question in this decision (jig/docs/design/domain/engine/peers.md, 5).
use super::{Core, Env, Limits, Output, Queue, ReplyTo, Request, Work, task_operation, tasks};
use crate::{admission::batches::PreparedPartyPerson, routing::flight::Internal};
use alloc::boxed::Box;
use jig_domain_contract::{
    self as contract,
    procedures::{self, PersonQuestion, PersonQuestionRefused, QuestionBy},
};
use skein_lib::Token;

#[derive(Hash, Debug)]
pub(crate) struct Making {
    pub(crate) connector: u16,
    pub(crate) request: Token,
    pub(crate) task: u64,
    pub(crate) by: QuestionBy,
}

enum Prepared {
    Task { from: u64, batch: Box<[tasks::New; 1]> },
    Party(Box<PreparedPartyPerson>),
}

pub(super) fn make(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    connector: u16,
    question: PersonQuestion,
) -> Queue<Output> {
    let (request, by) = (question.request, question.by);
    let prepared = prepare(core, env, question);
    make_prepared(core, env, work, (connector, request, by), prepared)
}

pub(super) fn approval(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    connector: u16,
    approval: procedures::PersonApproval,
) -> Queue<Output> {
    let procedures::PersonApproval { request, task, address, words, state, part } = approval;
    let prepared = prepare_task(core, env, task, address, words, tasks::Contract::Approval { state, part });
    make_prepared(core, env, work, (connector, request, QuestionBy::Task(task)), prepared)
}

fn make_prepared(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    (connector, request, by): (u16, Token, QuestionBy),
    prepared: Result<Prepared, PersonQuestionRefused>,
) -> Queue<Output> {
    let mut out = Queue::uncapped();
    let prepared = match prepared {
        Ok(prepared) => prepared,
        Err(why) => {
            answer(&mut out, connector, request, Err(why));
            return out;
        }
    };
    match prepared {
        Prepared::Task { from, batch } => {
            let [member] = batch.as_ref();
            let reply_to = question_reply(core, connector, request, by, member.number);
            task_operation(
                core,
                env,
                work,
                tasks::Event::MakeApplicationDelegate { reply_to, reads_project: false, task: from, batch },
            )
        }
        Prepared::Party(prepared) => {
            let reply = question_reply(core, connector, request, by, prepared.number());
            make_party_person(work, prepared.bind(reply));
            out
        }
    }
}

fn question_reply(core: &mut Core, connector: u16, request: Token, by: QuestionBy, task: u64) -> ReplyTo {
    ReplyTo::new(core.internal(Internal::PersonQuestion(Making { connector, request, task, by })))
}

fn prepare(core: &mut Core, env: &Env<Limits>, question: PersonQuestion) -> Result<Prepared, PersonQuestionRefused> {
    let PersonQuestion { by, project, address, words, report, .. } = question;
    match by {
        QuestionBy::Task(task) => {
            prepare_task(core, env, task, address, words, tasks::Contract::Report { words: report })
        }
        QuestionBy::Party(person) => match core.prepare_party_person(env, project, person, address, words, report) {
            Ok(made) => Ok(Prepared::Party(Box::new(made))),
            Err(why) => Err(PersonQuestionRefused::Party(why)),
        },
    }
}

fn prepare_task(
    core: &mut Core,
    env: &Env<Limits>,
    task: u64,
    address: tasks::PersonAddress,
    words: Box<[u8]>,
    contract: tasks::Contract,
) -> Result<Prepared, PersonQuestionRefused> {
    let context = core.tasks.delegation(task).ok_or(PersonQuestionRefused::Task(tasks::Refusal::Tree))?;
    let seed = core.application_delegate_seed(task).ok_or(PersonQuestionRefused::Task(tasks::Refusal::Tree))?;
    let spec = tasks::Spec { words, job: None, asks: false, parameters: Box::new([]), inputs: Box::new([]) };
    let member = match seed.person_member(task, &context, address, spec, contract) {
        Ok(made) => made,
        Err(why) => return Err(PersonQuestionRefused::Task(why)),
    };
    let batch = Box::new([member]);
    match core.check_make_batch(
        &env.limits,
        tasks::Party::Task(task),
        tasks::MakeOrigin::ApplicationDelegate,
        batch.as_ref(),
        &[],
    ) {
        Ok(()) => Ok(Prepared::Task { from: task, batch }),
        Err(why) => Err(PersonQuestionRefused::Task(why)),
    }
}

pub(super) fn make_party_person(work: &mut Queue<Work>, made: procedures::PartyPerson) {
    let procedures::PartyPerson { reply, person, member, opens: (period, pool) } = made;
    if let Some(open) = period {
        work.push(Work::Event(crate::CoreEvent::Tasks(crate::funding::pools::open_period(open))));
    }
    if let Some(open) = pool {
        work.push(Work::Event(crate::CoreEvent::Tasks(crate::funding::pools::carve_pool(open))));
    }
    work.push(Work::Event(crate::CoreEvent::Tasks(tasks::Event::Make {
        reads_project: false,
        maker: Some(person),
        places: Box::new([]),
        reply_to: reply,
        creator: tasks::Party::Person(person),
        batch: Box::new([member]),
    })));
}

pub(crate) fn refused(core: &Core, out: &mut Queue<Output>, making: Making, problem: tasks::Problem) {
    let why = match making.by {
        QuestionBy::Task(_) => PersonQuestionRefused::Task(problem.why),
        QuestionBy::Party(_) => PersonQuestionRefused::Party(crate::routing::refusals::permanent_task_refusal(
            core,
            problem.task,
            problem.why,
        )),
    };
    answer(out, making.connector, making.request, Err(why));
}

pub(crate) fn answer(
    out: &mut Queue<Output>,
    connector: u16,
    request: Token,
    made: Result<u64, PersonQuestionRefused>,
) {
    out.push(Output::Port(Request::Ask(
        contract::Connector(connector),
        contract::Ask::Procedures(procedures::Ask::PersonQuestionMade { request, made }),
    )));
}
