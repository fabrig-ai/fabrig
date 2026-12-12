//! Work membership in query rows and the root's names across retention.
use super::all;
use crate::engine::{Peer, application, store};
use crate::reads::{Answer, EndedGroup, EndedValue, Read};
use crate::tests::{request_context::recipe, *};
use jig_domain_contract::recipes::WorkOrigin;

const ROOT: u64 = 1;
const MEMBER: u64 = 2;
const MEMBER_LABEL: u32 = 42;
const LEAF: u64 = 3;
const PLAIN: u64 = 4;
const PARTY: tasks::Party = tasks::Party::Person(1);
const PERIOD: tasks::Funder = tasks::Funder::Period { project: 1, period: 1 };

fn work(core: &mut Core, limits: &Limits, names: &tasks::WorkRecipes, origin: Option<WorkOrigin>) -> tasks::Recipes {
    let agent = tasks::RecipeExecutor::Agent(tasks::RecipeCharter::Deployment(1));
    let edge = tasks::recipes::Edge { recipe: b"child".as_slice().into(), at_most: Some(1) };
    let mut start = recipe(b"start", agent.clone(), Box::new([edge]));
    start.template.flags.listed = true;
    let mut member = recipe(b"child", agent, Box::new([]));
    member.template.flags.listed = true;
    member.template.label = MEMBER_LABEL;
    let set = tasks::Recipes {
        origin,
        name: names.name.clone(),
        shown: names.shown.clone(),
        source: names.source.clone(),
        revision: names.revision,
        parameters: Box::new([]),
        recipes: Box::new([start, member]),
    };
    let mut root = new_row(core, ROOT, PERIOD, None);
    root.flags.listed = true;
    root.recipe = Some(b"start".as_slice().into());
    root.recipes = Some(Box::new(set.clone()));
    fixtures::make_batch(core, limits, PARTY, Box::new([root]));
    let mut child = new_row(core, MEMBER, tasks::Funder::Task(ROOT), None);
    child.authority.delegation.depth =
        core.tasks.task(ROOT).unwrap().authority.delegation.depth.checked_sub(1).unwrap();
    child.flags.listed = true;
    child.label = MEMBER_LABEL;
    child.recipe = Some(b"child".as_slice().into());
    fixtures::make_batch(core, limits, tasks::Party::Task(ROOT), Box::new([child]));
    assert!(core.tasks.task(MEMBER).is_some());
    set
}

fn original() -> tasks::WorkRecipes {
    tasks::WorkRecipes {
        name: b"sample".as_slice().into(),
        shown: b"Starting work".as_slice().into(),
        source: Box::new([255, 0]),
        revision: 1,
    }
}

#[test]
fn live_query_lines_name_their_work_and_only_roots_name_its_recipes() {
    let (mut core, mut limits) = tree_core();
    limits.documents.rows = 4;
    let original = original();
    work(&mut core, &limits, &original, None);
    let mut leaf = new_row(&core, LEAF, tasks::Funder::Task(ROOT), None);
    leaf.authority.delegation.depth = 0;
    fixtures::make_batch(&mut core, &limits, tasks::Party::Task(ROOT), Box::new([leaf]));
    let plain = new_row(&core, PLAIN, PERIOD, None);
    fixtures::make_batch(&mut core, &limits, PARTY, Box::new([plain]));

    let rows = lines(&core, &limits, 1, &all(), &Window { rows: 4, after: None }).unwrap().lines;
    let [root, child, leaf, plain] = rows.as_slice() else { panic!("four live rows: {rows:?}") };
    assert_eq!((root.chip.number, root.work, root.recipe.as_deref()), (ROOT, ROOT, Some(b"start".as_slice())));
    assert_eq!(root.recipes.as_ref(), Some(&original));
    assert_eq!((child.chip.number, child.work, child.recipe.as_deref()), (MEMBER, ROOT, Some(b"child".as_slice())));
    assert_eq!(child.recipes, None);
    assert_eq!((leaf.chip.number, leaf.work, &leaf.recipe, &leaf.recipes), (LEAF, ROOT, &None, &None));
    assert_eq!((plain.chip.number, plain.work, &plain.recipe, &plain.recipes), (PLAIN, 0, &None, &None));
}

