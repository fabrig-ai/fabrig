//! Named limits and strict profile selection (jig/docs/design/protocol/limits.md).
use crate::{Limits, Path, Problem, Problems, Segment, What, profile, read, stock};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::settings::Override;
use skein_json::{Document, document::Kind};
use skein_lib::{Duration, List, bytes};

/// Every overridable limit by its dotted name (protocol/channel/figures.md, 2).
#[must_use]
pub fn list(limits: &Limits) -> List<(&'static str, u64)> {
    let mut values = List::uncapped();
    for name in &crate::names::NAMES {
        values.push((name.name, (name.value)(limits))).expect("uncapped named limits");
    }
    values
}

/// Replace one whole scalar limit. The composed reader checks the resulting profile.
pub fn apply(limits: &mut Limits, name: &[u8], value: u64) -> Result<(), What> {
    if crate::names::find(name).is_none() {
        return Err(What::Override);
    }
    if name == b"store.checkpoints.keep" {
        limits.store.checkpoints.keep = count(value)?;
        return Ok(());
    }
    let Limits { core, hub, link, token, driver, .. } = limits;
    if name == b"accounts.token" {
        *token = count(value)?;
        driver.client.document.token_bytes = *token;
        return Ok(());
    }
    if name == b"accounts.sign_in_deadline_ms" {
        driver.client.sign_in_time = millis(value)?;
        return Ok(());
    }
    if name == b"io.output" {
        limits.io.output = count(value)?;
        return Ok(());
    }
    let dot = bytes::find(name, b".").ok_or(What::Override)?;
    let owner = name.get(..dot).ok_or(What::Override)?;
    let field = name.get(dot.checked_add(1).ok_or(What::Override)?..).ok_or(What::Override)?;
    match owner {
        b"tasks" => {
            set_tasks(&mut core.tasks, field, value)?;
            core.people.spec_bytes = core.tasks.spec_bytes;
            Ok(())
        }
        b"people" => {
            set_people(&mut core.people, field, value)?;
            limits.clients.sign_in_lifetime = core.people.sign_in_lifetime;
            limits.clients.sign_ins = core.people.sign_ins;
            Ok(())
        }
        b"fleet" => set_fleet(&mut core.fleet, field, value),
        b"authority" => {
            set_authority(&mut core.authority, field, value)?;
            core.documents.roles = core.authority.roles;
            Ok(())
        }
        b"brief" => set_brief(&mut core.brief, field, value),
        b"accounts" => {
            set_accounts(&mut core.accounts, field, value)?;
            core.fleet.reads = core.accounts.accounts;
            driver.listeners = core.accounts.sign_ins.checked_mul(2).ok_or(What::Override)?;
            driver.accounts = profile::driver_places(&core.accounts).ok_or(What::Override)?;
            Ok(())
        }
        b"views" => set_views(&mut core.views, field, value),
        b"notes" => set_notes(&mut core.notes, field, value),
        b"hub" => set_hub(hub, field, value),
        b"output" if field == b"chunk_bytes" => set_link(link, name, value),
        b"output" => set_hub(hub, name, value),
        b"documents" => set_documents(&mut core.documents, field, value),
        b"core" => set_core(core, field, value),
        b"retention" => set_core(core, name, value),
        b"waits" => set_waits(&mut core.waits, field, value),
        b"link" => set_link(link, field, value),
        b"clients" => {
            if let Some(field) = field.strip_prefix(b"public.") {
                return set_public(&mut limits.clients.public, field, value);
            }
            let count = count(value)?;
            if count == 0 {
                return Err(What::Override);
            }
            match field {
                b"streams" => limits.clients.streams = count,
                b"exchanges" => limits.clients.exchanges = count,
                b"queued_bytes" => limits.clients.queued_bytes = count,
                b"exchanges_per_client" => limits.clients.exchanges_per_client = count,
                b"reads_per_client" => limits.clients.reads_per_client = count,
                b"openings_per_client" => limits.clients.openings_per_client = count,
                b"provider_codes" => limits.clients.provider_codes = count,
                b"provider_tokens" => limits.clients.provider_tokens = count,
                _ => return Err(What::Override),
            }
            Ok(())
        }
        b"clients_http" => {
            if field == b"public_calls" {
                limits.clients_http.public_calls = count(value)?;
                return Ok(());
            }
            let count = count(value)?;
            if count == 0 {
                return Err(What::Override);
            }
            match field {
                b"streams" => limits.clients_http.streams = count,
                b"calls" => limits.clients_http.calls = count,
                _ => return Err(What::Override),
            }
            Ok(())
        }
        _ => Err(What::Override),
    }
}
fn set_public(limits: &mut jig_protocol_engine_clients::PublicLimits, name: &[u8], value: u64) -> Result<(), What> {
    match name {
        b"reads" => limits.reads = count(value)?,
        b"rate" => limits.rate = count(value)?,
        b"rate_burst" => limits.rate_burst = count(value)?,
        b"bytes" => limits.bytes = value,
        b"bytes_burst" => limits.bytes_burst = value,
        b"answer_bytes" => limits.answer_bytes = count(value)?,
        b"max_age" => limits.max_age = count(value)?,
        _ => return Err(What::Override),
    }
    Ok(())
}

fn count(value: u64) -> Result<u32, What> {
    u32::try_from(value).or(Err(What::Override))
}
fn millis(value: u64) -> Result<Duration, What> {
    if value.checked_mul(1_000_000).is_none() {
        return Err(What::Override);
    }
    Ok(Duration::from_millis(value))
}

