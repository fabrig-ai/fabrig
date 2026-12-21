//! A held branch's catch-up is asked once for each tip its base reads, and a refusal says why in the log.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test collects the commits and the log lines it compares"
)]
use super::super::{Domain, Env, Limits, Work, forge, tasks, way_catch_up};
use super::restore_forge;
use jig_domain_link::{JobBound, JobKind};
use skein_forge::api::{Answer, Commit};
use skein_lib::Duration;
use temper_engine_domain_procedures::catch_up::{Reading, Target};
use temper_engine_step_kit::{goal_hold, project_charters::owned_repository};

const BRANCH: &[u8] = b"temper/10/g10";
const TEXT: &[u8] = b"into = \"base\"\nquestions = \"up\"\ncatch_up = \"after-each-landing\"\ngates = []\nrules = []\nlanding = { ci = false, up_to_date = false, approvals = [] }\n";

struct Held {
    domain: Domain,
    env: Env<Limits>,
    target: Target,
    /// Work other than the forge's own that routing queued: a made task, a seed asked of the engine.
    other: usize,
}

fn merge_kind() -> JobBound {
    JobBound { kind: JobKind(forge::MERGE_KIND), spec: 4096, result: 512, deadline: Duration::from_secs(86_400) }
}

/// A goal holding its made branch whose recipe asks for a catch-up after each landing.
fn held(merge_job: bool, delegates_to_merge: bool) -> Held {
    let (mut domain, env) = crate::tests::resume_fixture::root();
    let repository = owned_repository(1);
    let provider = repository.provider;
    let name = forge::Name {
        forge: provider.forge,
        repository: provider.repository,
        what: forge::routing::branch_what(BRANCH, env.limits.forge.name_bytes).expect("goal branch name"),
    };
    let resource = forge::routing::hub_name(domain.config.forge_connector, &name, &env.limits.tasks)
        .expect("goal branch resource");
    domain.forge.restore_begin(env.wall);
    for record in [
        forge::Stored::Repository(repository),
        forge::Stored::Hold(forge::Hold {
            name: name.clone(),
            task: goal_hold::HOLDER,
            writer: None,
            beside: None,
            caught_up: None,
            start_head: None,
            dot_goal: forge::DotGoal::Unrecorded,
            design_writers: Box::new([]),
            drift: None,
        }),
        forge::Stored::BranchHead(forge::BranchHead { name: name.clone(), commit: [1; 32], owned: true }),
    ] {
        restore_forge(&mut domain, &env, record);
    }
    let mut holder = goal_hold::holder(Box::new([tasks::Parameter::Bytes {
        name: temper_engine_domain_ways::RECIPE_CHANGE,
        value: TEXT.into(),
    }]));
    let mut context = jig_domain_contract::procedures::DelegationContext {
        project: holder.project,
        requester: holder.requester,
        deciding: false,
        authority: holder.authority.clone(),
        numbers: holder.numbers,
        tasks_left: 5,
    };
    let kinds: &[tasks::AuthorityExecutor] =
        if delegates_to_merge { &[tasks::AuthorityExecutor::Job(forge::MERGE_KIND)] } else { &[] };
    context.authority.delegation = tasks::Delegation { kinds: kinds.into(), tasks: 5, depth: 5 };
    holder.handed_down = Some(context);
    domain.forge.resource_taken(resource, Box::new(holder));
    if merge_job {
        domain.config.merge_kind = Some(merge_kind());
    }
    let target = Target {
        name,
        holder: goal_hold::HOLDER,
        repository: provider,
        branch: BRANCH.into(),
        base: b"main".as_slice().into(),
    };
    Held { domain, env, target, other: 0 }
}

impl Held {
    fn target_again(&self) -> Target {
        Target {
            name: self.target.name.clone(),
            holder: self.target.holder,
            repository: self.target.repository,
            branch: self.target.branch.clone(),
            base: self.target.base.clone(),
        }
    }

    /// The forge answers a read of the base with `tip`.
    fn read(&mut self, tip: Commit) {
        let reading = Reading { target: self.target_again(), again: false };
        way_catch_up::answered(&mut self.domain, &self.env, reading, Ok(Answer::Commit(tip)));
    }

