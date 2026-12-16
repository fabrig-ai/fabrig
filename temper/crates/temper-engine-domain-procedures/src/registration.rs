//! Register a change from its fenced procedure context and current forge facts.
use alloc::boxed::Box;
use forge::routing::{
    branch_parts, catch_up_commit, change_delegate_status, change_follows, change_source, decimal,
    initial_change_title, repair_verdict, tree_branch,
};
use jig_domain_core_vocabulary::{Model, tasks};
use jig_domain_link::JobBound;
use skein_lib::{Env, Queue};
use temper_engine_domain_boundary::{ChangeLlm, routing::Work};
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as forge_change;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_settings::work::WorkSettings;
use temper_engine_domain_translate::{
    CHANGE_CODE, GOAL_CLOSER_CODE, change_llm, change_plan::prepared_parameter_conflict,
};

#[derive(Debug)]
pub struct Inputs<'a> {
    pub forge: &'a mut forge::Domain,
    pub settings: &'a WorkSettings,
    pub models: &'a [Model],
    pub connector: u16,
    pub close_kind: Option<JobBound>,
    pub write_kind: Option<JobBound>,
}

#[derive(Debug)]
pub enum Started {
    Hold {
        words: Box<[u8]>,
        accepted: bool,
    },
    Kept,
    Ready {
        provider: skein_forge::api::Repository,
        base: Box<[u8]>,
        taken: bool,
        waits_word: bool,
        subscribed: Option<(u64, tasks::EndedBy, forge::Topic)>,
    },
}
#[expect(clippy::too_many_lines, reason = "one procedure registration and fresh-step route")]
#[must_use]
#[expect(
    clippy::question_mark,
    clippy::manual_map,
    reason = "registration matches its typed parameters without closures"
)]
pub fn start(
    input: Inputs<'_>,
    work: &mut Queue<Work>,
    env: &Env<Limits>,
    context: &tasks::RunContext,
    recovered: Option<(u64, Option<skein_lib::Wall>)>,
    handed: Option<HandedPin>,
) -> Option<Started> {
    let Inputs { forge, settings, models, connector, close_kind, write_kind } = input;
    let task = context.task;
    let handed_documents = forge::routing::handed_documents(&context.spec.parameters).ok()?;
    if written_refusal(write_kind, context).is_some()
        || prepared_parameter_conflict(&context.spec.parameters)
        || close_refusal(forge, connector, close_kind, context).is_some()
    {
        return None;
    }
    let mut provider = None;
    let mut base = None;
    let mut branch = None;
    let mut body = None;
    let mut priority = 0_i32;
    let mut base_repair = false;
    let mut producer = None;
    let mut llm = ChangeLlm::default();
    let mut route = None;
    let mut way_bytes = None;
    let mut legacy_way_parameter = false;
    let mut requester_branch = false;
    let mut repairs = None;
    let mut follows = None;
    let mut catch_up = None;
    let mut close = None;
    let mut source = None;
    let mut prepared_source = None;
    let mut holder = None;
    for parameter in &context.spec.parameters {
        match parameter {
            tasks::Parameter::Resource { name: 1, connector: named_connector, resource } => {
                if *named_connector != connector {
                    return None;
                }
                let Some(repository) = forge.repository_tag(context.project, *resource) else { return None };
                provider = Some(repository.provider);
            }
            tasks::Parameter::Bytes { name: 2, value } => base = Some(value.clone()),
            tasks::Parameter::Bytes { name: 3, value } => branch = Some(value.clone()),
            tasks::Parameter::Bytes { name: 4, value } => body = Some(value.clone()),
            tasks::Parameter::Number { name: 5, value } => {
                let Ok(number) = i32::try_from(*value) else { return None };
                priority = number;
            }
            tasks::Parameter::Number { name: 9, value: 1 } => base_repair = true,
            tasks::Parameter::Bytes { name: 11, value } => {
                let Some(choices) = change_llm::read(value) else { return None };
                (producer, llm) = choices;
                // A way carries its producer in 21, but role-model choices still travel in 11.
                legacy_way_parameter |= producer.is_some();
            }
            tasks::Parameter::Number { name: 14, value: 2 } => {
                legacy_way_parameter = true;
                route = Some(forge_change::Route::Up);
            }
            tasks::Parameter::Number { name: 11, value: 1 } => {
                legacy_way_parameter = true;
                requester_branch = true;
            }
            tasks::Parameter::Bytes { name: forge::WAY_CHANGE, value } => {
                if way_bytes.is_some() {
                    return None;
                }
                way_bytes = Some(value.as_ref());
            }
            tasks::Parameter::Bytes { name: 12, value } => {
                if value.len() != 40 && value.len() != 64 {
                    return None;
                }
                let mut commit = [0_u8; 32];
                for (pair, cell) in value.as_chunks::<2>().0.iter().zip(&mut commit) {
                    for digit in pair {
                        let nibble = match digit {
                            b'0'..=b'9' => digit.saturating_sub(b'0'),
                            b'a'..=b'f' => digit.saturating_sub(b'a').saturating_add(10),
                            _ => return None,
                        };
                        *cell = cell.saturating_mul(16).saturating_add(nibble);
                    }
                }
                repairs = Some(commit);
            }
            tasks::Parameter::Bytes { name: forge::routing::PREPARED_SOURCE, value } => {
                prepared_source = Some(value.clone());
            }
            tasks::Parameter::Bytes { name: 19, value } => {
                let Some(value) = change_source(value, env.limits.forge.name_bytes) else { return None };
                source = Some(value);
            }
            tasks::Parameter::Bytes { name: 18, value } => {
                let Some(value) = change_follows(value, env.limits.forge.follow_merge) else { return None };
                follows = Some(value);
            }
            // The close request is parameter 17 (temper/docs/design/domain/forge/change/README.md, 1).
            tasks::Parameter::Bytes { name: 17, value } => close = Some(value.clone()),
            tasks::Parameter::Bytes { name: 16, value } => {
                let Some(commit) = catch_up_commit(value) else { return None };
                catch_up = Some(commit);
            }
            tasks::Parameter::Number { name: 20, value } if holder.is_none() => holder = Some(*value),
            tasks::Parameter::Bytes {
                name: 6 | 10 | 20 | forge::routing::HANDED_DOCUMENTS | forge::routing::WRITTEN_FILES,
                ..
            } => {}
            tasks::Parameter::Number { .. } | tasks::Parameter::Bytes { .. } | tasks::Parameter::Resource { .. } => {
                return None;
            }
        }
    }
    if way_bytes.is_some() && legacy_way_parameter {
        return None;
    }
    // With a recipe's change text, an explicit branch is the branch its goal hands over.
    requester_branch |= way_bytes.is_some() && branch.is_some();
    let review_charter = forge.charters().review;
    let way_policy = if let Some(text) = way_bytes
        && forge.change(task).is_none()
    {
        let Some(recorded) = temper_engine_domain_ways::work::change::read(
            temper_engine_domain_settings::work::policy(settings, forge, models, context, (task, None)),
            context,
            text,
            llm.producer,
            review_charter,
        ) else {
            return None;
        };
        route = Some(if crate::closer::milestone_step(forge, connector, context.requester) {
            forge_change::Route::Up
        } else {
            recorded.route
        });
        llm.producer = recorded.producing_llm;
        if let Some(forge::change_way::WayCharter::Deployment(number)) = &recorded.way.producer {
            producer = Some(*number);
        }
        if let Some(own) = recorded.way.priority {
            priority = i32::try_from(own).unwrap_or(i32::MAX);
        }
        Some(recorded.way)
    } else {
        None
    };
    if source.is_some()
        && (branch.is_some() || requester_branch || catch_up.is_some() || close.is_some() || follows.is_some())
    {
        return None;
    }
    if forge.change(task).is_none()
        && let Some(follows) = &follows
        && let Err(words) = crate::follow::check(forge, context.project, context.requester, follows, Some(task), &[])
    {
        return Some(Started::Hold { words, accepted: true });
    }
    let waits_word = match &follows {
        Some(follows) => owner_wait(forge, task, context.project, follows),
        None => false,
    };
    let mut route =
        if follows.is_some() { forge_change::Route::Up } else { route.unwrap_or(forge_change::Route::None) };
    match context.requester {
        tasks::Party::Task(_) => {}
        tasks::Party::Person(_) => route = forge_change::Route::Up,
        tasks::Party::Deployment { .. } => route = forge_change::Route::None,
    }
    let Some(provider) = provider else { return None };
    if base_repair {
        match context.requester {
            tasks::Party::Deployment { .. } => {}
            tasks::Party::Task(_) | tasks::Party::Person(_) => return None,
        }
    }
    let Some(adopted) = forge.repository(provider) else { return None };
    let direct = if let tasks::Contract::Change { connector: admitted, kind: 2, .. } = context.contract {
        admitted == connector
    } else {
        false
    };
    if adopted.project != context.project || adopted.role == forge::Role::Context || (!direct && !adopted.kinds.open) {
        return None;
    }
    let mut taken = None;
    let copy_source = match &source {
        Some(source) => forge::routing::copy_ref(&adopted.prefix, &source.branch),
        None => None,
    };
    match (copy_source, holder, handed) {
        (Some((_, owner)), Some(holder), Some(pin)) if owner == holder && pin.holder == holder => {
            let source = source.as_mut().expect("handed source");
            let Some(commit) = source.at else { return None };
            source.finish = pin.finish;
            taken = Some(commit);
        }
        (Some((_, owner)), Some(holder), None) if owner == holder && forge.change(task).is_some() => {}
        (None, None, None) => {}
        _ => return None,
    }
    let base = match base {
        Some(base) => base,
        None => adopted.landing.clone(),
    };
    let (branch, branch_root) = match branch {
        Some(branch) => (branch, None),
        None => {
            let root = context.root;
            let Some(branch) = tree_branch(adopted, root, b'c', task, None, env.limits.forge.name_bytes) else {
                return None;
            };
            (branch, Some(root))
        }
    };
    let Some(parts) = branch_parts(&branch, env.limits.forge.name_bytes) else { return None };
    if base.is_empty() || branch.is_empty() || context.spec.words.is_empty() {
        return None;
    }
    let Some(base_parts) = branch_parts(&base, env.limits.forge.name_bytes) else { return None };
    let goal = if let Some(goal) = &context.goal { Some(goal.task) } else { None };
    if let Some(source) = &prepared_source {
        let Some(goal) = goal else { return None };
        let Some(root) = branch_root else { return None };
        let Some(held) = tree_branch(adopted, root, b'g', goal, None, env.limits.forge.name_bytes) else {
            return None;
        };
        if *source != held || *source == base || !held_by(forge, &forge::branch_name(provider, source), goal) {
            return None;
        }
        if let Some(number) = crate::change::landing_on_source(forge, env, provider, source, Some(task)) {
            let text =
                skein_lib::bytes::concat(&[b"branch mine: change task ", &decimal(number), b" is on it already."]);
            return Some(Started::Hold { words: text, accepted: true });
        }
    }
    let way = match way_policy.as_deref() {
        Some(policy) => Some((policy, review_charter)),
        None => None,
    };
    let Some(gates) = forge.configured_change_gates(&env.limits.forge, adopted, &base, forge.change_touched(task), way)
    else {
        return None;
    };
    let mut subscribed = None;
    if forge.change(task).is_none() {
        let mut out = Queue::uncapped();
        drop_settled_change(forge, env, &mut out);
        let milestone = match milestone_of(context, goal) {
            Some(task) => Some(task),
            None => branch_ancestor(connector, context),
        };
        let mut person = if holder.is_some()
            && let tasks::Party::Person(person) = context.requester
        {
            Some(person)
        } else {
            None
        };
        let mut goal_title = None;
        let mut draft = None;
        if let Some(goal) = goal
            && let Some(row) = forge.task_context(goal)
        {
            person = requesting_run_person(connector, row);
            let title = temper_engine_domain_forge_closer::first_line(&row.spec.words);
            if !title.is_empty() {
                goal_title = Some(forge::text::fit(title, forge::LOGGED_TITLE_BYTES, "…".as_bytes()));
            }
            draft = goal_draft(&row.spec.words);
        }
        let body = match body {
            Some(body) => body,
            None => context.spec.words.clone(),
        };
        let claims = forge.body_claims(context.project, provider, &body);
        let registration = forge::Event::Change {
            row: forge::ChangeRow {
                direct,
                landing_wait: None,
                work: forge::WorkLanding::from_context(context),
                settling: false,
                behind_wait: None,
                room: None,
                kept: taken,
                copy_update: None,
                copy_landing_repair: None,
                checks: None,
                regate: None,
                ci_recheck: None,
                opened_source: source.clone(),
                source: prepared_source,
                source_head: None,
                prepared_base: None,
                goal_base_released: false,
                goal_branch_landing: None,
                task_release: None,
                job: None,
                signed: Box::new([]),
                owner_ask: None,
                owner_signed: None,
                owner_words: None,
                direct_approvals: None,
                task,
                repository: provider,
                branch: branch.clone(),
                base: base.clone(),
                // Job producers have no agent to supply their pull request's title.
                title: if close.is_some() {
                    context.spec.words.clone()
                } else if catch_up.is_some() {
                    Box::from(b"Catch up landing branch".as_slice())
                } else {
                    initial_change_title(&context.spec.parameters)
                },
                body,
                claims,
                reverts: Box::default(),
                priority,
                ci: None,
                asks: Box::new([]),
                handed: 0,
                previous: None,
                change: forge_change::Change {
                    ended_held: None,
                    early: forge_change::Early::None,
                    way: forge_change::Way::Queue,

                    task,
                    state: if source.is_some() {
                        forge_change::State::Taking { requested: false }
                    } else if requester_branch {
                        forge_change::State::Opening { requested: false }
                    } else {
                        forge_change::State::Producing { requested: false }
                    },
                    gates,
                    clean: Box::new([]),
                    gate_failures: Box::new([]),
                    capped_reviews: Box::new([]),
                    released_resolution: false,
                    released: None,
                    repairs: 0,
                    resolutions: 0,
                    updates: 0,
                    stale: None,
                    since: env.wall,
                    ready_since: None,
                    owns_turn: false,
                    last_head: None,
                    last_checked: None,
                    last_checked_by: None,
                    clock: None,
                },
                pull: None,
                pending: None,
                effect: forge_change::EffectResult::None,
                delegate: None,
                delegate_status: forge_change::Status::Unknown,
                spec_revision: 0,
                gate_revision: 0,
                delegate_flake: false,
                delegate_no_test: false,
                delegate_head: None,
                delegate_words: None,
                verdicts: Box::new([]),
                goal,
                milestone,
                person,
                goal_title,
                draft,
                ending: None,
                repair_tasks: Box::new([]),
                child_recipes: Box::new([]),
                raised: forge::RaisedLines::default(),
                resolution_tasks: Box::new([]),
                result: forge::ChangeResult::empty(),
                gate_remarks: Box::new([]),
                drift: None,
                base_repair,
                queue_repair: None,
                queue_repairs: 0,
                producing_charter: producer.unwrap_or(forge.charters().change),
                review_charter,
                way_policy,
                producing_llm: llm.producer,
                review_llm: llm.review,
                questions: forge_change::Questions { route, ..forge_change::Questions::default() },
                effect_account: None,
                producer_failure: None,
                handed_documents,
                temper_dir_fault: None,
                runner_ci: None,
                close_at: None,
                close_failures: None,
                close_refresh: None,
                report: Box::new([]),
                repairs,
                follows,
                catch_up,
                close,
                merge_result: None,
                land: None,
                history: None,
                follow_check: None,
            },
        };
        forge::step(
            forge,
            &env.with(forge::Limits { waits: env.limits.waits, ..env.limits.forge }),
            registration,
            &mut out,
        );
        work.push(Work::ForgeSettings(out));
        if forge.change(task).is_none() {
            return Some(Started::Kept);
        }
        let branch_name =
            forge::Name { forge: provider.forge, repository: provider.repository, what: forge::What::Branch(parts) };
        let base_name = forge::Name {
            forge: provider.forge,
            repository: provider.repository,
            what: forge::What::Branch(base_parts),
        };
        let resources: Box<[forge::Name]> = if forge.branch_head(&branch_name).is_some() {
            Box::new([branch_name.clone(), base_name])
        } else {
            Box::new([base_name])
        };
        work.push(Work::Forge(forge::Event::Names { task, resources }));
        if !requester_branch {
            work.push(Work::Forge(forge::Event::Hold { entry: 0, task, resource: branch_name, from: None }));
        }
        if let Some(goal) = &context.goal {
            subscribed =
                Some((goal.task, goal.ended_by, forge::Topic::Landings { repository: provider, branch: base.clone() }));
        }
    } else {
        change_results(forge, work, context, recovered);
        // Registration can persist before its branch hold meets a limit. A
        // release retries that entrance before the first producer claims it.
        let resource = forge::branch_name(provider, &branch);
        let released = match forge.task_context(task) {
            Some(owner) => release_reason(owner.due_reason),
            None => false,
        };
        let starting = match forge.change(task) {
            Some(row) => !row.terminal() && row.delegate.is_none() && row.change.last_head.is_none(),
            None => false,
        };
        if !requester_branch && released && starting && forge.hold(&resource).is_none() {
            work.push(Work::Forge(forge::Event::Hold { entry: 0, task, resource, from: None }));
        }
    }
    Some(Started::Ready { provider, base, taken: taken.is_some(), waits_word, subscribed })
}

