//! Version, bounds and total outcome round trips (client/forge/records.md).
use crate::v1::Record;
mod card_shapes;
mod checkpoints;
mod drift;
mod files;
mod findings;
mod fixtures;
mod follow_needs;
mod holds;
mod landing_waits;
mod opened;
mod parts;
mod source;
mod tiers;
mod versions;
use crate::v1;
use alloc::boxed::Box;
use skein_lib::{List, Reader};

#[test]
fn temper_reserves_its_address_segments_in_order() {
    assert_eq!(
        crate::RESERVED_NAMES,
        [
            "needs",
            "home",
            "chats",
            "tasks",
            "work",
            "accounts",
            "forges",
            "deployment",
            "welcome",
            "terminal",
            "told",
            "remembered",
            "oauth",
            "public",
            "jig",
            "bundle",
            "robots.txt",
            "sw.js",
            "manifest.webmanifest",
            "sign-in",
        ]
    );
}

#[test]
fn goal_provenance_reads_the_first_line_of_each_kind() {
    type Case<'a> = (&'a [u8], Option<&'a [u8]>, Option<u64>);
    let rows: &[Case<'_>] = &[
        (b"Away\nDraft: a.md\nChat: T4\n\nBuild a.md.\nDraft: b.md\nChat: T5", Some(b"a.md"), Some(4)),
        (b"Away\n\nBuild a.md.\nDraft: a.md \r\nChat: T4\t \r", Some(b"a.md"), Some(4)),
        (b"Away\nChat: T04\nChat: T4", None, None),
        (b"It says Draft: x\nIt says Chat: T4\n Draft: y\n Chat: T5", None, None),
        (b"Draft: \t\r\nDraft: b.md", None, None),
        (b"Chat: T18446744073709551616\nChat: T4", None, None),
        (b"Chat: T18446744073709551615", None, Some(u64::MAX)),
        (b"Chat: T0", None, Some(0)),
    ];
    for (words, draft, chat) in rows {
        assert_eq!((crate::goal_draft(words), crate::goal_chat(words)), (*draft, *chat), "{words:?}");
    }
}

/// A version is its schema's family line (jig/docs/design/protocol/client/versions.md, section 1).
#[test]
fn version_constants_match_their_schemas() {
    let client = &skein_codegen::values(crate::CLIENT_SCHEMA).schema;
    assert_eq!(
        crate::CLIENT_VERSION,
        u32::from(client.version),
        "temper-client-wire CLIENT_VERSION must equal its family version"
    );
    let public = &skein_codegen::values(crate::PUBLIC_SCHEMA).schema;
    assert_eq!(
        crate::PUBLIC_VERSION,
        public.version,
        "temper-public-wire PUBLIC_VERSION must equal its family version"
    );
}

#[test]
fn an_adopt_of_another_version_is_refused() {
    let mut bytes = crate::requesting(&v1::Requesting { request: v1::Request::Adopt(fixtures::adopt()) });
    *bytes.get_mut(1).expect("the record starts with a u16 version") =
        u8::try_from(crate::CLIENT_VERSION + 1).expect("test version fits");
    let problem =
        v1::Requesting::decode(&fixtures::limits(), &mut Reader::new(&bytes)).expect_err("another version is refused");
    assert_eq!(problem, v1::Problem { path: v1::paths::REQUESTING_VERSION, reason: skein_codec::Reason::Version });
}

#[test]
fn an_owner_one_byte_past_its_bound_is_refused() {
    let parts = fixtures::adopt();
    v1::Adopt { owner: Box::new([b'a'; 16]), ..parts.clone() }.encode(&fixtures::limits()).expect("at the bound");
    let made = {
        let value = v1::Adopt { owner: Box::new([b'a'; 17]), ..parts };
        match value.encode(&fixtures::limits()) {
            Ok(_) => Ok(value),
            Err(problem) => Err(problem),
        }
    };
    assert_eq!(
        made.expect_err("past the owner bound"),
        v1::Problem { path: v1::paths::ADOPT_OWNER, reason: skein_codec::Reason::Bound }
    );
}

#[test]
fn checks_one_past_their_count_are_refused() {
    let mut checks = List::with_capacity(3);
    for number in 1..=3 {
        checks.push(number).expect("counted room");
    }
    let parts = v1::Adopt { checks, ..fixtures::adopt() };
    let problem = (parts).encode(&fixtures::limits()).expect_err("past the checks count");
    assert_eq!(problem, v1::Problem { path: v1::paths::ADOPT_CHECKS, reason: skein_codec::Reason::Bound });
}

#[test]
fn a_gathered_branch_path_round_trips_32_stops_and_refuses_33() {
    const STOPS: u32 = 32;
    let limits = v1::CEILINGS;
    let stop = v1::Stop {
        actor: v1::Actor::Code,
        step: v1::PathStep::Check,
        words: Box::from(b"check".as_slice()),
        needed: false,
        over: Box::default(),
        opens: v1::Opens::Nothing,
        card: v1::Card { who: Box::default(), name: Box::default(), facts: List::with_capacity(0), line: None },
    };
    let mut stops = List::with_capacity(STOPS + 1);
    for _ in 0..STOPS {
        stops.push(stop.clone()).expect("room for 32 stops");
    }
    let mut path = v1::BranchPath {
        repository: None,
        branch: Box::from(b"main".as_slice()),
        stops,
        gathered: Some(v1::Gathered { first: 1, end: STOPS - 1, recipe: Box::from(b"goal".as_slice()) }),
    };
    let bytes = path.encode(&limits).expect("32 stops fit");
    assert_eq!(v1::BranchPath::decode(&limits, &mut Reader::new(&bytes)), Ok(path.clone()));

    path.stops.push(stop).expect("room for the refused stop");
    let bound = v1::paths::BRANCH_PATH_STOPS.problem(skein_codec::Reason::Bound);
    assert_eq!(path.encode(&limits), Err(bound));

    // A peer can send an overlong list count even though the encoder refuses it.
    let mut writer = skein_lib::Writer::new(13);
    writer.put(&[0]).expect("no repository");
    writer.put(&4_u32.to_be_bytes()).expect("branch length");
    writer.put(b"main").expect("branch");
    writer.put(&(STOPS + 1).to_be_bytes()).expect("overlong count");
    assert_eq!(v1::BranchPath::decode(&limits, &mut Reader::new(&writer.finish())), Err(bound));
}

#[test]
fn each_outcome_round_trips_unchanged() {
    let limits = fixtures::limits();
    for (row, outcome) in fixtures::outcome_rows().into_iter().enumerate() {
        let answer = v1::Answer { outcome };
        let bytes = crate::answer(&answer);
        let back = v1::Answer::decode(&limits, &mut Reader::new(&bytes)).expect("decodes");
        assert_eq!(back, answer, "outcome row {row}");
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "one expected literal pins every wire bound to its source")]
fn limits_take_each_bound_from_its_source_field() {
    // A table full at every bound (temper/docs/design/protocol/configuration/settings-kinds.md, 1).
    const ITEMS: u32 = 20;
    const SETS: u8 = 6;
    const WORDS_BYTES: usize = 120;
    const NAME_BYTES: usize = 40;
    const PATTERNS: u32 = 6;
    const PATTERN_BYTES: usize = 80;
    assert_eq!(
        fixtures::limits(),
        v1::Limits {
            change_panel_approvals: 8192,
            change_panel_unmapped_reviews: 256,
            change_panel_signed: 8,
            landing_exact_value: 8,
            landing_open_value: 8,
            landing_pattern_segments: 3,
            landing_pattern_segments_item: 8,
            landing_rule_gates: 2,
            landing_rule_approvals: 1,
            verifying_tiers: 32,
            verifying_tiers_item: 8192,
            red_tiers: 32,
            red_tiers_item: 8192,
            cleared_tiers: 32,
            cleared_tiers_item: 8192,
            authority_hold_reason: 512,
            owned_forge_forgejo: 64,
            owned_forge_runner_some: 64,
            owned_forge_password: 512,
            adoption_owner: 16,
            adoption_name: 16,
            forge_row_host: crate::ADDRESS_BYTES,
            forge_row_web_some: crate::ADDRESS_BYTES,
            forge_row_repositories: 16,
            forge_row_makings: crate::MAKINGS,
            make_copy_address: 512,
            make_repository_org: 16,
            make_repository_name: 16,
            dismiss_making_org: 16,
            dismiss_making_name: 16,
            making_failed_words: 256,
            repository_making_org: 16,
            repository_making_name: 16,
            reached_name: 16,
            page_rows: 100,
            install_back_some: 512,
            git_hub_manifest_back_some: 512,
            link_address: crate::ADDRESS_BYTES,
            forges_forges: crate::FORGES,
            dismissals_dismissed: crate::DISMISSED,
            set_up_failed_why: crate::SET_UP_WHY_BYTES,
            group_failed_why: crate::SET_UP_WHY_BYTES,
            connected_login: 16,
            forge_row_installations: crate::INSTALLATIONS,
            connect_stopped_why: crate::CONNECT_WHY_BYTES,
            stopped_reason: 16,
            pull_address: crate::ADDRESS_BYTES,
            receipted_address: 2048,
            gate_proof_name: 32,
            member_owner: 1024,
            member_name: 1024,
            member_branch: 1024,
            member_landing: 1024,
            member_gates: 8,
            landing_panel_members: 8,
            landing_line_changes: 8,
            landing_line_repositories: 8,
            landing_line_repositories_item: 2048,
            landing_line_landed: 8,
            landings_panel_landings: 64,
            refused_train_landings_holders: 3,
            refused_train_jig_why: 256,
            refused_train_changes: 8,
            landings_panel_refused: 16,
            queued_ahead: crate::TASKS_AHEAD,
            change_panel_owner: 16,
            change_panel_name: 16,
            change_panel_branch: 16,
            change_panel_landing: 16,
            change_panel_gates: crate::GATES,
            question_line: 256,
            questions_open: 8,
            managed_forge_host: 255,
            managed_forge_tls_some: 255,
            managed_forge_git: crate::ADDRESS_BYTES,
            managed_forge_web_some: crate::ADDRESS_BYTES,
            managed_forge_git_program_some: 4096,
            playground_answer_owner: 16,
            playground_answer_name: 16,
            playground_answer_cues: crate::CUES,
            playground_answer_cues_item: crate::CUE_BYTES,
            first_ask_org: 16,
            first_ask_repository: 16,
            first_ask_label: 64,
            first_empty_org: 16,
            first_empty_repository: 16,
            first_repository_label: 64,
            adopt_owner: 16,
            adopt_first_owner: 16,
            adopt_first_name: 16,
            adopt_name: 16,
            adopt_prefix: 16,
            adopt_landing: 16,
            adopt_checks: 2,
            adopted_owner: 16,
            adopted_name: 16,
            adopted_landing: 16,
            core_refused_refusal: 64,
            ..v1::CEILINGS
        }
    );
    let bounds = crate::Bounds { checks: 65, ..fixtures::BOUNDS };
    assert_eq!(crate::limits(&bounds), None, "past the checks ceiling");

    let limits = fixtures::limits();
    let item = v1::ClassItem {
        subject: v1::ClassSubject::Kind(v1::ReachKindOf { kind: v1::ReachKind::Implementation }),
        words: filled(WORDS_BYTES),
        class: v1::ReachClass::Ask,
        act: None,
    };
    let mut sets = List::with_capacity(u32::from(SETS));
    for number in 1..=SETS {
        let mut patterns = List::with_capacity(PATTERNS);
        for _ in 0..PATTERNS {
            patterns.push(filled(PATTERN_BYTES)).expect("counted patterns");
        }
        sets.push(v1::PathSet { number, name: filled(NAME_BYTES), patterns }).expect("counted sets");
    }
    for (count, problem) in [
        (ITEMS, None),
        (
            ITEMS.checked_add(1).expect("one past items"),
            Some(v1::Problem { path: v1::paths::PROJECT_CLASSES_ITEMS, reason: skein_codec::Reason::Bound }),
        ),
    ] {
        let mut items = List::with_capacity(count);
        for _ in 0..count {
            items.push(item.clone()).expect("counted items");
        }
        let result = {
            let value = v1::ProjectClasses { items, sets: sets.clone() };
            match value.encode(&limits) {
                Ok(_) => Ok(value),
                Err(problem) => Err(problem),
            }
        };
        match problem {
            None => {
                let classes = result.expect("classes at every bound");
                let mut writer = skein_lib::Writer::new(
                    usize::try_from(classes.measure(&v1::CEILINGS).expect("within ceilings")).expect("measured table"),
                );
                classes.write(&v1::CEILINGS, &mut writer).expect("measured room");
                let bytes = writer.finish();
                assert_eq!(v1::ProjectClasses::decode(&limits, &mut Reader::new(&bytes)), Ok(classes));
            }
            Some(problem) => assert_eq!(result, Err(problem)),
        }
    }
    let reach = v1::Reach {
        kind: v1::ReachKind::Implementation,
        class: v1::ReachClass::MustAsk,
        reason: v1::ReachReason::Set(v1::ReachSet { number: SETS, name: Box::default() }),
        under: u8::try_from(ITEMS).expect("item number"),
        sets: 0b11_1111,
        matched: 0b10_0101,
        dial: v1::ReachDial::HandsOff,
        words: Box::default(),
    };
    let mut writer = skein_lib::Writer::new(
        usize::try_from(reach.measure(&v1::CEILINGS).expect("within ceilings")).expect("measured reach"),
    );
    reach.write(&v1::CEILINGS, &mut writer).expect("measured room");
    assert_eq!(v1::Reach::decode(&limits, &mut Reader::new(&writer.finish())), Ok(reach));
}

#[test]
fn each_owner_round_trips_its_number() {
    for (owner, number) in [(crate::Owner::Forge, 1), (crate::Owner::Pages, 2), (crate::Owner::Runner, 3)] {
        assert_eq!(crate::number(owner), number);
        assert_eq!(crate::owner(number), Some(owner));
    }
}

#[test]
fn an_unknown_owner_number_has_no_owner() {
    assert_eq!(crate::owner(65_535), None);
}

#[test]
fn a_change_watch_round_trips_and_refuses_trailing_bytes() {
    let limits = fixtures::limits();
    let subject = v1::ChangeSubject { task: 17 };
    let watch = v1::Watching { watch: v1::Watch::Change(subject) };
    let bytes = crate::watching(&watch);
    assert_eq!(crate::decode_watching(&bytes, &limits), Some(watch));
    let trailing = fixtures::trailing(&bytes);
    assert_eq!(crate::decode_watching(&trailing, &limits), None);
}

#[test]
fn each_change_panel_round_trips_unchanged() {
    let limits = fixtures::limits();
    for (row, panel) in fixtures::panel_rows().as_slice().iter().enumerate() {
        assert_eq!(crate::decode_change_panel(&crate::change_panel(panel), &limits).as_ref(), Some(panel), "row {row}");
    }
}

#[test]
fn an_earlier_change_panel_defaults_to_no_sign_offs() {
    let source = crate::CLIENT_SCHEMA;
    let (prefix, suffix) = source.split_once(" source: option PanelSource signed:").unwrap();
    let (_, after) = suffix.split_once(" }").unwrap();
    let previous = skein_lib::bytes::concat(&[prefix.as_bytes(), b" source: option PanelSource }", after.as_bytes()]);
    let panel = fixtures::panel_at_bound(fixtures::PanelBound::Signed, 1).unwrap();
    assert_eq!(round_trip_earlier_panel(&previous, &panel), fixtures::panel_parts());
}

#[test]
fn an_earlier_change_panel_defaults_to_no_direct_facts() {
    let (prefix, suffix) = crate::CLIENT_SCHEMA.split_once(" direct:").unwrap();
    let (_, after) = suffix.split_once(" }").unwrap();
    let previous = skein_lib::bytes::concat(&[prefix.as_bytes(), b" }", after.as_bytes()]);
    let rows = fixtures::panel_rows();
    let panel = rows.last().unwrap();
    assert!(panel.direct && panel.checks.is_some() && panel.compare.is_some());
    let round_trip = round_trip_earlier_panel(&previous, panel);
    assert_eq!(round_trip, v1::ChangePanel { direct: false, checks: None, compare: None, ..panel.clone() });
}

fn round_trip_earlier_panel(previous: &[u8], panel: &v1::ChangePanel) -> v1::ChangePanel {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use skein_lib::Buffer;

    const ROOM: u32 = 4096;
    let old = schema::parse(previous).unwrap();
    let new = schema::parse(crate::CLIENT_SCHEMA.as_bytes()).unwrap();
    let old_root = old.root(b"ChangePanel", None).unwrap();
    let new_root = new.root(b"ChangePanel", None).unwrap();
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("added panel fields have defaults");
    let mut work = Workspace::new();
    let mut earlier = Buffer::with_capacity(ROOM);
    let mut current = Buffer::with_capacity(ROOM);
    assert!(work.fit(&write_old));
    write_old.convert(&crate::change_panel(panel), &mut earlier, &mut work).unwrap();
    assert!(work.fit(&read_old));
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    crate::decode_change_panel(current.as_slice(), &v1::CEILINGS).unwrap()
}

#[test]
fn a_change_panel_of_another_version_is_refused() {
    let limits = fixtures::limits();
    let panel = fixtures::panel_parts();
    let mut bytes = crate::change_panel(&panel);
    *bytes.get_mut(1).expect("u16 version") = u8::try_from(crate::CLIENT_VERSION + 1).expect("test version fits");
    assert_eq!(
        v1::ChangePanel::decode(&limits, &mut Reader::new(&bytes)).expect_err("another version"),
        v1::Problem { path: v1::paths::CHANGE_PANEL_VERSION, reason: skein_codec::Reason::Version }
    );
    assert_eq!(crate::decode_change_panel(&bytes, &limits), None);
}

#[test]
fn a_change_panel_refuses_trailing_bytes_and_a_zero_queue_place() {
    let limits = fixtures::limits();
    for (row, place, trailing) in [("first", 1, false), ("zero", 0, false), ("trailing", 1, true)] {
        let parts = v1::ChangePanel { step: v1::Step::Queued(fixtures::queued(place, 0)), ..fixtures::panel_parts() };
        let panel = parts;
        let bytes = crate::change_panel(&panel);
        let bytes = if trailing { fixtures::trailing(&bytes) } else { bytes };
        assert_eq!(
            crate::decode_change_panel(&bytes, &limits),
            if place == 0 || trailing { None } else { Some(panel) },
            "{row}"
        );
    }
}

