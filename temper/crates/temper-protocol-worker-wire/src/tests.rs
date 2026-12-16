//! Domain bounds and identity field rules (protocol/channel.md, sections 6 and 8).
mod application;
mod drift;
mod fixtures;
mod reds;
mod results;
mod warm;
use crate::v1::{self, Record};
use alloc::boxed::Box;
use skein_lib::List;

/// Another version is distinct from a malformed Items body (protocol/wires.md, 5).
#[test]
fn items_refuse_another_version_before_reading_the_body() {
    use skein_codec::Reason;
    use skein_lib::Reader;

    let limits = fixtures::limits();
    let value = fixtures::items(1);
    let bytes = crate::items(&value);
    assert_eq!(skein_codec::version_of(&bytes), Ok(crate::wire::VERSION));
    assert_eq!(v1::Items::decode(&limits, &mut Reader::new(&bytes)), Ok(value));

    let other = crate::wire::VERSION.checked_sub(1).expect("a preceding version").to_be_bytes();
    let mut changed = bytes;
    for (byte, value) in changed.iter_mut().zip(other) {
        *byte = value;
    }
    for bytes in [changed.as_ref(), other.as_slice()] {
        assert_eq!(
            v1::Items::decode(&limits, &mut Reader::new(bytes)).expect_err("another version"),
            v1::Problem { path: v1::paths::ITEMS_VERSION, reason: Reason::Version }
        );
    }
    assert_eq!(
        v1::Items::decode(&limits, &mut Reader::new(&crate::wire::VERSION.to_be_bytes()))
            .expect_err("missing repository count"),
        v1::Problem { path: v1::paths::ITEMS_REPOSITORIES, reason: Reason::Short }
    );
}

#[test]
fn limits_take_each_bound_from_its_source_field() {
    assert_eq!(
        fixtures::limits(),
        v1::Limits {
            merge_branch: 16,
            replay_branch: 16,
            target_branch: 16,
            merged_branch: 16,
            merged_heads: 64,
            branch_branch: 16,
            writable_push: 16,
            prefixes_branches: 5,
            prefixes_branches_item: 16,
            writable_landing_some: 16,
            repository_name: 16,
            repository_remote: 48,
            repository_git_some: 4096,
            items_repositories: 2,
            files_item_received: 1024,
            files_item_to_hand: 1024,
            files_item_waiting: 16,
            waiting_file_name: 128,
            documents_item_name: 1024,
            documents_item_remote: 48,
            documents_item_git_some: 4096,
            documents_item_reference: 16,
            documents_item_destination_some: 16,
            job_spec_command: 4096,
            job_spec_request: 1_048_576,
            write_file_path: 256,
            write_file_text: 65_536,
            write_request_message: 256,
            write_request_files: 64,
            trial_request_source: 64,
            trial_request_ids: 64,
            trial_request_ids_item: 512,
            trial_failed_log: 2048,
            trial_unrun_words: 512,
            repository_save_some: 16,
            guide_repository: 256,
            guide_commit: 256,
            guide_path: 256,
            left_landed: 2,
            left_replayed: 2,
            guides_guides: 2,
            files_files: 2,
            files_files_item: 8,
            diagnostic_output: 512,
            saved_repositories: 2,
            saved_unhanded: 16,
            unhanded_name: 128,
            token_token: 40,
            entries_entries: 3,
            entry_token: 24,
            entry_account_login: 16,
            identity_login: 16,
            identity_name: 16,
            identity_email: 16,
            flake_key: 512,
            flake_log: 2048,
            check_results_tree: 32,
            check_results_base_some: 32,
            check_results_passed: 66,
            check_results_failed: 66,
            check_results_flakes: 16,
            reds_reds: 2,
            red_key: 12,
            red_head: 32,
            admit_branch: 16,
            admit_claims_lines: v1::CEILINGS.admit_claims_lines,
            admit_claims_reverts: v1::CEILINGS.admit_claims_reverts,
            claim_line_test_some: v1::CEILINGS.claim_line_test_some,
            check_offer_way_branch: 16,
            check_offer_way_way_some: 32,
            admit_publication_branch: 16,
            edited_document_name: 128,
            documents_change_files: 64,
            documents_change_patch: 16_384,
            offer_facts_title: 256,
            offer_facts_body: 16384,
            offer_facts_way_some: 32,
            offer_facts_hook_some: 64,
            goal_name: v1::CEILINGS.goal_name,
            goal_title: v1::CEILINGS.goal_title,
            goal_after: v1::CEILINGS.goal_after,
            goal_after_item: v1::CEILINGS.goal_after_item,
            goal_words: v1::CEILINGS.goal_words,
            goals_goals: v1::CEILINGS.goals_goals,
            goals_fault_why: v1::CEILINGS.goals_fault_why,
            unadmitted_words: 512,
            offered_way_some: 32,
            received_numbers: 16,
            hand_piece_name: 128,
            hand_piece_bytes: 65_536,
            piece_bytes: 65_536,
            ..v1::CEILINGS
        }
    );
    let bounds = crate::Bounds { repositories: 65, ..fixtures::BOUNDS };
    assert_eq!(crate::limits(&bounds), None, "past the repository ceiling");
}

