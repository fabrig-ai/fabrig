//! Quiet-point evidence for finding delivery and receipts (temper/docs/design/domain/finding-holdings.md, 11).
use super::*;
use forge::HoldingState;
use jig_domain_core::{CoreRecord, Record as Core};
use jig_domain_host as host;
use skein_lib::{Duration, Wall};
use std::collections::BTreeMap;
use temper_engine_domain_world::protocol;

const PACE: Duration = Duration::from_secs(30 * 60);
const SIX_HOURS: Duration = Duration::from_secs(6 * 60 * 60);

type Attempt = (u64, u64);

#[derive(Default)]
struct Offers {
    page: BTreeSet<u64>,
    brief: BTreeSet<u64>,
    read: Option<u64>,
}

/// The worker's delivered offers and the store's committed turns, not jig's receipt log.
#[derive(Default)]
pub(super) struct Evidence {
    deliveries: usize,
    transactions: usize,
    offers: BTreeMap<Attempt, Offers>,
    entries: BTreeMap<(u64, u32, u64), u64>,
    taken: BTreeSet<(Attempt, u64, Wall)>,
}

fn filings(driver: &Driver) -> impl Iterator<Item = &forge::Finding> {
    driver.store.rows.values().filter_map(|record| match record {
        Record::Forge { row } => match row.as_ref() {
            forge::Stored::Finding(finding) => Some(finding),
            _ => None,
        },
        Record::Core(_) => None,
    })
}

fn brief_holdings(run: &engine::Assignment) -> Option<&[u8]> {
    run.sections.iter().find_map(|section| match &section.body {
        engine::BriefBody::Text(words) if section.kind == engine::BriefKind::Core(jig_domain_brief::Core::Holdings) => {
            Some(words.as_ref())
        }
        _ => None,
    })
}

impl Evidence {
    fn observe(&mut self, driver: &Driver) {
        // A step that commits a turn only reads from earlier deliveries. Any
        // relays it unlocks are offers for later turns, not this one.
        for writes in &driver.transactions[self.transactions..] {
            for write in writes {
                let engine::Write::Save(Record::Core(Core::Core(CoreRecord::Turn(turn)))) = write else { continue };
                let attempt = (turn.task, turn.attempt);
                if let Some(offers) = self.offers.get_mut(&attempt) {
                    self.taken
                        .extend(std::mem::take(&mut offers.brief).into_iter().map(|entry| (attempt, entry, turn.at)));
                    if let Some(read) = turn.read {
                        offers.read = Some(read);
                        offers.page.retain(|&entry| {
                            if entry > read {
                                return true;
                            }
                            self.taken.insert((attempt, entry, turn.at));
                            false
                        });
                    }
                }
            }
        }
        self.transactions = driver.transactions.len();
        for delivery in &driver.delivered[self.deliveries..] {
            match delivery {
                Delivery::Assigned { assignment: run, .. } => {
                    let offers = self.offers.entry((run.task, run.attempt)).or_default();
                    offers.page.extend(run.messages.iter().map(|message| message.number));
                    if let Some(text) = brief_holdings(run) {
                        for holding in driver.task(run.task).into_iter().flat_map(tasks::TaskRecord::connector_holdings)
                        {
                            let Some(entry) = holding.entry else { continue };
                            let line = [holding.subject.as_ref(), b": ", holding.line.as_ref()].concat();
                            if text.split(|&byte| byte == b'\n').any(|words| words == line) {
                                offers.brief.insert(entry);
                            }
                        }
                    }
                }
                Delivery::Link { down: host::LinkDown::Message { run, attempt, name, .. }, .. } => {
                    self.offers.entry((run.raw(), attempt.raw())).or_default().page.insert(name.raw());
                }
                _ => {}
            }
        }
        self.deliveries = driver.delivered.len();
    }