#[test]
fn change_panel_bounds_accept_at_and_refuse_one_past() {
    let limits = fixtures::limits();
    for (field, path, bound) in [
        (fixtures::PanelBound::Address, v1::paths::PULL_ADDRESS, crate::ADDRESS_BYTES),
        (fixtures::PanelBound::CompareAddress, v1::paths::COMPARE_ADDRESS, crate::ADDRESS_BYTES),
        (fixtures::PanelBound::CompareFiles, v1::paths::COMPARE_FILES, limits.compare_files),
        (fixtures::PanelBound::ComparePath, v1::paths::COMPARE_FILES, limits.compare_files_item),
        (fixtures::PanelBound::Ahead, v1::paths::QUEUED_AHEAD, crate::TASKS_AHEAD),
        (fixtures::PanelBound::Gates, v1::paths::CHANGE_PANEL_GATES, crate::GATES),
        (fixtures::PanelBound::Approvals, v1::paths::CHANGE_PANEL_APPROVALS, limits.change_panel_approvals),
        (fixtures::PanelBound::Counted, v1::paths::APPROVAL_COUNTED, limits.approval_counted),
        (
            fixtures::PanelBound::Unmapped,
            v1::paths::CHANGE_PANEL_UNMAPPED_REVIEWS,
            limits.change_panel_unmapped_reviews,
        ),
        (fixtures::PanelBound::Signed, v1::paths::CHANGE_PANEL_SIGNED, limits.change_panel_signed),
        (fixtures::PanelBound::Owner, v1::paths::CHANGE_PANEL_OWNER, fixtures::BOUNDS.field_bytes),
        (fixtures::PanelBound::Name, v1::paths::CHANGE_PANEL_NAME, fixtures::BOUNDS.field_bytes),
        (fixtures::PanelBound::Branch, v1::paths::CHANGE_PANEL_BRANCH, fixtures::BOUNDS.field_bytes),
        (fixtures::PanelBound::Landing, v1::paths::CHANGE_PANEL_LANDING, fixtures::BOUNDS.field_bytes),
    ] {
        for count in [bound, bound + 1] {
            let made = fixtures::panel_at_bound(field, count);
            if count == bound {
                let panel = made.expect("at bound");
                assert_eq!(crate::decode_change_panel(&crate::change_panel(&panel), &limits), Some(panel), "{path:?}");
            } else {
                assert_eq!(made.expect_err("past bound"), v1::Problem { path, reason: skein_codec::Reason::Bound });
            }
        }
    }
}

#[test]
fn requesting_round_trips_and_refuses_trailing_and_version_three_adopt_bytes() {
    let limits = fixtures::limits();
    for request in [
        v1::Request::Adopt(fixtures::adopt()),
        v1::Request::SetUp(v1::SetUp {
            forge: kept(u16::MAX),
            first: v1::SetUpFirst::Empty(v1::FirstEmpty {
                playground: true,
                sample: false,
                org: b"work".as_slice().into(),
                repository: b"hello".as_slice().into(),
            }),
        }),
    ] {
        let record = v1::Requesting { request };
        let bytes = crate::requesting(&record);
        assert_eq!(crate::decode_requesting(&bytes, &limits), Some(record));
        assert_eq!(crate::decode_requesting(&fixtures::trailing(&bytes), &limits), None);
    }
    // Version 3's Adopt was versioned directly, without a request discriminator.
    let adopt = fixtures::adopt();
    let mut writer = skein_lib::Writer::new(
        usize::try_from(adopt.measure(&v1::CEILINGS).expect("within ceilings")).expect("length") + 2,
    );
    writer.put(&[0, 3]).expect("old version");
    adopt.write(&v1::CEILINGS, &mut writer).expect("old adoption body");
    assert_eq!(crate::decode_requesting(&writer.finish(), &limits), None);
}

#[test]
fn forges_watch_round_trips_and_refuses_trailing_bytes() {
    let limits = fixtures::limits();
    let watch = v1::Watching { watch: v1::Watch::Forges };
    let bytes = crate::watching(&watch);
    assert_eq!(crate::decode_watching(&bytes, &limits), Some(watch));
    assert_eq!(crate::decode_watching(&fixtures::trailing(&bytes), &limits), None);
}

#[test]
fn bases_document_round_trips_a_head_failure_and_cut() {
    let record = v1::Bases {
        bases: List::from_boxed(Box::new([v1::WarmBase {
            worker: 2,
            repository: b"o/r".as_slice().into(),
            head: Some([0xab; 32]),
            failure: Some(v1::WarmFailed { head: [0x0f; 32], at: 71, words: b"timed out".as_slice().into() }),
        }])),
        cut: true,
    };
    let bytes = crate::bases(&record);
    let limits = fixtures::limits();
    assert_eq!(crate::decode_bases(&bytes, &limits), Some(record));
    assert_eq!(crate::decode_bases(&fixtures::trailing(&bytes), &limits), None);
}

fn forges_rows(numbers: &[u16], connection: &v1::Connection) -> v1::Forges {
    let mut forges = List::with_capacity(u32::try_from(numbers.len()).expect("small list"));
    for number in numbers {
        forges
            .push(v1::ForgeRow {
                installation_revision: 0,
                catching_up: None,
                starts_with: v1::StartsWith::Repository,
                makings: List::with_capacity(0),
                host: b"git.example:3000".as_slice().into(),
                number: *number,
                kind: v1::Kind::Forgejo,
                mode: v1::Mode::Owned,
                connection: connection.clone(),
                offer: v1::Offer::Offered,
                first: None,
                installations: List::with_capacity(0),
                ended: None,
                app: None,
                web: None,
                repositories: List::with_capacity(0),
                owned: None,
                admin: false,
                read_only: false,
                ended_stop: None,
            })
            .expect("row capacity");
    }
    v1::Forges { playground_revision: 0, forges, full: List::with_capacity(0), linked: false }
}

#[test]
fn previous_forge_rows_default_the_adoptions_landing_branch() {
    const FORGE: u16 = 1;
    let mut previous = forges_rows(&[FORGE], &v1::Connection::NotConnected);
    previous.forges.get_mut(0).unwrap().repositories = List::from_boxed(Box::new([v1::Adoption {
        owner: b"work".as_slice().into(),
        name: b"hello".as_slice().into(),
        project: 1,
        landing: None,
    }]));
    let mut current = previous.clone();
    current.forges.get_mut(0).unwrap().repositories.get_mut(0).unwrap().landing = Some(b"trunk".as_slice().into());
    let bytes = crate::forges(&current);
    let bytes = through_earlier_layout(b"Forges", &bytes, " landing: option bytes 1024");
    assert_eq!(crate::decode_forges(&bytes, &v1::CEILINGS), Some(previous));
}

#[test]
fn catching_up_round_trips_on_both_documents_at_version_46() {
    assert_eq!(crate::CLIENT_VERSION, 47);
    let progress =
        v1::CatchingUp { fresh: 3, gathers: 4, ci: 5, goal_files: 6, lost_writers: 7, goal_branches: 8, uncertain: 2 };
    for catching_up in [None, Some(progress)] {
        let mut forges = forges_rows(&[1], &v1::Connection::NotConnected);
        forges.forges.get_mut(0).unwrap().catching_up = catching_up.clone();
        let bytes = crate::forges(&forges);
        assert_eq!(crate::decode_forges(&bytes, &v1::CEILINGS), Some(forges));
        let panel = v1::ChangesPanel { catching_up, ..empty_changes_panel() };
        let mut bytes = crate::changes_panel(&panel);
        assert_eq!(crate::decode_changes_panel(&bytes, &v1::CEILINGS), Some(panel));
        *bytes.get_mut(1).unwrap() = 41;
        assert_eq!(crate::decode_changes_panel(&bytes, &v1::CEILINGS), None);
    }
}

#[test]
fn each_forge_offer_round_trips() {
    let limits = fixtures::limits();
    let mut forges = List::with_capacity(3);
    for (number, offer) in [(1, v1::Offer::NotOffered), (2, v1::Offer::NotUnderTheBox), (3, v1::Offer::Offered)] {
        let row = v1::ForgeRow {
            installation_revision: 0,
            catching_up: None,
            starts_with: v1::StartsWith::Repository,
            makings: List::with_capacity(0),
            host: b"git.example:3000".as_slice().into(),
            number,
            kind: v1::Kind::Forgejo,
            mode: v1::Mode::Owned,
            connection: v1::Connection::NotSetUp,
            offer,
            first: None,
            installations: List::with_capacity(0),
            ended: None,
            app: None,
            web: None,
            repositories: List::with_capacity(0),
            owned: None,
            admin: false,
            read_only: false,
            ended_stop: None,
        };
        forges.push(row).expect("three rows");
    }
    for linked in [false, true] {
        let record =
            v1::Forges { playground_revision: 0, forges: forges.clone(), full: List::with_capacity(0), linked };
        let bytes = crate::forges(&record);
        let decoded = crate::decode_forges(&bytes, &limits).expect("forges decode");
        assert_eq!(decoded.linked, linked);
        assert_eq!(decoded, record);
        assert_eq!(crate::decode_forges(&fixtures::trailing(&bytes), &limits), None);
    }
}

#[test]
fn each_forge_connection_round_trips_at_its_bounds() {
    let limits = fixtures::limits();
    let failed = v1::SetUpFailed { why: fixtures::field_bytes(256), at: None };
    let connected = v1::Connected { id: u64::MAX, login: fixtures::field_bytes(16) };
    let stopped = v1::Stopped { reason: fixtures::field_bytes(16) };
    for connection in [
        v1::Connection::NotConnected,
        v1::Connection::NotSetUp,
        v1::Connection::SetUpFailed(failed),
        v1::Connection::Connecting,
        v1::Connection::Connected(connected),
        v1::Connection::Stopped(stopped),
    ] {
        let record = forges_rows(&[u16::MAX], &connection);
        let bytes = crate::forges(&record);
        assert_eq!(crate::decode_forges(&bytes, &limits), Some(record));
        assert_eq!(crate::decode_forges(&fixtures::trailing(&bytes), &limits), None);
    }
    for step in [None, Some(v1::SetUpStep::Fetch), Some(v1::SetUpStep::Prepare), Some(v1::SetUpStep::Run)] {
        let connection = v1::Connection::SettingUp(v1::SettingUp { step, fetched: None });
        let record = forges_rows(&[1], &connection);
        assert_eq!(crate::decode_forges(&crate::forges(&record), &limits), Some(record));
    }
}

#[test]
fn a_setting_up_carries_its_fetch() {
    let limits = fixtures::limits();
    for binary in [v1::SetUpBinary::Forgejo, v1::SetUpBinary::Runner] {
        for total in [Some(122_057_320), None] {
            let fetched = v1::SetUpFetched { binary: binary.clone(), done: 1_048_576, total };
            let connection =
                v1::Connection::SettingUp(v1::SettingUp { step: Some(v1::SetUpStep::Fetch), fetched: Some(fetched) });
            let record = forges_rows(&[1], &connection);
            let bytes = crate::forges(&record);
            assert_eq!(crate::decode_forges(&bytes, &limits), Some(record), "{binary:?}, total {total:?}");
        }
    }
}

#[test]
fn forge_fields_refuse_one_past_their_bounds_on_construction_and_decode() {
    let limits = fixtures::limits();
    let mut writer = skein_lib::Writer::new(4 + 257);
    writer.put(&257_u32.to_be_bytes()).expect("why length");
    writer.put(&[b'w'; 257]).expect("why bytes");
    assert_eq!(
        v1::SetUpFailed::decode(&limits, &mut Reader::new(&writer.finish())).expect_err("why past ceiling"),
        v1::Problem { path: v1::paths::SET_UP_FAILED_WHY, reason: skein_codec::Reason::Bound }
    );
    assert_eq!(
        (v1::SetUpFailed { why: fixtures::field_bytes(257), at: None }).encode(&limits).expect_err("past bound"),
        v1::Problem { path: v1::paths::SET_UP_FAILED_WHY, reason: skein_codec::Reason::Bound }
    );
    assert_eq!(
        (v1::Connected { id: 1, login: fixtures::field_bytes(17) }).encode(&limits).expect_err("past bound"),
        v1::Problem { path: v1::paths::CONNECTED_LOGIN, reason: skein_codec::Reason::Bound }
    );
    assert_eq!(
        (v1::Stopped { reason: fixtures::field_bytes(17) }).encode(&limits).expect_err("past bound"),
        v1::Problem { path: v1::paths::STOPPED_REASON, reason: skein_codec::Reason::Bound }
    );
    // A record legal at schema ceilings must still respect the receiving side's bounds.
    for connection in [
        v1::Connection::Connected(v1::Connected { id: 1, login: fixtures::field_bytes(17) }),
        v1::Connection::Stopped(v1::Stopped { reason: fixtures::field_bytes(17) }),
    ] {
        let row = v1::ForgeRow {
            installation_revision: 0,
            catching_up: None,
            starts_with: v1::StartsWith::Repository,
            makings: List::with_capacity(0),
            host: b"git.example:3000".as_slice().into(),
            number: 1,
            kind: v1::Kind::Github,
            mode: v1::Mode::Connected,
            connection,
            offer: v1::Offer::NotOffered,
            first: None,
            installations: List::with_capacity(0),
            ended: None,
            app: None,
            web: None,
            repositories: List::with_capacity(0),
            owned: None,
            admin: false,
            read_only: false,
            ended_stop: None,
        };
        let mut forges = List::with_capacity(1);
        forges.push(row).expect("one row");
        let record = v1::Forges { playground_revision: 0, forges, full: List::with_capacity(0), linked: false };
        assert_eq!(crate::decode_forges(&crate::forges(&record), &limits), None);
    }
}

#[test]
fn forges_refuse_seventeen_rows_unsorted_rows_and_duplicate_numbers() {
    let limits = fixtures::limits();
    let numbers = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    let at = forges_rows(&numbers, &v1::Connection::NotConnected);
    assert_eq!(crate::decode_forges(&crate::forges(&at), &limits), Some(at.clone()));
    let mut parts = at;
    let mut rows = List::with_capacity(17);
    for row in parts.forges.into_boxed() {
        rows.push(row).expect("room");
    }
    rows.push(v1::ForgeRow {
        installation_revision: 0,
        catching_up: None,
        starts_with: v1::StartsWith::Repository,
        makings: List::with_capacity(0),
        host: b"git.example:3000".as_slice().into(),
        number: 17,
        kind: v1::Kind::Github,
        mode: v1::Mode::Fake,
        connection: v1::Connection::NotSetUp,
        offer: v1::Offer::NotOffered,
        first: None,
        installations: List::with_capacity(0),
        ended: None,
        app: None,
        web: None,
        repositories: List::with_capacity(0),
        owned: None,
        admin: false,
        read_only: false,
        ended_stop: None,
    })
    .expect("extra room");
    parts.forges = rows;
    assert_eq!(
        (parts).encode(&limits).expect_err("past bound"),
        v1::Problem { path: v1::paths::FORGES_FORGES, reason: skein_codec::Reason::Bound }
    );
    // A peer can send seventeen rows even though the constructor refuses them.
    let at = forges_rows(&numbers, &v1::Connection::NotConnected);
    let row = parts.forges.get(16).expect("seventeenth row");
    let length = at
        .measure(&v1::CEILINGS)
        .expect("within ceilings")
        .checked_add(row.measure(&v1::CEILINGS).expect("within ceilings"))
        .expect("seventeen rows fit");
    let mut writer = skein_lib::Writer::new(usize::try_from(length).expect("length"));
    writer.put(&u16::try_from(crate::CLIENT_VERSION).expect("version fits").to_be_bytes()).expect("version");
    writer.put(&17_u32.to_be_bytes()).expect("row count");
    for row in &at.forges {
        row.write(&v1::CEILINGS, &mut writer).expect("row bytes");
    }
    row.write(&v1::CEILINGS, &mut writer).expect("extra row bytes");
    writer.put(&[u8::from(at.linked)]).expect("linked");
    writer.put(&0_u32.to_be_bytes()).expect("no full tables");
    writer.put(&at.playground_revision.to_be_bytes()).expect("playground revision");
    let bytes = writer.finish();
    assert_eq!(
        v1::Forges::decode(&limits, &mut Reader::new(&bytes)).expect_err("seventeenth wire row"),
        v1::Problem { path: v1::paths::FORGES_FORGES, reason: skein_codec::Reason::Bound }
    );
    assert_eq!(crate::decode_forges(&bytes, &limits), None);
    for numbers in [&[2, 1][..], &[1, 1][..]] {
        let record = forges_rows(numbers, &v1::Connection::NotSetUp);
        assert_eq!(crate::decode_forges(&crate::forges(&record), &limits), None);
    }
}

#[test]
fn forge_login_and_stop_reason_round_trip_at_schema_ceilings() {
    let limits = v1::CEILINGS;
    for count in [1024, 1025] {
        let connected = {
            let value = v1::Connected { id: u64::MAX, login: fixtures::field_bytes(count) };
            match value.encode(&limits) {
                Ok(_) => Ok(value),
                Err(problem) => Err(problem),
            }
        };
        let stopped = {
            let value = v1::Stopped { reason: fixtures::field_bytes(count) };
            match value.encode(&limits) {
                Ok(_) => Ok(value),
                Err(problem) => Err(problem),
            }
        };
        if count == 1025 {
            connected.expect_err("login past schema ceiling");
            stopped.expect_err("reason past schema ceiling");
            continue;
        }
        let connected = connected.expect("login ceiling");
        let stopped = stopped.expect("reason ceiling");
        for kind in [v1::Kind::Forgejo, v1::Kind::Github] {
            for mode in [v1::Mode::Connected, v1::Mode::Managed, v1::Mode::Owned, v1::Mode::Fake] {
                for connection in
                    [v1::Connection::Connected(connected.clone()), v1::Connection::Stopped(stopped.clone())]
                {
                    let row = v1::ForgeRow {
                        installation_revision: 0,
                        catching_up: None,
                        starts_with: v1::StartsWith::Repository,
                        makings: List::with_capacity(0),
                        host: b"git.example:3000".as_slice().into(),
                        number: u16::MAX,
                        kind: kind.clone(),
                        mode: mode.clone(),
                        connection,
                        offer: v1::Offer::NotOffered,
                        first: None,
                        installations: List::with_capacity(0),
                        ended: None,
                        app: None,
                        web: None,
                        repositories: List::with_capacity(0),
                        owned: None,
                        admin: false,
                        read_only: false,
                        ended_stop: None,
                    };
                    let mut forges = List::with_capacity(1);
                    forges.push(row).expect("one forge");
                    let record =
                        v1::Forges { playground_revision: 0, forges, full: List::with_capacity(0), linked: false };
                    assert_eq!(crate::decode_forges(&crate::forges(&record), &limits), Some(record));
                }
            }
        }
    }
}

