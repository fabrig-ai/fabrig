//! The core admits each typed application before its forge connector decides it.
use super::{Domain, Work, forge, forge_route};
use crate::{Application, ApplicationAnswer, Decision, Delivery, Limits, PartyRequest, Request};
use alloc::boxed::Box;
use jig_domain_contract::requests::{NamedTask, PartyFacts, PartyKind};
use jig_domain_core as core;
use jig_domain_core_vocabulary::people;
use skein_lib::{Duration, Env, Queue, ReplyTo, Token};

/// The application's admission as the core decides it, before its owner is named.
pub(super) struct Admission {
    pub(super) reply_to: ReplyTo,
    pub(super) sign_in: u64,
    pub(super) key: [u8; 16],
    pub(super) digest: [u8; 32],
    pub(super) scope: people::ApplicationScope,
    pub(super) carried: Option<core::Carried>,
}

pub(super) fn start(domain: &mut Domain, admission: Admission, request: Application) {
    assert!(domain.application.is_none(), "one application admission value");
    let owner = Token::new(domain.next_application_owner);
    domain.next_application_owner = domain.next_application_owner.checked_add(1).expect("application owner counter");
    let Admission { reply_to, sign_in, key, digest, scope, carried } = admission;
    let scope = application_scope(&request, scope);
    let carried = match &request {
        Application::Try { .. } | Application::Attend(_) | Application::StartTour { .. } => {
            return_unused(domain, carried);
            None
        }
        Application::Checkpoint
        | Application::WriteWays(_)
        | Application::AcceptOffer(_)
        | Application::StartWork(_)
        | Application::StartChat(_)
        | Application::MoveWork { .. }
        | Application::Tier(_)
        | Application::Follow { .. }
        | Application::Forge(_)
        | Application::Dismiss { .. }
        | Application::Looked { .. }
        | Application::SetDial { .. }
        | Application::Overturn { .. }
        | Application::AddDevice(_)
        | Application::LinkAccount(_)
        | Application::RemoveDevice { .. }
        | Application::FileFinding(_)
        | Application::HandFinding(_)
        | Application::AnswerFinding(_)
        | Application::TriageFinding(_) => carried,
    };
    if request == Application::Forge(forge::Ask::StartPlayground) {
        domain.application_playground = Some(super::playground::Context { sign_in, key, carried });
    }
    if let Application::AcceptOffer(_) = &request {
        domain.milestone_caller = Some(super::land_offer::milestone::Caller { sign_in, key, digest });
    }
    domain.application_carried = carried;
    let named_tasks = named_tasks(domain, &request);
    domain.application = Some((owner, request));
    domain.work.push(Work::Engine(jig_domain_core::Event::Party(jig_domain_core::engine::party::In::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party { reply: reply_to, sign_in, key },
            scope,
            jig_domain_contract::ops::Op::Application { connector: domain.config.forge_connector, digest },
        )),
        carrying: Some(core::Carrying::Application { owner, carried, named_tasks }),
        models: Box::new([]),
    })));
}

fn application_scope(request: &Application, scope: people::ApplicationScope) -> people::ApplicationScope {
    match request {
        Application::Forge(
            forge::Ask::SetUp { .. }
            | forge::Ask::RemoveForge { .. }
            | forge::Ask::StartPlayground
            | forge::Ask::EndPlayground
            | forge::Ask::Connect { .. }
            | forge::Ask::Replace { .. }
            | forge::Ask::Install { .. }
            | forge::Ask::LinkClient { .. }
            | forge::Ask::Accept { .. }
            | forge::Ask::WelcomeRepository { .. }
            | forge::Ask::Reachable { .. }
            | forge::Ask::MakeRepository { into: None, .. }
            | forge::Ask::DismissMaking { into: None, .. },
        ) => people::ApplicationScope::Deployment,
        Application::WriteWays(batch) => people::ApplicationScope::Project(batch.project),
        Application::AcceptOffer(call) => people::ApplicationScope::Project(call.project),
        Application::StartWork(call) => people::ApplicationScope::Project(call.project),
        Application::StartChat(call) => people::ApplicationScope::Project(call.project),
        Application::Forge(forge::Ask::Adopt(_)) => scope,
        // These acts check their own scope after authenticating the party. A retired project
        // must get the same tour refusal as an unavailable tour.
        Application::StartTour { .. }
        | Application::Checkpoint
        | Application::MoveWork { .. }
        | Application::Tier(_)
        | Application::Try { .. }
        | Application::AddDevice(_)
        | Application::LinkAccount(_)
        | Application::RemoveDevice { .. }
        | Application::Attend(_)
        | Application::Forge(forge::Ask::SendFile(_) | forge::Ask::FilePiece(_)) => people::ApplicationScope::Own,
        Application::Dismiss {
            what:
                forge::PersonFact::ToBegin { project }
                | forge::PersonFact::GoalFrom { project, .. }
                | forge::PersonFact::KeepAsking { project, .. }
                | forge::PersonFact::Ways { project },
        }
        | Application::Forge(
            forge::Ask::AdoptFirst(forge::boundary::AdoptFirst { project, .. })
            | forge::Ask::MakeRepository { into: Some(forge::MakeInto { project, .. }), .. }
            | forge::Ask::DismissMaking { into: Some(project), .. },
        )
        | Application::Follow { project, .. }
        | Application::Looked { project, .. }
        | Application::SetDial { project, .. }
        | Application::Overturn { project, .. }
        | Application::FileFinding(forge::FileFinding { project, .. })
        | Application::HandFinding(forge::HandFinding { project, .. })
        | Application::AnswerFinding(forge::AnswerFinding { project, .. })
        | Application::TriageFinding(forge::TriageFinding { project, .. }) => {
            people::ApplicationScope::Project(*project)
        }
    }
}

