//! What a copy chat hears of its work, and how it keeps what it hears.
#![expect(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::type_complexity,
    clippy::wildcard_enum_match_arm,
    reason = "ordinary test words are built, listed and compared in text and vectors"
)]
use super::*;
use crate::boundary::Work;
use crate::tests::{change_row::change_row, funded_task, make_task, plain_task_batch, resume_fixture};
use jig_domain_contract::ops::AncestorContext;
use jig_domain_contract::resources;
use jig_domain_core::test_access;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{ReplyTo, Token};

const PROJECT: u32 = 1;
const MERGE: Commit = [0xab; 32];
const BOUND: u32 = 128;
const RED_KEY: &str = "test world restores";

/// A chat, the goal it started and the change under that goal, as the engine keeps them.
struct Tree {
    domain: Domain,
    env: Env<Limits>,
    chat: u64,
    goal: u64,
    change: u64,
}

fn tree() -> Tree {
    let (mut domain, mut env) = resume_fixture::root();
    env.limits.tasks.message_bytes = BOUND;
    let connector = domain.config.forge_connector;
    let procedure = tasks::Executor::Procedure { connector, code: 1 };
    let chat = make_task(&mut domain, &env, None, procedure, tasks::Party::Deployment { project: PROJECT });
    let change = make_below(&mut domain, &env, chat, procedure, None);
    let goal = change + 1000;
    let mut tree = Tree { domain, env, chat, goal, change };
    let resource = resources::Name { connector, path: Box::new([b"1".as_slice().into(), b"copy".as_slice().into()]) };
    tree.domain.forge.resource_claimed(resource, tree.context(chat));
    tree.below_goal();
    let mut row = change_row(None);
    row.task = change;
    row.change.task = change;
    row.title = "界".repeat(58).into_bytes().into_boxed_slice();
    tree.restore(forge::Stored::Change(Box::new(row)));
    tree
}

/// A task its `parent` made, funded like the parent.
fn make_below(
    domain: &mut Domain,
    env: &Env<Limits>,
    parent: u64,
    executor: tasks::Executor,
    tracked: Option<u32>,
) -> u64 {
    let authority = test_access::core(&domain.engine).tasks.task(parent).expect("parent").authority.clone();
    let number = crate::fresh(&mut test_access::core_mut(&mut domain.engine).counters, crate::Family::Task)
        .expect("fixture task number");
    let mut new = funded_task(number, PROJECT, executor, authority);
    new.tracked = tracked;
    let mut out = Queue::uncapped();
    jig_domain_tasks::step(
        &mut test_access::core_mut(&mut domain.engine).tasks,
        &env.with(env.limits.tasks),
        plain_task_batch(ReplyTo::new(Token::new(number)), tasks::Party::Task(parent), Box::new([new])),
        &mut out,
    );
    assert!(
        test_access::core(&domain.engine).tasks.task(number).is_some(),
        "task {number} made under {parent}: {out:?}"
    );
    crate::tests::fixture_procedure(domain, number);
    number
}

impl Tree {
    fn context(&self, task: u64) -> Box<tasks::RunContext> {
        test_access::core(&self.domain.engine).tasks.run_context(task).expect("fixture task facts")
    }

    fn restore(&mut self, record: forge::Stored) {
        self.domain.forge.restore_begin(self.env.wall);
        let env = self.env.with(self.env.limits.forge);
        forge::step(&mut self.domain.forge, &env, forge::Event::Restore { record }, &mut Queue::uncapped());
    }

    /// The chat keeps a copy whose first offer started `started`, and listens to it.
    fn follow(&mut self, started: u64) {
        self.copy_of(started);
        self.listen();
    }

    /// The chat keeps a copy whose first offer started `started`.
    fn copy_of(&mut self, started: u64) {
        let mut copy = forge::CopyRecord::new(self.chat, forge::tag(1, 1), [1; 32]);
        copy.next_offer = 2;
        copy.older_offers = Box::new([forge::OlderOffer {
            number: 1,
            way: Some(b"goal".as_slice().into()),
            landing: false,
            started: Some(started),
        }]);
        self.restore(forge::Stored::Copy(Box::new(copy)));
    }

    /// The chat listens to its copy's news.
    fn listen(&mut self) {
        self.restore(forge::Stored::Subscription(forge::Subscriber {
            named: false,
            task: self.chat,
            number: 3,
            topic: forge::Topic::Copy { holder: self.chat },
            own_change: None,
            goal_tasks: None,
            paths: Box::new([]),
        }));
    }

    /// The chat starts to close, with grace.
    fn close_chat(&mut self) {
        let mut context = self.context(self.chat);
        context.in_grace = true;
        self.domain.forge.holder_recipes_moved(context);
    }