#[expect(clippy::too_many_lines, reason = "one exhaustive owner match names every task limit and retry member")]
fn set_tasks(limits: &mut jig_domain_core_vocabulary::tasks::Limits, name: &[u8], value: u64) -> Result<(), What> {
    let jig_domain_core_vocabulary::tasks::Limits {
        placed_holds,
        project_placed_holds,
        party_placed_holds,
        exemptions,
        tasks,
        funders,
        project_tasks,
        project_goals,
        tree_tasks,
        depth,
        delegates,
        references,
        subscriptions,
        batch,
        batch_bytes,
        dependencies,
        circle,
        holdings,
        hold_kinds,
        resource_reports,
        pools,
        hold_segments,
        hold_bytes,
        hold_waiters,
        hold_wait,
        grace,
        inputs,
        spec_bytes,
        parameters,
        result_bytes,
        run_inbox,
        inbox_messages,
        inbox_bytes,
        message_bytes,
        person_stall,
        proposal_stall,
        escalation_stall,
        saved_resources,
        contract_choices,
        charters,
        charter_documents,
        charter_parts,
        authority_grants,
        authority_segments,
        authority_bytes,
        executor_kinds,
        retries,
        facts,
        room_refusals,
        ..
    } = limits;
    let jig_domain_core_vocabulary::tasks::Retries { transient, permanent, run, agent, lost, invalid, infrastructure } =
        retries;
    let jig_domain_core_vocabulary::tasks::Retry {
        retries: transient_retries,
        base: transient_base,
        max: transient_max,
    } = transient;
    let jig_domain_core_vocabulary::tasks::Retry {
        retries: permanent_retries,
        base: permanent_base,
        max: permanent_max,
    } = permanent;
    let jig_domain_core_vocabulary::tasks::Retry { retries: run_retries, base: run_base, max: run_max } = run;
    let jig_domain_core_vocabulary::tasks::Retry { retries: agent_retries, base: agent_base, max: agent_max } = agent;
    let jig_domain_core_vocabulary::tasks::Retry { retries: lost_retries, base: lost_base, max: lost_max } = lost;
    let jig_domain_core_vocabulary::tasks::Retry { retries: invalid_retries, base: invalid_base, max: invalid_max } =
        invalid;
    let jig_domain_core_vocabulary::tasks::Retry {
        retries: infrastructure_retries,
        base: infrastructure_base,
        max: infrastructure_max,
    } = infrastructure;
    match name {
        b"placed_holds" => *placed_holds = count(value)?,
        b"project_placed_holds" => *project_placed_holds = count(value)?,
        b"party_placed_holds" => *party_placed_holds = count(value)?,
        b"exemptions" => *exemptions = count(value)?,
        b"tasks" => *tasks = count(value)?,
        b"funders" => *funders = count(value)?,
        b"project_tasks" => *project_tasks = count(value)?,
        b"project_goals" => *project_goals = count(value)?,
        b"tree_tasks" => *tree_tasks = count(value)?,
        b"depth" => *depth = count(value)?,
        b"delegates" => *delegates = count(value)?,
        b"references" => *references = count(value)?,
        b"subscriptions" => *subscriptions = count(value)?,
        b"batch" => *batch = count(value)?,
        b"batch_bytes" => *batch_bytes = count(value)?,
        b"dependencies" => *dependencies = count(value)?,
        b"circle" => *circle = count(value)?,
        b"holdings" => *holdings = count(value)?,
        b"hold_kinds" => *hold_kinds = count(value)?,
        b"resource_reports" => *resource_reports = count(value)?,
        b"pools" => *pools = count(value)?,
        b"hold_segments" => *hold_segments = count(value)?,
        b"hold_bytes" => *hold_bytes = count(value)?,
        b"hold_waiters" => *hold_waiters = count(value)?,
        b"hold_wait_ms" => *hold_wait = millis(value)?,
        b"grace_ms" => *grace = millis(value)?,
        b"inputs" => *inputs = count(value)?,
        b"spec_bytes" => *spec_bytes = count(value)?,
        b"parameters" => *parameters = count(value)?,
        b"result_bytes" => *result_bytes = count(value)?,
        b"run_inbox" => *run_inbox = count(value)?,
        b"inbox_messages" => *inbox_messages = count(value)?,
        b"inbox_bytes" => *inbox_bytes = count(value)?,
        b"message_bytes" => *message_bytes = count(value)?,
        b"person_stall_ms" => *person_stall = millis(value)?,
        b"proposal_stall_ms" => *proposal_stall = millis(value)?,
        b"escalation_stall_ms" => *escalation_stall = millis(value)?,
        b"saved_resources" => *saved_resources = count(value)?,
        b"contract_choices" => *contract_choices = count(value)?,
        b"charters" => *charters = count(value)?,
        b"charter_documents" => *charter_documents = count(value)?,
        b"charter_parts" => *charter_parts = count(value)?,
        b"authority_grants" => *authority_grants = count(value)?,
        b"authority_segments" => *authority_segments = count(value)?,
        b"authority_bytes" => *authority_bytes = count(value)?,
        b"executor_kinds" => *executor_kinds = count(value)?,
        b"facts" => *facts = count(value)?,
        b"room_refusals" => *room_refusals = count(value)?,
        b"retries.transient.retries" => *transient_retries = count(value)?,
        b"retries.transient.base_ms" => *transient_base = millis(value)?,
        b"retries.transient.max_ms" => *transient_max = millis(value)?,
        b"retries.permanent.retries" => *permanent_retries = count(value)?,
        b"retries.permanent.base_ms" => *permanent_base = millis(value)?,
        b"retries.permanent.max_ms" => *permanent_max = millis(value)?,
        b"retries.run.retries" => *run_retries = count(value)?,
        b"retries.run.base_ms" => *run_base = millis(value)?,
        b"retries.run.max_ms" => *run_max = millis(value)?,
        b"retries.agent.retries" => *agent_retries = count(value)?,
        b"retries.agent.base_ms" => *agent_base = millis(value)?,
        b"retries.agent.max_ms" => *agent_max = millis(value)?,
        b"retries.lost.retries" => *lost_retries = count(value)?,
        b"retries.lost.base_ms" => *lost_base = millis(value)?,
        b"retries.lost.max_ms" => *lost_max = millis(value)?,
        b"retries.invalid.retries" => *invalid_retries = count(value)?,
        b"retries.invalid.base_ms" => *invalid_base = millis(value)?,
        b"retries.invalid.max_ms" => *invalid_max = millis(value)?,
        b"retries.infrastructure.retries" => *infrastructure_retries = count(value)?,
        b"retries.infrastructure.base_ms" => *infrastructure_base = millis(value)?,
        b"retries.infrastructure.max_ms" => *infrastructure_max = millis(value)?,
        _ => return Err(What::Override),
    }
    Ok(())
}

