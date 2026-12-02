//! Room checks that directly exercise snapshots and held run calls
//! (temper/docs/design/domain/agent/room.md, 4).

use super::super::{bytes, resume_fixture};
use crate::room::{BRIEF_ROOM, Cost, HostPart, Measure, Refusal, WAKES, Wake};
use crate::{Domain, Limits, PartyInput};
use alloc::boxed::Box;
use jig_domain_contract::ops;
use jig_domain_core::{
    self as core,
    settings::{self, Edit, Item, Setting, Value},
};
use jig_domain_people as people;
use jig_domain_tasks::Reasons;
use skein_lib::{Env, List, ReplyTo, Token};
use temper_engine_step_kit::room::*;

#[path = "revision.rs"]
mod revision;

use super::super::step_room_fixture::rest_configuration;
use super::settled;

#[test]
fn an_overlay_is_judged_over_the_default_not_the_current_change() {
    let (mut root, env) = owner_root();
    assert_eq!(
        settled(&mut root, &env, change()),
        people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 })
    );
    *root.host_part = HOST;
    // The current whole charter is short; a fields-only overlay replaces it with the fitting default.
    let current = jig_domain_core::test_access::core(&root.engine).settings.current();
    let preview = jig_domain_core_vocabulary::settings::preview::Preview::new(current);
    assert_eq!(crate::route::room_refusal(&root, preview, &overlay_items(overlay(0, None)), &[]), None);
}

#[test]
fn a_reset_carries_its_previously_admitted_value() {
    let (mut root, env) = owner_root();
    let _changed = settled(&mut root, &env, change());
    // Even the default leaves zero bytes under this new host bound.
    *root.host_part = HostPart { bound: Some(0), ..HOST };
    let reply = settled(&mut root, &env, {
        let change = Box::new(settings::Change {
            against: 2,
            items: Box::new([Item { setting: Setting::Charter(CHARTER), edit: Edit::Reset }]),
            running: settings::Running::Stays,
        });
        PartyInput::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(REPLY), sign_in: 1, key: [3; 16] },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [4; 32],
                    projects: settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
            kinds: Box::new([]),
        }
    });
    assert_eq!(reply, people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 3 }));
    assert_eq!(
        jig_domain_core::test_access::core(&root.engine).settings.current().charter(CHARTER),
        Some(&resume_fixture::charter())
    );
}

fn project_file(instructions: u32, parts: u32, reason: &[u8], part_bytes: u32) -> Box<[u8]> {
    let header = skein_lib::bytes::concat(&[b"\n## part, on: ", reason, b"\n"]);
    let instructions = bytes(instructions);
    let part = bytes(part_bytes);
    let sections = header.len().checked_add(part.len()).unwrap().checked_mul(usize::try_from(parts).unwrap()).unwrap();
    let mut file = skein_lib::Writer::new(instructions.len().checked_add(sections).unwrap());
    file.put(&instructions).unwrap();
    for _ in 0..parts {
        file.put(&header).unwrap();
        file.put(&part).unwrap();
    }
    file.finish()
}

#[expect(clippy::disallowed_methods, reason = "the project file fixture writes ASCII Markdown")]
fn composed(fields: &crate::Charter, overlay: &settings::Overlay, file: &[u8]) -> crate::Charter {
    let file = temper_protocol_temper_dir::read_project_charter(b"implementer", ::core::str::from_utf8(file).unwrap())
        .unwrap();
    let mut project = fields.clone();
    project.policy.instructions = file.instructions;
    project.parts = file.parts;
    settings::overlaid(&project, overlay)
}

fn judge_project(
    file: &[u8],
    deployment: &temper_engine_domain_forge::DeploymentCharters,
) -> temper_protocol_temper_dir::Verdict {
    use skein_forge::api::{Answer, Entry, EntryKind};
    use temper_protocol_temper_dir::{Home, Reading, Workflows};
    let head = [0; 32];
    let mut read = Reading::new(head, 65_536, Workflows::Forgejo);
    for (path, name, kind) in [
        (b".temper".as_slice(), b"charters".as_slice(), EntryKind::Directory),
        (b".temper/charters".as_slice(), b"implementer.md".as_slice(), EntryKind::File),
    ] {
        read.take(&Ok(Answer::Directory {
            head,
            path: path.into(),
            truncated: false,
            entries: Box::new([Entry { name: name.into(), kind }]),
        }))
        .unwrap();
    }
    read.take(&Ok(Answer::File {
        head,
        path: b".temper/charters/implementer.md".as_slice().into(),
        bytes: file.into(),
        truncated: false,
    }))
    .unwrap();
    assert!(read.next().is_none());
    read.judge(Home::Here, deployment, Some(&read))
}

