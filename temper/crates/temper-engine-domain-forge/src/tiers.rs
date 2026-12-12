//! Tiers follow their configured branches (temper/docs/design/domain/after-landing-runs.md, 1, 2 and 3, and temper/docs/design/domain/after-landing-storage.md, 1).
//! Landing targets use the adoption (temper/docs/design/domain/forge/adoption.md, 12).
use crate::purpose::EffectPurpose;
use crate::{
    Domain, Follows, Limits, Name, Request, Stored, Tier, TierBranch, TierExecution, TierHeld, TierLanding, TierRow,
    Topic, What,
};
use alloc::boxed::Box;
use skein_forge::api::{self, Commit, Repository, Write};
use skein_lib::{Env, List, Map, Queue, Set, Time, Token, Wall};
use temper_engine_domain_forge_landing as landing;
use temper_engine_domain_forge_tiers as p;
pub use temper_engine_domain_forge_vocabulary::tiers::*;
mod attempts;
pub(crate) mod configuration;
pub(crate) mod filing;
mod goals;
pub(crate) mod hold;
pub(crate) mod parts;
mod post;
mod proofs;
mod report;
pub use report::tier_report_words;
pub(crate) mod red;
#[path = "waits/tier.rs"]
pub(crate) mod wait;
pub(crate) mod words;
use parts::{
    candidate, dispatch_operation, part_branch, part_inputs, part_number, probe_branch, report_read, reported,
};

#[derive(Hash, Debug)]
pub(crate) struct State {
    pub(crate) dirty: bool,
    pub(crate) restored: Set<(Repository, Box<[u8]>)>,
    pub(crate) due: Map<u64, Wall>,
    pub(crate) tip_keys: Map<(Repository, Box<[u8]>), p::Judged>,
    run_settings: Map<(Repository, Box<[u8]>), configuration::RunSettings>,
    walks: Map<(Repository, Box<[u8]>), Walk>,
    pub(crate) reads: Map<Token, Read>,
    pub(crate) follows: Map<(Repository, Box<[u8]>), crate::runs::Follow>,
    reds: Map<(Repository, Box<[u8]>), red::Fetch>,
    proofs: Map<(Repository, Box<[u8]>), proofs::Search>,
    wait: wait::State,
}
impl State {
    pub(crate) fn new(l: &Limits) -> Self {
        let count = l.repositories.checked_mul(l.tiers.tiers).expect("checked tier count");
        Self {
            dirty: false,
            restored: Set::with_capacity(count),
            due: Map::with_capacity(count),
            tip_keys: Map::with_capacity(count),
            run_settings: Map::with_capacity(count),
            walks: Map::with_capacity(count),
            reads: Map::with_capacity(count.checked_mul(2).expect("tier reads")),
            follows: Map::with_capacity(count),
            reds: Map::with_capacity(count),
            proofs: Map::with_capacity(count),
            wait: wait::State::new(),
        }
    }
}
#[derive(Hash, Debug)]
pub(crate) struct Read {
    pub(crate) tier: (Repository, Box<[u8]>),
    pub(crate) baseline: bool,
    pub(crate) job_state: bool,
}
#[derive(Hash, Debug)]
struct Walk {
    owner: Token,
    commit: Commit,
    object: Commit,
    page: u32,
    trees: List<landing::Tree>,
    entries: List<landing::Entry>,
    next: Option<Time>,
}

pub(crate) fn configured_all(d: &Domain, repository: Repository) -> &[Tier] {
    let Some(adopted) = d.repositories.get(&repository) else { return &[] };
    match d.repository_gates(adopted.project, repository) {
        Some(checks) => &checks.tiers,
        None => &[],
    }
}
pub(crate) fn setting<'a>(d: &'a Domain, repository: Repository, name: &[u8]) -> Option<(u16, &'a Tier)> {
    for (index, tier) in configured_all(d, repository).iter().enumerate() {
        if tier.name.as_ref() == name {
            return Some((u16::try_from(index).expect("tier index"), tier));
        }
    }
    None
}
fn configured(d: &Domain, row: &TierRow) -> Option<Tier> {
    let (_, tier) = setting(d, row.repository, &row.tier)?;
    if let Some(kept) = configuration::for_run(d, row) {
        return Some(kept.tier.clone());
    }
    Some(tier.clone())
}
pub(crate) fn followed(d: &Domain, repository: Repository, tier: &Tier) -> Option<Box<[u8]>> {
    match &tier.follows {
        Follows::Branch(branch) => Some(branch.clone()),
        Follows::Landing => Some(d.repositories.get(&repository)?.landing.clone()),
        Follows::Goals => None,
    }
}
fn path_parts(bytes: &[u8]) -> Box<[Box<[u8]>]> {
    let mut parts =
        List::with_capacity(u32::try_from(bytes.len()).expect("bounded branch").checked_add(1).expect("branch parts"));
    let mut from = 0;
    for at in 0..=bytes.len() {
        if at == bytes.len() || bytes.get(at) == Some(&b'/') {
            parts.push(Box::from(bytes.get(from..at).expect("branch part"))).expect("one part per byte");
            from = at.checked_add(1).expect("branch cursor");
        }
    }
    parts.into_boxed()
}
pub(crate) fn name(repository: Repository, branch: &[u8]) -> Name {
    Name { forge: repository.forge, repository: repository.repository, what: What::Branch(path_parts(branch)) }
}
pub(crate) fn watched(d: &Domain) -> List<Name> {
    let capacity = d.tiers.capacity().checked_add(d.holds.capacity()).expect("tier and goal watches");
    let mut names = List::with_capacity(
        capacity
            .checked_add(d.subscriptions.capacity())
            .expect("subscription watches")
            .checked_add(d.follow_rows.capacity())
            .expect("follow watches"),
    );
    for (repository, _) in &d.repositories {
        if d.forge_ended(repository.forge) {
            continue;
        }
        for tier in configured_all(d, *repository) {
            if tier.follows == Follows::Goals {
                goals::watches(d, *repository, &mut names);
            } else if let Some(branch) = followed(d, *repository, tier) {
                let name = name(*repository, &branch);
                if !names.as_slice().contains(&name) {
                    names.push(name).expect("one watch per tier");
                }
            }
        }
    }
    for (_, subscription) in &d.subscriptions {
        match &subscription.topic {
            Topic::Landings { repository, branch } if !d.forge_ended(repository.forge) => {
                let name = name(*repository, branch);
                if !names.as_slice().contains(&name) {
                    names.push(name).expect("one watch per subscription");
                }
            }
            Topic::Landings { .. }
            | Topic::Ci { .. }
            | Topic::Pull { .. }
            | Topic::Participation { .. }
            | Topic::Findings { .. }
            | Topic::Copy { .. }
            | Topic::Documents { .. } => {}
        }
    }
    crate::follows::watches(d, &mut names);
    names
}
pub(crate) fn add_watches(
    d: &Domain,
    env: &Env<Limits>,
    watches: &mut Map<skein_forge_client::Resource, skein_forge_client::Watch>,
) -> bool {
    for name in &watched(d) {
        let Some(resource) = crate::domain::to_client(name, &env.limits) else { return false };
        if !watches.contains_key(&resource)
            && watches.insert(resource.clone(), skein_forge_client::Watch { resource, participating: false }).is_err()
        {
            return false;
        }
    }
    true
}
pub(crate) fn watch(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    d.tier_ops.dirty = false;
    proofs::gone(d, env, out);
    let mut watches = Map::with_capacity(env.limits.client.resources);
    for (_, names) in &d.names {
        for name in names {
            if !d.forge_ended(name.forge)
                && let Some(resource) = crate::domain::to_client(name, &env.limits)
            {
                let participating = crate::domain::participating(d, &resource);
                watches
                    .insert(resource.clone(), skein_forge_client::Watch { resource, participating })
                    .expect("admitted watch set");
            }
        }
    }
    assert!(add_watches(d, env, &mut watches), "configured tier watches fit client resources");
    let mut list = List::with_capacity(watches.len());
    for (_, watch) in &watches {
        list.push(watch.clone()).expect("counted watches");
    }
    crate::domain::child(
        d,
        env,
        skein_forge_client::Event::Keep { owner: Token::new(1_u64 << 60), watches: list.into_boxed() },
        out,
    );
}

/// The tier definition includes what it follows; span and results do not change its key.
pub(crate) fn definition(tier: &Tier) -> Box<[u8]> {
    let mut length = tier
        .workflow
        .len()
        .checked_add(tier.artifact.len())
        .expect("tier definition")
        .checked_add(8)
        .expect("definition headers");
    for path in &tier.ignored {
        length = length.checked_add(2).expect("path header").checked_add(path.len()).expect("ignored path");
    }
    match &tier.follows {
        Follows::Branch(branch) => {
            length =
                length.checked_add(2).expect("branch header").checked_add(branch.len()).expect("branch definition");
        }
        Follows::Landing | Follows::Goals => {}
    }
    let mut out = skein_lib::Writer::new(length);
    word(&mut out, tier.workflow.len());
    out.put(&tier.workflow).expect("workflow");
    word(&mut out, tier.ignored.len());
    for path in &tier.ignored {
        word(&mut out, path.len());
        out.put(path).expect("ignored path");
    }
    word(&mut out, tier.artifact.len());
    out.put(&tier.artifact).expect("artifact");
    out.put(&[match tier.format {
        p::Format::Junit => 0,
        p::Format::Lines => 1,
    }])
    .expect("format");
    match &tier.follows {
        Follows::Landing => out.put(&[0]).expect("landing marker"),
        Follows::Branch(branch) => {
            out.put(&[1]).expect("branch marker");
            word(&mut out, branch.len());
            out.put(branch).expect("branch");
        }
        Follows::Goals => out.put(&[2]).expect("goals marker"),
    }
    out.finish()
}
fn word(out: &mut skein_lib::Writer, value: usize) {
    out.put(&u16::try_from(value).expect("bounded definition").to_be_bytes()).expect("word");
}

fn empty(repository: Repository, tier: Box<[u8]>) -> TierRow {
    TierRow {
        whole_run: None,
        whole: None,
        job_reading: None,
        job_observations: Box::new([]),
        many: None,
        hold: None,
        waiting: Box::new([]),
        unkept: 0,
        observations: Box::new([]),
        repository,
        tier,
        record: p::Record {
            sequence: 0,
            last_run: None,
            judged: None,
            failing: p::Failures::Tests(Box::new([])),
            flakes: Box::new([]),
            run: None,
        },
        task: None,
        requested: false,
        cancelled: false,
        purpose: None,
        pending: Box::new([]),
        baseline: None,
        branch: TierBranch::Absent,
        probe: None,
        flight: None,
        held: None,
        result: None,
        posting: None,
        received: false,
        goals: Box::new([]),
        goal: None,
        started: None,
    }
}
fn save(row: &TierRow, out: &mut Queue<Request>) {
    out.push(Request::Save { read_afresh: None, release: None, record: Stored::Tier(row.clone()) });
}
fn settings(d: &Domain, row: &TierRow) -> p::Settings {
    if let Some(kept) = configuration::for_run(d, row) {
        return kept.policy;
    }
    current_settings(d, row)
}
fn current_settings(d: &Domain, row: &TierRow) -> p::Settings {
    let project = d.repositories.get(&row.repository).expect("adopted tier").project;
    let mut settings = d.after_landing(project).expect("configured tier settings").verdict;
    if let Some((tier, _)) = setting(d, row.repository, &row.tier)
        && let Some(retries) = d.tier_retries(project, row.repository, tier)
    {
        settings.retries = u32::from(retries);
    }
    settings
}
fn receipt_key(d: &Domain, row: &TierRow, key: Commit) -> crate::ReceiptKey {
    crate::ReceiptKey {
        project: d.repositories.get(&row.repository).expect("adopted tier").project,
        repository: row.repository,
        check: crate::Check::Tier(row.tier.clone()),
        key,
    }
}
fn cached(receipt: &crate::Receipt) -> p::Receipt {
    if receipt.passed {
        p::Receipt::Passed
    } else {
        p::Receipt::Failed(receipt.failures.clone().unwrap_or(p::Failures::Many))
    }
}

