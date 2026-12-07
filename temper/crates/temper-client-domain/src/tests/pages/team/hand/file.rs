//! Carry a file-held area's words through Team's send and the engine's kind 14 judgement.
use super::*;
use skein_lib::Env;
use temper_engine_domain_forge::{self as forge, settings as s};
use temper_engine_smith::kinds;

const FILE: &[u8] = b"[[areas]]\nname = 'tests'\nwords = 'File tests'\n[[areas]]\nname = 'core'\nwords = 'File core'\n";
const COMMIT: [u8; 32] = [0xab; 32];

type FileRow<'a> = (&'a [u8], &'a [u8], Option<w::AreaOwner>, Option<w::Holder>);

fn in_force(f: &mut Reads, rows: &[FileRow<'_>]) {
    let mut areas = List::with_capacity(u32::try_from(rows.len()).unwrap());
    for (name, words, owner, holder) in rows {
        areas
            .push(team::Area {
                name: (*name).into(),
                words: (*words).into(),
                owner: owner.clone(),
                holder: holder.clone(),
            })
            .unwrap();
    }
    areas::send(
        f,
        team::Areas {
            rows: areas,
            triager: Some(task(52)),
            holder: holder(),
            source: Some(Box::new(w::FileRevision {
                number: u64::from(REVISION),
                commit: forge::commit_text(&COMMIT),
            })),
        },
    );
}

fn sent_items(ask: &c::Ask) -> &List<c::SettingItem> {
    let c::Ask::ChangeSettings(c::ChangeSettings { items, against, .. }) = ask else { panic!("owner saves") };
    assert_eq!(*against, REVISION);
    items
}

fn decode(bytes: &[u8]) -> s::SizedValue {
    // The kind 14 decoder's record bounds are independent of the other kinds' limits.
    kinds::decode(14, bytes, &kinds::Bounds { segments: 0, segment_bytes: 0, gates: 0, approvals: 0 })
        .expect("Team sends a complete kind 14 record")
}

fn judged_by_the_engine(stored: &w::ProjectAreas, items: &List<c::SettingItem>) {
    use temper_limits_fixtures::{small, start_forge};
    let mut home = start_forge::repository();
    home.home = true;
    home.project = PROJECT;
    home.role = forge::Role::Owned;
    home.kinds.push = true;
    home.kinds.read = true;
    let env = Env { now: skein_lib::Time::ZERO, wall: Wall::EPOCH, limits: small().forge };
    let mut forge = forge::Domain::new(
        &env.limits,
        7,
        forge::Config { namespace: b"team".as_slice().into(), writers: Box::default(), push: None },
        &[],
        &start_forge::configured_forges(),
        false,
    )
    .unwrap();
    let revision = forge::DotTemperRevision {
        project: PROJECT,
        home: home.provider,
        number: u64::from(REVISION),
        commit: Some(COMMIT),
        method: true,
        delivery_hook: false,
        files: Box::new([forge::DotTemperFile { path: b".temper/areas.toml".as_slice().into(), bytes: FILE.into() }]),
        roles: Box::default(),
        observed: u64::from(REVISION),
        refused: None,
    };
    forge.restore_begin(env.wall);
    let mut out = Queue::uncapped();
    for record in [
        forge::Stored::Repository(home),
        forge::Stored::DotTemperRevision(revision),
        forge::Stored::Setting(s::SettingRow {
            key: s::SettingKey { kind: 14, scope: PROJECT, number: 1, slot: s::SettingSlot::Change },
            edit: s::Edit::Set(decode(&stored.encode(&w::CEILINGS).unwrap())),
        }),
    ] {
        forge::step(&mut forge, &env, forge::Event::Restore { record }, &mut out);
    }
    forge::step(
        &mut forge,
        &env,
        forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic },
        &mut out,
    );
    assert!(forge.project_areas(PROJECT).source.is_some(), "the judgement sees the home file");
    assert_eq!(forge.project_area_owners(PROJECT).len(), usize::try_from(stored.areas.len()).unwrap());
    let c::SettingEdit::Set(c::SettingSet { value: c::SettingValue::Application(bytes) }) = &items.get(0).unwrap().edit
    else {
        panic!("set the whole record")
    };
    let asked = s::Asked { kind: 14, scope: PROJECT, number: 1, edit: s::Edit::Set(decode(bytes)) };
    let bounds = s::Bounds {
        role_budget: env.limits.role_budget,
        landing_members: env.limits.landing_members,
        rerun_processes: 1,
        repositories: env.limits.repositories,
        landing_gates: env.limits.gates,
        tiers: env.limits.tiers.tiers,
        ignored_paths: env.limits.ignored_paths,
        landing_rules: env.limits.landing_rules,
        gates: env.limits.change_policy.gates,
        roles: env.limits.roles,
        segments: 0,
        segment_bytes: 0,
        follows: env.limits.follows,
        dependencies: env.limits.dependencies,
        follow_paths: env.limits.follow_paths,
        name_bytes: env.limits.name_bytes,
    };
    let judged = forge.judge_settings(&bounds, core::slice::from_ref(&asked));
    let Some(s::Judged::Accept { .. }) = judged.first() else { panic!("{judged:?}") };
    // The core's handoff needs no roster or task facts for a numbered charter owner.
    let core =
        jig_domain_contract::settings::Facts::rules_only(REVISION, jig_test_profile::config(7).core.defaults.rules);
    // The engine checks the file's words and the owner after judging kind 14's shape.
    assert_eq!(
        temper_engine_domain_translate::project_settings::owner_refusal_words(&core, &forge, &bounds, &asked, true),
        None
    );
}

