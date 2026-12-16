//! The bases that explain the forge's branches and in-flight work to a fresh reader.
use super::{Forged, ForgedChange, Laying, Numbers, Site, branch, history, piece as named_piece, tasks::tag};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::tasks as t;
use skein_forge::api::{self, Commit};
use skein_lib::{Decimal, List, bytes::concat};
use temper_engine_domain_forge::{
    self as forge, change_way,
    playground_story::{Requester, Seed, SeedChat, SeedPiece},
    writes,
};
use temper_engine_domain_forge_change as change;

pub(super) fn adoption(site: &Site) -> forge::Repository {
    let adoption = super::super::adoption_at(
        site.project,
        site.forge,
        site.host.clone(),
        site.owner.clone(),
        site.name.clone(),
        site.landing.clone(),
    );
    let facts = site.adoption_facts.clone().expect("the forge's part completes the adoption site");
    forge::adopted_repository(adoption, site.repository, facts)
}

pub(super) fn goal(lay: &mut Laying, site: &Site, row: &mut t::TaskRecord, head: Commit) {
    let goal = branch(row.root, b'g', row.number);
    let run = branch(row.root, b'r', row.number);
    let name = owned(lay, site, row.number, &goal, Some(head));
    owned(lay, site, row.number, &run, None);
    lay.forge(forge::Stored::Names { task: row.number, resources: Box::new([name]) });
    row.holdings = goal_holdings(site, row);
}

pub(super) fn goal_holdings(site: &Site, row: &t::TaskRecord) -> Box<[t::Holding]> {
    let goal = name(site, &branch(row.root, b'g', row.number));
    let run = name(site, &branch(row.root, b'r', row.number));
    Box::new([holding(site, &goal), holding(site, &run)])
}

pub(super) fn copy(
    lay: &mut Laying,
    row: &mut t::TaskRecord,
    seed: &Seed,
    numbers: &Numbers,
    chat: &SeedChat,
    forged: &Forged,
) {
    let site = numbers.site();
    let number = numbers.get(&chat.name).copy_topic.expect("the copy's topic is numbered");
    copy_topic(lay, row, site, number);
    let mut land = None;
    if let Some(offer) = &chat.offer
        && offer.accepted
        && offer.way.as_ref() == b"land"
    {
        let piece = accepted(seed, chat);
        land = Some((numbers.get(&piece.name).task, facts(forged, &piece.name)));
    }
    let (base, commit) = match land {
        Some((_, facts)) => (facts.base, facts.head),
        None => (forged.home, forged.home),
    };
    let copy = branch(row.root, b'p', row.number);
    let offer = branch(row.root, b'o', row.number);
    let run = branch(row.root, b'r', row.number);
    let copy = owned(lay, site, row.number, &copy, Some(commit));
    let offer = owned(lay, site, row.number, &offer, Some(commit));
    let run = owned(lay, site, row.number, &run, None);
    row.holdings = Box::new([holding(site, &copy), holding(site, &offer), holding(site, &run)]);
    lay.forge(forge::Stored::Names { task: row.number, resources: Box::new([copy, offer]) });
    let mut state = forge::CopyRecord::new(row.number, tag(site), base);
    state.copy_head = commit;
    state.offer_head = commit;
    if let Some(offer) = &chat.offer {
        let accepted = if offer.accepted { Some(numbers.get(&accepted(seed, chat).name).task) } else { None };
        let mut goals = List::uncapped();
        if let Some(task) = accepted {
            for piece in &seed.pieces {
                match &piece.requester {
                    Requester::Piece(parent) if numbers.get(parent).task == task => {
                        goals
                            .push(forge::OfferGoal {
                                name: piece.name.clone(),
                                title: piece.title.clone(),
                                after: piece.after.clone(),
                                budget: piece.spend.expect("the seeded goal's allotment is given"),
                                budget_line: None,
                                words: piece.words.clone(),
                            })
                            .expect("one offer goal per child piece");
                    }
                    Requester::Piece(_) | Requester::Chat(_) | Requester::Person | Requester::Triager => {}
                }
            }
        }
        let offer = forge::CopyOffer {
            wake: false,
            landing: None,
            kept_at: row.last_activity,
            goals: goals.into_boxed(),
            documents: None,
            number: numbers.offer(&chat.name).expect("the copy's offer has a number"),
            commit,
            base,
            finish: forge::FinishHook::None,
            title: offer.title.clone(),
            body: offer.words.clone(),
            repairs: None,
            state: match accepted {
                Some(task) => match land {
                    Some((_, facts)) if facts.merge.is_some() => forge::CopyOfferState::Landed,
                    Some(_) | None => forge::CopyOfferState::Started { task },
                },
                None => forge::CopyOfferState::Standing,
            },
            way: Some(offer.way.clone()),
            revision: 0,
            recipe: Box::new([]),
            recipe_digest: None,
            spend: None,
            prompt: Box::new([]),
            hook: None,
        };
        state.tracked_from = offer.number;
        state.next_offer = offer.number.checked_add(1).expect("the first offer has a successor");
        if let Some((task, facts)) = land {
            state.change = Some(forge::CopyChange {
                wake: None,
                task,
                offer: offer.number,
                commit: Some(commit),
                landed: facts.merge.is_some(),
                onto: facts.merge,
            });
            if let Some(onto) = facts.merge {
                state.due = Some(forge::CopyDue::Replay { from: commit, onto });
            }
        }
        match accepted {
            Some(_) => state.offers = Box::new([forge::CopyExitOffer { offer, saves_after: 0 }]),
            None => state.offer = Some(offer),
        }
    }
    lay.forge(forge::Stored::Copy(Box::new(state)));
}

