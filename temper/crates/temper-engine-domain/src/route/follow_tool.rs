//! The owner's tool reaches the ctl act and keeps its answer in that decision.
use super::{CallAnswer, CallKey, Decision, Domain, Env, Limits, decide_call, forge, forge_route, host_route};
use crate::{FollowCall, FollowToolAnswer};
use alloc::boxed::Box;
use skein_lib::{Decimal, Queue, ReplyTo, Token, bytes};

pub(crate) fn call(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: ReplyTo,
    key: CallKey,
    call: FollowCall,
    project: u32,
) {
    let (follow, act) = match call {
        FollowCall::List | FollowCall::Show { .. } => {
            let view = view(domain, env, project);
            let answer = match call {
                FollowCall::List => FollowToolAnswer::List(view),
                FollowCall::Show { follow } => {
                    let mut found = None;
                    for row in view.follows {
                        if row.number == follow {
                            found = Some(Box::new(row));
                            break;
                        }
                    }
                    FollowToolAnswer::Show { follow, view: found }
                }
                FollowCall::Act { .. } => unreachable!("read call"),
            };
            host_route::read(domain, to, CallAnswer::Follow(Box::new(answer)));
            return;
        }
        FollowCall::Act { follow, act } => (follow, act),
    };
    let refusal = match owner_refusal(domain, project, follow, key.task) {
        Some(words) => Some(words),
        None => {
            let Ok(refusal) = act_kept(domain, env, decision, project, follow, act) else {
                host_route::rendered(
                    domain,
                    to,
                    jig_domain_core::SettledAnswer::Host { error: true, body: b"busy".as_slice().into() },
                );
                return;
            };
            refusal
        }
    };
    decide_call(
        domain,
        env,
        decision,
        to,
        key,
        CallAnswer::Follow(Box::new(FollowToolAnswer::Write { follow, refusal })),
    );
}
fn view(domain: &Domain, env: &Env<Limits>, project: u32) -> forge::FollowsView {
    if let Some(forge::Document::Follows(view)) = domain.forge.document(
        forge::follows_subject(project),
        jig_domain_core_vocabulary::people::ApplicationScope::Project(project),
        0,
        env.wall,
        &env.limits.forge,
    ) {
        view
    } else {
        forge::FollowsView { project, follows: Box::new([]), dependencies: Box::new([]) }
    }
}
fn owner_refusal(domain: &Domain, project: u32, follow: u32, caller: u64) -> Option<Box<[u8]>> {
    let Some(setting) = domain.forge.follow(project, follow) else {
        return Some(forge::FollowRefusal::UnknownFollow.words().into());
    };
    if setting.owner == forge::settings::FollowOwner::Task(caller) {
        return None;
    }
    let (kind, owner): (&[u8], u64) = match setting.owner {
        forge::settings::FollowOwner::Task(task) => (b"task ", task),
        forge::settings::FollowOwner::Person(person) => (b"person ", person),
    };
    Some(bytes::concat(&[
        b"follow ",
        Decimal::of(u64::from(follow)).as_bytes(),
        b" is not yours: its owner is ",
        kind,
        Decimal::of(owner).as_bytes(),
    ]))
}
fn act_kept(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    project: u32,
    follow: u32,
    act: forge::follows::FollowAct,
) -> Result<Option<Box<[u8]>>, ()> {
    domain.follow_tool_calls = domain.follow_tool_calls.checked_add(1).ok_or(())?;
    let token = Token::new(domain.follow_tool_calls);
    let mut out = Queue::uncapped();
    // The named call owns retention; this token only correlates the forge reply.
    forge::step(
        &mut domain.forge,
        &env.with(env.limits.forge),
        forge::Event::FollowAct { request: token, token, retention: None, project, follow, act, authorized: true },
        &mut out,
    );
    let mut answer = Err(());
    let mut remaining = Queue::uncapped();
    for _ in 0..out.len() {
        let output = out.pop().expect("forge output count");
        if let forge::Request::FollowAnswer { request, refusal } = output {
            assert_eq!(request, token, "answer to this follow tool act");
            answer = Ok(refusal);
        } else if let forge::Request::ApplicationAgain { request, .. } = &output {
            assert_eq!(*request, token, "admission for this follow tool act");
            // Admission refused before the act; leave this call undecided.
        } else {
            remaining.push(output);
        }
    }
    forge_route::outputs(domain, env, decision, &mut remaining);
    answer
}

#[cfg(test)]
mod tests {
    use super::*;
    use skein_lib::Duration;

    const AFTER: [u8; 32] = [0x22; 32];
    const FIRST: Token = Token::new(1);

    fn hold() -> forge::FollowAct {
        forge::FollowAct::Hold { after: AFTER, reason: b"wait for the source".as_slice().into() }
    }

