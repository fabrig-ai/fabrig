use super::chat_tests::{CHAT, DELEGATE, FIRST, PARTY, PRODUCING, PROJECT, REPAIRING, chat, facts, read, with_changes};
use super::*;
use crate::parts::{Inputs, Making, make};
use forge::change_way::{ChangeWay, WAY_GATE_FIRST, WayCharter, WayGate, WayRequirements, delegate_recipe};
use jig_domain_contract::parts::{ExecutorKind, PhaseLine};
use jig_domain_core::{Core, Limits, documents::MadePart};
use skein_codec::Record;
use skein_lib::{Env, Queue, Reader, Time};
use temper_client_protocol_wire::CHANGE_PART;
use temper_engine_step_kit::change_row::change_row;

pub(crate) const HEAD: [u8; 32] = [1; 32];
pub(crate) const BUILD: &[u8] = b"implementing";
pub(crate) const FIRST_WORD: &[u8] = b"qualifying";
pub(crate) const NEXT_WORD: &[u8] = b"checking docs";
pub(crate) const FLOOR: u64 = 1;
pub(crate) const NEXT_GATE: u64 = WAY_GATE_FIRST + 1;
const DEPTH: u32 = 2;
const NOW: Wall = Wall::from_nanos(20);
const NAME: &[u8] = b"qualify";
const WRITER: &[u8] = b"build";

fn gate(defaults: bool, charter: u32, doing: &[u8]) -> WayGate {
    WayGate {
        name: NAME.into(),
        defaults,
        charter: WayCharter::Deployment(charter),
        path_only: defaults,
        llm: None,
        blocking: true,
        freshness: change::Freshness::Clean,
        lens: None,
        max_verdicts: None,
        doing: Some(doing.into()),
    }
}

pub(crate) fn change_with_words(state: change::State, gate_number: Option<u64>) -> forge::ChangeRow {
    let mut row = change_row(None);
    row.change.state = state;
    if let Some(number) = gate_number {
        row.delegate = Some((DELEGATE, change::Delegate::Gate { number, head: HEAD }));
    }
    row.way_policy = Some(Box::new(ChangeWay {
        producer: Some(WayCharter::Deployment(3)),
        producer_recipe: Some(WRITER.into()),
        producer_doing: Some(BUILD.into()),
        landing: WayRequirements { ci: false, up_to_date: false, approvals: Box::new([]) },
        gates: Box::new([gate(false, row.review_charter, FIRST_WORD), gate(true, 4, NEXT_WORD)]),
        rules: Box::new([]),
        way: Some(b"release".as_slice().into()),
        priority: None,
        share: None,
    }));
    row.change.gates = Box::new([change::Gate {
        number: FLOOR,
        kind: change::GateKind::Agent,
        blocking: true,
        freshness: change::Freshness::Clean,
        eager: false,
    }]);
    row
}

fn fixture(row: forge::ChangeRow) -> forge::Domain {
    with_changes(PROJECT, [row, change_row(None)])
}

fn line(core: &Core, limits: &Limits, task: u64) -> TaskLine {
    let task = core.tasks.task(task).unwrap();
    d::task_line(core, limits, PARTY, task, None).unwrap()
}

fn reviewing() -> change::State {
    change::State::Gating { head: HEAD, asked: Box::new([]) }
}

#[test]
fn a_change_part_words_only_building_and_the_live_gate_of_a_reviewing_change() {
    let (core, limits) = chat();
    let row = line(&core, &limits, FIRST);
    for (state, gate, word) in [
        (PRODUCING, None, Some(BUILD)),
        (change::State::WaitingProducer { base: HEAD }, None, Some(BUILD)),
        (reviewing(), Some(WAY_GATE_FIRST), Some(FIRST_WORD)),
        (reviewing(), Some(FLOOR), Some(FIRST_WORD)),
        (reviewing(), None, None),
        (change::State::CancellingGates { head: HEAD }, None, None),
        (REPAIRING, Some(WAY_GATE_FIRST), None),
        (change::State::Resolving { requested: true, base: HEAD }, None, None),
        (change::State::Queued { head: HEAD, ready_since: NOW }, None, None),
        (change::State::Landing { head: HEAD }, None, None),
    ] {
        let saved = change_with_words(state.clone(), gate);
        assert_eq!(read(&core, &fixture(saved), row.clone()).doing.as_deref(), word, "{state:?}, {gate:?}");
    }
}

#[test]
fn handed_changes_and_changes_of_no_way_send_no_word() {
    let (core, limits) = chat();
    let row = line(&core, &limits, FIRST);
    let mut handed = change_with_words(reviewing(), Some(WAY_GATE_FIRST));
    let way = handed.way_policy.as_mut().unwrap();
    way.producer = None;
    way.producer_recipe = None;
    way.producer_doing = None;
    let mut plain = change_with_words(PRODUCING, None);
    plain.way_policy = None;
    for saved in [handed, plain] {
        assert_eq!(read(&core, &fixture(saved), row.clone()).doing, None);
    }
}

