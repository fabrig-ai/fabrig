use super::{Budgets, read};
use crate::tests::{LIMITS, adopted, domain, outputs};
use crate::{BriefRead, Domain, DotTemperFile, DotTemperRevision, Event, Stored};
use skein_lib::bytes;

const PROJECT: u32 = 5; // The forge tests' adopted home.
const PARTS: u32 = 1; // Exits is a single part.
const STOCK_MILESTONE: &[u8] = b"- `milestone`, a delegate exit: Milestone. Design first. Each goal is built on its own branch and lands when done. Accepting it lands what you made through `land` first, then starts the work. ";
const BATCH: &[u8] = b"- `batch`, a delegate exit: Batch. ";
const GOALS: &[u8] = b"` first: a line `## name: Title` for each; straight under it, before its words, \
    `After: name, name` where it waits for goals above it";
const BUDGET: &[u8] = b", and `Budget: AMOUNT`";
const ORDINARY: &[u8] = b"- `land`, a landing exit: Land. The change you made together, checked by CI, lands in main. Deliver with way `land`.\n\
- `change`, a delegate exit: Change. Describe a change. One agent writes it, another reviews it, and temper lands it. Deliver with way `change`.\n";

fn budgeted_gathering() -> Domain {
    const OFFER: &[u8] = b"offer = ['batch']";
    const WAY: &[u8] = b"headline = 'Batch'
start = 'gather'
takes = ['words']
[tasks.gather]
executor = 'gathering'
gathers = 'piece'
[tasks.piece]
executor = { agent = 'goal' }
budget = 2
";
    let mut d = domain();
    let files = Box::new([
        DotTemperFile {
            path: b".temper/charters/goal.md".as_slice().into(),
            bytes: b"Build the goal.\n".as_slice().into(),
        },
        DotTemperFile { path: b".temper/ways.toml".as_slice().into(), bytes: OFFER.into() },
        DotTemperFile { path: b".temper/ways/batch.toml".as_slice().into(), bytes: WAY.into() },
    ]);
    let repository = adopted();
    let home = repository.provider;
    for record in [
        Stored::Repository(repository),
        Stored::DotTemperRevision(DotTemperRevision {
            project: PROJECT,
            home,
            number: 1,
            commit: Some([1; 32]),
            roles: Box::default(),
            observed: 1,
            method: true,
            delivery_hook: false,
            files,
            refused: None,
        }),
    ] {
        drop(outputs(&mut d, Event::Restore { record }));
    }
    d.give_deployment_charters(crate::DeploymentCharters {
        reviewer: None,
        offered: Box::new([crate::CharterRoom {
            name: b"goal".as_slice().into(),
            bytes: Some(100),
            parts: 0,
            wakes: crate::WakeRoom::UNBOUNDED,
        }]),
        limit: 1,
    });
    crate::temper_revision::restore(&mut d, skein_lib::Wall::EPOCH, &mut skein_lib::Queue::uncapped());
    let in_force = d.temper_in_force(PROJECT);
    assert!(matches!(in_force, crate::InForce::Revision(_)), "fixture method must read: {in_force:?}");
    d
}

fn gathering_line(prefix: &[u8], path: &[u8], budget: &[u8], way: &[u8]) -> Box<[u8]> {
    bytes::concat(&[
        prefix,
        b"Write its goals in `",
        path,
        GOALS,
        budget,
        b"; then its words. Deliver with way `",
        way,
        b"`.",
    ])
}

#[expect(clippy::disallowed_methods, reason = "describe a failed UTF-8 test section as text")]
fn text(bytes: &[u8]) -> &str {
    core::str::from_utf8(bytes).expect("UTF-8 Exits")
}

#[test]
fn gathering_exits_name_the_goals_file_and_required_fields() {
    const NUMBERED_DOCUMENTS: u64 = 2; // The first free name after a repository called documents.
    let stock = domain();
    let preset = budgeted_gathering();
    for (d, directory, budgets, expected) in [
        (&stock, None, Budgets::Off, gathering_line(STOCK_MILESTONE, b"documents/goals.md", b"", b"milestone")),
        (
            &stock,
            Some(NUMBERED_DOCUMENTS),
            Budgets::On,
            gathering_line(STOCK_MILESTONE, b"documents-2/goals.md", BUDGET, b"milestone"),
        ),
        (&preset, None, Budgets::On, gathering_line(BATCH, b"documents/goals.md", b"", b"batch")),
    ] {
        let BriefRead::Got { bytes, left } = read(d, PROJECT, directory, budgets, PARTS, LIMITS.brief_bytes) else {
            panic!("expected a gathering's Exits section")
        };
        assert_eq!(left, 0);
        assert!(bytes.ends_with(&expected), "{budgets:?}: {}", text(&bytes));
    }
}

#[test]
fn ordinary_exits_keep_their_words_in_both_budget_modes() {
    let d = domain();
    for budgets in [Budgets::On, Budgets::Off] {
        let BriefRead::Got { bytes, .. } = read(&d, PROJECT, None, budgets, PARTS, LIMITS.brief_bytes) else {
            panic!("expected the stock Exits section")
        };
        assert!(bytes.starts_with(ORDINARY), "{budgets:?}: {}", text(&bytes));
    }
}

#[test]
fn stock_exits_fit_and_keep_their_byte_bound() {
    const STOCK_ON_BYTES: u32 = 885; // Four stock exit lines, with the goals and Budget instructions.
    const SHORT: u32 = STOCK_ON_BYTES - 1;
    let d = domain();
    for (limit, kept, omitted) in
        [(LIMITS.brief_bytes, STOCK_ON_BYTES, 0), (STOCK_ON_BYTES, STOCK_ON_BYTES, 0), (SHORT, SHORT, 1)]
    {
        let BriefRead::Got { bytes, left } = read(&d, PROJECT, None, Budgets::On, PARTS, limit) else {
            panic!("expected bounded Exits words")
        };
        assert_eq!((bytes.len(), left), (skein_lib::usize_of(kept), omitted));
    }
}
