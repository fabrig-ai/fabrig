use super::{change_cancelled, change_landing_words, forge, forge_change};
use forge::{change_words::landing_words, commit_text};
use skein_lib::{Env, Queue, Time, Wall};
use temper_engine_step_kit::{change_row::change_row, project_charters::owned_repository, start};

const SHA1: [u8; 32] = [
    0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef,
    0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];
const SHA256: [u8; 32] = [0xab; 32];

fn fixture() -> (forge::Domain, Env<forge::Limits>) {
    let limits = start::limits();
    let env = Env {
        now: Time::ZERO,
        wall: Wall::EPOCH,
        limits: temper_engine_domain_settings::startup::forge_limits(&limits),
    };
    let config = forge::Config { push: None, namespace: b"root".as_slice().into(), writers: Box::new([]) };
    let mut domain = forge::Domain::new(&env.limits, 7, config, &[], &[], false).expect("bounded forge fixture");
    domain.restore_begin(env.wall);
    restore(&mut domain, &env, forge::Stored::Repository(owned_repository(3)));
    (domain, env)
}

fn restore(domain: &mut forge::Domain, env: &Env<forge::Limits>, record: forge::Stored) {
    forge::step(domain, env, forge::Event::Restore { record }, &mut Queue::uncapped());
}

fn verification_words(domain: &forge::Domain, task: u64, merge: &skein_forge::api::Commit, bound: u32) -> Box<[u8]> {
    let row = domain.change(task).expect("landed change");
    temper_engine_domain_translate::landing_result::verification_words(
        domain,
        row,
        merge,
        bound,
        change_cancelled(domain, task),
    )
}

#[test]
fn a_landed_result_names_the_landing_whole_after_its_pull_identity() {
    for (merge, landed) in [
        (SHA1, b"Landed: pull request #7 merged into release/v1 as abcdef012345.".as_slice()),
        (SHA256, b"Landed: pull request #7 merged into release/v1 as abababababab.".as_slice()),
    ] {
        let (mut domain, env) = fixture();
        let mut row = change_row(Some(7));
        row.base = Box::from(b"release/v1".as_slice());
        row.change.last_head = Some(merge);
        let identity = landing_words(&merge, 512, domain.repository(row.repository), 7, None);
        let evidence = row.result.words(&merge, 512);
        let edge = u32::try_from(identity.len() + 1 + landed.len()).unwrap();
        restore(&mut domain, &env, forge::Stored::Change(Box::new(row)));
        let mut expected = skein_lib::Writer::new(identity.len() + 1 + landed.len());
        expected.put(&identity).unwrap();
        expected.put(b"\n").unwrap();
        expected.put(landed).unwrap();
        let prefix = expected.finish();
        let mut expected = skein_lib::Writer::new(prefix.len() + 1 + evidence.bytes.len());
        expected.put(&prefix).unwrap();
        expected.put(b"\n").unwrap();
        expected.put(&evidence.bytes).unwrap();
        assert_eq!(change_landing_words(&domain, 7, &merge, 7, 512), expected.finish());
        assert_eq!(change_landing_words(&domain, 7, &merge, 7, edge), prefix);
        // One byte short omits the whole Landed line and fits evidence as before.
        let bound = edge - 1;
        let fitted = evidence.fitted(bound - u32::try_from(identity.len()).unwrap() - 1).unwrap();
        let mut expected = skein_lib::Writer::new(identity.len() + 1 + fitted.len());
        expected.put(&identity).unwrap();
        expected.put(b"\n").unwrap();
        expected.put(&fitted).unwrap();
        assert_eq!(change_landing_words(&domain, 7, &merge, 7, bound), expected.finish());
        // Without room for the pull line, the merge id and fitted evidence stay unchanged.
        let bound = u32::try_from(identity.len() - 1).unwrap();
        let digits = commit_text(&merge);
        let fitted = evidence.fitted(bound - u32::try_from(digits.len()).unwrap() - 1).unwrap();
        let mut expected = skein_lib::Writer::new(digits.len() + 1 + fitted.len());
        expected.put(&digits).unwrap();
        expected.put(b"\n").unwrap();
        expected.put(&fitted).unwrap();
        assert_eq!(change_landing_words(&domain, 7, &merge, 7, bound), expected.finish());
        assert_eq!(change_landing_words(&domain, 7, &merge, 7, 7).as_ref(), &digits[..7]);
    }
}