fn set_people(limits: &mut jig_domain_core_vocabulary::people::Limits, name: &[u8], value: u64) -> Result<(), What> {
    let jig_domain_core_vocabulary::people::Limits {
        program_hosts,
        program_host_name_bytes,
        act_grants: _,
        operations,
        batch,
        people,
        inbox_entries,
        inbox_tasks,
        inbox_recipients,
        sign_ins,
        projects,
        holdings,
        initial_owners,
        requests,
        room_refusals,
        pending,
        waiters,
        identity_bytes,
        words,
        spec_bytes: _,
        amendment_bytes,
        sign_in_lifetime,
        request_retention,
        facts,
    } = limits;
    match name {
        b"program_hosts" => *program_hosts = count(value)?,
        b"program_host_name_bytes" => *program_host_name_bytes = count(value)?,
        b"operations" => *operations = count(value)?,
        b"batch" => *batch = count(value)?,
        b"people" => *people = count(value)?,
        b"inbox_entries" => *inbox_entries = count(value)?,
        b"inbox_tasks" => *inbox_tasks = count(value)?,
        b"inbox_recipients" => *inbox_recipients = count(value)?,
        b"sign_ins" => *sign_ins = count(value)?,
        b"projects" => *projects = count(value)?,
        b"holdings" => *holdings = count(value)?,
        b"initial_owners" => *initial_owners = count(value)?,
        b"requests" => *requests = count(value)?,
        b"room_refusals" => *room_refusals = count(value)?,
        b"pending" => *pending = count(value)?,
        b"waiters" => *waiters = count(value)?,
        b"identity_bytes" => *identity_bytes = count(value)?,
        b"words" => *words = count(value)?,
        b"amendment_bytes" => *amendment_bytes = count(value)?,
        b"sign_in_lifetime_ms" => *sign_in_lifetime = millis(value)?,
        b"request_retention_ms" => *request_retention = millis(value)?,
        b"facts" => *facts = count(value)?,
        _ => return Err(What::Override),
    }
    Ok(())
}

fn set_fleet(limits: &mut jig_domain_core_vocabulary::fleet::Limits, name: &[u8], value: u64) -> Result<(), What> {
    let jig_domain_core_vocabulary::fleet::Limits {
        reads: _,
        configured_workers,
        worker_name_bytes,
        program_sources,
        source_detail_bytes,
        workers,
        needs_bytes,
        engine_slots,
        slots,
        workstreams,
        attempts,
        grants,
        calls,
        call_name_bytes,
        progress_bytes,
        turns,
        grace,
        restart_wait,
        facts,
        history,
    } = limits;
    match name {
        b"configured_workers" => *configured_workers = count(value)?,
        b"worker_name_bytes" => *worker_name_bytes = count(value)?,
        b"program_sources" => *program_sources = count(value)?,
        b"source_detail_bytes" => *source_detail_bytes = count(value)?,
        b"workers" => *workers = count(value)?,
        b"needs_bytes" => *needs_bytes = value,
        b"engine_slots" => *engine_slots = count(value)?,
        b"slots" => *slots = count(value)?,
        b"workstreams" => *workstreams = count(value)?,
        b"attempts" => *attempts = count(value)?,
        b"grants" => *grants = count(value)?,
        b"calls" => *calls = count(value)?,
        b"call_name_bytes" => *call_name_bytes = value,
        b"progress_bytes" => *progress_bytes = value,
        b"turns" => *turns = count(value)?,
        b"grace_ms" => *grace = millis(value)?,
        b"restart_wait_ms" => {
            if value > 86_400_000 {
                return Err(What::Override);
            }
            *restart_wait = millis(value)?;
        }
        b"facts" => *facts = count(value)?,
        b"history" => *history = count(value)?,
        _ => return Err(What::Override),
    }
    Ok(())
}