    /// The commits the engine asked the forge to remember as attempted, applied to the forge as they are.
    fn attempted(&mut self) -> Vec<Commit> {
        let mut commits = Vec::new();
        while let Some(work) = self.domain.work.pop() {
            let Work::Forge(event) = work else {
                self.other = self.other.saturating_add(1);
                continue;
            };
            if let forge::Event::WayCaughtUp { commit, .. } = &event {
                commits.push(*commit);
            }
            forge::step(
                &mut self.domain.forge,
                &crate::translate::environment_forge(&self.env),
                event,
                &mut skein_lib::Queue::uncapped(),
            );
        }
        commits
    }

    fn logged(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        while let Some(fact) = self.domain.pop_fact() {
            if let crate::Fact::ForgeTable { words } = fact {
                lines.push(String::from_utf8(words.into_vec()).expect("diagnostic text"));
            }
        }
        lines
    }

    fn caught_up(&self) -> Option<Commit> {
        self.domain.forge.hold(&self.target.name).expect("the branch's hold").caught_up
    }
}

#[test]
fn a_tip_the_base_reads_is_attempted_once_and_a_refusal_is_logged_once_without_a_hold() {
    for (merge_job, delegates_to_merge, why) in
        [(false, true, "declares no merge job kind"), (true, false, "does not delegate to the merge job")]
    {
        let mut held = held(merge_job, delegates_to_merge);
        for tip in [[2; 32], [3; 32]] {
            held.read(tip);
            assert_eq!(held.attempted(), [tip], "{why}: the tip is remembered as attempted");
            assert_eq!(held.caught_up(), Some(tip), "{why}");
            assert_eq!(held.other, 0, "{why}: a refused catch-up asks for no seed and holds no task");
            let lines = held.logged();
            assert_eq!(lines.len(), 1, "{why}: {lines:?}");
            assert!(lines[0].contains("temper/10/g10") && lines[0].contains(why), "{why}: {lines:?}");
            // Reading the same tip again, as after a restart or an ended catch-up, asks for nothing.
            held.read(tip);
            assert_eq!(held.attempted(), Vec::<Commit>::new(), "{why}: the attempted tip is not asked for twice");
            assert_eq!(held.logged(), Vec::<String>::new(), "{why}");
        }
    }
}

#[test]
fn an_ended_catch_up_leaves_only_a_different_tip_due() {
    const ATTEMPTED: Commit = [2; 32];
    const NEW: Commit = [3; 32];
    // The change is gone but its attempted tip is still on the held branch.
    let mut held = held(true, true);
    let mut row = held.domain.forge.hold(&held.target.name).expect("goal branch's hold").clone();
    row.caught_up = Some(ATTEMPTED);
    restore_forge(&mut held.domain, &held.env, forge::Stored::Hold(row));
    for (tip, expected) in [(ATTEMPTED, None), (NEW, Some(NEW)), (NEW, None)] {
        held.read(tip);
        assert_eq!(held.attempted().as_slice(), expected.as_slice(), "base read {tip:?}");
    }
}

#[test]
fn a_refused_delegate_is_logged_with_its_words_and_the_next_tip_is_still_asked() {
    let mut held = held(true, true);
    held.read([2; 32]);
    assert_eq!(held.attempted(), [[2; 32]]);
    // The fixture funds no project, so the seed of the first tip is refused: that too is logged, in its own words.
    assert_eq!(held.logged(), ["Catch-up for temper/10/g10 was not made: no repair spend available.".to_owned()]);
    held.domain.catch_up.making(9, held.target_again());
    let refusal = tasks::Problem {
        task: None,
        why: tasks::Refusal::Delegates,
        blocked_by: None,
        recipe: None,
        capacity: None,
        deferral: None,
    };
    way_catch_up::make_refused(&mut held.domain, &held.env, 9, &refusal);
    assert_eq!(
        held.logged(),
        ["Catch-up for temper/10/g10 was not made: Refused: delegates.".to_owned()],
        "the refusal's words reach the log"
    );
    assert_eq!(held.caught_up(), Some([2; 32]), "the refused tip stays attempted");
    held.read([3; 32]);
    assert_eq!(held.attempted(), [[3; 32]], "the next tip asks again");
}
