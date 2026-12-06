//! Task parts, work recipes, edges and opaque turns left by a laid arrival.
use super::{
    Forged, Laying, Numbered, Numbers, Site, Tree, connector, jig, piece as named_piece, question, tree, triager,
};
use crate::playground::person;
use alloc::boxed::Box;
use jig::tasks as t;
use skein_forge::api::Commit;
use skein_lib::{List, Wall, bytes::concat};
use temper_engine_domain_forge::{
    self as forge,
    playground_story::{
        ChatKind, Conversation, PieceState, Requester, Seed, SeedChat, SeedPiece, SeedTimes, SeedTriager,
    },
};
use temper_engine_domain_ways::{Resolved, work::titled_change_parameters};

pub(super) fn chat(lay: &mut Laying, seed: &Seed, numbers: &Numbers, chat: &SeedChat, base: Commit) {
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
        entry,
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
    question::inbox(lay, &mut row, seed, numbers, &chat.name);
    match chat.kind {
        ChatKind::Copy => connector::copy(lay, &mut row, seed, numbers, chat, base),
        ChatKind::AskTemper => {}
    }
    live(lay, row);
}

pub(super) fn triager(lay: &mut Laying, seed: &Seed, numbers: &Numbers, role: &SeedTriager) {
    let site = numbers.site();
    let entry = numbers.get(&role.name);
    let standing = site.triager.as_ref().expect("the deployment supplies the Triager's template, wake policy and pool");
    let member = person::template_delegate(
        site.authority.clone(),
        &standing.template,
        person::Shape::Triager,
        role.words.clone(),
    )
    .expect("a standing Triager uses the role template and grants change");
    let mut row = task(
        site,
        entry,
        Shape {
            executor: member.executor,
            recipe: None,
            label: member.label,
            flags: member.flags,
            tracked: member.tracked,
            wake: standing.wake,
            contract: member.contract,
            llm: member.llm,
        },
        Member {
            words: member.spec.words,
            times: role.times,
            parameters: member.spec.parameters,
            spend: Some(member.authority.budget.spend),
            requester: t::Party::Person(site.person),
            tree: Tree { root: entry.task, depth: 0 },
        },
        lay,
    );
    row.authority = member.authority;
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

pub(super) fn piece(lay: &mut Laying, seed: &Seed, numbers: &Numbers, piece: &SeedPiece, forged: &Forged) {
    let site = numbers.site();
    let entry = numbers.get(&piece.name);
    let requester = match &piece.requester {
        Requester::Person => t::Party::Person(site.person),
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
        PieceState::Checking { .. } => titled_change_parameters(
            [
                t::Parameter::Resource { name: 1, connector: site.connector, resource: tag(site) },
                t::Parameter::Bytes { name: 2, value: site.landing.clone() },
            ],
            Some(piece.title.clone()),
            recipe,
        ),
        PieceState::Asking { .. } | PieceState::Waiting | PieceState::Running => Box::new([]),
        PieceState::Landed { .. } | PieceState::Ended { .. } => unreachable!("only live pieces are laid here"),
    };
    let words = if piece.words.is_empty() || piece.words == piece.title {
        piece.title.clone()
    } else {
        concat(&[&piece.title, b"\n\n", &piece.words])
    };
    let mut row = task(
        site,
        entry,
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
    turns(lay, &mut row, entry, &piece.conversation, site);
    let mut after = List::uncapped();
    for name in &piece.after {
        after.push(numbers.get(name).task).expect("one dependency per after name");
    }
    row.dependencies = after.into_boxed();
    row.waiting_on.clone_from(&row.dependencies);
    match &piece.state {
        PieceState::Asking { question: words, choices } => {
            connector::goal(lay, site, &mut row, forged.home);
            question::ask(lay, &mut row, seed, numbers, piece, words, choices);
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
            let count = u32::try_from(row.delegates.len()).expect("bounded milestone goals");
            let recipe = recipe.gathers.clone().expect("the milestone gathers a goal recipe");
            row.recipe_counts = Box::new([t::RecipeCount { recipe, made: count }]);
            row.numbers.reserved = reserved(seed, &piece.name);
            lay.forge(forge::Stored::Milestone(forge::MilestoneRow {
                project: row.project,
                task: row.number,
                name: piece.title.clone(),
                last_landing: None,
                ended: None,
            }));
        }
        PieceState::Checking { .. } => connector::checking(lay, &mut row, numbers, piece, forged),
        PieceState::Landed { .. } | PieceState::Ended { .. } => unreachable!("only live pieces are laid here"),
    }
    live(lay, row);
}

fn piece_work(
    lay: &mut Laying,
    row: &mut t::TaskRecord,
    seed: &Seed,
    numbers: &Numbers,
    piece: &SeedPiece,
    way: &Resolved,
) {
    let site = numbers.site();
    match &piece.requester {
        Requester::Piece(parent) => {
            row.work = numbers.get(parent).task;
            row.funder = t::Funder::Task(row.work);
        }
        Requester::Triager => {
            row.funder = t::Funder::Task(numbers.triager(seed));
            work(lay, site, row.number, way);
        }
        Requester::Person | Requester::Chat(_) => work(lay, site, row.number, way),
    }
    match row.requester {
        t::Party::Task(requester) => lay.task(t::Stored::Delegate(t::Edge { requester, task: row.number })),
        t::Party::Person(_) | t::Party::Deployment { .. } => {}
    }
}

pub(super) fn tag(site: &Site) -> u64 {
    let repository = site.repository;
    forge::tag(repository.forge, repository.repository)
}

fn resolved<'a>(site: &'a Site, name: &[u8]) -> &'a Resolved {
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
            Requester::Piece(parent) if parent.as_ref() == name => {
                reserved = reserved
                    .checked_add(piece.spend.expect("the seeded goal's allotment is given"))
                    .expect("the milestone covers its given allotments");
            }
            Requester::Person | Requester::Chat(_) | Requester::Piece(_) | Requester::Triager => {}
        }
    }
    reserved
}