fn set_authority(
    limits: &mut jig_domain_core_vocabulary::authority::Limits,
    name: &[u8],
    value: u64,
) -> Result<(), What> {
    let jig_domain_core_vocabulary::authority::Limits {
        projects,
        roles,
        requirements,
        facts,
        grants,
        executors,
        segments,
        segment_bytes,
        implications,
        batch,
        accounts,
        writes,
    } = limits;
    match name {
        b"projects" => *projects = count(value)?,
        b"roles" => *roles = count(value)?,
        b"requirements" => *requirements = count(value)?,
        b"facts" => *facts = count(value)?,
        b"grants" => *grants = count(value)?,
        b"executors" => *executors = count(value)?,
        b"segments" => *segments = count(value)?,
        b"segment_bytes" => *segment_bytes = count(value)?,
        b"implications" => *implications = count(value)?,
        b"batch" => *batch = count(value)?,
        b"accounts" => *accounts = count(value)?,
        b"writes" => *writes = count(value)?,
        _ => return Err(What::Override),
    }
    Ok(())
}

fn set_brief(limits: &mut jig_domain_core_vocabulary::brief::Limits, name: &[u8], value: u64) -> Result<(), What> {
    let jig_domain_core_vocabulary::brief::Limits { briefs, sections, read_bytes, brief_bytes, .. } = limits;
    match name {
        b"briefs" => *briefs = count(value)?,
        b"sections" => *sections = count(value)?,
        b"read_bytes" => *read_bytes = count(value)?,
        b"brief_bytes" => *brief_bytes = count(value)?,
        _ => return Err(What::Override),
    }
    Ok(())
}

fn set_accounts(
    limits: &mut jig_domain_core_vocabulary::accounts::Limits,
    name: &[u8],
    value: u64,
) -> Result<(), What> {
    let jig_domain_core_vocabulary::accounts::Limits {
        program_hosts,
        accounts,
        holder_accounts,
        program_names,
        sources,
        sign_ins,
        credentials,
        backoff_base,
        backoff_max,
        retry,
        move_deadline,
        spent_attention,
        facts,
    } = limits;
    match name {
        b"program_hosts" => *program_hosts = count(value)?,
        b"accounts" => *accounts = count(value)?,
        b"holder_accounts" => *holder_accounts = count(value)?,
        b"program_names" => *program_names = count(value)?,
        b"sources" => *sources = count(value)?,
        b"sign_ins" => *sign_ins = count(value)?,
        b"credentials" => *credentials = count(value)?,
        b"backoff_base_ms" => *backoff_base = millis(value)?,
        b"backoff_max_ms" => *backoff_max = millis(value)?,
        b"retry_ms" => *retry = millis(value)?,
        b"move_deadline_ms" => *move_deadline = millis(value)?,
        b"spent_attention_ms" => *spent_attention = millis(value)?,
        b"facts" => *facts = count(value)?,
        _ => return Err(What::Override),
    }
    Ok(())
}

fn set_views(limits: &mut jig_domain_core_vocabulary::views::Limits, name: &[u8], value: u64) -> Result<(), What> {
    let jig_domain_core_vocabulary::views::Limits {
        runs,
        watchers,
        watchers_per_party,
        subjects_per_change,
        text_bytes,
        facts,
    } = limits;
    match name {
        b"runs" => *runs = count(value)?,
        b"watchers" => *watchers = count(value)?,
        b"watchers_per_party" => *watchers_per_party = count(value)?,
        b"subjects_per_change" => *subjects_per_change = count(value)?,
        b"text_bytes" => *text_bytes = count(value)?,
        b"facts" => *facts = count(value)?,
        _ => return Err(What::Override),
    }
    Ok(())
}

fn set_notes(limits: &mut jig_domain_core_vocabulary::notes::Limits, name: &[u8], value: u64) -> Result<(), What> {
    let jig_domain_core_vocabulary::notes::Limits {
        scopes,
        entries_per_scope,
        party_entries,
        party_bytes,
        pattern_bytes,
        description_bytes,
        body_bytes,
        references,
        load_rows,
        lines,
        recalled,
    } = limits;
    match name {
        b"scopes" => *scopes = count(value)?,
        b"entries_per_scope" => *entries_per_scope = count(value)?,
        b"party_entries" => *party_entries = count(value)?,
        b"party_bytes" => *party_bytes = count(value)?,
        b"pattern_bytes" => *pattern_bytes = count(value)?,
        b"description_bytes" => *description_bytes = count(value)?,
        b"body_bytes" => *body_bytes = count(value)?,
        b"references" => *references = count(value)?,
        b"load_rows" => *load_rows = count(value)?,
        b"lines" => *lines = count(value)?,
        b"recalled" => *recalled = count(value)?,
        _ => return Err(What::Override),
    }
    Ok(())
}

