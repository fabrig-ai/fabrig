//! Gallery worlds and the comparison of drawn and taken stops.
use super::{StoryLimits, World, engine, fake, forge_top, raw, stock, translate, work};
use engine::ways::{Opens, Path, Step, Stop};
use jig_domain_core::test_access;
use temper_engine_domain_forge_change::{State, Status, Way};
use temper_engine_domain_forge_landing::Proof;
use temper_protocol_ways::{AgentCharter, Executor, GalleryFile, GalleryKind, gallery, stock_ways};

mod hand_it_over;
mod milestones;
mod reviews;
mod rules;
mod triage;
mod turns;

const PROJECT: u32 = 1;
const REPO: &[u8] = b"org/repo";
const WAYS: &[u8] = b".temper/ways.toml";
const SETTINGS: &[u8] = b"settings.json";

pub(crate) fn gallery_world(entry: &[u8]) -> World {
    gallery_world_with_owners(entry, if entry == b"sensitive-paths" { 2 } else { 1 })
}

/// Set the owner roster before adopting the home or applying its settings.
pub(crate) fn gallery_world_with_owners(name: &[u8], owners: u32) -> World {
    gallery_world_with(&[name], owners, &super::goal_branch::stock_defaults(), StoryLimits::default())
}

fn gallery_world_with(
    names: &[&[u8]],
    owners: u32,
    defaults: &jig_domain_core::settings::Defaults,
    timing: StoryLimits,
) -> World {
    let entries: Vec<_> = names
        .iter()
        .map(|name| {
            let entry = gallery().iter().find(|entry| entry.name == *name).expect("gallery entry");
            assert!(entry.needs.is_none(), "held gallery entry: {}", String::from_utf8_lossy(name));
            entry
        })
        .collect();
    let goal_files = timing.goal_files;
    let mut limits = temper_engine_domain_world::forge_routes::box_limits();
    let world = if timing.turn {
        let batch = u32::from(timing.batch.expect("gallery turn batch"));
        limits.forge.landing_members = limits.forge.landing_members.max(batch);
        limits.forge.resources_per_task = limits.forge.resources_per_task.max(batch + 1);
        // The restart oracle reads every row, including the closers and the prepared prefixes.
        limits.loads.rows = 32;
        World::configured_stock_turn_with
    } else {
        World::configured_stock_limits_with
    }(
        defaults,
        &stock::box_model(),
        &limits,
        StoryLimits {
            forge_files: Some(16),
            forge_users: Some(if owners == 2 { 4 } else { 3 }),
            goal_files: &[],
            ..timing
        },
    );
    // This entry supplies the floor. A separate deployment CI rule would
    // still require CI on docs-only changes, whatever its settings say.
    let world = if names.contains(&b"docs-fast-lane".as_slice()) {
        world.with_landing_deployment(Box::default())
    } else {
        world
    };
    let mut world = world.with_settings_owner_configured(&forge_top::user_key(1, 7), |config| {
        let base = &config.core.settings.models[0];
        let alias = |name: &[u8]| engine::Model { name: name.into(), ..base.clone() };
        // Scripted workers use one fake endpoint, with these names available by settings charter.
        let opus = alias(b"claude-opus-5-5");
        let sonnet = alias(b"claude-sonnet-5-5");
        let mut sol = alias(b"gpt-6.2-sol");
        sol.speeds = Box::new([jig_domain_core::Speed {
            name: b"ultrafast".as_slice().into(),
            also: Box::new([]),
            input_price: base.input_price + 1,
            cached_price: base.cached_price,
            cache_write_price: base.cache_write_price,
            output_price: base.output_price,
        }]);
        config.core.settings.models = Box::new([base.clone(), opus.clone(), sol.clone(), sonnet.clone()]);
        for charter in &mut config.core.defaults.charters {
            match charter.name.as_deref() {
                Some(b"goal") => charter.policy.alternatives = Box::new([opus.clone(), sonnet.clone()]),
                Some(b"reviewer") => charter.policy.alternatives = Box::new([opus.clone()]),
                Some(b"implementer") => charter.policy.alternatives = Box::new([sol.clone()]),
                _ => {}
            }
        }
    });
    match owners {
        1 => {}
        2 => {
            world = world.with_workload_parties();
            fake::grant(&mut world.fake, REPO, 8, raw::Permission::Admin);
        }
        _ => panic!("gallery worlds take one or two owners"),
    }
    // Offer the copied ways as `way copy` does (temper/docs/design/client/ctl/ways.md, 3).
    let gallery_files: Vec<_> = entries.iter().flat_map(|entry| entry.files).collect();
    let older_goal = !goal_files.is_empty();
    let offer = (entries.iter().all(|entry| entry.kind == GalleryKind::Way)
        && !names.iter().all(|name| stock_ways().iter().any(|way| way.name == *name))
        && !gallery_files.iter().any(|file| file.path == WAYS))
    .then(|| {
        let mut names: Vec<_> = names.iter().map(|name| std::str::from_utf8(name).expect("way name")).collect();
        if older_goal {
            names.push("goal");
        }
        format!("offer = {names:?}\n").into_bytes()
    });
    let charters = stock_charters(&gallery_files, &defaults.charters);
    let files: Vec<_> = gallery_files
        .iter()
        .filter(|file| file.path.starts_with(b".temper/"))
        .map(|file| (file.path, file.text))
        .chain(charters.iter().map(|(path, text)| (path.as_slice(), text.as_ref())))
        .chain(offer.as_deref().map(|bytes| (WAYS, bytes)))
        .chain(goal_files.iter().copied().filter(|(path, _)| *path != WAYS))
        .collect();
    if let Some(bytes) = files.iter().map(|(_, text)| text.len()).max() {
        world.fake_env.limits.limits.content_bytes = u32::try_from(bytes).expect("gallery file size");
    }
    world = work::method_world(world, &files);
    let good = world.root.project_temper_revision(PROJECT).expect("good home read");
    assert!(good.refused.is_none(), "{:?}", good.refused);
    if let Some(file) = gallery_files.iter().find(|file| file.path == SETTINGS) {
        apply_settings(&mut world, file.text);
    }
    world
}

