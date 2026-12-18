//! The runs in flight and the admission of a plan.
use alloc::boxed::Box;
use core::num::{NonZeroU32, NonZeroU64};
use skein_forge_setup::github::manifest::Target;
use skein_forge_setup::host::{File, Plan, Repository};
use skein_lib::{Secret, Token};
use temper_engine_domain_forge_setup::runs::{Admission, Facts, Kind, Refusal, Run, Runs, admit, kind};

const FORGE: u16 = 1;
const OTHER: u16 = 2;

fn nonzero(n: u64) -> NonZeroU64 {
    NonZeroU64::new(n).expect("nonzero")
}

fn bytes(text: &str) -> Box<[u8]> {
    Box::from(text.as_bytes())
}

fn plans(forge: u16) -> [(Plan, Kind); 14] {
    let path = Repository::Path { owner: bytes("o"), name: bytes("n"), expected: None };
    [
        (Plan::Manifest { forge, target: Target::Personal }, Kind::Manifest),
        (Plan::Convert { forge, code: Secret::new(bytes("code")), state: bytes("state") }, Kind::Convert),
        (Plan::Paste { forge, app: nonzero(5) }, Kind::Paste),
        (Plan::Install { forge }, Kind::Install),
        (Plan::Accept { forge, installation: nonzero(7), state: None }, Kind::Accept),
        (Plan::Reconcile { forge, adopted: Box::new([]) }, Kind::Reconcile),
        (Plan::Check { forge }, Kind::Check),
        (Plan::TakeOver { forge, admin_token: Secret::new(bytes("admin")) }, Kind::LocalTakeOver),
        (Plan::Adopt { forge, repository: Repository::Id(nonzero(3)) }, Kind::Adopt),
        (Plan::Adopt { forge, repository: path }, Kind::Access),
        (Plan::Create { forge, org: bytes("o"), repository: bytes("r"), files: Box::new([]) }, Kind::LocalCreate),
        (
            Plan::Copy {
                forge,
                org: bytes("o"),
                repository: bytes("r"),
                from: bytes("f"),
                files: Box::new([File { path: bytes("a"), content: bytes("b") }]),
            },
            Kind::Making,
        ),
        (Plan::Reachable { forge, installation: None, page: NonZeroU32::new(1).expect("nonzero") }, Kind::Reachable),
        (Plan::WelcomeRepository { forge, installation: 7, account: 8, login: bytes("login") }, Kind::Reachable),
    ]
}

fn plan(forge: u16, kind: Kind) -> Plan {
    for (plan, of) in plans(forge) {
        if of == kind {
            return plan;
        }
    }
    panic!("no plan of {kind:?}")
}

/// A forge that takes any plan.
fn open() -> Facts {
    Facts {
        ended: false,
        open: true,
        waiting: false,
        unreachable: false,
        served: true,
        holds_app: false,
        deleting: false,
        held_room: true,
        figure: 4,
    }
}

fn run(forge: u16, kind: Kind, internal: bool) -> Run<()> {
    Run { forge, kind, internal, extra: () }
}

fn table(figure: u32, held: &[(u64, Run<()>)]) -> Runs<()> {
    let mut runs = Runs::new(figure);
    for (token, run) in held {
        runs.insert(Token::new(*token), Run { forge: run.forge, kind: run.kind, internal: run.internal, extra: () })
            .expect("room for the run");
    }
    runs
}

#[test]
fn kind_names_every_plan() {
    for (plan, expected) in plans(FORGE) {
        assert_eq!(kind(&plan), expected, "{plan:?}");
    }
}

#[test]
fn a_free_open_forge_runs_every_plan() {
    let runs = table(4, &[]);
    for (plan, _) in plans(FORGE) {
        assert_eq!(admit(&runs, &plan, &open()), Admission::Run, "{plan:?}");
    }
}

#[test]
fn each_gate_answers_for_every_plan() {
    let runs = table(4, &[]);
    let gates = [
        (Facts { ended: true, ..open() }, Admission::Refuse(Refusal::Ended)),
        (Facts { open: false, ..open() }, Admission::Refuse(Refusal::NotRunning)),
        (Facts { waiting: true, ..open() }, Admission::Queue),
        (Facts { unreachable: true, ..open() }, Admission::Refuse(Refusal::Unreachable)),
        (Facts { served: false, ..open() }, Admission::Refuse(Refusal::Unserved)),
    ];
    for (facts, expected) in gates {
        for (plan, _) in plans(FORGE) {
            assert_eq!(admit(&runs, &plan, &facts), expected, "{facts:?} {plan:?}");
        }
    }
}