fn set_hub(limits: &mut jig_domain_host::Limits, name: &[u8], value: u64) -> Result<(), What> {
    let jig_domain_host::Limits {
        drain_grace: _,
        application_ask_bytes: _,
        application_answer_bytes: _,
        program_sources,
        source_interval: _,
        source_timeout: _,
        slots,
        accounts,
        charter_bytes,
        transcript_bytes,
        delivery_evidence_bytes,
        turn_bytes,
        outcome_bytes,
        detail_bytes,
        held,
        inbox,
        event_bytes,
        run_calls,
        facts,
        told,
        turns,
        turn_queue_bytes,
        output_room_bytes,
        piece_bytes,
    } = limits;
    match name {
        b"program_sources" => *program_sources = count(value)?,
        b"slots" => *slots = count(value)?,
        b"accounts" => *accounts = count(value)?,
        b"charter_bytes" => *charter_bytes = value,
        b"transcript_bytes" => *transcript_bytes = value,
        b"delivery_evidence_bytes" => *delivery_evidence_bytes = value,
        b"turn_bytes" => *turn_bytes = value,
        b"outcome_bytes" => *outcome_bytes = value,
        b"detail_bytes" => *detail_bytes = count(value)?,
        b"held" => *held = count(value)?,
        b"inbox" => *inbox = count(value)?,
        b"event_bytes" => *event_bytes = value,
        b"run_calls" => *run_calls = count(value)?,
        b"facts" => *facts = count(value)?,
        b"told" => *told = count(value)?,
        b"turns" => *turns = count(value)?,
        b"turn_queue_bytes" => *turn_queue_bytes = value,
        b"output.room_bytes" => *output_room_bytes = value,
        b"piece_bytes" => *piece_bytes = count(value)?,
        _ => return Err(What::Override),
    }
    Ok(())
}

fn set_documents(
    limits: &mut jig_domain_core_vocabulary::documents::DocumentLimits,
    name: &[u8],
    value: u64,
) -> Result<(), What> {
    let jig_domain_core_vocabulary::documents::DocumentLimits {
        roles: _,
        rows,
        text_bytes,
        card_bytes,
        inbox_bytes,
        chips,
        lines,
        versions,
        segments: _,
        grants: _,
        executors: _,
        implications: _,
    } = limits;
    let jig_domain_core_vocabulary::documents::Versions { minimum, maximum } = versions;
    match name {
        b"rows" => *rows = count(value)?,
        b"text_bytes" => *text_bytes = count(value)?,
        b"card_bytes" => *card_bytes = value,
        b"inbox_bytes" => *inbox_bytes = value,
        b"chips" => *chips = count(value)?,
        b"lines" => *lines = count(value)?,
        b"versions.minimum" => *minimum = count(value)?,
        b"versions.maximum" => *maximum = count(value)?,
        _ => return Err(What::Override),
    }
    Ok(())
}

#[expect(clippy::too_many_lines, reason = "one exhaustive destructure names each core limit's owner")]
fn set_core(limits: &mut jig_domain_core_vocabulary::Limits, name: &[u8], value: u64) -> Result<(), What> {
    if let Some(field) = name.strip_prefix(b"public.") {
        let value = u16::try_from(value).or(Err(What::Override))?;
        match field {
            b"goals" => limits.public.goals = value,
            b"ended" => limits.public.ended = value,
            b"lines" => limits.public.lines = value,
            b"depth" => limits.public.depth = value,
            _ => return Err(What::Override),
        }
        return Ok(());
    }
    let jig_domain_core_vocabulary::Limits {
        retention,
        waits: _,
        routes: _,
        public: _,
        settings,
        templates,
        fill_mark,
        connectors,
        resume_bytes,
        run_bytes,
        policy_bytes,
        escalation_reason_bytes,
        load_slots,
        load_bytes,
        call_records,
        call_answer_bytes,
        tasks: _,
        authority: _,
        people: _,
        fleet: _,
        brief: _,
        brief_parts,
        brief_core_budgets,
        accounts: _,
        notes: _,
        documents: _,
        views: _,
    } = limits;
    let jig_domain_core_vocabulary::CoreBriefBudgets {
        tail,
        task,
        dependencies,
        attempts,
        plan,
        notes,
        preferences,
        now,
        holdings,
    } = brief_core_budgets;
    match name {
        b"settings.proposals" => {
            if value == 0 {
                return Err(What::Override);
            }
            settings.proposals = count(value)?;
        }
        b"settings.revisions" | b"settings.versions" => {
            if value == 0 {
                return Err(What::Override);
            }
            if name == b"settings.revisions" {
                settings.revisions = count(value)?;
            } else {
                settings.versions = count(value)?;
            }
        }
        b"settings.history" => {
            if value == 0 {
                return Err(What::Override);
            }
            settings.history = count(value)?;
        }
        b"settings.alternatives" => settings.alternatives = count(value)?,
        b"settings.permissions" => settings.permissions = count(value)?,
        b"retention.turns_ms" => retention.turns = millis(value)?,
        b"retention.records_ms" => retention.records = millis(value)?,
        b"retention.summaries_ms" => retention.summaries = millis(value)?,
        b"templates" => *templates = count(value)?,
        b"fill_mark" => *fill_mark = value,
        b"connectors" => *connectors = count(value)?,
        b"resume_bytes" => *resume_bytes = count(value)?,
        b"run_bytes" => *run_bytes = count(value)?,
        b"policy_bytes" => *policy_bytes = value,
        b"escalation_reason_bytes" => *escalation_reason_bytes = count(value)?,
        b"load_slots" => *load_slots = count(value)?,
        b"load_bytes" => *load_bytes = value,
        b"call_records" => *call_records = count(value)?,
        b"call_answer_bytes" => *call_answer_bytes = count(value)?,
        b"brief_parts" => *brief_parts = count(value)?,
        b"brief_core_budgets.tail" => *tail = count(value)?,
        b"brief_core_budgets.task" => *task = count(value)?,
        b"brief_core_budgets.dependencies" => *dependencies = count(value)?,
        b"brief_core_budgets.attempts" => *attempts = count(value)?,
        b"brief_core_budgets.plan" => *plan = count(value)?,
        b"brief_core_budgets.notes" => *notes = count(value)?,
        b"brief_core_budgets.preferences" => *preferences = count(value)?,
        b"brief_core_budgets.now" => *now = count(value)?,
        b"brief_core_budgets.holdings" => *holdings = count(value)?,
        _ => return Err(What::Override),
    }
    Ok(())
}