fn stock_charters(files: &[&GalleryFile], charters: &[jig_domain_core::Charter]) -> Vec<(Vec<u8>, Box<[u8]>)> {
    let mut names = std::collections::BTreeSet::new();
    for file in files {
        let recipes = if file.path == WAYS {
            temper_protocol_ways::read_ways_toml(file.text).expect("gallery defaults").tasks
        } else if let Some(name) = file.path.strip_prefix(b".temper/ways/").and_then(|path| path.strip_suffix(b".toml"))
        {
            temper_protocol_ways::read_way(name, file.text).expect("gallery way").tasks
        } else {
            continue;
        };
        for recipe in recipes {
            if let Executor::Agent { charter: AgentCharter::Named(name), .. } = recipe.executor {
                names.insert(name);
            }
        }
    }
    charters
        .iter()
        .filter_map(|charter| {
            let name = charter.name.as_deref()?;
            if !names.contains(name) {
                return None;
            }
            let path = [b".temper/charters/", name, b".md"].concat();
            let text = super::ways::charter(name, &charter.policy.instructions);
            Some((path, text))
        })
        .collect()
}

fn apply_settings(world: &mut World, text: &[u8]) {
    use super::{ReplyTo, Token, people};
    use jig_client::contract as c;
    use jig_domain_core::settings;
    let limits = temper_client_tools::limits::tools();
    let items = temper_client_tools::jig::settings_file::decode(text, &limits).expect("gallery settings file");
    let against = world.root.settings_revision();
    let ask = c::Ask::ChangeSettings(c::ChangeSettings { against, items, running: c::Running::Stays });
    let jig_client_protocol_wire::Ask::ChangeSettings(change) =
        jig_client_protocol_link::translate::asks::ask(&ask, &limits.settings).expect("ctl settings wire")
    else {
        panic!("settings change")
    };
    let items =
        jig_protocol_engine_clients::translate::settings::items(change.items.as_ref().into(), &[], &limits.settings)
            .expect("gallery settings reach the core");
    let event = {
        let change = Box::new(settings::Change { against, items, running: settings::Running::Stays });
        jig_domain_core::engine::party::In::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(192)),
                    sign_in: world.signed_in.expect("owner session"),
                    key: [192; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [192; 32],
                    projects: jig_domain_core::settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
        }
    };
    let before = world.web_replies.len();
    world.send(engine::Event::Party(
        temper_engine_service_vocabulary::clients::translation::to_root(event).expect("settings route"),
    ));
    for _ in 0..256 {
        world.tick();
        if world.web_replies[before..]
            .iter()
            .any(|reply| matches!(reply, people::Reply::Outcome(people::Outcome::SettingsChanged { .. })))
        {
            assert!(world.root.settings_revision() > against);
            return;
        }
    }
    panic!("gallery settings did not apply: {:?}", &world.web_replies[before..]);
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Taken {
    Step(Step),
    FloorGate(u64),
    WayGate(Box<[u8]>),
    Approval(Box<[u8]>),
}