    pub(super) fn check(&mut self, driver: &Driver, seed: u64, step: impl std::fmt::Debug) {
        self.observe(driver);
        let doc = findings_document(&driver.root, 1, 1, forge::FindingsFilter::Triage { state: None, mine: false });
        let core = test_access::core(driver.root.test_engine());
        let mut kept = BTreeMap::new();
        for task in core.tasks.view_tasks().iter().filter_map(|view| driver.task(view.number)) {
            for holding in task.connector_holdings().iter().filter(|holding| holding.connector == 0) {
                assert!(
                    kept.insert(holding.subject.as_ref(), (task.number, holding)).is_none(),
                    "seed {seed:#x} step {step:?}: one task per live holding: {holding:?}"
                );
            }
        }
        let now = driver.env.wall.as_nanos();
        for finding in filings(driver) {
            let number = finding.number;
            let context = || format!("seed {seed:#x}, step {step:?}, finding 1/{number}");
            let holder = match finding.state {
                forge::FindingState::New if finding.cleared.is_none() => match expected(driver, finding, &doc) {
                    forge::Holder::Task(task) => Some(task),
                    _ => None,
                },
                forge::FindingState::Routed if finding.cleared.is_none() => {
                    finding.goal.filter(|&t| is_live(driver, t))
                }
                _ => None,
            };
            let holding = finding.holding.as_ref().unwrap_or_else(|| panic!("{}: no record holding", context()));
            assert_eq!(holding.holder, holder, "{}: task holder disagrees with assignment", context());
            if holder.is_some() {
                assert!(holding.generation > 0, "{}: task holding has no generation", context());
            } else {
                assert_eq!(holding.state, HoldingState::Settled, "{}: no task holds this finding", context());
            }
            let subject = format!("finding 1/{number}");
            let jig = kept.remove(subject.as_bytes());
            if let Some(task) =
                holder.filter(|_| !matches!(holding.state, HoldingState::Blocked | HoldingState::Settled))
            {
                let (owner, jig) = jig.unwrap_or_else(|| panic!("{}: jig lost the holding", context()));
                assert_eq!((owner, jig.generation), (task, holding.generation), "{}: wrong jig generation", context());
                if let Some(entry) = jig.entry {
                    let previous = self.entries.insert((task, number, holding.generation), entry);
                    assert!(previous.is_none_or(|old| old == entry), "{}: entry changed in its generation", context());
                }
            } else {
                assert!(jig.is_none(), "{}: jig kept a blocked or settled holding", context());
            }
            assert_state(&self.entries, &self.taken, number, holding, now, context);
        }
        assert!(kept.is_empty(), "seed {seed:#x} step {step:?}: jig holds findings missing from the forge: {kept:?}");
    }
}

fn assert_state(
    entries: &BTreeMap<(u64, u32, u64), u64>,
    taken: &BTreeSet<(Attempt, u64, Wall)>,
    number: u32,
    holding: &forge::FindingHolding,
    now: u64,
    context: impl Fn() -> String,
) {
    if matches!(holding.state, HoldingState::Delivered | HoldingState::Blocked) {
        let age = now.checked_sub(holding.since.as_nanos()).expect("holding started by now");
        if holding.raised {
            assert!(age >= SIX_HOURS.as_nanos() && holding.due.is_none(), "{}: raised early or still due", context());
        } else {
            let due = holding.due.unwrap_or_else(|| panic!("{}: unheard and not due", context())).as_nanos();
            assert!(
                (now + 1..=now + PACE.as_nanos()).contains(&due),
                "{}: due outside next pace: {holding:?}",
                context()
            );
        }
    } else {
        assert!(!holding.raised && holding.due.is_none(), "{}: not unheard but due or raised", context());
    }
    let receipt = match holding.state {
        HoldingState::Heard { attempt, at } => Some((attempt, at)),
        HoldingState::Deferred { .. } => holding.heard.map(|heard| (heard.attempt, heard.at)),
        _ => None,
    };
    if let Some((attempt, at)) = receipt {
        let task = holding.holder.expect("receipt has a holder");
        let entry = entries
            .get(&(task, number, holding.generation))
            .unwrap_or_else(|| panic!("{}: receipt without a numbered entry", context()));
        assert!(
            taken.contains(&((task, u64::from(attempt)), *entry, at)),
            "{}: no committed fence took entry {entry} for {holding:?}",
            context()
        );
    }
}