    /// The change is made by a goal the chat's offer started. The room admits two tasks, so the goal between
    /// them is told by the change's lineage alone.
    fn below_goal(&mut self) {
        self.lineage(&[self.goal, self.chat]);
    }

    /// The change is the work the chat's offer started.
    fn below_chat(&mut self) {
        self.lineage(&[self.chat]);
    }

    fn lineage(&mut self, tasks_above: &[u64]) {
        let mut context = self.context(self.change);
        let executor = context.executor;
        let ancestor = |task| AncestorContext {
            task,
            executor,
            contract: context.contract.clone(),
            requester: tasks::Party::Person(9),
            work: None,
            flags: context.flags,
        };
        context.lineage = tasks_above.iter().map(|&task| ancestor(task)).collect();
        self.domain.forge.keep_procedure_context(context);
    }

    fn work(&mut self) -> Vec<Work> {
        let mut work = Vec::new();
        while let Some(next) = self.domain.work.pop() {
            work.push(next);
        }
        work
    }
}

fn landed_line(change: u64) -> String {
    let before = format!("Your work landed: task {change}, `");
    let after = "`, into main at abababababab (offer 1).";
    let fitted = "界".repeat((BOUND as usize - before.len() - after.len()) / '界'.len_utf8());
    format!("{before}{fitted}{after}")
}

/// A landing of the change under the chat's goal: heard where the chat follows its offer, whatever else.
#[test]
fn a_copy_chat_hears_a_landing_of_the_work_its_offer_started() {
    let rows: [(&str, fn(&mut Tree), bool); 7] = [
        ("its goal's change", |t| t.follow(t.goal), true),
        (
            "its own handover change",
            |t| {
                t.below_chat();
                t.follow(t.change);
            },
            true,
        ),
        ("work its offers never started", |t| t.follow(t.goal + 1000), false),
        (
            "a chat in its close grace",
            |t| {
                t.follow(t.goal);
                t.close_chat();
            },
            false,
        ),
        ("a chat not listening to its copy", |t| t.copy_of(t.goal), false),
        ("a chat with no copy, as an ordinary chat", |_| {}, false),
        (
            "work with no chat above it",
            |t| {
                t.follow(t.goal);
                t.lineage(&[t.goal]);
            },
            false,
        ),
    ];
    for (name, setup, heard) in rows {
        let mut tree = tree();
        setup(&mut tree);
        let change = tree.change;
        landed(&mut tree.domain, &tree.env, change, MERGE, &mut Queue::uncapped());
        let words: Vec<String> = tree
            .work()
            .into_iter()
            .filter_map(|work| match work {
                Work::Connector(_, Up::Topics(topics::Up::News { words, .. })) => {
                    Some(String::from_utf8(words.into_vec()).expect("UTF-8 news"))
                }
                _ => None,
            })
            .collect();
        let expected = if heard { vec![landed_line(change)] } else { vec![] };
        assert_eq!(words, expected, "{name}");
    }
}

impl Tree {
    /// The change is a goal that holds its branch, as the chat's offer started it.
    fn as_goal(&mut self) {
        let resource = resources::Name {
            connector: self.domain.config.forge_connector,
            path: Box::new([b"1".as_slice().into(), b"goal".as_slice().into()]),
        };
        self.domain.forge.resource_claimed(resource, self.context(self.change));
    }
}

fn recorded(key: &str, why: &str) -> RedCall {
    RedCall::Record { key: key.as_bytes().into(), at: Box::new([0xab; 20]), why: why.as_bytes().into() }
}

/// A goal's red, recorded or ended: heard as one line by the chat that followed the goal's start.
#[test]
fn a_copy_chat_hears_one_line_of_each_red_of_its_goal() {
    let rows: [(&str, bool, RedCall, fn(u64) -> Option<String>); 6] = [
        ("a red recorded, its why fitted at a character", true, recorded(RED_KEY, &"é".repeat(120)), |goal| {
            let prefix = format!("Your work's goal {goal} recorded red {RED_KEY} at {} (offer 1): ", "ab".repeat(20));
            Some(format!("{prefix}{}", "é".repeat((BOUND as usize - prefix.len()) / 2)))
        }),
        ("a red recorded whole", true, recorded(RED_KEY, "Still needs a retry"), |goal| {
            Some(format!(
                "Your work's goal {goal} recorded red {RED_KEY} at {} (offer 1): Still needs a retry",
                "ab".repeat(20)
            ))
        }),
        (
            "a red ended",
            true,
            RedCall::End { key: RED_KEY.as_bytes().into(), why: b"Restoring now passes".as_slice().into() },
            |goal| Some(format!("Your work's goal {goal} ended red {RED_KEY} (offer 1): Restoring now passes")),
        ),
        ("a listing of reds", true, RedCall::List, |_| None),
        ("a key that leaves no room for the line", true, recorded(&"k".repeat(200), "Why"), |_| None),
        ("a goal its chat never followed", false, recorded(RED_KEY, "Why"), |_| None),
    ];
    for (name, followed, call, expected) in rows {
        let mut tree = tree();
        tree.as_goal();
        if followed {
            tree.follow(tree.change);
        }
        let heard = red(&tree.domain, &tree.env, tree.change, &call);
        assert_eq!(
            heard.as_ref().map(|notice| String::from_utf8_lossy(&notice.words).into_owned()),
            expected(tree.change),
            "{name}"
        );
        if let Some(notice) = heard {
            assert_eq!((notice.chat, notice.class), (tree.chat, forge::Class::Kept), "{name}: kept news for the chat");
        }
    }
}