/// temper/docs/design/protocol/tooling.md, 2 and 6, and wires.md, 8: job spec bytes are bounded.
#[test]
fn a_job_specs_fields_stop_at_their_bounds_when_encoded_and_decoded() {
    use v1::paths::{JOB_SPEC_COMMAND, JOB_SPEC_REQUEST};
    let limits = v1::Limits { job_spec_command: 8, job_spec_request: 16, ..fixtures::limits() };
    for (path, bound) in [(JOB_SPEC_COMMAND, 8_usize), (JOB_SPEC_REQUEST, 16)] {
        for past in [false, true] {
            let length = bound.checked_add(usize::from(past)).expect("test length");
            let mut value = v1::JobSpec {
                command: b"tool".as_slice().into(),
                request: b"{}".as_slice().into(),
                refusal: false,
                result: 512,
                outdated: false,
            };
            let bytes = skein_lib::bytes::zeroed(length);
            if path == JOB_SPEC_COMMAND {
                value.command = bytes;
            } else {
                value.request = bytes;
            }
            let built = value.encode(&limits);
            let bytes = value.encode(&v1::CEILINGS).expect("within schema ceilings");
            let mut reader = skein_lib::Reader::new(&bytes);
            let decoded = v1::JobSpec::decode(&limits, &mut reader);
            if past {
                let problem = v1::Problem { path, reason: skein_codec::Reason::Bound };
                assert_eq!(built.expect_err("past bound"), problem);
                assert_eq!(decoded.expect_err("past bound"), problem);
            } else {
                assert_eq!(built.expect("at bound"), bytes);
                assert_eq!(decoded.expect("at bound"), value);
                assert!(reader.is_empty());
            }
        }
    }
}

#[test]
fn items_one_repository_past_their_bound_are_refused() {
    let limits = fixtures::limits();
    fixtures::items(2).encode(&limits).expect("at the bound");
    let problem = fixtures::items(3).encode(&limits).expect_err("past the count");
    assert_eq!(problem, v1::Problem { path: v1::paths::ITEMS_REPOSITORIES, reason: skein_codec::Reason::Bound });
}

#[test]
fn repository_byte_fields_stop_at_their_bounds() {
    let limits = fixtures::limits();
    for (program, bound, path) in
        [(false, 48_usize, v1::paths::REPOSITORY_REMOTE), (true, 4096_usize, v1::paths::REPOSITORY_GIT)]
    {
        for past in [false, true] {
            let length = if past { bound.checked_add(1).expect("test length") } else { bound };
            let mut parts = fixtures::repository(1, Box::from(&b"remote"[..]));
            let mut bytes = skein_lib::bytes::zeroed(length);
            bytes.fill(b'x');
            if program {
                parts.git = Some(bytes);
            } else {
                parts.remote = bytes;
            }
            let made = parts.encode(&limits);
            if past {
                assert_eq!(made.expect_err("past bound"), v1::Problem { path, reason: skein_codec::Reason::Bound });
            } else {
                made.expect("at bound");
            }
        }
    }
}

#[test]
fn saved_conflicts_past_their_count_are_refused() {
    let mut files = List::with_capacity(3);
    for _ in 0_u32..3 {
        files.push(Box::from(&b"file"[..])).expect("counted room");
    }
    let conflicts = v1::Files { files };
    let repository = v1::SavedRepository { tag: 1, from_saved: false, landing: v1::Landing::Conflicted(conflicts) };
    let mut repositories = List::with_capacity(1);
    repositories.push(repository).expect("counted room");
    let problem = v1::Saved { unhanded: List::with_capacity(0), unhanded_more: 0, repositories, documents: None }
        .encode(&fixtures::limits())
        .expect_err("past the conflicts count");
    assert_eq!(problem, v1::Problem { path: v1::paths::FILES_FILES, reason: skein_codec::Reason::Bound });
}