#[derive(Debug)]
pub struct HandedPin {
    pub holder: u64,
    pub finish: Option<skein_forge::api::Commit>,
}

/// Admission of a written producer (temper/docs/design/domain/forge/change/written.md, 4.1).
#[must_use]
pub fn written_refusal(write_kind: Option<JobBound>, context: &tasks::RunContext) -> Option<&'static [u8]> {
    use forge::routing::{PREPARED_SOURCE, WRITTEN_FILES};
    const MALFORMED: &[u8] = b"malformed written files parameter 24.";
    let mut encoded = None;
    let mut conflict = false;
    for parameter in &context.spec.parameters {
        match parameter {
            tasks::Parameter::Bytes { name: WRITTEN_FILES, value } if encoded.is_none() => {
                encoded = Some(value.as_ref());
            }
            tasks::Parameter::Bytes { name: WRITTEN_FILES, .. }
            | tasks::Parameter::Number { name: WRITTEN_FILES, .. }
            | tasks::Parameter::Resource { name: WRITTEN_FILES, .. } => return Some(MALFORMED),
            tasks::Parameter::Bytes { name: 3 | 16 | 17 | 18 | 19 | PREPARED_SOURCE, .. }
            | tasks::Parameter::Number { name: 3 | 16 | 17 | 18 | 19 | PREPARED_SOURCE, .. }
            | tasks::Parameter::Resource { name: 3 | 16 | 17 | 18 | 19 | PREPARED_SOURCE, .. }
            | tasks::Parameter::Number { name: 11, value: 1 } => conflict = true,
            tasks::Parameter::Bytes { .. } | tasks::Parameter::Number { .. } | tasks::Parameter::Resource { .. } => {}
        }
    }
    let encoded = encoded?;
    if conflict {
        return Some(MALFORMED);
    }
    let spec_bound = if let Some(bound) = write_kind { bound.spec } else { u32::MAX };
    if !forge::jobs::valid_written_parameter(encoded, spec_bound) {
        return Some(MALFORMED);
    }
    if !context.authority.delegation.kinds.contains(&tasks::AuthorityExecutor::Job(forge::WRITE_KIND)) {
        return Some(b"change's write: its authority does not delegate to job kind 7.");
    }
    if write_kind.is_none() {
        return Some(b"change's write: job kind 7 is not declared.");
    }
    None
}

