//! Charter values are checked before reaching the core
//! (temper/docs/design/domain/agent/tools.md).

use super::resume_fixture;
use crate::room::{Measure, Refusal, Short, Unfit};
use crate::{Delivery, Domain, Event, Limits, PartyInput, PartyRequest, Request};
use alloc::boxed::Box;
use jig_domain_contract::ops;
use jig_domain_core::test_access;
use jig_domain_core::{
    self as core,
    settings::{self as settings, Edit, Item, Setting, Value},
};
use jig_domain_people as people;
use skein_lib::{Env, Queue, ReplyTo, Token, Wall};

// A synthetic host part isolates the admission boundary from smith's measured table.
const ZERO: crate::room::Cost = crate::room::Cost { rendered: 0, owned: 0, encoded: 0 };
const HOST: crate::room::HostPart = crate::room::HostPart {
    bound: Some(3_048),
    allowance: u64::MAX,
    fixed: ZERO,
    model: ZERO,
    always: ZERO,
    families: [ZERO; 12],
    asking: ZERO,
    asking_settings: ZERO,
    declaration_override: None,
    inspect: 0,
    modify: 0,
    shell: 0,
    agents: 0,
    floor: ZERO,
    ..crate::room::HostPart::EMPTY
};
const CHARTER: u32 = 1;
const REPLY: Token = Token::new(9);
// 3,048 - (999 instruction bytes + two line-ending bytes) = 2,047.
const SHORT_INSTRUCTIONS: u32 = 999;
const WORDS: &[u8] =
    b"charter 1 on a first wake leaves its brief 2,047 bytes of its host part's 3,048; it needs at least 2,048";

fn root(host: &crate::room::HostPart) -> (Domain, Env<Limits>) {
    let mut config = resume_fixture::config(7);
    config.host_part = *host;
    resume_fixture::root_with_config(config)
}
#[test]
fn the_root_keeps_the_host_charge_table_out_of_line() {
    let (domain, _) = root(&HOST);
    assert_eq!(size_of_val(&domain.host_part), size_of::<&crate::room::HostPart>());
}

fn short_charter() -> crate::Charter {
    let mut charter = resume_fixture::charter();
    charter.policy.instructions = super::bytes(SHORT_INSTRUCTIONS);
    charter
}
fn parts(bytes: u32) -> Box<[core::CharterPart]> {
    Box::new([core::CharterPart { on: jig_domain_tasks::Reasons::FIRST, instructions: super::bytes(bytes) }])
}

fn overlay(instructions: u32, part: Option<u32>) -> settings::Overlay {
    let mut overlay = settings::Overlay::empty();
    overlay.instructions = super::bytes(instructions);
    overlay.parts = match part {
        Some(bytes) => parts(bytes),
        None => Box::new([]),
    };
    overlay.shell = Some(false);
    overlay.resume = Some(false);
    overlay
}

fn overlay_items(overlay: settings::Overlay) -> Box<[Item]> {
    Box::new([Item { setting: Setting::Charter(CHARTER), edit: Edit::Set(Value::Overlay(Box::new(overlay))) }])
}

fn with_items(input: PartyInput, items: Box<[Item]>) -> PartyInput {
    let PartyInput::Act { mut act, carrying, kinds, models } = input else { panic!("settings act") };
    let carrying = match carrying {
        Some(core::Carrying::Settings(mut change)) => {
            change.items = items;
            let Some(ops::Op::ChangeSettings { projects, .. }) = act.ops.get_mut(0) else { panic!("settings change") };
            *projects = settings::application::projects(&change.items);
            core::Carrying::Settings(change)
        }
        Some(core::Carrying::Proposed(mut change)) => {
            change.items = items;
            core::Carrying::Proposed(change)
        }
        _ => unreachable!("a settings entrance"),
    };
    PartyInput::Act { act, carrying: Some(carrying), models, kinds }
}

fn items() -> Box<[Item]> {
    Box::new([
        Item { setting: Setting::Rules, edit: Edit::Reset },
        Item { setting: Setting::Charter(CHARTER), edit: Edit::Set(Value::Charter(Box::new(short_charter()))) },
    ])
}
fn change() -> PartyInput {
    change_after(1)
}
fn change_after(against: u8) -> PartyInput {
    {
        let change = Box::new(settings::Change {
            against: u32::from(against),
            items: items(),
            running: settings::Running::Stays,
        });
        PartyInput::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(REPLY), sign_in: 1, key: [against; 16] },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [against; 32],
                    projects: settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
            kinds: Box::new([]),
        }
    }
}
fn proposal() -> PartyInput {
    {
        let change =
            Box::new(settings::Proposed { against: 1, items: items(), reason: b"a charter".as_slice().into() });
        PartyInput::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(REPLY), sign_in: 1, key: [1; 16] },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                ops::Op::Propose {
                    proposed: ops::Proposed::Settings { against: change.against, digest: [2; 32] },
                    reason: change.reason.clone(),
                    as_holder: false,
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Proposed(change)),
            models: Box::new([]),
            kinds: Box::new([]),
        }
    }
}
fn refused(input: PartyInput) -> people::Refusal {
    let (mut root, env) = root(&HOST);
    crate::try_step(&mut root, &env, Event::Party(input)).unwrap();
    let mut out = Queue::uncapped();
    crate::release(&mut root, &env, &mut out);
    crate::release(&mut root, &env, &mut out);
    let Some(Request::Party(PartyRequest::Deliver(Delivery::WebReply { to, reply: people::Reply::Refused(why) }))) =
        out.pop()
    else {
        panic!("charter refused at the settings entrance");
    };
    assert_eq!(to.into_token(), REPLY);
    assert!(out.is_empty());
    why
}
fn judged() -> people::Refusal {
    people::Refusal::Judged { at: 1, setting: Setting::Charter(CHARTER), why: WORDS.into() }
}