#[test]
fn handing_file_areas_adds_a_missing_entry_and_replaces_older_words() {
    for name in [b"tests".as_slice(), b"core"] {
        let mut f = fixture(true, &[]);
        let stored = record(&[(b"tests", owner_role()), (b"old", task(76))]);
        in_force(&mut f, &[(b"tests", b"File tests", Some(owner_role()), None), (b"core", b"File core", None, None)]);
        act(&mut f, Act::Open);
        assert!(!f.root.pages.hand_area().unwrap().can_add_area());
        act(&mut f, Act::Area(Some(name.into())));
        act(&mut f, Act::Area(None));
        assert_eq!(f.root.pages.hand_area().unwrap().area.as_deref(), Some(name), "no new area act");
        act(&mut f, Act::Stock(hand::Stock::Prover));
        act(&mut f, Act::Budget(b"40".as_slice().into()));
        let read = reading(&act(&mut f, Act::Send), REVISION);
        let sent = saves(&deliver_record(&mut f, read, REVISION, Some(stored.clone())));
        assert_eq!(sent.len(), 1, "one whole setting is sent");
        let items = sent_items(&sent[0].1);
        let mut expected = stored.clone();
        if name == b"tests" {
            let entry = expected.areas.get_mut(0).unwrap();
            entry.words = b"File tests".as_slice().into();
            entry.owner = charter(15);
        } else {
            let mut rows = List::with_capacity(3);
            for entry in expected.areas.into_boxed() {
                rows.push(entry).unwrap();
            }
            rows.push(w::Area { name: name.into(), words: b"File core".as_slice().into(), owner: charter(15) })
                .unwrap();
            expected.areas = rows;
        }
        assert_eq!(item(items), expected);
        judged_by_the_engine(&stored, items);
    }
}

#[test]
fn giving_file_areas_back_updates_their_words_and_keeps_stale_entries() {
    let mut f = fixture(true, &[]);
    let stored = record(&[(b"core", charter(15)), (b"old", task(52)), (b"tests", task(52))]);
    in_force(
        &mut f,
        &[
            (b"tests", b"File tests", Some(task(52)), Some(holder())),
            (b"core", b"File core", Some(charter(15)), Some(holder())),
        ],
    );
    act(&mut f, Act::GiveBack);
    assert_eq!(f.root.pages.hand_area().unwrap().give.as_ref().unwrap().names.len(), 2);
    let read = reading(&act(&mut f, Act::Send), REVISION);
    let sent = saves(&deliver_record(&mut f, read, REVISION, Some(stored.clone())));
    assert_eq!(sent.len(), 1);
    let mut expected = stored;
    for (at, words) in [(0, b"File core".as_slice()), (2, b"File tests")] {
        let entry = expected.areas.get_mut(at).unwrap();
        entry.words = words.into();
        entry.owner = party(YOU);
    }
    assert_eq!(item(sent_items(&sent[0].1)), expected);
}