fn topology(row: &mut t::TaskRecord, seed: &Seed, numbers: &Numbers, name: &[u8]) {
    let mut children = List::uncapped();
    for piece in &seed.pieces {
        if parent(seed, &piece.requester) == Some(name) {
            children.push(numbers.get(&piece.name).task).expect("one edge per direct child");
        }
        let mut ancestor = parent(seed, &piece.requester);
        for _ in &seed.pieces {
            let Some(found) = ancestor else { break };
            if found == name {
                row.made = row.made.checked_add(1).expect("the seed's subtree size fits");
                break;
            }
            ancestor = match named_piece(seed, found) {
                Some(found) => parent(seed, &found.requester),
                None => None,
            };
        }
    }
    row.delegates = children.into_boxed();
}

fn parent<'a>(seed: &'a Seed, requester: &'a Requester) -> Option<&'a [u8]> {
    match requester {
        Requester::Person => None,
        Requester::Chat(name) | Requester::Piece(name) => Some(name),
        Requester::Triager => Some(&seed.triager.as_ref().expect("the seed names its Triager").name),
    }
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

fn task(site: &Site, entry: &Numbered, shape: Shape, member: Member, lay: &Laying) -> t::TaskRecord {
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
        name: None,
        work: if shape.recipe.is_some() { entry.task } else { 0 },
        recipe: shape.recipe,
        kept_recipes: None,
        recipe_counts: Box::new([]),
        application_delegate: false,
        closer: None,
        placed: None,
        settings: t::SettingsRevision { task: site.settings, run: None },
        charters: site.charters,
        label: shape.label,
        flags: shape.flags,
        last_activity: at,
        ended_below: t::Endings::ZERO,
        ended_delegates: t::Endings::ZERO,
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
        number: entry.task,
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
    let inbox_messages = site.limits.inbox_messages;
    // An empty conversation reserves an attempt number but has no run proof to restore.
    if conversation.is_empty() {
        return;
    }
    let attempt = entry.attempt.expect("a seed conversation belongs to a numbered run");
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
    parked_run(lay, row, attempt, Some(turn), site);
    let agent = row.agent_mut().expect("a seed conversation belongs to an agent");
    agent.turn = turn;
    agent.ever_turned = true;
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
