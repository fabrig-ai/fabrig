//! Task parts, work recipes, edges and opaque turns left by a laid arrival.
use super::{
    EndedNumbers, Forged, Laying, Numbered, Numbers, Site, Tree, connector, ended, jig, piece as named_piece, question,
    tree, triager,
};
use alloc::boxed::Box;
use core::cmp::Reverse;
use jig::tasks as t;
use skein_forge::api::Commit;
use skein_lib::{List, Wall, bytes::concat};
use temper_engine_domain_forge::{
    self as forge,
    playground_story::{
        ChatKind, Conversation, PieceState, Requester, Seed, SeedChat, SeedPiece, SeedResult, SeedTimes, SeedTriager,
    },
};
use temper_engine_domain_ways::{Resolved, work::titled_change_parameters};

pub(super) fn chat(lay: &mut Laying, seed: &Seed, numbers: &Numbers, chat: &SeedChat, forged: &Forged) {
    let site = numbers.site();
    let entry = numbers.get(&chat.name);
    let shape = match chat.kind {
        ChatKind::AskTemper => ask_shape(site),
        ChatKind::Copy => {
            let copy = resolved(site, b"chat");
            let shape = recipe_shape(copy.recipes.named(&copy.start).expect("stock copy start"));
            work(lay, site, entry.task, copy);
            shape
        }
    };
    let mut row = task(
        site,
        entry.task,
        shape,
        Member {
            words: chat.words.clone(),
            times: chat.times,
            parameters: Box::new([]),
            spend: None,
            requester: t::Party::Person(site.person),
            tree: Tree { root: entry.task, depth: 0 },
        },
        lay,
    );
    topology(&mut row, seed, numbers, &chat.name);
    turns(lay, &mut row, entry, &chat.conversation, site);
    match chat.kind {
        ChatKind::Copy => connector::copy(lay, &mut row, seed, numbers, chat, forged),
        ChatKind::AskTemper => {}
    }
    question::inbox(lay, &mut row, seed, numbers);
    live(lay, row);
}

pub(super) fn triager(
    lay: &mut Laying,
    seed: &Seed,
    numbers: &Numbers,
    role: &SeedTriager,
    file: temper_protocol_temper_dir::RoleFile,
) {
    let site = numbers.site();
    let entry = numbers.get(&role.name);
    let standing = site.triager.as_ref().expect("the deployment supplies the Triager's template, wake policy and pool");
    let template = &standing.template;
    let mut row = task(
        site,
        entry.task,
        Shape {
            executor: t::Executor::Agent { charter: crate::playground::person::STANDING_CHARTER },
            recipe: None,
            label: template.label,
            flags: template.flags,
            tracked: template.tracked,
            wake: standing.wake,
            contract: template.contract.clone(),
            llm: template.llm.clone(),
        },
        Member {
            words: file.spec,
            times: role.times,
            parameters: Box::new([]),
            spend: Some(file.budget),
            requester: t::Party::Person(site.person),
            tree: Tree { root: entry.task, depth: 0 },
        },
        lay,
    );
    row.name = Some(file.name);
    row.charters = triager::REVISION;
    row.authority.delegation.depth =
        row.authority.delegation.depth.saturating_sub(template.shallower.saturating_sub(1));
    row.authority.budget.deadline = None;
    let created = row.created_at;
    let agent = row.agent_mut().expect("the Triager is an agent");
    agent.scope = Some(t::CharterRef::Project(file.charter));
    if let Some(cadence) = file.cadence.or(template.cadence) {
        agent.cadence = Some(t::CadenceState { cadence, last_turn: created });
    }
    row.funder = triager::fund(lay, site, standing, row.numbers.budget);
    topology(&mut row, seed, numbers, &role.name);
    row.numbers.reserved = triager::reserved(seed, site.authority.budget.spend);
    turns(lay, &mut row, entry, &role.conversation, site);
    let attempt = entry.attempt.expect("the Triager's park has a run number");
    if role.conversation.is_empty() {
        parked_run(lay, &mut row, attempt, None, site);
    }
    row.settings.run = Some(site.settings);
    let last = row.last_activity;
    let agent = row.agent_mut().expect("the Triager is an agent");
    agent.run.reasons = t::Reasons::EMPTY;
    if !row.delegates.is_empty() {
        row.agent_mut().expect("the Triager is an agent").session =
            Some(t::Session { first: attempt, reasons: t::Reasons::FIRST, last });
    }
    triager::now(lay, &mut row, entry, &role.now);
    activity(
        lay,
        &mut row,
        last,
        t::Line::RunEnded { attempt, end: t::EndKind::Parked, spent: 0, bound: None, cut: Box::new([]) },
    );
    live_rows(lay, row);
}