fn set_waits(limits: &mut jig_domain_core_vocabulary::Figures, name: &[u8], value: u64) -> Result<(), What> {
    if value == 0 {
        return Err(What::Override);
    }
    let field = match name {
        b"question_ms" => &mut limits.question,
        b"party_ms" => &mut limits.party,
        b"news_ms" => &mut limits.news,
        b"host_ms" => &mut limits.host,
        b"account_ms" => &mut limits.account,
        b"step_ms" => &mut limits.step,
        b"room_ms" => &mut limits.room,
        b"sign_off_ms" => &mut limits.sign_off,
        _ => return Err(What::Override),
    };
    *field = millis(value)?;
    Ok(())
}

fn set_link(limits: &mut crate::Link, field: &[u8], value: u64) -> Result<(), What> {
    let crate::Link {
        chunk,
        output_chunk_bytes,
        name,
        secret,
        names,
        opening,
        handshake,
        hello,
        ping,
        silence,
        stall,
        backoff,
        ceiling,
        proved,
        busy,
        facts,
    } = limits;
    match field {
        b"chunk" => *chunk = count(value)?,
        b"output.chunk_bytes" => {
            let bytes = count(value)?;
            if bytes == 0 {
                return Err(What::Override);
            }
            *output_chunk_bytes = bytes;
        }
        b"name" => *name = count(value)?,
        b"secret" => *secret = count(value)?,
        b"names" => *names = count(value)?,
        b"opening" => *opening = count(value)?,
        b"handshake_ms" => *handshake = millis(value)?,
        b"hello_ms" => *hello = millis(value)?,
        b"ping_ms" => *ping = millis(value)?,
        b"silence_ms" => *silence = millis(value)?,
        b"stall_ms" => *stall = millis(value)?,
        b"backoff_ms" => *backoff = millis(value)?,
        b"ceiling_ms" => *ceiling = millis(value)?,
        b"proved_ms" => *proved = millis(value)?,
        b"busy_ms" => *busy = millis(value)?,
        b"facts" => *facts = count(value)?,
        _ => return Err(What::Override),
    }
    Ok(())
}

/// Best-known limits and the problems found while reading them (protocol/limits.md).
#[must_use]
#[derive(Debug)]
pub struct Parsed {
    /// The base, or the named profile, with applied overrides; the base if no profile was recognized.
    /// These limits may be used for further diagnostics, but require no problems for startup.
    pub limits: Limits,
    pub problems: Problems,
}

/// Read the limits member over jig's stock, retaining its limits when checks find problems.
pub fn parse(document: &Document, at: u32, path: &Path) -> Parsed {
    parse_over(document, at, path, &stock())
}

/// Read the limits member over a base (protocol/limits.md, the stock).
/// An absent or standard profile reads the base; problems retain the best-known limits.
pub fn parse_over(document: &Document, at: u32, path: &Path, base: &Limits) -> Parsed {
    read_over(document, at, path, base).0
}

/// Apply settings overrides by the document reader's names and checks (limits.md, limits as settings).
pub fn with_overrides(base: &Limits, overrides: &[Override]) -> Result<Limits, Problems> {
    if overrides.is_empty() {
        return Ok(*base);
    }
    let capacity = u32::try_from(overrides.len()).expect("core-checked override count fits u32");
    let path = Path::root();
    let mut resolution = Resolution::new(base, capacity);
    for given in overrides {
        resolution.name(&given.name);
        resolution.apply(&given.name, Ok(given.value), &path);
    }
    resolution.finish_members(&path);
    resolution.finish(&path, &path);
    let (parsed, _) = resolution.parsed();
    if parsed.problems.is_empty() {
        return Ok(parsed.limits);
    }
    let mut problems = Problems::empty();
    for problem in &parsed.problems.problems {
        let path = setting_path(&problem.path, overrides);
        problems.push(path, problem.what);
    }
    problems.past = problems.past.saturating_add(parsed.problems.past);
    Err(problems)
}

// Canonical checks may name an unoverridden dependent figure. Keep its dotted name
// as one member too; a whole-set refusal names the first supplied setting.
fn setting_path(path: &Path, overrides: &[Override]) -> Path {
    let mut parts = List::with_capacity(path.segments.len().checked_mul(2).expect("limit path fits u32"));
    for (index, segment) in path.segments.iter().enumerate() {
        match segment {
            Segment::Member(name) => {
                if index == 0 && name.as_ref() == b"limits" {
                    continue;
                }
                if !parts.is_empty() {
                    parts.push(b".".as_slice()).expect("capacity includes separators");
                }
                parts.push(name.as_ref()).expect("capacity includes every member");
            }
            Segment::Index(_) => unreachable!("limit diagnostics name scalar members"),
        }
    }
    if parts.is_empty() {
        return Path::root().member(&overrides.first().expect("nonempty overrides").name);
    }
    Path::root().member(&bytes::concat(parts.as_slice()))
}