#[test]
fn playground_start_outcomes_round_trip_at_each_boundary() {
    let limits = v1::CEILINGS;
    let mut outcomes = List::with_capacity(8);
    for outcome in
        [v1::Outcome::Running, v1::Outcome::StartRefused(v1::StartRefused { why: v1::StartRefusal::NotOffered })]
    {
        outcomes.push(outcome).expect("outcome room");
    }
    for why in [v1::StartFailure::Account, v1::StartFailure::Adoption, v1::StartFailure::NotConnected] {
        outcomes.push(v1::Outcome::StartFailed(v1::StartFailed { why })).expect("outcome room");
    }
    for length in [0, 1, 256] {
        let group = v1::GroupFailed { why: skein_lib::bytes::zeroed(length) };
        outcomes
            .push(v1::Outcome::StartFailed(v1::StartFailed { why: v1::StartFailure::Group(group) }))
            .expect("outcome room");
    }
    for outcome in outcomes.into_boxed() {
        let record = v1::Answer { outcome };
        let bytes = crate::answer(&record);
        let mut reader = Reader::new(&bytes);
        assert_eq!(v1::Answer::decode(&limits, &mut reader), Ok(record));
        assert!(reader.is_empty());
    }
    (v1::GroupFailed { why: skein_lib::bytes::zeroed(257) }).encode(&limits).expect_err("past ceiling");
    let why = v1::StartFailure::Group(v1::GroupFailed { why: skein_lib::bytes::zeroed(256) });
    let record = v1::Answer { outcome: v1::Outcome::StartFailed(v1::StartFailed { why }) };
    let bytes = crate::answer(&record);
    // Version (2), Outcome (1), StartFailure (1), then the bounded payload's u32 length.
    let mut writer = skein_lib::Writer::new(bytes.len().checked_add(1).expect("extra byte"));
    writer.put(&bytes[..4]).expect("header");
    writer.put(&257_u32.to_be_bytes()).expect("length");
    writer.put(&bytes[8..]).expect("payload");
    writer.put(b"x").expect("extra byte");
    let bytes = writer.finish();
    v1::Answer::decode(&limits, &mut Reader::new(&bytes)).expect_err("past ceiling on decode");
}

#[test]
fn playground_start_rejects_retired_failure_tags() {
    let limits = v1::CEILINGS;
    let record =
        v1::Answer { outcome: v1::Outcome::StartFailed(v1::StartFailed { why: v1::StartFailure::NotConnected }) };
    let bytes = crate::answer(&record);
    // The version and outcome are unchanged. Former tag 4 carried a length and
    // bytes (empty here); former tag 5 was a tag alone.
    for failure in [&[4, 0, 0, 0, 0][..], &[5]] {
        let old = skein_lib::bytes::concat(&[&bytes[..3], failure]);
        let problem = v1::Answer::decode(&limits, &mut Reader::new(&old)).expect_err("retired start failure");
        assert_eq!(problem.reason, skein_codec::Reason::Tag);
        assert_eq!(problem.path.name(), "StartFailure (tag)");
    }
}

#[test]
fn pasted_apps_round_trip_and_check_nonzero_id() {
    let limits = fixtures::limits();
    for (id, read_only) in [(0, None), (1, None), (1, Some(false)), (1, Some(true)), (u64::MAX, Some(true))] {
        let app = v1::GitHubApp { id, read_only };
        let connect = v1::Connect { forge: kept(1), how: v1::How::GithubApp(app) };
        let record = v1::Requesting { request: v1::Request::Connect(connect) };
        let decoded = crate::decode_requesting(&crate::requesting(&record), &limits);
        assert_eq!(decoded, if id == 0 { None } else { Some(record) });
    }
}

#[test]
fn connect_outcomes_round_trip() {
    let limits = fixtures::limits();
    let mut outcomes = List::with_capacity(10);
    for outcome in [
        v1::Outcome::Connecting,
        v1::Outcome::Link(v1::Link { address: Box::from(b"https://forge.test/install".as_slice()) }),
    ] {
        outcomes.push(outcome).unwrap();
    }
    for why in [
        v1::ForgeRefusal::Role,
        v1::ForgeRefusal::NoSuchForge,
        v1::ForgeRefusal::NotTaken,
        v1::ForgeRefusal::Connected,
        v1::ForgeRefusal::NotConnected,
        v1::ForgeRefusal::Busy,
        v1::ForgeRefusal::NoKey,
        v1::ForgeRefusal::FirstIsBot,
    ] {
        outcomes.push(v1::Outcome::ConnectRefused(v1::ConnectRefused { why })).unwrap();
    }
    for outcome in outcomes.into_boxed() {
        let record = v1::Answer { outcome };
        assert_eq!(v1::Answer::decode(&limits, &mut Reader::new(&crate::answer(&record))).unwrap(), record);
    }
}

#[test]
fn full_forge_and_setup_refusals_round_trip_without_moving_old_tags() {
    // Answer version (u16), outcome tag, refusal tag, table tag, configured figure (u32).
    let version = v1::VERSION.to_be_bytes();
    let limits = fixtures::limits();
    for (tag, table, figure) in [(0, v1::ForgeTable::Forges, 4), (1, v1::ForgeTable::SetupRuns, 2)] {
        let full = v1::ForgeFull { table, figure };
        let connect = v1::Outcome::ConnectRefused(v1::ConnectRefused { why: v1::ForgeRefusal::Full(full.clone()) });
        let setup = v1::Outcome::SetUpRefused(v1::SetUpRefused { why: v1::SetUpRefusal::Full(full) });
        for (outcome, tail) in [(connect, [11, 8, tag]), (setup, [5, 4, tag])] {
            let mut bytes = skein_lib::Writer::new(9);
            bytes.put(&version).unwrap();
            bytes.put(&tail).unwrap();
            bytes.put(&figure.to_be_bytes()).unwrap();
            let bytes = bytes.finish();
            let mut reader = Reader::new(&bytes);
            let answer = v1::Answer::decode(&limits, &mut reader).expect("full refusal decodes");
            assert!(reader.is_empty());
            assert_eq!(answer, v1::Answer { outcome });
            assert_eq!(crate::answer(&answer), bytes);
        }
    }
}

// client/forge/records.md: at most 64 installations and a 256-byte end.
const INSTALLATIONS: u32 = 64;
const CONNECT_WHY: usize = 256;
fn installation_row(count: u32, why_bytes: usize) -> v1::ForgeRow {
    let mut installations = List::with_capacity(count);
    for id in 0..count {
        installations
            .push(v1::Installation {
                id: u64::from(id),
                account: Some(v1::Account { id: 42, login: Box::from(b"acme".as_slice()) }),
                suspended: true,
                stray: false,
            })
            .unwrap();
    }
    v1::ForgeRow {
        installation_revision: 0,
        catching_up: None,
        starts_with: v1::StartsWith::Repository,
        makings: List::with_capacity(0),
        host: b"git.example:3000".as_slice().into(),
        number: 1,
        kind: v1::Kind::Github,
        mode: v1::Mode::Connected,
        connection: v1::Connection::NotConnected,
        offer: v1::Offer::NotOffered,
        first: None,
        installations,
        ended: Some(v1::ConnectStopped { why: filled(why_bytes) }),
        app: None,
        web: None,
        repositories: List::with_capacity(0),
        owned: None,
        admin: false,
        read_only: false,
        ended_stop: None,
    }
}
// Encode the fields explicitly to feed invalid lengths to the receiving boundary.
fn installation_row_bytes(parts: v1::ForgeRow, why: &[u8]) -> Box<[u8]> {
    // Number (2), host length (4) and bytes, four enum tags, first tag, starts-with tag, list length (4), end tag, why length (4),
    // app tag, web tag, repositories length (4), owned tag, admin bool, typed stop tag, read-only bool,
    // makings length (4), catching-up tag and installation revision (8).
    const ROW_FRAMING_BYTES: usize = 44;
    let mut size = why.len().checked_add(ROW_FRAMING_BYTES).unwrap().checked_add(parts.host.len()).unwrap();
    for installation in &parts.installations {
        size = size
            .checked_add(usize::try_from(installation.measure(&v1::CEILINGS).expect("within ceilings")).unwrap())
            .unwrap();
    }
    let mut writer = skein_lib::Writer::new(size);
    writer.put(&parts.number.to_be_bytes()).unwrap();
    writer.put(&u32::try_from(parts.host.len()).unwrap().to_be_bytes()).unwrap();
    writer.put(&parts.host).unwrap();
    parts.kind.write(&v1::CEILINGS, &mut writer).unwrap();
    parts.mode.write(&v1::CEILINGS, &mut writer).unwrap();
    parts.connection.write(&v1::CEILINGS, &mut writer).unwrap();
    parts.offer.write(&v1::CEILINGS, &mut writer).unwrap();
    writer.put(&[0]).unwrap(); // no first repository
    parts.starts_with.write(&v1::CEILINGS, &mut writer).unwrap();
    writer.put(&parts.installations.len().to_be_bytes()).unwrap();
    for installation in &parts.installations {
        installation.write(&v1::CEILINGS, &mut writer).unwrap();
    }
    writer.put(&[1]).unwrap(); // an end
    writer.put(&u32::try_from(why.len()).unwrap().to_be_bytes()).unwrap();
    writer.put(why).unwrap();
    writer.put(&[0]).unwrap(); // no App way
    writer.put(&[0]).unwrap(); // no web address
    writer.put(&0_u32.to_be_bytes()).unwrap(); // no adoptions
    writer.put(&[0]).unwrap(); // no owned details
    writer.put(&[0, 0, 0]).unwrap(); // admin false, no typed stop, read-only false
    writer.put(&0_u32.to_be_bytes()).unwrap(); // no repository makings
    writer.put(&[0]).unwrap(); // not catching up
    writer.put(&parts.installation_revision.to_be_bytes()).unwrap();
    writer.finish()
}
#[test]
fn installation_rows_round_trip_and_refuse_lengths_past_the_ceilings() {
    let limits = v1::CEILINGS;
    for count in [0, INSTALLATIONS] {
        let row = installation_row(count, CONNECT_WHY);
        let mut writer =
            skein_lib::Writer::new(usize::try_from(row.measure(&v1::CEILINGS).expect("within ceilings")).unwrap());
        row.write(&v1::CEILINGS, &mut writer).unwrap();
        assert_eq!(v1::ForgeRow::decode(&limits, &mut Reader::new(&writer.finish())), Ok(row));
    }
    for (count, why_bytes, accepted) in [
        (INSTALLATIONS, CONNECT_WHY, true),
        (INSTALLATIONS + 1, CONNECT_WHY, false),
        (INSTALLATIONS, CONNECT_WHY + 1, false),
    ] {
        let parts = installation_row(count, 0);
        let bytes = installation_row_bytes(parts, &filled(why_bytes));
        assert_eq!(v1::ForgeRow::decode(&limits, &mut Reader::new(&bytes)).is_ok(), accepted);
    }
    (installation_row(INSTALLATIONS + 1, 0)).encode(&limits).unwrap_err();
    (v1::ConnectStopped { why: filled(CONNECT_WHY + 1) }).encode(&limits).unwrap_err();
}
fn filled(bytes: usize) -> Box<[u8]> {
    let mut writer = skein_lib::Writer::new(bytes);
    for _ in 0..bytes {
        writer.put(b"x").unwrap();
    }
    writer.finish()
}

#[test]
fn manifest_connects_and_app_ways_round_trip() {
    let limits = fixtures::limits();
    for back in [None, Some(Box::from(b"/forges/connect?forge=1".as_slice()))] {
        let how = v1::GitHubManifest { back };
        let connect = v1::Connect { forge: kept(1), how: v1::How::GithubManifest(how) };
        let record = v1::Requesting { request: v1::Request::Connect(connect) };
        assert_eq!(crate::decode_requesting(&crate::requesting(&record), &limits), Some(record));
    }
    for app in [None, Some(v1::AppWay::Manifest), Some(v1::AppWay::Pasted)] {
        let mut parts = installation_row(0, 0);
        parts.app = app;
        let row = parts;
        let mut writer =
            skein_lib::Writer::new(usize::try_from(row.measure(&v1::CEILINGS).expect("within ceilings")).unwrap());
        row.write(&v1::CEILINGS, &mut writer).unwrap();
        assert_eq!(v1::ForgeRow::decode(&limits, &mut Reader::new(&writer.finish())), Ok(row));
    }
}

mod forgejo_admin;
mod forgejo_tokens;

#[test]
fn setup_failure_round_trips_each_step_and_none() {
    let limits = fixtures::limits();
    for at in [
        None,
        Some(v1::FailedStep::Fetch),
        Some(v1::FailedStep::Prepare),
        Some(v1::FailedStep::Run),
        Some(v1::FailedStep::Connect),
    ] {
        let value = v1::SetUpFailed { why: b"stopped".as_slice().into(), at };
        let mut writer =
            skein_lib::Writer::new(usize::try_from(value.measure(&v1::CEILINGS).expect("within ceilings")).unwrap());
        value.write(&v1::CEILINGS, &mut writer).unwrap();
        let bytes = writer.finish();
        let mut reader = Reader::new(&bytes);
        assert_eq!(v1::SetUpFailed::decode(&limits, &mut reader).unwrap(), value);
        assert!(reader.is_empty());
    }
}

#[test]
fn admin_rows_round_trip_the_form_stop_and_first_label() {
    let limits = v1::CEILINGS;
    let mut stops = List::with_capacity(13);
    for stop in [None, Some(v1::AdminStop::NotAdmin), Some(v1::AdminStop::Unmarked), Some(v1::AdminStop::Other)] {
        stops.push(stop).unwrap();
    }
    for stage in [
        v1::SetupStage::Admin,
        v1::SetupStage::Bot,
        v1::SetupStage::Token,
        v1::SetupStage::Org,
        v1::SetupStage::Repository,
        v1::SetupStage::File,
        v1::SetupStage::App,
        v1::SetupStage::Installation,
        v1::SetupStage::State,
    ] {
        stops.push(Some(v1::AdminStop::Refused(v1::AdminRefused { status: 403, stage }))).unwrap();
    }
    for stop in stops.into_boxed() {
        for admin in [false, true] {
            let mut parts = installation_row(0, 0);
            parts.admin = admin;
            parts.ended_stop = stop.clone();
            parts.first = Some(first_with_label(filled(64)).unwrap());
            let row = parts;
            let mut writer =
                skein_lib::Writer::new(usize::try_from(row.measure(&v1::CEILINGS).expect("within ceilings")).unwrap());
            row.write(&v1::CEILINGS, &mut writer).unwrap();
            assert_eq!(v1::ForgeRow::decode(&limits, &mut Reader::new(&writer.finish())), Ok(row));
        }
    }
}
fn first_with_label(label: Box<[u8]>) -> Result<v1::FirstRepository, v1::Problem> {
    {
        let value = v1::FirstRepository {
            playground: true,
            sample: false,
            org: b"work".as_slice().into(),
            repository: b"hello".as_slice().into(),
            state: v1::FirstState::Making,
            label,
        };
        match value.encode(&v1::CEILINGS) {
            Ok(_) => Ok(value),
            Err(problem) => Err(problem),
        }
    }
}
#[test]
fn first_label_accepts_64_bytes_and_refuses_one_more() {
    first_with_label(filled(64)).unwrap();
    assert_eq!(
        first_with_label(filled(65)),
        Err(v1::Problem { path: v1::paths::FIRST_REPOSITORY_LABEL, reason: skein_codec::Reason::Bound })
    );
}

#[test]
fn landing_panels_round_trip_smallest_and_full_fixed_values() {
    for (bytes, full) in [
        (fixed_value("record_landing_panel_smallest.bin"), false),
        (fixed_value("record_landing_panel_full.bin"), true),
    ] {
        let panel = crate::decode_landing_panel(bytes, &v1::CEILINGS).expect("landing fixed-rule value");
        assert_eq!(crate::landing_panel(&panel).as_ref(), bytes);
        assert_eq!(panel.waits.is_some(), full);
        if let Some(wait) = &panel.waits {
            assert!(wait.change.is_some() && wait.gate.is_some() && wait.run.is_some() && wait.landing.is_some());
        }
        assert_eq!(crate::decode_landing_panel(&fixtures::trailing(bytes), &v1::CEILINGS), None);
    }
}
#[test]
fn landings_panels_round_trip_smallest_and_full_fixed_values() {
    for (bytes, full) in [
        (fixed_value("record_landings_panel_smallest.bin"), false),
        (fixed_value("record_landings_panel_full.bin"), true),
    ] {
        let panel = crate::decode_landings_panel(bytes, &v1::CEILINGS).expect("landings fixed-rule value");
        assert_eq!(crate::landings_panel(&panel).as_ref(), bytes);
        assert_eq!(panel.now != 0, full);
        assert_eq!(panel.turn_since.is_some(), full);
        if !panel.landings.is_empty() {
            assert!(panel.turn_since.is_some());
            let line = panel.landings.get(0).unwrap();
            assert!(line.step.is_some() && line.last_event.is_some());
        }
        assert_eq!(crate::decode_landings_panel(&fixtures::trailing(bytes), &v1::CEILINGS), None);
    }
}
#[test]
fn landing_watches_round_trip_without_trailing_bytes() {
    let limits = fixtures::limits();
    for watch in [
        v1::Watch::Landing(v1::LandingSubject { task: 61 }),
        v1::Watch::Landings(v1::LandingsSubject { project: 1, ended: true }),
    ] {
        let watching = v1::Watching { watch };
        let bytes = crate::watching(&watching);
        assert_eq!(crate::decode_watching(&bytes, &limits), Some(watching));
        assert_eq!(crate::decode_watching(&fixtures::trailing(&bytes), &limits), None);
    }
}

#[test]
fn changes_panel_round_trips() {
    for bytes in [fixed_value("record_changes_panel_smallest.bin"), fixed_value("record_changes_panel_full.bin")] {
        let panel = crate::decode_changes_panel(bytes, &v1::CEILINGS).expect("changes fixed-rule value");
        assert_eq!(crate::changes_panel(&panel).as_ref(), bytes);
        assert_eq!(crate::decode_changes_panel(&fixtures::trailing(bytes), &v1::CEILINGS), None);
    }
}

fn empty_changes_panel() -> v1::ChangesPanel {
    v1::ChangesPanel {
        project: 1,
        landing: b"main".as_slice().into(),
        queues: List::with_capacity(0),
        more: 0,
        landed: List::with_capacity(0),
        landed_more: 0,
        landed_default: List::with_capacity(0),
        landed_default_more: 0,
        landed_signoffs: None,
        catching_up: None,
        attending: List::with_capacity(0),
        attending_more: 0,
    }
}

fn attending_panel() -> v1::ChangesPanel {
    let mut panel = crate::decode_changes_panel(fixed_value("record_changes_panel_smallest.bin"), &v1::CEILINGS)
        .expect("smallest changes panel");
    panel.attending = List::with_capacity(2);
    for (task, since, attention) in [
        (17, 20, v1::Attention::ForgeHeld(v1::AttentionForgeHeld { since: 20, hold: v1::Hold::Repairs })),
        (18, 40, v1::Attention::Repairing(v1::AttentionRepairing { why: v1::Reason::Ci })),
    ] {
        panel
            .attending
            .push(v1::ChangesAttending { task, title: b"Draft".as_slice().into(), since, attention })
            .unwrap();
    }
    panel.attending_more = 3;
    panel
}

#[test]
fn changes_attending_round_trips() {
    let panel = attending_panel();
    assert_eq!(crate::decode_changes_panel(&crate::changes_panel(&panel), &v1::CEILINGS), Some(panel));
}