fn named_tasks(domain: &Domain, request: &Application) -> Box<[u64]> {
    match request {
        Application::MoveWork { task } => Box::new([*task]),
        Application::Attend(call) => Box::new([call.chat]),
        Application::StartWork(call) => match call.into {
            Some(task) => Box::new([task]),
            None => Box::new([]),
        },
        Application::AcceptOffer(call) => Box::new([call.task]),
        Application::TriageFinding(call) => super::findings::named_for(domain, call.project, &call.act),
        Application::Checkpoint
        | Application::StartChat(_)
        | Application::StartTour { .. }
        | Application::WriteWays(_)
        | Application::Tier(_)
        | Application::Follow { .. }
        | Application::Forge(_)
        | Application::Dismiss { .. }
        | Application::Looked { .. }
        | Application::SetDial { .. }
        | Application::Overturn { .. }
        | Application::Try { .. }
        | Application::AddDevice(_)
        | Application::LinkAccount(_)
        | Application::RemoveDevice { .. }
        | Application::FileFinding(_)
        | Application::HandFinding(_)
        | Application::AnswerFinding(_) => Box::new([]),
    }
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one admission dispatcher carries the authenticated party beside each application"
)]
pub(super) fn admitted(
    domain: &mut Domain,
    request: Token,
    token: Token,
    owner: Token,
    retention: Duration,
    role: Option<people::Role>,
    person: u64,
    facts: PartyFacts,
    named_tasks: &[NamedTask],
    env: &Env<Limits>,
    decision: &mut Decision,
) {
    let (held, ask) = domain.application.take().expect("one admitted application value");
    assert_eq!(held, owner, "the core admits the application's owner");
    let carried = domain.application_carried.take();
    let admission = super::work::Admission { request, token, retention };
    match ask {
        Application::Checkpoint => {
            return_unused(domain, carried);
            super::checkpoints::admitted(domain, request, token, facts.deployment_role);
        }
        Application::WriteWays(batch) => {
            return_unused(domain, carried);
            super::written::admitted(domain, env, decision, admission, person, *batch, &facts);
        }
        Application::AcceptOffer(call) => {
            let caller = domain.milestone_caller.take().expect("the accept has its original key");
            super::land_offer::admitted(
                domain,
                env,
                decision,
                admission,
                caller,
                person,
                call,
                super::work::named(named_tasks, call.task),
                facts.creating_offer.as_deref(),
            );
        }
        Application::StartWork(call) => {
            super::work::admitted(domain, env, decision, admission, person, *call, &facts, named_tasks);
        }
        Application::StartChat(call) => {
            super::work::chat_admitted(domain, env, decision, admission, person, *call, &facts);
        }
        Application::StartTour { project, name } => {
            use forge::playground_story::TourStart;
            let answer = if facts.kind == PartyKind::Person && project_role(&facts, project).is_some() {
                super::playground::tours::arm(domain, project, person, &name)
            } else {
                TourStart::Refused
            };
            answer_application(domain, env, decision, request, token, forge::Answered::StartTour(answer));
        }
        Application::MoveWork { task } => {
            super::work::move_admitted(
                domain,
                env,
                decision,
                admission,
                person,
                task,
                super::work::named(named_tasks, task),
            );
        }
        Application::Tier(call) => {
            return_unused(domain, carried);
            if project_role(&facts, call.project) != Some(people::Role::Owner)
                && facts.deployment_role != Some(people::Role::Owner)
            {
                let refused = forge::ApplicationOutcome::CoreRefused(people::Refusal::Role { held: role });
                answer_application(domain, env, decision, request, token, forge::Answered::Adopt(refused));
            } else {
                domain.work.push(Work::Forge(forge::Event::TierAct { request, token, party: person, call }));
            }
        }
        Application::FileFinding(call) => {
            let answer = super::findings::file_finding(domain, env, decision, forge::Filer::Party(person), call);
            answer_application(domain, env, decision, request, token, forge::Answered::FileFinding(answer));
        }
        Application::HandFinding(call) => {
            let answer = super::findings::hand_finding(
                domain,
                env,
                decision,
                forge::Filer::Party(person),
                call,
                facts.roster.as_ref(),
            );
            answer_application(domain, env, decision, request, token, forge::Answered::HandFinding(answer));
        }
        Application::AnswerFinding(call) => {
            let answer = super::findings::person::answer(domain, env, decision, person, call, facts.roster.as_ref());
            answer_application(domain, env, decision, request, token, forge::Answered::AnswerFinding(answer));
        }
        Application::TriageFinding(call) => {
            let answer = super::findings::triage_finding(
                domain,
                env,
                decision,
                forge::Filer::Party(person),
                call,
                facts.roster.as_ref(),
                named_tasks,
                None,
            );
            answer_application(domain, env, decision, request, token, forge::Answered::TriageFinding(answer));
        }
        Application::Follow { project, follow, act } => {
            let authorized = match domain.forge.follow(project, follow) {
                Some(setting) => match setting.owner {
                    forge::settings::FollowOwner::Person(owner) => owner == person,
                    forge::settings::FollowOwner::Task(_) => false,
                },
                None => false,
            } || role == Some(people::Role::Owner);
            domain.work.push(Work::Forge(forge::Event::FollowAct {
                request,
                token,
                retention: Some(retention),
                project,
                follow,
                act,
                authorized,
            }));
        }
        Application::Try { account, again } => {
            sweep_answers(domain, env);
            let answer = super::trials::asked(domain, env, person, account, again);
            keep_trial_answer(domain, token, retention, answer, env);
            finished(domain, request, Ok(token));
        }
        Application::AddDevice(call) => domain.work.push(Work::Forge(forge::Event::AddDevice {
            request,
            token,
            party: person,
            person: facts.kind == PartyKind::Person,
            call,
        })),
        Application::LinkAccount(call) => {
            if facts.kind == PartyKind::Person {
                domain.work.push(Work::Forge(forge::Event::LinkAccount { request, token, person: Some(person), call }));
            } else {
                let answer = forge::LinkAccountAnswer::Refused(forge::LinkRefusal::NotAPerson);
                answer_application(domain, env, decision, request, token, forge::Answered::LinkAccount(answer));
            }
        }
        Application::RemoveDevice { number } => {
            domain.work.push(Work::Forge(forge::Event::RemoveDevice { request, token, party: person, number }));
        }
        Application::SetDial { project, position } => {
            domain.work.push(Work::Forge(forge::Event::SetDial { request, token, party: person, project, position }));
        }
        Application::Overturn { project, number } => {
            domain.work.push(Work::Forge(forge::Event::Overturn { request, token, party: person, project, number }));
        }
        Application::Looked { project, act } => {
            domain.work.push(Work::Forge(forge::Event::Looked { request, token, party: person, project, act }));
        }
        Application::Attend(call) => {
            let mut authorized = false;
            for task in named_tasks {
                if task.task == call.chat {
                    authorized = task.live_conversation_requester == Some(person);
                    break;
                }
            }
            domain.work.push(Work::Forge(forge::Event::Attend { request, token, party: person, call, authorized }));
        }
        Application::Dismiss { what } => {
            domain.work.push(Work::Forge(forge::Event::Dismiss { request, token, party: person, what }));
        }
        Application::Forge(forge::Ask::SendFile(call)) => {
            return_unused(domain, carried);
            super::sent_files::start(
                domain,
                env,
                decision,
                admission,
                person,
                facts.kind,
                forge::FileUpload::Start(call),
            );
        }
        Application::Forge(forge::Ask::FilePiece(call)) => {
            return_unused(domain, carried);
            super::sent_files::start(
                domain,
                env,
                decision,
                admission,
                person,
                facts.kind,
                forge::FileUpload::Piece(call),
            );
        }
        Application::Forge(ask) => {
            if let forge::Ask::SetUp { forge: forge::Making::New(forge::ForgeAsk::Owned), .. } = &ask {
                domain.forge.setup_person(request, facts.login);
            }
            if let Some(context) = domain.application_playground.take() {
                if domain.playground_calls.full() {
                    finished(domain, request, Err(people::Again::Busy));
                    return;
                }
                domain.playground_calls.stage(request, context, person);
            }
            domain.work.push(Work::Forge(forge::Event::Application { request, token, retention, ask, role, carried }));
        }
    }
}

