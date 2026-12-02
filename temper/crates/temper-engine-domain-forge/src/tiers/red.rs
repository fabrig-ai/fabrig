//! A red reaches its goals with bounded log ends (temper/docs/design/domain/after-landing.md, 7, and temper/docs/design/domain/after-landing-storage.md, 1).
use super::filing;
use crate::findings::{BlameStrength, Finding, FindingBlame, FindingKind, FindingSignature, VerdictFiling};
use crate::{
    Class, Domain, JobLog, Limits, News, RedNews, RedOn, Request, Severity, Subscriber, TierRow, Topic, Verification,
};
use alloc::boxed::Box;
use skein_forge::api::{self, Commit, Repository};
use skein_lib::{Env, List, Queue, Token};
use temper_engine_domain_forge_tiers as p;

/// Disposable reads: the kept final receipt starts them again after a restart.
#[derive(Hash, Debug)]
pub(super) enum Fetch {
    Run { id: u64 },
    Jobs { attempts: Box<[api::JobAttempt]>, logs: Box<[JobLog]>, next: usize, share: u32 },
    Done(Box<[JobLog]>),
}

#[derive(Debug)]
pub(super) struct NewRed {
    commit: Commit,
    failing: p::Failures,
    strength: BlameStrength,
}

pub(super) fn landings(d: &Domain, row: &TierRow, verdict: &p::Verdict) -> Box<[NewRed]> {
    let run = row.record.run.as_ref().expect("judged range");
    let mut reds = List::with_capacity(u32::try_from(run.landings.len()).expect("bounded range"));
    for (landing, blame) in run.landings.iter().zip(&verdict.landings) {
        let (failing, strength) = match blame {
            p::Blame::Cleared => continue,
            p::Blame::Owns(failing) => (failing, BlameStrength::Owned),
            p::Blame::Suspect(failing) => (failing, BlameStrength::Suspected),
        };
        let mut prior_red = false;
        if let Some(verification) = d.verifications.get(&(row.repository, landing.commit)) {
            for tier in &verification.tiers {
                if tier.tier != row.tier {
                    continue;
                }
                if let Some(verdict) = &tier.verdict {
                    match verdict.blame {
                        p::Blame::Owns(_) | p::Blame::Suspect(_) => prior_red = true,
                        p::Blame::Cleared => {}
                    }
                }
            }
        }
        if !prior_red {
            reds.push(NewRed { commit: landing.commit, failing: failing.clone(), strength })
                .expect("one red per landing");
        }
    }
    reds.into_boxed()
}

pub(super) fn logs(
    d: &mut Domain,
    env: &Env<Limits>,
    row: &TierRow,
    out: &mut Queue<Request>,
) -> Option<Box<[JobLog]>> {
    let key = (row.repository, row.tier.clone());
    match d.tier_ops.reds.remove(&key) {
        Some(Fetch::Done(logs)) => Some(logs),
        Some(fetch) => {
            d.tier_ops.reds.insert(key, fetch).expect("replaces red reads");
            None
        }
        None => {
            let id = row.result.as_ref().expect("kept final receipt").run.id;
            d.tier_ops.reds.insert(key.clone(), Fetch::Run { id }).expect("one red read chain per tier");
            ask(d, env, key, api::Read::Run { run: id }, out);
            None
        }
    }
}

fn ask(d: &mut Domain, env: &Env<Limits>, key: (Repository, Box<[u8]>), read: api::Read, out: &mut Queue<Request>) {
    d.sequence = d.sequence.checked_add(1).expect("tier read sequence");
    let owner = Token::new(d.sequence | (1_u64 << 59));
    let repository = key.0;
    d.tier_ops
        .reads
        .insert(owner, super::Read { tier: key, baseline: false, job_state: false })
        .expect("one log read per tier alongside its key walk");
    crate::domain::child(d, env, skein_forge_client::Event::Read { owner, repository, read }, out);
}