#[test]
fn changes_landed_default_has_an_independent_wire_bound() {
    let mut panel = attending_panel();
    let count = 256;
    let mut rows = List::with_capacity(count + 1);
    for task in 0..count {
        rows.push(v1::ChangesLanded {
            work: None,
            signed: List::with_capacity(0),
            task: u64::from(task),
            title: b"Landed into main".as_slice().into(),
            at: u64::from(task),
            commit: [7; 32],
            default_branch: true,
            goal: None,
            chat: None,
            milestone: None,
        })
        .unwrap();
    }
    panel.landed_default = rows;
    let bytes = crate::changes_panel(&panel);
    let bounds = v1::Limits { changes_panel_landed: 16, changes_panel_queues: 16, ..v1::CEILINGS };
    assert_eq!(crate::decode_changes_panel(&bytes, &bounds), Some(panel.clone()));
    let smaller = v1::Limits { changes_panel_landed_default: count - 1, ..bounds };
    let refusal = v1::paths::CHANGES_PANEL_LANDED_DEFAULT.problem(skein_codec::Reason::Bound);
    assert_eq!(v1::ChangesPanel::decode(&smaller, &mut Reader::new(&bytes)), Err(refusal));
    let extra = panel.landed_default.last().unwrap().clone();
    panel.landed_default.push(extra).unwrap();
    assert_eq!(panel.measure(&bounds), Err(refusal));
}

#[test]
fn changes_signoff_history_bounds_both_rows_and_signers() {
    // Client forge records, 9: the general landed cap and eight signing parties per change.
    const ROWS: u32 = 32;
    const SIGNERS: u32 = 8;
    let mut panel = empty_changes_panel();
    let mut rows = List::with_capacity(ROWS + 1);
    for task in 0..ROWS {
        let mut signed = List::with_capacity(SIGNERS + 1);
        for party in 1..=SIGNERS {
            signed.push(u64::from(party)).unwrap();
        }
        rows.push(v1::ChangesSignOff { task: u64::from(task), at: u64::from(task), signed }).unwrap();
    }
    panel.landed_signoffs = Some(v1::ChangesSignOffHistory { rows, more: 1 });
    let bytes = crate::changes_panel(&panel);
    assert_eq!(crate::decode_changes_panel(&bytes, &v1::CEILINGS), Some(panel.clone()));
    for (limits, path) in [
        (
            v1::Limits { changes_sign_off_history_rows: ROWS - 1, ..v1::CEILINGS },
            v1::paths::CHANGES_SIGN_OFF_HISTORY_ROWS,
        ),
        (v1::Limits { changes_sign_off_signed: SIGNERS - 1, ..v1::CEILINGS }, v1::paths::CHANGES_SIGN_OFF_SIGNED),
    ] {
        assert_eq!(
            v1::ChangesPanel::decode(&limits, &mut Reader::new(&bytes)),
            Err(path.problem(skein_codec::Reason::Bound))
        );
    }
    let ceilings =
        v1::Limits { changes_sign_off_history_rows: ROWS + 1, changes_sign_off_signed: SIGNERS + 1, ..v1::CEILINGS };
    let mut too_many_signers = panel.clone();
    let row = too_many_signers.landed_signoffs.as_mut().unwrap().rows.get_mut(0).unwrap();
    row.signed.push(u64::from(SIGNERS + 1)).unwrap();
    assert_eq!(
        too_many_signers.measure(&ceilings),
        Err(v1::paths::CHANGES_SIGN_OFF_SIGNED.problem(skein_codec::Reason::Bound))
    );
    let rows = &mut panel.landed_signoffs.as_mut().unwrap().rows;
    rows.push(v1::ChangesSignOff { task: u64::from(ROWS), at: 0, signed: List::with_capacity(0) }).unwrap();
    assert_eq!(
        panel.measure(&ceilings),
        Err(v1::paths::CHANGES_SIGN_OFF_HISTORY_ROWS.problem(skein_codec::Reason::Bound))
    );
}

fn through_earlier_changes_layout(panel: &v1::ChangesPanel, earlier_source: &[u8]) -> v1::ChangesPanel {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use skein_lib::Buffer;

    let old = schema::parse(earlier_source).unwrap();
    let new = schema::parse(crate::CLIENT_SCHEMA.as_bytes()).unwrap();
    let old_root = old.root(b"ChangesPanel", None).unwrap();
    let new_root = new.root(b"ChangesPanel", None).unwrap();
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).unwrap();
    let mut work = Workspace::new();
    let mut earlier = Buffer::with_capacity(1024);
    let mut current = Buffer::with_capacity(1024);
    assert!(work.fit(&write_old));
    write_old.convert(&crate::changes_panel(panel), &mut earlier, &mut work).unwrap();
    assert!(work.fit(&read_old));
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    crate::decode_changes_panel(current.as_slice(), &v1::CEILINGS).unwrap()
}

fn changes_batch(count: u32) -> v1::ChangesPanel {
    const FIRST: u64 = 101;
    let mut batch = List::with_capacity(count);
    for index in 0..count {
        batch
            .push(v1::ChangesQueued {
                task: FIRST + 1 + u64::from(index),
                title: b"A batch member".as_slice().into(),
                ready_since: 10,
                checks_since: None,
                goal: None,
                chat: None,
                milestone: None,
            })
            .unwrap();
    }
    let mut panel = empty_changes_panel();
    panel.queues = List::from_boxed(Box::new([v1::ChangesQueue {
        repository: b"owner/repo".as_slice().into(),
        branch: b"main".as_slice().into(),
        red: false,
        changes: List::with_capacity(0),
        way: v1::Way::Turn,
        in_flight: Some(v1::TrainLanding {
            task: 61,
            member: FIRST,
            round: 1,
            step: v1::LandingStep::Proving,
            title: b"Head of the batch".as_slice().into(),
            ready_since: 8,
            probe: None,
            goal: None,
            chat: None,
            milestone: None,
            members: u16::try_from(count.checked_add(1).unwrap()).unwrap(),
            since: 20,
        }),
        waiting: 0,
        home: true,
        batch,
    }]));
    panel
}

#[test]
fn an_earlier_changes_layout_defaults_the_batch_to_empty() {
    let (prefix, field) = crate::CLIENT_SCHEMA.split_once(" batch: list 32 ChangesQueued").unwrap();
    let (_, suffix) = field.split_once(" }").unwrap();
    let old_source = skein_lib::bytes::concat(&[prefix.as_bytes(), b" }", suffix.as_bytes()]);
    let mut panel = changes_batch(1);
    let converted = through_earlier_changes_layout(&panel, &old_source);
    panel.queues.get_mut(0).unwrap().batch.clear();
    assert_eq!(converted, panel);
}

#[test]
fn the_wire_accepts_thirty_two_batch_rows_but_no_more() {
    const ROWS: u32 = 32; // ChangesQueue's per-landing wire bound.
    let panel = changes_batch(ROWS);
    let bytes = crate::changes_panel(&panel);
    assert_eq!(crate::decode_changes_panel(&bytes, &v1::CEILINGS), Some(panel));
    let refusal = v1::paths::CHANGES_QUEUE_BATCH.problem(skein_codec::Reason::Bound);
    let smaller = v1::Limits { changes_queue_batch: ROWS - 1, ..v1::CEILINGS };
    assert_eq!(v1::ChangesPanel::decode(&smaller, &mut Reader::new(&bytes)), Err(refusal));
    let larger = v1::Limits { changes_queue_batch: ROWS + 1, ..v1::CEILINGS };
    assert_eq!(changes_batch(ROWS + 1).measure(&larger), Err(refusal));
}

#[test]
fn earlier_changes_panel_defaults_attending() {
    let old_source = crate::CLIENT_SCHEMA.replacen("landed_default: list 256", "landed_default: list 32", 1);
    let (prefix, fields) = old_source.split_once(" attending: list 32 ChangesAttending").unwrap();
    let (_, suffix) = fields.split_once(" }").unwrap();
    let old_source = skein_lib::bytes::concat(&[prefix.as_bytes(), b" }", suffix.as_bytes()]);
    let mut panel = attending_panel();
    let converted = through_earlier_changes_layout(&panel, &old_source);
    panel.attending = List::with_capacity(0);
    panel.attending_more = 0;
    assert_eq!(converted, panel);
}

#[test]
fn earlier_changes_layout_keeps_legacy_signoffs_and_defaults_the_history() {
    const TASK: u64 = 12;
    const SIGNER: u64 = 7;
    let old_source = crate::CLIENT_SCHEMA.replacen("landed_default: list 256", "landed_default: list 32", 1);
    let (prefix, field) = old_source.split_once(" landed_signoffs: ").unwrap();
    let (_, suffix) = field.split_once(" }").unwrap();
    let old_source = skein_lib::bytes::concat(&[prefix.as_bytes(), b" }", suffix.as_bytes()]);
    let mut panel = empty_changes_panel();
    panel.landed_default = List::from_boxed(Box::new([v1::ChangesLanded {
        work: None,
        task: TASK,
        title: b"Landed into main".as_slice().into(),
        at: 10,
        commit: [3; 32],
        default_branch: true,
        signed: List::from_boxed(Box::new([v1::ChangesSigned { name: None, party: SIGNER, head: [2; 32], at: 5 }])),
        goal: None,
        chat: None,
        milestone: None,
    }]));
    panel.landed_default_more = 1;
    panel.landed_signoffs = Some(v1::ChangesSignOffHistory { rows: List::with_capacity(0), more: 0 });
    let converted = through_earlier_changes_layout(&panel, &old_source);
    panel.landed_signoffs = None;
    assert_eq!(converted, panel);
}

#[test]
fn an_earlier_changes_layout_defaults_the_landed_work() {
    let before = crate::CLIENT_SCHEMA.replacen(" work: option WorkLanding = none", "", 1);
    let mut panel = empty_changes_panel();
    let mut row = v1::ChangesLanded {
        work: Some(v1::WorkLanding {
            piece: v1::ChangeFrom { task: 3, title: b"A piece".as_slice().into() },
            inside: Some(v1::ChangeFrom { task: 2, title: b"Containing piece".as_slice().into() }),
        }),
        task: 4,
        title: b"Pull title".as_slice().into(),
        at: 10,
        commit: [3; 32],
        default_branch: true,
        signed: List::with_capacity(0),
        goal: None,
        chat: None,
        milestone: None,
    };
    panel.landed_default = List::from_boxed(Box::new([row.clone()]));
    let converted = through_earlier_changes_layout(&panel, before.as_bytes());
    row.work = None;
    panel.landed_default = List::from_boxed(Box::new([row]));
    assert_eq!(converted, panel);
}

#[test]
fn classes_items_round_trip_and_the_earlier_layout_defaults_the_act() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use skein_lib::Buffer;

    let item = v1::ClassItem {
        subject: v1::ClassSubject::Kind(v1::ReachKindOf { kind: v1::ReachKind::Findings }),
        words: b"routine".as_slice().into(),
        class: v1::ReachClass::Decide,
        act: Some(v1::ClassAct::Repair),
    };
    let mut items = List::with_capacity(2);
    items.push(item.clone()).unwrap();
    items.push(v1::ClassItem { act: None, ..item }).unwrap();
    let mut classes = v1::ProjectClasses { items, sets: List::with_capacity(0) };
    let encoded = classes.encode(&v1::CEILINGS).unwrap();
    assert_eq!(v1::ProjectClasses::decode(&v1::CEILINGS, &mut Reader::new(&encoded)), Ok(classes.clone()));

    let source = crate::CLIENT_SCHEMA;
    let (prefix, field) = source.split_once(" class: ReachClass act:").unwrap();
    let (_, suffix) = field.split_once(" }").unwrap();
    let previous = skein_lib::bytes::concat(&[prefix.as_bytes(), b" class: ReachClass }", suffix.as_bytes()]);
    let old = schema::parse(&previous).unwrap();
    let new = schema::parse(source.as_bytes()).unwrap();
    let old_root = old.root(b"ProjectClasses", None).unwrap();
    let new_root = new.root(b"ProjectClasses", None).unwrap();
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("act defaults to none");
    let mut work = Workspace::new();
    let mut earlier = Buffer::with_capacity(1024);
    let mut current = Buffer::with_capacity(1024);
    assert!(work.fit(&write_old));
    write_old.convert(&encoded, &mut earlier, &mut work).unwrap();
    assert!(work.fit(&read_old));
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    classes.items.get_mut(0).unwrap().act = None;
    assert_eq!(v1::ProjectClasses::decode(&v1::CEILINGS, &mut Reader::new(current.as_slice())), Ok(classes));
}

#[test]
fn copy_subject_round_trips() {
    let watch = v1::Watching { watch: v1::Watch::Copy(v1::CopySubject { task: 41 }) };
    let bytes = crate::watching(&watch);
    assert_eq!(crate::decode_watching(&bytes, &v1::CEILINGS), Some(watch));
    assert_eq!(crate::decode_watching(&fixtures::trailing(&bytes), &v1::CEILINGS), None);
}

#[test]
fn ways_panel_round_trips() {
    let limits = fixtures::limits();
    let subject = v1::WaysSubject { project: 1 };
    let watch = v1::Watching { watch: v1::Watch::Ways(subject) };
    let bytes = crate::watching(&watch);
    assert_eq!(crate::decode_watching(&bytes, &limits), Some(watch));
    assert_eq!(crate::decode_watching(&fixtures::trailing(&bytes), &limits), None);
    for bytes in [fixed_value("record_ways_panel_smallest.bin"), fixed_value("record_ways_panel_full.bin")] {
        let record = crate::decode_ways_panel(bytes, &v1::CEILINGS).expect("ways_panel fixed-rule value");
        assert_eq!(crate::ways_panel(&record).as_ref(), bytes);
        assert_eq!(crate::decode_ways_panel(&fixtures::trailing(bytes), &v1::CEILINGS), None);
    }
}

#[test]
fn a_ways_panel_at_the_previous_layout_drops_presets_and_current() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use skein_lib::{Buffer, bytes::concat};

    const TOMBSTONES: &str = "dropped ways: list 4 StockWay = [] dropped current: option u32 = none";
    const OLD_FIELDS: &str = "ways: list 4 StockWay current: option u32";
    const PROJECT_END: usize = 6; // u16 version, u32 project.
    let source = crate::CLIENT_SCHEMA;
    assert!(source.contains(TOMBSTONES));
    let previous = source.replace(TOMBSTONES, OLD_FIELDS);
    let old = schema::parse(previous.as_bytes()).unwrap();
    let new = schema::parse(source.as_bytes()).unwrap();
    let old_root = old.root(b"WaysPanel", None).unwrap();
    let new_root = new.root(b"WaysPanel", None).unwrap();

    let limits = v1::CEILINGS;
    let panel = crate::decode_ways_panel(fixed_value("record_ways_panel_full.bin"), &limits).unwrap();
    let bytes = crate::ways_panel(&panel);
    let (project, rest) = bytes.split_at_checked(PROJECT_END).expect("version and project prefix");
    let preset = v1::StockWay {
        name: b"You approve".as_slice().into(),
        headline: b"You approve every change".as_slice().into(),
        line: b"An agent makes each change; you approve it.".as_slice().into(),
        path: panel.own.clone(),
        delegation: false,
        items: List::from_boxed(Box::new([v1::ProposalItem {
            kind: 2,
            scope: panel.project,
            number: 1,
            edit: v1::SettingEdit::Removed,
        }])),
        roles: List::with_capacity(0),
    };
    let old_bytes =
        concat(&[project, &1_u32.to_be_bytes(), &preset.encode(&limits).unwrap(), &[1], &0_u32.to_be_bytes(), rest]);
    let room = u32::try_from(old_bytes.len()).unwrap();
    let mut converted = Buffer::with_capacity(room);
    let mut work = Workspace::new();
    let read = Plan::derive(&old, old_root, &[], &new, new_root, &[]).unwrap();
    assert!(work.fit(&read));
    read.convert(&old_bytes, &mut converted, &mut work).unwrap();
    assert_eq!(crate::decode_ways_panel(converted.as_slice(), &limits), Some(panel));

    let write = Plan::between(Mode::Keep, &new, new_root, &[], &old, old_root, &[]).unwrap();
    assert!(work.fit(&write));
    let mut defaults = Buffer::with_capacity(room);
    write.convert(converted.as_slice(), &mut defaults, &mut work).unwrap();
    assert_eq!(defaults.as_slice(), concat(&[project, &0_u32.to_be_bytes(), &[0], rest]).as_ref());
}

#[test]
fn ways_panel_round_trips_offered_paths_and_defaults_missing_rows() {
    let limits = fixtures::limits();
    let mut panel =
        crate::decode_ways_panel(fixed_value("record_ways_panel_smallest.bin"), &limits).expect("an empty ways panel");
    panel.offered = List::from_boxed(Box::new([
        v1::WayRow {
            name: b"hand-it-over".as_slice().into(),
            headline: b"Hand it over".as_slice().into(),
            line: Some(b"Describe a change".as_slice().into()),
            exit: Some(v1::ExitKind::Delegate),
            takes: List::from_boxed(Box::new([v1::ExitTake::Words, v1::ExitTake::Documents])),
            path: Some(panel.own.clone()),
            faults: List::with_capacity(0),
        },
        v1::WayRow {
            name: b"direct".as_slice().into(),
            headline: b"Start directly".as_slice().into(),
            line: None,
            exit: None,
            takes: List::with_capacity(0),
            path: None,
            faults: List::with_capacity(0),
        },
    ]));
    let bytes = crate::ways_panel(&panel);
    assert_eq!(crate::decode_ways_panel(&bytes, &limits), Some(panel.clone()));

    let current = through_earlier_layout(b"WaysPanel", &bytes, " offered: list 64 WayRow");
    panel.offered = List::with_capacity(0);
    assert_eq!(crate::decode_ways_panel(&current, &limits), Some(panel));
}

#[test]
fn ways_panel_round_trips_gallery_and_defaults_missing_gallery() {
    let limits = v1::CEILINGS;
    let mut panel = crate::decode_ways_panel(fixed_value("record_ways_panel_smallest.bin"), &limits).unwrap();
    let bytes = fixed_value("record_gallery_row_full.bin");
    let mut row = v1::GalleryRow::decode(&limits, &mut Reader::new(bytes)).unwrap();
    row.path = Some(panel.own.clone());
    panel.gallery = List::from_boxed(Box::new([row]));
    let bytes = crate::ways_panel(&panel);
    assert_eq!(crate::decode_ways_panel(&bytes, &limits), Some(panel.clone()));

    let current = through_earlier_layout(b"WaysPanel", &bytes, " gallery: list 32 GalleryRow");
    panel.gallery = List::with_capacity(0);
    assert_eq!(crate::decode_ways_panel(&current, &limits), Some(panel));
}

