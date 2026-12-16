//! A returning model's numbers in live task and proposal rows.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "the step harness retains and checks its boundary sequences in ordinary Rust"
)]
use super::effort_levels;
use super::revisions::{Harness, amendment, task, to};
use crate::{
    CharterModels, DeclaredSpeed, Event, Key, LlmChoice, LlmLater, ModelEffort, Models, New, Party, PersonAction,
    PersonProposal, PersonProposalState, Proposal, ProposalAction, ProposalHolder, ProposalState, RecurringOverlap,
    RecurringTemplate, Request, Stored,
};
use jig_domain_contract::{ModelMove, ModelMoves};
use skein_lib::{Name, Wall};

const CHARTER: u32 = 1;
const OLD: u32 = 1;
const REORDERED: u32 = 2;
const NEWEST: u32 = 3;
const OTHER: u8 = 0;
const STOCK: u8 = 1;
const OWN: u8 = 3;
const OWN_ONLY: u8 = 1;
const FALLBACK: u8 = 0;
const SAME_NAME_AT_STOCK: u8 = 2;
const BEFORE: Models = Models::Named((1 << OWN) | (1 << OTHER));
const AFTER: Models = Models::Named((1 << STOCK) | (1 << OTHER));

fn fast() -> Name<32> {
    Name::from_checked(b"fast").expect("fast fits")
}

fn choice(model: u8, effort: u8) -> LlmChoice {
    let main = ModelEffort { model, effort: Some(effort), speed: None };
    LlmChoice { main: Some(main), subagents: Some(Box::default()), later: None, account: None }
}

fn member(number: u64, model: u8, effort: u8, models: Models) -> New {
    let mut member = task(number, &[]);
    member.llm = Some(choice(model, effort));
    member.authority.models = models;
    member
}

const OTHER_LEVELS: &[&[u8]] = &[b"low"];
const OWN_LEVELS: &[&[u8]] = &[b"low", b"own-only"];
const STOCK_LEVELS: &[&[u8]] = &[b"default", b"medium", b"low"];

fn charter(revision: u32, model: u8, levels: &[&[u8]], speed: Option<Name<32>>) -> CharterModels {
    let speeds = match speed {
        Some(name) => Box::from([DeclaredSpeed { model, name }].as_slice()),
        None => Box::default(),
    };
    CharterModels {
        number: CHARTER,
        revision,
        resumes: false,
        models: Some(Box::new([OTHER, model])),
        later: None,
        extra: Box::default(),
        efforts: Box::new([effort_levels(OTHER_LEVELS), effort_levels(levels)]),
        speeds,
    }
}

fn home() -> Harness {
    let mut h = Harness::new();
    h.send(Event::Charters {
        newest: OLD,
        charters: Box::new([charter(OLD, OWN, OWN_LEVELS, Some(fast()))]),
        catalogue: crate::tests::catalogue_with(Box::new([
            effort_levels(OTHER_LEVELS),
            crate::EffortLevels::empty(),
            crate::EffortLevels::empty(),
            effort_levels(OWN_LEVELS),
        ])),
    });
    h
}

fn return_models(h: &mut Harness) -> Vec<Request> {
    return_in_order(h, [Some(SAME_NAME_AT_STOCK), Some(FALLBACK)])
}

fn return_in_order(h: &mut Harness, mapping: [Option<u8>; 2]) -> Vec<Request> {
    h.send(Event::Charters {
        newest: NEWEST,
        charters: Box::new([charter(OLD, STOCK, OWN_LEVELS, None), charter(NEWEST, STOCK, STOCK_LEVELS, Some(fast()))]),
        catalogue: crate::tests::catalogue_with(Box::new([effort_levels(OTHER_LEVELS), effort_levels(STOCK_LEVELS)])),
    });
    h.send(Event::ModelsMoved {
        moves: Box::new(ModelMoves {
            moves: Box::new([ModelMove {
                from: OWN,
                to: STOCK,
                efforts: Box::new(mapping),
                unset: Some(FALLBACK),
                stock_efforts: STOCK_LEVELS.iter().map(|name| Name::from_checked(name).unwrap()).collect(),
                speeds: Box::new([fast()]),
            }]),
        }),
        moving: false,
    })
}