fn answer_application(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    request: Token,
    token: Token,
    answer: forge::Answered,
) {
    let mut out = Queue::uncapped();
    domain.forge.answer_application(request, token, answer, &mut out);
    forge_route::outputs(domain, env, decision, &mut out);
}

fn return_unused(domain: &mut Domain, carried: Option<core::Carried>) {
    if let Some(carried) = carried {
        assert!(super::now(domain, unused_carried(carried)), "carried value output door reserved");
    }
}

fn unused_carried(carried: core::Carried) -> Request {
    Request::Party(PartyRequest::Deliver(Delivery::CarriedUnused { number: carried.number }))
}

fn keep_trial_answer(
    domain: &mut Domain,
    token: Token,
    retention: Duration,
    answer: crate::TryAnswer,
    env: &Env<Limits>,
) {
    domain
        .try_answers
        .insert(
            token,
            (
                answer,
                env.now.saturating_add(retention),
                skein_lib::Wall::from_nanos(env.wall.as_nanos().saturating_add(retention.as_nanos())),
            ),
        )
        .expect("one marker per retained key");
}

fn project_role(facts: &PartyFacts, project: u32) -> Option<people::Role> {
    if project == people::DEPLOYMENT {
        return facts.deployment_role;
    }
    for membership in &facts.project_roles {
        if membership.project == project {
            return Some(membership.role);
        }
    }
    None
}

