use super::{SHA1, forge, restore, two_forges};
use crate::delegates::change_landing_words;
use forge::{change_words::landing_words, commit_text};
use temper_engine_step_kit::change_row::change_row;

const SHA256: [u8; 32] = [0xab; 32];

#[test]
fn a_landed_result_names_the_landing_whole_after_its_pull_identity() {
    for (merge, landed) in [
        (SHA1, b"Landed: pull request #7 merged into release/v1 as abcdef012345.".as_slice()),
        (SHA256, b"Landed: pull request #7 merged into release/v1 as abababababab.".as_slice()),
    ] {
        let (mut forge, env) = two_forges();
        let mut row = change_row(Some(7));
        row.base = Box::from(b"release/v1".as_slice());
        row.change.last_head = Some(merge);
        let identity = landing_words(&merge, 512, forge.repository(row.repository), 7, None);
        let evidence = row.result.words(&merge, 512);
        let edge = u32::try_from(identity.len() + 1 + landed.len()).unwrap();
        restore(&mut forge, &env, forge::Stored::Change(Box::new(row)));
        let mut expected = skein_lib::Writer::new(identity.len() + 1 + landed.len());
        expected.put(&identity).unwrap();
        expected.put(b"\n").unwrap();
        expected.put(landed).unwrap();
        let prefix = expected.finish();
        let mut expected = skein_lib::Writer::new(prefix.len() + 1 + evidence.bytes.len());
        expected.put(&prefix).unwrap();
        expected.put(b"\n").unwrap();
        expected.put(&evidence.bytes).unwrap();
        assert_eq!(change_landing_words(&forge, 7, &merge, 7, 512), expected.finish());
        assert_eq!(change_landing_words(&forge, 7, &merge, 7, edge), prefix);
        // One byte short omits the whole Landed line and fits evidence as before.
        let bound = edge - 1;
        let fitted = evidence.fitted(bound - u32::try_from(identity.len()).unwrap() - 1).unwrap();
        let mut expected = skein_lib::Writer::new(identity.len() + 1 + fitted.len());
        expected.put(&identity).unwrap();
        expected.put(b"\n").unwrap();
        expected.put(&fitted).unwrap();
        assert_eq!(change_landing_words(&forge, 7, &merge, 7, bound), expected.finish());
        // Without room for the pull line, the merge id and fitted evidence stay unchanged.
        let bound = u32::try_from(identity.len() - 1).unwrap();
        let digits = commit_text(&merge);
        let fitted = evidence.fitted(bound - u32::try_from(digits.len()).unwrap() - 1).unwrap();
        let mut expected = skein_lib::Writer::new(digits.len() + 1 + fitted.len());
        expected.put(&digits).unwrap();
        expected.put(b"\n").unwrap();
        expected.put(&fitted).unwrap();
        assert_eq!(change_landing_words(&forge, 7, &merge, 7, bound), expected.finish());
        assert_eq!(change_landing_words(&forge, 7, &merge, 7, 7).as_ref(), &digits[..7]);
    }
}

#[test]
fn a_small_landed_result_cuts_only_evidence_and_keeps_both_identity_lines() {
    let (mut forge, env) = two_forges();
    let mut row = change_row(Some(7));
    row.change.last_head = Some(SHA1);
    row.result.head = Some(SHA1);
    row.result.checks.bytes = Box::from(b"build passed; release note passed".as_slice());
    row.result.repair_count = 1;
    row.result.repairs.bytes = Box::from(b"CI failed: release note".as_slice());
    row.result.reviews.bytes = Box::from(b"approved at abcdef0123456789abcdef0123456789abcdef01".as_slice());
    let identity =
        landing_words(&SHA1, 512, forge.repository(row.repository), 7, forge.configured(row.repository.forge));
    restore(&mut forge, &env, forge::Stored::Change(Box::new(row)));
    let whole = change_landing_words(&forge, 7, &SHA1, 7, 512);
    let bound = u32::try_from(identity.len() + 90).unwrap();
    let cut = change_landing_words(&forge, 7, &SHA1, 7, bound);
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