fn copy_topic(lay: &mut Laying, row: &mut t::TaskRecord, site: &Site, number: u64) {
    row.subscriptions = Box::new([t::Subscription {
        number,
        kind: t::SubscriptionKind::Topic { connector: site.connector, topic: number },
    }]);
    lay.forge(forge::Stored::Subscription(forge::Subscriber {
        named: false,
        task: row.number,
        number,
        topic: forge::Topic::Copy { holder: row.number },
        own_change: None,
        goal_tasks: None,
        paths: Box::new([]),
    }));
}

fn accepted<'a>(seed: &'a Seed, chat: &SeedChat) -> &'a SeedPiece {
    for piece in &seed.pieces {
        match &piece.requester {
            Requester::Chat(parent) if parent == &chat.name => return piece,
            Requester::Chat(_) | Requester::Person | Requester::Piece(_) | Requester::Triager => {}
        }
    }
    unreachable!("the accepted offer names a piece requested by this chat")
}

pub(super) fn checking(
    lay: &mut Laying,
    row: &mut t::TaskRecord,
    seed: &Seed,
    numbers: &Numbers,
    piece: &SeedPiece,
    forged: &Forged,
) {
    let site = numbers.site();
    let branch = numbers.branch(&piece.name).expect("the checking change has a branch");
    let facts = facts(forged, &piece.name);
    let name = held(lay, site, row.number, branch);
    row.holdings = Box::new([holding(site, &name)]);
    let repository = site.repository;
    let pull =
        forge::Name { forge: repository.forge, repository: repository.repository, what: forge::What::Pull(facts.pull) };
    let base = destination(seed, numbers, piece);
    head(
        lay,
        name.clone(),
        facts.head,
        Box::new([
            writes::Operation::Push { before: Some(facts.base), after: facts.head },
            writes::Operation::Open { pull: Some(facts.pull), base: base.into(), head: facts.head },
        ]),
    );
    lay.forge(forge::Stored::PullState(forge::PullState {
        name: pull.clone(),
        head: facts.head,
        ci: api::Ci::Pending,
        state: api::State::Open,
    }));
    lay.forge(forge::Stored::Ci(forge::CiState { repository, head: facts.head, status: api::Ci::Pending }));
    lay.forge(forge::Stored::Names { task: row.number, resources: Box::new([name, pull]) });
    let mut change = change_row(site, row, &piece.title, branch, facts);
    change.base = base.into();
    origin(seed, numbers, piece, &mut change, facts);
    save_change(lay, change);
}

fn save_change(lay: &mut Laying, change: forge::ChangeRow) {
    let (cold, hot) = change.split();
    lay.forge(forge::Stored::ChangeCold(Box::new(cold)));
    lay.forge(forge::Stored::ChangeHot(Box::new(hot)));
}

pub(super) fn facts<'a>(forged: &'a Forged, name: &[u8]) -> &'a ForgedChange {
    for entry in &forged.changes {
        if entry.name.as_ref() == name {
            return entry;
        }
    }
    unreachable!("the forge built a head and pull for the change")
}