pub(crate) fn start_due(d: &mut Domain, env: &Env<Limits>, repository: Repository, out: &mut Queue<Request>) {
    let mut names = List::with_capacity(env.limits.tiers.tiers);
    for tier in configured_all(d, repository) {
        names.push(tier.clone()).expect("configured tiers");
    }
    for tier in names.into_boxed() {
        if tier.follows == Follows::Goals {
            goals::start_due(d, env, repository, &tier, out);
            continue;
        }
        let Some(branch) = followed(d, repository, &tier) else { continue };
        let key = (repository, tier.name.clone());
        let mut row = match d.tiers.remove(&key) {
            Some(row) => row,
            None => empty(repository, tier.name),
        };
        if row.hold.is_none() && row.record.judged.is_none() && row.record.run.is_none() && row.baseline.is_none() {
            save(&row, out);
            d.tiers.insert(key.clone(), row).expect("bounded tiers");
            if !d.stopping && !reading(d, &key) && !d.tier_ops.walks.contains_key(&key) {
                d.sequence = d.sequence.checked_add(1).expect("tier baseline read sequence");
                let owner = Token::new(d.sequence | (1_u64 << 59));
                d.tier_ops
                    .reads
                    .insert(owner, Read { tier: key.clone(), baseline: true, job_state: false })
                    .expect("one read per tier");
                crate::domain::child(
                    d,
                    env,
                    skein_forge_client::Event::Read { owner, repository, read: api::Read::Branch { branch } },
                    out,
                );
            }
            continue;
        }
        if !crate::domain::branch_read(d, &name(repository, &branch)) {
            d.tiers.insert(key, row).expect("waiting tier");
            continue;
        }
        let mut ready = true;
        for landing in &row.pending {
            if landing.key.is_none() {
                ready = false;
            }
        }
        let target = match row.baseline {
            Some(baseline) => Some(baseline),
            None if ready => row.pending.last().copied(),
            None => None,
        };
        if row.hold.is_none()
            && let Some(target) = target
            && let Some(tip_key) = target.key
            && p::due(&row.record, target.commit)
            && goals::span_passed(row.started, tier.span, env.now)
        {
            let mut range = List::with_capacity(u32::try_from(row.pending.len()).expect("range bound"));
            if row.baseline.take().is_none() {
                for landing in &row.pending {
                    range
                        .push(p::Landing { commit: landing.commit, key: landing.key.expect("keyed range") })
                        .expect("range");
                }
                row.pending = Box::new([]);
            }
            let range = range.into_boxed();
            let next = p::start(&row.record, target.commit, tip_key, range, None, &settings(d, &row));
            let p::Next::Dispatch(run) = next else { unreachable!("a run without a receipt dispatches") };
            row.many = None;
            row.whole_run = None;
            row.whole = None;
            row.result = d.landing.receipts.get(&receipt_key(d, &row, tip_key)).cloned();
            row.received = row.result.is_some();
            row.record.run = Some(p::Run { checks: d.checks_revision(repository), ..run });
            row.started = Some(env.now);
            row.requested = false;
            row.cancelled = false;
            row.purpose = None;
            row.task = None;
            row.branch = TierBranch::Absent;
            row.probe = None;
            row.flight = None;
            row.held = None;
        }
        if !row.requested
            && let Some(run) = &row.record.run
        {
            row.requested = true;
            save(&row, out);
            out.push(Request::TierRun { repository, tier: row.tier.clone(), number: run.number, tip: run.tip });
        } else {
            save(&row, out);
        }
        d.tiers.insert(key.clone(), row).expect("bounded tiers");
        walk(d, env, &key, out);
    }
}
fn walk(d: &mut Domain, env: &Env<Limits>, key: &(Repository, Box<[u8]>), out: &mut Queue<Request>) {
    if d.tier_ops.walks.contains_key(key) || d.stopping {
        return;
    }
    let row = d.tiers.get(key).expect("tier to key");
    let mut commit = None;
    if let Some(baseline) = row.baseline
        && baseline.key.is_none()
    {
        commit = Some(baseline.commit);
    }
    if commit.is_none() {
        for landing in &row.pending {
            if landing.key.is_none() {
                commit = Some(landing.commit);
                break;
            }
        }
    }
    if let Some(commit) = commit {
        d.sequence = d.sequence.checked_add(1).expect("tier tree read sequence");
        let walk = Walk {
            owner: Token::new(d.sequence | (1_u64 << 59)),
            commit,
            object: commit,
            page: 1,
            trees: List::with_capacity(env.limits.trees_in_flight),
            entries: List::with_capacity(env.limits.key_entries),
            next: None,
        };
        ask_tree(d, env, key.clone(), walk, out);
    }
}

fn ask_tree(d: &mut Domain, env: &Env<Limits>, key: (Repository, Box<[u8]>), walk: Walk, out: &mut Queue<Request>) {
    let read = api::Read::Tree { object: walk.object, page: walk.page };
    let owner = walk.owner;
    let repository = key.0;
    d.tier_ops
        .reads
        .insert(owner, Read { tier: key.clone(), baseline: false, job_state: false })
        .expect("walk and follower per tier");
    d.tier_ops.walks.insert(key, walk).expect("one walk per tier");
    crate::domain::child(d, env, skein_forge_client::Event::Read { owner, repository, read }, out);
}
fn tree_answer(
    d: &mut Domain,
    env: &Env<Limits>,
    key: (Repository, Box<[u8]>),
    answer: Result<api::Answer, api::Error>,
    out: &mut Queue<Request>,
) {
    if !d.repositories.contains_key(&key.0) {
        return;
    }
    let mut walk = d.tier_ops.walks.remove(&key).expect("tree walk");
    if d.stopping {
        return;
    }
    let Some((_, tier)) = setting(d, key.0, &key.1) else { return };
    if answer == Err(api::Error::Busy) {
        walk.next = Some(d.poll_at(env, key.0));
        d.tier_ops.walks.insert(key, walk).expect("replaces walk");
        return;
    }
    let mut keyed = landing::Keyed::TooLarge { bound: None, needed: 0 };
    if let Ok(api::Answer::Tree { entries, more }) = answer {
        let mut fits = true;
        for entry in entries {
            if walk
                .entries
                .push(landing::Entry {
                    name: entry.name,
                    mode: entry.mode,
                    object: entry.object,
                    kind: match entry.kind {
                        api::TreeEntryKind::Blob => landing::EntryKind::Blob,
                        api::TreeEntryKind::Tree => landing::EntryKind::Tree,
                        api::TreeEntryKind::Commit => landing::EntryKind::Commit,
                    },
                })
                .is_err()
            {
                fits = false;
                break;
            }
        }
        if fits && more {
            if let Some(page) = walk.page.checked_add(1) {
                walk.page = page;
                ask_tree(d, env, key, walk, out);
                return;
            }
            fits = false;
        }
        if fits {
            let entries = core::mem::replace(&mut walk.entries, List::with_capacity(env.limits.key_entries));
            if walk.trees.push(landing::Tree { object: walk.object, entries: entries.into_boxed() }).is_ok() {
                keyed = landing::key(
                    landing::Repository { forge: key.0.forge, repository: key.0.repository },
                    &tier.name,
                    &definition(tier),
                    &tier.ignored,
                    walk.commit,
                    walk.trees.as_slice(),
                    None,
                    &landing::KeyLimits { entries: env.limits.key_entries, path_bytes: env.limits.key_path_bytes },
                );
            }
        }
    }
    let resolved = match keyed {
        landing::Keyed::Need(object) if walk.trees.len() < env.limits.trees_in_flight => {
            walk.object = object;
            walk.page = 1;
            ask_tree(d, env, key, walk, out);
            return;
        }
        landing::Keyed::Key(key) => key,
        landing::Keyed::Need(_) | landing::Keyed::TooLarge { .. } => walk.commit,
    };
    let Some(row) = d.tiers.get_mut(&key) else { return };
    if let Some(baseline) = &mut row.baseline
        && baseline.commit == walk.commit
    {
        baseline.key = Some(resolved);
    }
    for landing in &mut row.pending {
        if landing.commit == walk.commit {
            landing.key = Some(resolved);
        }
    }
    save(row, out);
    remember_tip(d, &key);
    start_due(d, env, key.0, out);
}

pub(crate) fn observed(
    d: &mut Domain,
    env: &Env<Limits>,
    repository: Repository,
    branch: &[u8],
    before: Option<Commit>,
    after: Commit,
    out: &mut Queue<Request>,
) {
    let name = name(repository, branch);
    let first = !crate::domain::branch_observed(d, &name);
    crate::follows::observed(d, repository, branch, after, out);
    if !crate::domain::fresh_reads_in(d) && watched(d).as_slice().contains(&name) {
        d.fresh_branches.insert(name).expect("followed branches fit watches");
    }
    goals::observed(d, repository, branch, before, after, out);
    let mut names = List::with_capacity(env.limits.tiers.tiers);
    for tier in configured_all(d, repository) {
        if followed(d, repository, tier).as_deref() == Some(branch) {
            names.push(tier.name.clone()).expect("configured tiers");
        }
    }
    for tier in names.into_boxed() {
        let key = (repository, tier.clone());
        let restored = d.tier_ops.restored.remove(&key);
        let mut row = match d.tiers.remove(&key) {
            Some(row) => row,
            None => empty(repository, tier),
        };
        if first
            && restored
            && row.record.run.is_none()
            && let Some(baseline) = &mut row.baseline
            && baseline.commit != after
        {
            *baseline = TierLanding { commit: after, key: None };
        }
        if (row.record.judged.is_some() || row.record.run.is_some() || row.baseline.is_some())
            && before.is_some()
            && before != Some(after)
        {
            append(d, env, &mut row, after);
        }
        save(&row, out);
        d.tiers.insert(key.clone(), row).expect("bounded tiers");
        remember_tip(d, &key);
    }
    start_due(d, env, repository, out);
}
fn own(d: &Domain, repository: Repository, commit: Commit) -> bool {
    if d.verifications.contains_key(&(repository, commit)) {
        return true;
    }
    if let Some(task) = d.landed.get(&commit)
        && let Some(change) = d.changes.get(task)
    {
        return change.repository == repository;
    }
    false
}
fn append(d: &Domain, env: &Env<Limits>, row: &mut TierRow, commit: Commit) {
    if match row.pending.last() {
        Some(landing) => Some(landing.commit),
        None => None,
    } == Some(commit)
        || match &row.record.run {
            Some(run) => Some(run.tip),
            None => None,
        } == Some(commit)
        || match row.record.judged {
            Some(judged) => Some(judged.tip),
            None => None,
        } == Some(commit)
        || match row.baseline {
            Some(baseline) => Some(baseline.commit),
            None => None,
        } == Some(commit)
    {
        return;
    }
    let bound = env.limits.changes.checked_mul(2).expect("twice changes").checked_add(1).expect("range bound");
    push_pending(d, row, TierLanding { commit, key: None }, bound);
}
fn push_pending(d: &Domain, row: &mut TierRow, incoming: TierLanding, bound: u32) {
    let mut pending = List::with_capacity(bound.checked_add(1).expect("incoming landing"));
    for landing in &row.pending {
        pending.push(*landing).expect("existing range");
    }
    pending.push(incoming).expect("incoming landing");
    let mut skip = None;
    if pending.len() > bound {
        for (index, pair) in pending.as_slice().windows(2).enumerate() {
            let [earlier, later] = pair else { unreachable!("adjacent pair") };
            if !own(d, row.repository, earlier.commit) && !own(d, row.repository, later.commit) {
                skip = Some(index);
                break;
            }
        }
        assert!(skip.is_some(), "changes bound leaves adjacent outside landings");
    }
    let mut compacted = List::with_capacity(bound);
    for (index, landing) in pending.into_boxed().into_iter().enumerate() {
        if skip != Some(index) {
            compacted.push(landing).expect("compacted range");
        }
    }
    row.pending = compacted.into_boxed();
}
pub(crate) fn task(
    d: &mut Domain,
    env: &Env<Limits>,
    repository: Repository,
    tier: Box<[u8]>,
    number: u64,
    task: Option<u64>,
    out: &mut Queue<Request>,
) {
    let Some(row) = d.tiers.get_mut(&(repository, tier)) else { return };
    if row.task.is_none()
        && let Some(run) = &row.record.run
        && run.number == number
    {
        row.task = task;
        row.requested = task.is_some();
        save(row, out);
        if let Some(task) = task {
            wait::advanced(d, task, env.wall);
        }
    }
}
/// A live run and its retained probe still read their branch heads.
pub(crate) fn needs_head(row: &TierRow, name: &Name) -> bool {
    if row.repository.forge != name.forge || row.repository.repository != name.repository {
        return false;
    }
    let Some(run) = &row.record.run else { return false };
    if crate::items::branch_matches(name, &branch(&row.tier, run.number)) {
        return true;
    }
    match &row.probe {
        Some(probe) => crate::items::branch_matches(name, &probe_branch(row, probe.landing)),
        None => false,
    }
}
fn branch(tier: &[u8], number: u64) -> Box<[u8]> {
    joined(&[b"temper/tier/", tier, b".", skein_lib::Decimal::of(number).as_bytes()])
}
pub(crate) fn joined(parts: &[&[u8]]) -> Box<[u8]> {
    let mut length = 0_u32;
    for part in parts {
        length = length.checked_add(u32::try_from(part.len()).expect("bounded words")).expect("word length");
    }
    let mut bytes = List::with_capacity(length);
    for part in parts {
        for byte in *part {
            bytes.push(*byte).expect("measured words");
        }
    }
    bytes.into_boxed()
}
fn purpose(d: &Domain, row: &TierRow, operation: u8, part: u16) -> EffectPurpose {
    let (tier, _) = setting(d, row.repository, &row.tier).expect("configured tier");
    let run = row.record.run.as_ref().expect("live run").number;
    EffectPurpose::Tier { repository: row.repository, tier, run, operation, part }
}