pub(super) fn drop(domain: &mut Domain, owner: Token) {
    if let Some((held, _)) = &domain.application {
        assert_eq!(*held, owner, "drop names the application owner");
        domain.application = None;
        domain.application_playground = None;
        domain.milestone_caller = None;
        domain.application_carried = None;
    }
}

pub(super) fn part(
    domain: &mut Domain,
    request: Token,
    adoption: forge::Adoption,
    repository: skein_forge::api::Repository,
) {
    match forge_route::adopt_repository_part(adoption, repository, domain.config.forge_connector) {
        Some(intent) => super::forge_up(
            domain,
            jig_domain_contract::Up::Requests(jig_domain_contract::requests::Up::Part { request, intent }),
        ),
        None => domain.work.push(Work::Forge(forge::Event::ApplicationAnswered {
            request,
            outcome: people::Outcome::refused(people::Refusal::Unknown),
        })),
    }
}

pub(super) fn finished(domain: &mut Domain, request: Token, outcome: Result<Token, people::Again>) {
    super::forge_up(
        domain,
        jig_domain_contract::Up::Requests(jig_domain_contract::requests::Up::Decided { request, outcome }),
    );
}

pub(super) fn answer(domain: &Domain, token: Token) -> Option<ApplicationAnswer> {
    if let Some(answer) = domain.checkpoints.answer(token) {
        return Some(ApplicationAnswer::Checkpoint(answer));
    }
    if let Some((answer, _, _)) = domain.try_answers.get(&token) {
        return Some(ApplicationAnswer::Try(*answer));
    }
    match domain.forge.application_answer(token) {
        Some(forge::Answered::Tier(answer)) => Some(ApplicationAnswer::Tier(answer)),
        Some(forge::Answered::Follow(words)) => Some(ApplicationAnswer::Follow(words)),
        Some(forge::Answered::Make(answer)) => Some(ApplicationAnswer::Make(answer)),
        Some(forge::Answered::Adopt(answer)) => Some(ApplicationAnswer::Adopt(answer)),
        Some(forge::Answered::Work(answer)) => Some(ApplicationAnswer::Work(answer)),
        Some(forge::Answered::WaysRefused { faults, past }) => Some(ApplicationAnswer::WaysRefused { faults, past }),
        Some(forge::Answered::SetUp(answer)) => Some(ApplicationAnswer::SetUp(answer)),
        Some(forge::Answered::RemoveForge(answer)) => Some(ApplicationAnswer::RemoveForge(answer)),
        Some(forge::Answered::StartPlayground(answer)) => Some(ApplicationAnswer::StartPlayground(answer)),
        Some(forge::Answered::EndPlayground(answer)) => Some(ApplicationAnswer::EndPlayground(answer)),
        Some(forge::Answered::StartTour(answer)) => Some(ApplicationAnswer::StartTour(answer)),
        Some(forge::Answered::File(answer)) => Some(ApplicationAnswer::File(answer)),
        Some(forge::Answered::Connect(answer)) => Some(ApplicationAnswer::Connect(answer)),
        Some(forge::Answered::Reachable(answer)) => Some(ApplicationAnswer::Reachable(answer)),
        Some(forge::Answered::Accept(answer)) => Some(ApplicationAnswer::Accept(answer)),
        Some(forge::Answered::Install(answer)) => Some(ApplicationAnswer::Install(answer)),
        Some(forge::Answered::LinkAccount(answer)) => Some(ApplicationAnswer::LinkAccount(answer)),
        Some(forge::Answered::Dismiss(answer)) => Some(ApplicationAnswer::Dismiss(answer)),
        Some(forge::Answered::Attend(answer)) => Some(ApplicationAnswer::Attend(answer)),
        Some(forge::Answered::Looked(answer)) => Some(ApplicationAnswer::Looked(answer)),
        Some(forge::Answered::SetDial(answer)) => Some(ApplicationAnswer::SetDial(answer)),
        Some(forge::Answered::Overturn(answer)) => Some(ApplicationAnswer::Overturn(answer)),
        Some(forge::Answered::Device(answer)) => Some(ApplicationAnswer::Device(answer)),
        Some(forge::Answered::FileFinding(answer)) => Some(ApplicationAnswer::FileFinding(answer)),
        Some(forge::Answered::HandFinding(answer)) => Some(ApplicationAnswer::HandFinding(answer)),
        Some(forge::Answered::AnswerFinding(answer)) => Some(ApplicationAnswer::AnswerFinding(answer)),
        Some(forge::Answered::TriageFinding(answer)) => Some(ApplicationAnswer::TriageFinding(answer)),
        None => None,
    }
}