fn name(site: &Site, branch: &[u8]) -> forge::Name {
    forge::branch_name(site.repository, branch)
}

fn holding(site: &Site, branch: &forge::Name) -> t::Holding {
    const PRIVATE_BRANCH_KIND: u16 = 1;
    let resource =
        forge::resources::hub_name(site.connector, branch, &site.limits).expect("bounded playground branch hold");
    t::Holding::Write { resource, kind: PRIVATE_BRANCH_KIND, idle_bound: None }
}

fn owned(lay: &mut Laying, site: &Site, task: u64, branch: &[u8], commit: Option<Commit>) -> forge::Name {
    let name = held(lay, site, task, branch);
    if let Some(commit) = commit {
        head(lay, name.clone(), commit, Box::new([writes::Operation::Create { after: commit }]));
    }
    name
}

fn held(lay: &mut Laying, site: &Site, task: u64, branch: &[u8]) -> forge::Name {
    let name = name(site, branch);
    lay.forge(forge::Stored::Hold(forge::Hold {
        name: name.clone(),
        task,
        writer: None,
        design_writers: Box::new([]),
        beside: None,
        dot_goal: forge::DotGoal::Unrecorded,
        drift: None,
        caught_up: None,
        start_head: None,
    }));
    name
}

fn head(lay: &mut Laying, name: forge::Name, commit: Commit, operations: Box<[writes::Operation]>) {
    let mut entries = List::uncapped();
    let mut next = 1_u64;
    for operation in operations {
        let written = writes::Written {
            delivery: None,
            order: next,
            operation,
            sender: writes::Sender::Previous,
            state: writes::WriteState::Confirmed,
            copy: None,
        };
        entries.push(written).expect("one retained write per authored operation");
        next = next.checked_add(1).expect("the seed's branch writes fit their sequence");
    }
    lay.forge(forge::Stored::BranchHead(forge::BranchHead { name: name.clone(), commit, owned: true }));
    lay.forge(forge::Stored::Writes(forge::Writes { name, head: Some(commit), next, entries: entries.into_boxed() }));
}

fn change_row(site: &Site, row: &t::TaskRecord, title: &[u8], branch: &[u8], facts: &ForgedChange) -> forge::ChangeRow {
    let policy = site.checking.as_ref().expect("the checking way was prepared");
    let task = row.number;
    let head = facts.head;
    let mut result = forge::ChangeResult::empty();
    result.head = Some(head);
    forge::ChangeRow {
        direct: false,
        landing_wait: None,
        work: Some(forge::WorkLanding { piece: forge::ChangeFrom { task, title: title.into() }, inside: None }),
        settling: false,
        behind_wait: None,
        room: None,
        opened_source: None,
        handed_documents: None,
        source: None,
        source_head: None,
        prepared_base: None,
        goal_base_released: false,
        goal_branch_landing: None,
        way_policy: Some(policy.clone()),
        kept: None,
        copy_update: None,
        copy_landing_repair: None,
        checks: None,
        regate: None,
        ci_recheck: None,
        task_release: None,
        job: None,
        signed: Box::new([]),
        goal: None,
        milestone: None,
        person: None,
        goal_title: None,
        draft: None,
        ending: None,
        repair_tasks: Box::new([]),
        resolution_tasks: Box::new([]),
        child_recipes: Box::new([]),
        raised: forge::RaisedLines::default(),
        result,
        task,
        repository: site.repository,
        branch: Box::from(branch),
        base: site.landing.clone(),
        title: title.into(),
        claims: Box::default(),
        reverts: Box::default(),
        body: row.spec.words.clone(),
        priority: 0,
        change: checking_state(policy, task, head, row.last_activity),
        asks: Box::new([]),
        handed: 0,
        previous: None,
        ci: None,
        pull: Some(facts.pull),
        pending: None,
        effect: change::EffectResult::Made,
        delegate: None,
        delegate_status: change::Status::Passed,
        spec_revision: 0,
        gate_revision: 0,
        delegate_flake: false,
        delegate_no_test: false,
        delegate_head: None,
        delegate_words: None,
        verdicts: Box::new([]),
        gate_remarks: Box::new([]),
        drift: None,
        base_repair: false,
        queue_repair: None,
        queue_repairs: 0,
        producing_charter: deployment_charter(policy.producer.as_ref()),
        review_charter: site.review_charter,
        producing_llm: None,
        review_llm: None,
        effect_account: None,
        producer_failure: None,
        temper_dir_fault: None,
        owner_ask: None,
        owner_signed: None,
        owner_words: None,
        direct_approvals: None,
        runner_ci: None,
        close_at: None,
        close_failures: None,
        close_refresh: None,
        report: Box::new([]),
        questions: change::Questions::default(),
        repairs: None,
        follows: None,
        follow_check: None,
        catch_up: None,
        close: None,
        merge_result: None,
        land: None,
        history: None,
    }
}

