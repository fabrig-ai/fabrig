//! Typed engine records for the two sizes of Work's project.
use super::*;
use jig_client::contract as c;
use jig_client_test_records as records;
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as f};
use temper_client_view_kit::engine::owned;

pub const PROJECT: u32 = 1;
pub const PARTY: u64 = 73;
pub const GOALS: u32 = 8;
pub const CHATS: u32 = 7;
pub const MILESTONES: u32 = 9;
pub const NOW: Wall = Wall::from_nanos(1_792_656_000_000_000_000);
pub const RECENT: u64 = 1_792_655_640_000_000_000;

pub fn pieces(records: impl IntoIterator<Item = Box<[u8]>>) -> Box<[u8]> {
    let mut result = Vec::new();
    for record in records {
        result.extend_from_slice(&u32::try_from(record.len()).expect("piece").to_be_bytes());
        result.extend_from_slice(&record);
    }
    result.into_boxed_slice()
}
fn question(number: u64) -> w::Question {
    let line = line(need_task(number), &format!("Need source {number}"), GOALS, false);
    let task = temper_fixtures::milestones::line_record(&line).chip;
    w::Question {
        task,
        from: None,
        message: number,
        words: text(&format!("Need question {number}?")),
        since: RECENT,
        acts: Box::new([]),
        ending: None,
    }
}
fn need_task(number: u64) -> u64 {
    8000_u64.checked_add(number).expect("need id fits")
}
fn cursor(number: u64) -> w::InboxCursor {
    w::InboxCursor::Number(w::InboxCursorNumber { number })
}
fn need(number: u64, project: u32, goal: Option<u64>, left_off: bool) -> Box<[u8]> {
    let question = question(number);
    let task = w::TaskLink::Stored(w::TaskLinkStored { number: need_task(number), status: None });
    let parts = if let Some(goal) = goal {
        let part = f::NeedPart {
            goal: Some(from(goal, &format!("Need origin {number}"))),
            requester: None,
            milestone: Some(from(1000, "Needs milestone")),
            path: List::with_capacity(0),
            card: None,
        };
        List::from_boxed(Box::new([w::RowPart::Value(owned(
            part.encode(&f::CEILINGS).expect("need part"),
            Some(wire::FORGE),
        ))]))
    } else {
        List::with_capacity(0)
    };
    let entry = w::InboxEntry {
        parts,
        card: Some(if left_off { w::Card::LeftOff } else { w::Card::Question(Box::new(question)) }),
        reply: None,
        task,
        project: Some(project),
        object: w::InboxObject::Question(w::InboxObjectQuestion { message: number }),
        activity: None,
        at: Some(RECENT),
        bound: None,
        unread: None,
        cursor: cursor(number),
        projects: List::with_capacity(0),
    };
    entry.encode(&w::CEILINGS).expect("need row")
}
fn text(value: &str) -> w::DocumentText {
    w::DocumentText { bytes: value.as_bytes().into(), cut: false }
}
fn template(number: u32, name: &str, label: u32, tracked: bool) -> w::Template {
    let task = records::task_record();
    w::Template {
        cadence: None,
        name: None,
        number,
        shown: text(name),
        label,
        tracked: tracked.then_some(label),
        executor: w::TemplateExecutor::Charter(w::TemplateCharter { value: 1 }),
        contract: task.result_contract.clone(),
        flags: task.flags.clone(),
        shallower: 1,
        budget: w::TemplateBudget::AsAllowed(w::TemplateAsAllowed { cap: None }),
        deadline: w::TemplateDeadline::None,
        grace: None,
        llm: None,
        resources: List::with_capacity(0),
    }
}
pub fn me() -> w::Me {
    me_with_asking(false)
}