#[expect(clippy::too_many_lines, reason = "the seed entry selects the task record and its companion rows together")]
pub(super) fn piece(lay: &mut Laying, seed: &Seed, numbers: &Numbers, piece: &SeedPiece, forged: &Forged) {
    let site = numbers.site();
    let entry = numbers.get(&piece.name);
    let requester = match &piece.requester {
        Requester::Person => t::Party::Person(site.person),
        Requester::Chat(_) if piece.way.as_ref() == b"land" => t::Party::Person(site.person),
        Requester::Chat(name) | Requester::Piece(name) => t::Party::Task(numbers.get(name).task),
        Requester::Triager => t::Party::Task(numbers.triager(seed)),
    };
    let way = match &piece.requester {
        Requester::Piece(parent) => {
            let parent = named_piece(seed, parent).expect("a piece requester exists");
            resolved(site, &parent.way)
        }
        Requester::Chat(_) | Requester::Person | Requester::Triager => resolved(site, &piece.way),
    };
    let recipe = way.recipes.named(&piece.way).expect("the kept way names the piece's recipe");
    let shape = recipe_shape(recipe);
    let parameters = match piece.state {
        PieceState::Checking { .. } | PieceState::Landed { .. } if is_change(piece) => titled_change_parameters(
            [
                t::Parameter::Resource { name: 1, connector: site.connector, resource: tag(site) },
                t::Parameter::Bytes { name: 2, value: connector::destination(seed, numbers, piece).into() },
            ],
            Some(piece.title.clone()),
            recipe,
        ),
        PieceState::Asking { .. }
        | PieceState::Waiting
        | PieceState::Running
        | PieceState::Ended { .. }
        | PieceState::Landed { .. } => Box::new([]),
        PieceState::Checking { .. } => unreachable!("only changes check"),
    };
    let words = if piece.words.is_empty() || piece.words == piece.title {
        piece.title.clone()
    } else {
        concat(&[&piece.title, b"\n\n", &piece.words])
    };
    let mut row = task(
        site,
        entry.task,
        shape,
        Member {
            words,
            times: piece.times,
            parameters,
            spend: piece.spend,
            requester,
            tree: tree(seed, numbers, &piece.name),
        },
        lay,
    );
    topology(&mut row, seed, numbers, &piece.name);
    piece_work(lay, &mut row, seed, numbers, piece, way);
    let mut after = List::uncapped();
    let mut waiting = List::uncapped();
    for name in &piece.after {
        let task = numbers.get(name).task;
        after.push(task).expect("one dependency per after name");
        if !is_ended(named_piece(seed, name).expect("seed dependency")) {
            waiting.push(task).expect("one wait per live dependency");
        }
    }
    row.dependencies = after.into_boxed();
    row.waiting_on = waiting.into_boxed();
    match &piece.state {
        PieceState::Ended { result } => {
            let result = agent_result(site, &row, piece, result);
            ended::save(
                lay,
                row,
                entry.result_position.expect("ended result"),
                result,
                entry.attempt,
                &piece.conversation,
                site,
            );
            return;
        }
        PieceState::Landed { report, .. } => {
            let result = if piece.way.as_ref() == b"goal" {
                ended::goal(lay, seed, numbers, piece, &mut row, forged, report.as_deref().expect("landed goal report"))
            } else {
                connector::landed(lay, seed, numbers, piece, &row, forged)
            };
            ended::save(
                lay,
                row,
                entry.result_position.expect("landed result"),
                result,
                entry.attempt,
                &piece.conversation,
                site,
            );
            return;
        }
        PieceState::Asking { .. } | PieceState::Waiting | PieceState::Running | PieceState::Checking { .. } => {}
    }
    match requester {
        t::Party::Task(requester) => lay.task(t::Stored::Delegate(t::Edge { requester, task: entry.task })),
        t::Party::Person(_) | t::Party::Deployment { .. } => {}
    }
    turns(lay, &mut row, entry, &piece.conversation, site);
    match &piece.state {
        PieceState::Asking { .. } => {
            connector::goal(lay, site, &mut row, main_after_landings(seed, numbers, forged));
            question::ask(lay, &mut row, seed, numbers, piece);
        }
        PieceState::Waiting => {
            row.phase = t::Phase::Waiting;
            row.holds_taken = false;
            row.holdings = connector::goal_holdings(site, &row);
        }
        PieceState::Running => {
            let by = match row.requester {
                t::Party::Task(task) => task,
                t::Party::Person(_) | t::Party::Deployment { .. } => row.number,
            };
            let at = row.last_activity;
            row.procedure_mut().expect("a running milestone is a gathering").concluded = Some(t::Concluded { by, at });
            let count = u32::try_from(row.delegates.len())
                .expect("bounded milestone goals")
                .checked_add(ended_goals(seed, &piece.name))
                .expect("all milestone goals fit");
            let recipe = recipe.gathers.clone().expect("the milestone gathers a goal recipe");
            row.recipe_counts = Box::new([t::RecipeCount { recipe, made: count }]);
            row.numbers.reserved = reserved(seed, &piece.name);
            lay.forge(forge::Stored::Milestone(forge::MilestoneRow {
                project: row.project,
                task: row.number,
                name: piece.title.clone(),
                last_landing: ended::last_landing(lay, seed, numbers, &piece.name),
                ended: None,
            }));
        }
        PieceState::Checking { .. } => connector::checking(lay, &mut row, seed, numbers, piece, forged),
        PieceState::Landed { .. } | PieceState::Ended { .. } => unreachable!("only live pieces are laid here"),
    }
    live(lay, row);
}