#[test]
fn a_partys_change_counts_every_part() {
    fn item(charter: crate::Charter) -> Box<[Item]> {
        Box::new([Item { setting: Setting::Charter(CHARTER), edit: Edit::Set(Value::Charter(Box::new(charter))) }])
    }
    // Instructions alone leave 4,000 bytes; the part and its blank line leave 998.
    let host = crate::room::HostPart { bound: Some(5_001), ..HOST };
    let mut charter = short_charter();
    charter.policy.resume = false;
    let mut limits = resume_fixture::limits();
    limits.journal.run_bytes = 8_192;
    let (mut root, env) = owner_root_with_host(&host, &limits);
    charter.parts = parts(3_000);
    assert_eq!(
        settled(&mut root, &env, with_items(change(), item(charter.clone()))),
        people::Reply::Refused(people::Refusal::Judged {
            at: 0,
            setting: Setting::Charter(CHARTER),
            why: b"charter 1 on a first wake leaves its brief 998 bytes of its host part's 5,001; it needs at least 2,048"
                .as_slice()
                .into(),
        })
    );
    charter.parts = Box::new([]);
    assert_eq!(
        settled(&mut root, &env, with_items(change(), item(charter))),
        people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 })
    );
}

#[test]
fn a_partys_change_judges_overlays_over_the_default() {
    party_overlays(false);
}

#[test]
fn a_partys_proposal_judges_overlays_over_the_default() {
    party_overlays(true);
}

fn party_overlays(propose: bool) {
    let default_bytes = u32::try_from(resume_fixture::charter().policy.instructions.len()).unwrap();
    let added = SHORT_INSTRUCTIONS.checked_sub(default_bytes).unwrap().checked_sub(2).unwrap();
    let fitting = added.checked_sub(1).unwrap();
    for (overlay, short) in [
        (overlay(added, None), true),
        (overlay(0, Some(added)), true),
        (overlay(fitting, None), false),
        (overlay(0, Some(fitting)), false),
        (overlay(0, None), false),
    ] {
        let (mut root, env) = owner_root_with_host(&HOST, &resume_fixture::limits());
        let input = with_items(if propose { proposal() } else { change() }, overlay_items(overlay));
        let reply = settled(&mut root, &env, input);
        if short {
            assert_eq!(
                reply,
                people::Reply::Refused(people::Refusal::Judged {
                    at: 0,
                    setting: Setting::Charter(CHARTER),
                    why: WORDS.into(),
                })
            );
        } else if propose {
            let people::Reply::Outcome(people::Outcome::Proposed { .. }) = reply else { panic!("{reply:?}") };
        } else {
            assert_eq!(reply, people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 }));
        }
    }
}

#[test]
fn an_overlay_is_judged_over_the_default_not_the_current_change() {
    let (mut root, env) = owner_root_with_host(&HOST, &resume_fixture::limits());
    let mut whole = short_charter();
    whole.policy.instructions = super::bytes(SHORT_INSTRUCTIONS - 1);
    let whole =
        Box::new([Item { setting: Setting::Charter(CHARTER), edit: Edit::Set(Value::Charter(Box::new(whole))) }]);
    assert_eq!(
        settled(&mut root, &env, with_items(change(), whole)),
        people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 })
    );
    // These words fit the default, but would overflow the current whole charter.
    let overlay = overlay_items(overlay(1, None));
    assert_eq!(
        settled(&mut root, &env, with_items(change_after(2), overlay)),
        people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 3 })
    );
}