#[test]
fn largest_parts_are_the_generated_encoded_bounds() {
    let limits = fixtures::limits();
    let sizes = crate::largest(&limits).expect("test limits fit");
    assert_eq!(u64::from(sizes.items), v1::Items::encoded_bound(&limits).expect("items"));
    assert_eq!(u64::from(sizes.left), v1::Left::encoded_bound(&limits).expect("left"));
    assert_eq!(u64::from(sizes.saved), v1::Saved::encoded_bound(&limits).expect("saved"));
    assert_eq!(u64::from(sizes.resource), v1::Preparation::encoded_bound(&limits).expect("preparation"));
    assert_eq!(u64::from(sizes.grant), v1::Identity::encoded_bound(&limits).expect("identity"));
    // Merged adds a list length and 64 full ids in place of Merge's base id.
    // Five prefix branches fit the channel's 1 MiB Items ceiling; six do not.
    let largest = v1::Items::encoded_bound(&v1::CEILINGS).expect("ceiling bound");
    // At ceilings: 64 * 15,435-byte repositories (including the copy flag), a four-byte list length, the two-byte version,
    // the five-byte optional rerun bound (a one-byte tag and a four-byte value), and the
    // four-byte hook_timeout_max_seconds ceiling and five one-byte flags, including read_offer_wake.
    // Documents and files each add a tag and the whole item's ceiling.
    assert_eq!(largest, 996_131 + v1::FilesItem::encoded_bound(&v1::CEILINGS).unwrap());
    assert!(largest <= 1_048_576);
    let one_more =
        largest + u64::from(v1::CEILINGS.items_repositories) * (4 + u64::from(v1::CEILINGS.prefixes_branches_item));
    assert!(one_more > 1_048_576);
    assert_eq!(u64::from(sizes.ask), v1::Ask::encoded_bound(&v1::CEILINGS).expect("worker's ask envelope"));
    assert_eq!(u64::from(sizes.answer), v1::Answer::encoded_bound(&limits).expect("answer"));
}

#[test]
fn largest_writable_items_count_the_own_delivery_head() {
    use skein_lib::bytes::zeroed;
    let limits = v1::Limits { prefixes_branches: 0, merged_heads: 0, ..fixtures::limits() };
    let writable = v1::Writable {
        offer: Some(v1::Target {
            branch: zeroed(usize::try_from(limits.target_branch).unwrap()),
            expected: Some([3; 32]),
        }),
        push: zeroed(usize::try_from(limits.writable_push).unwrap()),
        expected: Some([1; 32]),
        landing: Some(zeroed(usize::try_from(limits.writable_landing_some).unwrap())),
        delivered: Some([7; 32]),
        pin: Some([2; 32]),
    };
    assert_eq!(
        u64::from(writable.measure(&limits).expect("within bounds")),
        v1::Writable::encoded_bound(&limits).unwrap()
    );
    let repository = v1::Repository {
        copy: false,
        tag: 7,
        name: zeroed(usize::try_from(limits.repository_name).unwrap()),
        remote: zeroed(usize::try_from(limits.repository_remote).unwrap()),
        git: Some(zeroed(usize::try_from(limits.repository_git_some).unwrap())),
        start: v1::Start::Replay(v1::Replay {
            branch: zeroed(usize::try_from(limits.replay_branch).unwrap()),
            from: [1; 32],
            onto: [2; 32],
        }),
        access: v1::Access::Writable(writable),
        identity: 1,
        account: Some(2),
        save: Some(zeroed(usize::try_from(limits.repository_save_some).unwrap())),
        admit: false,
    };
    let mut repositories = List::with_capacity(limits.items_repositories);
    for _ in 0..limits.items_repositories {
        repositories.push(repository.clone()).unwrap();
    }
    let documents = v1::DocumentsItem {
        destination: Some(zeroed(usize::try_from(limits.documents_item_destination_some).unwrap())),
        tag: 8,
        name: zeroed(usize::try_from(limits.documents_item_name).unwrap()),
        remote: zeroed(usize::try_from(limits.documents_item_remote).unwrap()),
        git: Some(zeroed(usize::try_from(limits.documents_item_git_some).unwrap())),
        identity: 1,
        account: Some(2),
        reference: zeroed(usize::try_from(limits.documents_item_reference).unwrap()),
        start: Some([4; 32]),
        writable: true,
    };
    let items = v1::Items {
        confined: false,
        files: Some(fixtures::files_item()),
        offer_answers: false,
        check_offer_way: false,
        read_goals: true,
        read_offer_wake: false,
        documents: Some(documents),
        repositories,
        rerun: Some(u32::MAX),
        hook_timeout_max_seconds: 3600,
    };
    let bytes = crate::items(&items);
    assert_eq!(u32::try_from(bytes.len()).unwrap(), crate::largest(&limits).unwrap().items);
    assert_eq!(v1::Items::decode(&limits, &mut skein_lib::Reader::new(&bytes)).unwrap(), items);
}