#[must_use]
pub fn close_refusal(
    forge: &forge::Domain,
    connector_number: u16,
    close_kind: Option<JobBound>,
    context: &tasks::RunContext,
) -> Option<&'static [u8]> {
    let mut request = None;
    let mut branch = false;
    let mut catch_up = false;
    let mut repository = None;
    for parameter in &context.spec.parameters {
        match parameter {
            tasks::Parameter::Bytes { name: 17, value } => request = Some(value.as_ref()),
            tasks::Parameter::Bytes { name: 3, .. } | tasks::Parameter::Number { name: 11, value: 1 } => branch = true,
            tasks::Parameter::Bytes { name: 16, .. } => catch_up = true,
            tasks::Parameter::Resource { name: 1, connector, resource } if *connector == connector_number => {
                repository = forge.repository_tag(context.project, *resource);
            }
            tasks::Parameter::Bytes { .. } | tasks::Parameter::Number { .. } | tasks::Parameter::Resource { .. } => {}
        }
    }
    let request = request?;
    if branch || catch_up || !request.starts_with(b"{\"version\":1,\"goal\":") {
        return Some(b"malformed close request parameter 17.");
    }
    let Some(bound) = close_kind else {
        return Some(b"change's close: job kind 4 is not declared.");
    };
    if !context.authority.delegation.kinds.contains(&tasks::AuthorityExecutor::Job(forge::CLOSE_KIND)) {
        return Some(b"change's close: its authority does not delegate to job kind 4.");
    }
    if let Some(repository) = repository
        && forge::jobs::close(&repository.name, request, bound.spec).is_none()
    {
        return Some(b"malformed close request parameter 17.");
    }
    None
}