#[test]
fn a_small_landed_result_cuts_only_evidence_and_keeps_both_identity_lines() {
    let (mut domain, env) = fixture();
    let mut row = change_row(Some(7));
    row.change.last_head = Some(SHA1);
    row.result.head = Some(SHA1);
    row.result.checks.bytes = Box::from(b"build passed; release note passed".as_slice());
    row.result.repair_count = 1;
    row.result.repairs.bytes = Box::from(b"CI failed: release note".as_slice());
    row.result.reviews.bytes = Box::from(b"approved at abcdef0123456789abcdef0123456789abcdef01".as_slice());
    let identity =
        landing_words(&SHA1, 512, domain.repository(row.repository), 7, domain.configured(row.repository.forge));
    restore(&mut domain, &env, forge::Stored::Change(Box::new(row)));
    let whole = change_landing_words(&domain, 7, &SHA1, 7, 512);
    let bound = u32::try_from(identity.len() + 90).unwrap();
    let cut = change_landing_words(&domain, 7, &SHA1, 7, bound);
    assert!(cut.starts_with(&identity));
    let mut kept = None;
    for (at, pair) in cut.windows(2).enumerate() {
        if pair == b"\n[" {
            kept = Some(at);
        }
    }
    let kept = kept.expect("cut marker");
    assert!(whole.starts_with(&cut[..kept]));
    let lost = skein_lib::Decimal::of(u64::try_from(whole.len() - kept).unwrap());
    assert_eq!(&cut[kept + 2..cut.len() - b" bytes cut]\n".len()], lost.as_bytes());
    assert!(cut.ends_with(b" bytes cut]\n"));
    assert!(cut.len() <= usize::try_from(bound).unwrap());
}

fn result_verdicts(domain: &mut forge::Domain, env: &Env<forge::Limits>) {
    let tiers = Box::new([
        forge::TierVerification {
            tier: b"fuzzy".as_slice().into(),
            verdict: Some(forge::TierVerdict { run: 2, blame: temper_engine_domain_forge_tiers::Blame::Cleared }),
            repaired: None,
        },
        forge::TierVerification {
            tier: b"browser".as_slice().into(),
            verdict: Some(forge::TierVerdict { run: 4, blame: temper_engine_domain_forge_tiers::Blame::Cleared }),
            repaired: None,
        },
    ]);
    restore(
        domain,
        env,
        forge::Stored::Verification(forge::Verification {
            repository: change_row(Some(7)).repository,
            commit: SHA1,
            changes: Box::new([7]),
            tiers,
        }),
    );
}

#[test]
fn cleared_and_uncleared_results_qualify_the_landing_before_its_evidence() {
    for (state, line) in [
        (
            forge_change::State::Cleared { merge: SHA1 },
            b"Cleared by fuzzy run 2.\nCleared by browser run 4.".as_slice(),
        ),
        (
            forge_change::State::Uncleared { merge: SHA1 },
            b"Not cleared: no verdict within the verification bound.".as_slice(),
        ),
    ] {
        let (mut domain, env) = fixture();
        let mut row = change_row(Some(7));
        row.change.state = state;
        row.change.last_head = Some(SHA1);
        result_verdicts(&mut domain, &env);
        restore(&mut domain, &env, forge::Stored::Change(Box::new(row)));
        let words = change_landing_words(&domain, 7, &SHA1, 7, 512);
        let digits = commit_text(&SHA1);
        assert_eq!(&words[digits.len() + 1..digits.len() + 1 + line.len()], line);
        assert!(words[digits.len() + 1 + line.len()..].starts_with(b"\npull request #"));
        let bound = u32::try_from(digits.len() + 1 + line.len()).unwrap();
        let exact = change_landing_words(&domain, 7, &SHA1, 7, bound);
        assert!(exact.ends_with(line));
        let short = change_landing_words(&domain, 7, &SHA1, 7, bound - 1);
        for part in short.windows(line.len() - 1) {
            assert_ne!(part, &line[..line.len() - 1], "qualification is kept whole");
        }
    }
}

fn cleared_repair_result(by: Option<skein_forge::api::Commit>) -> (forge::Domain, Env<forge::Limits>) {
    let (mut domain, env) = fixture();
    let mut row = change_row(Some(7));
    row.change.state = forge_change::State::Cleared { merge: SHA1 };
    let verification = forge::Verification {
        repository: row.repository,
        commit: SHA1,
        changes: Box::new([row.task]),
        tiers: Box::new([forge::TierVerification {
            tier: Box::from(b"browser".as_slice()),
            verdict: Some(forge::TierVerdict {
                run: 1,
                blame: temper_engine_domain_forge_tiers::Blame::Owns(temper_engine_domain_forge_tiers::Failures::Many),
            }),
            repaired: Some(forge::TierRepair { run: 2, tip: SHA256, by }),
        }]),
    };
    for record in [forge::Stored::Change(Box::new(row)), forge::Stored::Verification(verification)] {
        restore(&mut domain, &env, record);
    }
    (domain, env)
}