fn main_after_landings(seed: &Seed, numbers: &Numbers, forged: &Forged) -> Commit {
    let mut latest = None;
    for piece in &seed.pieces {
        let PieceState::Landed { .. } = piece.state else { continue };
        let goal = piece.way.as_ref() == b"goal";
        if !goal && connector::destination(seed, numbers, piece) != numbers.site().landing.as_ref() {
            continue;
        }
        // Match the forge's landing order: at a tie, goal closings follow
        // changes, and later entries of the same kind come last.
        let order = (Reverse(piece.times.activity), goal);
        if let Some((previous, _)) = latest
            && order < previous
        {
            continue;
        }
        latest = Some((order, &piece.name));
    }
    match latest {
        Some((_, name)) => connector::facts(forged, name).merge.expect("a landed piece has a merge"),
        None => forged.home,
    }
}

fn piece_work(
    lay: &mut Laying,
    row: &mut t::TaskRecord,
    seed: &Seed,
    numbers: &Numbers,
    piece: &SeedPiece,
    way: &Resolved,
) {
    match &piece.requester {
        Requester::Piece(parent) => {
            row.work = work_root(seed, numbers, piece);
            row.funder = t::Funder::Task(numbers.get(parent).task);
            return;
        }
        Requester::Triager => row.funder = t::Funder::Task(numbers.triager(seed)),
        Requester::Person | Requester::Chat(_) => {}
    }
    if is_ended(piece) {
        row.kept_recipes = Some(Box::new(way.recipes.names()));
    } else {
        work(lay, numbers.site(), row.number, way);
    }
}

pub(super) fn tag(site: &Site) -> u64 {
    let repository = site.repository;
    forge::tag(repository.forge, repository.repository)
}

pub(super) fn resolved<'a>(site: &'a Site, name: &[u8]) -> &'a Resolved {
    for way in &site.ways {
        if way.recipes.name.as_ref() == name {
            return way;
        }
    }
    unreachable!("every seed way is supplied by the kept project")
}

fn work(lay: &mut Laying, site: &Site, number: u64, way: &Resolved) {
    lay.task(t::Stored::Work(Box::new(t::WorkRecord {
        root: number,
        project: site.project,
        charters: site.charters,
        start: way.start.clone(),
        recipes: Box::new(way.recipes.clone()),
    })));
}