#[test]
fn only_a_manifest_or_a_convert_is_refused_for_the_apps_a_forge_holds() {
    let runs = table(4, &[]);
    let holds = Facts { holds_app: true, ..open() };
    for (plan, of) in plans(FORGE) {
        let expected = if of == Kind::Manifest || of == Kind::Convert {
            Admission::Refuse(Refusal::HoldsApp)
        } else {
            Admission::Run
        };
        assert_eq!(admit(&runs, &plan, &holds), expected, "{plan:?}");
    }
}

#[test]
fn the_gates_hold_in_order_when_several_apply() {
    // Every gate applies to a Manifest on a forge whose writer is busy and whose table is full.
    let held = table(1, &[(1, run(FORGE, Kind::Check, false))]);
    let manifest = plan(FORGE, Kind::Manifest);
    let mut facts = Facts {
        ended: true,
        open: false,
        waiting: true,
        unreachable: true,
        served: false,
        holds_app: true,
        deleting: true,
        held_room: true,
        figure: 1,
    };
    assert_eq!(admit(&held, &manifest, &facts), Admission::Refuse(Refusal::Ended));
    facts.ended = false;
    assert_eq!(admit(&held, &manifest, &facts), Admission::Refuse(Refusal::NotRunning));
    facts.open = true;
    assert_eq!(admit(&held, &manifest, &facts), Admission::Queue);
    facts.waiting = false;
    assert_eq!(admit(&held, &manifest, &facts), Admission::Refuse(Refusal::Unreachable));
    facts.unreachable = false;
    assert_eq!(admit(&held, &manifest, &facts), Admission::Refuse(Refusal::Unserved));
    facts.served = true;
    assert_eq!(admit(&held, &manifest, &facts), Admission::Refuse(Refusal::HoldsApp));
    facts.holds_app = false;
    assert_eq!(admit(&held, &manifest, &facts), Admission::Refuse(Refusal::Busy));
    // Busy comes before the table's figure.
    let free = table(1, &[]);
    facts.deleting = false;
    assert_eq!(admit(&held, &manifest, &facts), Admission::Refuse(Refusal::Busy));
    assert_eq!(admit(&free, &manifest, &facts), Admission::Run);
}

#[test]
fn an_install_is_held_before_busy_and_after_the_other_gates() {
    let held = table(4, &[(1, run(FORGE, Kind::Reconcile, true))]);
    let install = plan(FORGE, Kind::Install);
    assert_eq!(admit(&held, &install, &open()), Admission::Hold);
    for (facts, expected) in [
        (Facts { ended: true, ..open() }, Admission::Refuse(Refusal::Ended)),
        (Facts { open: false, ..open() }, Admission::Refuse(Refusal::NotRunning)),
        (Facts { waiting: true, ..open() }, Admission::Queue),
        (Facts { unreachable: true, ..open() }, Admission::Refuse(Refusal::Unreachable)),
        (Facts { served: false, ..open() }, Admission::Refuse(Refusal::Unserved)),
    ] {
        assert_eq!(admit(&held, &install, &facts), expected, "{facts:?}");
    }
}

#[test]
fn a_second_writing_run_is_busy_on_its_forge_alone() {
    let held = table(4, &[(1, run(FORGE, Kind::Check, false))]);
    for (plan, of) in plans(FORGE) {
        let expected = if of == Kind::Reachable { Admission::Run } else { Admission::Refuse(Refusal::Busy) };
        assert_eq!(admit(&held, &plan, &open()), expected, "{plan:?}");
    }
    for (plan, _) in plans(OTHER) {
        assert_eq!(admit(&held, &plan, &open()), Admission::Run, "{plan:?}");
    }
    assert!(held.busy(FORGE, false));
    assert!(!held.busy(OTHER, false));
}

#[test]
fn a_deleting_forge_is_busy_without_a_run() {
    let none = table(4, &[]);
    let deleting = Facts { deleting: true, ..open() };
    assert!(none.busy(FORGE, true));
    assert!(!none.busy(FORGE, false));
    for (plan, of) in plans(FORGE) {
        let expected = if of == Kind::Reachable { Admission::Run } else { Admission::Refuse(Refusal::Busy) };
        assert_eq!(admit(&none, &plan, &deleting), expected, "{plan:?}");
    }
}

#[test]
fn reachable_runs_beside_one_writing_run_and_beside_none() {
    let writing = table(4, &[(1, run(FORGE, Kind::Accept, false))]);
    assert!(!writing.reading(FORGE));
    let reachable = plan(FORGE, Kind::Reachable);
    assert_eq!(admit(&writing, &reachable, &open()), Admission::Run);
    // Its read does not make the forge busy for the writer, and a second read is refused.
    let reading = table(4, &[(1, run(FORGE, Kind::Accept, false)), (2, run(FORGE, Kind::Reachable, false))]);
    assert!(reading.reading(FORGE));
    assert!(reading.busy(FORGE, false));
    assert!(!reading.reading(OTHER));
    assert_eq!(admit(&reading, &reachable, &open()), Admission::Refuse(Refusal::Busy));
    let only_a_read = table(4, &[(2, run(FORGE, Kind::Reachable, false))]);
    assert!(!only_a_read.busy(FORGE, false));
    assert_eq!(admit(&only_a_read, &plan(FORGE, Kind::Check), &open()), Admission::Run);
    assert_eq!(admit(&only_a_read, &reachable, &open()), Admission::Refuse(Refusal::Busy));
}