#[test]
fn a_work_origin_does_not_change_its_ordinary_task_or_line() {
    let public = |origin| {
        let (mut core, limits) = tree_core();
        work(&mut core, &limits, &original(), origin);
        let row = core.tasks.task(ROOT).expect("live work root");
        let line = task_line(&core, &limits, 1, row, None).expect("ordinary line");
        let task = task_from_row(&core, &limits, 1, row, Wall::from_nanos(0)).expect("ordinary task");
        (line, task)
    };
    let origin = WorkOrigin { task: 91, party: 1, title: b"Private chat words".as_slice().into() };
    assert_eq!(public(Some(origin)), public(None));
}

const CHAT: u64 = 20;
const ORIGIN_FALLBACK: &[u8] = b"Private chat words at work start";
const CHAT_TITLE: &[u8] = b"Fix the login page";
const CHAT_NAME: &[u8] = b"Login fix";

fn work_with_chat(origin_party: u64) -> (Core, Limits) {
    // The watch selects the work root's label, not the source chat's.
    const CHAT_LABEL: u32 = 1;
    let (mut core, limits) =
        tree_core_with_declarations(Box::new([]), Box::new([]), &[], &[], &[], limits().brief, |config, _| {
            config.parts = Box::new([inbox_kind(config.connectors[0])]);
        });
    let origin = WorkOrigin { task: CHAT, party: origin_party, title: ORIGIN_FALLBACK.into() };
    work(&mut core, &limits, &original(), Some(origin));
    let mut chat = new_row(&core, CHAT, PERIOD, None);
    chat.flags.conversation = true;
    chat.label = CHAT_LABEL;
    chat.spec.words = b"Fix the login page\nIt fails on Safari".as_slice().into();
    fixtures::make_batch(&mut core, &limits, PARTY, Box::new([chat]));
    (core, limits)
}

fn rename_chat() -> tasks::Event {
    tasks::Event::Amend {
        reads_project: true,
        operation: tasks::Amend {
            funder: None,
            task: CHAT,
            message: 1,
            stop_run: false,
            amendment: Box::new(tasks::Amendment { name: Some(CHAT_NAME.into()), ..fixtures::unchanged(b"") }),
        },
        places: Box::new([]),
        reply_to: ReplyTo::new(Token::new(1)),
        by: PARTY,
    }
}

fn origin_query(core: &Core) -> TaskQuery {
    let kind = core.config.part_kinds()[0];
    TaskQuery {
        work_roots: true,
        label: Some(core.tasks.task(ROOT).expect("work root").label),
        parts: List::from_boxed(Box::new([PartAsk { owner: kind.owner, kind: kind.kind, version: 1 }])),
        ..all()
    }
}

fn origin_ask(out: &[Output]) -> (u16, &PartsAsk) {
    let mut found = None;
    for output in out {
        if let Output::Port(Request::Ask(connector, contract::Ask::Parts(contract::parts::Ask::Lines(ask)))) = output {
            assert!(found.replace((connector.0, ask)).is_none(), "one connector ask");
        }
    }
    let Some(ask) = found else { panic!("expected a work roots parts ask: {out:?}") };
    ask
}

fn origin_title(ask: &PartsAsk) -> Option<&[u8]> {
    let [facts] = ask.facts.as_slice() else { panic!("one work root") };
    facts.work_origin_title.as_deref()
}

fn answer_origin_part(core: &mut Core, limits: &Limits, connector: u16, token: Token) {
    watch_connector_outputs(
        core,
        limits,
        connector,
        contract::Up::Parts(contract::parts::Up::Lines {
            token,
            parts: List::from_boxed(Box::new([MadePart::Nothing])),
        }),
    );
    core.reclaim();
}