fn reserved(seed: &Seed, name: &[u8]) -> u64 {
    let mut reserved = 0_u64;
    for piece in &seed.pieces {
        match &piece.requester {
            Requester::Piece(parent) if parent.as_ref() == name && !is_ended(piece) => {
                reserved = reserved
                    .checked_add(piece.spend.expect("the seeded goal's allotment is given"))
                    .expect("the milestone covers its given allotments");
            }
            Requester::Person | Requester::Chat(_) | Requester::Piece(_) | Requester::Triager => {}
        }
    }
    reserved
}

pub(super) const fn is_ended(piece: &SeedPiece) -> bool {
    match piece.state {
        PieceState::Landed { .. } | PieceState::Ended { .. } => true,
        PieceState::Asking { .. } | PieceState::Waiting | PieceState::Running | PieceState::Checking { .. } => false,
    }
}

fn is_change(piece: &SeedPiece) -> bool {
    piece.way.as_ref() == b"change" || piece.way.as_ref() == b"land"
}

fn agent_result(site: &Site, row: &t::TaskRecord, piece: &SeedPiece, result: &SeedResult) -> t::TaskResult {
    match result {
        SeedResult::Change => {
            let t::Contract::Change { connector, kind, .. } = row.contract else {
                unreachable!("a seeded producer has a change contract");
            };
            t::TaskResult::Change {
                raised: Box::new([]),
                connector,
                kind,
                resource: tag(site),
                title: t::ChangeTitle::new(piece.title.clone()),
                words: piece.words.clone(),
            }
        }
        SeedResult::Approved { words } => t::TaskResult::Verdict {
            raised: Box::new([]),
            code: 1, // The stock review verdict: approve.
            fields: Box::new([]),
            words: words.clone(),
        },
    }
}

fn work_root(seed: &Seed, numbers: &Numbers, piece: &SeedPiece) -> u64 {
    let mut current = piece;
    for _ in &seed.pieces {
        let Requester::Piece(parent) = &current.requester else { return numbers.get(&current.name).task };
        current = named_piece(seed, parent).expect("piece parent");
    }
    unreachable!("seed requesters form a tree")
}

fn ended_goals(seed: &Seed, name: &[u8]) -> u32 {
    let mut count = 0_u32;
    for piece in &seed.pieces {
        if parent(seed, piece) == Some(name) && is_ended(piece) {
            count = count.checked_add(1).expect("all milestone goals fit");
        }
    }
    count
}

fn topology(row: &mut t::TaskRecord, seed: &Seed, numbers: &Numbers, name: &[u8]) {
    let mut children = List::uncapped();
    for piece in &seed.pieces {
        let ended = is_ended(piece);
        if parent(seed, piece) == Some(name) {
            if ended {
                // These seed children are joined work, not a gathering's own closer.
                row.ended_delegates.done = row.ended_delegates.done.saturating_add(1);
            } else {
                children.push(numbers.get(&piece.name).task).expect("one edge per direct child");
            }
        }
        let made = if numbers.get(&piece.name).closer.is_some() { 4 } else { 1 };
        let mut ancestor = parent(seed, piece);
        for _ in &seed.pieces {
            let Some(found) = ancestor else { break };
            if found == name {
                row.made = row.made.checked_add(made).expect("the seed's subtree size fits");
                if ended {
                    row.ended_below.done = row.ended_below.done.saturating_add(made);
                }
                break;
            }
            ancestor = match named_piece(seed, found) {
                Some(found) => parent(seed, found),
                None => None,
            };
        }
    }
    if numbers.get(name).closer.is_some() {
        row.made = row.made.checked_add(3).expect("room for the closer chain");
        row.ended_below.done = row.ended_below.done.saturating_add(3);
        row.ended_delegates.done = row.ended_delegates.done.saturating_add(1);
    }
    row.delegates = children.into_boxed();
}

fn parent<'a>(seed: &'a Seed, piece: &'a SeedPiece) -> Option<&'a [u8]> {
    match &piece.requester {
        Requester::Chat(_) if piece.way.as_ref() == b"land" => None,
        Requester::Person => None,
        Requester::Chat(name) | Requester::Piece(name) => Some(name),
        Requester::Triager => Some(&seed.triager.as_ref().expect("the seed names its Triager").name),
    }
}