#[test]
fn deployment_charter_room_is_exact_for_whole_and_overlaid_settings() {
    const UNBOUNDED: HostPart = HostPart { bound: None, ..HOST };
    for overlaid in [false, true] {
        let mut config = resume_fixture::config(7);
        let mut stock = deployment_charter(b"implementer");
        stock.parts = parts(100); // The project's parts replace these, even under an overlay.
        config.core.defaults.charters = Box::new([stock.clone()]);
        config.host_part = UNBOUNDED;
        let (mut root, env) = owner_root_with_config(config, &resume_fixture::limits());
        let words = if overlaid {
            let mut overlay = overlay(37, Some(41));
            // On the later wake no overlay part supplies the tail. A selected
            // project part may turn the overlay's one-byte closing line into two.
            overlay.instructions = skein_lib::bytes::concat(&[&overlay.instructions, b"\n"]);
            overlay.parts =
                Box::new([overlay.parts[0].clone(), core::CharterPart { on: Reasons::FIRST, instructions: bytes(17) }]);
            assert_eq!(
                settled(&mut root, &env, with_items(change(), overlay_items(overlay.clone()))),
                people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 })
            );
            overlay
        } else {
            let mut whole = stock;
            whole.policy.instructions = b"These words are set whole.".as_slice().into();
            assert_eq!(
                settled(
                    &mut root,
                    &env,
                    with_items(
                        change(),
                        Box::new([Item {
                            setting: Setting::Charter(CHARTER),
                            edit: Edit::Set(Value::Charter(Box::new(whole))),
                        }])
                    )
                ),
                people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 })
            );
            settings::Overlay::empty()
        };
        let core = jig_domain_core::test_access::core(&root.engine);
        let fields = core.charter(CHARTER).unwrap();
        let mut limits = env.limits;
        limits.tasks.charter_parts = 3;
        exact_whole_room(core, fields, &words, limits);
        exact_wake_rooms(core, fields, &words, &limits);
    }
}

fn exact_whole_room(core: &core::Core, fields: &crate::Charter, words: &settings::Overlay, mut limits: Limits) {
    use jig_domain_core_vocabulary::limits::{parts_owned_bytes, policy_owned_bytes};
    const BYTES: u32 = 256;
    const UNBOUNDED: HostPart = HostPart { bound: None, ..HOST };
    let at_bytes = project_file(BYTES, 0, b"first", 0);
    let past_bytes = project_file(BYTES + 1, 0, b"first", 0);
    let at = composed(fields, words, &at_bytes);
    let jig_cost = |charter: &crate::Charter| {
        policy_owned_bytes(&charter.policy).unwrap().checked_add(parts_owned_bytes(&charter.parts).unwrap()).unwrap()
    };
    limits.journal.run_bytes = u32::try_from(jig_cost(&at)).unwrap();
    let parts = limits.tasks.charter_parts;
    let jig = crate::limits::core_limits(&limits);
    let check = |charter: &crate::Charter| {
        settings::check::shape(Setting::Charter(CHARTER), &Value::Charter(Box::new(charter.clone())), &jig)
    };
    let deployment =
        crate::deployment_charters::snapshot_after(core.settings.current(), CHARTER, &jig, &UNBOUNDED, &[]);
    let offered = &deployment.offered[0];
    let project_parts = parts.checked_sub(u32::try_from(words.parts.len()).unwrap()).unwrap();
    assert_eq!((offered.bytes, offered.parts), (Some(u64::from(BYTES)), project_parts));
    assert_eq!(check(&at), Ok(()));
    let past = composed(fields, words, &past_bytes);
    assert!(check(&past).is_err());
    assert_eq!(jig_cost(&past), u64::from(limits.journal.run_bytes) + 1);
    assert!(judge_project(&at_bytes, &deployment).faults.is_empty());
    assert!(judge_project(&past_bytes, &deployment).faults[0].why.starts_with(b"its words take "));
    for extra in [0, 1] {
        let file = project_file(0, project_parts.checked_add(extra).unwrap(), b"first", 4);
        let charter = composed(fields, words, &file);
        assert_eq!(charter.parts.len(), usize::try_from(parts.checked_add(extra).unwrap()).unwrap());
        assert_eq!(check(&charter).is_err(), extra != 0);
        assert_eq!(judge_project(&file, &deployment).faults.is_empty(), extra == 0);
    }
}