fn read_origin_title(core: &mut Core, limits: &Limits, summary: Option<Box<tasks::TaskSummary>>) -> Option<Box<[u8]>> {
    let query = origin_query(core);
    let out = watch_outputs(
        core,
        limits,
        CoreEvent::Read {
            reader: crate::reads::Reader::Application { reply: ReplyTo::new(Token::new(90)), party: 1 },
            read: Read::Tasks { query, live: None, ended: None },
        },
    );
    let [Output::Port(Request::Held(Peer::Store(store::Out::Load { load, range: store::Range::Read(_) })))] =
        out.as_ref()
    else {
        panic!("initial work rows: {out:?}");
    };
    let mut out = watch_store_outputs(
        core,
        limits,
        store::In::Loaded {
            load: *load,
            result: store::Answer::Rows(store::Rows::Read { rows: Box::new([]), next: None }),
        },
    );
    if let [
        Output::Port(Request::Held(Peer::Store(store::Out::Load {
            load,
            range: store::Range::Record(Key::Tasks(tasks::Key::Summary(CHAT))),
        }))),
    ] = out.as_ref()
    {
        let record = match summary {
            Some(row) => Some(Record::Tasks(tasks::Stored::Summary(row))),
            None => None,
        };
        out = watch_store_outputs(core, limits, point_answer(*load, record, false));
    }
    let (connector, ask) = origin_ask(&out);
    let title = match origin_title(ask) {
        Some(title) => Some(Box::from(title)),
        None => None,
    };
    answer_origin_part(core, limits, connector, ask.token);
    title
}

#[test]
fn a_work_origin_reads_the_live_or_retained_title() {
    for (rename, expected) in [(None, CHAT_TITLE), (Some(rename_chat()), CHAT_NAME)] {
        let (mut core, limits) = work_with_chat(1);
        if let Some(rename) = rename {
            send_task(&mut core, &limits, rename);
        }
        let live = read_origin_title(&mut core, &limits, None);
        let (_, summary) = end(&mut core, &limits, CHAT);
        let cached = read_origin_title(&mut core, &limits, None);
        core.inbox.forget_ended_chat(CHAT);
        let compact = read_origin_title(&mut core, &limits, Some(summary));
        for title in [live, cached, compact] {
            assert_eq!(title.as_deref(), Some(expected));
        }
    }
}

#[test]
fn another_partys_work_origin_title_is_not_joined() {
    const OTHER_PARTY: u64 = 2;
    let (mut core, limits) = work_with_chat(OTHER_PARTY);
    send_task(&mut core, &limits, rename_chat());
    let (_, summary) = end(&mut core, &limits, CHAT);
    core.inbox.forget_ended_chat(CHAT);
    assert_eq!(read_origin_title(&mut core, &limits, Some(summary)), None);
}

#[test]
fn a_missing_chat_leaves_the_kept_work_origin_words() {
    let (mut core, limits) = work_with_chat(1);
    end(&mut core, &limits, CHAT);
    core.inbox.forget_ended_chat(CHAT);
    let title = read_origin_title(&mut core, &limits, None);
    assert_eq!(title.as_deref(), Some(ORIGIN_FALLBACK));
}

#[test]
fn renaming_a_source_chat_refreshes_watched_work_roots() {
    use crate::engine::party;
    let (mut core, mut limits) = work_with_chat(1);
    let (auth, auth_limits) = watch_core();
    core.people = auth.people;
    limits.people = auth_limits.people;
    finish_watch_outputs(&mut core, &limits);
    let watcher = Token::new(super::WATCHER);
    let query = origin_query(&core);
    let output = watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Party(party::In::Watch {
            watcher,
            sign_in: super::SIGN_IN,
            subject: Watched::Query { query },
            window: window(),
        }),
    );
    let (connector, ask) = origin_ask(&output);
    answer_origin_part(&mut core, &limits, connector, ask.token);
    watch_outputs(&mut core, &limits, CoreEvent::Party(party::In::Delivered { watcher }));

    watch_outputs(&mut core, &limits, CoreEvent::Tasks(rename_chat()));
    let out = watch_decision(finish_decision(&mut core, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits }));
    let (_, refreshed) = origin_ask(&out);
    assert_eq!(origin_title(refreshed), Some(CHAT_NAME));
}

#[test]
fn a_live_work_root_is_selected_before_the_window_without_a_tracking_requirement() {
    let (mut core, limits) = tree_core();
    let names = original();
    work(&mut core, &limits, &names, None);
    let plain = new_row(&core, PLAIN, PERIOD, Some(1));
    fixtures::make_batch(&mut core, &limits, PARTY, Box::new([plain]));

    let query = TaskQuery { order: QueryOrder::Priority, ..all() };
    let unfiltered = lines(&core, &limits, 1, &query, &window()).unwrap();
    assert_eq!(unfiltered.lines.get(0).unwrap().chip.number, PLAIN);
    assert!(unfiltered.next.is_some());

    let query = TaskQuery { work_roots: true, ..query };
    let page = lines(&core, &limits, 1, &query, &window()).unwrap();
    let [root] = page.lines.as_slice() else { panic!("one work root") };
    assert_eq!((root.chip.number, root.tracked, root.recipes.as_ref()), (ROOT, None, Some(&names)));
    assert_eq!((page.next, page.live_tail), (None, None));
}