/// The reader alone keeps the names needed for document-derived limits.
pub(crate) struct Overridden {
    calls: bool,
    exchanges: bool,
    pub(crate) hub_slots: bool,
}

// Both input forms apply, follow dependent figures and check through this resolution.
struct Resolution {
    limits: Limits,
    problems: Problems,
    names: List<Box<[u8]>>,
    overridden: Overridden,
    streams: bool,
}
impl Resolution {
    fn new(base: &Limits, capacity: u32) -> Self {
        Self {
            limits: *base,
            problems: Problems::empty(),
            names: List::with_capacity(capacity),
            overridden: Overridden { calls: false, exchanges: false, hub_slots: false },
            streams: false,
        }
    }

    fn name(&mut self, name: &[u8]) {
        self.names.push(bytes::copy_of(name)).expect("capacity includes every supplied name");
        self.overridden.calls |= name == b"clients_http.calls";
        self.overridden.exchanges |= name == b"clients.exchanges";
        self.overridden.hub_slots |= name == b"hub.slots";
        self.streams |= name == b"clients.streams"
            || name == b"clients.exchanges"
            || name == b"clients_http.streams"
            || name == b"clients_http.calls";
    }

    fn apply(&mut self, name: &[u8], value: Result<u64, What>, path: &Path) {
        let result = match value {
            Ok(value) => apply(&mut self.limits, name, value),
            Err(what) => Err(what),
        };
        if let Err(what) = result {
            self.problems.push(path.member(name), what);
        }
    }

    fn derive_carriers(&mut self) {
        self.overridden.derive_carriers(&mut self.limits);
        for name in &self.names {
            if name.as_ref() == b"people.words" {
                return;
            }
        }
        self.limits.core.people.words = profile::default_people_words(self.limits.core.tasks.message_bytes);
    }

    fn finish_members(&mut self, path: &Path) {
        self.derive_carriers();
        if !self.problems.is_empty() {
            return;
        }
        if let Some((member, what)) = crate::domain::capacity(&self.limits.core) {
            self.problems.push(path.member(member), what);
            return;
        }
        let mut fits = Fits { hub: None, core: None };
        for name in &self.names {
            if !valid(&self.limits, name, &mut fits) {
                self.problems.push(path.member(name), What::Override);
            }
        }
        if self.streams && self.problems.is_empty() {
            check_carriers(&self.limits, path, &mut self.problems);
        }
    }

    fn finish(&mut self, path: &Path, names_path: &Path) {
        let limits = &mut self.limits;
        limits.core.documents.segments = profile::name_segments(&limits.core.tasks, &limits.core.authority);
        limits.core.documents.grants = profile::authority_grants(&limits.core.tasks, &limits.core.authority);
        limits.core.documents.executors = profile::authority_executors(&limits.core.tasks, &limits.core.authority);
        limits.core.documents.implications = limits.core.authority.implications;
        let mut public = Problems::empty();
        crate::clients::check_public(limits, &mut public);
        for problem in &public.problems {
            let problem = codec_problem(&self.names, path, names_path, problem.clone());
            self.problems.push(problem.path, problem.what);
        }
        crate::clients::check_settings(limits, &mut self.problems);
        if let Err(what) = crate::domain::check_message(&limits.core) {
            self.problems.push(path.clone(), what);
        }
        if self.problems.is_empty()
            && let Err(problem) = crate::check_effective_limits(&limits.core)
        {
            let problem = codec_problem(&self.names, path, names_path, problem);
            self.problems.push(problem.path, problem.what);
        }
    }

    fn parsed(self) -> (Parsed, Overridden) {
        (Parsed { limits: self.limits, problems: self.problems }, self.overridden)
    }
}

pub(crate) fn read_over(document: &Document, at: u32, path: &Path, base: &Limits) -> (Parsed, Overridden) {
    let mut resolution = Resolution::new(base, document.len());
    let mut object = match read::Object::new(document, at) {
        Ok(object) => object,
        Err(what) => {
            resolution.problems.push(path.clone(), what);
            return resolution.parsed();
        }
    };
    if let Some(at) = object.member(document, b"profile") {
        match read::text(document, at, 8) {
            Ok(name) => match name.as_ref() {
                b"standard" => {}
                _ => resolution.problems.push(path.member(b"profile"), What::Override),
            },
            Err(what) => resolution.problems.push(path.member(b"profile"), what),
        }
    }
    let overrides_at = object.member(document, b"overrides");
    if let Some(at) = overrides_at {
        let path = path.member(b"overrides");
        if let Err(what) = members(document, at, &path, &mut resolution) {
            resolution.problems.push(path, what);
        }
    } else {
        resolution.derive_carriers();
    }
    object.finish(document, path, &mut resolution.problems);
    resolution.finish(path, &path.member(b"overrides"));
    resolution.parsed()
}

// Translate an effective-limit path back to a supplied name, including a caller's prefix.
fn codec_problem(names: &List<Box<[u8]>>, path: &Path, names_path: &Path, problem: Problem) -> Problem {
    for name in names {
        if crate::domain::codec_path(name) == problem.path {
            return Problem { path: names_path.member(name), what: problem.what };
        }
    }
    let mut complete = path.clone();
    for (index, segment) in problem.path.segments.iter().enumerate() {
        if index > 0 {
            complete = complete.child(match segment {
                Segment::Member(name) => Segment::Member(bytes::copy_of(name)),
                Segment::Index(index) => Segment::Index(*index),
            });
        }
    }
    Problem { path: complete, what: problem.what }
}