fn described_purpose(row: &TierRow, operation: u8, part: u16) -> Option<EffectPurpose> {
    let kept = row.purpose.as_ref()?;
    let EffectPurpose::Tier { tier, .. } = kept else { return None };
    // An issued effect retains its index through reordering or removal.
    let run = row.record.run.as_ref()?.number;
    let expected = EffectPurpose::Tier { repository: row.repository, tier: *tier, run, operation, part };
    if *kept == expected { Some(expected) } else { None }
}
fn following_purpose(d: &Domain, row: &TierRow, run: &p::Run) -> EffectPurpose {
    let (operation, part) = (dispatch_operation(&run.part), part_number(&run.part));
    described_purpose(row, operation, part).unwrap_or(purpose(d, row, operation, part))
}
fn following(d: &Domain, row: &TierRow) -> crate::runs::Follow {
    let run = row.record.run.as_ref().expect("live run");
    let (commit, key, tests) = candidate(run);
    let mut follow = crate::runs::follow(
        row.task.expect("tier task"),
        0,
        following_purpose(d, row, run).identity().expect("tier purpose"),
        row.repository,
        configured(d, row).expect("configured tier").workflow,
        part_branch(row),
        commit,
        part_inputs(commit, key, tests),
    );
    if let Some(flight) = &row.flight {
        follow.restore(flight, d.writers.get(&row.repository.forge).copied().unwrap_or(0));
        if let Some(kept) = d.entries.get(&flight.entry)
            && let Some(attempt) = kept.entry.attempt
        {
            follow.wall = Some(attempt.wall);
        }
    }
    follow
}
pub(crate) fn in_flight(d: &Domain, row: &TierRow) -> Option<crate::runs::Follow> {
    // A waiting, unsent part reserves no workflow. A retry keeps its entry even
    // when its dispatch window is reset for dispatching afresh.
    if row.flight.as_ref()?.entry == 0 || row.result.is_some() {
        return None;
    }
    if let Some(TierHeld::Faults(_) | TierHeld::RunnerWait) = &row.held {
        return None;
    }
    configured(d, row)?;
    row.record.run.as_ref()?;
    row.task?;
    Some(following(d, row))
}
fn remember(row: &mut TierRow, follow: &crate::runs::Follow) {
    let next = match &row.flight {
        Some(flight) => flight.next,
        None => None,
    };
    row.flight = Some(follow.progress(next));
}

fn fault_words(run: &p::Run, workflow: &[u8], fault: landing::Fault) -> Box<[u8]> {
    let words: &[u8] = match fault {
        landing::Fault::SetUp => b"set-up",
        landing::Fault::Completion => b"completion",
        landing::Fault::NoStep => b"no step",
        landing::Fault::Unreported => b"no report uploaded",
        landing::Fault::Cancelled => b"cancelled",
        landing::Fault::OtherCommit => b"other commit",
        landing::Fault::Lost => b"lost",
        landing::Fault::MissingWorkflow => {
            return joined(&[b"workflow ", workflow, b" not found at ", &crate::commit_text(&candidate(run).0)]);
        }
    };
    Box::from(words)
}
fn observed_part(
    d: &mut Domain,
    env: &Env<Limits>,
    row: &mut TierRow,
    follow: &mut crate::runs::Follow,
    out: &mut Queue<Request>,
) {
    let outcome = match follow.outcome {
        Some(landing::Verdict::Passed) => p::Outcome::Passed,
        Some(landing::Verdict::Fault(fault)) => {
            let reason = fault_words(row.record.run.as_ref().expect("followed run"), &follow.workflow, fault);
            words::fault(row, follow, &reason);
            attempts::keep(d, row, follow.run.as_ref(), true, out);
            p::Outcome::Fault
        }
        Some(landing::Verdict::Failed | landing::Verdict::Running) | None => return,
    };
    if row.record.run.as_ref().expect("observed run").part == p::Part::Whole {
        row.many = None;
    }
    advance(d, env, row, follow, outcome, out);
}
fn reported_part(
    d: &mut Domain,
    env: &Env<Limits>,
    row: &mut TierRow,
    follow: &mut crate::runs::Follow,
    answer: Result<api::Answer, api::Error>,
    out: &mut Queue<Request>,
) -> bool {
    if let Err(api::Error::Busy) = &answer {
        return false;
    }
    let reason = match &answer {
        Err(error) => joined(&[b"artifact report: ", &crate::effect_words::error_words(*error)]),
        Ok(_) => Box::from(b"artifact report is empty, malformed or names no failing tests".as_slice()),
    };
    let outcome = reported(d, env, row, answer);
    if outcome == p::Outcome::Fault {
        words::fault(row, follow, &reason);
        attempts::keep(d, row, follow.run.as_ref(), true, out);
    }
    advance(d, env, row, follow, outcome, out);
    true
}
fn advance(
    d: &mut Domain,
    env: &Env<Limits>,
    row: &mut TierRow,
    follow: &mut crate::runs::Follow,
    outcome: p::Outcome,
    out: &mut Queue<Request>,
) {
    words::observe(row, follow);
    let run = row.record.run.as_ref().expect("followed run");
    let observation = observation(env, row, follow, &outcome);
    if run.part == p::Part::Whole
        && let Some(receipt) = &observation
    {
        row.whole_run = Some(receipt.run.id);
        row.whole = Some(TierExecution { run: receipt.run.clone(), commit: receipt.candidate });
        if row.goal.is_none() {
            crate::landing::put_receipt(d, env, receipt_key(d, row, run.key), receipt.clone(), out);
        }
    }
    match p::step(&row.record, run, outcome, &settings(d, row)) {
        p::Next::Dispatch(next) => {
            if next.part == run.part {
                let attempt =
                    u16::try_from(next.faults).expect("configured retry count").checked_add(1).expect("retry attempt");
                row.record.run = Some(next);
                crate::runs::retry(follow, attempt);
                if follow.start.is_none() {
                    follow.since = None;
                }
            } else {
                row.record.run = Some(next);
                row.flight = None;
                row.job_reading = None;
                *follow = following(d, row);
            }
        }
        p::Next::Held(run) => {
            row.record.run = Some(run);
            row.held = Some(TierHeld::Faults(match follow.outcome {
                Some(landing::Verdict::Fault(fault)) => fault,
                Some(landing::Verdict::Failed | landing::Verdict::Passed | landing::Verdict::Running) | None => {
                    landing::Fault::NoStep
                }
            }));
        }
        p::Next::Judged(_) => {
            row.result = observation;
            row.received = false;
        }
    }
    if row.held.is_some() {
        holding(d, row, follow);
    }
    remember(row, follow);
    if row.held.is_some()
        && let Some(flight) = &mut row.flight
    {
        flight.next = None;
    }
    save(row, out);
}
fn decision(task: u64, decision: crate::TierDecision, entry: Option<u64>, out: &mut Queue<Request>) {
    out.push(Request::TierDecision { task, decision, projection: None, entry });
}
fn wait(task: u64, out: &mut Queue<Request>) {
    decision(task, crate::TierDecision::Wait { until: None }, None, out);
}
fn hold_reason(d: &Domain, row: &TierRow) -> Box<[u8]> {
    match row.held.as_ref().expect("held tier") {
        TierHeld::Faults(fault) => {
            let run = row.record.run.as_ref().expect("held run");
            joined(&[
                b"held after ",
                skein_lib::Decimal::of(u64::from(run.faults)).as_bytes(),
                b" runner faults, last: ",
                &fault_words(run, &configured(d, row).expect("configured tier").workflow, *fault),
            ])
        }
        TierHeld::RunnerWait => joined(&[
            b"held after ",
            skein_lib::Decimal::of(
                d.landing.limits.change_policy.runner_wait.as_nanos().checked_div(60_000_000_000).expect("minute"),
            )
            .as_bytes(),
            b" minutes waiting for a runner",
        ]),
        TierHeld::Stalled(words) => words.clone(),
    }
}
fn holding(d: &mut Domain, row: &mut TierRow, follow: &crate::runs::Follow) {
    if row.goal.is_none() {
        row.posting = Some(Box::new(post::pending(d, row, follow)));
    }
    if let Some(run) = &follow.run {
        d.stall_words
            .insert(row.task.expect("held tier task"), crate::stall::Report::run(run))
            .expect("bounded held tasks");
    }
}
fn runner_wait(
    d: &mut Domain,
    env: &Env<Limits>,
    row: &mut TierRow,
    follow: &crate::runs::Follow,
    out: &mut Queue<Request>,
) {
    if row.held.is_none()
        && row.result.is_none()
        && follow.run.is_some()
        && follow.outcome.is_none()
        && let Some(clock) = follow.clock
        && let Some(at) = wait::runner_deadline(d, row.repository.forge, clock, env.limits.change_policy.runner_wait)
        && at <= env.wall
    {
        row.held = Some(TierHeld::RunnerWait);
        holding(d, row, follow);
        remember(row, follow);
        row.flight.as_mut().expect("held flight").next = None;
        save(row, out);
    }
}
fn poll_at(d: &Domain, env: &Env<Limits>, follow: &crate::runs::Follow) -> Time {
    let poll = d.poll_at(env, follow.repository);
    if let Some(clock) = follow.clock
        && let Some(at) = wait::runner_deadline(d, follow.repository.forge, clock, env.limits.change_policy.runner_wait)
    {
        let remaining = at.as_nanos().saturating_sub(env.wall.as_nanos());
        return poll.min(env.now.saturating_add(skein_lib::Duration::from_nanos(remaining)));
    }
    poll
}
fn held(d: &mut Domain, env: &Env<Limits>, row: &TierRow, out: &mut Queue<Request>) {
    let task = row.task.expect("tier task");
    let key = (row.repository, row.tier.clone());
    if let Some(TierHeld::Stalled(words)) = &row.held {
        decision(task, crate::TierDecision::Held { words: held_words(row, words) }, None, out);
        return;
    }
    if reading(d, &key) {
        wait(task, out);
        return;
    }
    if let Some(report) = d.stall_words.get_mut(&task)
        && let Some(read) = report.next()
    {
        d.sequence = d.sequence.checked_add(1).expect("tier job-state read sequence");
        let owner = Token::new(d.sequence | (1_u64 << 59));
        d.tier_ops
            .reads
            .insert(owner, Read { tier: key, baseline: false, job_state: true })
            .expect("one read per tier");
        crate::domain::child(d, env, skein_forge_client::Event::Read { owner, repository: row.repository, read }, out);
        wait(task, out);
        return;
    }
    let base = held_words(row, &hold_reason(d, row));
    let words = d.ci_stall_words(task, &base, jig_domain_core_vocabulary::tasks::HOLD_ACCOUNT_BYTES);
    decision(task, crate::TierDecision::Held { words }, None, out);
}