fn end(core: &mut Core, limits: &Limits, task: u64) -> (Box<tasks::TaskRecord>, Box<tasks::TaskSummary>) {
    send_task(
        core,
        limits,
        tasks::Event::Cancel {
            reply_to: ReplyTo::new(Token::new(1)),
            by: PARTY,
            operation: tasks::Cancel { task, reason: Box::new([]), grace: None, message: None },
        },
    );
    send_task(core, limits, tasks::Event::EffectsSettled { task });
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits };
    let mut child = Queue::uncapped();
    tasks::step(&mut core.tasks, &env.with(limits.tasks), tasks::Event::Settled { task }, &mut child);
    let mut saved = crate::routing::task::tag_task_outputs(core, &env, child);
    let (mut record, mut summary) = (None, None);
    while let Some(output) = saved.pop() {
        if let Output::Port(Request::Write(Write::Save(Record::Tasks(stored)))) = output {
            if let tasks::Stored::Ended(row) = stored {
                record = Some(row);
            } else if let tasks::Stored::Summary(row) = stored {
                summary = Some(row);
            }
        }
    }
    assert!(core.tasks.task(task).is_none());
    (record.expect("ended record"), summary.expect("summary"))
}

fn retained(core: &mut Core, limits: &Limits, read: Read, rows: Box<[crate::reads::Row]>) -> Answer {
    core.reclaim();
    let Peer::Store(store::Out::Load { load, .. }) = read_start(core, limits, 10, read) else {
        panic!("retained read loads")
    };
    loaded_answer(core, limits, load, store::Answer::Rows(store::Rows::Read { rows, next: None })).unwrap()
}

fn indexed(task: &tasks::TaskRecord, summary: Option<Box<tasks::TaskSummary>>) -> crate::reads::Row {
    let index = tasks::EndedByProject {
        project: task.project,
        label: task.label,
        ended_at: task.ended_at.unwrap(),
        task: task.number,
    };
    joined(tasks::Stored::EndedByProject(index), task, summary)
}

fn joined(
    index: tasks::Stored,
    task: &tasks::TaskRecord,
    summary: Option<Box<tasks::TaskSummary>>,
) -> crate::reads::Row {
    let owner = if summary.is_none() { Some(task.clone()) } else { None };
    let mut row = stored_row(Record::Tasks(index), owner);
    row.summary = summary;
    row
}

#[test]
fn ended_work_roots_do_not_need_kept_recipe_names_in_either_retained_form() {
    let (mut core, limits) = tree_core();
    core.people = watch_core().0.people;
    let names = original();
    work(&mut core, &limits, &names, None);
    // A detached member shares the root's requester index, not its work identity.
    detach_member(&mut core, &limits);
    let (member, member_summary) = end(&mut core, &limits, MEMBER);
    let (mut root, mut root_summary) = end(&mut core, &limits, ROOT);
    assert_eq!(member.requester, PARTY);
    root.kept_recipes = None;
    root_summary.kept_recipes = None;
    assert!(core.work(ROOT).is_none());

    for summary_only in [false, true] {
        let root_summary = if summary_only { Some(root_summary.clone()) } else { None };
        let member_summary = if summary_only { Some(member_summary.clone()) } else { None };
        let cases: [(Option<tasks::Party>, bool, Box<[crate::reads::Row]>); 3] = [
            (None, true, Box::new([by_work(&root, root_summary.clone())])),
            (
                Some(PARTY),
                true,
                Box::new([by_party(&root, root_summary.clone()), by_party(&member, member_summary.clone())]),
            ),
            (None, false, Box::new([indexed(&root, root_summary), indexed(&member, member_summary)])),
        ];
        for (requester, work_roots, raw) in cases {
            let query = TaskQuery { requester, work_roots, phase: Some(PhaseClass::Ended), ..all() };
            let read = Read::Tasks { query, live: None, ended: None };
            let answer = retained(&mut core, &limits, read, raw);
            let Answer::Tasks(page) = answer else { panic!("query page: {answer:?}") };
            let EndedGroup::Rows { rows, next: None, cut: false } = page.ended else { panic!("ended rows") };
            assert_eq!(rows.len(), if work_roots { 1 } else { 2 }, "summary={summary_only} requester={requester:?}");
            let line = rows.get(0).unwrap();
            assert_eq!((line.chip.number, line.work, line.recipes.as_ref()), (ROOT, ROOT, None));
            if !work_roots {
                assert_eq!(rows.get(1).unwrap().chip.number, MEMBER);
            }
        }
    }
}