fn exact_wake_rooms(core: &core::Core, fields: &crate::Charter, words: &settings::Overlay, limits: &Limits) {
    const BYTES: u32 = 256;
    const FLOOR: Cost = Cost { owned: 13, encoded: 19, rendered: 0 };
    const UNBOUNDED: HostPart = HostPart { bound: None, floor: FLOOR, ..HOST };
    // Positive project instructions pay an overlay join; one part selects just one wake.
    for (index, wake) in WAKES.into_iter().enumerate() {
        let reason: &[u8] = match wake {
            Wake::First => b"first",
            Wake::Later => b"nothing_awaited",
        };
        let file = project_file(1, 1, reason, BYTES - 3);
        let over = project_file(1, 1, reason, BYTES - 2);
        let at = composed(fields, words, &file);
        let past = composed(fields, words, &over);
        let cost = UNBOUNDED.on_wake(&at, wake.reasons());
        let extra = 123;
        for (measure, host) in [
            (
                Measure::Owned,
                HostPart {
                    allowance: cost.owned.checked_add(FLOOR.owned).unwrap().checked_add(extra).unwrap(),
                    fixed: Cost { owned: extra, ..ZERO },
                    ..UNBOUNDED
                },
            ),
            (
                Measure::Encoded,
                HostPart {
                    allowance: cost.encoded.checked_add(FLOOR.encoded).unwrap().checked_add(extra).unwrap(),
                    fixed: Cost { encoded: extra, ..ZERO },
                    ..UNBOUNDED
                },
            ),
            (Measure::Rendered, HostPart { bound: Some(cost.rendered.checked_add(BRIEF_ROOM).unwrap()), ..UNBOUNDED }),
        ] {
            let deployment = crate::deployment_charters::snapshot_after(
                core.settings.current(),
                CHARTER,
                &crate::limits::core_limits(limits),
                &host,
                &[],
            );
            let room = deployment.offered[0].wakes[index];
            assert_eq!((room.wake, room.measure, room.bytes), (wake, measure, Some(u64::from(BYTES))));
            assert_eq!(host.check(&at), Ok(()));
            let measured = host.on_wake(&at, wake.reasons());
            match measure {
                Measure::Owned => assert_eq!(measured.owned.checked_add(host.floor.owned).unwrap(), host.allowance),
                Measure::Encoded => {
                    assert_eq!(measured.encoded.checked_add(host.floor.encoded).unwrap(), host.allowance);
                }
                Measure::Rendered => {
                    assert_eq!(measured.rendered.checked_add(BRIEF_ROOM).unwrap(), host.bound.unwrap());
                }
            }
            let refusal = host.check(&past).unwrap_err();
            match refusal {
                Refusal::Fixed(unfit) => assert_eq!((unfit.wake, unfit.measure), (wake, measure)),
                Refusal::Rendered(short) => assert_eq!((short.wake, Measure::Rendered), (wake, measure)),
            }
            assert!(judge_project(&file, &deployment).faults.is_empty());
            let verdict = judge_project(&over, &deployment);
            let [fault] = verdict.faults.as_ref() else { panic!("one room fault: {verdict:?}") };
            assert!(fault.why.starts_with(&skein_lib::bytes::concat(&[b"on a ", wake.name(), b" wake"])));
        }
    }
}