#[test]
fn a_cleared_changes_result_names_its_repairing_landing() {
    let (domain, _) = cleared_repair_result(Some(SHA256));
    assert!(
        skein_lib::bytes::find(
            &change_landing_words(&domain, 7, &SHA1, 7, 512),
            b"\nCleared by browser run 2, which passed the failures blamed on it; repaired by abababababab.\n"
        )
        .is_some()
    );
}

#[test]
fn a_change_cleared_by_the_run_alone_keeps_its_words() {
    let (domain, _) = cleared_repair_result(None);
    assert_eq!(
        verification_words(&domain, 7, &SHA1, 512).as_ref(),
        b"Cleared by browser run 2, which passed the failures blamed on it."
    );
}

#[test]
fn repairing_tiers_keep_their_own_lines_among_other_tiers() {
    let (mut domain, env) = cleared_repair_result(Some(SHA256));
    let repository = change_row(Some(7)).repository;
    let repaired = domain.landing_verification(repository, &SHA1).unwrap().tiers[0].clone();
    for (names, expected) in [
        (
            [b"browser".as_slice(), b"fuzzy", b"slow"],
            b"Cleared by browser run 2, which passed the failures blamed on it; repaired by abababababab.\nCleared by fuzzy run 4.\nCleared by slow run 4.".as_slice(),
        ),
        (
            [b"fuzzy".as_slice(), b"browser", b"slow"],
            b"Cleared by fuzzy run 4.\nCleared by browser run 2, which passed the failures blamed on it; repaired by abababababab.\nCleared by slow run 4.".as_slice(),
        ),
        (
            [b"fuzzy".as_slice(), b"slow", b"browser"],
            b"Cleared by fuzzy run 4.\nCleared by slow run 4.\nCleared by browser run 2, which passed the failures blamed on it; repaired by abababababab.".as_slice(),
        ),
    ] {
        let mut verification = domain.landing_verification(repository, &SHA1).unwrap().clone();
        let mut tiers = skein_lib::List::uncapped();
        for name in names {
            let tier = if name == b"browser" {
                repaired.clone()
            } else {
                forge::TierVerification {
                    tier: name.into(),
                    verdict: Some(forge::TierVerdict { run: 4, blame: temper_engine_domain_forge_tiers::Blame::Cleared }),
                    repaired: None,
                }
            };
            tiers.push(tier).unwrap();
        }
        verification.tiers = tiers.into_boxed();
        restore(&mut domain, &env, forge::Stored::Verification(verification));
        assert_eq!(verification_words(&domain, 7, &SHA1, 512).as_ref(), expected);
    }
}

#[test]
fn clearing_precedes_a_long_pull_address_inside_the_task_window() {
    let (mut domain, env) = cleared_repair_result(None);
    result_pull_address(&mut domain, &env);
    let verification = forge::Verification {
        repository: change_row(Some(7)).repository,
        commit: SHA1,
        changes: Box::new([7]),
        tiers: Box::new([forge::TierVerification {
            tier: Box::from(b"slow".as_slice()),
            verdict: Some(forge::TierVerdict { run: 2, blame: temper_engine_domain_forge_tiers::Blame::Cleared }),
            repaired: None,
        }]),
    };
    restore(&mut domain, &env, forge::Stored::Verification(verification));
    let words = change_landing_words(&domain, 7, &SHA1, 7, 512);
    assert!(words.starts_with(b"abcdef0123456789abcdef0123456789abcdef01\nCleared by slow run 2.\n"));
    assert!(skein_lib::bytes::find(&words, &[b'x'; 180]).is_some(), "long address fits the stored result");
    assert!(skein_lib::bytes::find(&words[..128], b"Cleared by slow run 2.").is_some());
}

fn result_pull_address(domain: &mut forge::Domain, env: &Env<forge::Limits>) {
    let base = b"https://forge.example/";
    let mut web = skein_lib::Writer::new(base.len().checked_add(180).unwrap());
    web.put(base).unwrap();
    web.put(&[b'x'; 180]).unwrap();
    let web = web.finish();
    let row = forge::ForgeRecord {
        person: None,
        link_client: None,
        number: change_row(Some(7)).repository.forge,
        kind: forge::Kind::Forgejo,
        mode: forge::Mode::Connected,
        state: forge::ForgeState::Kept,
        place: forge::Place {
            api: forge::Address { host: b"forge.example".as_slice().into(), port: 443, tls: None },
            git: web.clone(),
            web: Some(web),
        },
        git_program: None,
        read_only: false,
        bot: forge::Bot { login: b"bot".as_slice().into(), name: Box::new([]), email: Box::new([]) },
        asked: false,
        first: None,
    };
    restore(domain, env, forge::Stored::Forge(row));
}