fn members(document: &Document, at: u32, path: &Path, resolution: &mut Resolution) -> Result<(), What> {
    let mut object = read::Object::new(document, at)?;
    let end = read::after(document, at)?.checked_sub(1).ok_or(What::Kind)?;
    let mut next = at.checked_add(1).ok_or(What::Bound)?;
    for _ in at..end {
        if next == end {
            break;
        }
        let key = document.token(next).ok_or(What::Kind)?;
        if key.kind != Kind::Key {
            return Err(What::Kind);
        }
        let name = document.text(key).ok_or(What::Kind)?;
        resolution.name(name);
        let value_at = next.checked_add(1).ok_or(What::Bound)?;
        if object.member(document, name) == Some(value_at) {
            let value = read::integer(document, value_at, u64::MAX).or(Err(What::Override));
            resolution.apply(name, value, path);
        }
        next = read::after(document, value_at)?;
    }
    object.finish(document, path, &mut resolution.problems);
    resolution.finish_members(path);
    Ok(())
}

impl Overridden {
    // Unoverridden carriers take the least room the stream relation requires.
    fn derive_carriers(&self, limits: &mut Limits) {
        let Some(minimum) = limits.clients.streams.max(limits.clients_http.streams).checked_add(4) else {
            return; // check_carriers refuses the unrepresentable stream bound.
        };
        if !self.calls {
            limits.clients_http.calls = minimum;
        }
        if !self.exchanges {
            limits.clients.exchanges = minimum.max(limits.clients_http.calls);
        }
    }
}

// Stream overrides keep four ordinary exchanges beside the largest stream bound
fn check_carriers(limits: &Limits, path: &Path, problems: &mut Problems) {
    let streams = limits.clients.streams.max(limits.clients_http.streams);
    let minimum = streams.checked_add(4);
    for (name, count, calls) in [
        (b"clients.exchanges".as_slice(), limits.clients.exchanges, limits.clients_http.calls),
        (b"clients_http.calls".as_slice(), limits.clients_http.calls, 0),
    ] {
        if match minimum {
            Some(minimum) => count < minimum.max(calls),
            None => true,
        } {
            problems.push(path.member(name), What::Override);
        }
    }
}

/// Each family's worst case over the overridden limits, computed once when first asked.
struct Fits {
    hub: Option<bool>,
    core: Option<bool>,
}

fn valid(limits: &Limits, name: &[u8], fits: &mut Fits) -> bool {
    if name == b"store.checkpoints.keep" {
        return (1..=64).contains(&limits.store.checkpoints.keep);
    }
    if (name == b"accounts.sign_ins" || name == b"accounts.sign_in_deadline_ms") && !driver_fits(&limits.driver) {
        return false;
    }
    if name.starts_with(b"retention.") {
        let r = limits.core.retention;
        return match name {
            b"retention.turns_ms" => r.turns > Duration::ZERO && r.turns <= r.records,
            b"retention.records_ms" => r.records > Duration::ZERO && r.turns <= r.records && r.records <= r.summaries,
            b"retention.summaries_ms" => r.summaries > Duration::ZERO && r.records <= r.summaries,
            _ => false,
        };
    }
    let Some(dot) = bytes::find(name, b".") else {
        return false;
    };
    match name.get(..dot) {
        Some(b"io") => skein_io::valid(&limits.io),
        Some(b"hub" | b"output") => {
            if fits.hub.is_none() {
                fits.hub = Some(jig_domain_host::valid_hub(&limits.hub));
            }
            fits.hub.expect("hub fit checked")
        }
        Some(b"link" | b"clients_http" | b"waits") => true,
        Some(b"clients") => jig_protocol_engine_clients::valid(&limits.clients),
        Some(
            b"core" | b"tasks" | b"people" | b"fleet" | b"authority" | b"brief" | b"accounts" | b"notes" | b"views"
            | b"documents",
        ) => {
            if fits.core.is_none() {
                fits.core = Some(jig_domain_core_vocabulary::valid(&limits.core));
            }
            fits.core.expect("core fit checked")
        }
        Some(_) | None => false,
    }
}

/// The accounts' driver listens for each sign-in at once, at least one, on two sockets each beside
/// its exchanges', and a sign-in waits within a deadline above zero (skein's oauth/accounts.md, 7).
/// Its outgoing URL fits ADDRESS, its redirect bound holds `redirect_room`, and its server head
/// holds `listener_head` for that redirect bound (jig/docs/design/protocol/limits.md).
pub(crate) fn driver_fits(driver: &skein_oauth_accounts::Limits) -> bool {
    let Some(listening) = driver.listeners.checked_mul(2) else {
        return false;
    };
    let Some(sockets) = listening.checked_add(driver.exchanges) else {
        return false;
    };
    driver.client.url_bytes <= jig_domain_core_vocabulary::accounts::ADDRESS
        && match skein_oauth_accounts::redirect_room(driver) {
            Some(room) => room <= driver.redirect_bytes,
            None => false,
        }
        && match skein_oauth_accounts::listener_head(driver.redirect_bytes) {
            Some(head) => head <= driver.server.head,
            None => false,
        }
        && driver.listeners > 0
        && sockets <= driver.io.sockets
        && driver.client.sign_in_time > Duration::ZERO
        && skein_oauth_accounts::valid(driver)
}