fn run_root() -> (Domain, Env<Limits>, u64) {
    let mut config = resume_fixture::config(7);
    config.host_part = HOST;
    run_root_with(config, &resume_fixture::limits())
}

fn run_root_with(config: crate::Config, limits: &Limits) -> (Domain, Env<Limits>, u64) {
    run_root_with_records(config, limits, &[])
}

fn run_root_with_records(
    mut config: crate::Config,
    limits: &Limits,
    extra: &[crate::Record],
) -> (Domain, Env<Limits>, u64) {
    let (source, _, task) = super::super::live_task(None, jig_domain_tasks::Executor::Agent { charter: CHARTER });
    let mut row = jig_domain_core::test_access::core(&source.engine).tasks.task(task).unwrap().clone();
    row.authority.tools = core::RunPolicy::EVERY_FAMILY;
    config.core.defaults.rules.ceiling.tools.0 |= core::ToolFamilies::JIG.settings;
    config.core.seed_projects[0].policy.policy.ceiling.tools.0 |= core::ToolFamilies::JIG.settings;
    let mut records = List::uncapped();
    for record in [
        crate::Record::Core(core::Record::Tasks(jig_domain_tasks::Stored::Ledger(
            *jig_domain_core::test_access::core(&source.engine).tasks.funding(row.funder).unwrap(),
        ))),
        crate::Record::Core(core::Record::Tasks(jig_domain_tasks::Stored::Live(Box::new(row)))),
    ] {
        records.push(record).unwrap();
    }
    for record in extra {
        records.push(record.clone()).unwrap();
    }
    let (mut root, env) = resume_fixture::root_with_records(config, limits, records.as_slice());
    crate::tests::place_run_proof(&mut root, task, None, 1, Token::new(7));
    (root, env, task)
}

fn run_proposal(
    root: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    items: Box<[Item]>,
    reason: &[u8],
) -> (crate::CallKey, crate::Decision) {
    use crate::route::host_route::{Flight, FlightRender};
    let key = crate::CallKey { task, attempt: 1, completion: 1, position: 0 };
    let mut flight =
        Flight::new(key, b"proposal".as_slice().into(), b"propose_settings".as_slice().into(), FlightRender::Plain);
    flight.project = Some(1);
    root.host_calls.begin_render(REPLY, flight).unwrap();
    let mut decision = crate::Decision::decide(&mut root.journal, &env.limits.journal);
    crate::route::relay_payload(
        root,
        env,
        &mut decision,
        ReplyTo::new(REPLY),
        key,
        crate::Call {
            completion: 1,
            position: 0,
            tool: crate::Tool::ProposeSettings {
                more: false,
                against: 1,
                items,
                reason: reason.into(),
                kinds: Box::new([]),
            },
        },
        Some(&crate::route::settings_parts::Caller {
            tools: resume_fixture::charter().policy.tools,
            roster: jig_domain_contract::settings::Roster { scope: 1, members: Box::default() },
        }),
        None,
    );
    (key, decision)
}

#[test]
fn a_runs_proposal_judges_overlays_over_the_default() {
    let default_bytes = u32::try_from(resume_fixture::charter().policy.instructions.len()).unwrap();
    let added = SHORT_INSTRUCTIONS - default_bytes - 2;
    for (overlay, short) in [
        (overlay(added, None), true),
        (overlay(0, Some(added)), true),
        (overlay(added - 1, None), false),
        (overlay(0, Some(added - 1)), false),
        (overlay(0, None), false),
    ] {
        let (mut root, env, task) = run_root();
        let (_, mut decision) = run_proposal(&mut root, &env, task, overlay_items(overlay), b"an overlay");
        if short {
            let call = super::engine_room_reply(&mut root, &env, &mut decision);
            assert_eq!(call.answer, core::SettledAnswer::Host { error: true, body: WORDS.into() });
        } else {
            let Some(crate::Work::JudgedAct { input, .. }) = root.work.pop() else {
                panic!("the fitting overlay reaches jig")
            };
            let core::Event::Hosting(core::engine::host::Hosting::Act {
                act,
                carrying: Some(core::Carrying::Proposed(_)),
                ..
            }) = *input
            else {
                panic!("the fitting overlay is carried to jig")
            };
            let [ops::Op::Propose { proposed: ops::Proposed::Settings { .. }, .. }] = act.ops.as_slice() else {
                panic!("a settings proposal operation")
            };
        }
        assert!(root.work.is_empty());
    }
}