#[test]
fn ways_panel_round_trips_written_change_and_defaults_the_previous_layout() {
    let limits = v1::CEILINGS;
    let mut panel = crate::decode_ways_panel(fixed_value("record_ways_panel_smallest.bin"), &limits).unwrap();
    panel.writing = Some(v1::WaysWriting { task: 71, title: b"Change how work runs".as_slice().into() });
    panel.own_ways = true;
    let bytes = crate::ways_panel(&panel);
    assert_eq!(crate::decode_ways_panel(&bytes, &limits), Some(panel.clone()));

    let current = through_earlier_layout(b"WaysPanel", &bytes, " writing: option WaysWriting");
    panel.writing = None;
    panel.own_ways = false;
    assert_eq!(crate::decode_ways_panel(&current, &limits), Some(panel));
}

const WRITTEN_DEFAULT_FIELD: &str = " written_default: option WrittenDefault = none";

#[test]
fn a_ways_panel_distinguishes_a_missing_field_from_no_key() {
    let limits = v1::CEILINGS;
    let mut panel = crate::decode_ways_panel(fixed_value("record_ways_panel_smallest.bin"), &limits).unwrap();
    for key in [Some(Box::from(b"milestone".as_slice())), None] {
        let written_default = Some(v1::WrittenDefault { key });
        panel.written_default = written_default.clone();
        let bytes = crate::ways_panel(&panel);
        assert_eq!(crate::decode_ways_panel(&bytes, &limits).unwrap().written_default, written_default);
        let converted = through_earlier_layout(b"WaysPanel", &bytes, WRITTEN_DEFAULT_FIELD);
        assert_eq!(crate::decode_ways_panel(&converted, &limits).unwrap().written_default, None);
    }
}

#[test]
fn a_ways_panel_round_trips_classes_and_defaults_an_earlier_layout() {
    let limits = v1::CEILINGS;
    let mut panel = crate::decode_ways_panel(fixed_value("record_ways_panel_smallest.bin"), &limits).unwrap();
    panel.classes = Some(v1::ProjectClasses {
        items: List::from_boxed(Box::new([v1::ClassItem {
            subject: v1::ClassSubject::Kind(v1::ReachKindOf { kind: v1::ReachKind::Dependency }),
            words: Box::default(),
            class: v1::ReachClass::Decide,
            act: None,
        }])),
        sets: List::with_capacity(0),
    });
    let bytes = crate::ways_panel(&panel);
    assert_eq!(crate::decode_ways_panel(&bytes, &limits), Some(panel.clone()));
    let decoded = through_earlier_layout(b"WaysPanel", &bytes, " classes: option ProjectClasses = none");
    panel.classes = None;
    assert_eq!(crate::decode_ways_panel(&decoded, &limits), Some(panel));
}

// The stock fields' bounds (temper/docs/design/client/forge/records-stock.md, 1).
const STOCK_COMMIT_BYTES: usize = 64;
const STOCK_WORDS_BYTES: usize = 1024;

#[test]
fn approvals_round_trip_stock_at_its_bound_and_default_earlier_stock() {
    const PROJECTS: u32 = 8; // Approvals.stock's list bound.
    let mut stock = List::with_capacity(PROJECTS);
    for project in 1..=PROJECTS {
        stock
            .push(v1::StockNeed {
                project,
                commit: Box::new([b'a'; STOCK_COMMIT_BYTES]),
                words: Box::new([b'w'; STOCK_WORDS_BYTES]),
                since: u64::MAX,
            })
            .unwrap();
    }
    let mut document = v1::Approvals {
        rows: List::with_capacity(0),
        more: 0,
        follows: List::with_capacity(0),
        stock,
        role_files: List::with_capacity(0),
    };
    let bytes = crate::approvals(&document);
    assert_eq!(crate::decode_approvals(&bytes, &v1::CEILINGS), Some(document.clone()));

    let converted = through_layout_before_stock(b"Approvals", &bytes);
    document.stock = List::with_capacity(0);
    assert_eq!(crate::decode_approvals(&converted, &v1::CEILINGS), Some(document));
}

#[test]
fn approvals_round_trip_role_files_and_default_earlier_notices() {
    // The Approvals.role_files wire bound holds entries and files of one revision.
    const NOTICES: u32 = 128;
    // .temper/roles/ + a 32-byte role name + .toml.
    const ROLE_PATH_BYTES: usize = 51;
    let mut role_files = List::with_capacity(NOTICES);
    for since in 0..u64::from(NOTICES) {
        role_files
            .push(v1::RoleFileNeed {
                project: 7,
                path: Box::new([b'r'; ROLE_PATH_BYTES]),
                act: v1::RoleFileAct::Change,
                commit: Box::new([b'a'; STOCK_COMMIT_BYTES]),
                words: Box::new([b'w'; STOCK_WORDS_BYTES]),
                since,
            })
            .unwrap();
    }
    let mut document = v1::Approvals {
        rows: List::with_capacity(0),
        more: 0,
        follows: List::with_capacity(0),
        stock: List::with_capacity(0),
        role_files,
    };
    let bytes = crate::approvals(&document);
    assert_eq!(crate::decode_approvals(&bytes, &v1::CEILINGS), Some(document.clone()));

    let converted = through_earlier_layout(b"Approvals", &bytes, " role_files: list 128 RoleFileNeed = []");
    document.role_files = List::with_capacity(0);
    assert_eq!(crate::decode_approvals(&converted, &v1::CEILINGS), Some(document));
}

#[test]
fn ways_panel_round_trips_stock_and_defaults_earlier_stock() {
    let limits = v1::CEILINGS;
    let mut panel = crate::decode_ways_panel(fixed_value("record_ways_panel_smallest.bin"), &limits).unwrap();
    panel.stock = Some(stock_file_refusal(b'a', b'h'));
    panel.files = List::from_boxed(Box::new([file_not_taken()]));
    let bytes = crate::ways_panel(&panel);
    assert_eq!(crate::decode_ways_panel(&bytes, &limits), Some(panel.clone()));

    let converted = through_layout_before_stock(b"WaysPanel", &bytes);
    panel.stock = None;
    panel.files.get_mut(0).unwrap().not_taken = None;
    assert_eq!(crate::decode_ways_panel(&converted, &limits), Some(panel));
}

#[test]
fn setting_answer_round_trips_and_defaults_stock_and_inactive_projects() {
    let limits = v1::CEILINGS;
    let mut answer = v1::SettingAnswer {
        value: Some(Box::new([6, 0, 0, 0])),
        revision: Some(11),
        files: List::from_boxed(Box::new([file_not_taken()])),
        areas_from: None,
        combine_from: None,
        stock: Some(stock_file_refusal(b'a', b'h')),
        inactive: List::from_boxed(Box::new([2, 4])),
    };
    let bytes = crate::setting_answer(&answer);
    assert_eq!(crate::decode_setting_answer(&bytes, &limits), Some(answer.clone()));

    let converted = through_earlier_layout(b"SettingAnswer", &bytes, " inactive: list 256 u32 = []");
    answer.inactive = List::with_capacity(0);
    assert_eq!(crate::decode_setting_answer(&converted, &limits), Some(answer.clone()));

    let converted = through_layout_before_stock(b"SettingAnswer", &crate::setting_answer(&answer));
    answer.stock = None;
    answer.files.get_mut(0).unwrap().not_taken = None;
    assert_eq!(crate::decode_setting_answer(&converted, &limits), Some(answer));
}

#[test]
fn repository_file_round_trips_not_taken_and_defaults_earlier_not_taken() {
    let limits = v1::CEILINGS;
    let mut file = file_not_taken();
    let bytes = file.encode(&limits).unwrap();
    assert_eq!(v1::RepositoryFile::decode(&limits, &mut Reader::new(&bytes)), Ok(file.clone()));

    let converted = through_layout_before_stock(b"RepositoryFile", &bytes);
    file.not_taken = None;
    assert_eq!(v1::RepositoryFile::decode(&limits, &mut Reader::new(&converted)), Ok(file));
}

fn file_not_taken() -> v1::RepositoryFile {
    v1::RepositoryFile {
        forge: 1,
        repository: 7,
        name: b"acme/shop".as_slice().into(),
        stored: v1::FileState::Held(v1::FileRevision { number: 2, commit: Box::new([b'b'; STOCK_COMMIT_BYTES]) }),
        taken: None,
        refused: Some(v1::FileRefusal {
            commit: Some(Box::new([b'c'; STOCK_COMMIT_BYTES])),
            words: b"read failed".as_slice().into(),
        }),
        not_taken: Some(stock_file_refusal(b'b', b'r')),
    }
}

fn stock_file_refusal(hex: u8, words: u8) -> v1::FileRefusal {
    v1::FileRefusal { commit: Some(Box::new([hex; STOCK_COMMIT_BYTES])), words: Box::new([words; STOCK_WORDS_BYTES]) }
}

fn through_layout_before_stock(declaration: &[u8], bytes: &[u8]) -> Box<[u8]> {
    let source = crate::CLIENT_SCHEMA;
    let previous = source
        .replace("record StockNeed { project: u32 commit: text 64 words: text 1024 since: u64 }\n", "")
        .replace(" stock: list 8 StockNeed = []", "")
        .replace(" role_files: list 128 RoleFileNeed = []", "")
        .replace(" stock: option FileRefusal = none", "")
        .replace(" not_taken: option FileRefusal = none", "");
    through_layout(declaration, bytes, previous.as_bytes())
}

fn through_earlier_layout(declaration: &[u8], bytes: &[u8], removed: &str) -> Box<[u8]> {
    let (prefix, field) = crate::CLIENT_SCHEMA.split_once(removed).unwrap();
    let (_, suffix) = field.split_once(" }").unwrap();
    let previous = skein_lib::bytes::concat(&[prefix.as_bytes(), b" }", suffix.as_bytes()]);
    through_layout(declaration, bytes, &previous)
}

fn through_layout(declaration: &[u8], bytes: &[u8], previous: &[u8]) -> Box<[u8]> {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use skein_lib::Buffer;

    let old = schema::parse(previous).unwrap();
    let new = schema::parse(crate::CLIENT_SCHEMA.as_bytes()).unwrap();
    let old_root = old.root(declaration, None).unwrap();
    let new_root = new.root(declaration, None).unwrap();
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).unwrap();
    let mut work = Workspace::new();
    let room = u32::try_from(bytes.len()).unwrap();
    let mut earlier = Buffer::with_capacity(room);
    let mut current = Buffer::with_capacity(room);
    assert!(work.fit(&write_old));
    write_old.convert(bytes, &mut earlier, &mut work).unwrap();
    assert!(work.fit(&read_old));
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    current.as_slice().into()
}

#[test]
fn ways_path_rules_accept_every_bound_and_refuse_one_past() {
    let limits = fixtures::limits();
    let base =
        crate::decode_ways_panel(fixed_value("record_ways_panel_smallest.bin"), &limits).expect("smallest panel");
    // At every bound together, then one past each bound independently.
    for (rows, paths, review, sign_off, lands, note, refused) in [
        (9, 256, 64, 64, 64, 160, None),
        (10, 256, 64, 64, 64, 160, Some(v1::paths::PATH_RULES_ROWS)),
        (9, 257, 64, 64, 64, 160, Some(v1::paths::PATH_RULE_PATHS)),
        (9, 256, 65, 64, 64, 160, Some(v1::paths::PATH_RULE_REVIEW)),
        (9, 256, 64, 65, 64, 160, Some(v1::paths::PATH_RULE_SIGN_OFF)),
        (9, 256, 64, 64, 65, 160, Some(v1::paths::PATH_RULE_LANDS)),
        (9, 256, 64, 64, 64, 161, Some(v1::paths::PATH_RULES_NOTE)),
    ] {
        let row = v1::PathRule {
            paths: fixtures::field_bytes(paths),
            review: fixtures::field_bytes(review),
            sign_off: fixtures::field_bytes(sign_off),
            lands: fixtures::field_bytes(lands),
        };
        let note = fixtures::field_bytes(note);
        let bytes = fixtures::ways_with_unchecked_rules(&base, rows, &row, &note);
        let made = match fixtures::path_rules(&limits, rows, row, note) {
            Ok(rules) => {
                let value = v1::WaysPanel { rules, ..base.clone() };
                match value.encode(&limits) {
                    Ok(_) => Ok(value),
                    Err(problem) => Err(problem),
                }
            }
            Err(problem) => Err(problem),
        };
        match refused {
            None => {
                let panel = made.expect("all rules at their bounds");
                assert_eq!(crate::ways_panel(&panel), bytes);
                assert_eq!(crate::decode_ways_panel(&bytes, &limits), Some(panel));
            }
            Some(path) => {
                let problem = v1::Problem { path, reason: skein_codec::Reason::Bound };
                assert_eq!(made, Err(problem));
                assert_eq!(v1::WaysPanel::decode(&limits, &mut Reader::new(&bytes)), Err(problem));
                assert_eq!(crate::decode_ways_panel(&bytes, &limits), None);
            }
        }
    }
}

#[test]
fn a_ways_batch_read_round_trips_names_defaults_and_text() {
    const PROJECT: u32 = 7;
    let read = v1::WaysBatchRead {
        project: PROJECT,
        offer: List::from_boxed(Box::new([b"hotfix".as_slice().into()])),
        default: Some(b"hotfix".as_slice().into()),
        files: List::from_boxed(Box::new([v1::BatchFile {
            path: b".temper/ways/hotfix.toml".as_slice().into(),
            // File payloads are bytes: the judgement, not the wire, diagnoses bad UTF-8.
            text: Box::new([0xff]),
        }])),
    };
    let record = v1::Reading { read: v1::Read::WaysBatch(read) };
    let bytes = crate::reading(&record);
    assert_eq!(crate::decode_reading(&bytes, &v1::CEILINGS), Some(record));
}

#[test]
fn a_ways_batch_answer_round_trips_rows_faults_and_exits() {
    const PAST: u32 = 1;
    let answer = v1::WaysBatchAnswer {
        ways: List::from_boxed(Box::new([v1::WayRow {
            name: b"hotfix".as_slice().into(),
            headline: Box::default(),
            line: None,
            exit: None,
            takes: List::uncapped(),
            path: None,
            faults: List::from_boxed(Box::new([b".temper/ways/hotfix.toml:2: unknown key `extra`".as_slice().into()])),
        }])),
        faults: List::from_boxed(Box::new([b".temper/ways.toml:2: wrong default".as_slice().into()])),
        past: PAST,
        exits: List::from_boxed(Box::new([v1::ChatExit {
            name: b"hand-it-over".as_slice().into(),
            headline: b"Hand it over".as_slice().into(),
            line: None,
            kind: v1::ExitKind::Delegate,
            takes: List::from_boxed(Box::new([v1::ExitTake::Words, v1::ExitTake::Documents])),
        }])),
    };
    let bytes = answer.encode(&v1::CEILINGS).unwrap();
    assert_eq!(crate::decode_ways_batch_answer(&bytes, &v1::CEILINGS), Some(answer));
}

#[test]
fn view_answer_round_trips() {
    let limits = fixtures::limits();
    let view = v1::ViewRead { project: 1, address: b"way Quick".as_slice().into() };
    let read = v1::Reading { read: v1::Read::View(view) };
    let bytes = crate::reading(&read);
    assert_eq!(crate::decode_reading(&bytes, &limits), Some(read));
    assert_eq!(crate::decode_reading(&fixtures::trailing(&bytes), &limits), None);
    for bytes in [fixed_value("record_view_answer_smallest.bin"), fixed_value("record_view_answer_full.bin")] {
        let record = crate::decode_view_answer(bytes, &v1::CEILINGS).expect("view_answer fixed-rule value");
        assert_eq!(crate::view_answer(&record).as_ref(), bytes);
        assert_eq!(crate::decode_view_answer(&fixtures::trailing(bytes), &v1::CEILINGS), None);
    }
}

fn charter_view_with_line(line: Option<Box<[u8]>>) -> v1::ViewAnswer {
    v1::ViewAnswer {
        view: v1::View::Charter(v1::CharterView {
            charter: 1,
            card: v1::Card {
                who: b"an agent".as_slice().into(),
                name: b"the coder".as_slice().into(),
                facts: List::uncapped(),
                line,
            },
        }),
    }
}

#[test]
fn a_card_line_round_trips_at_its_bound() {
    const LINE_BYTES: usize = 184; // Card.line in client/forge/records.md, 13.
    let line = Box::from([b'x'; LINE_BYTES]);
    let view = charter_view_with_line(Some(line));
    assert_eq!(crate::decode_view_answer(&crate::view_answer(&view), &v1::CEILINGS), Some(view));
}

#[test]
fn an_earlier_card_layout_defaults_to_no_line() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use skein_lib::Buffer;

    const ROOM: u32 = 4096; // Room for the one charter card in either layout.
    let source = crate::CLIENT_SCHEMA;
    let (prefix, suffix) = source.split_once("facts: list 4 Fact line: option text 184 = none").unwrap();
    let previous = skein_lib::bytes::concat(&[prefix.as_bytes(), b"facts: list 4 Fact", suffix.as_bytes()]);
    let old = schema::parse(&previous).unwrap();
    let new = schema::parse(source.as_bytes()).unwrap();
    let old_root = old.root(b"ViewAnswer", None).unwrap();
    let new_root = new.root(b"ViewAnswer", None).unwrap();
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("Card.line defaults to none");
    let mut work = Workspace::new();
    let mut earlier = Buffer::with_capacity(ROOM);
    let mut current = Buffer::with_capacity(ROOM);
    let view = charter_view_with_line(Some(b"Makes the change.".as_slice().into()));
    assert!(work.fit(&write_old));
    write_old.convert(&crate::view_answer(&view), &mut earlier, &mut work).unwrap();
    assert!(work.fit(&read_old));
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    assert_eq!(crate::decode_view_answer(current.as_slice(), &v1::CEILINGS), Some(charter_view_with_line(None)));
}

#[test]
fn project_status_round_trips_and_refuses_trailing_bytes() {
    for bytes in [fixed_value("record_project_status_smallest.bin"), fixed_value("record_project_status_full.bin")] {
        let status = crate::decode_project_status(bytes, &v1::CEILINGS).expect("project status fixed-rule value");
        assert_eq!(crate::project_status(&status).as_ref(), bytes);
        assert_eq!(crate::decode_project_status(&fixtures::trailing(bytes), &v1::CEILINGS), None);
        for (unpaid, main, last_main, seen_main, writing_since, brief_deferred, status_agent) in
            [(false, 0, None, 0, None, true, false), (true, 9, Some(123), 5, Some(456), false, true)]
        {
            let mut parts = status.clone();
            parts.unpaid = unpaid;
            parts.main = main;
            parts.last_main = last_main;
            parts.seen_main = seen_main;
            parts.writing = writing_since.is_some();
            parts.writing_since = writing_since;
            parts.brief_deferred = brief_deferred;
            parts.status_agent = status_agent;
            if let Some(brief) = &mut parts.brief {
                brief.main = 7;
            }
            let status = parts;
            let decoded = crate::decode_project_status(&crate::project_status(&status), &v1::CEILINGS).unwrap();
            assert_eq!(decoded.unpaid, unpaid);
            assert_eq!(decoded, status);
        }
    }
}