impl Taken {
    fn drawn(stop: &Stop) -> Self {
        if stop.step == Step::Approve {
            return Self::Approval(stop.card.name.clone());
        }
        match (&stop.step, &stop.opens) {
            (Step::Check | Step::Review, Opens::Gate { number, .. }) => Self::FloorGate(u64::from(*number)),
            (Step::Review, Opens::Recipe(name)) => Self::WayGate(name.clone()),
            _ => Self::Step(stop.step.clone()),
        }
    }

    fn name(&self) -> String {
        match self {
            Self::FloorGate(number) => format!("floor gate {number}"),
            Self::WayGate(name) => format!("way gate {}", String::from_utf8_lossy(name)),
            Self::Approval(role) => format!("approval by {}", String::from_utf8_lossy(role)),
            Self::Step(step) => format!("{step:?}"),
        }
    }
}

fn compare(path: &Path, taken: &[Taken]) -> Result<(), String> {
    let mut remaining = taken;
    let mut unchecked_repair = false;
    for stop in &path.stops {
        let drawn = Taken::drawn(stop);
        // The second CI stop is the return through CI after a repair. It
        // has no `needed` mark of its own.
        if unchecked_repair && drawn == Taken::Step(Step::Check) {
            unchecked_repair = false;
            continue;
        }
        unchecked_repair = false;
        if remaining.first() == Some(&drawn) {
            remaining = &remaining[1..];
        } else if stop.needed || stop.over.as_ref() == b"by path" || stop.over.starts_with(b"if ") {
            unchecked_repair = stop.step == Step::Repair;
        } else {
            let words = String::from_utf8_lossy(&stop.words);
            return Err(match remaining.first() {
                Some(next) => format!("missing {words} ({}) before taken {}", drawn.name(), next.name()),
                None => format!("missing {words} ({})", drawn.name()),
            });
        }
    }
    match remaining.first() {
        Some(extra) => Err(format!("unexpected {}", extra.name())),
        None => Ok(()),
    }
}

pub(crate) fn assert_taken(world: &World, root: u64, party: u64, changes: &[u64]) {
    let path = world.work_path(root, party, None).expect("a gallery work path");
    assert_path_taken(world, root, &path, changes);
}