fn restored_overlay(
    host: &crate::room::HostPart,
    overlay: settings::Overlay,
) -> (Domain, Env<Limits>, resume_fixture::StartStore) {
    let (root, env) = at_load_core(host);
    let mut old_default = resume_fixture::charter();
    old_default.policy.instructions = Box::new([]);
    let old = settings::overlaid(&old_default, &overlay);
    assert_eq!(host.check(&old), Ok(()), "the overlay fit before the default grew");
    let mut store = resume_fixture::StartStore::new();
    let mut deployment = test_access::core(&root.engine).counters.deployment();
    deployment.commits = 1;
    store.keep(crate::Record::Core(core::Record::Core(core::CoreRecord::Deployment(deployment))));
    for setting in test_access::core(&root.engine).current.offered().into_boxed() {
        let value = if setting == Setting::Charter(CHARTER) {
            Value::Charter(Box::new(old_default.clone()))
        } else {
            test_access::core(&root.engine).current.default_value(setting).unwrap().clone()
        };
        store.keep(crate::Record::Core(core::Record::Core(core::CoreRecord::Settings(settings::Record::Default {
            setting,
            default: settings::Default { value, revision: 1 },
        }))));
    }
    store.keep(crate::Record::Core(core::Record::Core(core::CoreRecord::Settings(settings::Record::Changed {
        setting: Setting::Charter(CHARTER),
        changed: settings::Changed { value: Some(Value::Overlay(Box::new(overlay))), revision: 1 },
    }))));
    // A persisted head makes this a restored settings set, not the first start.
    store.keep(crate::Record::Core(core::Record::Core(core::CoreRecord::Settings(settings::Record::Revision {
        history: false,
        revision: settings::Revision {
            head: settings::Head {
                number: 1,
                against: 0,
                at: Wall::EPOCH,
                by: settings::Decider::FirstStart,
                proposal: None,
                moved: false,
            },
            items: Box::new([]),
            applications: Box::new([]),
        },
    }))));
    (root, env, store)
}

fn at_load_core(host: &crate::room::HostPart) -> (Domain, Env<Limits>) {
    let mut config = resume_fixture::config(7);
    config.host_part = *host;
    let env = Env { now: skein_lib::Time::ZERO, wall: Wall::EPOCH, limits: resume_fixture::limits() };
    let mut root = Domain::new(config, &env.limits).unwrap();
    crate::step(&mut root, &env, Event::Restart { pending: false });
    resume_fixture::StartStore::new().advance(
        &mut root,
        &env,
        resume_fixture::Until::Phase(core::start::Phase::LoadCore),
    );
    assert_eq!(root.start_phase(), Some(core::start::Phase::LoadCore));
    (root, env)
}

fn finish_load_core(root: &mut Domain, env: &Env<Limits>, mut store: resume_fixture::StartStore) {
    store.advance(root, env, resume_fixture::Until::Phase(core::start::Phase::LoadInbox));
}

#[test]
fn a_stored_overlay_is_judged_over_the_new_default_after_restore() {
    for fits in [false, true] {
        let default = resume_fixture::charter();
        let added = SHORT_INSTRUCTIONS - u32::try_from(default.policy.instructions.len()).unwrap() - 2;
        let (mut root, env, store) = restored_overlay(&HOST, overlay(0, Some(added - u32::from(fits))));
        finish_load_core(&mut root, &env, store);
        if fits {
            assert_eq!(root.start_stop(), None);
            assert_ne!(root.start_phase(), Some(core::start::Phase::LoadCore));
        } else {
            assert_eq!(
                root.start_stop(),
                Some(crate::StartStop::Room(Refusal::Rendered(Short {
                    wake: crate::room::Wake::First,
                    charter: CHARTER,
                    room: 2_047,
                    bound: HOST.bound.unwrap()
                })))
            );
            assert_eq!(root.start_phase(), Some(core::start::Phase::LoadCore));
            assert!(!root.ready());
        }
    }
}

#[test]
fn a_partys_change_refuses_the_short_charter_item() {
    assert_eq!(refused(change()), judged());
}

#[test]
fn a_partys_proposal_refuses_the_short_charter_item() {
    assert_eq!(refused(proposal()), judged());
}

#[test]
fn a_reset_carries_its_previously_admitted_value() {
    let (mut root, env) = owner_root();
    let _changed = settled(&mut root, &env, change());
    // A root-local measurement would leave zero bytes; it must not rejudge the reset.
    *root.host_part = crate::room::HostPart { bound: Some(0), ..HOST };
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
    assert_eq!(test_access::core(&root.engine).current.charter(CHARTER), Some(&resume_fixture::charter()));
}

const FIXED_WORDS: &[u8] = b"charter 1 on a first wake is 66,012 bytes owned before its brief, past its allowance of 65,536; trim its text, parts or tool families";
fn fixed_host(charter: &crate::Charter) -> crate::room::HostPart {
    let base = crate::room::HostPart { bound: None, allowance: 65_536, ..HOST };
    let bytes = base.on_wake(charter, jig_domain_tasks::Reasons::FIRST).owned;
    crate::room::HostPart { fixed: crate::room::Cost { owned: 66_012_u64.checked_sub(bytes).unwrap(), ..ZERO }, ..base }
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
    read.judge(Home::Here, deployment)
}