#[test]
fn previous_project_status_defaults_the_writing_start_and_deferral() {
    let limits = v1::CEILINGS;
    let mut status = crate::decode_project_status(fixed_value("record_project_status_full.bin"), &limits).unwrap();
    status.writing = true;
    status.writing_since = Some(456);
    status.brief_deferred = true;
    let bytes = crate::project_status(&status);
    let current = through_earlier_layout(b"ProjectStatus", &bytes, " writing_since: option u64");
    status.writing_since = None;
    status.brief_deferred = false;
    status.status_agent = false;
    assert_eq!(crate::decode_project_status(&current, &limits), Some(status));
}

#[test]
fn previous_project_status_defaults_the_status_agent_to_off() {
    let limits = v1::CEILINGS;
    let mut status = crate::decode_project_status(fixed_value("record_project_status_full.bin"), &limits).unwrap();
    status.status_agent = true;
    let bytes = crate::project_status(&status);
    let current = through_earlier_layout(b"ProjectStatus", &bytes, " status_agent:");
    status.status_agent = false;
    assert_eq!(crate::decode_project_status(&current, &limits), Some(status));
}

#[test]
fn watching_changes_round_trips() {
    let limits = fixtures::limits();
    let subject = v1::ChangesSubject { project: 1 };
    let watching = v1::Watching { watch: v1::Watch::Changes(subject) };
    let bytes = crate::watching(&watching);
    assert_eq!(crate::decode_watching(&bytes, &limits), Some(watching));
    assert_eq!(crate::decode_watching(&fixtures::trailing(&bytes), &limits), None);
}

fn kept(forge: u16) -> v1::Making {
    v1::Making::Kept(v1::Kept { forge })
}
fn making_new(forge: v1::ForgeAsk) -> v1::Making {
    v1::Making::New(v1::NewForge { forge })
}
fn managed(host: &[u8], port: u16) -> v1::ForgeAsk {
    v1::ForgeAsk::Managed(v1::ManagedForge {
        git_program: None,
        host: host.into(),
        port,
        tls: Some(filled(255)),
        git: filled(2048),
        web: Some(filled(2048)),
    })
}
fn making_requests(forge: v1::Making) -> [v1::Request; 2] {
    [
        v1::Request::SetUp(v1::SetUp {
            forge: forge.clone(),
            first: v1::SetUpFirst::Empty(v1::FirstEmpty {
                org: b"work".as_slice().into(),
                repository: b"hello".as_slice().into(),
                playground: false,
                sample: false,
            }),
        }),
        v1::Request::Connect(v1::Connect { forge, how: v1::How::ForgejoAdmin(v1::ForgejoAdmin { first: None }) }),
    ]
}
#[test]
fn making_round_trips_kept_and_new() {
    let limits = fixtures::limits();
    for making in [
        kept(u16::MAX),
        making_new(v1::ForgeAsk::Github),
        making_new(v1::ForgeAsk::Owned),
        making_new(managed(&[b'h'; 255], u16::MAX)),
    ] {
        for request in making_requests(making) {
            let record = v1::Requesting { request };
            let bytes = crate::requesting(&record);
            assert_eq!(crate::decode_requesting(&bytes, &limits), Some(record));
            assert_eq!(crate::decode_requesting(&fixtures::trailing(&bytes), &limits), None);
        }
    }
}
#[test]
fn a_managed_forge_with_an_empty_host_is_refused() {
    let limits = fixtures::limits();
    for (host, port) in [(b"".as_slice(), 443), (b"a\0b", 443), (b"a/b", 443), (b"host", 0)] {
        for request in making_requests(making_new(managed(host, port))) {
            let record = v1::Requesting { request };
            assert_eq!(crate::decode_requesting(&crate::requesting(&record), &limits), None);
        }
    }
}
#[test]
fn remove_and_playground_requests_round_trip() {
    let limits = fixtures::limits();
    for request in [
        v1::Request::RemoveForge(v1::RemoveForge { forge: u16::MAX }),
        v1::Request::StartPlayground,
        v1::Request::EndPlayground,
    ] {
        let record = v1::Requesting { request };
        let bytes = crate::requesting(&record);
        assert_eq!(crate::decode_requesting(&bytes, &limits), Some(record));
        assert_eq!(crate::decode_requesting(&fixtures::trailing(&bytes), &limits), None);
    }
    for outcome in [
        v1::Outcome::Removed,
        v1::Outcome::RemoveRefused(v1::RemoveRefused { why: v1::ForgeRefusal::Busy }),
        v1::Outcome::Reset,
        v1::Outcome::EndRefused(v1::EndRefused { why: v1::EndRefusal::NotOffered }),
    ] {
        let answer = v1::Answer { outcome };
        assert_eq!(v1::Answer::decode(&limits, &mut Reader::new(&crate::answer(&answer))), Ok(answer));
    }
    let read = v1::Reading { read: v1::Read::Playground };
    assert_eq!(crate::decode_reading(&crate::reading(&read), &limits), Some(read));
}
#[test]
fn revision_setting_read_appends_after_the_deployment_tag() {
    let limits = fixtures::limits();
    let revision = v1::Read::RevisionSetting(v1::RevisionSettingRead { kind: 1, scope: 2, number: 3, revision: 4 });
    for (read, bytes) in
        [(v1::Read::Deployment, &[3][..]), (revision, &[4, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 4][..])]
    {
        let record = v1::Reading { read };
        let mut expected = skein_lib::Writer::new(bytes.len() + 2);
        expected.put(&u16::try_from(crate::CLIENT_VERSION).unwrap().to_be_bytes()).unwrap();
        expected.put(bytes).unwrap();
        let bytes = expected.finish();
        assert_eq!(crate::reading(&record), bytes);
        assert_eq!(crate::decode_reading(&bytes, &limits), Some(record));
    }
}

#[test]
fn deployment_read_and_answer_round_trip() {
    let limits = fixtures::limits();
    let read = v1::Reading { read: v1::Read::Deployment };
    let bytes = crate::reading(&read);
    assert_eq!(crate::decode_reading(&bytes, &limits), Some(read));
    for (welcome, owned) in [(false, false), (false, true), (true, false), (true, true)] {
        let answer = v1::DeploymentAnswer { push: None, welcome, owned, program_login: None };
        let bytes = crate::deployment_answer(&answer);
        assert_eq!(crate::decode_deployment_answer(&bytes, &limits), Some(answer));
        assert_eq!(crate::decode_deployment_answer(&fixtures::trailing(&bytes), &limits), None);
    }
}

#[test]
fn program_environment_read_and_answer_round_trip() {
    let limits = v1::CEILINGS;
    let read = v1::Reading { read: v1::Read::ProgramEnvironment };
    let bytes = crate::reading(&read);
    assert_eq!(crate::decode_reading(&bytes, &limits), Some(read));
    for words in [b"".as_slice(), b"TEMPER_CONFIG='/config' TEMPER_DATA='/data' TEMPER_CACHE='/cache'"] {
        let answer = v1::ProgramEnvironmentAnswer { environment: words.into() };
        let bytes = crate::program_environment_answer(&answer);
        assert_eq!(crate::decode_program_environment_answer(&bytes, &limits), Some(answer));
        assert_eq!(crate::decode_program_environment_answer(&fixtures::trailing(&bytes), &limits), None);
    }
}

#[test]
fn reading_refuses_the_retired_restart_tag() {
    assert_eq!(crate::decode_reading(&[0, 47, 21], &v1::CEILINGS), None);
}

#[test]
fn guided_playground_answers_bound_tours_steps_panel_and_focus() {
    let limits = v1::CEILINGS;
    let look = List::from_boxed(Box::new([
        v1::TourLook { at: v1::TourPlace::Chat, words: filled(96), label: Some(filled(96)) },
        v1::TourLook { at: v1::TourPlace::Work, words: filled(96), label: Some(filled(96)) },
        v1::TourLook { at: v1::TourPlace::Terminal, words: filled(96), label: Some(filled(96)) },
    ]));
    let step = v1::TourStep {
        title: filled(96),
        words: filled(512),
        points_at: Some(v1::TourPoint::Work),
        when: v1::TourWhen::QuestionAnswered,
        panel: Some(v1::TourPanel {
            title: Some(filled(96)),
            words: filled(512),
            waiting: Some(filled(256)),
            quote: Some(filled(256)),
            look: look.clone(),
            waiting_look: look,
        }),
    };
    let mut steps = List::with_capacity(9);
    for _ in 0..steps.capacity() {
        steps.push(step.clone()).expect("nine tour steps");
    }
    let tour = v1::PlaygroundTour {
        name: filled(64),
        title: filled(96),
        length: filled(48),
        request: filled(256),
        steps,
        started: true,
        reached: Some(v1::TourReached {
            step: 9,
            revision: u32::MAX,
            focus: Some(v1::TourFocus::Work(v1::TourWork { tasks: List::from_boxed(Box::new([1, 2, 3, u64::MAX])) })),
            since: Some(1_800_000_000_123_456_789),
        }),
        chat: Some(u64::MAX - 1),
        work: Some(u64::MAX),
        answered_question: Some(v1::TourQuestion { task: u64::MAX - 1, message: u64::MAX, card: Some(u64::MAX) }),
    };
    let answer = v1::PlaygroundAnswer {
        forge: 1,
        project: Some(2),
        provider: 3,
        owner: filled(16),
        name: filled(16),
        state: v1::PlaygroundState::Running,
        cues: List::with_capacity(0),
        tours: List::from_boxed(Box::new([tour.clone(), tour])),
    };
    let bytes = crate::playground_answer(&answer);
    assert_eq!(crate::decode_playground_answer(&bytes, &limits), Some(answer.clone()));
    let refuses = |lower| {
        let Err(_) = answer.encode(&lower) else { panic!("a tour exceeds the lower encoding limit") };
        assert_eq!(crate::decode_playground_answer(&bytes, &lower), None);
    };
    refuses(v1::Limits { playground_answer_tours: 1, ..limits });
    refuses(v1::Limits { playground_tour_steps: 8, ..limits });
    refuses(v1::Limits { tour_work_tasks: 3, ..limits });
    refuses(v1::Limits { tour_step_words: 511, ..limits });
    refuses(v1::Limits { tour_panel_title_some: 95, ..limits });
    refuses(v1::Limits { tour_panel_words: 511, ..limits });
    refuses(v1::Limits { tour_panel_waiting_some: 255, ..limits });
    refuses(v1::Limits { tour_panel_quote_some: 255, ..limits });
    refuses(v1::Limits { tour_panel_look: 2, ..limits });
    refuses(v1::Limits { tour_panel_waiting_look: 2, ..limits });
    refuses(v1::Limits { tour_look_words: 95, ..limits });
}

#[test]
fn a_guided_playground_answer_at_the_previous_layout_defaults_timeline_fields() {
    let tour = v1::PlaygroundTour {
        name: b"pair".as_slice().into(),
        title: b"Pair".as_slice().into(),
        length: b"Two minutes".as_slice().into(),
        request: b"Snap shapes to a grid while dragging".as_slice().into(),
        steps: List::from_boxed(Box::new([v1::TourStep {
            title: b"Ask for it".as_slice().into(),
            words: b"Send the request.".as_slice().into(),
            points_at: None,
            when: v1::TourWhen::Request,
            panel: None,
        }])),
        started: true,
        reached: Some(v1::TourReached { step: 1, revision: 3, focus: None, since: None }),
        chat: None,
        work: None,
        answered_question: None,
    };
    let expected = v1::PlaygroundAnswer {
        forge: 1,
        project: Some(2),
        provider: 3,
        owner: b"playground".as_slice().into(),
        name: b"whiteboard".as_slice().into(),
        state: v1::PlaygroundState::Running,
        cues: List::with_capacity(0),
        tours: List::from_boxed(Box::new([tour])),
    };
    let previous = crate::CLIENT_SCHEMA
        .replace(" panel: option TourPanel = none", "")
        .replace("focus: option TourFocus since: option u64 = none", "focus: option TourFocus")
        .replace(" chat: option u64 = none work: option u64 = none answered_question: option TourQuestion = none", "")
        .replace("list 9 TourStep", "list 8 TourStep")
        .replace(", question_answered }", " }");
    let mut current = expected.clone();
    let tour = current.tours.get_mut(0).expect("one tour");
    let step = tour.steps.get_mut(0).expect("one step");
    step.panel = Some(v1::TourPanel {
        title: None,
        words: b"Ask in a new chat.".as_slice().into(),
        waiting: None,
        quote: None,
        look: List::with_capacity(0),
        waiting_look: List::with_capacity(0),
    });
    tour.chat = Some(42);
    tour.work = Some(43);
    tour.answered_question = Some(v1::TourQuestion { task: 42, message: 3, card: Some(44) });
    tour.reached.as_mut().unwrap().since = Some(123_456);
    let current = crate::playground_answer(&current);
    let lifted = through_layout(b"PlaygroundAnswer", &current, previous.as_bytes());
    assert_eq!(crate::decode_playground_answer(&lifted, &v1::CEILINGS), Some(expected));
}

#[test]
fn playground_answer_round_trips_at_its_bounds() {
    let limits = fixtures::limits();
    for state in [v1::PlaygroundState::Starting, v1::PlaygroundState::Running, v1::PlaygroundState::Resetting] {
        for project in [None, Some(u32::MAX)] {
            for (count, cue_bytes, field_bytes, accepted) in [
                (0, 1, 0, true),
                (crate::CUES, 256, 16, true),
                (crate::CUES + 1, 1, 16, false),
                (1, 257, 16, false),
                (1, 1, 17, false),
            ] {
                let mut cues = List::with_capacity(count);
                for _ in 0..count {
                    cues.push(filled(cue_bytes)).unwrap();
                }
                let made = {
                    let value = v1::PlaygroundAnswer {
                        tours: List::with_capacity(0),
                        forge: u16::MAX,
                        project,
                        provider: u32::MAX,
                        owner: filled(field_bytes),
                        name: filled(field_bytes),
                        state: state.clone(),
                        cues,
                    };
                    match value.encode(&limits) {
                        Ok(_) => Ok(value),
                        Err(problem) => Err(problem),
                    }
                };
                assert_eq!(made.is_ok(), accepted);
                if let Ok(answer) = made {
                    let bytes = crate::playground_answer(&answer);
                    assert_eq!(crate::decode_playground_answer(&bytes, &limits), Some(answer));
                    assert_eq!(crate::decode_playground_answer(&fixtures::trailing(&bytes), &limits), None);
                }
            }
        }
    }
    // Decode enforces the receiving side's field bounds too.
    for (owner_bytes, name_bytes) in [(17, 16), (16, 17)] {
        let answer = v1::PlaygroundAnswer {
            tours: List::with_capacity(0),
            forge: 1,
            project: None,
            provider: 3,
            owner: filled(owner_bytes),
            name: filled(name_bytes),
            state: v1::PlaygroundState::Starting,
            cues: List::with_capacity(0),
        };
        assert_eq!(crate::decode_playground_answer(&crate::playground_answer(&answer), &limits), None);
    }
    for cue in [b"".as_slice(), &[255]] {
        let mut cues = List::with_capacity(1);
        cues.push(cue.into()).unwrap();
        let made = {
            let value = v1::PlaygroundAnswer {
                tours: List::with_capacity(0),
                forge: 1,
                project: None,
                provider: 3,
                owner: b"work".as_slice().into(),
                name: b"hello".as_slice().into(),
                state: v1::PlaygroundState::Running,
                cues,
            };
            match value.encode(&limits) {
                Ok(_) => Ok(value),
                Err(problem) => Err(problem),
            }
        };
        if let Ok(answer) = made {
            assert_eq!(crate::decode_playground_answer(&crate::playground_answer(&answer), &limits), None);
        } else {
            assert_eq!(cue, &[255]);
        }
    }
}

#[test]
fn managed_git_program_is_optional_bounded_and_nonempty() {
    let limits = fixtures::limits();
    for length in [0_usize, 4096, 4097] {
        let v1::ForgeAsk::Managed(value) = managed(b"host", 80) else { unreachable!() };
        let mut parts = value;
        parts.git_program = Some(filled(length));
        let value = {
            let value = parts;
            match value.encode(&limits) {
                Ok(_) => Ok(value),
                Err(problem) => Err(problem),
            }
        };
        if length > 4096 {
            assert!(value.is_err());
            continue;
        }
        for request in making_requests(making_new(v1::ForgeAsk::Managed(value.unwrap()))) {
            let record = v1::Requesting { request };
            assert_eq!(crate::decode_requesting(&crate::requesting(&record), &limits).is_some(), length != 0);
        }
    }
}

#[test]
fn post_landing_tiers_accept_their_bounds_and_refuse_one_more() {
    let limits = fixtures::limits();
    for (count, bytes) in [(32, 8192), (33, 8192), (32, 8193)] {
        let mut tiers = List::with_capacity(count);
        for _ in 0..count {
            tiers.push(fixtures::field_bytes(bytes)).unwrap();
        }
        let verifying = {
            let value = v1::Verifying { merge: [8; 32], tiers: tiers.clone() };
            match value.encode(&limits) {
                Ok(_) => Ok(value),
                Err(problem) => Err(problem),
            }
        };
        let red = {
            let value = v1::Red { merge: [8; 32], tiers: tiers.clone() };
            match value.encode(&limits) {
                Ok(_) => Ok(value),
                Err(problem) => Err(problem),
            }
        };
        let cleared = {
            let value = v1::Cleared { merge: [8; 32], tiers, uncleared: false };
            match value.encode(&limits) {
                Ok(_) => Ok(value),
                Err(problem) => Err(problem),
            }
        };
        let within = count == 32 && bytes == 8192;
        assert_eq!(verifying.is_ok(), within);
        assert_eq!(red.is_ok(), within);
        assert_eq!(cleared.is_ok(), within);
    }
}

#[test]
fn tier_strings_round_trip_at_the_bound_and_refuse_one_more_byte() {
    for size in [8192_usize, 8193] {
        let mut tiers = List::with_capacity(1);
        let line: Box<[u8]> = if size == 8192 { Box::new([b'x'; 8192]) } else { Box::new([b'x'; 8193]) };
        tiers.push(line).unwrap();
        let value = {
            let value = v1::Red { merge: [3; 32], tiers };
            match value.encode(&v1::CEILINGS) {
                Ok(_) => Ok(value),
                Err(problem) => Err(problem),
            }
        };
        if size == 8192 {
            let value = value.unwrap();
            let mut writer = skein_lib::Writer::new(
                usize::try_from(value.measure(&v1::CEILINGS).expect("within ceilings")).unwrap(),
            );
            value.write(&v1::CEILINGS, &mut writer).unwrap();
            let bytes = writer.finish();
            assert_eq!(v1::Red::decode(&v1::CEILINGS, &mut Reader::new(&bytes)).unwrap(), value);
        } else {
            assert_eq!(value.unwrap_err().reason, skein_codec::Reason::Bound);
        }
    }
}