pub(super) fn exercise(seed: u64) -> Vec<forge::FindingHolding> {
    let mut rng = Rng::new(seed);
    let mut limits = f::limits();
    limits.call_records = 3; // The delegate and both deferral calls share a completion.
    limits.tasks.inbox_messages = 4;
    limits.tasks.run_inbox = 1;
    limits.brief.budgets.holdings = 90;
    let (mut driver, first) = f::driver_for_holding_watches(&limits);
    let mut evidence = Evidence::default();
    let channel = Token::new(7);
    let task = first.task;
    f::settings(&mut driver, None, Some(s::AreaOwner::Task(task)));
    evidence.check(&driver, seed, "assign triager");
    for key in 50..54 {
        driver.say(task, key);
        evidence.check(&driver, seed, ("fill inbox", key));
    }
    assert_eq!(driver.task(task).expect("triager live").inbox.len(), 4, "seed {seed:#x}: full ordinary inbox");
    for number in 1..=5 {
        let mut file = f::file(None);
        file.title = format!("Finding {number} ({})", rng.below(100)).into_bytes().into_boxed_slice();
        assert_eq!(
            f::application(&mut driver, Application::FileFinding(file)),
            engine::ApplicationAnswer::FileFinding(forge::FileFindingAnswer::Filed { number })
        );
        evidence.check(&driver, seed, ("file", number));
    }
    assert_eq!(held(&driver, 5).state, HoldingState::Blocked);

    // Cut the first run before it fences anything. Its replacement has one page slot,
    // filled by unrelated words, and only one line in What you hold.
    driver.send(protocol::up(channel, host::LinkUp::Draining, engine::Parts::none()));
    driver.send(protocol::shutdown(channel, task, first.attempt, 0));
    driver.settle();
    evidence.check(&driver, seed, "run ends without a fence");
    driver.send(protocol::lost(channel));
    let channel = Token::new(8);
    driver.hello(channel);
    driver.settle();
    let run = driver.last_assignment();
    evidence.check(&driver, seed, "clipped next offer");
    assert!(run.attempt > first.attempt);
    assert!(matches!(run.messages.as_ref(), [word] if word.kind == tasks::MessageKind::Words));
    assert!(brief_holdings(&run).expect("holding section").ends_with(b"and 3 more.\n"));
    // A receipt's wall must distinguish its fence from the holding's start
    // and from other fences of the same attempt.
    advance_fence_clock(&mut driver);
    driver.send(protocol::turn(channel, task, run.attempt, 1, 0, None, b"Read the brief only"));
    driver.settle();
    evidence.check(&driver, seed, "brief-only fence");
    assert!(matches!(held(&driver, 1).state, HoldingState::Heard { .. }));
    assert_eq!(held(&driver, 2).state, HoldingState::Delivered);

    // Taking words relays the next page, including holding entries. Let the seed decide
    // how far the run reads; leave work unheard for the wall clock in both replays.
    let fence_count = 6 + u32::try_from(rng.below(2)).expect("one extra fence at most");
    for turn in 2..=fence_count {
        let offers = &evidence.offers[&(task, run.attempt)];
        let read = offers.page.last().copied().or(offers.read);
        advance_fence_clock(&mut driver);
        driver.send(protocol::turn(channel, task, run.attempt, turn, 0, read, b"Read next page"));
        driver.settle();
        evidence.check(&driver, seed, ("page fence", turn));
    }
    assert!(matches!(held(&driver, 2).state, HoldingState::Heard { .. }), "page entry heard");
    // This oracle follows fence receipts. The focused dead-deferral story covers
    // the distinct receipt created by an unheard finding's defer act.
    let before = held(&driver, 1).clone();
    let watched = watch_delegate(&mut driver, channel, &run, fence_count + 1);
    defer(&mut driver, &mut evidence, channel, &run, watched, fence_count + 1, seed);

    // Draw whether the restart precedes the first due pass or follows it.
    let restart_first = rng.below(2) == 0;
    if restart_first {
        restore(&mut driver, &mut evidence, channel, &run, seed);
    }
    advance(&mut driver, &mut evidence, seed, PACE);
    end_watch(&mut driver, watched);
    evidence.check(&driver, seed, "watch met");
    assert_eq!(held(&driver, 1), &before, "seed {seed:#x}: a met deferral preserves its fence receipt");
    if !restart_first {
        restore(&mut driver, &mut evidence, channel, &run, seed);
    }
    advance(&mut driver, &mut evidence, seed, SIX_HOURS);
    assert!(held(&driver, 5).raised, "seed {seed:#x}: an unheard holding survives to the six-hour raise");
    filings(&driver).map(|finding| finding.holding.clone().expect("checked holding")).collect()
}