fn assert_path_taken(world: &World, root: u64, path: &Path, changes: &[u64]) {
    let repository = world.root.project_home(PROJECT).expect("gallery home");
    let mut taken = Vec::new();
    for (segment, &change) in changes.iter().enumerate() {
        let row = super::light_rules::change_row(world, change);
        if segment == 0 {
            if row.base == repository.landing {
                taken.push(Taken::Step(Step::Ask));
                if row.change.last_head.is_some() {
                    taken.push(Taken::Step(Step::Produce));
                }
            } else {
                // Work on a goal's branch was planned before a child could land in it.
                taken.extend([Taken::Step(Step::Draft), Taken::Step(Step::Plan)]);
                if row.change.last_head.is_some() {
                    taken.push(Taken::Step(Step::ProduceMany));
                }
            }
        }
        let turn = row.base == repository.landing && world.root.landing_way(PROJECT) == Way::Turn;
        // Under turn the drawn check is the candidate's proof, not the pushed head's CI facts.
        let ci = !turn && row.ci.is_some_and(|ci| ci.status == Status::Passed);
        if ci {
            taken.push(Taken::Step(Step::Check));
        }
        for gate in &row.change.gates {
            if let Some(recipe) = row.way_policy.as_ref().and_then(|way| way.gate(gate.number)) {
                taken.push(Taken::WayGate(recipe.name.clone()));
            } else {
                taken.push(Taken::FloorGate(gate.number));
            }
        }
        if !row.repair_tasks.is_empty() {
            taken.push(Taken::Step(Step::Repair));
            if ci {
                taken.push(Taken::Step(Step::Check));
            }
        }
        // The merge retained sign-offs counted by the applied rules, not
        // every approval present on the pull request.
        let people = &test_access::core(world.root.test_engine()).people;
        let mut approvals = Vec::new();
        for signed in &row.signed {
            let number = people.role(signed.person, PROJECT).expect("a retained sign-off's project role").number();
            let role: Box<[u8]> = match number {
                0 => b"owner".as_slice().into(),
                1 => b"maintainer".as_slice().into(),
                2 => b"member".as_slice().into(),
                3 => b"observer".as_slice().into(),
                _ => format!("role {number}").into_bytes().into(),
            };
            let approval = Taken::Approval(role);
            if !approvals.contains(&approval) {
                approvals.push(approval);
            }
        }
        taken.extend(approvals);
        if turn {
            taken.extend(turn_stops(world, &row));
            continue;
        }
        if !row.resolution_tasks.is_empty() {
            taken.extend([Taken::Step(Step::Conflict), Taken::Step(Step::Resolve)]);
        }
        if matches!(
            row.change.state,
            State::Landed { .. } | State::Red { .. } | State::Cleared { .. } | State::Uncleared { .. }
        ) || matches!(row.ending, Some(forge_top::Ending::Landed))
        {
            if row.catch_up.is_some() {
                // A catch-up lands within the segment, before the bar for that branch.
                let preceding = changes[..segment].last().expect("a catch-up follows the branch's landing stop");
                assert_eq!(row.base, super::light_rules::change_row(world, *preceding).base);
                assert_eq!(taken.pop(), Some(Taken::Step(Step::Branch)));
                taken.extend([Taken::Step(Step::CatchUp), Taken::Step(Step::Branch)]);
            } else {
                taken.extend([Taken::Step(Step::Merge), Taken::Step(Step::Branch)]);
            }
        }
    }
    if let Err(why) = compare(path, &taken) {
        let drawn: Vec<_> = path.stops.iter().map(|stop| String::from_utf8_lossy(&stop.words)).collect();
        let taken: Vec<_> = taken.iter().map(Taken::name).collect();
        panic!("work T{root}, changes {changes:?}: {why}\ndrawn: {drawn:?}\ntaken: {taken:?}");
    }
}