fn by_work(task: &tasks::TaskRecord, summary: Option<Box<tasks::TaskSummary>>) -> crate::reads::Row {
    let index =
        tasks::EndedWorkByProject { project: task.project, ended_at: task.ended_at.unwrap(), task: task.number };
    joined(tasks::Stored::EndedWorkByProject(index), task, summary)
}

fn by_party(task: &tasks::TaskRecord, summary: Option<Box<tasks::TaskSummary>>) -> crate::reads::Row {
    let index =
        tasks::EndedByParty { party: 1, label: task.label, ended_at: task.ended_at.unwrap(), task: task.number };
    joined(tasks::Stored::EndedByParty(index), task, summary)
}

#[test]
fn project_work_queries_respect_the_ended_index_selection_order() {
    use crate::reads::ended::{EndedPart, ended_part};
    let tracked = TaskQuery { label: Some(9), tracked: Some(true), ..all() };
    let work = TaskQuery { work_roots: true, ..tracked.clone() };
    for (query, expected) in [
        (work.clone(), EndedPart::WorkByProject { project: 1 }),
        (TaskQuery { phase: Some(PhaseClass::Working), ..work.clone() }, EndedPart::None),
        (
            TaskQuery { requester: Some(PARTY), parent: Some(ROOT), ..work.clone() },
            EndedPart::ByParty { party: 1, label: Some(9) },
        ),
        (
            TaskQuery { requester: Some(tasks::Party::Task(ROOT)), parent: Some(MEMBER), ..work.clone() },
            EndedPart::Delegates { requester: ROOT },
        ),
        (TaskQuery { requester: Some(tasks::Party::Deployment { project: 1 }), ..work.clone() }, EndedPart::None),
        (TaskQuery { parent: Some(ROOT), ..work.clone() }, EndedPart::Delegates { requester: ROOT }),
        (TaskQuery { project: None, ..work.clone() }, EndedPart::None),
        (TaskQuery { project: None, ..tracked.clone() }, EndedPart::None),
        (tracked.clone(), EndedPart::TrackedByProject { project: 1 }),
        (TaskQuery { tracked: Some(false), ..tracked.clone() }, EndedPart::ByProject { project: 1, label: Some(9) }),
        (TaskQuery { tracked: None, ..tracked }, EndedPart::ByProject { project: 1, label: Some(9) }),
    ] {
        assert_eq!(ended_part(&query), expected, "{query:?}");
    }
}

fn ended_line(
    core: &mut Core,
    limits: &Limits,
    root: &tasks::TaskRecord,
    summary: Option<Box<tasks::TaskSummary>>,
) -> TaskLine {
    let query = TaskQuery { phase: Some(PhaseClass::Ended), work_roots: true, ..all() };
    let rows = Box::new([by_work(root, summary)]);
    let Answer::Tasks(page) = retained(core, limits, Read::Tasks { query, live: None, ended: None }, rows) else {
        panic!("query page")
    };
    let EndedGroup::Rows { rows, .. } = page.ended else { panic!("ended rows") };
    rows.get(0).expect("ended root line").clone()
}

fn assert_root_names(core: &mut Core, limits: &Limits, root: &tasks::TaskRecord, names: Option<&tasks::WorkRecipes>) {
    let row = stored_row(Record::Tasks(tasks::Stored::Ended(Box::new(root.clone()))), None);
    let Answer::Ended(read) = retained(core, limits, Read::Task { task: ROOT }, Box::new([row])) else {
        panic!("ended root read")
    };
    let EndedValue::Task { document, .. } = read.value else { panic!("task document") };
    assert_eq!((document.work, document.recipe.as_deref()), (ROOT, Some(b"start".as_slice())));
    assert_eq!(document.recipes.as_ref(), names);
    let line = ended_line(core, limits, root, None);
    assert_eq!((line.work, line.recipe.as_deref(), line.recipes.as_ref()), (ROOT, Some(b"start".as_slice()), names));
}