#[test]
fn a_runs_short_proposal_is_answered_and_its_next_call_is_decided() {
    run_refusal(&HOST, WORDS);
}

#[test]
fn a_runs_unfit_proposal_is_answered_and_its_next_call_is_decided() {
    run_refusal(&fixed_host(&short_charter()), FIXED_WORDS);
}

#[test]
fn a_run_can_propose_enabling_rest_where_the_named_part_fits() {
    let fixture = run_root_with_owner(rest_configuration(false, true), &resume_fixture::limits());
    run_proposal_with(fixture, rest_items(), None);
}

#[test]
fn a_run_can_propose_adding_an_unnamed_model_to_rest() {
    let fixture = run_root_with_owner(rest_configuration(true, false), &resume_fixture::limits());
    run_proposal_with(fixture, model_items(), None);
}

#[test]
fn a_run_can_propose_raising_the_rest_alternative_limit() {
    let fixture = run_root_with_owner(rest_configuration(true, true), &no_alternatives());
    run_proposal_with(fixture, limits_items(), None);
}

fn run_root_with_owner(mut config: crate::Config, limits: &Limits) -> (Domain, Env<Limits>, u64) {
    let records = owner_records(&mut config.core, &[]);
    run_root_with_records(config, limits, &records)
}

fn run_refusal(host: &HostPart, words: &[u8]) {
    let mut config = resume_fixture::config(7);
    config.host_part = *host;
    run_refusal_with(run_root_with(config, &resume_fixture::limits()), short_items(), words);
}

fn run_refusal_with((root, env, task): (Domain, Env<Limits>, u64), items: Box<[Item]>, words: &[u8]) {
    run_proposal_with((root, env, task), items, Some(words));
}

fn run_proposal_with((mut root, env, task): (Domain, Env<Limits>, u64), items: Box<[Item]>, refusal: Option<&[u8]>) {
    let (key, mut decision) = run_proposal(&mut root, &env, task, items, b"settings");
    if let Some(words) = refusal {
        let call = super::proposal_room_reply(&mut root, &env, &mut decision, false);
        assert_eq!(call.answer, core::SettledAnswer::Host { error: true, body: words.into() });
        assert!(jig_domain_core::test_access::core(&root.engine).calls.decision(key).is_none());
    } else {
        crate::route::route_into(&mut root, &env, &mut decision);
        let part = jig_domain_core::test_access::core(&root.engine).calls.decision(key);
        let Some(core::CallPart::Proposed { .. }) = part else { panic!("{part:?}") };
    }
    assert_eq!(jig_domain_core::test_access::core(&root.engine).settings.current().newest(), 1);
    let next = crate::CallKey { completion: 2, ..key };
    crate::route::relay_payload(
        &mut root,
        &env,
        &mut decision,
        ReplyTo::new(REPLY),
        next,
        crate::Call { completion: 2, position: 0, tool: crate::Tool::Unavailable },
        None,
        None,
    );
    crate::route::route_into(&mut root, &env, &mut decision);
    assert_eq!(
        jig_domain_core::test_access::core(&root.engine).calls.decision(next),
        Some(&core::CallPart::Unavailable)
    );
    assert!(jig_domain_core::test_access::core(&root.engine).current_proof(task, 1));
    assert!(jig_domain_core::test_access::core(&root.engine).tasks.task(task).is_some());
}

fn owner_root() -> (Domain, Env<Limits>) {
    owner_root_with_limits(&resume_fixture::limits())
}

pub(crate) fn owner_root_with_limits(limits: &Limits) -> (Domain, Env<Limits>) {
    owner_root_with_config(resume_fixture::config(7), limits)
}

fn owner_root_with_config(config: crate::Config, limits: &Limits) -> (Domain, Env<Limits>) {
    owner_root_with_records(config, limits, &[])
}