fn end_watch(driver: &mut Driver, task: u64) {
    driver.sign_in();
    driver.settle();
    let sign_in = driver
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| {
            if let Delivery::WebReply { reply: jig_domain_people::Reply::SignedIn { sign_in, .. }, .. } = delivery {
                Some(*sign_in)
            } else {
                None
            }
        })
        .expect("fresh owner session after the clock jump");
    driver.serial += 1;
    let serial = driver.serial;
    let mut key = [0; 16];
    key[..8].copy_from_slice(&serial.to_be_bytes());
    driver.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party { reply: ReplyTo::new(Token::new(serial)), sign_in, key },
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Cancel { task, reason: b"review ended".as_slice().into(), grace: None },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
    assert!(driver.task(task).is_none(), "the watched person task ended: {:?}", driver.delivered.last());
}

fn defer(
    driver: &mut Driver,
    evidence: &mut Evidence,
    channel: Token,
    run: &engine::Assignment,
    watched: u64,
    completion: u32,
    seed: u64,
) {
    let before = held(driver, 1).clone();
    let outside = tasks::DeferUntil::Task { task: 9999 };
    let own = tasks::DeferUntil::Task { task: watched };
    for (position, until, refused) in [(1_u32, outside, true), (2, own, false)] {
        let words: Box<[u8]> = b"batch with similar findings".as_slice().into();
        driver.call(
            channel,
            run.task,
            run.attempt,
            u64::from(position + 1),
            engine::Call {
                completion,
                position: position + 1,
                tool: engine::Tool::Finding(engine::FindingCall::Defer { number: 1, until, why: words.clone() }),
            },
        );
        driver.settle();
        let reply = driver
            .answered(u64::from(position + 1))
            .unwrap_or_else(|| panic!("defer reply {position} at completion {completion}"));
        assert_eq!(temper_engine_smith::answer(reply).error(), refused, "seed {seed:#x}: {reply:?}");
        evidence.check(driver, seed, ("defer", position));
        if refused {
            assert_eq!(held(driver, 1), &before);
        } else {
            assert_eq!(held(driver, 1).state, HoldingState::Deferred { until, words });
        }
    }
}

fn watch_delegate(driver: &mut Driver, channel: Token, run: &engine::Assignment, completion: u32) -> u64 {
    const CALL: u64 = 1;
    let mut delegate = temper_engine_domain_world::fixtures::report_delegate(b"Compare another report", Box::new([]));
    delegate.authority.tools = tasks::Tools(0);
    delegate.executor = tasks::Executor::Person(tasks::PersonAddress::Role(0));
    delegate.contract = tasks::Contract::Report { words: tasks::REPORT_FLOOR };
    driver.call(
        channel,
        run.task,
        run.attempt,
        CALL,
        engine::Call { completion, position: 1, tool: engine::Tool::Delegate { batch: Box::new([delegate]) } },
    );
    driver.settle();
    let Some(engine::CallAnswer::Delegated(made)) = driver.answered(CALL) else {
        panic!("watched delegate made: {:?}", driver.answered(CALL));
    };
    made[0].task
}

fn restore(driver: &mut Driver, evidence: &mut Evidence, channel: Token, run: &engine::Assignment, seed: u64) {
    driver.reopen(driver.restart_configuration());
    evidence.deliveries = 0;
    driver.send(protocol::hello(
        channel,
        Box::new([protocol::hosting(run.task, run.attempt, jig_domain_link::Phase::Active)]),
    ));
    driver.settle();
    evidence.check(driver, seed, "restore");
}

fn advance_fence_clock(driver: &mut Driver) {
    driver.advance_to(driver.env.now.saturating_add(Duration::from_nanos(1)));
}

fn advance(driver: &mut Driver, evidence: &mut Evidence, seed: u64, span: Duration) {
    driver.advance_to(driver.env.now.saturating_add(span));
    driver.settle();
    evidence.check(driver, seed, ("advance", span));
}

fn held(driver: &Driver, number: u32) -> &forge::FindingHolding {
    f::row(driver, number).holding.as_ref().expect("holding kept")
}