    #[test]
    fn a_follow_tool_act_names_the_owner_and_admits_only_its_task() {
        use forge::settings::{self as s, FollowOwner};
        const PROJECT: u32 = 2;
        const FOLLOW: u32 = 1;
        const OWNER: u64 = 70;
        let (mut domain, env) = crate::tests::resume_fixture::root();
        domain.forge.restore_begin(env.wall);
        let source = skein_forge::api::Repository { forge: 1, repository: 3 };
        let target = skein_forge::api::Repository { forge: 1, repository: 4 };
        let enlisted = s::SettingKey { kind: 12, scope: PROJECT, number: FOLLOW, slot: s::SettingSlot::Change };
        for (owner, project, caller, expected) in [
            (FollowOwner::Task(OWNER), PROJECT, OWNER, None),
            (FollowOwner::Task(OWNER), PROJECT, 71, Some(b"follow 1 is not yours: its owner is task 70".as_slice())),
            (FollowOwner::Task(OWNER), 3, OWNER, Some(b"no such follow")),
            (FollowOwner::Person(1), PROJECT, OWNER, Some(b"follow 1 is not yours: its owner is person 1")),
        ] {
            let follow = s::Follow {
                source: s::FollowSource { repository: source, branch: b"main".as_slice().into(), paths: Box::new([]) },
                target: s::FollowTarget { repository: target, branch: b"main".as_slice().into() },
                owner,
                start: s::FollowStart::Owner,
                way: None,
                check: s::FollowCheck {
                    workflow: b"check.yml".as_slice().into(),
                    artifact: b"result".as_slice().into(),
                    format: temper_engine_domain_forge_tiers::Format::Lines,
                },
            };
            let record = forge::Stored::Setting(s::SettingRow {
                key: enlisted,
                edit: s::Edit::Set(s::SizedValue { size: 128, value: s::Value::Follow(follow) }),
            });
            forge::step(
                &mut domain.forge,
                &env.with(env.limits.forge),
                forge::Event::Restore { record },
                &mut Queue::uncapped(),
            );
            assert_eq!(
                owner_refusal(&domain, project, FOLLOW, caller).as_deref(),
                expected,
                "{owner:?}, project {project}, caller {caller}"
            );
        }
    }

    #[test]
    fn the_follow_tool_act_does_not_keep_an_application_answer() {
        let (mut domain, env) = crate::tests::resume_fixture::root();
        domain.forge.restore_begin(env.wall);
        let act = hold();
        let row = forge::FollowRow {
            project: 1,
            follow: 1,
            source: skein_forge::api::Repository { forge: 1, repository: 1 },
            branch: b"main".as_slice().into(),
            heard: Some(AFTER),
            task: None,
            stopped: None,
            queue: Box::new([forge::FollowEntry {
                before: [0; 32],
                after: AFTER,
                pull: None,
                commits: Box::new([]),
                more_commits: 0,
                files: None,
                more_files: 0,
                change: None,
                state: forge::FollowState::NotMade,
                word: false,
                remake: false,
                notice_owed: false,
            }]),
            skips: Box::new([]),
            parity: None,
            questions: Box::new([]),
            pending: None,
        };
        forge::step(
            &mut domain.forge,
            &env.with(env.limits.forge),
            forge::Event::Restore { record: forge::Stored::Follow(row) },
            &mut Queue::uncapped(),
        );
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        assert_eq!(act_kept(&mut domain, &env, &mut decision, 1, 1, act.clone()), Ok(None));
        assert_eq!(domain.forge.follow_row(1, 1).expect("follow row").pending, Some(act));
        assert_eq!(domain.follow_tool_calls, FIRST.raw());
        assert_eq!(domain.forge.application_answer(FIRST), None);
        let mut out = Queue::uncapped();
        crate::domain::close(&mut domain, &env, decision, &mut out);
        crate::domain::send_commit(&mut domain, &mut out);
        let Some(crate::Request::Store(crate::StoreRequest::Commit { writes, .. })) = out.pop() else {
            panic!("the accepted follow act writes its row")
        };
        let mut follow_saved = false;
        for write in writes {
            let crate::Write::Save(crate::Record::Forge { row }) = write else { continue };
            if let forge::Stored::Follow(_) = *row {
                follow_saved = true;
            }
            if let forge::Stored::Application { .. } = *row {
                panic!("the tool writes no application answer row");
            }
        }
        assert!(follow_saved);
    }

    #[test]
    fn a_ctl_follow_answer_survives_the_tools_same_number() {
        let (mut domain, env) = crate::tests::resume_fixture::root();
        let mut out = Queue::uncapped();
        forge::step(
            &mut domain.forge,
            &env.with(env.limits.forge),
            forge::Event::FollowAct {
                request: FIRST,
                token: FIRST,
                retention: Some(Duration::from_secs(60)),
                project: 1,
                follow: 1,
                act: hold(),
                authorized: false,
            },
            &mut out,
        );
        let Some(forge::Request::Save { record: forge::Stored::Application { token, outcome, .. }, .. }) = out.pop()
        else {
            panic!("ctl saves its answer")
        };
        assert_eq!(token, FIRST.raw());
        let forge::ApplicationOutcome::Follow(Some(ctl_words)) = outcome else { panic!("ctl refusal") };
        assert!(ctl_words.ends_with(forge::FollowRefusal::NotOwner.words()));
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        let tool_words =
            act_kept(&mut domain, &env, &mut decision, 1, 1, hold()).unwrap().expect("refused unknown follow");
        assert_eq!(domain.follow_tool_calls, FIRST.raw());
        assert!(tool_words.ends_with(forge::FollowRefusal::UnknownFollow.words()));
        assert_eq!(domain.forge.application_answer(FIRST), Some(forge::Answered::Follow(Some(ctl_words))));
    }
}