fn restore_member(core: &mut Core, limits: &Limits) {
    let work = core.tasks.work_record(ROOT).unwrap().clone();
    let member = core.tasks.task(MEMBER).unwrap().clone();
    let stub = *core.tasks.stub(ROOT).unwrap();
    let period = *core.tasks.funding(PERIOD).unwrap();
    let pool = *core.tasks.funding(member.funder).unwrap();
    core.tasks = fixtures::fresh_tasks(core, limits);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.tasks };
    let mut out = Queue::uncapped();
    for record in [
        tasks::Stored::Ledger(period),
        tasks::Stored::Ledger(pool),
        tasks::Stored::Work(Box::new(work)),
        tasks::Stored::Live(Box::new(member)),
        tasks::Stored::Stub(stub),
    ] {
        tasks::step(&mut core.tasks, &env, tasks::Event::Restore { record }, &mut out);
    }
    tasks::step(&mut core.tasks, &env, tasks::Event::Check, &mut out);
    tasks::step(&mut core.tasks, &env, tasks::Event::Restored, &mut out);
    assert_eq!(core.tasks.restore_failure(), None, "restore detached member");
}

fn detach_member(core: &mut Core, limits: &Limits) {
    send_task(
        core,
        limits,
        tasks::Event::Move {
            operation: tasks::Move { task: MEMBER, reason: Box::new([]) },
            reply_to: ReplyTo::new(Token::new(1)),
            person: 1,
            period: 1,
            pool_budget: 500,
            period_budget: 1000,
        },
    );
}

#[test]
fn ended_root_reads_and_lines_use_live_names_then_the_names_kept_at_its_end() {
    let (mut core, limits) = tree_core();
    core.people = watch_core().0.people;
    let initial = original();
    let mut set = work(&mut core, &limits, &initial, None);
    detach_member(&mut core, &limits);
    let (root, summary) = end(&mut core, &limits, ROOT);
    let newer = tasks::WorkRecipes {
        name: b"newer".as_slice().into(),
        shown: b"Moved work".as_slice().into(),
        source: Box::new([255, 1]),
        revision: 2,
    };
    set.name = newer.name.clone();
    set.shown = newer.shown.clone();
    set.source = newer.source.clone();
    set.revision = newer.revision;
    let out = watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Application(application::In::MoveRecipes { root: ROOT, recipes: Box::new(set) }),
    );
    let mut moved = None;
    for output in &out {
        if let Output::Port(Request::Now(Peer::Application(application::Out::RecipesMoved { root, result }))) = output {
            moved = Some((*root, result));
        }
    }
    assert_eq!(moved, Some((ROOT, &Ok(2))));
    assert_root_names(&mut core, &limits, &root, Some(&newer));
    restore_member(&mut core, &limits);
    assert_root_names(&mut core, &limits, &root, Some(&newer));

    drop(end(&mut core, &limits, MEMBER));
    assert!(core.work(ROOT).is_none());
    assert_root_names(&mut core, &limits, &root, Some(&initial));
    let line = ended_line(&mut core, &limits, &root, Some(summary));
    assert_eq!((line.work, line.recipe.as_deref(), line.recipes), (ROOT, Some(b"start".as_slice()), Some(initial)));

    // A previous-layout ended root names the work and recipe, but kept no names.
    let mut old = root;
    old.kept_recipes = None;
    assert_root_names(&mut core, &limits, &old, None);
}

const WORD_PARAMETER: u32 = 17;
const TEXT: &[u8] = b"working";

fn replace_recipes(core: &mut Core, limits: &Limits, set: tasks::Recipes) {
    let revision = set.revision;
    let out = watch_outputs(
        core,
        limits,
        CoreEvent::Application(application::In::MoveRecipes { root: ROOT, recipes: Box::new(set) }),
    );
    for output in &out {
        if let Output::Port(Request::Now(Peer::Application(application::Out::RecipesMoved { root, result }))) = output {
            assert_eq!((*root, *result.as_ref().unwrap()), (ROOT, revision));
            return;
        }
    }
    panic!("expected a move reply: {out:?}");
}

