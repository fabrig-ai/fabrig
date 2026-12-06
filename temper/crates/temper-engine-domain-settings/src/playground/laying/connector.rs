//! The bases that explain the forge's branches and in-flight work to a fresh reader.
use super::{Forged, ForgedChange, Laying, Numbers, Site, branch, tasks::tag};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::tasks as t;
use skein_forge::api::{self, Commit};
use skein_lib::List;
use temper_engine_domain_forge::{
    self as forge, change_way,
    playground_story::{Requester, Seed, SeedChat, SeedPiece},
    writes,
};
use temper_engine_domain_forge_change as change;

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
    base: Commit,
) {
    let site = numbers.site();
    let copy = branch(row.root, b'p', row.number);
    let offer = branch(row.root, b'o', row.number);
    let run = branch(row.root, b'r', row.number);
    let copy = owned(lay, site, row.number, &copy, Some(base));
    let offer = owned(lay, site, row.number, &offer, Some(base));
    let run = owned(lay, site, row.number, &run, None);
    row.holdings = Box::new([holding(site, &copy), holding(site, &offer), holding(site, &run)]);
    lay.forge(forge::Stored::Names { task: row.number, resources: Box::new([copy, offer]) });
    let mut state = forge::CopyRecord::new(row.number, tag(site), base);
    if let Some(offer) = &chat.offer {
        let accepted = if offer.accepted { Some(accepted(seed, numbers, chat)) } else { None };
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
            landing: None,
            kept_at: row.last_activity,
            goals: goals.into_boxed(),
            documents: None,
            number: numbers.offer(&chat.name).expect("the copy's offer has a number"),
            commit: base,
            base,
            finish: forge::FinishHook::None,
            title: offer.title.clone(),
            body: offer.words.clone(),
            repairs: None,
            state: match accepted {
                Some(task) => forge::CopyOfferState::Started { task },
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
        match accepted {
            Some(_) => state.offers = Box::new([forge::CopyExitOffer { offer, saves_after: 0 }]),
            None => state.offer = Some(offer),
        }
    }
    lay.forge(forge::Stored::Copy(Box::new(state)));
}

fn accepted(seed: &Seed, numbers: &Numbers, chat: &SeedChat) -> u64 {
    for piece in &seed.pieces {
        match &piece.requester {
            Requester::Chat(parent) if parent == &chat.name => return numbers.get(&piece.name).task,
            Requester::Chat(_) | Requester::Person | Requester::Piece(_) | Requester::Triager => {}
        }
    }
    unreachable!("the accepted offer names a piece requested by this chat")
}

pub(super) fn checking(
    lay: &mut Laying,
    row: &mut t::TaskRecord,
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
    let base = &site.landing;
    head(
        lay,
        name.clone(),
        facts.head,
        Box::new([
            writes::Operation::Push { before: Some(facts.base), after: facts.head },
            writes::Operation::Open { pull: Some(facts.pull), base: base.clone(), head: facts.head },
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
    let change = change_row(site, row, piece, branch, facts);
    let (cold, hot) = change.split();
    lay.forge(forge::Stored::ChangeCold(Box::new(cold)));
    lay.forge(forge::Stored::ChangeHot(Box::new(hot)));
}

fn facts<'a>(forged: &'a Forged, name: &[u8]) -> &'a ForgedChange {
    for entry in &forged.changes {
        if entry.name.as_ref() == name {
            return entry;
        }
    }
    unreachable!("the forge built a head and pull for the checking change")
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

fn change_row(
    site: &Site,
    row: &t::TaskRecord,
    piece: &SeedPiece,
    branch: &[u8],
    facts: &ForgedChange,
) -> forge::ChangeRow {
    let policy = site.checking.as_ref().expect("the checking way was prepared");
    let task = row.number;
    let head = facts.head;
    let mut result = forge::ChangeResult::empty();
    result.head = Some(head);
    forge::ChangeRow {
        work: Some(forge::WorkLanding { piece: forge::ChangeFrom { task, title: piece.title.clone() }, inside: None }),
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
        result,
        task,
        repository: site.repository,
        branch: Box::from(branch),
        base: site.landing.clone(),
        title: piece.title.clone(),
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