fn me_with_asking(asking_only: bool) -> w::Me {
    let mut me = records::frame_record();
    me.party = w::MeParty { number: PARTY, kind: w::PartyKind::Person, login: text("pat"), name: text("Pat") };
    me.deployment_role = Some(w::HeldRole::Owner);
    me.retention = Duration::from_secs(3600);
    me.needs_total = 1;
    me.needs = w::Needs { questions: 0, proposals: 0, escalations: 0, person_tasks: 1, words: 0 };
    me.updates = w::Count { value: 0, limited: false };
    let mut templates = vec![
        template(jig_client::shapes::GOAL, "goal", GOALS, true),
        template(jig_client::shapes::CHAT, "chat", CHATS, false),
        template(domain::milestones::TEMPLATE, "milestone", MILESTONES, true),
    ];
    if asking_only {
        let mut ask = template(domain::pages::chats::ASKING_TEMPLATE, "Ask temper", CHATS, false);
        // The fixture task chips use charter 7; Ask temper's chats do not finish the chat step.
        ask.executor = w::TemplateExecutor::Charter(w::TemplateCharter { value: 7 });
        templates.push(ask);
    }
    let project = w::MeProject {
        left_out: 0,
        members: 0,
        project: PROJECT,
        name: text("Shop"),
        role: w::HeldRole::Member,
        pool: None,
        creating: None,
        models: List::with_capacity(0),
        defaults: List::with_capacity(0),
        public: None,
        templates: pieces(
            templates
                .iter()
                .map(|record| record.encode(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture encoding")),
        ),
    };
    me.projects = pieces([project.encode(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture encoding")]);
    me
}

/// Stock browser/native client bounds, not enlarged to make a batch fit.
pub fn limits() -> domain::Limits {
    let mut limits = kit::limits();
    let client = &mut limits.client.domain;
    client.requests = skein_lib::RequestLimits {
        requests: 16,
        bytes: 16_777_216,
        out: 32,
        first: Duration::from_secs(1),
        most: Duration::from_secs(30),
        margin: Duration::from_secs(1),
    };
    client.ask_bytes = 1_048_576;
    client.handles = 33;
    client.watches = 31;
    client.turn_bytes = 1_048_576;
    client.backoff = jig_client::Backoff { first: Duration::from_secs(1), most: Duration::from_secs(30) };
    client.authority = 22;
    client.heartbeat = Duration::from_secs(30);
    client.reads = 32;
    client.parts = 16;
    client.delegates = 80;
    client.document_bytes = 1_048_576;
    client.records = 16;
    client.kept = 16;
    client.projects = 9;
    client.text = 512;
    client.long_text = 131_072;
    client.turn_text = 131_072;
    client.rows = 16;
    client.fields = 16;
    limits
}

pub struct Project {
    pub goals: Vec<c::TaskLine>,
    pub ended: Vec<c::TaskLine>,
    pub milestones: Vec<c::TaskLine>,
    pub ended_milestones: Vec<c::TaskLine>,
    pub chats: Vec<c::TaskLine>,
    pub closed: Vec<c::TaskLine>,
    pub changes: f::ChangesPanel,
    pub needs: Vec<(u64, u64)>, // cursor and selected goal
    pub extra_needs: u32,
    pub left_off: Vec<u64>,
    pub full_rail: bool,
    pub ended_mark: u64,
    pub beginning: bool,
    pub decisions: u32,
    pub status: f::ProjectStatus,
}
fn line(task: u64, title: &str, label: u32, ended: bool) -> c::TaskLine {
    let mut line = kit::chats::line();
    line.chip.task = task;
    line.chip.title = c::DocumentText::complete(c::Text::new(title.as_bytes().into(), 512).expect("title"));
    line.label = label;
    line.tracked = (label != CHATS).then_some(1);
    line.last_activity = Wall::from_nanos(RECENT);
    line.changed = Wall::from_nanos(RECENT);
    line.delegates_done = 2;
    line.delegates_total = 3;
    if ended {
        line.ended_at = Some(Wall::from_nanos(RECENT));
        line.chip.phase = c::Phase::Ended;
        line.chip.details.phase = c::ChipPhase::Ended;
        line.chip.details.details.ended_at = line.ended_at;
        line.chip.details.details.ending = Some(c::ChipEnding::Done(c::ResultValue::Report(line.chip.title.clone())));
    }
    line
}
fn wire_line(line: &c::TaskLine) -> Box<[u8]> {
    let mut record = temper_fixtures::milestones::line_record(line);
    record.budget = w::Budget {
        numbers: w::Numbers {
            budget: line.budget.numbers.budget,
            spent: line.budget.numbers.spent,
            spent_below: line.budget.numbers.spent_below,
            reserved: line.budget.numbers.reserved,
        },
        left: line.budget.left,
        deadline: line.budget.deadline.map(Wall::as_nanos),
        funder: w::Funder::Task(w::FunderTask { value: line.chip.task }),
    };
    record.parts = List::with_capacity(line.parts.len());
    for part in &line.parts {
        let part = match part {
            c::RowPart::Value(value) => w::RowPart::Value(owned(value.bytes.clone(), Some(value.family))),
            c::RowPart::Nothing => w::RowPart::Nothing,
            c::RowPart::Unknown | c::RowPart::NotServed(_) | c::RowPart::Failed(_) => panic!("fixture part"),
        };
        record.parts.push(part).expect("part");
    }
    record.work = line.work;
    record.recipes = line.recipes.as_ref().map(|ways| w::WorkRecipes {
        name: ways.name.clone(),
        source: ways.source.clone(),
        revision: ways.revision,
        shown: ways.shown.clone(),
    });
    let record = record;
    record.encode(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture encoding")
}
fn chat_parts(document: Option<&[u8]>) -> List<c::RowPart> {
    let bytes = f::ChangePart { attention: None, goal_branch_landing: None, recipe: None, step: None, doing: None }
        .encode(&f::CEILINGS)
        .expect("change part");
    List::from_boxed(Box::new([
        temper_fixtures::client_documents::chat_part(document),
        c::RowPart::Value(jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes }),
    ]))
}
fn from(task: u64, title: &str) -> f::ChangeFrom {
    f::ChangeFrom { task, title: title.as_bytes().into() }
}
impl Project {
    #[expect(
        clippy::too_many_lines,
        reason = "one complete project fixture names its rows, parts and relationships together"
    )]
    pub fn new(bounded: bool) -> Self {
        // A tasks window is 16 live plus 16 ended; a changes queue/landed window is 32.
        let rows = if bounded { 16 } else { 2 };
        let changes = if bounded { 32 } else { 2 };
        let mut project = Self {
            goals: Vec::new(),
            ended: Vec::new(),
            milestones: Vec::new(),
            ended_milestones: Vec::new(),
            chats: Vec::new(),
            closed: Vec::new(),
            changes: f::ChangesPanel {
                catching_up: None,
                project: PROJECT,
                landing: b"main".as_slice().into(),
                queues: List::with_capacity(0),
                more: 0,
                landed: List::with_capacity(0),
                landed_more: 0,
                landed_default: List::with_capacity(0),
                landed_default_more: 0,
                landed_signoffs: None,
                attending: List::with_capacity(0),
                attending_more: 0,
            },
            needs: vec![(1, 100)],
            extra_needs: 0,
            left_off: Vec::new(),
            status: status(changes),
            full_rail: false,
            ended_mark: 0,
            beginning: false,
            decisions: 0,
        };
        for n in 0..rows {
            let mut goal = line(100_u64.checked_add(n).expect("fixture id"), &format!("Live goal {n}"), GOALS, false);
            goal.parts = List::from_boxed(Box::new([temper_fixtures::client_documents::goal_part(
                Some((format!("Headline live {n}").as_bytes(), NOW)),
                None,
            )]));
            project.goals.push(goal);
            let mut goal = line(200_u64.checked_add(n).expect("fixture id"), &format!("Ended goal {n}"), GOALS, true);
            goal.parts = List::from_boxed(Box::new([temper_fixtures::client_documents::goal_part(
                Some((format!("Headline ended {n}").as_bytes(), NOW)),
                None,
            )]));
            project.ended.push(goal);
            for (ended, list) in [(false, &mut project.milestones), (true, &mut project.ended_milestones)] {
                let task = if ended {
                    2000_u64.checked_add(n).expect("fixture id")
                } else {
                    1000_u64.checked_add(n).expect("fixture id")
                };
                let mut milestone =
                    line(task, &format!("{} milestone {n}", if ended { "Ended" } else { "Live" }), MILESTONES, ended);
                let nested =
                    line(3000_u64.checked_add(n).expect("fixture id"), &format!("Nested goal {n}"), GOALS, false);
                let totals = f::MilestoneTotals {
                    task,
                    done: 2,
                    failed: 0,
                    closed: 0,
                    live: 1,
                    ended: ended.then_some(RECENT),
                    last_landing: None,
                    spent: 31,
                    reds: 0,
                };
                milestone.parts = List::from_boxed(Box::new([temper_fixtures::milestones::part(
                    ended.then_some(Wall::from_nanos(RECENT)),
                    totals,
                    &[(nested, Some(format!("Nested headline {n}").as_bytes()))],
                    0,
                )]));
                list.push(milestone);
            }
            let mut chat = line(4000_u64.checked_add(n).expect("fixture id"), &format!("Draft chat {n}"), CHATS, false);
            chat.parts = chat_parts(Some(format!("Draft document {n}").as_bytes()));
            project.chats.push(chat);
            let mut closed =
                line(5000_u64.checked_add(n).expect("fixture id"), &format!("Closed chat {n}"), CHATS, true);
            closed.parts = chat_parts(None);
            project.closed.push(closed);
        }
        let mut panel = project.changes;
        let mut queued = List::with_capacity(changes);
        let mut landed = List::with_capacity(changes);
        for n in 0..changes {
            queued
                .push(f::ChangesQueued {
                    task: 6000 + u64::from(n),
                    title: format!("Queued change {n}").into_bytes().into(),
                    ready_since: RECENT,
                    checks_since: None,
                    goal: (n == 0).then(|| from(100, "Live goal 0")),
                    chat: (n == 1).then(|| from(4000, "Draft chat 0")),
                    milestone: None,
                })
                .expect("queue window");
            let signed = [
                f::ChangesSigned { party: PARTY, head: [1; 32], at: RECENT, name: Some(b"Pat".as_slice().into()) },
                f::ChangesSigned {
                    party: 74,
                    head: [1; 32],
                    at: RECENT,
                    name: Some(format!("Signer {n}").into_bytes().into()),
                },
            ];
            landed
                .push(f::ChangesLanded {
                    work: None,
                    task: 7000 + u64::from(n),
                    title: format!("Landed change {n}").into_bytes().into(),
                    at: RECENT,
                    commit: [2; 32],
                    default_branch: true,
                    goal: None,
                    chat: None,
                    milestone: None,
                    signed: List::from_boxed(Box::new(signed)),
                })
                .expect("landed window");
        }
        panel.queues = List::from_boxed(Box::new([f::ChangesQueue {
            batch: List::with_capacity(0),
            waiting: changes,
            home: true,
            repository: b"shop/widget".as_slice().into(),
            branch: b"main".as_slice().into(),
            red: false,
            changes: queued,
            way: f::Way::Queue,
            in_flight: None,
        }]));
        panel.landed = landed.clone();
        panel.landed_default = landed;
        project.changes = panel;
        project
    }
    pub fn work_roots(&self) -> impl Iterator<Item = c::TaskLine> + '_ {
        // Fit a mix of roots in the complete watch window. The separate filter fixtures still fill their own lists.
        let window = usize::try_from(limits().client.domain.rows).unwrap();
        let agents = self.goals.len().min(window / 2);
        self.goals
            .iter()
            .take(agents)
            .chain(self.milestones.iter().take(window.checked_sub(agents).unwrap()))
            .cloned()
            .map(|mut row| {
                let name: &[u8] = if row.label == MILESTONES { b"gather" } else { b"goal" };
                temper_fixtures::client_documents::way_root(&mut row, name);
                let part = f::WorkPart {
                    source_chat: None,
                    attention: None,
                    reds_owed: 0,
                    closing: f::GoalClosing::None,
                    live_tasks: None,
                    waiting_tasks: 0,
                };
                row.parts = List::from_boxed(Box::new([
                    c::RowPart::Value(jig_client::Family {
                        family: wire::FORGE,
                        version: wire::CLIENT_VERSION,
                        bytes: part.encode(&f::CEILINGS).unwrap(),
                    }),
                    c::RowPart::Nothing, // The fixture's roots are goals and milestones, not changes.
                ]));
                row
            })
    }

    pub fn ended_work(&self) -> impl Iterator<Item = c::TaskLine> + '_ {
        let window = usize::try_from(limits().client.domain.rows).unwrap();
        let agents = self.ended.len().min(window / 2);
        self.ended
            .iter()
            .take(agents)
            .chain(self.ended_milestones.iter().take(window.checked_sub(agents).unwrap()))
            .cloned()
            .enumerate()
            .map(|(index, mut row)| {
                let way: &[u8] = if row.label == MILESTONES { b"gather" } else { b"goal" };
                temper_fixtures::client_documents::way_root(&mut row, way);
                row.parts.clear();
                if index < 2 {
                    let result = c::ResultValue::Change {
                        kind: 1,
                        part: c::Part {
                            connector: wire::FORGE,
                            kind: c::PartKind::Result,
                            key: c::PartKey::Number(row.chip.task),
                        },
                        words: row.chip.title.clone(),
                    };
                    let ending = if index == 0 {
                        c::ChipEnding::Done(result)
                    } else {
                        c::ChipEnding::Cancelled {
                            reason: row.chip.title.clone(),
                            result: Some(result),
                            by: row.requester,
                            at: row.ended_at.expect("ended fixture"),
                        }
                    };
                    row.chip.details.details.ending = Some(ending);
                }
                row
            })
    }

    fn rows(&self, label: Option<u32>, ended: bool) -> &[c::TaskLine] {
        match (label, ended) {
            (Some(GOALS), false) => &self.goals,
            (Some(GOALS), true) => &self.ended,
            (Some(MILESTONES), false) => &self.milestones,
            (Some(MILESTONES), true) => &self.ended_milestones,
            (Some(CHATS), false) => &self.chats,
            (Some(CHATS), true) => &self.closed,
            (Some(3), false) => &[], // The rail's standing roles, none in this project.
            other => panic!("unknown tasks query: {other:?}"),
        }
    }
    pub fn answer(&self, subject: &w::Owned, watch: bool) -> w::Owned {
        match &subject.owner {
            w::Owner::Jig if watch => {
                let subject =
                    w::Subject::decode(&w::CEILINGS, &mut Reader::new(subject.record.as_ref())).expect("subject");
                let value = match subject {
                    w::Subject::Accounts => w::DeliveryValue::Accounts(records::accounts_record(None)),
                    w::Subject::Inbox(inbox) => w::DeliveryValue::Inbox(self.inbox(&inbox)),
                    w::Subject::Settings => w::DeliveryValue::Settings(w::SettingsDocument {
                        newest: 0,
                        settings: List::with_capacity(0),
                        held: List::with_capacity(0),
                        pending: List::with_capacity(0),
                    }),
                    w::Subject::Tasks(tasks) => {
                        assert_eq!((&tasks.query.project), &Some(PROJECT), "the project's tasks");
                        let (rows, ended_mark) = if tasks.query.work_roots {
                            assert_eq!(tasks.window, limits().client.domain.rows);
                            assert_eq!(tasks.query.label, None);
                            assert_eq!(tasks.query.parts.len(), 2);
                            assert_eq!(tasks.query.parts.get(0).unwrap().kind, wire::WORK_PART);
                            assert_eq!(tasks.query.parts.get(1).unwrap().kind, wire::CHANGE_PART);
                            (pieces(self.work_roots().map(|row| wire_line(&row))), 0)
                        } else {
                            assert!(tasks.window == 1 || tasks.window == limits().client.domain.rows);
                            let rows = self.rows(tasks.query.label, false);
                            let rows = rows.iter().take(usize::try_from(tasks.window).unwrap()).map(wire_line);
                            (pieces(rows), self.ended_mark_for(tasks.query.label))
                        };
                        w::DeliveryValue::Tasks(w::Tasks { live_tail: None, rows, more: false, ended_mark })
                    }
                    w::Subject::Summary(summary) => {
                        assert_eq!(summary.project, PROJECT, "the project's summary");
                        w::DeliveryValue::Summary(w::ProjectSummary {
                            names: List::with_capacity(0),
                            queued: 0,
                            idle: 0,
                            waiting: 0,
                            closing: 0,
                            paused: 0,
                            stuck: 0,
                        })
                    }
                    other => panic!("unexpected jig watch (no chips or deployment on Work): {other:?}"),
                };
                owned(value.encode(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture encoding"), None)
            }
            w::Owner::Jig => {
                let read = w::Read::decode(&w::CEILINGS, &mut Reader::new(subject.record.as_ref())).expect("read");
                let value = match read {
                    w::Read::Project(read) => {
                        assert_eq!(read.project, PROJECT, "the rail's project");
                        let mut project = records::owner_project_record();
                        project.number = PROJECT;
                        project.name = text("Shop");
                        w::ReadValue::Project(project)
                    }
                    w::Read::Tasks(read) => self.ended_tasks(&read),
                    w::Read::Question(read) if self.left_off.contains(&read.message) => {
                        let question = question(read.message);
                        assert_eq!(read.task, need_task(read.message));
                        w::ReadValue::Question(question)
                    }
                    other => panic!("unexpected jig read: {other:?}"),
                };
                owned(value.encode(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture encoding"), None)
            }
            w::Owner::Family(family) => {
                assert_eq!(family.number, wire::FORGE, "only the forge family is spoken");
                let envelope = w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(subject.record.as_ref()))
                    .expect("family scope and window");
                let record = if watch {
                    self.family_watch(envelope.record.as_ref())
                } else {
                    self.family_read(envelope.record.as_ref())
                };
                owned(record, Some(wire::FORGE))
            }
        }
    }
    fn ended_tasks(&self, read: &w::ReadTasks) -> w::ReadValue {
        assert_eq!((&read.query.project), &Some(PROJECT), "the project's ended tasks");
        assert_eq!((&read.query.phase), &Some(w::PhaseClass::Ended), "only the ended group is read");
        let rows = if read.query.work_roots {
            assert_eq!(read.query.label, None);
            assert_eq!(read.query.requester, None);
            assert_eq!(read.query.order, w::QueryOrder::Ended);
            assert!(read.query.parts.is_empty());
            assert!(read.live.is_none() && read.ended.is_none(), "one first-page read on open");
            pieces(self.ended_work().map(|row| wire_line(&row)))
        } else {
            pieces(self.rows(read.query.label, true).iter().map(wire_line))
        };
        let ended = w::EndedGroup::Rows(w::EndedRows { rows, after: None, cut: false });
        w::ReadValue::Tasks(w::TaskPage {
            live: Box::new([]),
            live_after: None,
            ended,
            ended_mark: self.ended_mark_for(read.query.label),
        })
    }

    pub fn me(&self) -> w::Me {
        let mut me = me_with_asking(self.beginning);
        me.needs_total = self.rail_total();
        me.needs.questions = me.needs_total;
        me.needs.person_tasks = 0;
        me
    }
    fn rail_total(&self) -> u32 {
        let other = if self.full_rail { limits().client.domain.rows } else { 0 };
        self.need_total().checked_add(other).expect("rail count fits")
    }
    pub fn need_total(&self) -> u32 {
        u32::try_from(self.needs.len()).expect("needs window").checked_add(self.extra_needs).expect("needs total fits")
    }
    fn ended_mark_for(&self, label: Option<u32>) -> u64 {
        if label == Some(GOALS) { self.ended_mark } else { 0 }
    }
    fn inbox(&self, inbox: &w::SubjectInbox) -> w::Inbox {
        let selection;
        let needs;
        let cached_needs;
        let next;
        assert_eq!(inbox.window, limits().client.domain.rows);
        if let Some(project) = inbox.project {
            assert_eq!(project, PROJECT);
            assert_eq!(inbox.parts.len(), 1);
            let part = inbox.parts.get(0).unwrap();
            assert_eq!(part.owner.number, wire::FORGE);
            assert_eq!(part.kind, wire::NEED_PART);
            assert_eq!(part.version, wire::CLIENT_VERSION);
            assert!(self.needs.len() <= usize::try_from(inbox.window).unwrap());
            selection = Some(pieces(self.needs.iter().map(|&(number, goal)| {
                w::InboxSelection { cursor: cursor(number), goals: List::from_boxed(Box::new([goal])) }
                    .encode(&w::CEILINGS)
                    .expect("selection")
            })));
            needs =
                pieces(self.needs.iter().map(|&(n, goal)| need(n, PROJECT, Some(goal), self.left_off.contains(&n))));
            cached_needs = self.need_total();
            next = (self.extra_needs > 0).then(|| cursor(self.needs.last().unwrap().0));
        } else {
            assert!(inbox.parts.is_empty(), "rail needs no parts");
            selection = None;
            cached_needs = self.rail_total();
            if self.full_rail {
                let window = u64::from(inbox.window);
                needs = pieces((1..=window).map(|n| need(n, PROJECT + 1, None, false)));
                next = Some(cursor(window));
            } else {
                needs = pieces(self.needs.iter().map(|&(n, _)| need(n, PROJECT, None, self.left_off.contains(&n))));
                next = (self.extra_needs > 0).then(|| cursor(self.needs.last().unwrap().0));
            }
        }
        w::Inbox {
            party: PARTY,
            needs,
            updates: Box::new([]),
            next,
            cached_needs,
            cached_updates: w::Count { value: 0, limited: false },
            results_seen: 0,
            updates_time_complete: true,
            selection,
        }
    }
    fn family_read(&self, bytes: &[u8]) -> Box<[u8]> {
        let reading = wire::decode_reading(bytes, &f::CEILINGS).expect("family read");
        match &reading.read {
            f::Read::Playground => wire::playground_answer(&f::PlaygroundAnswer {
                tours: List::with_capacity(0),
                forge: wire::FORGE,
                project: Some(if self.beginning { PROJECT } else { PROJECT + 1 }),
                provider: 17,
                owner: b"playground".as_slice().into(),
                name: b"widget".as_slice().into(),
                state: f::PlaygroundState::Running,
                cues: List::with_capacity(0),
            }),
            f::Read::Deployment => wire::deployment_answer(&f::DeploymentAnswer {
                welcome: true,
                owned: true,
                program_login: None,
                push: None,
            }),
            f::Read::ProgramEnvironment => {
                wire::program_environment_answer(&f::ProgramEnvironmentAnswer { environment: Box::new([]) })
            }
            f::Read::Setting(_) => wire::setting_answer(&f::SettingAnswer {
                areas_from: None,
                combine_from: None,
                files: List::with_capacity(0),
                value: None,
                revision: None,
                stock: None,
                inactive: List::with_capacity(0),
            }),
            other => panic!("unexpected family read: {other:?}"),
        }
    }
    fn family_watch(&self, bytes: &[u8]) -> Box<[u8]> {
        let watching = wire::decode_watching(bytes, &f::CEILINGS).expect("family watch");
        match &watching.watch {
            f::Watch::Ways(subject) => {
                assert_eq!(subject.project, PROJECT);
                let panel = if self.beginning {
                    kit::home::starter_ways(false)
                } else {
                    temper_fixtures::client_documents::offered_ways(PROJECT, &[b"goal", b"gather"])
                };
                wire::ways_panel(&panel)
            }
            f::Watch::Changes(subject) => {
                assert_eq!(subject.project, PROJECT, "the project's changes");
                wire::changes_panel(&self.changes)
            }
            f::Watch::Dismissed => {
                let fact = f::PersonFact::GoalFrom(f::GoalFrom { project: PROJECT, chat: 4000, goal: 100, at: RECENT });
                let mut dismissed = List::with_capacity(2);
                dismissed.push(fact).unwrap();
                if !self.beginning {
                    dismissed.push(f::PersonFact::ToBegin(f::ToBegin { project: PROJECT })).unwrap();
                }
                wire::dismissals(&f::Dismissals { dismissed })
            }
            f::Watch::Forges => wire::forges(&f::Forges {
                playground_revision: 0,
                forges: List::with_capacity(0),
                full: List::with_capacity(0),
                linked: true,
            }),
            f::Watch::Dial => panic!("the client no longer watches Away"),
            f::Watch::Status(subject) => {
                assert_eq!(subject.project, PROJECT);
                wire::project_status(&self.status)
            }
            f::Watch::Decided(subject) => {
                assert_eq!(subject.project, PROJECT);
                wire::decisions(&self.decisions())
            }
            f::Watch::Findings(subject) => wire::findings(&f::Findings {
                reds_owed: 0,
                project: subject.project,
                rows: List::with_capacity(0),
                areas: List::with_capacity(0),
                triager: None,
                holder: f::Holder::Party(f::HolderParty { number: PARTY }),
                cut: false,
                areas_from: None,
                roles_from: None,
            }),
            f::Watch::Trials => {
                let record = f::Trials { rows: List::with_capacity(0) };
                record.encode(&f::CEILINGS).expect("trials within ceilings")
            }
            f::Watch::Approvals => wire::approvals(&f::Approvals {
                rows: List::with_capacity(0),
                more: 0,
                follows: List::with_capacity(0),
                stock: List::with_capacity(0),
                role_files: List::with_capacity(0),
            }),
            f::Watch::Devices => wire::devices(&f::Devices { rows: List::with_capacity(0) }),
            other => panic!("unexpected family watch: {other:?}"),
        }
    }
}

fn status(queued: u32) -> f::ProjectStatus {
    f::ProjectStatus {
        project: PROJECT,
        landed: 9,
        main: 9,
        last_landed: Some(RECENT),
        last_main: Some(RECENT),
        read: None,
        read_main: 0,
        writing: false,
        recent_main: List::with_capacity(0),
        writing_since: None,
        brief_deferred: false,
        status_agent: true,
        brief: Some(f::StatusBrief {
            points: List::from_boxed(Box::new([
                b"The fixtures landed.".as_slice().into(),
                b"The fixtures landed. The shop is ready.".as_slice().into(),
            ])),

            purposes: List::with_capacity(0),
            at: RECENT,
            landed: 9,
            main: 9,
            tones: List::with_capacity(0),
        }),
        previous: Some(RECENT - 1),
        seen: 2,
        seen_main: 2,
        queued,
        red: false,
        branch: b"main".as_slice().into(),
        unpaid: false,
    }
}

impl Project {
    fn decisions(&self) -> f::Decisions {
        let mut rows = List::with_capacity(self.decisions);
        for number in 1..=self.decisions {
            rows.push(f::Decision {
                goal: None,
                goal_title: None,
                number,
                task: 9000 + u64::from(number),
                at: RECENT + u64::from(number),
                question: format!("Decision question {number}?").into_bytes().into(),
                took: b"Keep it".as_slice().into(),
                why: b"Keeps the fixture short".as_slice().into(),
                overturned: false,
                reach: f::Reach {
                    kind: f::ReachKind::Wording,
                    class: f::ReachClass::Decide,
                    reason: f::ReachReason::Kind,
                    under: 0,
                    sets: 0,
                    matched: 0,
                    dial: f::ReachDial::AsSet,
                    words: Box::default(),
                },
                facts: Some(f::DecidedTask {
                    title: format!("Decided task {number}").into_bytes().into(),
                    milestone: Some(from(1000, "Decision milestone")),
                    ended: Some(f::DecidedEnd { at: RECENT, done: true }),
                }),
                answered: None,
            })
            .unwrap();
        }
        f::Decisions { project: PROJECT, rows, asked: List::with_capacity(0), cut: false }
    }
}