#[test]
fn a_root_without_an_agent_checks_fixed_but_not_rendered_room() {
    let host = crate::room::HostPart { bound: None, allowance: 65_536, ..HOST };
    let (mut root, env) = owner_root_with_host(&host, &resume_fixture::limits());
    assert_eq!(
        settled(&mut root, &env, change()),
        people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 })
    );
    let (mut root, env) = owner_root_with_host(&fixed_host(&short_charter()), &resume_fixture::limits());
    assert_eq!(
        settled(&mut root, &env, change()),
        people::Reply::Refused(people::Refusal::Judged {
            at: 1,
            setting: Setting::Charter(CHARTER),
            why: FIXED_WORDS.into(),
        })
    );
}

#[test]
fn fixed_parts_refuse_party_changes_proposals_and_default_overlays() {
    for propose in [false, true] {
        for overlaid in [false, true] {
            let mut input = if propose { proposal() } else { change() };
            let (host, at) = if overlaid {
                // Enough overlay bytes that the configured default still fits at start.
                let overlay = overlay(0, Some(1_000));
                let charter = settings::overlaid(&resume_fixture::charter(), &overlay);
                input = with_items(input, overlay_items(overlay));
                (fixed_host(&charter), 0)
            } else {
                (fixed_host(&short_charter()), 1)
            };
            let (mut root, env) = owner_root_with_host(&host, &resume_fixture::limits());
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

fn deployment_charter(name: &[u8]) -> crate::Charter {
    crate::Charter { name: Some(name.into()), ..resume_fixture::charter() }
}

fn declare_charter_settings(config: &mut crate::Config) {
    config.core.kinds = Box::new([settings::Kind {
        number: 3,
        scope: settings::KindScope::Deployment,
        connector: config.core.connectors[0],
        value_bytes: 8,
        per_scope: 2,
        charters: 1,
    }]);
}

fn start_with_charter_settings(mut config: crate::Config, limits: &Limits) -> (Domain, Env<Limits>) {
    declare_charter_settings(&mut config);
    config.core.owners[0].project = people::DEPLOYMENT;
    let key = config.core.owners[0].identity.clone();
    let mut root = Domain::new(config, limits).unwrap();
    let env = Env { now: skein_lib::Time::ZERO, wall: Wall::EPOCH, limits: *limits };
    crate::step(&mut root, &env, Event::Restart { pending: false });
    resume_fixture::StartStore::new().run(&mut root, &env, false);
    assert!(root.ready(), "{:?}", root.start_stop());
    let reply = settled(
        &mut root,
        &env,
        PartyInput::SignedIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(REPLY),
            identity: people::Identity { key, login: Box::default(), name: Box::default() },
        },
    );
    let people::Reply::SignedIn { sign_in: 1, .. } = reply else { panic!("fixture owner signs in: {reply:?}") };
    (root, env)
}

#[test]
fn a_settings_decision_replaces_the_forges_deployment_charters() {
    let mut limits = resume_fixture::limits();
    limits.tasks.charters = 2;
    let mut config = resume_fixture::config(7);
    config.kinds_stock = Box::default();
    let (mut root, env) = start_with_charter_settings(config, &limits);
    assert!(root.forge.deployment_charters().offered.is_empty(), "the stock charter is unnamed");
    assert_eq!(root.forge.deployment_charters().limit, limits.tasks.charters);
    for (against, name) in [(1_u8, b"implementer".as_slice()), (2, b"renamed".as_slice())] {
        let charter = crate::Charter { number: 33, ..deployment_charter(name) };
        let input = {
            let change = Box::new(settings::Change {
                against: u32::from(against),
                items: Box::new([Item {
                    setting: Setting::Charter(charter.number),
                    edit: Edit::Set(Value::Charter(Box::new(charter))),
                }]),
                running: settings::Running::Stays,
            });
            PartyInput::Act {
                act: Box::new(ops::Act::one(
                    ops::Actor::Party { reply: ReplyTo::new(REPLY), sign_in: 1, key: [against; 16] },
                    jig_domain_contract::requests::ApplicationScope::Deployment,
                    ops::Op::ChangeSettings {
                        against: change.against,
                        digest: [against; 32],
                        projects: settings::application::projects(&change.items),
                    },
                )),
                carrying: Some(jig_domain_core::Carrying::Settings(change)),
                models: Box::new([]),
                kinds: Box::new([]),
            }
        };
        assert_eq!(
            settled(&mut root, &env, input),
            people::Reply::Outcome(people::Outcome::SettingsChanged { revision: u32::from(against) + 1 })
        );
        let held = &root.forge.deployment_charters().offered;
        assert_eq!(held.len(), 1);
        assert_eq!(held[0].name.as_ref(), name);
    }
}

#[test]
fn a_settings_decision_updates_the_forges_floor_review_words() {
    use temper_engine_domain_forge::{FloorReviewer, settings as forge};
    const NAME: &[u8] = b"reviewer";
    const INSTRUCTIONS: &[u8] = b"Check that the change meets its brief.";
    let mut config = resume_fixture::config(7);
    config.core.defaults.charters = Box::new([deployment_charter(NAME)]);
    config.kinds_stock = Box::new([forge::Stock {
        kind: 3,
        scope: 0,
        number: 2, // kind 3's floor review slot
        value: forge::SizedValue { value: forge::Value::Charter(CHARTER), size: 8 },
    }]);
    let (mut root, env) = start_with_charter_settings(config, &resume_fixture::limits());
    let mut charter = deployment_charter(NAME);
    charter.policy.instructions = INSTRUCTIONS.into();
    let part = core::CharterPart {
        on: jig_domain_tasks::Reasons::FIRST,
        instructions: b"Review the design too.".as_slice().into(),
    };
    charter.parts = Box::new([part.clone()]);
    let items =
        Box::new([Item { setting: Setting::Charter(CHARTER), edit: Edit::Set(Value::Charter(Box::new(charter))) }]);
    let reply = settled(&mut root, &env, with_items(change(), items));
    assert_eq!(
        root.forge.deployment_charters().reviewer,
        Some(FloorReviewer { name: Some(NAME.into()), instructions: INSTRUCTIONS.into(), parts: Box::new([part]) }),
        "settings decision: {reply:?}"
    );
}

#[test]
fn the_forge_has_restored_deployment_charters_before_its_first_read() {
    use super::resume::{repository, restored_start_store};
    use resume_fixture::Until;
    use temper_engine_domain_forge as forge;
    let (mut store, mut env) = restored_start_store();
    env.limits.tasks.charters = 2;
    store.keep(changed_row(crate::Charter { number: 33, ..deployment_charter(b"restored") }));
    let repo = forge::Repository { home: true, role: forge::Role::Adopted, ..repository() };
    store.keep(crate::Record::Forge { row: Box::new(forge::Stored::Repository(repo)) });
    let mut config = resume_fixture::config(7);
    declare_charter_settings(&mut config);
    config.kinds_stock = Box::default();
    let mut root = Domain::new(config, &env.limits).unwrap();
    assert!(root.forge.deployment_charters().offered.is_empty());
    crate::step(&mut root, &env, Event::Restart { pending: true });
    assert!(store.advance(&mut root, &env, Until::ForgeRead).is_some(), "the home starts reading");
    let held = root.forge.deployment_charters();
    assert_eq!(held.offered.len(), 1);
    assert_eq!(held.offered[0].name.as_ref(), b"restored");
}

fn composed(
    fields: &crate::Charter,
    words: &settings::Overlay,
    instructions: u32,
    project_parts: u32,
) -> crate::Charter {
    let mut project = fields.clone();
    project.policy.instructions = super::bytes(instructions);
    let part = core::CharterPart { on: jig_domain_tasks::Reasons::FIRST, instructions: b"part".as_slice().into() };
    let mut parts = skein_lib::List::with_capacity(project_parts);
    for _ in 0..project_parts {
        parts.push(part.clone()).unwrap();
    }
    project.parts = parts.into_boxed();
    settings::overlaid(&project, words)
}

#[test]
#[expect(clippy::too_many_lines, reason = "one table checks all room measures with and without an overlay")]
fn deployment_charter_room_is_exact_for_whole_and_overlaid_settings() {
    use crate::room::{BRIEF_ROOM, Cost};
    use jig_domain_core_vocabulary::limits::{parts_owned_bytes, policy_owned_bytes};
    use jig_domain_tasks::Reasons;
    const BYTES: u32 = 256;
    const PARTS: u32 = 3;
    const FLOOR: Cost = Cost { owned: 13, encoded: 19, rendered: 0 };
    const UNBOUNDED: crate::room::HostPart = crate::room::HostPart { bound: None, floor: FLOOR, ..HOST };
    for overlaid in [false, true] {
        let mut config = resume_fixture::config(7);
        let mut stock = deployment_charter(b"implementer");
        stock.parts = parts(100); // The project's parts replace these, even under an overlay.
        config.core.defaults.charters = Box::new([stock.clone()]);
        config.host_part = UNBOUNDED;
        let (mut root, env) = owner_root_with_config(config, &resume_fixture::limits());
        let words = if overlaid {
            let mut overlay = overlay(37, Some(41));
            overlay.parts = Box::new([
                overlay.parts[0].clone(),
                core::CharterPart { on: Reasons::TIMER, instructions: super::bytes(17) },
            ]);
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
        let core = test_access::core(&root.engine);
        let fields = core.charter(CHARTER).unwrap();
        let at = composed(fields, &words, BYTES, 0);
        let past = composed(fields, &words, BYTES + 1, 0);
        let jig_at =
            u32::try_from(policy_owned_bytes(&at.policy).unwrap() + parts_owned_bytes(&at.parts).unwrap()).unwrap();
        let rendered_at = UNBOUNDED
            .non_brief(&at, crate::room::Wake::First.reasons())
            .max(UNBOUNDED.non_brief(&at, crate::room::Wake::Later.reasons()))
            + BRIEF_ROOM;
        let first = UNBOUNDED.on_wake(&at, crate::room::Wake::First.reasons());
        let extra = 123;
        let owned = crate::room::HostPart {
            allowance: first.owned + FLOOR.owned + extra,
            fixed: Cost { owned: extra, ..ZERO },
            ..UNBOUNDED
        };
        let encoded = crate::room::HostPart {
            allowance: first.encoded + FLOOR.encoded + extra,
            fixed: Cost { encoded: extra, ..ZERO },
            ..UNBOUNDED
        };
        let rendered = crate::room::HostPart { bound: Some(rendered_at), ..UNBOUNDED };
        let project_parts = PARTS - u32::try_from(words.parts.len()).unwrap();
        for (constraint, host, run_bytes) in [
            ("jig", UNBOUNDED, jig_at),
            ("rendered", rendered, env.limits.journal.run_bytes),
            ("owned", owned, env.limits.journal.run_bytes),
            ("encoded", encoded, env.limits.journal.run_bytes),
        ] {
            let mut limits = env.limits;
            limits.journal.run_bytes = run_bytes;
            limits.tasks.charter_parts = PARTS;
            let facts = jig_domain_contract::settings::CharterFacts {
                made: fields.clone(),
                offered: Some(Box::new(fields.clone())),
                overlay: if overlaid { Some(Box::new(words.clone())) } else { None },
            };
            let deployment = temper_engine_domain_settings::charter_room::snapshot(&[facts], CHARTER, &limits, &host);
            let offered = &deployment.offered[0];
            assert_eq!(
                (offered.bytes.min(offered.wakes[0].bytes).min(offered.wakes[1].bytes), offered.parts),
                (Some(u64::from(BYTES)), project_parts),
                "{constraint}, overlay {overlaid}"
            );
            let jig = crate::limits::core_limits(&limits);
            let check = |charter: &crate::Charter| {
                settings::check::shape(Setting::Charter(CHARTER), &Value::Charter(Box::new(charter.clone())), &jig)
            };
            assert_eq!(check(&at), Ok(()));
            assert_eq!(host.check(&at), Ok(()));
            assert!(check(&past).is_err() || host.check(&past).is_err(), "{constraint}, overlay {overlaid}");
            let at_parts = composed(fields, &words, 0, project_parts);
            assert_eq!(check(&at_parts), Ok(()));
            assert_eq!(host.check(&at_parts), Ok(()));
            let past_parts = composed(fields, &words, 0, project_parts + 1);
            assert!(check(&past_parts).is_err() && host.check(&past_parts).is_ok());
        }
    }
}

fn changed_row(charter: crate::Charter) -> crate::Record {
    crate::Record::Core(core::Record::Core(core::CoreRecord::Settings(settings::Record::Changed {
        setting: Setting::Charter(charter.number),
        changed: settings::Changed { value: Some(Value::Charter(Box::new(charter))), revision: 1 },
    })))
}

#[test]
fn a_stored_short_charter_refuses_before_the_next_start_phase() {
    let (mut root, env) = at_load_core(&HOST);
    let mut store = resume_fixture::StartStore::new();
    store.keep(changed_row(short_charter()));
    finish_load_core(&mut root, &env, store);
    let mut out = Queue::uncapped();
    crate::release(&mut root, &env, &mut out);
    assert_eq!(
        root.start_stop(),
        Some(crate::StartStop::Room(Refusal::Rendered(Short {
            wake: crate::room::Wake::First,
            charter: CHARTER,
            room: 2_047,
            bound: 3_048
        })))
    );
    assert_eq!(root.start_phase(), Some(core::start::Phase::LoadCore));
    assert!(!root.ready());
    assert_eq!(out.pop(), Some(Request::Stop));
    crate::release(&mut root, &env, &mut out);
    assert!(out.is_empty(), "the retained refusal stops once");
}

#[test]
fn a_stored_unfit_charter_refuses_before_rendered_room() {
    // The rendered check either also fails or is skipped without a local agent.
    for bound in [HOST.bound, None] {
        let charter = short_charter();
        let (mut root, env) = at_load_core(&crate::room::HostPart { bound, ..fixed_host(&charter) });
        let mut store = resume_fixture::StartStore::new();
        store.keep(changed_row(charter));
        finish_load_core(&mut root, &env, store);
        assert_start_unfit(
            &root,
            Unfit {
                charter: CHARTER,
                wake: crate::room::Wake::First,
                measure: Measure::Owned,
                bytes: 66_012,
                allowance: 65_536,
                floor: 0,
            },
        );
    }
}

#[test]
fn a_stored_overlay_short_of_the_brief_floor_refuses_start() {
    const PART: u32 = 80;
    // Default instructions (39), join (2), part (80), model name (8).
    const FIXED: u64 = 129;
    const ALLOWANCE: u64 = 1_024;
    const FLOOR: u64 = ALLOWANCE - FIXED + 1;
    let host =
        crate::room::HostPart { allowance: ALLOWANCE, floor: crate::room::Cost { encoded: FLOOR, ..ZERO }, ..HOST };
    let (mut root, env, store) = restored_overlay(&host, overlay(0, Some(PART)));
    finish_load_core(&mut root, &env, store);
    assert_start_unfit(
        &root,
        Unfit {
            charter: CHARTER,
            wake: crate::room::Wake::First,
            measure: Measure::Encoded,
            bytes: FIXED,
            allowance: ALLOWANCE,
            floor: FLOOR,
        },
    );
}

fn assert_start_unfit(root: &Domain, unfit: Unfit) {
    assert_eq!(root.start_stop(), Some(crate::StartStop::Room(Refusal::Fixed(unfit))));
    assert_eq!(root.start_phase(), Some(core::start::Phase::LoadCore));
    assert!(!root.ready());
}

#[test]
fn a_stored_charter_that_fits_both_checks_opens() {
    // The exact rendered room boundary and the exact fixed-part allowance.
    const INSTRUCTIONS: u32 = SHORT_INSTRUCTIONS - 1;
    const MODEL_NAME: u64 = 8; // The fixture uses `scripted`.
    let (mut store, env) = super::resume::restored_start_store();
    let mut charter = resume_fixture::charter();
    charter.policy.instructions = super::bytes(INSTRUCTIONS);
    let row = changed_row(charter);
    store.rows.insert(row.key(), row);
    let mut config = resume_fixture::config(7);
    config.host_part = crate::room::HostPart { allowance: u64::from(INSTRUCTIONS) + MODEL_NAME, ..HOST };
    let mut root = Domain::new(config, &env.limits).unwrap();
    crate::step(&mut root, &env, Event::Restart { pending: false });
    store.run(&mut root, &env, false);
    assert!(root.ready());
    assert_eq!(root.start_stop(), None);
    assert_eq!(
        test_access::core(&root.engine).current.charter(CHARTER).unwrap().policy.instructions,
        super::bytes(INSTRUCTIONS)
    );
}

fn run_root(host: &crate::room::HostPart) -> (Domain, Env<Limits>, u64) {
    let (source, _, task) = super::live_task(None, jig_domain_tasks::Executor::Agent { charter: CHARTER });
    let mut row = test_access::core(&source.engine).tasks.task(task).unwrap().clone();
    row.authority.tools = core::RunPolicy::EVERY_FAMILY;
    let mut config = resume_fixture::config(7);
    config.host_part = *host;
    config.core.defaults.rules.ceiling.tools.0 |= core::ToolFamilies::JIG.settings;
    config.core.seed_projects[0].policy.policy.ceiling.tools.0 |= core::ToolFamilies::JIG.settings;
    let (mut root, env) = resume_fixture::root_with_records(
        config,
        &resume_fixture::limits(),
        &[
            crate::Record::Core(core::Record::Tasks(jig_domain_tasks::Stored::Ledger(
                *test_access::core(&source.engine).tasks.funding(row.funder).unwrap(),
            ))),
            crate::Record::Core(core::Record::Tasks(jig_domain_tasks::Stored::Live(Box::new(row)))),
        ],
    );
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

pub(super) fn engine_room_reply(
    root: &mut Domain,
    env: &Env<Limits>,
    decision: &mut crate::Decision,
) -> core::SettledCall {
    proposal_room_reply(root, env, decision, true)
}

pub(super) fn proposal_room_reply(
    root: &mut Domain,
    env: &Env<Limits>,
    decision: &mut crate::Decision,
    jig_room_only: bool,
) -> core::SettledCall {
    let Some(crate::Work::JudgedAct { input, kinds }) = root.work.pop() else {
        panic!("the run's whole proposal asks about settings at the entrance");
    };
    if let core::Event::Hosting(core::engine::host::Hosting::Act { .. }) = &*input {
    } else {
        panic!("the run proposal reaches the engine as a host act");
    }
    let outputs = crate::route::judged_act_outputs(root, env, *input, kinds);
    let mut typed = false;
    let mut judged = false;
    for request in &outputs {
        if let core::Request::Now(core::Peer::Hosting(core::engine::host::Assemble::CharterRoom { .. })) = request {
            assert!(!typed);
            typed = true;
        }
        if let core::Request::Now(core::Peer::Application(core::engine::application::Out::RunSettingsRefused {
            ..
        })) = request
        {
            assert!(!judged);
            judged = true;
        }
    }
    assert!(
        typed && !judged || !jig_room_only && judged && !typed,
        "one typed refusal at the applicable room check: {outputs:?}"
    );
    crate::route::route_engine_requests(root, env, decision, outputs);
    let Some(crate::Work::Engine(core::Event::Hosting(core::engine::host::Hosting::Answered {
        to,
        answer: Some(call),
    }))) = root.work.pop()
    else {
        panic!("the room words go back to the run")
    };
    assert_eq!(to.into_token(), REPLY);
    call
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
        let (mut root, env, task) = run_root(&HOST);
        let (_, mut decision) = run_proposal(&mut root, &env, task, overlay_items(overlay), b"an overlay");
        if short {
            let call = engine_room_reply(&mut root, &env, &mut decision);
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

fn run_refusal(host: &crate::room::HostPart, words: &[u8]) {
    let (mut root, env, task) = run_root(host);
    let (key, mut decision) = run_proposal(&mut root, &env, task, items(), b"a charter");
    let call = engine_room_reply(&mut root, &env, &mut decision);
    assert_eq!(call.answer, core::SettledAnswer::Host { error: true, body: words.into() });
    assert!(!test_access::core(&root.engine).call_parts.contains_key(&key));
    assert_eq!(test_access::core(&root.engine).current.newest(), 1);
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
    assert_eq!(test_access::core(&root.engine).call_parts.get(&next), Some(&core::CallPart::Unavailable));
    assert!(test_access::core(&root.engine).current_proof(task, 1));
    assert!(test_access::core(&root.engine).tasks.task(task).is_some());
}

fn owner_root() -> (Domain, Env<Limits>) {
    owner_root_with_limits(&resume_fixture::limits())
}

pub(crate) fn owner_root_with_limits(limits: &Limits) -> (Domain, Env<Limits>) {
    owner_root_with_config(resume_fixture::config(7), limits)
}

fn owner_root_with_host(host: &crate::room::HostPart, limits: &Limits) -> (Domain, Env<Limits>) {
    let mut config = resume_fixture::config(7);
    config.host_part = *host;
    owner_root_with_config(config, limits)
}

fn owner_root_with_config(mut config: crate::Config, limits: &Limits) -> (Domain, Env<Limits>) {
    config.core.owners[0].project = people::DEPLOYMENT;
    let records = [
        people::Stored::Person {
            number: 1,
            identity: people::Identity {
                key: config.core.owners[0].identity.clone(),
                login: Box::new([]),
                name: Box::new([]),
            },
        },
        people::Stored::SignIn { number: 1, person: 1, expires: Wall::from_nanos(100) },
        people::Stored::Roles {
            project: people::DEPLOYMENT,
            holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
        },
    ]
    .map(core::Record::People)
    .map(crate::Record::Core);
    resume_fixture::root_with_records(config, limits, &records)
}

// Release the root's decisions against a durable store; the party is the only outside reader.
#[expect(clippy::wildcard_enum_match_arm, reason = "this fixture only commits settings and receives party replies")]
pub(crate) fn settled(root: &mut Domain, env: &Env<Limits>, input: PartyInput) -> people::Reply {
    // Each change needs fewer than 64 journal and child continuation handoffs.
    const HANDOFFS: u32 = 64;
    crate::try_step(root, env, Event::Party(input)).unwrap();
    let mut out = Queue::uncapped();
    for _ in 0..HANDOFFS {
        crate::release(root, env, &mut out);
        if let Some(request) = out.pop() {
            match request {
                Request::Store(crate::StoreRequest::Commit { number, .. }) => {
                    crate::try_step(root, env, Event::Store(crate::StoreInput::Committed { number, fill: 0 })).unwrap();
                }
                Request::Store(crate::StoreRequest::Catalogue { .. })
                | Request::Party(PartyRequest::Catalogue { .. }) => {}
                Request::Party(PartyRequest::Deliver(Delivery::WebReply { reply, .. })) => return reply,
                other => panic!("unexpected settings output: {other:?}"),
            }
        }
    }
    panic!("settings reply did not settle");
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
        test_access::core(&root.engine).current.charter(CHARTER).unwrap().policy.instructions.len(),
        usize::try_from(SHORT_INSTRUCTIONS).unwrap()
    );
}

#[test]
fn applying_a_charter_reserves_its_brief_floor_with_or_without_an_agent() {
    let mut charter = short_charter();
    charter.parts = parts(3_000);
    let mut limits = resume_fixture::limits();
    limits.journal.run_bytes = 8_192;
    let base = crate::room::HostPart { allowance: 65_536, bound: None, ..HOST };
    let bytes = base.on_wake(&charter, jig_domain_tasks::Reasons::FIRST).owned;
    for bound in [Some(100_000), None] {
        for propose in [false, true] {
            for (fixed, fits) in [(54_320, false), (51_656, true)] {
                let host = crate::room::HostPart {
                    bound,
                    fixed: crate::room::Cost { owned: fixed - bytes, ..ZERO },
                    floor: crate::room::Cost { owned: 13_880, encoded: 13_500, ..ZERO },
                    ..base
                };
                let (mut root, env) = owner_root_with_host(&host, &limits);
                let input = if propose { proposal() } else { change() };
                let input = with_items(
                    input,
                    Box::new([
                        Item { setting: Setting::Rules, edit: Edit::Reset },
                        Item {
                            setting: Setting::Charter(CHARTER),
                            edit: Edit::Set(Value::Charter(Box::new(charter.clone()))),
                        },
                    ]),
                );
                let reply = settled(&mut root, &env, input);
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

mod release;