pub(super) fn answered(
    d: &mut Domain,
    env: &Env<Limits>,
    key: (Repository, Box<[u8]>),
    answer: Result<api::Answer, api::Error>,
    out: &mut Queue<Request>,
) {
    let fetch = d.tier_ops.reds.remove(&key).expect("red read chain");
    if d.stopping {
        return;
    }
    let fetch = match fetch {
        Fetch::Run { id } => match answer {
            Ok(api::Answer::Run(run)) if run.id == id => {
                jobs(run, env.limits.brief_bytes, env.limits.client.answer_bytes)
            }
            Ok(_) | Err(_) => Fetch::Done(Box::new([])),
        },
        Fetch::Jobs { attempts, mut logs, next, share } => {
            let attempt = attempts.get(next).expect("pending job attempt");
            let end = match answer {
                Ok(api::Answer::Job { attempt: read, log, .. }) if read == *attempt && !log.is_empty() => {
                    let start = log.len().saturating_sub(usize::try_from(share).expect("log share fits usize"));
                    Some(Box::from(log.get(start..).expect("log end")))
                }
                Ok(_) | Err(_) => None,
            };
            logs.get_mut(next).expect("pending job log").end = end;
            Fetch::Jobs { attempts, logs, next: next.checked_add(1).expect("bounded jobs"), share }
        }
        Fetch::Done(_) => unreachable!("completed logs have no read in flight"),
    };
    let (fetch, read) = match fetch {
        Fetch::Jobs { attempts, logs, next, share } => match attempts.get(next) {
            Some(attempt) => {
                let read = api::Read::Job { part: api::LogPart::End, attempt: *attempt, max_bytes: share };
                (Fetch::Jobs { attempts, logs, next, share }, Some(read))
            }
            None => (Fetch::Done(logs), None),
        },
        Fetch::Done(logs) => (Fetch::Done(logs), None),
        Fetch::Run { .. } => unreachable!("run answer starts jobs"),
    };
    d.tier_ops.reds.insert(key.clone(), fetch).expect("replaces red read chain");
    if let Some(read) = read {
        ask(d, env, key, read, out);
    } else if let Some(row) = d.tiers.get(&key)
        && let Some(task) = row.task
    {
        out.push(Request::WakeProcedure { task });
    }
}

fn jobs(run: api::Run, bytes: u32, answer_bytes: u32) -> Fetch {
    let count = u32::try_from(run.jobs.len()).expect("bounded run jobs");
    let mut attempts = List::with_capacity(count);
    let mut logs = List::with_capacity(count);
    for job in run.jobs {
        if job.conclusion == Some(api::Conclusion::Failure) {
            attempts
                .push(api::JobAttempt { head: run.commit, run: run.id, job: job.id, attempt: job.attempt })
                .expect("one attempt per failed job");
            logs.push(JobLog { name: job.name, end: None }).expect("one log per failed job");
        }
    }
    let share = bytes.checked_div(attempts.len().max(1)).expect("positive failed job count").min(answer_bytes);
    Fetch::Jobs { attempts: attempts.into_boxed(), logs: logs.into_boxed(), next: 0, share }
}

pub(super) fn landed(
    d: &Domain,
    row: &TierRow,
    reds: &[NewRed],
    logs: &[JobLog],
    message_bytes: u32,
    out: &mut Queue<Request>,
) {
    let tier = super::configured(d, row).expect("configured tier");
    let branch = super::followed(d, row.repository, &tier).expect("landing tier branch");
    let topic = Topic::Landings { repository: row.repository, branch: branch.clone() };
    for NewRed { commit, failing, strength } in reds {
        let verification = d.verifications.get(&(row.repository, *commit));
        let result = row.result.as_ref().expect("kept final receipt");
        let red = RedNews {
            many: row.many.clone(),
            tier: row.tier.clone(),
            run: row.record.run.as_ref().expect("judged range").number,
            url: if result.run.url.is_empty() { None } else { Some(result.run.url.clone()) },
            on: RedOn::Landing { commit: *commit, branch: branch.clone(), failing: failing.clone() },
            logs: Box::from(logs),
        };
        let mut told = List::with_capacity(d.subscriptions.capacity());
        let mut goal = None;
        for (_, subscriber) in &d.subscriptions {
            let Some(verification) = verification else { break };
            if told.as_slice().contains(&subscriber.task) || !receives(d, subscriber, verification, &topic) {
                continue;
            }
            told.push(subscriber.task).expect("bounded subscribers");
            goal = Some(match goal {
                Some(previous) => u64::min(previous, subscriber.task),
                None => subscriber.task,
            });
            out.push(Request::News {
                task: subscriber.task,
                subscription: subscriber.number,
                topic: subscriber.topic.clone(),
                news: News::Red(red.clone()),
                class: Class::Wakes,
            });
        }
        if let Some(filing) = file(d, row, &red, *strength, message_bytes) {
            out.push(Request::FileRedFinding { task: row.task.expect("tier task"), goal, filing });
        }
    }
}

const LANDING_TITLE: &[u8] = b"Red after landing on ";

// Among tier reds, only `wait: cleared` uses this title, even after enumeration or a blame move.
pub(super) fn is_landing_red(finding: &Finding) -> bool {
    finding.title.starts_with(LANDING_TITLE)
}

pub(super) fn landing_title(branch: &[u8], tier: &[u8]) -> Box<[u8]> {
    super::joined(&[LANDING_TITLE, branch, b": tier ", tier])
}

pub(super) fn filed(d: &Domain, project: u32, repository: Repository, title: &[u8], commit: &Commit) -> bool {
    let landing = super::joined(&[b" blames landing ", &crate::commit_text(commit), b" on "]);
    for (_, finding) in d.findings(project) {
        if finding.kind != FindingKind::Red || finding.title.as_ref() != title {
            continue;
        }
        if let Some(signature) = &finding.signature
            && signature.repository != repository
        {
            continue;
        }
        if let Some(blame) = &finding.blame
            && blame.moved.is_none()
        {
            for landing in &blame.landings {
                if landing.commit == *commit {
                    return true;
                }
            }
        }
        // The filed words also identify a red whose blame moved or was not kept.
        if skein_lib::bytes::find(&finding.body, &landing).is_some() {
            return true;
        }
    }
    false
}

