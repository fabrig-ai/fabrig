//! A milestone's red landing asks its repair's question of the milestone's person, and their answer reaches the
//! repair, which lands the milestone.
//!
//! A port of `milestone_branch.rs`'s `a_milestones_landing_question_reaches_its_maker_and_the_answer_reaches_the_repair`.
//! The port drops the words of the closer's relay (a row of `temper-engine-domain-forge-closer`'s relay tests), the
//! owner's exact approval and the closer's row. It keeps what a person sees: the milestone's question among their
//! needs, naming the landing, and the repair that goes on with their answer and puts the work in main.
use temper_engine_kit::{Act, Ask, NeedKind, Way, Who, deploy};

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

#[test]
fn a_milestones_landing_question_reaches_its_person_and_the_answer_reaches_the_repair() {
    let mut d = deploy();
    let change = temper_engine_domain_world::starting::words_documents_way(b"change");
    let mut files = FILES.to_vec();
    files.push((b".temper/ways/change.toml", change.as_bytes()));
    d.add_way(&files);
    let milestone = d.work(&Way::project("one-landing"), Ask::words("Ship the examples"));
    d.ci_fails(milestone, 1);
    let goal = d.work(
        &Way::project("one-landing"),
        Ask::words("Polish the second example").file("second.md", "polished").into(milestone),
    );
    d.run_until_quiet();
    assert!(d.task(goal).done, "the goal ended: {:?}", d.task(goal).result);
    d.next(Who::Task(milestone), Act::Ask("Should this changed example keep its old heading?"));
    d.conclude(milestone);
    d.run_until_quiet();
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("one need: {needs:?}") };
    assert_eq!((need.kind, need.task), (NeedKind::Question, milestone));
    let words = String::from_utf8_lossy(&need.words).into_owned();
    assert!(words.contains("the milestone's landing, asks:"), "{words}");
    assert!(words.ends_with("Should this changed example keep its old heading?"), "{words}");
    assert_eq!(d.file(b"main", b"second.md"), None, "main waits for the repair");
    d.answer(need, "Keep the heading.");
    d.run_until_quiet();
    assert!(d.task(milestone).done, "the milestone ended: {:?}", d.task(milestone).phase);
    assert_eq!(d.file(b"main", b"second.md").as_deref(), Some(b"polished".as_slice()), "the work is in main");
    assert_eq!(d.needs(), [], "nothing waits for the person");
}