#[test]
fn settings_reads_and_answers_require_one_complete_bounded_record() {
    use crate::{self as wire, v1 as w};
    for read in [
        w::Read::Setting(w::SettingRead { kind: 2, scope: 7, number: 1 }),
        w::Read::ProposalItems(w::ProposalItemsRead { key: u64::MAX }),
    ] {
        let record = w::Reading { read };
        let bytes = wire::reading(&record);
        assert_eq!(wire::decode_reading(&bytes, &w::CEILINGS), Some(record));
        assert!(wire::decode_reading(&bytes[..bytes.len() - 1], &w::CEILINGS).is_none());
    }
    let record = w::SettingAnswer {
        areas_from: None,
        combine_from: None,
        files: List::with_capacity(0),
        revision: None,
        value: Some(Box::new([6, 0, 0, 0])),
        stock: None,
        inactive: List::with_capacity(0),
    };
    let bytes = wire::setting_answer(&record);
    assert_eq!(wire::decode_setting_answer(&bytes, &w::CEILINGS), Some(record));
    let mut limits = w::CEILINGS;
    limits.setting_answer_value_some = 3;
    assert!(wire::decode_setting_answer(&bytes, &limits).is_none());
    let mut trailing = skein_lib::Writer::new(bytes.len().checked_add(1).unwrap());
    trailing.put(&bytes).unwrap();
    trailing.put(&[0]).unwrap();
    let trailing = trailing.finish();
    assert!(wire::decode_setting_answer(&trailing, &w::CEILINGS).is_none());
    let mut items = List::with_capacity(1);
    items.push(w::ProposalItem { kind: 1, scope: 0, number: 1, edit: w::SettingEdit::Reset }).unwrap();
    let record = w::ProposalItemsAnswer { items, owned_approval: true };
    let bytes = wire::proposal_items_answer(&record);
    assert_eq!(wire::decode_proposal_items_answer(&bytes, &w::CEILINGS), Some(record));
    limits.proposal_items_answer_items = 0;
    assert!(wire::decode_proposal_items_answer(&bytes, &limits).is_none());
    assert!(wire::decode_proposal_items_answer(&bytes[..bytes.len() - 1], &w::CEILINGS).is_none());
    let mut trailing = skein_lib::Writer::new(bytes.len().checked_add(1).unwrap());
    trailing.put(&bytes).unwrap();
    trailing.put(&[0]).unwrap();
    let trailing = trailing.finish();
    assert!(wire::decode_proposal_items_answer(&trailing, &w::CEILINGS).is_none());
}

#[test]
fn repository_makings_round_trip_at_the_bound_and_refuse_one_more() {
    let limits = fixtures::limits();
    let making = v1::RepositoryMaking {
        org: filled(MAKING_FIELD_BYTES),
        name: filled(MAKING_FIELD_BYTES),
        from: v1::MakeFrom::Copy(v1::MakeCopy { address: filled(COPY_ADDRESS_BYTES) }),
        into: Some(v1::MakeInto { project: u32::MAX, home: true }),
        state: v1::MakingState::Made(v1::MakingMade { id: u64::MAX, branch: filled(MAKING_FIELD_BYTES) }),
    };
    for (count, accepted) in [(crate::MAKINGS, true), (crate::MAKINGS + 1, false)] {
        let mut parts = installation_row(0, 0);
        parts.makings = List::with_capacity(count);
        for _ in 0..count {
            parts.makings.push(making.clone()).unwrap();
        }
        let row = {
            let value = parts;
            match value.encode(&limits) {
                Ok(_) => Ok(value),
                Err(problem) => Err(problem),
            }
        };
        assert_eq!(row.is_ok(), accepted);
        if let Ok(row) = row {
            let mut rows = List::with_capacity(1);
            rows.push(row).unwrap();
            let record =
                v1::Forges { playground_revision: 0, forges: rows, full: List::with_capacity(0), linked: false };
            let encoded = crate::forges(&record);
            assert_eq!(crate::decode_forges(&encoded, &limits), Some(record));
            let mut smaller = limits;
            smaller.forge_row_makings = crate::MAKINGS - 1;
            assert_eq!(crate::decode_forges(&encoded, &smaller), None);
        }
    }
}

#[test]
fn make_repository_names_and_address_take_their_wire_bounds() {
    let limits = fixtures::limits();
    assert_eq!(
        (v1::MakeCopy { address: filled(COPY_ADDRESS_BYTES + 1) }).encode(&limits).unwrap_err(),
        v1::Problem { path: v1::paths::MAKE_COPY_ADDRESS, reason: skein_codec::Reason::Bound }
    );
    for (org_bytes, name_bytes, accepted) in [
        (MAKING_FIELD_BYTES, MAKING_FIELD_BYTES, true),
        (MAKING_FIELD_BYTES + 1, MAKING_FIELD_BYTES, false),
        (MAKING_FIELD_BYTES, MAKING_FIELD_BYTES + 1, false),
    ] {
        // Construct at the schema ceilings to check the receiving side as well.
        let copy = v1::MakeCopy { address: filled(COPY_ADDRESS_BYTES) };
        for from in [v1::MakeFrom::Empty, v1::MakeFrom::Copy(copy)] {
            for into in [None, Some(v1::MakeInto { project: 1, home: true })] {
                let parts = v1::MakeRepository {
                    forge: u16::MAX,
                    org: filled(org_bytes),
                    name: filled(name_bytes),
                    from: from.clone(),
                    into,
                };
                assert_eq!((parts.clone()).encode(&limits).is_ok(), accepted);
                let request = parts;
                let record = v1::Requesting { request: v1::Request::MakeRepository(request) };
                let bytes = crate::requesting(&record);
                assert_eq!(crate::decode_requesting(&bytes, &limits).is_some(), accepted);
            }
        }
    }
}

// fixtures::BOUNDS.field_bytes, and T3's schema bound on MakeCopy.address.
const MAKING_FIELD_BYTES: usize = 16;
const COPY_ADDRESS_BYTES: usize = 512;

#[test]
fn dismiss_and_dismissals_round_trip() {
    let limits = fixtures::limits();
    assert_eq!(crate::DISMISSED, 8192, "client/forge/records.md: a party's fact bound");
    for what in [
        v1::PersonFact::KeepAsking(v1::KeepAsking {
            project: u32::MAX,
            subject: v1::ClassSubject::Set(v1::ReachSet { number: u8::MAX, name: Box::default() }),
            at: u64::MAX,
        }),
        v1::PersonFact::ToBegin(v1::ToBegin { project: u32::MAX }),
        v1::PersonFact::GoalFrom(v1::GoalFrom { project: u32::MAX, chat: u64::MAX, goal: u64::MAX, at: u64::MAX }),
        v1::PersonFact::Ways(v1::WaysKept { project: u32::MAX }),
    ] {
        let dismiss = v1::Dismiss { what: what.clone() };
        let request = v1::Requesting { request: v1::Request::Dismiss(dismiss) };
        assert_eq!(crate::decode_requesting(&crate::requesting(&request), &limits), Some(request));
        let watch = v1::Watching { watch: v1::Watch::Dismissed };
        assert_eq!(crate::decode_watching(&crate::watching(&watch), &limits), Some(watch));
        let answer = v1::Answer { outcome: v1::Outcome::Dismissed };
        assert_eq!(v1::Answer::decode(&limits, &mut Reader::new(&crate::answer(&answer))), Ok(answer));
        for count in [0, crate::DISMISSED, crate::DISMISSED + 1] {
            let mut dismissed = List::with_capacity(count);
            let mut writer = skein_lib::Writer::new(
                6 + usize::try_from(count).unwrap()
                    * usize::try_from(what.measure(&v1::CEILINGS).expect("within ceilings")).unwrap(),
            );
            writer.put(&u16::try_from(crate::CLIENT_VERSION).unwrap().to_be_bytes()).unwrap();
            writer.put(&count.to_be_bytes()).unwrap();
            for _ in 0..count {
                dismissed.push(what.clone()).unwrap();
                what.write(&v1::CEILINGS, &mut writer).unwrap();
            }
            let bytes = writer.finish();
            let made = {
                let value = v1::Dismissals { dismissed };
                match value.encode(&limits) {
                    Ok(_) => Ok(value),
                    Err(problem) => Err(problem),
                }
            };
            if count > crate::DISMISSED {
                assert_eq!(
                    made.unwrap_err(),
                    v1::Problem { path: v1::paths::DISMISSALS_DISMISSED, reason: skein_codec::Reason::Bound }
                );
                assert_eq!(crate::decode_dismissals(&bytes, &limits), None);
            } else {
                let record = made.unwrap();
                assert_eq!(crate::dismissals(&record), bytes);
                assert_eq!(crate::decode_dismissals(&bytes, &limits), Some(record));
                assert_eq!(crate::decode_dismissals(&fixtures::trailing(&bytes), &limits), None);
            }
        }
    }
}

#[test]
fn setup_first_choices_round_trip_in_requests_and_rows() {
    let limits = fixtures::limits();
    assert_eq!(v1::CEILINGS.copy_addresses_addresses, crate::FIRST_COPIES);
    for first in [
        v1::SetUpFirst::Empty(v1::FirstEmpty {
            org: b"work".as_slice().into(),
            repository: b"hello".as_slice().into(),
            playground: true,
            sample: true,
        }),
        v1::SetUpFirst::Copies(v1::CopyAddresses { addresses: List::with_capacity(0) }),
        v1::SetUpFirst::Copies(v1::CopyAddresses {
            addresses: {
                let mut addresses = List::with_capacity(crate::FIRST_COPIES);
                for _ in 0..crate::FIRST_COPIES {
                    addresses.push(skein_lib::bytes::zeroed(crate::source::ADDRESS_BYTES)).unwrap();
                }
                addresses
            },
        }),
        v1::SetUpFirst::Nothing,
    ] {
        let request =
            v1::Requesting { request: v1::Request::SetUp(v1::SetUp { forge: kept(3), first: first.clone() }) };
        assert_eq!(crate::decode_requesting(&crate::requesting(&request), &limits), Some(request));
        let mut row = installation_row(0, 0);
        row.starts_with = match first {
            v1::SetUpFirst::Empty(first) => {
                row.first = Some(v1::FirstRepository {
                    org: first.org,
                    repository: first.repository,
                    playground: first.playground,
                    sample: first.sample,
                    state: v1::FirstState::Making,
                    label: b"temper-host".as_slice().into(),
                });
                v1::StartsWith::Repository
            }
            v1::SetUpFirst::Copies(copies) => v1::StartsWith::Copies(copies),
            v1::SetUpFirst::Nothing => v1::StartsWith::Nothing,
        };
        let mut rows = List::with_capacity(1);
        rows.push(row).unwrap();
        let record = v1::Forges { playground_revision: 0, forges: rows, full: List::with_capacity(0), linked: false };
        assert_eq!(crate::decode_forges(&crate::forges(&record), &limits), Some(record));
    }
}

#[test]
fn dials_round_trip_and_refuse_trailing_bytes() {
    let mut rows = List::with_capacity(3);
    for (project, position) in [(1, v1::ReachDial::HandsOn), (2, v1::ReachDial::AsSet), (3, v1::ReachDial::HandsOff)] {
        rows.push(v1::DialRow { project, position }).unwrap();
    }
    let record = v1::Dials { rows };
    let bytes = crate::dials(&record);
    assert_eq!(crate::decode_dials(&bytes, &v1::CEILINGS), Some(record));
    assert_eq!(crate::decode_dials(&fixtures::trailing(&bytes), &v1::CEILINGS), None);
}

#[test]
fn decisions_round_trip_and_refuse_trailing_bytes() {
    for bytes in [fixed_value("record_decisions_smallest.bin"), fixed_value("record_decisions_full.bin")] {
        let record = crate::decode_decisions(bytes, &v1::CEILINGS).expect("decisions fixed-rule value");
        assert_eq!(crate::decisions(&record).as_ref(), bytes);
        assert_eq!(crate::decode_decisions(&fixtures::trailing(bytes), &v1::CEILINGS), None);
    }
}

#[test]
fn dial_requests_round_trip() {
    let limits = fixtures::limits();
    for position in [v1::ReachDial::HandsOn, v1::ReachDial::AsSet, v1::ReachDial::HandsOff] {
        let value = v1::SetDial { project: u32::MAX, position };
        let request = v1::Requesting { request: v1::Request::SetDial(value) };
        let bytes = crate::requesting(&request);
        assert_eq!(crate::decode_requesting(&bytes, &limits), Some(request));
        assert_eq!(crate::decode_requesting(&fixtures::trailing(&bytes), &limits), None);
    }
    let value = v1::Overturn { project: u32::MAX, number: u32::MAX };
    let request = v1::Requesting { request: v1::Request::Overturn(value) };
    let bytes = crate::requesting(&request);
    assert_eq!(crate::decode_requesting(&bytes, &limits), Some(request));
    assert_eq!(crate::decode_requesting(&fixtures::trailing(&bytes), &limits), None);
}

#[test]
fn dial_watches_and_outcomes_round_trip() {
    let limits = fixtures::limits();
    for watch in [v1::Watch::Dial, v1::Watch::Decided(v1::DecidedSubject { project: u32::MAX })] {
        let watch = v1::Watching { watch };
        let bytes = crate::watching(&watch);
        assert_eq!(crate::decode_watching(&bytes, &limits), Some(watch));
        assert_eq!(crate::decode_watching(&fixtures::trailing(&bytes), &limits), None);
    }
    for outcome in [
        v1::Outcome::Dial,
        v1::Outcome::Overturned,
        v1::Outcome::OverturnRefused(v1::OverturnRefused { reason: v1::OverturnRefusal::Already }),
        v1::Outcome::OverturnRefused(v1::OverturnRefused { reason: v1::OverturnRefusal::Unknown }),
    ] {
        let answer = v1::Answer { outcome };
        assert_eq!(v1::Answer::decode(&limits, &mut Reader::new(&crate::answer(&answer))), Ok(answer));
    }
}

#[test]
fn dials_rows_are_bounded_at_construction_and_decode() {
    let limits = fixtures::limits();
    let row = v1::DialRow { project: u32::MAX, position: v1::ReachDial::HandsOff };
    assert_eq!(v1::CEILINGS.dials_rows, 1024);
    for count in [0, 1024, 1025] {
        let mut rows = List::with_capacity(count);
        let mut writer = skein_lib::Writer::new(
            6 + usize::try_from(count).unwrap()
                * usize::try_from(row.measure(&v1::CEILINGS).expect("within ceilings")).unwrap(),
        );
        writer.put(&u16::try_from(crate::CLIENT_VERSION).unwrap().to_be_bytes()).unwrap();
        writer.put(&count.to_be_bytes()).unwrap();
        for _ in 0..count {
            rows.push(row.clone()).unwrap();
            row.write(&v1::CEILINGS, &mut writer).unwrap();
        }
        let bytes = writer.finish();
        let made = {
            let value = v1::Dials { rows };
            match value.encode(&limits) {
                Ok(_) => Ok(value),
                Err(problem) => Err(problem),
            }
        };
        if count > v1::CEILINGS.dials_rows {
            assert_eq!(
                made.unwrap_err(),
                v1::Problem { path: v1::paths::DIALS_ROWS, reason: skein_codec::Reason::Bound }
            );
            assert_eq!(crate::decode_dials(&bytes, &limits), None);
        } else {
            let record = made.unwrap();
            assert_eq!(crate::dials(&record), bytes);
            assert_eq!(crate::decode_dials(&bytes, &limits), Some(record));
            assert_eq!(crate::decode_dials(&fixtures::trailing(&bytes), &limits), None);
        }
    }
}

fn decision_at_bounds() -> v1::Decision {
    v1::Decision {
        goal: None,
        goal_title: None,
        number: u32::MAX,
        task: u64::MAX,
        at: u64::MAX,
        question: Box::new([b'q'; 400]),
        took: Box::new([b't'; 120]),
        why: Box::new([b'w'; 400]),
        overturned: true,
        reach: v1::Reach {
            kind: v1::ReachKind::Wording,
            class: v1::ReachClass::Decide,
            reason: v1::ReachReason::Kind,
            under: 2,
            sets: 0,
            matched: 0,
            dial: v1::ReachDial::AsSet,
            words: filled(120),
        },
        facts: None,
        answered: None,
    }
}

#[test]
fn a_reach_round_trips_words_and_defaults_at_the_previous_layout() {
    let mut reach = v1::Reach { dial: v1::ReachDial::HandsOn, ..decision_at_bounds().reach };
    let bytes = reach.encode(&v1::CEILINGS).unwrap();
    assert_eq!(v1::Reach::decode(&v1::CEILINGS, &mut Reader::new(&bytes)), Ok(reach.clone()));

    let decoded = through_earlier_layout(b"Reach", &bytes, " words: bytes 120");
    reach.words = Box::default();
    reach.dial = v1::ReachDial::AsSet;
    assert_eq!(v1::Reach::decode(&v1::CEILINGS, &mut Reader::new(&decoded)), Ok(reach));
}

#[test]
fn decision_task_facts_round_trip_at_their_bounds() {
    // temper/docs/design/client/forge/records.md, 6: each chip title fits in 256 bytes.
    const CHIP_TITLE: usize = 256;
    let limits = fixtures::limits();
    let goal_title: Box<[u8]> = Box::new([b'g'; CHIP_TITLE]);
    for (done, goal_title) in [(false, None), (true, Some(goal_title))] {
        let row = v1::Decision {
            goal_title,
            goal: done.then_some(u64::MAX),
            facts: Some(v1::DecidedTask {
                title: Box::new([b't'; CHIP_TITLE]),
                milestone: Some(v1::ChangeFrom { task: u64::MAX, title: Box::new([b'm'; CHIP_TITLE]) }),
                ended: Some(v1::DecidedEnd { at: u64::MAX, done }),
            }),
            ..decision_at_bounds()
        };
        let document = v1::Decisions {
            project: u32::MAX,
            rows: List::from_boxed(Box::new([row])),
            asked: List::with_capacity(0),
            cut: false,
        };
        let bytes = crate::decisions(&document);
        assert_eq!(crate::decode_decisions(&bytes, &limits), Some(document));
    }
}