#[test]
fn procedure_children_keep_the_exact_word_of_their_admitted_recipe() {
    let (core, limits) = chat();
    let mut parent = change_with_words(reviewing(), None);
    parent.way_policy.as_mut().unwrap().gates[0].max_verdicts = Some(1);
    parent.change.capped_reviews = Box::new([change::CappedReview {
        number: WAY_GATE_FIRST,
        max_verdicts: 1,
        spent: 1,
        evidence: change::ReviewEvidence::Repair { revision: parent.spec_revision, head: HEAD },
    }]);
    let mut forge = fixture(parent);
    let env = Env { now: Time::ZERO, wall: NOW, limits: temper_engine_step_kit::start::limits().forge };
    let mut row = line(&core, &limits, DELEGATE);
    row.chip.phase = PhaseLine::Ended;
    for (index, (kind, name, word)) in [
        (change::Delegate::Produce, Some(WRITER), Some(BUILD)),
        (change::Delegate::Gate { number: WAY_GATE_FIRST, head: HEAD }, Some(NAME), Some(FIRST_WORD)),
        (change::Delegate::Gate { number: NEXT_GATE, head: HEAD }, Some(NAME), Some(NEXT_WORD)),
        (change::Delegate::Repair(change::Repair::Gate(WAY_GATE_FIRST)), Some(WRITER), None),
        (change::Delegate::Repair(change::Repair::Ci), None, None),
    ]
    .into_iter()
    .enumerate()
    {
        let child = DELEGATE + u64::try_from(index).unwrap();
        let parent = forge.change(FIRST).unwrap();
        let recipe = delegate_recipe(parent, &kind, forge.review_touched(parent));
        forge::step(
            &mut forge,
            &env,
            forge::Event::Delegated { task: FIRST, child, kind, close_at: None, recipe },
            &mut Queue::uncapped(),
        );
        let mut facts = facts(&core, &row);
        facts.task = child;
        let mut line = row.clone();
        line.chip.number = child;
        let part = part(&forge, &line, &facts, &empty_inputs());
        assert_eq!(part.recipe.as_deref(), name, "child {child}");
        assert_eq!(part.doing.as_deref(), word, "child {child}");
    }
    assert_eq!(
        read(&core, &forge, row).doing.as_deref(),
        Some(BUILD),
        "a later delegate does not change the earlier child"
    );
}

fn empty_inputs() -> Inputs {
    Inputs { card_paths: Map::with_capacity(0), recipe_words: Map::with_capacity(1) }
}

fn part(forge: &forge::Domain, row: &TaskLine, facts: &TaskFacts, inputs: &Inputs) -> w::ChangePart {
    let Making::Made(MadePart::Made(bytes)) = make(&mut Memory::new(), forge, row, facts, inputs, CHANGE_PART) else {
        panic!("a made change part");
    };
    w::ChangePart::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap()
}

#[test]
fn other_rows_word_only_the_recipe_resolved_for_that_row() {
    let (core, limits) = chat();
    let forge = fixture(change_with_words(PRODUCING, None));
    for (task, executor, recipe, word) in [
        (DELEGATE, ExecutorKind::Agent, Some(b"translate".as_slice()), Some(b"translating".as_slice())),
        (DELEGATE, ExecutorKind::Person, Some(b"proof".as_slice()), Some(b"proofreading".as_slice())),
        (DELEGATE, ExecutorKind::Agent, Some(b"plain".as_slice()), None),
        (DELEGATE, ExecutorKind::Agent, None, None),
        (CHAT, ExecutorKind::Agent, Some(b"chat".as_slice()), None),
    ] {
        let mut inputs = empty_inputs();
        let mut row = line(&core, &limits, task);
        row.chip.executor = executor;
        if let Some(recipe) = recipe {
            row.recipe = Some(Box::from(recipe));
        }
        if let Some(word) = word {
            inputs.recipe_words.insert(task, Box::from(word)).unwrap();
        }
        assert_eq!(part(&forge, &row, &facts(&core, &row), &inputs).doing.as_deref(), word, "{recipe:?}");
    }
}

#[test]
fn a_changed_word_marks_the_change_even_if_its_step_stays_reviewing() {
    let forge = fixture(change_with_words(PRODUCING, None));
    let mut memory = Memory::new();
    restored(&mut memory, &forge);
    let (_, mut hot) = forge.change(FIRST).unwrap().clone().split();
    assert_eq!(change_saved(&mut memory, &forge, DEPTH, &hot), None);
    hot.change.state = reviewing();
    for number in [WAY_GATE_FIRST, NEXT_GATE] {
        hot.delegate = Some((DELEGATE, change::Delegate::Gate { number, head: HEAD }));
        let marks = change_saved(&mut memory, &forge, DEPTH, &hot).expect("new word marks the change");
        assert!(marks.as_slice().contains(&FIRST));
        assert_eq!(change_saved(&mut memory, &forge, DEPTH, &hot), None, "no mark for an unchanged word");
    }
}
