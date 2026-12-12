//! adversarial task-page behaviour from design and public events.
#[cfg(test)]
pub(super) use tests::domain_limits;
#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::wildcard_enum_match_arm,
    reason = "this is an ordinary Rust driver, not step code; selectors collect only the requests each assertion reads"
)]
mod tests {
    use jig_client::contract as c;
    use skein_lib::{Duration, Env, List, Queue, RequestLimits, Time, Token, Wall};
    use temper_client_domain::{self as domain, Domain, Event, Limits, Request, forge};
    use temper_client_protocol_wire as wire;
    const TASK: u64 = 9;
    const FORGE: u16 = wire::FORGE;
    #[expect(clippy::arithmetic_side_effects, reason = "the request count is the nonzero constant declared here")]
    pub(crate) fn domain_limits() -> Limits {
        {
            let requests = RequestLimits {
                requests: 4,
                bytes: 262_144,
                out: 16,
                first: Duration::from_millis(10),
                most: Duration::from_millis(80),
                margin: Duration::from_secs(1),
            };
            let client = jig_client::Limits {
                domain: jig_client::DomainLimits {
                    accounts: jig_client::AccountCounts { accounts: 16, sources: 8, sign_ins: 4 },
                    owners: &[jig_client::Spoken {
                        family: temper_client_protocol_wire::FORGE,
                        version: temper_client_protocol_wire::CLIENT_VERSION,
                        layout: temper_client_protocol_wire::CLIENT_LAYOUT,
                    }],
                    requests,
                    ask_bytes: requests.bytes / u64::from(requests.requests),
                    // Session settings, both project reads and the standing needs watch, trials and a running trial task.
                    handles: 19, // Four findings subjects and one live-goals menu.
                    watches: 18, // Four findings subjects and one live-goals menu.
                    turn_bytes: 65536,
                    backoff: jig_client::Backoff { first: Duration::from_millis(10), most: Duration::from_millis(80) },
                    authority: 12,
                    heartbeat: Duration::from_millis(100),
                    // The two project settings reads leave room for the final task read.
                    reads: 9,
                    parts: 8,
                    delegates: 2,
                    document_bytes: 65536,
                    records: 2,
                    kept: 4,
                    projects: 2,
                    text: 32,
                    long_text: 32,
                    turn_text: 32,
                    rows: 2,
                    fields: 4,
                    segments: 9,
                },
                exchanges: 8,
            };

            Limits {
                forge: forge::Limits { field_bytes: 256, checks: 8 },
                client,
                launchpad: 0,
                row_uses: 8,
                window_bytes: None,
                opening: domain::limits::Opening::Weight,
                kept: domain::limits::KeptChats::NONE,
            }
        }
    }
    fn fixture_me(project_name: &[u8]) -> c::Me {
        use jig_client::contract::{self, DocumentText, HeldRole, Me, MeParty, MeProject, Needs, PartyKind};
        let mut projects = List::with_capacity(2);
        projects
            .push(MeProject {
                left_out: 0,
                members: 0,
                defaults: List::with_capacity(0),
                public: None,
                project: 1,
                name: DocumentText::complete(
                    contract::Text::new(skein_lib::bytes::copy_of(project_name), 32).expect("name fits"),
                ),
                role: HeldRole::Policy { role: 1 },
                pool: None,
                templates: List::with_capacity(0),
                creating: None,
                models: List::with_capacity(0),
            })
            .expect("one project");
        let mut second = projects.as_slice()[0].clone();
        second.project = 2;
        second.name = DocumentText::complete(contract::Text::new(Box::from(*b"Second"), 32).expect("name fits"));
        projects.push(second).expect("second project");
        Me {
            charters: List::with_capacity(0),
            providers: List::with_capacity(0),
            providers_cut: false,
            key_bytes: 256,
            redirect_bytes: 256,
            words_bytes: 8192,
            sign_in_expires: Wall::from_nanos(86_400_000_000_000),
            budgets: contract::Budgets::On,
            party: MeParty {
                number: 73,
                kind: PartyKind::Person,
                login: DocumentText::complete(contract::Text::new(Box::from(*b"pat"), 32).expect("login fits")),
                name: DocumentText::complete(contract::Text::new(Box::from(*b"Pat"), 32).expect("name fits")),
            },
            projects,
            needs: Needs { questions: 0, proposals: 0, escalations: 0, person_tasks: 0, words: 0 },
            needs_total: 0,
            updates: contract::Count { value: 0, limited: false },
            results_seen: 0,
            cut: false,
            retention: Duration::from_secs(1000),
            deployment_role: None,
        }
    }

