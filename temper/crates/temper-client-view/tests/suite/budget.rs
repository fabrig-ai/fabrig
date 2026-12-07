//! Linked-root cold opens, not a driver that injects already translated page facts.
#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    clippy::wildcard_enum_match_arm,
    reason = "ordinary Rust domain world inspects typed wire records and semantic trees"
)]
mod tests {
    extern crate alloc;
    use alloc::collections::BTreeSet;
    use jig_client_protocol_wire as w;
    use jig_client_protocol_wire::Record as _;
    use skein_lib::{Duration, Env, List, Queue, Reader, Time, Wall};
    use temper_client_domain::{
        self as domain, Address, Event, GoalsFilter, Request,
        pages::{Budget, work::BUDGET},
    };
    use temper_client_view_kit::{
        self as kit,
        engine::{Engine, page_requests},
    };
    mod fixture;
    mod home;
    mod resume;
    mod steady;
    mod waits;
    use fixture::{NOW, PROJECT, Project};

    fn env() -> Env<domain::Limits> {
        Env { now: Time::ZERO, wall: NOW, limits: fixture::limits() }
    }
    fn take(out: &mut Queue<Request>) -> Vec<jig_client::Request> {
        let mut sent = Vec::new();
        while let Some(request) = out.pop() {
            match request {
                Request::Client { request: jig_client::Request::Save { .. } | jig_client::Request::Erase { .. } } => {}
                Request::Client { request } => sent.push(request),
                other => panic!("unexpected root request: {other:?}"),
            }
        }
        sent
    }
    fn contains(haystack: &[u8], needle: impl AsRef<[u8]>) {
        let haystack = core::str::from_utf8(haystack).expect("visible text is UTF-8");
        let needle = core::str::from_utf8(needle.as_ref()).expect("fixture text is UTF-8");
        assert!(haystack.contains(needle), "missing {needle:?} in {haystack:?}");
    }
    /// Check complete titles and paths by lookup first. Phrases can cross runs,
    /// so a miss still checks the concatenated text of the same subtree.
    struct MainText<'a> {
        runs: BTreeSet<&'a [u8]>,
        text: Box<[u8]>,
    }
    impl<'a> MainText<'a> {
        fn new(main: &'a [skein_ui::Node]) -> Self {
            let text = kit::nodes_text(main);
            assert!(core::str::from_utf8(&text).is_ok(), "visible text is UTF-8");
            let runs = main.iter().flat_map(|node| node.text.iter()).map(|run| run.text.as_ref()).collect();
            Self { runs, text }
        }
        fn assert_contains(&self, needle: impl AsRef<[u8]>) {
            let needle = needle.as_ref();
            if !self.runs.contains(needle) {
                contains(&self.text, needle);
            }
        }
    }
    fn page_members(batch: &w::Batch) -> Vec<String> {
        let mut order = Vec::new();
        for member in &batch.members {
            let (subject, watch) = match member {
                w::Member::Open(open) => ((&open.subject), true),
                w::Member::Read(read) => (read, false),
                w::Member::Close(_) => panic!("no cold-open closing"),
            };
            match &subject.owner {
                w::Owner::Jig if watch => {
                    match w::Subject::decode(&w::CEILINGS, &mut Reader::new(subject.record.as_ref())).expect("subject")
                    {
                        w::Subject::Tasks(tasks) => {
                            assert!(tasks.query.phase.is_none(), "no phase-class watches in the page batch");
                            if tasks.query.work_roots {
                                order.push("roots".into());
                            } else if tasks.window == 1 {
                                order.push(format!("rail {}", tasks.query.label.expect("rail label")));
                            } else if tasks.query.label != Some(3) {
                                order.push(format!("watch {}", tasks.query.label.expect("page label")));
                            }
                        }
                        w::Subject::Summary(summary) if summary.project == PROJECT => order.push("summary".into()),
                        w::Subject::Inbox(inbox) if inbox.project == Some(PROJECT) => order.push("needs".into()),
                        _ => {}
                    }
                }
                w::Owner::Jig => {
                    match w::Read::decode(&w::CEILINGS, &mut Reader::new(subject.record.as_ref())).expect("read") {
                        w::Read::Tasks(tasks) => {
                            if tasks.query.work_roots {
                                order.push("work-ended".into());
                            } else {
                                order.push(format!("read {}", tasks.query.label.expect("page label")));
                            }
                        }
                        w::Read::Inbox(_) => panic!("Work reads no inbox page"),
                        _ => {}
                    }
                }
                w::Owner::Family(_) if watch => {
                    use temper_client_protocol_wire::{self as wire, v1 as f};
                    let envelope = w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(subject.record.as_ref()))
                        .expect("family scope and window");
                    match &wire::decode_watching(envelope.record.as_ref(), &f::CEILINGS).expect("watch").watch {
                        f::Watch::Changes(_) => order.push("changes".into()),
                        f::Watch::Status(_) => order.push("status".into()),
                        f::Watch::Ways(ways) => {
                            assert_eq!(ways.project, PROJECT);
                            order.push("ways".into());
                        }
                        _ => {}
                    }
                }
                w::Owner::Family(_) => {}
            }
        }
        order
    }
    fn drawn_flight(tree: &skein_ui::Tree, project: &Project, main: &MainText<'_>) {
        for piece in project.work_roots() {
            let title = piece.chip.title.bytes();
            main.assert_contains(title);
            let row = tree
                .nodes()
                .iter()
                .enumerate()
                .filter(|(_, node)| node.styles.as_slice().contains(&temper_client_view::look::FLIGHT_LINE))
                .find_map(|(at, node)| {
                    let end =
                        at.checked_add(usize::try_from(node.size).expect("flight line size")).expect("flight line end");
                    let row = &tree.nodes()[at..end];
                    row.iter()
                        .any(|node| node.role == skein_ui::Role::Link && node.name.as_deref() == Some(title))
                        .then_some(row)
                })
                .expect("milestone line contains its title");
            assert!(row.iter().any(|node| {
                node.role == skein_ui::Role::Button && node.states.as_slice().contains(&skein_ui::State::Collapsed)
            }));
            assert_eq!(row.iter().filter(|node| node.role == skein_ui::Role::Link).count(), 1);
        }
    }

    fn drawn_history(tree: &skein_ui::Tree, project: &Project, main: &[skein_ui::Node]) {
        use skein_ui::Role;
        let text = MainText::new(main);
        drawn_flight(tree, project, &text);
        text.assert_contains(format!("{} in flight.", project.work_roots().count()));
        assert!(kit::find(tree, Role::Region, b"Ended").is_some());
        assert!(!text.runs.contains(b"Landed, last 24 h".as_slice()));
        for (index, row) in project.ended_work().enumerate() {
            let title = row.chip.title.bytes();
            assert!(kit::find(tree, Role::Link, title).is_some(), "ended title: {title:?}");
            if index < 2 {
                let word = if index == 0 { "✓ landed" } else { "– closed" };
                text.assert_contains(word);
            }
        }
    }

    fn drawn(tree: &skein_ui::Tree, project: &Project, address: &Address) {
        let text = kit::text(tree);
        let nodes = tree.nodes();
        let index = nodes.iter().rposition(|node| node.role == skein_ui::Role::Main).expect("fixture main");
        let end = index
            .checked_add(usize::try_from(nodes[index].size).expect("fixture subtree fits"))
            .expect("fixture index fits");
        let main = &nodes[index..end];
        contains(&text, "Shop");
        // A full rail window of other projects has no badge for this project.
        let rail = if let Address::Home { .. } = address {
            format!(
                "Needs you {}",
                project.needs.len().checked_add(usize::try_from(project.extra_needs).unwrap()).unwrap()
            )
        } else if project.full_rail {
            "Needs you".into()
        } else {
            "Needs you 1".into()
        };
        assert!(
            tree.nodes()
                .iter()
                .any(|node| node.role == skein_ui::Role::Link && node.name.as_deref() == Some(rail.as_bytes())),
            "rail's Needs count"
        );
        match address {
            Address::Home { .. } => {
                let main = MainText::new(main);
                drawn_flight(tree, project, &main);
                assert!(skein_lib::bytes::find(&main.text, b"Nested goal").is_none());
                assert!(skein_lib::bytes::find(&main.text, b"31 spent of 100").is_none());
                for queue in &project.changes.queues {
                    for change in &queue.changes {
                        assert!(!main.runs.contains(change.title.as_ref()), "queue facts alone do not add a Work line");
                    }
                }
                for landed in &project.changes.landed_default {
                    main.assert_contains(&landed.title);
                }
                assert!(skein_lib::bytes::find(&main.text, "Drafts ·".as_bytes()).is_none());
                let flight = format!("In flight · {}", project.work_roots().count());
                let landed = format!("Landed, last 24 h · {}", project.changes.landed_default.len());
                for name in [flight, landed] {
                    assert!(kit::find(tree, skein_ui::Role::Region, name.as_bytes()).is_some(), "{name}");
                }
            }
            Address::WorkOverview { .. } => drawn_history(tree, project, main),
            Address::Goals { filter, .. } => {
                for (ended, lines) in [(false, &project.goals), (true, &project.ended)] {
                    for (n, line) in lines.iter().enumerate() {
                        let shown = match filter {
                            GoalsFilter::All => true,
                            GoalsFilter::Needs => !ended && n == 0,
                            GoalsFilter::Live => !ended && n != 0,
                            GoalsFilter::Ended => ended,
                        };
                        let prefix = [line.chip.title.bytes(), " · ".as_bytes()].concat();
                        let row = tree.nodes().iter().enumerate().find(|(_, node)| {
                            node.styles.as_slice().contains(&temper_client_view::look::GOALS_ROW)
                                && node.name.as_ref().is_some_and(|name| name.starts_with(&prefix))
                        });
                        assert_eq!(
                            row.is_some(),
                            shown,
                            "filter {filter:?}: {}",
                            String::from_utf8_lossy(line.chip.title.bytes())
                        );
                        if let Some((index, _)) = row {
                            let row_text = kit::node_text(tree, index);
                            contains(&row_text, format!("Headline {} {n}", if ended { "ended" } else { "live" }));
                            contains(
                                &row_text,
                                if ended {
                                    "landed"
                                } else if n == 0 {
                                    "needs you"
                                } else {
                                    "running"
                                },
                            );
                            contains(&row_text, "2 / 3");
                        }
                    }
                }
            }
            Address::Changes { .. } => {
                let main = MainText::new(main);
                main.assert_contains("On the way · ");
                main.assert_contains(" on the way.");
                main.assert_contains("into main, newest first");
                for queue in &project.changes.queues {
                    for change in &queue.changes {
                        main.assert_contains(&change.title);
                    }
                }
                for change in &project.changes.landed {
                    main.assert_contains(&change.title);
                }
            }
            _ => panic!("Work's family only"),
        }
    }
    struct Page {
        root: domain::Domain,
        view: temper_client_view::View,
        out: Queue<Request>,
        engine: Engine,
    }
    impl Page {
        fn open(address: Address, kept: List<jig_client::Record>, me: w::Me) -> Self {
            let limits = fixture::limits();
            let root = domain::new(&limits, 11);
            let words = kit::browser_words();
            let view_limits = temper_client_view::Limits::of(&limits, &words).expect("stock view limits");
            let view = temper_client_view::View::new(&view_limits, &limits, words, kit::FORGE);
            let mut page = Self { root, view, out: Queue::uncapped(), engine: Engine::new(me) };
            domain::step(
                &mut page.root,
                &env(),
                Event::Start { address, kept, with: Some(jig_client::With::Transport) },
                &mut page.out,
            );
            page.settle();
            page
        }
        fn receive(&mut self, events: impl IntoIterator<Item = jig_client::Event>) {
            for event in events {
                domain::step(&mut self.root, &env(), Event::Client { event }, &mut self.out);
            }
            self.settle();
        }
        fn settle(&mut self) {
            domain::settle(&mut self.root, &env(), &mut self.out);
            domain::take(&mut self.root, &env(), &mut self.out);
        }
        fn draw(&mut self) {
            temper_client_view::build(&mut self.view, &self.root, NOW, &mut Queue::uncapped());
        }
        fn take(&mut self) -> Vec<jig_client::Request> {
            let mut sent = Vec::new();
            while !self.out.is_empty() {
                let mut storing = false;
                while let Some(request) = self.out.pop() {
                    match request {
                        Request::Client {
                            request: jig_client::Request::Save { .. } | jig_client::Request::Erase { .. },
                        } => storing = true,
                        Request::Client { request } => sent.push(request),
                        other => panic!("unexpected root request: {other:?}"),
                    }
                }
                if storing {
                    self.receive([jig_client::Event::Stored]);
                }
            }
            sent
        }
        fn wave(&mut self, sent: &[jig_client::Request], project: &Project) {
            let events = self.engine.wave(sent, |subject, watch| project.answer(subject, watch));
            self.receive(events);
        }
    }
    fn open_work(address: Address, bounded: bool, kept: List<jig_client::Record>) -> Budget {
        let project = Project::new(bounded);
        let (cost, _) = drive_work(address, &project, kept);
        cost
    }
    fn drive_work(address: Address, project: &Project, kept: List<jig_client::Record>) -> (Budget, Page) {
        let reload = !kept.is_empty();
        let mut page = Page::open(address.clone(), kept, project.me());
        let mut cost = Budget { waves: 0, requests: 0 };
        loop {
            let sent = page.take();
            let count = page_requests(&sent);
            if count == 0 {
                assert!(sent.is_empty(), "the whole page sends nothing more: {sent:?}");
                break;
            }
            cost.waves = cost.waves.checked_add(1).expect("waves");
            cost.requests = cost.requests.checked_add(count).expect("requests");
            let openings = sent
                .iter()
                .filter_map(|request| {
                    if let jig_client::Request::Exchange { message: jig_client::Message::Watch(bytes), .. } = request {
                        Some(w::Open::decode(&w::CEILINGS, &mut Reader::new(bytes)).expect("opening"))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            assert!(
                cost.waves <= BUDGET.waves && cost.requests <= BUDGET.requests,
                "{address:?}, {cost:?}, sent {sent:?}, openings {openings:?}"
            );
            if cost.waves == 1 {
                assert_eq!(count, 1);
                let [jig_client::Request::OpenStream { .. }] = sent.as_slice() else {
                    panic!("stream alone before the hello: {sent:?}")
                };
            } else {
                assert_eq!(count, 1);
            }
            page.wave(&sent, project);
            assert_eq!(
                page.engine.keyed.len(),
                if reload && cost.waves == 2 { 2 } else { 0 },
                "kept routes wait for the hello's party confirmation, then leave beside the batch"
            );
        }
        let root = &page.root;
        assert_eq!(cost, BUDGET);
        assert_eq!(page.engine.batches.len(), 1);
        assert_eq!(page.engine.replaces, [if reload { Some([7; 16]) } else { None }]);
        if reload {
            assert_eq!(
                page.engine.keyed.iter().map(|request| request.key).collect::<Vec<_>>(),
                [[11; 16], [12; 16]],
                "each retained key keeps its route and identity"
            );
        }
        let members: &[&str] = match address {
            Address::Changes { .. } => {
                assert!(root.pages().goals().is_none());
                assert!(root.pages().milestones().is_none());
                assert!(root.pages().chats().is_none());
                &["ways", "roots", "changes"]
            }
            Address::WorkOverview { .. } => {
                assert!(root.pages().goals().is_none());
                assert!(root.pages().milestones().is_none());
                assert!(root.pages().chats().is_none());
                &["ways", "roots", "work-ended", "needs", "changes", "rail 8", "read 8", "rail 9", "read 9"]
            }
            _ => {
                assert!(root.pages().goals().expect("goals").known(root.client()));
                assert!(root.pages().milestones().expect("milestones").known(root.client()));
                assert!(root.pages().chats().expect("chats").known(root.client()));
                &["watch 8", "read 8", "needs", "watch 9", "read 9", "watch 7", "read 7", "changes"]
            }
        };
        assert_eq!(page_members(&page.engine.batches[0]), members);
        page.draw();
        drawn(page.view.tree(), project, &address);
        (cost, page)
    }
    fn both(address: Address) {
        let small = open_work(address.clone(), false, List::with_capacity(0));
        let bounded = open_work(address, true, List::with_capacity(0));
        assert_eq!(small, bounded);
    }
    fn kept() -> List<jig_client::Record> {
        let limits = fixture::limits();
        let mut client = jig_client::Client::new(&limits.client, 11).expect("linked client");
        let mut out = Queue::uncapped();
        for event in [
            jig_client::Event::Start { kept: List::with_capacity(0) },
            jig_client::Event::SignIn { with: jig_client::With::Transport },
            Engine::new(fixture::me()).hello(),
            jig_client::Event::Send {
                key: jig_client::Key { asker: domain::owner::Owner::Pages.asker(), number: 11 },
                name: Some([11; 16]),
                request: jig_client::Ask::Jig(Box::new(jig_client::contract::Ask::Stop {
                    project: PROJECT,
                    task: 9001,
                    reason: jig_client::contract::Text::new(Box::from(b"Parking the task".as_slice()), u32::MAX)
                        .expect("fixture reason fits"),
                })),
            },
            jig_client::Event::Send {
                key: jig_client::Key { asker: domain::owner::Owner::Pages.asker(), number: 12 },
                name: Some([12; 16]),
                request: jig_client::Ask::Jig(Box::new(jig_client::contract::Ask::Stop {
                    project: PROJECT,
                    task: 9002,
                    reason: jig_client::contract::Text::new(Box::from(b"Parking the task".as_slice()), u32::MAX)
                        .expect("fixture reason fits"),
                })),
            },
        ] {
            client.step(Time::ZERO, NOW, event, &mut out);
            client.settle(Time::ZERO, NOW, &mut out);
        }
        let mut records = List::uncapped();
        while let Some(request) = out.pop() {
            if let jig_client::Request::Save { records: saved } = request {
                for record in saved.into_boxed() {
                    records.push(record).expect("saved records");
                }
            }
        }
        assert_eq!(records.len(), 3, "stream identity and two requests are kept");
        records
    }
    #[test]
    fn reload_does_not_wait_for_kept_keyed_requests() {
        open_work(Address::Changes { project: PROJECT }, false, kept());
    }
    #[test]
    fn work_all() {
        for bounded in [false, true] {
            let project = Project::new(bounded);
            let (cost, mut page) = home::cold(&project, List::with_capacity(0), false);
            home::open_dashboard(&mut page);
            assert!(page.take().is_empty(), "Dashboard uses Home's reads without another exchange");
            page.draw();
            drawn(page.view.tree(), &project, &home::address());
            assert_eq!(cost, BUDGET);
        }
    }
    #[test]
    fn work_draws_live_and_ended_in_one_opening_batch() {
        both(Address::WorkOverview { project: PROJECT });
    }
    #[test]
    fn goals_all() {
        both(Address::Goals { project: PROJECT, filter: GoalsFilter::All });
    }
    #[test]
    fn goals_needs() {
        both(Address::Goals { project: PROJECT, filter: GoalsFilter::Needs });
    }
    #[test]
    fn goals_live() {
        both(Address::Goals { project: PROJECT, filter: GoalsFilter::Live });
    }
    #[test]
    fn goals_ended() {
        both(Address::Goals { project: PROJECT, filter: GoalsFilter::Ended });
    }
    #[test]
    fn changes() {
        both(Address::Changes { project: PROJECT });
    }
}