#[test]
fn decisions_rows_are_bounded_at_construction_and_decode() {
    let limits = fixtures::limits();
    let row = decision_at_bounds();
    for count in [0, 128, 128 + 1] {
        let mut rows = List::with_capacity(count);
        let mut writer = skein_lib::Writer::new(
            15 + usize::try_from(count).unwrap()
                * usize::try_from(row.measure(&v1::CEILINGS).expect("within ceilings")).unwrap(),
        );
        writer.put(&u16::try_from(crate::CLIENT_VERSION).unwrap().to_be_bytes()).unwrap();
        writer.put(&u32::MAX.to_be_bytes()).unwrap();
        writer.put(&count.to_be_bytes()).unwrap();
        for _ in 0..count {
            rows.push(row.clone()).unwrap();
            row.write(&v1::CEILINGS, &mut writer).unwrap();
        }
        writer.put(&0_u32.to_be_bytes()).unwrap();
        writer.put(&[0]).unwrap();
        let bytes = writer.finish();
        let made = {
            let value = v1::Decisions { project: u32::MAX, rows, asked: List::with_capacity(0), cut: false };
            match value.encode(&limits) {
                Ok(_) => Ok(value),
                Err(problem) => Err(problem),
            }
        };
        if count > 128 {
            assert_eq!(
                made.unwrap_err(),
                v1::Problem { path: v1::paths::DECISIONS_ROWS, reason: skein_codec::Reason::Bound }
            );
            assert_eq!(crate::decode_decisions(&bytes, &limits), None);
        } else {
            let record = made.unwrap();
            assert_eq!(crate::decisions(&record), bytes);
            assert_eq!(crate::decode_decisions(&bytes, &limits), Some(record));
            assert_eq!(crate::decode_decisions(&fixtures::trailing(&bytes), &limits), None);
        }
    }
}

// temper/docs/design/domain/trial.md, 6.
#[test]
fn trial_requests_watches_and_outcomes_round_trip() {
    let limits = fixtures::limits();
    for again in [false, true] {
        let request = v1::Requesting { request: v1::Request::TryAccount(v1::TryAccount { account: u32::MAX, again }) };
        let bytes = crate::requesting(&request);
        assert_eq!(crate::decode_requesting(&bytes, &limits), Some(request));
        assert_eq!(crate::decode_requesting(&fixtures::trailing(&bytes), &limits), None);
    }
    let watch = v1::Watching { watch: v1::Watch::Trials };
    let bytes = crate::watching(&watch);
    assert_eq!(crate::decode_watching(&bytes, &limits), Some(watch));
    assert_eq!(crate::decode_watching(&fixtures::trailing(&bytes), &limits), None);
    for outcome in [v1::Outcome::Tried, v1::Outcome::NotTheirs] {
        let answer = v1::Answer { outcome };
        assert_eq!(v1::Answer::decode(&limits, &mut Reader::new(&crate::answer(&answer))), Ok(answer));
    }
}

#[test]
fn trial_rows_round_trip_each_step_state_and_failure() {
    let limits = fixtures::limits();
    let mut states = List::uncapped();
    for state in [
        v1::TrialState::Running,
        v1::TrialState::Answered(v1::TrialAnswered { seconds: u32::MAX }),
        v1::TrialState::Failed(v1::TrialFailed { why: v1::TrialWhy::Refused }),
        v1::TrialState::Failed(v1::TrialFailed { why: v1::TrialWhy::Waited }),
        v1::TrialState::Limited(v1::TrialLimited { reset: Some(u64::MAX) }),
        v1::TrialState::Limited(v1::TrialLimited { reset: None }),
    ] {
        states.push(state).unwrap();
    }
    for class in [
        v1::TrialClass::Transient,
        v1::TrialClass::Permanent,
        v1::TrialClass::Run,
        v1::TrialClass::Agent,
        v1::TrialClass::Lost,
        v1::TrialClass::Invalid,
        v1::TrialClass::Refused,
        v1::TrialClass::Infrastructure,
    ] {
        states
            .push(v1::TrialState::Failed(v1::TrialFailed { why: v1::TrialWhy::Ended(v1::TrialEnded { class }) }))
            .unwrap();
    }
    for state in &states {
        let tag = match state {
            v1::TrialState::Running => 0,
            v1::TrialState::Answered(_) => 1,
            v1::TrialState::Failed(_) => 2,
            v1::TrialState::Limited(_) => 3,
        };
        assert_eq!(state.encode(&limits).unwrap().first(), Some(&tag));
        for step in [v1::TrialStep::Starts, v1::TrialStep::Answers] {
            for (task, took) in [(None, None), (Some(u64::MAX), Some(u32::MAX))] {
                let row = v1::TrialRow {
                    run_wait: None,
                    account: u32::MAX,
                    task,
                    took,
                    step: step.clone(),
                    state: state.clone(),
                };
                let mut rows = List::with_capacity(1);
                rows.push(row).unwrap();
                let document = v1::Trials { rows };
                let mut writer = skein_lib::Writer::new(
                    usize::try_from(document.measure(&v1::CEILINGS).expect("within ceilings")).unwrap(),
                );
                document.write(&v1::CEILINGS, &mut writer).unwrap();
                let bytes = writer.finish();
                let mut reader = Reader::new(&bytes);
                assert_eq!(v1::Trials::decode(&limits, &mut reader), Ok(document));
                assert!(reader.is_empty());
            }
        }
    }
}

#[test]
fn approvals_round_trip_each_review_of_yours_and_their_watch() {
    let limits = v1::CEILINGS;
    let mut rows = List::with_capacity(4);
    let size = v1::ApprovalSize { files: 4, additions: 142, deletions: 18, cut: false };
    let saturated = v1::ApprovalSize { files: u32::MAX, additions: u32::MAX, deletions: u32::MAX, cut: true };
    for (yours, goal, size) in [
        (v1::ApprovalYours::Counts, Some(u64::MAX), None),
        (v1::ApprovalYours::NoAccount, None, Some(size)),
        (v1::ApprovalYours::TooFew, None, Some(saturated)),
        (v1::ApprovalYours::OtherRole, None, None),
    ] {
        rows.push(approval_row(yours, goal, size)).expect("four rows fit");
    }
    let document = v1::Approvals {
        rows,
        more: 7,
        follows: List::with_capacity(0),
        stock: List::with_capacity(0),
        role_files: List::with_capacity(0),
    };
    let bytes = crate::approvals(&document);
    assert_eq!(crate::decode_approvals(&bytes, &limits), Some(document));
    assert_eq!(crate::decode_approvals(&fixtures::trailing(&bytes), &limits), None, "trailing byte refused");
    let fewer_rows = v1::Limits { approvals_rows: 3, ..limits };
    assert_eq!(crate::decode_approvals(&bytes, &fewer_rows), None, "rows past the limit refused");
    for reduced in [
        v1::Limits { approval_person_name: 63, ..limits },
        v1::Limits { approval_row_signed: 7, ..limits },
        v1::Limits { approval_row_can_sign: 7, ..limits },
    ] {
        assert_eq!(crate::decode_approvals(&bytes, &reduced), None, "people respect receiving bounds");
    }
    let watch = v1::Watching { watch: v1::Watch::Approvals };
    let bytes = crate::watching(&watch);
    assert_eq!(crate::decode_watching(&bytes, &limits), Some(watch));
}

fn approval_row(yours: v1::ApprovalYours, goal: Option<u64>, size: Option<v1::ApprovalSize>) -> v1::ApprovalRow {
    v1::ApprovalRow {
        task: u64::MAX,
        project: u32::MAX,
        goal,
        forge: u16::MAX,
        kind: v1::Kind::Forgejo,
        owner: Box::new([b'o'; 1024]),
        name: Box::new([b'n'; 1024]),
        pull: u64::MAX,
        address: Box::new([b'a'; 2048]),
        title: Box::new([b't'; 256]),
        since: u64::MAX,
        scope: 0,
        rule: 1,
        role: 2,
        required: 3,
        counted: 1,
        sets: List::from_boxed(Box::new([v1::ApprovalSet { number: 1, name: Box::new([b's'; 40]) }])),
        whole: true,
        yours,
        signed: approval_people(1),
        can_sign: approval_people(9),
        can_sign_more: 3,
        size,
        bound: None,
    }
}

fn bounded_approvals() -> v1::Approvals {
    let with_bound = v1::ApprovalRow { bound: Some(u64::MAX), ..approval_row(v1::ApprovalYours::Counts, None, None) };
    let without_bound = approval_row(v1::ApprovalYours::NoAccount, None, None);
    v1::Approvals {
        rows: List::from_boxed(Box::new([with_bound, without_bound])),
        more: 0,
        follows: List::with_capacity(0),
        stock: List::with_capacity(0),
        role_files: List::with_capacity(0),
    }
}

#[test]
fn approval_rows_round_trip_an_optional_bound() {
    let document = bounded_approvals();
    assert_eq!(crate::decode_approvals(&crate::approvals(&document), &v1::CEILINGS), Some(document));
}

#[test]
fn earlier_approval_rows_default_the_bound_to_none() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use skein_lib::Buffer;

    // Two rows at the schema's ceiling (~6 KiB each), plus the document envelope.
    const ROOM: u32 = 16 * 1024;
    let source = crate::CLIENT_SCHEMA;
    let (prefix, field) = source.split_once(" size: option ApprovalSize bound:").unwrap();
    let (_, suffix) = field.split_once(" }").unwrap();
    let previous = skein_lib::bytes::concat(&[prefix.as_bytes(), b" size: option ApprovalSize }", suffix.as_bytes()]);
    let old = schema::parse(&previous).unwrap();
    let new = schema::parse(source.as_bytes()).unwrap();
    let old_root = old.root(b"Approvals", None).unwrap();
    let new_root = new.root(b"Approvals", None).unwrap();
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("bound defaults to none");
    let mut document = bounded_approvals();
    let mut work = Workspace::new();
    let mut earlier = Buffer::with_capacity(ROOM);
    let mut current = Buffer::with_capacity(ROOM);
    assert!(work.fit(&write_old));
    write_old.convert(&crate::approvals(&document), &mut earlier, &mut work).unwrap();
    assert!(work.fit(&read_old));
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    document.rows.get_mut(0).unwrap().bound = None;
    assert_eq!(crate::decode_approvals(current.as_slice(), &v1::CEILINGS), Some(document));
}

fn approval_people(first: u64) -> List<v1::ApprovalPerson> {
    let mut people = List::with_capacity(8);
    for person in first..first.saturating_add(8) {
        people.push(v1::ApprovalPerson { person, name: Box::new([b'p'; 64]) }).unwrap();
    }
    people
}

#[test]
fn first_home_uses_adopts_name_bounds_but_cannot_be_read_as_adopt() {
    use skein_codec::{
        layout::{Misconverted, Mode, Plan, Refused, Workspace},
        schema,
    };
    use skein_lib::Buffer;
    let mut bounds = fixtures::BOUNDS;
    bounds.field_bytes = 4;
    let limits = crate::limits(&bounds).unwrap();
    let first = v1::AdoptFirst {
        project: 7,
        forge: 3,
        owner: b"work".as_slice().into(),
        name: b"home".as_slice().into(),
        source: v1::FirstSource::Made,
    };
    let request = v1::Requesting { request: v1::Request::AdoptFirst(first.clone()) };
    let bytes = request.encode(&limits).unwrap();
    assert_eq!(crate::decode_requesting(&bytes, &limits), Some(request));
    for value in [
        v1::AdoptFirst { owner: b"works".as_slice().into(), ..first.clone() },
        v1::AdoptFirst { name: b"homes".as_slice().into(), ..first },
    ] {
        let request = v1::Requesting { request: v1::Request::AdoptFirst(value) };
        request.encode(&limits).unwrap_err();
        assert!(crate::decode_requesting(&crate::requesting(&request), &limits).is_none());
    }
    let earlier = crate::CLIENT_SCHEMA.replacen(", adopt_first: AdoptFirst", "", 1);
    let earlier = schema::parse(earlier.as_bytes()).unwrap();
    let current = schema::parse(crate::CLIENT_SCHEMA.as_bytes()).unwrap();
    let old = earlier.root(b"Requesting", None).unwrap();
    let new = current.root(b"Requesting", None).unwrap();
    let write = Plan::between(Mode::Read, &current, new, &[], &earlier, old, &[]).unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&write));
    let mut out = Buffer::with_capacity(64);
    let Err(Misconverted::Refused(index)) = write.convert(&bytes, &mut out, &mut work) else {
        panic!("a reader without first-home preconditions cannot adopt it")
    };
    assert_eq!(write.refusal(index), Some((Refused::Variant, "Request", "adopt_first")));
}

#[test]
fn device_records_use_current_tags_and_refuse_trailing_bytes() {
    // Zero-based positions in client-wire-v1.schema's Request, Outcome and Watch enums.
    const ADD_DEVICE_TAG: u8 = 18;
    const REMOVE_DEVICE_TAG: u8 = 19;
    const TRY_ACCOUNT_TAG: u8 = 16;
    const DEVICE_ADDED_TAG: u8 = 28;
    const DEVICE_REMOVED_TAG: u8 = 29;
    const DEVICE_REFUSED_TAG: u8 = 30;
    const DEVICES_TAG: u8 = 13;

    macro_rules! cycle {
        ($value:expr, $ty:ty, $tag:expr) => {{
            let value = $value;
            let mut writer = skein_lib::Writer::new(
                usize::try_from(value.measure(&crate::v1::CEILINGS).expect("within ceilings")).unwrap(),
            );
            value.write(&crate::v1::CEILINGS, &mut writer).unwrap();
            let bytes = writer.finish();
            if let Some(tag) = $tag {
                assert_eq!(bytes.get(2), Some(&tag));
            }
            assert_eq!(<$ty>::decode(&v1::CEILINGS, &mut Reader::new(&bytes)).unwrap(), value);
            let mut tail = skein_lib::Writer::new(bytes.len() + 1);
            tail.put(&bytes).unwrap();
            tail.put(&[0]).unwrap();
            <$ty>::decode(&v1::CEILINGS, &mut Reader::new(&tail.finish())).unwrap_err();
        }};
    }
    let request = v1::Request::AddDevice(v1::AddDevice {
        endpoint: b"http://push.test:4000/sub".as_slice().into(),
        p256dh: [4; 65],
        auth: [7; 16],
        label: b"temper ctl".as_slice().into(),
    });
    cycle!(v1::Requesting { request }, v1::Requesting, Some(ADD_DEVICE_TAG));
    cycle!(
        v1::Requesting { request: v1::Request::RemoveDevice(v1::RemoveDevice { number: u32::MAX }) },
        v1::Requesting,
        Some(REMOVE_DEVICE_TAG)
    );
    cycle!(
        v1::Requesting { request: v1::Request::TryAccount(v1::TryAccount { account: 1, again: false }) },
        v1::Requesting,
        Some(TRY_ACCOUNT_TAG)
    );
    for (outcome, tag) in [
        (v1::Outcome::DeviceAdded(v1::DeviceAdded { number: 1 }), DEVICE_ADDED_TAG),
        (v1::Outcome::DeviceRemoved, DEVICE_REMOVED_TAG),
    ] {
        cycle!(v1::Answer { outcome }, v1::Answer, Some(tag));
    }
    for reason in [
        v1::DeviceRefusal::Person,
        v1::DeviceRefusal::Off,
        v1::DeviceRefusal::Service,
        v1::DeviceRefusal::Malformed,
        v1::DeviceRefusal::TooMany,
        v1::DeviceRefusal::Unknown,
    ] {
        cycle!(
            v1::Answer { outcome: v1::Outcome::DeviceRefused(v1::DeviceRefused { reason }) },
            v1::Answer,
            Some(DEVICE_REFUSED_TAG)
        );
    }
    cycle!(v1::Watching { watch: v1::Watch::Devices }, v1::Watching, Some(DEVICES_TAG));
    let mut rows = List::with_capacity(8);
    for number in 1..=8 {
        rows.push(v1::DeviceRow {
            number,
            label: b"phone".as_slice().into(),
            at: u64::MAX,
            endpoint: b"https://push.test/sub".as_slice().into(),
        })
        .unwrap();
    }
    cycle!(v1::Devices { rows }, v1::Devices, None::<u8>);
    for push in [None, Some([4; 65])] {
        cycle!(
            v1::DeploymentAnswer { welcome: true, owned: false, program_login: None, push },
            v1::DeploymentAnswer,
            None::<u8>
        );
    }
}

fn fixed_value(name: &str) -> &'static [u8] {
    let values = &skein_codegen::values(crate::CLIENT_SCHEMA).fixed;
    for value in values {
        if value.name == name {
            return &value.bytes;
        }
    }
    panic!("missing fixed-rule value: {name}")
}

mod work;

#[test]
fn previous_client_layouts_drop_project_settings_and_the_panels_words() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use skein_lib::{Buffer, bytes::concat};

    let current = crate::CLIENT_SCHEMA;
    let previous = current
        .replace("dropped drafts: bool = false dropped goals: bool = false dropped changes: bool = false dropped way: u32 = 0", "drafts: bool goals: bool changes: bool way: u32")
        .replace("dropped headline: text 120 = \"\" dropped lede: text 480 = \"\"", "headline: text 120 lede: text 480")
        .replace("dropped words: option ProjectWords = none", "words: option ProjectWords");
    let old = schema::parse(previous.as_bytes()).unwrap();
    let new = schema::parse(current.as_bytes()).unwrap();
    let words = b"\x00\x00\x00\x04Head\x00\x00\x00\x04Lede";
    let panel_bytes = fixed_value("record_ways_panel_smallest.bin");
    let panel = crate::decode_ways_panel(panel_bytes, &v1::CEILINGS).unwrap();
    let own_bytes = panel.own.measure(&v1::CEILINGS).unwrap();
    let end_of_path = 6 + usize::try_from(own_bytes).unwrap(); // version, project and own path.
    let (prefix, suffix) = panel_bytes.split_at_checked(end_of_path).expect("path ends within panel");
    let old_panel = concat(&[prefix, &[1], words, suffix]);
    for (name, old_bytes, new_bytes, defaults) in [
        (
            b"ProjectWays".as_slice(),
            b"\x01\x01\x01\x00\x00\x00\x2a".as_slice(),
            b"".as_slice(),
            Box::from([0; 7].as_slice()),
        ),
        (b"ProjectWords".as_slice(), words.as_slice(), b"".as_slice(), Box::from([0; 8].as_slice())),
        (b"WaysPanel".as_slice(), old_panel.as_ref(), panel_bytes, concat(&[prefix, &[0], suffix])),
    ] {
        let old_root = old.root(name, None).unwrap();
        let new_root = new.root(name, None).unwrap();
        let read = Plan::derive(&old, old_root, &[], &new, new_root, &[]).unwrap();
        let mut work = Workspace::new();
        let mut out = Buffer::with_capacity(u32::try_from(old_bytes.len()).unwrap());
        assert!(work.fit(&read));
        read.convert(old_bytes, &mut out, &mut work).unwrap();
        assert_eq!(out.as_slice(), new_bytes);
        let write = Plan::between(Mode::Keep, &new, new_root, &[], &old, old_root, &[]).unwrap();
        assert!(work.fit(&write));
        write.convert(new_bytes, &mut out, &mut work).unwrap();
        assert_eq!(out.as_slice(), defaults.as_ref());
    }
    assert_eq!(v1::ProjectWays::decode(&v1::CEILINGS, &mut Reader::new(b"")), Ok(v1::ProjectWays {}));
    assert_eq!(v1::ProjectWords::decode(&v1::CEILINGS, &mut Reader::new(b"")), Ok(v1::ProjectWords {}));
}