fn turn_stops(world: &World, change: &forge_top::ChangeRow) -> impl Iterator<Item = Taken> {
    let turns = super::landing::landing_rows(world);
    let (turn, member) = turns
        .iter()
        .find_map(|row| {
            let members = &row.landing.members;
            members
                .iter()
                .find(|member| member.change == change.task && member.landed.is_some())
                .map(|member| (members, member))
        })
        .expect("the landed turn member");
    // Proving the whole stack runs its test gates on the top candidate.
    let proved = turn.iter().flat_map(|prefix| &prefix.gates).any(|gate| matches!(gate.proof, Proof::Passed { .. }));
    [
        member.candidate.map(|_| Step::Prepare),
        (!change.resolution_tasks.is_empty()).then_some(Step::Resolve),
        proved.then_some(Step::Prove),
        Some(Step::Turn),
        Some(Step::Branch),
    ]
    .into_iter()
    .flatten()
    .map(Taken::Step)
}

fn stop(step: Step, words: &[u8], opens: Opens, needed: bool, over: &[u8]) -> Stop {
    use engine::ways::{Actor, Card};
    Stop {
        actor: Actor::Code,
        step,
        words: words.into(),
        opens,
        needed,
        over: over.into(),
        card: Card { line: None, who: Box::default(), name: Box::default(), facts: Box::default() },
    }
}

fn path(stops: Vec<Stop>) -> Path {
    Path { gathered: None, repository: None, branch: b"main".as_slice().into(), stops: stops.into() }
}

#[test]
fn taken_stops_must_match_in_order() {
    let path = path(vec![
        stop(Step::Check, b"check", Opens::Nothing, false, b""),
        stop(Step::Merge, b"merge", Opens::Queue, false, b""),
    ]);
    let check = Taken::Step(Step::Check);
    let merge = Taken::Step(Step::Merge);
    assert_eq!(compare(&path, &[check.clone(), merge.clone()]), Ok(()));
    assert!(compare(&path, &[merge.clone(), check]).unwrap_err().contains("missing check"));
    assert!(compare(&path, &[merge]).unwrap_err().contains("missing check"));
}

#[test]
fn an_undrawn_gate_is_named() {
    let path = path(vec![stop(Step::Review, b"review", Opens::Gate { number: 1, charter: 4 }, false, b"")]);
    assert!(
        compare(&path, &[Taken::FloorGate(1), Taken::FloorGate(2)]).unwrap_err().contains("unexpected floor gate 2")
    );
}

#[test]
fn a_needed_repair_and_its_second_check_are_taken_together() {
    let path = path(vec![
        stop(Step::Check, b"check", Opens::Nothing, false, b""),
        stop(Step::Repair, b"repair", Opens::Recipe(b"change".as_slice().into()), true, b"checks"),
        stop(Step::Check, b"check", Opens::Nothing, false, b""),
        stop(Step::Merge, b"merge", Opens::Queue, false, b""),
    ]);
    let check = Taken::Step(Step::Check);
    let repair = Taken::Step(Step::Repair);
    let merge = Taken::Step(Step::Merge);
    assert_eq!(compare(&path, &[check.clone(), merge.clone()]), Ok(()));
    assert_eq!(compare(&path, &[check.clone(), repair.clone(), check.clone(), merge.clone()]), Ok(()));
    assert!(compare(&path, &[check, repair, merge]).unwrap_err().contains("missing check"));
}

#[test]
fn a_stop_drawn_only_by_path_can_be_skipped() {
    let path = path(vec![
        stop(Step::Review, b"review", Opens::Recipe(b"safety".as_slice().into()), false, b"by path"),
        stop(Step::Check, b"check", Opens::Nothing, false, b"if docs"),
        stop(Step::Merge, b"merge", Opens::Queue, false, b""),
    ]);
    let merge = Taken::Step(Step::Merge);
    assert_eq!(compare(&path, std::slice::from_ref(&merge)), Ok(()));
    assert_eq!(compare(&path, &[Taken::WayGate(b"safety".as_slice().into()), Taken::Step(Step::Check), merge]), Ok(()));
}