#[test]
fn recipe_parameter_reads_the_retained_work_even_after_its_root_ends() {
    let (mut core, limits) = tree_core();
    core.lifecycle.set_opened_for_test(true);
    let mut set = work(&mut core, &limits, &original(), None);
    set.revision = 2;
    set.recipes[0].parameters = Box::new([tasks::Parameter::Bytes { name: WORD_PARAMETER, value: TEXT.into() }]);
    replace_recipes(&mut core, &limits, set);
    detach_member(&mut core, &limits);
    let mut engine = Engine::from_core(core);
    for ended in [false, true] {
        if ended {
            drop(end(&mut engine.core, &limits, ROOT));
        }
        for (project, work, recipe, parameter, wanted) in [
            (1, ROOT, b"start".as_slice(), WORD_PARAMETER, Some(TEXT)),
            (1, ROOT, b"unknown", WORD_PARAMETER, None),
            (1, ROOT, b"start", WORD_PARAMETER + 1, None),
            (2, ROOT, b"start", WORD_PARAMETER, None),
            (1, MEMBER, b"start", WORD_PARAMETER, None),
        ] {
            let read = application::Read::RecipeParameter { project, work, recipe: Box::from(recipe), parameter };
            let reply = ReplyTo::new(Token::new(1));
            let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
            let mut out = Queue::uncapped();
            crate::engine::step(
                &mut engine,
                &env,
                Event::Party(crate::engine::party::In::ReadFacts { reply, read }),
                &mut out,
            );
            let Some(Request::Held(Peer::Application(application::Out::Facts {
                facts: application::Facts::RecipeParameter(text),
                ..
            }))) = out.pop()
            else {
                panic!("recipe parameter read gets one held answer")
            };
            assert_eq!(text.as_deref(), wanted, "ended: {ended}, work {work}, parameter {parameter}, {recipe:?}");
        }
    }
}

#[test]
fn moving_recipes_refreshes_a_member_only_when_its_parameters_change() {
    use crate::engine::party;
    let (mut core, mut limits) = work_with_chat(1);
    let (auth, auth_limits) = watch_core();
    core.people = auth.people;
    limits.people = auth_limits.people;
    let mut set = core.work(ROOT).unwrap().clone();
    finish_watch_outputs(&mut core, &limits);
    let kind = core.config.part_kinds()[0];
    let query = TaskQuery {
        label: Some(MEMBER_LABEL),
        parts: List::from_boxed(Box::new([PartAsk { owner: kind.owner, kind: kind.kind, version: 1 }])),
        ..all()
    };
    let watcher = Token::new(super::WATCHER);
    let out = watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Party(party::In::Watch {
            watcher,
            sign_in: super::SIGN_IN,
            subject: Watched::Query { query },
            window: window(),
        }),
    );
    let (connector, ask) = origin_ask(&out);
    assert_member_only(ask);
    answer_origin_part(&mut core, &limits, connector, ask.token);
    watch_outputs(&mut core, &limits, CoreEvent::Party(party::In::Delivered { watcher }));

    set.revision = 2;
    set.recipes[1].parameters = Box::new([tasks::Parameter::Bytes { name: WORD_PARAMETER, value: TEXT.into() }]);
    replace_recipes(&mut core, &limits, set.clone());
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let out = watch_decision(finish_decision(&mut core, &env));
    let (connector, ask) = origin_ask(&out);
    assert_member_only(ask);
    answer_origin_part(&mut core, &limits, connector, ask.token);
    watch_outputs(&mut core, &limits, CoreEvent::Party(party::In::Delivered { watcher }));

    set.revision = 3;
    replace_recipes(&mut core, &limits, set);
    for output in &watch_decision(finish_decision(&mut core, &env)) {
        if let Output::Port(Request::Ask(_, contract::Ask::Parts(_))) = output {
            panic!("unchanged member parameters must not refresh its watch: {output:?}");
        }
    }
}

fn assert_member_only(ask: &PartsAsk) {
    let [member] = ask.rows.as_slice() else { panic!("the watch selects just one member") };
    assert_eq!(member.chip.number, MEMBER);
}