    fn document() -> c::Task {
        let mut parts = jig_client_test_records::task_record();
        parts.chip = jig_client_test_records::owner_waiting_chip_record();
        let record = parts;
        let limits = domain_limits();
        let link =
            jig_client_protocol_link::Limits::new(limits.client.domain, limits.client.exchanges).expect("link limits");
        let mut task = jig_client_protocol_link::translate::documents::task(record, &link).expect("translated task");
        task.chip.task = TASK;
        task.project = 1;
        task.chip.executor = c::ChipExecutor::Procedure { connector: FORGE, kind: 2 };
        task.priority = None;
        task.goal = None;
        task.chip.phase = c::Phase::Active;
        let c::ChipPhaseFacts { phase, details, .. } = task.chip.details.as_mut();
        *phase = c::ChipPhase::Active(c::RunStage::Idle);
        details.project = 1;
        details.executor = c::Executor::Procedure { connector: FORGE, code: 2 };
        details.procedure =
            Some(c::Part { connector: FORGE, kind: c::PartKind::Procedure, key: c::PartKey::Number(TASK) });
        details.observation = None;
        details.ending = None;
        details.live_delegates = 0;
        task.acts = List::with_capacity(0);
        task.waits_on = c::WaitsOn::Nothing;
        task
    }
    fn root_event(root: &mut Domain, event: Event) -> Vec<jig_client::Down> {
        let limits = domain_limits();
        let mut out = Queue::uncapped();
        domain::step(root, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits }, event, &mut out);
        let mut down = Vec::new();
        while let Some(request) = out.pop() {
            if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: value } } = request {
                down.push(value);
            }
        }
        down
    }
    fn up(root: &mut Domain, up: jig_client::Up) -> Vec<jig_client::Down> {
        root_event(root, Event::Client { event: jig_client::Event::Up { up } })
    }
    fn deliver(root: &mut Domain, watch: Token, value: c::Delivery) -> Vec<jig_client::Down> {
        up(root, jig_client::Up::Watched { watch, event: c::WatchEvent::Delivered(value) })
    }
    fn opened(document: c::Task) -> (Domain, Token, Token, Vec<jig_client::Down>) {
        opened_with_tree(document, true)
    }
    fn opened_with_tree(document: c::Task, supply_tree: bool) -> (Domain, Token, Token, Vec<jig_client::Down>) {
        let mut root = domain::unlinked(&domain_limits(), 11);
        let mut requests = root_event(
            &mut root,
            Event::Start { address: domain::Address::Task { task: TASK }, kept: List::with_capacity(0), with: None },
        );
        // Successful sign-in ends the pre-sign-in read; its owner asks anew
        // before the first me (client/root.md, 1.4). Keep that output too.
        let before_sign_in = requests.len();
        for event in [
            jig_client::Event::StartUnlinked { kept: List::with_capacity(0) },
            jig_client::Event::SignIn { with: jig_client::With::Transport },
            jig_client::Event::Up { up: jig_client::Up::Served { served: true } },
        ] {
            requests.extend(root_event(&mut root, Event::Client { event }));
        }
        let mut task_watch = None;
        let mut tree_watch = None;
        let me_watch = Token::new(0);
        for request in &requests {
            if let jig_client::Down::Open { watch, subject: jig_client::Watchable::Jig(subject), .. } = request {
                match subject {
                    c::Subject::Task { task: TASK } => task_watch = Some(*watch),
                    c::Subject::Tree { .. } => tree_watch = Some(*watch),
                    _ => (),
                }
            }
        }
        let mut after = requests.split_off(before_sign_in);
        after.extend(deliver(&mut root, me_watch, c::Delivery::Me(Box::new(fixture_me(b"Shop")))));
        let task_watch = task_watch.expect("task watch");
        after.extend(deliver(&mut root, task_watch, c::Delivery::Task(Box::new(document.clone()))));
        let tree_watch = tree_watch.expect("tree watch");
        if supply_tree {
            after.extend(deliver(&mut root, tree_watch, tree(&document)));
        }
        (root, task_watch, tree_watch, after)
    }
    fn tree(document: &c::Task) -> c::Delivery {
        c::Delivery::Tree(Box::new(c::Tree {
            root: document.chip.clone(),
            rows: List::with_capacity(0),
            folded: List::with_capacity(0),
            held_below: 0,
            next: None,
        }))
    }
    fn words(bytes: &[u8]) -> c::DocumentText {
        c::DocumentText::complete(c::Text::new(bytes.into(), 32).expect("fixture words fit"))
    }
    fn phase(task: &mut c::Task, value: c::ChipPhase) {
        task.chip.phase = value.compact();
        let c::ChipPhaseFacts { phase, .. } = task.chip.details.as_mut();
        *phase = value;
    }
    fn details(task: &mut c::Task) -> &mut c::ChipDetails {
        let c::ChipPhaseFacts { details, .. } = task.chip.details.as_mut();
        details
    }
    fn agent() -> c::Task {
        let mut task = document();
        phase(&mut task, c::ChipPhase::Active(c::RunStage::Idle));
        task.chip.executor = c::ChipExecutor::Agent { charter: 1, scope: None, kind: None };
        details(&mut task).executor = c::Executor::Agent { charter: 1 };
        details(&mut task).procedure = None;
        details(&mut task).attempt = None;
        details(&mut task).run_since = None;
        task.chip.title = words(b"QA agent brief");
        task.spec.specification.words = words(b"QA agent specification");
        task.label = 0;
        task.lineage_chips = List::with_capacity(0);
        task.dependencies = List::with_capacity(0);
        task.dependency_facts = List::with_capacity(0);
        task.hold = None;
        task.result = None;
        task
    }
    fn goal() -> c::Task {
        let mut task = agent();
        task.priority = Some(1);
        task.goal = Some(TASK);
        details(&mut task).live_delegates = 17;
        task
    }
    fn finish(task: &mut c::Task, ending: c::ChipEnding) {
        phase(task, c::ChipPhase::Ended);
        details(task).ending = Some(ending.clone());
        details(task).ended_at = Some(Wall::EPOCH);
        task.result = Some(c::TaskResult::Ending(Box::new(ending)));
    }
    fn reads(requests: &[jig_client::Down]) -> Vec<(Token, c::Read)> {
        requests
            .iter()
            .filter_map(|request| match request {
                jig_client::Down::Read { read, what: jig_client::Readable::Jig(what) } => Some((*read, what.clone())),
                _ => None,
            })
            .collect()
    }
    fn activity_reads(requests: &[jig_client::Down]) -> Vec<Token> {
        reads(requests)
            .into_iter()
            .filter_map(|(read, what)| if let c::Read::Activity { .. } = what { Some(read) } else { None })
            .collect()
    }
    fn answer(root: &mut Domain, read: Token, value: c::ReadValue) -> Vec<jig_client::Down> {
        up(root, jig_client::Up::ReadDone { read, result: jig_client::Readout::Jig(c::ReadResult::Value(value)) })
    }
    fn empty_activity() -> c::ReadValue {
        c::ReadValue::Activity(Box::new(c::ActivityPage {
            rows: List::with_capacity(0),
            before: None,
            after: None,
            cut: false,
        }))
    }
    fn activity(position: u64) -> c::ReadValue {
        let mut rows = List::with_capacity(1);
        rows.push(crate::documents::line(
            position,
            Wall::EPOCH,
            c::Activity::Heard(c::Word {
                number: position,
                from: c::Requester::Task(1),
                kind: c::MessageKind::Words,
                words: c::Text::new(b"Activity at read watermark".as_slice().into(), 32).expect("news fits"),
                at: Wall::EPOCH,
                hits: 1,
                eligible: true,
            }),
        ))
        .expect("one activity");
        c::ReadValue::Activity(Box::new(c::ActivityPage { rows, before: None, after: None, cut: false }))
    }
    fn went(root: &mut Domain, address: domain::Address) -> Vec<jig_client::Down> {
        root_event(root, Event::Went { place: domain::Place::Address(address) })
    }

    // client/pages/goal.md 2: "reads an ended goal's document once more when its watch ends";
    // jig's client/domain/contract/watches.md 1.2: an ended subject is read for its end.
    #[test]
    fn goal_watch_end_reads_and_keeps_the_final_document() {
        let (mut root, watch, _, mut opening) = opened(goal());
        while let Some(request) = opening.pop() {
            if let jig_client::Down::Read { read, what: jig_client::Readable::Jig(_) } = request {
                opening.extend(up(
                    &mut root,
                    jig_client::Up::ReadDone {
                        read,
                        result: jig_client::Readout::Jig(c::ReadResult::None(c::ReadNone::Unknown)),
                    },
                ));
            }
        }
        let requests = up(&mut root, jig_client::Up::WatchEnded { watch, end: c::WatchEnd::SubjectEnded });
        let terminal = reads(&requests).into_iter().find(|(_, what)| *what == c::Read::Task { task: TASK });
        let (read, _) = terminal.expect("watch ending requests final task");
        let mut task = goal();
        finish(&mut task, c::ChipEnding::Done(c::ResultValue::Report(words(b"Final goal report"))));
        drop(answer(&mut root, read, c::ReadValue::Task(Box::new(task.clone()))));
        assert_eq!(
            root.pages().task().expect("task page").document(root.client()),
            Some(&task),
            "final document remains readable"
        );
    }

    // client/pages/task.md 2: latest thread page "read again on each change of the document";
    // the chat's bounded thread holds one page read at a time.
    #[test]
    fn agent_document_changes_coalesce_the_latest_activity_read() {
        let (mut root, watch, _, requests) = opened(agent());
        let initial = activity_reads(&requests).into_iter().next().expect("initial latest activity read");
        let mut task = agent();
        task.activity = 42;
        task.changed = Wall::from_nanos(42);
        let changed = deliver(&mut root, watch, c::Delivery::Task(Box::new(task)));
        assert!(activity_reads(&changed).is_empty(), "one outstanding latest read: {changed:?}");
        let followup = answer(&mut root, initial, activity(1));
        let reads = activity_reads(&followup);
        assert_eq!(reads.len(), 1, "new document invalidation is read after the outstanding page");
        let read = reads.into_iter().next().expect("coalesced activity read");
        let settled = answer(&mut root, read, activity(42));
        assert!(activity_reads(&settled).is_empty(), "no uncaused third read");
    }

    // client/pages/task.md 2: an agent's task is "no priority" and has a thread,
    // while ended delegate queries belong to goals and procedures (5.8, 5.10).
    #[test]
    fn untracked_agent_reads_activity_without_an_ended_children_query() {
        let (root, _, _, requests) = opened(agent());
        assert!(!activity_reads(&requests).is_empty(), "agent's latest thread is read");
        assert!(
            reads(&requests)
                .iter()
                .find_map(|(_, what)| if let c::Read::Tasks { query, .. } = what { Some(query) } else { None })
                .is_none(),
            "agent does not read ended children"
        );
        assert_eq!(root.pages().task().expect("agent").shape, domain::pages::task::Shape::Agent);
        assert!(root.pages().task().expect("agent").ended.is_none());
    }

    // client/pages/task.md 2: a live run has a run watch, no run out ends it as a chat's;
    // 3.5: "Leaving releases the page" including its run and conversation.
    #[test]
    fn leaving_agent_releases_its_run_and_drops_late_thread_answers() {
        let mut task = agent();
        phase(&mut task, c::ChipPhase::Active(c::RunStage::Running { attempt: 2 }));
        details(&mut task).attempt = Some(2);
        let (mut root, _, _, requests) = opened(task);
        let activity = activity_reads(&requests).into_iter().next().expect("thread read");
        let run = requests
            .iter()
            .find_map(|request| match request {
                jig_client::Down::Open {
                    watch, subject: jig_client::Watchable::Jig(c::Subject::Run { .. }), ..
                } => Some(*watch),
                _ => None,
            })
            .expect("live run watch");
        drop(up(&mut root, jig_client::Up::Watched { watch: run, event: c::WatchEvent::Opened }));
        let left = went(&mut root, domain::Address::Chats { filter: domain::ChatsFilter::All });
        assert!(left.contains(&jig_client::Down::Close { watch: run }), "navigation closes run: {left:?}");
        drop(answer(&mut root, activity, empty_activity()));
        assert!(root.pages().task().is_none(), "late activity cannot resurrect page");
    }

    // client/pages/task.md 2: an agent's task has "no priority" and its thread:
    // 5.11's untracking changes the document to an agent's page, which reads it.
    #[test]
    fn untracking_opens_the_agents_thread() {
        let (mut root, watch, _, requests) = opened(goal());
        // Complete the goal's initial page before changing shape. A pending
        // latest read coalesces changes, as the agent test above checks.
        let initial = activity_reads(&requests).into_iter().next().expect("goal's initial activity read");
        drop(answer(&mut root, initial, empty_activity()));
        let requests = deliver(&mut root, watch, c::Delivery::Task(Box::new(agent())));
        let task = root.pages().task().expect("task page");
        assert_eq!(task.shape, domain::pages::task::Shape::Agent);
        assert_eq!(activity_reads(&requests).len(), 1, "agent opens its own thread");
    }

    // client/pages/goal.md 2's ended-delegate page belongs to a goal's shape; the
    // README does not say whether 5.11's untracking releases it.
    #[test]
    #[ignore = "backlog: an untracked goal's page keeps its goal-only ended page (Task.ended stays Some under Shape::Agent); nothing draws it, and README 5.8/5.11 do not say it is released"]
    fn untracking_releases_the_goals_ended_page() {
        let (mut root, watch, _, _) = opened(goal());
        drop(deliver(&mut root, watch, c::Delivery::Task(Box::new(agent()))));
        let task = root.pages().task().expect("task page");
        assert_eq!(task.shape, domain::pages::task::Shape::Agent);
        assert!(task.ended.is_none(), "untracked agent no longer owns a goal's ended page");
    }
}