#[test]
fn every_built_gallery_entry_reads_good() {
    for entry in gallery().iter().filter(|entry| entry.needs.is_none() && entry.kind != GalleryKind::Grant) {
        let mut world = gallery_world(entry.name);
        let head = world.fake.branch(REPO, b"main").expect("home tip");
        let good = world.root.project_temper_revision(PROJECT).expect("home read");
        assert_eq!(good.commit, Some(translate::commit(head)), "{:?}", entry.name);
        assert!(good.refused.is_none());
        for file in entry.files.iter().filter(|file| file.path.starts_with(b".temper/")) {
            assert!(
                good.files.iter().any(|read| read.path.as_ref() == file.path && read.bytes.as_ref() == file.text),
                "{file:?}"
            );
        }
        let copied = match entry.name {
            b"second-opinion" => Some(b"offer = [\"second-opinion\"]\n".as_slice()),
            b"hotfix" => Some(b"offer = [\"hotfix\"]\n".as_slice()),
            b"night-batch" => Some(b"offer = [\"night-batch\"]\n".as_slice()),
            b"careful-newcomer" => Some(b"offer = [\"careful-newcomer\"]\n".as_slice()),
            b"owner-approved-milestone" => Some(b"offer = [\"owner-approved-milestone\"]\n".as_slice()),
            b"one-landing-milestone" => Some(b"offer = [\"one-landing-milestone\"]\n".as_slice()),
            _ => None,
        };
        if let Some(bytes) = copied {
            let offer = good.files.iter().find(|file| file.path.as_ref() == WAYS);
            assert_eq!(offer.map(|file| file.bytes.as_ref()), Some(bytes), "{:?}", entry.name);
        }
        let revision = good.number;
        let ways = work::ways(&mut world);
        let names: Vec<_> = ways.offered.iter().map(|way| way.name.as_ref()).collect();
        assert!(ways.refused.is_none(), "{ways:?}");
        let own_defaults = entry.files.iter().any(|file| file.path == WAYS);
        if copied.is_some() {
            assert_eq!(names, [entry.name]);
        } else if own_defaults {
            assert_eq!(names, [b"change".as_slice(), b"milestone"]);
        } else {
            assert_eq!(names, [b"land".as_slice(), b"change", b"goal", b"milestone"]);
        }
        if copied.is_some() || own_defaults {
            assert!(matches!(ways.state, engine::WorkWaysState::Own { revision: read, .. } if read == revision));
        } else {
            assert_eq!(ways.state, engine::WorkWaysState::Stock);
        }
        match entry.name {
            b"docs-fast-lane" => {
                assert!(matches!(project_setting(&world, forge_top::settings::Kind::ProjectRules, 1),
                    forge_top::settings::Value::Rule(rule) if !rule.ci && rule.up_to_date && rule.gates.len() == 1));
            }
            b"sensitive-paths" => {
                assert!(matches!(project_setting(&world, forge_top::settings::Kind::ProjectRules, 2),
                    forge_top::settings::Value::Rule(rule) if rule.sets.as_ref() == [2]
                    && matches!(rule.approvals.as_ref(), [approval] if approval.role == 0 && approval.people == 2)));
                assert!(matches!(project_setting(&world, forge_top::settings::Kind::ProjectClasses, 1),
                    forge_top::settings::Value::Classes(classes) if classes.sets.iter().any(|set| set.name.as_ref() == b"auth")));
            }
            _ => {}
        }
        world.close();
    }
}

fn project_setting(world: &World, kind: forge_top::settings::Kind, number: u32) -> &forge_top::settings::Value {
    use forge_top::settings::{Edit, SettingKey, SettingSlot};
    let key = SettingKey { kind: kind.number(), scope: PROJECT, number, slot: SettingSlot::Change };
    let Some(engine::Record::Forge { row }) = world.store.rows.get(&engine::Key::Forge(forge_top::Key::Setting(key)))
    else {
        panic!("missing gallery setting {key:?}")
    };
    let forge_top::Stored::Setting(forge_top::settings::SettingRow { edit: Edit::Set(value), .. }) = row.as_ref()
    else {
        panic!("gallery setting {key:?} not set: {row:?}")
    };
    &value.value
}