fn owner_root_with_records(
    mut config: crate::Config,
    limits: &Limits,
    extra: &[crate::Record],
) -> (Domain, Env<Limits>) {
    let records = owner_records(&mut config.core, extra);
    resume_fixture::root_with_records(config, limits, &records)
}

#[test]
fn an_accepted_stored_proposal_keeps_its_admitted_charter() {
    let (mut root, env) = owner_root();
    let people::Reply::Outcome(people::Outcome::Proposed { proposal: number, .. }) =
        settled(&mut root, &env, proposal())
    else {
        panic!("the proposal is stored");
    };
    *root.host_part = HOST;
    let reply = settled(
        &mut root,
        &env,
        PartyInput::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(REPLY), sign_in: 1, key: [3; 16] },
                jig_domain_contract::requests::ApplicationScope::Project(people::DEPLOYMENT),
                ops::Op::DecideProposal {
                    proposer: people::Proposer::Party(1),
                    proposal: number,
                    decision: people::ProposalDecision::Accept,
                    running: Some(people::Running::Stays),
                },
            )),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        },
    );
    let people::Reply::Outcome(people::Outcome::ProposalDecided { choice: people::ProposalChoice::Accepted, .. }) =
        reply
    else {
        panic!("the stored proposal is accepted: {reply:?}");
    };
    assert_eq!(
        jig_domain_core::test_access::core(&root.engine)
            .settings
            .current()
            .charter(CHARTER)
            .unwrap()
            .policy
            .instructions
            .len(),
        usize::try_from(SHORT_INSTRUCTIONS).unwrap()
    );
}

#[test]
fn fixed_parts_refuse_party_changes_proposals_and_default_overlays() {
    for propose in [false, true] {
        for overlaid in [false, true] {
            let mut config = resume_fixture::config(7);
            let mut input = if propose { proposal() } else { change() };
            let at;
            if overlaid {
                let overlay = overlay(0, Some(600));
                let charter = settings::overlaid(&resume_fixture::charter(), &overlay);
                config.host_part = fixed_host(&charter);
                input = with_items(input, overlay_items(overlay));
                at = 0;
            } else {
                config.host_part = fixed_host(&short_charter());
                at = 1;
            }
            let (mut root, env) = owner_root_with_config(config, &resume_fixture::limits());
            assert_eq!(
                settled(&mut root, &env, input),
                people::Reply::Refused(people::Refusal::Judged {
                    at,
                    setting: Setting::Charter(CHARTER),
                    why: FIXED_WORDS.into(),
                })
            );
        }
    }
}

#[test]
fn applying_a_charter_reserves_its_brief_floor_with_or_without_an_agent() {
    let mut charter = short_charter();
    charter.policy.instructions = bytes(3_500);
    let base = HostPart { allowance: 65_536, bound: None, ..HOST };
    let bytes = base.on_wake(&charter, Reasons::FIRST).owned;
    for bound in [Some(100_000), None] {
        for propose in [false, true] {
            for (fixed, fits) in [(54_320, false), (51_656, true)] {
                let mut config = resume_fixture::config(7);
                config.host_part = HostPart {
                    bound,
                    fixed: Cost { owned: fixed - bytes, ..ZERO },
                    floor: Cost { owned: 13_880, encoded: 13_500, ..ZERO },
                    ..base
                };
                let (mut root, env) = owner_root_with_config(config, &resume_fixture::limits());
                let input = if propose { proposal() } else { change() };
                let mut items = short_items();
                items[1].edit = Edit::Set(Value::Charter(Box::new(charter.clone())));
                let reply = settled(&mut root, &env, with_items(input, items));
                if fits && propose {
                    let people::Reply::Outcome(people::Outcome::Proposed { .. }) = reply else { panic!("{reply:?}") };
                } else if fits {
                    assert_eq!(reply, people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 }));
                } else {
                    assert_eq!(reply, people::Reply::Refused(people::Refusal::Judged {
                        at: 1,
                        setting: Setting::Charter(CHARTER),
                        why: b"charter 1 on a first wake is 54,320 bytes owned before its brief, leaving its brief 11,216 of the 13,880 its floor needs; trim its text, parts or tool families".as_slice().into(),
                    }));
                }
            }
        }
    }
}