fn held_words(row: &TierRow, reason: &[u8]) -> Box<[u8]> {
    let run = row.record.run.as_ref().expect("held run");
    joined(&[b"Tier ", &row.tier, b" run ", skein_lib::Decimal::of(run.number).as_bytes(), b" ", reason])
}
fn effect(d: &mut Domain, row: &mut TierRow, entry: u64, write: Write, release: bool, out: &mut Queue<Request>) {
    let operation = match &write {
        Write::CreateBranch { branch: name, .. } => {
            if *name == branch(&row.tier, row.record.run.as_ref().expect("live run").number) { 0 } else { 3 }
        }
        Write::Dispatch { .. } => dispatch_operation(&row.record.run.as_ref().expect("live run").part),
        Write::Rerun { .. } => 2,
        Write::DeleteBranch { .. } => 5,
        Write::Status { .. } => 6,
        Write::Post { .. } => 7,
        Write::CreateIssue { .. }
        | Write::OpenPull { .. }
        | Write::Review { .. }
        | Write::Edit { .. }
        | Write::SetReviewers { .. }
        | Write::Close { .. }
        | Write::Reopen { .. }
        | Write::Merge { .. }
        | Write::Update { .. } => unreachable!("tier run operations"),
    };
    let part = match &write {
        Write::Status { .. } | Write::Post { .. } => {
            u32::from(post::identity(row.posting.as_ref().expect("posting effect")).1)
        }
        Write::DeleteBranch { branch: name }
            if *name == branch(&row.tier, row.record.run.as_ref().expect("live run").number) =>
        {
            0
        }
        Write::DeleteBranch { .. } => {
            row.probe.as_ref().expect("probe deletion").landing.checked_add(2).expect("probe part")
        }
        Write::CreateBranch { .. }
        | Write::Dispatch { .. }
        | Write::Rerun { .. }
        | Write::CreateIssue { .. }
        | Write::OpenPull { .. }
        | Write::Review { .. }
        | Write::Edit { .. }
        | Write::SetReviewers { .. }
        | Write::Close { .. }
        | Write::Reopen { .. }
        | Write::Merge { .. }
        | Write::Update { .. } => u32::from(part_number(&row.record.run.as_ref().expect("live run").part)),
    };
    row.purpose = Some(purpose(d, row, operation, u16::try_from(part).expect("bounded part")));
    let kept = skein_forge_client::Entry {
        number: entry,
        task: row.task.expect("tier task"),
        repository: row.repository,
        effect: skein_forge_client::Effect { write, condition: skein_forge_client::Condition::None },
        start: None,
        attempt: None,
        failures: 0,
        queued: false,
    };
    save(row, out);
    crate::domain::keep_entry(d, kept, if release { Some(entry) } else { None }, out);
    decision(
        row.task.expect("effect task"),
        crate::TierDecision::Wait { until: None },
        if release { None } else { Some(entry) },
        out,
    );
}
fn finish(d: &mut Domain, env: &Env<Limits>, row: &mut TierRow, message_bytes: u32, out: &mut Queue<Request>) {
    if crate::domain::wait_fresh(d, row.task.expect("tier task"), &[row.repository])
        || !crate::domain::entries_looked(d, row.task.expect("tier task"))
    {
        wait(row.task.expect("tier task"), out);
        return;
    }
    let result = row.result.as_ref().expect("terminal receipt");
    let run = row.record.run.as_ref().expect("live range");
    let next = if row.received {
        p::start(&row.record, run.tip, run.key, run.landings.clone(), Some(cached(result)), &settings(d, row))
    } else {
        p::step(
            &row.record,
            run,
            match cached(result) {
                p::Receipt::Passed => p::Outcome::Passed,
                p::Receipt::Failed(failures) => p::Outcome::Failed(failures),
            },
            &settings(d, row),
        )
    };
    let p::Next::Judged(verdict) = next else { unreachable!("saved final observation judges the committed part") };
    if !proofs::ready(d, env, row, &verdict, out) {
        wait(row.task.expect("tier task"), out);
        return;
    }
    let goal = row.goal.is_some();
    let words = if goal { verdict_words(d, row, &verdict, &run.landings) } else { Box::new([]) };
    if goal {
        if !goals::finish(d, env, row, &verdict, out) {
            wait(row.task.expect("tier task"), out);
            return;
        }
        proofs::judged(d, env, row, &verdict, out);
    } else {
        let project = d.repositories.get(&row.repository).expect("adopted tier").project;
        let ends_landed = match d.after_landing(project) {
            Some(after) => after.wait == temper_engine_domain_forge_change::Wait::Landed,
            None => false,
        };
        if ends_landed {
            if !filing::finish(d, env, row, &verdict, out) {
                wait(row.task.expect("tier task"), out);
                return;
            }
        } else {
            let newly_red = red::landings(d, row, &verdict);
            let logs: Box<[crate::JobLog]> = if newly_red.is_empty() {
                Box::new([])
            } else {
                let Some(logs) = red::logs(d, env, row, out) else {
                    wait(row.task.expect("tier task"), out);
                    return;
                };
                logs
            };
            filing::observe(d, env, row, &verdict, out);
            if !newly_red.is_empty() {
                red::landed(d, row, &newly_red, &logs, message_bytes, out);
            }
        }
        let run = row.record.run.as_ref().expect("judged range");
        crate::verification::judged(
            d,
            row.repository,
            &row.tier,
            &verdict,
            &run.landings,
            row.many.as_ref(),
            row.whole.as_ref(),
            out,
        );
    }
    let run = row.record.run.clone();
    if !goal {
        let posting = post::compose(d, row, &verdict);
        row.posting = Some(Box::new(posting));
    }
    row.record = p::judged(
        &row.record,
        &verdict,
        &p::Limits { failing_tests: env.limits.tiers.failing_tests, test_id_bytes: env.limits.tiers.test_id_bytes },
    );
    if goal {
        done(d, row, words, out);
    } else {
        row.record.run = run;
        row.flight = None;
        row.result = None;
        row.received = false;
        save(row, out);
        wait(row.task.expect("posting task"), out);
    }
}
fn done(d: &mut Domain, row: &mut TierRow, words: Box<[u8]>, out: &mut Queue<Request>) {
    let projection = Some(words::projection(d, row, false));
    d.tier_ops.run_settings.remove(&(row.repository, row.tier.clone()));
    row.record.run = None;
    let task = row.task.take().expect("tier task");
    d.offered_tier(task);
    wait::forget(d, task);
    row.flight = None;
    row.result = None;
    row.held = None;
    row.requested = false;
    row.received = false;
    row.purpose = None;
    row.cancelled = false;
    row.observations = Box::new([]);
    row.job_observations = Box::new([]);
    row.job_reading = None;
    save(row, out);
    out.push(Request::TierDecision { task, decision: crate::TierDecision::Done { words }, entry: None, projection });
}
fn reading(d: &Domain, key: &(Repository, Box<[u8]>)) -> bool {
    for (owner, candidate) in &d.tier_ops.reads {
        if &candidate.tier == key
            && match d.tier_ops.walks.get(key) {
                Some(walk) => Some(walk.owner),
                None => None,
            } != Some(*owner)
        {
            return true;
        }
    }
    false
}
fn cleans_probe(row: &TierRow, probe: &crate::TierProbeBranch) -> bool {
    let run = row.record.run.as_ref().expect("probe run");
    row.result.is_some()
        || match &run.part {
            p::Part::Probe { landing, .. } => *landing != probe.landing,
            p::Part::Whole | p::Part::Rerun { .. } => true,
        }
}

fn cleanup_probe(d: &mut Domain, env: &Env<Limits>, row: &mut TierRow, entry: u64, out: &mut Queue<Request>) -> bool {
    let Some(probe) = &row.probe else { return false };
    if !cleans_probe(row, probe) {
        return false;
    }
    if probe.branch == TierBranch::Absent {
        row.probe = None;
        save(row, out);
        return false;
    }
    if probe.branch == TierBranch::Made && room(d, env, row.task.expect("tier task"), entry) {
        let write = Write::DeleteBranch { branch: probe_branch(row, probe.landing) };
        row.probe.as_mut().expect("probe").branch = TierBranch::Pending { entry };
        effect(d, row, entry, write, true, out);
    } else {
        wait(row.task.expect("probe task"), out);
    }
    true
}
fn probe_ready(d: &mut Domain, env: &Env<Limits>, row: &mut TierRow, entry: u64, out: &mut Queue<Request>) -> bool {
    let run = row.record.run.as_ref().expect("probe run");
    let p::Part::Probe { landing, .. } = &run.part else { return true };
    if let Some(probe) = &row.probe
        && probe.branch == TierBranch::Absent
    {
        row.probe = None;
    }
    if row.probe.is_none() && room(d, env, row.task.expect("tier task"), entry) {
        let write = Write::CreateBranch { branch: part_branch(row), commit: candidate(run).0 };
        row.probe = Some(crate::TierProbeBranch { landing: *landing, branch: TierBranch::Pending { entry } });
        effect(d, row, entry, write, false, out);
        return false;
    }
    if let Some(probe) = &row.probe
        && probe.branch == TierBranch::Made
    {
        return true;
    }
    wait(row.task.expect("probe task"), out);
    false
}
fn cached_part(d: &Domain, row: &mut TierRow) {
    if !row.received {
        return;
    }
    let run = row.record.run.as_ref().expect("cached run");
    let checks = run.checks;
    let receipt = row.result.as_ref().expect("cached receipt");
    row.whole = Some(TierExecution { run: receipt.run.clone(), commit: receipt.candidate });
    if receipt.candidate == run.tip {
        row.whole_run = Some(receipt.run.id);
    }
    let next = p::start(&row.record, run.tip, run.key, run.landings.clone(), Some(cached(receipt)), &settings(d, row));
    match next {
        p::Next::Dispatch(run) => {
            row.record.run = Some(p::Run { checks, ..run });
            row.result = None;
            row.received = false;
            row.flight = None;
        }
        p::Next::Judged(_) => {}
        p::Next::Held(_) => unreachable!("a receipt has no runner fault"),
    }
}
pub(crate) fn step(
    d: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    entry: u64,
    heard: crate::TierHeard,
    out: &mut Queue<Request>,
) {
    let waiter = crate::room::Waiter::Tier(task);
    crate::room::stepping(d, task);
    if heard.released {
        crate::room::release_place(d, waiter, env.wall);
        if d.tier_task(task).is_some() {
            wait::advanced(d, task, env.wall);
        }
    }
    let before = match d.tier_task(task) {
        Some(row) => Some(wait::stage(d, row)),
        None => None,
    };
    step_run(d, env, task, entry, heard, out);
    if crate::room::asked(d, waiter) {
        // No write used this ask; the next waiter can take the room.
        crate::room::leave_tier(d, task);
    }
    if let Some(row) = d.tier_task(task) {
        if before == Some(wait::stage(d, row)) {
            crate::waits::changed(d, task);
        } else {
            wait::advanced(d, task, env.wall);
        }
    }
}

