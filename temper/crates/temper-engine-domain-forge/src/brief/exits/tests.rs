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
    const OFFER: &str = "offer = ['batch']";
    const WAY: &str = "headline = 'Batch'
start = 'gather'
takes = ['words']
[tasks.gather]
executor = 'gathering'
gathers = 'piece'
[tasks.piece]
executor = { agent = 'goal' }
budget = 2
";
    project(&[(".temper/ways.toml", OFFER), (".temper/ways/batch.toml", WAY)])
}

/// The adopted project whose `.temper/` holds these files, and a goal charter its ways may name.
fn project(files: &[(&str, &str)]) -> Domain {
    read_at(Some([1; 32]), files)
}

/// The adopted project whose last read of `.temper/` took this commit (none: the read was refused).
fn read_at(commit: Option<[u8; 32]>, files: &[(&str, &str)]) -> Domain {
    let mut d = domain();
    let mut kept = vec![DotTemperFile {
        path: b".temper/charters/goal.md".as_slice().into(),
        bytes: b"Build the goal.\n".as_slice().into(),
    }];
    for (path, text) in files {
        kept.push(DotTemperFile { path: path.as_bytes().into(), bytes: text.as_bytes().into() });
    }
    let files = kept.into_boxed_slice();
    let repository = adopted();
    let home = repository.provider;
    for record in [
        Stored::Repository(repository),
        Stored::DotTemperRevision(DotTemperRevision {
            project: PROJECT,
            home,
            number: 1,
            commit,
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
    if commit.is_some() {
        assert!(matches!(in_force, crate::InForce::Revision(_)), "fixture method must read: {in_force:?}");
    }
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

const LANDING: &str = "start = 'accept'\ntakes = ['diff']\n[tasks.accept]\nexecutor = 'change'\nproducer = 'handed'\ninto = 'base'\ngates = []\n";
const GATHERING: &str = "start = 'milestone'\n[tasks.milestone]\nexecutor = 'gathering'\ngathers = 'goal'\n[tasks.goal]\nexecutor = { agent = 'goal' }\n";

fn exits(d: &Domain) -> Box<[u8]> {
    let BriefRead::Got { bytes, .. } = read(d, PROJECT, None, Budgets::Off, PARTS, LIMITS.brief_bytes) else {
        panic!("expected the project's Exits section")
    };
    bytes
}

#[test]
fn only_the_ways_taking_something_are_exits() {
    let land = format!("headline = 'Land it'\n{LANDING}");
    let hand_over = "headline = 'Hand it over'\nstart = 'change'\n[tasks.change]\nexecutor = 'change'\ninto = 'base'\nproducer = 'build'\n[tasks.build]\nexecutor = { agent = 'goal' }\ncontract = 'change'\n";
    let milestone = format!("headline = 'Milestone'\n{GATHERING}");
    let d = project(&[
        (".temper/ways.toml", "offer = ['land', 'hand-it-over', 'milestone']"),
        (".temper/ways/land.toml", &land),
        (".temper/ways/hand-it-over.toml", hand_over),
        (".temper/ways/milestone.toml", &milestone),
    ]);
    assert_eq!(exits(&d).as_ref(), b"- `land`, a landing exit: Land it. Deliver with way `land`.");
}

#[test]
fn a_delegate_exit_taking_diff_names_the_landing_exit_it_lands_through() {
    let milestone = format!("headline = 'Milestone'\nline = 'Design first.'\ntakes = ['diff', 'words']\n{GATHERING}");
    let ship = format!("headline = 'Ship the patch'\n{LANDING}");
    let d = project(&[
        (".temper/ways.toml", "offer = ['milestone', 'ship']"),
        (".temper/ways/milestone.toml", &milestone),
        (".temper/ways/ship.toml", &ship),
    ]);
    let expected = bytes::concat(&[
        b"- `milestone`, a delegate exit: Milestone. Design first. Accepting it lands what you made through `ship` first, then starts the work. ",
        &gathering_line(b"", b"documents/goals.md", b"", b"milestone"),
        b"\n- `ship`, a landing exit: Ship the patch. Deliver with way `ship`.",
    ]);
    assert_eq!(exits(&d).as_ref(), expected.as_ref(), "{}", text(&exits(&d)));
}

const STOCK_HEAD: &[u8] = b"- `land`, a landing exit: Land. The change you made together, checked by CI, lands in main. Deliver with way `land`.\n\
- `change`, a delegate exit: Change. Describe a change. One agent writes it, another reviews it, and temper lands it. Deliver with way `change`.\n\
- `goal`, a delegate exit: Goal. Build one goal on its own branch and land it when done. Accepting it lands what you made through `land` first, then starts the work. Deliver with way `goal`.\n";

/// Every exit the stock offers, as a chat's brief lists them, with or without the budget line.
fn stock_exits(budget: &[u8]) -> Box<[u8]> {
    bytes::concat(&[STOCK_HEAD, &gathering_line(STOCK_MILESTONE, b"documents/goals.md", budget, b"milestone")])
}

#[test]
#[expect(clippy::large_stack_arrays, reason = "the rows hold each way's whole domain by value")]
fn a_projects_exits_are_those_its_ways_in_force_offer_and_the_stock_when_it_has_none() {
    let ship = format!("headline = 'Ship the patch'\nline = 'Use the release queue.'\n{LANDING}");
    let send = format!("headline = 'Send the patch'\n{LANDING}");
    // A way that takes nothing is no exit.
    let deliver = (
        ".temper/ways/deliver.toml",
        "headline = 'Hand it over'\nstart = 'change'\n[tasks.change]\nexecutor = 'change'\ninto = 'base'\nproducer = 'build'\n[tasks.build]\nexecutor = { agent = 'goal' }\ncontract = 'change'\n",
    );
    let ships =
        [(".temper/ways.toml", "offer = ['ship', 'deliver']"), (".temper/ways/ship.toml", ship.as_str()), deliver];
    let sends =
        [(".temper/ways.toml", "offer = ['deliver', 'send']"), (".temper/ways/send.toml", send.as_str()), deliver];
    let nothing = [(".temper/ways.toml", "offer = ['deliver']"), deliver];
    // (the project's `.temper/` as the last read took it, the budget switch, the exits its chat's brief lists)
    let rows: [(Domain, Budgets, &[u8]); 6] = [
        (domain(), Budgets::Off, &stock_exits(b"")),
        (domain(), Budgets::On, &stock_exits(BUDGET)),
        (
            project(&ships),
            Budgets::Off,
            b"- `ship`, a landing exit: Ship the patch. Use the release queue. Deliver with way `ship`.",
        ),
        (project(&sends), Budgets::Off, b"- `send`, a landing exit: Send the patch. Deliver with way `send`."),
        (
            project(&nothing),
            Budgets::Off,
            b"- None: this project's ways offer no exit, so nothing you deliver can be offered.",
        ),
        (read_at(None, &ships), Budgets::Off, b"- Exits unavailable: this project's `.temper/` could not be read."),
    ];
    for (index, (d, budgets, expected)) in rows.iter().enumerate() {
        let BriefRead::Got { bytes, left } = read(d, PROJECT, None, *budgets, PARTS, LIMITS.brief_bytes) else {
            panic!("row {index}: expected the project's Exits section")
        };
        assert_eq!((bytes.as_ref(), left), (*expected, 0), "row {index}: {}", text(&bytes));
    }
}

#[test]
fn a_cut_exits_section_keeps_its_first_exit_and_counts_what_it_leaves() {
    const CUT: u32 = 100;
    let description = "x".repeat(160);
    let ship = format!("headline = 'Ship the patch'\nline = '{description}'\n{LANDING}");
    let d = project(&[(".temper/ways.toml", "offer = ['ship']"), (".temper/ways/ship.toml", &ship)]);
    let whole = exits(&d);
    assert!(whole.len() > skein_lib::usize_of(CUT));
    let BriefRead::Got { bytes, left } = read(&d, PROJECT, None, Budgets::Off, PARTS, CUT) else {
        panic!("expected cut Exits words")
    };
    assert!(bytes.starts_with(b"- `ship`, a landing exit: Ship the patch. "), "{}", text(&bytes));
    assert_eq!((bytes.len(), left), (skein_lib::usize_of(CUT), u64::try_from(whole.len() - bytes.len()).unwrap()));
}