// Retained keys outlive these volatile markers.
fn sweep_answers(domain: &mut Domain, env: &Env<Limits>) {
    let mut expired = skein_lib::List::with_capacity(domain.try_answers.len());
    for (token, (_, now, wall)) in &domain.try_answers {
        if *now <= env.now || *wall <= env.wall {
            expired.push(*token).expect("at most one marker per key");
        }
    }
    for token in &expired {
        domain.try_answers.remove(token);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Event, PartyInput};
    use jig_domain_contract::requests::ApplicationScope;

    fn try_with(carried: Option<core::Carried>) -> Event {
        Event::Party(PartyInput::Application {
            scope: ApplicationScope::Own,
            reply_to: ReplyTo::new(Token::new(96)),
            sign_in: 1,
            key: [96; 16],
            digest: [96; 32],
            carried,
            request: Application::Try { account: 1, again: false },
        })
    }

    #[test]
    fn a_making_or_a_dismissal_is_admitted_in_the_scope_its_destination_names() {
        let make = |into| {
            Application::Forge(forge::Ask::MakeRepository {
                forge: 1,
                org: b"org".as_slice().into(),
                name: b"repo".as_slice().into(),
                from: forge::MakeFrom::Empty,
                into,
            })
        };
        let into = |project| Some(forge::MakeInto { project, home: true, host: b"forge.example".as_slice().into() });
        let dismiss = |into| {
            Application::Forge(forge::Ask::DismissMaking {
                forge: 1,
                org: b"org".as_slice().into(),
                name: b"repo".as_slice().into(),
                into,
            })
        };
        let set_up =
            Application::Forge(forge::Ask::SetUp { forge: forge::Making::Kept(1), first: forge::SetUpFirst::Nothing });
        for (name, request, claimed, scope) in [
            ("make into a project, claimed deployment", make(into(2)), ApplicationScope::Deployment, 2),
            ("make into a project, claimed own", make(into(2)), ApplicationScope::Own, 2),
            ("make into none, claimed a project", make(None), ApplicationScope::Project(2), 0),
            ("make into none, claimed own", make(None), ApplicationScope::Own, 0),
            ("dismiss into a project, claimed own", dismiss(Some(1)), ApplicationScope::Own, 1),
            ("dismiss into a project, claimed deployment", dismiss(Some(1)), ApplicationScope::Deployment, 1),
            ("dismiss into none, claimed a project", dismiss(None), ApplicationScope::Project(2), 0),
            ("set up, claimed own", set_up, ApplicationScope::Own, 0),
        ] {
            let expected = if scope == 0 { ApplicationScope::Deployment } else { ApplicationScope::Project(scope) };
            assert_eq!(application_scope(&request, claimed), expected, "{name}");
        }
    }

    #[test]
    fn a_device_registration_is_routed_as_a_persons_only_for_a_person_party() {
        for (kind, person) in [(PartyKind::Person, true), (PartyKind::Service, false)] {
            let (mut domain, env) = crate::tests::resume_fixture::root();
            let owner = Token::new(97);
            let call = forge::AddDevice {
                endpoint: b"http://push.test:4000/push/service".as_slice().into(),
                p256dh: [4; 65],
                auth: [7; 16],
                label: b"service".as_slice().into(),
            };
            domain.application = Some((owner, Application::AddDevice(call.clone())));
            let facts = PartyFacts {
                login: Box::new([]),
                kind,
                deployment_role: None,
                project_roles: Box::new([]),
                creating_offer: None,
                roster: None,
            };
            let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
            admitted(
                &mut domain,
                Token::new(1),
                Token::new(2),
                owner,
                Duration::from_secs(1),
                None,
                7,
                facts,
                &[],
                &env,
                &mut decision,
            );
            let Some(Work::Forge(forge::Event::AddDevice { party, person: routed, call: sent, .. })) =
                domain.work.pop()
            else {
                panic!("the registration reaches the forge")
            };
            assert_eq!((party, routed, sent), (7, person, call), "{kind:?}");
        }
    }

    #[test]
    fn a_dial_and_an_overturn_are_judged_in_the_project_they_name_whatever_scope_they_came_with() {
        let named = [
            Application::SetDial { project: 2, position: forge::DialPosition::HandsOff },
            Application::Overturn { project: 2, number: 1 },
            Application::Looked { project: 2, act: forge::LookAct::Look },
        ];
        for request in named {
            for came_with in [ApplicationScope::Project(1), ApplicationScope::Own, ApplicationScope::Deployment] {
                assert_eq!(application_scope(&request, came_with), ApplicationScope::Project(2), "{request:?}");
            }
        }
    }

    #[test]
    fn a_try_leaves_a_carried_value_unused() {
        let (mut domain, env) = crate::tests::resume_fixture::root();
        let carried = core::Carried { number: (1_u64 << 63) | 0x60, digest: [96; 32] };
        let mut out = Queue::uncapped();
        crate::route::step_routed(&mut domain, &env, try_with(Some(carried)), &mut out);
        for _ in 0_u8..3_u8 {
            crate::domain::release(&mut domain, &env, &mut out);
        }
        let Some(Request::Party(PartyRequest::Deliver(Delivery::CarriedUnused { number }))) = out.pop() else {
            panic!("the carried value is the first thing returned")
        };
        assert_eq!(number, carried.number);
    }

    #[test]
    fn a_tried_answer_is_kept_under_its_key_until_its_retention_ends() {
        let (mut domain, env) = crate::tests::resume_fixture::root();
        let (token, retention) = (Token::new(5), Duration::from_secs(120));
        keep_trial_answer(&mut domain, token, retention, crate::TryAnswer::Tried, &env);
        let Some(ApplicationAnswer::Try(kept)) = answer(&domain, token) else { panic!("the try's answer is kept") };
        assert_eq!(kept, crate::TryAnswer::Tried);
        assert!(answer(&domain, Token::new(6)).is_none(), "another key has no answer");
        // The marker lasts while neither the monotonic nor the wall clock has reached its retention.
        for (span, wall, kept) in [(119, 119, true), (120, 119, false), (119, 120, false)] {
            let at = Env {
                now: env.now.saturating_add(Duration::from_secs(span)),
                wall: skein_lib::Wall::from_nanos(env.wall.as_nanos() + Duration::from_secs(wall).as_nanos()),
                limits: env.limits,
            };
            let (mut domain, _) = crate::tests::resume_fixture::root();
            keep_trial_answer(&mut domain, token, retention, crate::TryAnswer::NotTheirs, &env);
            sweep_answers(&mut domain, &at);
            assert_eq!(answer(&domain, token).is_some(), kept, "{span}s, {wall}s wall");
        }
    }
}