#[must_use]
pub fn milestone_of(context: &tasks::RunContext, goal: Option<u64>) -> Option<u64> {
    let goal = goal?;
    for (ancestor, parent) in context.lineage.iter().zip(context.lineage.iter().skip(1)) {
        if ancestor.task == goal && tasks::gathering::executor(parent.executor) {
            return Some(parent.task);
        }
    }
    None
}

#[must_use]
pub fn branch_ancestor(connector: u16, context: &tasks::RunContext) -> Option<u64> {
    let closer = tasks::EndedBy::Closer(tasks::Closer { connector, code: GOAL_CLOSER_CODE });
    for row in &context.lineage {
        if tasks::gathering::executor(row.executor) && row.flags.ended_by == closer {
            return Some(row.task);
        }
    }
    None
}

fn held_by(forge: &forge::Domain, name: &forge::Name, goal: u64) -> bool {
    match forge.hold(name) {
        Some(hold) => hold.task == goal,
        None => false,
    }
}

#[must_use]
pub fn tracked_ancestor(forge: &forge::Domain, requester: tasks::Party) -> Option<u64> {
    let tasks::Party::Task(task) = requester else { return None };
    let context = forge.task_context(task)?;
    if context.tracked.is_some() && !tasks::gathering::executor(context.executor) {
        return Some(task);
    }
    Some(context.goal.as_ref()?.task)
}