#[test]
fn identity_rules_refuse_each_forbidden_byte() {
    let original = fixtures::identity(b"forge-token");
    assert!(crate::valid(&original), "ordinary identity");
    let rows: [(&[u8], &[u8], &[u8]); 12] = [
        (b"a:b", b"name", b"email"),
        (b"a\x7f", b"name", b"email"),
        (b"login", b"", b"email"),
        (b"login", b"name", b""),
        (b"login", b"a\0b", b"email"),
        (b"login", b"a\nb", b"email"),
        (b"login", b"a<b", b"email"),
        (b"login", b"a>b", b"email"),
        (b"login", b"name", b"a\0b"),
        (b"login", b"name", b"a\nb"),
        (b"login", b"name", b"a<b"),
        (b"login", b"name", b"a>b"),
    ];
    for kind in [original.kind.clone(), v1::Kind::Github(v1::Entries { entries: List::with_capacity(0) })] {
        for (row, (login, name, email)) in rows.iter().enumerate() {
            let parts = v1::Identity {
                kind: kind.clone(),
                login: Box::from(*login),
                name: Box::from(*name),
                email: Box::from(*email),
            };
            let identity = parts;
            assert!(!crate::valid(&identity), "forbidden row {row}");
        }
    }
}

#[test]
fn a_github_values_entries_stop_at_their_bound() {
    let limits = fixtures::limits();
    for (count, accepted) in
        [(limits.entries_entries, true), (limits.entries_entries.checked_add(1).expect("test count"), false)]
    {
        let mut entries = List::with_capacity(count);
        for account in 0..count {
            entries
                .push(v1::Entry {
                    account: u64::from(account),
                    account_login: Box::from(&b"owner"[..]),
                    token: skein_lib::Secret::new(Box::from(&b"token"[..])),
                })
                .expect("counted room");
        }
        let kind = v1::Kind::Github(v1::Entries { entries });
        let parts = v1::Identity { kind, ..fixtures::identity(b"token") };
        let made = parts.encode(&limits);
        if accepted {
            made.expect("at bound");
        } else {
            assert_eq!(
                made.expect_err("past bound"),
                v1::Problem { path: v1::paths::ENTRIES_ENTRIES, reason: skein_codec::Reason::Bound }
            );
        }
    }
}

#[test]
fn an_entrys_token_and_login_stop_at_their_bounds() {
    let limits = fixtures::limits();
    for (field, bound, path) in [
        ("token", limits.entry_token, v1::paths::ENTRY_TOKEN),
        ("login", limits.entry_account_login, v1::paths::ENTRY_ACCOUNT_LOGIN),
    ] {
        for past in [false, true] {
            let length = usize::try_from(bound.checked_add(u32::from(past)).expect("test bound")).expect("test length");
            let mut bytes = skein_lib::bytes::zeroed(length);
            bytes.fill(b'x');
            let mut parts = v1::Entry {
                account: 7,
                account_login: Box::from(&b"owner"[..]),
                token: skein_lib::Secret::new(Box::from(&b"token"[..])),
            };
            if field == "token" {
                parts.token = skein_lib::Secret::new(bytes);
            } else {
                parts.account_login = bytes;
            }
            let made = parts.encode(&limits);
            if past {
                assert_eq!(
                    made.expect_err("past bound"),
                    v1::Problem { path, reason: skein_codec::Reason::Bound },
                    "{field}"
                );
            } else {
                made.expect("at bound");
            }
        }
    }
}