fn saves(out: &[Request]) -> Vec<Key> {
    out.iter().filter_map(|r| if let Request::Save { record } = r { Some(record.key()) } else { None }).collect()
}

#[test]
fn a_return_saves_live_choices_that_their_version_takes() {
    const LIVE: u64 = 1;
    const UNCHANGED: u64 = 2;
    const ENDED: u64 = 3;
    let mut h = home();
    let mut given = choice(OWN, OWN_ONLY);
    given.main.as_mut().unwrap().speed = Some(fast());
    let other = ModelEffort { model: OTHER, effort: Some(0), speed: None };
    given.subagents = Some(Box::new([given.main.unwrap(), other]));
    given.later = Some(LlmLater {
        main: Some(ModelEffort { model: OWN, effort: Some(0), speed: Some(fast()) }),
        subagents: Some(Box::new([ModelEffort {
            speed: Some(Name::from_checked(crate::STANDARD_SPEED).expect("standard fits")),
            ..given.main.unwrap()
        }])),
    });
    let mut live = member(LIVE, OWN, OWN_ONLY, BEFORE);
    live.llm = Some(given.clone());
    h.make(vec![live, member(UNCHANGED, OTHER, 0, Models::All), member(ENDED, OWN, OWN_ONLY, BEFORE)]);
    h.send(Event::Cancel {
        reply_to: to(),
        by: Party::Person(9),
        operation: crate::Cancel { task: ENDED, reason: Box::default(), grace: None, message: None },
    });
    h.send(Event::EffectsSettled { task: ENDED });
    h.send(Event::Settled { task: ENDED });
    let ended = h.stored.get(&Key::Ended(ENDED)).expect("ended row").clone();
    let reordered: &[&[u8]] = &[b"own-only", b"low"];
    h.send(Event::Charters {
        newest: REORDERED,
        charters: Box::new([
            charter(OLD, OWN, OWN_LEVELS, Some(fast())),
            charter(REORDERED, OWN, reordered, Some(fast())),
        ]),
        catalogue: crate::tests::catalogue_with(Box::new([
            effort_levels(OTHER_LEVELS),
            crate::EffortLevels::empty(),
            crate::EffortLevels::empty(),
            effort_levels(reordered),
        ])),
    });

    let out = return_in_order(&mut h, [Some(FALLBACK), Some(SAME_NAME_AT_STOCK)]);
    assert_eq!(saves(&out), [Key::Live(LIVE)]);
    assert_eq!(h.stored.get(&Key::Ended(ENDED)), Some(&ended));
    let main = ModelEffort { model: STOCK, effort: Some(FALLBACK), speed: None };
    let standard = given.later.expect("later choice").subagents.unwrap().first().expect("standard sub-agent").speed;
    let wanted = LlmChoice {
        main: Some(main),
        subagents: Some(Box::new([main, other])),
        account: None,
        later: Some(LlmLater {
            main: Some(ModelEffort { effort: Some(SAME_NAME_AT_STOCK), ..main }),
            subagents: Some(Box::new([ModelEffort { speed: standard, ..main }])),
        }),
    };
    for number in [LIVE, UNCHANGED] {
        let row = h.domain.task(number).expect("live task");
        assert_eq!(crate::stored::fit::choice(&h.domain, row), Ok(None));
    }
    h.restart();
    let live = h.domain.task(LIVE).expect("restored live task");
    assert_eq!(live.llm(), Some(&wanted));
    assert_eq!(live.authority.models, AFTER);
    let names = live.effort_names().expect("return saved new keys");
    let shown: Vec<_> = names.iter().map(|n| (n.model, n.position, n.name.unwrap(), n.held_default)).collect();
    assert_eq!(
        shown,
        [
            (STOCK, Some(FALLBACK), Name::from_checked(b"default").unwrap(), true),
            (OTHER, Some(0), Name::from_checked(b"low").unwrap(), false),
            (STOCK, Some(SAME_NAME_AT_STOCK), Name::from_checked(b"low").unwrap(), false),
        ]
    );
}