// The timer starts with the pending check's observation, not the change's creation.
fn checking_state(policy: &change_way::ChangeWay, task: u64, head: Commit, since: skein_lib::Wall) -> change::Change {
    let mut gates = List::uncapped();
    for (at, gate) in policy.gates.iter().enumerate() {
        gates.push(change_way::way_gate(change_way::way_gate_number(at), gate)).expect("one gate per way gate");
    }
    change::Change {
        early: change::Early::None,
        task,
        way: change::Way::Queue,
        state: change::State::Checking { head },
        ended_held: None,
        gates: gates.into_boxed(),
        clean: Box::new([]),
        gate_failures: Box::new([]),
        capped_reviews: Box::new([]),
        released: None,
        released_resolution: false,
        repairs: 0,
        resolutions: 0,
        updates: 0,
        stale: None,
        since,
        clock: None,
        ready_since: None,
        owns_turn: false,
        last_head: Some(head),
        last_checked: None,
        last_checked_by: None,
    }
}

fn deployment_charter(charter: Option<&change_way::WayCharter>) -> u32 {
    match charter {
        Some(change_way::WayCharter::Deployment(number)) => *number,
        Some(change_way::WayCharter::Project(_) | change_way::WayCharter::Composed { .. }) | None => 0,
    }
}

pub(super) fn destination<'a>(seed: &Seed, numbers: &'a Numbers, piece: &SeedPiece) -> &'a [u8] {
    if let Requester::Piece(parent) = &piece.requester
        && named_piece(seed, parent).expect("change parent exists").way.as_ref() == b"goal"
    {
        return numbers.branch(parent).expect("a goal destination exists");
    }
    &numbers.site().landing
}

fn origin(seed: &Seed, numbers: &Numbers, piece: &SeedPiece, change: &mut forge::ChangeRow, facts: &ForgedChange) {
    match &piece.requester {
        Requester::Chat(chat) if piece.way.as_ref() == b"land" => {
            let branch = numbers.workspace_branch(seed, chat, b'o');
            handed(change, branch, facts.head);
            change.person = Some(numbers.site().person);
            let policy = change.way_policy.as_mut().expect("land uses a change policy");
            policy.gates = Box::new([]);
            policy.producer = None;
            policy.producer_recipe = None;
            policy.way = Some(piece.way.clone());
            change.change.gates = Box::new([]);
            change.producing_charter = 0;
        }
        Requester::Piece(parent) if change.base != numbers.site().landing => {
            let goal = named_piece(seed, parent).expect("goal requester exists");
            in_goal(numbers, seed, goal, change);
        }
        Requester::Piece(_) | Requester::Chat(_) | Requester::Person | Requester::Triager => {}
    }
}

fn in_goal(numbers: &Numbers, seed: &Seed, goal: &SeedPiece, change: &mut forge::ChangeRow) {
    let task = numbers.get(&goal.name).task;
    change.goal = Some(task);
    change.goal_title = Some(goal.title.clone());
    let goal_from = forge::ChangeFrom { task, title: goal.title.clone() };
    let work = if let Requester::Piece(parent) = &goal.requester
        && let Some(milestone) = named_piece(seed, parent)
        && milestone.way.as_ref() == b"milestone"
    {
        let task = numbers.get(parent).task;
        change.milestone = Some(task);
        forge::WorkLanding {
            piece: forge::ChangeFrom { task, title: milestone.title.clone() },
            inside: Some(goal_from),
        }
    } else {
        forge::WorkLanding { piece: goal_from, inside: None }
    };
    change.person = Some(numbers.site().person);
    change.work = Some(work);
    let policy = change.way_policy.as_mut().expect("the goal uses a change policy");
    policy.gates = Box::new([]);
    change.change.gates = Box::new([]);
}