#[expect(clippy::too_many_lines, reason = "one committed tier step chooses its branch, flight or judgement")]
fn step_run(
    d: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    entry: u64,
    heard: crate::TierHeard,
    out: &mut Queue<Request>,
) {
    let Some(key) = task_key(d, task) else {
        decision(
            task,
            crate::TierDecision::Held { words: Box::from(b"Tier run is unavailable".as_slice()) },
            None,
            out,
        );
        return;
    };
    if setting(d, key.0, &key.1).is_none() {
        end_unconfigured(d, env, key, task, out);
        return;
    }
    let row = d.tiers.get(&key).expect("found tier");
    if !heard.released
        && let Some(words) = wait::expired(d, env, row, task)
    {
        let mut row = d.tiers.remove(&key).expect("found tier");
        retire_run_read(d, &key);
        row.held = Some(TierHeld::Stalled(words));
        if let Some(flight) = &mut row.flight {
            flight.next = None;
        }
        save(&row, out);
        held(d, env, &row, out);
        d.tiers.insert(key, row).expect("replaces tier");
        crate::room::pass(d, task);
        return;
    }
    if heard.released {
        release_hold(d, &key, task, out);
    }
    if crate::domain::wait_fresh(d, task, &[key.0]) || !crate::domain::entries_looked(d, task) {
        wait(task, out);
        return;
    }
    let mut row = d.tiers.remove(&key).expect("found tier");
    cached_part(d, &mut row);
    if let Some(TierHeld::Stalled(_)) = &row.held {
        held(d, env, &row, out);
        d.tiers.insert(key, row).expect("replaces stalled tier");
        return;
    }
    if row.flight.is_some() && !d.tier_ops.follows.contains_key(&key) && row.result.is_none() && row.held.is_none() {
        d.tier_ops.follows.insert(key.clone(), following(d, &row)).expect("one follower per tier");
    }
    if row.result.is_none()
        && row.held.is_none()
        && let Some(mut follow) = d.tier_ops.follows.remove(&key)
    {
        observed_part(d, env, &mut row, &mut follow, out);
        runner_wait(d, env, &mut row, &follow, out);
        d.tier_ops.follows.insert(key.clone(), follow).expect("bounded follower");
    }
    if post::active(&row) {
        post::step(d, env, &mut row, entry, out);
    } else if row.held.is_some() {
        held(d, env, &row, out);
    } else if cleanup_probe(d, env, &mut row, entry, out) {
        // A completed probe releases its branch before the next part starts.
    } else if row.result.is_some() {
        match row.branch {
            TierBranch::Made => {
                if room(d, env, task, entry) {
                    let write = Write::DeleteBranch {
                        branch: branch(&row.tier, row.record.run.as_ref().expect("live run").number),
                    };
                    row.branch = TierBranch::Pending { entry };
                    effect(d, &mut row, entry, write, true, out);
                } else {
                    wait(task, out);
                }
            }
            TierBranch::Pending { .. } => wait(task, out),
            TierBranch::Absent => {
                d.tier_ops.follows.remove(&key);
                finish(d, env, &mut row, heard.message_bytes, out);
            }
        }
    } else {
        match row.branch {
            TierBranch::Absent if room(d, env, task, entry) => {
                let run = row.record.run.as_ref().expect("live run");
                let write = Write::CreateBranch { branch: branch(&row.tier, run.number), commit: run.tip };
                row.branch = TierBranch::Pending { entry };
                effect(d, &mut row, entry, write, false, out);
            }
            TierBranch::Made => {
                if !probe_ready(d, env, &mut row, entry, out) {
                    d.tiers.insert(key, row).expect("replaces tier");
                    return;
                }
                let mut follow = match d.tier_ops.follows.remove(&key) {
                    Some(follow) => follow,
                    None => following(d, &row),
                };
                let blocked = wait::blocker(d, &follow).is_some();
                wait::blocking(d, task, blocked);
                if blocked {
                    crate::room::leave_tier(d, task);
                    remember(&mut row, &follow);
                    row.flight.as_mut().expect("waiting part").next = Some(d.poll_at(env, row.repository));
                    save(&row, out);
                    wait(task, out);
                } else if !follow.waiting && !follow.writes.is_empty() && room(d, env, task, entry) {
                    let write = follow.write(entry).expect("pending write");
                    let run = row.record.run.as_ref().expect("run");
                    let operation = if let Write::Rerun { .. } = write { 2 } else { dispatch_operation(&run.part) };
                    follow.purpose = purpose(d, &row, operation, part_number(&run.part)).identity().expect("purpose");
                    remember(&mut row, &follow);
                    effect(d, &mut row, entry, write, false, out);
                } else {
                    wait(task, out);
                }
                if !reading(d, &key)
                    && let Some(read) = report_read(d, &row, env).or(follow.read())
                {
                    d.sequence = d.sequence.checked_add(1).expect("tier read sequence");
                    let owner = Token::new(d.sequence | (1_u64 << 59));
                    d.tier_ops
                        .reads
                        .insert(owner, Read { tier: key.clone(), baseline: false, job_state: false })
                        .expect("one read per tier");
                    d.tier_ops.follows.insert(key.clone(), follow).expect("bounded follower");
                    d.tiers.insert(key.clone(), row).expect("replaces tier");
                    crate::domain::child(
                        d,
                        env,
                        skein_forge_client::Event::Read { owner, repository: key.0, read },
                        out,
                    );
                    return;
                }
                d.tier_ops.follows.insert(key.clone(), follow).expect("bounded follower");
            }
            TierBranch::Absent | TierBranch::Pending { .. } => wait(task, out),
        }
    }
    let done = row.task.is_none();
    d.tiers.insert(key.clone(), row).expect("replaces tier");
    if done {
        start_due(d, env, key.0, out);
    }
}
fn release_hold(d: &mut Domain, key: &(Repository, Box<[u8]>), task: u64, out: &mut Queue<Request>) {
    let row = d.tiers.get_mut(key).expect("released tier");
    match row.held.take() {
        Some(TierHeld::Stalled(_)) => save(row, out),
        Some(TierHeld::Faults(_) | TierHeld::RunnerWait) => {
            row.record.run.as_mut().expect("held run").faults = 0;
            row.flight = None;
            row.job_reading = None;
            d.tier_ops.follows.remove(key);
            d.stall_words.remove(&task);
            save(row, out);
        }
        None => {}
    }
}

fn retire_run_read(d: &mut Domain, key: &(Repository, Box<[u8]>)) {
    let walk = walk_owner(d, key);
    let mut owner = None;
    for (token, reading) in &d.tier_ops.reads {
        if &reading.tier == key && !reading.baseline && walk != Some(*token) {
            owner = Some(*token);
            break;
        }
    }
    if let Some(owner) = owner {
        d.tier_ops.reads.remove(&owner);
        crate::domain::outage::forget_read(d, owner);
    }
    d.tier_ops.reds.remove(key);
    d.tier_ops.proofs.remove(key);
}

pub(crate) fn room_eligible(d: &Domain, task: u64) -> bool {
    let Some(row) = d.tier_task(task) else { return false };
    match &row.held {
        None => true,
        Some(TierHeld::Stalled(_)) => false,
        Some(TierHeld::Faults(_) | TierHeld::RunnerWait) => post::active(row),
    }
}

fn room(d: &mut Domain, env: &Env<Limits>, task: u64, entry: u64) -> bool {
    !d.entries.contains_key(&entry) && crate::room::take_tier(d, env, task)
}
fn task_key(d: &Domain, task: u64) -> Option<(Repository, Box<[u8]>)> {
    for (key, row) in &d.tiers {
        if row.task == Some(task) {
            return Some(key.clone());
        }
    }
    None
}
pub(crate) fn answered(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    answer: Result<api::Answer, api::Error>,
    out: &mut Queue<Request>,
) {
    let Some(read) = d.tier_ops.reads.remove(&owner) else { return };
    let key = read.tier;
    if !d.repositories.contains_key(&key.0) {
        return;
    }
    if let Some(walk) = d.tier_ops.walks.get(&key)
        && walk.owner == owner
    {
        tree_answer(d, env, key, answer, out);
        return;
    }
    let Some((_, tier)) = setting(d, key.0, &key.1) else {
        d.tier_ops.reds.remove(&key);
        d.tier_ops.proofs.remove(&key);
        if !d.stopping
            && let Some(row) = d.tiers.get(&key)
            && let Some(task) = row.task
        {
            out.push(Request::WakeProcedure { task });
        }
        return;
    };
    if read.job_state {
        if let Some(row) = d.tiers.get(&key)
            && row.held.is_some()
            && let Some(task) = row.task
            && let Some(report) = d.stall_words.get_mut(&task)
        {
            report.answered(answer);
            out.push(Request::WakeProcedure { task });
        }
        return;
    }
    if read.baseline {
        let branch = followed(d, key.0, tier);
        let Some(row) = d.tiers.get_mut(&key) else { return };
        if !d.stopping
            && row.record.judged.is_none()
            && row.record.run.is_none()
            && row.baseline.is_none()
            && let Ok(api::Answer::Commit(tip)) = answer
        {
            row.baseline = Some(TierLanding { commit: tip, key: None });
            row.pending = Box::new([]);
            save(row, out);
            if !crate::domain::fresh_reads_in(d)
                && let Some(branch) = branch
            {
                d.fresh_branches.insert(name(key.0, &branch)).expect("tier branches fit watches");
            }
            walk(d, env, &key, out);
        }
        return;
    }
    if proofs::pending(d, &key) {
        proofs::answered(d, env, key, answer, out);
        return;
    }
    if d.tier_ops.reds.contains_key(&key) {
        if let Some(row) = d.tiers.get(&key)
            && let Some(task) = row.task
        {
            wait::advanced(d, task, env.wall);
        }
        red::answered(d, env, key, answer, out);
        return;
    }
    answered_run(d, env, key, answer, out);
}

#[expect(clippy::match_like_matches_macro, reason = "step code uses explicit matches")]
fn answered_run(
    d: &mut Domain,
    env: &Env<Limits>,
    key: (Repository, Box<[u8]>),
    answer: Result<api::Answer, api::Error>,
    out: &mut Queue<Request>,
) {
    let Some(mut row) = d.tiers.remove(&key) else { return };
    if d.stopping || row.record.run.is_none() {
        d.tiers.insert(key.clone(), row).expect("replaces tier");
        if !d.stopping {
            start_due(d, env, key.0, out);
        }
        return;
    }
    let mut follow = d.tier_ops.follows.remove(&key).expect("read's follower");
    let writer = d.writers.get(&row.repository.forge).copied().unwrap_or(0);
    let listing = if let Ok(api::Answer::Runs { .. }) = &answer { true } else { false };
    let reporting = match &row.flight {
        Some(flight) => flight.report.is_some(),
        None => false,
    };
    let prior = reading_state(&follow);
    if let Some(task) = row.task
        && let Err(error) = &answer
    {
        wait::read_error(d, task, *error);
    }
    let ended = if reporting {
        reported_part(d, env, &mut row, &mut follow, answer, out)
    } else {
        let ended = run_answered(d, &mut row, &mut follow, answer, writer, env, out);
        words::observe(&mut row, &follow);
        if row.held.is_none() && row.result.is_none() {
            observed_part(d, env, &mut row, &mut follow, out);
            runner_wait(d, env, &mut row, &follow, out);
        }
        ended
    };
    remember(&mut row, &follow);
    if let Some(flight) = &mut row.flight {
        flight.next = if row.held.is_some() || ended { None } else { Some(poll_at(d, env, &follow)) };
    }
    save(&row, out);
    if let Some(task) = row.task {
        if ended || prior != reading_state(&follow) {
            wait::advanced(d, task, env.wall);
        } else {
            crate::waits::changed(d, task);
        }
        if row.held.is_some() || ended || (listing && follow.run.is_some()) {
            out.push(Request::WakeProcedure { task });
        }
    }
    d.tiers.insert(key.clone(), row).expect("replaces tier");
    d.tier_ops.follows.insert(key, follow).expect("replaces follower");
}
fn reading_state(follow: &crate::runs::Follow) -> Option<(u64, api::RunState, u32)> {
    let mut attempt = 0;
    if let Some(clock) = follow.clock {
        attempt = clock.attempt;
    }
    let run = follow.run.as_ref()?;
    Some((run.id, run.state, attempt))
}