#[test]
fn a_same_number_return_to_no_levels_predicts_and_commits_the_same_holders() {
    const STAYING: u64 = 1;
    const MOVING: u64 = 2;
    let mut h = home();
    let mut staying = member(STAYING, OWN, OWN_ONLY, BEFORE);
    let choice = staying.llm.as_mut().expect("named choices");
    choice.later = Some(LlmLater {
        main: choice.main,
        subagents: Some(Box::new([ModelEffort { model: OTHER, effort: Some(0), speed: None }])),
    });
    h.make(vec![staying]);
    h.send(Event::Charters {
        newest: REORDERED,
        charters: h.domain.charters().into(),
        catalogue: h.domain.catalogue.clone(),
    });
    h.make(vec![member(MOVING, OWN, OWN_ONLY, BEFORE)]);
    let mut stock = charter(NEWEST, OWN, &[], None);
    stock.efforts[0] = crate::EffortLevels::empty(); // The later subagent's low no longer fits.
    let versions = Box::new([h.domain.charters()[0].clone(), stock]);
    let moves = Box::new(ModelMoves {
        moves: Box::new([ModelMove {
            from: OWN,
            to: OWN,
            efforts: Box::new([None, None]),
            unset: None,
            stock_efforts: Box::default(),
            speeds: Box::default(),
        }]),
    });
    let mut held = skein_lib::Map::with_capacity(crate::tests::KEPT.revisions + 1);
    h.domain.held_after_moves(None, NEWEST, &versions[..], Some(&moves), &mut held);
    assert_eq!(held.iter().map(|(&revision, ())| revision).collect::<Vec<_>>(), [OLD]);
    h.send(Event::Charters {
        newest: NEWEST,
        charters: versions,
        catalogue: crate::tests::catalogue_with(Box::new([
            crate::EffortLevels::empty(),
            crate::EffortLevels::empty(),
            crate::EffortLevels::empty(),
            crate::EffortLevels::empty(),
        ])),
    });
    let out = h.send(Event::ModelsMoved { moves, moving: true });
    assert!(out.contains(&Request::MovedToNewest { moved: 1, stayed: 1 }));
    assert_eq!(saves(&out), [Key::Live(STAYING), Key::Live(MOVING)]);
    h.restart();
    let stayed = h.domain.task(STAYING).expect("staying task");
    let advanced = h.domain.task(MOVING).expect("moving task");
    assert_eq!((stayed.settings.task, advanced.settings.task), (OLD, NEWEST));
    assert_eq!((h.domain.holders(OLD), h.domain.holders(REORDERED), h.domain.holders(NEWEST)), (1, 0, 1));
    let fallback = crate::SavedEffort { model: OWN, position: None, name: None, held_default: true };
    assert_eq!(stayed.effort_names().unwrap()[0], fallback);
    assert_eq!(advanced.effort_names(), Some(&[][..]));
    for row in [stayed, advanced] {
        assert_eq!(row.llm().expect("stock choice").main, Some(ModelEffort { model: OWN, effort: None, speed: None }));
    }
}

fn proposal_actions(model: u8, effort: u8, models: Models) -> [ProposalAction; 5] {
    const DELEGATE: u64 = 2;
    const PROPOSER: u64 = 1;
    let new = member(DELEGATE, model, effort, models);
    let authority = new.authority.clone();
    let mut change = amendment();
    change.authority = Some(authority.clone());
    change.llm = new.llm.clone();
    [
        ProposalAction::Batch(Box::new([new])),
        ProposalAction::Amend { task: PROPOSER, revision: 1, amendment: change },
        ProposalAction::Widen { task: PROPOSER, authority: authority.clone() },
        ProposalAction::Effect {
            connector: 1,
            authority: authority.clone(),
            attempt: 1,
            completion: 1,
            position: 1,
            purpose: 1,
        },
        ProposalAction::ProcedureEffect { connector: 1, authority, step: 1, purpose: 1 },
    ]
}