fn kept_work(tree: &mut Tree, words: &str) -> Vec<Work> {
    let notice = Notice { chat: tree.chat, subscription: 3, class: forge::Class::Kept, words: words.as_bytes().into() };
    keep(&mut tree.domain, notice, &mut Queue::uncapped());
    tree.work()
}

/// A line the chat hears is kept quiet and numbered beside the news that carries it whole.
#[test]
fn a_copy_chat_keeps_what_it_hears_as_a_quiet_numbered_line_and_whole_news() {
    let mut tree = tree();
    tree.follow(tree.change);
    let long = "界".repeat(100);
    for (number, words, line) in [
        (1_u64, "Your work landed: task 7.".to_owned(), "Your work landed: task 7.".to_owned()),
        (2, long.clone(), "界".repeat(85)),
    ] {
        let work = kept_work(&mut tree, &words);
        let [Work::Connector(_, Up::Topics(hold)), Work::Connector(_, Up::Topics(news))] = work.as_slice() else {
            panic!("a holding then its news: {work:?}")
        };
        assert_eq!(
            *hold,
            topics::Up::Hold {
                task: tree.chat,
                subject: format!("work line {number}").into_bytes().into(),
                generation: 1,
                line: line.into_bytes().into(),
                wakes: false,
            },
            "line {number}: quiet, one generation, cut at a character"
        );
        assert_eq!(
            *news,
            topics::Up::News {
                task: tree.chat,
                subscription: 3,
                topic: 3,
                class: topics::NewsClass::Kept,
                each: true,
                words: words.into_bytes().into(),
            },
            "line {number}: the news keeps its words whole, kept and apart"
        );
    }
}

/// A chat with no copy is numbered nothing, but its news is still kept.
#[test]
fn a_chat_with_no_copy_keeps_its_news_without_a_line() {
    let mut tree = tree();
    let work = kept_work(&mut tree, "Your work landed: task 7.");
    let [Work::Connector(_, Up::Topics(topics::Up::News { class: topics::NewsClass::Kept, .. }))] = work.as_slice()
    else {
        panic!("the news alone: {work:?}")
    };
}

/// jig's word about a work line: heard or deferred settles it; a refusal or an end settles nothing, and
/// only the first generation is ours.
#[test]
fn a_work_line_settles_when_it_is_heard_or_deferred_and_never_otherwise() {
    use jig_domain_contract::ops::{DeferUntil, DeferralRefusal};
    let at = skein_lib::Wall::EPOCH;
    let deferred = HoldingNews::Deferred {
        attempt: 1,
        until: DeferUntil::Task { task: 9 },
        words: b"to read later".as_slice().into(),
    };
    let rows = [
        ("heard", 1, HoldingNews::Heard { attempt: 1, at }, true),
        ("deferred", 1, deferred.clone(), true),
        ("refused, as a full room does", 1, HoldingNews::Refused, false),
        ("ended", 1, HoldingNews::Ended, false),
        (
            "a deferral refused",
            1,
            HoldingNews::DeferRefused { refusal: DeferralRefusal::NotOpen { question: 4 } },
            false,
        ),
        ("a deferral ended", 1, HoldingNews::DeferralEnded { met: true }, false),
        ("heard in another generation", 2, HoldingNews::Heard { attempt: 1, at }, false),
        ("deferred in another generation", 0, deferred, false),
    ];
    for (name, generation, news, settles) in rows {
        let mut tree = tree();
        let subject: Box<[u8]> = b"work line 3".as_slice().into();
        holding_notice(&mut tree.domain, (tree.chat, subject.clone(), generation), news);
        let work = tree.work();
        let settled = match work.as_slice() {
            [] => false,
            [Work::Connector(_, Up::Topics(topics::Up::Settle { task, subject: settled, generation: 1 }))] => {
                assert_eq!((*task, settled), (tree.chat, &subject), "{name}: settles the line it was told of");
                true
            }
            other => panic!("{name}: {other:?}"),
        };
        assert_eq!(settled, settles, "{name}");
    }
}