fn walk_owner(d: &Domain, key: &(Repository, Box<[u8]>)) -> Option<Token> {
    Some(d.tier_ops.walks.get(key)?.owner)
}

pub(crate) fn unanswered(d: &mut Domain, owner: Token, error: api::Error) {
    let Some(read) = d.tier_ops.reads.get(&owner) else { return };
    if !read.baseline
        && !read.job_state
        && walk_owner(d, &read.tier) != Some(owner)
        && let Some(row) = d.tiers.get(&read.tier)
        && let Some(task) = row.task
    {
        wait::read_error(d, task, error);
    }
}

fn run_answered(
    d: &mut Domain,
    row: &mut TierRow,
    follow: &mut crate::runs::Follow,
    answer: Result<api::Answer, api::Error>,
    writer: u64,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) -> bool {
    if let Ok(api::Answer::Run(run)) = &answer
        && let Some(known) = &follow.run
        && known.id == run.id
    {
        attempts::read(row, run);
    }
    let previous = follow.clock;
    let forge = follow.repository.forge;
    let outage = crate::domain::outage::execution_gap(d, forge, previous, env.wall);
    let ended = follow.answered(answer, writer, env.now, env.wall, env.limits.client.lifetime, outage).is_some();
    if ended && (follow.outcome == Some(landing::Verdict::Passed) || follow.outcome == Some(landing::Verdict::Failed)) {
        attempts::keep(d, row, follow.run.as_ref(), false, out);
    }
    // A listing names no job attempts. Its first job reading continues that
    // wait; before the first listing, the tier waited from its dispatch.
    if let Some(clock) = &mut follow.clock {
        match previous {
            None => {
                let outage = crate::domain::outage::within_wall(d, forge, clock.since, clock.at);
                let waited = clock.at.as_nanos().saturating_sub(clock.since.as_nanos());
                clock.waited = skein_lib::Duration::from_nanos(waited.saturating_sub(outage.as_nanos()));
            }
            Some(previous) if previous.run == clock.run && previous.attempt == 0 && clock.attempt > 0 => {
                let counted = previous.counted(clock.at, outage);
                clock.ran = counted.ran;
                clock.waited = counted.waited;
                clock.unknown = counted.unknown;
            }
            Some(_) => {}
        }
    }
    ended
}
pub(crate) fn hinted(d: &Domain, hint: &api::Hint, out: &mut Queue<Request>) {
    if let api::Change::Commit(commit) = hint.change {
        for (_, follow) in &d.tier_ops.follows {
            if follow.repository == hint.repository && follow.commit == commit {
                out.push(Request::WakeProcedure { task: follow.task });
            }
        }
    }
}
pub(crate) fn deadline(d: &Domain) -> Option<Time> {
    if d.stopping {
        return None;
    }
    let mut next: Option<Time> = None;
    for (_, walk) in &d.tier_ops.walks {
        if let Some(at) = walk.next {
            next = Some(match next {
                Some(old) => old.min(at),
                None => at,
            });
        }
    }
    for (_, row) in &d.tiers {
        if let Some(at) = span_deadline(d, row) {
            next = Some(match next {
                Some(old) => old.min(at),
                None => at,
            });
        }
        if let Some(flight) = &row.flight
            && row.result.is_none()
            && let Some(at) = flight.next
        {
            next = Some(match next {
                Some(old) => old.min(at),
                None => at,
            });
        }
    }
    next
}
pub(crate) fn fire(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    wait::fire(d, env, out);
    let mut repositories = List::with_capacity(d.repositories.capacity());
    for (_, row) in &d.tiers {
        if let Some(at) = span_deadline(d, row)
            && at <= env.now
            && !repositories.as_slice().contains(&row.repository)
        {
            repositories.push(row.repository).expect("adopted repositories");
        }
    }
    for repository in repositories.into_boxed() {
        start_due(d, env, repository, out);
    }
    let mut tasks = List::with_capacity(d.tier_ops.due.capacity());
    for (task, when) in &d.tier_ops.due {
        if *when <= env.wall {
            tasks.push(*task).expect("one deadline per admitted tier task");
        }
    }
    for task in &tasks {
        d.tier_ops.due.remove(task);
        out.push(Request::WakeProcedure { task: *task });
    }
    let mut due = None;
    for (key, walk) in &d.tier_ops.walks {
        if let Some(at) = walk.next
            && at <= env.now
        {
            due = Some(key.clone());
            break;
        }
    }
    if let Some(key) = due {
        let mut walk = d.tier_ops.walks.remove(&key).expect("due walk");
        if setting(d, key.0, &key.1).is_some() {
            walk.next = None;
            ask_tree(d, env, key, walk, out);
            return;
        }
    }
    let mut found = None;
    for (key, row) in &d.tiers {
        if row.result.is_none()
            && let Some(flight) = &row.flight
            && let Some(at) = flight.next
            && at <= env.now
        {
            found = Some(key.clone());
            break;
        }
    }
    if let Some(key) = found {
        let row = d.tiers.get_mut(&key).expect("due tier");
        row.flight.as_mut().expect("due flight").next = None;
        save(row, out);
        if let Some(task) = row.task {
            out.push(Request::WakeProcedure { task });
        }
    }
}
fn branch_write(write: &Write) -> Option<(&[u8], bool)> {
    match write {
        Write::CreateBranch { branch, .. } => Some((branch, false)),
        Write::DeleteBranch { branch } => Some((branch, true)),
        Write::Dispatch { .. }
        | Write::Rerun { .. }
        | Write::CreateIssue { .. }
        | Write::OpenPull { .. }
        | Write::Post { .. }
        | Write::Review { .. }
        | Write::Edit { .. }
        | Write::SetReviewers { .. }
        | Write::Close { .. }
        | Write::Reopen { .. }
        | Write::Merge { .. }
        | Write::Update { .. }
        | Write::Status { .. } => None,
    }
}
pub(crate) fn outcome(
    d: &mut Domain,
    env: &Env<Limits>,
    entry: u64,
    outcome: skein_forge_client::Outcome,
    out: &mut Queue<Request>,
) {
    use skein_forge_client::Outcome;
    let made_branch = match outcome {
        Outcome::Made { made: skein_forge_client::Made::Branch(commit), .. } => Some(commit),
        Outcome::Made { .. }
        | Outcome::Failed(_)
        | Outcome::Raced { .. }
        | Outcome::Withdrawn
        | Outcome::Held
        | Outcome::Uncertain
        | Outcome::Queued => None,
    };
    if outcome != Outcome::Queued
        && outcome != Outcome::Uncertain
        && outcome != Outcome::Held
        && post::settled(d, env, entry, out)
    {
        return;
    }
    if let Some(commit) = made_branch
        && let Some(kept) = d.entries.get(&entry)
        && let Some((branch, false)) = branch_write(&kept.entry.effect.write)
    {
        let repository = kept.entry.repository;
        let branch = Box::from(branch);
        goals::observed(d, repository, &branch, None, commit, out);
    }
    let mut found = None;
    for (key, row) in &d.tiers {
        if row.branch == (TierBranch::Pending { entry })
            || match &row.probe {
                Some(probe) => probe.branch == (TierBranch::Pending { entry }),
                None => false,
            }
            || match &row.flight {
                Some(flight) => Some((flight.entry, flight.waiting)),
                None => None,
            } == Some((entry, true))
        {
            found = Some(key.clone());
            break;
        }
    }
    let Some(key) = found else { return };
    if outcome == Outcome::Queued || outcome == Outcome::Uncertain {
        return;
    }
    let mut row = d.tiers.remove(&key).expect("effect tier");
    let made = match outcome {
        Outcome::Made { .. } => true,
        Outcome::Failed(_)
        | Outcome::Raced { .. }
        | Outcome::Withdrawn
        | Outcome::Held
        | Outcome::Uncertain
        | Outcome::Queued => false,
    };
    let probe_pending = match &row.probe {
        Some(probe) => probe.branch == (TierBranch::Pending { entry }),
        None => false,
    };
    if row.branch == (TierBranch::Pending { entry }) || probe_pending {
        let (named, deleting) =
            branch_write(&d.entries.get(&entry).expect("branch entry").entry.effect.write).expect("branch operation");
        if probe_pending {
            if made && deleting {
                row.probe = None;
            } else {
                row.probe.as_mut().expect("probe").branch =
                    if made || deleting { TierBranch::Made } else { TierBranch::Absent };
            }
        } else {
            row.branch = if made == deleting { TierBranch::Absent } else { TierBranch::Made };
        }
        if made && deleting {
            let name = name(row.repository, named);
            if d.heads.remove(&name).is_some() {
                crate::domain::writes::remove(d, &name, out);
                out.push(Request::Erase { key: crate::Key::BranchHead(name) });
            }
        }
        if !made {
            match &row.held {
                Some(TierHeld::Stalled(_)) => {}
                Some(TierHeld::Faults(_) | TierHeld::RunnerWait) | None => {
                    row.held = Some(TierHeld::Faults(landing::Fault::Lost));
                }
            }
        }
    } else {
        settle_flight(d, &key, &mut row, entry, outcome, made);
    }
    save(&row, out);
    if let Some(task) = row.task {
        wait::advanced(d, task, env.wall);
        out.push(Request::WakeProcedure { task });
    }
    d.tiers.insert(key, row).expect("replaces tier");
}
fn settle_flight(
    d: &mut Domain,
    key: &(Repository, Box<[u8]>),
    row: &mut TierRow,
    entry: u64,
    outcome: skein_forge_client::Outcome,
    made: bool,
) {
    let mut start = None;
    let mut attempt = None;
    let mut fault = landing::Fault::Lost;
    if let Some(kept) = d.entries.get(&entry) {
        attempt = kept.entry.attempt;
        if let Write::Dispatch { .. } = kept.entry.effect.write {
            if let Some(position) = kept.entry.start {
                start = Some(position.at);
            }
            if outcome == skein_forge_client::Outcome::Failed(api::Error::Missing) {
                fault = landing::Fault::MissingWorkflow;
            }
        }
    }
    let follow = d.tier_ops.follows.remove(key);
    if setting(d, key.0, &key.1).is_none() {
        // Keep the receipt's progress, but don't restore or advance an unconfigured follower.
        let flight = row.flight.as_mut().expect("settled flight");
        flight.waiting = false;
        if start.is_some() {
            flight.start = start;
        }
        if let Some(attempt) = attempt {
            flight.since = Some(attempt.sent);
        }
        if !made {
            flight.fault = Some(fault);
        }
        return;
    }
    let mut follow = match follow {
        Some(follow) => follow,
        None => following(d, row),
    };
    follow.waiting = false;
    if start.is_some() {
        follow.start = start;
    }
    if let Some(attempt) = attempt {
        follow.since = Some(attempt.sent);
        follow.wall = Some(attempt.wall);
    }
    if !made {
        follow.outcome = Some(landing::Verdict::Fault(fault));
    }
    remember(row, &follow);
    d.tier_ops.follows.insert(key.clone(), follow).expect("bounded follower");
}

