//! A milestone whose way holds a branch gathers its goals' changes there, and lands them in main only as one
//! whole, after main has moved on under it.
//! A port of `milestone_branch.rs`'s `a_branch_holding_milestone_lands_its_goals_whole_and_reports`.
//!
//! The port drops the held branch's names, the tips read off the fake forge, the close request's JSON, the
//! milestone's rows and totals, the owner's exact approval renewed after the update (the way asks none), and the
//! words of the closer's report. It keeps what a person sees: main has none of the goal's files while the goal is
//! done, the branch is brought up to main's news, and the milestone's one landing puts the goal's file in main
//! beside the news, in a merged pull.
use temper_engine_kit::{Ask, CHANGE, D, Way, deploy};

const FILES: &[(&[u8], &[u8])] = &[
    (b".temper/ways.toml", b"offer = ['one-landing', 'change']\n"),
    (b".temper/charters/goal.md", b"+++\nsettings = 'goal'\n+++\nPolish the examples.\n"),
    (b".temper/charters/implementer.md", b"+++\nsettings = 'implementer'\n+++\nBuild what is asked.\n"),
    (b".temper/charters/reviewer.md", b"+++\nsettings = 'reviewer'\n+++\nReview what is built.\n"),
    (
        b".temper/ways/one-landing.toml",
        br"
format = 1
headline = 'Ship the milestone whole'
start = 'milestone'
[tasks.milestone]
executor = 'gathering'
gathers = 'goal'
holds = ['branch']
lands = 'whole'
into = 'base'
gates = []
catch_up = 'after-each-landing'
landing = { ci = true, up_to_date = true }
[tasks.goal]
executor = { agent = 'goal' }
contract = 'report'
holds = ['branch']
lands = 'whole'
into = 'parent'
gates = []
landing = { ci = true, up_to_date = true }
delegates = { change = {} }
[tasks.change]
executor = 'change'
into = 'parent'
producer = 'build'
gates = []
landing = { ci = false, up_to_date = false }
[tasks.build]
executor = { agent = 'implementer' }
contract = 'change'
",
    ),
];

fn file(d: &D, path: &str) -> Option<Box<[u8]>> {
    d.file(b"main", path.as_bytes())
}

#[test]
fn a_milestone_holding_a_branch_lands_its_goals_whole() {
    let mut d = deploy();
    let change = temper_engine_domain_world::starting::words_documents_way(b"change");
    let mut files = FILES.to_vec();
    files.push((b".temper/ways/change.toml", change.as_bytes()));
    d.add_way(&files);
    let milestone = d.work(&Way::project("one-landing"), Ask::words("Ship the examples"));
    let goal = d.work(
        &Way::project("one-landing"),
        Ask::words("Polish the second example").file("second.md", "polished").into(milestone),
    );
    d.run_until_quiet();
    assert!(d.task(goal).done, "the goal ended: {:?}", d.task(goal).result);
    assert_eq!(file(&d, "second.md"), None, "the goal's file waits on the milestone's branch");
    let news = d.work(&CHANGE, Ask::words("News").file("news.md", "news"));
    d.run_until("main has the news", |d| d.task(news).done);
    d.conclude(milestone);
    d.run_until_quiet();
    assert!(d.task(milestone).done, "the milestone ended: {:?}", d.task(milestone).phase);
    assert_eq!(file(&d, "second.md").as_deref(), Some(b"polished".as_slice()), "the goal's file is in main");
    assert_eq!(file(&d, "news.md").as_deref(), Some(b"news".as_slice()), "main's news is kept");
    let result = d.task(milestone).result.expect("the milestone reports");
    let words = String::from_utf8_lossy(&result);
    assert!(words.contains("Concluded: 1 done, 0 failed, 0 cancelled."), "{words}");
    assert!(words.contains("merged into main as "), "the report names the landing: {words}");
}