pub(super) fn card(
    lay: &mut Laying,
    chat: &t::TaskRecord,
    site: &Site,
    number: u64,
    link: t::CardLink,
    words: Box<[u8]>,
    offset: skein_lib::Duration,
) {
    let mut row = task(
        site,
        number,
        Shape {
            executor: t::Executor::Person(t::PersonAddress::Person(site.person)),
            recipe: None,
            label: 0,
            flags: t::Flags::PLAIN,
            tracked: None,
            wake: t::WakePolicy::DEFAULT,
            contract: t::Contract::Report { words: 4096 },
            llm: None,
        },
        Member {
            words,
            times: SeedTimes { created: offset, activity: offset },
            parameters: Box::new([]),
            spend: Some(0),
            requester: t::Party::Task(chat.number),
            tree: Tree { root: chat.root, depth: chat.depth.checked_add(1).expect("bounded card depth") },
        },
        lay,
    );
    row.work = chat.work;
    row.application_delegate = true;
    row.card = Some(link);
    row.funder = t::Funder::Task(chat.number);
    row.authority = t::Authority {
        tools: t::Tools(0),
        models: t::Models::NONE,
        grants: Box::new([]),
        delegation: t::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
        budget: t::Budget { spend: 0, deadline: chat.authority.budget.deadline },
        notes: t::Scopes(0),
        note_resources: Box::new([]),
    };
    row.phase = t::Phase::Active(t::Active::Due);
    let since = row.created_at;
    let stall = site.limits.person_stall;
    row.person_mut().expect("card executes by person").person_wait = Some(t::PersonWait {
        since,
        stall,
        deadline: Wall::from_nanos(since.as_nanos().saturating_add(stall.as_nanos())),
        notice: None,
        offer: None,
    });
    lay.task(t::Stored::Delegate(t::Edge { requester: chat.number, task: number }));
    live_rows(lay, row);
}

fn live(lay: &mut Laying, row: t::TaskRecord) {
    match row.funder {
        t::Funder::Task(_) => {}
        t::Funder::Pool { .. } | t::Funder::Period { .. } | t::Funder::Recurring { .. } => {
            lay.reserved = lay.reserved.checked_add(row.numbers.budget).expect("the seed allotments fit");
        }
    }
    live_rows(lay, row);
}

fn live_rows(lay: &mut Laying, row: t::TaskRecord) {
    lay.task(row.live_cold());
    lay.task(t::Stored::Live(Box::new(row)));
}

struct Shape {
    executor: t::Executor,
    recipe: Option<t::RecipeName>,
    label: u32,
    flags: t::Flags,
    tracked: Option<u32>,
    wake: t::WakePolicy,
    contract: t::Contract,
    llm: Option<t::LlmChoice>,
}

fn ask_shape(site: &Site) -> Shape {
    let ask = &site.ask;
    let jig_domain_contract::ops::party::TemplateExecutor::Charter(charter) = ask.executor else {
        unreachable!("Ask temper has a configured charter");
    };
    Shape {
        executor: t::Executor::Agent { charter },
        recipe: None,
        label: ask.label,
        flags: ask.flags,
        tracked: ask.tracked,
        wake: t::WakePolicy::DEFAULT,
        contract: ask.contract.clone(),
        llm: ask.llm.clone(),
    }
}

fn recipe_shape(recipe: &t::Recipe) -> Shape {
    use t::{RecipeCharter, RecipeExecutor as Executor};
    let shape = &recipe.template;
    let executor = match &shape.executor {
        Executor::Agent(RecipeCharter::Deployment(charter)) => t::Executor::Agent { charter: *charter },
        Executor::Procedure { connector, code } => t::Executor::Procedure { connector: *connector, code: *code },
        Executor::Agent(RecipeCharter::Project(_) | RecipeCharter::Composed) | Executor::Person(_) => {
            unreachable!("the playground's prepared way has a deployment charter or a procedure")
        }
    };
    Shape {
        executor,
        recipe: Some(recipe.name.clone()),
        label: shape.label,
        flags: shape.flags,
        tracked: shape.tracked,
        wake: shape.wake.unwrap_or(t::WakePolicy::DEFAULT),
        contract: shape.contract.clone(),
        llm: shape.llm.clone(),
    }
}