#[must_use]
pub fn change_unpinned(forge: &forge::Domain, task: u64) -> bool {
    if !forge.droppable(task) && !forge.droppable_last(task) {
        return false;
    }
    let row = forge.change(task).expect("droppable change");
    let goal = match row.goal {
        Some(goal) => Some(goal),
        None => tracked_ancestor(forge, tasks::Party::Task(task)),
    };
    match goal {
        Some(goal) => forge.task_context(goal).is_none(),
        None => true,
    }
}

fn drop_settled_change(forge: &mut forge::Domain, env: &Env<Limits>, out: &mut Queue<forge::Request>) {
    let tasks = forge.change_tasks();
    if tasks.len() != skein_lib::usize_of(env.limits.forge.changes) {
        return;
    }
    let mut oldest = None;
    let mut oldest_last = None;
    for number in tasks {
        let settled = forge.droppable(number);
        if !change_unpinned(forge, number) {
            continue;
        }
        let slot = if settled { &mut oldest } else { &mut oldest_last };
        *slot = Some(match *slot {
            Some(prior) => number.min(prior),
            None => number,
        });
    }
    if let Some(task) = oldest.or(oldest_last) {
        forge::step(
            forge,
            &env.with(forge::Limits { waits: env.limits.waits, ..env.limits.forge }),
            forge::Event::DropChange { task },
            out,
        );
    }
}