fn file(
    d: &Domain,
    row: &TierRow,
    red: &RedNews,
    strength: BlameStrength,
    message_bytes: u32,
) -> Option<VerdictFiling> {
    let project = d.repositories.get(&row.repository).expect("adopted tier repository").project;
    let (commit, branch, failing) = match &red.on {
        RedOn::Landing { commit, branch, failing } => (commit, branch, failing),
        RedOn::Goal { .. } => unreachable!("landing red"),
    };
    let title = landing_title(branch, &red.tier);
    if filed(d, project, row.repository, &title, commit) {
        return None;
    }
    let (ids, many): (Box<[p::TestId]>, bool) = match failing {
        p::Failures::Tests(ids) => (ids.clone(), false),
        p::Failures::Many => (Box::new([]), true),
    };
    Some(VerdictFiling {
        project,
        kind: FindingKind::Red,
        severity: Severity::High,
        title,
        body: crate::red_news_words(red, message_bytes.min(4096)),
        signature: FindingSignature {
            repository: row.repository,
            source: row.tier.clone(),
            ids,
            first: filing::log_first(&red.logs),
            many,
        },
        blame: Some(FindingBlame {
            moved: None,
            strength,
            landings: Box::new([filing::landing(d, row, *commit, &d.landing.limits)]),
        }),
        follow: follow(d, row.repository, commit),
    })
}

/// The lowest-numbered kept member naming a follow wins (domain/forge/follows.md, 6).
pub(super) fn follow(d: &Domain, repository: Repository, commit: &Commit) -> Option<u32> {
    let mut first = None;
    if let Some(verification) = d.verifications.get(&(repository, *commit)) {
        for &number in &verification.changes {
            member_follow(d, number, &mut first);
        }
    } else if let Some(log) = d.landing_log(repository) {
        for landing in &log.landings {
            if landing.commit == *commit {
                for member in &landing.changes {
                    member_follow(d, member.task, &mut first);
                }
                break;
            }
        }
    }
    match first {
        Some((_, follow)) => Some(follow),
        None => None,
    }
}

fn member_follow(d: &Domain, number: u64, first: &mut Option<(u64, u32)>) {
    let Some(change) = d.change(number) else { return };
    let Some(follows) = &change.follows else { return };
    if let Some((lowest, _)) = first
        && *lowest <= number
    {
        return;
    }
    *first = Some((number, follows.follow));
}

fn receives(d: &Domain, subscriber: &Subscriber, verification: &Verification, topic: &Topic) -> bool {
    let Some(tasks) = &subscriber.goal_tasks else { return false };
    for number in &verification.changes {
        if subscriber.topic == *topic && tasks.contains(number) {
            return true;
        }
        let Some(change) = d.changes.get(number) else { continue };
        if change.goal != Some(subscriber.task) {
            continue;
        }
        match &subscriber.topic {
            Topic::Landings { repository, branch } => {
                if *repository == change.repository && *branch == change.branch {
                    return true;
                }
            }
            Topic::Ci { .. }
            | Topic::Pull { .. }
            | Topic::Participation { .. }
            | Topic::Findings { .. }
            | Topic::Copy { .. }
            | Topic::Documents { .. } => {}
        }
    }
    false
}

/// Tell each task through its subscription, independent of the news's red variant.
pub(crate) fn tell(
    d: &Domain,
    repository: Repository,
    branch: &[u8],
    subscribers: &[u64],
    news: News,
    class: Class,
    out: &mut Queue<Request>,
) {
    let topic = Topic::Landings { repository, branch: Box::from(branch) };
    for (_, subscriber) in &d.subscriptions {
        if subscriber.topic == topic && subscribers.contains(&subscriber.task) {
            out.push(Request::News {
                task: subscriber.task,
                subscription: subscriber.number,
                topic: topic.clone(),
                news: news.clone(),
                class,
            });
        }
    }
}

pub(super) fn forget(d: &mut Domain, row: &TierRow) {
    let key = (row.repository, row.tier.clone());
    let reading = match d.tier_ops.reds.remove(&key) {
        Some(Fetch::Run { .. } | Fetch::Jobs { .. }) => true,
        Some(Fetch::Done(_)) | None => false,
    };
    if reading {
        let mut walker = None;
        if let Some(walk) = d.tier_ops.walks.get(&key) {
            walker = Some(walk.owner);
        }
        let mut owner = None;
        for (token, read_key) in &d.tier_ops.reads {
            if read_key.tier == key && Some(*token) != walker {
                owner = Some(*token);
            }
        }
        if let Some(owner) = owner {
            d.tier_ops.reads.remove(&owner);
        }
    }
}