#[test]
fn pending_task_proposals_follow_the_model_that_returned() {
    const PROPOSER: u64 = 1;
    const PROPOSAL: u64 = 17;
    let cases = proposal_actions(OWN, OWN_ONLY, BEFORE).into_iter().zip(proposal_actions(STOCK, FALLBACK, AFTER));
    for (action, expected) in cases {
        let mut h = home();
        h.make(vec![task(PROPOSER, &[])]);
        h.send(Event::Propose {
            reply_to: to(),
            proposal: Proposal {
                number: PROPOSAL,
                proposer: PROPOSER,
                project: 1,
                action,
                reason: Box::default(),
                as_holder: false,
                state: ProposalState::Pending { holder: ProposalHolder::Person(9), since: Wall::EPOCH, holding: None },
            },
        });
        let out = return_models(&mut h);
        assert_eq!(saves(&out), [Key::Live(PROPOSER)], "{expected:?}");
        let Stored::Live(row) = &h.stored[&Key::Live(PROPOSER)] else { panic!("live proposer") };
        assert_eq!(row.proposal.as_ref().expect("pending proposal saved").action, expected);
    }
}

#[test]
fn a_return_moves_recurring_members_and_saves_the_master() {
    const MASTER: u64 = 100;
    const MEMBER: u64 = 1;
    let mut h = home();
    let mut master = task(MASTER, &[]);
    master.executor = crate::Executor::Procedure { connector: 1, code: 1 };
    master.contract = crate::Contract::Report { words: 0 };
    master.numbers.budget = 0;
    master.recurring = Some(Box::new(RecurringTemplate {
        key: 1,
        batch: Box::new([member(MEMBER, OWN, OWN_ONLY, BEFORE)]),
        overlap: RecurringOverlap::Skip,
    }));
    h.send(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::default(),
        reply_to: to(),
        creator: Party::Deployment { project: 1 },
        batch: Box::new([master]),
    });
    let out = return_models(&mut h);
    assert_eq!(saves(&out), [Key::Live(MASTER)]);
    let Stored::Live(row) = &h.stored[&Key::Live(MASTER)] else { panic!("live master") };
    let batch = &row.procedure().expect("procedure").recurring.as_ref().expect("recurring template").template.batch;
    assert_eq!(batch.as_ref(), [member(MEMBER, STOCK, FALLBACK, AFTER)]);
}

#[test]
fn a_pending_person_proposals_choice_is_saved_at_return() {
    const PROPOSAL: u64 = 17;
    const MEMBER: u64 = 1;
    const PROPOSER: u64 = 9;
    const PROJECT: u32 = 1;
    let mut h = home();
    let mut before = member(MEMBER, OWN, OWN_ONLY, BEFORE);
    let mut after = member(MEMBER, STOCK, FALLBACK, AFTER);
    for member in [&mut before, &mut after] {
        member.funder = crate::Funder::Pool { project: PROJECT, period: 0, person: PROPOSER };
    }
    h.send(Event::ProposePerson {
        reply_to: to(),
        proposal: PersonProposal {
            number: PROPOSAL,
            proposer: PROPOSER,
            project: PROJECT,
            action: PersonAction::Batch(Box::new([before])),
            reason: Box::default(),
            state: PersonProposalState::Pending { since: Wall::EPOCH },
        },
    });
    let out = return_models(&mut h);
    assert_eq!(saves(&out), [Key::PersonProposal(PROPOSAL)]);
    let Stored::PersonProposal(row) = &h.stored[&Key::PersonProposal(PROPOSAL)] else { panic!("saved proposal") };
    assert_eq!(row.batch(), [after]);
}