pub(crate) fn veto(d: &mut Domain, env: &Env<Limits>, task: u64, entry: u64, out: &mut Queue<Request>) {
    let Some(key) = task_key(d, task) else { return };
    let Some(kept) = d.entries.get(&entry) else { return };
    if kept.entry.task != task {
        return;
    }
    if post::settled(d, env, entry, out) {
        crate::domain::take_entry(d, entry, task);
        out.push(Request::Erase { key: crate::Key::Entry(entry) });
        return;
    }
    let kept = d.entries.get(&entry).expect("vetoed entry");
    let deleting = match &kept.entry.effect.write {
        Write::DeleteBranch { .. } => true,
        Write::CreateBranch { .. }
        | Write::Dispatch { .. }
        | Write::Rerun { .. }
        | Write::CreateIssue { .. }
        | Write::OpenPull { .. }
        | Write::Post { .. }
        | Write::Review { .. }
        | Write::Edit { .. }
        | Write::SetReviewers { .. }
        | Write::Close { .. }
        | Write::Reopen { .. }
        | Write::Merge { .. }
        | Write::Update { .. }
        | Write::Status { .. } => false,
    };
    let row = d.tiers.get_mut(&key).expect("task tier");
    if let Some(probe) = &mut row.probe
        && probe.branch == (TierBranch::Pending { entry })
    {
        probe.branch = if deleting { TierBranch::Made } else { TierBranch::Absent };
    }
    if row.branch == (TierBranch::Pending { entry }) {
        row.branch = if deleting { TierBranch::Made } else { TierBranch::Absent };
    }
    if let Some(flight) = &mut row.flight
        && flight.entry == entry
    {
        flight.waiting = false;
        flight.fault = Some(landing::Fault::Lost);
    }
    save(row, out);
    wait::advanced(d, task, env.wall);
    d.tier_ops.follows.remove(&key);
    crate::domain::take_entry(d, entry, task);
    out.push(Request::Erase { key: crate::Key::Entry(entry) });
}
pub(crate) fn released(d: &mut Domain, name: &Name, out: &mut Queue<Request>) {
    goals::released(d, name, out);
}

fn span_deadline(d: &Domain, row: &TierRow) -> Option<Time> {
    if row.hold.is_some() || row.record.run.is_some() {
        return None;
    }
    let tier = configured(d, row)?;
    if tier.follows == Follows::Goals {
        return goals::deadline(row, tier.span);
    }
    let target = row.baseline.as_ref().or(row.pending.last())?;
    target.key?;
    if !p::due(&row.record, target.commit) {
        return None;
    }
    Some(row.started?.saturating_add(tier.span?))
}

/// Fresh reads release due tiers and procedures without a timer or hint.
pub(crate) fn fresh(d: &mut Domain, env: &Env<Limits>, repository: Repository, out: &mut Queue<Request>) {
    let mut restored = List::with_capacity(d.tier_ops.restored.capacity());
    for key in &d.tier_ops.restored {
        if key.0 == repository {
            restored.push(key.clone()).expect("restored tiers");
        }
    }
    for key in restored.into_boxed() {
        d.tier_ops.restored.remove(&key);
    }
    for (_, row) in &d.tiers {
        if row.repository == repository
            && let Some(task) = row.task
        {
            d.wait_reports.changed(task);
        }
    }
    start_due(d, env, repository, out);
}

pub(crate) fn restart(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    d.tier_ops.due = Map::with_capacity(d.tier_ops.due.capacity());
    let mut keys = List::with_capacity(d.tiers.capacity());
    for (key, _) in &d.tiers {
        keys.push(key.clone()).expect("bounded tiers");
    }
    for key in keys.into_boxed() {
        remember_tip(d, &key);
        let row = d.tiers.get(&key).expect("restored tier");
        // A repaired row is saved even when its tier is no longer configured.
        save(row, out);
        if let Some(task) = row.task {
            out.push(Request::WakeProcedure { task });
        }
        if setting(d, key.0, &key.1).is_some() {
            if row.flight.is_some() && row.task.is_some() && row.result.is_none() && row.held.is_none() {
                d.tier_ops.follows.insert(key.clone(), following(d, row)).expect("bounded followers");
            }
            walk(d, env, &key, out);
        }
    }
    let mut repositories = List::with_capacity(d.repositories.len());
    for (repository, _) in &d.repositories {
        repositories.push(*repository).expect("adopted repositories");
    }
    for repository in repositories.into_boxed() {
        start_due(d, env, repository, out);
    }
    watch(d, env, out);
}
impl Domain {
    /// Drop restored runs whose task is absent (temper/docs/design/domain/after-landing-runs.md, 2).
    pub fn link_tiers(&mut self, tasks: &Set<u64>, limits: &Limits) {
        if self.restore_fit_failure().is_some() {
            return;
        }
        let mut absent = List::with_capacity(self.tiers.capacity());
        for (key, row) in &self.tiers {
            if let Some(task) = row.task
                && !tasks.contains(&task)
            {
                absent.push(key.clone()).expect("bounded restored tiers");
            }
        }
        for key in absent.into_boxed() {
            let mut row = self.tiers.remove(&key).expect("restored tier");
            drop_run(self, &mut row, limits);
            self.tiers.insert(key, row).expect("replaces restored tier");
        }
    }

    /// The top owns each tier task's deadline (temper/docs/design/domain/after-landing-storage.md, 1).
    pub fn wait_tier(&mut self, env: &Env<Limits>, task: u64, until: Option<Wall>) {
        let until = match until {
            Some(until) => until,
            None if crate::room::place(self, crate::room::Waiter::Tier(task)).is_some() => return,
            None => Wall::from_nanos(env.wall.as_nanos().saturating_add(env.limits.client.poll.as_nanos())),
        };
        self.tier_ops.due.insert(task, until).expect("one deadline per admitted tier task");
    }
    /// The tier task was stepped: its deadline, if any, is spent.
    pub fn offered_tier(&mut self, task: u64) {
        self.tier_ops.due.remove(&task);
    }

    #[must_use]
    #[expect(clippy::manual_find, reason = "step code searches explicitly without callbacks")]
    pub fn tier_task(&self, task: u64) -> Option<&TierRow> {
        for (_, row) in &self.tiers {
            if row.task == Some(task) {
                return Some(row);
            }
        }
        None
    }
    #[must_use]
    pub fn describe_tier_effect(&self, task: u64, entry: u64) -> Option<(Repository, What, crate::AgentEffect)> {
        let row = self.tier_task(task)?;
        if let Some((kind, what, state)) = post::describe(self, row, entry) {
            crate::effect_shape(kind)?;
            let kept = &self.entries.get(&entry)?.entry;
            if kept.task != task || kept.repository != row.repository {
                return None;
            }
            return Some((row.repository, what, crate::AgentEffect { effect: kept.effect.clone(), kind, state }));
        }
        let run = row.record.run.as_ref()?;
        let (commit, key, tests) = candidate(run);
        let kept = &self.entries.get(&entry)?.entry;
        if kept.task != task || kept.repository != row.repository {
            return None;
        }
        let (kind, what) = match &kept.effect.write {
            Write::CreateBranch { branch: name, commit }
                if row.branch == (TierBranch::Pending { entry })
                    && *name == branch(&row.tier, run.number)
                    && *commit == run.tip =>
            {
                (9, What::Branch(path_parts(name)))
            }
            Write::CreateBranch { branch: name, commit: head }
                if row.probe.as_ref()?.branch == (TierBranch::Pending { entry })
                    && *name == part_branch(row)
                    && *head == commit =>
            {
                (9, What::Branch(path_parts(name)))
            }
            Write::Dispatch { workflow, branch: name, inputs }
                if row.flight.as_ref()?.entry == entry
                    && row.flight.as_ref()?.waiting
                    && *name == part_branch(row)
                    && *inputs == part_inputs(commit, key, tests) =>
            {
                if let Some((_, tier)) = setting(self, row.repository, &row.tier)
                    && *workflow != tier.workflow
                {
                    return None;
                }
                (16, What::Repository)
            }
            Write::Rerun { attempt }
                if row.flight.as_ref()?.entry == entry && row.flight.as_ref()?.waiting && attempt.head == commit =>
            {
                (17, What::Repository)
            }
            Write::CreateBranch { .. }
            | Write::Dispatch { .. }
            | Write::Rerun { .. }
            | Write::CreateIssue { .. }
            | Write::OpenPull { .. }
            | Write::Post { .. }
            | Write::Review { .. }
            | Write::Edit { .. }
            | Write::SetReviewers { .. }
            | Write::Close { .. }
            | Write::Reopen { .. }
            | Write::Merge { .. }
            | Write::Update { .. }
            | Write::Status { .. }
            | Write::DeleteBranch { .. } => return None,
        };
        let operation = match kind {
            9 => {
                if kept.effect.write == (Write::CreateBranch { branch: branch(&row.tier, run.number), commit: run.tip })
                {
                    0
                } else {
                    3
                }
            }
            16 => dispatch_operation(&run.part),
            17 => 2,
            _ => return None,
        };
        described_purpose(row, operation, part_number(&run.part))?;
        crate::effect_shape(kind)?;
        let state = match &kept.effect.write {
            Write::CreateBranch { commit, .. } => *commit,
            Write::Dispatch { .. } | Write::Rerun { .. } => commit,
            Write::CreateIssue { .. }
            | Write::OpenPull { .. }
            | Write::Post { .. }
            | Write::Review { .. }
            | Write::Edit { .. }
            | Write::SetReviewers { .. }
            | Write::Close { .. }
            | Write::Reopen { .. }
            | Write::Merge { .. }
            | Write::Update { .. }
            | Write::Status { .. }
            | Write::DeleteBranch { .. } => return None,
        };
        Some((row.repository, what, crate::AgentEffect { effect: kept.effect.clone(), kind, state }))
    }
}

fn remember_tip(d: &mut Domain, key: &(Repository, Box<[u8]>)) {
    let row = d.tiers.get(key).expect("tier tip");
    let tip = match row.pending.last().or(row.baseline.as_ref()) {
        Some(tip) => match tip.key {
            Some(key) => Some(p::Judged { tip: tip.commit, key }),
            None => None,
        },
        None => match &row.record.run {
            Some(run) => Some(p::Judged { tip: run.tip, key: run.key }),
            None => row.record.judged,
        },
    };
    match tip {
        Some(tip) => {
            d.tier_ops.tip_keys.insert(key.clone(), tip).expect("one key per tier");
        }
        None => {
            d.tier_ops.tip_keys.remove(key);
        }
    }
}

fn observation(
    env: &Env<Limits>,
    row: &TierRow,
    follow: &crate::runs::Follow,
    outcome: &p::Outcome,
) -> Option<crate::Receipt> {
    match outcome {
        p::Outcome::Fault => None,
        p::Outcome::Passed | p::Outcome::Failed(_) => {
            let workflow = follow.run.as_ref().expect("completed workflow");
            let failures = match outcome {
                p::Outcome::Passed => p::Failures::Tests(Box::new([])),
                p::Outcome::Failed(failures) => failures.clone(),
                p::Outcome::Fault => unreachable!("completed observation"),
            };
            Some(crate::Receipt {
                report: crate::ReceiptReport::Unset,
                base: None,
                jobs: Box::new([]),
                logs: Box::new([]),
                passed: *outcome == p::Outcome::Passed,
                failures: Some(failures),
                candidate: candidate(row.record.run.as_ref().expect("followed run")).0,
                ended: env.wall,
                run: crate::ReceiptRun { id: workflow.id, number: workflow.number, url: workflow.url.clone() },
            })
        }
    }
}