#[test]
fn an_install_is_held_only_behind_internal_runs_and_only_with_room() {
    let install = plan(FORGE, Kind::Install);
    let internal = table(4, &[(1, run(FORGE, Kind::Reconcile, true))]);
    assert!(internal.busy_internally(FORGE, false));
    assert_eq!(admit(&internal, &install, &open()), Admission::Hold);
    // No room to hold it: busy.
    let crowded = Facts { held_room: false, ..open() };
    assert_eq!(admit(&internal, &install, &crowded), Admission::Refuse(Refusal::Busy));
    // A person's run: busy, never held.
    let person = table(4, &[(1, run(FORGE, Kind::Accept, false))]);
    assert!(!person.busy_internally(FORGE, false));
    assert_eq!(admit(&person, &install, &open()), Admission::Refuse(Refusal::Busy));
    // A person's run beside an internal one is still a person's.
    let both = table(4, &[(1, run(FORGE, Kind::Reconcile, true)), (2, run(FORGE, Kind::Accept, false))]);
    assert!(!both.busy_internally(FORGE, false));
    assert_eq!(admit(&both, &install, &open()), Admission::Refuse(Refusal::Busy));
    // A removal is not the engine's own run.
    let deleting = Facts { deleting: true, ..open() };
    assert!(!internal.busy_internally(FORGE, true));
    assert_eq!(admit(&internal, &install, &deleting), Admission::Refuse(Refusal::Busy));
    // Another forge's run holds nothing here, and a read is not a run to wait for.
    let elsewhere = table(4, &[(1, run(OTHER, Kind::Reconcile, true)), (2, run(FORGE, Kind::Reachable, true))]);
    assert!(!elsewhere.busy_internally(FORGE, false));
    assert_eq!(admit(&elsewhere, &install, &open()), Admission::Run);
    // Only an Install is held.
    for (plan, of) in plans(FORGE) {
        let expected = if of == Kind::Install {
            Admission::Hold
        } else if of == Kind::Reachable {
            Admission::Run
        } else {
            Admission::Refuse(Refusal::Busy)
        };
        assert_eq!(admit(&internal, &plan, &open()), expected, "{plan:?}");
    }
}

#[test]
fn full_names_the_figure_when_every_slot_is_taken() {
    let mut table = table(2, &[(1, run(FORGE, Kind::Check, false))]);
    assert_eq!(table.len(), 1);
    let two = Facts { figure: 2, ..open() };
    assert_eq!(table.full(2), None);
    assert_eq!(admit(&table, &plan(OTHER, Kind::Check), &two), Admission::Run);
    table.insert(Token::new(2), run(OTHER, Kind::Check, false)).expect("second slot");
    assert_eq!(table.full(2), Some(2));
    // The figure is the live one, not the one the table was made with.
    assert_eq!(table.full(3), None);
    for (plan, _) in plans(3) {
        assert_eq!(admit(&table, &plan, &two), Admission::Refuse(Refusal::Full(2)), "{plan:?}");
    }
    // The table hands back a run it has no slot for, and keeps what it has.
    let back = table.insert(Token::new(3), run(3, Kind::Check, false)).expect_err("no slot");
    assert_eq!(back.forge, 3);
    assert_eq!(table.len(), 2);
    // Busy is answered before full.
    assert_eq!(admit(&table, &plan(FORGE, Kind::Check), &two), Admission::Refuse(Refusal::Busy));
    // A slot freed, the table has room again.
    assert!(table.remove(&Token::new(2)).is_some());
    assert_eq!(table.full(2), None);
    assert!(table.get(&Token::new(1)).is_some());
    assert!(table.get(&Token::new(2)).is_none());
}

#[test]
fn a_run_is_read_and_changed_in_place() {
    let mut table = table(2, &[(1, run(FORGE, Kind::LocalTakeOver, false))]);
    table.get_mut(&Token::new(1)).expect("run").kind = Kind::LocalRemoval;
    table.get_mut(&Token::new(1)).expect("run").internal = true;
    let (token, run) = table.first().expect("one run");
    assert_eq!((*token, run.kind, run.internal), (Token::new(1), Kind::LocalRemoval, true));
    assert_eq!(table.iter().count(), 1);
    assert!(table.contains_key(&Token::new(1)));
    assert!(!table.is_empty());
}