#[test]
fn landing_branch_uses_the_name_bound_and_largest_items_count_it() {
    let limits = v1::Limits { prefixes_branches: 0, ..fixtures::limits() };
    for length in [16, 17] {
        let parts = v1::Writable {
            offer: None,
            push: Box::from(&b"topic"[..]),
            expected: None,
            landing: Some(skein_lib::bytes::zeroed(length)),
            delivered: None,
            pin: None,
        };
        let value = parts;
        if length == 16 {
            let bytes = value.encode(&limits).expect("within bounds");
            assert_eq!(v1::Writable::decode(&limits, &mut skein_lib::Reader::new(&bytes)).unwrap(), value);
        } else {
            assert_eq!(value.encode(&limits).expect_err("past bound").path, v1::paths::WRITABLE_LANDING);
        }
    }
    let without = v1::Limits { writable_landing_some: 0, ..limits };
    assert_eq!(
        crate::largest(&limits).unwrap().items - crate::largest(&without).unwrap().items,
        limits.items_repositories * limits.writable_landing_some
    );
}

fn repository_with_save(length: u32) -> v1::Repository {
    let mut parts = fixtures::repository(1, b"remote".as_slice().into());
    parts.save = Some(skein_lib::bytes::zeroed(usize::try_from(length).expect("bounded length")));
    parts
}

#[test]
fn a_repositorys_save_branch_at_its_name_bound_is_admitted() {
    let limits = fixtures::limits();
    let repository = repository_with_save(limits.repository_save_some);
    let bytes = repository.encode(&limits).expect("within bounds");
    let mut reader = skein_lib::Reader::new(&bytes);
    assert_eq!(v1::Repository::decode(&limits, &mut reader).expect("roundtrip"), repository);
    assert!(reader.is_empty());
}

#[test]
fn a_repositorys_save_branch_past_its_name_bound_is_refused() {
    assert_eq!(
        repository_with_save(fixtures::limits().repository_save_some + 1)
            .encode(&fixtures::limits())
            .expect_err("past the bound")
            .path,
        v1::paths::REPOSITORY_SAVE
    );
}

#[test]
fn merged_heads_stop_at_sixty_four_when_encoded_and_decoded() {
    const HEADS: u32 = 64; // channel.md, 4: at most 64 heads.
    let limits = fixtures::limits();
    let mut heads = List::with_capacity(HEADS);
    for _ in 0..HEADS {
        heads.push([3; 32]).expect("counted heads");
    }
    let value = v1::Merged { branch: Box::from(&b"main"[..]), heads };
    let bytes = value.encode(&limits).expect("within bounds");
    assert_eq!(v1::Merged::decode(&limits, &mut skein_lib::Reader::new(&bytes)).expect("roundtrip"), value);
    let smaller = v1::Limits { merged_heads: HEADS - 1, ..limits };
    assert_eq!(
        v1::Merged::decode(&smaller, &mut skein_lib::Reader::new(&bytes)).expect_err("past decode bound").path,
        v1::paths::MERGED_HEADS
    );
    let mut parts = value;
    // List capacity is fixed, so supply the past-bound count in a fresh list.
    let mut heads = List::with_capacity(HEADS + 1);
    for _ in 0..=HEADS {
        heads.push([3; 32]).expect("counted heads");
    }
    parts.heads = heads;
    assert_eq!(parts.encode(&limits).expect_err("past bound").path, v1::paths::MERGED_HEADS);
}

#[test]
fn prefixes_bound_the_branch_count_and_each_name_when_encoded_and_decoded() {
    let limits = fixtures::limits();
    for count in [5_u32, 6] {
        let mut branches = List::with_capacity(count);
        for _ in 0..count {
            branches.push(Box::from(b"prefix".as_slice())).expect("fixture");
        }
        let value = v1::Prefixes { branches };
        if count == 5 {
            let bytes = value.encode(&limits).expect("within bounds");
            assert_eq!(v1::Prefixes::decode(&limits, &mut skein_lib::Reader::new(&bytes)).expect("roundtrip"), value);
        } else {
            assert_eq!(value.encode(&limits).expect_err("six branches").path, v1::paths::PREFIXES_BRANCHES);
            let raw = [0, 0, 0, 6];
            assert_eq!(
                v1::Prefixes::decode(&limits, &mut skein_lib::Reader::new(&raw)).expect_err("wire count bound").path,
                v1::paths::PREFIXES_BRANCHES
            );
        }
    }
    for length in [16_usize, 17] {
        let mut branches = List::with_capacity(1);
        branches.push(skein_lib::bytes::zeroed(length)).expect("fixture");
        let value = v1::Prefixes { branches };
        if length == 16 {
            value.encode(&limits).expect("name at bound");
        } else {
            assert_eq!(value.encode(&limits).expect_err("name past bound").path, v1::paths::PREFIXES_BRANCHES);
            let raw = skein_lib::bytes::concat(&[&[0, 0, 0, 1, 0, 0, 0, 17], &[0; 17]]);
            assert_eq!(
                v1::Prefixes::decode(&limits, &mut skein_lib::Reader::new(&raw)).expect_err("wire name bound").path,
                v1::paths::PREFIXES_BRANCHES
            );
        }
    }
}