struct Member {
    words: Box<[u8]>,
    times: SeedTimes,
    parameters: Box<[t::Parameter]>,
    spend: Option<u64>,
    requester: t::Party,
    tree: Tree,
}

/// The closer and its changes inherit work but are not recipe members.
pub(super) struct Procedure {
    pub executor: t::Executor,
    pub words: Box<[u8]>,
    pub contract: t::Contract,
    pub spend: u64,
    pub times: SeedTimes,
}

pub(super) fn procedure(
    lay: &Laying,
    parent: &t::TaskRecord,
    entry: &EndedNumbers,
    procedure: Procedure,
    site: &Site,
) -> t::TaskRecord {
    let shape = Shape {
        executor: procedure.executor,
        recipe: None,
        label: 0,
        flags: t::Flags::PLAIN,
        tracked: None,
        wake: t::WakePolicy::DEFAULT,
        contract: procedure.contract,
        llm: None,
    };
    let member = Member {
        words: procedure.words,
        times: procedure.times,
        parameters: Box::new([]),
        spend: Some(procedure.spend),
        requester: t::Party::Task(parent.number),
        tree: Tree { root: parent.root, depth: parent.depth.checked_add(1).expect("closer depth fits") },
    };
    let mut row = task(site, entry.task, shape, member, lay);
    row.work = parent.work;
    row.funder = t::Funder::Task(parent.number);
    row.authority.delegation.depth = parent.authority.delegation.depth.saturating_sub(1);
    row
}

fn task(site: &Site, number: u64, shape: Shape, member: Member, lay: &Laying) -> t::TaskRecord {
    let created = lay.before(member.times.created);
    let at = lay.before(member.times.activity);
    let mut authority = site.authority.clone();
    authority.budget.spend = member.spend.unwrap_or(authority.budget.spend);
    let budget = authority.budget.spend;
    let mut part = t::ExecutorPart::new(shape.executor);
    match &mut part {
        t::ExecutorPart::Agent(agent) => agent.llm = shape.llm,
        t::ExecutorPart::Procedure(_) | t::ExecutorPart::Person(_) | t::ExecutorPart::Job(_) => {}
    }
    t::TaskRecord {
        wake_mark: false,
        name: None,
        work: if shape.recipe.is_some() { number } else { 0 },
        recipe: shape.recipe,
        kept_recipes: None,
        recipe_counts: Box::new([]),
        application_delegate: false,
        card: None,
        closer: None,
        purpose: t::TaskPurpose::Ordinary,
        placed: None,
        settings: t::SettingsRevision { task: site.settings, run: None },
        charters: site.charters,
        label: shape.label,
        flags: shape.flags,
        last_activity: at,
        ended_below: t::Endings::ZERO,
        ended_delegates: t::Endings::ZERO,
        ordinary_endings: None,
        timeline: None,
        question_lines: Box::new([]),
        hold: 0,
        proposal_rows: Box::new([]),
        grace: None,
        created_at: created,
        changed: at,
        phase_since: at,
        held_since: None,
        ended_at: None,
        revision: 0,
        revisions: t::Revisions { hold: 0, spec: 0, person: 0 },
        milestone: 0,
        activity: 0,
        due_reason: t::Why::Made,
        result_position: 0,
        escalation: t::Escalation::Unheld { revision: 0 },
        proposal: None,
        number,
        project: site.project,
        requester: member.requester,
        root: member.tree.root,
        depth: member.tree.depth,
        part,
        tracked: shape.tracked,
        spec: t::Spec {
            job: None,
            words: member.words,
            parameters: member.parameters,
            inputs: Box::new([]),
            asks: false,
        },
        contract: shape.contract,
        authority,
        numbers: t::Numbers { budget, spent: 0, spent_below: 0, reserved: 0 },
        funder: site.funding.funder,
        dependencies: Box::new([]),
        added: Box::new([]),
        waiting_on: Box::new([]),
        holdings: Box::new([]),
        holds_taken: true,
        hold_wait_since: None,
        hold_bound_since: None,
        delegates: Box::new([]),
        references: Box::new([]),
        questions: Box::new([]),
        notice_credits: Box::new([]),
        subscriptions: Box::new([]),
        wake: shape.wake,
        last_message: 0,
        inbox: Box::new([]),
        made: 1,
        attempt: 0,
        phase: t::Phase::Active(t::Active::Idle),
        asked_requester: false,
    }
}