/// A handed change keeps its offer ref and commit as "Land this" starts one
/// (temper/docs/design/domain/forge/change/opened.md, 3.1). Its `source` stays
/// empty: that names a goal's prepared landing alone, whose writes go to its
/// source (temper/docs/design/domain/forge/goal-plan.md, 4), and the copy's refs
/// are its chat's.
fn handed(change: &mut forge::ChangeRow, branch: Box<[u8]>, head: Commit) {
    change.opened_source = Some(forge::ChangeSource { branch, at: Some(head), finish: None });
    change.kept = Some(head);
}

pub(super) fn landed(
    lay: &mut Laying,
    seed: &Seed,
    numbers: &Numbers,
    piece: &SeedPiece,
    row: &t::TaskRecord,
    forged: &Forged,
) -> t::TaskResult {
    let site = numbers.site();
    let facts = facts(forged, &piece.name);
    let branch = numbers.branch(&piece.name).expect("the landed change had a branch");
    let mut change = change_row(site, row, &piece.title, branch, facts);
    change.base = destination(seed, numbers, piece).into();
    origin(seed, numbers, piece, &mut change, facts);
    if let Some(goal) = change.goal {
        change.goal_branch_landing = Some(forge::GoalBranchLanding { goal, at: row.last_activity });
    }
    landed_change(lay, site, change, row, facts)
}

pub(super) fn settled(
    lay: &mut Laying,
    seed: &Seed,
    numbers: &Numbers,
    goal: &SeedPiece,
    row: &t::TaskRecord,
    base: &[u8],
    facts: &ForgedChange,
) -> t::TaskResult {
    let site = numbers.site();
    let branch = branch(row.root, b'c', row.number);
    let words: Box<[u8]> = Box::from(b"Nothing to settle.".as_slice());
    let mut change = change_row(site, row, &row.spec.words, &branch, facts);
    change.base = base.into();
    in_goal(numbers, seed, goal, &mut change);
    change.pull = None;
    change.change.last_head = None;
    change.result = forge::ChangeResult::empty();
    change.ending = Some(forge::Ending::NoChange);
    change.change.state = change::State::NoChange { words: words.clone() };
    change.close_at =
        Some(change::CloseAt { branch: facts.head, landing: facts.base, asked: true, refused: None, outdated: None });
    change.effect = change::EffectResult::None;
    save_change(lay, change);
    t::TaskResult::NoChange { raised: Box::new([]), words }
}

pub(super) fn goal_landing(
    lay: &mut Laying,
    seed: &Seed,
    numbers: &Numbers,
    goal: &SeedPiece,
    row: &t::TaskRecord,
    branch: &[u8],
    facts: &ForgedChange,
) -> t::TaskResult {
    let site = numbers.site();
    let mut change = change_row(site, row, &goal.title, branch, facts);
    in_goal(numbers, seed, goal, &mut change);
    // The closer lands the held goal branch, not a copy's pushed source.
    change.kept = Some(facts.head);
    landed_change(lay, site, change, row, facts)
}

fn landed_change(
    lay: &mut Laying,
    site: &Site,
    mut change: forge::ChangeRow,
    row: &t::TaskRecord,
    facts: &ForgedChange,
) -> t::TaskResult {
    let merge = facts.merge.expect("the forge merged a landed seed change");
    let since = row.last_activity;
    change.change.state = change::State::Landed { merge, since };
    change.ending = Some(forge::Ending::Landed);
    change.ci = Some(change::Ci { head: facts.head, status: change::Status::Passed });
    change.change.last_checked = Some(facts.head);
    lay.forge(forge::Stored::Landed { commit: merge, task: row.number });
    history::landed(lay, &change, merge, since);
    let number = Decimal::of(facts.pull);
    let digits = forge::commit_text(&merge);
    let words =
        concat(&[b"Landed: pull request #", number.as_bytes(), b" merged into ", &change.base, b" as ", &digits]);
    let t::Contract::Change { connector, kind, words: bound, .. } = row.contract else {
        unreachable!("landed procedures return a change")
    };
    assert_eq!(site.connector, connector, "a landed change names the deployment connector");
    let bound = skein_lib::usize_of(bound);
    let title = t::ChangeTitle::new(forge::text::fit(&change.title, bound, b"..."));
    save_change(lay, change);
    t::TaskResult::Change {
        raised: Box::new([]),
        connector,
        kind,
        resource: facts.pull,
        title,
        words: forge::text::fit(&words, bound, b"..."),
    }
}