pub fn change_results(
    forge: &forge::Domain,
    work: &mut Queue<Work>,
    context: &tasks::RunContext,
    recovered: Option<(u64, Option<skein_lib::Wall>)>,
) {
    let task = context.task;
    for word in &context.inbox {
        let tasks::Party::Task(child) = word.from else { continue };
        // A retired delegate's inbox terminal is not fresh evidence (change/repairs.md, A release).
        let Some((current, ref kind)) = forge.change(task).expect("registered change").delegate else { continue };
        if child != current {
            continue;
        }
        let writing = *kind == forge_change::Delegate::Produce
            && forge::routing::written_parameter(&context.spec.parameters).is_some();
        let failure = if writing
            || kind.is_land()
            || *kind == forge_change::Delegate::Close
            || *kind == forge_change::Delegate::Finish
        {
            crate::landing::failure(context, child, &word.kind)
        } else {
            None
        };
        let held = failure.is_some();
        let status = if held {
            Some((forge_change::Status::Failed, true, false))
        } else {
            change_delegate_status(&word.kind, kind)
        };
        if let Some((status, failed, cancelled)) = status {
            let mut no_change = false;
            if let tasks::MessageKind::Result(tasks::ResultKind::NoChange { .. }) = word.kind {
                no_change = true;
            }
            work.push(Work::Forge(forge::Event::DelegateResult {
                ended_at: match recovered {
                    Some((recovered, at)) if recovered == child => at,
                    Some(_) | None => None,
                },
                task,
                child,
                status,
                review_verdict: matches_review_verdict(&word.kind, kind),
                no_change,
                flake: if let tasks::MessageKind::Result(tasks::ResultKind::Verdict { code, .. }) = word.kind {
                    code == forge::REPAIR_FLAKE && repair_verdict(kind, code)
                } else {
                    false
                },
                no_test: if let tasks::MessageKind::Result(tasks::ResultKind::Verdict { code, .. }) = word.kind {
                    code == forge::REPAIR_NO_TEST && repair_verdict(kind, code)
                } else {
                    false
                },
                failed,
                lost: failure == Some(tasks::Class::Lost),
                cancelled,
                words: if held {
                    failure_words(context, child).unwrap_or(&word.words).into()
                } else {
                    word.words.clone()
                },
            }));
        }
    }
}