fn verdict_words(d: &Domain, row: &TierRow, verdict: &p::Verdict, landings: &[p::Landing]) -> Box<[u8]> {
    let mut posted = List::with_capacity(u32::try_from(landings.len()).expect("bounded range"));
    for (landing, blame) in landings.iter().zip(&verdict.landings) {
        posted
            .push(crate::TierPostedLanding {
                commit: landing.commit,
                blame: blame.clone(),
                change: landing_change(d, row.repository, landing.commit),
            })
            .expect("bounded range");
    }
    posted_row_words(row, verdict, posted.as_slice())
}
fn posted_row_words(row: &TierRow, verdict: &p::Verdict, landings: &[crate::TierPostedLanding]) -> Box<[u8]> {
    let mut parts = List::uncapped();
    parts.push(posted_words(&row.tier, verdict, landings, row.many.as_ref())).expect("verdict words");
    if !row.waiting.is_empty() {
        parts
            .push(joined(&[
                b"\n",
                skein_lib::Decimal::of(skein_lib::len_u64(row.waiting.len())).as_bytes(),
                b" red filings wait for room in the project's findings.",
            ]))
            .expect("waiting count");
    }
    if row.unkept > 0 {
        parts
            .push(joined(&[
                b"\n",
                skein_lib::Decimal::of(u64::from(row.unkept)).as_bytes(),
                b" red filings were dropped for want of room.",
            ]))
            .expect("unkept count");
    }
    let mut words = List::uncapped();
    for part in parts.as_slice() {
        for byte in part {
            words.push(*byte).expect("verdict words");
        }
    }
    words.into_boxed()
}
fn posted_words(
    tier: &[u8],
    verdict: &p::Verdict,
    landings: &[crate::TierPostedLanding],
    many: Option<&p::ManyTests>,
) -> Box<[u8]> {
    let mut parts = List::uncapped();
    parts.push(verdict_summary(tier, verdict)).expect("verdict words");
    for (at, blame) in verdict.landings.iter().enumerate() {
        let (kind, failures) = match blame {
            p::Blame::Cleared => continue,
            p::Blame::Owns(failures) => (b" owns: ".as_slice(), failures),
            p::Blame::Suspect(failures) => (b" suspected of: ".as_slice(), failures),
        };
        let landing = landings.get(at).expect("one verdict per landing");
        let continuation = match landing.change {
            Some(task) => joined(&[b"; change show ", skein_lib::Decimal::of(task).as_bytes()]),
            None => Box::new([]),
        };
        let prefix = joined(&[b"\n", &crate::commit_text(&landing.commit), kind]);
        match failures {
            p::Failures::Many => {
                parts.push(joined(&[&prefix, b"many tests", &continuation])).expect("verdict words");
            }
            p::Failures::Tests(tests) => {
                for test in tests {
                    parts.push(joined(&[&prefix, &report_id(test), &continuation])).expect("verdict words");
                }
            }
        }
    }
    if verdict.failing == p::Failures::Many
        && let Some(many) = many
        && !many.tests.is_empty()
    {
        let mut names = Box::from(b"\nIts report names: ".as_slice());
        for (at, test) in many.tests.iter().enumerate() {
            names = joined(&[&names, if at == 0 { b"" } else { b", " }, &report_id(test)]);
        }
        if let Some(tail) = crate::many_remainder(many, 0) {
            names = joined(&[&names, b" ", &tail]);
        }
        parts.push(joined(&[&names, b"."])).expect("many names line");
    }
    let mut words = List::uncapped();
    for part in parts.as_slice() {
        for byte in part {
            words.push(*byte).expect("verdict words");
        }
    }
    words.into_boxed()
}

fn landing_change(d: &Domain, repository: Repository, commit: Commit) -> Option<u64> {
    if let Some(verification) = d.verifications.get(&(repository, commit)) {
        return verification.changes.first().copied();
    }
    let log = d.landing_log(repository)?;
    for landing in &log.landings {
        if landing.commit == commit {
            return match landing.changes.first() {
                Some(member) => Some(member.task),
                None => None,
            };
        }
    }
    None
}

// One complete attribution per line lets the task shell fit its report without cutting an ID.
fn report_id(test: &[u8]) -> Box<[u8]> {
    let mut words = List::uncapped();
    words.push(b'"').expect("opening quote");
    for byte in test {
        let escaped: &[u8] = match byte {
            b'\n' => b"\\n",
            b'\r' => b"\\r",
            b'\\' => b"\\\\",
            b'"' => b"\\\"",
            _ => core::slice::from_ref(byte),
        };
        for byte in escaped {
            words.push(*byte).expect("test id words");
        }
    }
    words.push(b'"').expect("closing quote");
    words.into_boxed()
}

fn verdict_summary(tier: &[u8], verdict: &p::Verdict) -> Box<[u8]> {
    let count = skein_lib::len_u64(verdict.landings.len());
    let prefix = joined(&[b"Tier ", tier, b" run ", skein_lib::Decimal::of(verdict.number).as_bytes()]);
    if let p::Failures::Tests(tests) = &verdict.failing
        && tests.is_empty()
    {
        return joined(&[&prefix, b": green, cleared ", &count_words(count, b" landing", b" landings")]);
    }
    let mut blamed = 0_u64;
    for blame in &verdict.landings {
        if *blame != p::Blame::Cleared {
            blamed = blamed.checked_add(1).expect("bounded range");
        }
    }
    let failures = match &verdict.failing {
        p::Failures::Tests(tests) => count_words(skein_lib::len_u64(tests.len()), b" test", b" tests"),
        p::Failures::Many => Box::from(b"many tests".as_slice()),
    };
    let mut words = joined(&[
        &prefix,
        b": red, ",
        &failures,
        b" failing, blamed on ",
        &count_words(blamed, b" landing", b" landings"),
    ]);
    let inherited = inherited_tests(verdict);
    if inherited > 0 {
        words = joined(&[&words, b"; ", &count_words(inherited, b" inherited test", b" inherited tests")]);
    }
    words
}

fn count_words(count: u64, singular: &[u8], plural: &[u8]) -> Box<[u8]> {
    joined(&[skein_lib::Decimal::of(count).as_bytes(), if count == 1 { singular } else { plural }])
}

fn inherited_tests(verdict: &p::Verdict) -> u64 {
    let p::Failures::Tests(tests) = &verdict.failing else { return 0 };
    let mut count = 0_u64;
    for test in tests {
        let mut owned = false;
        for blame in &verdict.landings {
            match blame {
                p::Blame::Owns(p::Failures::Many) | p::Blame::Suspect(p::Failures::Many) => owned = true,
                p::Blame::Owns(p::Failures::Tests(ids)) | p::Blame::Suspect(p::Failures::Tests(ids)) => {
                    owned |= ids.contains(test);
                }
                p::Blame::Cleared => {}
            }
        }
        if !owned {
            count = count.checked_add(1).expect("bounded tests");
        }
    }
    count
}

#[cfg(test)]
#[path = "tests/tiers/verdict.rs"]
mod verdict_tests;

fn drop_run(d: &mut Domain, row: &mut TierRow, limits: &Limits) {
    red::forget(d, row);
    let key = (row.repository, row.tier.clone());
    let rekey = match (d.tier_ops.run_settings.remove(&key), setting(d, row.repository, &row.tier)) {
        (Some(kept), Some((_, current))) => definition(&kept.tier) != definition(current),
        (Some(_) | None, None) | (None, Some(_)) => false,
    };
    d.tier_ops.follows.remove(&key);
    d.tier_ops.walks.remove(&key);
    d.tier_ops.proofs.remove(&key);
    let judged = match &row.posting {
        Some(posting) => posting.part == 0,
        None => false,
    };
    row.posting = None;
    let mut reads = List::with_capacity(d.tier_ops.reads.capacity());
    for (owner, reading) in &d.tier_ops.reads {
        if reading.tier == key {
            reads.push(*owner).expect("bounded tier reads");
        }
    }
    for owner in reads.into_boxed() {
        d.tier_ops.reads.remove(&owner);
    }
    if let Some(task) = row.task.take() {
        d.stall_words.remove(&task);
        d.offered_tier(task);
        wait::forget(d, task);
    }
    if let Some(run) = row.record.run.take() {
        row.record.sequence = run.number;
        let pending = core::mem::replace(&mut row.pending, Box::new([]));
        let bound = limits.changes.checked_mul(2).expect("twice changes").checked_add(1).expect("range bound");
        if !judged {
            for landing in run.landings {
                let key = if rekey { None } else { Some(landing.key) };
                push_pending(d, row, TierLanding { commit: landing.commit, key }, bound);
            }
        }
        for landing in pending {
            push_pending(d, row, landing, bound);
        }
    }
    row.goal = None;
    row.flight = None;
    row.result = None;
    row.purpose = None;
    row.received = false;
    row.requested = false;
    row.branch = TierBranch::Absent;
    row.probe = None;
    row.held = None;
    row.cancelled = false;
    row.baseline = None;
    row.observations = Box::new([]);
    row.job_observations = Box::new([]);
    row.job_reading = None;
}

fn end_unconfigured(
    d: &mut Domain,
    env: &Env<Limits>,
    key: (Repository, Box<[u8]>),
    task: u64,
    out: &mut Queue<Request>,
) {
    // Pending entries can still answer; held entries take the task's normal close path.
    for (_, kept) in &d.entries {
        if kept.entry.task == task && !kept.held {
            wait(task, out);
            return;
        }
    }
    let mut row = d.tiers.remove(&key).expect("unconfigured tier");
    let run = row.record.run.as_ref().expect("live run");
    let words = joined(&[
        b"Tier ",
        &row.tier,
        b" run ",
        skein_lib::Decimal::of(run.number).as_bytes(),
        b": ended, its tier is no longer configured",
    ]);
    drop_run(d, &mut row, &env.limits);
    save(&row, out);
    d.tiers.insert(key, row).expect("replaces unconfigured tier");
    decision(task, crate::TierDecision::Done { words }, None, out);
}

pub(crate) fn closing(
    d: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    _ending: crate::ReleaseEnding,
    out: &mut Queue<Request>,
) {
    let Some(key) = task_key(d, task) else { return };
    let mut row = d.tiers.remove(&key).expect("closing tier");
    drop_run(d, &mut row, &env.limits);
    save(&row, out);
    d.tiers.insert(key.clone(), row).expect("replaces closing tier");
    start_due(d, env, key.0, out);
}

pub(crate) fn release_repository(
    d: &mut Domain,
    env: &Env<Limits>,
    repository: Repository,
    groups: &mut Queue<Box<[crate::Key]>>,
) {
    let mut keys = List::with_capacity(d.tiers.len());
    for (key, _row) in &d.tiers {
        if key.0 == repository {
            keys.push(key.clone()).expect("bounded tiers");
        }
    }
    for key in keys.into_boxed() {
        let row = d.tiers.remove(&key).expect("collected tiers");
        let mut row = row;
        drop_run(d, &mut row, &env.limits);
        groups.push(Box::new([crate::Key::Tier { repository, tier: key.1 }]));
    }
    let mut keys = List::with_capacity(d.tier_ops.tip_keys.len());
    for (key, _row) in &d.tier_ops.tip_keys {
        if key.0 == repository {
            keys.push(key.clone()).expect("bounded tier_ops.tip_keys");
        }
    }
    for key in keys.into_boxed() {
        let _row = d.tier_ops.tip_keys.remove(&key).expect("collected tier_ops.tip_keys");
    }
    let mut keys = List::with_capacity(d.tier_ops.walks.len());
    for (key, _row) in &d.tier_ops.walks {
        if key.0 == repository {
            keys.push(key.clone()).expect("bounded tier_ops.walks");
        }
    }
    for key in keys.into_boxed() {
        let _row = d.tier_ops.walks.remove(&key).expect("collected tier_ops.walks");
    }
    let mut keys = List::with_capacity(d.tier_ops.follows.len());
    for (key, _row) in &d.tier_ops.follows {
        if key.0 == repository {
            keys.push(key.clone()).expect("bounded tier_ops.follows");
        }
    }
    for key in keys.into_boxed() {
        let _row = d.tier_ops.follows.remove(&key).expect("collected tier_ops.follows");
    }
    let mut keys = List::with_capacity(d.tier_ops.reds.len());
    for (key, _row) in &d.tier_ops.reds {
        if key.0 == repository {
            keys.push(key.clone()).expect("bounded tier_ops.reds");
        }
    }
    for key in keys.into_boxed() {
        let _row = d.tier_ops.reds.remove(&key).expect("collected tier_ops.reds");
    }
    let mut keys = List::with_capacity(d.tier_ops.reads.len());
    for (key, row) in &d.tier_ops.reads {
        if row.tier.0 == repository {
            keys.push(*key).expect("bounded tier_ops.reads");
        }
    }
    for key in keys.into_boxed() {
        let _row = d.tier_ops.reads.remove(&key).expect("collected tier_ops.reads");
    }
    // Tier tasks no longer have rows from which a due could be satisfied.
    let mut due = List::with_capacity(d.tier_ops.due.len());
    for (task, _) in &d.tier_ops.due {
        if task_key(d, *task).is_none() {
            due.push(*task).expect("bounded tier deadlines");
        }
    }
    for task in due.into_boxed() {
        d.tier_ops.due.remove(&task);
    }
}