#[test]
fn write_request_round_trips_two_files_and_rejects_other_bytes() {
    let ask = v1::WriteRequest {
        message: b"Compose methods".as_slice().into(),
        files: List::from_boxed(Box::new([
            v1::WriteFile { path: b".temper/ways.toml".as_slice().into(), text: b"ways".as_slice().into() },
            v1::WriteFile { path: b".temper/charters/a.md".as_slice().into(), text: b"a\n\0b".as_slice().into() },
        ])),
    };
    let bytes = crate::encode_write_request(&ask);
    assert_eq!(&bytes[..2], &crate::wire::VERSION.to_be_bytes());
    assert_eq!(crate::decode_write_request(&bytes), Some(ask));
    for other in [
        Box::from(&bytes[..bytes.len() - 1]),
        skein_lib::bytes::concat(&[&bytes, b"\x00"]),
        skein_lib::bytes::concat(&[&[0xff, 0xff], &bytes[2..]]),
        Box::from(b"{}".as_slice()),
    ] {
        assert_eq!(crate::decode_write_request(&other), None);
    }
}

#[test]
fn finish_records_preserve_the_request_and_each_answer() {
    use skein_lib::Reader;
    let limits = fixtures::limits();
    for ask in [v1::FinishRequest { hook: true, push: false }, v1::FinishRequest { hook: false, push: true }] {
        let bytes = ask.encode(&limits).unwrap();
        assert_eq!(bytes.as_ref(), &[u8::from(ask.hook), u8::from(ask.push)]);
        assert_eq!(v1::FinishRequest::decode(&limits, &mut Reader::new(&bytes)), Ok(ask));
    }
    for (tag, answer) in [
        (0, v1::FinishAnswer::Passed(v1::Pushed { commit: Some([3; 32]) })),
        (0, v1::FinishAnswer::Passed(v1::Pushed { commit: None })),
        (1, v1::FinishAnswer::Refused(v1::Diagnostic { output: b"refuses".as_slice().into(), cut: 7 })),
        (2, v1::FinishAnswer::Changed(v1::Files { files: List::from_boxed(Box::new([b"file".as_slice().into()])) })),
        (3, v1::FinishAnswer::Stale),
    ] {
        let bytes = answer.encode(&limits).unwrap();
        assert_eq!(bytes.first(), Some(&tag));
        assert_eq!(v1::FinishAnswer::decode(&limits, &mut Reader::new(&bytes)), Ok(answer));
    }
}

#[test]
fn written_parameter_is_text_and_recovers_only_a_bounded_write_request() {
    let mut request = v1::WriteRequest {
        message: b"Change how work runs".as_slice().into(),
        files: List::from_boxed(Box::new([
            v1::WriteFile { path: b".temper/ways.toml".as_slice().into(), text: skein_lib::bytes::zeroed(65_536) },
            v1::WriteFile { path: b".temper/ways/new.toml".as_slice().into(), text: Box::new([0xff]) },
        ])),
    };
    let encoded = crate::encode_written_parameter(&request);
    assert!(skein_lib::bytes::is_utf8(&encoded));
    assert_eq!(crate::decode_written_parameter(&encoded), Some(crate::encode_write_request(&request)));
    assert_eq!(crate::decode_written_parameter(b"?not-base64?"), None);
    assert_eq!(crate::decode_written_parameter(b"bm90IGEgcmVxdWVzdA=="), None);
    let room = usize::try_from(crate::WRITE_SPEC_BYTES).unwrap() - crate::encode_write_request(&request).len() + 1;
    for (bytes, fits) in [(room, true), (room + 1, false)] {
        request.files.get_mut(1).unwrap().text = skein_lib::bytes::zeroed(bytes);
        let encoded = crate::encode_written_parameter(&request);
        assert_eq!(crate::decode_written_parameter(&encoded).is_some(), fits);
    }
}