fn turns(lay: &mut Laying, row: &mut t::TaskRecord, entry: &Numbered, conversation: &Conversation, site: &Site) {
    if !conversation.is_empty() {
        let attempt = entry.attempt.expect("a seed conversation belongs to a numbered run");
        write_run(lay, row, attempt, conversation, site, t::End::Parked);
    }
}

pub(super) fn write_run(
    lay: &mut Laying,
    row: &mut t::TaskRecord,
    attempt: u64,
    conversation: &Conversation,
    site: &Site,
    end: t::End,
) {
    let inbox_messages = site.limits.inbox_messages;
    row.attempt = attempt;
    let mut turn = 0_u32;
    let task = row.number;
    let at = row.last_activity;
    let count = u32::try_from(conversation.len()).expect("the seed's conversation fits the turn counter");
    let mut replies = List::with_capacity(inbox_messages.min(count));
    for transcript in conversation {
        turn = turn.checked_add(1).expect("the seed's turns fit the task counter");
        lay.core(jig::CoreRecord::Turn(jig::TurnRecord {
            opens_window: turn == 1,
            task,
            attempt,
            turn,
            spent: 0,
            read: None,
            at,
            transcript: transcript.clone(),
        }));
        let reply = u64::from(turn);
        let activity = activity(lay, row, at, t::Line::Turn { reply, attempt, turn, read: None });
        if turn > count.saturating_sub(inbox_messages) {
            replies.push(t::ReplyHint { number: reply, activity, attempt, turn, at }).expect("bounded recent replies");
        }
    }
    if end == t::End::Parked {
        parked_run(lay, row, attempt, Some(turn), site);
    } else {
        lay.core(jig::CoreRecord::Terminal(jig::TerminalRecord { task, attempt, cumulative: 0, end }));
        let end = t::EndKind::Finished;
        activity(
            lay,
            row,
            at,
            t::Line::RunEnded { attempt, end: end.clone(), spent: 0, bound: None, cut: Box::new([]) },
        );
        lay.task(t::Stored::Attempt(t::AttemptRow {
            task,
            attempt,
            claimed: Some(row.created_at),
            started: Some(row.created_at),
            ended: Some(at),
            end: Some(end),
            phases: Some(turn),
            sources: None,
        }));
    }
    let agent = row.agent_mut().expect("a seed conversation belongs to an agent");
    agent.turn = turn;
    agent.ever_turned = turn != 0;
    if turn != 0 {
        agent.run.last_answer = Some(attempt);
    }
    agent.last_reply = u64::from(turn);
    agent.replies = replies.into_boxed();
}

fn parked_run(lay: &mut Laying, row: &mut t::TaskRecord, attempt: u64, turn: Option<u32>, site: &Site) {
    let task = row.number;
    row.attempt = attempt;
    row.run_mut().expect("a parked run belongs to an agent").last_answer = Some(attempt);
    let terminal = jig::TerminalRecord { task, attempt, cumulative: 0, end: t::End::Parked };
    let mut proof = jig::RunProof::claimed(task, attempt, attempt, None, jig::fleet::HostKind::Worker);
    proof.endpoint = Some(site.transcript_endpoint);
    if let Some(turn) = turn {
        proof.window = Some(jig::CurrentWindow { attempt, turn: 1, closed: false });
        proof.turn = Some(jig::TurnProof { turn, cumulative: 0, read: None });
    }
    proof.terminal = Some(Box::new(terminal.clone()));
    lay.core(jig::CoreRecord::RunProof(proof));
    lay.core(jig::CoreRecord::Terminal(terminal));
}

pub(super) fn activity(lay: &mut Laying, row: &mut t::TaskRecord, at: Wall, line: t::Line) -> u64 {
    row.activity = row.activity.checked_add(1).expect("seed task activity fits");
    lay.task(t::Stored::Activity(t::ActivityLine { task: row.number, position: row.activity, at, line }));
    row.activity
}