fn matches_review_verdict(kind: &tasks::MessageKind, delegate: &forge_change::Delegate) -> bool {
    if let forge_change::Delegate::Gate { .. } = delegate
        && let tasks::MessageKind::Result(tasks::ResultKind::Verdict { code: 1 | 2, .. }) = kind
    {
        true
    } else {
        false
    }
}

fn release_reason(why: jig_domain_contract::ops::DueReason) -> bool {
    why == jig_domain_contract::ops::DueReason::Released || why == jig_domain_contract::ops::DueReason::Measured
}

#[must_use]
pub fn failure_words(context: &tasks::RunContext, child: u64) -> Option<&[u8]> {
    failed_words(crate::landing::delegate_phase(context, child)?)
}

fn failed_words(phase: &tasks::Phase) -> Option<&[u8]> {
    let tasks::Phase::Held { why, source, .. } = phase else { return None };
    preparation_words(*why, source.as_deref())
}

fn preparation_words(why: tasks::Hold, source: Option<&tasks::HoldSource>) -> Option<&[u8]> {
    let tasks::Hold::Failures(_) = why else { return None };
    let Some(tasks::HoldSource::Preparation { words }) = source else { return None };
    Some(words)
}

fn goal_draft(words: &[u8]) -> Option<Box<[u8]>> {
    let path = temper_client_protocol_wire::goal_draft(words)?;
    Some(forge::text::fit(path, 256, "…".as_bytes()))
}

fn owner_wait(forge: &forge::Domain, task: u64, project: u32, follows: &forge::ChangeFollows) -> bool {
    if !crate::follow::unstarted(forge, task) {
        return false;
    }
    let Some(setting) = forge.follow(project, follows.follow) else { return true };
    let Some(row) = forge.follow_row(project, follows.follow) else { return true };

    for after in &follows.commits {
        for entry in &row.queue {
            if entry.after == *after
                && (crate::follow::matches_owner_hold(&entry.state)
                    || crate::follow::pending_hold(row, after)
                    || (setting.start == forge::settings::FollowStart::Owner && !entry.word))
            {
                return true;
            }
        }
    }
    false
}

fn requesting_run_person(forge: u16, row: &tasks::RunContext) -> Option<u64> {
    match row.requester {
        tasks::Party::Person(person) => Some(person),
        tasks::Party::Deployment { .. } => None,
        tasks::Party::Task(_) => {
            let parent = row.lineage.first()?;
            if tasks::gathering::executor(parent.executor) {
                return requesting_person(parent.requester);
            }
            let change = tasks::Executor::Procedure { connector: forge, code: CHANGE_CODE };
            if parent.executor == change {
                return change_person(row, parent);
            }
            requesting_person(row.served_chat?.requester)
        }
    }
}

fn requesting_person(requester: tasks::Party) -> Option<u64> {
    match requester {
        tasks::Party::Person(person) => Some(person),
        tasks::Party::Task(_) | tasks::Party::Deployment { .. } => None,
    }
}

fn change_person(builder: &tasks::RunContext, parent: &jig_domain_contract::ops::AncestorContext) -> Option<u64> {
    let tasks::Contract::Change { connector, kind: 2, .. } = builder.contract else { return None };
    if parent.executor == (tasks::Executor::Procedure { connector, code: CHANGE_CODE })
        && parent.work.as_ref()?.revision != 0
    {
        requesting_person(parent.requester)
    } else {
        None
    }
}
